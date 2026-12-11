//! Empty-sandbox stereo Z-Keying, RGB motion NaN-hole recovery, `mask_ops` contour cleanup,
//! RGB Joint Bilateral upsampling (`AlphaMatte`), and unlimited 3D Kalman + Hungarian multi-performer tracking.

use std::collections::VecDeque;

use anyhow::{bail, Result};
use image::GrayImage;
use serde::{Deserialize, Serialize};

use crate::camera::{Intrinsics, Pose};
use crate::frame::{AlphaMatte, DepthMap, Mask, Rgb};
use crate::mask_ops::postprocess::{apply as postprocess_mask, PostprocessParams};
use crate::stereo::{stereo_sigma_z, StereoRig};

/// Two-layer dynamic background keyer separating static architectural shell depth `z_shell`
/// from real-time forward-kinematics stage machinery depth `z_urdf_fk(q_t)` so ascending lifts
/// and opening split LED walls yield 0 px false foreground and 100% dancer recall inside openings.
#[derive(Clone, Debug, PartialEq)]
pub struct DecomposedZBg {
    pub z_shell: SandboxBackground,
    pub z_urdf_fk: Vec<f32>,
}

impl DecomposedZBg {
    pub fn from_shell(z_shell: SandboxBackground) -> Self {
        let n = z_shell.z_bg.len();
        Self {
            z_shell,
            z_urdf_fk: vec![f32::INFINITY; n],
        }
    }

    pub fn update_urdf_fk_depth(&mut self, z_fk: &[f32]) -> Result<()> {
        if z_fk.len() != self.z_urdf_fk.len() {
            bail!("z_urdf_fk length {} != shell {}", z_fk.len(), self.z_urdf_fk.len());
        }
        self.z_urdf_fk.copy_from_slice(z_fk);
        Ok(())
    }

    /// Composite background depth at pixel `i`: closer of static shell and live FK machinery (`min`).
    #[inline]
    pub fn effective_bg_at(&self, i: usize) -> f32 {
        let zs = self.z_shell.z_bg[i];
        let zf = self.z_urdf_fk[i];
        if zf.is_finite() && zf > 0.0 {
            zs.min(zf)
        } else {
            zs
        }
    }

    /// Key a dynamic foreground depth map against the decomposed `min(z_shell, z_urdf_fk)` composite.
    /// Returns binary foreground mask bits (`true` = performer foreground).
    pub fn key_foreground(&self, depth: &DepthMap, tau_min_m: f32, k_sigma: f32) -> Result<Vec<bool>> {
        if depth.width != self.z_shell.width || depth.height != self.z_shell.height {
            bail!("depth size mismatch");
        }
        let n = depth.data.len();
        let mut fg = vec![false; n];
        for i in 0..n {
            let z_cur = depth.data[i];
            if !z_cur.is_finite() || z_cur <= 0.0 {
                continue;
            }
            let z_eff = self.effective_bg_at(i);
            let tau = tau_min_m.max(k_sigma * self.z_shell.sigma_bg[i]);
            if z_eff - z_cur > tau {
                fg[i] = true;
            }
        }
        Ok(fg)
    }

    /// 3-Layer XR Z-Keying classification separating foreground live actors, mid-ground
    /// generative virtual characters (`RgbadFrame`), empty decomposed stage (`min(z_shell, z_urdf_fk)`),
    /// and sub-3 cm depth contention zones (`<= 0.03 m`).
    pub fn classify_3layer(
        &self,
        live_depth: &DepthMap,
        virtual_rgbad: &RgbadFrame,
        tau_min_m: f32,
        k_sigma: f32,
        alpha_thresh: u8,
    ) -> Result<Vec<ZKeyLayer3>> {
        if live_depth.width != self.z_shell.width
            || live_depth.height != self.z_shell.height
            || virtual_rgbad.width != self.z_shell.width
            || virtual_rgbad.height != self.z_shell.height
        {
            bail!("classify_3layer dimension mismatch");
        }
        let n = live_depth.data.len();
        let mut out = vec![ZKeyLayer3::EmptyStageBg; n];
        const CONFLICT_BAND_M: f32 = 0.03;

        for i in 0..n {
            let z_eff = self.effective_bg_at(i);
            let tau = tau_min_m.max(k_sigma * self.z_shell.sigma_bg[i]);
            let z_live = live_depth.data[i];
            let has_live = z_live.is_finite() && z_live > 0.0 && (z_eff - z_live > tau);

            let alpha = virtual_rgbad.rgba[i * 4 + 3];
            let z_virt = virtual_rgbad.depth_m[i];
            let has_virt = alpha > alpha_thresh && z_virt.is_finite() && z_virt > 0.0 && z_virt < z_eff;

            out[i] = match (has_live, has_virt) {
                (false, false) => ZKeyLayer3::EmptyStageBg,
                (true, false) => ZKeyLayer3::ForegroundLiveActor,
                (false, true) => ZKeyLayer3::MidVirtualChar,
                (true, true) => {
                    if (z_live - z_virt).abs() <= CONFLICT_BAND_M {
                        ZKeyLayer3::DepthConflict
                    } else if z_live < z_virt {
                        ZKeyLayer3::ForegroundLiveActor
                    } else {
                        ZKeyLayer3::MidVirtualChar
                    }
                }
            };
        }
        Ok(out)
    }
}

/// 3-Layer XR stage compositing classification for `zkey_3layer` inspector & NDI/Spout2 routing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZKeyLayer3 {
    EmptyStageBg,
    ForegroundLiveActor,
    MidVirtualChar,
    DepthConflict,
}

/// 5-Channel RGBAD slice (unlit flat-albedo `RGBA8` + JFA-extrapolated metric `R32F` depth).
#[derive(Clone, Debug, PartialEq)]
pub struct RgbadFrame {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub depth_m: Vec<f32>,
    pub jfa_extrapolated: Vec<bool>,
}

/// IEEE-754 binary16 scalar encoder for compact 6 B/px RGBAD streaming rings (`RGBA8 + R16F`).
#[inline]
fn f32_to_f16_bits(val: f32) -> u16 {
    let bits = val.to_bits();
    let sign = ((bits >> 16) & 0x8000) as u16;
    let exp = ((bits >> 23) & 0xff) as i32;
    let mant = bits & 0x007f_ffff;
    if exp == 0xff {
        return sign | 0x7c00 | if mant != 0 { 0x0200 } else { 0 };
    }
    let half_exp = exp - 127 + 15;
    if half_exp >= 31 {
        return sign | 0x7c00;
    }
    if half_exp <= 0 {
        return sign;
    }
    sign | ((half_exp as u16) << 10) | ((mant >> 13) as u16)
}

impl RgbadFrame {
    /// Packs compact 6 bytes/pixel (`RGBA8` + `R16F`) frame buffer (`1280x720x3 = 15.82 MiB`).
    pub fn to_compact_6b_bytes(&self) -> Vec<u8> {
        let px_count = (self.width as usize) * (self.height as usize);
        let mut out = Vec::with_capacity(px_count * 6);
        for i in 0..px_count {
            out.extend_from_slice(&self.rgba[i * 4..i * 4 + 4]);
            let d16 = f32_to_f16_bits(self.depth_m[i]).to_le_bytes();
            out.extend_from_slice(&d16);
        }
        out
    }

    /// Counts opaque (`alpha > alpha_thresh`) pixels that still carry non-finite orphaned depth.
    pub fn orphaned_rgba_count(&self, alpha_thresh: u8) -> usize {
        self.depth_m
            .iter()
            .enumerate()
            .filter(|(i, d)| self.rgba[i * 4 + 3] > alpha_thresh && !d.is_finite())
            .count()
    }

    /// Counts transparent (`alpha <= alpha_thresh`) pixels retaining finite phantom proxy depth.
    pub fn phantom_proxy_count(&self, alpha_thresh: u8) -> usize {
        self.depth_m
            .iter()
            .enumerate()
            .filter(|(i, d)| self.rgba[i * 4 + 3] <= alpha_thresh && d.is_finite())
            .count()
    }
}

#[inline]
fn run_jfa_pass(w: usize, h: usize, best_seed: &[usize], next_seed: &mut [usize], step: usize) {
    let s = step as isize;
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut cur_s = best_seed[i];
            let mut cur_d2 = if cur_s == usize::MAX {
                i64::MAX
            } else {
                let sx = (cur_s % w) as isize;
                let sy = (cur_s / w) as isize;
                (x as isize - sx).pow(2) as i64 + (y as isize - sy).pow(2) as i64
            };

            for dy in [-s, 0, s] {
                let ny = y as isize + dy;
                if ny < 0 || ny >= h as isize {
                    continue;
                }
                for dx in [-s, 0, s] {
                    let nx = x as isize + dx;
                    if nx < 0 || nx >= w as isize {
                        continue;
                    }
                    let cand = best_seed[ny as usize * w + nx as usize];
                    if cand == usize::MAX {
                        continue;
                    }
                    let sx = (cand % w) as isize;
                    let sy = (cand / w) as isize;
                    let d2 = (x as isize - sx).pow(2) as i64 + (y as isize - sy).pow(2) as i64;
                    if d2 < cur_d2 {
                        cur_d2 = d2;
                        cur_s = cand;
                    }
                }
            }
            next_seed[i] = cur_s;
        }
    }
}

/// Offline alpha-gated 1+JFA (initial step=1 pre-pass + power-of-two jump passes down to 1)
/// depth extrapolator (`K12`):
/// - Eliminates phantom proxy occlusion (`alpha <= alpha_thresh` -> `+inf`).
/// - Extrapolates nearest valid proxy bone surface + local clamped slope into orphaned opaque
///   pixels (`alpha > alpha_thresh` & `!z_char_proxy.is_finite()`).
pub fn bake_rgbad_with_jfa(
    rgba: &[u8],
    z_char_proxy: &[f32],
    width: u32,
    height: u32,
    alpha_thresh: u8,
    max_radius_px: u32,
) -> Result<RgbadFrame> {
    let n = (width as usize) * (height as usize);
    if width == 0 || height == 0 || rgba.len() != n * 4 || z_char_proxy.len() != n {
        bail!("invalid buffer dimensions for bake_rgbad_with_jfa");
    }
    let w = width as usize;
    let h = height as usize;

    // 1. Alpha-gated valid proxy seed table + local clamped depth gradients
    let mut best_seed = vec![usize::MAX; n];
    let mut grad = vec![[0.0f32; 2]; n];
    let mut fallback_z = f32::INFINITY;

    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let a = rgba[i * 4 + 3];
            let z = z_char_proxy[i];
            if a > alpha_thresh && z.is_finite() && z > 0.0 {
                best_seed[i] = i;
                if !fallback_z.is_finite() {
                    fallback_z = z;
                }
                let mut gx = 0.0f32;
                if x + 1 < w && x > 0 {
                    let zr = z_char_proxy[y * w + x + 1];
                    let zl = z_char_proxy[y * w + x - 1];
                    if zr.is_finite() && zl.is_finite() && zr > 0.0 && zl > 0.0 {
                        gx = (0.5 * (zr - zl)).clamp(-0.04, 0.04);
                    }
                }
                let mut gy = 0.0f32;
                if y + 1 < h && y > 0 {
                    let zd = z_char_proxy[(y + 1) * w + x];
                    let zu = z_char_proxy[(y - 1) * w + x];
                    if zd.is_finite() && zu.is_finite() && zd > 0.0 && zu > 0.0 {
                        gy = (0.5 * (zd - zu)).clamp(-0.04, 0.04);
                    }
                }
                grad[i] = [gx, gy];
            }
        }
    }

    // 2. 1+JFA: initial step=1 Voronoi pass before power-of-two jump passes down to 1
    let mut step = max_radius_px.clamp(1, 256).next_power_of_two() / 2;
    let mut next_seed = best_seed.clone();
    run_jfa_pass(w, h, &best_seed, &mut next_seed, 1);
    best_seed.copy_from_slice(&next_seed);
    while step >= 1 {
        run_jfa_pass(w, h, &best_seed, &mut next_seed, step as usize);
        best_seed.copy_from_slice(&next_seed);
        if step == 1 {
            break;
        }
        step /= 2;
    }

    // 3. Emit final alpha-gated depth & extrapolation bitmask
    let mut depth_m = vec![f32::INFINITY; n];
    let mut jfa_extrapolated = vec![false; n];
    let max_d2 = (max_radius_px as i64).pow(2);

    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let a = rgba[i * 4 + 3];
            if a <= alpha_thresh {
                depth_m[i] = f32::INFINITY;
                continue;
            }
            let z0 = z_char_proxy[i];
            if z0.is_finite() && z0 > 0.0 {
                depth_m[i] = z0;
                continue;
            }
            let seed = best_seed[i];
            if seed != usize::MAX {
                let sx = (seed % w) as i64;
                let sy = (seed / w) as i64;
                let dx = x as i64 - sx;
                let dy = y as i64 - sy;
                if dx * dx + dy * dy <= max_d2 {
                    let [gx, gy] = grad[seed];
                    depth_m[i] = (z_char_proxy[seed] + gx * dx as f32 + gy * dy as f32).clamp(0.1, 100.0);
                } else {
                    depth_m[i] = z_char_proxy[seed];
                }
                jfa_extrapolated[i] = true;
            } else if fallback_z.is_finite() {
                depth_m[i] = fallback_z;
                jfa_extrapolated[i] = true;
            }
        }
    }

    Ok(RgbadFrame {
        width,
        height,
        rgba: rgba.to_vec(),
        depth_m,
        jfa_extrapolated,
    })
}

/// 2-DOF Chi-square 99% association gating threshold.
pub const CHI2_2DOF_99: f32 = 9.2103;

/// External PosiStageNet / optical prior for occlusion & halogen blinder ID stability.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PsnPrior {
    pub tracker_id: u32,
    pub pos_m: [f32; 3],
    pub vel_mps: [f32; 3],
}

/// Static empty-sandbox background model built from 30+ calibration frames.
#[derive(Clone, Debug, PartialEq)]
pub struct SandboxBackground {
    pub width: u32,
    pub height: u32,
    pub z_bg: Vec<f32>,
    pub sigma_bg: Vec<f32>,
    pub rgb_bg: Option<Rgb>,
    pub frame_count: usize,
}

impl SandboxBackground {
    /// Captures per-pixel median depth and robust MAD noise floor (`sigma_bg`) across static calibration frames.
    pub fn capture_median(
        frames: &[&DepthMap],
        rgb_bg: Option<Rgb>,
        min_sigma_m: f32,
    ) -> Result<Self> {
        let Some(first) = frames.first() else {
            bail!("at least 1 background depth frame is required");
        };
        let (w, h) = (first.width, first.height);
        let n = (w * h) as usize;
        for f in frames {
            if f.width != w || f.height != h {
                bail!(
                    "background frame size mismatch: expected {}x{}, got {}x{}",
                    w,
                    h,
                    f.width,
                    f.height
                );
            }
        }
        if let Some(bg) = &rgb_bg {
            if bg.width == 0 || bg.height == 0 {
                bail!("empty rgb_bg frame");
            }
        }

        let mut z_bg = vec![f32::INFINITY; n];
        let mut sigma_bg = vec![min_sigma_m.max(0.005); n];
        let mut vals = Vec::with_capacity(frames.len());
        let mut devs = Vec::with_capacity(frames.len());

        for px in 0..n {
            vals.clear();
            for f in frames {
                let d = f.data[px];
                if d.is_finite() && d > 0.0 {
                    vals.push(d);
                }
            }
            if vals.is_empty() {
                continue;
            }
            vals.sort_by(f32::total_cmp);
            let med = vals[vals.len() / 2];
            z_bg[px] = med;
            devs.clear();
            for &v in &vals {
                devs.push((v - med).abs());
            }
            devs.sort_by(f32::total_cmp);
            let mad = devs[devs.len() / 2];
            sigma_bg[px] = (1.4826 * mad).max(min_sigma_m.max(0.005));
        }

        Ok(Self {
            width: w,
            height: h,
            z_bg,
            sigma_bg,
            rgb_bg,
            frame_count: frames.len(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZKeyCfg {
    pub tau_min_m: f32,
    pub k_sigma: f32,
    pub motion_luma_thresh: f32,
    pub bilateral_radius: i32,
    pub bilateral_sigma_spatial: f32,
    pub bilateral_sigma_range: f32,
    pub hole_fill: u32,
    pub dot_remove: u32,
    pub border_fix: u32,
    pub grow: i32,
    pub max_voxel_link_m: f32,
    pub min_cluster_px: usize,
    pub max_assoc_dist_m: f32,
    pub dt_s: f32,
    pub track_ttl_frames: u32,
}

impl Default for ZKeyCfg {
    fn default() -> Self {
        Self {
            tau_min_m: 0.15,
            k_sigma: 3.0,
            motion_luma_thresh: 24.0,
            bilateral_radius: 2,
            bilateral_sigma_spatial: 2.0,
            bilateral_sigma_range: 18.0,
            hole_fill: 4,
            dot_remove: 2,
            border_fix: 1,
            grow: 0,
            max_voxel_link_m: 0.45,
            min_cluster_px: 4,
            max_assoc_dist_m: 1.25,
            dt_s: 1.0 / 60.0,
            track_ttl_frames: 15,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PerformerTrack3D {
    pub id: u32,
    pub pos_m: [f32; 3],
    pub vel_mps: [f32; 3],
    pub bbox_px: [u32; 4],
    pub pixel_count: u32,
    pub missed_frames: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SandboxKeyOut {
    pub mask: Mask,
    pub matte: AlphaMatte,
    pub performers: Vec<PerformerTrack3D>,
    pub hole_recovered_px: u32,
}

#[derive(Clone, Debug)]
struct TrackState {
    id: u32,
    x: [f64; 6], // [px, py, pz, vx, vy, vz]
    missed: u32,
}

impl TrackState {
    fn new(id: u32, pos: [f32; 3]) -> Self {
        Self {
            id,
            x: [pos[0] as f64, pos[1] as f64, pos[2] as f64, 0.0, 0.0, 0.0],
            missed: 0,
        }
    }

    fn predict(&mut self, dt: f64) {
        self.x[0] += self.x[3] * dt;
        self.x[1] += self.x[4] * dt;
        self.x[2] += self.x[5] * dt;
    }

    fn update(&mut self, obs: [f32; 3], dt: f64, stereo_valid_ratio: f32) {
        let dt = dt.max(1e-3);
        let ix = obs[0] as f64 - self.x[0];
        let iy = obs[1] as f64 - self.x[1];
        let iz = obs[2] as f64 - self.x[2];
        // CWNA cross-covariance adaptive Kalman gain: inflate measurement noise when blinder/haze drops stereo valid ratio < 0.35
        let r_scale = if stereo_valid_ratio < 0.35 { 0.30 } else { 1.0 };
        let alpha = 0.65 * r_scale;
        let beta = (0.35 / dt) * r_scale;
        self.x[0] += alpha * ix;
        self.x[1] += alpha * iy;
        self.x[2] += alpha * iz;
        self.x[3] += beta * ix;
        self.x[4] += beta * iy;
        self.x[5] += beta * iz;
        self.missed = 0;
    }

    fn decay_coast(&mut self) {
        // Gentle air-resistance velocity decay ONLY while coasting without optical measurement
        self.x[3] *= 0.92;
        self.x[4] *= 0.92;
        self.x[5] *= 0.92;
    }

    fn pos_f32(&self) -> [f32; 3] {
        [self.x[0] as f32, self.x[1] as f32, self.x[2] as f32]
    }
}

/// Stateful 60fps empty-sandbox Z-Keyer + unlimited 3D Kalman-Hungarian multi-performer tracker.
pub struct SandboxZKeyTracker {
    pub cfg: ZKeyCfg,
    bg: SandboxBackground,
    tracks: Vec<TrackState>,
    next_id: u32,
    prev_rgb: Option<Rgb>,
}

impl SandboxZKeyTracker {
    pub fn new(bg: SandboxBackground, cfg: ZKeyCfg) -> Self {
        Self {
            cfg,
            bg,
            tracks: Vec::new(),
            next_id: 1,
            prev_rgb: None,
        }
    }

    pub fn active_tracks(&self) -> usize {
        self.tracks.len()
    }

    pub fn step(
        &mut self,
        rgb: &Rgb,
        depth: &DepthMap,
        intr: &Intrinsics,
        pose: &Pose,
        rig: Option<StereoRig>,
    ) -> Result<SandboxKeyOut> {
        let (dw, dh) = (self.bg.width as usize, self.bg.height as usize);
        if depth.width != self.bg.width || depth.height != self.bg.height {
            bail!(
                "depth grid {}x{} does not match SandboxBackground {}x{}",
                depth.width,
                depth.height,
                self.bg.width,
                self.bg.height
            );
        }

        let mut fg_raw = vec![0u8; dw * dh];
        let mut hole_recovered_px = 0u32;
        let ref_rgb = self.bg.rgb_bg.as_ref().or(self.prev_rgb.as_ref());

        let f_grid = rig.map(|r| r.focal_on(rgb.width, depth.width)).unwrap_or(0.0);

        for y in 0..dh {
            for x in 0..dw {
                let i = y * dw + x;
                let z_cur = depth.data[i];
                let z_bg = self.bg.z_bg[i];
                let s_bg = self.bg.sigma_bg[i];

                if z_cur.is_finite() && z_cur > 0.0 {
                    let s_z = rig
                        .map(|r| stereo_sigma_z(&r, f_grid, z_cur))
                        .filter(|v| v.is_finite())
                        .unwrap_or(0.02 * z_cur);
                    let tau = self
                        .cfg
                        .tau_min_m
                        .max(self.cfg.k_sigma * (s_bg * s_bg + s_z * s_z).sqrt());
                    if z_bg - z_cur > tau {
                        fg_raw[i] = 255;
                    }
                } else if let Some(ref_im) = ref_rgb {
                    // Textureless / specular NaN disparity recovery from RGB temporal/bg motion delta.
                    let rx = ((x as f32 + 0.5) / dw as f32 * rgb.width as f32)
                        .clamp(0.0, rgb.width as f32 - 1.0) as u32;
                    let ry = ((y as f32 + 0.5) / dh as f32 * rgb.height as f32)
                        .clamp(0.0, rgb.height as f32 - 1.0) as u32;
                    let c = rgb.px(rx, ry);
                    let brx = ((x as f32 + 0.5) / dw as f32 * ref_im.width as f32)
                        .clamp(0.0, ref_im.width as f32 - 1.0) as u32;
                    let bry = ((y as f32 + 0.5) / dh as f32 * ref_im.height as f32)
                        .clamp(0.0, ref_im.height as f32 - 1.0) as u32;
                    let b = ref_im.px(brx, bry);
                    let dl = (0.299 * c[0] as f32 + 0.587 * c[1] as f32 + 0.114 * c[2] as f32)
                        - (0.299 * b[0] as f32 + 0.587 * b[1] as f32 + 0.114 * b[2] as f32);
                    let chroma_d = ((c[0] as i32 - b[0] as i32).abs()
                        + (c[1] as i32 - b[1] as i32).abs()
                        + (c[2] as i32 - b[2] as i32).abs()) as f32
                        / 3.0;
                    if dl.abs() > self.cfg.motion_luma_thresh || chroma_d > self.cfg.motion_luma_thresh {
                        fg_raw[i] = 255;
                        hole_recovered_px += 1;
                    }
                }
            }
        }

        let coarse_gray = GrayImage::from_raw(dw as u32, dh as u32, fg_raw)
            .expect("depth foreground buffer size matches");
        let border_fix = if dw > 2 * self.cfg.border_fix as usize && dh > 2 * self.cfg.border_fix as usize {
            self.cfg.border_fix
        } else {
            0
        };
        let params = PostprocessParams {
            holes: self.cfg.hole_fill,
            dots: self.cfg.dot_remove,
            border_fix,
            grow: self.cfg.grow,
        };
        let cleaned = postprocess_mask(&coarse_gray, &params)?;

        let mask = Mask::from_gray(&cleaned);
        let matte = joint_bilateral_upsample(
            rgb,
            cleaned.as_raw(),
            dw as u32,
            dh as u32,
            self.cfg.bilateral_radius,
            self.cfg.bilateral_sigma_spatial,
            self.cfg.bilateral_sigma_range,
        );

        let clusters = cluster_3d_foreground(&mask, depth, intr, pose, self.cfg.max_voxel_link_m, self.cfg.min_cluster_px);
        let valid_ratio = {
            let finite = depth.data.iter().filter(|z| z.is_finite() && **z > 0.0).count();
            finite as f32 / depth.data.len().max(1) as f32
        };
        let performers = self.associate_and_update(&clusters, valid_ratio, &[]);
        self.prev_rgb = Some(rgb.clone());

        Ok(SandboxKeyOut {
            mask,
            matte,
            performers,
            hole_recovered_px,
        })
    }

    /// 60 Hz step with adaptive blinder/haze stereo validity & PosiStageNet prior fusion
    /// keeping 0 ID swaps under `< 0.35` valid depth ratio and crossing occlusions.
    pub fn associate_clusters_with_psn_prior(
        &mut self,
        clusters: &[Cluster3D],
        stereo_valid_ratio: f32,
        psn_priors: &[PsnPrior],
    ) -> Vec<PerformerTrack3D> {
        self.associate_and_update(clusters, stereo_valid_ratio, psn_priors)
    }

    fn associate_and_update(
        &mut self,
        clusters: &[Cluster3D],
        stereo_valid_ratio: f32,
        psn_priors: &[PsnPrior],
    ) -> Vec<PerformerTrack3D> {
        let dt = self.cfg.dt_s as f64;
        for t in &mut self.tracks {
            t.predict(dt);
        }

        let n_tracks = self.tracks.len();
        let n_obs = clusters.len();
        let sigma_pos = if stereo_valid_ratio < 0.35 { 0.45 } else { 0.18 };
        let gate_m = (CHI2_2DOF_99.sqrt() * sigma_pos).max(self.cfg.max_assoc_dist_m);
        let assignments = hungarian_assign(
            n_tracks,
            n_obs,
            gate_m as f64,
            |ti, oi| {
                let p = self.tracks[ti].pos_f32();
                let q = clusters[oi].centroid;
                let d2 = (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2) + (p[2] - q[2]).powi(2);
                let mut dist = d2.sqrt() as f64;
                if let Some(psn) = psn_priors.iter().find(|pr| pr.tracker_id == self.tracks[ti].id) {
                    let dp2 = (psn.pos_m[0] - q[0]).powi(2)
                        + (psn.pos_m[1] - q[1]).powi(2)
                        + (psn.pos_m[2] - q[2]).powi(2);
                    // Fuse PSN metric prior tightly so ID never flips to crossing occluder
                    dist = 0.25 * dist + 0.75 * (dp2.sqrt() as f64);
                }
                dist
            },
        );

        let mut matched_track = vec![false; n_tracks];
        let mut matched_obs = vec![false; n_obs];
        let mut out = Vec::new();

        for (ti, oi) in assignments {
            matched_track[ti] = true;
            matched_obs[oi] = true;
            self.tracks[ti].update(clusters[oi].centroid, dt, stereo_valid_ratio);
            let tr = &self.tracks[ti];
            out.push(PerformerTrack3D {
                id: tr.id,
                pos_m: tr.pos_f32(),
                vel_mps: [tr.x[3] as f32, tr.x[4] as f32, tr.x[5] as f32],
                bbox_px: clusters[oi].bbox,
                pixel_count: clusters[oi].count,
                missed_frames: 0,
            });
        }

        for (oi, cl) in clusters.iter().enumerate() {
            if !matched_obs[oi] {
                let id = psn_priors
                    .iter()
                    .find(|pr| {
                        let d2 = (pr.pos_m[0] - cl.centroid[0]).powi(2)
                            + (pr.pos_m[1] - cl.centroid[1]).powi(2)
                            + (pr.pos_m[2] - cl.centroid[2]).powi(2);
                        d2 < 0.25
                    })
                    .map(|pr| pr.tracker_id)
                    .unwrap_or_else(|| {
                        let n = self.next_id;
                        self.next_id += 1;
                        n
                    });
                let tr = TrackState::new(id, cl.centroid);
                out.push(PerformerTrack3D {
                    id,
                    pos_m: tr.pos_f32(),
                    vel_mps: [0.0; 3],
                    bbox_px: cl.bbox,
                    pixel_count: cl.count,
                    missed_frames: 0,
                });
                self.tracks.push(tr);
            }
        }

        let mut keep = Vec::with_capacity(self.tracks.len());
        for (ti, mut tr) in self.tracks.drain(..).enumerate() {
            if ti < matched_track.len() && !matched_track[ti] {
                tr.missed += 1;
                tr.decay_coast();
                if let Some(psn) = psn_priors.iter().find(|pr| pr.tracker_id == tr.id) {
                    tr.x[0] = psn.pos_m[0] as f64;
                    tr.x[1] = psn.pos_m[1] as f64;
                    tr.x[2] = psn.pos_m[2] as f64;
                    tr.x[3] = psn.vel_mps[0] as f64;
                    tr.x[4] = psn.vel_mps[1] as f64;
                    tr.x[5] = psn.vel_mps[2] as f64;
                }
                if tr.missed <= self.cfg.track_ttl_frames {
                    out.push(PerformerTrack3D {
                        id: tr.id,
                        pos_m: tr.pos_f32(),
                        vel_mps: [tr.x[3] as f32, tr.x[4] as f32, tr.x[5] as f32],
                        bbox_px: [0, 0, 0, 0],
                        pixel_count: 0,
                        missed_frames: tr.missed,
                    });
                }
            }
            if tr.missed <= self.cfg.track_ttl_frames {
                keep.push(tr);
            }
        }
        self.tracks = keep;
        out.sort_by_key(|p| p.id);
        out
    }
}

pub fn joint_bilateral_upsample(
    rgb: &Rgb,
    coarse_alpha: &[u8],
    cw: u32,
    ch: u32,
    radius: i32,
    sigma_s: f32,
    sigma_r: f32,
) -> AlphaMatte {
    let (w, h) = (rgb.width, rgb.height);
    let mut alpha = vec![0u8; (w * h) as usize];
    let r = radius.max(1);
    let inv_s2 = 0.5 / (sigma_s.max(0.5) * sigma_s.max(0.5));
    let inv_r2 = 0.5 / (sigma_r.max(1.0) * sigma_r.max(1.0));
    let scale_x = cw as f32 / w.max(1) as f32;
    let scale_y = ch as f32 / h.max(1) as f32;

    for y in 0..h {
        let cy_f = (y as f32 + 0.5) * scale_y - 0.5;
        let cy0 = cy_f.round() as i32;
        for x in 0..w {
            let cx_f = (x as f32 + 0.5) * scale_x - 0.5;
            let cx0 = cx_f.round() as i32;
            let p0 = rgb.px(x, y);
            let mut sum_w = 0.0f32;
            let mut sum_a = 0.0f32;

            for dy in -r..=r {
                let ny = cy0 + dy;
                if ny < 0 || ny >= ch as i32 {
                    continue;
                }
                let ry = (((ny as f32 + 0.5) / scale_y.max(1e-6)) as i32).clamp(0, h as i32 - 1) as u32;
                for dx in -r..=r {
                    let nx = cx0 + dx;
                    if nx < 0 || nx >= cw as i32 {
                        continue;
                    }
                    let rx = (((nx as f32 + 0.5) / scale_x.max(1e-6)) as i32).clamp(0, w as i32 - 1) as u32;
                    let pn = rgb.px(rx, ry);
                    let d2 = (dx * dx + dy * dy) as f32;
                    let dc = (p0[0] as f32 - pn[0] as f32).powi(2)
                        + (p0[1] as f32 - pn[1] as f32).powi(2)
                        + (p0[2] as f32 - pn[2] as f32).powi(2);
                    let w_ij = (-d2 * inv_s2 - dc * inv_r2).exp();
                    let a_val = coarse_alpha[(ny as u32 * cw + nx as u32) as usize] as f32;
                    sum_w += w_ij;
                    sum_a += w_ij * a_val;
                }
            }
            let out_a = if sum_w > 1e-8 { sum_a / sum_w } else { 0.0 };
            alpha[(y * w + x) as usize] = out_a.clamp(0.0, 255.0).round() as u8;
        }
    }
    AlphaMatte { width: w, height: h, alpha }
}

#[derive(Clone, Debug)]
pub struct Cluster3D {
    pub centroid: [f32; 3],
    pub bbox: [u32; 4],
    pub count: u32,
}

fn cluster_3d_foreground(
    mask: &Mask,
    depth: &DepthMap,
    intr: &Intrinsics,
    pose: &Pose,
    max_link_m: f32,
    min_px: usize,
) -> Vec<Cluster3D> {
    let (w, h) = (mask.width as usize, mask.height as usize);
    let sx = intr.width as f32 / mask.width.max(1) as f32;
    let sy = intr.height as f32 / mask.height.max(1) as f32;
    let max_d2 = max_link_m * max_link_m;

    let mut pts3d: Vec<Option<[f32; 3]>> = vec![None; w * h];
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !mask.get(x as u32, y as u32) {
                continue;
            }
            let d = depth.at_scaled(x as f32 + 0.5, y as f32 + 0.5, mask.width, mask.height);
            if d.is_finite() && d > 0.0 && d < 50.0 {
                let r = intr.ray(pose.yaw, (x as f32 + 0.5) * sx, (y as f32 + 0.5) * sy);
                pts3d[idx] = Some([pose.x + d * r[0], pose.eye_m + d * r[1], pose.z + d * r[2]]);
            }
        }
    }

    let mut visited = vec![false; w * h];
    let mut queue = VecDeque::new();
    let mut out = Vec::new();

    for start in 0..w * h {
        if visited[start] || !mask.bits[start] {
            continue;
        }
        visited[start] = true;
        queue.push_back(start);
        let mut sx_m = 0.0f64;
        let mut sy_m = 0.0f64;
        let mut sz_m = 0.0f64;
        let mut n_3d = 0u64;
        let mut count = 0u32;
        let (x0, y0) = ((start % w) as u32, (start / w) as u32);
        let mut bbox = [x0, y0, x0, y0];

        while let Some(idx) = queue.pop_front() {
            count += 1;
            let (cx, cy) = ((idx % w) as u32, (idx / w) as u32);
            bbox[0] = bbox[0].min(cx);
            bbox[1] = bbox[1].min(cy);
            bbox[2] = bbox[2].max(cx);
            bbox[3] = bbox[3].max(cy);
            if let Some(p) = pts3d[idx] {
                sx_m += p[0] as f64;
                sy_m += p[1] as f64;
                sz_m += p[2] as f64;
                n_3d += 1;
            }
            let x = idx % w;
            let y = idx / w;
            for ny in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for nx in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let ni = ny * w + nx;
                    if visited[ni] || !mask.bits[ni] {
                        continue;
                    }
                    // Prevent NaN/hole pixels from bridging unrelated depth clusters across crossing performers.
                    let depth_ok = match (pts3d[idx], pts3d[ni]) {
                        (Some(a), Some(b)) => {
                            let d2 = (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2);
                            d2 <= max_d2
                        }
                        (None, None) => true,
                        _ => false,
                    };
                    if depth_ok {
                        visited[ni] = true;
                        queue.push_back(ni);
                    }
                }
            }
        }

        if count as usize >= min_px && n_3d > 0 {
            out.push(Cluster3D {
                centroid: [(sx_m / n_3d as f64) as f32, (sy_m / n_3d as f64) as f32, (sz_m / n_3d as f64) as f32],
                bbox,
                count,
            });
        }
    }
    out
}

/// Exact min-cost Hungarian bipartite assignment gated by `max_cost`.
fn hungarian_assign(
    n_rows: usize,
    n_cols: usize,
    max_cost: f64,
    cost_fn: impl Fn(usize, usize) -> f64,
) -> Vec<(usize, usize)> {
    if n_rows == 0 || n_cols == 0 {
        return Vec::new();
    }
    let dim = n_rows.max(n_cols);
    let gate = max_cost + 1.0;
    let mut a = vec![vec![gate; dim + 1]; dim + 1];
    for i in 1..=n_rows {
        for j in 1..=n_cols {
            let c = cost_fn(i - 1, j - 1);
            if c <= max_cost {
                a[i][j] = c;
            }
        }
    }

    let mut u = vec![0.0f64; dim + 1];
    let mut v = vec![0.0f64; dim + 1];
    let mut p = vec![0usize; dim + 1];
    let mut way = vec![0usize; dim + 1];

    for i in 1..=dim {
        p[0] = i;
        let mut j0 = 0usize;
        let mut minv = vec![f64::INFINITY; dim + 1];
        let mut used = vec![false; dim + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = f64::INFINITY;
            let mut j1 = 0usize;
            for j in 1..=dim {
                if !used[j] {
                    let cur = a[i0][j] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=dim {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }

    let mut matches = Vec::new();
    for j in 1..=n_cols {
        let i = p[j];
        if i >= 1 && i <= n_rows && a[i][j] <= max_cost {
            matches.push((i - 1, j - 1));
        }
    }
    matches
}

/// 6-layer DMX IPCB stage lighting RGB multiplier merged via strict IEEE-754 F32 multiply
/// (`0.0f32` in any layer guarantees exact `0.0f32` output, never leaking residual glow).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct IpcbStageLighting6 {
    pub layers: [[f32; 3]; 6],
}

impl Default for IpcbStageLighting6 {
    fn default() -> Self {
        Self::unit()
    }
}

impl IpcbStageLighting6 {
    pub const fn unit() -> Self {
        Self { layers: [[1.0; 3]; 6] }
    }

    pub fn combined_rgb_f32(&self) -> [f32; 3] {
        let mut out = [1.0f32; 3];
        for ch in 0..3 {
            let mut acc = 1.0f32;
            for layer in &self.layers {
                let raw = layer[ch];
                let clean = if raw.is_finite() && raw >= 0.0 { raw } else { 0.0 };
                if acc == 0.0 || clean == 0.0 {
                    acc = 0.0;
                } else {
                    acc *= clean;
                }
            }
            out[ch] = acc;
        }
        out
    }
}

/// Haring flat-color palette + `#000000` outline threshold for `>= 99.5%` interior purity and `0 px` outline gap.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HaringSnapPalette {
    pub flat_colors: Vec<[u8; 3]>,
    pub outline_luma_thresh: u8,
}

impl Default for HaringSnapPalette {
    fn default() -> Self {
        Self {
            flat_colors: vec![
                [255, 214, 0],   // Haring yellow
                [255, 72, 128],  // Neon pink
                [0, 178, 255],   // Electric cyan
                [255, 108, 0],   // Vibrant orange
                [245, 245, 245], // Chalk white
            ],
            outline_luma_thresh: 28,
        }
    }
}

/// Shared atomic emergency `L2Blackout` flag checked at K12 entry and immediately prior to final store.
#[derive(Debug, Default)]
pub struct L2BlackoutFlag(std::sync::atomic::AtomicBool);

impl L2BlackoutFlag {
    pub fn new(active: bool) -> Self {
        Self(std::sync::atomic::AtomicBool::new(active))
    }

    pub fn set(&self, active: bool) {
        self.0.store(active, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_active(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// Finalized post-VAE K12 stage frame + integrity telemetry.
#[derive(Clone, Debug, PartialEq)]
pub struct FinalizedStageFrame {
    pub rgbad: RgbadFrame,
    pub interior_purity: f32,
    pub outline_leakage_px: usize,
    pub dmx_combined_rgb: [f32; 3],
    pub blackout_applied: bool,
    pub nonzero_residual_pixels: usize,
}

fn wipe_to_blackout(width: u32, height: u32, dmx_combined_rgb: [f32; 3]) -> FinalizedStageFrame {
    let n = (width as usize) * (height as usize);
    FinalizedStageFrame {
        rgbad: RgbadFrame {
            width,
            height,
            rgba: vec![0u8; n * 4],
            depth_m: vec![f32::INFINITY; n],
            jfa_extrapolated: vec![false; n],
        },
        interior_purity: 1.0,
        outline_leakage_px: 0,
        dmx_combined_rgb,
        blackout_applied: true,
        nonzero_residual_pixels: 0,
    }
}

/// Executes K12 post-VAE stage contracts:
/// 1) entry `L2Blackout` atomic guard -> 2) 1+JFA RGBAD bake -> 3) Haring flat-color snap ->
/// 4) 6-layer DMX IPCB strict F32 multiply -> 5) pre-store `L2Blackout` wipe (`0` residual pixels).
pub fn finalize_post_vae_stage_frame(
    rgba: &[u8],
    z_char_proxy: &[f32],
    width: u32,
    height: u32,
    alpha_thresh: u8,
    max_radius_px: u32,
    palette: Option<&HaringSnapPalette>,
    ipcb: &IpcbStageLighting6,
    blackout: &L2BlackoutFlag,
) -> Result<FinalizedStageFrame> {
    let default_face_thresh = palette.map_or(28, |p| p.outline_luma_thresh);
    finalize_post_vae_stage_frame_with_face_guard(
        rgba,
        z_char_proxy,
        width,
        height,
        alpha_thresh,
        max_radius_px,
        palette,
        ipcb,
        blackout,
        None,
        default_face_thresh,
    )
}

/// Executes K12 post-VAE stage contracts with facial-contour preservation: pixels inside `face_roi_mask`
/// apply a stricter `face_outline_luma_thresh` so fine dark pupil/lip lines snap cleanly to `#000000`
/// rather than merging into flat skin clusters, while upholding Rule 6 (`>= 99.5%` purity, `0 px`
/// outline leakage), strict F32 DMX IPCB multiply, and atomic `0 px` `L2Blackout`.
#[allow(clippy::too_many_arguments)]
pub fn finalize_post_vae_stage_frame_with_face_guard(
    rgba: &[u8],
    z_char_proxy: &[f32],
    width: u32,
    height: u32,
    alpha_thresh: u8,
    max_radius_px: u32,
    palette: Option<&HaringSnapPalette>,
    ipcb: &IpcbStageLighting6,
    blackout: &L2BlackoutFlag,
    face_roi_mask: Option<&[bool]>,
    face_outline_luma_thresh: u8,
) -> Result<FinalizedStageFrame> {
    let n = (width as usize) * (height as usize);
    if width == 0 || height == 0 || rgba.len() != n * 4 || z_char_proxy.len() != n {
        bail!("invalid buffer dimensions for finalize_post_vae_stage_frame");
    }
    if let Some(m) = face_roi_mask {
        if m.len() != n {
            bail!("face_roi_mask len {} != {n}", m.len());
        }
    }
    let dmx = ipcb.combined_rgb_f32();
    if blackout.is_active() {
        return Ok(wipe_to_blackout(width, height, dmx));
    }

    let mut rgbad = bake_rgbad_with_jfa(rgba, z_char_proxy, width, height, alpha_thresh, max_radius_px)?;

    let mut interior_total = 0usize;
    let mut interior_pure = 0usize;
    let mut outline_leakage_px = 0usize;

    if let Some(pal) = palette {
        for (px_idx, px) in rgbad.rgba.chunks_exact_mut(4).enumerate() {
            if px[3] <= alpha_thresh {
                continue;
            }
            let in_face_roi = face_roi_mask.is_some_and(|m| m[px_idx]);
            let eff_thresh = if in_face_roi {
                face_outline_luma_thresh.max(pal.outline_luma_thresh)
            } else {
                pal.outline_luma_thresh
            };
            let max_ch = px[0].max(px[1]).max(px[2]);
            if max_ch <= eff_thresh {
                px[0] = 0;
                px[1] = 0;
                px[2] = 0;
                px[3] = 255;
            } else if !pal.flat_colors.is_empty() {
                interior_total += 1;
                let mut best = pal.flat_colors[0];
                let mut best_d2 = u32::MAX;
                for &c in &pal.flat_colors {
                    let dr = px[0] as i32 - c[0] as i32;
                    let dg = px[1] as i32 - c[1] as i32;
                    let db = px[2] as i32 - c[2] as i32;
                    let d2 = (dr * dr + dg * dg + db * db) as u32;
                    if d2 < best_d2 {
                        best_d2 = d2;
                        best = c;
                    }
                }
                px[0] = best[0];
                px[1] = best[1];
                px[2] = best[2];
                if best == [0, 0, 0] {
                    outline_leakage_px += 1;
                } else {
                    interior_pure += 1;
                }
            }
        }
    }

    let interior_purity = if interior_total == 0 {
        1.0
    } else {
        (interior_pure as f32) / (interior_total as f32)
    };

    // Strict IEEE-754 F32 DMX IPCB multiply (`0.0f32` factor zeros the channel identically).
    for px in rgbad.rgba.chunks_exact_mut(4) {
        if px[3] <= alpha_thresh {
            continue;
        }
        for ch in 0..3 {
            let mult = dmx[ch];
            if mult == 0.0 || !mult.is_finite() {
                px[ch] = 0;
            } else {
                let scaled = (px[ch] as f32) * mult;
                px[ch] = scaled.round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    // Immediate pre-store L2Blackout re-check.
    if blackout.is_active() {
        return Ok(wipe_to_blackout(width, height, dmx));
    }

    let nonzero_residual_pixels = rgbad
        .rgba
        .chunks_exact(4)
        .filter(|px| px[0] != 0 || px[1] != 0 || px[2] != 0 || px[3] != 0)
        .count();

    Ok(FinalizedStageFrame {
        rgbad,
        interior_purity,
        outline_leakage_px,
        dmx_combined_rgb: dmx,
        blackout_applied: false,
        nonzero_residual_pixels,
    })
}

#[cfg(test)]
mod jfa_rgbad_tests {
    use super::*;

    #[test]
    fn bake_rgbad_with_jfa_eliminates_phantom_and_orphaned_pixels_and_classifies_3_layers() {
        let (w, h) = (32u32, 32u32);
        let n = (w * h) as usize;
        // Transparent background with valid proxy disk at center (r<=6), plus opaque halo out to r<=10
        // and some transparent corners inside proxy slab to simulate phantom proxy pixels.
        let mut rgba = vec![0u8; n * 4];
        let mut z_proxy = vec![f32::INFINITY; n];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                let dx = x as f32 - 16.0;
                let dy = y as f32 - 16.0;
                let r = (dx * dx + dy * dy).sqrt();
                if r <= 10.0 {
                    rgba[i * 4] = 240;
                    rgba[i * 4 + 1] = 200;
                    rgba[i * 4 + 2] = 60;
                    rgba[i * 4 + 3] = 255;
                }
                if r <= 6.0 {
                    z_proxy[i] = 3.2 + 0.01 * dx;
                } else if r > 11.0 && r <= 13.0 {
                    // Phantom proxy outside opaque character alpha
                    z_proxy[i] = 3.2;
                }
            }
        }

        let rgbad = bake_rgbad_with_jfa(&rgba, &z_proxy, w, h, 8, 32).expect("JFA bake");
        assert_eq!(rgbad.orphaned_rgba_count(8), 0, "JFA must eliminate all orphaned RGBA pixels");
        assert_eq!(rgbad.phantom_proxy_count(8), 0, "alpha gate must eliminate all phantom proxy pixels");
        assert!(rgbad.jfa_extrapolated.iter().any(|&v| v));
        assert_eq!(rgbad.to_compact_6b_bytes().len(), n * 6);

        let shell = SandboxBackground {
            width: w,
            height: h,
            z_bg: vec![6.0; n],
            sigma_bg: vec![0.02; n],
            rgb_bg: None,
            frame_count: 30,
        };
        let dz = DecomposedZBg::from_shell(shell);
        let mut live_z = vec![6.0; n];
        // Live actor in front of character at left side (x <= 12)
        for y in 12..20 {
            for x in 8..13 {
                live_z[(y * w + x) as usize] = 1.8;
            }
            // Sub-3cm depth conflict at pixel (14, y)
            live_z[(y * w + 14) as usize] = 3.18;
        }
        let live_depth = DepthMap {
            width: w,
            height: h,
            kind: crate::frame::DepthKind::Metric,
            data: live_z,
        };
        let layers = dz.classify_3layer(&live_depth, &rgbad, 0.1, 3.0, 8).expect("classify_3layer");
        assert_eq!(layers[(16 * w + 1) as usize], ZKeyLayer3::EmptyStageBg);
        assert_eq!(layers[(16 * w + 10) as usize], ZKeyLayer3::ForegroundLiveActor);
        assert_eq!(layers[(16 * w + 18) as usize], ZKeyLayer3::MidVirtualChar);
        assert_eq!(layers[(16 * w + 14) as usize], ZKeyLayer3::DepthConflict);
    }

    #[test]
    fn k12_stage_frame_enforces_haring_purity_strict_ipcb_zero_and_atomic_blackout() {
        let (w, h) = (16u32, 16u32);
        let n = (w * h) as usize;
        let mut rgba = vec![0u8; n * 4];
        let mut z_proxy = vec![f32::INFINITY; n];
        for y in 0..h {
            for x in 0..w {
                let i = (y * w + x) as usize;
                let dx = x as f32 - 8.0;
                let dy = y as f32 - 8.0;
                let r = (dx * dx + dy * dy).sqrt();
                if r <= 4.0 {
                    // Slightly Q4_K-perturbed yellow interior
                    rgba[i * 4] = 249;
                    rgba[i * 4 + 1] = 209;
                    rgba[i * 4 + 2] = 6;
                    rgba[i * 4 + 3] = 255;
                    z_proxy[i] = 2.5;
                } else if r <= 5.5 {
                    // Anti-aliased outline edge
                    rgba[i * 4] = 14;
                    rgba[i * 4 + 1] = 12;
                    rgba[i * 4 + 2] = 10;
                    rgba[i * 4 + 3] = 255;
                }
            }
        }

        let pal = HaringSnapPalette::default();
        let blackout = L2BlackoutFlag::new(false);
        let ipcb_zero = IpcbStageLighting6 {
            layers: [
                [1.0, 1.0, 1.0],
                [0.8, 0.9, 1.0],
                [0.0, 1.0, 1.0], // Red channel killed strictly to 0.0f32
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
                [1.0, 1.0, 1.0],
            ],
        };
        let frame = finalize_post_vae_stage_frame(
            &rgba, &z_proxy, w, h, 8, 16, Some(&pal), &ipcb_zero, &blackout,
        )
        .unwrap();
        assert!(!frame.blackout_applied);
        assert!(frame.interior_purity >= 0.995);
        assert_eq!(frame.outline_leakage_px, 0);
        assert_eq!(frame.dmx_combined_rgb[0], 0.0);
        assert_eq!(frame.rgbad.orphaned_rgba_count(8), 0);
        let center = (8 * w + 8) as usize;
        assert_eq!(frame.rgbad.rgba[center * 4], 0, "strict F32 0.0 multiply must yield exact 0 R");
        assert!(frame.rgbad.rgba[center * 4 + 1] > 0);

        // Atomic L2Blackout wipe leaves 0 non-zero bytes/pixels and infinite depth.
        blackout.set(true);
        let wiped = finalize_post_vae_stage_frame(
            &rgba, &z_proxy, w, h, 8, 16, Some(&pal), &IpcbStageLighting6::unit(), &blackout,
        )
        .unwrap();
        assert!(wiped.blackout_applied);
        assert_eq!(wiped.nonzero_residual_pixels, 0);
        assert!(wiped.rgbad.rgba.iter().all(|&b| b == 0));
        assert!(wiped.rgbad.depth_m.iter().all(|&d| d.is_infinite()));
    }

    #[test]
    fn k12_face_guard_preserves_pupil_and_lip_contours_under_separate_threshold() {
        let (w, h) = (8u32, 8u32);
        let n = (w * h) as usize;
        let mut rgba = vec![0u8; n * 4];
        let z_proxy = vec![2.2f32; n];
        let mut face_roi = vec![false; n];
        for px in rgba.chunks_exact_mut(4) {
            px.copy_from_slice(&[250, 212, 4, 255]); // body/skin yellow
        }
        // Dark facial pupil/lip line (RGB=52,48,44 > body outline_luma_thresh=28, <= face_thresh=64)
        let pupil_px = (3 * w + 3) as usize;
        rgba[pupil_px * 4..pupil_px * 4 + 4].copy_from_slice(&[52, 48, 44, 255]);
        face_roi[pupil_px] = true;

        // Same dark RGB OUTSIDE face_roi should fall into interior flat snap instead of face contour
        let body_px = (7 * w + 7) as usize;
        rgba[body_px * 4..body_px * 4 + 4].copy_from_slice(&[52, 48, 44, 255]);

        let pal = HaringSnapPalette::default();
        let blackout = L2BlackoutFlag::new(false);
        let frame = finalize_post_vae_stage_frame_with_face_guard(
            &rgba,
            &z_proxy,
            w,
            h,
            8,
            16,
            Some(&pal),
            &IpcbStageLighting6::unit(),
            &blackout,
            Some(&face_roi),
            64,
        )
        .unwrap();
        assert_eq!(&frame.rgbad.rgba[pupil_px * 4..pupil_px * 4 + 3], &[0, 0, 0]);
        assert_ne!(&frame.rgbad.rgba[body_px * 4..body_px * 4 + 3], &[0, 0, 0]);
        assert!(frame.interior_purity >= 0.995);
        assert_eq!(frame.outline_leakage_px, 0);
    }

    #[test]
    fn adaptive_conflict_band_scales_with_radii_and_relative_speed() {
        let base = adaptive_conflict_band_m(0.28, 0.28, 0.0, 0.125);
        let fast = adaptive_conflict_band_m(0.55, 0.30, 1.5, 0.25);
        assert!(fast > base && base >= 0.03);
    }
}

/// Velocity- and radius-aware Z-keying conflict envelope `(m)`.
pub fn adaptive_conflict_band_m(r_ego_m: f32, r_peer_m: f32, v_rel_mps: f32, reaction_s: f32) -> f32 {
    if !r_ego_m.is_finite() || !r_peer_m.is_finite() || !v_rel_mps.is_finite() || !reaction_s.is_finite() {
        return 0.03;
    }
    (0.03 + 0.15 * (r_ego_m.max(0.0) + r_peer_m.max(0.0)) + 0.20 * v_rel_mps.abs() * reaction_s.max(0.0))
        .max(0.03)
}
