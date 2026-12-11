//! BPM-driven Jelly / Keith Haring Stage World (`vision-sandbox v1.8`).
//!
//! Strictly enforces Rule 6 (`HaringDancerRig` flat interior purity `>= 99.5%`,
//! `0 px` `#000000` outline leakage, `>= 4` air-gapped floating ticks) and volume-preserving
//! (`det(S) = 1.0`) squash-and-stretch capsules.

pub mod motion;
pub mod nedo_cage;
pub mod rig_bridge;

use anyhow::Result;
use sandbox_core::rig::haring_dancer::{
    calibrated_pop_cypher_5_slots, pop_cypher_5_slots, HaringCrewSlot, HaringDancerRig,
};
use sandbox_core::rig::haring_mesh::HaringSkeletonPose;
use serde::{Deserialize, Serialize};

pub use motion::{
    evaluate_bpm_motif, evaluate_haring_skeleton_pose, BpmMotif, HaringDanceRoutine,
    HeadPropKind, JellyPoseFrame, JellySdfCapsule,
};
pub use nedo_cage::{NedoGnnWeights, NedoStageSolver, NedoStepReport, NEDO_PARAM_COUNT};
pub use rig_bridge::{
    audit_haring_rig_360, audit_haring_rig_at_angle, audit_haring_rig_invariants,
    build_pop_cypher_slot_rig, build_rig_from_jelly_actor, HaringRigAudit, JellyActorSpec,
};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct JellyStageSnapshot {
    pub t_s: f32,
    pub bpm: f32,
    pub poses: Vec<(String, JellyPoseFrame)>,
    pub rigs: Vec<HaringDancerRig>,
}

pub struct JellyStageWorld {
    pub bpm: f32,
    pub actors: Vec<JellyActorSpec>,
    pub routines: Vec<HaringDanceRoutine>,
    pub facing_yaws: Vec<f32>,
    pub phase_offsets: Vec<f32>,
    pub use_pop_cypher_palette: bool,
}

impl JellyStageWorld {
    pub fn new(bpm: f32) -> Self {
        Self {
            bpm: bpm.clamp(40.0, 220.0),
            actors: Vec::new(),
            routines: Vec::new(),
            facing_yaws: Vec::new(),
            phase_offsets: Vec::new(),
            use_pop_cypher_palette: false,
        }
    }

    /// Creates the 5-dancer circular cypher matching the pop-art Keith Haring ensemble
    /// (`Crimson Red`, `Hot Pink`, `Mint Green`, `Sky Blue`, `Vibrant Orange`).
    pub fn pop_cypher_5(bpm: f32) -> Self {
        let mut world = Self::new(bpm);
        world.use_pop_cypher_palette = true;
        let slots = pop_cypher_5_slots();
        let default_wallets = [
            "0x742d35cc6634c0532925a3b844bc454e4438f44e",
            "0x1111111111111111111111111111111111111111",
            "0x2222222222222222222222222222222222222222",
            "0x3333333333333333333333333333333333333333",
            "0x4444444444444444444444444444444444444444",
        ];
        for (i, slot) in slots.iter().enumerate() {
            world.actors.push(JellyActorSpec {
                actor_id: slot.actor_id.clone(),
                wallet_0x: default_wallets[i].into(),
                origin_xz: slot.origin_xz,
                bpm: world.bpm,
                motif: match i {
                    1 => BpmMotif::ElasticHop,
                    2 => BpmMotif::BboyFreeze,
                    _ => BpmMotif::GrooveWave,
                },
                head_prop: HeadPropKind::None,
            });
            world.routines.push(HaringDanceRoutine::ALL_5[i]);
            world.facing_yaws.push(slot.facing_yaw_rad);
            world.phase_offsets.push(slot.phase_offset_rad);
        }
        world
    }

    /// Creates the calibrated 5-dancer circular cypher using synchronized WebGL2 anchors & colors.
    pub fn pop_art_cypher_5_calibrated(bpm: f32) -> Self {
        let mut world = Self::pop_cypher_5(bpm);
        let slots = calibrated_pop_cypher_5_slots();
        for (i, slot) in slots.iter().enumerate() {
            world.actors[i].origin_xz = slot.origin_xz;
            world.facing_yaws[i] = slot.facing_yaw_rad;
            world.phase_offsets[i] = slot.phase_offset_rad;
        }
        world
    }

    pub fn spawn_actor(&mut self, actor: JellyActorSpec) {
        let idx = self.actors.len();
        self.actors.push(actor);
        self.routines.push(HaringDanceRoutine::ALL_5[idx % 5]);
        self.facing_yaws.push(0.0);
        self.phase_offsets.push((idx as f32) * std::f32::consts::TAU / 5.0);
    }

    pub fn evaluate_crew_skeletons(&self, t_s: f32) -> Vec<(HaringCrewSlot, HaringSkeletonPose)> {
        let slots = pop_cypher_5_slots();
        self.actors
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let routine = self.routines.get(i).copied().unwrap_or(HaringDanceRoutine::ALL_5[i % 5]);
                let yaw = self.facing_yaws.get(i).copied().unwrap_or(0.0);
                let phase_off = self.phase_offsets.get(i).copied().unwrap_or(0.0);
                let sk = evaluate_haring_skeleton_pose(
                    routine,
                    a.motif,
                    a.origin_xz,
                    yaw,
                    a.bpm,
                    phase_off,
                    t_s,
                );
                let slot = slots[i % 5].clone();
                (slot, sk)
            })
            .collect()
    }

    pub fn evaluate_at(&self, t_s: f32) -> JellyStageSnapshot {
        let mut poses = Vec::with_capacity(self.actors.len());
        let mut rigs = Vec::with_capacity(self.actors.len());
        for (i, a) in self.actors.iter().enumerate() {
            let pose = evaluate_bpm_motif(a.motif, a.origin_xz, a.bpm, t_s);
            let rig = if self.use_pop_cypher_palette {
                build_pop_cypher_slot_rig(a, i, pose.beat_env)
            } else {
                build_rig_from_jelly_actor(a, pose.beat_env)
            };
            poses.push((a.actor_id.clone(), pose));
            rigs.push(rig);
        }
        JellyStageSnapshot {
            t_s,
            bpm: self.bpm,
            poses,
            rigs,
        }
    }

    pub fn audit_all_actors(&self, t_s: f32) -> Result<Vec<HaringRigAudit>> {
        let snap = self.evaluate_at(t_s);
        snap.rigs.iter().map(audit_haring_rig_invariants).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jelly_stage_preserves_unit_volume_and_rule6_haring_invariants() {
        let mut world = JellyStageWorld::new(128.0);
        world.spawn_actor(JellyActorSpec {
            actor_id: "HARING-01".into(),
            wallet_0x: "0x742d35Cc6634C0532925a3b844Bc454e4438f44e".into(),
            origin_xz: [-1.5, 0.0],
            bpm: 128.0,
            motif: BpmMotif::GrooveWave,
            head_prop: HeadPropKind::Crown,
        });
        world.spawn_actor(JellyActorSpec {
            actor_id: "HARING-02".into(),
            wallet_0x: "0x1111111111111111111111111111111111111111".into(),
            origin_xz: [1.5, 0.0],
            bpm: 128.0,
            motif: BpmMotif::ElasticHop,
            head_prop: HeadPropKind::Headphones,
        });
        world.spawn_actor(JellyActorSpec {
            actor_id: "HARING-03".into(),
            wallet_0x: "0x2222222222222222222222222222222222222222".into(),
            origin_xz: [0.0, 2.0],
            bpm: 128.0,
            motif: BpmMotif::MoveToXz { target_xz: [3.0, -1.0] },
            head_prop: HeadPropKind::Halo,
        });

        let snap = world.evaluate_at(2.5);
        assert_eq!(snap.poses.len(), 3);
        for (_, pose) in &snap.poses {
            for cap in &pose.capsules {
                assert!(
                    (cap.scale_det() - 1.0).abs() < 1e-5,
                    "capsule {} violated det(S)=1: {}",
                    cap.id,
                    cap.scale_det()
                );
            }
        }
        let audits = world.audit_all_actors(2.5).unwrap();
        assert_eq!(audits.len(), 3);
        for a in audits {
            assert!(a.passed);
            assert!(a.interior_purity_pct >= 99.5);
            assert_eq!(a.outline_leak_px, 0);
            assert!(a.floating_tick_count >= 4);
        }
        let cal_world = JellyStageWorld::pop_art_cypher_5_calibrated(124.0);
        let cal_audits = cal_world.audit_all_actors(1.25).unwrap();
        assert_eq!(cal_audits.len(), 5);
        for a in cal_audits {
            assert!(a.passed);
            assert!(a.interior_purity_pct >= 99.5);
            assert_eq!(a.outline_leak_px, 0);
            assert!(a.floating_tick_count >= 4);
        }
    }
}
