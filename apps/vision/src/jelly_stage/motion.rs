//! BPM-synchronized volume-preserving (`det(S) = 1.0`) squash-and-stretch motion generator
//! and 5-dancer Sketchfab cypher skeletal choreography (`evaluate_haring_skeleton_pose`) for `jelly_stage`.

use sandbox_core::rig::haring_mesh::HaringSkeletonPose;
use serde::{Deserialize, Serialize};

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
    /// Builds a capsule whose scale tensor has exact unit determinant (`det(S) = 1.0`).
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

/// Smoothstep-shaped Pop-Hold-Snap beat impulse curve replacing purely symmetric sine waves.
#[inline]
pub fn pop_hold_snap(beat_phase: f32) -> f32 {
    let f = beat_phase.rem_euclid(1.0);
    if f < 0.25 {
        smoothstep(0.0, 0.25, f)
    } else if f < 0.55 {
        1.0
    } else if f < 0.80 {
        1.0 - smoothstep(0.55, 0.80, f)
    } else {
        0.0
    }
}

/// Analytic 2-Bone Leg IK (Law of Cosines) with V2 thigh `L1 = 0.250 m` and shin `L2 = 0.249 m`.
/// Returns `(hip_pitch_rad, knee_bend_rad)` keeping planted ankle pinned to `ankle_target` (e.g. `Y = 0.076 m`).
pub fn solve_two_bone_leg_ik(hip_pos: [f32; 3], ankle_target: [f32; 3], l1: f32, l2: f32) -> (f32, f32) {
    let dx = ankle_target[0] - hip_pos[0];
    let dy = hip_pos[1] - ankle_target[1];
    let dz = ankle_target[2] - hip_pos[2];
    let max_reach = (l1 + l2) * 0.996;
    let min_reach = (l1 - l2).abs() + 0.04;
    let raw_d = (dx * dx + dy * dy + dz * dz).sqrt();
    let d = raw_d.clamp(min_reach, max_reach);

    let cos_knee_interior = ((l1 * l1 + l2 * l2 - d * d) / (2.0 * l1 * l2)).clamp(-1.0, 1.0);
    let knee_bend = (std::f32::consts::PI - cos_knee_interior.acos()).max(0.0);

    let cos_alpha = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0);
    let alpha = cos_alpha.acos();
    let chord_pitch = dz.atan2(dy.max(1e-4));
    // Negative hip pitch raises thigh forward so backward knee bend brings ankle vertically under target
    let hip_pitch = -(alpha + chord_pitch);
    (hip_pitch, knee_bend)
}

/// Evaluates a grounded V2 22-bone `HaringSkeletonPose` matching the unified 5-dancer cypher
/// routines with analytic 2-Bone Leg IK, sequential spine->neck phase lag, Pop-Hold-Snap beats,
/// and subtle landing volume-preserving squash (`1.0 +/- 0.025`, `det(S) == 1.0`).
pub fn evaluate_haring_skeleton_pose(
    routine: HaringDanceRoutine,
    motif: BpmMotif,
    origin_xz: [f32; 2],
    facing_yaw: f32,
    bpm: f32,
    phase_offset_rad: f32,
    t_s: f32,
) -> HaringSkeletonPose {
    let bpm_safe = bpm.clamp(40.0, 220.0);
    let beats = t_s.max(0.0) * (bpm_safe / 60.0);
    let w = beats * std::f32::consts::TAU + phase_offset_rad;
    let s1 = w.sin();
    let c1 = w.cos();
    let s2 = (w * 2.0).sin();
    let c2 = (w * 2.0).cos();
    let half_s = (w * 0.5).sin();
    let lag1 = (w - 0.35).sin();
    let lag2 = (w - 0.70).sin();
    let snap = pop_hold_snap(beats + phase_offset_rad / std::f32::consts::TAU);

    let mut pose = HaringSkeletonPose::default();
    let mut x = origin_xz[0];
    let mut z = origin_xz[1];
    let mut y = 0.0f32;
    let mut yaw = facing_yaw;

    const L1: f32 = 0.250;
    const L2: f32 = 0.249;
    const ANKLE_FLOOR_Y: f32 = 0.076;

    match routine {
        HaringDanceRoutine::CrimsonFunkTwist => {
            // Deep-knee funk crouch with 2-Bone Leg IK, spine->upperChest->neck twist & bent-elbow waves
            let crouch = 0.075 + 0.045 * snap;
            y = -crouch;
            pose.root_rot_pyr = [0.16 + 0.04 * c2, yaw + 0.22 * s1, 0.07 * c1];
            pose.spine_pyr = [0.10, 0.22 * s1, -0.08 * c1];
            pose.chest_pyr = [-0.04, 0.16 * lag1, 0.07 * lag1];
            pose.upper_chest_pyr = [-0.04, -0.18 * lag2, 0.06 * s1];
            pose.neck_pyr = [-0.05, -0.10 * lag2, 0.05 * c1];
            pose.head_pyr = [-0.08 + 0.08 * snap, -0.14 * lag2, 0.09 * c1];
            pose.clavicle_l_pyr = [0.0, 0.0, 0.10 * snap];
            pose.shoulder_l_pyr = [0.18 * c1, -0.35 - 0.25 * s1, -0.62 + 0.38 * snap];
            pose.elbow_l_bend = 1.05 + 0.40 * snap;
            pose.clavicle_r_pyr = [0.0, 0.0, 0.10 * (1.0 - snap)];
            pose.shoulder_r_pyr = [-0.18 * c1, 0.35 + 0.25 * s1, 0.62 - 0.38 * (1.0 - snap)];
            pose.elbow_r_bend = 1.05 + 0.40 * (1.0 - snap);

            let hip_y = (0.575 + y).max(0.32);
            let (hp_l, kn_l) = solve_two_bone_leg_ik([0.112, hip_y, 0.0], [0.114, ANKLE_FLOOR_Y, 0.015], L1, L2);
            let (hp_r, kn_r) = solve_two_bone_leg_ik([-0.112, hip_y, 0.0], [-0.114, ANKLE_FLOOR_Y, -0.010], L1, L2);
            pose.hip_l_pyr = [hp_l, 0.06, 0.14];
            pose.knee_l_bend = kn_l;
            pose.ankle_l_bend = -(hp_l + kn_l) * 0.5;
            pose.hip_r_pyr = [hp_r, -0.06, -0.14];
            pose.knee_r_bend = kn_r;
            pose.ankle_r_bend = -(hp_r + kn_r) * 0.5;
            pose.squash_y = 1.0 - 0.025 * snap;
        }
        HaringDanceRoutine::PinkHipHopBounce => {
            // Alternate step-tap bounce with 2-Bone IK planted stance + heel lift toe-rocker & elbow pumps
            let step_l = s1.max(0.0);
            let step_r = (-s1).max(0.0);
            y = 0.018 * snap - 0.032;
            pose.aerial_y_m = 0.018 * (s2.abs() * 0.65).max(0.0);
            x += 0.06 * c1;
            pose.root_rot_pyr = [0.05, yaw + 0.14 * s1, 0.08 * s1];
            pose.spine_pyr = [0.06, -0.10 * s1, -0.09 * lag1];
            pose.chest_pyr = [0.04, 0.12 * lag1, 0.07 * c1];
            pose.upper_chest_pyr = [0.04, 0.10 * lag2, 0.05 * snap];
            pose.neck_pyr = [0.06 * snap, 0.06 * lag1, 0.06 * lag2];
            pose.head_pyr = [0.10 * snap, 0.08 * c1, 0.09 * lag2];
            pose.clavicle_l_pyr = [0.0, 0.0, 0.14 * c2.max(0.0)];
            pose.shoulder_l_pyr = [0.10, -0.45 - 0.25 * s2, -0.35 + 0.28 * c2];
            pose.elbow_l_bend = 1.25 + 0.30 * s1;
            pose.clavicle_r_pyr = [0.0, 0.0, 0.14 * (-c2).max(0.0)];
            pose.shoulder_r_pyr = [-0.10, 0.45 + 0.25 * s2, 0.35 - 0.28 * c2];
            pose.elbow_r_bend = 1.25 - 0.30 * s1;

            let hip_y = (0.575 + y).max(0.32);
            let (hp_l, kn_l) = solve_two_bone_leg_ik([0.112, hip_y, 0.0], [0.114, ANKLE_FLOOR_Y + 0.09 * step_l, 0.06 * step_l], L1, L2);
            let (hp_r, kn_r) = solve_two_bone_leg_ik([-0.112, hip_y, 0.0], [-0.114, ANKLE_FLOOR_Y + 0.09 * step_r, 0.06 * step_r], L1, L2);
            pose.hip_l_pyr = [hp_l, 0.05, 0.16];
            pose.knee_l_bend = kn_l;
            pose.ankle_l_bend = -(hp_l + kn_l) * 0.45;
            pose.toes_l_bend = 0.28 * step_l;
            pose.hip_r_pyr = [hp_r, -0.05, -0.16];
            pose.knee_r_bend = kn_r;
            pose.ankle_r_bend = -(hp_r + kn_r) * 0.45;
            pose.toes_r_bend = 0.28 * step_r;
            pose.squash_y = 1.0 + 0.025 * (snap - 0.5);
        }
        HaringDanceRoutine::MintBreakdanceFloor => {
            // Smooth 8-beat cycle: bounce -> hands-and-knees floor freeze -> pop-up (clamped min_y == 0.0)
            let phase_norm = (beats * 0.125).fract();
            let down = smoothstep(0.22, 0.40, phase_norm) * (1.0 - smoothstep(0.72, 0.88, phase_norm));
            let bounce = snap * 0.032;
            y = -0.30 * down - 0.025 * (1.0 - down) + bounce * (1.0 - 0.6 * down);
            z += 0.14 * down;
            pose.root_rot_pyr = [1.05 * down + 0.06 * (1.0 - down), yaw + 0.20 * half_s, 0.06 * s1];
            pose.spine_pyr = [0.10 * (1.0 - down) - 0.16 * down, 0.14 * s1, 0.06 * lag1];
            pose.chest_pyr = [-0.08 * down, -0.12 * lag1, -0.05 * s1];
            pose.upper_chest_pyr = [-0.06 * down, 0.10 * snap, 0.0];
            pose.neck_pyr = [-0.28 * down, 0.10 * lag2, 0.0];
            pose.head_pyr = [-0.45 * down + 0.10 * s2, 0.12 * c1, 0.08 * s1];
            pose.shoulder_l_pyr = [
                0.15 * (1.0 - down),
                (-0.42 + 0.20 * s1) * (1.0 - down) - 1.22 * down,
                (-0.85 + 0.22 * snap) * (1.0 - down) + 0.25 * down,
            ];
            pose.elbow_l_bend = 0.85 * (1.0 - down) + 0.22 * down;
            pose.shoulder_r_pyr = [
                -0.15 * (1.0 - down),
                (0.42 - 0.20 * s1) * (1.0 - down) + 1.22 * down,
                (0.85 - 0.22 * snap) * (1.0 - down) - 0.25 * down,
            ];
            pose.elbow_r_bend = 0.85 * (1.0 - down) + 0.22 * down;

            let hip_y = (0.575 + y).max(0.24);
            let (hp_l, kn_l) = solve_two_bone_leg_ik([0.112, hip_y, 0.0], [0.114, ANKLE_FLOOR_Y, 0.02], L1, L2);
            let (hp_r, kn_r) = solve_two_bone_leg_ik([-0.112, hip_y, 0.0], [-0.114, ANKLE_FLOOR_Y, 0.02], L1, L2);
            pose.hip_l_pyr = [hp_l * (1.0 - down) - 1.38 * down, 0.05, 0.16];
            pose.knee_l_bend = kn_l * (1.0 - down) + 1.50 * down;
            pose.ankle_l_bend = -(hp_l + kn_l) * 0.4 * (1.0 - down) + 0.25 * down;
            pose.hip_r_pyr = [hp_r * (1.0 - down) - 1.26 * down, -0.05, -0.16];
            pose.knee_r_bend = kn_r * (1.0 - down) + 1.38 * down;
            pose.ankle_r_bend = -(hp_r + kn_r) * 0.4 * (1.0 - down) + 0.25 * down;
            pose.squash_y = 1.0 - 0.020 * snap;
        }
        HaringDanceRoutine::BluePopLockGroove => {
            // Unified asymmetric pop-lock groove (shared Rust + WebGL2 formula) with crisp holds & jabs
            y = -0.040 - 0.025 * snap;
            x += 0.08 * s1;
            let asym = 0.5 + 0.5 * (s1 + 0.35 * (snap - 0.5)).clamp(-1.0, 1.0);
            pose.root_rot_pyr = [0.05, yaw + 0.20 * s1, 0.05 * c1];
            pose.spine_pyr = [0.06, 0.20 * s1, -0.07 * lag1];
            pose.chest_pyr = [0.05, 0.20 * lag1, 0.06 * s1];
            pose.upper_chest_pyr = [0.04, 0.16 * snap, 0.05 * c1];
            pose.neck_pyr = [0.06 * snap, -0.10 * lag2, 0.04 * c1];
            pose.head_pyr = [0.08 * s2, -0.16 * lag2, 0.06 * c1];
            pose.clavicle_l_pyr = [0.0, 0.0, 0.16 * asym];
            pose.clavicle_r_pyr = [0.0, 0.0, 0.16 * (1.0 - asym)];
            pose.shoulder_l_pyr = [0.08, -0.68 - 0.42 * asym, -0.52 + 0.55 * asym];
            pose.elbow_l_bend = 0.45 + 1.05 * (1.0 - asym);
            pose.shoulder_r_pyr = [-0.08, 0.62 + 0.38 * (1.0 - asym), 0.52 - 0.45 * (1.0 - asym)];
            pose.elbow_r_bend = 1.45 - 0.85 * (1.0 - asym);

            let hip_y = (0.575 + y).max(0.32);
            let (hp_l, kn_l) = solve_two_bone_leg_ik([0.112, hip_y, 0.0], [0.135, ANKLE_FLOOR_Y, 0.02 * asym], L1, L2);
            let (hp_r, kn_r) = solve_two_bone_leg_ik([-0.112, hip_y, 0.0], [-0.135, ANKLE_FLOOR_Y, 0.02 * (1.0 - asym)], L1, L2);
            pose.hip_l_pyr = [hp_l, 0.06, 0.22];
            pose.knee_l_bend = kn_l;
            pose.ankle_l_bend = -(hp_l + kn_l) * 0.5;
            pose.hip_r_pyr = [hp_r, -0.06, -0.22];
            pose.knee_r_bend = kn_r;
            pose.ankle_r_bend = -(hp_r + kn_r) * 0.5;
            pose.squash_y = 1.0 - 0.022 * snap;
        }
        HaringDanceRoutine::OrangeSweepingLunge => {
            // Wide outstretched arms, side lunge & signature high-knee kick with planted stance leg
            let kick = half_s.max(0.0).powi(2);
            y = -0.055 * (1.0 - kick) - 0.015 * kick;
            x -= 0.08 * half_s;
            yaw += 0.22 * half_s;
            pose.root_rot_pyr = [0.07, yaw, -0.10 * half_s];
            pose.spine_pyr = [0.04, -0.18 * s1, 0.12 * half_s];
            pose.chest_pyr = [-0.04, 0.20 * lag1, -0.07 * half_s];
            pose.upper_chest_pyr = [-0.03, 0.16 * lag2, -0.05 * c1];
            pose.neck_pyr = [0.04 * snap, 0.10 * lag1, -0.05 * c1];
            pose.head_pyr = [0.06 * s2, 0.14 * lag2, -0.08 * c1];
            pose.shoulder_l_pyr = [0.10, -0.25 + 0.35 * s1, 0.35 + 0.22 * c1];
            pose.elbow_l_bend = 0.42 + 0.25 * snap;
            pose.shoulder_r_pyr = [-0.10, 0.35 - 0.35 * s1, -0.32 - 0.25 * s1];
            pose.elbow_r_bend = 0.55 + 0.40 * kick;

            let hip_y = (0.575 + y).max(0.32);
            let (hp_l, kn_l) = solve_two_bone_leg_ik([0.112, hip_y, 0.0], [0.125, ANKLE_FLOOR_Y, 0.0], L1, L2);
            pose.hip_l_pyr = [hp_l, 0.06, 0.20];
            pose.knee_l_bend = kn_l;
            pose.ankle_l_bend = -(hp_l + kn_l) * 0.5;
            pose.hip_r_pyr = [hp_l - 0.95 * kick, -0.08, -0.20];
            pose.knee_r_bend = 0.38 + 0.95 * kick;
            pose.ankle_r_bend = 0.18 * kick;
            pose.squash_y = 1.0 + 0.024 * (snap - 0.5);
        }
    }

    // Apply BpmMotif overrides / stage motion
    match motif {
        BpmMotif::GrooveWave => {}
        BpmMotif::BboyFreeze => {
            pose.root_rot_pyr[2] += 0.24;
            pose.elbow_l_bend = pose.elbow_l_bend.max(0.85);
            pose.squash_y = (pose.squash_y * 0.985).clamp(0.95, 1.05);
        }
        BpmMotif::ElasticHop => {
            let hop = (beats * std::f32::consts::PI).sin().abs();
            pose.aerial_y_m = 0.14 * hop;
            y += 0.14 * hop;
            pose.squash_y = (0.975 + 0.050 * hop).clamp(0.95, 1.05);
        }
        BpmMotif::MoveToXz { target_xz } => {
            let alpha = (t_s / 10.0).clamp(0.0, 1.0);
            x += (target_xz[0] - origin_xz[0]) * alpha;
            z += (target_xz[1] - origin_xz[1]) * alpha;
        }
    }

    pose.root_pos_m = [x, y, z];
    pose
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
        [root_xyz[0] - 0.56, root_xyz[1] + 1.35 + arm_lift, root_xyz[2]],
        0.075,
        1.0 + 0.08 * phase,
        0.14,
        0.05,
    );
    let arm_r = JellySdfCapsule::volume_preserving(
        "arm_r",
        [root_xyz[0] + 0.18, root_xyz[1] + 1.25, root_xyz[2]],
        [root_xyz[0] + 0.56, root_xyz[1] + 1.35 - arm_lift, root_xyz[2]],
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
    fn two_bone_leg_ik_pins_ankle_and_all_five_routines_clamp_floor() {
        // -12 cm hip crouch places ankle cleanly near target Y = 0.076 m
        let (hp, kn) = solve_two_bone_leg_ik([0.112, 0.455, 0.0], [0.114, 0.076, 0.0], 0.250, 0.249);
        assert!(hp < -0.35 && kn > 1.0, "expected crouch IK angles, got hp={hp}, kn={kn}");

        let mesh = build_haring_tubular_mesh(&HaringParametricSpec::default(), HaringLod::RenderLod0);
        for routine in HaringDanceRoutine::ALL_5 {
            for beat in 0..16 {
                let pose = evaluate_haring_skeleton_pose(
                    routine,
                    BpmMotif::GrooveWave,
                    [0.0, 0.0],
                    0.0,
                    124.0,
                    0.0,
                    beat as f32 * 0.25,
                );
                assert!(
                    (0.95..=1.05).contains(&pose.squash_y),
                    "{routine:?} squash_y {} out of V2 bounds",
                    pose.squash_y
                );
                let (pos, _) = mesh.skin_mesh_dqs(&pose);
                let min_y = pos.iter().map(|p| p[1]).fold(f32::INFINITY, f32::min);
                assert!(min_y >= -1e-4 && min_y <= 0.025, "{routine:?} floor min_y {min_y}");
            }
        }
    }
}
