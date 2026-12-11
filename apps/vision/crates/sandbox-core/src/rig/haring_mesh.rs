//! Watertight closed-manifold tubular 3D Keith Haring dancer mesh builder, position-welded
//! smooth normals, 22-bone Dual Quaternion Skinning (DQS), smooth-normal Inverted Hull with
//! inner-crease attenuation, and coarse-cage barycentric binding for `NeDO + DAT`.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, TAU};

use serde::{Deserialize, Serialize};

use super::haring_dancer_sc::{
    calibrated_slot_parametric_spec, HaringParametricSpec, HARING_CALIBRATED_INK_THRESH_5,
    HARING_CALIBRATED_JFA_BIAS_5_PX, HARING_CALIBRATED_OUTLINE_5_M,
};

/// Returns calibrated JFA composite outline profile `(ow_m, bias_px, ink_thresh)` for slot `0..5`.
pub fn calibrated_slot_jfa_params(slot_index: usize) -> (f32, f32, f32) {
    let i = slot_index % 5;
    (
        HARING_CALIBRATED_OUTLINE_5_M[i],
        HARING_CALIBRATED_JFA_BIAS_5_PX[i],
        HARING_CALIBRATED_INK_THRESH_5[i],
    )
}

/// Builds a calibrated per-slot watertight tubular mesh for dancer `slot_index % 5`.
pub fn build_calibrated_slot_tubular_mesh(slot_index: usize, lod: HaringLod) -> HaringMeshAsset {
    let spec = calibrated_slot_parametric_spec(slot_index);
    build_haring_tubular_mesh(&spec, lod)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HaringLod {
    /// ~1,202 V / ~2,356 T per dancer (5 dancers = ~6,010 V / ~11,780 T matching 5.9k / 11.7k reference budget).
    RenderLod0,
    /// High-curvature V2 rig: 2,372 V / 4,696 T per dancer (5 dancers = 11,860 V / 23,480 T, 20/18 radial + 4-ring domes).
    RenderHigh,
    /// ~320 V / ~616 T per dancer (5 dancers = 1,600 V / 3,080 T coarse cage for NeDO + DAT).
    PhysicsCage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum HaringBone {
    Hips = 0,
    Spine = 1,
    Chest = 2,
    UpperChest = 3,
    Neck = 4,
    Head = 5,
    LeftShoulder = 6,
    LeftUpperArm = 7,
    LeftLowerArm = 8,
    LeftHand = 9,
    RightShoulder = 10,
    RightUpperArm = 11,
    RightLowerArm = 12,
    RightHand = 13,
    LeftUpperLeg = 14,
    LeftLowerLeg = 15,
    LeftFoot = 16,
    LeftToes = 17,
    RightUpperLeg = 18,
    RightLowerLeg = 19,
    RightFoot = 20,
    RightToes = 21,
}

pub const HARING_BONE_COUNT: usize = 22;

/// Explicit Mixamo / VRM 1.0 parent index table matching `HaringBone` `0..22`.
pub const HARING_BONE_PARENTS: [Option<usize>; HARING_BONE_COUNT] = [
    None,     // 0 Hips
    Some(0),  // 1 Spine
    Some(1),  // 2 Chest
    Some(2),  // 3 UpperChest
    Some(3),  // 4 Neck
    Some(4),  // 5 Head
    Some(3),  // 6 LeftShoulder
    Some(6),  // 7 LeftUpperArm
    Some(7),  // 8 LeftLowerArm
    Some(8),  // 9 LeftHand
    Some(3),  // 10 RightShoulder
    Some(10), // 11 RightUpperArm
    Some(11), // 12 RightLowerArm
    Some(12), // 13 RightHand
    Some(0),  // 14 LeftUpperLeg
    Some(14), // 15 LeftLowerLeg
    Some(15), // 16 LeftFoot
    Some(16), // 17 LeftToes
    Some(0),  // 18 RightUpperLeg
    Some(18), // 19 RightLowerLeg
    Some(19), // 20 RightFoot
    Some(20), // 21 RightToes
];

/// Full 3D 22-bone unit-quaternion pose (`[x, y, z, w]`) enabling axial forearm/shin twist,
/// chain-folded `.vrma` playback, Soft-Reach IK, and `h=0.12s` spring inertialization.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HaringQuatPose22 {
    pub root_pos_m: [f32; 3],
    pub local_quats: [[f32; 4]; HARING_BONE_COUNT],
    pub squash_y: f32,
    pub aerial_y_m: f32,
}

impl Default for HaringQuatPose22 {
    fn default() -> Self {
        Self {
            root_pos_m: [0.0, 0.0, 0.0],
            local_quats: [[0.0, 0.0, 0.0, 1.0]; HARING_BONE_COUNT],
            squash_y: 1.0,
            aerial_y_m: 0.0,
        }
    }
}

/// Articulated V2 22-bone dance pose in world/stage space (metres, Y-up, +Z forward, +X left).
/// Angles are `[pitch_rad, yaw_rad, roll_rad]` in each joint's local anatomical frame.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HaringSkeletonPose {
    pub root_pos_m: [f32; 3],
    pub root_rot_pyr: [f32; 3],
    pub spine_pyr: [f32; 3],
    pub chest_pyr: [f32; 3],
    #[serde(default)]
    pub upper_chest_pyr: [f32; 3],
    #[serde(default)]
    pub neck_pyr: [f32; 3],
    pub head_pyr: [f32; 3],
    #[serde(default)]
    pub clavicle_l_pyr: [f32; 3],
    pub shoulder_l_pyr: [f32; 3],
    pub elbow_l_bend: f32,
    pub wrist_l_bend: f32,
    #[serde(default)]
    pub clavicle_r_pyr: [f32; 3],
    pub shoulder_r_pyr: [f32; 3],
    pub elbow_r_bend: f32,
    pub wrist_r_bend: f32,
    pub hip_l_pyr: [f32; 3],
    pub knee_l_bend: f32,
    pub ankle_l_bend: f32,
    #[serde(default)]
    pub toes_l_bend: f32,
    pub hip_r_pyr: [f32; 3],
    pub knee_r_bend: f32,
    pub ankle_r_bend: f32,
    #[serde(default)]
    pub toes_r_bend: f32,
    /// Volume-preserving vertical squash-and-stretch factor (`det(S) = 1.0`).
    pub squash_y: f32,
    /// Intentional aerial clearance above `y = 0` for hop peaks (default `0.0` grounded).
    #[serde(default)]
    pub aerial_y_m: f32,
}

impl Default for HaringSkeletonPose {
    fn default() -> Self {
        Self {
            root_pos_m: [0.0, 0.0, 0.0],
            root_rot_pyr: [0.0, 0.0, 0.0],
            spine_pyr: [0.0, 0.0, 0.0],
            chest_pyr: [0.0, 0.0, 0.0],
            upper_chest_pyr: [0.0, 0.0, 0.0],
            neck_pyr: [0.0, 0.0, 0.0],
            head_pyr: [0.0, 0.0, 0.0],
            clavicle_l_pyr: [0.0, 0.0, 0.0],
            shoulder_l_pyr: [0.0, 0.0, 0.0],
            elbow_l_bend: 0.0,
            wrist_l_bend: 0.0,
            clavicle_r_pyr: [0.0, 0.0, 0.0],
            shoulder_r_pyr: [0.0, 0.0, 0.0],
            elbow_r_bend: 0.0,
            wrist_r_bend: 0.0,
            hip_l_pyr: [0.0, 0.0, 0.0],
            knee_l_bend: 0.0,
            ankle_l_bend: 0.0,
            toes_l_bend: 0.0,
            hip_r_pyr: [0.0, 0.0, 0.0],
            knee_r_bend: 0.0,
            ankle_r_bend: 0.0,
            toes_r_bend: 0.0,
            squash_y: 1.0,
            aerial_y_m: 0.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HaringMeshAsset {
    pub lod: HaringLod,
    pub positions: Vec<[f32; 3]>,
    pub smooth_normals: Vec<[f32; 3]>,
    pub outline_scales: Vec<f32>,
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
            if p[1] < 0.001 && st.center[1] < 0.070 {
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

fn hermite_1d(ys: &[f32], out_len: usize) -> Vec<f32> {
    let n = ys.len();
    if n <= 1 || out_len <= 1 {
        return vec![ys.first().copied().unwrap_or(0.05); out_len.max(1)];
    }
    let segs = n - 1;
    let mut d = vec![0.0f32; segs];
    for i in 0..segs {
        d[i] = ys[i + 1] - ys[i];
    }
    let mut m = vec![0.0f32; n];
    m[0] = d[0];
    m[segs] = d[segs - 1];
    for i in 1..segs {
        if d[i - 1] * d[i] > 0.0 {
            m[i] = 2.0 / (1.0 / d[i - 1] + 1.0 / d[i]);
        }
    }
    for i in 0..segs {
        if d[i].abs() < 1e-8 {
            m[i] = 0.0;
            m[i + 1] = 0.0;
        } else {
            let a = m[i] / d[i];
            let b = m[i + 1] / d[i];
            let sq = a * a + b * b;
            if sq > 9.0 {
                let tau = 3.0 / sq.sqrt();
                m[i] = tau * a * d[i];
                m[i + 1] = tau * b * d[i];
            }
        }
    }
    (0..out_len)
        .map(|step| {
            let u = (step as f32 / (out_len - 1) as f32) * (segs as f32);
            let idx = (u.floor() as usize).min(segs - 1);
            let t = u - idx as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
            let h10 = t3 - 2.0 * t2 + t;
            let h01 = -2.0 * t3 + 3.0 * t2;
            let h11 = t3 - t2;
            (h00 * ys[idx] + h10 * m[idx] + h01 * ys[idx + 1] + h11 * m[idx + 1]).max(0.004)
        })
        .collect()
}

/// Fritsch-Carlson monotonic cubic Hermite (`C1`) radius profile with smooth cosine dome cap taper
/// (`u = 0.25, 0.50, 0.75, 1.0`) when `dome_cap_start` / `dome_cap_end` are enabled.
fn hermite_radii_with_domes(
    ctrl_r: &[(f32, f32)],
    out_len: usize,
    dome_cap_start: bool,
    dome_cap_end: bool,
) -> Vec<(f32, f32)> {
    let us: Vec<f32> = ctrl_r.iter().map(|r| r.0).collect();
    let vs: Vec<f32> = ctrl_r.iter().map(|r| r.1).collect();
    let ru = hermite_1d(&us, out_len);
    let rv = hermite_1d(&vs, out_len);
    let mut out: Vec<(f32, f32)> = ru.into_iter().zip(rv).collect();
    if out_len >= 10 {
        let dome_scales = [0.25f32, 0.50, 0.75].map(|u| (u * FRAC_PI_2).sin().max(0.28));
        if dome_cap_start {
            for k in 0..3 {
                out[k].0 *= dome_scales[k];
                out[k].1 *= dome_scales[k];
            }
        }
        if dome_cap_end {
            for k in 0..3 {
                let ri = out_len - 1 - k;
                out[ri].0 *= dome_scales[k];
                out[ri].1 *= dome_scales[k];
            }
        }
    }
    out
}

/// 22-bone Mixamo/VRM 1.0 horizontal T-pose rest origins (`1.320 m` V2 pop-art balanced proportion).
pub fn default_rest_bone_origins(stature_m: f32) -> [[f32; 3]; HARING_BONE_COUNT] {
    let s = stature_m / 1.320;
    let m = |v: [f32; 3]| [v[0] * s, v[1] * s, v[2] * s];
    [
        m([0.0, 0.580, 0.0]),     // 0 Hips
        m([0.0, 0.685, 0.004]),   // 1 Spine
        m([0.0, 0.800, 0.006]),   // 2 Chest
        m([0.0, 0.910, 0.004]),   // 3 UpperChest
        m([0.0, 1.005, 0.002]),   // 4 Neck
        m([0.0, 1.065, 0.004]),   // 5 Head
        m([0.088, 0.945, 0.0]),   // 6 LeftShoulder
        m([0.165, 0.955, 0.0]),   // 7 LeftUpperArm
        m([0.318, 0.955, 0.0]),   // 8 LeftLowerArm
        m([0.478, 0.955, 0.0]),   // 9 LeftHand
        m([-0.088, 0.945, 0.0]),  // 10 RightShoulder
        m([-0.165, 0.955, 0.0]),  // 11 RightUpperArm
        m([-0.318, 0.955, 0.0]),  // 12 RightLowerArm
        m([-0.478, 0.955, 0.0]),  // 13 RightHand
        m([0.112, 0.575, 0.0]),   // 14 LeftUpperLeg
        m([0.114, 0.325, 0.006]), // 15 LeftLowerLeg
        m([0.114, 0.076, -0.004]),// 16 LeftFoot
        m([0.114, 0.046, 0.088]), // 17 LeftToes
        m([-0.112, 0.575, 0.0]),  // 18 RightUpperLeg
        m([-0.114, 0.325, 0.006]),// 19 RightLowerLeg
        m([-0.114, 0.076, -0.004]),// 20 RightFoot
        m([-0.114, 0.046, 0.088]),// 21 RightToes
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

/// Builds a pure-Rust watertight closed-manifold V2 Keith Haring dancer asset (`1.320 m`,
/// 4.40-head proportion, 22-bone horizontal T-pose, Fritsch-Carlson Hermite radii, `PillFoot`
/// `min_y == 0.0`):
/// - `RenderLod0`: `1,202 V / 2,356 T` per dancer (`6,010 V / 11,780 T` for 5 crew),
/// - `RenderHigh`: `2,372 V / 4,696 T` per dancer (`11,860 V / 23,480 T` for 5 crew),
/// - `PhysicsCage`: `320 V / 616 T` per dancer for `NeDO + DAT`.
pub fn build_haring_tubular_mesh(spec: &HaringParametricSpec, lod: HaringLod) -> HaringMeshAsset {
    let s = spec.stature_m / 1.320;
    let bones = default_rest_bone_origins(spec.stature_m);

    let (head_s, head_r, torso_s, torso_r, arm_s, arm_r, leg_s, leg_r) = match lod {
        HaringLod::RenderLod0 => (14usize, 13usize, 16usize, 13usize, 10usize, 15usize, 10usize, 19usize),
        HaringLod::RenderHigh => (20usize, 17usize, 20usize, 17usize, 18usize, 19usize, 18usize, 22usize),
        HaringLod::PhysicsCage => (8usize, 6usize, 8usize, 7usize, 6usize, 8usize, 6usize, 9usize),
    };

    let mut positions = Vec::new();
    let mut body_indices = Vec::new();
    let mut joints = Vec::new();
    let mut weights = Vec::new();

    // 1. V2 Sculpted Head (0.300 m) + Thick Continuous Neck (0.086 m) -> 1.320 m crown
    let head_ctrl = [
        [0.0, 0.960 * s, 0.0],
        [0.0, 1.005 * s, 0.002 * s],
        [0.0, 1.055 * s, 0.004 * s],
        [0.0, 1.125 * s, 0.006 * s],
        [0.0, 1.195 * s, 0.006 * s],
        [0.0, 1.258 * s, 0.003 * s],
        [0.0, 1.298 * s, 0.0],
    ];
    let head_radii_ctrl = [
        (spec.neck_r_m * 1.04 * s, spec.neck_r_m * 1.00 * s),
        (spec.neck_r_m * s, spec.neck_r_m * s),
        (spec.neck_r_m * 1.12 * s, spec.neck_r_m * 1.08 * s),
        (spec.head_rx_m * 0.94 * s, spec.head_rz_m * 0.94 * s),
        (spec.head_rx_m * s, spec.head_rz_m * s),
        (spec.head_rx_m * 0.88 * s, spec.head_rz_m * 0.88 * s),
        (spec.head_rx_m * 0.56 * s, spec.head_rz_m * 0.56 * s),
    ];
    let head_pts = catmull_rom_sample(&head_ctrl, head_r);
    let head_rad = hermite_radii_with_domes(&head_radii_ctrl, head_r, false, lod != HaringLod::PhysicsCage);
    let head_st = build_parallel_transport_stations(&head_pts, &head_rad, Some([1.0, 0.0, 0.0]));
    let tri0 = body_indices.len();
    append_closed_tube(
        &head_st,
        head_s,
        &[
            (HaringBone::UpperChest as usize, bones[HaringBone::UpperChest as usize], bones[HaringBone::Neck as usize]),
            (HaringBone::Neck as usize, bones[HaringBone::Neck as usize], bones[HaringBone::Head as usize]),
            (HaringBone::Head as usize, bones[HaringBone::Head as usize], [0.0, 1.320 * s, 0.0]),
        ],
        &mut positions,
        &mut body_indices,
        &mut joints,
        &mut weights,
    );
    ensure_outward_component_winding(&positions, &mut body_indices, tri0);

    // 2. Smooth Continuous Bean Torso (Hips 0.146 m -> Waist -> Broad Chest 0.156 m -> Neck base)
    let torso_ctrl = [
        [0.0, 0.520 * s, 0.0],
        [0.0, 0.580 * s, 0.0],
        [0.0, 0.685 * s, 0.005 * s],
        [0.0, 0.800 * s, 0.006 * s],
        [0.0, 0.910 * s, 0.004 * s],
        [0.0, 0.975 * s, 0.002 * s],
        [0.0, 1.020 * s, 0.0],
    ];
    let torso_radii_ctrl = [
        (0.118 * s, 0.098 * s),
        (0.146 * s, 0.122 * s),
        (0.132 * s, 0.112 * s),
        (0.140 * s, 0.118 * s),
        (0.156 * s, 0.126 * s),
        (0.142 * s, 0.110 * s),
        (0.096 * s, 0.088 * s),
    ];
    let torso_pts = catmull_rom_sample(&torso_ctrl, torso_r);
    let torso_rad = hermite_radii_with_domes(&torso_radii_ctrl, torso_r, lod != HaringLod::PhysicsCage, false);
    let torso_st = build_parallel_transport_stations(&torso_pts, &torso_rad, Some([1.0, 0.0, 0.0]));
    let tri0 = body_indices.len();
    append_closed_tube(
        &torso_st,
        torso_s,
        &[
            (HaringBone::Hips as usize, [0.0, 0.520 * s, 0.0], bones[HaringBone::Spine as usize]),
            (HaringBone::Spine as usize, bones[HaringBone::Spine as usize], bones[HaringBone::Chest as usize]),
            (HaringBone::Chest as usize, bones[HaringBone::Chest as usize], bones[HaringBone::UpperChest as usize]),
            (HaringBone::UpperChest as usize, bones[HaringBone::UpperChest as usize], bones[HaringBone::Neck as usize]),
        ],
        &mut positions,
        &mut body_indices,
        &mut joints,
        &mut weights,
    );
    ensure_outward_component_winding(&positions, &mut body_indices, tri0);

    // 3. Left & Right V2 Horizontal T-Pose Thick Arms (R=0.075 m) + Mitten Hemisphere Hands (R=0.082 m)
    for (side, sh_b, up_b, fo_b, ha_b) in [
        (
            1.0f32,
            HaringBone::LeftShoulder as usize,
            HaringBone::LeftUpperArm as usize,
            HaringBone::LeftLowerArm as usize,
            HaringBone::LeftHand as usize,
        ),
        (
            -1.0f32,
            HaringBone::RightShoulder as usize,
            HaringBone::RightUpperArm as usize,
            HaringBone::RightLowerArm as usize,
            HaringBone::RightHand as usize,
        ),
    ] {
        let arm_ctrl = [
            [side * 0.092 * s, 0.945 * s, 0.0],
            [side * 0.165 * s, 0.955 * s, 0.0],
            [side * 0.250 * s, 0.955 * s, 0.0],
            [side * 0.340 * s, 0.955 * s, 0.0],
            [side * 0.445 * s, 0.955 * s, 0.0],
            [side * 0.528 * s, 0.955 * s, 0.0],
        ];
        let ar = spec.arm_radius_m * s;
        let hr = spec.hand_radius_m * s;
        let arm_rad_ctrl = [
            (ar * 1.05, ar * 1.05),
            (ar * 1.02, ar * 1.02),
            (ar, ar),
            (ar * 0.98, ar * 0.98),
            (hr * 0.98, hr * 0.90),
            (hr * 0.90, hr * 0.82),
        ];
        let arm_pts = catmull_rom_sample(&arm_ctrl, arm_r);
        let arm_rad = hermite_radii_with_domes(&arm_rad_ctrl, arm_r, false, lod != HaringLod::PhysicsCage);
        let arm_st = build_parallel_transport_stations(&arm_pts, &arm_rad, Some([0.0, 1.0, 0.0]));
        let tri0 = body_indices.len();
        append_closed_tube(
            &arm_st,
            arm_s,
            &[
                (sh_b, bones[HaringBone::UpperChest as usize], bones[up_b]),
                (up_b, bones[up_b], bones[fo_b]),
                (fo_b, bones[fo_b], bones[ha_b]),
                (ha_b, bones[ha_b], [side * 0.562 * s, 0.955 * s, 0.0]),
            ],
            &mut positions,
            &mut body_indices,
            &mut joints,
            &mut weights,
        );
        ensure_outward_component_winding(&positions, &mut body_indices, tri0);
    }

    // 4. Left & Right V2 Thick Legs (R=0.086 m) + Grounded PillFoot (center.y == ry => exact min_y == 0.0)
    for (side, th_b, sh_b, ft_b, to_b) in [
        (
            1.0f32,
            HaringBone::LeftUpperLeg as usize,
            HaringBone::LeftLowerLeg as usize,
            HaringBone::LeftFoot as usize,
            HaringBone::LeftToes as usize,
        ),
        (
            -1.0f32,
            HaringBone::RightUpperLeg as usize,
            HaringBone::RightLowerLeg as usize,
            HaringBone::RightFoot as usize,
            HaringBone::RightToes as usize,
        ),
    ] {
        let leg_ctrl = [
            [side * 0.112 * s, 0.595 * s, 0.0],
            [side * 0.113 * s, 0.450 * s, 0.004 * s],
            [side * 0.114 * s, 0.325 * s, 0.006 * s],
            [side * 0.114 * s, 0.200 * s, 0.002 * s],
            [side * 0.114 * s, 0.076 * s, -0.004 * s],
            [side * 0.114 * s, 0.056 * s, -0.018 * s],
            [side * 0.114 * s, 0.056 * s, 0.045 * s],
            [side * 0.114 * s, 0.054 * s, 0.105 * s],
            [side * 0.114 * s, 0.052 * s, 0.125 * s],
        ];
        let tr = spec.thigh_radius_m * s;
        let ar = spec.ankle_radius_m * s;
        let fw = spec.foot_width_m * 0.5 * s;
        let fh = 0.056 * s;
        let leg_rad_ctrl = [
            (tr * 1.04, tr * 1.04),
            (tr, tr),
            (ar * 1.12, ar * 1.12),
            (ar * 1.02, ar * 1.02),
            (ar * 0.94, ar * 0.94),
            (fw, fh),
            (fw, fh),
            (fw * 0.98, 0.054 * s),
            (fw * 0.78, 0.042 * s),
        ];
        let leg_pts = catmull_rom_sample(&leg_ctrl, leg_r);
        let leg_rad = hermite_radii_with_domes(&leg_rad_ctrl, leg_r, false, lod != HaringLod::PhysicsCage);
        let leg_st = build_parallel_transport_stations(&leg_pts, &leg_rad, Some([1.0, 0.0, 0.0]));
        let tri0 = body_indices.len();
        append_closed_tube(
            &leg_st,
            leg_s,
            &[
                (HaringBone::Hips as usize, bones[HaringBone::Hips as usize], bones[th_b]),
                (th_b, bones[th_b], bones[sh_b]),
                (sh_b, bones[sh_b], bones[ft_b]),
                (ft_b, bones[ft_b], bones[to_b]),
                (to_b, bones[to_b], [side * 0.114 * s, 0.050 * s, 0.135 * s]),
            ],
            &mut positions,
            &mut body_indices,
            &mut joints,
            &mut weights,
        );
        ensure_outward_component_winding(&positions, &mut body_indices, tri0);
    }

    // 5. Optional 6 air-gapped floating motion ticks:
    // - RenderLod0: (6 radial, 3 rings) => +120 V / +216 T => 1,202 V / 2,356 T (5 dancers = 6,010 V / 11,780 T)
    // - RenderHigh: (8 radial, 4 rings) => +204 V / +384 T => 2,372 V / 4,696 T (5 dancers = 11,860 V / 23,480 T)
    let mut tick_positions = Vec::new();
    let mut tick_indices = Vec::new();
    if lod != HaringLod::PhysicsCage {
        let mut dummy_j = Vec::new();
        let mut dummy_w = Vec::new();
        let tick_r = spec.tick_radius_m * s;
        let (tick_s, tick_r_cnt) = match lod {
            HaringLod::RenderHigh => (8usize, 4usize),
            _ => (6usize, 3usize),
        };
        let tick_defs = [
            [[0.585 * s, 0.99 * s, 0.04 * s], [0.615 * s, 0.955 * s, 0.04 * s], [0.585 * s, 0.92 * s, 0.04 * s]],
            [[0.545 * s, 1.05 * s, 0.04 * s], [0.575 * s, 1.01 * s, 0.04 * s], [0.550 * s, 0.97 * s, 0.04 * s]],
            [[-0.585 * s, 0.99 * s, 0.04 * s], [-0.615 * s, 0.955 * s, 0.04 * s], [-0.585 * s, 0.92 * s, 0.04 * s]],
            [[-0.545 * s, 1.05 * s, 0.04 * s], [-0.575 * s, 1.01 * s, 0.04 * s], [-0.550 * s, 0.97 * s, 0.04 * s]],
            [[0.250 * s, 0.22 * s, 0.02 * s], [0.280 * s, 0.16 * s, 0.02 * s], [0.250 * s, 0.10 * s, 0.02 * s]],
            [[-0.250 * s, 0.22 * s, 0.02 * s], [-0.280 * s, 0.16 * s, 0.02 * s], [-0.250 * s, 0.10 * s, 0.02 * s]],
        ];
        for tpts in tick_defs {
            let sampled = catmull_rom_sample(&tpts, tick_r_cnt);
            let rads = vec![(tick_r, tick_r); tick_r_cnt];
            let st = build_parallel_transport_stations(&sampled, &rads, None);
            let t0 = tick_indices.len();
            append_closed_tube(
                &st,
                tick_s,
                &[(0, bones[0], bones[0])],
                &mut tick_positions,
                &mut tick_indices,
                &mut dummy_j,
                &mut dummy_w,
            );
            ensure_outward_component_winding(&tick_positions, &mut tick_indices, t0);
        }
    }

    // Inner-crease outline attenuation (0.35 in inner elbow/knee/armpit folds, 1.0 on outer silhouette)
    let outline_scales: Vec<f32> = positions
        .iter()
        .map(|&p| {
            let ax = p[0].abs();
            let in_armpit_or_inner_elbow =
                ax > 0.135 * s && ax < 0.420 * s && p[1] > 0.84 * s && (p[1] < 0.935 * s || p[2] > 0.032 * s);
            let in_back_knee_fold =
                ax > 0.04 * s && (p[1] - 0.325 * s).abs() < 0.068 * s && p[2] < -0.025 * s;
            if in_armpit_or_inner_elbow || in_back_knee_fold {
                0.35
            } else {
                1.0
            }
        })
        .collect();

    let smooth_normals = weld_smooth_normals(&positions, &body_indices);
    HaringMeshAsset {
        lod,
        positions,
        smooth_normals,
        outline_scales,
        body_indices,
        tick_positions,
        tick_indices,
        joints,
        weights,
        rest_bone_origins: bones,
        outline_margin_m: spec.outline_margin_m,
    }
}

/// Builds a smooth-normal Inverted Hull shell (`p' = p + outline_margin_m * outline_scale * n_smooth`)
/// with flipped winding `(i0, i2, i1)` so inner-fold creases attenuate to `0.35x` while preserving outer `0 px` seal.
pub fn build_inverted_hull_scaled(
    positions: &[[f32; 3]],
    smooth_normals: &[[f32; 3]],
    outline_scales: &[f32],
    indices: &[[u32; 3]],
    outline_margin_m: f32,
) -> (Vec<[f32; 3]>, Vec<[u32; 3]>) {
    let hull_pos = positions
        .iter()
        .zip(smooth_normals.iter())
        .enumerate()
        .map(|(i, (p, n))| {
            let sc = outline_scales.get(i).copied().unwrap_or(1.0);
            add3(*p, scale3(*n, outline_margin_m * sc))
        })
        .collect();
    let hull_tris = indices.iter().map(|t| [t[0], t[2], t[1]]).collect();
    (hull_pos, hull_tris)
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

#[inline]
fn norm4(q: [f32; 4]) -> [f32; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l > 1e-8 {
        [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// Evaluates world `(rotation_quat, world_joint_origin)` for all 22 bones directly from unit quaternions (`HaringQuatPose22`).
pub fn eval_skeleton_bone_frames_quat22(
    rest: &[[f32; 3]; HARING_BONE_COUNT],
    pose: &HaringQuatPose22,
) -> [([f32; 4], [f32; 3]); HARING_BONE_COUNT] {
    let mut frames = [([0.0, 0.0, 0.0, 1.0f32], [0.0f32; 3]); HARING_BONE_COUNT];
    let root_q = norm4(pose.local_quats[0]);
    let root_o = add3(rest[0], pose.root_pos_m);
    frames[0] = (root_q, root_o);
    for i in 1..HARING_BONE_COUNT {
        let p_idx = HARING_BONE_PARENTS[i].unwrap_or(0);
        let (pq, po) = frames[p_idx];
        let offset = sub3(rest[i], rest[p_idx]);
        let world_o = add3(po, quat_rot(pq, offset));
        let world_q = norm4(quat_mul(pq, norm4(pose.local_quats[i])));
        frames[i] = (world_q, world_o);
    }
    frames
}

/// Evaluates world `(rotation_quat, world_joint_origin)` for all 22 Mixamo/VRM-1.0 Haring V2 bones via FK.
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
    let root_o = add3(rest[HaringBone::Hips as usize], pose.root_pos_m);
    frames[HaringBone::Hips as usize] = (root_q, root_o);

    step(HaringBone::Hips as usize, HaringBone::Spine as usize, pose.spine_pyr, &mut frames);
    step(HaringBone::Spine as usize, HaringBone::Chest as usize, pose.chest_pyr, &mut frames);
    step(HaringBone::Chest as usize, HaringBone::UpperChest as usize, pose.upper_chest_pyr, &mut frames);
    step(HaringBone::UpperChest as usize, HaringBone::Neck as usize, pose.neck_pyr, &mut frames);
    step(HaringBone::Neck as usize, HaringBone::Head as usize, pose.head_pyr, &mut frames);

    // Left arm in horizontal +X T-pose: Y-yaw swings forearm forward (+Z), Z-roll lowers/raises arm
    step(HaringBone::UpperChest as usize, HaringBone::LeftShoulder as usize, pose.clavicle_l_pyr, &mut frames);
    step(HaringBone::LeftShoulder as usize, HaringBone::LeftUpperArm as usize, pose.shoulder_l_pyr, &mut frames);
    step(HaringBone::LeftUpperArm as usize, HaringBone::LeftLowerArm as usize, [0.0, -pose.elbow_l_bend, 0.0], &mut frames);
    step(HaringBone::LeftLowerArm as usize, HaringBone::LeftHand as usize, [0.0, pose.wrist_l_bend, 0.0], &mut frames);

    // Right arm in horizontal -X T-pose: +Y yaw swings forearm forward (+Z)
    step(HaringBone::UpperChest as usize, HaringBone::RightShoulder as usize, pose.clavicle_r_pyr, &mut frames);
    step(HaringBone::RightShoulder as usize, HaringBone::RightUpperArm as usize, pose.shoulder_r_pyr, &mut frames);
    step(HaringBone::RightUpperArm as usize, HaringBone::RightLowerArm as usize, [0.0, pose.elbow_r_bend, 0.0], &mut frames);
    step(HaringBone::RightLowerArm as usize, HaringBone::RightHand as usize, [0.0, -pose.wrist_r_bend, 0.0], &mut frames);

    // Left leg (+X knee bend swings shin backward) + toes rocker
    step(HaringBone::Hips as usize, HaringBone::LeftUpperLeg as usize, pose.hip_l_pyr, &mut frames);
    step(HaringBone::LeftUpperLeg as usize, HaringBone::LeftLowerLeg as usize, [pose.knee_l_bend, 0.0, 0.0], &mut frames);
    step(HaringBone::LeftLowerLeg as usize, HaringBone::LeftFoot as usize, [pose.ankle_l_bend, 0.0, 0.0], &mut frames);
    step(HaringBone::LeftFoot as usize, HaringBone::LeftToes as usize, [pose.toes_l_bend, 0.0, 0.0], &mut frames);

    // Right leg + toes rocker
    step(HaringBone::Hips as usize, HaringBone::RightUpperLeg as usize, pose.hip_r_pyr, &mut frames);
    step(HaringBone::RightUpperLeg as usize, HaringBone::RightLowerLeg as usize, [pose.knee_r_bend, 0.0, 0.0], &mut frames);
    step(HaringBone::RightLowerLeg as usize, HaringBone::RightFoot as usize, [pose.ankle_r_bend, 0.0, 0.0], &mut frames);
    step(HaringBone::RightFoot as usize, HaringBone::RightToes as usize, [pose.toes_r_bend, 0.0, 0.0], &mut frames);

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

    fn skin_with_frames_and_dqs(
        &self,
        mut frames: [([f32; 4], [f32; 3]); HARING_BONE_COUNT],
        squash_y: f32,
        aerial_y_m: f32,
    ) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, [([f32; 4], [f32; 3]); HARING_BONE_COUNT]) {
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

        let sy = squash_y.clamp(0.75, 1.35);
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
        let target_floor = aerial_y_m.max(0.0);
        let min_y = out_pos.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        if min_y.is_finite() {
            let lift = target_floor - min_y;
            if lift.abs() > 1e-6 {
                for p in &mut out_pos {
                    p[1] += lift;
                }
                for f in &mut frames {
                    f.1[1] += lift;
                }
            }
        }
        let out_norm = weld_smooth_normals(&out_pos, &self.body_indices);
        (out_pos, out_norm, frames)
    }

    /// Evaluates Dual Quaternion Skinning + volume-preserving `det(S) == 1.0` squash-and-stretch
    /// + dynamic floor clamp (`min_y == aerial_y_m`), returning `(positions, smooth_normals, bone_frames)`.
    pub fn skin_mesh_dqs_with_frames(
        &self,
        pose: &HaringSkeletonPose,
    ) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, [([f32; 4], [f32; 3]); HARING_BONE_COUNT]) {
        let frames = eval_skeleton_bone_frames(&self.rest_bone_origins, pose);
        self.skin_with_frames_and_dqs(frames, pose.squash_y, pose.aerial_y_m)
    }

    /// Evaluates full 3D unit-quaternion pose (`HaringQuatPose22`) through Dual Quaternion Skinning + floor clamp.
    pub fn skin_mesh_dqs_quat22_with_frames(
        &self,
        pose: &HaringQuatPose22,
    ) -> (Vec<[f32; 3]>, Vec<[f32; 3]>, [([f32; 4], [f32; 3]); HARING_BONE_COUNT]) {
        let frames = eval_skeleton_bone_frames_quat22(&self.rest_bone_origins, pose);
        self.skin_with_frames_and_dqs(frames, pose.squash_y, pose.aerial_y_m)
    }

    pub fn skin_mesh_dqs_quat22(&self, pose: &HaringQuatPose22) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let (pos, nrm, _) = self.skin_mesh_dqs_quat22_with_frames(pose);
        (pos, nrm)
    }

    /// Evaluates Dual Quaternion Skinning + volume-preserving `det(S) == 1.0` squash-and-stretch,
    /// returning `(deformed_positions, recomputed_smooth_normals)`.
    pub fn skin_mesh_dqs(&self, pose: &HaringSkeletonPose) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
        let (pos, nrm, _) = self.skin_mesh_dqs_with_frames(pose);
        (pos, nrm)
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
    fn tubular_mesh_hits_cypher_budget_zero_open_edges_and_welded_normals() {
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

    #[test]
    fn render_high_v2_hits_2372v_compact_stature_grounded_and_dqs_volume() {
        let spec = HaringParametricSpec::default();
        let high = build_haring_tubular_mesh(&spec, HaringLod::RenderHigh);
        assert_eq!(high.open_boundary_edge_count(), 0);
        assert_eq!(high.max_welded_normal_mismatch(), 0.0);
        assert_eq!(high.rest_bone_origins.len(), 22);

        let per_v = high.positions.len() + high.tick_positions.len();
        let per_t = high.body_indices.len() + high.tick_indices.len();
        assert_eq!(per_v, 2372);
        assert_eq!(per_t, 4696);
        assert_eq!(per_v * 5, 11860);
        assert_eq!(per_t * 5, 23480);

        let min_y = high.positions.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
        let max_y = high.positions.iter().map(|p| p[1]).fold(f32::NEG_INFINITY, f32::max);
        assert!(min_y.abs() < 1e-4, "rest pose min_y {min_y} != 0");
        assert!((max_y - 1.320).abs() < 0.015, "expected V2 1.320m crown, got {max_y}");
        assert!(high.outline_scales.iter().any(|&sc| (sc - 0.35).abs() < 1e-5));

        // 1.80 rad extreme elbow bend preserves full V2 DQS tube cross-section
        let bent_pose = HaringSkeletonPose {
            elbow_l_bend: 1.80,
            ..Default::default()
        };
        let (bent_pos, _) = high.skin_mesh_dqs(&bent_pose);
        let elbow_o = eval_skeleton_bone_frames(&high.rest_bone_origins, &bent_pose)
            [HaringBone::LeftLowerArm as usize]
            .1;
        let max_elbow_r = bent_pos
            .iter()
            .filter(|p| {
                let d = sub3(**p, elbow_o);
                dot3(d, d) < (spec.arm_radius_m * 1.4).powi(2)
            })
            .map(|p| {
                let d = sub3(*p, elbow_o);
                dot3(d, d).sqrt()
            })
            .fold(0.0f32, f32::max);
        assert!(
            max_elbow_r >= spec.arm_radius_m * 0.90,
            "DQS collapsed elbow radius: {max_elbow_r} < {}",
            spec.arm_radius_m * 0.90
        );

        for slot in 0..5 {
            let (ow, bias, ink) = calibrated_slot_jfa_params(slot);
            assert!(ow >= 0.0155 && ow <= 0.0258);
            assert!(bias >= 0.20 && bias <= 1.95);
            assert!(ink >= 0.38 && ink <= 0.65);
            let smesh = build_calibrated_slot_tubular_mesh(slot, HaringLod::RenderHigh);
            assert_eq!(smesh.open_boundary_edge_count(), 0);
            assert_eq!(smesh.max_welded_normal_mismatch(), 0.0);
        }
    }
}
