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

/// Evaluates a grounded 19-DOF `HaringSkeletonPose` matching the 5-dancer Sketchfab reference
/// routines + `BpmMotif` modulation and `det(S) == 1.0` volume-preserving squash-and-stretch.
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

    let mut pose = HaringSkeletonPose::default();
    let mut x = origin_xz[0];
    let mut z = origin_xz[1];
    let mut y;
    let mut yaw = facing_yaw;

    match routine {
        HaringDanceRoutine::CrimsonFunkTwist => {
            // Deep-knee funk crouch, S-twist torso, sweeping bent-elbow waves
            let crouch = 0.14 + 0.06 * s2.abs();
            y = -crouch;
            pose.root_rot_pyr = [0.22 + 0.06 * c2, yaw + 0.22 * s1, 0.08 * c1];
            pose.spine_pyr = [0.16, 0.28 * s1, -0.10 * c1];
            pose.chest_pyr = [-0.08, -0.22 * s1, 0.10 * s1];
            pose.head_pyr = [-0.14 + 0.10 * s2, -0.18 * s1, 0.12 * c1];
            pose.shoulder_l_pyr = [-0.75 + 0.55 * s1, 0.25 * c1, 0.85 + 0.35 * c1];
            pose.elbow_l_bend = 1.15 + 0.35 * s2;
            pose.shoulder_r_pyr = [-0.65 - 0.55 * s1, -0.25 * c1, -0.85 - 0.35 * c1];
            pose.elbow_r_bend = 1.25 - 0.35 * s2;
            pose.hip_l_pyr = [-0.62 - 0.15 * s2, 0.08, 0.16];
            pose.knee_l_bend = 0.96 + 0.22 * s2;
            pose.ankle_l_bend = -0.32;
            pose.hip_r_pyr = [-0.58 - 0.15 * s2, -0.08, -0.16];
            pose.knee_r_bend = 0.92 + 0.22 * s2;
            pose.ankle_r_bend = -0.32;
            pose.squash_y = 0.94 + 0.07 * c2;
        }
        HaringDanceRoutine::PinkHipHopBounce => {
            // Single-leg hop & step bounce, wide outward elbow pumps
            let step_l = (s1).max(0.0);
            let step_r = (-s1).max(0.0);
            y = 0.06 * s2.abs() - 0.04;
            x += 0.08 * c1;
            pose.root_rot_pyr = [0.06, yaw + 0.14 * s1, 0.10 * s1];
            pose.spine_pyr = [0.08, -0.12 * s1, -0.12 * s1];
            pose.chest_pyr = [0.04, 0.16 * s1, 0.10 * c1];
            pose.head_pyr = [0.14 * s2, 0.08 * c1, 0.14 * s1];
            pose.shoulder_l_pyr = [-0.55 + 0.40 * c2, 0.15, 1.12 + 0.28 * s2];
            pose.elbow_l_bend = 1.35 + 0.25 * s1;
            pose.shoulder_r_pyr = [-0.55 + 0.40 * c2, -0.15, -1.12 - 0.28 * s2];
            pose.elbow_r_bend = 1.35 - 0.25 * s1;
            pose.hip_l_pyr = [-0.25 - 0.65 * step_l, 0.06, 0.18];
            pose.knee_l_bend = 0.38 + 0.85 * step_l;
            pose.ankle_l_bend = -0.12;
            pose.hip_r_pyr = [-0.25 - 0.65 * step_r, -0.06, -0.18];
            pose.knee_r_bend = 0.38 + 0.85 * step_r;
            pose.ankle_r_bend = -0.12;
            pose.squash_y = 1.0 + 0.11 * s2;
        }
        HaringDanceRoutine::MintBreakdanceFloor => {
            // Smooth 8-beat cycle: standing bounce -> hands-and-knees floor freeze/crawl -> pop-up
            let phase_norm = (beats * 0.125).fract();
            let down = smoothstep(0.22, 0.40, phase_norm) * (1.0 - smoothstep(0.72, 0.88, phase_norm));
            let bounce = s2 * 0.05;
            y = -0.45 * down + bounce * (1.0 - 0.6 * down);
            z += 0.18 * down;
            pose.root_rot_pyr = [1.18 * down + 0.08 * (1.0 - down), yaw + 0.20 * half_s, 0.06 * s1];
            pose.spine_pyr = [0.12 * (1.0 - down) - 0.18 * down, 0.16 * s1, 0.08 * c1];
            pose.chest_pyr = [-0.08 * down, -0.14 * s1, -0.06 * s1];
            pose.head_pyr = [-0.72 * down + 0.12 * s2, 0.14 * c1, 0.08 * s1];
            // Arms transition from side bounce to supporting hands on the floor
            pose.shoulder_l_pyr = [
                (-0.45 + 0.25 * s1) * (1.0 - down) + (-1.28 + 0.14 * s1) * down,
                0.10,
                0.42 * (1.0 - down) + 0.16 * down,
            ];
            pose.elbow_l_bend = 0.85 * (1.0 - down) + 0.18 * down;
            pose.shoulder_r_pyr = [
                (-0.45 - 0.25 * s1) * (1.0 - down) + (-1.28 - 0.14 * s1) * down,
                -0.10,
                -0.42 * (1.0 - down) - 0.16 * down,
            ];
            pose.elbow_r_bend = 0.85 * (1.0 - down) + 0.18 * down;
            // Legs kneel smoothly during floor crawl
            pose.hip_l_pyr = [-0.32 * (1.0 - down) - 1.42 * down, 0.05, 0.16];
            pose.knee_l_bend = 0.45 * (1.0 - down) + 1.55 * down;
            pose.ankle_l_bend = -0.20 * (1.0 - down) + 0.25 * down;
            pose.hip_r_pyr = [-0.32 * (1.0 - down) - 1.34 * down, -0.05, -0.16];
            pose.knee_r_bend = 0.45 * (1.0 - down) + 1.45 * down;
            pose.ankle_r_bend = -0.20 * (1.0 - down) + 0.25 * down;
            pose.squash_y = 1.0 + 0.08 * c2;
        }
        HaringDanceRoutine::BluePopLockGroove => {
            // Wide athletic stance, alternating pop-lock / boxing jabs, weight shifts
            y = -0.05 - 0.03 * s2.abs();
            x += 0.10 * s1;
            pose.root_rot_pyr = [0.05, yaw + 0.18 * s1, 0.05 * c1];
            pose.spine_pyr = [0.06, 0.22 * s1, -0.08 * s1];
            pose.chest_pyr = [0.04, 0.18 * c1, 0.05 * s1];
            pose.head_pyr = [0.12 * s2, -0.18 * s1, 0.06 * c1];
            let punch_l = (s1).max(0.0);
            let punch_r = (-s1).max(0.0);
            pose.shoulder_l_pyr = [-0.75 - 0.65 * punch_l, 0.20 * punch_l, 0.58];
            pose.elbow_l_bend = 1.25 - 0.85 * punch_l;
            pose.shoulder_r_pyr = [-0.75 - 0.65 * punch_r, -0.20 * punch_r, -0.58];
            pose.elbow_r_bend = 1.25 - 0.85 * punch_r;
            pose.hip_l_pyr = [-0.24 + 0.12 * s1, 0.05, 0.26];
            pose.knee_l_bend = 0.34 + 0.18 * (-s1).max(0.0);
            pose.ankle_l_bend = -0.14;
            pose.hip_r_pyr = [-0.24 - 0.12 * s1, -0.05, -0.26];
            pose.knee_r_bend = 0.34 + 0.18 * s1.max(0.0);
            pose.ankle_r_bend = -0.14;
            pose.squash_y = 1.0 + 0.09 * s2;
        }
        HaringDanceRoutine::OrangeSweepingLunge => {
            // Wide outstretched arms, side lunge & signature high-knee kick
            let kick = (half_s).max(0.0).powi(2);
            y = -0.08 * (1.0 - kick) + 0.03 * kick;
            x -= 0.10 * half_s;
            yaw += 0.25 * half_s;
            pose.root_rot_pyr = [0.08, yaw, -0.12 * half_s];
            pose.spine_pyr = [0.04, -0.20 * s1, 0.14 * half_s];
            pose.chest_pyr = [-0.04, 0.24 * s1, -0.08 * half_s];
            pose.head_pyr = [0.08 * s2, 0.15 * s1, -0.10 * c1];
            pose.shoulder_l_pyr = [-0.35 + 0.45 * s1, 0.22 * c1, 1.32 + 0.22 * c1];
            pose.elbow_l_bend = 0.42 + 0.25 * s2.abs();
            pose.shoulder_r_pyr = [-0.55 - 0.45 * s1, -0.22 * c1, -1.25 - 0.25 * s1];
            pose.elbow_r_bend = 0.55 + 0.40 * kick;
            pose.hip_l_pyr = [-0.28 + 0.20 * half_s, 0.06, 0.24];
            pose.knee_l_bend = 0.42;
            pose.ankle_l_bend = -0.12;
            pose.hip_r_pyr = [-0.28 - 1.08 * kick, -0.08, -0.24];
            pose.knee_r_bend = 0.40 + 1.05 * kick;
            pose.ankle_r_bend = 0.18 * kick;
            pose.squash_y = 1.0 + 0.10 * c2;
        }
    }

    // Apply BpmMotif overrides / stage motion
    match motif {
        BpmMotif::GrooveWave => {}
        BpmMotif::BboyFreeze => {
            pose.root_rot_pyr[2] += 0.28;
            pose.elbow_l_bend = pose.elbow_l_bend.max(0.85);
            pose.squash_y = (pose.squash_y * 0.90).clamp(0.75, 1.35);
        }
        BpmMotif::ElasticHop => {
            let hop = (beats * std::f32::consts::PI).sin().abs();
            y += 0.22 * hop;
            pose.squash_y = (0.88 + 0.28 * hop).clamp(0.75, 1.35);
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
