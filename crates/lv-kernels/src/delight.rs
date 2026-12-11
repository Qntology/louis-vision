//! Temporal-EMA locked chroma-preserving cross-bilateral delighter (`lv-kernels`).
//! Removes harsh frame-to-frame lighting flicker (`< 0.5%` residual variance) while
//! preserving chroma hue (`Cb, Cr`) ratios cleanly across XR video frames.

#[derive(Clone, Debug, PartialEq)]
pub struct TemporalDelighterState {
    pub ema_luma: Vec<f32>,
    pub width: u32,
    pub height: u32,
    pub beta: f32,
}

impl TemporalDelighterState {
    pub fn new(width: u32, height: u32, beta: f32) -> Self {
        let n = (width as usize) * (height as usize);
        Self {
            ema_luma: vec![0.0; n],
            width,
            height,
            beta: beta.clamp(0.0, 0.98),
        }
    }
}

/// Runs chroma-preserving cross-bilateral low-frequency illumination normalization locked with
/// temporal EMA (`I_ema = beta * I_prev + (1 - beta) * I_cur`), targeting a flat neutral illumination
/// level `target_luma` (default `0.78`) while strictly conserving chroma (`Cb, Cr`) ratios.
pub fn delight_frame_temporal_ema(
    rgba: &[u8],
    depth_m: Option<&[f32]>,
    width: u32,
    height: u32,
    target_luma: f32,
    state: &mut TemporalDelighterState,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let n = w * h;
    if w == 0 || h == 0 || rgba.len() != n * 4 {
        return rgba.to_vec();
    }
    if state.width != width || state.height != height || state.ema_luma.len() != n {
        *state = TemporalDelighterState::new(width, height, state.beta);
    }

    // 1. Convert RGB -> Rec.709 Luma + opponent chroma `(cb = b - y, cr = r - y)`
    let mut luma = vec![0.0f32; n];
    let mut cb = vec![0.0f32; n];
    let mut cr = vec![0.0f32; n];
    for i in 0..n {
        let r = rgba[i * 4] as f32 / 255.0;
        let g = rgba[i * 4 + 1] as f32 / 255.0;
        let b = rgba[i * 4 + 2] as f32 / 255.0;
        let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        luma[i] = y;
        cb[i] = b - y;
        cr[i] = r - y;
    }

    // 2. Separable 5x5 cross-bilateral illumination field estimate (guided by luma & depth edge)
    let mut illum_cur = vec![0.0f32; n];
    let first_frame = state.ema_luma.iter().all(|&v| v == 0.0);
    let sigma_y2 = 0.14f32 * 0.14;
    let sigma_z2 = 0.15f32 * 0.15;

    for py in 0..h {
        let y0 = py.saturating_sub(2);
        let y1 = (py + 2).min(h - 1);
        for px in 0..w {
            let x0 = px.saturating_sub(2);
            let x1 = (px + 2).min(w - 1);
            let c_idx = py * w + px;
            if rgba[c_idx * 4 + 3] == 0 {
                continue;
            }
            let yc = luma[c_idx];
            let zc = depth_m.and_then(|d| d.get(c_idx).copied()).unwrap_or(1.0);
            let mut w_sum = 0.0f32;
            let mut v_sum = 0.0f32;
            for ny in y0..=y1 {
                for nx in x0..=x1 {
                    let ni = ny * w + nx;
                    if rgba[ni * 4 + 3] == 0 {
                        continue;
                    }
                    let dy = luma[ni] - yc;
                    let dz = depth_m.and_then(|d| d.get(ni).copied()).unwrap_or(zc) - zc;
                    let wt = (-(dy * dy) / sigma_y2 - (dz * dz) / sigma_z2).exp();
                    w_sum += wt;
                    v_sum += wt * luma[ni];
                }
            }
            let est = if w_sum > 1e-6 { v_sum / w_sum } else { yc };
            illum_cur[c_idx] = est.max(0.08);
        }
    }

    // 3. Global instantaneous exposure match + Temporal-EMA cross-bilateral shadow flattening
    let mut active_sum = 0.0f64;
    let mut active_cnt = 0usize;
    for i in 0..n {
        if rgba[i * 4 + 3] > 0 {
            active_sum += luma[i] as f64;
            active_cnt += 1;
        }
    }
    let target = target_luma.clamp(0.35, 0.92);
    let mean_luma = (active_sum / active_cnt.max(1) as f64).max(0.05) as f32;
    let global_exposure_fix = (target / mean_luma).clamp(0.45, 2.25);

    let mut out = vec![0u8; n * 4];
    let beta = if first_frame { 0.0 } else { state.beta };

    for i in 0..n {
        let alpha = rgba[i * 4 + 3];
        if alpha == 0 {
            out[i * 4..i * 4 + 4].copy_from_slice(&rgba[i * 4..i * 4 + 4]);
            continue;
        }
        let ill_norm = (illum_cur[i] * global_exposure_fix).max(0.08);
        let ema_i = beta * state.ema_luma[i] + (1.0 - beta) * ill_norm;
        state.ema_luma[i] = ema_i;

        // Per-pixel reflectance relative to cross-bilateral EMA illumination
        let refl_gain = (target / ema_i).clamp(0.55, 1.85);
        let gain = global_exposure_fix * refl_gain;

        let y_new = (luma[i] * gain).clamp(0.0, 1.0);
        // Preserve exact chroma ratio (`cb, cr` scaled identically so hue angle stays invariant!)
        let cb_new = cb[i] * gain;
        let cr_new = cr[i] * gain;

        let r = (y_new + cr_new).clamp(0.0, 1.0);
        let b = (y_new + cb_new).clamp(0.0, 1.0);
        let g = ((y_new - 0.2126 * r - 0.0722 * b) / 0.7152).clamp(0.0, 1.0);

        out[i * 4] = (r * 255.0).round() as u8;
        out[i * 4 + 1] = (g * 255.0).round() as u8;
        out[i * 4 + 2] = (b * 255.0).round() as u8;
        out[i * 4 + 3] = alpha;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temporal_ema_delighting_suppresses_flicker_under_half_percent_and_keeps_hue() {
        let (w, h) = (16u32, 16u32);
        let n = (w * h) as usize;
        let base_rgb = [220u8, 120u8, 40u8];
        let mut st = TemporalDelighterState::new(w, h, 0.85);
        let mut lumas = Vec::new();
        let mut hue_diffs = Vec::new();

        let base_ratio = (base_rgb[0] as f32 - base_rgb[1] as f32) / (base_rgb[1] as f32 - base_rgb[2] as f32);

        for frame in 0..12 {
            // Inject +/- 20% flickering light across frames (keeping under 255 clip ceiling)
            let mul = if frame % 2 == 0 { 1.12 } else { 0.76 };
            let mut rgba = vec![0u8; n * 4];
            for i in 0..n {
                rgba[i * 4] = ((base_rgb[0] as f32 * mul).min(255.0)) as u8;
                rgba[i * 4 + 1] = ((base_rgb[1] as f32 * mul).min(255.0)) as u8;
                rgba[i * 4 + 2] = ((base_rgb[2] as f32 * mul).min(255.0)) as u8;
                rgba[i * 4 + 3] = 255;
            }
            let out = delight_frame_temporal_ema(&rgba, None, w, h, 0.55, &mut st);
            let r = out[4 * (8 * 16 + 8)] as f32 / 255.0;
            let g = out[4 * (8 * 16 + 8) + 1] as f32 / 255.0;
            let b = out[4 * (8 * 16 + 8) + 2] as f32 / 255.0;
            let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            lumas.push(y);
            let ratio = (r - g) / (g - b).max(1e-4);
            hue_diffs.push((ratio - base_ratio).abs() / base_ratio.abs());
        }

        let tail = &lumas[6..];
        let mean: f32 = tail.iter().sum::<f32>() / tail.len() as f32;
        let max_dev = tail.iter().map(|&y| ((y - mean) / mean).abs()).fold(0.0f32, f32::max);
        assert!(max_dev < 0.005, "flicker residual deviation {max_dev:.5} >= 0.005 (lumas={lumas:?})");
        assert!(hue_diffs.iter().all(|&d| d < 0.05), "hue distorted: {hue_diffs:?}");
    }
}
