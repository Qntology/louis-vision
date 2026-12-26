//! Unified `google/embeddinggemma-2` 768d multimodal embedder promoted to Tier 1 (`lv-core`).
//!
//! Combines:
//! - `GemmaTokenTable`: host-mmaped BF16/F16/F32 input embedding table (`0 B` GPU VRAM for full table),
//!   pinning only special & prompt prefix rows on host RAM.
//! - `GemmaTextModel`: 24-layer bidirectional Gemma4 text backbone (`4` full attention layers `[5,11,17,23]`
//!   at `head_dim=512`, `20` sliding-window layers at `head_dim=256`, context PLE projection,
//!   F32 `embedding_projection` `512 -> 768` + F32 RMSNorms + `Q8_0` layer projections).
//! - `GemmaEmbedder`: unified `[BOS] ... [EOS]` 768d L2-normalized encoder for text (`&str`),
//!   images (`gemma_vision::RgbImage`), and video frames, enforcing cosine `>= 0.999` vs F32 reference.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use anyhow::{anyhow, bail, Result};
use candle_core::quantized::QTensor;
use candle_core::safetensors::MmapedSafetensors;
use candle_core::{DType, Device, IndexOp, Tensor, D};
use candle_nn::{ops, Linear, Module, VarBuilder};
use safetensors::Dtype as SafeDtype;
use tokenizers::Tokenizer;
use zeroize::Zeroize;

use crate::device::{
    accel_op_ok, device_from_env_or_cpu, trim_gpu_pool_scoped, AccelOp, PurgeScope,
};
use crate::gemma_audio::AudioTower;
use crate::gemma_vision::{
    GemmaDenseGrid, RgbImage, VisionTower, IMAGE_MAX_SOFT_TOKENS, VIDEO_MAX_SOFT_TOKENS,
};
use crate::qcache::{cache_path, Fingerprint, QCache};
use crate::quant::{
    load_lin_with_encoder, Bits, Kernel, Lin, Proj, QuantEncoder, QuantRecipe, TowerQuant,
    TowerQuantPlan,
};
use crate::watch::EpochWatch;
use premium_discount_distill::heads::GemmaDensePatchHead;
use premium_discount_distill::mrl::{
    reject_f16_embedding_dtype, truncate_mrl_checked, truncate_mrl_unit_64, unit_64_inplace,
    EmbedModelFamily, MRL_MIN_DIM,
};
use premium_discount_distill::role::{
    format_document, format_factcheck_claim, format_query, format_similarity, gm2p_cache_key,
    EmbedRoleId, CANON_DOCUMENT_PREFIX_NO_TITLE, CANON_FACTCHECK_PREFIX, CANON_QUERY_PREFIX,
    CANON_SIMILARITY_PREFIX,
};

pub const WEIGHTS_FILE: &str = "model.safetensors";
pub const TEXT_WEIGHTS_FILE: &str = "model-text.safetensors";
pub const TOKENIZER_FILE: &str = "tokenizer.json";
pub const EMBED_TOKENS: &str = "language_model.embed_tokens.weight";

pub const MODEL_ID: &str = "google/embeddinggemma-2";
pub const OUTPUT_DIM: usize = 768;
pub const MRL_256_DIM: usize = MRL_MIN_DIM;
pub const MAX_INPUT_TOKENS: usize = 8192;
pub const IMAGE_TOKENS: usize = IMAGE_MAX_SOFT_TOKENS;
pub const VIDEO_FRAME_TOKENS: usize = VIDEO_MAX_SOFT_TOKENS;

pub const TEXT_HIDDEN_SIZE: usize = 512;
pub const TEXT_NUM_LAYERS: usize = 24;
pub const TEXT_NUM_HEADS: usize = 4;
pub const TEXT_NUM_KV_HEADS: usize = 2;
pub const TEXT_HEAD_DIM: usize = 256;
pub const TEXT_GLOBAL_HEAD_DIM: usize = 512;
pub const TEXT_GLOBAL_KV_HEADS: usize = 1;
pub const TEXT_VOCAB_SIZE: usize = 262_144;
pub const SLIDING_WINDOW: usize = 512;
pub const ROPE_THETA_FULL: f64 = 1_000_000.0;
pub const ROPE_THETA_SLIDING: f64 = 10_000.0;
pub const FULL_ATTENTION_LAYERS: [usize; 4] = [5, 11, 17, 23];

const INTERMEDIATE_SIZE: usize = 2048;
const PLE_DIM: usize = 512;
const RMS_EPS: f64 = 1e-6;
const MASKED: f32 = -1e9;
const BIDIRECTIONAL_SLIDING_WINDOW: usize = 257;

pub const BOS_ID: u32 = 2;
pub const EOS_ID: u32 = 1;
pub const BOI_ID: u32 = 255_999;
pub const EOI_ID: u32 = 258_882;
pub const BOA_ID: u32 = 256_000;
pub const EOA_ID: u32 = 258_883;
/// 장문 텍스트 천공 기준 토큰 수 (`LocalPerforated` 모드에서 초과 시 문단 고정 + 인접 확장 적용)
pub const LONG_DOC_PERFORATE_THRESHOLD: usize = 512;

pub const PROMPT_QUERY: &str = CANON_QUERY_PREFIX;
pub const PROMPT_DOCUMENT: &str = CANON_DOCUMENT_PREFIX_NO_TITLE;
pub const PROMPT_SIMILARITY: &str = CANON_SIMILARITY_PREFIX;
pub const PROMPT_FACTCHECK: &str = CANON_FACTCHECK_PREFIX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Query,
    Document,
    Similarity,
    FactCheck,
}

impl Role {
    pub fn embed_role_id(self) -> EmbedRoleId {
        match self {
            Role::Query => EmbedRoleId::Query,
            Role::Document => EmbedRoleId::Document,
            Role::Similarity => EmbedRoleId::Similarity,
            Role::FactCheck => EmbedRoleId::FactCheckQuery,
        }
    }
}

pub fn with_prompt(role: Role, text: &str) -> String {
    with_prompt_titled(role, None, text)
}

pub fn with_prompt_titled(role: Role, title: Option<&str>, text: &str) -> String {
    match role {
        Role::Query => format_query(text),
        Role::Document => format_document(title, text),
        Role::Similarity => format_similarity(text),
        Role::FactCheck => format_factcheck_claim(text),
    }
}

/// Computes canonical 256-bit `BLAKE3(space_tag || quant_plan_tag || role_id || normalized_text)`
/// so `Query` and `Similarity` vectors never collide in `GM2P` disk caches.
pub fn cache_key_blake3(
    space_tag: &str,
    quant_plan_tag: &str,
    role_id: EmbedRoleId,
    text: &str,
) -> [u8; 32] {
    gm2p_cache_key(space_tag, quant_plan_tag, role_id, text)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GemmaAttention {
    Sliding,
    Full,
}

pub fn attention_kind(layer: usize) -> Option<GemmaAttention> {
    if layer >= TEXT_NUM_LAYERS {
        return None;
    }
    Some(if FULL_ATTENTION_LAYERS.contains(&layer) {
        GemmaAttention::Full
    } else {
        GemmaAttention::Sliding
    })
}

pub fn weights_file(dir: &Path) -> Option<PathBuf> {
    [WEIGHTS_FILE, TEXT_WEIGHTS_FILE]
        .iter()
        .map(|f| dir.join(f))
        .find(|p| p.is_file())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GemmaQuantCache {
    Off,
    Hit,
    Built,
    Unwritable,
}

/// 임베딩 실행 모드.
/// - `CanonicalFull` (기본): 색인·검색·정규 벡터와 100% 동일한 전체 경로.
/// - `LocalPerforated`: 장문(`> 512`토큰) 문단 고정+확장, 오디오 유성 연속 청크(`HALO_LEFT_TOKENS=16`) 적용.
/// - `Auto`: 용도([`EmbedIntent`])와 입력으로 둘 가운데 하나를 고른다 ([`EmbedMode::resolve`], [`GemmaEmbedder::embed_parts_auto`]).
///   천공은 코사인을 |Δpeak| 0.16 까지 옮기므로 서버 · 원장 · 작은 크롭 · 짧은 질의는 늘 전체 경로다. 용도 없이 임베더에
///   그대로 들어온 `Auto` 는 `CanonicalFull` 로 돈다 (정하지 않은 용도는 천공하지 않는다)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbedMode {
    #[default]
    CanonicalFull,
    LocalPerforated,
    Auto,
}

/// 벡터를 어디에 쓰나: [`EmbedMode::Auto`] 가 천공을 허락하는지 정한다
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EmbedIntent {
    /// 서버 제출(Outbox / Vectorize) · 정준 원장 봉인 · 작은 버튼 / 칸 크롭 비교: 언제나 `CanonicalFull`
    CanonicalShared,
    /// 기기 안 실시간 탐색 · 화면 / 비디오 감시 · 오디오 구간 · 로컬 장문 초안 발췌
    LocalExplore,
}

/// 이 슈퍼셀 수 이하의 이미지 크롭은 천공하지 않는다 (UI 요소 대조 · 혼동 쌍 정리는 칸 하나하나가 답이다)
pub const SMALL_CROP_SUPERCELL_MAX: usize = 16;

impl EmbedMode {
    /// 실제로 돌 경로 (`CanonicalFull` 또는 `LocalPerforated`). 차례대로:
    /// 1. `CanonicalFull` 은 그대로, `LocalPerforated` 는 `CanonicalShared` 용도에서만 `CanonicalFull` 로 내린다
    /// 2. `Auto`: `CanonicalShared` → 전체. 이미지 크롭(`image_supercells`)은 작거나(≤ [`SMALL_CROP_SUPERCELL_MAX`]) GPU 면 전체,
    ///    아니면 천공. 오디오 · 비디오는 천공(유성 청크). 질의가 아닌 글이 [`LONG_DOC_PERFORATE_THRESHOLD`] 토큰을 넘으면
    ///    천공. 나머지(짧은 글 · 모든 질의)는 전체
    pub fn resolve(
        self,
        intent: EmbedIntent,
        role: Role,
        is_cpu_device: bool,
        token_len: usize,
        image_supercells: Option<usize>,
        has_audio_or_video: bool,
    ) -> Self {
        match self {
            Self::CanonicalFull => Self::CanonicalFull,
            Self::LocalPerforated if intent == EmbedIntent::CanonicalShared => Self::CanonicalFull,
            Self::LocalPerforated => Self::LocalPerforated,
            Self::Auto => {
                if intent == EmbedIntent::CanonicalShared {
                    return Self::CanonicalFull;
                }
                if let Some(sc) = image_supercells {
                    return if sc <= SMALL_CROP_SUPERCELL_MAX || !is_cpu_device {
                        Self::CanonicalFull
                    } else {
                        Self::LocalPerforated
                    };
                }
                if has_audio_or_video {
                    return Self::LocalPerforated;
                }
                if role != Role::Query && token_len > LONG_DOC_PERFORATE_THRESHOLD {
                    return Self::LocalPerforated;
                }
                Self::CanonicalFull
            }
        }
    }

    /// 로컬 SDS `Scope.secondary` / `ScopeKey.mode` 에만 붙이는 정밀도 지문 (봉투 cc 는 그대로): 천공 벡터의 통계가
    /// 전체 경로의 통계와 섞이지 않게 한다
    #[inline]
    pub fn sds_mode_suffix(self) -> &'static str {
        match self {
            Self::LocalPerforated => "+perf",
            Self::CanonicalFull | Self::Auto => "",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitchingPolicy {
    WarmCacheHysteresis { budget_bytes: u64 },
    StrictThreeWay,
}

impl Default for SwitchingPolicy {
    fn default() -> Self {
        Self::WarmCacheHysteresis {
            budget_bytes: 512 << 20,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SlotStats {
    pub audio_loads: u64,
    pub vision_loads: u64,
    pub text_loads: u64,
    pub evictions: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelayModality {
    Audio,
    Vision,
}

/// Ephemeral host-staged soft-token relay buffer (`[N, 512]` F32), zeroized automatically on drop.
#[derive(Debug, Clone)]
pub struct SoftTokenRelayBuf {
    data: Vec<f32>,
    pub tokens: usize,
    pub dim: usize,
    pub modality: RelayModality,
}

impl SoftTokenRelayBuf {
    pub fn from_tensor(t: &Tensor, modality: RelayModality) -> candle_core::Result<Self> {
        let (tokens, dim) = t.dims2()?;
        let data = t
            .to_device(&Device::Cpu)?
            .to_dtype(DType::F32)?
            .contiguous()?
            .flatten_all()?
            .to_vec1::<f32>()?;
        Ok(Self {
            data,
            tokens,
            dim,
            modality,
        })
    }

    pub fn from_raw(data: Vec<f32>, tokens: usize, dim: usize, modality: RelayModality) -> Self {
        debug_assert_eq!(data.len(), tokens * dim);
        Self {
            data,
            tokens,
            dim,
            modality,
        }
    }

    pub fn to_tensor(&self, device: &Device) -> candle_core::Result<Tensor> {
        Tensor::from_vec(self.data.clone(), (self.tokens, self.dim), device)
    }

    pub fn data(&self) -> &[f32] {
        &self.data
    }

    pub fn wipe(&mut self) {
        self.data.zeroize();
        self.tokens = 0;
    }
}

impl Drop for SoftTokenRelayBuf {
    fn drop(&mut self) {
        self.wipe();
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GemmaLoadOptions {
    pub quant: QuantRecipe,
    pub kernel: Kernel,
    pub encoder: QuantEncoder,
    pub tower_bits: Option<Bits>,
    pub vision_quant: Option<TowerQuantPlan>,
    pub audio_quant: Option<TowerQuantPlan>,
    pub load_vision_on_init: bool,
    pub load_audio_on_init: bool,
    pub switching: SwitchingPolicy,
}

impl GemmaLoadOptions {
    /// CPU-optimized preset: `Q8_0` uniform text backbone packed into `PackedQ8W` (`NR = 32`) + 3-Way switching.
    pub fn cpu_packed() -> Self {
        Self {
            quant: QuantRecipe::Uniform {
                groups: crate::quant::ProjGroup::ALL.to_vec(),
                bits: Bits::Q8_0,
            },
            kernel: Kernel::CpuPacked,
            switching: SwitchingPolicy::StrictThreeWay,
            ..Default::default()
        }
    }
}

pub enum GemmaPart<'a> {
    Text(&'a str),
    Image(&'a RgbImage),
    Video(&'a [RgbImage]),
    /// 16 kHz mono f32 PCM audio (40 ms per token, capped at 30 s = 480,000 samples).
    Audio(&'a [f32]),
    /// Tactile gel-pad Laplacian curvature / pressure grid normalized for shared 768d embedding.
    TactileCurvature(&'a [f32]),
    /// 4 kHz structural vibration or contact acoustic spectrum bins for shared 768d embedding.
    AudioVibro4kHz(&'a [f32]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowType {
    Bf16,
    F16,
    F32,
}

impl RowType {
    fn width(self) -> usize {
        match self {
            Self::Bf16 | Self::F16 => 2,
            Self::F32 => 4,
        }
    }
}

/// Host-mmaped token embedding table (`0 B` GPU VRAM for the full matrix).
pub struct GemmaTokenTable {
    file: MmapedSafetensors,
    name: String,
    rows: usize,
    cols: usize,
    kind: RowType,
    pinned: RwLock<HashMap<u32, Box<[f32]>>>,
    device: Device,
}

impl GemmaTokenTable {
    pub fn open(model_file: &Path, rows: usize, cols: usize, device: &Device) -> candle_core::Result<Self> {
        Self::open_named(model_file, EMBED_TOKENS, rows, cols, device)
    }

    pub fn open_named(
        model_file: &Path,
        name: &str,
        rows: usize,
        cols: usize,
        device: &Device,
    ) -> candle_core::Result<Self> {
        let file = unsafe { MmapedSafetensors::new(model_file)? };
        let (kind, shape) = {
            let view = file.get(name)?;
            let kind = match view.dtype() {
                SafeDtype::BF16 => RowType::Bf16,
                SafeDtype::F16 => RowType::F16,
                SafeDtype::F32 => RowType::F32,
                other => {
                    return Err(candle_core::Error::Msg(format!(
                        "{name}: unsupported token dtype {other:?}"
                    )));
                }
            };
            (kind, view.shape().to_vec())
        };
        if shape != [rows, cols] {
            return Err(candle_core::Error::Msg(format!(
                "{name}: shape mismatch {shape:?}, expected [{rows}, {cols}]"
            )));
        }
        Ok(Self {
            file,
            name: name.to_string(),
            rows,
            cols,
            kind,
            pinned: RwLock::new(HashMap::new()),
            device: device.clone(),
        })
    }

    pub fn pin(&self, ids: &[u32]) -> candle_core::Result<()> {
        let mut pinned = self.pinned.write().unwrap_or_else(|p| p.into_inner());
        let view = self.file.get(&self.name)?;
        let data = view.data();
        for &id in ids {
            if pinned.contains_key(&id) {
                continue;
            }
            let mut row = vec![0f32; self.cols];
            self.read_row(data, id, &mut row)?;
            pinned.insert(id, row.into_boxed_slice());
        }
        Ok(())
    }

    pub fn pinned_len(&self) -> usize {
        self.pinned.read().unwrap_or_else(|p| p.into_inner()).len()
    }

    pub fn table_mode(&self) -> &'static str {
        "mapped"
    }

    pub fn resident_table_bytes(&self) -> usize {
        self.pinned_len() * self.cols * std::mem::size_of::<f32>()
    }

    pub fn rows(&self, ids: &[u32]) -> candle_core::Result<Tensor> {
        let mut out = vec![0f32; ids.len() * self.cols];
        let pinned = self.pinned.read().unwrap_or_else(|p| p.into_inner());
        let mut data: Option<&[u8]> = None;
        let view;
        if ids.iter().any(|id| !pinned.contains_key(id)) {
            view = self.file.get(&self.name)?;
            data = Some(view.data());
        }
        for (i, &id) in ids.iter().enumerate() {
            let dst = &mut out[i * self.cols..(i + 1) * self.cols];
            match pinned.get(&id) {
                Some(row) => dst.copy_from_slice(row),
                None => self.read_row(data.expect("mmap slice initialized"), id, dst)?,
            }
        }
        Tensor::from_vec(out, (ids.len(), self.cols), &self.device)
    }

    fn read_row(&self, data: &[u8], id: u32, dst: &mut [f32]) -> candle_core::Result<()> {
        let id = id as usize;
        if id >= self.rows {
            return Err(candle_core::Error::Msg(format!(
                "token id {id} out of range {}",
                self.rows
            )));
        }
        let w = self.kind.width();
        let start = id * self.cols * w;
        let bytes = data.get(start..start + self.cols * w).ok_or_else(|| {
            candle_core::Error::Msg(format!("{}: truncated file at row {id}", self.name))
        })?;
        match self.kind {
            RowType::Bf16 => {
                for (d, b) in dst.iter_mut().zip(bytes.chunks_exact(2)) {
                    *d = f32::from_bits((u16::from_le_bytes([b[0], b[1]]) as u32) << 16);
                }
            }
            RowType::F16 => {
                for (d, b) in dst.iter_mut().zip(bytes.chunks_exact(2)) {
                    *d = half::f16::from_bits(u16::from_le_bytes([b[0], b[1]])).to_f32();
                }
            }
            RowType::F32 => {
                for (d, b) in dst.iter_mut().zip(bytes.chunks_exact(4)) {
                    *d = f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
                }
            }
        }
        Ok(())
    }
}

struct RmsNorm {
    weight: Option<Tensor>,
    weight_cpu: Option<Vec<f32>>,
}

impl RmsNorm {
    fn new(weight: Option<Tensor>) -> candle_core::Result<Self> {
        let weight_cpu = match &weight {
            Some(w) if w.device().is_cpu() => Some(
                w.to_dtype(DType::F32)?
                    .contiguous()?
                    .flatten_all()?
                    .to_vec1::<f32>()?,
            ),
            _ => None,
        };
        Ok(Self { weight, weight_cpu })
    }

    fn forward(&self, x: &Tensor) -> candle_core::Result<Tensor> {
        if let Some(w) = &self.weight {
            if !x.device().is_cpu() && accel_op_ok(x.device(), AccelOp::DecoderOps) {
                if let Ok(y) = candle_core::decoder_ops::rmsnorm_fused(x, w, RMS_EPS as f32, false) {
                    return Ok(y);
                }
            }
        }
        if x.device().is_cpu() && x.dtype() == DType::F32 {
            let dims = x.dims();
            if let Some(&h) = dims.last() {
                if h > 0 && (self.weight.is_none() || self.weight_cpu.is_some()) {
                    let x_vec = x.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
                    let mut out = vec![0.0f32; x_vec.len()];
                    premium_discount_cpu_kernels::par_rms_norm_f32(
                        &x_vec,
                        h,
                        self.weight_cpu.as_deref(),
                        RMS_EPS as f32,
                        &mut out,
                    );
                    return Tensor::from_vec(out, dims, x.device());
                }
            }
        }
        let mean_sq = x.sqr()?.mean_keepdim(D::Minus1)?;
        let inv = mean_sq.affine(1.0, RMS_EPS)?.powf(-0.5)?;
        let y = x.broadcast_mul(&inv)?;
        match &self.weight {
            Some(w) => y.broadcast_mul(w),
            None => Ok(y),
        }
    }
}

struct RopeCacheEntry {
    cos: Tensor,
    sin: Tensor,
    cos_half: Tensor,
    sin_half: Tensor,
}

fn rope_tables(theta: f64, head_dim: usize, seq: usize, dev: &Device) -> candle_core::Result<RopeCacheEntry> {
    let half = head_dim / 2;
    let inv: Vec<f32> = (0..half)
        .map(|i| (1.0 / theta.powf((2 * i) as f64 / head_dim as f64)) as f32)
        .collect();
    let mut cos = vec![0f32; seq * head_dim];
    let mut sin = vec![0f32; seq * head_dim];
    let mut cos_h = vec![0f32; seq * half];
    let mut sin_h = vec![0f32; seq * half];
    for t in 0..seq {
        let base = t * head_dim;
        let hbase = t * half;
        let tf = t as f32;
        for (i, &f) in inv.iter().enumerate() {
            let (s, c) = (tf * f).sin_cos();
            cos[base + i] = c;
            cos[base + half + i] = c;
            sin[base + i] = s;
            sin[base + half + i] = s;
            cos_h[hbase + i] = c;
            sin_h[hbase + i] = s;
        }
    }
    Ok(RopeCacheEntry {
        cos: Tensor::from_vec(cos, (seq, head_dim), dev)?,
        sin: Tensor::from_vec(sin, (seq, head_dim), dev)?,
        cos_half: Tensor::from_vec(cos_h, (seq, half), dev)?,
        sin_half: Tensor::from_vec(sin_h, (seq, half), dev)?,
    })
}

fn apply_rope(x: &Tensor, rope: &RopeCacheEntry) -> candle_core::Result<Tensor> {
    if !x.device().is_cpu() && accel_op_ok(x.device(), AccelOp::Rope) {
        let bhtd = x.transpose(1, 2)?.contiguous()?;
        if let Ok(y) = candle_nn::rotary_emb::rope(&bhtd, &rope.cos_half, &rope.sin_half) {
            return y.transpose(1, 2);
        }
    }
    let d = x.dim(D::Minus1)?;
    let x1 = x.narrow(D::Minus1, 0, d / 2)?;
    let x2 = x.narrow(D::Minus1, d / 2, d / 2)?;
    let rotated = Tensor::cat(&[&x2.neg()?, &x1], D::Minus1)?;
    let cos = rope.cos.unsqueeze(0)?.unsqueeze(2)?;
    let sin = rope.sin.unsqueeze(0)?.unsqueeze(2)?;
    x.broadcast_mul(&cos)?.broadcast_add(&rotated.broadcast_mul(&sin)?)
}

fn repeat_kv(x: Tensor, reps: usize) -> candle_core::Result<Tensor> {
    if reps == 1 {
        return Ok(x);
    }
    let (b, kv, t, d) = x.dims4()?;
    x.unsqueeze(2)?
        .expand((b, kv, reps, t, d))?
        .contiguous()?
        .reshape((b, kv * reps, t, d))
}

fn attention_mask(t: usize, sliding: bool, bidirectional: bool, dev: &Device) -> candle_core::Result<Tensor> {
    let mut v = vec![0f32; t * t];
    for q in 0..t {
        for k in 0..t {
            let causal_ok = bidirectional || k <= q;
            let window_ok = !sliding
                || if bidirectional {
                    q.abs_diff(k) <= BIDIRECTIONAL_SLIDING_WINDOW
                } else {
                    k + SLIDING_WINDOW > q
                };
            if !(causal_ok && window_ok) {
                v[q * t + k] = MASKED;
            }
        }
    }
    Tensor::from_vec(v, (t, t), dev)
}

fn attention_mask_batch(
    lengths: &[usize],
    t_max: usize,
    sliding: bool,
    bidirectional: bool,
    dev: &Device,
) -> candle_core::Result<Tensor> {
    let b = lengths.len();
    let stride = t_max * t_max;
    let mut v = vec![0f32; b * stride];
    for (bi, &raw_len) in lengths.iter().enumerate() {
        let valid_len = raw_len.min(t_max);
        let base = bi * stride;
        for q in 0..t_max {
            for k in 0..t_max {
                let ok = if q >= valid_len {
                    k == q
                } else {
                    let key_ok = k < valid_len;
                    let causal_ok = bidirectional || k <= q;
                    let window_ok = !sliding
                        || if bidirectional {
                            q.abs_diff(k) <= BIDIRECTIONAL_SLIDING_WINDOW
                        } else {
                            k + SLIDING_WINDOW > q
                        };
                    key_ok && causal_ok && window_ok
                };
                if !ok {
                    v[base + q * t_max + k] = MASKED;
                }
            }
        }
    }
    Tensor::from_vec(v, (b, 1, t_max, t_max), dev)
}

struct SelfAttention {
    q_proj: Lin,
    k_proj: Lin,
    v_proj: Lin,
    o_proj: Lin,
    q_norm: RmsNorm,
    k_norm: RmsNorm,
    v_norm: RmsNorm,
    heads: usize,
    kv_heads: usize,
    head_dim: usize,
}

/// Zero-allocation CPU F32 streaming bidirectional sliding-window attention (`|qi - ki| <= window`).
/// Eliminates `[t, t]` score/mask allocation (256 MB at `t = 8192`) while matching dense masked softmax.
fn stream_sliding_window_attention_f32(
    q: &[f32],
    k: &[f32],
    v: &[f32],
    seq_len: usize,
    heads: usize,
    kv_heads: usize,
    head_dim: usize,
    window: usize,
    out: &mut [f32],
) {
    let reps = (heads / kv_heads.max(1)).max(1);
    let q_stride = heads * head_dim;
    let kv_stride = kv_heads * head_dim;
    out.fill(0.0);

    for qi in 0..seq_len {
        let k_start = qi.saturating_sub(window);
        let k_end = (qi + window + 1).min(seq_len);
        for h in 0..heads {
            let kvh = h / reps;
            let q_off = qi * q_stride + h * head_dim;
            let q_row = &q[q_off..q_off + head_dim];
            let o_row = &mut out[q_off..q_off + head_dim];

            let mut m = f32::NEG_INFINITY;
            let mut l = 0.0f32;
            for ki in k_start..k_end {
                let kv_off = ki * kv_stride + kvh * head_dim;
                let s = premium_discount_cpu_kernels::dot_f32_simd(q_row, &k[kv_off..kv_off + head_dim]);
                let v_row = &v[kv_off..kv_off + head_dim];
                if s > m {
                    let corr = if m.is_finite() { (m - s).exp() } else { 0.0 };
                    l = l * corr + 1.0;
                    for d in 0..head_dim {
                        o_row[d] = o_row[d] * corr + v_row[d];
                    }
                    m = s;
                } else {
                    let w = (s - m).exp();
                    l += w;
                    for d in 0..head_dim {
                        o_row[d] += w * v_row[d];
                    }
                }
            }
            if l > 0.0 {
                let inv_l = 1.0 / l;
                for d in 0..head_dim {
                    o_row[d] *= inv_l;
                }
            }
        }
    }
}

impl SelfAttention {
    fn forward(
        &self,
        x: &Tensor,
        rope: &RopeCacheEntry,
        mask: Option<&Tensor>,
        sliding_window: Option<usize>,
    ) -> candle_core::Result<Tensor> {
        let (b, t, _) = x.dims3()?;
        let q = self.q_proj.forward(x)?.reshape((b, t, self.heads, self.head_dim))?;
        let q = apply_rope(&self.q_norm.forward(&q)?, rope)?;
        let k = self.k_proj.forward(x)?.reshape((b, t, self.kv_heads, self.head_dim))?;
        let k = apply_rope(&self.k_norm.forward(&k)?, rope)?;
        let v = self.v_proj.forward(x)?.reshape((b, t, self.kv_heads, self.head_dim))?;
        let v = self.v_norm.forward(&v)?;

        if b == 1 && x.device().is_cpu() && x.dtype() == DType::F32 {
            if mask.is_none() && sliding_window.is_none() {
                let q_vec = q.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
                let k_vec = k.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
                let v_vec = v.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
                let mut out = vec![0.0f32; t * self.heads * self.head_dim];
                let cfg = premium_discount_cpu_kernels::CpuStreamAttnCfg {
                    num_heads: self.heads,
                    num_kv_heads: self.kv_heads,
                    head_dim: self.head_dim,
                    scale: 1.0,
                    causal: false,
                    past_offset: 0,
                };
                premium_discount_cpu_kernels::stream_attention_f32(&q_vec, &k_vec, &v_vec, t, t, &cfg, &mut out);
                let out = Tensor::from_vec(out, (1, t, self.heads * self.head_dim), x.device())?;
                return self.o_proj.forward(&out);
            }
            if let Some(win) = sliding_window {
                let q_vec = q.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
                let k_vec = k.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
                let v_vec = v.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
                let mut out = vec![0.0f32; t * self.heads * self.head_dim];
                stream_sliding_window_attention_f32(
                    &q_vec,
                    &k_vec,
                    &v_vec,
                    t,
                    self.heads,
                    self.kv_heads,
                    self.head_dim,
                    win,
                    &mut out,
                );
                let out = Tensor::from_vec(out, (1, t, self.heads * self.head_dim), x.device())?;
                return self.o_proj.forward(&out);
            }
        }

        let q = q.transpose(1, 2)?.contiguous()?;
        let k = k.transpose(1, 2)?.contiguous()?;
        let v = v.transpose(1, 2)?.contiguous()?;

        if mask.is_none()
            && self.head_dim <= 256
            && !x.device().is_cpu()
            && accel_op_ok(x.device(), AccelOp::FlashAttn)
        {
            let cfg = candle_nn::flash_attn::FlashAttnConfig::new(1.0);
            if let Ok(out) = candle_nn::flash_attn::flash_attn_bhsd(&q, &k, &v, &cfg) {
                let out = out.transpose(1, 2)?.reshape((b, t, self.heads * self.head_dim))?;
                return self.o_proj.forward(&out);
            }
        }

        let reps = self.heads / self.kv_heads;
        let k = repeat_kv(k, reps)?;
        let v = repeat_kv(v, reps)?;
        let scores = q.matmul(&k.transpose(2, 3)?.contiguous()?)?;
        let scores = match mask {
            Some(m) => scores.broadcast_add(m)?,
            None => scores,
        };
        let probs = ops::softmax_last_dim(&scores)?;
        let out = probs.matmul(&v)?;
        let out = out.transpose(1, 2)?.reshape((b, t, self.heads * self.head_dim))?;
        self.o_proj.forward(&out)
    }
}

struct GemmaLayer {
    kind: GemmaAttention,
    attn: SelfAttention,
    gate: Lin,
    up: Lin,
    down: Lin,
    input_norm: RmsNorm,
    post_attn_norm: RmsNorm,
    pre_ff_norm: RmsNorm,
    post_ff_norm: RmsNorm,
    ple_gate: Lin,
    ple_proj: Lin,
    post_ple_norm: RmsNorm,
    layer_scalar: Tensor,
    layer_scalar_f32: Option<f32>,
}

impl GemmaLayer {
    fn forward(
        &self,
        h: &Tensor,
        ple: &Tensor,
        rope: &RopeCacheEntry,
        mask: Option<&Tensor>,
        sliding_window: Option<usize>,
    ) -> candle_core::Result<Tensor> {
        let x = self.input_norm.forward(h)?;
        let x = self.attn.forward(&x, rope, mask, sliding_window)?;
        let x = self.post_attn_norm.forward(&x)?;
        let (h, x) = if let Some(ref w) = self.pre_ff_norm.weight {
            if !h.device().is_cpu() && accel_op_ok(h.device(), AccelOp::DecoderOps) {
                match candle_core::decoder_ops::residual_rmsnorm_inplace(
                    h.clone(),
                    Some(&x),
                    w,
                    RMS_EPS as f32,
                    false,
                ) {
                    Ok((res, normed)) => (res, normed),
                    Err(_) => {
                        let h = h.broadcast_add(&x)?;
                        let x = self.pre_ff_norm.forward(&h)?;
                        (h, x)
                    }
                }
            } else {
                let h = h.broadcast_add(&x)?;
                let x = self.pre_ff_norm.forward(&h)?;
                (h, x)
            }
        } else {
            let h = h.broadcast_add(&x)?;
            let x = self.pre_ff_norm.forward(&h)?;
            (h, x)
        };

        let x = if x.device().is_cpu() && x.dtype() == DType::F32 {
            let g = self.gate.forward(&x)?;
            let u = self.up.forward(&x)?;
            let dims = g.dims();
            let gv = g.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
            let uv = u.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
            let mut out = vec![0.0f32; gv.len()];
            premium_discount_cpu_kernels::par_geglu_f32(&gv, &uv, &mut out);
            Tensor::from_vec(out, dims, x.device())?
        } else {
            self.gate.forward(&x)?.gelu()?.broadcast_mul(&self.up.forward(&x)?)?
        };
        let x = self.down.forward(&x)?;
        let x = self.post_ff_norm.forward(&x)?;
        let h = h.broadcast_add(&x)?;

        let g = if h.device().is_cpu() && h.dtype() == DType::F32 {
            let g_pre = self.ple_gate.forward(&h)?;
            let dims = g_pre.dims();
            let gv = g_pre.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
            let pv = ple.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
            let mut out = vec![0.0f32; gv.len()];
            premium_discount_cpu_kernels::par_ple_gate_scale_f32(&gv, &pv, &mut out);
            Tensor::from_vec(out, dims, h.device())?
        } else {
            self.ple_gate.forward(&h)?.gelu()?.broadcast_mul(ple)?
        };
        let p = self.post_ple_norm.forward(&self.ple_proj.forward(&g)?)?;
        let h = h.broadcast_add(&p)?;
        if h.device().is_cpu() && h.dtype() == DType::F32 {
            if let Some(scalar) = self.layer_scalar_f32 {
                let dims = h.dims();
                let mut hv = h.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
                premium_discount_cpu_kernels::par_layer_scalar_f32(&mut hv, scalar);
                return Tensor::from_vec(hv, dims, h.device());
            }
        }
        h.broadcast_mul(&self.layer_scalar)
    }
}

fn layer_key(layer: usize, name: &str) -> String {
    format!("layers.{layer}.{name}")
}

#[derive(Debug, Clone, Copy)]
pub struct GemmaTextConfig {
    pub hidden_size: usize,
    pub intermediate_size: usize,
    pub num_layers: usize,
    pub num_heads: usize,
    pub num_kv_heads: usize,
    pub head_dim: usize,
    pub global_head_dim: usize,
    pub global_kv_heads: usize,
    pub vocab_size: usize,
    pub ple_dim: usize,
    pub output_dim: usize,
}

impl Default for GemmaTextConfig {
    fn default() -> Self {
        Self {
            hidden_size: TEXT_HIDDEN_SIZE,
            intermediate_size: INTERMEDIATE_SIZE,
            num_layers: TEXT_NUM_LAYERS,
            num_heads: TEXT_NUM_HEADS,
            num_kv_heads: TEXT_NUM_KV_HEADS,
            head_dim: TEXT_HEAD_DIM,
            global_head_dim: TEXT_GLOBAL_HEAD_DIM,
            global_kv_heads: TEXT_GLOBAL_KV_HEADS,
            vocab_size: TEXT_VOCAB_SIZE,
            ple_dim: PLE_DIM,
            output_dim: OUTPUT_DIM,
        }
    }
}

/// 24-layer Gemma4 text backbone projecting 512d tokens into 768d L2-normalized embeddings.
pub struct GemmaTextModel {
    cfg: GemmaTextConfig,
    tokens: Arc<GemmaTokenTable>,
    ple_proj: Linear,
    ple_norm: RmsNorm,
    layers: Vec<GemmaLayer>,
    norm: RmsNorm,
    projection: Linear,
    device: Device,
    bidirectional: bool,
    rope_cache: Mutex<HashMap<usize, (Arc<RopeCacheEntry>, Arc<RopeCacheEntry>)>>,
}

impl GemmaTextModel {
    pub fn load(model_file: &Path, device: &Device, bidirectional: bool) -> candle_core::Result<Self> {
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[model_file], DType::F32, device)? };
        let tokens = GemmaTokenTable::open(model_file, TEXT_VOCAB_SIZE, TEXT_HIDDEN_SIZE, device)?;
        Self::from_vb(&vb, tokens, device, bidirectional, &QuantRecipe::Off, Kernel::default(), None)
    }

    pub fn from_vb(
        vb: &VarBuilder,
        tokens: impl Into<Arc<GemmaTokenTable>>,
        device: &Device,
        bidirectional: bool,
        recipe: &QuantRecipe,
        kernel: Kernel,
        cache: Option<&mut QCache>,
    ) -> candle_core::Result<Self> {
        Self::from_vb_with_config(
            GemmaTextConfig::default(),
            vb,
            tokens,
            device,
            bidirectional,
            recipe,
            kernel,
            cache,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_vb_with_config(
        cfg: GemmaTextConfig,
        vb: &VarBuilder,
        tokens: impl Into<Arc<GemmaTokenTable>>,
        device: &Device,
        bidirectional: bool,
        recipe: &QuantRecipe,
        kernel: Kernel,
        cache: Option<&mut QCache>,
    ) -> candle_core::Result<Self> {
        Self::from_vb_with_config_and_encoder(
            cfg,
            vb,
            tokens,
            device,
            bidirectional,
            recipe,
            kernel,
            QuantEncoder::CandleFast,
            cache,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_vb_with_config_and_encoder(
        cfg: GemmaTextConfig,
        vb: &VarBuilder,
        tokens: impl Into<Arc<GemmaTokenTable>>,
        device: &Device,
        bidirectional: bool,
        recipe: &QuantRecipe,
        kernel: Kernel,
        encoder: QuantEncoder,
        mut cache: Option<&mut QCache>,
    ) -> candle_core::Result<Self> {
        let tokens = tokens.into();
        let lm = vb.pp("language_model");
        let ple = lm.pp("ple");
        let ple_proj = Linear::new(
            ple.pp("per_layer_model_projection")
                .get((cfg.num_layers * cfg.ple_dim, cfg.hidden_size), "weight")?,
            None,
        );
        let ple_norm = RmsNorm::new(Some(ple.pp("per_layer_projection_norm").get(cfg.ple_dim, "weight")?))?;
        let norm = RmsNorm::new(Some(lm.pp("norm").get(cfg.hidden_size, "weight")?))?;
        let projection = Linear::new(
            vb.get((cfg.output_dim, cfg.hidden_size), "language_model.embedding_projection.weight")?,
            None,
        );

        let mut layers = Vec::with_capacity(cfg.num_layers);
        for i in 0..cfg.num_layers {
            let l = lm.pp("layers").pp(i.to_string());
            let kind = if FULL_ATTENTION_LAYERS.contains(&i) || (cfg.num_layers < TEXT_NUM_LAYERS && i + 1 == cfg.num_layers) {
                GemmaAttention::Full
            } else {
                GemmaAttention::Sliding
            };
            let (head_dim, kv_heads) = match kind {
                GemmaAttention::Full => (cfg.global_head_dim, cfg.global_kv_heads),
                GemmaAttention::Sliding => (cfg.head_dim, cfg.num_kv_heads),
            };
            let a = l.pp("self_attn");
            let q_dim = cfg.num_heads * head_dim;
            let kv_dim = kv_heads * head_dim;
            let attn = SelfAttention {
                q_proj: load_lin_with_encoder(&a.pp("q_proj"), (q_dim, cfg.hidden_size), recipe.bits(i, Proj::Q), kernel, encoder, &mut cache, layer_key(i, "q_proj"))?,
                k_proj: load_lin_with_encoder(&a.pp("k_proj"), (kv_dim, cfg.hidden_size), recipe.bits(i, Proj::K), kernel, encoder, &mut cache, layer_key(i, "k_proj"))?,
                v_proj: load_lin_with_encoder(&a.pp("v_proj"), (kv_dim, cfg.hidden_size), recipe.bits(i, Proj::V), kernel, encoder, &mut cache, layer_key(i, "v_proj"))?,
                o_proj: load_lin_with_encoder(&a.pp("o_proj"), (cfg.hidden_size, q_dim), recipe.bits(i, Proj::O), kernel, encoder, &mut cache, layer_key(i, "o_proj"))?,
                q_norm: RmsNorm::new(Some(a.pp("q_norm").get(head_dim, "weight")?))?,
                k_norm: RmsNorm::new(Some(a.pp("k_norm").get(head_dim, "weight")?))?,
                v_norm: RmsNorm::new(None)?,
                heads: cfg.num_heads,
                kv_heads,
                head_dim,
            };
            let m = l.pp("mlp");
            let hidden_norm = |name: &str| -> candle_core::Result<RmsNorm> {
                RmsNorm::new(Some(l.pp(name).get(cfg.hidden_size, "weight")?))
            };
            let p = l.pp("ple_block");
            let layer_scalar = l.get(1, "layer_scalar")?;
            let layer_scalar_f32 = if device.is_cpu() {
                layer_scalar
                    .to_dtype(DType::F32)?
                    .contiguous()?
                    .flatten_all()?
                    .to_vec1::<f32>()?
                    .first()
                    .copied()
            } else {
                None
            };
            layers.push(GemmaLayer {
                kind,
                attn,
                gate: load_lin_with_encoder(&m.pp("gate_proj"), (cfg.intermediate_size, cfg.hidden_size), recipe.bits(i, Proj::Gate), kernel, encoder, &mut cache, layer_key(i, "gate_proj"))?,
                up: load_lin_with_encoder(&m.pp("up_proj"), (cfg.intermediate_size, cfg.hidden_size), recipe.bits(i, Proj::Up), kernel, encoder, &mut cache, layer_key(i, "up_proj"))?,
                down: load_lin_with_encoder(&m.pp("down_proj"), (cfg.hidden_size, cfg.intermediate_size), recipe.bits(i, Proj::Down), kernel, encoder, &mut cache, layer_key(i, "down_proj"))?,
                input_norm: hidden_norm("input_layernorm")?,
                post_attn_norm: hidden_norm("post_attention_layernorm")?,
                pre_ff_norm: hidden_norm("pre_feedforward_layernorm")?,
                post_ff_norm: hidden_norm("post_feedforward_layernorm")?,
                ple_gate: load_lin_with_encoder(
                    &p.pp("per_layer_input_gate"),
                    (cfg.ple_dim, cfg.hidden_size),
                    recipe.bits(i, Proj::PleGate),
                    kernel,
                    encoder,
                    &mut cache,
                    layer_key(i, "per_layer_input_gate"),
                )?,
                ple_proj: load_lin_with_encoder(
                    &p.pp("per_layer_projection"),
                    (cfg.hidden_size, cfg.ple_dim),
                    recipe.bits(i, Proj::PleProj),
                    kernel,
                    encoder,
                    &mut cache,
                    layer_key(i, "per_layer_projection"),
                )?,
                post_ple_norm: RmsNorm::new(Some(p.pp("post_per_layer_input_norm").get(cfg.hidden_size, "weight")?))?,
                layer_scalar,
                layer_scalar_f32,
            });
        }

        Ok(Self {
            cfg,
            tokens,
            ple_proj,
            ple_norm,
            layers,
            norm,
            projection,
            device: device.clone(),
            bidirectional,
            rope_cache: Mutex::new(HashMap::new()),
        })
    }

    fn cached_ropes(&self, t: usize) -> candle_core::Result<(Arc<RopeCacheEntry>, Arc<RopeCacheEntry>)> {
        if let Some(pair) = self.rope_cache.lock().unwrap_or_else(|p| p.into_inner()).get(&t) {
            return Ok(pair.clone());
        }
        let sliding = Arc::new(rope_tables(ROPE_THETA_SLIDING, self.cfg.head_dim, t, &self.device)?);
        let full = Arc::new(rope_tables(ROPE_THETA_FULL, self.cfg.global_head_dim, t, &self.device)?);
        let mut cache = self.rope_cache.lock().unwrap_or_else(|p| p.into_inner());
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(t, (sliding.clone(), full.clone()));
        Ok((sliding, full))
    }

    pub fn token_embeddings(&self, ids: &[u32]) -> candle_core::Result<Tensor> {
        self.tokens
            .rows(ids)?
            .affine((self.cfg.hidden_size as f64).sqrt(), 0.0)
    }

    pub fn quantized_tensors(&self) -> Vec<(String, &QTensor)> {
        let mut out = Vec::new();
        for (i, l) in self.layers.iter().enumerate() {
            let named: [(&str, &Lin); 9] = [
                ("q_proj", &l.attn.q_proj),
                ("k_proj", &l.attn.k_proj),
                ("v_proj", &l.attn.v_proj),
                ("o_proj", &l.attn.o_proj),
                ("gate_proj", &l.gate),
                ("up_proj", &l.up),
                ("down_proj", &l.down),
                ("per_layer_input_gate", &l.ple_gate),
                ("per_layer_projection", &l.ple_proj),
            ];
            for (name, lin) in named {
                if let Some(q) = lin.qtensor() {
                    out.push((layer_key(i, name), q));
                }
            }
        }
        out
    }

    pub fn layer_weight_bytes(&self) -> usize {
        self.layers
            .iter()
            .map(|l| {
                [
                    &l.attn.q_proj,
                    &l.attn.k_proj,
                    &l.attn.v_proj,
                    &l.attn.o_proj,
                    &l.gate,
                    &l.up,
                    &l.down,
                    &l.ple_gate,
                    &l.ple_proj,
                ]
                .iter()
                .map(|x| x.weight_bytes())
                .sum::<usize>()
            })
            .sum()
    }

    pub fn pin_tokens(&self, ids: &[u32]) -> candle_core::Result<()> {
        self.tokens.pin(ids)
    }

    pub fn token_table_mode(&self) -> &'static str {
        self.tokens.table_mode()
    }

    pub fn forward(&self, ids: &[u32]) -> candle_core::Result<Tensor> {
        let h = self.token_embeddings(ids)?.unsqueeze(0)?;
        self.forward_embeds(&h)
    }

    pub fn forward_embeds(&self, input: &Tensor) -> candle_core::Result<Tensor> {
        self.forward_embeds_with(input, &mut |_, _| Ok(()))
    }

    /// [`Self::forward_embeds`] that also shows the token vectors after every layer (0-based,
    /// before the final norm): what a word looks like fades towards the last layers.
    pub fn forward_embeds_with(&self, input: &Tensor, each: &mut dyn FnMut(usize, &Tensor) -> candle_core::Result<()>) -> candle_core::Result<Tensor> {
        let t = input.dim(1)?;
        let dev = &self.device;
        let mut h = input.clone();

        let ple = self
            .ple_proj
            .forward(&h)?
            .affine(1.0 / (self.cfg.hidden_size as f64).sqrt(), 0.0)?
            .reshape((1, t, self.cfg.num_layers, self.cfg.ple_dim))?;
        let ple = self.ple_norm.forward(&ple)?;

        let (rope_s, rope_f) = self.cached_ropes(t)?;
        let use_cpu_streaming_window =
            self.bidirectional && t > BIDIRECTIONAL_SLIDING_WINDOW + 1 && dev.is_cpu();
        let sliding_window = use_cpu_streaming_window.then_some(BIDIRECTIONAL_SLIDING_WINDOW);
        let mask_sliding = if self.bidirectional && (t <= BIDIRECTIONAL_SLIDING_WINDOW + 1 || use_cpu_streaming_window) {
            None
        } else {
            Some(attention_mask(t, true, self.bidirectional, dev)?)
        };
        let mask_full = if self.bidirectional {
            None
        } else {
            Some(attention_mask(t, false, false, dev)?)
        };

        for (i, layer) in self.layers.iter().enumerate() {
            let ple_i = ple.i((.., .., i, ..))?;
            h = match layer.kind {
                GemmaAttention::Full => layer.forward(&h, &ple_i, &rope_f, mask_full.as_ref(), None)?,
                GemmaAttention::Sliding => layer.forward(&h, &ple_i, &rope_s, mask_sliding.as_ref(), sliding_window)?,
            };
            each(i, &h)?;
        }
        self.norm.forward(&h)
    }

    pub fn embedding_projection_weight(&self) -> &Tensor {
        self.projection.weight()
    }

    pub fn embed(&self, ids: &[u32]) -> candle_core::Result<Vec<f32>> {
        self.embed_hidden(&self.forward(ids)?)
    }

    pub fn embed_hidden(&self, hidden: &Tensor) -> candle_core::Result<Vec<f32>> {
        let pooled_hidden = hidden.mean(1)?;
        let pooled = self.projection.forward(&pooled_hidden)?;
        let mut vec = pooled
            .to_device(&Device::Cpu)?
            .to_dtype(DType::F32)?
            .squeeze(0)?
            .to_vec1::<f32>()?;
        unit_64_inplace(&mut vec);
        Ok(vec)
    }

    pub fn forward_embeds_padded(&self, input: &Tensor, lengths: &[usize]) -> candle_core::Result<Tensor> {
        let (b, t_max, _) = input.dims3()?;
        if b == 1 {
            return self.forward_embeds(input);
        }
        if lengths.len() != b {
            candle_core::bail!("forward_embeds_padded length mismatch: b={b}, lengths={}", lengths.len());
        }
        let dev = &self.device;
        let mut h = input.clone();

        let ple = self
            .ple_proj
            .forward(&h)?
            .affine(1.0 / (self.cfg.hidden_size as f64).sqrt(), 0.0)?
            .reshape((b, t_max, self.cfg.num_layers, self.cfg.ple_dim))?;
        let ple = self.ple_norm.forward(&ple)?;

        let (rope_s, rope_f) = self.cached_ropes(t_max)?;
        let uniform_full = lengths.iter().all(|&l| l == t_max);
        let mask_sliding = if self.bidirectional && uniform_full && t_max <= BIDIRECTIONAL_SLIDING_WINDOW + 1 {
            None
        } else {
            Some(attention_mask_batch(lengths, t_max, true, self.bidirectional, dev)?)
        };
        let mask_full = if self.bidirectional && uniform_full {
            None
        } else {
            Some(attention_mask_batch(lengths, t_max, false, self.bidirectional, dev)?)
        };

        for (i, layer) in self.layers.iter().enumerate() {
            let ple_i = ple.i((.., .., i, ..))?;
            h = match layer.kind {
                GemmaAttention::Full => layer.forward(&h, &ple_i, &rope_f, mask_full.as_ref(), None)?,
                GemmaAttention::Sliding => layer.forward(&h, &ple_i, &rope_s, mask_sliding.as_ref(), None)?,
            };
        }
        self.norm.forward(&h)
    }

    pub fn embed_hidden_batch(&self, hidden: &Tensor, lengths: &[usize]) -> candle_core::Result<Vec<Vec<f32>>> {
        let (b, t_max, _) = hidden.dims3()?;
        if lengths.len() != b {
            candle_core::bail!("embed_hidden_batch length mismatch: b={b}, lengths={}", lengths.len());
        }
        if b == 1 && lengths[0] == t_max {
            return Ok(vec![self.embed_hidden(hidden)?]);
        }
        let pooled = if lengths.iter().all(|&l| l == t_max) {
            hidden.mean(1)?
        } else {
            let mut mask = vec![0.0f32; b * t_max];
            for (bi, &len) in lengths.iter().enumerate() {
                let l = len.clamp(1, t_max);
                let inv = 1.0f32 / (l as f32);
                for t in 0..l {
                    mask[bi * t_max + t] = inv;
                }
            }
            let w = Tensor::from_vec(mask, (b, t_max, 1), hidden.device())?;
            hidden.broadcast_mul(&w)?.sum(1)?
        };
        let projected = self.projection.forward(&pooled)?;
        let out_dim = self.cfg.output_dim;
        let flat = projected
            .to_device(&Device::Cpu)?
            .to_dtype(DType::F32)?
            .contiguous()?
            .flatten_all()?
            .to_vec1::<f32>()?;
        Ok(flat
            .chunks_exact(out_dim)
            .map(|c| {
                let mut v = c.to_vec();
                unit_64_inplace(&mut v);
                v
            })
            .collect())
    }

    pub fn embed_embeds_batch(
        &self,
        items: &[Tensor],
        watch: Option<&EpochWatch<'_>>,
    ) -> Result<Vec<Vec<f32>>> {
        const MAX_BATCH: usize = 16;
        const MAX_LEN_BUCKET: usize = 512;
        const MAX_TOKENS_PER_BUCKET: usize = 4096;

        if items.is_empty() {
            return Ok(Vec::new());
        }
        if items.len() == 1 {
            if let Some(w) = watch {
                w.check().map_err(anyhow::Error::new)?;
            }
            let hidden = self.forward_embeds(&items[0].unsqueeze(0)?)?;
            return Ok(vec![self.embed_hidden(&hidden)?]);
        }

        let mut indexed: Vec<(usize, usize)> = items
            .iter()
            .enumerate()
            .map(|(i, t)| Ok((i, t.dim(0)?)))
            .collect::<candle_core::Result<_>>()?;
        indexed.sort_by_key(|&(i, l)| (l, i));

        let mut out: Vec<Option<Vec<f32>>> = vec![None; items.len()];
        let mut cursor = 0usize;
        while cursor < indexed.len() {
            let (first_idx, first_len) = indexed[cursor];
            if first_len > MAX_LEN_BUCKET {
                if let Some(w) = watch {
                    w.check().map_err(anyhow::Error::new)?;
                }
                let hidden = self.forward_embeds(&items[first_idx].unsqueeze(0)?)?;
                out[first_idx] = Some(self.embed_hidden(&hidden)?);
                cursor += 1;
                continue;
            }
            let min_bound = first_len.max(16) * 2;
            let mut end = cursor + 1;
            while end < indexed.len() {
                let (_, len) = indexed[end];
                let next_count = end - cursor + 1;
                if len > MAX_LEN_BUCKET
                    || next_count > MAX_BATCH
                    || len > min_bound
                    || next_count * len > MAX_TOKENS_PER_BUCKET
                {
                    break;
                }
                end += 1;
            }

            if let Some(w) = watch {
                w.check().map_err(anyhow::Error::new)?;
            }
            let slice = &indexed[cursor..end];
            if slice.len() == 1 {
                let (idx, _) = slice[0];
                let hidden = self.forward_embeds(&items[idx].unsqueeze(0)?)?;
                out[idx] = Some(self.embed_hidden(&hidden)?);
            } else {
                let t_max = slice.iter().map(|&(_, l)| l).max().unwrap_or(1);
                let h = items[slice[0].0].dim(1)?;
                let mut rows = Vec::with_capacity(slice.len());
                let mut lengths = Vec::with_capacity(slice.len());
                for &(idx, len) in slice {
                    let row = &items[idx];
                    if len < t_max {
                        let pad = Tensor::zeros((t_max - len, h), row.dtype(), &self.device)?;
                        rows.push(Tensor::cat(&[row, &pad], 0)?);
                    } else {
                        rows.push(row.clone());
                    }
                    lengths.push(len);
                }
                let batch_in = Tensor::stack(&rows, 0)?;
                let hidden = self.forward_embeds_padded(&batch_in, &lengths)?;
                let vecs = self.embed_hidden_batch(&hidden, &lengths)?;
                for (&(idx, _), vec) in slice.iter().zip(vecs.into_iter()) {
                    out[idx] = Some(vec);
                }
            }
            cursor = end;
        }

        out.into_iter()
            .enumerate()
            .map(|(i, v)| v.ok_or_else(|| anyhow!("missing batched embedding for item {i}")))
            .collect()
    }
}

enum EmbedderBackend {
    Model {
        tokenizer: Tokenizer,
        text_cfg: GemmaTextConfig,
        slot0_tokens: Arc<GemmaTokenTable>,
        slot_a: Mutex<Option<Arc<AudioTower>>>,
        slot_v: Mutex<Option<Arc<VisionTower>>>,
        slot_t: Mutex<Option<Arc<GemmaTextModel>>>,
        weights: PathBuf,
        device: Device,
        quant_cache: GemmaQuantCache,
        quant_recipe: QuantRecipe,
        encoder: QuantEncoder,
        vision_plan: TowerQuantPlan,
        audio_plan: TowerQuantPlan,
        kernel: Kernel,
        switching: SwitchingPolicy,
        stats: Mutex<SlotStats>,
        #[cfg(test)]
        test_vision_layers: Option<usize>,
    },
    /// Explicit deterministic 768d unit-vector projection backend for zero-checkpoint Tier 1 & diag unit tests.
    Deterministic768 { seed: u64 },
}

/// Unified 768d multimodal embedder shared across `louis-vision`, `premium-discount`, and `logis-center`.
pub struct GemmaEmbedder {
    backend: EmbedderBackend,
}

impl GemmaEmbedder {
    pub fn load(dir: &Path) -> Result<Self> {
        Self::load_with(dir, GemmaLoadOptions::default())
    }

    pub fn load_with(dir: &Path, options: GemmaLoadOptions) -> Result<Self> {
        let device = device_from_env_or_cpu();
        Self::load_with_on(dir, options, device)
    }

    pub fn load_with_on(dir: &Path, options: GemmaLoadOptions, device: Device) -> Result<Self> {
        Self::load_with_config_on(dir, GemmaTextConfig::default(), options, device)
    }

    pub fn load_with_config_on(
        dir: &Path,
        text_cfg: GemmaTextConfig,
        mut options: GemmaLoadOptions,
        device: Device,
    ) -> Result<Self> {
        if device.is_cpu()
            && options.kernel == Kernel::Dequant
            && std::env::var("LV_EMBED_CPU_KERNEL")
                .is_ok_and(|v| v.trim().eq_ignore_ascii_case("packed"))
        {
            options.kernel = Kernel::CpuPacked;
        }
        let tokenizer = Tokenizer::from_file(dir.join(TOKENIZER_FILE))
            .map_err(|e| anyhow!("failed to load embeddinggemma tokenizer: {e}"))?;
        let weights = weights_file(dir)
            .ok_or_else(|| anyhow!("missing {WEIGHTS_FILE} or {TEXT_WEIGHTS_FILE} in {}", dir.display()))?;
        let slot0_tokens = Arc::new(GemmaTokenTable::open(
            &weights,
            text_cfg.vocab_size,
            text_cfg.hidden_size,
            &device,
        )?);
        let mut pin_ids = vec![BOS_ID, EOS_ID, BOI_ID, EOI_ID, BOA_ID, EOA_ID];
        for prompt in [PROMPT_QUERY, PROMPT_DOCUMENT, PROMPT_SIMILARITY, PROMPT_FACTCHECK] {
            if let Ok(enc) = tokenizer.encode(prompt, false) {
                pin_ids.extend_from_slice(enc.get_ids());
            }
        }
        pin_ids.sort_unstable();
        pin_ids.dedup();
        let valid_pin: Vec<u32> = pin_ids
            .into_iter()
            .filter(|&id| (id as usize) < text_cfg.vocab_size)
            .collect();
        slot0_tokens.pin(&valid_pin)?;

        let (text_model, quant_cache) = load_text_slot_model(
            &weights,
            &device,
            text_cfg,
            Arc::clone(&slot0_tokens),
            &options.quant,
            options.kernel,
            options.encoder,
        )?;

        let vision_plan = options.vision_quant.clone().unwrap_or_else(|| TowerQuantPlan {
            default_bits: options.tower_bits,
            keep_f32_layers: TowerQuant::default_keep("vision"),
            group_overrides: Vec::new(),
            encoder: options.encoder,
        });
        let audio_plan = options.audio_quant.clone().unwrap_or_else(|| TowerQuantPlan {
            default_bits: options.tower_bits,
            keep_f32_layers: TowerQuant::default_keep("audio"),
            group_overrides: Vec::new(),
            encoder: options.encoder,
        });

        let vision_opt = if options.load_vision_on_init {
            Some(Arc::new(load_vision_tower(&weights, &device, &vision_plan, options.kernel)?))
        } else {
            None
        };
        let audio_opt = if options.load_audio_on_init {
            Some(Arc::new(load_audio_tower(&weights, &device, &audio_plan, options.kernel)?))
        } else {
            None
        };

        let mut initial_stats = SlotStats {
            audio_loads: u64::from(audio_opt.is_some()),
            vision_loads: u64::from(vision_opt.is_some()),
            text_loads: 1,
            evictions: 0,
        };
        let slot_t_init = if matches!(options.switching, SwitchingPolicy::StrictThreeWay)
            && (vision_opt.is_some() || audio_opt.is_some())
        {
            initial_stats.evictions += 1;
            None
        } else {
            Some(Arc::new(text_model))
        };

        Ok(Self {
            backend: EmbedderBackend::Model {
                tokenizer,
                text_cfg,
                slot0_tokens,
                slot_a: Mutex::new(audio_opt),
                slot_v: Mutex::new(vision_opt),
                slot_t: Mutex::new(slot_t_init),
                weights,
                device,
                quant_cache,
                quant_recipe: options.quant,
                encoder: options.encoder,
                vision_plan,
                audio_plan,
                kernel: options.kernel,
                switching: options.switching,
                stats: Mutex::new(initial_stats),
                #[cfg(test)]
                test_vision_layers: None,
            },
        })
    }

    /// Explicit deterministic 768d unit-vector embedder for zero-checkpoint unit & harness tests.
    pub fn deterministic_for_tests(seed: u64) -> Self {
        Self {
            backend: EmbedderBackend::Deterministic768 { seed },
        }
    }

    /// HoldGate yield: releases `Slot A`, `Slot V`, and `Slot T` and trims GPU pool,
    /// leaving `Slot 0` (`GemmaTokenTable` host mmap) intact at `0 B` GPU VRAM.
    pub fn release_all_slots_for_hold_gate(&self) {
        if let EmbedderBackend::Model {
            slot_a,
            slot_v,
            slot_t,
            device,
            stats,
            ..
        } = &self.backend
        {
            let mut evicted = 0u64;
            if slot_a.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() {
                evicted += 1;
            }
            if slot_v.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() {
                evicted += 1;
            }
            if slot_t.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() {
                evicted += 1;
            }
            if evicted > 0 {
                stats.lock().unwrap_or_else(|p| p.into_inner()).evictions += evicted;
                trim_gpu_pool_scoped(device, PurgeScope::TaskEnd);
            }
        }
    }

    /// Drops `Slot T` (text backbone) while keeping `Slot V` (vision tower) and `Slot 0` (host mmap) intact.
    pub fn unload_text_slot(&self) {
        if let EmbedderBackend::Model {
            slot_t,
            device,
            stats,
            ..
        } = &self.backend
        {
            if slot_t.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() {
                stats.lock().unwrap_or_else(|p| p.into_inner()).evictions += 1;
                trim_gpu_pool_scoped(device, PurgeScope::Phase);
            }
        }
    }

    pub fn has_vision_slot(&self) -> bool {
        self.active_slots().1
    }

    pub fn has_text_slot(&self) -> bool {
        self.active_slots().2
    }

    /// Loads or returns `Slot V` (`VisionTower`) without evicting or touching `Slot T`.
    pub fn vision_tower_arc(&self) -> Result<Option<Arc<VisionTower>>> {
        match &self.backend {
            EmbedderBackend::Model {
                slot_v,
                weights,
                vision_plan,
                kernel,
                device,
                stats,
                #[cfg(test)]
                test_vision_layers,
                ..
            } => {
                let mut guard = slot_v.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(v) = guard.as_ref() {
                    return Ok(Some(Arc::clone(v)));
                }
                #[cfg(test)]
                let tower = if let Some(layers) = test_vision_layers {
                    Arc::new(VisionTower::synthetic_for_tests(*layers, device)?)
                } else {
                    Arc::new(load_vision_tower(weights, device, vision_plan, *kernel)?)
                };
                #[cfg(not(test))]
                let tower = Arc::new(load_vision_tower(weights, device, vision_plan, *kernel)?);
                stats.lock().unwrap_or_else(|p| p.into_inner()).vision_loads += 1;
                *guard = Some(Arc::clone(&tower));
                Ok(Some(tower))
            }
            EmbedderBackend::Deterministic768 { .. } => Ok(None),
        }
    }

    /// Loads or returns `Slot T` without evicting `Slot V`.
    fn text_model_arc(&self) -> Result<Option<Arc<GemmaTextModel>>> {
        let EmbedderBackend::Model { slot_t, weights, device, text_cfg, slot0_tokens, quant_recipe, kernel, encoder, stats, .. } = &self.backend else { return Ok(None) };
        let mut guard = slot_t.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(model) = guard.as_ref() {
            return Ok(Some(Arc::clone(model)));
        }
        let (loaded, _) = load_text_slot_model(weights, device, *text_cfg, Arc::clone(slot0_tokens), quant_recipe, *kernel, *encoder)?;
        let model = Arc::new(loaded);
        stats.lock().unwrap_or_else(|p| p.into_inner()).text_loads += 1;
        *guard = Some(Arc::clone(&model));
        Ok(Some(model))
    }

    /// One unit vector for every token of a picture, row by row, in the space of the text vectors: the picture goes through the vision tower and,
    /// framed as in an ordinary embedding, through the text model, and every token of the last layer is projected on its own. No head is needed.
    /// A token covers 48 x 48 pixels of the picture as it was resized to at most `max_tokens` of them; the shape of the picture is kept.
    /// Both models stay loaded, whatever the switching policy says: whoever asks picture after picture would load the text model every time.
    pub fn embed_image_tokens(&self, image: &RgbImage, max_tokens: usize) -> Result<((usize, usize), Vec<Vec<f32>>)> {
        let (Some(eyes), Some(text)) = (self.vision_tower_arc()?, self.text_model_arc()?) else {
            let grid = self.embed_dense_grid(image, max_tokens, None, None)?;
            return Ok((grid.grid, grid.patch_embeds.chunks_exact(OUTPUT_DIM).map(<[f32]>::to_vec).collect()));
        };
        let (height, width) = crate::gemma_vision::target_size(image.height, image.width, max_tokens)?;
        let side = crate::gemma_vision::SIDE_MULTIPLE;
        let (rows, columns) = (height / side, width / side);
        let soft = eyes.encode_image(image, max_tokens)?;
        if soft.dim(0)? != rows * columns {
            bail!("{} tokens for {rows} x {columns}", soft.dim(0)?);
        }
        let (open, close) = (text.token_embeddings(&[BOS_ID, BOI_ID])?, text.token_embeddings(&[EOI_ID, EOS_ID])?);
        let input = Tensor::cat(&[&open, &soft.to_dtype(open.dtype())?, &close], 0)?.unsqueeze(0)?;
        let last = text.forward_embeds(&input)?.narrow(1, 2, rows * columns)?.squeeze(0)?.to_dtype(DType::F32)?;
        let mut vectors = last.matmul(&text.embedding_projection_weight().to_dtype(DType::F32)?.t()?)?.to_vec2::<f32>()?;
        vectors.iter_mut().for_each(|vector| normalize_l2(vector));
        Ok(((rows, columns), vectors))
    }

    /// Vision Fast-Path directly on `Slot V` without thrashing or reloading `Slot T`.
    pub fn encode_vision_dense_fast(
        &self,
        image: &RgbImage,
        max_patches: usize,
        head: &GemmaDensePatchHead,
        watch: Option<&EpochWatch<'_>>,
    ) -> Result<GemmaDenseGrid> {
        if let Some(tower) = self.vision_tower_arc()? {
            return tower.encode_dense_grid(image, max_patches, head, watch);
        }
        let prep = crate::gemma_vision::preprocess_dense(image, max_patches)?;
        let (ph, pw) = prep.grid;
        let cells = ph * pw;
        let seed = match &self.backend {
            EmbedderBackend::Deterministic768 { seed } => *seed,
            EmbedderBackend::Model { .. } => unreachable!(),
        };
        let mut h = vec![0.0f32; cells * OUTPUT_DIM];
        for (pi, val) in h.iter_mut().enumerate() {
            let mut z = seed ^ ((pi as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
            z ^= z >> 30;
            z = z.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z ^= z >> 27;
            *val = (((z & 0xFFFF) as f32) / 32768.0 - 1.0) * 0.25;
        }
        let tap_t = Tensor::from_vec(h, (cells, OUTPUT_DIM), &Device::Cpu)?;
        let out = head.forward_masked(&tap_t, prep.grid, &[])?;
        Ok(GemmaDenseGrid {
            grid: prep.grid,
            open_cells: (0..cells).collect(),
            patch_embeds: out.patch_embeds,
            probe_weights: out.probe_weights,
            pooled_768: out.pooled_768,
            watchdog_triggered: out.watchdog_triggered,
        })
    }

    /// Returns `(audio_loaded, vision_loaded, text_loaded)` residency booleans.
    pub fn active_slots(&self) -> (bool, bool, bool) {
        match &self.backend {
            EmbedderBackend::Model {
                slot_a,
                slot_v,
                slot_t,
                ..
            } => (
                slot_a.lock().unwrap_or_else(|p| p.into_inner()).is_some(),
                slot_v.lock().unwrap_or_else(|p| p.into_inner()).is_some(),
                slot_t.lock().unwrap_or_else(|p| p.into_inner()).is_some(),
            ),
            EmbedderBackend::Deterministic768 { .. } => (false, false, false),
        }
    }

    pub fn slot_stats(&self) -> SlotStats {
        match &self.backend {
            EmbedderBackend::Model { stats, .. } => *stats.lock().unwrap_or_else(|p| p.into_inner()),
            EmbedderBackend::Deterministic768 { .. } => SlotStats::default(),
        }
    }

    pub fn output_dim(&self) -> usize {
        OUTPUT_DIM
    }

    pub fn space_tag(&self) -> &'static str {
        match &self.backend {
            EmbedderBackend::Model { .. } => "embeddinggemma-2-768-v1",
            EmbedderBackend::Deterministic768 { .. } => "embeddinggemma-2-det-768-v1",
        }
    }

    pub fn quant_cache(&self) -> GemmaQuantCache {
        match &self.backend {
            EmbedderBackend::Model { quant_cache, .. } => *quant_cache,
            EmbedderBackend::Deterministic768 { .. } => GemmaQuantCache::Off,
        }
    }

    pub fn token_table_mode(&self) -> &'static str {
        match &self.backend {
            EmbedderBackend::Model { slot0_tokens, .. } => slot0_tokens.table_mode(),
            EmbedderBackend::Deterministic768 { .. } => "mapped",
        }
    }

    pub fn embed_text(&self, text: &str) -> Result<Vec<f32>> {
        self.embed_parts(&[GemmaPart::Text(text)])
    }

    /// Embeds text using Matryoshka (MRL) 256D projection + F64 L2 renormalization.
    pub fn embed_text_mrl_256(&self, text: &str) -> Result<Vec<f32>> {
        let full = self.embed_text(text)?;
        truncate_mrl_256(&full)
    }

    /// Batched 256D MRL text embeddings over the Phase-Batched 3-Way Relay (`Slot T`).
    pub fn embed_texts_mrl_256(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let parts: Vec<[GemmaPart<'_>; 1]> = texts.iter().map(|&t| [GemmaPart::Text(t)]).collect();
        let refs: Vec<&[GemmaPart<'_>]> = parts.iter().map(|p| p.as_slice()).collect();
        let full = self.embed_batch_parts(&refs, EmbedMode::CanonicalFull, None)?;
        full.into_iter().map(|v| truncate_mrl_256(&v)).collect()
    }

    pub fn embed_image(&self, img: &RgbImage) -> Result<Vec<f32>> {
        self.embed_parts(&[GemmaPart::Image(img)])
    }

    /// Embeds an image using Matryoshka (MRL) 256D projection + F64 L2 renormalization.
    pub fn embed_image_mrl_256(&self, img: &RgbImage) -> Result<Vec<f32>> {
        let full = self.embed_image(img)?;
        truncate_mrl_256(&full)
    }

    pub fn embed_audio(&self, pcm_16khz: &[f32]) -> Result<Vec<f32>> {
        self.embed_parts(&[GemmaPart::Audio(pcm_16khz)])
    }

    pub fn embed_tactile_curvature(&self, curvature: &[f32]) -> Result<Vec<f32>> {
        self.embed_parts(&[GemmaPart::TactileCurvature(curvature)])
    }

    pub fn embed_audio_vibro_4khz(&self, spectrum: &[f32]) -> Result<Vec<f32>> {
        self.embed_parts(&[GemmaPart::AudioVibro4kHz(spectrum)])
    }

    pub fn token_count(&self, text: &str) -> Result<usize> {
        match &self.backend {
            EmbedderBackend::Model { tokenizer, .. } => {
                let enc = tokenizer
                    .encode(text, false)
                    .map_err(|e| anyhow!("tokenization failed: {e}"))?;
                Ok(enc.get_ids().len() + 2)
            }
            EmbedderBackend::Deterministic768 { .. } => Ok(text.split_whitespace().count() + 2),
        }
    }

    /// Canonical full-fidelity 768d embedding (default for index/query consistency).
    pub fn embed_parts(&self, parts: &[GemmaPart<'_>]) -> Result<Vec<f32>> {
        self.embed_parts_with_mode(parts, EmbedMode::CanonicalFull)
    }

    /// Embeds arbitrary combinations of text, image, video, and 16 kHz audio parts under the chosen [`EmbedMode`].
    /// An unresolved [`EmbedMode::Auto`] runs as `CanonicalFull` (see [`GemmaEmbedder::embed_parts_auto`]).
    pub fn embed_parts_with_mode(&self, parts: &[GemmaPart<'_>], mode: EmbedMode) -> Result<Vec<f32>> {
        self.embed_parts_with_modes(parts, &vec![mode; parts.len()])
    }

    /// [`EmbedMode::Auto`] resolved part by part for `intent`.
    pub fn embed_parts_auto(&self, parts: &[GemmaPart<'_>], intent: EmbedIntent, role: Role) -> Result<(Vec<f32>, EmbedMode)> {
        let is_cpu = match &self.backend {
            EmbedderBackend::Model { device, .. } => device.is_cpu(),
            EmbedderBackend::Deterministic768 { .. } => true,
        };
        let mut modes = Vec::with_capacity(parts.len());
        for part in parts {
            let mode = match part {
                GemmaPart::Text(text) => {
                    let len = self.token_count(text)?.saturating_sub(2);
                    let m = EmbedMode::Auto.resolve(intent, role, is_cpu, len, None, false);
                    if m == EmbedMode::LocalPerforated && select_perforated_document_text(text, 0.65) == *text {
                        EmbedMode::CanonicalFull
                    } else {
                        m
                    }
                }
                GemmaPart::Audio(_) => EmbedMode::Auto.resolve(intent, role, is_cpu, 0, None, true),
                GemmaPart::Image(_)
                | GemmaPart::Video(_)
                | GemmaPart::TactileCurvature(_)
                | GemmaPart::AudioVibro4kHz(_) => EmbedMode::CanonicalFull,
            };
            modes.push(mode);
        }
        let ran = if modes.contains(&EmbedMode::LocalPerforated) {
            EmbedMode::LocalPerforated
        } else {
            EmbedMode::CanonicalFull
        };
        Ok((self.embed_parts_with_modes(parts, &modes)?, ran))
    }

    /// Phase-Batched 3-Way Relay (`Audio Slot A -> Vision Slot V -> Text Slot T`):
    /// bounds slot transitions to at most 3 total loads per batch `B` regardless of batch size.
    pub fn embed_batch_parts(
        &self,
        batch: &[&[GemmaPart<'_>]],
        mode: EmbedMode,
        watch: Option<&EpochWatch<'_>>,
    ) -> Result<Vec<Vec<f32>>> {
        let mode_vecs: Vec<Vec<EmbedMode>> = batch.iter().map(|p| vec![mode; p.len()]).collect();
        let mode_slices: Vec<&[EmbedMode]> = mode_vecs.iter().map(|v| v.as_slice()).collect();
        self.embed_batch_parts_with_modes(batch, &mode_slices, watch)
    }

    fn embed_parts_with_modes(&self, parts: &[GemmaPart<'_>], modes: &[EmbedMode]) -> Result<Vec<f32>> {
        let mut out = self.embed_batch_parts_with_modes(&[parts], &[modes], None)?;
        Ok(out.remove(0))
    }

    fn embed_batch_parts_with_modes(
        &self,
        batch: &[&[GemmaPart<'_>]],
        batch_modes: &[&[EmbedMode]],
        watch: Option<&EpochWatch<'_>>,
    ) -> Result<Vec<Vec<f32>>> {
        if batch.is_empty() {
            return Ok(Vec::new());
        }
        for parts in batch {
            if parts.is_empty() {
                bail!("embed_parts requires at least one part");
            }
        }
        match &self.backend {
            EmbedderBackend::Deterministic768 { seed } => {
                let mut results = Vec::with_capacity(batch.len());
                for parts in batch {
                    if let Some(w) = watch {
                        w.check().map_err(anyhow::Error::new)?;
                    }
                    results.push(synthetic_embed_parts(parts, *seed));
                }
                Ok(results)
            }
            EmbedderBackend::Model {
                tokenizer,
                slot_a,
                slot_v,
                slot_t,
                weights,
                device,
                vision_plan,
                audio_plan,
                kernel,
                switching,
                stats,
                #[cfg(test)]
                test_vision_layers,
                ..
            } => {
                let strict = matches!(switching, SwitchingPolicy::StrictThreeWay);
                let evict_other = |a: bool, v: bool, t: bool| {
                    let mut n_ev = 0u64;
                    if a && slot_a.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() {
                        n_ev += 1;
                    }
                    if v && slot_v.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() {
                        n_ev += 1;
                    }
                    if t && slot_t.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() {
                        n_ev += 1;
                    }
                    if n_ev > 0 {
                        stats.lock().unwrap_or_else(|p| p.into_inner()).evictions += n_ev;
                        trim_gpu_pool_scoped(device, PurgeScope::Phase);
                    }
                };

                let mut audio_bufs: HashMap<(usize, usize), SoftTokenRelayBuf> = HashMap::new();
                let mut vision_bufs: HashMap<(usize, usize), Vec<SoftTokenRelayBuf>> = HashMap::new();

                let has_audio = batch
                    .iter()
                    .any(|parts| parts.iter().any(|p| matches!(p, GemmaPart::Audio(_))));
                let has_vision = batch.iter().any(|parts| {
                    parts
                        .iter()
                        .any(|p| matches!(p, GemmaPart::Image(_) | GemmaPart::Video(_)))
                });

                // Phase 1: Slot A (Audio)
                if has_audio {
                    if strict {
                        evict_other(false, true, true);
                    }
                    let aud = {
                        let mut guard = slot_a.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some(a) = guard.as_ref() {
                            Arc::clone(a)
                        } else {
                            let tower = Arc::new(load_audio_tower(weights, device, audio_plan, *kernel)?);
                            stats.lock().unwrap_or_else(|p| p.into_inner()).audio_loads += 1;
                            *guard = Some(Arc::clone(&tower));
                            tower
                        }
                    };
                    for (bi, (parts, modes)) in batch.iter().zip(batch_modes).enumerate() {
                        for (pi, (part, &mode)) in parts.iter().zip(*modes).enumerate() {
                            if let GemmaPart::Audio(pcm) = part {
                                if let Some(w) = watch {
                                    w.check().map_err(anyhow::Error::new)?;
                                }
                                let feat = match mode {
                                    EmbedMode::CanonicalFull | EmbedMode::Auto => aud.encode_pcm(pcm)?,
                                    EmbedMode::LocalPerforated => aud.encode_pcm_voiced(pcm, 0.015)?.0,
                                };
                                audio_bufs.insert((bi, pi), SoftTokenRelayBuf::from_tensor(&feat, RelayModality::Audio)?);
                            }
                        }
                    }
                    drop(aud);
                    if strict {
                        evict_other(true, false, false);
                    }
                }

                // Phase 2: Slot V (Vision)
                if has_vision {
                    if strict {
                        evict_other(true, false, true);
                    }
                    let vis = {
                        let mut guard = slot_v.lock().unwrap_or_else(|p| p.into_inner());
                        if let Some(v) = guard.as_ref() {
                            Arc::clone(v)
                        } else {
                            #[cfg(test)]
                            let tower = if let Some(layers) = test_vision_layers {
                                Arc::new(VisionTower::synthetic_for_tests(*layers, device)?)
                            } else {
                                Arc::new(load_vision_tower(weights, device, vision_plan, *kernel)?)
                            };
                            #[cfg(not(test))]
                            let tower = Arc::new(load_vision_tower(weights, device, vision_plan, *kernel)?);
                            stats.lock().unwrap_or_else(|p| p.into_inner()).vision_loads += 1;
                            *guard = Some(Arc::clone(&tower));
                            tower
                        }
                    };
                    for (bi, parts) in batch.iter().enumerate() {
                        for (pi, part) in parts.iter().enumerate() {
                            match part {
                                GemmaPart::Image(image) => {
                                    if let Some(w) = watch {
                                        w.check().map_err(anyhow::Error::new)?;
                                    }
                                    let feat = vis.encode_image(image, IMAGE_TOKENS)?;
                                    vision_bufs.insert(
                                        (bi, pi),
                                        vec![SoftTokenRelayBuf::from_tensor(&feat, RelayModality::Vision)?],
                                    );
                                }
                                GemmaPart::Video(frames) => {
                                    let mut bufs = Vec::with_capacity(frames.len());
                                    for frame in frames.iter() {
                                        if let Some(w) = watch {
                                            w.check().map_err(anyhow::Error::new)?;
                                        }
                                        let feat = vis.encode_image(frame, VIDEO_FRAME_TOKENS)?;
                                        bufs.push(SoftTokenRelayBuf::from_tensor(&feat, RelayModality::Vision)?);
                                    }
                                    vision_bufs.insert((bi, pi), bufs);
                                }
                                _ => {}
                            }
                        }
                    }
                    drop(vis);
                    if strict {
                        evict_other(false, true, false);
                    }
                }

                // Phase 3: Slot T (Text Fusion)
                if strict {
                    evict_other(true, true, false);
                }
                let text_model = self.text_model_arc()?.ok_or_else(|| anyhow!("no text model"))?;

                let mut item_tensors = Vec::with_capacity(batch.len());
                for (bi, (parts, modes)) in batch.iter().zip(batch_modes).enumerate() {
                    if let Some(w) = watch {
                        w.check().map_err(anyhow::Error::new)?;
                    }
                    let mut segments = Vec::with_capacity(parts.len() + 2);
                    segments.push(text_model.token_embeddings(&[BOS_ID])?);
                    for (pi, (part, &mode)) in parts.iter().zip(*modes).enumerate() {
                        match part {
                            GemmaPart::Text(text) => {
                                let enc_full = tokenizer
                                    .encode(*text, false)
                                    .map_err(|e| anyhow!("tokenization failed: {e}"))?;
                                if mode == EmbedMode::LocalPerforated
                                    && enc_full.get_ids().len() > LONG_DOC_PERFORATE_THRESHOLD
                                {
                                    let perf = select_perforated_document_text(text, 0.65);
                                    let enc_perf = tokenizer
                                        .encode(perf.as_str(), false)
                                        .map_err(|e| anyhow!("tokenization failed: {e}"))?;
                                    segments.push(text_model.token_embeddings(enc_perf.get_ids())?);
                                } else {
                                    segments.push(text_model.token_embeddings(enc_full.get_ids())?);
                                }
                            }
                            GemmaPart::Image(_) => {
                                let buf = vision_bufs.get(&(bi, pi)).and_then(|v| v.first()).ok_or_else(|| anyhow!("missing vision relay buf"))?;
                                let open = text_model.token_embeddings(&[BOI_ID])?;
                                let close = text_model.token_embeddings(&[EOI_ID])?;
                                segments.push(Tensor::cat(&[open, buf.to_tensor(device)?, close], 0)?);
                            }
                            GemmaPart::Video(_) => {
                                let bufs = vision_bufs.get(&(bi, pi)).ok_or_else(|| anyhow!("missing video relay bufs"))?;
                                for buf in bufs {
                                    let open = text_model.token_embeddings(&[BOI_ID])?;
                                    let close = text_model.token_embeddings(&[EOI_ID])?;
                                    segments.push(Tensor::cat(&[open, buf.to_tensor(device)?, close], 0)?);
                                }
                            }
                            GemmaPart::Audio(_) => {
                                let buf = audio_bufs.get(&(bi, pi)).ok_or_else(|| anyhow!("missing audio relay buf"))?;
                                let open = text_model.token_embeddings(&[BOA_ID])?;
                                let close = text_model.token_embeddings(&[EOA_ID])?;
                                segments.push(Tensor::cat(&[open, buf.to_tensor(device)?, close], 0)?);
                            }
                            GemmaPart::TactileCurvature(grid) => {
                                let desc = extract_tactile_descriptors(grid);
                                let feat = descriptor_soft_tokens(&desc, 0x7A1C_711E_0000_0001, device)?;
                                let open = text_model.token_embeddings(&[BOI_ID])?;
                                let close = text_model.token_embeddings(&[EOI_ID])?;
                                segments.push(Tensor::cat(&[open, feat, close], 0)?);
                            }
                            GemmaPart::AudioVibro4kHz(spec) => {
                                let desc = extract_vibro_descriptors(spec);
                                let feat = descriptor_soft_tokens(&desc, 0xA4D1_04C2_0000_0002, device)?;
                                let open = text_model.token_embeddings(&[BOA_ID])?;
                                let close = text_model.token_embeddings(&[EOA_ID])?;
                                segments.push(Tensor::cat(&[open, feat, close], 0)?);
                            }
                        }
                    }
                    segments.push(text_model.token_embeddings(&[EOS_ID])?);
                    let total: usize = segments.iter().map(|s| s.dim(0).unwrap_or(0)).sum();
                    if total > MAX_INPUT_TOKENS {
                        bail!("input uses {total} tokens, limit is {MAX_INPUT_TOKENS}");
                    }
                    item_tensors.push(Tensor::cat(&segments, 0)?);
                }
                drop(vision_bufs);
                drop(audio_bufs);
                text_model.embed_embeds_batch(&item_tensors, watch)
            }
        }
    }

    /// Vision Fast-Path (Slot V only, 0 B text/audio weights): returns 16×16 dense patch grid + Option B pooled vector.
    /// When `self` is `Deterministic768`, generates deterministic 16-multiple grid embeddings in 768d unit space.
    pub fn embed_dense_grid(
        &self,
        image: &RgbImage,
        max_patches: usize,
        head: Option<&GemmaDensePatchHead>,
        watch: Option<&EpochWatch<'_>>,
    ) -> Result<GemmaDenseGrid> {
        if let Some(w) = watch {
            w.check().map_err(anyhow::Error::new)?;
        }
        match &self.backend {
            EmbedderBackend::Deterministic768 { seed } => {
                let prep = crate::gemma_vision::preprocess_dense(image, max_patches)?;
                let (ph, pw) = prep.grid;
                let cells = ph * pw;
                let mut patch_embeds = Vec::with_capacity(cells * OUTPUT_DIM);
                let mut probe_weights = vec![1.0 / (cells.max(1) as f32); cells];
                let mut pooled_768 = vec![0.0f32; OUTPUT_DIM];
                for c in 0..cells {
                    let mut pvec = vec![0.0f32; OUTPUT_DIM];
                    let patch = &prep.pixels[c * (16 * 16 * 3)..(c + 1) * (16 * 16 * 3)];
                    let mean_rgb: f32 = patch.iter().sum::<f32>() / (patch.len() as f32);
                    let key = format!("det-patch:{ph}x{pw}:{c}:{mean_rgb:.2}");
                    accumulate_char_ngrams(&key, *seed, &mut pvec);
                    unit_64_inplace(&mut pvec);
                    for (acc, &val) in pooled_768.iter_mut().zip(pvec.iter()) {
                        *acc += val;
                    }
                    patch_embeds.extend_from_slice(&pvec);
                }
                unit_64_inplace(&mut pooled_768);
                if probe_weights.is_empty() {
                    probe_weights.push(1.0);
                }
                Ok(GemmaDenseGrid {
                    grid: (ph, pw),
                    open_cells: (0..cells).collect(),
                    patch_embeds,
                    probe_weights,
                    pooled_768,
                    watchdog_triggered: false,
                })
            }
            EmbedderBackend::Model {
                slot_a,
                slot_v,
                slot_t,
                weights,
                device,
                vision_plan,
                kernel,
                switching,
                stats,
                #[cfg(test)]
                test_vision_layers,
                ..
            } => {
                let head = head.ok_or_else(|| anyhow!("embed_dense_grid requires GemmaDensePatchHead on Model backend"))?;
                if matches!(switching, SwitchingPolicy::StrictThreeWay) {
                    let mut ev = 0u64;
                    if slot_a.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() {
                        ev += 1;
                    }
                    if slot_t.lock().unwrap_or_else(|p| p.into_inner()).take().is_some() {
                        ev += 1;
                    }
                    if ev > 0 {
                        stats.lock().unwrap_or_else(|p| p.into_inner()).evictions += ev;
                        trim_gpu_pool_scoped(device, PurgeScope::Phase);
                    }
                }
                let vis = {
                    let mut guard = slot_v.lock().unwrap_or_else(|p| p.into_inner());
                    if let Some(v) = guard.as_ref() {
                        Arc::clone(v)
                    } else {
                        #[cfg(test)]
                        let tower = if let Some(layers) = test_vision_layers {
                            Arc::new(VisionTower::synthetic_for_tests(*layers, device)?)
                        } else {
                            Arc::new(load_vision_tower(weights, device, vision_plan, *kernel)?)
                        };
                        #[cfg(not(test))]
                        let tower = Arc::new(load_vision_tower(weights, device, vision_plan, *kernel)?);
                        stats.lock().unwrap_or_else(|p| p.into_inner()).vision_loads += 1;
                        *guard = Some(Arc::clone(&tower));
                        tower
                    }
                };
                vis.encode_dense_grid(image, max_patches, head, watch)
            }
        }
    }
}

fn load_text_slot_model(
    weights: &Path,
    device: &Device,
    text_cfg: GemmaTextConfig,
    slot0_tokens: Arc<GemmaTokenTable>,
    quant: &QuantRecipe,
    kernel: Kernel,
    encoder: QuantEncoder,
) -> Result<(GemmaTextModel, GemmaQuantCache)> {
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[weights], DType::F32, device)? };
    let fp = quant.cache_key("text", encoder).and_then(|k| Fingerprint::of(weights, "text", &k).ok());
    let mut cache = fp
        .as_ref()
        .and_then(|f| QCache::load(&cache_path(weights, f), f, device));
    let cached = cache.as_ref().map_or(0, |c| c.len());
    let model = GemmaTextModel::from_vb_with_config_and_encoder(
        text_cfg,
        &vb,
        slot0_tokens,
        device,
        true,
        quant,
        kernel,
        encoder,
        cache.as_mut(),
    )?;
    let remaining = cache.as_ref().map_or(0, |c| c.len());
    let quant_cache = match &fp {
        None => GemmaQuantCache::Off,
        Some(f) => {
            let tensors = model.quantized_tensors();
            if cached > 0 && remaining == 0 {
                GemmaQuantCache::Hit
            } else if tensors.is_empty() {
                GemmaQuantCache::Off
            } else if QCache::save(&cache_path(weights, f), f, &tensors).is_ok() {
                GemmaQuantCache::Built
            } else {
                GemmaQuantCache::Unwritable
            }
        }
    };
    Ok((model, quant_cache))
}

fn load_vision_tower(
    weights: &Path,
    device: &Device,
    plan: &TowerQuantPlan,
    kernel: Kernel,
) -> Result<VisionTower> {
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[weights], DType::F32, device)? };
    let fp = plan.recipe_key("vision").and_then(|k| Fingerprint::of(weights, "vision", &k).ok());
    let mut cache = fp.as_ref().and_then(|f| QCache::load(&cache_path(weights, f), f, device));
    let cached = cache.as_ref().map_or(0, |c| c.len());
    let quant = TowerQuant::from_plan(plan, kernel, cache.as_mut());
    let tower = VisionTower::load_with(&vb, device, quant)?;
    let remaining = cache.as_ref().map_or(0, |c| c.len());
    if let Some(f) = &fp {
        let t = tower.quantized_tensors();
        if !(cached > 0 && remaining == 0) && !t.is_empty() && (cached == 0 || cached != t.len()) {
            let _ = QCache::save(&cache_path(weights, f), f, &t);
        }
    }
    Ok(tower)
}

fn load_audio_tower(
    weights: &Path,
    device: &Device,
    plan: &TowerQuantPlan,
    kernel: Kernel,
) -> Result<AudioTower> {
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[weights], DType::F32, device)? };
    let fp = plan.recipe_key("audio").and_then(|k| Fingerprint::of(weights, "audio", &k).ok());
    let mut cache = fp.as_ref().and_then(|f| QCache::load(&cache_path(weights, f), f, device));
    let cached = cache.as_ref().map_or(0, |c| c.len());
    let quant = TowerQuant::from_plan(plan, kernel, cache.as_mut());
    let tower = AudioTower::load_with(&vb, device, quant)?;
    let remaining = cache.as_ref().map_or(0, |c| c.len());
    if let Some(f) = &fp {
        let t = tower.quantized_tensors();
        if !(cached > 0 && remaining == 0) && !t.is_empty() && (cached == 0 || cached != t.len()) {
            let _ = QCache::save(&cache_path(weights, f), f, &t);
        }
    }
    Ok(tower)
}

/// 장문 문서(`> 512`토큰) 천공용 문단 고정 + `±1` 인접 확장.
/// 머리말(0번 문단) + 부정/예외/단서/조건/금액/식별자 문단, 부정이 든 절이 있는 문단(premium-discount-nms 의 절 분석:
/// "안 · 못", "-지 않- · -지 못하-", "-지 마", "아니다" — 낱말 목록에 없는 "적용하지 않는다" 도 잡는다), 그리고 기술 기호 문단(키 조합 `Ctrl+Shift+B`, 명령줄 옵션
/// `-j` · `-O2` · `--release`, 표의 열 · 행 참조 `C 열` · `3행` · `row 3`: premium-discount-relay 의 [`technical_tokens`])을
/// 필수로 고정한다 — 개발 매뉴얼 · 작업 지시서의 바뀐 조작 문단이 첫 표본에서 빠지지 않게. "진행" · "실행" 처럼 `행` 이
/// 들어간 낱말은 참조가 아니다 (낱말 대조라 부분 문자열로 고정하지 않는다).
/// 선택 비율이 `max_ratio`(기본 0.65)를 초과하면 원본 전문을 그대로 반환(FallbackFull)한다.
///
/// [`technical_tokens`]: premium_discount_relay::technical_tokens
pub fn select_perforated_document_text(text: &str, max_ratio: f32) -> String {
    premium_discount_relay::select_perforated_paragraphs(text, max_ratio).text
}

/// Revision-aware perforated document selector: pins paragraphs changed since `prev_text`
/// plus caller-specified indices while pruning redundant boilerplate within `max_ratio`.
pub fn select_perforated_document_text_with_revision(
    text: &str,
    prev_text: Option<&str>,
    extra_pinned: &[usize],
    max_ratio: f32,
) -> String {
    premium_discount_relay::select_perforated_paragraphs_with_revision(
        text,
        prev_text,
        extra_pinned,
        max_ratio,
    )
    .text
}

/// Guards compute dtype selection against `DType::F16` activation overflow (requires `BF16` or `F32`).
pub fn validate_embedding_compute_dtype(dtype: DType) -> Result<()> {
    match dtype {
        DType::F16 => reject_f16_embedding_dtype("f16"),
        DType::BF16 => reject_f16_embedding_dtype("bf16"),
        DType::F32 => reject_f16_embedding_dtype("f32"),
        other => reject_f16_embedding_dtype(&format!("{other:?}")),
    }
}

/// Family-guarded MRL-256 projection: rejects truncating non-MRL `384d` models (e.g. MiniLM/E5-small).
pub fn truncate_mrl_256_checked(vec: &[f32], family: EmbedModelFamily) -> Result<Vec<f32>> {
    truncate_mrl_checked(vec, MRL_MIN_DIM, family)
}

pub fn check_total_tokens(total: usize) -> Result<usize> {
    if total > MAX_INPUT_TOKENS {
        bail!("input uses {total} tokens, limit is {MAX_INPUT_TOKENS}");
    }
    Ok(total)
}

/// Projects an embedding (`>= 256d`) onto the leading 256 MRL dimensions with F64 L2 renorm.
pub fn truncate_mrl_256(vec768: &[f32]) -> Result<Vec<f32>> {
    truncate_mrl_unit_64(vec768, MRL_256_DIM)
}

/// Fast 4-way unrolled inner product with F64 accumulation for L2-unit vectors.
#[inline]
pub fn dot_unit_fast(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let chunks = n / 4;
    let (mut d0, mut d1, mut d2, mut d3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for c in 0..chunks {
        let i = c * 4;
        d0 += (a[i] as f64) * (b[i] as f64);
        d1 += (a[i + 1] as f64) * (b[i + 1] as f64);
        d2 += (a[i + 2] as f64) * (b[i + 2] as f64);
        d3 += (a[i + 3] as f64) * (b[i + 3] as f64);
    }
    let mut dot = (d0 + d1) + (d2 + d3);
    for i in (chunks * 4)..n {
        dot += (a[i] as f64) * (b[i] as f64);
    }
    dot as f32
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    if n == 0 {
        return 0.0;
    }
    let chunks = n / 4;
    let (mut d0, mut d1, mut d2, mut d3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut a0, mut a1, mut a2, mut a3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let (mut b0, mut b1, mut b2, mut b3) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for c in 0..chunks {
        let i = c * 4;
        let (x0, y0) = (a[i] as f64, b[i] as f64);
        let (x1, y1) = (a[i + 1] as f64, b[i + 1] as f64);
        let (x2, y2) = (a[i + 2] as f64, b[i + 2] as f64);
        let (x3, y3) = (a[i + 3] as f64, b[i + 3] as f64);
        d0 += x0 * y0;
        a0 += x0 * x0;
        b0 += y0 * y0;
        d1 += x1 * y1;
        a1 += x1 * x1;
        b1 += y1 * y1;
        d2 += x2 * y2;
        a2 += x2 * x2;
        b2 += y2 * y2;
        d3 += x3 * y3;
        a3 += x3 * x3;
        b3 += y3 * y3;
    }
    let mut dot = (d0 + d1) + (d2 + d3);
    let mut na = (a0 + a1) + (a2 + a3);
    let mut nb = (b0 + b1) + (b2 + b3);
    for i in (chunks * 4)..n {
        let x = a[i] as f64;
        let y = b[i] as f64;
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    let denom = na.sqrt() * nb.sqrt();
    if denom <= 1e-12 {
        0.0
    } else {
        (dot / denom) as f32
    }
}

pub fn normalize_l2(v: &mut [f32]) {
    let norm = v.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>().sqrt();
    if norm > 1e-12 {
        let inv = (1.0 / norm) as f32;
        for x in v.iter_mut() {
            *x *= inv;
        }
    }
}

fn synthetic_embed_parts(parts: &[GemmaPart<'_>], seed: u64) -> Vec<f32> {
    let mut out = vec![0.0f32; OUTPUT_DIM];
    for part in parts {
        match part {
            GemmaPart::Text(s) => accumulate_char_ngrams(s, seed, &mut out),
            GemmaPart::Image(img) => accumulate_image_signature(img, seed, &mut out),
            GemmaPart::Video(frames) => {
                for f in frames.iter() {
                    accumulate_image_signature(f, seed, &mut out);
                }
            }
            GemmaPart::Audio(pcm) => accumulate_audio_signature(pcm, seed, &mut out),
            GemmaPart::TactileCurvature(grid) => {
                let desc = extract_tactile_descriptors(grid);
                accumulate_descriptor_signature(&desc, seed ^ 0x7A1C_711E_0000_0001, &mut out);
            }
            GemmaPart::AudioVibro4kHz(spec) => {
                let desc = extract_vibro_descriptors(spec);
                accumulate_descriptor_signature(&desc, seed ^ 0xA4D1_04C2_0000_0002, &mut out);
            }
        }
    }
    normalize_l2(&mut out);
    out
}

fn centered_finite(raw: Vec<f32>) -> Vec<f32> {
    if raw.is_empty() {
        return raw;
    }
    let clean: Vec<f32> = raw
        .into_iter()
        .map(|v| if v.is_finite() { v } else { 0.0 })
        .collect();
    let mean = clean.iter().sum::<f32>() / clean.len() as f32;
    clean.into_iter().map(|v| v - mean).collect()
}

fn extract_tactile_descriptors(grid: &[f32]) -> Vec<f32> {
    if grid.is_empty() {
        return Vec::new();
    }
    let clean: Vec<f32> = grid
        .iter()
        .map(|&v| if v.is_finite() { v } else { 0.0 })
        .collect();
    let side = (clean.len() as f32).sqrt().round() as usize;
    let (rows, cols) = if side >= 2 && side * side == clean.len() {
        (side, side)
    } else {
        (1, clean.len())
    };
    let mut feat = centered_finite(clean.iter().take(32).copied().collect());
    let mut lap = Vec::with_capacity(clean.len().min(32));
    for r in 0..rows {
        for c in 0..cols {
            if lap.len() >= 32 {
                break;
            }
            let center = clean[r * cols + c];
            let up = if r > 0 { clean[(r - 1) * cols + c] } else { center };
            let down = if r + 1 < rows { clean[(r + 1) * cols + c] } else { center };
            let left = if c > 0 { clean[r * cols + (c - 1)] } else { center };
            let right = if c + 1 < cols { clean[r * cols + (c + 1)] } else { center };
            lap.push(4.0 * center - up - down - left - right);
        }
    }
    feat.extend(centered_finite(lap));
    feat
}

fn extract_vibro_descriptors(spectrum: &[f32]) -> Vec<f32> {
    if spectrum.is_empty() {
        return Vec::new();
    }
    let clean: Vec<f32> = spectrum
        .iter()
        .map(|&v| if v.is_finite() { v } else { 0.0 })
        .collect();
    let mut log_bins = Vec::with_capacity(16);
    let step = (clean.len() / 16).max(1);
    for chunk in clean.chunks(step).take(16) {
        let power = chunk.iter().map(|&v| v * v).sum::<f32>() / chunk.len().max(1) as f32;
        log_bins.push((power + 1e-9).ln());
    }
    let total_e: f32 = clean.iter().map(|&v| v * v).sum::<f32>().max(1e-9);
    let weighted_idx: f32 = clean.iter().enumerate().map(|(i, &v)| i as f32 * v * v).sum();
    let centroid = weighted_idx / (total_e * clean.len().max(1) as f32);
    let mid = clean.len() / 2;
    let hi_e: f32 = clean[mid..].iter().map(|&v| v * v).sum();
    let hi_ratio = hi_e / total_e;
    let mut out = centered_finite(log_bins);
    out.push(centroid - 0.5);
    out.push(hi_ratio - 0.5);
    out
}

fn descriptor_soft_tokens(desc: &[f32], salt: u64, device: &Device) -> candle_core::Result<Tensor> {
    const N_TOK: usize = 4;
    let mut data = vec![0.0f32; N_TOK * TEXT_HIDDEN_SIZE];
    let scale = 1.0 / (TEXT_HIDDEN_SIZE as f32).sqrt();
    for tok in 0..N_TOK {
        let tok_salt = salt ^ ((tok as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        for (i, &val) in desc.iter().enumerate() {
            if !val.is_finite() || val == 0.0 {
                continue;
            }
            for col in 0..TEXT_HIDDEN_SIZE {
                let mut x = ((i as u64) << 32) ^ (col as u64) ^ tok_salt;
                x ^= x >> 30;
                x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
                x ^= x >> 27;
                x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
                x ^= x >> 31;
                let sign = if (x & 1) == 0 { 1.0 } else { -1.0 };
                data[tok * TEXT_HIDDEN_SIZE + col] += val * sign * scale;
            }
        }
    }
    Tensor::from_vec(data, (N_TOK, TEXT_HIDDEN_SIZE), device)
}

fn accumulate_descriptor_signature(desc: &[f32], salt: u64, dst: &mut [f32]) {
    if desc.is_empty() {
        return;
    }
    for (i, &val) in desc.iter().enumerate() {
        if !val.is_finite() || val == 0.0 {
            continue;
        }
        for (j, out) in dst.iter_mut().enumerate() {
            let mut x = ((i as u64) << 32) ^ (j as u64) ^ salt;
            x ^= x >> 30;
            x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            x ^= x >> 27;
            x = x.wrapping_mul(0x94D0_49BB_1331_11EB);
            x ^= x >> 31;
            let sign = if (x & 1) == 0 { 1.0 } else { -1.0 };
            *out += val * sign;
        }
    }
}

fn accumulate_audio_signature(pcm: &[f32], seed: u64, dst: &mut [f32]) {
    let step = (pcm.len() / 64).max(1);
    for (idx, chunk) in pcm.chunks(step).take(64).enumerate() {
        let rms = (chunk.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>()
            / chunk.len().max(1) as f64)
            .sqrt();
        let bucket = (rms * 16.0).round().clamp(0.0, 16.0) as u32;
        let key = format!("aud:{idx}:{bucket}");
        accumulate_char_ngrams(&key, seed, dst);
    }
}

fn accumulate_char_ngrams(text: &str, seed: u64, dst: &mut [f32]) {
    let lower = text.to_ascii_lowercase();
    let chars: Vec<char> = lower.chars().collect();
    if chars.is_empty() {
        dst[0] += 1.0;
        return;
    }
    for w in 1..=3 {
        if chars.len() < w {
            continue;
        }
        for win in chars.windows(w) {
            let mut h = seed ^ 0x9E37_79B9_7F4A_7C15 ^ (w as u64);
            for &ch in win {
                h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9) ^ (ch as u64);
                h ^= h >> 27;
            }
            let idx = (h as usize) % dst.len();
            let sign = if (h >> 63) == 0 { 1.0 } else { -1.0 };
            dst[idx] += sign;
        }
    }
}

fn accumulate_image_signature(img: &RgbImage, seed: u64, dst: &mut [f32]) {
    // Project image spatial color & structural histogram into shared 768d space so attached photo
    // consistency checks reflect cross-modal alignment cleanly in deterministic fixtures.
    let step_x = (img.width / 8).max(1);
    let step_y = (img.height / 8).max(1);
    for y in (0..img.height).step_by(step_y) {
        for x in (0..img.width).step_by(step_x) {
            let p = (y * img.width + x) * 3;
            let (r, g, b) = (img.pixels[p], img.pixels[p + 1], img.pixels[p + 2]);
            let key = format!("px:{}:{}:{}", r / 32, g / 32, b / 32);
            accumulate_char_ngrams(&key, seed, dst);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_synthetic_gemma_safetensors(path: &Path, cfg: &GemmaTextConfig) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut tensors = HashMap::<String, Tensor>::new();
        let det = |rows: usize, cols: usize, seed: u64| -> Tensor {
            let v: Vec<f32> = (0..rows * cols)
                .map(|i| (((i as u64 + seed) as f32) * 0.137).sin() * 0.08)
                .collect();
            Tensor::from_vec(v, (rows, cols), &Device::Cpu).unwrap()
        };
        let ones = |n: usize| Tensor::ones((n,), DType::F32, &Device::Cpu).unwrap();

        tensors.insert(EMBED_TOKENS.into(), det(cfg.vocab_size, cfg.hidden_size, 1).to_dtype(DType::BF16).unwrap());
        tensors.insert("language_model.ple.per_layer_model_projection.weight".into(), det(cfg.num_layers * cfg.ple_dim, cfg.hidden_size, 2));
        tensors.insert("language_model.ple.per_layer_projection_norm.weight".into(), ones(cfg.ple_dim));
        tensors.insert("language_model.norm.weight".into(), ones(cfg.hidden_size));
        tensors.insert("language_model.embedding_projection.weight".into(), det(cfg.output_dim, cfg.hidden_size, 3));

        for i in 0..cfg.num_layers {
            let is_full = i + 1 == cfg.num_layers;
            let (hd, kvh) = if is_full { (cfg.global_head_dim, cfg.global_kv_heads) } else { (cfg.head_dim, cfg.num_kv_heads) };
            let qd = cfg.num_heads * hd;
            let kvd = kvh * hd;
            let p = format!("language_model.layers.{i}");
            tensors.insert(format!("{p}.self_attn.q_proj.weight"), det(qd, cfg.hidden_size, 10 + i as u64));
            tensors.insert(format!("{p}.self_attn.k_proj.weight"), det(kvd, cfg.hidden_size, 20 + i as u64));
            tensors.insert(format!("{p}.self_attn.v_proj.weight"), det(kvd, cfg.hidden_size, 30 + i as u64));
            tensors.insert(format!("{p}.self_attn.o_proj.weight"), det(cfg.hidden_size, qd, 40 + i as u64));
            tensors.insert(format!("{p}.self_attn.q_norm.weight"), ones(hd));
            tensors.insert(format!("{p}.self_attn.k_norm.weight"), ones(hd));
            tensors.insert(format!("{p}.mlp.gate_proj.weight"), det(cfg.intermediate_size, cfg.hidden_size, 50 + i as u64));
            tensors.insert(format!("{p}.mlp.up_proj.weight"), det(cfg.intermediate_size, cfg.hidden_size, 60 + i as u64));
            tensors.insert(format!("{p}.mlp.down_proj.weight"), det(cfg.hidden_size, cfg.intermediate_size, 70 + i as u64));
            tensors.insert(format!("{p}.input_layernorm.weight"), ones(cfg.hidden_size));
            tensors.insert(format!("{p}.post_attention_layernorm.weight"), ones(cfg.hidden_size));
            tensors.insert(format!("{p}.pre_feedforward_layernorm.weight"), ones(cfg.hidden_size));
            tensors.insert(format!("{p}.post_feedforward_layernorm.weight"), ones(cfg.hidden_size));
            tensors.insert(format!("{p}.ple_block.per_layer_input_gate.weight"), det(cfg.ple_dim, cfg.hidden_size, 80 + i as u64));
            tensors.insert(format!("{p}.ple_block.per_layer_projection.weight"), det(cfg.hidden_size, cfg.ple_dim, 90 + i as u64));
            tensors.insert(format!("{p}.ple_block.post_per_layer_input_norm.weight"), ones(cfg.hidden_size));
            tensors.insert(format!("{p}.layer_scalar"), Tensor::ones((1,), DType::F32, &Device::Cpu).unwrap());
        }
        candle_core::safetensors::save(&tensors, path).unwrap();
    }

    #[test]
    fn f32_vs_q8_text_backbone_maintains_high_cosine_and_host_mmap() {
        let dir = std::env::temp_dir().join(format!("lv-gemma-embed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let weights = dir.join("model.safetensors");
        let cfg = GemmaTextConfig {
            hidden_size: 64,
            intermediate_size: 128,
            num_layers: 2,
            num_heads: 2,
            num_kv_heads: 1,
            head_dim: 32,
            global_head_dim: 64,
            global_kv_heads: 1,
            vocab_size: 128,
            ple_dim: 64,
            output_dim: OUTPUT_DIM,
        };
        write_synthetic_gemma_safetensors(&weights, &cfg);

        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[&weights], DType::F32, &Device::Cpu).unwrap() };
        let tok_f32 = GemmaTokenTable::open(&weights, cfg.vocab_size, cfg.hidden_size, &Device::Cpu).unwrap();
        let m_f32 = GemmaTextModel::from_vb_with_config(cfg, &vb, tok_f32, &Device::Cpu, true, &QuantRecipe::Off, Kernel::Dequant, None).unwrap();

        let tok_q8 = GemmaTokenTable::open(&weights, cfg.vocab_size, cfg.hidden_size, &Device::Cpu).unwrap();
        let q8_recipe = QuantRecipe::Uniform {
            groups: crate::quant::ProjGroup::ALL.to_vec(),
            bits: Bits::Q8_0,
        };
        let m_q8 = GemmaTextModel::from_vb_with_config(cfg, &vb, tok_q8, &Device::Cpu, true, &q8_recipe, Kernel::Dequant, None).unwrap();

        assert_eq!(m_q8.token_table_mode(), "mapped");
        assert!(m_q8.layer_weight_bytes() < m_f32.layer_weight_bytes() / 2);

        let e_f32 = m_f32.embed(&[2, 5, 19, 44, 1]).unwrap();
        let e_q8 = m_q8.embed(&[2, 5, 19, 44, 1]).unwrap();
        assert_eq!(e_f32.len(), OUTPUT_DIM);
        assert_eq!(e_q8.len(), OUTPUT_DIM);
        let cos = cosine(&e_f32, &e_q8);
        assert!(cos >= 0.999, "expected F32 vs Q8_0 cosine >= 0.999, got {cos}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_dir_fails_cleanly_and_layer_counts_match_config() {
        assert!(GemmaEmbedder::load(Path::new("nonexistent-gemma-dir")).is_err());
        let full = (0..TEXT_NUM_LAYERS).filter(|&i| attention_kind(i) == Some(GemmaAttention::Full)).count();
        assert_eq!(full, 4);
        assert_eq!(with_prompt(Role::Query, "abc"), "task: search result | query: abc");
        assert_eq!((BOA_ID, EOA_ID), (256_000, 258_883));

        // 3-modality deterministic embedder handles Audio cleanly in both CanonicalFull and LocalPerforated
        let det = GemmaEmbedder::deterministic_for_tests(42);
        let pcm: Vec<f32> = (0..16_000).map(|i| 0.2 * ((i as f32) * 0.05).sin()).collect();
        let e_aud = det.embed_audio(&pcm).unwrap();
        assert_eq!(e_aud.len(), OUTPUT_DIM);
        let e_multi = det
            .embed_parts_with_mode(&[GemmaPart::Text("sound check"), GemmaPart::Audio(&pcm)], EmbedMode::LocalPerforated)
            .unwrap();
        assert_eq!(e_multi.len(), OUTPUT_DIM);
    }

    #[test]
    fn streaming_sliding_window_matches_dense_masked_attention_above_258_tokens() {
        let t = 300usize; // > BIDIRECTIONAL_SLIDING_WINDOW + 1 (258)
        let heads = 2usize;
        let kv_heads = 1usize;
        let hd = 8usize;
        let win = 257usize;
        let q: Vec<f32> = (0..t * heads * hd).map(|i| ((i as f32) * 0.13).sin() * 0.4).collect();
        let k: Vec<f32> = (0..t * kv_heads * hd).map(|i| ((i as f32) * 0.17).cos() * 0.4).collect();
        let v: Vec<f32> = (0..t * kv_heads * hd).map(|i| ((i as f32) * 0.23).sin() * 0.5).collect();

        let mut streamed = vec![0.0f32; t * heads * hd];
        stream_sliding_window_attention_f32(&q, &k, &v, t, heads, kv_heads, hd, win, &mut streamed);

        // Reference via dense masked Candle matmul
        let dev = Device::Cpu;
        let qt = Tensor::from_vec(q, (1, t, heads, hd), &dev).unwrap().transpose(1, 2).unwrap().contiguous().unwrap();
        let kt = repeat_kv(Tensor::from_vec(k, (1, t, kv_heads, hd), &dev).unwrap().transpose(1, 2).unwrap().contiguous().unwrap(), heads / kv_heads).unwrap();
        let vt = repeat_kv(Tensor::from_vec(v, (1, t, kv_heads, hd), &dev).unwrap().transpose(1, 2).unwrap().contiguous().unwrap(), heads / kv_heads).unwrap();
        let mask = attention_mask(t, true, true, &dev).unwrap();
        let scores = qt.matmul(&kt.transpose(2, 3).unwrap().contiguous().unwrap()).unwrap().broadcast_add(&mask).unwrap();
        let ref_out = ops::softmax_last_dim(&scores).unwrap().matmul(&vt).unwrap().transpose(1, 2).unwrap().contiguous().unwrap().flatten_all().unwrap().to_vec1::<f32>().unwrap();

        let max_err = streamed
            .iter()
            .zip(ref_out.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(max_err < 1e-5, "sliding window streaming attention drifted: max_err={max_err}");
    }

    #[test]
    fn long_doc_paragraph_pinning_preserves_negations_neighbors_and_respects_budget() {
        let mut paras = vec!["제목: 계약 총칙".to_string()];
        for i in 1..=10 {
            if i == 5 {
                paras.push("제5조 단서 예외: 본 항목은 지급 대상에서 제외되며 불가함".to_string());
            } else {
                paras.push(format!("일반 안내 문단 {i}호 설명 텍스트입니다."));
            }
        }
        let doc = paras.join("\n\n");
        let selected = select_perforated_document_text(&doc, 0.65);
        assert!(selected.contains("제목: 계약 총칙"), "header must be pinned");
        assert!(selected.contains("제5조 단서 예외"), "negation/exception paragraph must be pinned");
        assert!(selected.contains("일반 안내 문단 4호"), "-1 neighbor must be expanded");
        assert!(selected.contains("일반 안내 문단 6호"), "+1 neighbor must be expanded");
        assert!(!selected.contains("일반 안내 문단 9호"), "unpinned distant paragraph should be omitted");
    }

    #[test]
    fn technical_paragraphs_are_pinned_but_words_that_merely_contain_haeng_are_not() {
        let names = "가나다라마바사아자차카타파하거너더러머버서어";
        let mut paras = vec!["빌드 안내".to_string()];
        for i in 1..=20 {
            paras.push(match i {
                4 => "빌드 단축키가 Ctrl+Shift+B 로 바뀌었다".to_string(),
                10 => "병렬 빌드는 cargo build -j 1 로 돌린다".to_string(),
                16 => "검수 결과는 C 열에 적는다".to_string(),
                _ => format!("작업 {} 을 진행하고 실행 기록에 남긴다", names.chars().nth(i).unwrap()),
            });
        }
        // a substring rule for "행" would pin every filler paragraph (진행 · 실행) and fall back to the full text
        assert!(paras.iter().enumerate().skip(1).filter(|(i, _)| ![4, 10, 16].contains(i)).all(|(_, p)| p.contains('행')));
        let doc = paras.join("\n\n");
        let selected = select_perforated_document_text(&doc, 0.65);
        assert_ne!(selected, doc, "a perforated selection, not the fallback");
        for i in [0, 3, 4, 5, 9, 10, 11, 15, 16, 17] {
            assert!(selected.contains(paras[i].as_str()), "paragraph {i} pinned: {}", paras[i]);
        }
        for i in [1, 2, 7, 13, 19, 20] {
            assert!(!selected.contains(paras[i].as_str()), "paragraph {i} left out: {}", paras[i]);
        }
    }

    #[test]
    fn a_long_negation_the_word_list_misses_still_pins_its_paragraph() {
        let mut paras = vec!["근무 규정".to_string()];
        for i in 1..=12 {
            paras.push(if i == 6 {
                "야간 작업에는 이 수당을 적용하지 않는다".to_string()
            } else {
                format!("근무 시간은 팀 일정표를 따른다 {}", "가나다라마바사아자차카타파".chars().nth(i).unwrap())
            });
        }
        // the word list alone has no entry for "-지 않-"
        let list = ["단서", "예외", "제외", "불가", "금지", "아닌", "아니", "미만", "초과", "이하", "이상", "경우", "조건", "한하여"];
        assert!(!list.iter().any(|k| paras[6].contains(k)));
        let selected = select_perforated_document_text(&paras.join("\n\n"), 0.65);
        for i in [5, 6, 7] {
            assert!(selected.contains(paras[i].as_str()), "paragraph {i}: {}", paras[i]);
        }
        assert!(!selected.contains(paras[2].as_str()) && !selected.contains(paras[11].as_str()));
    }

    #[test]
    fn auto_mode_keeps_shared_queries_and_small_crops_on_the_full_path() {
        use EmbedIntent::{CanonicalShared, LocalExplore};
        use EmbedMode::{Auto, CanonicalFull, LocalPerforated};
        // shared vectors: always the full path, even a long CPU document with audio
        assert_eq!(Auto.resolve(CanonicalShared, Role::Document, true, 4096, None, true), CanonicalFull);
        assert_eq!(LocalPerforated.resolve(CanonicalShared, Role::Document, true, 4096, None, false), CanonicalFull);
        assert_eq!(LocalPerforated.resolve(LocalExplore, Role::Query, true, 3, None, false), LocalPerforated);
        assert_eq!(CanonicalFull.resolve(LocalExplore, Role::Document, true, 4096, None, true), CanonicalFull);
        // crops: small or on a GPU -> full, a large CPU crop -> perforated
        assert_eq!(Auto.resolve(LocalExplore, Role::Document, true, 0, Some(SMALL_CROP_SUPERCELL_MAX), false), CanonicalFull);
        assert_eq!(Auto.resolve(LocalExplore, Role::Document, false, 0, Some(400), false), CanonicalFull);
        assert_eq!(Auto.resolve(LocalExplore, Role::Document, true, 0, Some(SMALL_CROP_SUPERCELL_MAX + 1), false), LocalPerforated);
        // audio / video: voiced chunks
        assert_eq!(Auto.resolve(LocalExplore, Role::Query, false, 0, None, true), LocalPerforated);
        // text: never a query, a document only past 512 tokens
        assert_eq!(Auto.resolve(LocalExplore, Role::Query, true, 4096, None, false), CanonicalFull);
        assert_eq!(Auto.resolve(LocalExplore, Role::Document, true, LONG_DOC_PERFORATE_THRESHOLD, None, false), CanonicalFull);
        assert_eq!(Auto.resolve(LocalExplore, Role::Document, true, LONG_DOC_PERFORATE_THRESHOLD + 1, None, false), LocalPerforated);
        // only the perforated path changes the SDS scope
        assert_eq!((LocalPerforated.sds_mode_suffix(), CanonicalFull.sds_mode_suffix(), Auto.sds_mode_suffix()), ("+perf", "", ""));
        assert_eq!(serde_json::to_value(Auto).unwrap(), "auto");
        assert_eq!(serde_json::from_str::<EmbedMode>("\"local_perforated\"").unwrap(), LocalPerforated);
    }

    #[test]
    fn embed_parts_auto_reports_the_path_that_ran() {
        use EmbedIntent::{CanonicalShared, LocalExplore};
        let g = GemmaEmbedder::deterministic_for_tests(7);
        let mut paras = vec!["머리말".to_string()];
        for i in 1..=20 {
            paras.push(format!("문단 {i} {}", "낱말 ".repeat(40)));
        }
        let long = paras.join("\n\n");
        assert!(g.token_count(&long).unwrap() > LONG_DOC_PERFORATE_THRESHOLD + 2);
        let ran = |parts: &[GemmaPart<'_>], intent, role| g.embed_parts_auto(parts, intent, role).unwrap().1;
        assert_eq!(ran(&[GemmaPart::Text(&long)], LocalExplore, Role::Document), EmbedMode::LocalPerforated);
        assert_eq!(ran(&[GemmaPart::Text(&long)], CanonicalShared, Role::Document), EmbedMode::CanonicalFull);
        assert_eq!(ran(&[GemmaPart::Text(&long)], LocalExplore, Role::Query), EmbedMode::CanonicalFull);
        assert_eq!(ran(&[GemmaPart::Text("짧은 메모")], LocalExplore, Role::Document), EmbedMode::CanonicalFull);
        // every paragraph pinned: the selection is the whole text, so the vector is the full path's and is not tagged
        let all_pinned = (0..21).map(|i| format!("단서 {i} {}", "낱말 ".repeat(40))).collect::<Vec<_>>().join("\n\n");
        assert_eq!(ran(&[GemmaPart::Text(&all_pinned)], LocalExplore, Role::Document), EmbedMode::CanonicalFull);
        let pcm = vec![0.1f32; 16_000];
        let img = RgbImage::new(8, 8, vec![0; 8 * 8 * 3]).unwrap();
        assert_eq!(ran(&[GemmaPart::Text("소리"), GemmaPart::Audio(&pcm)], LocalExplore, Role::Query), EmbedMode::LocalPerforated);
        assert_eq!(ran(&[GemmaPart::Image(&img)], LocalExplore, Role::Document), EmbedMode::CanonicalFull);
        // the plain call still takes an unresolved Auto as the full path
        let parts = [GemmaPart::Text(long.as_str())];
        assert_eq!(g.embed_parts_with_mode(&parts, EmbedMode::Auto).unwrap(), g.embed_parts(&parts).unwrap());
    }

    #[test]
    fn model_backend_embeds_tactile_curvature_and_vibro_4khz_into_768d_space() {
        let dir = std::env::temp_dir().join(format!("lv-gemma-tac-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let weights = dir.join("model.safetensors");
        let cfg = GemmaTextConfig {
            hidden_size: 64,
            intermediate_size: 128,
            num_layers: 2,
            num_heads: 2,
            num_kv_heads: 1,
            head_dim: 32,
            global_head_dim: 64,
            global_kv_heads: 1,
            vocab_size: 128,
            ple_dim: 64,
            output_dim: OUTPUT_DIM,
        };
        write_synthetic_gemma_safetensors(&weights, &cfg);
        let device = Device::Cpu;
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[&weights], DType::F32, &device).unwrap() };
        let tok = GemmaTokenTable::open(&weights, cfg.vocab_size, cfg.hidden_size, &device).unwrap();
        let model = GemmaTextModel::from_vb_with_config(
            cfg,
            &vb,
            tok,
            &device,
            true,
            &QuantRecipe::Off,
            Kernel::Dequant,
            None,
        )
        .unwrap();

        let center_peak = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0];
        let tac_desc = extract_tactile_descriptors(&center_peak);
        let tac_soft = descriptor_soft_tokens(&tac_desc, 0x7A1C_711E_0000_0001, &device)
            .unwrap()
            .narrow(1, 0, cfg.hidden_size)
            .unwrap();
        let tac_hidden = model.forward_embeds(&tac_soft.unsqueeze(0).unwrap()).unwrap();
        let tac_out = model.embed_hidden(&tac_hidden).unwrap();
        assert_eq!(tac_out.len(), OUTPUT_DIM);
        let tac_norm = tac_out.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((tac_norm - 1.0).abs() < 1e-4, "tac_norm={tac_norm}");

        let vibro: Vec<f32> = (0..32).map(|i| if i < 6 { 3.0 - 0.3 * i as f32 } else { 0.02 }).collect();
        let vib_desc = extract_vibro_descriptors(&vibro);
        let vib_soft = descriptor_soft_tokens(&vib_desc, 0xA4D1_04C2_0000_0002, &device)
            .unwrap()
            .narrow(1, 0, cfg.hidden_size)
            .unwrap();
        let vib_hidden = model.forward_embeds(&vib_soft.unsqueeze(0).unwrap()).unwrap();
        let vib_out = model.embed_hidden(&vib_hidden).unwrap();
        assert_eq!(vib_out.len(), OUTPUT_DIM);
        let vib_norm = vib_out.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((vib_norm - 1.0).abs() < 1e-4, "vib_norm={vib_norm}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn perforated_text_no_longer_false_pins_won_substrings() {
        let mut paras = vec!["문서 제목".to_string()];
        for i in 1..=10 {
            paras.push(match i {
                5 => "단가 5000원 지급 기준".to_string(),
                _ => format!("원산지 원본 회원 원하는 안내 문단 {i}"),
            });
        }
        let doc = paras.join("\n\n");
        let selected = select_perforated_document_text(&doc, 0.65);
        assert_ne!(selected, doc, "substring '원' must not cause fallback to full text");
        assert!(selected.contains("단가 5000원"));
        assert!(!selected.contains("문단 9"));
    }

    #[test]
    fn canonical_roles_and_blake3_cache_keys_isolate_query_vs_similarity() {
        assert_eq!(with_prompt(Role::FactCheck, " claim "), "task: fact checking | query: claim");
        assert_eq!(
            with_prompt_titled(Role::Document, Some("DOC-9"), " body "),
            "title: DOC-9 | text: body"
        );
        let k_q = cache_key_blake3("gemma2-distill-768-v1", "q8", Role::Query.embed_role_id(), "alpha");
        let k_s = cache_key_blake3("gemma2-distill-768-v1", "q8", Role::Similarity.embed_role_id(), "alpha");
        let k_f = cache_key_blake3("gemma2-distill-768-v1", "q8", Role::FactCheck.embed_role_id(), "alpha");
        assert_ne!(k_q, k_s);
        assert_ne!(k_q, k_f);
        assert_ne!(k_s, k_f);
    }

    #[test]
    fn soft_token_relay_buf_zeroizes_on_drop_and_wipe() {
        let mut buf = SoftTokenRelayBuf::from_raw(vec![1.5, -2.5, 3.0, 4.0], 2, 2, RelayModality::Vision);
        assert_eq!(buf.data().len(), 4);
        buf.wipe();
        assert_eq!(buf.tokens, 0);
        assert!(buf.data().iter().all(|&v| v == 0.0));
    }

    #[test]
    fn four_slot_switching_hold_gate_and_phase_batched_relay_work_on_synthetic_tensors() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let dir = std::env::temp_dir().join(format!("lv-gemma-3way-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let weights = dir.join("model.safetensors");
        let cfg = GemmaTextConfig {
            hidden_size: 64,
            intermediate_size: 128,
            num_layers: 2,
            num_heads: 2,
            num_kv_heads: 1,
            head_dim: 32,
            global_head_dim: 64,
            global_kv_heads: 1,
            vocab_size: 128,
            ple_dim: 64,
            output_dim: OUTPUT_DIM,
        };
        write_synthetic_gemma_safetensors(&weights, &cfg);

        // Minimal WordLevel tokenizer JSON compatible with tokenizers crate
        let mut vocab_entries = Vec::with_capacity(128);
        vocab_entries.push("\"<unk>\":0".to_string());
        for i in 1..128 {
            let tok = match i {
                1 => "eos".to_string(),
                2 => "bos".to_string(),
                3 => "alpha".to_string(),
                4 => "beta".to_string(),
                5 => "gamma".to_string(),
                _ => format!("w{i}"),
            };
            vocab_entries.push(format!("\"{tok}\":{i}"));
        }
        let tok_json = format!(
            "{{\"version\":\"1.0\",\"truncation\":null,\"padding\":null,\"added_tokens\":[],\"normalizer\":null,\"pre_tokenizer\":{{\"type\":\"Whitespace\"}},\"post_processor\":null,\"decoder\":null,\"model\":{{\"type\":\"WordLevel\",\"vocab\":{{{}}},\"unk_token\":\"<unk>\"}}}}",
            vocab_entries.join(",")
        );
        std::fs::write(dir.join("tokenizer.json"), tok_json).unwrap();

        let opts = GemmaLoadOptions {
            switching: SwitchingPolicy::StrictThreeWay,
            ..Default::default()
        };
        let mut embedder = GemmaEmbedder::load_with_config_on(&dir, cfg, opts, Device::Cpu).unwrap();
        if let EmbedderBackend::Model { test_vision_layers, .. } = &mut embedder.backend {
            *test_vision_layers = Some(1);
        }

        // Text-only loads neither Slot A nor Slot V
        let v1 = embedder.embed_text("alpha beta").unwrap();
        assert_eq!(embedder.active_slots(), (false, false, true));
        assert_eq!(embedder.slot_stats().vision_loads, 0);
        assert_eq!(embedder.slot_stats().audio_loads, 0);

        // HoldGate release drops Slot T while Slot 0 stays mapped; subsequent call reloads identically
        embedder.release_all_slots_for_hold_gate();
        assert_eq!(embedder.active_slots(), (false, false, false));
        let v2 = embedder.embed_text("alpha beta").unwrap();
        assert!(cosine(&v1, &v2) >= 0.999999);

        // Phase-Batched Relay with B=4 text items loads Slot T once
        let before = embedder.slot_stats();
        let batch_items = [
            vec![GemmaPart::Text("alpha")],
            vec![GemmaPart::Text("beta")],
            vec![GemmaPart::Text("gamma")],
            vec![GemmaPart::Text("alpha gamma")],
        ];
        let refs: Vec<&[GemmaPart<'_>]> = batch_items.iter().map(|v| v.as_slice()).collect();
        let outs = embedder.embed_batch_parts(&refs, EmbedMode::CanonicalFull, None).unwrap();
        assert_eq!(outs.len(), 4);
        assert_eq!(embedder.slot_stats().text_loads, before.text_loads);

        // EpochWatch cancels cleanly
        let epoch = AtomicU64::new(1);
        let watch = EpochWatch::capture(&epoch);
        epoch.store(2, Ordering::Release);
        let aborted = embedder.embed_batch_parts(&refs, EmbedMode::CanonicalFull, Some(&watch));
        assert_eq!(
            crate::watch::VisionAbort::of(&aborted.err().unwrap()),
            Some(crate::watch::VisionAbort::PrivacyLocked)
        );

        // Model-backend Vision Fast-Path evicts Slot T and loads only Slot V (0 B Text VRAM)
        assert!(embedder.active_slots().2);
        let before_dense = embedder.slot_stats();
        let img = RgbImage::new(64, 48, vec![80u8; 64 * 48 * 3]).unwrap();
        let dense_head = GemmaDensePatchHead::synthetic_for_tests(
            premium_discount_distill::heads::DensePatchHeadConfig::default(),
            7,
            &Device::Cpu,
        )
        .unwrap();
        let dense_grid = embedder.embed_dense_grid(&img, 12, Some(&dense_head), None).unwrap();
        assert_eq!(embedder.active_slots(), (false, true, false));
        let after_dense = embedder.slot_stats();
        assert_eq!(after_dense.vision_loads, before_dense.vision_loads + 1);
        assert_eq!(after_dense.text_loads, before_dense.text_loads);
        assert!(after_dense.evictions > before_dense.evictions);
        assert_eq!(dense_grid.pooled_768.len(), OUTPUT_DIM);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deterministic_dense_grid_enforces_unit_norm_epoch_watch_and_wipe() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let det = GemmaEmbedder::deterministic_for_tests(20260501);
        let img = RgbImage::new(64, 48, vec![42u8; 64 * 48 * 3]).unwrap();
        let epoch = AtomicU64::new(3);
        let watch = EpochWatch::capture(&epoch);

        let mut g1 = det.embed_dense_grid(&img, 12, None, Some(&watch)).unwrap();
        let g2 = det.embed_dense_grid(&img, 12, None, Some(&watch)).unwrap();
        assert_eq!(g1.pooled_768, g2.pooled_768);
        assert_eq!(g1.patch_embeds, g2.patch_embeds);
        let norm: f64 = g1.pooled_768.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>().sqrt();
        assert!((norm - 1.0).abs() < 1e-5, "norm={norm}");

        g1.wipe();
        assert!(g1.pooled_768.iter().all(|&v| v == 0.0));

        epoch.store(4, Ordering::Release);
        let err = det.embed_dense_grid(&img, 12, None, Some(&watch)).err().unwrap();
        assert_eq!(
            crate::watch::VisionAbort::of(&err),
            Some(crate::watch::VisionAbort::PrivacyLocked)
        );
    }

    #[test]
    fn batched_text_forward_and_cpu_packed_match_single_item_across_mixed_lengths() {
        let write_full_rank = |path: &Path, cfg: &GemmaTextConfig| {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut tensors = HashMap::<String, Tensor>::new();
            let det = |rows: usize, cols: usize, seed: u64| -> Tensor {
                let mut rng = 0x9E37_79B9_7F4A_7C15u64 ^ seed.wrapping_mul(0xBF58_476D_1CE4_E5B9);
                let v: Vec<f32> = (0..rows * cols)
                    .map(|_| {
                        rng ^= rng << 13;
                        rng ^= rng >> 7;
                        rng ^= rng << 17;
                        (((rng >> 11) as f32 / (1u64 << 53) as f32) - 0.5) * 2.0 * 0.06
                    })
                    .collect();
                Tensor::from_vec(v, (rows, cols), &Device::Cpu).unwrap()
            };
            let ones = |n: usize| Tensor::ones((n,), DType::F32, &Device::Cpu).unwrap();

            tensors.insert(EMBED_TOKENS.into(), det(cfg.vocab_size, cfg.hidden_size, 1).to_dtype(DType::BF16).unwrap());
            tensors.insert("language_model.ple.per_layer_model_projection.weight".into(), det(cfg.num_layers * cfg.ple_dim, cfg.hidden_size, 2));
            tensors.insert("language_model.ple.per_layer_projection_norm.weight".into(), ones(cfg.ple_dim));
            tensors.insert("language_model.norm.weight".into(), ones(cfg.hidden_size));
            tensors.insert("language_model.embedding_projection.weight".into(), det(cfg.output_dim, cfg.hidden_size, 3));

            for i in 0..cfg.num_layers {
                let is_full = i + 1 == cfg.num_layers;
                let (hd, kvh) = if is_full { (cfg.global_head_dim, cfg.global_kv_heads) } else { (cfg.head_dim, cfg.num_kv_heads) };
                let qd = cfg.num_heads * hd;
                let kvd = kvh * hd;
                let p = format!("language_model.layers.{i}");
                tensors.insert(format!("{p}.self_attn.q_proj.weight"), det(qd, cfg.hidden_size, 10 + i as u64));
                tensors.insert(format!("{p}.self_attn.k_proj.weight"), det(kvd, cfg.hidden_size, 20 + i as u64));
                tensors.insert(format!("{p}.self_attn.v_proj.weight"), det(kvd, cfg.hidden_size, 30 + i as u64));
                tensors.insert(format!("{p}.self_attn.o_proj.weight"), det(cfg.hidden_size, qd, 40 + i as u64));
                let qk_scale = Tensor::full(1.0f32 / (hd as f32).powf(0.25), (hd,), &Device::Cpu).unwrap();
                tensors.insert(format!("{p}.self_attn.q_norm.weight"), qk_scale.clone());
                tensors.insert(format!("{p}.self_attn.k_norm.weight"), qk_scale);
                tensors.insert(format!("{p}.mlp.gate_proj.weight"), det(cfg.intermediate_size, cfg.hidden_size, 50 + i as u64));
                tensors.insert(format!("{p}.mlp.up_proj.weight"), det(cfg.intermediate_size, cfg.hidden_size, 60 + i as u64));
                tensors.insert(format!("{p}.mlp.down_proj.weight"), det(cfg.hidden_size, cfg.intermediate_size, 70 + i as u64));
                tensors.insert(format!("{p}.input_layernorm.weight"), ones(cfg.hidden_size));
                tensors.insert(format!("{p}.post_attention_layernorm.weight"), ones(cfg.hidden_size));
                tensors.insert(format!("{p}.pre_feedforward_layernorm.weight"), ones(cfg.hidden_size));
                tensors.insert(format!("{p}.post_feedforward_layernorm.weight"), ones(cfg.hidden_size));
                tensors.insert(format!("{p}.ple_block.per_layer_input_gate.weight"), det(cfg.ple_dim, cfg.hidden_size, 80 + i as u64));
                tensors.insert(format!("{p}.ple_block.per_layer_projection.weight"), det(cfg.hidden_size, cfg.ple_dim, 90 + i as u64));
                tensors.insert(format!("{p}.ple_block.post_per_layer_input_norm.weight"), ones(cfg.hidden_size));
                tensors.insert(format!("{p}.layer_scalar"), Tensor::ones((1,), DType::F32, &Device::Cpu).unwrap());
            }
            candle_core::safetensors::save(&tensors, path).unwrap();
        };

        let dir_direct = std::env::temp_dir().join(format!("lv-gemma-batch-packed-dir-{}", std::process::id()));
        let dir_cached = std::env::temp_dir().join(format!("lv-gemma-batch-packed-cache-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir_direct);
        let _ = std::fs::remove_dir_all(&dir_cached);
        let cfg = GemmaTextConfig {
            hidden_size: 64,
            intermediate_size: 128,
            num_layers: 2,
            num_heads: 2,
            num_kv_heads: 1,
            head_dim: 32,
            global_head_dim: 64,
            global_kv_heads: 1,
            vocab_size: 128,
            ple_dim: 64,
            output_dim: OUTPUT_DIM,
        };
        write_full_rank(&dir_direct.join("model.safetensors"), &cfg);
        std::fs::create_dir_all(&dir_cached).unwrap();
        std::fs::copy(dir_direct.join("model.safetensors"), dir_cached.join("model.safetensors")).unwrap();

        let mut vocab_entries = Vec::with_capacity(128);
        vocab_entries.push("\"<unk>\":0".to_string());
        for i in 1..128 {
            let tok = match i {
                1 => "eos".to_string(),
                2 => "bos".to_string(),
                3 => "alpha".to_string(),
                4 => "beta".to_string(),
                5 => "gamma".to_string(),
                _ => format!("w{i}"),
            };
            vocab_entries.push(format!("\"{tok}\":{i}"));
        }
        let tok_json = format!(
            "{{\"version\":\"1.0\",\"truncation\":null,\"padding\":null,\"added_tokens\":[],\"normalizer\":null,\"pre_tokenizer\":{{\"type\":\"Whitespace\"}},\"post_processor\":null,\"decoder\":null,\"model\":{{\"type\":\"WordLevel\",\"vocab\":{{{}}},\"unk_token\":\"<unk>\"}}}}",
            vocab_entries.join(",")
        );
        std::fs::write(dir_direct.join("tokenizer.json"), &tok_json).unwrap();
        std::fs::write(dir_cached.join("tokenizer.json"), &tok_json).unwrap();

        let texts = [
            "alpha",
            "alpha beta gamma alpha beta gamma alpha",
            "beta gamma",
            "gamma alpha beta alpha",
            "beta",
            "alpha beta gamma w10 w11",
        ];
        let parts_storage: Vec<[GemmaPart<'_>; 1]> = texts.iter().map(|&t| [GemmaPart::Text(t)]).collect();
        let refs: Vec<&[GemmaPart<'_>]> = parts_storage.iter().map(|a| a.as_slice()).collect();

        // 1. Reference F32 (Kernel::Dequant, QuantRecipe::Off): B=1 vs batched [B, L, H]
        let emb_f32 = GemmaEmbedder::load_with_config_on(&dir_direct, cfg, GemmaLoadOptions::default(), Device::Cpu).unwrap();
        let single_f32: Vec<Vec<f32>> = texts.iter().map(|t| emb_f32.embed_text(t).unwrap()).collect();
        let batch_f32 = emb_f32.embed_batch_parts(&refs, EmbedMode::CanonicalFull, None).unwrap();
        assert_eq!(batch_f32.len(), texts.len());
        for i in 0..texts.len() {
            let c = cosine(&batch_f32[i], &single_f32[i]);
            assert!(c >= 0.99999, "F32 batch[{i}] drifted from B=1: cos={c}");
        }
        let f32_bytes = match &emb_f32.backend {
            EmbedderBackend::Model { slot_t, .. } => slot_t.lock().unwrap().as_ref().unwrap().layer_weight_bytes(),
            _ => unreachable!(),
        };

        // 2. Direct Kernel::CpuPacked + Q8_0 (GemmaLoadOptions::cpu_packed()) without QCache
        let emb_pq8 = GemmaEmbedder::load_with_config_on(&dir_direct, cfg, GemmaLoadOptions::cpu_packed(), Device::Cpu).unwrap();
        let pq8_bytes = match &emb_pq8.backend {
            EmbedderBackend::Model { slot_t, .. } => slot_t.lock().unwrap().as_ref().unwrap().layer_weight_bytes(),
            _ => unreachable!(),
        };
        assert!(pq8_bytes < f32_bytes / 2, "pq8_bytes={pq8_bytes}, f32_bytes={f32_bytes}");
        let single_pq8: Vec<Vec<f32>> = texts.iter().map(|t| emb_pq8.embed_text(t).unwrap()).collect();
        let batch_pq8 = emb_pq8.embed_batch_parts(&refs, EmbedMode::CanonicalFull, None).unwrap();
        for i in 0..texts.len() {
            let c_vs_single = cosine(&batch_pq8[i], &single_pq8[i]);
            assert!(c_vs_single >= 0.99999, "CpuPacked Q8 batch[{i}] vs B=1: cos={c_vs_single}");
            let c_vs_f32 = cosine(&batch_pq8[i], &single_f32[i]);
            assert!(c_vs_f32 >= 0.999, "CpuPacked Q8 batch[{i}] vs F32: cos={c_vs_f32}");
        }

        // 3. Cached QCache::Built -> QCache::Hit into Kernel::CpuPacked
        let opts_dq8 = GemmaLoadOptions {
            quant: GemmaLoadOptions::cpu_packed().quant,
            kernel: Kernel::Dequant,
            ..Default::default()
        };
        let emb_dq8 = GemmaEmbedder::load_with_config_on(&dir_cached, cfg, opts_dq8, Device::Cpu).unwrap();
        let single_dq8: Vec<Vec<f32>> = texts.iter().map(|t| emb_dq8.embed_text(t).unwrap()).collect();
        let emb_pq8_cached = GemmaEmbedder::load_with_config_on(&dir_cached, cfg, GemmaLoadOptions::cpu_packed(), Device::Cpu).unwrap();
        assert_eq!(emb_pq8_cached.quant_cache(), GemmaQuantCache::Hit);
        let batch_pq8_cached = emb_pq8_cached.embed_batch_parts(&refs, EmbedMode::CanonicalFull, None).unwrap();
        for i in 0..texts.len() {
            let c_vs_dq8 = cosine(&batch_pq8_cached[i], &single_dq8[i]);
            assert!(c_vs_dq8 >= 0.99999, "Cached CpuPacked Q8 batch[{i}] vs Dequant Q8: cos={c_vs_dq8}");
            assert!(cosine(&batch_pq8_cached[i], &single_f32[i]) >= 0.9995);
        }

        // 4. Kernel::CpuPacked + QuantRecipe::Off (PackedBF16W)
        let opts_bf16 = GemmaLoadOptions {
            kernel: Kernel::CpuPacked,
            ..Default::default()
        };
        let emb_bf16 = GemmaEmbedder::load_with_config_on(&dir_direct, cfg, opts_bf16, Device::Cpu).unwrap();
        let batch_bf16 = emb_bf16.embed_batch_parts(&refs, EmbedMode::CanonicalFull, None).unwrap();
        for i in 0..texts.len() {
            let c = cosine(&batch_bf16[i], &single_f32[i]);
            assert!(c >= 0.9999, "CpuPacked BF16 batch[{i}] vs F32: cos={c}");
        }

        let _ = std::fs::remove_dir_all(&dir_direct);
        let _ = std::fs::remove_dir_all(&dir_cached);
    }

    #[test]
    fn guards_f16_dtype_non_mrl_384d_and_revision_perforation() {
        assert!(validate_embedding_compute_dtype(DType::F16).is_err());
        assert!(validate_embedding_compute_dtype(DType::BF16).is_ok());
        assert!(validate_embedding_compute_dtype(DType::F32).is_ok());

        let v384 = vec![1.0f32; 384];
        assert!(truncate_mrl_256_checked(&v384, EmbedModelFamily::Fixed384NonMrl).is_err());
        assert!(truncate_mrl_256_checked(&v384, EmbedModelFamily::MrlNative768).is_ok());

        let prev = "제1조 목적\n일반 안내 사항 1\n일반 안내 사항 2\n일반 안내 사항 3\n부칙 100만원 지급";
        let curr = "제1조 목적\n일반 안내 사항 1\n변경된 단가 250만원 적용\n일반 안내 사항 3\n부칙 100만원 지급";
        let selected = select_perforated_document_text_with_revision(curr, Some(prev), &[], 0.4);
        assert!(selected.contains("변경된 단가 250만원 적용"));
    }

    #[test]
    fn mrl_256_projection_norm_parity_and_fast_cosine() {
        assert_eq!(MRL_256_DIM, 256);
        let det = GemmaEmbedder::deterministic_for_tests(20260501);
        let texts = [
            "BL-2026-08814 Commercial Invoice HS 8471.30",
            "선하증권 및 수입신고필증 품목 8471.30 검수 내역",
            "Completely unrelated garden trowel soil report",
        ];
        let mut singles_256 = Vec::new();
        for &t in &texts {
            let full = det.embed_text(t).unwrap();
            assert_eq!(full.len(), OUTPUT_DIM);
            let mrl = det.embed_text_mrl_256(t).unwrap();
            assert_eq!(mrl.len(), MRL_256_DIM);
            let ref_mrl = truncate_mrl_unit_64(&full, MRL_256_DIM).unwrap();
            assert_eq!(mrl, ref_mrl);
            let norm: f64 = mrl.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>().sqrt();
            assert!((norm - 1.0).abs() < 1e-6, "256d norm drifted: {norm}");
            singles_256.push(mrl);
        }
        let batched_256 = det.embed_texts_mrl_256(&texts).unwrap();
        assert_eq!(batched_256, singles_256);

        let img = RgbImage {
            width: 32,
            height: 32,
            pixels: (0..(32 * 32 * 3)).map(|i| ((i * 37) % 251) as u8).collect(),
        };
        let img_full = det.embed_image(&img).unwrap();
        let img_256 = det.embed_image_mrl_256(&img).unwrap();
        assert_eq!(img_256, truncate_mrl_256(&img_full).unwrap());

        for i in 0..batched_256.len() {
            for j in 0..batched_256.len() {
                let d = dot_unit_fast(&batched_256[i], &batched_256[j]);
                let c = cosine(&batched_256[i], &batched_256[j]);
                assert!((d - c).abs() < 1e-6, "dot_unit_fast={d} vs cosine={c}");
            }
        }
        // Tail non-multiple-of-4 vector check
        let a = vec![0.6f32, 0.8, 0.0, 0.0, 0.0, 0.0, 0.0];
        let b = vec![0.6f32, -0.8, 0.0, 0.0, 0.0, 0.0, 0.0];
        assert!((dot_unit_fast(&a, &b) - cosine(&a, &b)).abs() < 1e-6);

        let head = GemmaDensePatchHead::synthetic_for_tests(
            premium_discount_distill::heads::DensePatchHeadConfig::default(),
            44,
            &Device::Cpu,
        )
        .unwrap();
        let grid = det.encode_vision_dense_fast(&img, 12, &head, None).unwrap();
        assert_eq!(grid.pooled_768.len(), OUTPUT_DIM);
        assert!(!det.has_vision_slot());
        assert!(!det.has_text_slot());
    }

    #[test]
    fn unload_text_slot_keeps_vision_slot_and_fast_dense_works() {
        let dir = std::env::temp_dir().join(format!("lv-gemma-unload-slot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let cfg = GemmaTextConfig {
            hidden_size: 64,
            intermediate_size: 128,
            num_layers: 2,
            num_heads: 2,
            num_kv_heads: 1,
            head_dim: 32,
            global_head_dim: 64,
            global_kv_heads: 1,
            vocab_size: 128,
            ple_dim: 64,
            output_dim: OUTPUT_DIM,
        };
        write_synthetic_gemma_safetensors(&dir.join("model.safetensors"), &cfg);
        let tok_json = "{\"version\":\"1.0\",\"truncation\":null,\"padding\":null,\"added_tokens\":[],\"normalizer\":null,\"pre_tokenizer\":{\"type\":\"Whitespace\"},\"post_processor\":null,\"decoder\":null,\"model\":{\"type\":\"WordLevel\",\"vocab\":{\"<unk>\":0,\"eos\":1,\"bos\":2,\"hello\":3},\"unk_token\":\"<unk>\"}}";
        std::fs::write(dir.join("tokenizer.json"), tok_json).unwrap();
        let opts = GemmaLoadOptions {
            switching: SwitchingPolicy::StrictThreeWay,
            ..Default::default()
        };
        let mut emb = GemmaEmbedder::load_with_config_on(&dir, cfg, opts, Device::Cpu).unwrap();
        if let EmbedderBackend::Model { test_vision_layers, .. } = &mut emb.backend {
            *test_vision_layers = Some(1);
        }
        assert!(emb.has_text_slot());
        assert!(!emb.has_vision_slot());

        let head = GemmaDensePatchHead::synthetic_for_tests(
            premium_discount_distill::heads::DensePatchHeadConfig::default(),
            45,
            &Device::Cpu,
        )
        .unwrap();
        let img = RgbImage::new(64, 48, vec![90u8; 64 * 48 * 3]).unwrap();
        let g = emb.encode_vision_dense_fast(&img, 12, &head, None).unwrap();
        assert_eq!(g.pooled_768.len(), OUTPUT_DIM);
        assert!(emb.has_vision_slot());

        emb.unload_text_slot();
        assert!(!emb.has_text_slot(), "Slot T should be unloaded");
        assert!(emb.has_vision_slot(), "Slot V must stay resident");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
