//! Streaming single-pass FP64 -> 4-Tier Hybrid Pyramid quantizer for Wan2.1-VACE-1.3B.
//!
//! Pipeline:
//! 1. Opens unquantized BF16/F16/F32 safetensors via mmap and validates single-pass float source.
//! 2. Optionally absorbs LoRA adapters (`.lora_up`/`.lora_down`/`.alpha`, `.diff`, `.diff_b`) in F64.
//! 3. Optionally absorbs VHA (`q_premix`, `post_a`, `post_b`) into `(W_Q, b_Q, W_O)` in F64.
//! 4. Folds singleton temporal conv dim (`5D [out, in, 1, 2, 2] -> 4D [out * in, 1, 2, 2]`).
//! 5. Classifies each tensor with `VideoDitQuantPlan::wan21_vace_pyramid()` and streams GGUF v3.
//! 6. Verifies the finished GGUF with `candle_core::quantized::gguf_file::Content::read`.

use anyhow::{bail, Context, Result};
use candle_core::quantized::gguf_file::Content;
use candle_core::DType;
use half::bf16;
use lv_core::quant::{VideoDitArch, VideoDitQuantPlan, VideoTensorTier};
use premium_discount_quant::gguf::{GgmlType, GgufWriter, Kv, TensorDecl};
use premium_discount_quant::kquant::{encode as kquant_encode, Format as KQuantFormat};
use premium_discount_quant::pyramid::{preflight_tensor_quant, validate_single_pass_source};
use premium_discount_quant::safetensors::{Dtype as StDtype, SafeTensors};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
struct LoraSpec {
    path: PathBuf,
    scale: f64,
}

#[derive(Debug, Clone)]
struct CliArgs {
    arch: VideoDitArch,
    base: Vec<PathBuf>,
    loras: Vec<LoraSpec>,
    vha: Option<PathBuf>,
    out: PathBuf,
    report: Option<PathBuf>,
    ties_density: f64,
    synthetic_smoke: Option<PathBuf>,
}

fn parse_arch(raw: &str) -> Result<VideoDitArch> {
    match raw {
        "wan21-1.3b" | "wan21_1_3b" => Ok(VideoDitArch::Wan21Vace1_3B),
        "wan22-a14b-high" | "wan22_a14b_high" => Ok(VideoDitArch::Wan22VaceA14bHighNoise),
        "wan22-a14b-low" | "wan22_a14b_low" => Ok(VideoDitArch::Wan22VaceA14bLowNoise),
        other => bail!("unsupported --arch '{other}' (expected wan21-1.3b | wan22-a14b-high | wan22-a14b-low)"),
    }
}

fn parse_lora_arg(raw: &str) -> Result<LoraSpec> {
    if let Some((p, s)) = raw.rsplit_once('@') {
        if !p.is_empty() {
            if let Ok(scale) = s.parse::<f64>() {
                return Ok(LoraSpec {
                    path: PathBuf::from(p),
                    scale,
                });
            }
        }
    }
    Ok(LoraSpec {
        path: PathBuf::from(raw),
        scale: 1.0,
    })
}

fn parse_args() -> Result<CliArgs> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut arch = VideoDitArch::Wan21Vace1_3B;
    let mut base = Vec::new();
    let mut loras = Vec::new();
    let mut vha = None;
    let mut out = None;
    let mut report = None;
    let mut ties_density = 1.0f64;
    let mut synthetic_smoke = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--arch" => {
                i += 1;
                arch = parse_arch(args.get(i).context("--arch needs wan21-1.3b | wan22-a14b-high | wan22-a14b-low")?)?;
            }
            "--base" => {
                i += 1;
                base.push(PathBuf::from(args.get(i).context("--base needs path")?));
            }
            "--lora" => {
                i += 1;
                loras.push(parse_lora_arg(args.get(i).context("--lora needs path[@scale]")?)?);
            }
            "--vha" => {
                i += 1;
                vha = Some(PathBuf::from(args.get(i).context("--vha needs path")?));
            }
            "--out" => {
                i += 1;
                out = Some(PathBuf::from(args.get(i).context("--out needs path")?));
            }
            "--report" => {
                i += 1;
                report = Some(PathBuf::from(args.get(i).context("--report needs path")?));
            }
            "--ties-density" => {
                i += 1;
                ties_density = args
                    .get(i)
                    .context("--ties-density needs value")?
                    .parse::<f64>()
                    .context("invalid --ties-density")?;
            }
            "--synthetic-smoke" => {
                i += 1;
                synthetic_smoke = Some(PathBuf::from(args.get(i).context("--synthetic-smoke needs dir")?));
            }
            other => bail!("unknown argument: {other}"),
        }
        i += 1;
    }

    if synthetic_smoke.is_none() && base.is_empty() {
        bail!("usage: wan_pyramid_quant --base <safetensors> [--lora <path[@scale]>...] [--vha <path>] --out <gguf> [--report <json>]");
    }
    let out = out.unwrap_or_else(|| {
        let default_name = match arch {
            VideoDitArch::Wan21Vace1_3B => "Wan2.1-VACE-1.3B-4Step-Pyramid.gguf",
            VideoDitArch::Wan22VaceA14bHighNoise => "Wan2.2-VACE-Fun-A14B-HighNoise-Pyramid.gguf",
            VideoDitArch::Wan22VaceA14bLowNoise => "Wan2.2-VACE-Fun-A14B-LowNoise-Pyramid.gguf",
        };
        synthetic_smoke
            .as_ref()
            .map(|d| d.join("synthetic_wan_pyramid.gguf"))
            .unwrap_or_else(|| PathBuf::from(default_name))
    });
    Ok(CliArgs {
        arch,
        base,
        loras,
        vha,
        out,
        report,
        ties_density,
        synthetic_smoke,
    })
}

fn st_dtype_to_candle(d: StDtype) -> DType {
    match d {
        StDtype::F32 => DType::F32,
        StDtype::F16 => DType::F16,
        StDtype::BF16 => DType::BF16,
    }
}

fn tier_to_ggml(tier: VideoTensorTier) -> GgmlType {
    match tier {
        VideoTensorTier::Tier1Bf16 => GgmlType::BF16,
        VideoTensorTier::Tier1F32 => GgmlType::F32,
        VideoTensorTier::Tier2Q8_0 => GgmlType::Q8_0,
        VideoTensorTier::Tier3Q6K => GgmlType::Q6K,
        VideoTensorTier::Tier4aQ5K => GgmlType::Q5K,
        VideoTensorTier::Tier4bQ4K => GgmlType::Q4K,
    }
}

fn squeeze_wan_conv_shape(name: &str, shape: &[usize]) -> Result<Vec<usize>> {
    if shape.len() == 5 && shape[2] == 1 {
        Ok(vec![shape[0] * shape[1], shape[2], shape[3], shape[4]])
    } else if shape.len() == 5 {
        bail!("{name}: unsupported non-singleton temporal conv shape {:?} for GGUF v3", shape);
    } else if shape.len() > 4 {
        bail!("{name}: unsupported rank-{} tensor for GGUF v3 (max 4 dims)", shape.len());
    } else {
        Ok(shape.to_vec())
    }
}

fn read_tensor_f64(st: &SafeTensors, name: &str) -> Result<Vec<f64>> {
    let f32s = st.all_f32(name)?;
    Ok(f32s.into_iter().map(|v| v as f64).collect())
}

fn normalize_lora_prefix(raw: &str) -> &str {
    for prefix in ["diffusion_model.", "transformer.", "model."] {
        if let Some(rest) = raw.strip_prefix(prefix) {
            return rest;
        }
    }
    raw
}

struct LoraEntry {
    st: SafeTensors,
    scale: f64,
    down_keys: BTreeMap<String, String>,
    up_keys: BTreeMap<String, String>,
    alpha_keys: BTreeMap<String, String>,
    diff_keys: BTreeMap<String, String>,
    diff_b_keys: BTreeMap<String, String>,
}

impl LoraEntry {
    fn open(spec: &LoraSpec) -> Result<Self> {
        let st = SafeTensors::open(std::slice::from_ref(&spec.path))
            .with_context(|| format!("open LoRA {}", spec.path.display()))?;
        let mut down_keys = BTreeMap::new();
        let mut up_keys = BTreeMap::new();
        let mut alpha_keys = BTreeMap::new();
        let mut diff_keys = BTreeMap::new();
        let mut diff_b_keys = BTreeMap::new();

        for raw in st.tensors.keys() {
            let norm = normalize_lora_prefix(raw);
            if let Some(stem) = norm
                .strip_suffix(".lora_down.weight")
                .or_else(|| norm.strip_suffix(".lora_A.weight"))
                .or_else(|| norm.strip_suffix(".lora_down"))
                .or_else(|| norm.strip_suffix(".lora_A"))
            {
                down_keys.insert(stem.to_string(), raw.clone());
            } else if let Some(stem) = norm
                .strip_suffix(".lora_up.weight")
                .or_else(|| norm.strip_suffix(".lora_B.weight"))
                .or_else(|| norm.strip_suffix(".lora_up"))
                .or_else(|| norm.strip_suffix(".lora_B"))
            {
                up_keys.insert(stem.to_string(), raw.clone());
            } else if let Some(stem) = norm.strip_suffix(".alpha") {
                alpha_keys.insert(stem.to_string(), raw.clone());
            } else if let Some(stem) = norm.strip_suffix(".diff_b") {
                diff_b_keys.insert(stem.to_string(), raw.clone());
            } else if let Some(stem) = norm.strip_suffix(".diff") {
                diff_keys.insert(stem.to_string(), raw.clone());
            }
        }

        Ok(Self {
            st,
            scale: spec.scale,
            down_keys,
            up_keys,
            alpha_keys,
            diff_keys,
            diff_b_keys,
        })
    }

    fn compute_delta_f64(&self, base_name: &str, expected_len: usize, shape: &[usize]) -> Result<Option<Vec<f64>>> {
        let mut out: Option<Vec<f64>> = None;

        // 1. Direct `.diff_b` matching `{stem}.bias` -> `{stem}`
        if let Some(stem) = base_name.strip_suffix(".bias") {
            if let Some(raw_k) = self.diff_b_keys.get(stem) {
                let d = read_tensor_f64(&self.st, raw_k)?;
                if d.len() != expected_len {
                    bail!("{raw_k}: diff_b len {} != target len {expected_len}", d.len());
                }
                let scaled: Vec<f64> = d.into_iter().map(|v| v * self.scale).collect();
                out = Some(scaled);
            }
        }

        // 2. Direct `.diff` matching exact name (`modulation`, `norm3.bias`) OR `{stem}.weight` -> `{stem}`
        let diff_raw = self.diff_keys.get(base_name).or_else(|| {
            base_name
                .strip_suffix(".weight")
                .and_then(|stem| self.diff_keys.get(stem))
        });
        if let Some(raw_k) = diff_raw {
            let d = read_tensor_f64(&self.st, raw_k)?;
            if d.len() != expected_len {
                bail!("{raw_k}: diff len {} != target len {expected_len}", d.len());
            }
            let buf = out.get_or_insert_with(|| vec![0.0f64; expected_len]);
            for (dst, v) in buf.iter_mut().zip(d.into_iter()) {
                *dst += v * self.scale;
            }
        }

        // 3. Low-rank `(lora_up @ lora_down) * (scale * alpha / rank)` matching `{stem}.weight`
        if let Some(stem) = base_name.strip_suffix(".weight") {
            if let (Some(dn_k), Some(up_k)) = (self.down_keys.get(stem), self.up_keys.get(stem)) {
                let dn_info = &self.st.tensors[dn_k];
                let up_info = &self.st.tensors[up_k];
                let dn_f = read_tensor_f64(&self.st, dn_k)?;
                let up_f = read_tensor_f64(&self.st, up_k)?;
                let rank = dn_info.shape[0];
                if rank == 0 || up_info.shape.len() < 2 || up_info.shape[1] != rank {
                    bail!("{stem}: mismatched LoRA rank {:?} vs {:?}", up_info.shape, dn_info.shape);
                }
                let out_rows = shape[0];
                let in_cols = expected_len / out_rows.max(1);
                if up_f.len() != out_rows * rank || dn_f.len() != rank * in_cols {
                    bail!(
                        "{stem}: LoRA dims up={} down={} != base [{out_rows}, {in_cols}] (rank {rank})",
                        up_f.len(),
                        dn_f.len()
                    );
                }
                let alpha = if let Some(ak) = self.alpha_keys.get(stem) {
                    read_tensor_f64(&self.st, ak)?[0]
                } else {
                    rank as f64
                };
                let coeff = self.scale * (alpha / (rank as f64));
                let buf = out.get_or_insert_with(|| vec![0.0f64; expected_len]);
                for r_idx in 0..out_rows {
                    let up_row = &up_f[r_idx * rank..(r_idx + 1) * rank];
                    let dst_row = &mut buf[r_idx * in_cols..(r_idx + 1) * in_cols];
                    for k in 0..rank {
                        let u_val = up_row[k] * coeff;
                        let dn_row = &dn_f[k * in_cols..(k + 1) * in_cols];
                        for c in 0..in_cols {
                            dst_row[c] += u_val * dn_row[c];
                        }
                    }
                }
            }
        }

        Ok(out)
    }
}

struct VhaBundle {
    st: SafeTensors,
    blocks: BTreeMap<String, VhaBlockKeys>,
}

#[derive(Default)]
struct VhaBlockKeys {
    q_premix: Option<String>,
    post_a: Option<String>,
    post_b: Option<String>,
}

impl VhaBundle {
    fn open(path: &Path) -> Result<Self> {
        let st = SafeTensors::open(&[path.to_path_buf()])
            .with_context(|| format!("open VHA {}", path.display()))?;
        let mut blocks: BTreeMap<String, VhaBlockKeys> = BTreeMap::new();
        for raw in st.tensors.keys() {
            let norm = normalize_lora_prefix(raw);
            for (suffix, slot) in [
                (".self_attn.vha.q_premix", 0usize),
                (".self_attn.q_premix", 0usize),
                (".vha.q_premix", 0usize),
                (".self_attn.vha.post_a", 1usize),
                (".self_attn.post_a", 1usize),
                (".vha.post_a", 1usize),
                (".self_attn.vha.post_b", 2usize),
                (".self_attn.post_b", 2usize),
                (".vha.post_b", 2usize),
            ] {
                if let Some(block_prefix) = norm.strip_suffix(suffix) {
                    let entry = blocks.entry(block_prefix.to_string()).or_default();
                    match slot {
                        0 => entry.q_premix = Some(raw.clone()),
                        1 => entry.post_a = Some(raw.clone()),
                        2 => entry.post_b = Some(raw.clone()),
                        _ => {}
                    }
                    break;
                }
            }
        }
        Ok(Self { st, blocks })
    }

    fn apply_if_matching(
        &self,
        name: &str,
        shape: &[usize],
        buf: &mut [f64],
    ) -> Result<Option<String>> {
        if let Some(block_prefix) = name.strip_suffix(".self_attn.q.weight") {
            let Some(bk) = self.blocks.get(block_prefix) else { return Ok(None) };
            let Some(pk) = &bk.q_premix else { return Ok(None) };
            let pre_info = &self.st.tensors[pk];
            let pre = read_tensor_f64(&self.st, pk)?;
            let g_count = pre_info.shape[0];
            let d = pre_info.shape[1];
            let total_q = shape[0];
            let in_dim = shape[1];
            let num_heads = total_q / d;
            let heads_per_group = num_heads / g_count;
            let mut tmp_col = vec![0.0f64; d];
            for head in 0..num_heads {
                let g = head / heads_per_group;
                let p_g = &pre[g * d * d..(g + 1) * d * d];
                let head_base = head * d;
                for col in 0..in_dim {
                    for r in 0..d {
                        let mut acc = 0.0f64;
                        for k in 0..d {
                            acc += p_g[k * d + r] * buf[(head_base + k) * in_dim + col];
                        }
                        tmp_col[r] = acc;
                    }
                    for r in 0..d {
                        buf[(head_base + r) * in_dim + col] = tmp_col[r];
                    }
                }
            }
            return Ok(Some(block_prefix.to_string()));
        }

        if let Some(block_prefix) = name.strip_suffix(".self_attn.q.bias") {
            let Some(bk) = self.blocks.get(block_prefix) else { return Ok(None) };
            let Some(pk) = &bk.q_premix else { return Ok(None) };
            let pre_info = &self.st.tensors[pk];
            let pre = read_tensor_f64(&self.st, pk)?;
            let g_count = pre_info.shape[0];
            let d = pre_info.shape[1];
            let num_heads = buf.len() / d;
            let heads_per_group = num_heads / g_count;
            let mut tmp = vec![0.0f64; d];
            for head in 0..num_heads {
                let g = head / heads_per_group;
                let p_g = &pre[g * d * d..(g + 1) * d * d];
                let head_base = head * d;
                for r in 0..d {
                    let mut acc = 0.0f64;
                    for k in 0..d {
                        acc += buf[head_base + k] * p_g[k * d + r];
                    }
                    tmp[r] = acc;
                }
                buf[head_base..head_base + d].copy_from_slice(&tmp);
            }
            return Ok(Some(block_prefix.to_string()));
        }

        if let Some(block_prefix) = name.strip_suffix(".self_attn.o.weight") {
            let Some(bk) = self.blocks.get(block_prefix) else { return Ok(None) };
            let (Some(ak), Some(bk_key)) = (&bk.post_a, &bk.post_b) else { return Ok(None) };
            let a_info = &self.st.tensors[ak];
            let a = read_tensor_f64(&self.st, ak)?;
            let b = read_tensor_f64(&self.st, bk_key)?;
            let h = a_info.shape[0];
            let r_dim = a_info.shape[1];
            let out_dim = shape[0];
            let in_dim = shape[1];
            let d = in_dim / h;
            let mut m = vec![0.0f64; h * h];
            for hh in 0..h {
                m[hh * h + hh] = 1.0;
                for i_h in 0..h {
                    let mut dot = 0.0f64;
                    for rr in 0..r_dim {
                        dot += b[hh * r_dim + rr] * a[i_h * r_dim + rr];
                    }
                    m[hh * h + i_h] += dot;
                }
            }
            let mut row_tmp = vec![0.0f64; h * d];
            for o in 0..out_dim {
                let row = &mut buf[o * in_dim..(o + 1) * in_dim];
                row_tmp.fill(0.0);
                for hh in 0..h {
                    let src_h = &row[hh * d..(hh + 1) * d];
                    for i_h in 0..h {
                        let factor = m[hh * h + i_h];
                        let dst_h = &mut row_tmp[i_h * d..(i_h + 1) * d];
                        for dd in 0..d {
                            dst_h[dd] += src_h[dd] * factor;
                        }
                    }
                }
                row.copy_from_slice(&row_tmp);
            }
            return Ok(Some(block_prefix.to_string()));
        }

        Ok(None)
    }
}

fn ties_merge_f64(deltas: &[Vec<f64>], weights: &[f64], density: f64) -> Vec<f64> {
    let n = deltas[0].len();
    if deltas.len() == 1 || density >= 1.0 {
        let mut acc = vec![0.0f64; n];
        for (d, &w) in deltas.iter().zip(weights.iter()) {
            for (dst, &val) in acc.iter_mut().zip(d.iter()) {
                *dst += val * w;
            }
        }
        return acc;
    }

    let mut trimmed: Vec<Vec<f64>> = deltas.to_vec();
    if density > 0.0 && density < 1.0 {
        let keep = ((n as f64) * density).round().max(1.0) as usize;
        if keep < n {
            for row in &mut trimmed {
                let mut mags: Vec<f64> = row.iter().map(|v| v.abs()).collect();
                let pivot_idx = n - keep;
                let (_, nth, _) = mags.select_nth_unstable_by(pivot_idx, |a, b| a.total_cmp(b));
                let thresh = *nth;
                for v in row.iter_mut() {
                    if v.abs() < thresh {
                        *v = 0.0;
                    }
                }
            }
        }
    }

    let mut out = vec![0.0f64; n];
    for idx in 0..n {
        let mut sum_w = 0.0f64;
        for (m, &w) in weights.iter().enumerate() {
            sum_w += trimmed[m][idx] * w;
        }
        let elected_sign = if sum_w > 0.0 {
            1.0
        } else if sum_w < 0.0 {
            -1.0
        } else {
            0.0
        };
        if elected_sign == 0.0 {
            continue;
        }
        let mut agree_sum = 0.0f64;
        let mut agree_cnt = 0.0f64;
        for m in 0..trimmed.len() {
            let val = trimmed[m][idx];
            if val != 0.0 && val.signum() == elected_sign {
                agree_sum += val * weights[m];
                agree_cnt += 1.0;
            }
        }
        if agree_cnt > 0.0 {
            out[idx] = agree_sum / agree_cnt;
        }
    }
    out
}

fn encode_tier_bytes(buf_f64: &[f64], cols: usize, tier: VideoTensorTier) -> Result<Vec<u8>> {
    match tier {
        VideoTensorTier::Tier1Bf16 => {
            let mut bytes = Vec::with_capacity(buf_f64.len() * 2);
            for &v in buf_f64 {
                bytes.extend_from_slice(&bf16::from_f64(v).to_bits().to_le_bytes());
            }
            Ok(bytes)
        }
        VideoTensorTier::Tier1F32 => {
            let mut bytes = Vec::with_capacity(buf_f64.len() * 4);
            for &v in buf_f64 {
                bytes.extend_from_slice(&(v as f32).to_le_bytes());
            }
            Ok(bytes)
        }
        VideoTensorTier::Tier2Q8_0 => {
            let f32s: Vec<f32> = buf_f64.iter().map(|&v| v as f32).collect();
            kquant_encode(&f32s, cols, KQuantFormat::Q8_0, None).map_err(anyhow::Error::msg)
        }
        VideoTensorTier::Tier3Q6K => {
            let f32s: Vec<f32> = buf_f64.iter().map(|&v| v as f32).collect();
            kquant_encode(&f32s, cols, KQuantFormat::Q6K, None).map_err(anyhow::Error::msg)
        }
        VideoTensorTier::Tier4aQ5K => {
            let f32s: Vec<f32> = buf_f64.iter().map(|&v| v as f32).collect();
            kquant_encode(&f32s, cols, KQuantFormat::Q5K, None).map_err(anyhow::Error::msg)
        }
        VideoTensorTier::Tier4bQ4K => {
            let f32s: Vec<f32> = buf_f64.iter().map(|&v| v as f32).collect();
            kquant_encode(&f32s, cols, KQuantFormat::Q4K, None).map_err(anyhow::Error::msg)
        }
    }
}

#[derive(Serialize)]
struct TierStat {
    tensors: usize,
    params: u64,
    bytes: u64,
}

#[derive(Serialize)]
struct QuantReport {
    recipe_key: String,
    out_path: String,
    gguf_file_bytes: u64,
    gguf_sha256: String,
    tensor_count: usize,
    total_params: u64,
    total_payload_bytes: u64,
    avg_bpw: f64,
    padding_waste_bytes: u64,
    lora_tensors_merged: usize,
    unmatched_lora_keys: Vec<String>,
    vha_blocks_absorbed: Vec<String>,
    content_read_verified: bool,
    tiers: BTreeMap<String, TierStat>,
}

fn sha256_file(path: &Path) -> Result<(String, u64)> {
    let mut f = File::open(path)?;
    let size = f.metadata()?.len();
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 4 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok((hex, size))
}

fn run_pipeline(args: &CliArgs) -> Result<QuantReport> {
    let plan = match args.arch {
        VideoDitArch::Wan21Vace1_3B => VideoDitQuantPlan::wan21_vace_pyramid(),
        VideoDitArch::Wan22VaceA14bHighNoise => VideoDitQuantPlan::wan22_vace_a14b_high_noise_pyramid(),
        VideoDitArch::Wan22VaceA14bLowNoise => VideoDitQuantPlan::wan22_vace_a14b_low_noise_pyramid(),
    };
    let base = SafeTensors::open(&args.base).context("open base safetensors")?;
    let loras: Vec<LoraEntry> = args
        .loras
        .iter()
        .map(LoraEntry::open)
        .collect::<Result<Vec<_>>>()?;
    let vha = args.vha.as_ref().map(|p| VhaBundle::open(p)).transpose()?;

    if let Some(parent) = args.out.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }

    struct PlannedTensor {
        name: String,
        gguf_shape: Vec<usize>,
        tier: VideoTensorTier,
        ggml_ty: GgmlType,
        numel: u64,
    }

    let mut planned = Vec::with_capacity(base.tensors.len());
    let mut total_params = 0u64;
    let mut total_payload_bytes = 0u64;
    let mut tier_stats: BTreeMap<String, TierStat> = BTreeMap::new();

    for (name, info) in &base.tensors {
        validate_single_pass_source(info.dtype)?;
        VideoDitQuantPlan::validate_single_pass_float_source(st_dtype_to_candle(info.dtype))?;

        let gguf_shape = squeeze_wan_conv_shape(name, &info.shape)?;
        let tier = plan.classify_tensor_full(name, &gguf_shape)?;
        let ggml_ty = tier_to_ggml(tier);
        let cols = *gguf_shape.last().unwrap_or(&1);
        preflight_tensor_quant(name, cols, ggml_ty)?;

        let numel = info.numel() as u64;
        let payload_bytes = tier.bytes_for(numel);
        total_params += numel;
        total_payload_bytes += payload_bytes;
        let entry = tier_stats.entry(format!("{tier:?}")).or_insert(TierStat {
            tensors: 0,
            params: 0,
            bytes: 0,
        });
        entry.tensors += 1;
        entry.params += numel;
        entry.bytes += payload_bytes;

        planned.push(PlannedTensor {
            name: name.clone(),
            gguf_shape,
            tier,
            ggml_ty,
            numel,
        });
    }

    let avg_bpw = (total_payload_bytes as f64 * 8.0) / (total_params.max(1) as f64);
    let kvs = vec![
        ("general.architecture".to_string(), Kv::Str("wan_vace".to_string())),
        ("general.name".to_string(), Kv::Str(plan.model_name().to_string())),
        ("wan_vace.recipe_key".to_string(), Kv::Str(plan.recipe_key().to_string())),
        ("wan_vace.dit_blocks".to_string(), Kv::U32(plan.dit_blocks as u32)),
        ("wan_vace.vace_blocks".to_string(), Kv::U32(plan.vace_blocks as u32)),
        ("wan_vace.embed_dim".to_string(), Kv::U32(plan.embed_dim())),
        ("wan_vace.num_heads".to_string(), Kv::U32(plan.num_heads())),
        ("wan_vace.ffn_dim".to_string(), Kv::U32(plan.ffn_dim())),
        ("wan_vace.avg_bpw".to_string(), Kv::F32(avg_bpw as f32)),
        ("wan_vace.padding_waste_bytes".to_string(), Kv::U64(0)),
    ];

    let decls: Vec<TensorDecl> = planned
        .iter()
        .map(|p| TensorDecl {
            name: p.name.clone(),
            ty: p.ggml_ty,
            shape: p.gguf_shape.clone(),
        })
        .collect();

    let mut writer = GgufWriter::create(&args.out, &kvs, decls)?;
    let mut lora_tensors_merged = 0usize;
    let mut matched_lora_stems: BTreeSet<String> = BTreeSet::new();
    let mut vha_blocks: BTreeSet<String> = BTreeSet::new();

    for p in &planned {
        let _ = p.numel;
        let mut w_f64 = read_tensor_f64(&base, &p.name)?;
        if !loras.is_empty() {
            let mut deltas = Vec::new();
            for l in &loras {
                if let Some(d) = l.compute_delta_f64(&p.name, w_f64.len(), &p.gguf_shape)? {
                    deltas.push(d);
                    matched_lora_stems.insert(p.name.clone());
                    if let Some(s) = p.name.strip_suffix(".weight").or_else(|| p.name.strip_suffix(".bias")) {
                        matched_lora_stems.insert(s.to_string());
                    }
                }
            }
            if !deltas.is_empty() {
                lora_tensors_merged += 1;
                let weights = vec![1.0f64; deltas.len()];
                let merged = ties_merge_f64(&deltas, &weights, args.ties_density);
                for (dst, d) in w_f64.iter_mut().zip(merged.into_iter()) {
                    *dst += d;
                }
            }
        }

        if let Some(vb) = &vha {
            if let Some(blk) = vb.apply_if_matching(&p.name, &p.gguf_shape, &mut w_f64)? {
                vha_blocks.insert(blk);
            }
        }

        let cols = *p.gguf_shape.last().unwrap_or(&1);
        let bytes = encode_tier_bytes(&w_f64, cols, p.tier)?;
        writer.write(&bytes)?;
    }

    let finished_path = writer.finish()?;

    // Verify written GGUF with candle_core::quantized::gguf_file::Content::read.
    let f = File::open(&finished_path)?;
    let mut reader = BufReader::new(f);
    let content = Content::read(&mut reader)
        .with_context(|| format!("Content::read verification failed for {}", finished_path.display()))?;
    if content.tensor_infos.len() != planned.len() {
        bail!(
            "GGUF tensor count mismatch: got {}, expected {}",
            content.tensor_infos.len(),
            planned.len()
        );
    }
    for p in &planned {
        let ti = content
            .tensor_infos
            .get(&p.name)
            .with_context(|| format!("missing tensor {} in finished GGUF", p.name))?;
        if ti.ggml_dtype != p.tier.ggml_dtype() {
            bail!(
                "{}: GGUF dtype mismatch {:?} != {:?}",
                p.name,
                ti.ggml_dtype,
                p.tier.ggml_dtype()
            );
        }
        if ti.shape.dims() != p.gguf_shape.as_slice() {
            bail!(
                "{}: GGUF shape mismatch {:?} != {:?}",
                p.name,
                ti.shape.dims(),
                p.gguf_shape
            );
        }
    }

    let mut unmatched_set: BTreeSet<String> = BTreeSet::new();
    for l in &loras {
        for stem in l
            .down_keys
            .keys()
            .chain(l.up_keys.keys())
            .chain(l.diff_keys.keys())
            .chain(l.diff_b_keys.keys())
        {
            if !matched_lora_stems.contains(stem) {
                unmatched_set.insert(stem.clone());
            }
        }
    }

    let (gguf_sha256, gguf_file_bytes) = sha256_file(&finished_path)?;
    let report = QuantReport {
        recipe_key: plan.recipe_key().to_string(),
        out_path: finished_path.display().to_string(),
        gguf_file_bytes,
        gguf_sha256,
        tensor_count: planned.len(),
        total_params,
        total_payload_bytes,
        avg_bpw,
        padding_waste_bytes: 0,
        lora_tensors_merged,
        unmatched_lora_keys: unmatched_set.into_iter().collect(),
        vha_blocks_absorbed: vha_blocks.into_iter().collect(),
        content_read_verified: true,
        tiers: tier_stats,
    };

    if let Some(rp) = &args.report {
        if let Some(parent) = rp.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(rp, serde_json::to_string_pretty(&report)?)?;
    }
    Ok(report)
}

fn write_test_safetensors(path: &Path, tensors: Vec<(&str, &str, Vec<usize>, Vec<u8>)>) -> Result<()> {
    let mut header = serde_json::Map::new();
    let mut offset = 0usize;
    let mut data = Vec::new();
    for (name, dtype, shape, bytes) in tensors {
        let end = offset + bytes.len();
        header.insert(
            name.to_string(),
            serde_json::json!({
                "dtype": dtype,
                "shape": shape,
                "data_offsets": [offset, end],
            }),
        );
        data.extend_from_slice(&bytes);
        offset = end;
    }
    let header_bytes = serde_json::to_vec(&serde_json::Value::Object(header))?;
    let mut out = Vec::with_capacity(8 + header_bytes.len() + data.len());
    out.extend_from_slice(&(header_bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(&header_bytes);
    out.extend_from_slice(&data);
    std::fs::write(path, out)?;
    Ok(())
}

fn f32s_to_bf16_bytes(vals: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 2);
    for &v in vals {
        out.extend_from_slice(&bf16::from_f32(v).to_bits().to_le_bytes());
    }
    out
}

fn f32s_to_bytes(vals: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vals.len() * 4);
    for &v in vals {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

fn run_synthetic_smoke(arch: VideoDitArch, dir: &Path, out: &Path, report_path: Option<PathBuf>) -> Result<QuantReport> {
    std::fs::create_dir_all(dir)?;
    let base_path = dir.join("synthetic_base.safetensors");
    let lora_path = dir.join("synthetic_lora.safetensors");
    let vha_path = dir.join("synthetic_vha.safetensors");

    let w_q: Vec<f32> = (0..256 * 256).map(|i| ((i as f32) * 0.017).sin() * 0.05).collect();
    let b_q: Vec<f32> = (0..256).map(|i| ((i as f32) * 0.03).cos() * 0.01).collect();
    let w_o: Vec<f32> = (0..256 * 256).map(|i| ((i as f32) * 0.013).cos() * 0.05).collect();
    let w_ffn0_even: Vec<f32> = (0..512 * 256).map(|i| ((i as f32) * 0.011).sin() * 0.04).collect();
    let w_ffn0_odd: Vec<f32> = (0..512 * 256).map(|i| ((i as f32) * 0.019).cos() * 0.04).collect();
    let w_ffn2: Vec<f32> = (0..256 * 512).map(|i| ((i as f32) * 0.007).sin() * 0.04).collect();
    let patch_5d: Vec<f32> = (0..256 * 16 * 1 * 2 * 2).map(|i| ((i as f32) * 0.02).sin() * 0.02).collect();
    let modulation: Vec<f32> = (0..6 * 256).map(|i| ((i as f32) * 0.05).sin() * 0.1).collect();

    write_test_safetensors(
        &base_path,
        vec![
            ("patch_embedding.weight", "F32", vec![256, 16, 1, 2, 2], f32s_to_bytes(&patch_5d)),
            ("blocks.0.self_attn.q.weight", "BF16", vec![256, 256], f32s_to_bf16_bytes(&w_q)),
            ("blocks.0.self_attn.q.bias", "F32", vec![256], f32s_to_bytes(&b_q)),
            ("blocks.0.self_attn.o.weight", "BF16", vec![256, 256], f32s_to_bf16_bytes(&w_o)),
            ("blocks.2.ffn.0.weight", "BF16", vec![512, 256], f32s_to_bf16_bytes(&w_ffn0_even)),
            ("blocks.3.ffn.0.weight", "BF16", vec![512, 256], f32s_to_bf16_bytes(&w_ffn0_odd)),
            ("blocks.3.ffn.2.weight", "BF16", vec![256, 512], f32s_to_bf16_bytes(&w_ffn2)),
            ("blocks.0.modulation", "F32", vec![1, 6, 256], f32s_to_bytes(&modulation)),
        ],
    )?;

    let down: Vec<f32> = (0..4 * 256).map(|i| ((i as f32) * 0.03).sin() * 0.02).collect();
    let up: Vec<f32> = (0..256 * 4).map(|i| ((i as f32) * 0.04).cos() * 0.02).collect();
    let mod_diff: Vec<f32> = vec![0.001f32; 6 * 256];
    let b_q_diff: Vec<f32> = vec![0.002f32; 256];

    write_test_safetensors(
        &lora_path,
        vec![
            ("blocks.0.self_attn.q.lora_down.weight", "BF16", vec![4, 256], f32s_to_bf16_bytes(&down)),
            ("blocks.0.self_attn.q.lora_up.weight", "BF16", vec![256, 4], f32s_to_bf16_bytes(&up)),
            ("blocks.0.self_attn.q.alpha", "F32", vec![], f32s_to_bytes(&[4.0])),
            ("blocks.0.self_attn.q.diff_b", "F32", vec![256], f32s_to_bytes(&b_q_diff)),
            ("blocks.0.modulation.diff", "F32", vec![1, 6, 256], f32s_to_bytes(&mod_diff)),
        ],
    )?;

    let mut q_premix = vec![0.0f32; 2 * 128 * 128];
    for g in 0..2 {
        for d in 0..128 {
            q_premix[g * 128 * 128 + d * 128 + d] = 1.01;
        }
    }
    let post_a: Vec<f32> = (0..2 * 4).map(|i| ((i as f32) * 0.2).sin() * 0.05).collect();
    let post_b: Vec<f32> = (0..2 * 4).map(|i| ((i as f32) * 0.3).cos() * 0.05).collect();
    write_test_safetensors(
        &vha_path,
        vec![
            ("blocks.0.self_attn.vha.q_premix", "F32", vec![2, 128, 128], f32s_to_bytes(&q_premix)),
            ("blocks.0.self_attn.vha.post_a", "F32", vec![2, 4], f32s_to_bytes(&post_a)),
            ("blocks.0.self_attn.vha.post_b", "F32", vec![2, 4], f32s_to_bytes(&post_b)),
        ],
    )?;

    let smoke_args = CliArgs {
        arch,
        base: vec![base_path],
        loras: vec![LoraSpec {
            path: lora_path,
            scale: 1.0,
        }],
        vha: Some(vha_path),
        out: out.to_path_buf(),
        report: report_path,
        ties_density: 1.0,
        synthetic_smoke: None,
    };
    run_pipeline(&smoke_args)
}

fn main() -> Result<()> {
    let args = parse_args()?;
    let report = if let Some(dir) = &args.synthetic_smoke {
        run_synthetic_smoke(args.arch, dir, &args.out, args.report.clone())?
    } else {
        run_pipeline(&args)?
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}
