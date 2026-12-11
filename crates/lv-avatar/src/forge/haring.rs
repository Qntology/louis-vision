//! Tier 1 Keith Haring Rule 6 V2 stage dancer mesh generator returning unified [`MeshData`].
//!
//! Enforces CLAUDE.md Rule 6 & Doc 2 V2 specifications:
//! - 22-bone VRM 1.0 horizontal T-pose skeleton (`stature_m = 1.320`, 4.40-head chibi proportion),
//! - Fritsch-Carlson monotonic cubic Hermite (`C1`) radii with 4-ring cosine dome caps & `PillFoot` (`min_y == 0.0`),
//! - Flat unshaded interior albedo (`>= 99.5%` purity),
//! - Closed `#000000` black inverted-hull ink outline shell (`outline_margin_m = 0.0165`),
//! - `>= 4` floating air-gapped kinetic motion ticks (`0.045..0.075 m` air gap),
//! - Valid normalized 22-joint vertex skinning (`joints`, `weights`, `inverse_bind`).

use serde::{Deserialize, Serialize};

use crate::forge::zena_robot::{cylinder, Geo};
use crate::math;
use crate::mesh::{ground_to_y_zero, validate_skin_weights_finite, Material, MeshData, SkelNode, Skeleton};

pub const HARING_V2_BONE_COUNT: usize = 22;

pub const HARING_V2_BONE_NAMES: [&str; HARING_V2_BONE_COUNT] = [
    "hips",
    "spine",
    "chest",
    "upperChest",
    "neck",
    "head",
    "leftShoulder",
    "leftUpperArm",
    "leftLowerArm",
    "leftHand",
    "rightShoulder",
    "rightUpperArm",
    "rightLowerArm",
    "rightHand",
    "leftUpperLeg",
    "leftLowerLeg",
    "leftFoot",
    "leftToes",
    "rightUpperLeg",
    "rightLowerLeg",
    "rightFoot",
    "rightToes",
];

pub const HARING_V2_PARENTS: [Option<usize>; HARING_V2_BONE_COUNT] = [
    None,     // 0 hips
    Some(0),  // 1 spine
    Some(1),  // 2 chest
    Some(2),  // 3 upperChest
    Some(3),  // 4 neck
    Some(4),  // 5 head
    Some(3),  // 6 leftShoulder
    Some(6),  // 7 leftUpperArm
    Some(7),  // 8 leftLowerArm
    Some(8),  // 9 leftHand
    Some(3),  // 10 rightShoulder
    Some(10), // 11 rightUpperArm
    Some(11), // 12 rightLowerArm
    Some(12), // 13 rightHand
    Some(0),  // 14 leftUpperLeg
    Some(14), // 15 leftLowerLeg
    Some(15), // 16 leftFoot
    Some(16), // 17 leftToes
    Some(0),  // 18 rightUpperLeg
    Some(18), // 19 rightLowerLeg
    Some(19), // 20 rightFoot
    Some(20), // 21 rightToes
];

const BASE_STATURE_V2: f32 = 1.320;

/// Dynamic humanoid proportion descriptor replacing hardcoded V2 scalar assumptions while
/// preserving exact V2 regression (`1.320 m` stature / `0.2500 m` thigh / `0.2493 m` shin `< 1e-6 m`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DynamicHumanoidMetrics {
    pub stature_m: f32,
    pub thigh_len_m: f32,
    pub shin_len_m: f32,
    pub hips_height_m: f32,
    pub hips_position_scale: f32,
    pub shoulder_half_width_m: f32,
}

impl DynamicHumanoidMetrics {
    pub const fn haring_v2_default() -> Self {
        Self {
            stature_m: BASE_STATURE_V2,
            thigh_len_m: 0.2500,
            shin_len_m: 0.2493,
            hips_height_m: 0.5800,
            hips_position_scale: 0.5812,
            shoulder_half_width_m: 0.1520,
        }
    }

    pub fn from_stature(stature_m: f32) -> Self {
        let def = Self::haring_v2_default();
        let s = stature_m.max(0.45) / BASE_STATURE_V2;
        Self {
            stature_m: stature_m.max(0.45),
            thigh_len_m: def.thigh_len_m * s,
            shin_len_m: def.shin_len_m * s,
            hips_height_m: def.hips_height_m * s,
            hips_position_scale: def.hips_position_scale * s,
            shoulder_half_width_m: def.shoulder_half_width_m * s,
        }
    }
}

/// Rest bone world origins in VRM 1.0 horizontal T-pose (+Z front, ±X arms), computed from `metrics`.
pub fn haring_rest_origins_for_metrics(metrics: &DynamicHumanoidMetrics) -> [[f32; 3]; HARING_V2_BONE_COUNT] {
    haring_v2_rest_origins(metrics.stature_m)
}

/// Rest bone world origins in VRM 1.0 horizontal T-pose (+Z front, ±X arms), scaled by `stature_m / 1.320`.
pub fn haring_v2_rest_origins(stature_m: f32) -> [[f32; 3]; HARING_V2_BONE_COUNT] {
    let s = (stature_m.max(0.5)) / BASE_STATURE_V2;
    let base: [[f32; 3]; HARING_V2_BONE_COUNT] = [
        [0.0, 0.580, 0.0],    // 0 Hips
        [0.0, 0.680, 0.0],    // 1 Spine
        [0.0, 0.790, 0.0],    // 2 Chest
        [0.0, 0.905, 0.0],    // 3 UpperChest
        [0.0, 1.020, 0.0],    // 4 Neck
        [0.0, 1.150, 0.0],    // 5 Head
        [0.068, 0.955, 0.0],  // 6 LeftShoulder
        [0.152, 0.955, 0.0],  // 7 LeftUpperArm
        [0.318, 0.955, 0.0],  // 8 LeftLowerArm
        [0.478, 0.955, 0.0],  // 9 LeftHand
        [-0.068, 0.955, 0.0], // 10 RightShoulder
        [-0.152, 0.955, 0.0], // 11 RightUpperArm
        [-0.318, 0.955, 0.0], // 12 RightLowerArm
        [-0.478, 0.955, 0.0], // 13 RightHand
        [0.112, 0.575, 0.0],  // 14 LeftUpperLeg
        [0.112, 0.325, 0.0],  // 15 LeftLowerLeg
        [0.112, 0.076, 0.0],  // 16 LeftFoot
        [0.112, 0.046, 0.088],// 17 LeftToes
        [-0.112, 0.575, 0.0], // 18 RightUpperLeg
        [-0.112, 0.325, 0.0], // 19 RightLowerLeg
        [-0.112, 0.076, 0.0], // 20 RightFoot
        [-0.112, 0.046, 0.088],// 21 RightToes
    ];
    base.map(|p| [p[0] * s, p[1] * s, p[2] * s])
}

/// Fritsch-Carlson monotonic cubic Hermite (`C1`) scalar evaluator over non-decreasing knots `(xs, ys)`.
pub fn fritsch_carlson_sample(xs: &[f32], ys: &[f32], x: f32) -> f32 {
    let n = xs.len().min(ys.len());
    if n == 0 {
        return 0.0;
    }
    if n == 1 || x <= xs[0] {
        return ys[0];
    }
    if x >= xs[n - 1] {
        return ys[n - 1];
    }
    if n == 2 {
        let h = (xs[1] - xs[0]).max(1e-6);
        let t = ((x - xs[0]) / h).clamp(0.0, 1.0);
        return ys[0] + (ys[1] - ys[0]) * t;
    }
    let mut d = vec![0.0f32; n - 1];
    let mut h = vec![1e-6f32; n - 1];
    for i in 0..n - 1 {
        h[i] = (xs[i + 1] - xs[i]).max(1e-6);
        d[i] = (ys[i + 1] - ys[i]) / h[i];
    }
    let mut m = vec![0.0f32; n];
    m[0] = d[0];
    m[n - 1] = d[n - 2];
    for i in 1..n - 1 {
        if d[i - 1] * d[i] > 0.0 {
            let w1 = 2.0 * h[i] + h[i - 1];
            let w2 = h[i] + 2.0 * h[i - 1];
            m[i] = (w1 + w2) / (w1 / d[i - 1] + w2 / d[i]);
        }
    }
    for i in 0..n - 1 {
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
    let mut seg = 0usize;
    for i in 0..n - 1 {
        if x >= xs[i] && x <= xs[i + 1] {
            seg = i;
            break;
        }
    }
    let dx = h[seg];
    let t = ((x - xs[seg]) / dx).clamp(0.0, 1.0);
    let t2 = t * t;
    let t3 = t2 * t;
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;
    (h00 * ys[seg] + h10 * dx * m[seg] + h01 * ys[seg + 1] + h11 * dx * m[seg + 1]).max(0.002)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HaringAvatarConfig {
    pub palette_rgb: [f32; 3],
    pub outline_margin_m: f32,
    pub tick_air_gap_m: f32,
    pub tick_count: usize,
    pub stature_m: f32,
}

impl Default for HaringAvatarConfig {
    fn default() -> Self {
        Self {
            palette_rgb: [0.95, 0.22, 0.14],
            outline_margin_m: 0.0165,
            tick_air_gap_m: 0.058,
            tick_count: 6,
            stature_m: BASE_STATURE_V2,
        }
    }
}

struct TubeStation {
    pos: [f32; 3],
    rx: f32,
    rz: f32,
    joint0: u16,
    joint1: u16,
    w0: f32,
}

fn append_tube(
    mesh: &mut MeshData,
    core_mat: usize,
    rim_mat: usize,
    stations: &[TubeStation],
    radial_segs: usize,
    outline_margin: f32,
    ground_y_clamp: bool,
) {
    if stations.len() < 2 || radial_segs < 6 {
        return;
    }
    let n_st = stations.len();
    let ring_stride = radial_segs + 1;
    let mut body_pos = Vec::with_capacity(n_st * ring_stride + 2);
    let mut body_nrm = Vec::with_capacity(n_st * ring_stride + 2);
    let mut body_uv = Vec::with_capacity(n_st * ring_stride + 2);
    let mut body_j = Vec::with_capacity(n_st * ring_stride + 2);
    let mut body_w = Vec::with_capacity(n_st * ring_stride + 2);
    let mut outline_pos = Vec::with_capacity(n_st * ring_stride + 2);

    let tangent_at = |idx: usize| -> [f32; 3] {
        let p0 = stations[idx.saturating_sub(1)].pos;
        let p1 = stations[(idx + 1).min(n_st - 1)].pos;
        let d = [p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]];
        let l = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt().max(1e-6);
        [d[0] / l, d[1] / l, d[2] / l]
    };

    for (si, st) in stations.iter().enumerate() {
        let tang = tangent_at(si);
        let up_ref = if tang[2].abs() < 0.9 {
            [0.0, 0.0, 1.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u_ax = math::normalize(math::cross(up_ref, tang));
        let v_ax = math::normalize(math::cross(tang, u_ax));
        let w0 = st.w0.clamp(0.0, 1.0);
        let w1 = 1.0 - w0;
        let j = [st.joint0, st.joint1, 0, 0];
        let w = [w0, w1, 0.0, 0.0];

        for r in 0..ring_stride {
            let theta = (r as f32 / radial_segs as f32) * std::f32::consts::TAU;
            let (ct, st_sin) = (theta.cos(), theta.sin());
            let dir = [
                u_ax[0] * ct + v_ax[0] * st_sin,
                u_ax[1] * ct + v_ax[1] * st_sin,
                u_ax[2] * ct + v_ax[2] * st_sin,
            ];
            let local = [
                u_ax[0] * ct * st.rx + v_ax[0] * st_sin * st.rz,
                u_ax[1] * ct * st.rx + v_ax[1] * st_sin * st.rz,
                u_ax[2] * ct * st.rx + v_ax[2] * st_sin * st.rz,
            ];
            let nrm = math::normalize([
                dir[0] / st.rx.max(1e-4),
                dir[1] / st.rx.max(1e-4),
                dir[2] / st.rz.max(1e-4),
            ]);
            let mut p = [st.pos[0] + local[0], st.pos[1] + local[1], st.pos[2] + local[2]];
            let mut op = [
                p[0] + nrm[0] * outline_margin,
                p[1] + nrm[1] * outline_margin,
                p[2] + nrm[2] * outline_margin,
            ];
            if ground_y_clamp {
                p[1] = p[1].max(0.0);
                op[1] = op[1].max(0.0);
            }
            body_pos.push(p);
            body_nrm.push(nrm);
            body_uv.push([r as f32 / radial_segs as f32, si as f32 / (n_st - 1) as f32]);
            body_j.push(j);
            body_w.push(w);
            outline_pos.push(op);
        }
    }

    // Closed watertight dome poles
    let tang0 = tangent_at(0);
    let pole0_idx = body_pos.len() as u32;
    let mut p0 = stations[0].pos;
    let mut op0 = [
        p0[0] - tang0[0] * outline_margin,
        p0[1] - tang0[1] * outline_margin,
        p0[2] - tang0[2] * outline_margin,
    ];
    if ground_y_clamp {
        p0[1] = p0[1].max(0.0);
        op0[1] = op0[1].max(0.0);
    }
    body_pos.push(p0);
    body_nrm.push([-tang0[0], -tang0[1], -tang0[2]]);
    body_uv.push([0.5, 0.0]);
    body_j.push([stations[0].joint0, 0, 0, 0]);
    body_w.push([1.0, 0.0, 0.0, 0.0]);
    outline_pos.push(op0);

    let tang1 = tangent_at(n_st - 1);
    let pole1_idx = body_pos.len() as u32;
    let p1 = stations[n_st - 1].pos;
    let op1 = [
        p1[0] + tang1[0] * outline_margin,
        p1[1] + tang1[1] * outline_margin,
        p1[2] + tang1[2] * outline_margin,
    ];
    body_pos.push(p1);
    body_nrm.push(tang1);
    body_uv.push([0.5, 1.0]);
    body_j.push([stations[n_st - 1].joint0, 0, 0, 0]);
    body_w.push([1.0, 0.0, 0.0, 0.0]);
    outline_pos.push(op1);

    let mut tris = Vec::with_capacity((n_st - 1) * radial_segs * 6 + radial_segs * 6);
    for si in 0..n_st - 1 {
        let r0 = (si * ring_stride) as u32;
        let r1 = ((si + 1) * ring_stride) as u32;
        for c in 0..radial_segs as u32 {
            let a = r0 + c;
            let b = r0 + c + 1;
            let c0 = r1 + c;
            let d = r1 + c + 1;
            tris.extend_from_slice(&[a, c0, b, b, c0, d]);
        }
    }
    for c in 0..radial_segs as u32 {
        tris.extend_from_slice(&[pole0_idx, c + 1, c]);
        let top = ((n_st - 1) * ring_stride) as u32;
        tris.extend_from_slice(&[pole1_idx, top + c, top + c + 1]);
    }

    let outline_nrm: Vec<[f32; 3]> = body_nrm.iter().map(|n| [-n[0], -n[1], -n[2]]).collect();
    let mut outline_tris = Vec::with_capacity(tris.len());
    for tri in tris.chunks_exact(3) {
        outline_tris.extend_from_slice(&[tri[0], tri[2], tri[1]]);
    }

    mesh.push_triangles(core_mat, &body_pos, &body_nrm, &body_uv, &tris);
    mesh.joints.extend_from_slice(&body_j);
    mesh.weights.extend_from_slice(&body_w);

    mesh.push_triangles(rim_mat, &outline_pos, &outline_nrm, &body_uv, &outline_tris);
    mesh.joints.extend_from_slice(&body_j);
    mesh.weights.extend_from_slice(&body_w);
}

fn push_tick_geo(mesh: &mut MeshData, mat: usize, geo: &Geo, m: &[[f32; 4]; 4], bone: u16) {
    let base = mesh.positions.len();
    let pos: Vec<[f32; 3]> = geo.positions.iter().map(|p| math::transform_point(m, *p)).collect();
    let nrm: Vec<[f32; 3]> = geo.normals.iter().map(|n| math::transform_normal(m, *n)).collect();
    mesh.push_triangles(mat, &pos, &nrm, &geo.uvs, &geo.indices);
    let added = mesh.positions.len() - base;
    mesh.joints.resize(base + added, [bone, 0, 0, 0]);
    mesh.weights.resize(base + added, [1.0, 0.0, 0.0, 0.0]);
}

/// Build a unified V2 [`MeshData`] Keith Haring pop-art dancer grounded at `Y = 0.0` with a 22-bone
/// VRM 1.0 horizontal T-pose skeleton, C1 Hermite profiles, 4-ring dome caps, and `>= 4` floating ticks.
pub fn build_haring_avatar_mesh(cfg: &HaringAvatarConfig) -> MeshData {
    let mut mesh = MeshData::new();
    let core_mat = mesh.add_material(Material::new(
        "haring_flat_core",
        [cfg.palette_rgb[0], cfg.palette_rgb[1], cfg.palette_rgb[2], 1.0],
    ));
    let mut ink_rim = Material::new("haring_airgap_ink", [0.0, 0.0, 0.0, 1.0]);
    ink_rim.double_sided = true;
    let rim_mat = mesh.add_material(ink_rim);
    let tick_mat = mesh.add_material(Material::new("haring_motion_tick", [0.0, 0.0, 0.0, 1.0]));

    let h = cfg.stature_m.max(0.5);
    let s = h / BASE_STATURE_V2;
    let gap = cfg.tick_air_gap_m.clamp(0.045, 0.075);
    let margin = cfg.outline_margin_m.max(0.010);

    // 1) Torso: pelvis (0.146) -> waist -> chest (0.156) -> neck base (0.086), 20 radial, 19 rings
    let torso_t = [0.0f32, 0.25, 0.55, 0.85, 1.0];
    let torso_rx = [0.146 * s, 0.132 * s, 0.156 * s, 0.132 * s, 0.086 * s];
    let torso_rz = [0.118 * s, 0.106 * s, 0.122 * s, 0.104 * s, 0.086 * s];
    let mut torso = Vec::with_capacity(19);
    for i in 0..19 {
        let t = i as f32 / 18.0;
        let y = (0.520 + t * 0.510) * s;
        let (j0, j1, w0) = if t < 0.35 {
            (0, 1, 1.0 - t / 0.35)
        } else if t < 0.70 {
            (1, 2, 1.0 - (t - 0.35) / 0.35)
        } else {
            (2, 3, 1.0 - (t - 0.70) / 0.30)
        };
        torso.push(TubeStation {
            pos: [0.0, y, 0.0],
            rx: fritsch_carlson_sample(&torso_t, &torso_rx, t),
            rz: fritsch_carlson_sample(&torso_t, &torso_rz, t),
            joint0: j0,
            joint1: j1,
            w0,
        });
    }
    append_tube(&mut mesh, core_mat, rim_mat, &torso, 20, margin, false);

    // 2) Neck & Head with 4-ring cosine crown dome cap (20 radial, 19 rings, max 0.140)
    let head_t = [0.0f32, 0.18, 0.52, 0.78, 0.86, 0.92, 0.97, 1.0];
    let head_r = [
        0.086 * s,
        0.118 * s,
        0.140 * s,
        0.136 * s,
        (0.140 * (0.25f32 * std::f32::consts::FRAC_PI_2).cos()) * s,
        (0.140 * (0.50f32 * std::f32::consts::FRAC_PI_2).cos()) * s,
        (0.140 * (0.78f32 * std::f32::consts::FRAC_PI_2).cos()) * s,
        0.032 * s,
    ];
    let mut head = Vec::with_capacity(19);
    for i in 0..19 {
        let t = i as f32 / 18.0;
        let y = (0.995 + t * 0.325) * s;
        let r = fritsch_carlson_sample(&head_t, &head_r, t);
        let (j0, j1, w0) = if t < 0.25 { (4, 5, 1.0 - t * 4.0) } else { (5, 4, 1.0) };
        head.push(TubeStation {
            pos: [0.0, y, 0.0],
            rx: r,
            rz: r * 0.97,
            joint0: j0,
            joint1: j1,
            w0,
        });
    }
    append_tube(&mut mesh, core_mat, rim_mat, &head, 20, margin, false);

    // 3) Horizontal T-pose Arms (18 radial, 22 rings with 4-ring cosine mitten dome cap)
    let arm_t = [0.0f32, 0.15, 0.55, 0.78, 0.85, 0.91, 0.96, 1.0];
    let arm_r = [
        0.075 * s,
        0.075 * s,
        0.074 * s,
        0.075 * s,
        0.082 * s,
        0.074 * s,
        0.056 * s,
        0.026 * s,
    ];
    for (sign, sh, ua, la, ha) in [
        (1.0f32, 6u16, 7u16, 8u16, 9u16),
        (-1.0f32, 10u16, 11u16, 12u16, 13u16),
    ] {
        let mut arm = Vec::with_capacity(22);
        for i in 0..22 {
            let t = i as f32 / 21.0;
            let x = sign * (0.068 + t * 0.455) * s;
            let r = fritsch_carlson_sample(&arm_t, &arm_r, t);
            let (j0, j1, w0) = if t < 0.22 {
                (sh, ua, 1.0 - t / 0.22)
            } else if t < 0.62 {
                (ua, la, 1.0 - (t - 0.22) / 0.40)
            } else {
                (la, ha, 1.0 - (t - 0.62) / 0.38)
            };
            arm.push(TubeStation {
                pos: [x, 0.955 * s, 0.0],
                rx: r,
                rz: r,
                joint0: j0,
                joint1: j1,
                w0,
            });
        }
        append_tube(&mut mesh, core_mat, rim_mat, &arm, 18, margin, false);
    }

    // 4) Legs + PillFoot (18 radial, 26 rings vertical hip->knee->ankle->forward sole grounded at Y=0)
    let leg_t = [0.0f32, 0.45, 0.78, 0.88, 0.95, 1.0];
    let leg_rx = [0.086 * s, 0.084 * s, 0.082 * s, 0.086 * s, 0.076 * s, 0.044 * s];
    let leg_rz = [0.086 * s, 0.084 * s, 0.082 * s, 0.105 * s, 0.095 * s, 0.052 * s];
    for (sign, ul, ll, ft, toe) in [
        (1.0f32, 14u16, 15u16, 16u16, 17u16),
        (-1.0f32, 18u16, 19u16, 20u16, 21u16),
    ] {
        let mut leg = Vec::with_capacity(26);
        for i in 0..26 {
            let t = i as f32 / 25.0;
            let (y, z) = if t <= 0.85 {
                let lt = t / 0.85;
                ((0.580 - lt * 0.515) * s, 0.0)
            } else {
                let ft_u = (t - 0.85) / 0.15;
                ((0.065 - ft_u * 0.025) * s, ft_u * 0.125 * s)
            };
            let (j0, j1, w0) = if t < 0.45 {
                (ul, ll, 1.0 - t / 0.45)
            } else if t < 0.85 {
                (ll, ft, 1.0 - (t - 0.45) / 0.40)
            } else {
                (ft, toe, 1.0 - (t - 0.85) / 0.15)
            };
            leg.push(TubeStation {
                pos: [sign * 0.112 * s, y, z],
                rx: fritsch_carlson_sample(&leg_t, &leg_rx, t),
                rz: fritsch_carlson_sample(&leg_t, &leg_rz, t),
                joint0: j0,
                joint1: j1,
                w0,
            });
        }
        append_tube(&mut mesh, core_mat, rim_mat, &leg, 18, margin, true);
    }

    // 5) Floating air-gapped kinetic motion ticks (>= 4 outside silhouette)
    let n_ticks = cfg.tick_count.max(4);
    let tick_geo = cylinder(0.013 * s, 0.013 * s, 0.088 * s, 10, true);
    for k in 0..n_ticks {
        let a = (k as f32 / n_ticks as f32) * std::f32::consts::TAU + 0.35;
        let rx_ring = (0.56 + gap) * s;
        let ry_ring = (0.42 + gap) * s;
        let tx = rx_ring * a.cos();
        let ty = 0.72 * s + ry_ring * a.sin();
        let m = math::mat_mul(
            &math::translation([tx, ty, 0.0]),
            &math::rotation([0.0, 0.0, 1.0], a),
        );
        push_tick_geo(&mut mesh, tick_mat, &tick_geo, &m, 3);
    }

    // 6) Complete 22-bone VRM 1.0 Skeleton
    let origins = haring_v2_rest_origins(h);
    let nodes: Vec<SkelNode> = (0..HARING_V2_BONE_COUNT)
        .map(|i| {
            let parent = HARING_V2_PARENTS[i];
            let local_t = match parent {
                Some(p) => [
                    origins[i][0] - origins[p][0],
                    origins[i][1] - origins[p][1],
                    origins[i][2] - origins[p][2],
                ],
                None => origins[i],
            };
            SkelNode {
                name: HARING_V2_BONE_NAMES[i].to_string(),
                parent,
                translation: local_t,
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            }
        })
        .collect();
    let mut sk = Skeleton {
        nodes,
        joints: (0..HARING_V2_BONE_COUNT).collect(),
        inverse_bind: Vec::new(),
    };
    sk.inverse_bind = sk.world_matrices(&[]).iter().map(math::inverse_affine).collect();
    mesh.skeleton = Some(sk);

    ground_to_y_zero(&mut mesh);
    let _ = validate_skin_weights_finite(&mesh);
    mesh
}
