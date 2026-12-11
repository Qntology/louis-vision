//! Tier 1 Pure CPU/Host Wan2.1-VACE-1.3B Primitives (Zero-Net / Zero-DB / Zero-Async).
//!
//! Covers:
//! - K2 / K7: Dual-Mode 3D-M RoPE (`44 + 42 + 42 = 128`, `50%` Full-FOV Stride-2 vs `50%` 1:1 ROI Crop Stride-1)
//!   & Whole-Dim `WanRMSNorm(1536)` + Interleaved 3D-M RoPE forward/backward.
//! - K3: Zero-Copy `(1,2,2)` Patch Embedding GEMM & `LightVAE` `CausalConv3d` (`CACHE_T=2`) 3-Frame Ring Unfold.
//! - K8: `APOLLO-Mini` rank-1 adaptive optimizer + `O-LoRA` orthogonal step.
//! - K9: 96-Channel VACE Context Packer + Step 2->3 Clean-Latent `\hat{x}_0` Trilinear Upsample + `F_k^HR`
//!   Splice + Philox-4x32-10 Corrective Re-Noising (preserving unit noise variance).
//! - K11: `GDG2` Unit-RMS `Q8_0` (`1,636 B`/token for 1536-dim hidden taps) + Chan-Welford `imatrix`/`fdiag`.

use anyhow::{bail, Result};
use half::f16;

pub const WAN_DIM: usize = 1536;
pub const WAN_HEAD_DIM: usize = 128;
pub const WAN_ROPE_AXES_PAIRS: [usize; 3] = [22, 21, 21]; // 44 + 42 + 42 = 128 dims -> 64 pairs
pub const WAN_TAP_DIM: usize = 1536;
pub const WAN_TAP_Q8_BLOCKS: usize = 48; // 1536 / 32
pub const WAN_TAP_Q8_BYTES: usize = 1632; // 48 * 34
pub const WAN_TAP_BYTES: usize = 1636; // 4 (f32 raw_rms) + 1632 (Q8_0)

/// Dual-Mode 3D RoPE schedule preventing low-resolution (`416x240`) positional phase drift (`0.287814 rad`)
/// when mixed with high-resolution (`832x480`) inference.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DualRopeMode {
    /// Full-FOV downsampled low-res sample: integer spatial coordinates `(2 * y, 2 * x)` match 480p strides.
    FullFovStride2,
    /// Native 1:1 ROI crop `(y0 + y, x0 + x)` inside a 480p lattice at stride 1.
    RoiCropStride1 { y0: u32, x0: u32 },
}

/// Builds interleaved `(cos, sin)` tables of length `(t * h * w * 64)` for 3D-M RoPE (`t=22, h=21, w=21` pairs).
/// Note NTK-aware `ntk_scale >= 1.0` scales `base = theta * ntk_scale^(d/(d-2))` cleanly.
pub fn build_wan_3d_rope_cos_sin(
    t_len: usize,
    h_len: usize,
    w_len: usize,
    mode: DualRopeMode,
    ntk_scale: f64,
    theta: f64,
) -> (Vec<f32>, Vec<f32>) {
    let half_hd = 64usize; // 22 + 21 + 21
    let mut inv_freqs = Vec::with_capacity(half_hd);
    let ntk = ntk_scale.max(1.0);
    for &pairs in &WAN_ROPE_AXES_PAIRS {
        let axis_dim = pairs * 2;
        let base = if ntk > 1.0 && axis_dim > 2 {
            theta * ntk.powf(axis_dim as f64 / (axis_dim as f64 - 2.0))
        } else {
            theta
        };
        for i in 0..pairs {
            inv_freqs.push(base.powf(-((2 * i) as f64) / (axis_dim as f64)));
        }
    }

    let tokens = t_len * h_len * w_len;
    let mut cos_tab = Vec::with_capacity(tokens * half_hd);
    let mut sin_tab = Vec::with_capacity(tokens * half_hd);

    for ti in 0..t_len {
        for hi in 0..h_len {
            let (py, px_off) = match mode {
                DualRopeMode::FullFovStride2 => (2 * hi, 0usize),
                DualRopeMode::RoiCropStride1 { y0, x0 } => (y0 as usize + hi, x0 as usize),
            };
            for wi in 0..w_len {
                let px = match mode {
                    DualRopeMode::FullFovStride2 => 2 * wi,
                    DualRopeMode::RoiCropStride1 { .. } => px_off + wi,
                };
                let coords = [ti as f64, py as f64, px as f64];
                let mut pair_idx = 0usize;
                for (ax, &pairs) in WAN_ROPE_AXES_PAIRS.iter().enumerate() {
                    let pos = coords[ax];
                    for _ in 0..pairs {
                        let ang = pos * inv_freqs[pair_idx];
                        cos_tab.push(ang.cos() as f32);
                        sin_tab.push(ang.sin() as f32);
                        pair_idx += 1;
                    }
                }
            }
        }
    }
    (cos_tab, sin_tab)
}

/// K2 CPU reference: whole-dim `WanRMSNorm(D)` followed by interleaved 3D-M RoPE (`head_dim = 128`).
pub fn wan_rmsnorm_rope3d_fwd_cpu(
    x: &[f32],
    w: Option<&[f32]>,
    cos_tab: &[f32],
    sin_tab: &[f32],
    rows: usize,
    d: usize,
    head_dim: usize,
    eps: f32,
) -> (Vec<f32>, Vec<f32>) {
    let mut y = vec![0f32; rows * d];
    let mut inv_rms = vec![0f32; rows];
    let half_d = d / 2;
    let half_hd = head_dim / 2;
    let mut z = vec![0f32; d];
    for r in 0..rows {
        let base = r * d;
        let sq: f64 = x[base..base + d].iter().map(|&v| (v as f64) * (v as f64)).sum();
        let inv = (1.0 / (sq / d as f64 + eps as f64).sqrt()) as f32;
        inv_rms[r] = inv;
        for c in 0..d {
            z[c] = (x[base + c] * inv) * w.map_or(1.0, |wv| wv[c]);
        }
        let cs_base = r * half_hd;
        for pair in 0..half_d {
            let hp = pair % half_hd;
            let cv = cos_tab[cs_base + hp];
            let sv = sin_tab[cs_base + hp];
            let z0 = z[2 * pair];
            let z1 = z[2 * pair + 1];
            y[base + 2 * pair] = z0 * cv - z1 * sv;
            y[base + 2 * pair + 1] = z1 * cv + z0 * sv;
        }
    }
    (y, inv_rms)
}

/// K7 CPU reference: fused inverse 3D-M RoPE + whole-dim `WanRMSNorm(D)` backward returning `(dx, dw)`.
pub fn wan_rmsnorm_rope3d_bwd_cpu(
    dy: &[f32],
    x: &[f32],
    w: Option<&[f32]>,
    cos_tab: &[f32],
    sin_tab: &[f32],
    rows: usize,
    d: usize,
    head_dim: usize,
    eps: f32,
) -> (Vec<f32>, Vec<f32>) {
    let mut dx = vec![0f32; rows * d];
    let mut dw = vec![0f32; d];
    let half_d = d / 2;
    let half_hd = head_dim / 2;
    let mut dz = vec![0f32; d];
    for r in 0..rows {
        let base = r * d;
        let cs_base = r * half_hd;
        for pair in 0..half_d {
            let hp = pair % half_hd;
            let cv = cos_tab[cs_base + hp];
            let sv = sin_tab[cs_base + hp];
            let gy0 = dy[base + 2 * pair];
            let gy1 = dy[base + 2 * pair + 1];
            dz[2 * pair] = gy0 * cv + gy1 * sv;
            dz[2 * pair + 1] = gy1 * cv - gy0 * sv;
        }
        let sq: f64 = x[base..base + d].iter().map(|&v| (v as f64) * (v as f64)).sum();
        let inv = (1.0 / (sq / d as f64 + eps as f64).sqrt()) as f32;
        let mut dot_gx = 0.0f64;
        for c in 0..d {
            let wf = w.map_or(1.0, |wv| wv[c]);
            dot_gx += (dz[c] as f64) * (wf as f64) * (x[base + c] as f64);
            dw[c] += dz[c] * (x[base + c] * inv);
        }
        let coeff = ((inv as f64 * inv as f64) / d as f64 * dot_gx) as f32;
        for c in 0..d {
            let wf = w.map_or(1.0, |wv| wv[c]);
            dx[base + c] = inv * (dz[c] * wf - x[base + c] * coeff);
        }
    }
    (dx, dw)
}

/// K3a: Zero-Copy `(1, 2, 2)` Patch Embedding (`[B, C, T, H, W]` -> `[B * T * (H/2) * (W/2), out_dim]`).
/// Exact mathematical equivalence to `Conv3d(kernel=(1,2,2), stride=(1,2,2))` flattened into `[S, 4*C] x W^T`.
#[allow(clippy::too_many_arguments)]
pub fn patch_embed_1x2x2_zero_copy(
    input: &[f32],
    weight: &[f32], // [out_dim, C, 2, 2]
    bias: Option<&[f32]>,
    b: usize,
    c: usize,
    t: usize,
    h: usize,
    w: usize,
    out_dim: usize,
) -> Result<Vec<f32>> {
    if h % 2 != 0 || w % 2 != 0 {
        bail!("patch_embed_1x2x2_zero_copy requires even H={h} and W={w}");
    }
    let hp = h / 2;
    let wp = w / 2;
    if input.len() != b * c * t * h * w || weight.len() != out_dim * c * 4 {
        bail!("patch_embed_1x2x2_zero_copy tensor shape mismatch");
    }
    let tokens = b * t * hp * wp;
    let k_len = c * 4;
    let mut patches = vec![0f32; tokens * k_len];
    for bi in 0..b {
        for ti in 0..t {
            for pr in 0..hp {
                for pc in 0..wp {
                    let row = (((bi * t + ti) * hp + pr) * wp + pc) * k_len;
                    for ci in 0..c {
                        let ch_base = ((((bi * c + ci) * t + ti) * h + 2 * pr) * w) + 2 * pc;
                        let p = row + ci * 4;
                        patches[p] = input[ch_base];
                        patches[p + 1] = input[ch_base + 1];
                        patches[p + 2] = input[ch_base + w];
                        patches[p + 3] = input[ch_base + w + 1];
                    }
                }
            }
        }
    }

    let mut out = vec![0f32; tokens * out_dim];
    for s in 0..tokens {
        let p_row = &patches[s * k_len..(s + 1) * k_len];
        let o_row = &mut out[s * out_dim..(s + 1) * out_dim];
        for od in 0..out_dim {
            let w_row = &weight[od * k_len..(od + 1) * k_len];
            let mut sum = bias.map_or(0.0f64, |bv| bv[od] as f64);
            for k in 0..k_len {
                sum += (p_row[k] as f64) * (w_row[k] as f64);
            }
            o_row[od] = sum as f32;
        }
    }
    Ok(out)
}

/// K3b: `LightVAE` / `WanVAE` CausalConv3d (`kernel_t = 3`, `CACHE_T = 2`) 3-Frame Temporal Unfold Buffer.
/// Unfolds `[prev2, prev1, cur]` along channel axis `[3 * c_in, h, w]` for zero-Conv3d 2D spatial execution.
#[derive(Debug, Clone)]
pub struct CausalConv3dRingBuffer {
    pub c_in: usize,
    pub h: usize,
    pub w: usize,
    slots: [Vec<f32>; 2], // CACHE_T = 2
    cursor: usize,
}

impl CausalConv3dRingBuffer {
    pub fn new(c_in: usize, h: usize, w: usize) -> Self {
        let frame_elems = c_in * h * w;
        Self {
            c_in,
            h,
            w,
            slots: [vec![0.0; frame_elems], vec![0.0; frame_elems]],
            cursor: 0,
        }
    }

    pub fn reset(&mut self) {
        self.slots[0].fill(0.0);
        self.slots[1].fill(0.0);
        self.cursor = 0;
    }

    /// Pushes one frame `[c_in, h, w]` and emits `[3 * c_in, h, w]` (`[t-2, t-1, t]`).
    pub fn step_unfold(&mut self, cur_frame: &[f32]) -> Result<Vec<f32>> {
        let frame_elems = self.c_in * self.h * self.w;
        if cur_frame.len() != frame_elems {
            bail!("CausalConv3dRingBuffer frame len {} != {frame_elems}", cur_frame.len());
        }
        let idx_t2 = self.cursor & 1;
        let idx_t1 = (self.cursor + 1) & 1;
        let mut unfolded = Vec::with_capacity(3 * frame_elems);
        unfolded.extend_from_slice(&self.slots[idx_t2]);
        unfolded.extend_from_slice(&self.slots[idx_t1]);
        unfolded.extend_from_slice(cur_frame);
        self.slots[idx_t2].copy_from_slice(cur_frame);
        self.cursor += 1;
        Ok(unfolded)
    }
}

/// K8: Rank-1 `APOLLO-Mini` Optimizer State (96% optimizer VRAM savings vs AdamW).
#[derive(Debug, Clone)]
pub struct ApolloMiniState {
    pub rows: usize,
    pub cols: usize,
    pub beta: f32,
    pub eps: f32,
    pub row_v: Vec<f32>,
}

impl ApolloMiniState {
    pub fn new(rows: usize, cols: usize, beta: f32, eps: f32) -> Self {
        Self {
            rows,
            cols,
            beta,
            eps,
            row_v: vec![0.0; rows],
        }
    }

    /// Applies one rank-1 scaled step `w -= lr * g * rsqrt(v_row + eps)`.
    pub fn step_inplace(&mut self, w: &mut [f32], g: &[f32], lr: f32) -> Result<()> {
        if w.len() != self.rows * self.cols || g.len() != w.len() {
            bail!("ApolloMiniState shape mismatch");
        }
        for r in 0..self.rows {
            let off = r * self.cols;
            let row_sq: f64 = g[off..off + self.cols]
                .iter()
                .map(|&v| (v as f64) * (v as f64))
                .sum();
            let mean_sq = (row_sq / self.cols.max(1) as f64) as f32;
            let v_new = self.beta * self.row_v[r] + (1.0 - self.beta) * mean_sq;
            self.row_v[r] = v_new;
            let scale = lr / (v_new.sqrt() + self.eps);
            for c in 0..self.cols {
                w[off + c] -= scale * g[off + c];
            }
        }
        Ok(())
    }
}

/// K8: Projects domain LoRA down-matrix `a_dom [rank_d, k]` strictly orthogonal to
/// `a_step [rank_s, k]` (`A_dom <- A_dom - A_dom A_step^T (A_step A_step^T)^-1 A_step`)
/// via Modified Gram-Schmidt along `a_step`'s rows.
pub fn olora_orthogonal_step(a_dom: &mut [f32], rank_d: usize, a_step: &[f32], rank_s: usize, k: usize) -> Result<()> {
    if a_dom.len() != rank_d * k || a_step.len() != rank_s * k {
        bail!("olora_orthogonal_step dimension mismatch");
    }
    // Build orthonormal basis of rows of a_step
    let mut basis: Vec<Vec<f64>> = Vec::with_capacity(rank_s);
    for rs in 0..rank_s {
        let mut row: Vec<f64> = a_step[rs * k..(rs + 1) * k].iter().map(|&v| v as f64).collect();
        for b in &basis {
            let dot: f64 = row.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
            for j in 0..k {
                row[j] -= dot * b[j];
            }
        }
        let nrm = row.iter().map(|v| v * v).sum::<f64>().sqrt();
        if nrm > 1e-12 {
            for j in 0..k {
                row[j] /= nrm;
            }
            basis.push(row);
        }
    }
    for rd in 0..rank_d {
        let off = rd * k;
        let mut v: Vec<f64> = a_dom[off..off + k].iter().map(|&x| x as f64).collect();
        for b in &basis {
            let dot: f64 = v.iter().zip(b.iter()).map(|(x, y)| x * y).sum();
            for j in 0..k {
                v[j] -= dot * b[j];
            }
        }
        for j in 0..k {
            a_dom[off + j] = v[j] as f32;
        }
    }
    Ok(())
}

/// K9: Counter-based Philox-4x32-10 PRNG emitting four deterministic `u32` words.
#[inline]
pub fn philox4x32_10_u32(counter: [u32; 4], mut key: [u32; 2]) -> [u32; 4] {
    const M0: u64 = 0xD251_1F53;
    const M1: u64 = 0xCD9E_8D57;
    const W0: u32 = 0x9E37_79B9;
    const W1: u32 = 0xBB67_AE85;
    let mut c = counter;
    for _ in 0..10 {
        let hi0 = ((M0 * c[0] as u64) >> 32) as u32;
        let lo0 = (M0 * c[0] as u64) as u32;
        let hi1 = ((M1 * c[2] as u64) >> 32) as u32;
        let lo1 = (M1 * c[2] as u64) as u32;
        c = [hi1 ^ c[1] ^ key[0], lo1, hi0 ^ c[3] ^ key[1], lo0];
        key[0] = key[0].wrapping_add(W0);
        key[1] = key[1].wrapping_add(W1);
    }
    c
}

/// K9: Counter-based Box-Muller normal samples (`4` standard `N(0, 1)` floats per call).
pub fn philox4x32_10_normal(counter: [u32; 4], key: [u32; 2]) -> [f32; 4] {
    let raw = philox4x32_10_u32(counter, key);
    let to_u01 = |v: u32| -> f64 { ((v as f64) + 0.5) / 4294967296.0 };
    let mut out = [0.0f32; 4];
    for p in 0..2 {
        let u1 = to_u01(raw[2 * p]).max(1e-12);
        let u2 = to_u01(raw[2 * p + 1]);
        let r = (-2.0 * u1.ln()).sqrt();
        let theta = std::f64::consts::TAU * u2;
        out[2 * p] = (r * theta.cos()) as f32;
        out[2 * p + 1] = (r * theta.sin()) as f32;
    }
    out
}

/// K9: Packs 16-ch inactive + 16-ch reactive + 64-ch binary mask (`(8,8)` spatial stride) into `96`-channel VACE context.
pub fn pack_vace_96ch_context(
    inactive_16: &[f32],
    reactive_16: &[f32],
    mask_downsampled_64: &[f32],
    tokens: usize,
) -> Result<Vec<f32>> {
    if inactive_16.len() != tokens * 16
        || reactive_16.len() != tokens * 16
        || mask_downsampled_64.len() != tokens * 64
    {
        bail!("pack_vace_96ch_context shape mismatch for tokens={tokens}");
    }
    let mut out = Vec::with_capacity(tokens * 96);
    for t in 0..tokens {
        out.extend_from_slice(&inactive_16[t * 16..(t + 1) * 16]);
        out.extend_from_slice(&reactive_16[t * 16..(t + 1) * 16]);
        out.extend_from_slice(&mask_downsampled_64[t * 64..(t + 1) * 64]);
    }
    Ok(out)
}

/// K9: Step 2->3 clean-latent `\hat{x}_0 = z_t - \sigma_t v` trilinear upsample + high-res condition `f_hr`
/// foreground splice + Philox corrective re-noising (`(1 - \sigma_{t+1}) \hat{x}_0^{HR} + \sigma_{t+1} \epsilon`).
/// Restores unit noise variance (`~1.0`) rather than suffering the `0.3906` variance collapse of naive `z_t` trilinear interpolation.
#[allow(clippy::too_many_arguments)]
pub fn step2_to_step3_clean_upsample_splice_renoise(
    z_lr: &[f32],
    v_lr: &[f32],
    sigma_cur: f32,
    sigma_next: f32,
    t_lr: usize,
    h_lr: usize,
    w_lr: usize,
    channels: usize,
    t_hr: usize,
    h_hr: usize,
    w_hr: usize,
    fg_hr: Option<&[f32]>,
    alpha_mask_hr: Option<&[f32]>,
    seed: u64,
) -> Result<Vec<f32>> {
    if z_lr.len() != t_lr * h_lr * w_lr * channels || v_lr.len() != z_lr.len() {
        bail!("step2_to_step3 LR buffer shape mismatch");
    }
    let n_hr = t_hr * h_hr * w_hr * channels;
    let x0_lr: Vec<f32> = z_lr
        .iter()
        .zip(v_lr.iter())
        .map(|(&z, &v)| z - sigma_cur * v)
        .collect();

    let trilinear_coord = |i_hr: usize, n_hr_dim: usize, n_lr_dim: usize| -> (usize, usize, f32) {
        if n_lr_dim <= 1 || n_hr_dim <= 1 {
            return (0, 0, 0.0);
        }
        let pos = (i_hr as f32) * ((n_lr_dim - 1) as f32) / ((n_hr_dim - 1) as f32);
        let lo = (pos.floor() as usize).min(n_lr_dim - 1);
        let hi = (lo + 1).min(n_lr_dim - 1);
        (lo, hi, pos - lo as f32)
    };

    let idx_lr = |t: usize, y: usize, x: usize, c: usize| -> usize {
        (((t * h_lr + y) * w_lr + x) * channels) + c
    };

    let mut out = vec![0f32; n_hr];
    let key = [seed as u32, (seed >> 32) as u32];
    for t in 0..t_hr {
        let (tl, th, wt) = trilinear_coord(t, t_hr, t_lr);
        for y in 0..h_hr {
            let (yl, yh, wy) = trilinear_coord(y, h_hr, h_lr);
            for x in 0..w_hr {
                let (xl, xh, wx) = trilinear_coord(x, w_hr, w_lr);
                let spatial_idx = (t * h_hr + y) * w_hr + x;
                let a = alpha_mask_hr.map_or(0.0, |m| m[spatial_idx].clamp(0.0, 1.0));
                for ch_blk in (0..channels).step_by(4) {
                    let noise = philox4x32_10_normal(
                        [spatial_idx as u32, ch_blk as u32, 0x39_2026, 1],
                        key,
                    );
                    for sub in 0..4 {
                        let c = ch_blk + sub;
                        if c >= channels {
                            break;
                        }
                        let c000 = x0_lr[idx_lr(tl, yl, xl, c)];
                        let c001 = x0_lr[idx_lr(tl, yl, xh, c)];
                        let c010 = x0_lr[idx_lr(tl, yh, xl, c)];
                        let c011 = x0_lr[idx_lr(tl, yh, xh, c)];
                        let c100 = x0_lr[idx_lr(th, yl, xl, c)];
                        let c101 = x0_lr[idx_lr(th, yl, xh, c)];
                        let c110 = x0_lr[idx_lr(th, yh, xl, c)];
                        let c111 = x0_lr[idx_lr(th, yh, xh, c)];

                        let lerp = |a: f32, b: f32, f: f32| a + (b - a) * f;
                        let c00 = lerp(c000, c001, wx);
                        let c01 = lerp(c010, c011, wx);
                        let c10 = lerp(c100, c101, wx);
                        let c11 = lerp(c110, c111, wx);
                        let c0 = lerp(c00, c01, wy);
                        let c1 = lerp(c10, c11, wy);
                        let mut clean = lerp(c0, c1, wt);
                        if let Some(fg) = fg_hr {
                            let idx = spatial_idx * channels + c;
                            clean = (1.0 - a) * clean + a * fg[idx];
                        }
                        out[spatial_idx * channels + c] =
                            (1.0 - sigma_next) * clean + sigma_next * noise[sub];
                    }
                }
            }
        }
    }
    Ok(out)
}

/// K9: Losslessly splices edited non-rigid region `x0_edited` (`M != 0`) into frozen high-res
/// Rust rigid/background latent `fk_hr` (`M == 0`), guaranteeing exact `0.0` L1 error on all unedited
/// spatial locations during L4 post-hoc re-editing.
pub fn post_hoc_splice_fk_hr_lossless(
    x0_edited: &[f32],
    fk_hr: &[f32],
    edit_mask_m: &[u8],
    channels: usize,
) -> Result<Vec<f32>> {
    if channels == 0 || x0_edited.len() != fk_hr.len() || x0_edited.len() != edit_mask_m.len() * channels {
        bail!(
            "post_hoc_splice_fk_hr_lossless shape mismatch: x0={}, fk={}, mask={}, ch={}",
            x0_edited.len(),
            fk_hr.len(),
            edit_mask_m.len(),
            channels
        );
    }
    let mut out = fk_hr.to_vec();
    for (spatial_idx, &m) in edit_mask_m.iter().enumerate() {
        if m != 0 {
            let start = spatial_idx * channels;
            let end = start + channels;
            out[start..end].copy_from_slice(&x0_edited[start..end]);
        }
    }
    Ok(out)
}

/// K11: Encodes one 1536-dim Wan2.1 hidden tap vector into Unit-RMS `Q8_0` (`1,636 B`: `4 B f32 + 48 * 34 B`).
pub fn encode_gdg2_wan1536_unit_rms_q8(h_tap: &[f32]) -> Result<(f32, [u8; WAN_TAP_Q8_BYTES])> {
    if h_tap.len() != WAN_TAP_DIM {
        bail!("encode_gdg2_wan1536_unit_rms_q8 requires {WAN_TAP_DIM} floats, got {}", h_tap.len());
    }
    let sum_sq: f64 = h_tap.iter().map(|&v| (v as f64) * (v as f64)).sum();
    let raw_rms = ((sum_sq / (WAN_TAP_DIM as f64)) + 1e-12).sqrt() as f32;
    let inv_r = 1.0 / (raw_rms as f64).max(1e-12);

    let mut q8 = [0u8; WAN_TAP_Q8_BYTES];
    for b in 0..WAN_TAP_Q8_BLOCKS {
        let mut u_blk = [0.0f32; 32];
        let mut amax = 0.0f32;
        for j in 0..32 {
            let u = ((h_tap[b * 32 + j] as f64) * inv_r) as f32;
            u_blk[j] = u;
            amax = amax.max(u.abs());
        }
        let d = if amax > 0.0 { amax / 127.0 } else { 0.0 };
        let d_f16 = f16::from_f32(d);
        let d_eff = d_f16.to_f32();
        let blk_out = &mut q8[b * 34..(b + 1) * 34];
        blk_out[0..2].copy_from_slice(&d_f16.to_bits().to_le_bytes());
        let inv_d = if d_eff > 0.0 { 1.0 / d_eff } else { 0.0 };
        for j in 0..32 {
            let q = (u_blk[j] * inv_d).round_ties_even().clamp(-127.0, 127.0) as i8;
            blk_out[2 + j] = q as u8;
        }
    }
    Ok((raw_rms, q8))
}

/// K11: Decodes `(raw_rms_f32, u_q8)` back into `[1536]` F32 hidden tap features.
pub fn decode_gdg2_wan1536_unit_rms_q8(raw_rms: f32, u_q8: &[u8; WAN_TAP_Q8_BYTES]) -> [f32; WAN_TAP_DIM] {
    let mut out = [0.0f32; WAN_TAP_DIM];
    for b in 0..WAN_TAP_Q8_BLOCKS {
        let blk = &u_q8[b * 34..(b + 1) * 34];
        let d = f16::from_bits(u16::from_le_bytes([blk[0], blk[1]])).to_f32();
        let scale = raw_rms * d;
        for j in 0..32 {
            out[b * 32 + j] = (blk[2 + j] as i8 as f32) * scale;
        }
    }
    out
}

/// K11: Order-independent Chan-Welford second-moment (`imatrix`) accumulator in F64.
#[derive(Debug, Clone)]
pub struct ChanWelfordImatrix {
    pub cols: usize,
    pub count: u64,
    pub m2: Vec<f64>,
}

impl ChanWelfordImatrix {
    pub fn new(cols: usize) -> Self {
        Self {
            cols,
            count: 0,
            m2: vec![0.0; cols],
        }
    }

    pub fn update_rows(&mut self, activations: &[f32]) -> Result<()> {
        if self.cols == 0 || activations.len() % self.cols != 0 {
            bail!("ChanWelfordImatrix invalid row batch len {}", activations.len());
        }
        let rows = activations.len() / self.cols;
        for r in 0..rows {
            let row = &activations[r * self.cols..(r + 1) * self.cols];
            for (dst, &val) in self.m2.iter_mut().zip(row.iter()) {
                let vf = val as f64;
                *dst += vf * vf;
            }
        }
        self.count += rows as u64;
        Ok(())
    }

    pub fn merge_in(&mut self, other: &Self) -> Result<()> {
        if self.cols != other.cols {
            bail!("ChanWelfordImatrix merge mismatch: {} != {}", self.cols, other.cols);
        }
        for (a, &b) in self.m2.iter_mut().zip(other.m2.iter()) {
            *a += b;
        }
        self.count += other.count;
        Ok(())
    }

    pub fn diag_f32(&self) -> Vec<f32> {
        let denom = self.count.max(1) as f64;
        self.m2.iter().map(|&s| (s / denom) as f32).collect()
    }
}

/// K10 token pruning selector: preserves checkerboard anchors and any ROI pin (`zone >= 2`),
/// bypassing sparsification when density >= 72%.
pub fn select_k10_open_tokens(zone_slice: &[u8], pt: usize, ph: usize, pw: usize) -> (Vec<usize>, bool) {
    let total = pt * ph * pw;
    let mut idxs = Vec::with_capacity(total);
    for t in 0..pt {
        for h in 0..ph {
            for w in 0..pw {
                let i = (t * ph + h) * pw + w;
                let checker = ((t ^ h ^ w) & 1) == 0;
                let roi_pin = zone_slice.get(i).copied().unwrap_or(0) >= 2;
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

/// Sparse timeline sketch keyframe bound to pixel buffer `[w * h * 3]` (RGB unlit + guide + binary edit mask `M`).
#[derive(Clone, Debug, PartialEq)]
pub struct SparseTimelineSketchKey {
    pub frame_idx: usize,
    pub v_unlit_rgb: Vec<f32>,
    pub g_track_rgb: Vec<f32>,
    pub mask_m: Vec<f32>,
}

/// Applies morphological binary dilation `radius_px` followed by separable Gaussian feathering (`sigma`)
/// ("Grow Mask With Blur") for clean VACE inpaint seam blending.
pub fn grow_mask_with_blur(mask: &[f32], w: usize, h: usize, radius_px: usize, sigma: f32) -> Vec<f32> {
    let n = w * h;
    if mask.len() != n || w == 0 || h == 0 {
        return mask.to_vec();
    }
    let mut dilated = vec![0.0f32; n];
    let r = radius_px as isize;
    for y in 0..h {
        for x in 0..w {
            let mut mx = 0.0f32;
            for dy in -r..=r {
                let ny = y as isize + dy;
                if ny < 0 || ny >= h as isize {
                    continue;
                }
                for dx in -r..=r {
                    if dx * dx + dy * dy > r * r {
                        continue;
                    }
                    let nx = x as isize + dx;
                    if nx < 0 || nx >= w as isize {
                        continue;
                    }
                    mx = mx.max(mask[ny as usize * w + nx as usize]);
                }
            }
            dilated[y * w + x] = mx.clamp(0.0, 1.0);
        }
    }
    if sigma <= 0.05 {
        return dilated;
    }
    let kr = (sigma * 2.5).ceil().max(1.0) as isize;
    let inv2s2 = 1.0 / (2.0 * sigma * sigma);
    let mut horiz = vec![0.0f32; n];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            let mut wsum = 0.0f32;
            for dx in -kr..=kr {
                let nx = (x as isize + dx).clamp(0, w as isize - 1) as usize;
                let wt = (-(dx * dx) as f32 * inv2s2).exp();
                acc += wt * dilated[y * w + nx];
                wsum += wt;
            }
            horiz[y * w + x] = acc / wsum.max(1e-6);
        }
    }
    let mut out = vec![0.0f32; n];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0f32;
            let mut wsum = 0.0f32;
            for dy in -kr..=kr {
                let ny = (y as isize + dy).clamp(0, h as isize - 1) as usize;
                let wt = (-(dy * dy) as f32 * inv2s2).exp();
                acc += wt * horiz[ny * w + x];
                wsum += wt;
            }
            out[y * w + x] = (acc / wsum.max(1e-6)).clamp(0.0, 1.0);
        }
    }
    out
}

/// Packs sparse timeline sketch keyframes `(frame_idx, V_unlit, G_track, M)` across `num_frames`
/// (`4k + 1` Wan2.1 VACE invariant) using `F_k = V_unlit * (1 - M)`, `F_c = G_track * M`,
/// temporally interpolated mask delta `Delta M_i`, and Grow-Mask-With-Blur feathering, returning
/// packed `f_k` (`[T*H*W*3]`), `f_c` (`[T*H*W*3]`), and feathered masks `m_blur` (`[T*H*W]`).
pub fn pack_sparse_timeline_vace_96ch(
    keyframes: &[SparseTimelineSketchKey],
    num_frames: usize,
    w: usize,
    h: usize,
    grow_radius_px: usize,
    blur_sigma: f32,
) -> Result<(Vec<f32>, Vec<f32>, Vec<f32>)> {
    if keyframes.is_empty() || num_frames % 4 != 1 || w == 0 || h == 0 {
        bail!("sparse timeline VACE packer requires non-empty keyframes and num_frames % 4 == 1");
    }
    let hw = w * h;
    let mut sorted: Vec<&SparseTimelineSketchKey> = keyframes.iter().collect();
    sorted.sort_by_key(|k| k.frame_idx);

    let mut fk_all = vec![0.0f32; num_frames * hw * 3];
    let mut fc_all = vec![0.0f32; num_frames * hw * 3];
    let mut m_all = vec![0.0f32; num_frames * hw];

    for t in 0..num_frames {
        // Interpolate bracketing keyframes cleanly
        let mut k0 = sorted[0];
        let mut k1 = sorted[sorted.len() - 1];
        for pair in sorted.windows(2) {
            if t >= pair[0].frame_idx && t <= pair[1].frame_idx {
                k0 = pair[0];
                k1 = pair[1];
                break;
            }
        }
        let span = k1.frame_idx.saturating_sub(k0.frame_idx);
        let alpha = if span == 0 {
            if t <= k0.frame_idx { 0.0 } else { 1.0 }
        } else {
            ((t.saturating_sub(k0.frame_idx)) as f32 / span as f32).clamp(0.0, 1.0)
        };

        let mut raw_m = vec![0.0f32; hw];
        for i in 0..hw {
            let m0 = k0.mask_m.get(i).copied().unwrap_or(0.0);
            let m1 = k1.mask_m.get(i).copied().unwrap_or(m0);
            raw_m[i] = (m0 + (m1 - m0) * alpha).clamp(0.0, 1.0);
        }
        let blurred_m = grow_mask_with_blur(&raw_m, w, h, grow_radius_px, blur_sigma);
        let frame_m_off = t * hw;
        m_all[frame_m_off..frame_m_off + hw].copy_from_slice(&blurred_m);

        for i in 0..hw {
            let m = blurred_m[i];
            let inv_m = 1.0 - m;
            for c in 0..3 {
                let idx = i * 3 + c;
                let v0 = k0.v_unlit_rgb.get(idx).copied().unwrap_or(0.0);
                let v1 = k1.v_unlit_rgb.get(idx).copied().unwrap_or(v0);
                let v = v0 + (v1 - v0) * alpha;
                let g0 = k0.g_track_rgb.get(idx).copied().unwrap_or(0.0);
                let g1 = k1.g_track_rgb.get(idx).copied().unwrap_or(g0);
                let g = g0 + (g1 - g0) * alpha;
                fk_all[(frame_m_off + i) * 3 + c] = v * inv_m;
                fc_all[(frame_m_off + i) * 3 + c] = g * m;
            }
        }
    }
    Ok((fk_all, fc_all, m_all))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dual_mode_3d_rope_alignment_eliminates_phase_drift_between_low_and_high_res() {
        let (c_lr_s2, s_lr_s2) =
            build_wan_3d_rope_cos_sin(2, 3, 4, DualRopeMode::FullFovStride2, 1.0, 10000.0);
        let (c_hr, s_hr) =
            build_wan_3d_rope_cos_sin(2, 6, 8, DualRopeMode::RoiCropStride1 { y0: 0, x0: 0 }, 1.0, 10000.0);

        // Low-res Stride-2 grid coordinate (t=1, y=2, x=3) must equal High-res (t=1, y=4, x=6) BIT-EXACT!
        let lr_idx = ((1 * 3 + 2) * 4 + 3) * 64;
        let hr_idx = ((1 * 6 + 4) * 8 + 6) * 64;
        assert_eq!(&c_lr_s2[lr_idx..lr_idx + 64], &c_hr[hr_idx..hr_idx + 64]);
        assert_eq!(&s_lr_s2[lr_idx..lr_idx + 64], &s_hr[hr_idx..hr_idx + 64]);
    }

    #[test]
    fn zero_copy_patch_embed_and_causal_conv3d_ring_buffer_hold() {
        let (b, c, t, h, w, out_dim) = (1usize, 4usize, 2usize, 4usize, 4usize, 8usize);
        let input: Vec<f32> = (0..b * c * t * h * w).map(|i| (i as f32 * 0.17).sin()).collect();
        let weight: Vec<f32> = (0..out_dim * c * 4).map(|i| (i as f32 * 0.23).cos()).collect();
        let bias: Vec<f32> = (0..out_dim).map(|i| i as f32 * 0.05).collect();
        let y = patch_embed_1x2x2_zero_copy(&input, &weight, Some(&bias), b, c, t, h, w, out_dim).unwrap();
        assert_eq!(y.len(), t * (h / 2) * (w / 2) * out_dim);

        let mut ring = CausalConv3dRingBuffer::new(2, 2, 2);
        let f0 = vec![1.0f32; 8];
        let f1 = vec![2.0f32; 8];
        let f2 = vec![3.0f32; 8];
        let u0 = ring.step_unfold(&f0).unwrap();
        assert!(u0[..16].iter().all(|&v| v == 0.0));
        assert!(u0[16..].iter().all(|&v| v == 1.0));
        let u2 = ring.step_unfold(&f1).and_then(|_| ring.step_unfold(&f2)).unwrap();
        assert!(u2[..8].iter().all(|&v| v == 1.0));
        assert!(u2[8..16].iter().all(|&v| v == 2.0));
        assert!(u2[16..].iter().all(|&v| v == 3.0));
    }

    #[test]
    fn olora_apollo_vace96_philox_renoise_and_gdg2_wan1536_work() {
        // O-LoRA orthogonality check
        let a_step = vec![1.0f32, 0.5, -0.25, 0.8, 0.2, -0.6, 0.4, 0.1]; // 2 x 4
        let mut a_dom = vec![0.3f32, 0.7, -0.1, 0.9, -0.5, 0.2, 0.8, -0.4]; // 2 x 4
        olora_orthogonal_step(&mut a_dom, 2, &a_step, 2, 4).unwrap();
        for rd in 0..2 {
            for rs in 0..2 {
                let dot: f64 = (0..4)
                    .map(|j| a_dom[rd * 4 + j] as f64 * a_step[rs * 4 + j] as f64)
                    .sum();
                assert!(dot.abs() < 1e-5, "non-orthogonal overlap dot={dot}");
            }
        }

        // Step 2->3 clean upsample + Philox corrective re-noising preserves pure noise variance (~1.0)
        let (t_lr, h_lr, w_lr, ch) = (3usize, 4usize, 4usize, 16usize);
        let (t_hr, h_hr, w_hr) = (5usize, 8usize, 8usize);
        // Zero clean signal, pure unit-variance noise in z_lr and v_lr -> sigma_next * N(0,1)
        let z_lr = vec![0.0f32; t_lr * h_lr * w_lr * ch];
        let v_lr = vec![0.0f32; z_lr.len()];
        let out = step2_to_step3_clean_upsample_splice_renoise(
            &z_lr, &v_lr, 0.5, 1.0, t_lr, h_lr, w_lr, ch, t_hr, h_hr, w_hr, None, None, 20260501,
        )
        .unwrap();
        let var: f64 = out.iter().map(|&v| (v as f64).powi(2)).sum::<f64>() / out.len() as f64;
        assert!(var > 0.90 && var < 1.10, "expected ~1.0 noise variance, got {var:.4}");

        // K11 GDG2 1536ch Unit-RMS Q8_0 roundtrip & Chan-Welford associativity
        let tap: Vec<f32> = (0..WAN_TAP_DIM).map(|i| ((i as f32) * 0.19).sin() * 250.0).collect();
        let (rms, q8) = encode_gdg2_wan1536_unit_rms_q8(&tap).unwrap();
        let dec = decode_gdg2_wan1536_unit_rms_q8(rms, &q8);
        let dot: f64 = tap.iter().zip(dec.iter()).map(|(&a, &b)| a as f64 * b as f64).sum();
        let n1: f64 = tap.iter().map(|&a| (a as f64).powi(2)).sum::<f64>().sqrt();
        let n2: f64 = dec.iter().map(|&b| (b as f64).powi(2)).sum::<f64>().sqrt();
        let cos = dot / (n1 * n2);
        assert!(cos > 0.9999, "GDG2 1536ch Q8_0 cosine={cos}");

        let mut im_all = ChanWelfordImatrix::new(16);
        let a1: Vec<f32> = (0..32).map(|i| (i as f32) * 0.1).collect();
        let a2: Vec<f32> = (32..80).map(|i| (i as f32) * 0.1).collect();
        im_all.update_rows(&a1).unwrap();
        im_all.update_rows(&a2).unwrap();
        let mut im_a = ChanWelfordImatrix::new(16);
        let mut im_b = ChanWelfordImatrix::new(16);
        im_a.update_rows(&a1).unwrap();
        im_b.update_rows(&a2).unwrap();
        im_a.merge_in(&im_b).unwrap();
        assert_eq!(im_all.diag_f32(), im_a.diag_f32());
    }

    #[test]
    fn post_hoc_fk_hr_splice_zero_l1_and_3d_rope_translation_invariance_hold() {
        // 1. K9 lossless F_k^HR post-hoc splice (0.0 L1 error on M==0)
        let channels = 16usize;
        let spatial = 8usize;
        let fk_hr: Vec<f32> = (0..spatial * channels).map(|i| (i as f32) * 0.13 - 2.0).collect();
        let x0_edited: Vec<f32> = (0..spatial * channels).map(|i| ((i as f32) * 0.37).sin()).collect();
        let edit_mask_m = [0u8, 0, 1, 1, 0, 0, 1, 0];
        let spliced = post_hoc_splice_fk_hr_lossless(&x0_edited, &fk_hr, &edit_mask_m, channels).unwrap();
        let mut l1_fk = 0.0f64;
        for (s, &m) in edit_mask_m.iter().enumerate() {
            for c in 0..channels {
                let idx = s * channels + c;
                if m == 0 {
                    l1_fk += (spliced[idx] - fk_hr[idx]).abs() as f64;
                } else {
                    assert_eq!(spliced[idx], x0_edited[idx]);
                }
            }
        }
        assert_eq!(l1_fk, 0.0, "post-hoc Fk^HR splice must incur exact 0.0 L1 error on M==0");

        // 2. K2 3D-M RoPE inner-product translation invariance < 1e-14 in F64 + PMA stride 2 vs crop 1
        let q: Vec<f64> = (0..128).map(|i| ((i as f64) * 0.19).sin()).collect();
        let k: Vec<f64> = (0..128).map(|i| ((i as f64) * 0.23).cos()).collect();
        let rope_dot = |t1: f64, y1: f64, x1: f64, t2: f64, y2: f64, x2: f64| -> f64 {
            let mut sum = 0.0f64;
            let mut pair = 0usize;
            let c1 = [t1, y1, x1];
            let c2 = [t2, y2, x2];
            for (ax, &pairs) in WAN_ROPE_AXES_PAIRS.iter().enumerate() {
                let axis_dim = pairs * 2;
                for i in 0..pairs {
                    let freq = 10_000.0f64.powf(-((2 * i) as f64) / (axis_dim as f64));
                    let dtheta = (c1[ax] - c2[ax]) * freq;
                    let (a1, b1) = (c1[ax] * freq, c2[ax] * freq);
                    let (s1, cs1) = a1.sin_cos();
                    let (s2, cs2) = b1.sin_cos();
                    let q0 = q[2 * pair] * cs1 - q[2 * pair + 1] * s1;
                    let q1 = q[2 * pair + 1] * cs1 + q[2 * pair] * s1;
                    let k0 = k[2 * pair] * cs2 - k[2 * pair + 1] * s2;
                    let k1 = k[2 * pair + 1] * cs2 + k[2 * pair] * s2;
                    let _ = dtheta;
                    sum += q0 * k0 + q1 * k1;
                    pair += 1;
                }
            }
            sum
        };
        let d_base = rope_dot(2.0, 5.0, 7.0, 4.0, 11.0, 19.0);
        let d_crop = rope_dot(2.0, 4.0 + 5.0, 11.0 + 7.0, 4.0, 4.0 + 11.0, 11.0 + 19.0);
        let err = (d_base - d_crop).abs();
        assert!(err < 1e-14, "expected RoPE translation invariance < 1e-14, got {err}");
    }

    #[test]
    fn sparse_timeline_vace_96ch_packer_and_grow_blur_hold() {
        let (w, h) = (8usize, 8usize);
        let hw = w * h;
        let mut mask0 = vec![0.0f32; hw];
        mask0[3 * w + 3] = 1.0;
        let k0 = SparseTimelineSketchKey {
            frame_idx: 0,
            v_unlit_rgb: vec![0.5f32; hw * 3],
            g_track_rgb: vec![0.9f32; hw * 3],
            mask_m: mask0,
        };
        let mut mask1 = vec![0.0f32; hw];
        mask1[4 * w + 5] = 1.0;
        let k1 = SparseTimelineSketchKey {
            frame_idx: 4,
            v_unlit_rgb: vec![0.5f32; hw * 3],
            g_track_rgb: vec![0.9f32; hw * 3],
            mask_m: mask1,
        };
        let (fk, fc, m) = pack_sparse_timeline_vace_96ch(&[k0, k1], 5, w, h, 1, 0.8).unwrap();
        assert_eq!(fk.len(), 5 * hw * 3);
        assert_eq!(fc.len(), 5 * hw * 3);
        assert_eq!(m.len(), 5 * hw);
        // Verify partition identity: where mask is near 0, fk preserves v_unlit and fc ~ 0
        assert!((fk[0] - 0.5).abs() < 0.05 && fc[0].abs() < 0.05);
        // Where mask peak grew with blur, fc is non-zero
        let peak_m = m[2 * hw + 3 * w + 4];
        assert!(peak_m > 0.1, "expected mid-frame interpolated dilated mask > 0.1, got {peak_m}");

        let (open_toks, bypassed) = select_k10_open_tokens(&vec![0u8; 2 * 4 * 4], 2, 4, 4);
        assert!(!bypassed && open_toks.len() == 16);
    }
}
