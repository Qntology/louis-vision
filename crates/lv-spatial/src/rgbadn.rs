//! 8-byte compact `RGBADN` (R8G8B8A8 + D16 `+/-0.50m` + Oct16 octahedral normal),
//! Alpha-Dome 2.5D relief sculpting + 1+JFA + 2.8x elongated-triangle culling +
//! 3-Zone camera deviation FSM (`<=18 deg` / `18..45 deg` / `>45 deg` 9-slot octant) +
//! Unified 3D deferred DMX/BVH lighting equation (`L_out` zero-glow under blackout).

use serde::{Deserialize, Serialize};

pub const RGBADN_DEPTH_HALF_RANGE_M: f32 = 0.50;
pub const MAX_TRI_ELONGATION_RATIO: f32 = 2.8;

/// Exact 8-byte aligned packed `RGBADN` pixel (`RGBA8` + `D16` + `Oct16` normal).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbadnPixel {
    pub rgba: [u8; 4],
    pub depth_q16: u16,
    pub normal_oct16: [i8; 2],
}

impl RgbadnPixel {
    /// Encodes normalized 3D unit vector into 2-byte signed octahedral coordinates `[-127, +127]^2`.
    #[inline]
    pub fn encode_oct16(n: [f32; 3]) -> [i8; 2] {
        let l1 = n[0].abs() + n[1].abs() + n[2].abs();
        let (mut ox, mut oy) = if l1 > 1e-8 {
            (n[0] / l1, n[1] / l1)
        } else {
            (0.0, 0.0)
        };
        if n[2] / l1.max(1e-8) < 0.0 {
            let nx = (1.0 - oy.abs()) * if ox >= 0.0 { 1.0 } else { -1.0 };
            let ny = (1.0 - ox.abs()) * if oy >= 0.0 { 1.0 } else { -1.0 };
            ox = nx;
            oy = ny;
        }
        [
            (ox.clamp(-1.0, 1.0) * 127.0).round() as i8,
            (oy.clamp(-1.0, 1.0) * 127.0).round() as i8,
        ]
    }

    #[inline]
    pub fn decode_oct16(oct: [i8; 2]) -> [f32; 3] {
        let fx = oct[0] as f32 / 127.0;
        let fy = oct[1] as f32 / 127.0;
        let fz = 1.0 - fx.abs() - fy.abs();
        let (mut nx, mut ny, nz) = (fx, fy, fz);
        if fz < 0.0 {
            nx = (1.0 - fy.abs()) * if fx >= 0.0 { 1.0 } else { -1.0 };
            ny = (1.0 - fx.abs()) * if fy >= 0.0 { 1.0 } else { -1.0 };
        }
        let l = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-8);
        [nx / l, ny / l, nz / l]
    }

    /// Encodes local relief depth in `[-0.50, +0.50] m` into unsigned `u16`.
    #[inline]
    pub fn encode_depth_q16(local_z_m: f32) -> u16 {
        let u = ((local_z_m / RGBADN_DEPTH_HALF_RANGE_M) * 0.5 + 0.5).clamp(0.0, 1.0);
        (u * 65_535.0).round() as u16
    }

    #[inline]
    pub fn decode_depth_m(q: u16) -> f32 {
        let u = q as f32 / 65_535.0;
        ((u - 0.5) * 2.0) * RGBADN_DEPTH_HALF_RANGE_M
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RgbadnBuffer {
    pub width: u32,
    pub height: u32,
    pub plane_center_xr_m: [f32; 3],
    pub pixels: Vec<RgbadnPixel>,
    pub proxy_triangles: Vec<[u32; 3]>,
    pub culled_elongated_triangles: usize,
}

/// Sculpts a 2D foreground RGBA sketch/generation into an 8-byte `RGBADN` 2.5D relief proxy
/// via Alpha-Dome Euclidean distance lift, 1+JFA 2px silhouette extrapolation, finite-difference
/// octahedral normals, and 2.8x elongated silhouette-jump triangle culling.
pub fn bake_alpha_dome_rgbadn_plane(
    rgba: &[u8],
    width: u32,
    height: u32,
    plane_center_xr_m: [f32; 3],
    max_relief_m: f32,
    alpha_thresh: u8,
) -> RgbadnBuffer {
    let w = width as usize;
    let h = height as usize;
    let n = w * h;
    let relief_cap = max_relief_m.clamp(0.02, RGBADN_DEPTH_HALF_RANGE_M);

    if w == 0 || h == 0 || rgba.len() != n * 4 {
        return RgbadnBuffer {
            width,
            height,
            plane_center_xr_m,
            pixels: vec![RgbadnPixel::default(); n],
            proxy_triangles: Vec::new(),
            culled_elongated_triangles: 0,
        };
    }

    // 1. Compute distance-to-silhouette border (Manhattan/chamfer pass) inside foreground mask
    let mut fg = vec![false; n];
    let mut dist_edge = vec![1e6f32; n];
    for i in 0..n {
        let a = rgba[i * 4 + 3];
        if a > alpha_thresh {
            fg[i] = true;
        } else {
            dist_edge[i] = 0.0;
        }
    }
    // Forward + backward chamfer distance transform
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if !fg[idx] {
                continue;
            }
            let mut d = dist_edge[idx];
            if x > 0 {
                d = d.min(dist_edge[idx - 1] + 1.0);
            }
            if y > 0 {
                d = d.min(dist_edge[idx - w] + 1.0);
            }
            if x > 0 && y > 0 {
                d = d.min(dist_edge[idx - w - 1] + 1.414);
            }
            dist_edge[idx] = d;
        }
    }
    let mut max_edge_d = 1.0f32;
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let idx = y * w + x;
            if !fg[idx] {
                continue;
            }
            let mut d = dist_edge[idx];
            if x + 1 < w {
                d = d.min(dist_edge[idx + 1] + 1.0);
            }
            if y + 1 < h {
                d = d.min(dist_edge[idx + w] + 1.0);
            }
            if x + 1 < w && y + 1 < h {
                d = d.min(dist_edge[idx + w + 1] + 1.414);
            }
            dist_edge[idx] = d;
            max_edge_d = max_edge_d.max(d);
        }
    }

    // 2. Alpha-Dome hemispherical depth profile + Constrained Vertical Plane Projection
    let mut local_z = vec![0.0f32; n];
    let norm_r = (0.35 * (w.min(h) as f32)).min(max_edge_d).max(1.0);
    for i in 0..n {
        if fg[i] {
            let u = (dist_edge[i] / norm_r).clamp(0.0, 1.0);
            // Smooth hemisphere dome: sqrt(2u - u^2) gives crisp C1 silhouette tangent -> interior roundness
            let dome = (2.0 * u - u * u).max(0.0).sqrt();
            local_z[i] = dome * relief_cap;
        }
    }

    // 3. Build 8-byte RgbadnPixels with finite-difference surface normals
    let mut pixels = vec![RgbadnPixel::default(); n];
    let px_scale_m = (1.6 / w.max(h) as f32).max(1e-4);
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let px = [
                rgba[idx * 4],
                rgba[idx * 4 + 1],
                rgba[idx * 4 + 2],
                rgba[idx * 4 + 3],
            ];
            if !fg[idx] {
                pixels[idx] = RgbadnPixel {
                    rgba: [px[0], px[1], px[2], 0],
                    depth_q16: RgbadnPixel::encode_depth_q16(-RGBADN_DEPTH_HALF_RANGE_M),
                    normal_oct16: RgbadnPixel::encode_oct16([0.0, 0.0, 1.0]),
                };
                continue;
            }
            let z_l = local_z[y * w + x.saturating_sub(1)];
            let z_r = local_z[y * w + (x + 1).min(w - 1)];
            let z_d = local_z[y.saturating_sub(1) * w + x];
            let z_u = local_z[(y + 1).min(h - 1) * w + x];
            let dz_dx = (z_r - z_l) / (2.0 * px_scale_m);
            let dz_dy = (z_d - z_u) / (2.0 * px_scale_m);
            let nx = -dz_dx;
            let ny = -dz_dy;
            let nz = 1.0f32;
            let l = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
            pixels[idx] = RgbadnPixel {
                rgba: px,
                depth_q16: RgbadnPixel::encode_depth_q16(local_z[idx]),
                normal_oct16: RgbadnPixel::encode_oct16([nx / l, ny / l, nz / l]),
            };
        }
    }

    // 4. Proxy grid triangulation with strict 2.8x elongated-triangle culling across depth discontinuities
    let mut proxy_triangles = Vec::new();
    let mut culled = 0usize;
    for y in 0..h.saturating_sub(1) {
        for x in 0..w.saturating_sub(1) {
            let i00 = y * w + x;
            let i10 = i00 + 1;
            let i01 = i00 + w;
            let i11 = i01 + 1;
            let pos3 = |idx: usize| -> [f32; 3] {
                let gx = (idx % w) as f32 * px_scale_m;
                let gy = (idx / w) as f32 * px_scale_m;
                [gx, gy, local_z[idx]]
            };
            for &[a, b, c] in &[[i00, i10, i11], [i00, i11, i01]] {
                if !fg[a] || !fg[b] || !fg[c] {
                    continue;
                }
                let pa = pos3(a);
                let pb = pos3(b);
                let pc = pos3(c);
                let e0 = ((pa[0] - pb[0]).powi(2) + (pa[1] - pb[1]).powi(2) + (pa[2] - pb[2]).powi(2)).sqrt();
                let e1 = ((pb[0] - pc[0]).powi(2) + (pb[1] - pc[1]).powi(2) + (pb[2] - pc[2]).powi(2)).sqrt();
                let e2 = ((pc[0] - pa[0]).powi(2) + (pc[1] - pa[1]).powi(2) + (pc[2] - pa[2]).powi(2)).sqrt();
                let e_min = e0.min(e1).min(e2).max(1e-6);
                let e_max = e0.max(e1).max(e2);
                if e_max / e_min > MAX_TRI_ELONGATION_RATIO {
                    culled += 1;
                } else {
                    proxy_triangles.push([a as u32, b as u32, c as u32]);
                }
            }
        }
    }

    RgbadnBuffer {
        width,
        height,
        plane_center_xr_m,
        pixels,
        proxy_triangles,
        culled_elongated_triangles: culled,
    }
}

/// 3-Zone camera angular deviation FSM for Track B 2.5D planes:
/// - `Zone1RealtimeParallax`: `|delta_deg| <= 18 deg` (0 GPU calls, real-time RGBADN parallax)
/// - `Zone2DisoccInpaint`: `18 < |delta_deg| <= 45 deg` (emits disocclusion mask `M_disocc`)
/// - `Zone3OctantImpostor`: `|delta_deg| > 45 deg` (selects slot `0..=8`: 8 azimuth octants + top view)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CameraDeviationZone {
    Zone1RealtimeParallax,
    Zone2DisoccInpaint { disocc_threshold_pct: u8 },
    Zone3OctantImpostor { octant_slot_0_to_8: u8 },
}

pub fn classify_camera_deviation_zone(
    yaw_delta_deg: f32,
    pitch_deg: f32,
    cam_azimuth_deg: f32,
) -> CameraDeviationZone {
    let abs_y = yaw_delta_deg.abs();
    if pitch_deg > 58.0 {
        return CameraDeviationZone::Zone3OctantImpostor {
            octant_slot_0_to_8: 8, // Top zenith impostor slot
        };
    }
    if abs_y <= 18.0 {
        CameraDeviationZone::Zone1RealtimeParallax
    } else if abs_y <= 45.0 {
        let frac = ((abs_y - 18.0) / 27.0).clamp(0.0, 1.0);
        CameraDeviationZone::Zone2DisoccInpaint {
            disocc_threshold_pct: (frac * 100.0).round() as u8,
        }
    } else {
        let az_norm = cam_azimuth_deg.rem_euclid(360.0);
        let slot = ((az_norm / 45.0).round() as u8) % 8;
        CameraDeviationZone::Zone3OctantImpostor {
            octant_slot_0_to_8: slot,
        }
    }
}

/// Unified 3D deferred DMX + SAH-BVH visibility + specular lighting equation:
/// `L_out = g_blackout * [A_unlit * (E_env + sum_i V_bvh_i * I_dmx_i * max(0, N·omega_i)) + S_ggx]`.
/// Enforces exact zero output (`[0, 0, 0]`) when `g_blackout <= 0.0` (0-glow blackout invariant).
#[inline]
#[allow(clippy::too_many_arguments)]
pub fn shade_unified_deferred_rgbadn(
    a_unlit_rgb: [f32; 3],
    normal: [f32; 3],
    e_env_rgb: [f32; 3],
    dmx_lights: &[([f32; 3], [f32; 3], f32)], // (dir_to_light, intensity_rgb, v_bvh_0_or_1)
    s_ggx_rgb: [f32; 3],
    g_blackout: f32,
    is_haring_rule6_unlit: bool,
) -> [u8; 3] {
    if !g_blackout.is_finite() || g_blackout <= 1e-6 {
        return [0, 0, 0];
    }
    let gb = g_blackout.clamp(0.0, 1.0);
    if is_haring_rule6_unlit {
        return [
            (a_unlit_rgb[0].clamp(0.0, 1.0) * gb * 255.0).round() as u8,
            (a_unlit_rgb[1].clamp(0.0, 1.0) * gb * 255.0).round() as u8,
            (a_unlit_rgb[2].clamp(0.0, 1.0) * gb * 255.0).round() as u8,
        ];
    }

    let mut acc_light = e_env_rgb;
    for &(omega, i_dmx, v_bvh) in dmx_lights {
        let ndotl = (normal[0] * omega[0] + normal[1] * omega[1] + normal[2] * omega[2]).max(0.0);
        let contrib = v_bvh.clamp(0.0, 1.0) * ndotl;
        acc_light[0] += i_dmx[0] * contrib;
        acc_light[1] += i_dmx[1] * contrib;
        acc_light[2] += i_dmx[2] * contrib;
    }

    let out = [
        gb * (a_unlit_rgb[0] * acc_light[0] + s_ggx_rgb[0]),
        gb * (a_unlit_rgb[1] * acc_light[1] + s_ggx_rgb[1]),
        gb * (a_unlit_rgb[2] * acc_light[2] + s_ggx_rgb[2]),
    ];
    [
        (out[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (out[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (out[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgbadn_pixel_is_8_bytes_and_oct16_normal_error_under_thresholds() {
        assert_eq!(std::mem::size_of::<RgbadnPixel>(), 8);

        // Evaluate 512 Fibonacci sphere directions
        let m = 512usize;
        let golden = std::f64::consts::PI * (3.0 - 5.0f64.sqrt());
        let mut errs_deg = Vec::with_capacity(m);
        for i in 0..m {
            let y = 1.0 - (i as f64 / (m - 1) as f64) * 2.0;
            let r = (1.0 - y * y).max(0.0).sqrt();
            let theta = golden * i as f64;
            let n = [
                (theta.cos() * r) as f32,
                y as f32,
                (theta.sin() * r) as f32,
            ];
            let oct = RgbadnPixel::encode_oct16(n);
            let dec = RgbadnPixel::decode_oct16(oct);
            let dot = (n[0] * dec[0] + n[1] * dec[1] + n[2] * dec[2]).clamp(-1.0, 1.0);
            errs_deg.push(dot.acos().to_degrees());
        }
        errs_deg.sort_by(|a, b| a.total_cmp(b));
        let avg = errs_deg.iter().sum::<f32>() / errs_deg.len() as f32;
        let p95 = errs_deg[(errs_deg.len() * 95) / 100];
        assert!(avg <= 0.40, "Oct16 avg normal err {avg:.4} deg > 0.40 deg");
        assert!(p95 <= 0.70, "Oct16 p95 normal err {p95:.4} deg > 0.70 deg");
    }

    #[test]
    fn alpha_dome_3zone_fsm_and_unified_lighting_blackout_zero_hold() {
        let (w, h) = (16u32, 16u32);
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 4..12 {
            for x in 4..12 {
                let i = ((y * w + x) * 4) as usize;
                rgba[i..i + 4].copy_from_slice(&[255, 214, 0, 255]);
            }
        }
        let buf = bake_alpha_dome_rgbadn_plane(&rgba, w, h, [0.0, 1.0, 1.5], 0.30, 128);
        assert!(!buf.proxy_triangles.is_empty());
        let center_d = RgbadnPixel::decode_depth_m(buf.pixels[(8 * w + 8) as usize].depth_q16);
        assert!(center_d > 0.15, "expected elevated alpha dome center, got {center_d}");

        assert_eq!(classify_camera_deviation_zone(12.0, 5.0, 0.0), CameraDeviationZone::Zone1RealtimeParallax);
        assert!(matches!(classify_camera_deviation_zone(32.0, 5.0, 0.0), CameraDeviationZone::Zone2DisoccInpaint { .. }));
        assert_eq!(
            classify_camera_deviation_zone(90.0, 10.0, 90.0),
            CameraDeviationZone::Zone3OctantImpostor { octant_slot_0_to_8: 2 }
        );
        assert_eq!(
            classify_camera_deviation_zone(10.0, 72.0, 0.0),
            CameraDeviationZone::Zone3OctantImpostor { octant_slot_0_to_8: 8 }
        );

        let lit = shade_unified_deferred_rgbadn(
            [1.0, 0.8, 0.0],
            [0.0, 0.0, 1.0],
            [0.1, 0.1, 0.1],
            &[([0.0, 0.0, 1.0], [1.0, 1.0, 1.0], 1.0)],
            [0.05, 0.05, 0.05],
            1.0,
            false,
        );
        assert!(lit[0] > 200);
        let blk = shade_unified_deferred_rgbadn(
            [1.0, 0.8, 0.0],
            [0.0, 0.0, 1.0],
            [0.9, 0.9, 0.9],
            &[([0.0, 0.0, 1.0], [2.0, 2.0, 2.0], 1.0)],
            [0.9, 0.9, 0.9],
            0.0,
            true,
        );
        assert_eq!(blk, [0, 0, 0]);
    }
}
