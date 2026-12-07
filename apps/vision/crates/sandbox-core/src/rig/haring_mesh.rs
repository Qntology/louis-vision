//! Watertight closed-manifold tubular 3D Keith Haring dancer mesh builder, position-welded
//! smooth normals, 16-bone Dual Quaternion Skinning (DQS), smooth-normal Inverted Hull, and
//! coarse-cage barycentric binding for `NeDO + DAT`.

use std::collections::HashMap;
use std::f32::consts::TAU;

use serde::{Deserialize, Serialize};

use super::haring_dancer_sc::HaringParametricSpec;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HaringLod {
    /// ~1,202 V / ~2,356 T per dancer (5 dancers = ~6,010 V / ~11,780 T matching Sketchfab 5.9k / 11.7k).
    RenderLod0,
    /// ~320 V / ~616 T per dancer (5 dancers = 1,600 V / 3,080 T coarse cage for NeDO + DAT).
    PhysicsCage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum HaringBone {
    Pelvis = 0,
    Spine = 1,
    Chest = 2,
    Head = 3,
    UpperArmL = 4,
    ForearmL = 5,
    HandL = 6,
    UpperArmR = 7,
    ForearmR = 8,
    HandR = 9,
    ThighL = 10,
    ShankL = 11,
    FootL = 12,
    ThighR = 13,
    ShankR = 14,
    FootR = 15,
}

pub const HARING_BONE_COUNT: usize = 16;

/// 19-DOF articulated dance pose in world/stage space (metres, Y-up, +Z forward, +X left).
/// Angles are `[pitch_rad, yaw_rad, roll_rad]` in each joint's local anatomical frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HaringSkeletonPose {
    pub root_pos_m: [f32; 3],
    pub root_rot_pyr: [f32; 3],
    pub spine_pyr: [f32; 3],
    pub chest_pyr: [f32; 3],
    pub head_pyr: [f32; 3],
    pub shoulder_l_pyr: [f32; 3],
    pub elbow_l_bend: f32,
    pub wrist_l_bend: f32,
    pub shoulder_r_pyr: [f32; 3],
    pub elbow_r_bend: f32,
    pub wrist_r_bend: f32,
    pub hip_l_pyr: [f32; 3],
    pub knee_l_bend: f32,
    pub ankle_l_bend: f32,
    pub hip_r_pyr: [f32; 3],
    pub knee_r_bend: f32,
    pub ankle_r_bend: f32,
    /// Volume-preserving vertical squash-and-stretch factor (`det(S) = 1.0`).
    pub squash_y: f32,
}

impl Default for HaringSkeletonPose {
    fn default() -> Self {
        Self {
            root_pos_m: [0.0, 0.0, 0.0],
            root_rot_pyr: [0.0, 0.0, 0.0],
            spine_pyr: [0.0, 0.0, 0.0],
            chest_pyr: [0.0, 0.0, 0.0],
            head_pyr: [0.0, 0.0, 0.0],
            shoulder_l_pyr: [0.0, 0.0, 0.0],
            elbow_l_bend: 0.0,
            wrist_l_bend: 0.0,
            shoulder_r_pyr: [0.0, 0.0, 0.0],
            elbow_r_bend: 0.0,
            wrist_r_bend: 0.0,
            hip_l_pyr: [0.0, 0.0, 0.0],
            knee_l_bend: 0.0,
            ankle_l_bend: 0.0,
            hip_r_pyr: [0.0, 0.0, 0.0],
            knee_r_bend: 0.0,
            ankle_r_bend: 0.0,
            squash_y: 1.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HaringMeshAsset {
    pub lod: HaringLod,
    pub positions: Vec<[f32; 3]>,
    pub smooth_normals: Vec<[f32; 3]>,
    pub body_indices: Vec<[u32; 3]>,
    pub tick_positions: Vec<[f32; 3]>,
    pub tick_indices: Vec<[u32; 3]>,
    pub joints: Vec<[u8; 4]>,
    pub weights: Vec<[f32; 4]>,
    pub rest_bone_origins: [[f32; 3]; HARING_BONE_COUNT],
    pub outline_margin_m: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CageBindEntry {
    pub tri_idx: usize,
    pub bary: [f32; 3],
    pub normal_offset: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CageBinding {
    pub entries: Vec<CageBindEntry>,
}

#[inline]
fn add3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

#[inline]
fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn scale3(a: [f32; 3], s: f32) -> [f32; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn norm3(v: [f32; 3]) -> [f32; 3] {
    let l = dot3(v, v).sqrt();
    if l > 1e-8 {
        [v[0] / l, v[1] / l, v[2] / l]
    } else {
        [0.0, 1.0, 0.0]
    }
}

#[inline]
fn dist_sq_seg3(p: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab = sub3(b, a);
    let len2 = dot3(ab, ab);
    let t = if len2 <= 1e-8 {
        0.0
    } else {
        (dot3(sub3(p, a), ab) / len2).clamp(0.0, 1.0)
    };
    let d = sub3(p, add3(a, scale3(ab, t)));
    dot3(d, d)
}

#[derive(Clone, Copy)]
struct RingStation {
    center: [f32; 3],
    u_axis: [f32; 3],
    v_axis: [f32; 3],
    ru: f32,
    rv: f32,
}

fn append_closed_tube(
    stations: &[RingStation],
    radial_segs: usize,
    chain_bones: &[(usize, [f32; 3], [f32; 3])],
    out_pos: &mut Vec<[f32; 3]>,
    out_tris: &mut Vec<[u32; 3]>,
    out_joints: &mut Vec<[u8; 4]>,
    out_weights: &mut Vec<[f32; 4]>,
) {
    debug_assert!(stations.len() >= 3 && radial_segs >= 4);
    let s = radial_segs;
    let ring_count = stations.len();

    let assign_skin = |p: [f32; 3]| -> ([u8; 4], [f32; 4]) {
        let mut pairs: Vec<(u8, f32)> = chain_bones
            .iter()
            .map(|&(bone_idx, ba, bb)| {
                let d2 = dist_sq_seg3(p, ba, bb);
                let w = 1.0 / (d2 + 0.0025);
                (bone_idx as u8, w)
            })
            .collect();
        pairs.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut js = [0u8; 4];
        let mut ws = [0.0f32; 4];
        let mut sum = 0.0f32;
        for (i, (bi, w)) in pairs.into_iter().take(4).enumerate() {
            js[i] = bi;
            ws[i] = w;
            sum += w;
        }
        if sum > 1e-8 {
            for w in &mut ws {
                *w /= sum;
            }
        } else {
            ws[0] = 1.0;
        }
        (js, ws)
    };

    let t0 = norm3(sub3(stations[1].center, stations[0].center));
    let t_last = norm3(sub3(
        stations[ring_count - 1].center,
        stations[ring_count - 2].center,
    ));
    let cap_h0 = (stations[0].ru.min(stations[0].rv) * 0.42).max(0.006);
    let cap_h1 = (stations[ring_count - 1].ru.min(stations[ring_count - 1].rv) * 0.42).max(0.006);

    let pole0 = sub3(stations[0].center, scale3(t0, cap_h0));
    let pole0_idx = out_pos.len() as u32;
    let (j0, w0) = assign_skin(pole0);
    out_pos.push(pole0);
    out_joints.push(j0);
    out_weights.push(w0);

    let ring_base = out_pos.len() as u32;
    for st in stations {
        // Ensure (u_axis, v_axis, forward) is right-handed so outward winding stays consistent.
        let mut u = norm3(st.u_axis);
        let v = norm3(st.v_axis);
        let fwd = cross3(u, v);
        if dot3(fwd, t0) < 0.0 && stations.len() < 4 {
            u = scale3(u, -1.0);
        }
        for k in 0..s {
            let phi = TAU * (k as f32) / (s as f32);
            let (cp, sp) = (phi.cos(), phi.sin());
            let mut p = add3(
                st.center,
                add3(scale3(u, st.ru * cp), scale3(v, st.rv * sp)),
            );
            // Keep planted soles flat on the stage floor without going below y = 0.
            if p[1] < 0.001 && st.center[1] < 0.055 {
                p[1] = 0.0;
            }
            let (jb, wb) = assign_skin(p);
            out_pos.push(p);
            out_joints.push(jb);
            out_weights.push(wb);
        }
    }

    let pole1 = add3(stations[ring_count - 1].center, scale3(t_last, cap_h1));
    let pole1_idx = out_pos.len() as u32;
    let (j1, w1) = assign_skin(pole1);
    out_pos.push(pole1);
    out_joints.push(j1);
    out_weights.push(w1);

    for k in 0..s {
        let kn = (k + 1) % s;
        let a = ring_base + k as u32;
        let b = ring_base + kn as u32;
        out_tris.push([pole0_idx, b, a]);
    }

    for r in 0..(ring_count - 1) {
        let r0 = ring_base + (r * s) as u32;
        let r1 = ring_base + ((r + 1) * s) as u32;
        for k in 0..s {
            let kn = (k + 1) % s;
            let a = r0 + k as u32;
            let b = r0 + kn as u32;
            let c = r1 + k as u32;
            let d = r1 + kn as u32;
            out_tris.push([a, b, d]);
            out_tris.push([a, d, c]);
        }
    }

    let last_r = ring_base + ((ring_count - 1) * s) as u32;
    for k in 0..s {
        let kn = (k + 1) % s;
        let a = last_r + k as u32;
        let b = last_r + kn as u32;
        out_tris.push([pole1_idx, a, b]);
    }
}

fn ensure_outward_component_winding(
    positions: &[[f32; 3]],
    tris: &mut [[u32; 3]],
    start_tri: usize,
) {
    let mut signed_vol6 = 0.0f64;
    for t in &tris[start_tri..] {
        let a = positions[t[0] as usize];
        let b = positions[t[1] as usize];
        let c = positions[t[2] as usize];
        let cr = cross3(b, c);
        signed_vol6 += (a[0] as f64) * (cr[0] as f64)
            + (a[1] as f64) * (cr[1] as f64)
            + (a[2] as f64) * (cr[2] as f64);
    }
    if signed_vol6 < 0.0 {
        for t in &mut tris[start_tri..] {
            t.swap(1, 2);
        }
    }
}

fn build_parallel_transport_stations(
    pts: &[[f32; 3]],
    radii: &[(f32, f32)],
    fixed_u: Option<[f32; 3]>,
) -> Vec<RingStation> {
    let n = pts.len();
    let mut tangents = Vec::with_capacity(n);
    for i in 0..n {
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(n - 1)];
        tangents.push(norm3(sub3(b, a)));
    }
    let mut out = Vec::with_capacity(n);
    let mut u = if let Some(fu) = fixed_u {
        norm3(fu)
    } else {
        let t0 = tangents[0];
        let up = if t0[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [1.0, 0.0, 0.0]
        };
        norm3(cross3(up, t0))
    };

    for i in 0..n {
        let t = tangents[i];
        if let Some(fu) = fixed_u {
            u = norm3(sub3(fu, scale3(t, dot3(fu, t))));
        } else {
            u = norm3(sub3(u, scale3(t, dot3(u, t))));
        }
        let v = norm3(cross3(t, u));
        let (ru, rv) = radii[i];
        out.push(RingStation {
            center: pts[i],
            u_axis: u,
            v_axis: v,
            ru,
            rv,
        });
    }
    out
}

fn catmull_rom_sample(ctrl: &[[f32; 3]], out_len: usize) -> Vec<[f32; 3]> {
    if ctrl.len() < 2 || out_len <= 2 {
        return ctrl.to_vec();
    }
    let segs = ctrl.len() - 1;
    let mut res = Vec::with_capacity(out_len);
    for step in 0..out_len {
        let u = (step as f32 / (out_len - 1) as f32) * (segs as f32);
        let idx = (u.floor() as usize).min(segs - 1);
        let t = u - idx as f32;
        let p0 = ctrl[idx.saturating_sub(1)];
        let p1 = ctrl[idx];
        let p2 = ctrl[(idx + 1).min(segs)];
        let p3 = ctrl[(idx + 2).min(segs)];
        let t2 = t * t;
        let t3 = t2 * t;
        let mut p = [0.0f32; 3];
        for c in 0..3 {
            p[c] = 0.5
                * ((2.0 * p1[c])
                    + (-p0[c] + p2[c]) * t
                    + (2.0 * p0[c] - 5.0 * p1[c] + 4.0 * p2[c] - p3[c]) * t2
                    + (-p0[c] + 3.0 * p1[c] - 3.0 * p2[c] + p3[c]) * t3);
        }
        res.push(p);
    }
    res
}

fn lerp_radii(ctrl_r: &[(f32, f32)], out_len: usize) -> Vec<(f32, f32)> {
    let segs = ctrl_r.len() - 1;
    (0..out_len)
        .map(|step| {
            let u = (step as f32 / (out_len - 1) as f32) * (segs as f32);
            let idx = (u.floor() as usize).min(segs - 1);
            let t = u - idx as f32;
            let (a0, b0) = ctrl_r[idx];
            let (a1, b1) = ctrl_r[(idx + 1).min(segs)];
            (a0 + (a1 - a0) * t, b0 + (b1 - b0) * t)
        })
        .collect()
}

pub fn default_rest_bone_origins(stature_m: f32) -> [[f32; 3]; HARING_BONE_COUNT] {
    let s = stature_m / 1.65;
    let m = |v: [f32; 3]| [v[0] * s, v[1] * s, v[2] * s];
    [
        m([0.0, 0.825, 0.0]),    // 0 Pelvis
        m([0.0, 0.960, 0.0]),    // 1 Spine
        m([0.0, 1.180, 0.0]),    // 2 Chest
        m([0.0, 1.385, 0.0]),    // 3 Head
        m([0.155, 1.305, 0.0]),  // 4 UpperArmL
        m([0.275, 1.155, 0.02]), // 5 ForearmL
        m([0.380, 0.960, 0.05]), // 6 HandL
        m([-0.155, 1.305, 0.0]), // 7 UpperArmR
        m([-0.275, 1.155, 0.02]),// 8 ForearmR
        m([-0.380, 0.960, 0.05]),// 9 HandR
        m([0.100, 0.820, 0.0]),  // 10 ThighL
        m([0.112, 0.440, 0.02]), // 11 ShankL
        m([0.120, 0.082, -0.005]),// 12 FootL
        m([-0.100, 0.820, 0.0]), // 13 ThighR
        m([-0.112, 0.440, 0.02]),// 14 ShankR
        m([-0.120, 0.082, -0.005]),// 15 FootR
    ]
}

/// Computes position-welded area-weighted smooth normals so identical spatial vertices share
/// an identical normalized outward normal (`0.0` normal seam split on Inverted Hull extrusion).
pub fn weld_smooth_normals(positions: &[[f32; 3]], tris: &[[u32; 3]]) -> Vec<[f32; 3]> {
    let mut acc = vec![[0.0f32; 3]; positions.len()];
    for &[i0, i1, i2] in tris {
        let p0 = positions[i0 as usize];
        let p1 = positions[i1 as usize];
        let p2 = positions[i2 as usize];
        let fnrm = cross3(sub3(p1, p0), sub3(p2, p0));
        for idx in [i0 as usize, i1 as usize, i2 as usize] {
            acc[idx] = add3(acc[idx], fnrm);
        }
    }
    let mut bucket: HashMap<(i32, i32, i32), [f32; 3]> = HashMap::with_capacity(positions.len());
    let key_of = |p: [f32; 3]| {
        (
            (p[0] * 100_000.0).round() as i32,
            (p[1] * 100_000.0).round() as i32,
            (p[2] * 100_000.0).round() as i32,
        )
    };
    for (p, n) in positions.iter().zip(acc.iter()) {
        let e = bucket.entry(key_of(*p)).or_insert([0.0; 3]);
        *e = add3(*e, *n);
    }
    positions
        .iter()
        .map(|p| norm3(*bucket.get(&key_of(*p)).unwrap_or(&[0.0, 1.0, 0.0])))
        .collect()
}

/// Builds a pure-Rust watertight closed-manifold tubular Keith Haring dancer asset matching
/// the Sketchfab 5-dancer proportions (`~1,202 V / ~2,356 T` per dancer at `RenderLod0`,
/// `320 V / 616 T` per dancer at `PhysicsCage`).
pub fn build_haring_tubular_mesh(spec: &HaringParametricSpec, lod: HaringLod) -> HaringMeshAsset {
    let s = spec.stature_m / 1.65;
    let bones = default_rest_bone_origins(spec.stature_m);

    let (head_s, head_r, torso_s, torso_r, arm_s, arm_r, leg_s, leg_r) = match lod {
        HaringLod::RenderLod0 => (14usize, 13usize, 16usize, 13usize, 10usize, 15usize, 10usize, 19usize),
        HaringLod::PhysicsCage => (8usize, 6usize, 8usize, 7usize, 6usize, 8usize, 6usize, 9usize),
    };

    let mut positions = Vec::new();
    let mut body_indices = Vec::new();
    let mut joints = Vec::new();
    let mut weights = Vec::new();

    // 1. Sculpted Head + Slender Neck continuous closed manifold
    let head_ctrl = [
        [0.0, 1.335 * s, -0.004 * s],
        [0.0, 1.385 * s, -0.002 * s],
        [0.0, 1.418 * s, 0.0],
        [0.0, 1.460 * s, 0.004 * s],
        [0.0, 1.530 * s, 0.006 * s],
        [0.0, 1.600 * s, 0.004 * s],
        [0.0, 1.648 * s, 0.0],
    ];
    let head_radii_ctrl = [
        (0.064 * s, 0.058 * s),
        (spec.neck_r_m * s, spec.neck_r_m * s),
        (0.062 * s, 0.060 * s),
        (spec.head_rx_m * 0.88 * s, spec.head_rz_m * 0.88 * s),
        (spec.head_rx_m * s, spec.head_rz_m * s),
        (spec.head_rx_m * 0.86 * s, spec.head_rz_m * 0.86 * s),
        (spec.head_rx_m * 0.48 * s, spec.head_rz_m * 0.48 * s),
    ];
    let head_pts = catmull_rom_sample(&head_ctrl, head_r);
    let head_rad = lerp_radii(&head_radii_ctrl, head_r);
    let head_st = build_parallel_transport_stations(&head_pts, &head_rad, Some([1.0, 0.0, 0.0]));
    let tri0 = body_indices.len();
    append_closed_tube(
        &head_st,
        head_s,
        &[
            (HaringBone::Chest as usize, bones[2], bones[3]),
            (HaringBone::Head as usize, bones[3], [0.0, 1.66 * s, 0.0]),
        ],
        &mut positions,
        &mut body_indices,
        &mut joints,
        &mut weights,
    );
    ensure_outward_component_winding(&positions, &mut body_indices, tri0);

    // 2. Sculpted Athletic Torso (Pelvis -> Slim Waist -> Broad Chest -> Shoulders)
    let torso_ctrl = [
        [0.0, 0.775 * s, 0.0],
        [0.0, 0.840 * s, -0.005 * s],
        [0.0, 0.960 * s, 0.006 * s],
        [0.0, 1.075 * s, 0.004 * s],
        [0.0, 1.215 * s, -0.004 * s],
        [0.0, 1.325 * s, -0.006 * s],
        [0.0, 1.385 * s, -0.004 * s],
    ];
    let torso_radii_ctrl = [
        (0.088 * s, 0.068 * s),
        (0.132 * s, 0.090 * s),
        (0.114 * s, 0.080 * s),
        (0.106 * s, 0.078 * s),
        (0.142 * s, 0.094 * s),
        (0.168 * s, 0.090 * s),
        (0.092 * s, 0.066 * s),
    ];
    let torso_pts = catmull_rom_sample(&torso_ctrl, torso_r);
    let torso_rad = lerp_radii(&torso_radii_ctrl, torso_r);
    let torso_st = build_parallel_transport_stations(&torso_pts, &torso_rad, Some([1.0, 0.0, 0.0]));
    let tri0 = body_indices.len();
    append_closed_tube(
        &torso_st,
        torso_s,
        &[
            (HaringBone::Pelvis as usize, [0.0, 0.76 * s, 0.0], bones[1]),
            (HaringBone::Spine as usize, bones[1], bones[2]),
            (HaringBone::Chest as usize, bones[2], bones[3]),
        ],
        &mut positions,
        &mut body_indices,
        &mut joints,
        &mut weights,
    );
    ensure_outward_component_winding(&positions, &mut body_indices, tri0);

    // 3. Left & Right Seamless Rubber-Hose Arms + Mitten Hands
    for (side, up_b, fo_b, ha_b) in [
        (1.0f32, HaringBone::UpperArmL as usize, HaringBone::ForearmL as usize, HaringBone::HandL as usize),
        (-1.0f32, HaringBone::UpperArmR as usize, HaringBone::ForearmR as usize, HaringBone::HandR as usize),
    ] {
        let arm_ctrl = [
            [side * 0.130 * s, 1.300 * s, 0.0],
            [side * 0.195 * s, 1.255 * s, 0.005 * s],
            [side * 0.275 * s, 1.155 * s, 0.020 * s],
            [side * 0.340 * s, 1.045 * s, 0.042 * s],
            [side * 0.382 * s, 0.945 * s, 0.055 * s],
            [side * 0.398 * s, 0.875 * s, 0.062 * s],
        ];
        let ar = spec.arm_radius_m * s;
        let hr = spec.hand_radius_m * s;
        let arm_rad_ctrl = [
            (ar * 0.96, ar * 0.96),
            (ar * 1.04, ar * 1.04),
            (ar * 0.95, ar * 0.95),
            (ar * 0.90, ar * 0.90),
            (hr * 0.96, hr * 0.82),
            (hr * 0.88, hr * 0.72),
        ];
        let arm_pts = catmull_rom_sample(&arm_ctrl, arm_r);
        let arm_rad = lerp_radii(&arm_rad_ctrl, arm_r);
        let arm_st = build_parallel_transport_stations(&arm_pts, &arm_rad, None);
        let tri0 = body_indices.len();
        append_closed_tube(
            &arm_st,
            arm_s,
            &[
                (HaringBone::Chest as usize, bones[2], bones[up_b]),
                (up_b, bones[up_b], bones[fo_b]),
                (fo_b, bones[fo_b], bones[ha_b]),
                (ha_b, bones[ha_b], arm_ctrl[5]),
            ],
            &mut positions,
            &mut body_indices,
            &mut joints,
            &mut weights,
        );
        ensure_outward_component_winding(&positions, &mut body_indices, tri0);
    }

    // 4. Left & Right Seamless Legs + Forward-Pointing L-Shaped Rounded Haring Feet
    for (side, th_b, sh_b, ft_b) in [
        (1.0f32, HaringBone::ThighL as usize, HaringBone::ShankL as usize, HaringBone::FootL as usize),
        (-1.0f32, HaringBone::ThighR as usize, HaringBone::ShankR as usize, HaringBone::FootR as usize),
    ] {
        let leg_ctrl = [
            [side * 0.098 * s, 0.835 * s, 0.0],
            [side * 0.105 * s, 0.640 * s, 0.015 * s],
            [side * 0.112 * s, 0.440 * s, 0.022 * s],
            [side * 0.117 * s, 0.240 * s, 0.005 * s],
            [side * 0.120 * s, 0.088 * s, -0.005 * s],
            [side * 0.120 * s, 0.044 * s, 0.018 * s],
            [side * 0.122 * s, 0.041 * s, 0.085 * s],
            [side * 0.124 * s, 0.039 * s, 0.155 * s],
            [side * 0.124 * s, 0.035 * s, 0.205 * s],
        ];
        let tr = spec.thigh_radius_m * s;
        let ar = spec.ankle_radius_m * s;
        let fw = spec.foot_width_m * 0.5 * s;
        let fh = spec.foot_height_m * 0.5 * s;
        let leg_rad_ctrl = [
            (tr * 1.02, tr * 1.02),
            (tr * 0.96, tr * 0.96),
            (ar * 1.14, ar * 1.14),
            (ar * 1.05, ar * 1.05),
            (ar * 0.98, ar * 1.02),
            (fw * 0.96, fh * 1.06),
            (fw, fh),
            (fw * 1.02, fh * 0.92),
            (fw * 0.72, fh * 0.68),
        ];
        let leg_pts = catmull_rom_sample(&leg_ctrl, leg_r);
        let leg_rad = lerp_radii(&leg_rad_ctrl, leg_r);
        let leg_st = build_parallel_transport_stations(&leg_pts, &leg_rad, Some([1.0, 0.0, 0.0]));
        let tri0 = body_indices.len();
        append_closed_tube(
            &leg_st,
            leg_s,
            &[
                (HaringBone::Pelvis as usize, bones[0], bones[th_b]),
                (th_b, bones[th_b], bones[sh_b]),
                (sh_b, bones[sh_b], bones[ft_b]),
                (ft_b, bones[ft_b], [side * 0.124 * s, 0.035 * s, 0.215 * s]),
            ],
            &mut positions,
            &mut body_indices,
            &mut joints,
            &mut weights,
        );
        ensure_outward_component_winding(&positions, &mut body_indices, tri0);
    }

    // 5. Optional 6 low-poly air-gapped floating motion ticks for RenderLod0
    let mut tick_positions = Vec::new();
    let mut tick_indices = Vec::new();
    if lod == HaringLod::RenderLod0 {
        let mut dummy_j = Vec::new();
        let mut dummy_w = Vec::new();
        let tick_r = spec.tick_radius_m * s;
        let tick_defs = [
            [[0.495 * s, 0.99 * s, 0.055 * s], [0.525 * s, 0.93 * s, 0.055 * s], [0.495 * s, 0.87 * s, 0.055 * s]],
            [[0.455 * s, 1.05 * s, 0.055 * s], [0.485 * s, 1.00 * s, 0.055 * s], [0.460 * s, 0.94 * s, 0.055 * s]],
            [[-0.495 * s, 0.99 * s, 0.055 * s], [-0.525 * s, 0.93 * s, 0.055 * s], [-0.495 * s, 0.87 * s, 0.055 * s]],
            [[-0.455 * s, 1.05 * s, 0.055 * s], [-0.485 * s, 1.00 * s, 0.055 * s], [-0.460 * s, 0.94 * s, 0.055 * s]],
            [[0.235 * s, 0.22 * s, 0.02 * s], [0.260 * s, 0.15 * s, 0.02 * s], [0.235 * s, 0.08 * s, 0.02 * s]],
            [[-0.235 * s, 0.22 * s, 0.02 * s], [-0.260 * s, 0.15 * s, 0.02 * s], [-0.235 * s, 0.08 * s, 0.02 * s]],
        ];
        for tpts in tick_defs {
            let st = build_parallel_transport_stations(&tpts, &[(tick_r, tick_r); 3], None);
            let t0 = tick_indices.len();
            append_closed_tube(
                &st,
                6,
                &[(0, bones[0], bones[0])],
                &mut tick_positions,
                &mut tick_indices,
                &mut dummy_j,
                &mut dummy_w,
            );
            ensure_outward_component_winding(&tick_positions, &mut tick_indices, t0);
        }
    }

    let smooth_normals = weld_smooth_normals(&positions, &body_indices);
    HaringMeshAsset {
        lod,
        positions,
        smooth_normals,
        body_indices,
        tick_positions,
        tick_indices,
        joints,
        weights,
        rest_bone_origins: bones,
        outline_margin_m: spec.outline_margin_m,
    }
}

/// Builds a smooth-normal Inverted Hull shell (`p' = p + outline_margin_m * n_smooth`) with
/// flipped winding `(i0, i2, i1)` so front-face culling draws a seamless outer `#000000` ink outline.
pub fn build_inverted_hull(
    positions: &[[f32; 3]],
    smooth_normals: &[[f32; 3]],
    indices: &[[u32; 3]],
    outline_margin_m: f32,
) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let hull_pos = positions
        .iter()
        .zip(smooth_normals.iter())
        .map(|(p, n)| add3(*p, scale3(*n, outline_margin_m)))
        .collect();
    let hull_tris = indices.iter().map(|t| [t[0], t[2], t[1]]).collect();
    (hull_pos, hull_tris)
}

#[inline]
fn quat_from_pyr([pitch, yaw, roll]: [f32; 3]) -> [f32; 4] {
    // Intrinsic Y(yaw) -> X(pitch) -> Z(roll)
    let (sy, cy) = (0.5 * yaw).sin_cos();
    let (sp, cp) = (0.5 * pitch).sin_cos();
    let (sr, cr) = (0.5 * roll).sin_cos();
    [
        cy * sp * cr + sy * cp * sr,
        sy * cp * cr - cy * sp * sr,
        cy * cp * sr - sy * sp * cr,
        cy * cp * cr + sy * sp * sr,
    ]
}

#[inline]
fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
        a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
        a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
        a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
    ]
}

#[inline]
fn quat_rot(q: [f32; 4], v: [f32; 3]) -> [f32; 3] {
    let qv = [q[0], q[1], q[2]];
    let t = scale3(cross3(qv, v), 2.0);
    add3(add3(v, scale3(t, q[3])), cross3(qv, t))
}

#[derive(Clone, Copy)]
struct DualQuat {
    real: [f32; 4],
    dual: [f32; 4],
}

impl DualQuat {
    fn from_rt(q: [f32; 4], t: [f32; 3]) -> Self {
        let tq = [t[0], t[1], t[2], 0.0];
        let d = quat_mul(tq, q);
        Self {
            real: q,
            dual: [0.5 * d[0], 0.5 * d[1], 0.5 * d[2], 0.5 * d[3]],
        }
    }

    fn transform(&self, p: [f32; 3]) -> [f32; 3] {
        let len = (self.real[0] * self.real[0]
            + self.real[1] * self.real[1]
            + self.real[2] * self.real[2]
            + self.real[3] * self.real[3])
            .sqrt()
            .max(1e-8);
        let r = self.real.map(|v| v / len);
        let d = self.dual.map(|v| v / len);
        let t_quat = quat_mul(d, [-r[0], -r[1], -r[2], r[3]]);
        let t = [2.0 * t_quat[0], 2.0 * t_quat[1], 2.0 * t_quat[2]];
        add3(quat_rot(r, p), t)
    }
}

/// Evaluates world `(rotation_quat, world_joint_origin)` for all 16 Haring bones via FK.
pub fn eval_skeleton_bone_frames(
    rest: &[[f32; 3]; HARING_BONE_COUNT],
    pose: &HaringSkeletonPose,
) -> [([f32; 4], [f32; 3]); HARING_BONE_COUNT] {
    let mut frames = [([0.0, 0.0, 0.0, 1.0f32], [0.0f32; 3]); HARING_BONE_COUNT];

    let step = |parent_idx: usize, idx: usize, local_pyr: [f32; 3], frames: &mut [([f32; 4], [f32; 3]); HARING_BONE_COUNT]| {
        let (pq, po) = frames[parent_idx];
        let offset = sub3(rest[idx], rest[parent_idx]);
        let world_o = add3(po, quat_rot(pq, offset));
        let world_q = quat_mul(pq, quat_from_pyr(local_pyr));
        frames[idx] = (world_q, world_o);
    };

    let root_q = quat_from_pyr(pose.root_rot_pyr);
    let root_o = add3(rest[0], pose.root_pos_m);
    frames[0] = (root_q, root_o);

    step(0, 1, pose.spine_pyr, &mut frames);
    step(1, 2, pose.chest_pyr, &mut frames);
    step(2, 3, pose.head_pyr, &mut frames);

    // Left arm (positive bend lifts forearm forward/inward smoothly)
    step(2, 4, pose.shoulder_l_pyr, &mut frames);
    step(4, 5, [-pose.elbow_l_bend, 0.0, 0.0], &mut frames);
    step(5, 6, [pose.wrist_l_bend, 0.0, 0.0], &mut frames);

    // Right arm
    step(2, 7, pose.shoulder_r_pyr, &mut frames);
    step(7, 8, [-pose.elbow_r_bend, 0.0, 0.0], &mut frames);
    step(8, 9, [pose.wrist_r_bend, 0.0, 0.0], &mut frames);

    // Left leg (+X bends knee backward in our convention: pitch > 0 bends shin back)
    step(0, 10, pose.hip_l_pyr, &mut frames);
    step(10, 11, [pose.knee_l_bend, 0.0, 0.0], &mut frames);
    step(11, 12, [pose.ankle_l_bend, 0.0, 0.0], &mut frames);

    // Right leg
    step(0, 13, pose.hip_r_pyr, &mut frames);
    step(13, 14, [pose.knee_r_bend, 0.0, 0.0], &mut frames);
    step(14, 15, [pose.ankle_r_bend, 0.0, 0.0], &mut frames);

    frames
}

impl HaringMeshAsset {
    /// Counts directed edges that lack an opposite twin `(v, u)`. Strictly `0` for closed watertight manifolds.
    pub fn open_boundary_edge_count(&self) -> usize {
        let mut counts: HashMap<(u32, u32), i32> = HashMap::with_capacity(self.body_indices.len() * 3);
        for &[a, b, c] in &self.body_indices {
            for (u, v) in [(a, b), (b, c), (c, a)] {
                let key = if u < v { (u, v) } else { (v, u) };
                let dir = if u < v { 1 } else { -1 };
                *counts.entry(key).or_insert(0) += dir;
            }
        }
        counts.values().filter(|&&v| v != 0).count()
    }

    /// Maximum normal discrepancy between any two vertices at the same spatial location (`0.0` expected).
    pub fn max_welded_normal_mismatch(&self) -> f32 {
        let mut first: HashMap<(i32, i32, i32), [f32; 3]> = HashMap::with_capacity(self.positions.len());
        let mut max_err = 0.0f32;
        for (p, n) in self.positions.iter().zip(self.smooth_normals.iter()) {
            let key = (
                (p[0] * 100_000.0).round() as i32,
                (p[1] * 100_000.0).round() as i32,
                (p[2] * 100_000.0).round() as i32,
            );
            if let Some(prev) = first.get(&key) {
                let err = (n[0] - prev[0]).abs().max((n[1] - prev[1]).abs()).max((n[2] - prev[2]).abs());
                if err > max_err {
                    max_err = err;
                }
            } else {
                first.insert(key, *n);
            }
        }
        max_err
    }

    /// Evaluates Dual Quaternion Skinning + volume-preserving `det(S) == 1.0` squash-and-stretch,
    /// returning `(deformed_positions, recomputed_smooth_normals)`.
    pub fn skin_mesh_dqs(&self, pose: &HaringSkeletonPose) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let frames = eval_skeleton_bone_frames(&self.rest_bone_origins, pose);
        let mut dqs = [DualQuat {
            real: [0.0, 0.0, 0.0, 1.0],
            dual: [0.0; 4],
        }; HARING_BONE_COUNT];
        for i in 0..HARING_BONE_COUNT {
            let (q, world_o) = frames[i];
            let rot_rest = quat_rot(q, self.rest_bone_origins[i]);
            let trans = sub3(world_o, rot_rest);
            dqs[i] = DualQuat::from_rt(q, trans);
        }

        let sy = pose.squash_y.clamp(0.75, 1.35);
        let sxz = (1.0 / sy).sqrt();
        let pivot = frames[0].1;

        let mut out_pos = Vec::with_capacity(self.positions.len());
        for (idx, &p) in self.positions.iter().enumerate() {
            let jb = self.joints[idx];
            let wb = self.weights[idx];
            let r0 = dqs[jb[0] as usize].real;
            let mut blend_r = [0.0f32; 4];
            let mut blend_d = [0.0f32; 4];
            for k in 0..4 {
                let w = wb[k];
                if w <= 0.0 {
                    continue;
                }
                let dq = dqs[jb[k] as usize];
                let sign = if (r0[0] * dq.real[0]
                    + r0[1] * dq.real[1]
                    + r0[2] * dq.real[2]
                    + r0[3] * dq.real[3])
                    < 0.0
                {
                    -w
                } else {
                    w
                };
                for c in 0..4 {
                    blend_r[c] += dq.real[c] * sign;
                    blend_d[c] += dq.dual[c] * sign;
                }
            }
            let blended = DualQuat {
                real: blend_r,
                dual: blend_d,
            };
            let mut wp = blended.transform(p);
            if (sy - 1.0).abs() > 1e-5 {
                let rel = sub3(wp, pivot);
                wp = [
                    pivot[0] + rel[0] * sxz,
                    pivot[1] + rel[1] * sy,
                    pivot[2] + rel[2] * sxz,
                ];
            }
            out_pos.push(wp);
        }
        let out_norm = weld_smooth_normals(&out_pos, &self.body_indices);
        (out_pos, out_norm)
    }
}

fn closest_point_barycentric(p: [f32; 3], a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> ([f32; 3], [f32; 3], f32) {
    let ab = sub3(b, a);
    let ac = sub3(c, a);
    let ap = sub3(p, a);
    let d1 = dot3(ab, ap);
    let d2 = dot3(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        let d = sub3(p, a);
        return (a, [1.0, 0.0, 0.0], dot3(d, d));
    }
    let bp = sub3(p, b);
    let d3 = dot3(ab, bp);
    let d4 = dot3(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        let d = sub3(p, b);
        return (b, [0.0, 1.0, 0.0], dot3(d, d));
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3).max(1e-8);
        let q = add3(a, scale3(ab, v));
        let d = sub3(p, q);
        return (q, [1.0 - v, v, 0.0], dot3(d, d));
    }
    let cp = sub3(p, c);
    let d5 = dot3(ab, cp);
    let d6 = dot3(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        let d = sub3(p, c);
        return (c, [0.0, 0.0, 1.0], dot3(d, d));
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6).max(1e-8);
        let q = add3(a, scale3(ac, w));
        let d = sub3(p, q);
        return (q, [1.0 - w, 0.0, w], dot3(d, d));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6)).max(1e-8);
        let q = add3(b, scale3(sub3(c, b), w));
        let d = sub3(p, q);
        return (q, [0.0, 1.0 - w, w], dot3(d, d));
    }
    let denom = 1.0 / (va + vb + vc).max(1e-8);
    let v = vb * denom;
    let w = vc * denom;
    let u = 1.0 - v - w;
    let q = add3(scale3(a, u), add3(scale3(b, v), scale3(c, w)));
    let d = sub3(p, q);
    (q, [u, v, w], dot3(d, d))
}

impl CageBinding {
    /// Binds every high-detail render vertex to its nearest coarse cage triangle in rest pose.
    pub fn bind(cage: &HaringMeshAsset, render: &HaringMeshAsset) -> Self {
        let tri_normals: Vec<[f32; 3]> = cage
            .body_indices
            .iter()
            .map(|&[i0, i1, i2]| {
                norm3(cross3(
                    sub3(cage.positions[i1 as usize], cage.positions[i0 as usize]),
                    sub3(cage.positions[i2 as usize], cage.positions[i0 as usize]),
                ))
            })
            .collect();

        let mut entries = Vec::with_capacity(render.positions.len());
        for &p in &render.positions {
            let mut best_ti = 0usize;
            let mut best_bary = [1.0, 0.0, 0.0f32];
            let mut best_d2 = f32::INFINITY;
            let mut best_off = 0.0f32;
            for (ti, &[i0, i1, i2]) in cage.body_indices.iter().enumerate() {
                let (q, bary, d2) = closest_point_barycentric(
                    p,
                    cage.positions[i0 as usize],
                    cage.positions[i1 as usize],
                    cage.positions[i2 as usize],
                );
                if d2 < best_d2 {
                    best_d2 = d2;
                    best_ti = ti;
                    best_bary = bary;
                    best_off = dot3(sub3(p, q), tri_normals[ti]);
                }
            }
            entries.push(CageBindEntry {
                tri_idx: best_ti,
                bary: best_bary,
                normal_offset: best_off,
            });
        }
        Self { entries }
    }

    /// Deforms `render` vertices from the solved `cage_positions` (e.g. after NeDO + DAT).
    pub fn deform_render_from_cage(
        &self,
        cage: &HaringMeshAsset,
        cage_positions: &[[f32; 3]],
        render: &HaringMeshAsset,
    ) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let mut out_pos = Vec::with_capacity(self.entries.len());
        for entry in &self.entries {
            let [i0, i1, i2] = cage.body_indices[entry.tri_idx];
            let a = cage_positions[i0 as usize];
            let b = cage_positions[i1 as usize];
            let c = cage_positions[i2 as usize];
            let n = norm3(cross3(sub3(b, a), sub3(c, a)));
            let base = add3(
                scale3(a, entry.bary[0]),
                add3(scale3(b, entry.bary[1]), scale3(c, entry.bary[2])),
            );
            out_pos.push(add3(base, scale3(n, entry.normal_offset)));
        }
        let out_n = weld_smooth_normals(&out_pos, &render.body_indices);
        (out_pos, out_n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tubular_mesh_hits_sketchfab_budget_zero_open_edges_and_welded_normals() {
        let spec = HaringParametricSpec::default();
        let lod0 = build_haring_tubular_mesh(&spec, HaringLod::RenderLod0);
        let cage = build_haring_tubular_mesh(&spec, HaringLod::PhysicsCage);

        assert_eq!(lod0.open_boundary_edge_count(), 0);
        assert_eq!(cage.open_boundary_edge_count(), 0);
        assert_eq!(lod0.max_welded_normal_mismatch(), 0.0);
        assert_eq!(cage.max_welded_normal_mismatch(), 0.0);

        let crew_v = (lod0.positions.len() + lod0.tick_positions.len()) * 5;
        let crew_t = (lod0.body_indices.len() + lod0.tick_indices.len()) * 5;
        assert!(
            (5310..=6490).contains(&crew_v),
            "5-crew RenderLod0 vertices {crew_v} outside 5900 +/- 10%"
        );
        assert!(
            (10530..=12870).contains(&crew_t),
            "5-crew RenderLod0 triangles {crew_t} outside 11700 +/- 10%"
        );
        assert_eq!(cage.positions.len(), 320);

        let pose = HaringSkeletonPose {
            shoulder_l_pyr: [-0.9, 0.0, 0.3],
            elbow_l_bend: 0.7,
            hip_r_pyr: [-0.6, 0.0, -0.15],
            knee_r_bend: 0.85,
            squash_y: 1.08,
            ..Default::default()
        };
        let (skinned_pos, skinned_nrm) = lod0.skin_mesh_dqs(&pose);
        assert_eq!(skinned_pos.len(), lod0.positions.len());
        let (hull_pos, hull_tris) =
            build_inverted_hull(&skinned_pos, &skinned_nrm, &lod0.body_indices, spec.outline_margin_m);
        assert_eq!(hull_pos.len(), lod0.positions.len());
        assert_eq!(hull_tris.len(), lod0.body_indices.len());

        let bind = CageBinding::bind(&cage, &lod0);
        let (cage_pos, _) = cage.skin_mesh_dqs(&pose);
        let (deformed_render, _) = bind.deform_render_from_cage(&cage, &cage_pos, &lod0);
        assert_eq!(deformed_render.len(), lod0.positions.len());
    }
}
