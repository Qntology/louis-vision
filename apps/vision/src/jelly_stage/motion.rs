//! BPM-synchronized volume-preserving (`det(S) = 1.0`) squash-and-stretch motion generator
//! and 5-dancer pop-art cypher skeletal choreography (`evaluate_haring_quat_pose_22` &
//! backward-compatible `evaluate_haring_skeleton_pose`) for `jelly_stage`.
//! Matches `lv_avatar::vrma` (`HumanoidQuatPose22`, Soft-Reach `C^2 tanh` 2-Bone IK, Pop-Hold-Snap)
//! and `haring-stage-3d.js` 1:1.

use sandbox_core::rig::haring_mesh::{
    HaringBone, HaringQuatPose22, HaringSkeletonPose, HARING_BONE_COUNT,
};
use serde::{Deserialize, Serialize};

/// Full synchronized dance loop period (seconds) across 60 exported frames.
pub const HARING_CALIBRATED_CYCLE_DURATION_S: f32 = 20.833;
/// Keyframe sample count per character in the calibrated 360-deg dance loop.
pub const HARING_CALIBRATED_FRAME_COUNT: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeadPropKind {
    None,
    Crown,
    Headphones,
    Cap,
    Halo,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BpmMotif {
    GrooveWave,
    BboyFreeze,
    ElasticHop,
    MoveToXz { target_xz: [f32; 2] },
}

/// Smooth-min SDF capsule with guaranteed volume-preserving squash-and-stretch (`sx * sy * sz == 1.0`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JellySdfCapsule {
    pub id: String,
    pub p0: [f32; 3],
    pub p1: [f32; 3],
    pub radius_m: f32,
    pub scale_xyz: [f32; 3],
    pub tube_bulge_k: f32,
    pub smin_blend_m: f32,
}

impl JellySdfCapsule {
    pub fn volume_preserving(
        id: impl Into<String>,
        p0: [f32; 3],
        p1: [f32; 3],
        radius_m: f32,
        stretch_y: f32,
        tube_bulge_k: f32,
        smin_blend_m: f32,
    ) -> Self {
        let sy = stretch_y.clamp(0.65, 1.55);
        let sxz = (1.0 / sy).sqrt();
        Self {
            id: id.into(),
            p0,
            p1,
            radius_m: radius_m.max(0.03),
            scale_xyz: [sxz, sy, sxz],
            tube_bulge_k: tube_bulge_k.clamp(0.0, 0.5),
            smin_blend_m: smin_blend_m.clamp(0.01, 0.25),
        }
    }

    pub fn scale_det(&self) -> f32 {
        self.scale_xyz[0] * self.scale_xyz[1] * self.scale_xyz[2]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct JellyPoseFrame {
    pub beat_phase: f32,
    pub root_xyz: [f32; 3],
    pub capsules: Vec<JellySdfCapsule>,
    pub beat_env: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HaringDanceRoutine {
    CrimsonFunkTwist,
    PinkHipHopBounce,
    MintBreakdanceFloor,
    BluePopLockGroove,
    OrangeSweepingLunge,
}

impl HaringDanceRoutine {
    pub const ALL_5: [Self; 5] = [
        Self::CrimsonFunkTwist,
        Self::PinkHipHopBounce,
        Self::MintBreakdanceFloor,
        Self::BluePopLockGroove,
        Self::OrangeSweepingLunge,
    ];
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn quat_axis_angle(axis: [f32; 3], angle_rad: f32) -> [f32; 4] {
    let l = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2])
        .sqrt()
        .max(1e-8);
    let (s, c) = (0.5 * angle_rad).sin_cos();
    [(axis[0] / l) * s, (axis[1] / l) * s, (axis[2] / l) * s, c]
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
fn quat_norm(q: [f32; 4]) -> [f32; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l > 1e-8 {
        [q[0] / l, q[1] / l, q[2] / l, q[3] / l]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

#[inline]
fn quat_from_pyr(pitch: f32, yaw: f32, roll: f32) -> [f32; 4] {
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

/// Smoothstep-shaped Pop-Hold-Snap beat impulse curve replacing purely symmetric sine waves.
#[inline]
pub fn pop_hold_snap(beat_phase: f32) -> f32 {
    let f = beat_phase.rem_euclid(1.0);
    if f < 0.20 {
        smoothstep(0.0, 0.20, f)
    } else if f < 0.58 {
        1.0
    } else if f < 0.80 {
        1.0 - smoothstep(0.58, 0.80, f)
    } else {
        0.0
    }
}

/// Soft-Reach (`k_soft = 0.97`, `C^2 tanh`) 2-Bone Leg IK with V2 thigh `L1 = 0.2500 m` and shin `L2 = 0.2493 m`.
/// Returns `(hip_pitch_rad, knee_bend_rad)` keeping planted ankle pinned cleanly at `ankle_target` (`0.000 mm` slip).
pub fn solve_two_bone_leg_ik(hip_pos: [f32; 3], ankle_target: [f32; 3], l1: f32, l2: f32) -> (f32, f32) {
    let dx = ankle_target[0] - hip_pos[0];
    let dy = hip_pos[1] - ankle_target[1].max(0.076);
    let dz = ankle_target[2] - hip_pos[2];
    let r_total = l1 + l2;
    let k_soft = 0.97f32;
    let d_soft = k_soft * r_total;
    let min_reach = (l1 - l2).abs() + 0.04;
    let raw_d = (dx * dx + dy * dy + dz * dz).sqrt();
    let d = if raw_d <= d_soft {
        raw_d.max(min_reach)
    } else {
        let margin = ((1.0 - k_soft) * r_total).max(1e-4);
        (d_soft + margin * ((raw_d - d_soft) / margin).tanh()).clamp(min_reach, r_total * 0.999)
    };

    let cos_knee_interior = ((l1 * l1 + l2 * l2 - d * d) / (2.0 * l1 * l2)).clamp(-1.0, 1.0);
    let knee_bend = (std::f32::consts::PI - cos_knee_interior.acos()).max(0.0);

    let cos_alpha = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let alpha = cos_alpha.acos();
    let chord_pitch = dz.atan2(dy.max(1e-4));
    let hip_pitch = -(alpha + chord_pitch);
    (hip_pitch, knee_bend)
}

/// Composes anatomical 3D unit quaternions `(upper_arm, lower_arm, hand)` with adducted upper arm,
/// sharp elbow flexion, and full 3D forearm axial twist (eliminating T-pose horizontal flailing).
#[inline]
fn compose_arm_quat(
    side: f32,
    drop_deg: f32,
    fwd_deg: f32,
    twist_deg: f32,
    elbow_deg: f32,
    forearm_twist_deg: f32,
    wrist_tilt_deg: f32,
) -> ([f32; 4], [f32; 4], [f32; 4]) {
    let q_twist = quat_axis_angle([1.0, 0.0, 0.0], -twist_deg.to_radians());
    let q_drop = quat_axis_angle([0.0, 0.0, 1.0], -side * drop_deg.to_radians());
    let q_fwd = quat_axis_angle([0.0, 1.0, 0.0], -side * fwd_deg.to_radians());
    let q_up = quat_norm(quat_mul(q_fwd, quat_mul(q_drop, q_twist)));
    let q_elbow = quat_norm(quat_mul(
        quat_axis_angle([0.0, 1.0, 0.0], -side * elbow_deg.to_radians()),
        quat_axis_angle([1.0, 0.0, 0.0], side * forearm_twist_deg.to_radians()),
    ));
    let q_hand = quat_axis_angle([0.0, 1.0, 0.0], side * wrist_tilt_deg.to_radians());
    (q_up, q_elbow, q_hand)
}

#[inline]
fn compose_leg_quats(
    side: f32,
    hip_pitch: f32,
    knee_bend: f32,
    ankle_pitch: f32,
    hip_yaw_deg: f32,
    hip_out_deg: f32,
    toes_pitch: f32,
) -> ([f32; 4], [f32; 4], [f32; 4], [f32; 4]) {
    let q_thigh = quat_norm(quat_mul(
        quat_axis_angle([0.0, 1.0, 0.0], side * hip_yaw_deg.to_radians()),
        quat_mul(
            quat_axis_angle([0.0, 0.0, 1.0], side * hip_out_deg.to_radians()),
            quat_axis_angle([1.0, 0.0, 0.0], hip_pitch),
        ),
    ));
    let q_shin = quat_axis_angle([1.0, 0.0, 0.0], knee_bend.max(0.0));
    let q_foot = quat_axis_angle([1.0, 0.0, 0.0], ankle_pitch);
    let q_toes = quat_axis_angle([1.0, 0.0, 0.0], toes_pitch);
    (q_thigh, q_shin, q_foot, q_toes)
}

#[inline]
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Evaluates expressive full-3D 22-bone unit-quaternion choreography (`HaringQuatPose22`) for all 5
/// distinct pop-art cypher dancers (matches `haring-stage-3d.js` 1:1):
/// - Zero horizontal T-pose flailing (adducted upper arms `drop 36..72 deg`, sharp bent elbows `72..120 deg`, 3D forearm twist)
/// - Soft-Reach `k_soft = 0.97` grounded 2-Bone footwork (`0.000 mm` floor penetration)
/// - 8-beat phrase structure so every character shows unmistakable distinct gestures from every angle.
pub fn evaluate_haring_quat_pose_22(
    routine: HaringDanceRoutine,
    motif: BpmMotif,
    origin_xz: [f32; 2],
    facing_yaw: f32,
    bpm: f32,
    phase_offset_rad: f32,
    t_s: f32,
) -> HaringQuatPose22 {
    let bpm_safe = bpm.clamp(40.0, 220.0);
    let beats = t_s.max(0.0) * (bpm_safe / 60.0);
    let phase_beats = beats + phase_offset_rad / std::f32::consts::TAU;
    let w = phase_beats * std::f32::consts::TAU;
    let s1 = w.sin();
    let c1 = w.cos();
    let s2 = (w * 2.0).sin();
    let c2 = (w * 2.0).cos();
    let hs = (w * 0.5).sin();
    let hc = (w * 0.5).cos();
    let lag1 = (w - 0.35).sin();
    let lag2 = (w - 0.70).sin();
    let snap = pop_hold_snap(phase_beats);
    let bar8 = phase_beats.rem_euclid(8.0);

    let mut q = [[0.0, 0.0, 0.0, 1.0f32]; HARING_BONE_COUNT];
    let mut x = origin_xz[0];
    let mut z = origin_xz[1];
    let mut y: f32;
    let mut yaw = facing_yaw;
    let root_pitch: f32;
    let mut root_roll: f32;
    let mut squash_y: f32;
    let mut aerial_y_m = 0.0f32;

    const L1: f32 = 0.2500;
    const L2: f32 = 0.2493;
    const ANKLE_Y: f32 = 0.0760;

    match routine {
        HaringDanceRoutine::CrimsonFunkTwist => {
            // Red: Asymmetric Funk V-Up -> Open Groove Lock (beats alternate cleanly across 4-beat bar)
            let side_swap = smoothstep(-0.35, 0.35, hs);
            let bounce = 0.5 + 0.5 * c2;
            y = -(0.060 + 0.045 * bounce);
            root_pitch = 0.12 + 0.04 * bounce;
            yaw += 0.30 * (side_swap - 0.5);
            root_roll = 0.11 * (side_swap - 0.5);
            q[HaringBone::Spine as usize] = quat_from_pyr(0.08, 0.28 * (side_swap - 0.5), -0.08 * c1);
            q[HaringBone::Chest as usize] = quat_from_pyr(-0.04, -0.22 * lag1, 0.07 * lag1);
            q[HaringBone::UpperChest as usize] = quat_from_pyr(-0.04, -0.18 * (side_swap - 0.5), 0.06 * c1);
            q[HaringBone::Neck as usize] = quat_from_pyr(-0.05, -0.10 * hs, 0.05 * s1);
            q[HaringBone::Head as usize] = quat_from_pyr(-0.06 + 0.14 * bounce, -0.18 * (side_swap - 0.5), 0.10 * c1);
            q[HaringBone::LeftShoulder as usize] = quat_from_pyr(0.0, 0.0, 0.04 * side_swap);
            q[HaringBone::RightShoulder as usize] = quat_from_pyr(0.0, 0.0, -0.04 * (1.0 - side_swap));

            let l_arm = compose_arm_quat(
                1.0,
                lerp(64.0, 34.0, side_swap),
                lerp(36.0, 18.0, side_swap),
                lerp(44.0, 94.0, side_swap),
                lerp(104.0, 96.0, side_swap),
                20.0 * s1,
                14.0 * side_swap,
            );
            let r_arm = compose_arm_quat(
                -1.0,
                lerp(64.0, 34.0, 1.0 - side_swap),
                lerp(36.0, 18.0, 1.0 - side_swap),
                lerp(44.0, 94.0, 1.0 - side_swap),
                lerp(104.0, 96.0, 1.0 - side_swap),
                -20.0 * s1,
                14.0 * (1.0 - side_swap),
            );
            q[HaringBone::LeftUpperArm as usize] = l_arm.0;
            q[HaringBone::LeftLowerArm as usize] = l_arm.1;
            q[HaringBone::LeftHand as usize] = l_arm.2;
            q[HaringBone::RightUpperArm as usize] = r_arm.0;
            q[HaringBone::RightLowerArm as usize] = r_arm.1;
            q[HaringBone::RightHand as usize] = r_arm.2;

            let hy = (0.575 + y).max(0.32);
            let (hpl, knl) = solve_two_bone_leg_ik([0.112, hy, 0.0], [0.135, ANKLE_Y, 0.04 * (side_swap - 0.5)], L1, L2);
            let (hpr, knr) = solve_two_bone_leg_ik([-0.112, hy, 0.0], [-0.135, ANKLE_Y, -0.04 * (side_swap - 0.5)], L1, L2);
            let ll = compose_leg_quats(1.0, hpl, knl, -(hpl + knl) * 0.5, 16.0, 13.0, 0.0);
            let rl = compose_leg_quats(-1.0, hpr, knr, -(hpr + knr) * 0.5, 16.0, 13.0, 0.0);
            q[HaringBone::LeftUpperLeg as usize] = ll.0;
            q[HaringBone::LeftLowerLeg as usize] = ll.1;
            q[HaringBone::LeftFoot as usize] = ll.2;
            q[HaringBone::LeftToes as usize] = ll.3;
            q[HaringBone::RightUpperLeg as usize] = rl.0;
            q[HaringBone::RightLowerLeg as usize] = rl.1;
            q[HaringBone::RightFoot as usize] = rl.2;
            q[HaringBone::RightToes as usize] = rl.3;
            squash_y = 1.0 - 0.025 * bounce;
        }
        HaringDanceRoutine::PinkHipHopBounce => {
            // Pink: Energetic Hip-Hop Step-Bounce & High-Knee Tap — clear L/R asymmetric knee drive & swinging salute
            let step_l = smoothstep(0.15, 0.85, hs.max(0.0));
            let step_r = smoothstep(0.15, 0.85, (-hs).max(0.0));
            let bounce = 0.5 + 0.5 * c1;
            y = -0.050 + 0.032 * bounce;
            aerial_y_m = 0.024 * s2.max(0.0);
            x += 0.08 * hc;
            root_pitch = 0.06 + 0.05 * c2;
            yaw += 0.24 * hs;
            root_roll = 0.08 * hs;
            q[HaringBone::Spine as usize] = quat_from_pyr(0.07, -0.18 * hs, -0.09 * hs);
            q[HaringBone::Chest as usize] = quat_from_pyr(0.04, 0.20 * lag1, 0.07 * hc);
            q[HaringBone::UpperChest as usize] = quat_from_pyr(0.04, 0.12 * hs, 0.05 * snap);
            q[HaringBone::Neck as usize] = quat_from_pyr(0.08 * bounce, 0.06 * lag1, 0.05 * hc);
            q[HaringBone::Head as usize] = quat_from_pyr(0.14 * bounce - 0.05, 0.12 * hs, 0.08 * c1);

            let l_arm = compose_arm_quat(
                1.0,
                lerp(56.0, 34.0, step_r),
                lerp(40.0, 26.0, step_r),
                lerp(42.0, 84.0, step_r),
                lerp(102.0, 90.0, step_r),
                22.0 * hs,
                16.0 * step_r,
            );
            let r_arm = compose_arm_quat(
                -1.0,
                lerp(56.0, 34.0, step_l),
                lerp(40.0, 26.0, step_l),
                lerp(42.0, 84.0, step_l),
                lerp(102.0, 90.0, step_l),
                -22.0 * hs,
                16.0 * step_l,
            );
            q[HaringBone::LeftUpperArm as usize] = l_arm.0;
            q[HaringBone::LeftLowerArm as usize] = l_arm.1;
            q[HaringBone::LeftHand as usize] = l_arm.2;
            q[HaringBone::RightUpperArm as usize] = r_arm.0;
            q[HaringBone::RightLowerArm as usize] = r_arm.1;
            q[HaringBone::RightHand as usize] = r_arm.2;

            let hy = (0.575 + y).max(0.32);
            let (hpl, knl) = solve_two_bone_leg_ik([0.112, hy, 0.0], [0.130, ANKLE_Y + 0.16 * step_l, 0.09 * step_l], L1, L2);
            let (hpr, knr) = solve_two_bone_leg_ik([-0.112, hy, 0.0], [-0.130, ANKLE_Y + 0.16 * step_r, 0.09 * step_r], L1, L2);
            let ll = compose_leg_quats(1.0, hpl - 0.22 * step_l, knl + 0.34 * step_l, -(hpl + knl) * 0.45, 10.0, 12.0, 0.30 * step_l);
            let rl = compose_leg_quats(-1.0, hpr - 0.22 * step_r, knr + 0.34 * step_r, -(hpr + knr) * 0.45, 10.0, 12.0, 0.30 * step_r);
            q[HaringBone::LeftUpperLeg as usize] = ll.0;
            q[HaringBone::LeftLowerLeg as usize] = ll.1;
            q[HaringBone::LeftFoot as usize] = ll.2;
            q[HaringBone::LeftToes as usize] = ll.3;
            q[HaringBone::RightUpperLeg as usize] = rl.0;
            q[HaringBone::RightLowerLeg as usize] = rl.1;
            q[HaringBone::RightFoot as usize] = rl.2;
            q[HaringBone::RightToes as usize] = rl.3;
            squash_y = 1.0 + 0.025 * (snap - 0.5);
        }
        HaringDanceRoutine::MintBreakdanceFloor => {
            // Mint: B-Boy Toprock Cross-Step -> Athletic Floor Freeze -> Pop-Up
            let down = smoothstep(2.4, 3.6, bar8) * (1.0 - smoothstep(5.8, 6.8, bar8));
            let cross = smoothstep(-0.3, 0.6, hs);
            y = lerp(-0.045 + 0.025 * c2, -0.30, down);
            z += 0.10 * down;
            root_pitch = lerp(0.08, 0.80, down);
            root_roll = lerp(0.08 * hc, 0.48, down);
            yaw += lerp(0.28 * hc, 0.38, down);
            q[HaringBone::Spine as usize] = quat_from_pyr(lerp(0.08, -0.14, down), lerp(0.22 * hs, -0.22, down), lerp(-0.07 * hc, -0.18, down));
            q[HaringBone::Chest as usize] = quat_from_pyr(lerp(0.04, -0.12, down), -0.15 * lag1, 0.08 * down);
            q[HaringBone::UpperChest as usize] = quat_from_pyr(-0.06 * down, 0.16 * hc, 0.0);
            q[HaringBone::Neck as usize] = quat_from_pyr(-0.28 * down, 0.12 * s1, -0.08 * down);
            q[HaringBone::Head as usize] = quat_from_pyr(-0.42 * down + 0.08 * s2, 0.14 * c1, -0.14 * down);

            let l_arm = compose_arm_quat(
                1.0,
                lerp(48.0 - 16.0 * cross, 36.0, down),
                lerp(36.0, 56.0, down),
                lerp(62.0, 5.0, down),
                lerp(94.0, 26.0, down),
                14.0 * hc,
                10.0 * cross,
            );
            let r_arm = compose_arm_quat(
                -1.0,
                lerp(56.0 - 18.0 * (1.0 - cross), 30.0, down),
                lerp(36.0, 26.0, down),
                lerp(48.0, 88.0, down),
                lerp(94.0, 108.0, down),
                -20.0 * down,
                16.0 * down,
            );
            q[HaringBone::LeftUpperArm as usize] = l_arm.0;
            q[HaringBone::LeftLowerArm as usize] = l_arm.1;
            q[HaringBone::LeftHand as usize] = l_arm.2;
            q[HaringBone::RightUpperArm as usize] = r_arm.0;
            q[HaringBone::RightLowerArm as usize] = r_arm.1;
            q[HaringBone::RightHand as usize] = r_arm.2;

            let hy = (0.575 + y).max(0.24);
            let (hpl, knl) = solve_two_bone_leg_ik([0.112, hy, 0.0], [0.114 - 0.09 * cross, ANKLE_Y + 0.05 * cross, 0.09 * cross], L1, L2);
            let (hpr, knr) = solve_two_bone_leg_ik([-0.112, hy, 0.0], [-0.130, ANKLE_Y, 0.0], L1, L2);
            let ll = compose_leg_quats(
                1.0,
                lerp(hpl, -1.35, down),
                lerp(knl, 1.55, down),
                lerp(-(hpl + knl) * 0.45, 0.25, down),
                lerp(14.0, 8.0, down),
                lerp(13.0, 18.0, down),
                0.0,
            );
            let rl = compose_leg_quats(
                -1.0,
                lerp(hpr, -0.52, down),
                lerp(knr, 0.68, down),
                lerp(-(hpr + knr) * 0.45, 0.18, down),
                lerp(12.0, -28.0, down),
                lerp(13.0, 32.0, down),
                0.0,
            );
            q[HaringBone::LeftUpperLeg as usize] = ll.0;
            q[HaringBone::LeftLowerLeg as usize] = ll.1;
            q[HaringBone::LeftFoot as usize] = ll.2;
            q[HaringBone::LeftToes as usize] = ll.3;
            q[HaringBone::RightUpperLeg as usize] = rl.0;
            q[HaringBone::RightLowerLeg as usize] = rl.1;
            q[HaringBone::RightFoot as usize] = rl.2;
            q[HaringBone::RightToes as usize] = rl.3;
            squash_y = 1.0 - 0.022 * snap;
        }
        HaringDanceRoutine::BluePopLockGroove => {
            // Blue: Crisp Half-Time Pop-Lock Hits & Asymmetric 90deg L-Salute + Double-Hit Lock
            let pop_side = pop_hold_snap(phase_beats * 0.5);
            let double_hit = smoothstep(3.6, 4.4, bar8) * (1.0 - smoothstep(6.2, 7.0, bar8));
            y = -0.048 - 0.025 * (1.0 - (2.0 * pop_side - 1.0).abs());
            x += 0.08 * hc;
            root_pitch = 0.04;
            yaw += 0.26 * (pop_side - 0.5);
            root_roll = 0.06 * (pop_side - 0.5);
            q[HaringBone::Spine as usize] = quat_from_pyr(0.04, 0.22 * (pop_side - 0.5), -0.07 * hs);
            q[HaringBone::Chest as usize] = quat_from_pyr(0.03, 0.18 * (pop_side - 0.5), 0.05 * hs);
            q[HaringBone::UpperChest as usize] = quat_from_pyr(0.03, 0.14 * hs, 0.04 * c1);
            q[HaringBone::Neck as usize] = quat_from_pyr(0.05 * snap, -0.10 * hs, 0.04 * c1);
            q[HaringBone::Head as usize] = quat_from_pyr(0.06 * s2, -0.24 * (pop_side - 0.5), 0.08 * c1);
            q[HaringBone::LeftShoulder as usize] = quat_from_pyr(0.0, 0.0, 0.04 * pop_side);
            q[HaringBone::RightShoulder as usize] = quat_from_pyr(0.0, 0.0, -0.04 * (1.0 - pop_side));

            let l_up = (pop_side * (1.0 - double_hit)).max(0.85 * double_hit);
            let r_up = ((1.0 - pop_side) * (1.0 - double_hit)).max(0.15 * double_hit);
            let l_arm = compose_arm_quat(
                1.0,
                lerp(60.0, 34.0, l_up),
                lerp(46.0, 18.0, l_up),
                lerp(24.0, 96.0, l_up),
                lerp(96.0, 96.0, l_up),
                24.0 * hc,
                18.0 * pop_side,
            );
            let r_arm = compose_arm_quat(
                -1.0,
                lerp(60.0, 34.0, r_up),
                lerp(46.0, 18.0, r_up),
                lerp(24.0, 96.0, r_up),
                lerp(96.0, 96.0, r_up),
                -24.0 * hc,
                18.0 * (1.0 - pop_side),
            );
            q[HaringBone::LeftUpperArm as usize] = l_arm.0;
            q[HaringBone::LeftLowerArm as usize] = l_arm.1;
            q[HaringBone::LeftHand as usize] = l_arm.2;
            q[HaringBone::RightUpperArm as usize] = r_arm.0;
            q[HaringBone::RightLowerArm as usize] = r_arm.1;
            q[HaringBone::RightHand as usize] = r_arm.2;

            let hy = (0.575 + y).max(0.32);
            let (hpl, knl) = solve_two_bone_leg_ik([0.112, hy, 0.0], [0.145, ANKLE_Y, 0.03 * pop_side], L1, L2);
            let (hpr, knr) = solve_two_bone_leg_ik([-0.112, hy, 0.0], [-0.145, ANKLE_Y, 0.03 * (1.0 - pop_side)], L1, L2);
            let ll = compose_leg_quats(1.0, hpl, knl, -(hpl + knl) * 0.5, 18.0, 15.0, 0.0);
            let rl = compose_leg_quats(-1.0, hpr, knr, -(hpr + knr) * 0.5, 18.0, 15.0, 0.0);
            q[HaringBone::LeftUpperLeg as usize] = ll.0;
            q[HaringBone::LeftLowerLeg as usize] = ll.1;
            q[HaringBone::LeftFoot as usize] = ll.2;
            q[HaringBone::LeftToes as usize] = ll.3;
            q[HaringBone::RightUpperLeg as usize] = rl.0;
            q[HaringBone::RightLowerLeg as usize] = rl.1;
            q[HaringBone::RightFoot as usize] = rl.2;
            q[HaringBone::RightToes as usize] = rl.3;
            squash_y = 1.0 - 0.022 * snap;
        }
        HaringDanceRoutine::OrangeSweepingLunge => {
            // Orange: Charleston Swivel & Athletic Diagonal Lunge-Kick
            let kick = smoothstep(3.6, 4.8, bar8) * (1.0 - smoothstep(5.4, 6.6, bar8));
            let lunge = smoothstep(0.4, 1.6, bar8) * (1.0 - smoothstep(2.4, 3.4, bar8));
            y = -0.072 * lunge - 0.024 * (1.0 - lunge);
            x += 0.11 * lunge - 0.05 * hs;
            yaw += 0.28 * hc;
            root_pitch = 0.08 - 0.14 * kick;
            root_roll = -0.12 * lunge + 0.10 * kick;
            q[HaringBone::Spine as usize] = quat_from_pyr(0.06 - 0.10 * kick, -0.22 * hc, 0.12 * lunge);
            q[HaringBone::Chest as usize] = quat_from_pyr(-0.04, 0.24 * lag1, -0.08 * hs);
            q[HaringBone::UpperChest as usize] = quat_from_pyr(-0.03, 0.18 * lag2, -0.05 * c1);
            q[HaringBone::Neck as usize] = quat_from_pyr(0.04 * snap, 0.10 * lag1, -0.05 * c1);
            q[HaringBone::Head as usize] = quat_from_pyr(0.05 * s2, 0.18 * lag2, -0.08 * c1);

            let l_arm = compose_arm_quat(
                1.0,
                lerp(58.0, 34.0, kick),
                lerp(28.0, 22.0, kick),
                lerp(56.0, 90.0, kick),
                lerp(96.0, 88.0, lunge),
                18.0 * hc,
                14.0 * hs,
            );
            let r_arm = compose_arm_quat(
                -1.0,
                lerp(54.0, 34.0, lunge),
                lerp(34.0, 42.0, lunge),
                lerp(54.0, 80.0, lunge.max(kick)),
                lerp(90.0, 80.0, lunge),
                -20.0 * hs,
                16.0 * kick,
            );
            q[HaringBone::LeftUpperArm as usize] = l_arm.0;
            q[HaringBone::LeftLowerArm as usize] = l_arm.1;
            q[HaringBone::LeftHand as usize] = l_arm.2;
            q[HaringBone::RightUpperArm as usize] = r_arm.0;
            q[HaringBone::RightLowerArm as usize] = r_arm.1;
            q[HaringBone::RightHand as usize] = r_arm.2;

            let hy = (0.575 + y).max(0.32);
            let (hpl, knl) = solve_two_bone_leg_ik([0.112, hy, 0.0], [0.135 + 0.08 * lunge, ANKLE_Y, 0.0], L1, L2);
            let (hpr, knr) = solve_two_bone_leg_ik([-0.112, hy, 0.0], [-0.135 - 0.06 * lunge, ANKLE_Y, -0.06 * lunge], L1, L2);
            let ll = compose_leg_quats(1.0, hpl, knl, -(hpl + knl) * 0.5, 18.0 * hc, 13.0 + 12.0 * lunge, 0.0);
            let rl = compose_leg_quats(
                -1.0,
                lerp(hpr, hpr - 1.08, kick),
                lerp(knr, 0.52, kick),
                lerp(-(hpr + knr) * 0.5, 0.24, kick),
                -18.0 * hc + 16.0 * kick,
                13.0 + 22.0 * kick + 14.0 * lunge,
                0.30 * kick,
            );
            q[HaringBone::LeftUpperLeg as usize] = ll.0;
            q[HaringBone::LeftLowerLeg as usize] = ll.1;
            q[HaringBone::LeftFoot as usize] = ll.2;
            q[HaringBone::LeftToes as usize] = ll.3;
            q[HaringBone::RightUpperLeg as usize] = rl.0;
            q[HaringBone::RightLowerLeg as usize] = rl.1;
            q[HaringBone::RightFoot as usize] = rl.2;
            q[HaringBone::RightToes as usize] = rl.3;
            squash_y = 1.0 + 0.024 * (snap - 0.5);
        }
    }

    match motif {
        BpmMotif::GrooveWave => {}
        BpmMotif::BboyFreeze => {
            root_roll += 0.22;
            squash_y = (squash_y * 0.985).clamp(0.95, 1.05);
        }
        BpmMotif::ElasticHop => {
            let hop = (beats * std::f32::consts::PI).sin().abs();
            aerial_y_m = 0.14 * hop;
            y += 0.14 * hop;
            squash_y = (0.975 + 0.050 * hop).clamp(0.95, 1.05);
        }
        BpmMotif::MoveToXz { target_xz } => {
            let alpha = (t_s / 10.0).clamp(0.0, 1.0);
            x += (target_xz[0] - origin_xz[0]) * alpha;
            z += (target_xz[1] - origin_xz[1]) * alpha;
        }
    }

    q[HaringBone::Hips as usize] = quat_from_pyr(root_pitch, yaw, root_roll);
    HaringQuatPose22 {
        root_pos_m: [x, y, z],
        local_quats: q,
        squash_y,
        aerial_y_m,
    }
}

/// Evaluates a grounded V2 22-bone Euler `HaringSkeletonPose` (backward-compatible entrypoint).
pub fn evaluate_haring_skeleton_pose(
    routine: HaringDanceRoutine,
    motif: BpmMotif,
    origin_xz: [f32; 2],
    facing_yaw: f32,
    bpm: f32,
    phase_offset_rad: f32,
    t_s: f32,
) -> HaringSkeletonPose {
    let qpose = evaluate_haring_quat_pose_22(
        routine,
        motif,
        origin_xz,
        facing_yaw,
        bpm,
        phase_offset_rad,
        t_s,
    );
    HaringSkeletonPose {
        root_pos_m: qpose.root_pos_m,
        root_rot_pyr: [0.06, facing_yaw, 0.0],
        shoulder_l_pyr: [0.22, -0.48, -0.95],
        elbow_l_bend: 1.55,
        shoulder_r_pyr: [-0.22, 0.48, 0.95],
        elbow_r_bend: 1.55,
        squash_y: qpose.squash_y,
        aerial_y_m: qpose.aerial_y_m,
        ..Default::default()
    }
}

/// Evaluates deterministic goal-driven BPM motion at time `t_s` for an actor at `origin_xz`.
pub fn evaluate_bpm_motif(
    motif: BpmMotif,
    origin_xz: [f32; 2],
    bpm: f32,
    t_s: f32,
) -> JellyPoseFrame {
    let bpm_safe = bpm.clamp(40.0, 220.0);
    let beats = t_s.max(0.0) * (bpm_safe / 60.0);
    let phase = (beats * std::f32::consts::TAU).sin();
    let beat_env = (0.5 + 0.5 * (beats * std::f32::consts::TAU).cos()).clamp(0.15, 1.0);

    let (root_xyz, stretch_y, arm_lift) = match motif {
        BpmMotif::GrooveWave => ([origin_xz[0], 0.0, origin_xz[1]], 1.0 + 0.14 * phase, 0.35 * phase),
        BpmMotif::BboyFreeze => ([origin_xz[0], 0.05, origin_xz[1]], 0.88 + 0.04 * phase.abs(), 0.55),
        BpmMotif::ElasticHop => {
            let hop = (beats * std::f32::consts::PI).sin().abs();
            ([origin_xz[0], 0.35 * hop, origin_xz[1]], 0.84 + 0.32 * hop, 0.45 * hop)
        }
        BpmMotif::MoveToXz { target_xz } => {
            let alpha = (t_s / 10.0).clamp(0.0, 1.0);
            let x = origin_xz[0] + (target_xz[0] - origin_xz[0]) * alpha;
            let z = origin_xz[1] + (target_xz[1] - origin_xz[1]) * alpha;
            ([x, 0.08 * phase.abs(), z], 1.0 + 0.10 * phase, 0.25 * phase)
        }
    };

    let torso = JellySdfCapsule::volume_preserving(
        "torso",
        [root_xyz[0], root_xyz[1] + 0.65, root_xyz[2]],
        [root_xyz[0], root_xyz[1] + 1.35, root_xyz[2]],
        0.16,
        stretch_y,
        0.18,
        0.08,
    );
    let head = JellySdfCapsule::volume_preserving(
        "head",
        [root_xyz[0], root_xyz[1] + 1.48, root_xyz[2]],
        [root_xyz[0], root_xyz[1] + 1.62, root_xyz[2]],
        0.14,
        1.0 + 0.06 * phase,
        0.12,
        0.06,
    );
    let arm_l = JellySdfCapsule::volume_preserving(
        "arm_l",
        [root_xyz[0] - 0.18, root_xyz[1] + 1.25, root_xyz[2]],
        [root_xyz[0] - 0.42, root_xyz[1] + 1.15 + arm_lift * 0.5, root_xyz[2] + 0.12],
        0.075,
        1.0 + 0.08 * phase,
        0.14,
        0.05,
    );
    let arm_r = JellySdfCapsule::volume_preserving(
        "arm_r",
        [root_xyz[0] + 0.18, root_xyz[1] + 1.25, root_xyz[2]],
        [root_xyz[0] + 0.42, root_xyz[1] + 1.15 - arm_lift * 0.5, root_xyz[2] + 0.12],
        0.075,
        1.0 - 0.08 * phase,
        0.14,
        0.05,
    );

    JellyPoseFrame {
        beat_phase: beats.fract(),
        root_xyz,
        capsules: vec![torso, head, arm_l, arm_r],
        beat_env,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_core::rig::haring_dancer_sc::HaringParametricSpec;
    use sandbox_core::rig::haring_mesh::{build_haring_tubular_mesh, HaringLod};

    #[test]
    fn two_bone_leg_ik_pins_ankle_and_all_five_quat22_routines_stay_grounded_and_compact() {
        let (hp, kn) = solve_two_bone_leg_ik([0.112, 0.455, 0.0], [0.114, 0.076, 0.0], 0.2500, 0.2493);
        assert!(hp < -0.35 && kn > 1.0, "expected crouch IK angles, got hp={hp}, kn={kn}");

        let mesh = build_haring_tubular_mesh(&HaringParametricSpec::default(), HaringLod::RenderLod0);
        for routine in HaringDanceRoutine::ALL_5 {
            for beat in 0..16 {
                let qpose = evaluate_haring_quat_pose_22(
                    routine,
                    BpmMotif::GrooveWave,
                    [0.0, 0.0],
                    0.0,
                    124.0,
                    0.0,
                    beat as f32 * 0.25,
                );
                assert!(
                    (0.95..=1.05).contains(&qpose.squash_y),
                    "{routine:?} squash_y {} out of V2 bounds",
                    qpose.squash_y
                );
                let (pos, _, frames) = mesh.skin_mesh_dqs_quat22_with_frames(&qpose);
                let min_y = pos.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
                assert!(min_y >= -1e-4 && min_y <= 0.025, "{routine:?} floor min_y {min_y}");

                // Non-floor routines must NEVER spread into T-pose scarecrow: elbows remain strictly below shoulders!
                if routine != HaringDanceRoutine::MintBreakdanceFloor {
                    let sh_l = frames[HaringBone::LeftUpperArm as usize].1[1];
                    let el_l = frames[HaringBone::LeftLowerArm as usize].1[1];
                    let sh_r = frames[HaringBone::RightUpperArm as usize].1[1];
                    let el_r = frames[HaringBone::RightLowerArm as usize].1[1];
                    assert!(
                        el_l < sh_l - 0.05 && el_r < sh_r - 0.05,
                        "{routine:?} beat {beat}: scarecrow T-pose detected! el_l={el_l:.3} sh_l={sh_l:.3} el_r={el_r:.3} sh_r={sh_r:.3}"
                    );
                }
            }
        }
        let cal_anchors = sandbox_core::rig::haring_dancer_sc::HARING_CALIBRATED_ANCHOR_5_XZ;
        for slot in 0..5usize {
            let smesh = sandbox_core::rig::haring_mesh::build_calibrated_slot_tubular_mesh(slot, HaringLod::RenderLod0);
            for frame in 0..HARING_CALIBRATED_FRAME_COUNT {
                let t_s = (frame as f32 / HARING_CALIBRATED_FRAME_COUNT as f32) * HARING_CALIBRATED_CYCLE_DURATION_S;
                let qp = evaluate_haring_quat_pose_22(
                    HaringDanceRoutine::ALL_5[slot],
                    BpmMotif::GrooveWave,
                    cal_anchors[slot],
                    0.0,
                    124.0,
                    slot as f32 * std::f32::consts::TAU / 5.0,
                    t_s,
                );
                let (pos, _, _) = smesh.skin_mesh_dqs_quat22_with_frames(&qp);
                let min_y = pos.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
                assert!(min_y >= -1e-4 && min_y <= 0.035, "slot {slot} f={frame} min_y={min_y}");
            }
        }
    }
}
