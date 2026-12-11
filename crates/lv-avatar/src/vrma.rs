//! Tier 1 Pure-Sync VRM Animation (`VRMC_vrm_animation-1.0`) runtime, 22-bone unit-quaternion pose,
//! World-Delta chain-folded retargeting, Soft-Reach $C^2 \tanh$ 2-Bone Foot-Lock IK, Quintic foot release,
//! Critically-Damped Quaternion Spring Inertialization ($h = 0.12\text{ s}$), Beat-Phase Warping, and Mirroring.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use lv_sds::avatar_schema::{MotionClipProvenance, MotionProvenanceZone, ProvenanceLicensePolicy};

use crate::math::{self, V3};
use crate::mesh::{pack_glb, split_glb};

pub const HUMANOID_BONE_COUNT: usize = 22;
pub const SOFT_REACH_K_DEFAULT: f32 = 0.97;
pub const THIGH_LEN_V2_M: f32 = 0.2500;
pub const SHIN_LEN_V2_M: f32 = 0.2493;
pub const SOLE_ANKLE_HEIGHT_M: f32 = 0.0760;
pub const SOLE_TOES_HEIGHT_M: f32 = 0.0460;
pub const MAX_PELVIS_DROP_M: f32 = 0.15;
pub const INERTIALIZE_HALF_LIFE_S: f32 = 0.12;
pub const FOOT_RELEASE_DURATION_S: f32 = 0.20;

/// Dynamically computed articulated metrics generalized beyond V2 constants (`0.2500 / 0.2493`),
/// preserving bit-close V2 defaults via [`DynamicArticulatedMetrics::v2_default`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DynamicArticulatedMetrics {
    pub thigh_len_m: f32,
    pub shin_len_m: f32,
    pub sole_ankle_height_m: f32,
    pub sole_toes_height_m: f32,
    pub soft_reach_k: f32,
}

impl DynamicArticulatedMetrics {
    pub const fn v2_default() -> Self {
        Self {
            thigh_len_m: THIGH_LEN_V2_M,
            shin_len_m: SHIN_LEN_V2_M,
            sole_ankle_height_m: SOLE_ANKLE_HEIGHT_M,
            sole_toes_height_m: SOLE_TOES_HEIGHT_M,
            soft_reach_k: SOFT_REACH_K_DEFAULT,
        }
    }

    pub fn from_stature_m(stature_m: f32) -> Self {
        let s = (stature_m.max(0.45)) / 1.320;
        Self {
            thigh_len_m: THIGH_LEN_V2_M * s,
            shin_len_m: SHIN_LEN_V2_M * s,
            sole_ankle_height_m: SOLE_ANKLE_HEIGHT_M * s,
            sole_toes_height_m: SOLE_TOES_HEIGHT_M * s,
            soft_reach_k: SOFT_REACH_K_DEFAULT,
        }
    }
}

/// Canonical 22-bone VRM 1.0 / Mixamo hierarchy shared with `HaringBone`.
#[repr(usize)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HumanoidBone22 {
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

impl HumanoidBone22 {
    pub const ALL: [Self; HUMANOID_BONE_COUNT] = [
        Self::Hips,
        Self::Spine,
        Self::Chest,
        Self::UpperChest,
        Self::Neck,
        Self::Head,
        Self::LeftShoulder,
        Self::LeftUpperArm,
        Self::LeftLowerArm,
        Self::LeftHand,
        Self::RightShoulder,
        Self::RightUpperArm,
        Self::RightLowerArm,
        Self::RightHand,
        Self::LeftUpperLeg,
        Self::LeftLowerLeg,
        Self::LeftFoot,
        Self::LeftToes,
        Self::RightUpperLeg,
        Self::RightLowerLeg,
        Self::RightFoot,
        Self::RightToes,
    ];

    pub const fn parent_index(self) -> Option<usize> {
        match self {
            Self::Hips => None,
            Self::Spine => Some(0),
            Self::Chest => Some(1),
            Self::UpperChest => Some(2),
            Self::Neck => Some(3),
            Self::Head => Some(4),
            Self::LeftShoulder => Some(3),
            Self::LeftUpperArm => Some(6),
            Self::LeftLowerArm => Some(7),
            Self::LeftHand => Some(8),
            Self::RightShoulder => Some(3),
            Self::RightUpperArm => Some(10),
            Self::RightLowerArm => Some(11),
            Self::RightHand => Some(12),
            Self::LeftUpperLeg => Some(0),
            Self::LeftLowerLeg => Some(14),
            Self::LeftFoot => Some(15),
            Self::LeftToes => Some(16),
            Self::RightUpperLeg => Some(0),
            Self::RightLowerLeg => Some(18),
            Self::RightFoot => Some(19),
            Self::RightToes => Some(20),
        }
    }

    pub const fn vrm1_name(self) -> &'static str {
        match self {
            Self::Hips => "hips",
            Self::Spine => "spine",
            Self::Chest => "chest",
            Self::UpperChest => "upperChest",
            Self::Neck => "neck",
            Self::Head => "head",
            Self::LeftShoulder => "leftShoulder",
            Self::LeftUpperArm => "leftUpperArm",
            Self::LeftLowerArm => "leftLowerArm",
            Self::LeftHand => "leftHand",
            Self::RightShoulder => "rightShoulder",
            Self::RightUpperArm => "rightUpperArm",
            Self::RightLowerArm => "rightLowerArm",
            Self::RightHand => "rightHand",
            Self::LeftUpperLeg => "leftUpperLeg",
            Self::LeftLowerLeg => "leftLowerLeg",
            Self::LeftFoot => "leftFoot",
            Self::LeftToes => "leftToes",
            Self::RightUpperLeg => "rightUpperLeg",
            Self::RightLowerLeg => "rightLowerLeg",
            Self::RightFoot => "rightFoot",
            Self::RightToes => "rightToes",
        }
    }

    pub fn from_vrm1_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|b| b.vrm1_name().eq_ignore_ascii_case(name.trim()))
    }
}

/// Full 3D unit-quaternion pose across all 22 VRM/Haring bones (`[x, y, z, w]`),
/// preserving 3D forearm/shin axial twist, squash-and-stretch, expressions, and LookAt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HumanoidQuatPose22 {
    pub hips_pos_m: [f32; 3],
    pub local_quats: [[f32; 4]; HUMANOID_BONE_COUNT],
    pub squash_y: f32,
    pub aerial_y_m: f32,
    pub expressions: Vec<(String, f32)>,
    pub look_at_yaw_pitch_rad: [f32; 2],
}

impl Default for HumanoidQuatPose22 {
    fn default() -> Self {
        Self {
            hips_pos_m: [0.0, 0.0, 0.0],
            local_quats: [[0.0, 0.0, 0.0, 1.0]; HUMANOID_BONE_COUNT],
            squash_y: 1.0,
            aerial_y_m: 0.0,
            expressions: Vec::new(),
            look_at_yaw_pitch_rad: [0.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VrmaBoneTrack {
    pub bone: HumanoidBone22,
    pub times_s: Vec<f32>,
    pub rotations: Vec<[f32; 4]>,
    pub translations_m: Option<Vec<[f32; 3]>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VrmaExprTrack {
    pub name: String,
    pub times_s: Vec<f32>,
    pub weights: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VrmaClip {
    pub name: String,
    pub duration_s: f32,
    pub bpm: f32,
    pub loop_beats: f32,
    pub provenance: MotionClipProvenance,
    pub rest_local_quats: [[f32; 4]; HUMANOID_BONE_COUNT],
    pub rest_hips_pos_m: [f32; 3],
    pub tracks: Vec<VrmaBoneTrack>,
    pub expression_tracks: Vec<VrmaExprTrack>,
    pub look_at_times_s: Vec<f32>,
    pub look_at_quats: Vec<[f32; 4]>,
}

#[inline]
pub fn quat_conj(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

#[inline]
pub fn quat_rot(q: [f32; 4], v: V3) -> V3 {
    let qv = [q[0], q[1], q[2]];
    let t = math::scale(math::cross(qv, v), 2.0);
    math::add(math::add(v, math::scale(t, q[3])), math::cross(qv, t))
}

#[inline]
pub fn quat_dot(a: [f32; 4], b: [f32; 4]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
}

/// Shortest-arc SLERP with hemisphere sign flip.
pub fn quat_slerp(a: [f32; 4], b_in: [f32; 4], t: f32) -> [f32; 4] {
    let a = math::quat_normalize(a);
    let mut b = math::quat_normalize(b_in);
    let mut d = quat_dot(a, b);
    if d < 0.0 {
        b = [-b[0], -b[1], -b[2], -b[3]];
        d = -d;
    }
    let t = t.clamp(0.0, 1.0);
    if d > 0.9995 {
        return math::quat_normalize([
            a[0] + t * (b[0] - a[0]),
            a[1] + t * (b[1] - a[1]),
            a[2] + t * (b[2] - a[2]),
            a[3] + t * (b[3] - a[3]),
        ]);
    }
    let theta_0 = d.clamp(-1.0, 1.0).acos();
    let sin_0 = theta_0.sin().max(1e-6);
    let s0 = ((1.0 - t) * theta_0).sin() / sin_0;
    let s1 = (t * theta_0).sin() / sin_0;
    math::quat_normalize([
        a[0] * s0 + b[0] * s1,
        a[1] * s0 + b[1] * s1,
        a[2] * s0 + b[2] * s1,
        a[3] * s0 + b[3] * s1,
    ])
}

/// Logarithm `theta * axis` mapping a unit quaternion relative to identity into `so(3)` in `R^3`.
pub fn quat_to_rotvec(q_in: [f32; 4]) -> [f32; 3] {
    let mut q = math::quat_normalize(q_in);
    if q[3] < 0.0 {
        q = [-q[0], -q[1], -q[2], -q[3]];
    }
    let v_len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2]).sqrt();
    if v_len < 1e-6 {
        return [2.0 * q[0], 2.0 * q[1], 2.0 * q[2]];
    }
    let angle = 2.0 * v_len.atan2(q[3]);
    let s = angle / v_len;
    [q[0] * s, q[1] * s, q[2] * s]
}

/// Exponential map from `so(3)` rotation vector `r` to a unit quaternion `[x, y, z, w]`.
pub fn rotvec_to_quat(r: [f32; 3]) -> [f32; 4] {
    let angle = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
    if angle < 1e-6 {
        return math::quat_normalize([0.5 * r[0], 0.5 * r[1], 0.5 * r[2], 1.0]);
    }
    let half = 0.5 * angle;
    let s = half.sin() / angle;
    [r[0] * s, r[1] * s, r[2] * s, half.cos()]
}

/// Converts a unit LookAt quaternion into extrinsic ZXY `[yaw, pitch]` radians.
pub fn quat_to_extrinsic_zxy_yaw_pitch(q_in: [f32; 4]) -> [f32; 2] {
    let fwd = quat_rot(math::quat_normalize(q_in), [0.0, 0.0, 1.0]);
    let yaw = fwd[0].atan2(fwd[2]);
    let horiz = (fwd[0] * fwd[0] + fwd[2] * fwd[2]).sqrt().max(1e-6);
    let pitch = (-fwd[1]).atan2(horiz);
    [yaw, pitch]
}

fn sample_keyframe_index(times: &[f32], t: f32) -> (usize, usize, f32) {
    if times.len() <= 1 {
        return (0, 0, 0.0);
    }
    if t <= times[0] {
        return (0, 0, 0.0);
    }
    let last = times.len() - 1;
    if t >= times[last] {
        return (last, last, 0.0);
    }
    let hi = times.partition_point(|&tv| tv <= t).clamp(1, last);
    let lo = hi - 1;
    let span = (times[hi] - times[lo]).max(1e-6);
    (lo, hi, ((t - times[lo]) / span).clamp(0.0, 1.0))
}

impl VrmaClip {
    /// Evaluates the pose at clip time `t_s` (looped mod `duration_s` when `> 0`), returning
    /// normalized local quaternions, hips translation, `[0, 1]` clamped expressions, and LookAt.
    pub fn sample_pose(&self, t_s: f32) -> HumanoidQuatPose22 {
        let dur = self.duration_s.max(1e-5);
        let t = t_s.rem_euclid(dur);
        let mut pose = HumanoidQuatPose22 {
            hips_pos_m: self.rest_hips_pos_m,
            local_quats: self.rest_local_quats,
            ..Default::default()
        };
        for tr in &self.tracks {
            let bi = tr.bone as usize;
            if !tr.rotations.is_empty() && tr.times_s.len() == tr.rotations.len() {
                let (lo, hi, u) = sample_keyframe_index(&tr.times_s, t);
                pose.local_quats[bi] = quat_slerp(tr.rotations[lo], tr.rotations[hi], u);
            }
            if tr.bone == HumanoidBone22::Hips {
                if let Some(ref ts) = tr.translations_m {
                    if !ts.is_empty() && ts.len() == tr.times_s.len() {
                        let (lo, hi, u) = sample_keyframe_index(&tr.times_s, t);
                        pose.hips_pos_m = [
                            ts[lo][0] + u * (ts[hi][0] - ts[lo][0]),
                            ts[lo][1] + u * (ts[hi][1] - ts[lo][1]),
                            ts[lo][2] + u * (ts[hi][2] - ts[lo][2]),
                        ];
                    }
                }
            }
        }
        for ex in &self.expression_tracks {
            if !ex.weights.is_empty() && ex.times_s.len() == ex.weights.len() {
                let (lo, hi, u) = sample_keyframe_index(&ex.times_s, t);
                let w = (ex.weights[lo] + u * (ex.weights[hi] - ex.weights[lo])).clamp(0.0, 1.0);
                pose.expressions.push((ex.name.clone(), w));
            }
        }
        if !self.look_at_quats.is_empty() && self.look_at_times_s.len() == self.look_at_quats.len() {
            let (lo, hi, u) = sample_keyframe_index(&self.look_at_times_s, t);
            let q = quat_slerp(self.look_at_quats[lo], self.look_at_quats[hi], u);
            pose.look_at_yaw_pitch_rad = quat_to_extrinsic_zxy_yaw_pitch(q);
        }
        pose
    }

    pub fn sha256_vrma_digest(&self) -> Result<String> {
        let bytes = encode_vrma_glb(self)?;
        Ok(format!("{:x}", Sha256::digest(&bytes)))
    }
}

/// Encodes a [`VrmaClip`] into a binary `VRMC_vrm_animation-1.0` `.vrma` glTF 2.0 GLB buffer.
pub fn encode_vrma_glb(clip: &VrmaClip) -> Result<Vec<u8>> {
    let mut bin: Vec<u8> = Vec::new();
    let mut buffer_views: Vec<Value> = Vec::new();
    let mut accessors: Vec<Value> = Vec::new();

    let mut push_floats = |vals: &[f32], accessor_type: &str, with_minmax: bool| -> usize {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let byte_offset = bin.len();
        for &v in vals {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        let bv_idx = buffer_views.len();
        buffer_views.push(json!({
            "buffer": 0,
            "byteOffset": byte_offset,
            "byteLength": vals.len() * 4
        }));
        let comps = match accessor_type {
            "SCALAR" => 1usize,
            "VEC3" => 3usize,
            "VEC4" => 4usize,
            _ => 1usize,
        };
        let count = vals.len() / comps;
        let mut acc = json!({
            "bufferView": bv_idx,
            "componentType": 5126,
            "count": count,
            "type": accessor_type,
        });
        if with_minmax && accessor_type == "SCALAR" && !vals.is_empty() {
            let mn = vals.iter().copied().fold(f32::INFINITY, f32::min);
            let mx = vals.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            acc["min"] = json!([mn]);
            acc["max"] = json!([mx]);
        }
        let acc_idx = accessors.len();
        accessors.push(acc);
        acc_idx
    };

    // Nodes 0..22 = humanoid bones; Node 22 = lookAt (optional)
    let mut nodes = Vec::new();
    let mut human_bones_map = serde_json::Map::new();
    let mut children_map: [Vec<usize>; HUMANOID_BONE_COUNT] = Default::default();
    for b in HumanoidBone22::ALL {
        if let Some(p) = b.parent_index() {
            children_map[p].push(b as usize);
        }
    }
    for b in HumanoidBone22::ALL {
        let i = b as usize;
        let mut node = json!({
            "name": b.vrm1_name(),
            "rotation": clip.rest_local_quats[i],
        });
        if i == 0 {
            node["translation"] = json!(clip.rest_hips_pos_m);
        }
        if !children_map[i].is_empty() {
            node["children"] = json!(children_map[i]);
        }
        nodes.push(node);
        human_bones_map.insert(b.vrm1_name().to_string(), json!({ "node": i }));
    }

    let look_at_node_idx = nodes.len();
    nodes.push(json!({
        "name": "lookAt",
        "rotation": [0.0, 0.0, 0.0, 1.0],
    }));

    let mut expr_preset_map = serde_json::Map::new();
    let mut expr_custom_map = serde_json::Map::new();
    let mut expr_node_indices = Vec::new();
    for ex in &clip.expression_tracks {
        let ni = nodes.len();
        nodes.push(json!({
            "name": format!("expr_{}", ex.name),
            "translation": [0.0, 0.0, 0.0],
        }));
        expr_node_indices.push((ex, ni));
        let lower = ex.name.to_ascii_lowercase();
        let entry = json!({ "node": ni });
        if matches!(
            lower.as_str(),
            "happy" | "angry" | "sad" | "relaxed" | "surprised" | "aa" | "ih" | "ou" | "ee" | "oh" | "blink" | "blinkleft" | "blinkright"
        ) {
            expr_preset_map.insert(lower, entry);
        } else {
            expr_custom_map.insert(ex.name.clone(), entry);
        }
    }

    let mut samplers = Vec::new();
    let mut channels = Vec::new();

    for tr in &clip.tracks {
        if tr.times_s.len() != tr.rotations.len() || tr.times_s.is_empty() {
            bail!("VRMA track {:?} has mismatched timestamps/rotations", tr.bone);
        }
        let time_acc = push_floats(&tr.times_s, "SCALAR", true);
        let rot_flat: Vec<f32> = tr
            .rotations
            .iter()
            .flat_map(|q| math::quat_normalize(*q))
            .collect();
        let rot_acc = push_floats(&rot_flat, "VEC4", false);
        let rot_samp = samplers.len();
        samplers.push(json!({
            "input": time_acc,
            "interpolation": "LINEAR",
            "output": rot_acc,
        }));
        channels.push(json!({
            "sampler": rot_samp,
            "target": { "node": tr.bone as usize, "path": "rotation" },
        }));

        if let Some(ref ts) = tr.translations_m {
            if tr.bone != HumanoidBone22::Hips {
                bail!("VRMC_vrm_animation-1.0 permits translation only on hips");
            }
            let t_flat: Vec<f32> = ts.iter().flat_map(|v| *v).collect();
            let t_acc = push_floats(&t_flat, "VEC3", false);
            let t_samp = samplers.len();
            samplers.push(json!({
                "input": time_acc,
                "interpolation": "LINEAR",
                "output": t_acc,
            }));
            channels.push(json!({
                "sampler": t_samp,
                "target": { "node": 0, "path": "translation" },
            }));
        }
    }

    for (ex, ni) in expr_node_indices {
        if ex.times_s.len() != ex.weights.len() || ex.times_s.is_empty() {
            continue;
        }
        let time_acc = push_floats(&ex.times_s, "SCALAR", true);
        let t_flat: Vec<f32> = ex
            .weights
            .iter()
            .flat_map(|&w| [w.clamp(0.0, 1.0), 0.0, 0.0])
            .collect();
        let t_acc = push_floats(&t_flat, "VEC3", false);
        let s_idx = samplers.len();
        samplers.push(json!({
            "input": time_acc,
            "interpolation": "LINEAR",
            "output": t_acc,
        }));
        channels.push(json!({
            "sampler": s_idx,
            "target": { "node": ni, "path": "translation" },
        }));
    }

    if !clip.look_at_times_s.is_empty() && clip.look_at_times_s.len() == clip.look_at_quats.len() {
        let time_acc = push_floats(&clip.look_at_times_s, "SCALAR", true);
        let q_flat: Vec<f32> = clip
            .look_at_quats
            .iter()
            .flat_map(|q| math::quat_normalize(*q))
            .collect();
        let q_acc = push_floats(&q_flat, "VEC4", false);
        let s_idx = samplers.len();
        samplers.push(json!({
            "input": time_acc,
            "interpolation": "LINEAR",
            "output": q_acc,
        }));
        channels.push(json!({
            "sampler": s_idx,
            "target": { "node": look_at_node_idx, "path": "rotation" },
        }));
    }

    let doc = json!({
        "asset": {
            "version": "2.0",
            "generator": "lv-avatar VRMC_vrm_animation-1.0"
        },
        "extensionsUsed": ["VRMC_vrm_animation"],
        "scene": 0,
        "scenes": [{ "nodes": [0, look_at_node_idx] }],
        "nodes": nodes,
        "animations": [{
            "name": clip.name,
            "channels": channels,
            "samplers": samplers,
        }],
        "extensions": {
            "VRMC_vrm_animation": {
                "specVersion": "1.0",
                "extras": {
                    "bpm": clip.bpm,
                    "loopBeats": clip.loop_beats,
                    "durationSec": clip.duration_s,
                },
                "humanoid": {
                    "humanBones": Value::Object(human_bones_map),
                },
                "expressions": {
                    "preset": Value::Object(expr_preset_map),
                    "custom": Value::Object(expr_custom_map),
                },
                "lookAt": {
                    "node": look_at_node_idx,
                }
            }
        },
        "bufferViews": buffer_views,
        "accessors": accessors,
        "buffers": [{ "byteLength": bin.len() }],
    });

    Ok(pack_glb(&doc, &bin))
}

/// Parses and validates a `VRMC_vrm_animation-1.0` `.vrma` binary GLB using the existing `gltf` crate.
/// Enforces:
/// - No `scale` animation channel on any humanoid bone,
/// - No `translation` animation channel on humanoid bones other than `hips`,
/// - Expression weights parsed from `translation.x` clamped strictly to `[0.0, 1.0]`,
/// - Provenance classification attached cleanly.
pub fn parse_vrma_glb(bytes: &[u8], provenance: MotionClipProvenance) -> Result<VrmaClip> {
    let (doc_json, _) = split_glb(bytes).context("split VRMA GLB")?;
    let gltf = gltf::Gltf::from_slice_without_validation(bytes).context("parse VRMA via gltf")?;
    let blob = gltf.blob.as_deref();
    let get = |b: gltf::Buffer| match b.source() {
        gltf::buffer::Source::Bin => blob,
        gltf::buffer::Source::Uri(_) => None,
    };

    let vrma_ext = doc_json
        .pointer("/extensions/VRMC_vrm_animation")
        .context("missing VRMC_vrm_animation extension")?;
    let spec_ver = vrma_ext
        .get("specVersion")
        .and_then(Value::as_str)
        .unwrap_or("1.0");
    if !spec_ver.starts_with("1.") {
        bail!("unsupported VRMC_vrm_animation specVersion '{spec_ver}'");
    }

    let mut node_to_bone: std::collections::HashMap<usize, HumanoidBone22> =
        std::collections::HashMap::new();
    if let Some(hb) = vrma_ext
        .pointer("/humanoid/humanBones")
        .and_then(Value::as_object)
    {
        for (bname, v) in hb {
            if let (Some(bone), Some(ni)) = (
                HumanoidBone22::from_vrm1_name(bname),
                v.get("node").and_then(Value::as_u64),
            ) {
                node_to_bone.insert(ni as usize, bone);
            }
        }
    }

    let look_at_node = vrma_ext
        .pointer("/lookAt/node")
        .and_then(Value::as_u64)
        .map(|v| v as usize);

    let mut node_to_expr: std::collections::HashMap<usize, String> =
        std::collections::HashMap::new();
    for group in ["preset", "custom"] {
        if let Some(map) = vrma_ext
            .pointer(&format!("/expressions/{group}"))
            .and_then(Value::as_object)
        {
            for (ename, v) in map {
                if let Some(ni) = v.get("node").and_then(Value::as_u64) {
                    node_to_expr.insert(ni as usize, ename.clone());
                }
            }
        }
    }

    let mut rest_local_quats = [[0.0, 0.0, 0.0, 1.0]; HUMANOID_BONE_COUNT];
    let mut rest_hips_pos_m = [0.0f32; 3];
    for node in gltf.document.nodes() {
        if let Some(&bone) = node_to_bone.get(&node.index()) {
            let (t, r, _) = node.transform().decomposed();
            rest_local_quats[bone as usize] = math::quat_normalize(r);
            if bone == HumanoidBone22::Hips {
                rest_hips_pos_m = t;
            }
        }
    }

    let mut bone_rots: std::collections::HashMap<usize, (Vec<f32>, Vec<[f32; 4]>)> =
        std::collections::HashMap::new();
    let mut hips_trans: Option<(Vec<f32>, Vec<[f32; 3]>)> = None;
    let mut expression_tracks = Vec::new();
    let mut look_at_times_s = Vec::new();
    let mut look_at_quats = Vec::new();
    let mut max_time_s = 0.0f32;

    let anim = gltf
        .document
        .animations()
        .next()
        .context("VRMA contains no animation")?;
    let name = anim.name().unwrap_or("vrma_clip").to_string();

    for ch in anim.channels() {
        let target = ch.target();
        let node_idx = target.node().index();
        let prop = target.property();
        let reader = ch.reader(get);
        let times: Vec<f32> = reader
            .read_inputs()
            .context("VRMA channel missing input timestamps")?
            .collect();
        if let Some(&tmax) = times.last() {
            max_time_s = max_time_s.max(tmax);
        }

        if let Some(&bone) = node_to_bone.get(&node_idx) {
            match prop {
                gltf::animation::Property::Scale => {
                    bail!(
                        "VRMC_vrm_animation-1.0 prohibits scale animation on humanoid bone {:?}",
                        bone
                    );
                }
                gltf::animation::Property::Translation => {
                    if bone != HumanoidBone22::Hips {
                        bail!(
                            "VRMC_vrm_animation-1.0 prohibits translation on non-hips bone {:?}",
                            bone
                        );
                    }
                    let outs = reader.read_outputs().context("missing hips translation outputs")?;
                    if let gltf::animation::util::ReadOutputs::Translations(it) = outs {
                        hips_trans = Some((times, it.collect()));
                    }
                }
                gltf::animation::Property::Rotation => {
                    let outs = reader.read_outputs().context("missing bone rotation outputs")?;
                    if let gltf::animation::util::ReadOutputs::Rotations(it) = outs {
                        let quats = it.into_f32().map(math::quat_normalize).collect();
                        bone_rots.insert(bone as usize, (times, quats));
                    }
                }
                gltf::animation::Property::MorphTargetWeights => {}
            }
        } else if Some(node_idx) == look_at_node && prop == gltf::animation::Property::Rotation {
            let outs = reader.read_outputs().context("missing lookAt rotation outputs")?;
            if let gltf::animation::util::ReadOutputs::Rotations(it) = outs {
                look_at_times_s = times;
                look_at_quats = it.into_f32().map(math::quat_normalize).collect();
            }
        } else if let Some(ename) = node_to_expr.get(&node_idx) {
            if prop == gltf::animation::Property::Translation {
                let outs = reader.read_outputs().context("missing expression outputs")?;
                if let gltf::animation::util::ReadOutputs::Translations(it) = outs {
                    let weights = it.map(|v| v[0].clamp(0.0, 1.0)).collect();
                    expression_tracks.push(VrmaExprTrack {
                        name: ename.clone(),
                        times_s: times,
                        weights,
                    });
                }
            }
        }
    }

    let mut tracks = Vec::new();
    for b in HumanoidBone22::ALL {
        let bi = b as usize;
        let rot_entry = bone_rots.remove(&bi);
        if b == HumanoidBone22::Hips {
            let translations_m = hips_trans.as_ref().map(|(_, v)| v.clone());
            if let Some((times_s, rotations)) = rot_entry {
                tracks.push(VrmaBoneTrack {
                    bone: b,
                    times_s,
                    rotations,
                    translations_m,
                });
            } else if let Some((times_s, ts)) = hips_trans.as_ref() {
                let n = times_s.len();
                tracks.push(VrmaBoneTrack {
                    bone: b,
                    times_s: times_s.clone(),
                    rotations: vec![rest_local_quats[0]; n],
                    translations_m: Some(ts.clone()),
                });
            }
        } else if let Some((times_s, rotations)) = rot_entry {
            tracks.push(VrmaBoneTrack {
                bone: b,
                times_s,
                rotations,
                translations_m: None,
            });
        }
    }

    let bpm = vrma_ext
        .pointer("/extras/bpm")
        .and_then(Value::as_f64)
        .unwrap_or(124.0) as f32;
    let loop_beats = vrma_ext
        .pointer("/extras/loopBeats")
        .and_then(Value::as_f64)
        .unwrap_or(8.0) as f32;
    let duration_s = vrma_ext
        .pointer("/extras/durationSec")
        .and_then(Value::as_f64)
        .map(|v| v as f32)
        .unwrap_or(max_time_s)
        .max(0.01);

    Ok(VrmaClip {
        name,
        duration_s,
        bpm,
        loop_beats,
        provenance,
        rest_local_quats,
        rest_hips_pos_m,
        tracks,
        expression_tracks,
        look_at_times_s,
        look_at_quats,
    })
}

/// Source skeleton node descriptor supporting arbitrary non-identity rest rotations and
/// unmapped intermediate helper bones (e.g., CMU `LHipJoint`/`Neck1`, Quaternius UE5 `65`-bone rigs).
#[derive(Debug, Clone, PartialEq)]
pub struct SourceNodeRest {
    pub name: String,
    pub parent: Option<usize>,
    pub rest_local_rot: [f32; 4],
    pub mapped_bone: Option<HumanoidBone22>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetargetConfig {
    pub upper_chest_pitch_damping: f32,
    pub upper_arm_abduction_offset_deg: f32,
}

impl Default for RetargetConfig {
    fn default() -> Self {
        Self {
            upper_chest_pitch_damping: 0.65,
            upper_arm_abduction_offset_deg: 8.0,
        }
    }
}

/// Computes world rotations along an arbitrary DAG/tree sorted or indexed by parent link.
fn compute_world_quats(parents: &[Option<usize>], locals: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let n = parents.len();
    let mut world: Vec<Option<[f32; 4]>> = vec![None; n];
    for i in 0..n {
        let mut chain = vec![i];
        let mut cur = i;
        while world[cur].is_none() {
            if let Some(p) = parents[cur] {
                if p < n && chain.len() <= n {
                    chain.push(p);
                    cur = p;
                    continue;
                }
            }
            break;
        }
        let mut acc = match world[cur] {
            Some(q) => {
                chain.pop();
                q
            }
            None => [0.0, 0.0, 0.0, 1.0],
        };
        for &idx in chain.iter().rev() {
            acc = math::quat_normalize(math::quat_mul(acc, locals[idx]));
            world[idx] = Some(acc);
        }
    }
    world.into_iter().map(|q| q.unwrap_or([0.0, 0.0, 0.0, 1.0])).collect()
}

/// Chain-Folded World-Delta Quaternion Retargeting from an arbitrary source rig (with unmapped
/// intermediate nodes and non-identity rest poses) into [`HumanoidQuatPose22`].
/// Preserves exact world-space segment orientation deltas (`< 1e-6` error without unmapped joints)
/// and applies configurable `upper_chest_pitch_damping` + `upper_arm_abduction_offset_deg`.
pub fn retarget_chain_folded_world_delta(
    src_nodes: &[SourceNodeRest],
    src_anim_local_rots: &[[f32; 4]],
    src_hips_anim_delta_m: [f32; 3],
    target_rest_local_quats: &[[f32; 4]; HUMANOID_BONE_COUNT],
    cfg: RetargetConfig,
) -> HumanoidQuatPose22 {
    let parents: Vec<Option<usize>> = src_nodes.iter().map(|n| n.parent).collect();
    let rest_locals: Vec<[f32; 4]> = src_nodes.iter().map(|n| math::quat_normalize(n.rest_local_rot)).collect();
    let anim_locals: Vec<[f32; 4]> = src_anim_local_rots.iter().map(|&q| math::quat_normalize(q)).collect();

    let src_world_rest = compute_world_quats(&parents, &rest_locals);
    let src_world_anim = compute_world_quats(&parents, &anim_locals);

    let tgt_parents: Vec<Option<usize>> = HumanoidBone22::ALL.into_iter().map(|b| b.parent_index()).collect();
    let tgt_world_rest = compute_world_quats(&tgt_parents, target_rest_local_quats);

    let mut mapped_src_node: [Option<usize>; HUMANOID_BONE_COUNT] = [None; HUMANOID_BONE_COUNT];
    for (ni, sn) in src_nodes.iter().enumerate() {
        if let Some(hb) = sn.mapped_bone {
            mapped_src_node[hb as usize] = Some(ni);
        }
    }

    // Track computed world animated orientations of mapped target bones so child local rotations
    // reflect chain-folded world deltas cleanly even when intermediate source nodes were unmapped.
    let mut tgt_world_anim = tgt_world_rest.clone();
    let mut out_local = *target_rest_local_quats;

    for b in HumanoidBone22::ALL {
        let bi = b as usize;
        let Some(src_i) = mapped_src_node[bi] else {
            // Unmapped optional bone (e.g., UpperChest or Clavicle) inherits parent transform with rest local rot
            if let Some(pi) = b.parent_index() {
                tgt_world_anim[bi] = math::quat_normalize(math::quat_mul(tgt_world_anim[pi], out_local[bi]));
            }
            continue;
        };

        // Chain folding: walk up source parent chain until hitting the nearest ancestor that IS mapped,
        // so every unmapped intermediate rotation between mapped bones is folded into delta_world!
        let mut src_anc_mapped: Option<(usize, HumanoidBone22)> = None;
        let mut cur_p = src_nodes[src_i].parent;
        let mut steps = 0usize;
        while let Some(p) = cur_p {
            if steps > src_nodes.len() || p >= src_nodes.len() {
                break;
            }
            if let Some(hb_anc) = src_nodes[p].mapped_bone {
                src_anc_mapped = Some((p, hb_anc));
                break;
            }
            cur_p = src_nodes[p].parent;
            steps += 1;
        }

        // World delta generated across the chain since the nearest mapped ancestor:
        // Q_src_anim(src_i) = Delta_total * Q_src_rest(src_i) in world space
        let mut delta_world = math::quat_normalize(math::quat_mul(
            src_world_anim[src_i],
            quat_conj(src_world_rest[src_i]),
        ));
        let _ = src_anc_mapped;

        // Optional spine damping on UpperChest & shoulder abduction safety offset
        if b == HumanoidBone22::UpperChest && (cfg.upper_chest_pitch_damping - 1.0).abs() > 1e-5 {
            let rv = quat_to_rotvec(delta_world);
            let damp = cfg.upper_chest_pitch_damping.clamp(0.1, 1.0);
            delta_world = rotvec_to_quat([rv[0] * damp, rv[1], rv[2] * damp]);
        }

        let desired_tgt_world = math::quat_normalize(math::quat_mul(delta_world, tgt_world_rest[bi]));
        tgt_world_anim[bi] = desired_tgt_world;

        let parent_tgt_world = match b.parent_index() {
            Some(pi) => tgt_world_anim[pi],
            None => [0.0, 0.0, 0.0, 1.0],
        };
        let mut local_q = math::quat_normalize(math::quat_mul(quat_conj(parent_tgt_world), desired_tgt_world));

        if cfg.upper_arm_abduction_offset_deg.abs() > 1e-4 {
            let rad = cfg.upper_arm_abduction_offset_deg.to_radians();
            if b == HumanoidBone22::LeftUpperArm {
                local_q = math::quat_normalize(math::quat_mul(local_q, math::quat_axis_angle([0.0, 0.0, 1.0], -rad)));
            } else if b == HumanoidBone22::RightUpperArm {
                local_q = math::quat_normalize(math::quat_mul(local_q, math::quat_axis_angle([0.0, 0.0, 1.0], rad)));
            }
        }

        out_local[bi] = local_q;
    }

    HumanoidQuatPose22 {
        hips_pos_m: src_hips_anim_delta_m,
        local_quats: out_local,
        ..Default::default()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoftReachIkParams {
    pub thigh_len_m: f32,
    pub shin_len_m: f32,
    pub k_soft: f32,
    pub sole_ankle_m: f32,
    pub sole_toes_m: f32,
    pub max_pelvis_drop_m: f32,
}

impl Default for SoftReachIkParams {
    fn default() -> Self {
        Self {
            thigh_len_m: THIGH_LEN_V2_M,
            shin_len_m: SHIN_LEN_V2_M,
            k_soft: SOFT_REACH_K_DEFAULT,
            sole_ankle_m: SOLE_ANKLE_HEIGHT_M,
            sole_toes_m: SOLE_TOES_HEIGHT_M,
            max_pelvis_drop_m: MAX_PELVIS_DROP_M,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SoftReachIkResult {
    pub hip_pitch_rad: f32,
    pub knee_bend_rad: f32,
    pub pelvis_drop_m: f32,
    pub reached_ankle_w: [f32; 3],
    pub thigh_world_q: [f32; 4],
    pub shin_world_q: [f32; 4],
}

/// Computes `C^2`-smooth soft-reach effective distance so knees never hyper-extend or snap straight.
#[inline]
pub fn soft_reach_effective_distance(raw_d: f32, r_total: f32, k_soft: f32, min_reach: f32) -> f32 {
    let ks = k_soft.clamp(0.85, 0.995);
    let r = r_total.max(min_reach + 0.02);
    let d_soft = ks * r;
    if raw_d <= d_soft {
        raw_d.max(min_reach)
    } else {
        let margin = ((1.0 - ks) * r).max(1e-4);
        (d_soft + margin * ((raw_d - d_soft) / margin).tanh()).clamp(min_reach, r * 0.999)
    }
}

/// Builds a rotation quaternion aligning `from_dir` onto `to_dir`.
pub fn quat_from_to(from_dir: V3, to_dir: V3) -> [f32; 4] {
    let a = math::normalize(from_dir);
    let b = math::normalize(to_dir);
    let d = math::dot(a, b).clamp(-1.0, 1.0);
    if d > 0.9999 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    if d < -0.9999 {
        let ortho = if a[0].abs() < 0.8 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let axis = math::normalize(math::cross(a, ortho));
        return [axis[0], axis[1], axis[2], 0.0];
    }
    let c = math::cross(a, b);
    math::quat_normalize([c[0], c[1], c[2], 1.0 + d])
}

/// Soft-Reach (`k_soft = 0.97`, `C^2 tanh`) Analytic 2-Bone Foot-Lock IK with `0.000 mm` floor guard,
/// bounded `max_pelvis_drop_m = 0.15 m`, and forward pole vector preventing backward knee flips.
pub fn solve_soft_reach_2bone_ik(
    hip_w: [f32; 3],
    target_ankle_w: [f32; 3],
    pole_fwd_w: [f32; 3],
    params: SoftReachIkParams,
) -> SoftReachIkResult {
    let l1 = params.thigh_len_m;
    let l2 = params.shin_len_m;
    let r_total = l1 + l2;
    let min_reach = (l1 - l2).abs() + 0.04;

    let clamped_target = [
        target_ankle_w[0],
        target_ankle_w[1].max(params.sole_ankle_m),
        target_ankle_w[2],
    ];
    let raw_vec = math::sub(clamped_target, hip_w);
    let raw_d = math::length(raw_vec).max(1e-4);
    let pelvis_drop_m = if raw_d > r_total * params.k_soft {
        (raw_d - r_total * params.k_soft).min(params.max_pelvis_drop_m)
    } else {
        0.0
    };

    let eff_hip = [hip_w[0], (hip_w[1] - pelvis_drop_m).max(params.sole_ankle_m + 0.08), hip_w[2]];
    let eff_vec = math::sub(clamped_target, eff_hip);
    let eff_raw_d = math::length(eff_vec).max(1e-4);
    let d_eff = soft_reach_effective_distance(eff_raw_d, r_total, params.k_soft, min_reach);
    let dir = math::normalize(eff_vec);
    let reached_ankle_w = math::add(eff_hip, math::scale(dir, d_eff));

    // Law of Cosines + bend direction toward forward pole vector
    let cos_alpha = ((l1 * l1 + d_eff * d_eff - l2 * l2) / (2.0 * l1 * d_eff)).clamp(-1.0, 1.0);
    let alpha = cos_alpha.acos();
    let cos_knee_int = ((l1 * l1 + l2 * l2 - d_eff * d_eff) / (2.0 * l1 * l2)).clamp(-1.0, 1.0);
    let knee_bend_rad = (std::f32::consts::PI - cos_knee_int.acos()).max(0.0);

    // Build orthonormal bend plane spanned by `dir` and forward `pole_ortho`
    let pole_proj = math::sub(pole_fwd_w, math::scale(dir, math::dot(pole_fwd_w, dir)));
    let pole_ortho = if math::length(pole_proj) > 1e-4 {
        math::normalize(pole_proj)
    } else {
        [0.0, 0.0, 1.0]
    };

    let thigh_dir = math::normalize(math::add(
        math::scale(dir, alpha.cos()),
        math::scale(pole_ortho, alpha.sin()),
    ));
    let knee_w = math::add(eff_hip, math::scale(thigh_dir, l1));
    let shin_dir = math::normalize(math::sub(reached_ankle_w, knee_w));

    let rest_down = [0.0, -1.0, 0.0];
    let thigh_world_q = quat_from_to(rest_down, thigh_dir);
    let shin_world_q = quat_from_to(rest_down, shin_dir);

    let dy = (eff_hip[1] - reached_ankle_w[1]).max(1e-4);
    let dz = reached_ankle_w[2] - eff_hip[2];
    let chord_pitch = dz.atan2(dy);
    let hip_pitch_rad = -(alpha + chord_pitch);

    SoftReachIkResult {
        hip_pitch_rad,
        knee_bend_rad,
        pelvis_drop_m,
        reached_ankle_w,
        thigh_world_q,
        shin_world_q,
    }
}

/// Quintic $C^2$ foot-lock release blend factor ($T_{\text{rel}} = 0.20\text{ s}$): `1.0` -> `0.0`.
#[inline]
pub fn quintic_foot_release(elapsed_s: f32, release_duration_s: f32) -> f32 {
    let t_rel = release_duration_s.max(1e-4);
    let u = (elapsed_s / t_rel).clamp(0.0, 1.0);
    let u3 = u * u * u;
    (1.0 - (10.0 * u3 - 15.0 * u3 * u + 6.0 * u3 * u * u)).clamp(0.0, 1.0)
}

/// Critically-Damped Quaternion Spring Inertializer (`half-life = 0.12 s`).
/// Eliminates visible pops on `.vrma` transitions in `22-bone` space with exact analytical exponential decay.
#[derive(Debug, Clone)]
pub struct QuatSpringInertializer {
    pub half_life_s: f32,
    pub rot_off: [[f32; 3]; HUMANOID_BONE_COUNT],
    pub rot_vel: [[f32; 3]; HUMANOID_BONE_COUNT],
    pub hips_pos_off: [f32; 3],
    pub hips_pos_vel: [f32; 3],
}

impl Default for QuatSpringInertializer {
    fn default() -> Self {
        Self::new(INERTIALIZE_HALF_LIFE_S)
    }
}

impl QuatSpringInertializer {
    pub fn new(half_life_s: f32) -> Self {
        Self {
            half_life_s: half_life_s.max(0.01),
            rot_off: [[0.0; 3]; HUMANOID_BONE_COUNT],
            rot_vel: [[0.0; 3]; HUMANOID_BONE_COUNT],
            hips_pos_off: [0.0; 3],
            hips_pos_vel: [0.0; 3],
        }
    }

    /// Captures exact orientation/position delta upon clip or motif transition.
    pub fn on_clip_switch(&mut self, prev_pose: &HumanoidQuatPose22, next_pose: &HumanoidQuatPose22) {
        let omega = (4.0 * std::f32::consts::LN_2) / self.half_life_s;
        for b in 0..HUMANOID_BONE_COUNT {
            let delta = math::quat_mul(prev_pose.local_quats[b], quat_conj(next_pose.local_quats[b]));
            let rv = quat_to_rotvec(delta);
            self.rot_off[b] = math::add(self.rot_off[b], rv);
            // Clamp initial velocity to avoid overshoot under rapid multi-switches
            for c in 0..3 {
                self.rot_vel[b][c] = (self.rot_vel[b][c] - omega * rv[c] * 0.25).clamp(-30.0, 30.0);
            }
        }
        let hp = math::sub(prev_pose.hips_pos_m, next_pose.hips_pos_m);
        self.hips_pos_off = math::add(self.hips_pos_off, hp);
    }

    /// Advances critically-damped spring by `dt_s` and applies decaying offset onto `target`.
    pub fn step(&mut self, dt_s: f32, target: &HumanoidQuatPose22) -> HumanoidQuatPose22 {
        let dt = dt_s.clamp(0.0, 0.25);
        let omega = (4.0 * std::f32::consts::LN_2) / self.half_life_s;
        let decay = (-omega * dt).exp();

        let mut out = target.clone();
        for b in 0..HUMANOID_BONE_COUNT {
            for c in 0..3 {
                let x0 = self.rot_off[b][c];
                let v0 = self.rot_vel[b][c];
                let k1 = v0 + omega * x0;
                self.rot_off[b][c] = (x0 + k1 * dt) * decay;
                self.rot_vel[b][c] = (v0 - omega * k1 * dt) * decay;
            }
            let q_off = rotvec_to_quat(self.rot_off[b]);
            out.local_quats[b] = math::quat_normalize(math::quat_mul(q_off, target.local_quats[b]));
        }
        for c in 0..3 {
            let x0 = self.hips_pos_off[c];
            let v0 = self.hips_pos_vel[c];
            let k1 = v0 + omega * x0;
            self.hips_pos_off[c] = (x0 + k1 * dt) * decay;
            self.hips_pos_vel[c] = (v0 - omega * k1 * dt) * decay;
            out.hips_pos_m[c] += self.hips_pos_off[c];
        }
        out
    }
}

/// Phase-locks clip evaluation time to stage beat grid (`t_eval = t_beat0 + (60 / BPM_clip) * ((phi - phi_dancer) mod B_loop)`).
#[inline]
pub fn beat_phase_warp_time_s(
    t_beat0: f32,
    bpm_clip: f32,
    phase_beats: f32,
    phase_dancer_beats: f32,
    loop_beats: f32,
) -> f32 {
    let b_loop = loop_beats.max(1.0);
    let bpm = bpm_clip.clamp(40.0, 220.0);
    let wrapped = (phase_beats - phase_dancer_beats).rem_euclid(b_loop);
    t_beat0 + (60.0 / bpm) * wrapped
}

/// Mirrors a `HumanoidQuatPose22` cleanly across the YZ sagittal plane (`[qx, -qy, -qz, qw]`),
/// swapping left/right limbs and negating lateral hips offset `X`.
pub fn mirror_humanoid_quat_pose_22(pose: &HumanoidQuatPose22) -> HumanoidQuatPose22 {
    #[inline]
    fn mirror_q(q: [f32; 4]) -> [f32; 4] {
        math::quat_normalize([q[0], -q[1], -q[2], q[3]])
    }
    let mut out = pose.clone();
    out.hips_pos_m[0] = -out.hips_pos_m[0];
    for c in 0..=5 {
        out.local_quats[c] = mirror_q(pose.local_quats[c]);
    }
    for (l, r) in [
        (6, 10),
        (7, 11),
        (8, 12),
        (9, 13),
        (14, 18),
        (15, 19),
        (16, 20),
        (17, 21),
    ] {
        out.local_quats[l] = mirror_q(pose.local_quats[r]);
        out.local_quats[r] = mirror_q(pose.local_quats[l]);
    }
    out.look_at_yaw_pitch_rad[0] = -out.look_at_yaw_pitch_rad[0];
    out
}

/// Builds a built-in Zone A (`CoreBundleClean`) procedural `.vrma` clip ready for Stage Live,
/// Git bundle, or VACE Stage 3 keyframe conditioning.
pub fn build_zone_a_core_vrma_clip(routine_id: &str) -> VrmaClip {
    let prov = ProvenanceLicensePolicy::classify_motion_provenance(
        routine_id,
        "louis_core_procedural_v2",
        "Apache-2.0",
    );
    let times_s = vec![0.0, 0.483871, 0.967742, 1.451613, 1.935484]; // 4 beats at 124 BPM
    let arm_deg = |side: f32, drop: f32, fwd: f32, twist: f32| {
        let qd = math::quat_axis_angle([0.0, 0.0, 1.0], -side * drop.to_radians());
        let qt = math::quat_axis_angle([1.0, 0.0, 0.0], -twist.to_radians());
        let qf = math::quat_axis_angle([0.0, 1.0, 0.0], -side * fwd.to_radians());
        math::quat_normalize(math::quat_mul(qf, math::quat_mul(qt, qd)))
    };
    let mut tracks = Vec::new();
    match routine_id {
        "crimson_funk_twist" | _ => {
            tracks.push(VrmaBoneTrack {
                bone: HumanoidBone22::Hips,
                times_s: times_s.clone(),
                rotations: vec![
                    math::quat_axis_angle([0.0, 1.0, 0.0], 0.16),
                    math::quat_axis_angle([0.0, 1.0, 0.0], -0.18),
                    math::quat_axis_angle([0.0, 1.0, 0.0], 0.20),
                    math::quat_axis_angle([0.0, 1.0, 0.0], -0.16),
                    math::quat_axis_angle([0.0, 1.0, 0.0], 0.16),
                ],
                translations_m: Some(vec![
                    [0.0, -0.08, 0.0],
                    [0.03, -0.11, 0.0],
                    [0.0, -0.07, 0.0],
                    [-0.03, -0.11, 0.0],
                    [0.0, -0.08, 0.0],
                ]),
            });
            tracks.push(VrmaBoneTrack {
                bone: HumanoidBone22::LeftUpperArm,
                times_s: times_s.clone(),
                rotations: vec![
                    arm_deg(1.0, 64.0, 20.0, 68.0),
                    arm_deg(1.0, 52.0, 28.0, 78.0),
                    arm_deg(1.0, 68.0, 16.0, 58.0),
                    arm_deg(1.0, 54.0, 26.0, 75.0),
                    arm_deg(1.0, 64.0, 20.0, 68.0),
                ],
                translations_m: None,
            });
            tracks.push(VrmaBoneTrack {
                bone: HumanoidBone22::LeftLowerArm,
                times_s: times_s.clone(),
                rotations: vec![
                    math::quat_axis_angle([0.0, 1.0, 0.0], -1.65),
                    math::quat_axis_angle([0.0, 1.0, 0.0], -1.45),
                    math::quat_axis_angle([0.0, 1.0, 0.0], -1.75),
                    math::quat_axis_angle([0.0, 1.0, 0.0], -1.50),
                    math::quat_axis_angle([0.0, 1.0, 0.0], -1.65),
                ],
                translations_m: None,
            });
            tracks.push(VrmaBoneTrack {
                bone: HumanoidBone22::RightUpperArm,
                times_s: times_s.clone(),
                rotations: vec![
                    arm_deg(-1.0, 52.0, 28.0, 78.0),
                    arm_deg(-1.0, 64.0, 20.0, 68.0),
                    arm_deg(-1.0, 54.0, 26.0, 75.0),
                    arm_deg(-1.0, 68.0, 16.0, 58.0),
                    arm_deg(-1.0, 52.0, 28.0, 78.0),
                ],
                translations_m: None,
            });
            tracks.push(VrmaBoneTrack {
                bone: HumanoidBone22::RightLowerArm,
                times_s: times_s.clone(),
                rotations: vec![
                    math::quat_axis_angle([0.0, 1.0, 0.0], 1.48),
                    math::quat_axis_angle([0.0, 1.0, 0.0], 1.72),
                    math::quat_axis_angle([0.0, 1.0, 0.0], 1.52),
                    math::quat_axis_angle([0.0, 1.0, 0.0], 1.75),
                    math::quat_axis_angle([0.0, 1.0, 0.0], 1.48),
                ],
                translations_m: None,
            });
        }
    }
    VrmaClip {
        name: routine_id.to_string(),
        duration_s: 1.935484,
        bpm: 124.0,
        loop_beats: 4.0,
        provenance: MotionClipProvenance {
            zone: MotionProvenanceZone::CoreBundleClean,
            ..prov
        },
        rest_local_quats: [[0.0, 0.0, 0.0, 1.0]; HUMANOID_BONE_COUNT],
        rest_hips_pos_m: [0.0, 0.0, 0.0],
        tracks,
        expression_tracks: vec![VrmaExprTrack {
            name: "happy".to_string(),
            times_s,
            weights: vec![0.4, 0.7, 0.5, 0.8, 0.4],
        }],
        look_at_times_s: vec![0.0, 1.935484],
        look_at_quats: vec![[0.0, 0.0, 0.0, 1.0], [0.0, 0.05, 0.0, 0.9987492]],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vrma_glb_roundtrip_enforces_spec_and_provenance() {
        let clip = build_zone_a_core_vrma_clip("crimson_funk_twist");
        ProvenanceLicensePolicy::validate_motion_for_ai_pipeline(&clip.provenance).unwrap();

        let bytes = encode_vrma_glb(&clip).unwrap();
        let decoded = parse_vrma_glb(&bytes, clip.provenance.clone()).unwrap();
        assert_eq!(decoded.name, "crimson_funk_twist");
        assert_eq!(decoded.tracks.len(), clip.tracks.len());
        assert_eq!(decoded.expression_tracks.len(), 1);

        let pose = decoded.sample_pose(0.483871);
        let q_len = pose.local_quats[HumanoidBone22::LeftUpperArm as usize]
            .iter()
            .map(|v| v * v)
            .sum::<f32>()
            .sqrt();
        assert!((q_len - 1.0).abs() < 1e-5);
        assert!((pose.expressions[0].1 - 0.7).abs() < 1e-4);

        // Reject scale on humanoid bone
        let (mut doc, bin) = split_glb(&bytes).unwrap();
        doc["animations"][0]["channels"][0]["target"]["path"] = json!("scale");
        let bad_scale = pack_glb(&doc, bin.unwrap_or(&[]));
        assert!(parse_vrma_glb(&bad_scale, clip.provenance.clone()).is_err());

        // Reject translation on non-hips bone (node 7 = leftUpperArm)
        let (mut doc2, bin2) = split_glb(&bytes).unwrap();
        doc2["animations"][0]["channels"][1]["target"]["node"] = json!(7);
        doc2["animations"][0]["channels"][1]["target"]["path"] = json!("translation");
        let bad_tr = pack_glb(&doc2, bin2.unwrap_or(&[]));
        assert!(parse_vrma_glb(&bad_tr, clip.provenance).is_err());
    }

    #[test]
    fn chain_folding_retarget_handles_unmapped_intermediate_and_non_identity_rest() {
        // Source rig has non-identity rest + unmapped "Neck1" helper between Chest and Head
        let q_helper = math::quat_axis_angle([0.0, 1.0, 0.0], 0.35);
        let q_extra_anim = math::quat_axis_angle([1.0, 0.0, 0.0], 0.50);
        let src_nodes = vec![
            SourceNodeRest {
                name: "Hips".into(),
                parent: None,
                rest_local_rot: [0.0, 0.0, 0.0, 1.0],
                mapped_bone: Some(HumanoidBone22::Hips),
            },
            SourceNodeRest {
                name: "UpperChest".into(),
                parent: Some(0),
                rest_local_rot: math::quat_axis_angle([0.0, 1.0, 0.0], 0.2),
                mapped_bone: Some(HumanoidBone22::UpperChest),
            },
            SourceNodeRest {
                name: "Neck1_Unmapped".into(),
                parent: Some(1),
                rest_local_rot: q_helper,
                mapped_bone: None,
            },
            SourceNodeRest {
                name: "Head".into(),
                parent: Some(2),
                rest_local_rot: math::quat_axis_angle([0.0, 0.0, 1.0], -0.15),
                mapped_bone: Some(HumanoidBone22::Head),
            },
        ];
        // Unmapped helper rotates in animation by q_extra_anim, while Head stays at rest locally!
        // Chain folding MUST carry that world rotation into target Head.
        let src_anim = vec![
            src_nodes[0].rest_local_rot,
            src_nodes[1].rest_local_rot,
            math::quat_normalize(math::quat_mul(q_helper, q_extra_anim)),
            src_nodes[3].rest_local_rot,
        ];
        let tgt_rest = [[0.0, 0.0, 0.0, 1.0]; HUMANOID_BONE_COUNT];
        let pose = retarget_chain_folded_world_delta(
            &src_nodes,
            &src_anim,
            [0.0, -0.05, 0.0],
            &tgt_rest,
            RetargetConfig {
                upper_chest_pitch_damping: 1.0,
                upper_arm_abduction_offset_deg: 0.0,
            },
        );
        // Compute resulting world rotation of target Head
        let parents: Vec<Option<usize>> = HumanoidBone22::ALL.into_iter().map(|b| b.parent_index()).collect();
        let wq = compute_world_quats(&parents, &pose.local_quats);
        let q_head = wq[HumanoidBone22::Head as usize];
        // Source Head moved from forward [0,0,1] by its world delta; verify dot == 1 against source world delta
        let sw_rest = compute_world_quats(&src_nodes.iter().map(|n| n.parent).collect::<Vec<_>>(), &src_nodes.iter().map(|n| n.rest_local_rot).collect::<Vec<_>>());
        let sw_anim = compute_world_quats(&src_nodes.iter().map(|n| n.parent).collect::<Vec<_>>(), &src_anim);
        let expected_delta = math::quat_mul(sw_anim[3], quat_conj(sw_rest[3]));
        assert!(quat_dot(q_head, expected_delta).abs() > 0.99999, "head {q_head:?} != {expected_delta:?}");
    }

    #[test]
    fn soft_reach_ik_zero_floor_penetration_and_inertializer_mirror_roundtrip() {
        let p = SoftReachIkParams::default();
        // Even with underground target Y = -0.25 m and far reach, ankle >= 0.076 m (`0.000 mm` floor penetration!)
        let ik = solve_soft_reach_2bone_ik([0.112, 0.56, 0.0], [0.114, -0.25, 0.35], [0.0, 0.0, 1.0], p);
        assert!(ik.reached_ankle_w[1] >= p.sole_ankle_m - 1e-6);
        assert!(ik.pelvis_drop_m <= p.max_pelvis_drop_m + 1e-6);
        assert!(ik.knee_bend_rad >= 0.0);

        // Quintic foot release boundary checks
        assert!((quintic_foot_release(0.0, FOOT_RELEASE_DURATION_S) - 1.0).abs() < 1e-6);
        assert!(quintic_foot_release(FOOT_RELEASE_DURATION_S, FOOT_RELEASE_DURATION_S).abs() < 1e-6);

        // Inertialization decays smooth over h=0.12s without NaN
        let mut prev = HumanoidQuatPose22::default();
        prev.local_quats[HumanoidBone22::LeftUpperArm as usize] =
            math::quat_axis_angle([0.0, 0.0, 1.0], -1.0);
        let next = HumanoidQuatPose22::default();
        let mut inert = QuatSpringInertializer::default();
        inert.on_clip_switch(&prev, &next);
        let s0 = inert.step(0.0, &next);
        let s_end = inert.step(0.24, &next);
        assert!(quat_dot(s0.local_quats[7], prev.local_quats[7]).abs() > 0.99);
        assert!(quat_dot(s_end.local_quats[7], next.local_quats[7]).abs() > 0.95);

        // Double mirror is identity
        let mirrored2 = mirror_humanoid_quat_pose_22(&mirror_humanoid_quat_pose_22(&prev));
        assert!(quat_dot(mirrored2.local_quats[7], prev.local_quats[7]).abs() > 0.999999);

        // Beat phase warp
        let t_w = beat_phase_warp_time_s(0.0, 120.0, 9.0, 1.0, 8.0);
        assert!((t_w - 0.0).abs() < 1e-5);
    }
}
