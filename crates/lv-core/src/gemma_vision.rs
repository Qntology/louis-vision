//! embeddinggemma-2 이미지·비디오 경로.
//!
//! 이미지를 크기 조정(bicubic, antialias)하고 16x16 패치로 나눈 뒤, 비전 타워(16층, 2차원 axial RoPE)를 거쳐
//! 3x3 평균 풀링과 투영으로 512차원 소프트 토큰을 만든다. 구조와 연산은 transformers 5.17의 Gemma4VisionModel,
//! Gemma4MultimodalEmbedder, Gemma4ImageProcessor를 따른다. 참조 비교는 tests/embeddinggemma_vision.rs.
//!
//! 비디오는 프레임마다 같은 경로를 쓰고 프레임당 최대 140 토큰을 쓴다. 디코딩은 이 모듈 밖의 일이다.
//! 추정으로 채운 부분: 비디오 프레임 선택 규칙(overflow uniform). 설치된 transformers에는 이 옵션이 없다.

use std::collections::HashSet;

use candle_core::quantized::QTensor;
use candle_core::{Device, Result, Tensor, D};
use candle_nn::{ops, Linear, Module, VarBuilder};
use zeroize::Zeroize;

use crate::quant::{Lin, TowerQuant};
use crate::watch::{EpochWatch, VisionAbort};
use premium_discount_distill::heads::{DensePatchHeadOutput, GemmaDensePatchHead};

/// 패치 한 변 (픽셀)
pub const PATCH_SIZE: usize = 16;
/// 풀링 커널 한 변. 소프트 토큰 한 개는 패치 3x3 칸의 평균이다
pub const POOLING_KERNEL: usize = 3;
/// 목표 높이와 너비는 이 값의 배수여야 한다 (패치 크기 x 풀링 커널)
pub const SIDE_MULTIPLE: usize = PATCH_SIZE * POOLING_KERNEL;
/// 이미지 한 장의 소프트 토큰 상한 (processor_config.json image_processor.max_soft_tokens)
pub const IMAGE_MAX_SOFT_TOKENS: usize = 280;
/// 비디오 프레임 한 장의 소프트 토큰 상한 (processor_config.json video_processor.max_soft_tokens)
pub const VIDEO_MAX_SOFT_TOKENS: usize = 140;
/// 비디오 샘플링 목표 (초당 프레임 수)
pub const VIDEO_FPS: f64 = 1.0;
/// 비디오에서 가져올 최대 프레임 수
pub const VIDEO_MAX_FRAMES: usize = 32;
/// 소프트 토큰 차원 (embed_vision 출력, 텍스트 hidden size와 같다)
pub const SOFT_TOKEN_DIM: usize = 512;
/// Sim 모드 288×192 공배수 정규 격자 (16 및 48의 최소공배수, 12×18 = 216 조밀 패치)
pub const SIM_DENSE_W: usize = 288;
pub const SIM_DENSE_H: usize = 192;
pub const SIM_DENSE_PATCHES: usize = (SIM_DENSE_W / PATCH_SIZE) * (SIM_DENSE_H / PATCH_SIZE);

const HIDDEN: usize = 768;
const HEADS: usize = 12;
const HEAD_DIM: usize = 64;
const LAYERS: usize = 16;
const INTERMEDIATE: usize = 3072;
const POSITION_TABLE: usize = 10240;
const PATCH_DIM: usize = PATCH_SIZE * PATCH_SIZE * 3;
const ROPE_THETA: f32 = 100.0;
const RMS_EPS: f64 = 1e-6;
/// processor_config.json의 rescale_factor (1/255)
#[cfg(test)]
const RESCALE: f32 = 0.00392156862745098;
/// bicubic 커널의 a 값 (torch와 PIL 모두 -0.5)
const BICUBIC_A: f64 = -0.5;

/// RGB 8비트 이미지. 픽셀은 행 우선, 채널 인터리브 (R G B R G B ...)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
}

impl RgbImage {
    /// 픽셀 개수가 width x height x 3과 맞는지 확인한다
    pub fn new(width: usize, height: usize, pixels: Vec<u8>) -> Result<Self> {
        if width == 0 || height == 0 {
            return Err(candle_core::Error::Msg("image size must be positive".into()));
        }
        let expected = width * height * 3;
        if pixels.len() != expected {
            return Err(candle_core::Error::Msg(format!(
                "RGB image {width}x{height} needs {expected} bytes, got {}",
                pixels.len()
            )));
        }
        Ok(Self { width, height, pixels })
    }
}

/// 목표 크기 (높이, 너비). 패치 수가 max_soft_tokens x 9를 넘지 않는 가장 큰 크기이고, 각 변은 48의 배수다.
/// transformers의 get_aspect_ratio_preserving_size와 같은 규칙이다.
pub fn target_size(height: usize, width: usize, max_soft_tokens: usize) -> Result<(usize, usize)> {
    let max_patches = max_soft_tokens * POOLING_KERNEL * POOLING_KERNEL;
    let target_px = (max_patches * PATCH_SIZE * PATCH_SIZE) as f64;
    let factor = (target_px / (height * width) as f64).sqrt();
    let side = SIDE_MULTIPLE as f64;
    let mut th = ((factor * height as f64) / side).floor() as usize * SIDE_MULTIPLE;
    let mut tw = ((factor * width as f64) / side).floor() as usize * SIDE_MULTIPLE;
    if th == 0 && tw == 0 {
        return Err(candle_core::Error::Msg(format!("cannot resize {height}x{width} to a multiple of {SIDE_MULTIPLE}")));
    }
    let max_side = (max_patches / (POOLING_KERNEL * POOLING_KERNEL)) * SIDE_MULTIPLE;
    if th == 0 {
        th = SIDE_MULTIPLE;
        tw = (width / height * SIDE_MULTIPLE).min(max_side);
    } else if tw == 0 {
        tw = SIDE_MULTIPLE;
        th = (height / width * SIDE_MULTIPLE).min(max_side);
    }
    if (th * tw) as f64 > target_px {
        return Err(candle_core::Error::Msg(format!("{th}x{tw} exceeds {max_patches} patches")));
    }
    Ok((th, tw))
}

/// 이미지 한 장이 내는 소프트 토큰 수 (목표 크기에서 계산한다. 인코딩 결과 길이와 같아야 한다)
pub fn soft_token_count(height: usize, width: usize, max_soft_tokens: usize) -> Result<usize> {
    let (th, tw) = target_size(height, width, max_soft_tokens)?;
    Ok((th / SIDE_MULTIPLE) * (tw / SIDE_MULTIPLE))
}

/// torch uint8 경로의 고정소수점 가중치 소수 비트 (32 - 8 - 2)
const PRECISION_BITS: u32 = 22;
/// 고정소수점 누산에서 쓰는 반올림 상수 (2^21)
const ROUND: i64 = 1 << (PRECISION_BITS - 1);

/// 8비트로 되돌린다: 오른쪽으로 22비트 옮기고 0~255로 자른다
fn clip8(acc: i64) -> u8 {
    (acc >> PRECISION_BITS).clamp(0, 255) as u8
}

/// 축 하나의 리샘플링 가중치. 시작 인덱스와 각 입력 칸의 정수 가중치(2^22 배율)를 가진다.
struct Taps {
    start: usize,
    weights: Vec<i64>,
}

fn cubic(x: f64) -> f64 {
    let x = x.abs();
    if x < 1.0 {
        ((BICUBIC_A + 2.0) * x - (BICUBIC_A + 3.0)) * x * x + 1.0
    } else if x < 2.0 {
        (((x - 5.0) * x + 8.0) * x - 4.0) * BICUBIC_A
    } else {
        0.0
    }
}

/// torch의 antialias bicubic 가중치 (축 한 개). 축소일 때는 커널을 배율만큼 넓힌다.
fn antialias_taps(input: usize, output: usize) -> Vec<Taps> {
    let scale = input as f64 / output as f64;
    let support = if scale >= 1.0 { 2.0 * scale } else { 2.0 };
    let invscale = if scale >= 1.0 { 1.0 / scale } else { 1.0 };
    (0..output)
        .map(|i| {
            let center = scale * (i as f64 + 0.5);
            let start = (center - support + 0.5).trunc().max(0.0) as usize;
            let end = ((center + support + 0.5).trunc() as usize).min(input);
            let raw: Vec<f64> = (start..end)
                .map(|j| cubic((j as f64 - center + 0.5) * invscale))
                .collect();
            let total: f64 = raw.iter().sum();
            let scale = (1i64 << PRECISION_BITS) as f64;
            Taps {
                start,
                weights: raw
                    .iter()
                    .map(|w| {
                        let x = w / total;
                        // C++의 static_cast<int>(x * 2^22 +- 0.5)와 같다 (0을 향해 자른다)
                        (x * scale + if x >= 0.0 { 0.5 } else { -0.5 }) as i64
                    })
                    .collect(),
            }
        })
        .collect()
}

/// 크기 조정 (bicubic, antialias). 가로 pass 결과를 8비트로 반올림해 두고, 세로 pass를 한 번 더 한다.
/// torchvision의 tvF.resize(uint8 텐서, BICUBIC, antialias=True)와 같다. 중간 반올림까지 맞춰야 값이 일치한다
/// 정수 고정소수점으로 계산한다. 작은 골든 값은 torch와 비트 단위로 같고, 큰 이미지는 일부 픽셀이 1만큼 다를 수 있다.
pub fn resize_bicubic(image: &RgbImage, height: usize, width: usize) -> RgbImage {
    use rayon::prelude::*;

    let (ih, iw) = (image.height, image.width);
    let htaps = antialias_taps(iw, width);
    let vtaps = antialias_taps(ih, height);

    let mut mid = vec![0u8; ih * width * 3];
    let horiz_row = |(y, row): (usize, &mut [u8])| {
        let src_base = y * iw;
        for (x, t) in htaps.iter().enumerate() {
            for c in 0..3 {
                let mut acc = ROUND;
                for (k, &w) in t.weights.iter().enumerate() {
                    acc += w * image.pixels[(src_base + t.start + k) * 3 + c] as i64;
                }
                row[x * 3 + c] = clip8(acc);
            }
        }
    };
    if ih * width >= 65_536 {
        mid.par_chunks_exact_mut(width * 3).enumerate().for_each(horiz_row);
    } else {
        mid.chunks_exact_mut(width * 3).enumerate().for_each(horiz_row);
    }

    let mut out = vec![0u8; height * width * 3];
    let vert_row = |(y, row): (usize, &mut [u8])| {
        let t = &vtaps[y];
        for x in 0..width {
            for c in 0..3 {
                let mut acc = ROUND;
                for (k, &w) in t.weights.iter().enumerate() {
                    acc += w * mid[((t.start + k) * width + x) * 3 + c] as i64;
                }
                row[x * 3 + c] = clip8(acc);
            }
        }
    };
    if height * width >= 65_536 {
        out.par_chunks_exact_mut(width * 3).enumerate().for_each(vert_row);
    } else {
        out.chunks_exact_mut(width * 3).enumerate().for_each(vert_row);
    }
    RgbImage { width, height, pixels: out }
}

/// 모델 입력 (패치 단위). 패치 순서는 행 우선이고, 패치 안 픽셀 순서는 (행, 열, 채널)이다.
#[derive(Debug, Clone, PartialEq)]
pub struct Preprocessed {
    /// [n, 768]. 값은 2 * (픽셀 / 255 - 0.5)
    pub pixels: Vec<f32>,
    /// 패치마다 (x, y) = (열, 행)
    pub positions: Vec<[u32; 2]>,
    /// 패치 격자 (행 수, 열 수)
    pub grid: (usize, usize),
}

/// 리사이즈, 리스케일, 패치화. transformers Gemma4ImageProcessor와 같은 순서다.
pub fn preprocess(image: &RgbImage, max_soft_tokens: usize) -> Result<Preprocessed> {
    let (th, tw) = target_size(image.height, image.width, max_soft_tokens)?;
    let owned;
    let img = if (th, tw) == (image.height, image.width) {
        image
    } else {
        owned = resize_bicubic(image, th, tw);
        &owned
    };

    let (ph, pw) = (th / PATCH_SIZE, tw / PATCH_SIZE);
    let mut pixels = vec![0.0f32; ph * pw * PATCH_DIM];
    premium_discount_cpu_kernels::patchify_norm_hwc_u8_f32(
        &img.pixels,
        tw,
        th,
        PATCH_SIZE,
        1,
        [0.5; 3],
        [0.5; 3],
        &mut pixels,
    );
    let mut positions = Vec::with_capacity(ph * pw);
    for py in 0..ph {
        for px in 0..pw {
            positions.push([px as u32, py as u32]);
        }
    }
    Ok(Preprocessed {
        pixels,
        positions,
        grid: (ph, pw),
    })
}

/// 16배수 목표 크기 `(높이, 너비)`: 16×16 풀링 전 조밀 패치(`max_patches`) 예산 내에서 비율을 보존한다.
pub fn target_size_dense(height: usize, width: usize, max_patches: usize) -> Result<(usize, usize)> {
    if height == 0 || width == 0 || max_patches == 0 {
        return Err(candle_core::Error::Msg("target_size_dense requires positive dims and max_patches".into()));
    }
    let target_px = (max_patches * PATCH_SIZE * PATCH_SIZE) as f64;
    let factor = (target_px / (height * width) as f64).sqrt();
    let side = PATCH_SIZE as f64;
    let mut th = ((factor * height as f64) / side).floor() as usize * PATCH_SIZE;
    let mut tw = ((factor * width as f64) / side).floor() as usize * PATCH_SIZE;
    if th == 0 && tw == 0 {
        return Err(candle_core::Error::Msg(format!(
            "cannot resize {height}x{width} to a multiple of {PATCH_SIZE}"
        )));
    }
    let max_side = max_patches * PATCH_SIZE;
    if th == 0 {
        th = PATCH_SIZE;
        tw = ((width / height.max(1)) * PATCH_SIZE).clamp(PATCH_SIZE, max_side);
    } else if tw == 0 {
        tw = PATCH_SIZE;
        th = ((height / width.max(1)) * PATCH_SIZE).clamp(PATCH_SIZE, max_side);
    }
    Ok((th, tw))
}

/// 16배수 조밀 전처리 (`preprocess_dense`): 3×3 풀링 없이 `[ph, pw]` 패치 그리드를 직접 생성한다.
pub fn preprocess_dense(image: &RgbImage, max_patches: usize) -> Result<Preprocessed> {
    let (th, tw) = target_size_dense(image.height, image.width, max_patches)?;
    let owned;
    let img = if (th, tw) == (image.height, image.width) {
        image
    } else {
        owned = resize_bicubic(image, th, tw);
        &owned
    };
    let (ph, pw) = (th / PATCH_SIZE, tw / PATCH_SIZE);
    let mut pixels = vec![0.0f32; ph * pw * PATCH_DIM];
    premium_discount_cpu_kernels::patchify_norm_hwc_u8_f32(
        &img.pixels,
        tw,
        th,
        PATCH_SIZE,
        1,
        [0.5; 3],
        [0.5; 3],
        &mut pixels,
    );
    let mut positions = Vec::with_capacity(ph * pw);
    for py in 0..ph {
        for px in 0..pw {
            positions.push([px as u32, py as u32]);
        }
    }
    Ok(Preprocessed {
        pixels,
        positions,
        grid: (ph, pw),
    })
}

/// Sim 모드 288×192 공배수 격자(`12×18 = 216` 패치) 전용 조밀 전처리.
pub fn preprocess_dense_sim(image: &RgbImage) -> Result<Preprocessed> {
    let owned;
    let img = if (image.height, image.width) == (SIM_DENSE_H, SIM_DENSE_W) {
        image
    } else {
        owned = resize_bicubic(image, SIM_DENSE_H, SIM_DENSE_W);
        &owned
    };
    let (ph, pw) = (SIM_DENSE_H / PATCH_SIZE, SIM_DENSE_W / PATCH_SIZE);
    let mut pixels = vec![0.0f32; ph * pw * PATCH_DIM];
    premium_discount_cpu_kernels::patchify_norm_hwc_u8_f32(
        &img.pixels,
        SIM_DENSE_W,
        SIM_DENSE_H,
        PATCH_SIZE,
        1,
        [0.5; 3],
        [0.5; 3],
        &mut pixels,
    );
    let mut positions = Vec::with_capacity(ph * pw);
    for py in 0..ph {
        for px in 0..pw {
            positions.push([px as u32, py as u32]);
        }
    }
    Ok(Preprocessed {
        pixels,
        positions,
        grid: (ph, pw),
    })
}

/// 비디오에서 가져올 프레임 번호. 초당 1프레임을 목표로 하고 최대 32프레임까지 고르게 나눈다.
/// 추정: transformers 5.17의 video processor에는 overflow 옵션이 없어서 규칙을 재구성했다.
pub fn video_frame_indices(total_frames: usize, source_fps: f64) -> Vec<usize> {
    if total_frames == 0 || !(source_fps > 0.0) {
        return Vec::new();
    }
    let duration = total_frames as f64 / source_fps;
    let wanted = ((duration * VIDEO_FPS) as usize).max(1);
    let count = wanted.min(VIDEO_MAX_FRAMES).min(total_frames);
    let step = total_frames as f64 / count as f64;
    (0..count).map(|k| (k as f64 * step) as usize).collect()
}

/// RMS norm: x / sqrt(mean(x^2) + eps) * weight. weight가 None이면 스케일 없이 정규화만 한다.
fn rms_norm(x: &Tensor, weight: Option<&Tensor>) -> Result<Tensor> {
    if let Some(w) = weight {
        if !x.device().is_cpu()
            && crate::device::accel_op_ok(x.device(), crate::device::AccelOp::DecoderOps)
        {
            if let Ok(y) = candle_core::decoder_ops::rmsnorm_fused(x, w, RMS_EPS as f32, false) {
                return Ok(y);
            }
        }
    }
    let inv = x.sqr()?.mean_keepdim(D::Minus1)?.affine(1.0, RMS_EPS)?.powf(-0.5)?;
    let y = x.broadcast_mul(&inv)?;
    match weight {
        Some(w) => y.broadcast_mul(w),
        None => Ok(y),
    }
}

fn rotate_half(x: &Tensor) -> Result<Tensor> {
    let d = x.dim(D::Minus1)?;
    let x1 = x.narrow(D::Minus1, 0, d / 2)?;
    let x2 = x.narrow(D::Minus1, d / 2, d / 2)?;
    Tensor::cat(&[&x2.neg()?, &x1], D::Minus1)
}

/// 2차원 axial RoPE. 앞 32채널은 x 위치, 뒤 32채널은 y 위치로 돌린다. x: [n, heads, 64], cos, sin: [n, 1, 64]
fn apply_rope(x: &Tensor, cos: &Tensor, sin: &Tensor) -> Result<Tensor> {
    let half = HEAD_DIM / 2;
    let mut parts = Vec::with_capacity(2);
    for p in 0..2 {
        let xp = x.narrow(D::Minus1, p * half, half)?;
        let cp = cos.narrow(D::Minus1, p * half, half)?;
        let sp = sin.narrow(D::Minus1, p * half, half)?;
        parts.push(xp.broadcast_mul(&cp)?.broadcast_add(&rotate_half(&xp)?.broadcast_mul(&sp)?)?);
    }
    Tensor::cat(&parts, D::Minus1)
}

/// 패치 위치마다 cos, sin 표 [n, 1, 64]. 채널 순서는 [x 주파수, x 주파수, y 주파수, y 주파수] (각 16개).
fn rope_tables(positions: &[[u32; 2]], dev: &Device) -> Result<(Tensor, Tensor)> {
    let n = positions.len();
    let inv_freq: Vec<f32> = (0..HEAD_DIM / 4)
        .map(|i| 1.0 / ROPE_THETA.powf((2 * i) as f32 / (HEAD_DIM / 2) as f32))
        .collect();
    let mut cos = Vec::with_capacity(n * HEAD_DIM);
    let mut sin = Vec::with_capacity(n * HEAD_DIM);
    for p in positions {
        for axis in [p[0] as f32, p[1] as f32] {
            for _ in 0..2 {
                for &f in &inv_freq {
                    let angle = axis * f;
                    cos.push(angle.cos());
                    sin.push(angle.sin());
                }
            }
        }
    }
    Ok((
        Tensor::from_vec(cos, (n, 1, HEAD_DIM), dev)?,
        Tensor::from_vec(sin, (n, 1, HEAD_DIM), dev)?,
    ))
}

fn linear(vb: &VarBuilder, out_dim: usize, in_dim: usize) -> Result<Linear> {
    Ok(Linear::new(vb.get((out_dim, in_dim), "weight")?, None))
}

struct Block {
    input_norm: Tensor,
    post_attn_norm: Tensor,
    pre_ff_norm: Tensor,
    post_ff_norm: Tensor,
    q_proj: Lin,
    k_proj: Lin,
    v_proj: Lin,
    o_proj: Lin,
    q_norm: Tensor,
    k_norm: Tensor,
    gate: Lin,
    up: Lin,
    down: Lin,
}

/// 양자화 대상 선형층의 이름 (캐시 이름의 끝)
const BLOCK_LINEARS: [&str; 7] = ["q_proj", "k_proj", "v_proj", "o_proj", "gate_proj", "up_proj", "down_proj"];

impl Block {
    fn load(l: &VarBuilder, i: usize, q: &mut TowerQuant) -> Result<Self> {
        let a = l.pp("self_attn");
        let mlp = l.pp("mlp");
        let key = |name: &str| format!("layers.{i}.{name}");
        // 체크포인트는 선형 층을 clippable wrapper로 저장한다 (`...proj.linear.weight`). 클리핑은 꺼져 있다.
        Ok(Self {
            input_norm: l.pp("input_layernorm").get(HIDDEN, "weight")?,
            post_attn_norm: l.pp("post_attention_layernorm").get(HIDDEN, "weight")?,
            pre_ff_norm: l.pp("pre_feedforward_layernorm").get(HIDDEN, "weight")?,
            post_ff_norm: l.pp("post_feedforward_layernorm").get(HIDDEN, "weight")?,
            q_proj: q.lin(&a.pp("q_proj").pp("linear"), i, (HIDDEN, HIDDEN), key("q_proj"))?,
            k_proj: q.lin(&a.pp("k_proj").pp("linear"), i, (HIDDEN, HIDDEN), key("k_proj"))?,
            v_proj: q.lin(&a.pp("v_proj").pp("linear"), i, (HIDDEN, HIDDEN), key("v_proj"))?,
            o_proj: q.lin(&a.pp("o_proj").pp("linear"), i, (HIDDEN, HIDDEN), key("o_proj"))?,
            q_norm: a.pp("q_norm").get(HEAD_DIM, "weight")?,
            k_norm: a.pp("k_norm").get(HEAD_DIM, "weight")?,
            gate: q.lin(&mlp.pp("gate_proj").pp("linear"), i, (INTERMEDIATE, HIDDEN), key("gate_proj"))?,
            up: q.lin(&mlp.pp("up_proj").pp("linear"), i, (INTERMEDIATE, HIDDEN), key("up_proj"))?,
            down: q.lin(&mlp.pp("down_proj").pp("linear"), i, (HIDDEN, INTERMEDIATE), key("down_proj"))?,
        })
    }

    fn attention(&self, x: &Tensor, cos: &Tensor, sin: &Tensor) -> Result<Tensor> {
        let (out, _kv) = self.attention_kv(x, cos, sin, None)?;
        Ok(out)
    }

    fn attention_kv(
        &self,
        x: &Tensor,
        cos: &Tensor,
        sin: &Tensor,
        ctx_kv: Option<&(Tensor, Tensor)>,
    ) -> Result<(Tensor, (Tensor, Tensor))> {
        let n = x.dim(0)?;
        let q = self.q_proj.forward(x)?.reshape((n, HEADS, HEAD_DIM))?;
        let q = apply_rope(&rms_norm(&q, Some(&self.q_norm))?, cos, sin)?;
        let k_new = self.k_proj.forward(x)?.reshape((n, HEADS, HEAD_DIM))?;
        let k_new = apply_rope(&rms_norm(&k_new, Some(&self.k_norm))?, cos, sin)?;
        let v_new = rms_norm(&self.v_proj.forward(x)?.reshape((n, HEADS, HEAD_DIM))?, None)?;

        let (k, v) = match ctx_kv {
            Some((ck, cv)) => (Tensor::cat(&[ck, &k_new], 0)?, Tensor::cat(&[cv, &v_new], 0)?),
            None => (k_new.clone(), v_new.clone()),
        };
        let n_kv = k.dim(0)?;

        if x.device().is_cpu() && x.dtype() == candle_core::DType::F32 {
            let q_vec = q.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
            let k_vec = k.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
            let v_vec = v.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
            let mut out = vec![0.0f32; n * HEADS * HEAD_DIM];
            let cfg = premium_discount_cpu_kernels::CpuStreamAttnCfg {
                num_heads: HEADS,
                num_kv_heads: HEADS,
                head_dim: HEAD_DIM,
                scale: 1.0,
                causal: false,
                past_offset: 0,
            };
            premium_discount_cpu_kernels::stream_attention_f32(&q_vec, &k_vec, &v_vec, n, n_kv, &cfg, &mut out);
            let out = Tensor::from_vec(out, (n, HEADS * HEAD_DIM), x.device())?;
            return Ok((self.o_proj.forward(&out)?, (k_new, v_new)));
        }

        let q = q.transpose(0, 1)?.contiguous()?;
        let k_t = k.transpose(0, 1)?.contiguous()?;
        let v_t = v.transpose(0, 1)?.contiguous()?;
        let out = if ctx_kv.is_none()
            && crate::device::accel_op_ok(x.device(), crate::device::AccelOp::FlashAttn)
        {
            let cfg = candle_nn::flash_attn::FlashAttnConfig::new(1.0);
            match candle_nn::flash_attn::flash_attn_bhsd(&q.unsqueeze(0)?, &k_t.unsqueeze(0)?, &v_t.unsqueeze(0)?, &cfg) {
                Ok(o) => o.squeeze(0)?,
                Err(_) => {
                    let scores = q.matmul(&k_t.transpose(1, 2)?.contiguous()?)?;
                    ops::softmax_last_dim(&scores)?.matmul(&v_t)?
                }
            }
        } else {
            let scores = q.matmul(&k_t.transpose(1, 2)?.contiguous()?)?;
            ops::softmax_last_dim(&scores)?.matmul(&v_t)?
        };
        let out = out
            .transpose(0, 1)?
            .contiguous()?
            .reshape((n, HEADS * HEAD_DIM))?;
        Ok((self.o_proj.forward(&out)?, (k_new, v_new)))
    }
}

/// 이미지 인코더. 비전 타워 + 풀링 + 임베딩 투영.
pub struct VisionTower {
    input_proj: Linear,
    pos_x: Tensor,
    pos_y: Tensor,
    blocks: Vec<Block>,
    embed_proj: Linear,
    device: Device,
}

impl VisionTower {
    /// 루트 VarBuilder에서 `vision_tower.*`와 `embed_vision.*`를 읽는다 (F32).
    pub fn load(vb: &VarBuilder, device: &Device) -> Result<Self> {
        Self::load_with(vb, device, TowerQuant::off())
    }

    /// 인코더 층의 선형층(q, k, v, o, gate, up, down)만 `quant`대로 양자화한다.
    /// 패치 입력 투영, 위치 표, 관문 투영(embed_vision.embedding_projection), 정규화는 F32 그대로다.
    pub fn load_with(vb: &VarBuilder, device: &Device, mut quant: TowerQuant) -> Result<Self> {
        let vt = vb.pp("vision_tower");
        let patch = vt.pp("patch_embedder");
        let table = patch.get((2, POSITION_TABLE, HIDDEN), "position_embedding_table")?;
        let enc = vt.pp("encoder").pp("layers");
        let blocks = (0..LAYERS)
            .map(|i| Block::load(&enc.pp(i.to_string()), i, &mut quant))
            .collect::<Result<Vec<_>>>()?;
        Ok(Self {
            input_proj: linear(&patch.pp("input_proj"), HIDDEN, PATCH_DIM)?,
            pos_x: table.get(0)?,
            pos_y: table.get(1)?,
            blocks,
            embed_proj: linear(&vb.pp("embed_vision").pp("embedding_projection"), SOFT_TOKEN_DIM, HIDDEN)?,
            device: device.clone(),
        })
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    /// 앞 `layers`개 층만 남긴다. 조밀 탭(`h_tap`)이 그 층의 출력이 되어 그만큼 빨라지고, 뒤 층의 메모리는
    /// 해제된다. 그 층에 맞춰 증류한 조밀 헤드와만 함께 쓴다: 소프트 토큰(`embed_vision`)은 마지막 층의
    /// 출력으로 학습됐으므로 줄인 타워의 전역 임베딩은 의미가 없다.
    pub fn keep_layers(&mut self, layers: usize) -> Result<()> {
        if layers == 0 || layers > self.blocks.len() {
            return Err(candle_core::Error::Msg(format!("keep_layers({layers}) with {} layers", self.blocks.len())));
        }
        self.blocks.truncate(layers);
        Ok(())
    }

    /// 테스트용 초경량 합성 `VisionTower` (`layers` 층, zero-checkpoint 단위 시험용).
    pub fn synthetic_for_tests(layers: usize, device: &Device) -> Result<Self> {
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        let mut fill = |rows: usize, cols: usize, scale: f32| -> Result<Tensor> {
            let v: Vec<f32> = (0..rows * cols)
                .map(|_| {
                    rng ^= rng << 13;
                    rng ^= rng >> 7;
                    rng ^= rng << 17;
                    (((rng >> 11) as f32 / (1u64 << 53) as f32) - 0.5) * 2.0 * scale
                })
                .collect();
            Tensor::from_vec(v, (rows, cols), device)
        };
        let mut blocks = Vec::with_capacity(layers);
        for _ in 0..layers {
            blocks.push(Block {
                input_norm: Tensor::ones((HIDDEN,), candle_core::DType::F32, device)?,
                post_attn_norm: Tensor::ones((HIDDEN,), candle_core::DType::F32, device)?,
                pre_ff_norm: Tensor::ones((HIDDEN,), candle_core::DType::F32, device)?,
                post_ff_norm: Tensor::ones((HIDDEN,), candle_core::DType::F32, device)?,
                q_proj: Lin::Dense(Linear::new(fill(HIDDEN, HIDDEN, 0.03)?, None)),
                k_proj: Lin::Dense(Linear::new(fill(HIDDEN, HIDDEN, 0.03)?, None)),
                v_proj: Lin::Dense(Linear::new(fill(HIDDEN, HIDDEN, 0.03)?, None)),
                o_proj: Lin::Dense(Linear::new(fill(HIDDEN, HIDDEN, 0.03)?, None)),
                q_norm: Tensor::ones((HEAD_DIM,), candle_core::DType::F32, device)?,
                k_norm: Tensor::ones((HEAD_DIM,), candle_core::DType::F32, device)?,
                gate: Lin::Dense(Linear::new(fill(INTERMEDIATE, HIDDEN, 0.02)?, None)),
                up: Lin::Dense(Linear::new(fill(INTERMEDIATE, HIDDEN, 0.02)?, None)),
                down: Lin::Dense(Linear::new(fill(HIDDEN, INTERMEDIATE, 0.02)?, None)),
            });
        }
        Ok(Self {
            input_proj: Linear::new(fill(HIDDEN, PATCH_DIM, 0.03)?, None),
            pos_x: fill(POSITION_TABLE, HIDDEN, 0.05)?,
            pos_y: fill(POSITION_TABLE, HIDDEN, 0.05)?,
            blocks,
            embed_proj: Linear::new(fill(SOFT_TOKEN_DIM, HIDDEN, 0.03)?, None),
            device: device.clone(),
        })
    }

    /// 양자화된 선형층 (캐시에 쓸 때)
    pub fn quantized_tensors(&self) -> Vec<(String, &QTensor)> {
        let mut out = Vec::new();
        for (i, b) in self.blocks.iter().enumerate() {
            let lins = [&b.q_proj, &b.k_proj, &b.v_proj, &b.o_proj, &b.gate, &b.up, &b.down];
            for (name, lin) in BLOCK_LINEARS.iter().zip(lins) {
                if let Some(q) = lin.qtensor() {
                    out.push((format!("layers.{i}.{name}"), q));
                }
            }
        }
        out
    }

    /// 선형층 가중치 크기 (바이트)
    pub fn linear_bytes(&self) -> usize {
        self.blocks.iter().map(|b| [&b.q_proj, &b.k_proj, &b.v_proj, &b.o_proj, &b.gate, &b.up, &b.down].iter().map(|l| l.weight_bytes()).sum::<usize>()).sum()
    }

    /// 이미지 한 장 -> 소프트 토큰 [n, 512]. n은 `soft_token_count`와 같다.
    /// 비디오 프레임은 `VIDEO_MAX_SOFT_TOKENS`로 이 함수를 부른다.
    pub fn encode_image(&self, image: &RgbImage, max_soft_tokens: usize) -> Result<Tensor> {
        let prep = preprocess(image, max_soft_tokens)?;
        self.encode_patches(prep)
    }

    fn encode_patches(&self, prep: Preprocessed) -> Result<Tensor> {
        let dev = &self.device;
        let n = prep.positions.len();
        let xs: Vec<u32> = prep.positions.iter().map(|p| p[0]).collect();
        let ys: Vec<u32> = prep.positions.iter().map(|p| p[1]).collect();
        let x_emb = self.pos_x.index_select(&Tensor::from_vec(xs, n, dev)?, 0)?;
        let y_emb = self.pos_y.index_select(&Tensor::from_vec(ys, n, dev)?, 0)?;
        let (cos, sin) = rope_tables(&prep.positions, dev)?;

        let patches = Tensor::from_vec(prep.pixels, (n, PATCH_DIM), dev)?;
        let mut h = self
            .input_proj
            .forward(&patches)?
            .broadcast_add(&x_emb)?
            .broadcast_add(&y_emb)?;

        let fused_decoder = !dev.is_cpu()
            && crate::device::accel_op_ok(dev, crate::device::AccelOp::DecoderOps);
        for block in &self.blocks {
            let x = rms_norm(&h, Some(&block.input_norm))?;
            let a = block.attention(&x, &cos, &sin)?;
            let a = rms_norm(&a, Some(&block.post_attn_norm))?;
            let x = if fused_decoder {
                match candle_core::decoder_ops::residual_rmsnorm_inplace(
                    h.clone(),
                    Some(&a),
                    &block.pre_ff_norm,
                    RMS_EPS as f32,
                    false,
                ) {
                    Ok((res, normed)) => {
                        h = res;
                        normed
                    }
                    Err(_) => {
                        h = h.broadcast_add(&a)?;
                        rms_norm(&h, Some(&block.pre_ff_norm))?
                    }
                }
            } else {
                h = h.broadcast_add(&a)?;
                rms_norm(&h, Some(&block.pre_ff_norm))?
            };

            let g = block.gate.forward(&x)?.gelu()?;
            let u = block.up.forward(&x)?;
            let m = block.down.forward(&g.broadcast_mul(&u)?)?;
            let m = rms_norm(&m, Some(&block.post_ff_norm))?;
            h = h.broadcast_add(&m)?;
        }

        let pooled = Self::pool_3x3_tokens(&h, prep.grid)?;
        let normed = rms_norm(&pooled, None)?;
        self.embed_proj.forward(&normed)
    }

    fn pool_3x3_tokens(h: &Tensor, grid: (usize, usize)) -> Result<Tensor> {
        let (ph, pw) = grid;
        let (oh, ow) = (ph / POOLING_KERNEL, pw / POOLING_KERNEL);
        let cells = oh * ow;
        h.reshape((oh, POOLING_KERNEL, ow, POOLING_KERNEL, HIDDEN))?
            .mean(3)?
            .mean(1)?
            .reshape((cells, HIDDEN))?
            .affine((HIDDEN as f64).sqrt(), 0.0)
    }

    /// 16층 ViT `blocks[last]` 직후(3×3 풀링 직전) `h_tap [N, 768]`을 탭핑한다.
    /// `watch`가 주어지면 블록 경계마다 `EpochWatch`를 검사해 세대 불일치 시 `VisionAbort::PrivacyLocked`로 중단한다.
    pub fn forward_dense_tap(
        &self,
        prep: &Preprocessed,
        include_soft_tokens: bool,
        watch: Option<&EpochWatch<'_>>,
    ) -> anyhow::Result<DenseTapOutput> {
        let dev = &self.device;
        let n = prep.positions.len();
        let xs: Vec<u32> = prep.positions.iter().map(|p| p[0]).collect();
        let ys: Vec<u32> = prep.positions.iter().map(|p| p[1]).collect();
        let x_emb = self.pos_x.index_select(&Tensor::from_vec(xs, n, dev)?, 0)?;
        let y_emb = self.pos_y.index_select(&Tensor::from_vec(ys, n, dev)?, 0)?;
        let (cos, sin) = rope_tables(&prep.positions, dev)?;

        let patches = Tensor::from_vec(prep.pixels.clone(), (n, PATCH_DIM), dev)?;
        let mut h = self
            .input_proj
            .forward(&patches)?
            .broadcast_add(&x_emb)?
            .broadcast_add(&y_emb)?;

        let fused_decoder = !dev.is_cpu()
            && crate::device::accel_op_ok(dev, crate::device::AccelOp::DecoderOps);
        for block in &self.blocks {
            if let Some(w) = watch {
                w.check().map_err(anyhow::Error::new)?;
            }
            let x = rms_norm(&h, Some(&block.input_norm))?;
            let a = block.attention(&x, &cos, &sin)?;
            let a = rms_norm(&a, Some(&block.post_attn_norm))?;
            let x = if fused_decoder {
                match candle_core::decoder_ops::residual_rmsnorm_inplace(
                    h.clone(),
                    Some(&a),
                    &block.pre_ff_norm,
                    RMS_EPS as f32,
                    false,
                ) {
                    Ok((res, normed)) => {
                        h = res;
                        normed
                    }
                    Err(_) => {
                        h = h.broadcast_add(&a)?;
                        rms_norm(&h, Some(&block.pre_ff_norm))?
                    }
                }
            } else {
                h = h.broadcast_add(&a)?;
                rms_norm(&h, Some(&block.pre_ff_norm))?
            };

            let g = block.gate.forward(&x)?.gelu()?;
            let u = block.up.forward(&x)?;
            let m = block.down.forward(&g.broadcast_mul(&u)?)?;
            let m = rms_norm(&m, Some(&block.post_ff_norm))?;
            h = h.broadcast_add(&m)?;
        }

        let soft_tokens = if include_soft_tokens {
            let (ph, pw) = prep.grid;
            if ph >= POOLING_KERNEL && pw >= POOLING_KERNEL && ph.is_multiple_of(POOLING_KERNEL) && pw.is_multiple_of(POOLING_KERNEL) {
                let pooled = Self::pool_3x3_tokens(&h, prep.grid)?;
                let normed = rms_norm(&pooled, None)?;
                Some(self.embed_proj.forward(&normed)?)
            } else {
                None
            }
        } else {
            None
        };

        Ok(DenseTapOutput {
            h_tap: h,
            grid: prep.grid,
            positions: prep.positions.clone(),
            cells: (0..n).collect(),
            soft_tokens,
        })
    }

    /// 16×16 패치 단위 희소 KV 패스 (`DenseSparsePass`).
    pub fn forward_dense_sparse(
        &self,
        prep: &Preprocessed,
        cells: &[usize],
        watch: Option<&EpochWatch<'_>>,
    ) -> anyhow::Result<DenseSparsePass> {
        self.run_dense_sparse_internal(prep, None, cells, watch)
    }

    /// 1차 `DenseSparsePass`의 층별 KV를 문맥으로 추가 패치 셀(`new_cells`)을 1-way 확장한다.
    pub fn extend_dense_sparse(
        &self,
        prep: &Preprocessed,
        first: &DenseSparsePass,
        new_cells: &[usize],
        watch: Option<&EpochWatch<'_>>,
    ) -> anyhow::Result<DenseSparsePass> {
        self.run_dense_sparse_internal(prep, Some(first), new_cells, watch)
    }

    /// 1차 `DenseSparsePass`와 확장 `ext`의 셀·탭·층별 `(K, V)` 캐시를 단일 패스로 병합한다.
    pub fn merge_dense_sparse(
        &self,
        first: &DenseSparsePass,
        ext: &DenseSparsePass,
    ) -> anyhow::Result<DenseSparsePass> {
        if first.grid != ext.grid {
            anyhow::bail!("grid mismatch: {:?} vs {:?}", first.grid, ext.grid);
        }
        if first.kv.len() != ext.kv.len() {
            anyhow::bail!("kv layer count mismatch: {} vs {}", first.kv.len(), ext.kv.len());
        }
        let mut cells = Vec::with_capacity(first.cells.len() + ext.cells.len());
        cells.extend_from_slice(&first.cells);
        cells.extend_from_slice(&ext.cells);
        let h_tap = Tensor::cat(&[&first.h_tap, &ext.h_tap], 0)?;
        let mut kv = Vec::with_capacity(first.kv.len());
        for ((lk, lv), (rk, rv)) in first.kv.iter().zip(&ext.kv) {
            kv.push((Tensor::cat(&[lk, rk], 0)?, Tensor::cat(&[lv, rv], 0)?));
        }
        let mut guard = PassGuard::new(cells.clone());
        guard.mark_ready();
        Ok(DenseSparsePass {
            cells,
            grid: first.grid,
            h_tap,
            kv,
            guard,
        })
    }

    fn run_dense_sparse_internal(
        &self,
        prep: &Preprocessed,
        ctx: Option<&DenseSparsePass>,
        cells: &[usize],
        watch: Option<&EpochWatch<'_>>,
    ) -> anyhow::Result<DenseSparsePass> {
        let (ph, pw) = prep.grid;
        let total = ph * pw;
        if cells.is_empty() {
            anyhow::bail!("forward_dense_sparse requires at least one patch cell");
        }
        let mut selected_pixels = Vec::with_capacity(cells.len() * PATCH_DIM);
        let mut selected_positions = Vec::with_capacity(cells.len());
        for &c in cells {
            if c >= total {
                anyhow::bail!("patch cell {c} out of range for {ph}x{pw} grid");
            }
            let off = c * PATCH_DIM;
            selected_pixels.extend_from_slice(&prep.pixels[off..off + PATCH_DIM]);
            selected_positions.push(prep.positions[c]);
        }

        let dev = &self.device;
        let n = selected_positions.len();
        let xs: Vec<u32> = selected_positions.iter().map(|p| p[0]).collect();
        let ys: Vec<u32> = selected_positions.iter().map(|p| p[1]).collect();
        let x_emb = self.pos_x.index_select(&Tensor::from_vec(xs, n, dev)?, 0)?;
        let y_emb = self.pos_y.index_select(&Tensor::from_vec(ys, n, dev)?, 0)?;
        let (cos, sin) = rope_tables(&selected_positions, dev)?;

        let patches = Tensor::from_vec(selected_pixels, (n, PATCH_DIM), dev)?;
        let mut h = self
            .input_proj
            .forward(&patches)?
            .broadcast_add(&x_emb)?
            .broadcast_add(&y_emb)?;

        let mut kv_out = Vec::with_capacity(self.blocks.len());
        for (l_idx, block) in self.blocks.iter().enumerate() {
            if let Some(w) = watch {
                w.check().map_err(anyhow::Error::new)?;
            }
            let x = rms_norm(&h, Some(&block.input_norm))?;
            let ctx_l = ctx.and_then(|c| c.kv.get(l_idx));
            let (a, layer_kv) = block.attention_kv(&x, &cos, &sin, ctx_l)?;
            kv_out.push(layer_kv);
            let a = rms_norm(&a, Some(&block.post_attn_norm))?;
            h = h.broadcast_add(&a)?;
            let x = rms_norm(&h, Some(&block.pre_ff_norm))?;
            let g = block.gate.forward(&x)?.gelu()?;
            let u = block.up.forward(&x)?;
            let m = block.down.forward(&g.broadcast_mul(&u)?)?;
            let m = rms_norm(&m, Some(&block.post_ff_norm))?;
            h = h.broadcast_add(&m)?;
        }

        let mut guard = PassGuard::new(cells.to_vec());
        guard.mark_ready();
        Ok(DenseSparsePass {
            cells: cells.to_vec(),
            grid: (ph, pw),
            h_tap: h,
            kv: kv_out,
            guard,
        })
    }

    /// Vision Fast-Path (Slot V 단독 실행): 16×16 조밀 패치 격자 + Option B 전역 풀링 벡터를 산출한다.
    pub fn encode_dense_grid(
        &self,
        image: &RgbImage,
        max_patches: usize,
        head: &GemmaDensePatchHead,
        watch: Option<&EpochWatch<'_>>,
    ) -> anyhow::Result<GemmaDenseGrid> {
        let prep = preprocess_dense(image, max_patches)?;
        let tap = self.forward_dense_tap(&prep, false, watch)?;
        let DensePatchHeadOutput {
            patch_embeds,
            probe_weights,
            pooled_768,
            watchdog_triggered,
        } = head.forward_masked(&tap.h_tap, tap.grid, &[])?;
        Ok(GemmaDenseGrid {
            grid: tap.grid,
            open_cells: tap.cells,
            patch_embeds,
            probe_weights,
            pooled_768,
            watchdog_triggered,
        })
    }

    /// 희소 천공 `DenseSparsePass` 결과를 조밀 헤드(`Masked Partial DWConv3x3`)로 투영한다.
    pub fn encode_dense_grid_sparse(
        &self,
        pass: &DenseSparsePass,
        head: &GemmaDensePatchHead,
    ) -> anyhow::Result<GemmaDenseGrid> {
        let (ph, pw) = pass.grid;
        let total = ph * pw;
        let hidden = pass.h_tap.dim(1)?;
        let mut full_h = vec![0.0f32; total * hidden];
        let sparse_h = pass
            .h_tap
            .to_device(&Device::Cpu)?
            .contiguous()?
            .flatten_all()?
            .to_vec1::<f32>()?;
        for (i, &cell) in pass.cells.iter().enumerate() {
            full_h[cell * hidden..(cell + 1) * hidden]
                .copy_from_slice(&sparse_h[i * hidden..(i + 1) * hidden]);
        }
        let full_t = Tensor::from_vec(full_h, (total, hidden), pass.h_tap.device())?;
        let DensePatchHeadOutput {
            patch_embeds,
            probe_weights,
            pooled_768,
            watchdog_triggered,
        } = head.forward_masked(&full_t, pass.grid, &pass.cells)?;
        Ok(GemmaDenseGrid {
            grid: pass.grid,
            open_cells: pass.cells.clone(),
            patch_embeds,
            probe_weights,
            pooled_768,
            watchdog_triggered,
        })
    }
}

/// 16층 ViT `blocks[last]` 직후(3×3 풀링 직전) 탭 출력.
pub struct DenseTapOutput {
    pub h_tap: Tensor,
    pub grid: (usize, usize),
    pub positions: Vec<[u32; 2]>,
    pub cells: Vec<usize>,
    pub soft_tokens: Option<Tensor>,
}

/// 16×16 패치 단위 희소 패스 결과 (`cells`, `h_tap [k, 768]`, 층별 KV).
pub struct DenseSparsePass {
    pub cells: Vec<usize>,
    pub grid: (usize, usize),
    pub h_tap: Tensor,
    pub kv: Vec<(Tensor, Tensor)>,
    pub guard: PassGuard,
}

impl DenseSparsePass {
    /// 민감 화면 전환 시 즉시 KV 및 스크래치를 비운다 (`PS-07`).
    pub fn purge(&mut self) {
        self.kv.clear();
        self.cells.clear();
        self.guard.clear_now();
    }

    /// 열린 패치 이진 마스크 `[ph * pw]` (`1` = open, `0` = closed).
    pub fn open_mask(&self) -> Vec<u8> {
        let mut mask = vec![0u8; self.grid.0 * self.grid.1];
        for &c in &self.cells {
            if c < mask.len() {
                mask[c] = 1;
            }
        }
        mask
    }
}

/// 16×16 조밀 패치 격자 + Option B 전역 풀링 출력 (`Zeroize` on drop).
#[derive(Debug, Clone, PartialEq)]
pub struct GemmaDenseGrid {
    pub grid: (usize, usize),
    pub open_cells: Vec<usize>,
    pub patch_embeds: Vec<f32>,
    pub probe_weights: Vec<f32>,
    pub pooled_768: Vec<f32>,
    pub watchdog_triggered: bool,
}

impl GemmaDenseGrid {
    pub fn wipe(&mut self) {
        self.patch_embeds.zeroize();
        self.probe_weights.zeroize();
        self.pooled_768.zeroize();
        self.open_cells.clear();
        self.grid = (0, 0);
    }
}

impl Drop for GemmaDenseGrid {
    fn drop(&mut self) {
        self.wipe();
    }
}

impl VisionTower {
    /// 3x3 슈퍼셀 단위의 희소 패스 (`LocalPerforated`).
    /// `supercells`는 `(oh, ow) = (ph/3, pw/3)` 격자 위의 셀 인덱스이며, 각 슈퍼셀은
    /// 정확히 9개의 16x16 패치를 2D `(x, y)` 위치/RoPE 그대로 통과시켜 3x3 평균 풀링으로 512d 소프트 토큰을 만든다.
    /// `watch`가 주어지면 모든 인코더 블록 경계에서 `EpochWatch`를 검사해 민감 화면 전환 시 즉시 중단한다(`PS-07`).
    pub fn forward_sparse(
        &self,
        prep: &Preprocessed,
        supercells: &[usize],
        watch: Option<&EpochWatch<'_>>,
    ) -> Result<VisionSparsePass> {
        self.run_sparse_internal(prep, None, supercells, watch)
    }

    /// 1차 희소 패스(`first`)의 층별 KV를 문맥으로 삼아 추가 슈퍼셀(`new_supercells`)을 1-way 확장한다.
    pub fn extend_sparse(
        &self,
        prep: &Preprocessed,
        first: &VisionSparsePass,
        new_supercells: &[usize],
        watch: Option<&EpochWatch<'_>>,
    ) -> Result<VisionSparsePass> {
        self.run_sparse_internal(prep, Some(first), new_supercells, watch)
    }

    fn run_sparse_internal(
        &self,
        prep: &Preprocessed,
        ctx: Option<&VisionSparsePass>,
        supercells: &[usize],
        watch: Option<&EpochWatch<'_>>,
    ) -> Result<VisionSparsePass> {
        let (ph, pw) = prep.grid;
        let (oh, ow) = (ph / POOLING_KERNEL, pw / POOLING_KERNEL);
        let total_cells = oh * ow;
        if supercells.is_empty() {
            return Err(candle_core::Error::Msg("forward_sparse requires at least one supercell".into()));
        }
        let mut selected_pixels = Vec::with_capacity(supercells.len() * 9 * PATCH_DIM);
        let mut selected_positions = Vec::with_capacity(supercells.len() * 9);
        for &cell in supercells {
            if cell >= total_cells {
                return Err(candle_core::Error::Msg(format!(
                    "supercell {cell} out of range for {oh}x{ow} grid"
                )));
            }
            for p_idx in supercell_to_patch_indices(oh, ow, cell) {
                let off = p_idx * PATCH_DIM;
                selected_pixels.extend_from_slice(&prep.pixels[off..off + PATCH_DIM]);
                selected_positions.push(prep.positions[p_idx]);
            }
        }

        let dev = &self.device;
        let n = selected_positions.len();
        let xs: Vec<u32> = selected_positions.iter().map(|p| p[0]).collect();
        let ys: Vec<u32> = selected_positions.iter().map(|p| p[1]).collect();
        let x_emb = self.pos_x.index_select(&Tensor::from_vec(xs, n, dev)?, 0)?;
        let y_emb = self.pos_y.index_select(&Tensor::from_vec(ys, n, dev)?, 0)?;
        let (cos, sin) = rope_tables(&selected_positions, dev)?;

        let patches = Tensor::from_vec(selected_pixels, (n, PATCH_DIM), dev)?;
        let mut h = self
            .input_proj
            .forward(&patches)?
            .broadcast_add(&x_emb)?
            .broadcast_add(&y_emb)?;

        let mut kv_out = Vec::with_capacity(self.blocks.len());
        for (l_idx, block) in self.blocks.iter().enumerate() {
            if let Some(w) = watch {
                if let Err(VisionAbort::PrivacyLocked) = w.check() {
                    return Err(candle_core::Error::Msg("privacy epoch changed during vision sparse pass".into()));
                }
            }
            let x = rms_norm(&h, Some(&block.input_norm))?;
            let ctx_l = ctx.and_then(|c| c.kv.get(l_idx));
            let (a, layer_kv) = block.attention_kv(&x, &cos, &sin, ctx_l)?;
            kv_out.push(layer_kv);
            let a = rms_norm(&a, Some(&block.post_attn_norm))?;
            h = h.broadcast_add(&a)?;
            let x = rms_norm(&h, Some(&block.pre_ff_norm))?;
            let g = block.gate.forward(&x)?.gelu()?;
            let u = block.up.forward(&x)?;
            let m = block.down.forward(&g.broadcast_mul(&u)?)?;
            let m = rms_norm(&m, Some(&block.post_ff_norm))?;
            h = h.broadcast_add(&m)?;
        }

        // Each supercell's 9 patches are stored contiguously -> exact mean over axis 1!
        let k_cells = supercells.len();
        let pooled = h
            .reshape((k_cells, POOLING_KERNEL * POOLING_KERNEL, HIDDEN))?
            .mean(1)?
            .affine((HIDDEN as f64).sqrt(), 0.0)?;
        let normed = rms_norm(&pooled, None)?;
        let soft_tokens = self.embed_proj.forward(&normed)?;
        let mut guard = PassGuard::new(supercells.to_vec());
        guard.mark_ready();
        Ok(VisionSparsePass {
            cells: supercells.to_vec(),
            grid_cells: (oh, ow),
            soft_tokens,
            kv: kv_out,
            guard,
        })
    }
}

/// 2D 3x3 슈퍼셀 천공 패턴 (`LocalPerforated` 경로용)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisionPerforatePattern {
    Checker,
    Fovea,
}

/// `PS-04/05/07` 준수 패스 가드: 드롭 시 내부 메타데이터와 임시 버퍼를 zeroize 한다.
#[derive(Debug, Clone)]
pub struct PassGuard {
    cell_scratch: Vec<u32>,
    ready: bool,
}

impl PassGuard {
    pub fn new(cells: Vec<usize>) -> Self {
        Self {
            cell_scratch: cells.into_iter().map(|c| c as u32).collect(),
            ready: false,
        }
    }

    pub fn mark_ready(&mut self) {
        self.ready = true;
    }

    pub fn is_ready(&self) -> bool {
        self.ready
    }

    pub fn clear_now(&mut self) {
        self.cell_scratch.zeroize();
        self.cell_scratch.clear();
        self.ready = false;
    }
}

impl Drop for PassGuard {
    fn drop(&mut self) {
        self.clear_now();
    }
}

/// 3x3 슈퍼셀 희소 패스 결과 (`cells`, `[k, 512]` 소프트 토큰, 층별 KV)
pub struct VisionSparsePass {
    pub cells: Vec<usize>,
    pub grid_cells: (usize, usize),
    pub soft_tokens: Tensor,
    pub kv: Vec<(Tensor, Tensor)>,
    pub guard: PassGuard,
}

impl VisionSparsePass {
    /// 민감 화면 전환 시 즉시 KV 및 스크래치를 비운다 (`PS-07`).
    pub fn purge(&mut self) {
        self.kv.clear();
        self.cells.clear();
        self.guard.clear_now();
    }
}

/// `(oh, ow) = (ph/3, pw/3)` 슈퍼셀 인덱스를 원본 패치 격자 `(oh*3, ow*3)`의 9개 패치 인덱스로 변환한다.
pub fn supercell_to_patch_indices(oh: usize, ow: usize, cell_idx: usize) -> [usize; 9] {
    let cy = cell_idx / ow;
    let cx = cell_idx % ow;
    debug_assert!(cy < oh);
    let pw = ow * POOLING_KERNEL;
    let mut out = [0usize; 9];
    let mut k = 0;
    for dy in 0..POOLING_KERNEL {
        for dx in 0..POOLING_KERNEL {
            out[k] = (cy * POOLING_KERNEL + dy) * pw + (cx * POOLING_KERNEL + dx);
            k += 1;
        }
    }
    out
}

/// 초기 1차 희소 슈퍼셀 목록을 생성한다 (`excluded_toast_cells`는 `PS-04/05` 토스트/크롬 영역 제외).
pub fn initial_supercells(
    oh: usize,
    ow: usize,
    pattern: VisionPerforatePattern,
    excluded_toast_cells: &[usize],
) -> Vec<usize> {
    let excluded: HashSet<usize> = excluded_toast_cells.iter().copied().collect();
    let mut out = Vec::new();
    match pattern {
        VisionPerforatePattern::Checker => {
            for r in 0..oh {
                for c in 0..ow {
                    let idx = r * ow + c;
                    if (r + c) % 2 == 0 && !excluded.contains(&idx) {
                        out.push(idx);
                    }
                }
            }
        }
        VisionPerforatePattern::Fovea => {
            let cy = (oh as f32 - 1.0) * 0.5;
            let cx = (ow as f32 - 1.0) * 0.5;
            let r_fovea = (oh.min(ow) as f32 * 0.28).max(1.0);
            for r in 0..oh {
                for c in 0..ow {
                    let idx = r * ow + c;
                    if excluded.contains(&idx) {
                        continue;
                    }
                    let dy = r as f32 - cy;
                    let dx = c as f32 - cx;
                    if (dx * dx + dy * dy).sqrt() <= r_fovea || (r + c) % 2 == 0 {
                        out.push(idx);
                    }
                }
            }
        }
    }
    out
}

/// 2차 확장 예산 가드 결정 (`<= 65%` 상한 준수)
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VisionBudgetDecision {
    Expand(Vec<usize>),
    StopConservative,
    FallbackFull,
}

/// 3x3 슈퍼셀 2차 확장 예산 가드 (단일 활성 섹터 시드 + 강제 Privacy 시드 + `<= 65%` 상한).
#[derive(Debug, Clone)]
pub struct VisionExpansionBudget {
    pub max_total_ratio: f32,
    pub excluded_toast_cells: HashSet<usize>,
}

impl Default for VisionExpansionBudget {
    fn default() -> Self {
        Self {
            max_total_ratio: 0.65,
            excluded_toast_cells: HashSet::new(),
        }
    }
}

impl VisionExpansionBudget {
    pub fn plan_expansion(
        &self,
        oh: usize,
        ow: usize,
        initial_cells: &[usize],
        scored_candidates: &[(usize, f32)],
        forced_privacy_seeds: &[usize],
        min_score: f32,
    ) -> VisionBudgetDecision {
        let total = oh * ow;
        if total == 0 {
            return VisionBudgetDecision::StopConservative;
        }
        let max_total = ((total as f32) * self.max_total_ratio).floor() as usize;
        let seen: HashSet<usize> = initial_cells.iter().copied().collect();
        let mut to_open = Vec::new();
        let mut added = HashSet::new();

        // Forced Privacy sector seeds always open first (unless toast-excluded)
        for &c in forced_privacy_seeds {
            if c < total && !seen.contains(&c) && !self.excluded_toast_cells.contains(&c) && added.insert(c) {
                to_open.push(c);
            }
        }

        let mut ranked: Vec<(usize, f32)> = scored_candidates
            .iter()
            .copied()
            .filter(|&(c, s)| {
                c < total
                    && s >= min_score
                    && !seen.contains(&c)
                    && !self.excluded_toast_cells.contains(&c)
            })
            .collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        for (c, _) in ranked {
            if added.insert(c) {
                to_open.push(c);
            }
        }

        if to_open.is_empty() {
            return VisionBudgetDecision::StopConservative;
        }
        if seen.len() + to_open.len() > max_total {
            return VisionBudgetDecision::FallbackFull;
        }
        VisionBudgetDecision::Expand(to_open)
    }
}

/// Option A (무학습 선형 브리지): 비전 512d 소프트 토큰을 텍스트 `embedding_projection` (`512 -> 768`)으로
/// 직접 투영·L2 정규화해 텍스트 섹터·Privacy 프로토타입과 즉석 코사인 스코어링한다.
pub struct GemmaTowerProbe {
    /// `[768, 512]` 선형 투영 행렬 (F32, `language_model.embedding_projection.weight`)
    proj_weight: Tensor,
}

impl GemmaTowerProbe {
    pub fn new(proj_weight: Tensor) -> Result<Self> {
        let dims = proj_weight.dims();
        if dims.len() != 2 || dims[1] != SOFT_TOKEN_DIM {
            return Err(candle_core::Error::Msg(format!(
                "GemmaTowerProbe expects [out_dim, {SOFT_TOKEN_DIM}] weight, got {dims:?}"
            )));
        }
        Ok(Self { proj_weight })
    }

    /// `[k, 512]` 소프트 토큰 -> `[k, out_dim]` L2 정규화 768d 프로브 벡터 목록
    pub fn project_soft_tokens(&self, soft_tokens: &Tensor) -> Result<Vec<Vec<f32>>> {
        let (k, d) = soft_tokens.dims2()?;
        if d != SOFT_TOKEN_DIM {
            return Err(candle_core::Error::Msg(format!(
                "expected soft tokens dim {SOFT_TOKEN_DIM}, got {d}"
            )));
        }
        let proj = soft_tokens.matmul(&self.proj_weight.t()?)?;
        let out_dim = proj.dim(1)?;
        let flat = proj.contiguous()?.flatten_all()?.to_vec1::<f32>()?;
        let mut rows = Vec::with_capacity(k);
        for chunk in flat.chunks_exact(out_dim) {
            let mut v = chunk.to_vec();
            let norm = v.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>().sqrt();
            if norm > 1e-12 {
                let inv = (1.0 / norm) as f32;
                for x in &mut v {
                    *x *= inv;
                }
            }
            rows.push(v);
        }
        Ok(rows)
    }

    /// 1차 희소 슈퍼셀들의 512d 토큰을 프로브해 활성 섹터 프로토타입과의 최대 코사인을 계산하고,
    /// 상위 셀들의 4-이웃 미개방 슈퍼셀을 후보 점수로 반환한다.
    pub fn propose_neighbor_candidates(
        &self,
        pass: &VisionSparsePass,
        active_sector_proto: &[f32],
        privacy_proto: Option<&[f32]>,
    ) -> Result<Vec<(usize, f32)>> {
        let vecs = self.project_soft_tokens(&pass.soft_tokens)?;
        let (oh, ow) = pass.grid_cells;
        let seen: HashSet<usize> = pass.cells.iter().copied().collect();
        let mut best_for_neighbor: std::collections::HashMap<usize, f32> = std::collections::HashMap::new();

        for (&cell, v) in pass.cells.iter().zip(vecs.iter()) {
            let mut score = premium_discount_cpu_kernels::dot_f32_simd(v, active_sector_proto);
            if let Some(pp) = privacy_proto {
                score = score.max(premium_discount_cpu_kernels::dot_f32_simd(v, pp));
            }
            let r = cell / ow;
            let c = cell % ow;
            for (dr, dc) in [(-1isize, 0), (1, 0), (0, -1), (0, 1)] {
                let nr = r as isize + dr;
                let nc = c as isize + dc;
                if nr >= 0 && nr < oh as isize && nc >= 0 && nc < ow as isize {
                    let nb = (nr as usize) * ow + (nc as usize);
                    if !seen.contains(&nb) {
                        let e = best_for_neighbor.entry(nb).or_insert(f32::NEG_INFINITY);
                        if score > *e {
                            *e = score;
                        }
                    }
                }
            }
        }

        let mut out: Vec<(usize, f32)> = best_for_neighbor.into_iter().collect();
        out.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formula(width: usize, height: usize) -> RgbImage {
        let mut pixels = Vec::with_capacity(width * height * 3);
        for y in 0..height {
            for x in 0..width {
                for c in 0..3 {
                    pixels.push(((x * 7 + y * 3 + c * 50) % 256) as u8);
                }
            }
        }
        RgbImage::new(width, height, pixels).unwrap()
    }

    #[test]
    fn square_384_fits_budget_without_resize() {
        assert_eq!(target_size(384, 384, 70).unwrap(), (384, 384));
        assert_eq!(soft_token_count(384, 384, 70).unwrap(), 64);
    }

    #[test]
    fn small_image_is_upscaled_to_fill_budget() {
        assert_eq!(target_size(200, 300, 70).unwrap(), (288, 480));
        assert_eq!(soft_token_count(200, 300, 70).unwrap(), 60);
    }

    #[test]
    fn large_image_is_downscaled_to_budget() {
        assert_eq!(target_size(700, 1000, 70).unwrap(), (336, 480));
        assert_eq!(soft_token_count(700, 1000, 70).unwrap(), 70);
    }

    #[test]
    fn video_frame_budget_is_140_tokens() {
        assert_eq!(target_size(200, 300, VIDEO_MAX_SOFT_TOKENS).unwrap(), (432, 672));
        assert_eq!(soft_token_count(200, 300, VIDEO_MAX_SOFT_TOKENS).unwrap(), 126);
    }

    #[test]
    fn target_sizes_are_multiples_and_within_budget() {
        for (h, w) in [(1, 1000), (1000, 1), (37, 91), (512, 512), (4000, 3000), (48, 4000)] {
            for max in [70, 140, 280] {
                let Ok((th, tw)) = target_size(h, w, max) else { continue };
                assert_eq!(th % SIDE_MULTIPLE, 0, "{h}x{w} -> {th}x{tw}");
                assert_eq!(tw % SIDE_MULTIPLE, 0, "{h}x{w} -> {th}x{tw}");
                assert!(th * tw <= max * 9 * 256, "{h}x{w} -> {th}x{tw} over budget {max}");
            }
        }
    }

    #[test]
    fn rgb_image_rejects_wrong_byte_count() {
        assert!(RgbImage::new(2, 2, vec![0; 11]).is_err());
        assert!(RgbImage::new(2, 2, vec![0; 12]).is_ok());
        assert!(RgbImage::new(0, 2, Vec::new()).is_err());
    }

    #[test]
    fn same_size_resize_is_identity() {
        let img = formula(5, 4);
        assert_eq!(resize_bicubic(&img, 4, 5), img);
    }

    #[test]
    fn resize_matches_torch_antialias_bicubic_golden() {
        // torch._C._nn._upsample_bicubic2d_aa(uint8, align_corners=False)로 만든 값 (HWC)
        let up = resize_bicubic(&formula(5, 3), 4, 7);
        let up_golden: Vec<u8> = vec![
            0, 50, 100, 3, 53, 103, 9, 59, 109, 14, 64, 114, 19, 69, 119, 25, 75, 125, 28, 78, 128, 2, 52, 102, 5, 55, 105,
            11, 61, 111, 16, 66, 116, 21, 71, 121, 27, 77, 127, 30, 80, 130, 4, 54, 104, 7, 57, 107, 13, 63, 113, 18, 68,
            118, 23, 73, 123, 29, 79, 129, 32, 82, 132, 6, 56, 106, 9, 59, 109, 15, 65, 115, 20, 70, 120, 25, 75, 125, 31,
            81, 131, 34, 84, 134,
        ];
        assert_eq!(up.pixels, up_golden);

        let down = resize_bicubic(&formula(9, 8), 3, 4);
        let down_golden: Vec<u8> = vec![
            8, 58, 108, 23, 73, 123, 39, 89, 139, 54, 104, 154, 15, 65, 115, 30, 80, 130, 46, 96, 146, 61, 111, 161, 23, 73,
            123, 38, 88, 138, 54, 104, 154, 69, 119, 169,
        ];
        assert_eq!(down.pixels, down_golden);
    }

    #[test]
    fn resize_large_parallel_matches_serial() {
        // 384x512 -> 240x320 exercises both horizontal (ih*width=122_880 >= 65_536) and vertical
        // (height*width=76_800 >= 65_536) rayon parallel paths and verifies bit-exact parity.
        let img = formula(512, 384);
        let (height, width) = (240usize, 320usize);
        let par = resize_bicubic(&img, height, width);

        let (ih, iw) = (img.height, img.width);
        let htaps = antialias_taps(iw, width);
        let vtaps = antialias_taps(ih, height);
        let mut mid = vec![0u8; ih * width * 3];
        for y in 0..ih {
            for (x, t) in htaps.iter().enumerate() {
                for c in 0..3 {
                    let mut acc = ROUND;
                    for (k, &w) in t.weights.iter().enumerate() {
                        acc += w * img.pixels[(y * iw + t.start + k) * 3 + c] as i64;
                    }
                    mid[(y * width + x) * 3 + c] = clip8(acc);
                }
            }
        }
        let mut serial = vec![0u8; height * width * 3];
        for (y, t) in vtaps.iter().enumerate() {
            for x in 0..width {
                for c in 0..3 {
                    let mut acc = ROUND;
                    for (k, &w) in t.weights.iter().enumerate() {
                        acc += w * mid[((t.start + k) * width + x) * 3 + c] as i64;
                    }
                    serial[(y * width + x) * 3 + c] = clip8(acc);
                }
            }
        }
        assert_eq!(par.pixels, serial);
    }

    #[test]
    fn preprocess_orders_patches_row_major_with_xy_positions() {
        // 384x384은 크기 조정이 없고, 패치는 24x24. 두 번째 패치는 (x=1, y=0), 25번째 패치(행 바뀜)는 (x=0, y=1)
        let prep = preprocess(&formula(384, 384), 70).unwrap();
        assert_eq!(prep.grid, (24, 24));
        assert_eq!(prep.positions.len(), 576);
        assert_eq!(prep.positions[0], [0, 0]);
        assert_eq!(prep.positions[1], [1, 0]);
        assert_eq!(prep.positions[24], [0, 1]);
        // 첫 패치의 첫 픽셀 (0,0): RGB = (0, 50, 100) -> 2 * (v - 0.5)
        let expect = |p: u8| 2.0 * (p as f32 * RESCALE - 0.5);
        assert!((prep.pixels[0] - expect(0)).abs() < 1e-6);
        assert!((prep.pixels[1] - expect(50)).abs() < 1e-6);
        assert!((prep.pixels[2] - expect(100)).abs() < 1e-6);
        // 패치 안 순서는 (행, 열, 채널): 두 번째 픽셀(열 1)은 3번째 원소부터
        assert!((prep.pixels[3] - expect(7)).abs() < 1e-6);
    }

    #[test]
    fn preprocess_matches_patch_count_formula() {
        let prep = preprocess(&formula(300, 200), 70).unwrap();
        assert_eq!(prep.grid, (18, 30));
        assert_eq!(prep.pixels.len(), 18 * 30 * PATCH_DIM);
    }

    #[test]
    fn video_frames_at_one_fps_for_short_clips() {
        // 10초, 30fps -> 10프레임, 30프레임 간격
        assert_eq!(video_frame_indices(300, 30.0), vec![0, 30, 60, 90, 120, 150, 180, 210, 240, 270]);
        // 4초, 25fps -> 4프레임
        assert_eq!(video_frame_indices(100, 25.0), vec![0, 25, 50, 75]);
    }

    #[test]
    fn video_frames_are_capped_and_spread_uniformly() {
        // 400초 -> 32프레임으로 제한, 간격 312.5
        let idx = video_frame_indices(10_000, 25.0);
        assert_eq!(idx.len(), VIDEO_MAX_FRAMES);
        assert_eq!(idx[0], 0);
        assert_eq!(idx[1], 312);
        assert_eq!(idx[2], 625);
        assert!(idx.iter().all(|&i| i < 10_000));
    }

    #[test]
    fn video_frames_edge_cases() {
        assert!(video_frame_indices(0, 30.0).is_empty());
        assert!(video_frame_indices(10, 0.0).is_empty());
        // 0.1초짜리 클립도 한 프레임은 가져온다
        assert_eq!(video_frame_indices(3, 30.0), vec![0]);
    }

    #[test]
    fn supercell_perforation_budget_toast_exclusion_and_option_a_probe() {
        // 6x8 supercells => 18x24 patches = 432 patches covered disjointly
        let (oh, ow) = (6usize, 8usize);
        let mut seen = HashSet::new();
        for cell in 0..(oh * ow) {
            for p in supercell_to_patch_indices(oh, ow, cell) {
                assert!(seen.insert(p), "duplicate patch index {p}");
            }
        }
        assert_eq!(seen.len(), oh * ow * 9);

        // PS-04/05: toast cell 47 (bottom-right) is excluded from initial & expansion
        let init = initial_supercells(oh, ow, VisionPerforatePattern::Checker, &[47]);
        assert!(!init.contains(&47));
        assert!(init.len() <= (oh * ow) / 2);

        let mut budget = VisionExpansionBudget::default();
        budget.excluded_toast_cells.insert(47);
        // Moderate expansion stays within 65% cap (31 / 48 cells)
        let dec = budget.plan_expansion(oh, ow, &init, &[(1, 0.8), (3, 0.7), (47, 0.99)], &[5], 0.5);
        match dec {
            VisionBudgetDecision::Expand(cells) => {
                assert_eq!(cells[0], 5, "forced privacy seed must open first");
                assert!(!cells.contains(&47), "toast cell must remain excluded");
                assert!(init.len() + cells.len() <= 31);
            }
            other => panic!("expected Expand, got {other:?}"),
        }

        // Over-budget candidates trigger FallbackFull
        let many: Vec<(usize, f32)> = (0..(oh * ow)).map(|c| (c, 0.9)).collect();
        assert_eq!(
            budget.plan_expansion(oh, ow, &init, &many, &[], 0.5),
            VisionBudgetDecision::FallbackFull
        );

        // Option A linear bridge (512 -> 768) projects soft tokens into unit 768d space
        let mut w = vec![0.0f32; 768 * SOFT_TOKEN_DIM];
        for i in 0..SOFT_TOKEN_DIM {
            w[i * SOFT_TOKEN_DIM + i] = 1.0;
        }
        let probe = GemmaTowerProbe::new(Tensor::from_vec(w, (768, SOFT_TOKEN_DIM), &Device::Cpu).unwrap()).unwrap();
        let mut tok = vec![0.0f32; 2 * SOFT_TOKEN_DIM];
        tok[0] = 3.0;
        tok[SOFT_TOKEN_DIM + 1] = 4.0;
        let soft = Tensor::from_vec(tok, (2, SOFT_TOKEN_DIM), &Device::Cpu).unwrap();
        let vecs = probe.project_soft_tokens(&soft).unwrap();
        assert_eq!(vecs.len(), 2);
        assert_eq!(vecs[0].len(), 768);
        assert!((vecs[0][0] - 1.0).abs() < 1e-5);
        assert!((vecs[1][1] - 1.0).abs() < 1e-5);
    }

    /// The first layers alone give what they give inside the whole tower, whole picture or
    /// perforated.
    #[test]
    fn keeping_fewer_layers_gives_the_output_of_the_last_one_kept() {
        let prep = preprocess_dense(&formula(64, 48), 12).unwrap();
        let values = |t: &Tensor| t.flatten_all().unwrap().to_vec1::<f32>().unwrap();
        let mut two = VisionTower::synthetic_for_tests(2, &Device::Cpu).unwrap();
        assert!(two.keep_layers(0).is_err() && two.keep_layers(3).is_err());
        let whole = values(&two.forward_dense_tap(&prep, false, None).unwrap().h_tap);
        two.keep_layers(1).unwrap();
        let kept = values(&two.forward_dense_tap(&prep, false, None).unwrap().h_tap);
        assert_eq!(kept.len(), whole.len());
        assert_ne!(kept, whole);
        let sparse = two.forward_dense_sparse(&prep, &(0..prep.positions.len()).collect::<Vec<_>>(), None).unwrap();
        for (a, b) in kept.iter().zip(values(&sparse.h_tap)) {
            assert!((a - b).abs() < 1e-3, "{a} {b}");
        }
    }

    #[test]
    fn dense_tap_sparse_epoch_watch_and_dense_grid_zeroize() {
        use std::sync::atomic::{AtomicU64, Ordering};
        let img = formula(64, 48);
        let prep = preprocess_dense(&img, 12).unwrap();
        assert_eq!(prep.grid.0 % 1, 0);
        assert_eq!(prep.positions.len(), prep.grid.0 * prep.grid.1);

        let tower = VisionTower::synthetic_for_tests(2, &Device::Cpu).unwrap();
        let epoch = AtomicU64::new(7);
        let watch_ok = EpochWatch::capture(&epoch);
        let tap = tower.forward_dense_tap(&prep, false, Some(&watch_ok)).unwrap();
        assert_eq!(tap.h_tap.dims(), &[prep.positions.len(), HIDDEN]);

        // Epoch mismatch aborts immediately with VisionAbort::PrivacyLocked
        epoch.store(8, Ordering::Release);
        let err = tower.forward_dense_tap(&prep, false, Some(&watch_ok)).err().unwrap();
        assert_eq!(VisionAbort::of(&err), Some(VisionAbort::PrivacyLocked));

        // Sparse dense pass + extension + GemmaDensePatchHead + zeroize
        let watch2 = EpochWatch::capture(&epoch);
        let first = tower.forward_dense_sparse(&prep, &[0, 2, 4], Some(&watch2)).unwrap();
        assert_eq!(first.h_tap.dim(0).unwrap(), 3);
        let ext = tower.extend_dense_sparse(&prep, &first, &[1], Some(&watch2)).unwrap();
        assert_eq!(ext.h_tap.dim(0).unwrap(), 1);

        let head = GemmaDensePatchHead::synthetic_for_tests(
            premium_discount_distill::heads::DensePatchHeadConfig::default(),
            42,
            &Device::Cpu,
        )
        .unwrap();
        let mut grid = tower.encode_dense_grid(&img, 12, &head, Some(&watch2)).unwrap();
        assert_eq!(grid.pooled_768.len(), 768);
        assert_eq!(grid.patch_embeds.len(), grid.open_cells.len() * 768);
        assert!(!grid.watchdog_triggered);
        grid.wipe();
        assert!(grid.pooled_768.iter().all(|&v| v == 0.0));
        assert!(grid.patch_embeds.iter().all(|&v| v == 0.0));
    }

    #[test]
    fn sim_dense_alignment_and_merge_dense_sparse_preserve_continuity() {
        let sim_img = formula(SIM_DENSE_W, SIM_DENSE_H);
        let prep = preprocess_dense_sim(&sim_img).unwrap();
        assert_eq!(prep.grid, (12, 18));
        assert_eq!(prep.positions.len(), SIM_DENSE_PATCHES);
        assert_eq!(SIM_DENSE_PATCHES, 216);

        let tower = VisionTower::synthetic_for_tests(2, &Device::Cpu).unwrap();
        let small = formula(64, 48);
        let small_prep = preprocess_dense(&small, 12).unwrap();
        let first = tower.forward_dense_sparse(&small_prep, &[0, 2, 4], None).unwrap();
        let ext = tower.extend_dense_sparse(&small_prep, &first, &[1, 3], None).unwrap();
        let merged = tower.merge_dense_sparse(&first, &ext).unwrap();
        assert_eq!(merged.cells, vec![0, 2, 4, 1, 3]);
        assert_eq!(merged.h_tap.dims(), &[5, HIDDEN]);
        assert_eq!(merged.kv.len(), first.kv.len());
        for (k, v) in &merged.kv {
            assert_eq!(k.dim(0).unwrap(), 5);
            assert_eq!(v.dim(0).unwrap(), 5);
        }
        let head = GemmaDensePatchHead::synthetic_for_tests(
            premium_discount_distill::heads::DensePatchHeadConfig::default(),
            43,
            &Device::Cpu,
        )
        .unwrap();
        let grid = tower.encode_dense_grid_sparse(&merged, &head).unwrap();
        assert_eq!(grid.open_cells, vec![0, 2, 4, 1, 3]);
        assert_eq!(grid.patch_embeds.len(), 5 * 768);
    }
}

pub type Gemma4VisionTower = VisionTower;
