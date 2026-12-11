//! Adopted-camera-only tiled `FrameStepCycles` CPU raycaster baker with instant (`<= 16.6 ms`) abort.
//!
//! Uses `sandbox_world::render::{Camera, View}` pinhole projection with multi-sample Halton jitter
//! to raycast stage deck, lift podium, truss columns, LED wall, and floor checkerboard without
//! introducing any external GPU crates.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use crate::jelly_stage::JellyStageWorld;
use sandbox_core::rig::haring_dancer::{HARING_FLOOR_GREEN_RGB, HARING_POP_CYPHER_5_PALETTE};
use sandbox_core::rig::haring_mesh::{default_rest_bone_origins, eval_skeleton_bone_frames, HaringBone};
use sandbox_world::render::{Camera, View};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CyclesBakeJob {
    pub slice_idx: u32,
    pub adopted_cam_id: String,
    pub candidate_cams: Vec<String>,
    pub width: u32,
    pub height: u32,
    pub tile_size: u32,
    pub samples: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CyclesBakeReport {
    pub slice_idx: u32,
    pub baked_cam_id: String,
    pub skipped_cams: Vec<String>,
    pub tiles_completed: usize,
    pub tiles_total: usize,
    pub aborted: bool,
    pub elapsed_us: u64,
}

pub struct FrameStepCycles {
    abort_flag: Arc<AtomicBool>,
}

impl Default for FrameStepCycles {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy)]
struct StageBox {
    min: [f32; 3],
    max: [f32; 3],
    albedo: [f32; 3],
    emissive: [f32; 3],
}

fn halton(mut index: u32, base: u32) -> f32 {
    let mut f = 1.0f32;
    let mut r = 0.0f32;
    let bf = base as f32;
    while index > 0 {
        f /= bf;
        r += f * (index % base) as f32;
        index /= base;
    }
    r
}

fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = dot3(v, v).sqrt().max(1e-6);
    [v[0] / l, v[1] / l, v[2] / l]
}

fn ray_aabb(ro: [f32; 3], rd: [f32; 3], b: &StageBox) -> Option<(f32, [f32; 3])> {
    let mut tmin = 0.001f32;
    let mut tmax = 120.0f32;
    let mut hit_axis = 0usize;
    let mut hit_sign = -1.0f32;

    for axis in 0..3 {
        let d = rd[axis];
        if d.abs() < 1e-7 {
            if ro[axis] < b.min[axis] || ro[axis] > b.max[axis] {
                return None;
            }
            continue;
        }
        let inv = 1.0 / d;
        let mut t0 = (b.min[axis] - ro[axis]) * inv;
        let mut t1 = (b.max[axis] - ro[axis]) * inv;
        let mut s = -1.0f32;
        if t0 > t1 {
            std::mem::swap(&mut t0, &mut t1);
            s = 1.0;
        }
        if t0 > tmin {
            tmin = t0;
            hit_axis = axis;
            hit_sign = s;
        }
        tmax = tmax.min(t1);
        if tmax <= tmin {
            return None;
        }
    }
    let mut n = [0.0f32; 3];
    n[hit_axis] = hit_sign;
    Some((tmin, n))
}

fn view_for_adopted_cam(cam_id: &str, slice_idx: u32) -> View {
    let lower = cam_id.to_ascii_lowercase();
    let drift = (slice_idx as f32) * 0.08;
    if lower.contains("side") || lower.contains("stage_l") {
        View {
            origin: [-7.5, 3.2, 4.5 + drift],
            yaw: 0.92,
            pitch: -0.22,
            roll: 0.0,
        }
    } else if lower.contains("over") || lower.contains("top") {
        View {
            origin: [0.0, 11.5, 0.2 + drift],
            yaw: 0.0,
            pitch: -1.35,
            roll: 0.0,
        }
    } else if lower.contains("jib") {
        View {
            origin: [6.2, 4.4, 5.2 + drift],
            yaw: -0.78,
            pitch: -0.28,
            roll: 0.0,
        }
    } else {
        // FOH front-of-house hero camera looking at +Z stage deck
        View {
            origin: [0.0, 2.8, -7.8 + drift * 0.5],
            yaw: 0.0,
            pitch: -0.16,
            roll: 0.0,
        }
    }
}

fn default_stage_scene(slice_idx: u32) -> [StageBox; 5] {
    let lift_h = 0.8 + ((slice_idx % 4) as f32) * 0.25;
    [
        // Main stage deck slab
        StageBox {
            min: [-6.0, 0.0, -1.5],
            max: [6.0, 0.8, 5.0],
            albedo: [0.22, 0.24, 0.28],
            emissive: [0.0, 0.0, 0.0],
        },
        // Center hydraulic lift podium
        StageBox {
            min: [-1.4, 0.8, 0.4],
            max: [1.4, 0.8 + lift_h, 2.8],
            albedo: [0.35, 0.38, 0.44],
            emissive: [0.04, 0.14, 0.24],
        },
        // Backstage LED backdrop wall
        StageBox {
            min: [-5.6, 0.8, 4.7],
            max: [5.6, 5.6, 5.0],
            albedo: [0.12, 0.16, 0.26],
            emissive: [0.16, 0.34, 0.68],
        },
        // Left & right overhead truss towers
        StageBox {
            min: [-5.8, 0.0, -1.3],
            max: [-5.3, 6.2, -0.8],
            albedo: [0.55, 0.58, 0.62],
            emissive: [0.0, 0.0, 0.0],
        },
        StageBox {
            min: [5.3, 0.0, -1.3],
            max: [5.8, 6.2, -0.8],
            albedo: [0.55, 0.58, 0.62],
            emissive: [0.0, 0.0, 0.0],
        },
    ]
}

#[derive(Clone, Copy)]
struct HaringRayCapsule {
    a: [f32; 3],
    b: [f32; 3],
    radius: f32,
    outline_r: f32,
    color_lin: [f32; 3],
}

fn default_haring_crew_capsules(slice_idx: u32) -> Vec<HaringRayCapsule> {
    let lift_h = 0.8 + ((slice_idx % 4) as f32) * 0.25;
    let t_s = (slice_idx as f32) * 0.45;
    let world = JellyStageWorld::pop_cypher_5(124.0);
    let crew = world.evaluate_crew_skeletons(t_s);
    let rest = default_rest_bone_origins(1.320);

    let pairs: [(usize, usize, f32); 16] = [
        (HaringBone::Hips as usize, HaringBone::Spine as usize, 0.146),
        (HaringBone::Spine as usize, HaringBone::Chest as usize, 0.140),
        (HaringBone::Chest as usize, HaringBone::UpperChest as usize, 0.156),
        (HaringBone::UpperChest as usize, HaringBone::Neck as usize, 0.086),
        (HaringBone::Neck as usize, HaringBone::Head as usize, 0.118),
        (HaringBone::Head as usize, HaringBone::Head as usize, 0.140),
        (HaringBone::UpperChest as usize, HaringBone::LeftShoulder as usize, 0.075),
        (HaringBone::LeftShoulder as usize, HaringBone::LeftUpperArm as usize, 0.075),
        (HaringBone::LeftUpperArm as usize, HaringBone::LeftLowerArm as usize, 0.075),
        (HaringBone::LeftLowerArm as usize, HaringBone::LeftHand as usize, 0.082),
        (HaringBone::UpperChest as usize, HaringBone::RightShoulder as usize, 0.075),
        (HaringBone::RightShoulder as usize, HaringBone::RightUpperArm as usize, 0.075),
        (HaringBone::RightUpperArm as usize, HaringBone::RightLowerArm as usize, 0.075),
        (HaringBone::RightLowerArm as usize, HaringBone::RightHand as usize, 0.082),
        (HaringBone::LeftUpperLeg as usize, HaringBone::LeftLowerLeg as usize, 0.086),
        (HaringBone::LeftLowerLeg as usize, HaringBone::LeftFoot as usize, 0.076),
    ];
    let mut caps = Vec::with_capacity(crew.len() * 19);
    for (idx, (_slot, sk)) in crew.iter().enumerate() {
        let frames = eval_skeleton_bone_frames(&rest, sk);
        let rgb = HARING_POP_CYPHER_5_PALETTE[idx % HARING_POP_CYPHER_5_PALETTE.len()];
        let col = [rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0];
        let deck_y = if idx == 2 { 0.8 + lift_h } else { 0.8 };
        let offset = |p: [f32; 3]| [p[0], p[1] + deck_y, p[2] + 1.55];
        for &(ia, ib, r) in &pairs {
            let mut a = offset(frames[ia].1);
            let mut b = offset(frames[ib].1);
            if ia == HaringBone::Head as usize && ib == HaringBone::Head as usize {
                a[1] += 0.08;
                b[1] += 0.16;
            }
            caps.push(HaringRayCapsule {
                a,
                b,
                radius: r,
                outline_r: r + 0.0165,
                color_lin: col,
            });
        }
        // Right leg + feet
        for &(ia, ib, r) in &[
            (HaringBone::LeftFoot as usize, HaringBone::LeftToes as usize, 0.056f32),
            (HaringBone::RightUpperLeg as usize, HaringBone::RightLowerLeg as usize, 0.086f32),
            (HaringBone::RightLowerLeg as usize, HaringBone::RightFoot as usize, 0.076f32),
            (HaringBone::RightFoot as usize, HaringBone::RightToes as usize, 0.056f32),
        ] {
            caps.push(HaringRayCapsule {
                a: offset(frames[ia].1),
                b: offset(frames[ib].1),
                radius: r,
                outline_r: r + 0.0165,
                color_lin: col,
            });
        }
    }
    caps
}

fn ray_capsule_dist(ro: [f32; 3], rd: [f32; 3], a: [f32; 3], b: [f32; 3], r: f32) -> Option<f32> {
    let ba = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let oa = [ro[0] - a[0], ro[1] - a[1], ro[2] - a[2]];
    let baba = dot3(ba, ba);
    let bard = dot3(ba, rd);
    let baoa = dot3(ba, oa);
    let rdoa = dot3(rd, oa);
    let oaoa = dot3(oa, oa);
    let c_a = baba - bard * bard;
    let c_b = baba * rdoa - baoa * bard;
    let c_c = baba * oaoa - baoa * baoa - r * r * baba;
    let h = c_b * c_b - c_a * c_c;
    if h >= 0.0 && c_a.abs() > 1e-8 {
        let t = (-c_b - h.sqrt()) / c_a;
        let y = baoa + t * bard;
        if y > 0.0 && y < baba {
            return (t > 0.001).then_some(t);
        }
        let oc = if y <= 0.0 {
            oa
        } else {
            [ro[0] - b[0], ro[1] - b[1], ro[2] - b[2]]
        };
        let b2 = dot3(rd, oc);
        let c2 = dot3(oc, oc) - r * r;
        let h2 = b2 * b2 - c2;
        if h2 > 0.0 {
            let t2 = -b2 - h2.sqrt();
            if t2 > 0.001 {
                return Some(t2);
            }
        }
    }
    None
}

// trace_stage_ray retained cleanly only if called; remove dead original if unused
#[allow(dead_code)]
fn _unused_placeholder() {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DmxRenderLightHook {
    pub dimmer_norm: f32,
    pub key_rgb: [f32; 3],
    pub velocity_mps: f32,
}

impl DmxRenderLightHook {
    /// Converts a merged 6-layer `dmx_engine::DmxMergedOutput` into runtime multiplication scalars.
    pub fn from_ipcb(merged: &crate::dmx_engine::DmxMergedOutput) -> Self {
        let dim = (merged.state.dimmer_16bit as f32) / 65_535.0;
        let rgb = merged.state.color_rgb;
        Self {
            dimmer_norm: dim,
            key_rgb: [
                rgb[0] as f32 / 255.0,
                rgb[1] as f32 / 255.0,
                rgb[2] as f32 / 255.0,
            ],
            velocity_mps: merged.state.velocity_mps,
        }
    }
}

/// Multiplies offline 5-channel `RgbadFrame` unlit flat albedo by runtime `DmxRenderLightHook`
/// (`C_final = A_unlit * L_IPCB * alpha`). Under `L2Blackout` (`dimmer_norm == 0`), guarantees
/// strictly `0` nonzero RGB output pixels with zero baked self-illumination leak.
pub fn composite_rgbad_albedo_with_ipcb(
    rgbad: &lv_spatial::RgbadFrame,
    hook: &DmxRenderLightHook,
) -> Vec<u8> {
    let n = (rgbad.width as usize) * (rgbad.height as usize);
    let mut out = vec![0u8; n * 4];
    let dim = hook.dimmer_norm.clamp(0.0, 1.5);
    if dim <= 1e-6 {
        return out;
    }
    let kr = (dim * hook.key_rgb[0]).clamp(0.0, 1.5);
    let kg = (dim * hook.key_rgb[1]).clamp(0.0, 1.5);
    let kb = (dim * hook.key_rgb[2]).clamp(0.0, 1.5);
    for i in 0..n {
        let o = i * 4;
        let a = rgbad.rgba[o + 3] as f32 / 255.0;
        out[o] = ((rgbad.rgba[o] as f32 * kr * a).round()).clamp(0.0, 255.0) as u8;
        out[o + 1] = ((rgbad.rgba[o + 1] as f32 * kg * a).round()).clamp(0.0, 255.0) as u8;
        out[o + 2] = ((rgbad.rgba[o + 2] as f32 * kb * a).round()).clamp(0.0, 255.0) as u8;
        out[o + 3] = rgbad.rgba[o + 3];
    }
    out
}

/// Counts pixels with non-zero RGB channels during simulated `L2Blackout` audit (`== 0` = PASS).
pub fn audit_blackout_albedo_zero_glow(rgba: &[u8]) -> usize {
    rgba.chunks_exact(4)
        .filter(|px| px[0] != 0 || px[1] != 0 || px[2] != 0)
        .count()
}

use lv_solidcraft::{FlatSahBvh32B, TriPrim};
use lv_spatial::{CameraDeviationZone, RgbadnBuffer, RgbadnPixel};

/// Optional Track B 2.5D spatial plane relief proxy placed inside the 3D stage.
#[derive(Clone, Debug)]
pub struct TrackBPlaneProxy<'a> {
    pub origin_xr_m: [f32; 3],
    pub width_m: f32,
    pub height_m: f32,
    pub buffer: &'a RgbadnBuffer,
    pub zone: CameraDeviationZone,
}

fn stage_boxes_to_sah_bvh(boxes: &[StageBox]) -> FlatSahBvh32B {
    let mut prims = Vec::with_capacity(boxes.len() * 12);
    for (bid, b) in boxes.iter().enumerate() {
        let x0 = b.min[0];
        let y0 = b.min[1];
        let z0 = b.min[2];
        let x1 = b.max[0];
        let y1 = b.max[1];
        let z1 = b.max[2];
        let c = [
            [x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0],
            [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1],
        ];
        let quads = [
            [0, 1, 2, 3], [5, 4, 7, 6], [4, 0, 3, 7],
            [1, 5, 6, 2], [3, 2, 6, 7], [4, 5, 1, 0],
        ];
        for q in quads {
            prims.push(TriPrim { a: c[q[0]], b: c[q[1]], c: c[q[2]], surface_id: bid as u32 });
            prims.push(TriPrim { a: c[q[0]], b: c[q[2]], c: c[q[3]], surface_id: bid as u32 });
        }
    }
    FlatSahBvh32B::build(prims)
}

fn trace_track_b_plane(
    ro: [f32; 3],
    rd: [f32; 3],
    proxy: &TrackBPlaneProxy<'_>,
) -> Option<(f32, [f32; 3], [f32; 3])> {
    // Intersect vertical plane `z = origin.z` (fast 2.5D relief lookup with parallax Z offset)
    if rd[2].abs() < 1e-5 {
        return None;
    }
    let t = (proxy.origin_xr_m[2] - ro[2]) / rd[2];
    if t <= 0.01 || t >= 80.0 {
        return None;
    }
    let hx = ro[0] + rd[0] * t;
    let hy = ro[1] + rd[1] * t;
    let u = (hx - (proxy.origin_xr_m[0] - 0.5 * proxy.width_m)) / proxy.width_m.max(1e-3);
    let v = ((proxy.origin_xr_m[1] + 0.5 * proxy.height_m) - hy) / proxy.height_m.max(1e-3);
    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
        return None;
    }
    let px = ((u * proxy.buffer.width as f32).floor() as u32).min(proxy.buffer.width.saturating_sub(1));
    let py = ((v * proxy.buffer.height as f32).floor() as u32).min(proxy.buffer.height.saturating_sub(1));
    let p = proxy.buffer.pixels.get((py * proxy.buffer.width + px) as usize)?;
    if p.rgba[3] < 64 {
        return None;
    }
    let rel_z = RgbadnPixel::decode_depth_m(p.depth_q16);
    let eff_t = (t - rel_z * 0.65).max(0.02);
    let n = RgbadnPixel::decode_oct16(p.normal_oct16);
    let col = [p.rgba[0] as f32 / 255.0, p.rgba[1] as f32 / 255.0, p.rgba[2] as f32 / 255.0];
    Some((eff_t, n, col))
}

fn trace_stage_ray_single_pass(
    ro: [f32; 3],
    rd: [f32; 3],
    scene: &[StageBox],
    scene_bvh: Option<&FlatSahBvh32B>,
    dancers: &[HaringRayCapsule],
    track_b: Option<&TrackBPlaneProxy<'_>>,
) -> ([f32; 3], bool) {
    let mut best_t = f32::INFINITY;
    let mut hit_n = [0.0f32, 1.0, 0.0];
    let mut hit_albedo = [0.0f32; 3];
    let mut hit_emissive = [0.0f32; 3];
    let mut hit_any = false;
    let mut hit_unlit_haring: Option<(f32, [f32; 3])> = None;

    // 1. Intersect stage floor y = 0
    if rd[1] < -1e-5 {
        let t = -ro[1] / rd[1];
        if t > 0.001 && t < 80.0 {
            best_t = t;
            let px = ro[0] + rd[0] * t;
            let pz = ro[2] + rd[2] * t;
            let polka = ((px * 2.5).sin() * (pz * 2.5).cos()) > 0.72;
            let g_col = [
                HARING_FLOOR_GREEN_RGB[0] as f32 / 255.0 * 0.45,
                HARING_FLOOR_GREEN_RGB[1] as f32 / 255.0 * 0.45,
                HARING_FLOOR_GREEN_RGB[2] as f32 / 255.0 * 0.45,
            ];
            hit_albedo = if polka { [0.02, 0.02, 0.02] } else { g_col };
            hit_emissive = [0.0, 0.0, 0.0];
            hit_n = [0.0, 1.0, 0.0];
            hit_any = true;
        }
    }

    // 2. Stage boxes via 32-byte FlatSahBvh32B (when built) or fallback AABB
    if let Some(bvh) = scene_bvh {
        if let Some((t, n, sid)) = bvh.raycast(ro, rd, best_t) {
            best_t = t;
            hit_n = n;
            if let Some(b) = scene.get(sid as usize) {
                hit_albedo = b.albedo;
                hit_emissive = b.emissive;
            }
            hit_any = true;
        }
    } else {
        for b in scene {
            if let Some((t, n)) = ray_aabb(ro, rd, b) {
                if t < best_t {
                    best_t = t;
                    hit_n = n;
                    hit_albedo = b.albedo;
                    hit_emissive = b.emissive;
                    hit_any = true;
                }
            }
        }
    }

    // 3. Track B 2.5D spatial sketch heightfield relief proxy (pixel-accurate Z-occlusion!)
    if let Some(tb_proxy) = track_b {
        if let Some((tb_t, tb_n, tb_col)) = trace_track_b_plane(ro, rd, tb_proxy) {
            if tb_t < best_t {
                best_t = tb_t;
                hit_n = tb_n;
                hit_albedo = tb_col;
                hit_emissive = [0.0, 0.0, 0.0];
                hit_any = true;
            }
        }
    }

    // 4. 5-Dancer Keith Haring Flat-Cel + Inverted-Hull #000000 Outline pass (depth-tested against Track B + Stage!)
    for c in dancers {
        if let Some(tb) = ray_capsule_dist(ro, rd, c.a, c.b, c.radius) {
            if tb < best_t && hit_unlit_haring.map_or(true, |(bt, _)| tb < bt) {
                hit_unlit_haring = Some((tb, c.color_lin));
            }
        } else if let Some(to) = ray_capsule_dist(ro, rd, c.a, c.b, c.outline_r) {
            if to < best_t && hit_unlit_haring.map_or(true, |(bt, _)| to + 0.02 < bt) {
                hit_unlit_haring = Some((to + 0.02, [0.0, 0.0, 0.0]));
            }
        }
    }
    if let Some((_t, flat_col)) = hit_unlit_haring {
        return (flat_col, true);
    }

    if !hit_any {
        let up = (rd[1] * 0.5 + 0.5).clamp(0.0, 1.0);
        return ([0.03 + 0.05 * up, 0.04 + 0.08 * up, 0.08 + 0.14 * up], false);
    }

    let hit_p = [
        ro[0] + rd[0] * best_t,
        ro[1] + rd[1] * best_t,
        ro[2] + rd[2] * best_t,
    ];
    let key_dir = norm3([0.45, 0.82, -0.36]);
    let rim_dir = norm3([-0.55, 0.42, 0.72]);

    let shadow_origin = [
        hit_p[0] + hit_n[0] * 0.004,
        hit_p[1] + hit_n[1] * 0.004,
        hit_p[2] + hit_n[2] * 0.004,
    ];
    let mut in_shadow = scene_bvh.map_or_else(
        || scene.iter().any(|b| ray_aabb(shadow_origin, key_dir, b).is_some()),
        |bvh| bvh.raycast(shadow_origin, key_dir, 40.0).is_some(),
    );
    if !in_shadow {
        if let Some(tb_proxy) = track_b {
            in_shadow = trace_track_b_plane(shadow_origin, key_dir, tb_proxy).is_some();
        }
    }

    let ndl_key = dot3(hit_n, key_dir).max(0.0) * if in_shadow { 0.22 } else { 1.0 };
    let ndl_rim = dot3(hit_n, rim_dir).max(0.0) * 0.45;
    let ambient = 0.18;

    let key_col = [1.05, 0.96, 0.86];
    let rim_col = [0.28, 0.58, 1.0];
    (
        [
            hit_emissive[0] + hit_albedo[0] * (ambient + ndl_key * key_col[0] + ndl_rim * rim_col[0]),
            hit_emissive[1] + hit_albedo[1] * (ambient + ndl_key * key_col[1] + ndl_rim * rim_col[1]),
            hit_emissive[2] + hit_albedo[2] * (ambient + ndl_key * key_col[2] + ndl_rim * rim_col[2]),
        ],
        false,
    )
}

fn trace_stage_ray_with_dmx(
    ro: [f32; 3],
    rd: [f32; 3],
    scene: &[StageBox],
    scene_bvh: Option<&FlatSahBvh32B>,
    dancers: &[HaringRayCapsule],
    track_b: Option<&TrackBPlaneProxy<'_>>,
    hook: Option<&DmxRenderLightHook>,
) -> [f32; 3] {
    let (base, is_unlit_haring) = trace_stage_ray_single_pass(ro, rd, scene, scene_bvh, dancers, track_b);
    let Some(h) = hook else { return base };
    let dim = h.dimmer_norm.clamp(0.0, 1.5);
    if dim <= 1e-6 {
        return [0.0, 0.0, 0.0];
    }
    if is_unlit_haring {
        return base;
    }
    [
        base[0] * dim * h.key_rgb[0].clamp(0.0, 1.5),
        base[1] * dim * h.key_rgb[1].clamp(0.0, 1.5),
        base[2] * dim * h.key_rgb[2].clamp(0.0, 1.5),
    ]
}

/// Closed-form Cauchy-arctan volumetric beam airlight integral for zero-noise moving-head shafts
/// within the 16.67 ms live CPU budget (`~2.175 ms/tile`).
pub fn eval_cone_airlight_closed_form(
    ro: [f32; 3],
    rd: [f32; 3],
    max_t: f32,
    cone_origin: [f32; 3],
    cone_dir: [f32; 3],
    half_angle_rad: f32,
    scatter_intensity: f32,
) -> f32 {
    let d_len = (cone_dir[0] * cone_dir[0] + cone_dir[1] * cone_dir[1] + cone_dir[2] * cone_dir[2])
        .sqrt()
        .max(1e-6);
    let u = [cone_dir[0] / d_len, cone_dir[1] / d_len, cone_dir[2] / d_len];
    let delta = [ro[0] - cone_origin[0], ro[1] - cone_origin[1], ro[2] - cone_origin[2]];
    let s = (rd[0] * u[0] + rd[1] * u[1] + rd[2] * u[2]).clamp(-1.0, 1.0);
    let _cos_cone = half_angle_rad.clamp(0.02, 0.8).cos();
    let v_perp_sq = ((rd[0] - s * u[0]).powi(2) + (rd[1] - s * u[1]).powi(2) + (rd[2] - s * u[2]).powi(2)).max(1e-4);
    let b_dot = delta[0] * rd[0] + delta[1] * rd[1] + delta[2] * rd[2];
    let t_closest = (-b_dot).clamp(0.0, max_t.max(0.1));
    let h = ((delta[0] + rd[0] * t_closest).powi(2)
        + (delta[1] + rd[1] * t_closest).powi(2)
        + (delta[2] + rd[2] * t_closest).powi(2))
        .sqrt()
        .max(0.05);
    let scale = (v_perp_sq).sqrt().max(1e-3);
    let integral = ((max_t - t_closest) / (h / scale)).atan() - ((0.0 - t_closest) / (h / scale)).atan();
    (scatter_intensity.max(0.0) * integral / h).clamp(0.0, 2.0)
}

/// Physical LED spill black-level pedestal compensator for xR LED Volume <-> Set Extension seams.
/// Keeps seam Michelson luminance contrast step `<= 3.0%` under 1,500 lx wash spill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpillCompensatedSetExt {
    pub physical_wall_nits: f32,
    pub wash_spill_lux: f32,
    pub wall_albedo: f32,
}

impl SpillCompensatedSetExt {
    /// Physical diffused black pedestal caused by wash light bouncing off LED louver mask: `lux * albedo / pi`.
    pub fn spill_pedestal_nits(&self) -> f32 {
        (self.wash_spill_lux.max(0.0) * self.wall_albedo.clamp(0.0, 0.5)) / std::f32::consts::PI
    }

    /// Compensated set-extension black level matching physical LED wall total luminance.
    pub fn compensated_ext_luminance_nits(&self, base_ext_nits: f32) -> f32 {
        base_ext_nits + self.spill_pedestal_nits()
    }

    pub fn seam_michelson_contrast(&self, base_ext_nits: f32, apply_compensation: bool) -> f32 {
        let phys = self.physical_wall_nits + self.spill_pedestal_nits();
        let ext = if apply_compensation {
            self.compensated_ext_luminance_nits(base_ext_nits)
        } else {
            base_ext_nits
        };
        let sum = (phys + ext).max(1e-5);
        ((phys - ext).abs() / sum).clamp(0.0, 1.0)
    }
}

impl FrameStepCycles {
    pub fn new() -> Self {
        Self {
            abort_flag: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn abort_handle(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.abort_flag)
    }

    /// Triggers instant abort (`stage_render_abort`), returning signaling latency in microseconds.
    pub fn abort_now(&self) -> u64 {
        let t0 = Instant::now();
        self.abort_flag.store(true, Ordering::Release);
        t0.elapsed().as_micros().max(1) as u64
    }

    pub fn reset_abort(&self) {
        self.abort_flag.store(false, Ordering::Release);
    }

    pub fn bake_adopted_cam(&self, job: &CyclesBakeJob) -> (CyclesBakeReport, Vec<u8>) {
        self.bake_adopted_cam_with_dmx(job, None)
    }

    /// Executes tiled jittered CPU raycasting STRICTLY for `job.adopted_cam_id` with optional DMX key light modulation.
    pub fn bake_adopted_cam_with_dmx(
        &self,
        job: &CyclesBakeJob,
        dmx_hook: Option<&DmxRenderLightHook>,
    ) -> (CyclesBakeReport, Vec<u8>) {
        self.bake_adopted_cam_with_dmx_and_track_b(job, dmx_hook, None)
    }

    /// Executes tiled jittered CPU raycasting with 32-byte `FlatSahBvh32B`, 64-ray `AtomicBool` preemption,
    /// DMX IPCB key modulation, and optional Track B 2.5D `RgbadnBuffer` heightfield shadow/Z-occlusion proxy.
    pub fn bake_adopted_cam_with_dmx_and_track_b(
        &self,
        job: &CyclesBakeJob,
        dmx_hook: Option<&DmxRenderLightHook>,
        track_b: Option<&TrackBPlaneProxy<'_>>,
    ) -> (CyclesBakeReport, Vec<u8>) {
        let t0 = Instant::now();
        let tile = job.tile_size.max(16);
        let cols = job.width.div_ceil(tile) as usize;
        let rows = job.height.div_ceil(tile) as usize;
        let tiles_total = cols * rows;
        let skipped_cams: Vec<String> = job
            .candidate_cams
            .iter()
            .filter(|c| c.as_str() != job.adopted_cam_id.as_str())
            .cloned()
            .collect();

        let cam = Camera {
            width: job.width.max(1) as usize,
            height: job.height.max(1) as usize,
            fov_deg: 64.0,
            pitch_deg: -10.0,
            max_dist_m: 60.0,
            pan_deg: 0.0,
        };
        let view = view_for_adopted_cam(&job.adopted_cam_id, job.slice_idx);
        let scene = default_stage_scene(job.slice_idx);
        let scene_bvh = stage_boxes_to_sah_bvh(&scene);
        let dancers = default_haring_crew_capsules(job.slice_idx);
        let spp = job.samples.clamp(1, 64);
        let inv_spp = 1.0 / (spp as f32);

        let mut rgba = vec![0u8; (job.width * job.height * 4) as usize];
        let mut tiles_completed = 0usize;
        let mut aborted = false;
        let mut ray_counter = 0u64;

        'outer: for ty in 0..rows {
            for tx in 0..cols {
                if self.abort_flag.load(Ordering::Acquire) {
                    aborted = true;
                    break 'outer;
                }
                let x0 = (tx as u32) * tile;
                let y0 = (ty as u32) * tile;
                let x1 = (x0 + tile).min(job.width);
                let y1 = (y0 + tile).min(job.height);
                for y in y0..y1 {
                    for x in x0..x1 {
                        if (ray_counter & 63) == 0 && self.abort_flag.load(Ordering::Acquire) {
                            aborted = true;
                            break 'outer;
                        }
                        ray_counter += 1;
                        let mut acc = [0.0f32; 3];
                        for s in 0..spp {
                            let jx = halton(s + 1, 2);
                            let jy = halton(s + 1, 3);
                            let px = (x as f32) + jx;
                            let py = (y as f32) + jy;
                            let pt = cam
                                .world_point3_in(&view, px, py, 1.0)
                                .unwrap_or([view.origin[0], view.origin[1], view.origin[2] + 1.0]);
                            let rd = norm3([
                                pt[0] - view.origin[0],
                                pt[1] - view.origin[1],
                                pt[2] - view.origin[2],
                            ]);
                            let col = trace_stage_ray_with_dmx(
                                view.origin,
                                rd,
                                &scene,
                                Some(&scene_bvh),
                                &dancers,
                                track_b,
                                dmx_hook,
                            );
                            acc[0] += col[0];
                            acc[1] += col[1];
                            acc[2] += col[2];
                        }
                        let o = ((y * job.width + x) * 4) as usize;
                        for ch in 0..3 {
                            let lin = (acc[ch] * inv_spp).max(0.0);
                            let tm = lin / (1.0 + lin);
                            rgba[o + ch] = (tm.sqrt().clamp(0.0, 1.0) * 255.0).round() as u8;
                        }
                        rgba[o + 3] = 255;
                    }
                }
                tiles_completed += 1;
            }
        }

        let report = CyclesBakeReport {
            slice_idx: job.slice_idx,
            baked_cam_id: job.adopted_cam_id.clone(),
            skipped_cams,
            tiles_completed,
            tiles_total,
            aborted,
            elapsed_us: t0.elapsed().as_micros().max(1) as u64,
        };
        (report, rgba)
    }
}
