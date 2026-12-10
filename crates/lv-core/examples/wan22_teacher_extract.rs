//! Multi-Tier Dual-Expert RX 6600 Extractor, Student GDG2 Tap Collector & 100%-Native Evaluator.
//!
//! Supports both `Wan2.2-VACE-Fun-A14B` (`dim=5120`, 40 DiT + 8 VACE, High-Noise & Low-Noise experts)
//! and `Wan2.1-VACE-1.3B` (`dim=1536`, 30 DiT + 15 VACE) 1-block-at-a-time streaming on RX 6600
//! ROCm (`--features rocm`, `F16`, query-tiled `chunked_sdpa` capped at `<= 170 MiB` at `S=14,040`)
//! or CPU fallback, plus GDG2 (`1,636 B`/tok) K10 ROI-pinned tap caching and 5-zone ROI evaluation.

use anyhow::{bail, Context, Result};
use candle_core::quantized::gguf_file::Content;
use candle_core::quantized::QMatMul;
use candle_core::{DType, Device, Tensor, D};
use half::{bf16, f16};
use lv_core::wan_vace::{
    build_wan_3d_rope_cos_sin, encode_gdg2_wan1536_unit_rms_q8, philox4x32_10_normal, DualRopeMode,
    WAN_TAP_Q8_BYTES,
};
use memmap2::MmapOptions;
use safetensors::{Dtype as StDtype, SafeTensors};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

const ZONE_WEIGHTS: [f64; 5] = [0.15, 1.25, 2.50, 4.00, 5.00];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RunMode {
    Teacher,
    StudentTaps,
    StudentEval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TierKind {
    L1a,
    L3,
    L1b,
    L2,
    L4,
}

impl TierKind {
    fn parse(s: &str) -> Result<Self> {
        match s.to_ascii_lowercase().as_str() {
            "l1a" => Ok(Self::L1a),
            "l3" => Ok(Self::L3),
            "l1b" => Ok(Self::L1b),
            "l2" => Ok(Self::L2),
            "l4" => Ok(Self::L4),
            other => bail!("unknown --tier '{other}' (expected l1a | l3 | l1b | l2 | l4)"),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::L1a => "l1a",
            Self::L3 => "l3",
            Self::L1b => "l1b",
            Self::L2 => "l2",
            Self::L4 => "l4",
        }
    }

    fn latent_grid(self) -> (usize, usize, usize) {
        // (lat_t, lat_h, lat_w) -> patch grid (lat_t, lat_h/2, lat_w/2)
        match self {
            Self::L1a | Self::L3 => (9, 30, 52),   // 416x240x33f -> S=3,510
            Self::L1b => (5, 60, 104),             // 832x480x17f -> S=7,800
            Self::L2 => (9, 60, 60),               // 480x480x33f -> S=8,100 (native upper crop)
            Self::L4 => (9, 60, 104),              // 832x480x33f -> S=14,040
        }
    }

    fn rope_mode(self) -> DualRopeMode {
        match self {
            Self::L1a | Self::L3 => DualRopeMode::FullFovStride2,
            Self::L1b | Self::L4 => DualRopeMode::RoiCropStride1 { y0: 0, x0: 0 },
            Self::L2 => DualRopeMode::RoiCropStride1 { y0: 4, x0: 11 },
        }
    }

    fn rope_meta_i32(self) -> [i32; 3] {
        match self.rope_mode() {
            DualRopeMode::FullFovStride2 => [0, 0, 0],
            DualRopeMode::RoiCropStride1 { y0, x0 } => [1, y0 as i32, x0 as i32],
        }
    }

    fn default_wave_size(self) -> usize {
        match self {
            Self::L1a | Self::L3 => 6,
            Self::L1b | Self::L2 => 3,
            Self::L4 => 2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExpertSchedule {
    HighNoise, // Step 1-2: t = 1000 -> 937
    LowNoise,  // Step 3-4: t = 833 -> 625
}

impl ExpertSchedule {
    fn parse(s: &str) -> Result<Self> {
        match s.to_ascii_lowercase().as_str() {
            "high" | "high_noise" => Ok(Self::HighNoise),
            "low" | "low_noise" => Ok(Self::LowNoise),
            other => bail!("unknown --expert '{other}' (expected high | low)"),
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::HighNoise => "high",
            Self::LowNoise => "low",
        }
    }

    fn sigmas(self) -> (f32, f32) {
        match self {
            Self::HighNoise => (1.000, 0.937),
            Self::LowNoise => (0.833, 0.625),
        }
    }
}

#[derive(Debug, Clone)]
struct ExtractCfg {
    mode: RunMode,
    tier: TierKind,
    expert: ExpertSchedule,
    gguf: Option<PathBuf>,
    in_safetensors: Option<PathBuf>,
    out_path: PathBuf,
    report: Option<PathBuf>,
    num_clips: usize,
    train_clips: Option<usize>,
    val_clips: Option<usize>,
    seed_offset: usize,
    wave_size: usize,
    force_cpu: bool,
    synthetic_smoke: Option<PathBuf>,
}

#[derive(Debug, Clone)]
struct ModelDims {
    dim: usize,
    num_heads: usize,
    head_dim: usize,
    ffn_dim: usize,
    text_in_dim: usize,
    dit_blocks: usize,
    vace_blocks: usize,
    vace_stride: usize,
    lat_c: usize,
    lat_t: usize,
    lat_h: usize,
    lat_w: usize,
    text_len: usize,
    rope_mode: DualRopeMode,
}

impl ModelDims {
    fn detect_from_gguf(gguf: &Content, tier: TierKind) -> Result<Self> {
        let patch_info = gguf
            .tensor_infos
            .get("patch_embedding.weight")
            .context("GGUF missing patch_embedding.weight")?;
        let dim = patch_info.shape.dims()[0];
        let mut max_dit = 0usize;
        let mut max_vace = 0usize;
        for k in gguf.tensor_infos.keys() {
            if let Some(rest) = k.strip_prefix("blocks.") {
                if let Some(idx_s) = rest.split('.').next() {
                    if let Ok(idx) = idx_s.parse::<usize>() {
                        max_dit = max_dit.max(idx + 1);
                    }
                }
            } else if let Some(rest) = k.strip_prefix("vace_blocks.") {
                if let Some(idx_s) = rest.split('.').next() {
                    if let Ok(idx) = idx_s.parse::<usize>() {
                        max_vace = max_vace.max(idx + 1);
                    }
                }
            }
        }
        let ffn_dim = gguf
            .tensor_infos
            .get("blocks.0.ffn.0.weight")
            .map(|t| t.shape.dims()[0])
            .unwrap_or(if dim == 5120 { 13824 } else { 8960 });
        let text_in_dim = gguf
            .tensor_infos
            .get("text_embedding.0.weight")
            .map(|t| t.shape.dims()[1])
            .unwrap_or(4096);
        let head_dim = 128usize;
        let num_heads = (dim / head_dim).max(1);
        let vace_stride = if max_vace > 0 {
            (max_dit / max_vace).max(1)
        } else {
            1
        };
        let (lat_t, lat_h, lat_w) = tier.latent_grid();
        Ok(Self {
            dim,
            num_heads,
            head_dim,
            ffn_dim,
            text_in_dim,
            dit_blocks: max_dit,
            vace_blocks: max_vace,
            vace_stride,
            lat_c: 16,
            lat_t,
            lat_h,
            lat_w,
            text_len: 32,
            rope_mode: tier.rope_mode(),
        })
    }

    fn token_grid(&self) -> (usize, usize, usize) {
        (self.lat_t, self.lat_h / 2, self.lat_w / 2)
    }

    fn num_tokens(&self) -> usize {
        let (pt, ph, pw) = self.token_grid();
        pt * ph * pw
    }
}

#[derive(Serialize)]
struct ExtractReport {
    mode: String,
    tier: String,
    expert: String,
    device: String,
    act_dtype: String,
    num_clips: usize,
    steps_per_clip: usize,
    latent_shape: Vec<usize>,
    elapsed_sec: f64,
    v_pred_step1_rms: f64,
    v_pred_step2_rms: f64,
    all_finite: bool,
    out_safetensors: String,
    out_bytes: u64,
    out_sha256: String,
}

#[derive(Serialize)]
struct StudentTapsReport {
    mode: String,
    tier: String,
    device: String,
    act_dtype: String,
    train_clips: usize,
    total_tokens_per_clip: usize,
    k_max_selected: usize,
    mean_open_ratio: f64,
    bypassed_clips: usize,
    elapsed_sec: f64,
    out_safetensors: String,
    out_bytes: u64,
    out_sha256: String,
}

#[derive(Serialize)]
struct StudentEvalReport {
    mode: String,
    tier: String,
    device: String,
    act_dtype: String,
    gguf: String,
    val_clips: usize,
    latent_shape: Vec<usize>,
    elapsed_sec: f64,
    all_finite: bool,
    val_mse: f64,
    val_step1_mse: f64,
    val_step2_mse: f64,
    val_5zone_mse: f64,
    val_roi_face_hand_seam_mse: f64,
    val_fk_mse: f64,
    val_fc_mse: f64,
    val_cosine: f64,
    val_tmd_kl: f64,
    val_seam_grad_l1: f64,
}

fn parse_args() -> Result<ExtractCfg> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut mode = RunMode::Teacher;
    let mut tier = TierKind::L1a;
    let mut expert = ExpertSchedule::HighNoise;
    let mut gguf = None;
    let mut in_safetensors = None;
    let mut out_path = None;
    let mut report = None;
    let mut num_clips = 50usize;
    let mut train_clips = None;
    let mut val_clips = None;
    let mut seed_offset = 0usize;
    let mut wave_size = 0usize;
    let mut force_cpu = false;
    let mut synthetic_smoke = None;

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--mode" => {
                i += 1;
                mode = match args.get(i).context("--mode needs value")?.as_str() {
                    "teacher" => RunMode::Teacher,
                    "student-taps" | "student_taps" => RunMode::StudentTaps,
                    "student-eval" | "student_eval" => RunMode::StudentEval,
                    other => bail!("unknown --mode '{other}'"),
                };
            }
            "--tier" => {
                i += 1;
                tier = TierKind::parse(args.get(i).context("--tier needs value")?)?;
            }
            "--expert" => {
                i += 1;
                expert = ExpertSchedule::parse(args.get(i).context("--expert needs value")?)?;
            }
            "--gguf" => {
                i += 1;
                gguf = Some(PathBuf::from(args.get(i).context("--gguf needs path")?));
            }
            "--in" => {
                i += 1;
                in_safetensors = Some(PathBuf::from(args.get(i).context("--in needs path")?));
            }
            "--out" => {
                i += 1;
                out_path = Some(PathBuf::from(args.get(i).context("--out needs path")?));
            }
            "--report" => {
                i += 1;
                report = Some(PathBuf::from(args.get(i).context("--report needs path")?));
            }
            "--num-clips" => {
                i += 1;
                num_clips = args.get(i).context("--num-clips needs int")?.parse()?;
            }
            "--train-clips" => {
                i += 1;
                train_clips = Some(args.get(i).context("--train-clips needs int")?.parse()?);
            }
            "--val-clips" => {
                i += 1;
                val_clips = Some(args.get(i).context("--val-clips needs int")?.parse()?);
            }
            "--seed-offset" => {
                i += 1;
                seed_offset = args.get(i).context("--seed-offset needs int")?.parse()?;
            }
            "--wave-size" => {
                i += 1;
                wave_size = args.get(i).context("--wave-size needs int")?.parse()?;
            }
            "--cpu" => {
                force_cpu = true;
            }
            "--synthetic-smoke" => {
                i += 1;
                synthetic_smoke = Some(PathBuf::from(args.get(i).context("--synthetic-smoke needs dir")?));
            }
            other => bail!("unknown argument: {other}"),
        }
        i += 1;
    }

    if synthetic_smoke.is_none() && gguf.is_none() {
        bail!("--gguf is required unless --synthetic-smoke is provided");
    }
    let default_out = match (mode, synthetic_smoke.as_ref()) {
        (_, Some(d)) => d.join("synthetic_teacher_trajectories.safetensors"),
        (RunMode::Teacher, None) => PathBuf::from(format!("wave_{}_teacher.safetensors", tier.as_str())),
        (RunMode::StudentTaps, None) => PathBuf::from(format!("wave_{}_gdg2_taps.safetensors", tier.as_str())),
        (RunMode::StudentEval, None) => PathBuf::from(format!("val_{}_eval.json", tier.as_str())),
    };
    let eff_wave = if wave_size == 0 {
        tier.default_wave_size()
    } else {
        wave_size
    };
    Ok(ExtractCfg {
        mode,
        tier,
        expert,
        gguf,
        in_safetensors,
        out_path: out_path.unwrap_or(default_out),
        report,
        num_clips: num_clips.max(1),
        train_clips,
        val_clips,
        seed_offset,
        wave_size: eff_wave,
        force_cpu,
        synthetic_smoke,
    })
}

fn select_device(force_cpu: bool) -> (Device, &'static str) {
    if !force_cpu {
        #[cfg(feature = "rocm")]
        if let Ok(dev) = Device::new_rocm(0) {
            return (dev, "rocm:0");
        }
    }
    (Device::Cpu, "cpu")
}

fn device_is_rocm(dev: &Device) -> bool {
    #[cfg(feature = "rocm")]
    {
        matches!(dev, Device::Rocm(_))
    }
    #[cfg(not(feature = "rocm"))]
    {
        let _ = dev;
        false
    }
}

struct GgufReader {
    content: Content,
    reader: BufReader<File>,
}

impl GgufReader {
    fn open(path: &Path) -> Result<Self> {
        let f = File::open(path).with_context(|| format!("open {}", path.display()))?;
        let mut reader = BufReader::new(f);
        let content = Content::read(&mut reader)
            .with_context(|| format!("Content::read {}", path.display()))?;
        Ok(Self { content, reader })
    }

    fn has(&self, name: &str) -> bool {
        self.content.tensor_infos.contains_key(name)
    }

    fn qmatmul(&mut self, name: &str, dev: &Device) -> Result<QMatMul> {
        let qt = self
            .content
            .tensor(&mut self.reader, name, dev)
            .with_context(|| format!("load qtensor {name}"))?;
        QMatMul::from_qtensor(qt).with_context(|| format!("QMatMul::from_qtensor {name}"))
    }

    fn tensor(&mut self, name: &str, dev: &Device, dtype: DType) -> Result<Tensor> {
        let qt = self
            .content
            .tensor(&mut self.reader, name, dev)
            .with_context(|| format!("load tensor {name}"))?;
        let t = qt.dequantize(dev).with_context(|| format!("dequantize {name}"))?;
        if t.dtype() == dtype {
            Ok(t)
        } else {
            Ok(t.to_dtype(dtype)?)
        }
    }
}

fn rms_norm_whole_dim(x: &Tensor, w: &Tensor, eps: f64) -> Result<Tensor> {
    let orig_dtype = x.dtype();
    let xf = x.to_dtype(DType::F32)?;
    let wf = w.to_dtype(DType::F32)?;
    let mean_sq = xf.sqr()?.mean_keepdim(D::Minus1)?;
    let inv = (mean_sq + eps)?.sqrt()?.recip()?;
    let y = xf.broadcast_mul(&inv)?.broadcast_mul(&wf)?;
    if y.dtype() == orig_dtype {
        Ok(y)
    } else {
        Ok(y.to_dtype(orig_dtype)?)
    }
}

fn layer_norm_no_affine(x: &Tensor, eps: f64) -> Result<Tensor> {
    let orig_dtype = x.dtype();
    let xf = x.to_dtype(DType::F32)?;
    let mean = xf.mean_keepdim(D::Minus1)?;
    let centered = xf.broadcast_sub(&mean)?;
    let var = centered.sqr()?.mean_keepdim(D::Minus1)?;
    let inv = (var + eps)?.sqrt()?.recip()?;
    let y = centered.broadcast_mul(&inv)?;
    if y.dtype() == orig_dtype {
        Ok(y)
    } else {
        Ok(y.to_dtype(orig_dtype)?)
    }
}

fn layer_norm_affine(x: &Tensor, w: &Tensor, b: &Tensor, eps: f64) -> Result<Tensor> {
    let norm = layer_norm_no_affine(x, eps)?.to_dtype(DType::F32)?;
    let y = norm
        .broadcast_mul(&w.to_dtype(DType::F32)?)?
        .broadcast_add(&b.to_dtype(DType::F32)?)?;
    Ok(y.to_dtype(x.dtype())?)
}

fn linear_q(qmm: &QMatMul, bias: Option<&Tensor>, x: &Tensor) -> Result<Tensor> {
    let y = qmm.forward_exact(x)?;
    if let Some(b) = bias {
        let bf = if b.dtype() == y.dtype() {
            b.clone()
        } else {
            b.to_dtype(y.dtype())?
        };
        Ok(y.broadcast_add(&bf)?)
    } else {
        Ok(y)
    }
}

fn linear_dense(w: &Tensor, bias: Option<&Tensor>, x: &Tensor) -> Result<Tensor> {
    let dims = x.dims();
    let k = *dims.last().context("linear_dense rank")?;
    let rows: usize = dims[..dims.len() - 1].iter().product();
    let flat = x.reshape((rows, k))?;
    let wt = w.t()?;
    let out = flat.matmul(&wt)?;
    let out_dim = w.dims()[0];
    let mut dst_dims = dims[..dims.len() - 1].to_vec();
    dst_dims.push(out_dim);
    let y = out.reshape(dst_dims)?;
    if let Some(b) = bias {
        Ok(y.broadcast_add(b)?)
    } else {
        Ok(y)
    }
}

/// Applies interleaved 3D-M RoPE to `[B=1, S, H, D]` using `cos, sin` `[1, S, 1, D/2]`.
fn apply_3d_rope(x: &Tensor, cos_t: &Tensor, sin_t: &Tensor) -> Result<Tensor> {
    let (b, s, h, d) = x.dims4()?;
    let orig = x.dtype();
    let xf = x.to_dtype(DType::F32)?;
    let pairs = xf.reshape((b, s, h, d / 2, 2))?;
    let x0 = pairs.narrow(D::Minus1, 0, 1)?.squeeze(D::Minus1)?;
    let x1 = pairs.narrow(D::Minus1, 1, 1)?.squeeze(D::Minus1)?;
    let y0 = (x0.broadcast_mul(cos_t)? - x1.broadcast_mul(sin_t)?)?;
    let y1 = (x1.broadcast_mul(cos_t)? + x0.broadcast_mul(sin_t)?)?;
    let stacked = Tensor::stack(&[y0, y1], D::Minus1)?;
    let out = stacked.reshape((b, s, h, d))?;
    if orig == DType::F32 {
        Ok(out)
    } else {
        Ok(out.to_dtype(orig)?)
    }
}

/// Query-tiled multi-head scaled dot-product attention (`head_grp = 4`, `q_tile = 512`),
/// capping peak score VRAM at `<= 170 MiB` even at `L4 (S = 14,040)` so RX 6600 never OOMs.
fn chunked_sdpa(
    q: &Tensor,
    k: &Tensor,
    v: &Tensor,
    num_heads: usize,
    head_dim: usize,
) -> Result<Tensor> {
    let orig = q.dtype();
    let (_, s_q, _, _) = q.dims4()?;
    let scale = 1.0 / (head_dim as f64).sqrt();
    let q_t = q.transpose(1, 2)?.contiguous()?; // [1, H, S_q, D]
    let k_t = k.transpose(1, 2)?.contiguous()?; // [1, H, S_k, D]
    let v_t = v.transpose(1, 2)?.contiguous()?; // [1, H, S_k, D]

    let head_grp = 4usize.min(num_heads).max(1);
    let q_tile = 512usize;
    let mut h_chunks = Vec::with_capacity(num_heads.div_ceil(head_grp));

    let mut h0 = 0usize;
    while h0 < num_heads {
        let hlen = head_grp.min(num_heads - h0);
        let qh = q_t.narrow(1, h0, hlen)?;
        let kg = k_t.narrow(1, h0, hlen)?.transpose(2, 3)?.contiguous()?;
        let vg = v_t.narrow(1, h0, hlen)?.contiguous()?;
        if s_q <= q_tile {
            let scores = (qh.contiguous()?.matmul(&kg)? * scale)?;
            let probs = candle_nn::ops::softmax_last_dim(&scores.to_dtype(DType::F32)?)?
                .to_dtype(vg.dtype())?;
            h_chunks.push(probs.matmul(&vg)?);
        } else {
            let mut q_chunks = Vec::with_capacity(s_q.div_ceil(q_tile));
            let mut q0 = 0usize;
            while q0 < s_q {
                let qlen = q_tile.min(s_q - q0);
                let qg = qh.narrow(2, q0, qlen)?.contiguous()?;
                let scores = (qg.matmul(&kg)? * scale)?;
                let probs = candle_nn::ops::softmax_last_dim(&scores.to_dtype(DType::F32)?)?
                    .to_dtype(vg.dtype())?;
                q_chunks.push(probs.matmul(&vg)?);
                q0 += qlen;
            }
            h_chunks.push(Tensor::cat(&q_chunks, 2)?);
        }
        h0 += hlen;
    }
    let out = Tensor::cat(&h_chunks, 1)?.transpose(1, 2)?.contiguous()?;
    if out.dtype() == orig {
        Ok(out)
    } else {
        Ok(out.to_dtype(orig)?)
    }
}

struct BlockWeights {
    sa_q: QMatMul,
    sa_qb: Tensor,
    sa_k: QMatMul,
    sa_kb: Tensor,
    sa_v: QMatMul,
    sa_vb: Tensor,
    sa_o: QMatMul,
    sa_ob: Tensor,
    sa_nq: Tensor,
    sa_nk: Tensor,
    ca_q: QMatMul,
    ca_qb: Tensor,
    ca_k: QMatMul,
    ca_kb: Tensor,
    ca_v: QMatMul,
    ca_vb: Tensor,
    ca_o: QMatMul,
    ca_ob: Tensor,
    ca_nq: Tensor,
    ca_nk: Tensor,
    norm3_w: Tensor,
    norm3_b: Tensor,
    ffn0: QMatMul,
    ffn0_b: Tensor,
    ffn2: QMatMul,
    ffn2_b: Tensor,
    modulation: Tensor,
    before_proj: Option<(QMatMul, Tensor)>,
    after_proj: Option<(QMatMul, Tensor)>,
}

impl BlockWeights {
    fn load(gguf: &mut GgufReader, prefix: &str, dev: &Device, dtype: DType) -> Result<Self> {
        let t = |g: &mut GgufReader, s: &str, dt: DType| g.tensor(&format!("{prefix}.{s}"), dev, dt);
        let qm = |g: &mut GgufReader, s: &str| g.qmatmul(&format!("{prefix}.{s}"), dev);
        let before_key = format!("{prefix}.before_proj.weight");
        let after_key = format!("{prefix}.after_proj.weight");
        let before_proj = if gguf.has(&before_key) {
            Some((qm(gguf, "before_proj.weight")?, t(gguf, "before_proj.bias", dtype)?))
        } else {
            None
        };
        let after_proj = if gguf.has(&after_key) {
            Some((qm(gguf, "after_proj.weight")?, t(gguf, "after_proj.bias", dtype)?))
        } else {
            None
        };
        Ok(Self {
            sa_q: qm(gguf, "self_attn.q.weight")?,
            sa_qb: t(gguf, "self_attn.q.bias", dtype)?,
            sa_k: qm(gguf, "self_attn.k.weight")?,
            sa_kb: t(gguf, "self_attn.k.bias", dtype)?,
            sa_v: qm(gguf, "self_attn.v.weight")?,
            sa_vb: t(gguf, "self_attn.v.bias", dtype)?,
            sa_o: qm(gguf, "self_attn.o.weight")?,
            sa_ob: t(gguf, "self_attn.o.bias", dtype)?,
            sa_nq: t(gguf, "self_attn.norm_q.weight", DType::F32)?,
            sa_nk: t(gguf, "self_attn.norm_k.weight", DType::F32)?,
            ca_q: qm(gguf, "cross_attn.q.weight")?,
            ca_qb: t(gguf, "cross_attn.q.bias", dtype)?,
            ca_k: qm(gguf, "cross_attn.k.weight")?,
            ca_kb: t(gguf, "cross_attn.k.bias", dtype)?,
            ca_v: qm(gguf, "cross_attn.v.weight")?,
            ca_vb: t(gguf, "cross_attn.v.bias", dtype)?,
            ca_o: qm(gguf, "cross_attn.o.weight")?,
            ca_ob: t(gguf, "cross_attn.o.bias", dtype)?,
            ca_nq: t(gguf, "cross_attn.norm_q.weight", DType::F32)?,
            ca_nk: t(gguf, "cross_attn.norm_k.weight", DType::F32)?,
            norm3_w: t(gguf, "norm3.weight", DType::F32)?,
            norm3_b: t(gguf, "norm3.bias", DType::F32)?,
            ffn0: qm(gguf, "ffn.0.weight")?,
            ffn0_b: t(gguf, "ffn.0.bias", dtype)?,
            ffn2: qm(gguf, "ffn.2.weight")?,
            ffn2_b: t(gguf, "ffn.2.bias", dtype)?,
            modulation: t(gguf, "modulation", DType::F32)?,
            before_proj,
            after_proj,
        })
    }

    fn forward_clip(
        &self,
        x: &Tensor,
        context: &Tensor,
        t_mod6: &Tensor,
        cos_t: &Tensor,
        sin_t: &Tensor,
        dims: &ModelDims,
    ) -> Result<Tensor> {
        let (_, seq_len, _) = x.dims3()?;
        let act_dt = x.dtype();
        let mod6 = self.modulation.broadcast_add(&t_mod6.to_dtype(DType::F32)?)?;
        let slice_m = |idx: usize| -> Result<Tensor> {
            Ok(mod6.narrow(1, idx, 1)?.to_dtype(act_dt)?)
        };
        let shift_msa = slice_m(0)?;
        let scale_msa = slice_m(1)?;
        let gate_msa = slice_m(2)?;
        let shift_mlp = slice_m(3)?;
        let scale_mlp = slice_m(4)?;
        let gate_mlp = slice_m(5)?;

        let ones = Tensor::ones((1, 1, dims.dim), act_dt, x.device())?;
        let norm_x = layer_norm_no_affine(x, 1e-6)?;
        let s_msa = ones.broadcast_add(&scale_msa)?;
        let h_sa = norm_x.broadcast_mul(&s_msa)?.broadcast_add(&shift_msa)?;
        let q = rms_norm_whole_dim(&linear_q(&self.sa_q, Some(&self.sa_qb), &h_sa)?, &self.sa_nq, 1e-6)?
            .reshape((1, seq_len, dims.num_heads, dims.head_dim))?;
        let k = rms_norm_whole_dim(&linear_q(&self.sa_k, Some(&self.sa_kb), &h_sa)?, &self.sa_nk, 1e-6)?
            .reshape((1, seq_len, dims.num_heads, dims.head_dim))?;
        let v = linear_q(&self.sa_v, Some(&self.sa_vb), &h_sa)?
            .reshape((1, seq_len, dims.num_heads, dims.head_dim))?;

        let qr = apply_3d_rope(&q, cos_t, sin_t)?;
        let kr = apply_3d_rope(&k, cos_t, sin_t)?;
        let sa_ctx = chunked_sdpa(&qr, &kr, &v, dims.num_heads, dims.head_dim)?
            .reshape((1, seq_len, dims.dim))?;
        let sa_out = linear_q(&self.sa_o, Some(&self.sa_ob), &sa_ctx)?;
        let x = (x + sa_out.broadcast_mul(&gate_msa)?)?;

        let (_, ctx_len, _) = context.dims3()?;
        let x_n3 = layer_norm_affine(&x, &self.norm3_w, &self.norm3_b, 1e-6)?;
        let cq = rms_norm_whole_dim(&linear_q(&self.ca_q, Some(&self.ca_qb), &x_n3)?, &self.ca_nq, 1e-6)?
            .reshape((1, seq_len, dims.num_heads, dims.head_dim))?;
        let ck = rms_norm_whole_dim(&linear_q(&self.ca_k, Some(&self.ca_kb), context)?, &self.ca_nk, 1e-6)?
            .reshape((1, ctx_len, dims.num_heads, dims.head_dim))?;
        let cv = linear_q(&self.ca_v, Some(&self.ca_vb), context)?
            .reshape((1, ctx_len, dims.num_heads, dims.head_dim))?;
        let ca_ctx = chunked_sdpa(&cq, &ck, &cv, dims.num_heads, dims.head_dim)?
            .reshape((1, seq_len, dims.dim))?;
        let x = (&x + linear_q(&self.ca_o, Some(&self.ca_ob), &ca_ctx)?)?;

        let s_mlp = ones.broadcast_add(&scale_mlp)?;
        let h_mlp = layer_norm_no_affine(&x, 1e-6)?
            .broadcast_mul(&s_mlp)?
            .broadcast_add(&shift_mlp)?;
        let up = linear_q(&self.ffn0, Some(&self.ffn0_b), &h_mlp)?;
        let act = up.gelu()?;
        let ffn_out = linear_q(&self.ffn2, Some(&self.ffn2_b), &act)?;
        Ok((x + ffn_out.broadcast_mul(&gate_mlp)?)?)
    }
}

fn sinusoidal_timestep_embed(t_val: f32, half_dim: usize, dev: &Device, dtype: DType) -> Result<Tensor> {
    let mut vals = vec![0.0f32; half_dim * 2];
    let log_scale = -(10000.0f64.ln()) / (half_dim.max(1) as f64);
    for i in 0..half_dim {
        let freq = (log_scale * (i as f64)).exp();
        let arg = (t_val as f64) * freq;
        vals[i] = arg.cos() as f32;
        vals[half_dim + i] = arg.sin() as f32;
    }
    let t = Tensor::from_vec(vals, (1, half_dim * 2), dev)?;
    Ok(if dtype == DType::F32 { t } else { t.to_dtype(dtype)? })
}

fn patchify_1x2x2(latent: &[f32], c: usize, t: usize, h: usize, w: usize) -> Vec<f32> {
    let hp = h / 2;
    let wp = w / 2;
    let tokens = t * hp * wp;
    let mut out = vec![0.0f32; tokens * c * 4];
    for ti in 0..t {
        for hi in 0..hp {
            for wi in 0..wp {
                let tok = (ti * hp + hi) * wp + wi;
                let dst = &mut out[tok * c * 4..(tok + 1) * c * 4];
                for ch in 0..c {
                    let mut k = 0;
                    for dh in 0..2 {
                        for dw in 0..2 {
                            let src_idx = (((ch * t + ti) * h + (hi * 2 + dh)) * w) + (wi * 2 + dw);
                            dst[ch * 4 + k] = latent[src_idx];
                            k += 1;
                        }
                    }
                }
            }
        }
    }
    out
}

fn unpatchify_1x2x2(tokens_flat: &[f32], c: usize, t: usize, h: usize, w: usize) -> Vec<f32> {
    let hp = h / 2;
    let wp = w / 2;
    let mut out = vec![0.0f32; c * t * h * w];
    for ti in 0..t {
        for hi in 0..hp {
            for wi in 0..wp {
                let tok = (ti * hp + hi) * wp + wi;
                let src = &tokens_flat[tok * c * 4..(tok + 1) * c * 4];
                for ch in 0..c {
                    let mut k = 0;
                    for dh in 0..2 {
                        for dw in 0..2 {
                            let dst_idx = (((ch * t + ti) * h + (hi * 2 + dh)) * w) + (wi * 2 + dw);
                            out[dst_idx] = src[ch * 4 + k];
                            k += 1;
                        }
                    }
                }
            }
        }
    }
    out
}

fn build_vace_96ch_latent(
    inactive_16: &[f32],
    reactive_16: &[f32],
    mask_1: &[f32],
    t: usize,
    h: usize,
    w: usize,
) -> Vec<f32> {
    let spatial = t * h * w;
    let mut out = vec![0.0f32; 96 * spatial];
    out[..16 * spatial].copy_from_slice(inactive_16);
    out[16 * spatial..32 * spatial].copy_from_slice(reactive_16);
    for ch in 32..96 {
        out[ch * spatial..(ch + 1) * spatial].copy_from_slice(mask_1);
    }
    out
}

struct ClipInputs {
    x_init: Vec<f32>,
    vace_inactive: Vec<f32>,
    vace_reactive: Vec<f32>,
    vace_mask: Vec<f32>,
    zone_mask: Vec<u8>,
    text_cond: Vec<f32>,
}

/// Computes exact 1-patch boundary ring (`zone = 2`), hand/limb ROI (`zone = 3`), and face ROI (`zone = 4`)
/// over patch grid `[pt, ph, pw]` for 5-zone weighted supervision (`[0.15, 1.25, 2.50, 4.00, 5.00]`).
fn build_zone_mask_patches(
    vace_mask: &[f32],
    face_boxes: &[(usize, f32, f32, f32)], // (t, cy, cx, r2)
    hand_boxes: &[(usize, f32, f32, f32)], // (t, cy, cx, r2)
    lat_t: usize,
    lat_h: usize,
    lat_w: usize,
) -> Vec<u8> {
    let (pt, ph, pw) = (lat_t, lat_h / 2, lat_w / 2);
    let mut fc_patch = vec![false; pt * ph * pw];
    let mut zones = vec![0u8; pt * ph * pw];
    for t in 0..pt {
        for hi in 0..ph {
            for wi in 0..pw {
                let mut m_sum = 0.0f32;
                for dh in 0..2 {
                    for dw in 0..2 {
                        m_sum += vace_mask[(t * lat_h + hi * 2 + dh) * lat_w + wi * 2 + dw];
                    }
                }
                let idx = (t * ph + hi) * pw + wi;
                if m_sum >= 0.5 {
                    fc_patch[idx] = true;
                    zones[idx] = 1;
                }
            }
        }
    }

    // 1-patch boundary ring ∂M around F_c vs F_k
    for t in 0..pt {
        for hi in 0..ph {
            for wi in 0..pw {
                let idx = (t * ph + hi) * pw + wi;
                let cur = fc_patch[idx];
                let mut diff_nb = false;
                if t > 0 && fc_patch[((t - 1) * ph + hi) * pw + wi] != cur {
                    diff_nb = true;
                }
                if t + 1 < pt && fc_patch[((t + 1) * ph + hi) * pw + wi] != cur {
                    diff_nb = true;
                }
                if hi > 0 && fc_patch[(t * ph + hi - 1) * pw + wi] != cur {
                    diff_nb = true;
                }
                if hi + 1 < ph && fc_patch[(t * ph + hi + 1) * pw + wi] != cur {
                    diff_nb = true;
                }
                if wi > 0 && fc_patch[(t * ph + hi) * pw + wi - 1] != cur {
                    diff_nb = true;
                }
                if wi + 1 < pw && fc_patch[(t * ph + hi) * pw + wi + 1] != cur {
                    diff_nb = true;
                }
                if diff_nb {
                    zones[idx] = 2;
                }
            }
        }
    }

    // Hands & foreshortened limbs -> zone 3
    for &(ht, cy, cx, r2) in hand_boxes {
        if ht >= pt {
            continue;
        }
        for hi in 0..ph {
            let fy = (hi as f32 + 0.5) / (ph.max(1) as f32);
            for wi in 0..pw {
                let fx = (wi as f32 + 0.5) / (pw.max(1) as f32);
                if (fx - cx).powi(2) + (fy - cy).powi(2) <= r2 {
                    let idx = (ht * ph + hi) * pw + wi;
                    zones[idx] = zones[idx].max(3);
                }
            }
        }
    }

    // Face / gaze / viseme ROI -> zone 4
    for &(ft, cy, cx, r2) in face_boxes {
        if ft >= pt {
            continue;
        }
        for hi in 0..ph {
            let fy = (hi as f32 + 0.5) / (ph.max(1) as f32);
            for wi in 0..pw {
                let fx = (wi as f32 + 0.5) / (pw.max(1) as f32);
                if (fx - cx).powi(2) + (fy - cy).powi(2) <= r2 {
                    let idx = (ft * ph + hi) * pw + wi;
                    zones[idx] = 4;
                }
            }
        }
    }
    zones
}

fn generate_tier_clip(clip_idx: usize, tier: TierKind, expert: ExpertSchedule, dims: &ModelDims) -> ClipInputs {
    let sp = dims.lat_t * dims.lat_h * dims.lat_w;
    let lat_n = dims.lat_c * sp;
    let mut x_init = vec![0.0f32; lat_n];
    let mut vace_inactive = vec![0.0f32; lat_n];
    let mut vace_reactive = vec![0.0f32; lat_n];
    let mut vace_mask = vec![0.0f32; sp];
    let mut robot_mask = vec![false; sp];

    let mut face_boxes = Vec::new();
    let mut hand_boxes = Vec::new();
    let ci_f = clip_idx as f32;

    for t in 0..dims.lat_t {
        let tf = (t as f32) / (dims.lat_t.max(1) as f32);
        let phase = (ci_f * 0.37 + (t as f32) * 0.45).sin();

        match tier {
            TierKind::L1a => {
                // Non-rigid follow-through inertia + LayerAnimate 20/40/40 signal flavor
                let cx = 0.50 + 0.14 * phase;
                let cy = 0.50 + 0.08 * (tf * 3.14).cos();
                face_boxes.push((t, 0.24 + 0.03 * phase, cx, 0.012));
                hand_boxes.push((t, 0.48 + 0.08 * phase, cx - 0.14, 0.008));
                hand_boxes.push((t, 0.48 - 0.08 * phase, cx + 0.14, 0.008));
                for h in 0..dims.lat_h {
                    let fy = (h as f32) / (dims.lat_h.max(1) as f32);
                    for w in 0..dims.lat_w {
                        let fx = (w as f32) / (dims.lat_w.max(1) as f32);
                        let dx = fx - cx;
                        let dy = fy - cy;
                        // Trailing skirt/cape follow-through lags upper torso after bone stop
                        let cape = (dx - 0.10 * phase * (fy - 0.3).max(0.0)).powi(2) * 1.4 + dy * dy;
                        let active = cape < 0.055;
                        vace_mask[(t * dims.lat_h + h) * dims.lat_w + w] = if active { 1.0 } else { 0.0 };
                    }
                }
            }
            TierKind::L3 => {
                // Rigid Rust robot column in F_k (M=0) crossing 1-2 non-rigid Haring dancers in F_c (M=1)
                let rob_x = 0.48 - 0.18 * (ci_f * 0.23 + tf * 2.2).sin();
                let d1_x = 0.35 + 0.22 * (ci_f * 0.31 + tf * 2.5).sin();
                face_boxes.push((t, 0.26, d1_x, 0.010));
                hand_boxes.push((t, 0.48, d1_x + 0.10, 0.006));
                for h in 0..dims.lat_h {
                    let fy = (h as f32) / (dims.lat_h.max(1) as f32);
                    for w in 0..dims.lat_w {
                        let fx = (w as f32) / (dims.lat_w.max(1) as f32);
                        let is_robot = (fx - rob_x).abs() < 0.075 && (0.20..=0.88).contains(&fy);
                        let is_char = ((fx - d1_x).powi(2) + (fy - 0.52).powi(2)) < 0.042;
                        let idx = (t * dims.lat_h + h) * dims.lat_w + w;
                        robot_mask[idx] = is_robot;
                        vace_mask[idx] = if is_char && !is_robot { 1.0 } else { 0.0 };
                    }
                }
            }
            TierKind::L1b => {
                // Foreshortened reaching limbs + confidence-gated hand visibility (3/4 visible)
                let hand_visible = (clip_idx % 4) != 3;
                let reach_x = 0.52 + 0.15 * (ci_f * 0.29 + tf * 2.4).cos();
                let reach_y = 0.46 + 0.10 * phase;
                face_boxes.push((t, 0.24, 0.48, 0.009));
                if hand_visible {
                    hand_boxes.push((t, reach_y, reach_x, 0.014));
                }
                for h in 0..dims.lat_h {
                    let fy = (h as f32) / (dims.lat_h.max(1) as f32);
                    for w in 0..dims.lat_w {
                        let fx = (w as f32) / (dims.lat_w.max(1) as f32);
                        let body = (fx - 0.48).powi(2) + (fy - 0.50).powi(2) < 0.045;
                        let limb = (fx - reach_x).powi(2) + (fy - reach_y).powi(2) < 0.022;
                        vace_mask[(t * dims.lat_h + h) * dims.lat_w + w] = if body || limb { 1.0 } else { 0.0 };
                    }
                }
            }
            TierKind::L2 => {
                // 480x480 upper-body / face close-up: t=0 frozen reference identity sheet r1 (M=0),
                // t>=1 ~225 face tokens/slice with dynamic yaw > 75 deg landmark masking.
                let extreme_yaw = (clip_idx % 6) == 5 && (t >= 3 && t <= 5);
                if t > 0 && !extreme_yaw {
                    face_boxes.push((t, 0.48 + 0.03 * phase, 0.50 + 0.03 * phase, 0.078));
                }
                for h in 0..dims.lat_h {
                    let fy = (h as f32) / (dims.lat_h.max(1) as f32);
                    for w in 0..dims.lat_w {
                        let fx = (w as f32) / (dims.lat_w.max(1) as f32);
                        let active = if t == 0 {
                            false // Ref identity sheet r1 frozen in F_k
                        } else {
                            let r2 = (fx - (0.50 + 0.03 * phase)).powi(2) + (fy - 0.50).powi(2);
                            r2 < 0.14
                        };
                        vace_mask[(t * dims.lat_h + h) * dims.lat_w + w] = if active { 1.0 } else { 0.0 };
                    }
                }
            }
            TierKind::L4 => {
                // Post-hoc partial re-edit (clip_idx % 4):
                // 0: local face expression inpaint, 1: single-arm pose edit, 2: appearance swap, 3: timeline bridge
                // Mask perturbation (clip_idx % 10): 0..2 tight, 3..6 dilated, 7..9 3D bbox
                let scenario = clip_idx % 4;
                let perturb = clip_idx % 10;
                let pad = if perturb <= 2 { 0.0 } else if perturb <= 6 { 0.035 } else { 0.055 };
                if scenario == 0 {
                    face_boxes.push((t, 0.25, 0.50, 0.015));
                } else if scenario == 1 {
                    hand_boxes.push((t, 0.46 + 0.06 * phase, 0.64, 0.014));
                } else {
                    face_boxes.push((t, 0.25, 0.50, 0.010));
                    hand_boxes.push((t, 0.48, 0.62, 0.008));
                }
                let bridge_frozen = scenario == 3 && (t == 0 || t + 1 == dims.lat_t);
                for h in 0..dims.lat_h {
                    let fy = (h as f32) / (dims.lat_h.max(1) as f32);
                    for w in 0..dims.lat_w {
                        let fx = (w as f32) / (dims.lat_w.max(1) as f32);
                        let active = if bridge_frozen {
                            false
                        } else if scenario == 0 {
                            let r = if perturb >= 7 {
                                (fx - 0.50).abs().max((fy - 0.25).abs()) < (0.09 + pad * 0.5)
                            } else {
                                ((fx - 0.50).powi(2) + (fy - 0.25).powi(2)) < (0.015 + pad * 0.4)
                            };
                            r
                        } else if scenario == 1 {
                            (fx - 0.64).abs() < (0.08 + pad) && (fy - 0.46).abs() < (0.14 + pad)
                        } else {
                            ((fx - 0.50).powi(2) + (fy - 0.52).powi(2)) < (0.045 + pad)
                        };
                        vace_mask[(t * dims.lat_h + h) * dims.lat_w + w] = if active { 1.0 } else { 0.0 };
                    }
                }
            }
        }
    }

    let (sigma1, _) = expert.sigmas();
    let flavor = clip_idx % 5;
    let id_slot_bias = ((clip_idx * 3 + 1) % 8) as f32 * 0.03;

    for i in (0..lat_n).step_by(4) {
        let r = philox4x32_10_normal([(i / 4) as u32, clip_idx as u32, 0xA14B, tier as u32 + 1], [0xDEAD, 0xBEEF]);
        for j in 0..4.min(lat_n - i) {
            let sp_idx = (i + j) % sp;
            let m = vace_mask[sp_idx];
            let rob = robot_mask[sp_idx];
            let sig_bg = if rob {
                // Crisp Rust mechanical structure anchored inside F_k
                0.35 * (((i + j) as f32) * 0.041).cos()
            } else {
                0.22 * (((i + j + clip_idx) as f32) * 0.013).sin()
            };
            let control_mod = if tier == TierKind::L1a && flavor == 0 {
                0.75
            } else if tier == TierKind::L1a && flavor <= 2 {
                0.92
            } else {
                1.0
            };
            let sig_fg = 0.42 * control_mod * ((((i + j + clip_idx * 7) as f32) * 0.029) + id_slot_bias).cos();
            vace_inactive[i + j] = (1.0 - m) * sig_bg;
            vace_reactive[i + j] = m * sig_fg;
            let clean0 = vace_inactive[i + j] + vace_reactive[i + j];
            x_init[i + j] = (1.0 - sigma1) * clean0 + sigma1 * r[j];
        }
    }

    let zone_mask = build_zone_mask_patches(
        &vace_mask,
        &face_boxes,
        &hand_boxes,
        dims.lat_t,
        dims.lat_h,
        dims.lat_w,
    );

    let mut text_cond = vec![0.0f32; dims.text_len * dims.text_in_dim];
    for t in 0..dims.text_len {
        for d in 0..dims.text_in_dim {
            let ang = ((clip_idx + 1) as f32) * 0.11
                + (tier as usize as f32) * 0.71
                + (t as f32) * 0.23
                + (d as f32) * 0.017;
            text_cond[t * dims.text_in_dim + d] = ang.sin() * 0.15;
        }
    }

    ClipInputs {
        x_init,
        vace_inactive,
        vace_reactive,
        vace_mask,
        zone_mask,
        text_cond,
    }
}

fn write_safetensors_file(path: &Path, tensors: Vec<(&str, &str, Vec<usize>, Vec<u8>)>) -> Result<()> {
    if let Some(p) = path.parent() {
        if !p.as_os_str().is_empty() {
            std::fs::create_dir_all(p)?;
        }
    }
    let mut header = serde_json::Map::new();
    let mut offset = 0usize;
    for (name, dtype, shape, bytes) in &tensors {
        let end = offset + bytes.len();
        header.insert(
            (*name).to_string(),
            serde_json::json!({
                "dtype": dtype,
                "shape": shape,
                "data_offsets": [offset, end],
            }),
        );
        offset = end;
    }
    let mut header_bytes = serde_json::to_vec(&serde_json::Value::Object(header))?;
    while header_bytes.len() % 8 != 0 {
        header_bytes.push(b' ');
    }
    let mut w = BufWriter::with_capacity(4 << 20, File::create(path)?);
    w.write_all(&(header_bytes.len() as u64).to_le_bytes())?;
    w.write_all(&header_bytes)?;
    for (_, _, _, bytes) in tensors {
        w.write_all(&bytes)?;
    }
    w.flush()?;
    Ok(())
}

fn read_st_f32(st: &SafeTensors, name: &str) -> Result<Vec<f32>> {
    let view = st.tensor(name).with_context(|| format!("missing tensor {name}"))?;
    let data = view.data();
    match view.dtype() {
        StDtype::F32 => Ok(data
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect()),
        StDtype::BF16 => Ok(data
            .chunks_exact(2)
            .map(|c| bf16::from_bits(u16::from_le_bytes([c[0], c[1]])).to_f32())
            .collect()),
        StDtype::F16 => Ok(data
            .chunks_exact(2)
            .map(|c| f16::from_bits(u16::from_le_bytes([c[0], c[1]])).to_f32())
            .collect()),
        other => bail!("{name}: unsupported float dtype {other:?}"),
    }
}

fn f32_vec_to_le_bytes(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for &x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

fn f32_vec_to_bf16_le_bytes(v: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 2);
    for &x in v {
        out.extend_from_slice(&bf16::from_f32(x).to_bits().to_le_bytes());
    }
    out
}

fn i32_vec_to_le_bytes(v: &[i32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(v.len() * 4);
    for &x in v {
        out.extend_from_slice(&x.to_le_bytes());
    }
    out
}

fn sha256_file(path: &Path) -> Result<(String, u64)> {
    let mut f = File::open(path)?;
    let sz = f.metadata()?.len();
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 4 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    let hex = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok((hex, sz))
}

fn rms_and_finite(v: &[f32]) -> (f64, bool) {
    let mut sum_sq = 0.0f64;
    let mut finite = true;
    for &x in v {
        if !x.is_finite() {
            finite = false;
        } else {
            sum_sq += (x as f64) * (x as f64);
        }
    }
    ((sum_sq / (v.len().max(1) as f64)).sqrt(), finite)
}

struct TopGlobals {
    patch_w: Tensor,
    patch_b: Tensor,
    vace_patch_w: Tensor,
    vace_patch_b: Tensor,
    text0_w: QMatMul,
    text0_b: Tensor,
    text2_w: QMatMul,
    text2_b: Tensor,
    time0_w: QMatMul,
    time0_b: Tensor,
    time2_w: QMatMul,
    time2_b: Tensor,
    time_proj_w: QMatMul,
    time_proj_b: Tensor,
    head_w: Tensor,
    head_b: Tensor,
    head_mod: Tensor,
}

impl TopGlobals {
    fn load(gguf: &mut GgufReader, dims: &ModelDims, dev: &Device, dtype: DType) -> Result<Self> {
        let patch_w = gguf
            .tensor("patch_embedding.weight", dev, dtype)?
            .reshape((dims.dim, dims.lat_c * 4))?;
        let vace_patch_w = gguf
            .tensor("vace_patch_embedding.weight", dev, dtype)?
            .reshape((dims.dim, 96 * 4))?;
        let head_w = gguf
            .tensor("head.head.weight", dev, dtype)?
            .reshape((64, dims.dim))?;
        Ok(Self {
            patch_w,
            patch_b: gguf.tensor("patch_embedding.bias", dev, dtype)?,
            vace_patch_w,
            vace_patch_b: gguf.tensor("vace_patch_embedding.bias", dev, dtype)?,
            text0_w: gguf.qmatmul("text_embedding.0.weight", dev)?,
            text0_b: gguf.tensor("text_embedding.0.bias", dev, dtype)?,
            text2_w: gguf.qmatmul("text_embedding.2.weight", dev)?,
            text2_b: gguf.tensor("text_embedding.2.bias", dev, dtype)?,
            time0_w: gguf.qmatmul("time_embedding.0.weight", dev)?,
            time0_b: gguf.tensor("time_embedding.0.bias", dev, dtype)?,
            time2_w: gguf.qmatmul("time_embedding.2.weight", dev)?,
            time2_b: gguf.tensor("time_embedding.2.bias", dev, dtype)?,
            time_proj_w: gguf.qmatmul("time_projection.1.weight", dev)?,
            time_proj_b: gguf.tensor("time_projection.1.bias", dev, dtype)?,
            head_w,
            head_b: gguf.tensor("head.head.bias", dev, dtype)?,
            head_mod: gguf.tensor("head.modulation", dev, DType::F32)?,
        })
    }
}

struct ClipStepData<'a> {
    x_latent: &'a [f32],
    vace_inactive: &'a [f32],
    vace_reactive: &'a [f32],
    vace_mask: &'a [f32],
    text_cond: &'a [f32],
    tok_indices: Option<&'a [usize]>,
}

/// Executes 1 streaming block-outer pass over a wave, returning either full unpatchified
/// velocities (`stop_dit == dims.dit_blocks`) or `blocks.stop_dit` hidden states + hint tail.
#[allow(clippy::too_many_arguments)]
fn run_wave_blocks(
    gguf: &mut GgufReader,
    globals: &TopGlobals,
    dims: &ModelDims,
    dev: &Device,
    act_dtype: DType,
    cos_full: &Tensor, // [1, S_full, 1, 64]
    sin_full: &Tensor,
    wave_items: &[ClipStepData<'_>],
    timestep_1000: f32,
    stop_dit: usize,
) -> Result<(Vec<Vec<f32>>, Vec<Vec<f32>>, Vec<Tensor>, Tensor, Tensor)> {
    let b_sz = wave_items.len();
    let seq_full = dims.num_tokens();
    let (pt, ph, pw) = dims.token_grid();

    let t_raw = sinusoidal_timestep_embed(timestep_1000, 128, dev, act_dtype)?;
    let t_emb = linear_q(
        &globals.time2_w,
        Some(&globals.time2_b),
        &linear_q(&globals.time0_w, Some(&globals.time0_b), &t_raw)?.silu()?,
    )?;
    let t_mod6 = linear_q(&globals.time_proj_w, Some(&globals.time_proj_b), &t_emb.silu()?)?
        .reshape((1, 6, dims.dim))?;

    let mut x_host: Vec<Tensor> = Vec::with_capacity(b_sz);
    let mut c_host: Vec<Tensor> = Vec::with_capacity(b_sz);
    let mut ctx_host: Vec<Tensor> = Vec::with_capacity(b_sz);
    let mut cos_per_clip: Vec<Tensor> = Vec::with_capacity(b_sz);
    let mut sin_per_clip: Vec<Tensor> = Vec::with_capacity(b_sz);

    for item in wave_items {
        let p_in = patchify_1x2x2(item.x_latent, dims.lat_c, dims.lat_t, dims.lat_h, dims.lat_w);
        let c96 = build_vace_96ch_latent(
            item.vace_inactive,
            item.vace_reactive,
            item.vace_mask,
            dims.lat_t,
            dims.lat_h,
            dims.lat_w,
        );
        let cp_in = patchify_1x2x2(&c96, 96, dims.lat_t, dims.lat_h, dims.lat_w);

        let (p_sel, cp_sel, k_len, cos_c, sin_c) = if let Some(idxs) = item.tok_indices {
            if idxs.len() == seq_full {
                (p_in, cp_in, seq_full, cos_full.clone(), sin_full.clone())
            } else {
                let mut ps = Vec::with_capacity(idxs.len() * dims.lat_c * 4);
                let mut cs = Vec::with_capacity(idxs.len() * 96 * 4);
                for &ti in idxs {
                    ps.extend_from_slice(&p_in[ti * 64..(ti + 1) * 64]);
                    cs.extend_from_slice(&cp_in[ti * 384..(ti + 1) * 384]);
                }
                let u_idx: Vec<u32> = idxs.iter().map(|&v| v as u32).collect();
                let idx_t = Tensor::from_vec(u_idx, (idxs.len(),), dev)?;
                let c_sub = cos_full.index_select(&idx_t, 1)?;
                let s_sub = sin_full.index_select(&idx_t, 1)?;
                (ps, cs, idxs.len(), c_sub, s_sub)
            }
        } else {
            (p_in, cp_in, seq_full, cos_full.clone(), sin_full.clone())
        };

        let p_t = Tensor::from_vec(p_sel, (1, k_len, dims.lat_c * 4), dev)?.to_dtype(act_dtype)?;
        let xp = linear_dense(&globals.patch_w, Some(&globals.patch_b), &p_t)?;

        let cp_t = Tensor::from_vec(cp_sel, (1, k_len, 96 * 4), dev)?.to_dtype(act_dtype)?;
        let cp = linear_dense(&globals.vace_patch_w, Some(&globals.vace_patch_b), &cp_t)?;

        let txt = Tensor::from_vec(
            item.text_cond.to_vec(),
            (1, dims.text_len, dims.text_in_dim),
            dev,
        )?
        .to_dtype(act_dtype)?;
        let ctx = linear_q(
            &globals.text2_w,
            Some(&globals.text2_b),
            &linear_q(&globals.text0_w, Some(&globals.text0_b), &txt)?.gelu()?,
        )?;

        x_host.push(xp.to_device(&Device::Cpu)?);
        c_host.push(cp.to_device(&Device::Cpu)?);
        ctx_host.push(ctx.to_device(&Device::Cpu)?);
        cos_per_clip.push(cos_c);
        sin_per_clip.push(sin_c);
    }

    let mut hints_host: Vec<Vec<Tensor>> = vec![Vec::with_capacity(b_sz); dims.vace_blocks];
    for v_idx in 0..dims.vace_blocks {
        let blk = BlockWeights::load(gguf, &format!("vace_blocks.{v_idx}"), dev, act_dtype)?;
        for ci in 0..b_sz {
            let mut c_cur = c_host[ci].to_device(dev)?;
            if v_idx == 0 {
                if let Some((ref bp_w, ref bp_b)) = blk.before_proj {
                    let xd = x_host[ci].to_device(dev)?;
                    c_cur = (linear_q(bp_w, Some(bp_b), &c_cur)? + xd)?;
                }
            }
            let ctx = ctx_host[ci].to_device(dev)?;
            let c_next = blk.forward_clip(&c_cur, &ctx, &t_mod6, &cos_per_clip[ci], &sin_per_clip[ci], dims)?;
            let hint = if let Some((ref ap_w, ref ap_b)) = blk.after_proj {
                linear_q(ap_w, Some(ap_b), &c_next)?
            } else {
                c_next.clone()
            };
            hints_host[v_idx].push(hint.to_device(&Device::Cpu)?);
            c_host[ci] = c_next.to_device(&Device::Cpu)?;
        }
        drop(blk);
    }
    drop(c_host);

    for b_idx in 0..stop_dit {
        let blk = BlockWeights::load(gguf, &format!("blocks.{b_idx}"), dev, act_dtype)?;
        let inject_vace = b_idx % dims.vace_stride == 0 && (b_idx / dims.vace_stride) < dims.vace_blocks;
        let v_idx = b_idx / dims.vace_stride;
        for ci in 0..b_sz {
            let xd = x_host[ci].to_device(dev)?;
            let ctx = ctx_host[ci].to_device(dev)?;
            let mut x_next = blk.forward_clip(&xd, &ctx, &t_mod6, &cos_per_clip[ci], &sin_per_clip[ci], dims)?;
            if inject_vace {
                let h = hints_host[v_idx][ci].to_device(dev)?;
                x_next = (x_next + h)?;
            }
            x_host[ci] = x_next.to_device(&Device::Cpu)?;
        }
        if inject_vace {
            hints_host[v_idx].clear();
        }
        drop(blk);
    }

    if stop_dit < dims.dit_blocks {
        let rem_vi = if stop_dit % dims.vace_stride == 0 && (stop_dit / dims.vace_stride) < dims.vace_blocks {
            Some(stop_dit / dims.vace_stride)
        } else {
            None
        };
        let mut x_out_vecs = Vec::with_capacity(b_sz);
        let mut hint_tail_vecs = Vec::with_capacity(b_sz);
        for ci in 0..b_sz {
            let xv = x_host[ci].to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()?;
            let hv = if let Some(vi) = rem_vi {
                hints_host[vi][ci].to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()?
            } else {
                vec![0.0f32; xv.len()]
            };
            x_out_vecs.push(xv);
            hint_tail_vecs.push(hv);
        }
        return Ok((
            x_out_vecs,
            hint_tail_vecs,
            ctx_host,
            t_mod6.to_device(&Device::Cpu)?.to_dtype(DType::F32)?,
            t_emb.to_device(&Device::Cpu)?.to_dtype(DType::F32)?,
        ));
    }

    let head_m = globals
        .head_mod
        .broadcast_add(&t_emb.to_dtype(DType::F32)?.reshape((1, 1, dims.dim))?)?
        .to_dtype(act_dtype)?;
    let h_shift = head_m.narrow(1, 0, 1)?;
    let h_scale = head_m.narrow(1, 1, 1)?;
    let ones = Tensor::ones((1, 1, dims.dim), act_dtype, dev)?;
    let scale_term = ones.broadcast_add(&h_scale)?;

    let mut out_vels = Vec::with_capacity(b_sz);
    for ci in 0..b_sz {
        let xd = x_host[ci].to_device(dev)?;
        let hn = layer_norm_no_affine(&xd, 1e-6)?
            .broadcast_mul(&scale_term)?
            .broadcast_add(&h_shift)?;
        let tokens_flat = linear_dense(&globals.head_w, Some(&globals.head_b), &hn)?
            .to_dtype(DType::F32)?
            .reshape((pt * ph * pw * dims.lat_c * 4,))?
            .to_vec1::<f32>()?;
        out_vels.push(unpatchify_1x2x2(&tokens_flat, dims.lat_c, dims.lat_t, dims.lat_h, dims.lat_w));
    }
    Ok((
        out_vels,
        Vec::new(),
        Vec::new(),
        Tensor::zeros((1,), DType::F32, &Device::Cpu)?,
        Tensor::zeros((1,), DType::F32, &Device::Cpu)?,
    ))
}

fn build_rope_tables(dims: &ModelDims, dev: &Device) -> Result<(Tensor, Tensor)> {
    let (pt, ph, pw) = dims.token_grid();
    let (cos_raw, sin_raw) = build_wan_3d_rope_cos_sin(pt, ph, pw, dims.rope_mode, 1.0, 10_000.0);
    let seq_len = dims.num_tokens();
    let cos_t = Tensor::from_vec(cos_raw, (1, seq_len, 1, 64), dev)?;
    let sin_t = Tensor::from_vec(sin_raw, (1, seq_len, 1, 64), dev)?;
    Ok((cos_t, sin_t))
}

fn run_teacher_mode(gguf_path: &Path, cfg: &ExtractCfg, custom_dims: Option<&ModelDims>) -> Result<ExtractReport> {
    let t0 = Instant::now();
    let (dev, dev_name) = select_device(cfg.force_cpu);
    let act_dtype = if device_is_rocm(&dev) { DType::F16 } else { DType::F32 };

    let mut gguf = GgufReader::open(gguf_path)?;
    let dims = match custom_dims {
        Some(d) => d.clone(),
        None => ModelDims::detect_from_gguf(&gguf.content, cfg.tier)?,
    };
    let globals = TopGlobals::load(&mut gguf, &dims, &dev, act_dtype)?;
    let (cos_t, sin_t) = build_rope_tables(&dims, &dev)?;

    let clips: Vec<ClipInputs> = (0..cfg.num_clips)
        .map(|i| generate_tier_clip(i + cfg.seed_offset, cfg.tier, cfg.expert, &dims))
        .collect();

    let sp = dims.lat_t * dims.lat_h * dims.lat_w;
    let lat_n = dims.lat_c * sp;
    let tokens_n = dims.num_tokens();
    let mut v1_all = Vec::with_capacity(cfg.num_clips * lat_n);
    let mut x2_all = Vec::with_capacity(cfg.num_clips * lat_n);
    let mut v2_all = Vec::with_capacity(cfg.num_clips * lat_n);
    let mut x0_all = Vec::with_capacity(cfg.num_clips * lat_n);

    let (sigma1, sigma2) = cfg.expert.sigmas();
    let dt1 = sigma1 - sigma2;

    for start in (0..cfg.num_clips).step_by(cfg.wave_size) {
        let end = (start + cfg.wave_size).min(cfg.num_clips);
        let wave_clips = &clips[start..end];
        let items1: Vec<ClipStepData<'_>> = wave_clips
            .iter()
            .map(|c| ClipStepData {
                x_latent: &c.x_init,
                vace_inactive: &c.vace_inactive,
                vace_reactive: &c.vace_reactive,
                vace_mask: &c.vace_mask,
                text_cond: &c.text_cond,
                tok_indices: None,
            })
            .collect();
        let (v1_wave, _, _, _, _) = run_wave_blocks(
            &mut gguf,
            &globals,
            &dims,
            &dev,
            act_dtype,
            &cos_t,
            &sin_t,
            &items1,
            sigma1 * 1000.0,
            dims.dit_blocks,
        )?;

        let mut x2_wave = Vec::with_capacity(wave_clips.len());
        for ci in 0..wave_clips.len() {
            let mut x2 = vec![0.0f32; lat_n];
            for j in 0..lat_n {
                x2[j] = wave_clips[ci].x_init[j] - dt1 * v1_wave[ci][j];
            }
            x2_wave.push(x2);
        }

        let items2: Vec<ClipStepData<'_>> = wave_clips
            .iter()
            .zip(x2_wave.iter())
            .map(|(c, x2)| ClipStepData {
                x_latent: x2,
                vace_inactive: &c.vace_inactive,
                vace_reactive: &c.vace_reactive,
                vace_mask: &c.vace_mask,
                text_cond: &c.text_cond,
                tok_indices: None,
            })
            .collect();
        let (v2_wave, _, _, _, _) = run_wave_blocks(
            &mut gguf,
            &globals,
            &dims,
            &dev,
            act_dtype,
            &cos_t,
            &sin_t,
            &items2,
            sigma2 * 1000.0,
            dims.dit_blocks,
        )?;

        for ci in 0..wave_clips.len() {
            v1_all.extend_from_slice(&v1_wave[ci]);
            x2_all.extend_from_slice(&x2_wave[ci]);
            v2_all.extend_from_slice(&v2_wave[ci]);
            for j in 0..lat_n {
                x0_all.push(x2_wave[ci][j] - sigma2 * v2_wave[ci][j]);
            }
        }
        eprintln!(
            "[WAN22-EXTRACT:{}:{}] wave {}-{} / {} ({:.1}s, dev={})",
            cfg.tier.as_str(),
            cfg.expert.as_str(),
            start + 1,
            end,
            cfg.num_clips,
            t0.elapsed().as_secs_f64(),
            dev_name
        );
    }

    let (v1_rms, v1_fin) = rms_and_finite(&v1_all);
    let (v2_rms, v2_fin) = rms_and_finite(&v2_all);
    let all_finite = v1_fin && v2_fin && x0_all.iter().all(|v| v.is_finite());

    let mut x_init_flat = Vec::with_capacity(cfg.num_clips * lat_n);
    let mut inact_flat = Vec::with_capacity(cfg.num_clips * lat_n);
    let mut react_flat = Vec::with_capacity(cfg.num_clips * lat_n);
    let mut mask_flat = Vec::with_capacity(cfg.num_clips * sp);
    let mut zone_flat = Vec::with_capacity(cfg.num_clips * tokens_n);
    let mut text_flat = Vec::with_capacity(cfg.num_clips * dims.text_len * dims.text_in_dim);
    let mut ts_flat = Vec::with_capacity(cfg.num_clips * 2);
    for c in &clips {
        x_init_flat.extend_from_slice(&c.x_init);
        inact_flat.extend_from_slice(&c.vace_inactive);
        react_flat.extend_from_slice(&c.vace_reactive);
        mask_flat.extend_from_slice(&c.vace_mask);
        zone_flat.extend_from_slice(&c.zone_mask);
        text_flat.extend_from_slice(&c.text_cond);
        ts_flat.push(sigma1 * 1000.0);
        ts_flat.push(sigma2 * 1000.0);
    }

    let (pt, ph, pw) = dims.token_grid();
    let lat_shape = vec![cfg.num_clips, dims.lat_c, dims.lat_t, dims.lat_h, dims.lat_w];
    let mask_shape = vec![cfg.num_clips, 1, dims.lat_t, dims.lat_h, dims.lat_w];
    let zone_shape = vec![cfg.num_clips, pt, ph, pw];
    let text_shape = vec![cfg.num_clips, dims.text_len, dims.text_in_dim];

    write_safetensors_file(
        &cfg.out_path,
        vec![
            ("x_init", "F32", lat_shape.clone(), f32_vec_to_le_bytes(&x_init_flat)),
            ("vace_inactive", "F32", lat_shape.clone(), f32_vec_to_le_bytes(&inact_flat)),
            ("vace_reactive", "F32", lat_shape.clone(), f32_vec_to_le_bytes(&react_flat)),
            ("vace_mask", "F32", mask_shape, f32_vec_to_le_bytes(&mask_flat)),
            ("zone_mask", "U8", zone_shape, zone_flat),
            ("text_cond", "BF16", text_shape, f32_vec_to_bf16_le_bytes(&text_flat)),
            ("timesteps", "F32", vec![cfg.num_clips, 2], f32_vec_to_le_bytes(&ts_flat)),
            ("x_step1_in", "F32", lat_shape.clone(), f32_vec_to_le_bytes(&x_init_flat)),
            ("v_pred_step1", "F32", lat_shape.clone(), f32_vec_to_le_bytes(&v1_all)),
            ("x_step2_in", "F32", lat_shape.clone(), f32_vec_to_le_bytes(&x2_all)),
            ("v_pred_step2", "F32", lat_shape.clone(), f32_vec_to_le_bytes(&v2_all)),
            ("x0_clean_step2", "F32", lat_shape.clone(), f32_vec_to_le_bytes(&x0_all)),
        ],
    )?;

    let (out_sha256, out_bytes) = sha256_file(&cfg.out_path)?;
    let report = ExtractReport {
        mode: "teacher".to_string(),
        tier: cfg.tier.as_str().to_string(),
        expert: cfg.expert.as_str().to_string(),
        device: dev_name.to_string(),
        act_dtype: format!("{act_dtype:?}"),
        num_clips: cfg.num_clips,
        steps_per_clip: 2,
        latent_shape: lat_shape,
        elapsed_sec: t0.elapsed().as_secs_f64(),
        v_pred_step1_rms: v1_rms,
        v_pred_step2_rms: v2_rms,
        all_finite,
        out_safetensors: cfg.out_path.display().to_string(),
        out_bytes,
        out_sha256,
    };
    if let Some(rp) = &cfg.report {
        if let Some(p) = rp.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        std::fs::write(rp, serde_json::to_string_pretty(&report)?)?;
    }
    Ok(report)
}

fn select_k10_open_tokens(zone_slice: &[u8], pt: usize, ph: usize, pw: usize) -> (Vec<usize>, bool) {
    let total = pt * ph * pw;
    let mut idxs = Vec::with_capacity(total);
    for t in 0..pt {
        for h in 0..ph {
            for w in 0..pw {
                let i = (t * ph + h) * pw + w;
                let checker = ((t ^ h ^ w) & 1) == 0;
                let roi_pin = zone_slice[i] >= 2;
                if checker || roi_pin {
                    idxs.push(i);
                }
            }
        }
    }
    if (idxs.len() as f32) / (total.max(1) as f32) >= 0.72 {
        ((0..total).collect(), true)
    } else {
        (idxs, false)
    }
}

fn run_student_taps_mode(gguf_path: &Path, in_path: &Path, cfg: &ExtractCfg) -> Result<StudentTapsReport> {
    let t0 = Instant::now();
    let (dev, dev_name) = select_device(cfg.force_cpu);
    let act_dtype = if device_is_rocm(&dev) { DType::F16 } else { DType::F32 };

    let mut gguf = GgufReader::open(gguf_path)?;
    let mut dims = ModelDims::detect_from_gguf(&gguf.content, cfg.tier)?;
    let f_in = File::open(in_path)?;
    let mmap = unsafe { MmapOptions::new().map(&f_in)? };
    let st = SafeTensors::deserialize(&mmap)?;

    let x1_t = st.tensor("x_step1_in")?;
    let shp = x1_t.shape();
    let total_clips = shp[0];
    dims.lat_c = shp[1];
    dims.lat_t = shp[2];
    dims.lat_h = shp[3];
    dims.lat_w = shp[4];
    let txt_t = st.tensor("text_cond")?;
    let txt_shp = txt_t.shape();
    dims.text_len = txt_shp[1];
    dims.text_in_dim = txt_shp[2];

    let n_train = cfg.train_clips.unwrap_or(total_clips).min(total_clips);
    let globals = TopGlobals::load(&mut gguf, &dims, &dev, act_dtype)?;
    let (cos_t, sin_t) = build_rope_tables(&dims, &dev)?;

    let x1_all = read_st_f32(&st, "x_step1_in")?;
    let v1_all = read_st_f32(&st, "v_pred_step1")?;
    let x2_all = read_st_f32(&st, "x_step2_in")?;
    let v2_all = read_st_f32(&st, "v_pred_step2")?;
    let inact_all = read_st_f32(&st, "vace_inactive")?;
    let react_all = read_st_f32(&st, "vace_reactive")?;
    let mask_all = read_st_f32(&st, "vace_mask")?;
    let text_all = read_st_f32(&st, "text_cond")?;
    let ts_all = read_st_f32(&st, "timesteps")?;
    let zone_all = st.tensor("zone_mask")?.data().to_vec();

    let sp = dims.lat_t * dims.lat_h * dims.lat_w;
    let lat_n = dims.lat_c * sp;
    let (pt, ph, pw) = dims.token_grid();
    let total_tok = pt * ph * pw;

    let mut clip_tok_indices: Vec<Vec<usize>> = Vec::with_capacity(n_train);
    let mut bypassed = 0usize;
    let mut k_max = 0usize;
    let mut sum_open = 0usize;
    for ci in 0..n_train {
        let z_sl = &zone_all[ci * total_tok..(ci + 1) * total_tok];
        let (idxs, bp) = select_k10_open_tokens(z_sl, pt, ph, pw);
        if bp {
            bypassed += 1;
        }
        sum_open += idxs.len();
        k_max = k_max.max(idxs.len());
        clip_tok_indices.push(idxs);
    }

    let stop_dit = dims.dit_blocks.saturating_sub(2);
    let stride_wave = cfg.wave_size.max(1);
    let txt_stride = dims.text_len * dims.text_in_dim;

    let mut rms_out = vec![0.0f32; n_train * 2 * k_max];
    let mut q8_out = vec![0u8; n_train * 2 * k_max * WAN_TAP_Q8_BYTES];
    let mut tail_out = vec![0.0f32; n_train * 2 * k_max * dims.dim];
    let mut ctx_out = vec![0.0f32; n_train * 2 * dims.text_len * dims.dim];
    let mut tm6_out = vec![0.0f32; n_train * 2 * 6 * dims.dim];
    let mut temb_out = vec![0.0f32; n_train * 2 * dims.dim];
    let mut vt_out = vec![0.0f32; n_train * 2 * k_max * 64];
    let mut zone_tok_out = vec![0u8; n_train * k_max];
    let mut valid_tok_out = vec![0u8; n_train * k_max];
    let mut idx_i32_out = vec![0i32; n_train * k_max];

    for (ci, idxs) in clip_tok_indices.iter().enumerate() {
        let z_sl = &zone_all[ci * total_tok..(ci + 1) * total_tok];
        for (pos, &tok) in idxs.iter().enumerate() {
            zone_tok_out[ci * k_max + pos] = z_sl[tok];
            valid_tok_out[ci * k_max + pos] = 1;
            idx_i32_out[ci * k_max + pos] = tok as i32;
        }
    }

    for step_idx in 0..2usize {
        let (x_src, v_src) = if step_idx == 0 { (&x1_all, &v1_all) } else { (&x2_all, &v2_all) };
        for w0 in (0..n_train).step_by(stride_wave) {
            let w1 = (w0 + stride_wave).min(n_train);
            let wave_items: Vec<ClipStepData<'_>> = (w0..w1)
                .map(|ci| ClipStepData {
                    x_latent: &x_src[ci * lat_n..(ci + 1) * lat_n],
                    vace_inactive: &inact_all[ci * lat_n..(ci + 1) * lat_n],
                    vace_reactive: &react_all[ci * lat_n..(ci + 1) * lat_n],
                    vace_mask: &mask_all[ci * sp..(ci + 1) * sp],
                    text_cond: &text_all[ci * txt_stride..(ci + 1) * txt_stride],
                    tok_indices: Some(&clip_tok_indices[ci]),
                })
                .collect();
            let t_val = ts_all[w0 * 2 + step_idx];
            let (x_vecs, h_vecs, ctx_host, t_mod6, t_emb) = run_wave_blocks(
                &mut gguf,
                &globals,
                &dims,
                &dev,
                act_dtype,
                &cos_t,
                &sin_t,
                &wave_items,
                t_val,
                stop_dit,
            )?;
            let tm6_f = t_mod6.flatten_all()?.to_vec1::<f32>()?;
            let temb_f = t_emb.flatten_all()?.to_vec1::<f32>()?;

            for (local_i, ci) in (w0..w1).enumerate() {
                let slot = ci * 2 + step_idx;
                let k_ci = clip_tok_indices[ci].len();
                let ctx_f = ctx_host[local_i].to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()?;
                ctx_out[slot * dims.text_len * dims.dim..(slot + 1) * dims.text_len * dims.dim]
                    .copy_from_slice(&ctx_f);
                tm6_out[slot * 6 * dims.dim..(slot + 1) * 6 * dims.dim].copy_from_slice(&tm6_f);
                temb_out[slot * dims.dim..(slot + 1) * dims.dim].copy_from_slice(&temb_f);

                let v_pat = patchify_1x2x2(
                    &v_src[ci * lat_n..(ci + 1) * lat_n],
                    dims.lat_c,
                    dims.lat_t,
                    dims.lat_h,
                    dims.lat_w,
                );
                for pos in 0..k_ci {
                    let tok_slice = &x_vecs[local_i][pos * dims.dim..(pos + 1) * dims.dim];
                    let (rms, q8) = encode_gdg2_wan1536_unit_rms_q8(tok_slice)?;
                    rms_out[slot * k_max + pos] = rms;
                    let q8_dst = &mut q8_out[(slot * k_max + pos) * WAN_TAP_Q8_BYTES..(slot * k_max + pos + 1) * WAN_TAP_Q8_BYTES];
                    q8_dst.copy_from_slice(&q8);

                    let h_src = &h_vecs[local_i][pos * dims.dim..(pos + 1) * dims.dim];
                    let h_dst = &mut tail_out[(slot * k_max + pos) * dims.dim..(slot * k_max + pos + 1) * dims.dim];
                    h_dst.copy_from_slice(h_src);

                    let orig_tok = clip_tok_indices[ci][pos];
                    let vt_dst = &mut vt_out[(slot * k_max + pos) * 64..(slot * k_max + pos + 1) * 64];
                    vt_dst.copy_from_slice(&v_pat[orig_tok * 64..(orig_tok + 1) * 64]);
                }
            }
            eprintln!(
                "[STUDENT-TAPS:{}] step={} clips {}-{} / {} ({:.1}s)",
                cfg.tier.as_str(),
                step_idx + 1,
                w0 + 1,
                w1,
                n_train,
                t0.elapsed().as_secs_f64()
            );
        }
    }

    let rope_i32 = cfg.tier.rope_meta_i32();
    let lat_grid_i32 = vec![pt as i32, ph as i32, pw as i32];
    write_safetensors_file(
        &cfg.out_path,
        vec![
            ("tap_rms", "F32", vec![n_train, 2, k_max], f32_vec_to_le_bytes(&rms_out)),
            ("tap_q8", "U8", vec![n_train, 2, k_max, WAN_TAP_Q8_BYTES], q8_out),
            ("hint_tail_bf16", "BF16", vec![n_train, 2, k_max, dims.dim], f32_vec_to_bf16_le_bytes(&tail_out)),
            ("ctx", "BF16", vec![n_train, 2, dims.text_len, dims.dim], f32_vec_to_bf16_le_bytes(&ctx_out)),
            ("tm6", "F32", vec![n_train, 2, 6, dims.dim], f32_vec_to_le_bytes(&tm6_out)),
            ("temb", "F32", vec![n_train, 2, dims.dim], f32_vec_to_le_bytes(&temb_out)),
            ("vt_tok", "F32", vec![n_train, 2, k_max, 64], f32_vec_to_le_bytes(&vt_out)),
            ("zone_tok", "U8", vec![n_train, k_max], zone_tok_out),
            ("valid_tok", "U8", vec![n_train, k_max], valid_tok_out),
            ("token_indices", "I32", vec![n_train, k_max], i32_vec_to_le_bytes(&idx_i32_out)),
            ("lat_grid", "I32", vec![3], i32_vec_to_le_bytes(&lat_grid_i32)),
            ("rope_mode", "I32", vec![3], i32_vec_to_le_bytes(&rope_i32)),
        ],
    )?;

    let (out_sha256, out_bytes) = sha256_file(&cfg.out_path)?;
    let report = StudentTapsReport {
        mode: "student-taps".to_string(),
        tier: cfg.tier.as_str().to_string(),
        device: dev_name.to_string(),
        act_dtype: format!("{act_dtype:?}"),
        train_clips: n_train,
        total_tokens_per_clip: total_tok,
        k_max_selected: k_max,
        mean_open_ratio: (sum_open as f64) / ((n_train.max(1) * total_tok.max(1)) as f64),
        bypassed_clips: bypassed,
        elapsed_sec: t0.elapsed().as_secs_f64(),
        out_safetensors: cfg.out_path.display().to_string(),
        out_bytes,
        out_sha256,
    };
    if let Some(rp) = &cfg.report {
        if let Some(p) = rp.parent() {
            if !p.as_os_str().is_empty() {
                std::fs::create_dir_all(p)?;
            }
        }
        std::fs::write(rp, serde_json::to_string_pretty(&report)?)?;
    }
    Ok(report)
}

fn compute_tmd_kl_for_clip(pred: &[f32], tgt: &[f32], lat_c: usize, lat_t: usize, lat_h: usize, lat_w: usize) -> f64 {
    let frame_spatial = lat_h * lat_w;
    let frame_dim = lat_c * frame_spatial;
    let feat_norm = |buf: &[f32]| -> Vec<Vec<f64>> {
        (0..lat_t)
            .map(|t| {
                let mut v = vec![0.0f64; frame_dim];
                let mut sq = 0.0f64;
                for ch in 0..lat_c {
                    for s in 0..frame_spatial {
                        let idx = (ch * lat_t + t) * frame_spatial + s;
                        let val = buf[idx] as f64;
                        v[ch * frame_spatial + s] = val;
                        sq += val * val;
                    }
                }
                let inv = 1.0 / sq.sqrt().max(1e-12);
                for x in &mut v {
                    *x *= inv;
                }
                v
            })
            .collect()
    };
    let fp = feat_norm(tgt);
    let fq = feat_norm(pred);
    let softmax_row = |feats: &[Vec<f64>], r: usize| -> Vec<f64> {
        let mut logits: Vec<f64> = (0..lat_t)
            .map(|c| feats[r].iter().zip(feats[c].iter()).map(|(a, b)| a * b).sum::<f64>() / 0.5)
            .collect();
        let m = logits.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let mut s = 0.0;
        for l in &mut logits {
            *l = (*l - m).exp();
            s += *l;
        }
        for l in &mut logits {
            *l /= s.max(1e-12);
        }
        logits
    };
    let mut kl = 0.0;
    for r in 0..lat_t {
        let pt = softmax_row(&fp, r);
        let pq = softmax_row(&fq, r);
        for c in 0..lat_t {
            if pt[c] > 1e-12 {
                kl += pt[c] * (pt[c].ln() - pq[c].max(1e-12).ln());
            }
        }
    }
    kl
}

fn run_student_eval_mode(gguf_path: &Path, in_path: &Path, cfg: &ExtractCfg) -> Result<StudentEvalReport> {
    let t0 = Instant::now();
    let (dev, dev_name) = select_device(cfg.force_cpu);
    let act_dtype = if device_is_rocm(&dev) { DType::F16 } else { DType::F32 };

    let mut gguf = GgufReader::open(gguf_path)?;
    let mut dims = ModelDims::detect_from_gguf(&gguf.content, cfg.tier)?;
    let f_in = File::open(in_path)?;
    let mmap = unsafe { MmapOptions::new().map(&f_in)? };
    let st = SafeTensors::deserialize(&mmap)?;

    let x1_t = st.tensor("x_step1_in")?;
    let shp = x1_t.shape();
    let total_clips = shp[0];
    dims.lat_c = shp[1];
    dims.lat_t = shp[2];
    dims.lat_h = shp[3];
    dims.lat_w = shp[4];
    let txt_t = st.tensor("text_cond")?;
    let txt_shp = txt_t.shape();
    dims.text_len = txt_shp[1];
    dims.text_in_dim = txt_shp[2];

    let n_val = cfg.val_clips.unwrap_or(total_clips).min(total_clips);
    let c_start = total_clips - n_val;
    let globals = TopGlobals::load(&mut gguf, &dims, &dev, act_dtype)?;
    let (cos_t, sin_t) = build_rope_tables(&dims, &dev)?;

    let x1_all = read_st_f32(&st, "x_step1_in")?;
    let v1_all = read_st_f32(&st, "v_pred_step1")?;
    let x2_all = read_st_f32(&st, "x_step2_in")?;
    let v2_all = read_st_f32(&st, "v_pred_step2")?;
    let inact_all = read_st_f32(&st, "vace_inactive")?;
    let react_all = read_st_f32(&st, "vace_reactive")?;
    let mask_all = read_st_f32(&st, "vace_mask")?;
    let text_all = read_st_f32(&st, "text_cond")?;
    let ts_all = read_st_f32(&st, "timesteps")?;
    let zone_all = st.tensor("zone_mask")?.data().to_vec();

    let sp = dims.lat_t * dims.lat_h * dims.lat_w;
    let lat_n = dims.lat_c * sp;
    let (pt, ph, pw) = dims.token_grid();
    let total_tok = pt * ph * pw;
    let txt_stride = dims.text_len * dims.text_in_dim;

    let mut all_finite = true;
    let mut sum_s1 = 0.0f64;
    let mut sum_s2 = 0.0f64;
    let mut sum_cos = 0.0f64;
    let mut sum_tmd = 0.0f64;
    let mut sum_w_err = 0.0f64;
    let mut sum_w = 0.0f64;
    let mut sum_roi = 0.0f64;
    let mut cnt_roi = 0u64;
    let mut sum_fk = 0.0f64;
    let mut cnt_fk = 0u64;
    let mut sum_fc = 0.0f64;
    let mut cnt_fc = 0u64;
    let mut sum_seam_l1 = 0.0f64;
    let mut cnt_seam = 0u64;

    let stride_wave = cfg.wave_size.max(1);
    for step_idx in 0..2usize {
        let (x_src, v_src) = if step_idx == 0 { (&x1_all, &v1_all) } else { (&x2_all, &v2_all) };
        for w0 in (c_start..total_clips).step_by(stride_wave) {
            let w1 = (w0 + stride_wave).min(total_clips);
            let wave_items: Vec<ClipStepData<'_>> = (w0..w1)
                .map(|ci| ClipStepData {
                    x_latent: &x_src[ci * lat_n..(ci + 1) * lat_n],
                    vace_inactive: &inact_all[ci * lat_n..(ci + 1) * lat_n],
                    vace_reactive: &react_all[ci * lat_n..(ci + 1) * lat_n],
                    vace_mask: &mask_all[ci * sp..(ci + 1) * sp],
                    text_cond: &text_all[ci * txt_stride..(ci + 1) * txt_stride],
                    tok_indices: None,
                })
                .collect();
            let t_val = ts_all[w0 * 2 + step_idx];
            let (preds, _, _, _, _) = run_wave_blocks(
                &mut gguf,
                &globals,
                &dims,
                &dev,
                act_dtype,
                &cos_t,
                &sin_t,
                &wave_items,
                t_val,
                dims.dit_blocks,
            )?;

            for (local_i, ci) in (w0..w1).enumerate() {
                let pred = &preds[local_i];
                let tgt = &v_src[ci * lat_n..(ci + 1) * lat_n];
                let z_sl = &zone_all[ci * total_tok..(ci + 1) * total_tok];

                let mut dot = 0.0f64;
                let mut np = 0.0f64;
                let mut nt = 0.0f64;
                let mut sq_sum = 0.0f64;
                for (&p, &t) in pred.iter().zip(tgt.iter()) {
                    if !p.is_finite() {
                        all_finite = false;
                    }
                    let pf = p as f64;
                    let tf = t as f64;
                    let d = pf - tf;
                    sq_sum += d * d;
                    dot += pf * tf;
                    np += pf * pf;
                    nt += tf * tf;
                }
                let mse_clip = sq_sum / (lat_n as f64);
                if step_idx == 0 {
                    sum_s1 += mse_clip;
                } else {
                    sum_s2 += mse_clip;
                }
                sum_cos += dot / (np.sqrt() * nt.sqrt()).max(1e-12);
                sum_tmd += compute_tmd_kl_for_clip(pred, tgt, dims.lat_c, dims.lat_t, dims.lat_h, dims.lat_w);

                let p_pat = patchify_1x2x2(pred, dims.lat_c, dims.lat_t, dims.lat_h, dims.lat_w);
                let t_pat = patchify_1x2x2(tgt, dims.lat_c, dims.lat_t, dims.lat_h, dims.lat_w);
                for (tok, &z) in z_sl.iter().enumerate() {
                    let wt = ZONE_WEIGHTS[z.min(4) as usize];
                    let mut tok_sq = 0.0f64;
                    for k in 0..64 {
                        let d = (p_pat[tok * 64 + k] - t_pat[tok * 64 + k]) as f64;
                        tok_sq += d * d;
                    }
                    let tok_mse = tok_sq / 64.0;
                    sum_w_err += wt * tok_mse;
                    sum_w += wt;
                    if z == 0 {
                        sum_fk += tok_mse;
                        cnt_fk += 1;
                    } else {
                        sum_fc += tok_mse;
                        cnt_fc += 1;
                    }
                    if z >= 2 {
                        sum_roi += tok_mse;
                        cnt_roi += 1;
                    }
                }

                // Spatial gradient L1 on seam zone == 2
                for ti in 0..pt {
                    for hi in 0..(ph.saturating_sub(1)) {
                        for wi in 0..(pw.saturating_sub(1)) {
                            let idx = (ti * ph + hi) * pw + wi;
                            if z_sl[idx] != 2 {
                                continue;
                            }
                            let idx_h = (ti * ph + hi + 1) * pw + wi;
                            let idx_w = (ti * ph + hi) * pw + wi + 1;
                            let mut l1 = 0.0f64;
                            for k in 0..64 {
                                let gp_y = (p_pat[idx_h * 64 + k] - p_pat[idx * 64 + k]) as f64;
                                let gt_y = (t_pat[idx_h * 64 + k] - t_pat[idx * 64 + k]) as f64;
                                let gp_x = (p_pat[idx_w * 64 + k] - p_pat[idx * 64 + k]) as f64;
                                let gt_x = (t_pat[idx_w * 64 + k] - t_pat[idx * 64 + k]) as f64;
                                l1 += (gp_y - gt_y).abs() + (gp_x - gt_x).abs();
                            }
                            sum_seam_l1 += l1 / 128.0;
                            cnt_seam += 1;
                        }
                    }
                }
            }
        }
    }

    let n_traj = (n_val * 2).max(1) as f64;
    let val_step1_mse = sum_s1 / (n_val.max(1) as f64);
    let val_step2_mse = sum_s2 / (n_val.max(1) as f64);
    let report = StudentEvalReport {
        mode: "student-eval".to_string(),
        tier: cfg.tier.as_str().to_string(),
        device: dev_name.to_string(),
        act_dtype: format!("{act_dtype:?}"),
        gguf: gguf_path.display().to_string(),
        val_clips: n_val,
        latent_shape: vec![n_val, dims.lat_c, dims.lat_t, dims.lat_h, dims.lat_w],
        elapsed_sec: t0.elapsed().as_secs_f64(),
        all_finite,
        val_mse: 0.5 * (val_step1_mse + val_step2_mse),
        val_step1_mse,
        val_step2_mse,
        val_5zone_mse: sum_w_err / sum_w.max(1e-12),
        val_roi_face_hand_seam_mse: sum_roi / (cnt_roi.max(1) as f64),
        val_fk_mse: sum_fk / (cnt_fk.max(1) as f64),
        val_fc_mse: sum_fc / (cnt_fc.max(1) as f64),
        val_cosine: sum_cos / n_traj,
        val_tmd_kl: sum_tmd / n_traj,
        val_seam_grad_l1: sum_seam_l1 / (cnt_seam.max(1) as f64),
    };
    let report_path = cfg.report.as_ref().unwrap_or(&cfg.out_path);
    if let Some(p) = report_path.parent() {
        if !p.as_os_str().is_empty() {
            std::fs::create_dir_all(p)?;
        }
    }
    std::fs::write(report_path, serde_json::to_string_pretty(&report)?)?;
    Ok(report)
}

fn run_synthetic_smoke(dir: &Path, cfg: &ExtractCfg) -> Result<ExtractReport> {
    use lv_core::wan_vace::WAN_HEAD_DIM;
    use premium_discount_quant::gguf::{GgmlType, GgufWriter, Kv, TensorDecl};
    use premium_discount_quant::kquant::{encode as kquant_encode, Format as KQuantFormat};

    std::fs::create_dir_all(dir)?;
    let gguf_path = dir.join("synthetic_wan22_high.gguf");
    let dims = ModelDims {
        dim: 256,
        num_heads: 2,
        head_dim: WAN_HEAD_DIM,
        ffn_dim: 256,
        text_in_dim: 256,
        dit_blocks: 2,
        vace_blocks: 1,
        vace_stride: 2,
        lat_c: 16,
        lat_t: 2,
        lat_h: 4,
        lat_w: 4,
        text_len: 4,
        rope_mode: DualRopeMode::FullFovStride2,
    };

    let d = dims.dim;
    let ffn = dims.ffn_dim;
    let mut decls: Vec<TensorDecl> = Vec::new();
    let mut payloads: Vec<Vec<u8>> = Vec::new();

    fn push_bf16(
        decls: &mut Vec<TensorDecl>,
        payloads: &mut Vec<Vec<u8>>,
        name: String,
        shape: Vec<usize>,
        scale: f32,
        idx_seed: usize,
    ) {
        let n: usize = shape.iter().product();
        let vals: Vec<f32> = (0..n).map(|i| (((i + idx_seed) as f32) * 0.017).sin() * scale).collect();
        decls.push(TensorDecl { name, ty: GgmlType::BF16, shape });
        let mut bytes = Vec::with_capacity(n * 2);
        for v in vals {
            bytes.extend_from_slice(&bf16::from_f32(v).to_bits().to_le_bytes());
        }
        payloads.push(bytes);
    }
    fn push_f32(
        decls: &mut Vec<TensorDecl>,
        payloads: &mut Vec<Vec<u8>>,
        name: String,
        shape: Vec<usize>,
        val: f32,
    ) {
        let n: usize = shape.iter().product();
        decls.push(TensorDecl { name, ty: GgmlType::F32, shape });
        payloads.push(f32_vec_to_le_bytes(&vec![val; n]));
    }
    fn push_q(
        decls: &mut Vec<TensorDecl>,
        payloads: &mut Vec<Vec<u8>>,
        name: String,
        rows: usize,
        cols: usize,
        ty: GgmlType,
        idx_seed: usize,
    ) {
        let vals: Vec<f32> = (0..rows * cols).map(|i| (((i + idx_seed) as f32) * 0.013).cos() * 0.04).collect();
        let fmt = match ty {
            GgmlType::Q8_0 => KQuantFormat::Q8_0,
            GgmlType::Q6K => KQuantFormat::Q6K,
            GgmlType::Q4K => KQuantFormat::Q4K,
            _ => unreachable!(),
        };
        decls.push(TensorDecl { name, ty, shape: vec![rows, cols] });
        payloads.push(kquant_encode(&vals, cols, fmt, None).unwrap());
    }

    push_bf16(&mut decls, &mut payloads, "patch_embedding.weight".into(), vec![d, 16, 2, 2], 0.03, 1);
    push_f32(&mut decls, &mut payloads, "patch_embedding.bias".into(), vec![d], 0.0);
    push_bf16(&mut decls, &mut payloads, "vace_patch_embedding.weight".into(), vec![d, 96, 2, 2], 0.02, 2);
    push_f32(&mut decls, &mut payloads, "vace_patch_embedding.bias".into(), vec![d], 0.0);
    push_q(&mut decls, &mut payloads, "text_embedding.0.weight".into(), d, d, GgmlType::Q8_0, 3);
    push_f32(&mut decls, &mut payloads, "text_embedding.0.bias".into(), vec![d], 0.0);
    push_q(&mut decls, &mut payloads, "text_embedding.2.weight".into(), d, d, GgmlType::Q8_0, 4);
    push_f32(&mut decls, &mut payloads, "text_embedding.2.bias".into(), vec![d], 0.0);
    push_q(&mut decls, &mut payloads, "time_embedding.0.weight".into(), d, 256, GgmlType::Q8_0, 5);
    push_f32(&mut decls, &mut payloads, "time_embedding.0.bias".into(), vec![d], 0.0);
    push_q(&mut decls, &mut payloads, "time_embedding.2.weight".into(), d, d, GgmlType::Q8_0, 6);
    push_f32(&mut decls, &mut payloads, "time_embedding.2.bias".into(), vec![d], 0.0);
    push_q(&mut decls, &mut payloads, "time_projection.1.weight".into(), d * 6, d, GgmlType::Q8_0, 7);
    push_f32(&mut decls, &mut payloads, "time_projection.1.bias".into(), vec![d * 6], 0.0);
    push_bf16(&mut decls, &mut payloads, "head.head.weight".into(), vec![64, d], 0.05, 8);
    push_f32(&mut decls, &mut payloads, "head.head.bias".into(), vec![64], 0.0);
    push_f32(&mut decls, &mut payloads, "head.modulation".into(), vec![1, 2, d], 0.0);

    for (prefix, cnt, is_vace) in [("blocks", dims.dit_blocks, false), ("vace_blocks", dims.vace_blocks, true)] {
        for idx in 0..cnt {
            for attn in ["self_attn", "cross_attn"] {
                for proj in ["q", "k", "v", "o"] {
                    push_q(&mut decls, &mut payloads, format!("{prefix}.{idx}.{attn}.{proj}.weight"), d, d, GgmlType::Q6K, idx * 17);
                    push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.{attn}.{proj}.bias"), vec![d], 0.0);
                }
                push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.{attn}.norm_q.weight"), vec![d], 1.0);
                push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.{attn}.norm_k.weight"), vec![d], 1.0);
            }
            push_q(&mut decls, &mut payloads, format!("{prefix}.{idx}.ffn.0.weight"), ffn, d, GgmlType::Q4K, idx * 31);
            push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.ffn.0.bias"), vec![ffn], 0.0);
            push_q(&mut decls, &mut payloads, format!("{prefix}.{idx}.ffn.2.weight"), d, ffn, GgmlType::Q4K, idx * 37);
            push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.ffn.2.bias"), vec![d], 0.0);
            push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.norm3.weight"), vec![d], 1.0);
            push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.norm3.bias"), vec![d], 0.0);
            push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.modulation"), vec![1, 6, d], 0.0);
            if is_vace {
                if idx == 0 {
                    push_q(&mut decls, &mut payloads, format!("{prefix}.{idx}.before_proj.weight"), d, d, GgmlType::Q8_0, 41);
                    push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.before_proj.bias"), vec![d], 0.0);
                }
                push_q(&mut decls, &mut payloads, format!("{prefix}.{idx}.after_proj.weight"), d, d, GgmlType::Q8_0, 43);
                push_f32(&mut decls, &mut payloads, format!("{prefix}.{idx}.after_proj.bias"), vec![d], 0.0);
            }
        }
    }

    let kvs = vec![("general.architecture".to_string(), Kv::Str("wan_vace".to_string()))];
    let mut writer = GgufWriter::create(&gguf_path, &kvs, decls)?;
    for p in payloads {
        writer.write(&p)?;
    }
    let finished = writer.finish()?;

    let mut smoke_cfg = cfg.clone();
    smoke_cfg.num_clips = 2;
    smoke_cfg.wave_size = 2;
    run_teacher_mode(&finished, &smoke_cfg, Some(&dims))
}

fn main() -> Result<()> {
    let cfg = parse_args()?;
    if let Some(ref dir) = cfg.synthetic_smoke {
        let rep = run_synthetic_smoke(dir, &cfg)?;
        if !rep.all_finite || rep.v_pred_step1_rms <= 0.0 || rep.v_pred_step2_rms <= 0.0 {
            bail!("Invalid synthetic trajectories");
        }
        println!("{}", serde_json::to_string_pretty(&rep)?);
        return Ok(());
    }

    let gguf = cfg.gguf.as_ref().context("--gguf required")?;
    match cfg.mode {
        RunMode::Teacher => {
            let rep = run_teacher_mode(gguf, &cfg, None)?;
            if !rep.all_finite || rep.v_pred_step1_rms <= 0.0 || rep.v_pred_step2_rms <= 0.0 {
                bail!("Invalid teacher trajectories (non-finite or zero RMS)");
            }
            println!("{}", serde_json::to_string_pretty(&rep)?);
        }
        RunMode::StudentTaps => {
            let inp = cfg.in_safetensors.as_ref().context("--in required for student-taps")?;
            let rep = run_student_taps_mode(gguf, inp, &cfg)?;
            println!("{}", serde_json::to_string_pretty(&rep)?);
        }
        RunMode::StudentEval => {
            let inp = cfg.in_safetensors.as_ref().context("--in required for student-eval")?;
            let rep = run_student_eval_mode(gguf, inp, &cfg)?;
            if !rep.all_finite {
                bail!("Non-finite predictions during student-eval");
            }
            println!("{}", serde_json::to_string_pretty(&rep)?);
        }
    }
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    #[cfg(all(target_os = "windows", feature = "rocm"))]
    unsafe {
        // Bypass Windows ROCm 7.2 amdhip64/rocblas DllMain teardown deadlock after all outputs are flushed.
        #[link(name = "kernel32")]
        extern "system" {
            fn GetCurrentProcess() -> isize;
            fn TerminateProcess(h_process: isize, exit_code: u32) -> i32;
        }
        TerminateProcess(GetCurrentProcess(), 0);
    }
    Ok(())
}
