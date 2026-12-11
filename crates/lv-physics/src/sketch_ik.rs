use serde::{Deserialize, Serialize};

use crate::spatial_f64::{add3, cross3, dot3, Quat64, sub3};

pub const SKETCH_HUMANOID_BONES: usize = 22;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LimbIkTarget {
    pub chain_name: String,
    pub end_effector_target_m: [f64; 3],
    pub pole_hint_m: [f64; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SketchIkPose22 {
    pub root_pos_m: [f64; 3],
    pub bone_quats: [[f32; 4]; SKETCH_HUMANOID_BONES],
    pub max_target_err_mm: f64,
}

/// Fast 22-bone projected FABRIK / analytical 2-bone limb IK solver from `StrokeCurve3D` targets.
pub struct SketchChainIk {
    pub bone_origins_m: [[f64; 3]; SKETCH_HUMANOID_BONES],
}

impl Default for SketchChainIk {
    fn default() -> Self {
        Self::new(1.320)
    }
}

impl SketchChainIk {
    pub fn new(stature_m: f64) -> Self {
        let s = (stature_m / 1.320).max(0.5);
        let mut o = [[0.0f64; 3]; SKETCH_HUMANOID_BONES];
        // VRM/Haring 22-bone canonical rest layout (+X left, +Y up, +Z front)
        let pts: [[f64; 3]; 22] = [
            [0.0, 0.72 * s, 0.0],     // 0 Hips
            [0.0, 0.84 * s, 0.0],     // 1 Spine
            [0.0, 0.96 * s, 0.0],     // 2 Chest
            [0.0, 1.08 * s, 0.0],     // 3 UpperChest
            [0.0, 1.15 * s, 0.0],     // 4 Neck
            [0.0, 1.24 * s, 0.0],     // 5 Head
            [0.08 * s, 1.08 * s, 0.0],  // 6 L_Shoulder
            [0.18 * s, 1.06 * s, 0.0],  // 7 L_UpperArm
            [0.18 * s, 0.84 * s, 0.0],  // 8 L_LowerArm
            [0.18 * s, 0.64 * s, 0.02 * s], // 9 L_Hand
            [-0.08 * s, 1.08 * s, 0.0], // 10 R_Shoulder
            [-0.18 * s, 1.06 * s, 0.0], // 11 R_UpperArm
            [-0.18 * s, 0.84 * s, 0.0], // 12 R_LowerArm
            [-0.18 * s, 0.64 * s, 0.02 * s], // 13 R_Hand
            [0.09 * s, 0.70 * s, 0.0],  // 14 L_UpperLeg
            [0.09 * s, 0.42 * s, 0.0],  // 15 L_LowerLeg
            [0.09 * s, 0.08 * s, 0.0],  // 16 L_Foot
            [0.09 * s, 0.02 * s, 0.08 * s], // 17 L_Toes
            [-0.09 * s, 0.70 * s, 0.0], // 18 R_UpperLeg
            [-0.09 * s, 0.42 * s, 0.0], // 19 R_LowerLeg
            [-0.09 * s, 0.08 * s, 0.0], // 20 R_Foot
            [-0.09 * s, 0.02 * s, 0.08 * s], // 21 R_Toes
        ];
        o.copy_from_slice(&pts);
        Self { bone_origins_m: o }
    }

    pub fn solve_from_targets(&self, targets: &[LimbIkTarget], hip_shift_m: [f64; 3]) -> SketchIkPose22 {
        let mut quats = [[0.0f32, 0.0, 0.0, 1.0]; SKETCH_HUMANOID_BONES];
        let mut max_err_mm = 0.0f64;

        for t in targets {
            let (i_root, i_mid, i_end) = match t.chain_name.as_str() {
                "left_arm" => (7usize, 8usize, 9usize),
                "right_arm" => (11usize, 12usize, 13usize),
                "left_leg" => (14usize, 15usize, 16usize),
                "right_leg" => (18usize, 19usize, 20usize),
                _ => continue,
            };
            let p_root = add3(self.bone_origins_m.get(i_root).copied().unwrap_or([0.0; 3]), hip_shift_m);
            let p_mid = add3(self.bone_origins_m.get(i_mid).copied().unwrap_or([0.0; 3]), hip_shift_m);
            let p_end = add3(self.bone_origins_m.get(i_end).copied().unwrap_or([0.0; 3]), hip_shift_m);

            let l1 = norm3(sub3(p_mid, p_root)).max(1e-4);
            let l2 = norm3(sub3(p_end, p_mid)).max(1e-4);

            // Analytical 2-bone planar law of cosines + pole plane alignment
            let to_t = sub3(t.end_effector_target_m, p_root);
            let d_raw = norm3(to_t);
            let d = d_raw.clamp((l1 - l2).abs() + 1e-4, l1 + l2 - 1e-4);
            let err_m = (d_raw - d).abs();
            max_err_mm = max_err_mm.max(err_m * 1_000.0);

            let dir = if d_raw > 1e-9 {
                [to_t[0] / d_raw, to_t[1] / d_raw, to_t[2] / d_raw]
            } else {
                [0.0, -1.0, 0.0]
            };

            let cos_upper = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
            let sin_upper = (1.0 - cos_upper * cos_upper).max(0.0).sqrt();
            let to_pole = sub3(t.pole_hint_m, p_root);
            let ortho = sub3(to_pole, scale3_local(dir, dot3(to_pole, dir)));
            let ortho_n = norm3(ortho);
            let bend_dir = if ortho_n > 1e-6 {
                [ortho[0] / ortho_n, ortho[1] / ortho_n, ortho[2] / ortho_n]
            } else {
                [0.0, 0.0, 1.0]
            };

            let u1_des = [
                dir[0] * cos_upper + bend_dir[0] * sin_upper,
                dir[1] * cos_upper + bend_dir[1] * sin_upper,
                dir[2] * cos_upper + bend_dir[2] * sin_upper,
            ];
            let rest_u1 = normalize3(sub3(p_mid, p_root));
            let q1 = quat_from_two_vectors(rest_u1, u1_des);

            let new_mid = add3(p_root, scale3_local(u1_des, l1));
            let u2_des = normalize3(sub3(
                add3(p_root, scale3_local(dir, d)),
                new_mid,
            ));
            let rest_u2 = normalize3(sub3(p_end, p_mid));
            let u2_cur = q1.rotate_vec(rest_u2);
            let q2 = quat_from_two_vectors(u2_cur, u2_des);

            if let Some(s) = quats.get_mut(i_root) {
                *s = [q1.x as f32, q1.y as f32, q1.z as f32, q1.w as f32];
            }
            if let Some(s) = quats.get_mut(i_mid) {
                *s = [q2.x as f32, q2.y as f32, q2.z as f32, q2.w as f32];
            }
        }

        SketchIkPose22 {
            root_pos_m: hip_shift_m,
            bone_quats: quats,
            max_target_err_mm: max_err_mm,
        }
    }
}

#[inline]
fn scale3_local(v: [f64; 3], s: f64) -> [f64; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

#[inline]
fn norm3(v: [f64; 3]) -> f64 {
    dot3(v, v).sqrt()
}

#[inline]
fn normalize3(v: [f64; 3]) -> [f64; 3] {
    let l = norm3(v);
    if l <= 1e-12 {
        [0.0, -1.0, 0.0]
    } else {
        [v[0] / l, v[1] / l, v[2] / l]
    }
}

fn quat_from_two_vectors(u: [f64; 3], v: [f64; 3]) -> Quat64 {
    let d = dot3(u, v).clamp(-1.0, 1.0);
    if d > 0.999999 {
        return Quat64::IDENTITY;
    }
    if d < -0.999999 {
        let ortho = if u[0].abs() < 0.8 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] };
        let axis = normalize3(cross3(u, ortho));
        return Quat64::from_axis_angle(axis, std::f64::consts::PI);
    }
    let c = cross3(u, v);
    Quat64 {
        w: 1.0 + d,
        x: c[0],
        y: c[1],
        z: c[2],
    }
    .normalize()
}
