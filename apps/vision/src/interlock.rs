//! Declarative 3-step `SandboxInterlock`:
//!   1. `MetricZoneClear` — 0 voxels/points inside hazard OBBs AND every active view `valid_ratio >= 0.85`
//!   2. `RigSyncSteady` — multi-view `egoexo` fusion residual `< 0.02 m`
//!   3. `TemporalGateClear` — `lv_sds::temporal::temporal_gate` `!Held`
//! Any violation trips `/louis/interlock/halt`, blocks both `AutoTimecode` and `SandboxCueRemote`,
//! and appends to a hash-chained `AuditLog`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use anyhow::Result;
use lv_sds::temporal::{temporal_gate, GateConfig, TemporalOutcome};
use premium_discount_sds::audit::{verify_file, AuditLog, Level};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::live_loop::MAX_FUSION_RESIDUAL_M;

pub const MIN_STEREO_VALID_RATIO: f32 = 0.85;
pub const INTERLOCK_HALT_OSC: &str = "/louis/interlock/halt";

/// Physical venue safety bounding box (`L1SafetyPark` halt on intrusion).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SandboxHazardObb {
    pub name: String,
    pub min_xyz: [f32; 3],
    pub max_xyz: [f32; 3],
}

impl SandboxHazardObb {
    pub fn contains(&self, p: [f32; 3]) -> bool {
        p[0].is_finite()
            && p[1].is_finite()
            && p[2].is_finite()
            && p[0] >= self.min_xyz[0]
            && p[0] <= self.max_xyz[0]
            && p[1] >= self.min_xyz[1]
            && p[1] <= self.max_xyz[1]
            && p[2] >= self.min_xyz[2]
            && p[2] <= self.max_xyz[2]
    }
}

/// Virtual character interaction zone (actor occlusion mask, grasp IK, VACE ROI).
/// Isolated from `SandboxHazardObb` so live actor entry NEVER trips `L1SafetyPark`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VirtualInteractionObb {
    pub name: String,
    pub role: String,
    pub min_xyz: [f32; 3],
    pub max_xyz: [f32; 3],
}

impl VirtualInteractionObb {
    pub fn contains(&self, p: [f32; 3]) -> bool {
        p[0].is_finite()
            && p[1].is_finite()
            && p[2].is_finite()
            && p[0] >= self.min_xyz[0]
            && p[0] <= self.max_xyz[0]
            && p[1] >= self.min_xyz[1]
            && p[1] <= self.max_xyz[1]
            && p[2] >= self.min_xyz[2]
            && p[2] <= self.max_xyz[2]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VirtualInteractionContact {
    pub zone_name: String,
    pub role: String,
    pub point_count: usize,
    pub state_label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CueTriggerSource {
    AutoTimecode,
    SandboxCueRemote,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterlockOpticalPolicy {
    #[default]
    StrictOpticalHalt,
    SensoryReweightSlowdown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InterlockInputs {
    pub active_view_valid_ratios: Vec<f32>,
    pub metric_points_m: Vec<[f32; 3]>,
    pub fusion_residual_m: Option<f64>,
    pub residual_history_m: Vec<f64>,
    pub residual_sds_sd_m: Option<f64>,
    #[serde(default)]
    pub glare_hole_ratio: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterlockDecision {
    Clear {
        temporal_outcome: String,
    },
    SensoryReweightSlowdown {
        max_speed_mps: f32,
        knee_preflex_deg: f32,
        gpis_tactile_active: bool,
        reasons: Vec<String>,
        temporal_outcome: String,
    },
    Halt {
        reasons: Vec<String>,
        osc_address: String,
        blocked_auto_timecode: bool,
        blocked_cue_remote: bool,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InterlockDispatch {
    pub source: CueTriggerSource,
    pub cue_name: String,
    pub allowed: bool,
    pub osc_address: String,
    pub decision: InterlockDecision,
}

/// Steady-state Clear heartbeat cadence (600 ticks ≈ 10 s at 60 Hz) so 60 Hz polling
/// does not amplify disk I/O while preserving immediate transition & Halt audit logging (V-09).
pub const STEADY_CLEAR_HEARTBEAT_TICKS: u64 = 600;
const CLEAR_RING_CAP: usize = 128;

pub struct SandboxInterlock {
    pub hazards: Vec<SandboxHazardObb>,
    pub virtual_zones: Vec<VirtualInteractionObb>,
    pub self_cargo_obb: Option<SandboxHazardObb>,
    pub rider_state: RiderInterlockState,
    pub optical_hysteresis: OpticalRecoveryHysteresis,
    pub rig_sync_monitor: RigSyncSteadyMonitor,
    pub last_virtual_contacts: Vec<VirtualInteractionContact>,
    pub last_speed_cap_mps: f32,
    gate_cfg: GateConfig,
    optical_policy: InterlockOpticalPolicy,
    audit: AuditLog,
    tick: u64,
    last_was_clear: bool,
    suppressed_steady_clears: u64,
    recent_clear_ticks: VecDeque<(u64, Option<f64>)>,
}

impl SandboxInterlock {
    pub fn new_memory(hazards: Vec<SandboxHazardObb>, audit_capacity: usize) -> Self {
        Self {
            hazards,
            virtual_zones: Vec::new(),
            self_cargo_obb: None,
            rider_state: RiderInterlockState::Mounted,
            optical_hysteresis: OpticalRecoveryHysteresis::default(),
            rig_sync_monitor: RigSyncSteadyMonitor::default(),
            last_virtual_contacts: Vec::new(),
            last_speed_cap_mps: 1.5,
            gate_cfg: GateConfig::default(),
            optical_policy: InterlockOpticalPolicy::default(),
            audit: AuditLog::memory(audit_capacity.max(8)),
            tick: 0,
            last_was_clear: false,
            suppressed_steady_clears: 0,
            recent_clear_ticks: VecDeque::with_capacity(CLEAR_RING_CAP),
        }
    }

    pub fn new_persistent(
        hazards: Vec<SandboxHazardObb>,
        log_dir: &Path,
        session_name: &str,
        audit_capacity: usize,
    ) -> Result<Self> {
        let audit = AuditLog::open(log_dir, session_name, audit_capacity.max(8))?;
        Ok(Self {
            hazards,
            virtual_zones: Vec::new(),
            self_cargo_obb: None,
            rider_state: RiderInterlockState::Mounted,
            optical_hysteresis: OpticalRecoveryHysteresis::default(),
            rig_sync_monitor: RigSyncSteadyMonitor::default(),
            last_virtual_contacts: Vec::new(),
            last_speed_cap_mps: 1.5,
            gate_cfg: GateConfig::default(),
            optical_policy: InterlockOpticalPolicy::default(),
            audit,
            tick: 0,
            last_was_clear: false,
            suppressed_steady_clears: 0,
            recent_clear_ticks: VecDeque::with_capacity(CLEAR_RING_CAP),
        })
    }

    pub fn with_optical_policy(mut self, policy: InterlockOpticalPolicy) -> Self {
        self.optical_policy = policy;
        self
    }

    pub fn optical_policy(&self) -> InterlockOpticalPolicy {
        self.optical_policy
    }

    pub fn recent_clear_ring_len(&self) -> usize {
        self.recent_clear_ticks.len()
    }

    pub fn audit_path(&self) -> Option<PathBuf> {
        self.audit.path().map(Path::to_path_buf)
    }

    /// Feeds one receiving-pallet LOTO transition into the same hash-chained audit as the
    /// interlock gates, so a seal/fork/clear sequence is replayable beside every halt decision.
    pub fn record_pallet_loto(&mut self, entry: &sandbox_world::site::PalletAuditEntry) {
        self.tick = self.tick.max(entry.seq);
        self.audit.log_with_tick(
            "interlock",
            Level::Info,
            "pallet_loto_transition",
            Some(json!({
                "seq": entry.seq,
                "pallet": entry.pallet,
                "from": entry.from.map(|s| format!("{s:?}")),
                "to": format!("{:?}", entry.to),
                "at_s": entry.at_s,
            })),
            Some(self.tick),
        );
    }

    /// Evaluates Steps 1-3 cleanly, filtering self-cargo points, evaluating virtual zones,
    /// tracking asymmetric optical recovery hysteresis & decoupled rider sync, and logging to AuditLog.
    pub fn evaluate(&mut self, inputs: &InterlockInputs) -> InterlockDecision {
        self.evaluate_at_ms(inputs, self.tick.saturating_mul(16))
    }

    pub fn evaluate_at_ms(&mut self, inputs: &InterlockInputs, now_ms: u64) -> InterlockDecision {
        self.tick += 1;
        let mut optical_reasons = Vec::new();
        let mut hard_reasons = Vec::new();

        // Step 1: MetricZoneClear — stereo coverage >= 0.85 across all active views & 0 hazard intrusions.
        let mut min_valid_ratio = f32::INFINITY;
        if inputs.active_view_valid_ratios.is_empty() {
            optical_reasons.push("metric_zone_clear: no active stereo views".to_string());
            min_valid_ratio = 0.0;
        } else {
            for (idx, &ratio) in inputs.active_view_valid_ratios.iter().enumerate() {
                if ratio.is_finite() {
                    min_valid_ratio = min_valid_ratio.min(ratio);
                } else {
                    min_valid_ratio = 0.0;
                }
                if !ratio.is_finite() || ratio < MIN_STEREO_VALID_RATIO {
                    optical_reasons.push(format!(
                        "metric_zone_clear: view[{idx}] valid_ratio={ratio:.3} < {MIN_STEREO_VALID_RATIO:.2}"
                    ));
                }
            }
        }
        if !inputs.glare_hole_ratio.is_finite() || inputs.glare_hole_ratio > 0.25 {
            optical_reasons.push(format!(
                "metric_zone_clear: glare_hole_ratio={:.3} > 0.25",
                inputs.glare_hole_ratio
            ));
        }

        if !optical_reasons.is_empty() {
            let _ = self
                .optical_hysteresis
                .update(false, min_valid_ratio, inputs.glare_hole_ratio, now_ms);
        } else if self.optical_hysteresis.deficit_active {
            let recovered = self
                .optical_hysteresis
                .update(true, min_valid_ratio, inputs.glare_hole_ratio, now_ms);
            if !recovered && self.optical_policy == InterlockOpticalPolicy::SensoryReweightSlowdown {
                optical_reasons.push("metric_zone_clear: optical_recovery_hysteresis_pending".to_string());
            }
        }

        let filtered_points =
            filter_self_cargo_points(&inputs.metric_points_m, self.self_cargo_obb.as_ref());
        self.last_virtual_contacts =
            evaluate_virtual_interactions(&self.virtual_zones, &filtered_points);

        for obb in &self.hazards {
            let count = filtered_points
                .iter()
                .filter(|&&p| obb.contains(p))
                .count();
            if count > 0 {
                hard_reasons.push(format!(
                    "metric_zone_clear: hazard_obb_occupied:{}:{count}",
                    obb.name
                ));
            }
        }

        // Step 2: RigSyncSteady — multi-view fusion residual < 0.02 m when mounted, or DecoupledEgoExo when dismounted.
        let residual_val = match inputs.fusion_residual_m {
            Some(r) => match self.rig_sync_monitor.evaluate(r, 1.0, self.rider_state) {
                RigSyncVerdict::RigidClear | RigSyncVerdict::DecoupledEgoExo => r,
                RigSyncVerdict::RigidFault => {
                    hard_reasons.push(format!(
                        "rig_sync_steady: fusion_residual_m={r:.4} >= {MAX_FUSION_RESIDUAL_M:.2}"
                    ));
                    r
                }
            },
            None => {
                hard_reasons.push("rig_sync_steady: fusion_residual_m missing".to_string());
                f64::NAN
            }
        };

        // Step 3: TemporalGateClear — lv-sds temporal_gate must not return Held.
        let verdict = if residual_val.is_finite() {
            temporal_gate(
                &inputs.residual_history_m,
                residual_val,
                inputs.residual_sds_sd_m,
                &[],
                &[],
                &self.gate_cfg,
            )
        } else {
            temporal_gate(
                &inputs.residual_history_m,
                0.0,
                inputs.residual_sds_sd_m,
                &[],
                &[],
                &self.gate_cfg,
            )
        };
        if verdict.outcome == TemporalOutcome::Held || !verdict.passes() {
            hard_reasons.push(format!("temporal_gate_clear: held ({})", verdict.reason));
        }

        if hard_reasons.is_empty() && optical_reasons.is_empty() {
            self.last_speed_cap_mps = LockdownSpeedCap::compute(1.5, 0.0, false);
            if self.recent_clear_ticks.len() >= CLEAR_RING_CAP {
                self.recent_clear_ticks.pop_front();
            }
            self.recent_clear_ticks.push_back((self.tick, inputs.fusion_residual_m));
            let transition_to_clear = !self.last_was_clear;
            if transition_to_clear {
                self.last_was_clear = true;
                self.suppressed_steady_clears = 0;
                self.audit.log_with_tick(
                    "interlock",
                    Level::Info,
                    "sandbox_interlock_clear",
                    Some(json!({
                        "fusion_residual_m": inputs.fusion_residual_m,
                        "temporal_outcome": format!("{:?}", verdict.outcome),
                    })),
                    Some(self.tick),
                );
            } else {
                self.suppressed_steady_clears += 1;
                if self.suppressed_steady_clears >= STEADY_CLEAR_HEARTBEAT_TICKS {
                    let suppressed = self.suppressed_steady_clears;
                    self.suppressed_steady_clears = 0;
                    self.audit.log_with_tick(
                        "interlock",
                        Level::Info,
                        "sandbox_interlock_clear_heartbeat",
                        Some(json!({
                            "fusion_residual_m": inputs.fusion_residual_m,
                            "temporal_outcome": format!("{:?}", verdict.outcome),
                            "steady_clear_ticks": suppressed,
                        })),
                        Some(self.tick),
                    );
                }
            }
            InterlockDecision::Clear {
                temporal_outcome: format!("{:?}", verdict.outcome),
            }
        } else if hard_reasons.is_empty()
            && self.optical_policy == InterlockOpticalPolicy::SensoryReweightSlowdown
        {
            self.last_speed_cap_mps = LockdownSpeedCap::compute(1.5, 0.11, true).min(0.65);
            self.last_was_clear = false;
            self.suppressed_steady_clears = 0;
            self.audit.log_with_tick(
                "interlock",
                Level::Info,
                "sandbox_interlock_sensory_reweight",
                Some(json!({
                    "max_speed_mps": self.last_speed_cap_mps,
                    "knee_preflex_deg": 11.0,
                    "gpis_tactile_active": true,
                    "reasons": optical_reasons,
                })),
                Some(self.tick),
            );
            InterlockDecision::SensoryReweightSlowdown {
                max_speed_mps: self.last_speed_cap_mps,
                knee_preflex_deg: 11.0,
                gpis_tactile_active: true,
                reasons: optical_reasons,
                temporal_outcome: format!("{:?}", verdict.outcome),
            }
        } else {
            self.last_speed_cap_mps = 0.0;
            let mut reasons = hard_reasons;
            reasons.extend(optical_reasons);
            let suppressed = self.suppressed_steady_clears;
            self.last_was_clear = false;
            self.suppressed_steady_clears = 0;
            self.audit.log_with_tick(
                "interlock",
                Level::Info,
                "sandbox_interlock_halt",
                Some(json!({
                    "osc": INTERLOCK_HALT_OSC,
                    "reasons": reasons,
                    "prior_steady_clear_ticks": suppressed,
                })),
                Some(self.tick),
            );
            InterlockDecision::Halt {
                reasons,
                osc_address: INTERLOCK_HALT_OSC.to_string(),
                blocked_auto_timecode: true,
                blocked_cue_remote: true,
            }
        }
    }

    /// Attempts to dispatch a sandbox cue; any halted interlock blocks both `AutoTimecode` and `SandboxCueRemote`.
    pub fn dispatch_cue(
        &mut self,
        source: CueTriggerSource,
        cue_name: &str,
        inputs: &InterlockInputs,
    ) -> Result<InterlockDispatch> {
        let decision = self.evaluate(inputs);
        let (allowed, osc_address) = match &decision {
            InterlockDecision::Clear { .. }
            | InterlockDecision::SensoryReweightSlowdown { .. } => {
                let clean = cue_name.trim().trim_start_matches('/');
                (true, format!("/louis/cue/{clean}"))
            }
            InterlockDecision::Halt { osc_address, .. } => (false, osc_address.clone()),
        };

        self.audit.log_with_tick(
            "cue_dispatch",
            Level::Info,
            if allowed { "cue_dispatched" } else { "cue_blocked_by_interlock" },
            Some(json!({
                "source": source,
                "cue": cue_name,
                "allowed": allowed,
                "osc": osc_address,
            })),
            Some(self.tick),
        );

        Ok(InterlockDispatch {
            source,
            cue_name: cue_name.to_string(),
            allowed,
            osc_address,
            decision,
        })
    }
}

/// Verifies a hash-chained `SandboxInterlock` JSONL audit file and returns verified line count.
pub fn verify_audit_chain(path: &Path) -> Result<usize> {
    let report = verify_file(path).map_err(|e| anyhow::anyhow!("audit chain verification failed: {e:?}"))?;
    Ok(report.lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steady_inputs() -> InterlockInputs {
        InterlockInputs {
            active_view_valid_ratios: vec![0.91, 0.88],
            metric_points_m: vec![[0.0, 1.2, 3.0], [1.5, 1.1, 3.5]],
            fusion_residual_m: Some(0.006),
            residual_history_m: (0..20)
                .map(|i| 0.005 + 0.0005 * (((i * 7 + 3) % 5) as f64 - 2.0))
                .collect(),
            residual_sds_sd_m: Some(0.002),
            glare_hole_ratio: 0.0,
        }
    }

    #[test]
    fn three_step_interlock_triggers_halt_and_verifies_hash_chain() {
        let dir = std::env::temp_dir().join(format!("vision_interlock_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let hazards = vec![SandboxHazardObb {
            name: "pyro_pit".into(),
            min_xyz: [-1.0, 0.0, 0.2],
            max_xyz: [1.0, 2.5, 1.0],
        }];
        let mut il = SandboxInterlock::new_persistent(hazards, &dir, "interlock_test", 128).unwrap();

        // 0. Clear baseline allows both AutoTimecode & SandboxCueRemote.
        let ok = il.dispatch_cue(CueTriggerSource::AutoTimecode, "c1", &steady_inputs()).unwrap();
        assert!(ok.allowed && ok.osc_address == "/louis/cue/c1");

        // 1a. Low stereo valid ratio (< 0.85) halts both AutoTimecode & SandboxCueRemote.
        let mut low_cov = steady_inputs();
        low_cov.active_view_valid_ratios[1] = 0.72;
        let h_cov_auto = il.dispatch_cue(CueTriggerSource::AutoTimecode, "c2", &low_cov).unwrap();
        let h_cov_rem = il.dispatch_cue(CueTriggerSource::SandboxCueRemote, "c2", &low_cov).unwrap();
        assert!(!h_cov_auto.allowed && h_cov_auto.osc_address == INTERLOCK_HALT_OSC);
        assert!(!h_cov_rem.allowed && h_cov_rem.osc_address == INTERLOCK_HALT_OSC);

        // 1b. Point inside hazard OBB trips MetricZoneClear.
        let mut in_obb = steady_inputs();
        in_obb.metric_points_m.push([0.1, 1.0, 0.5]);
        let h_obb = il.dispatch_cue(CueTriggerSource::SandboxCueRemote, "c3", &in_obb).unwrap();
        assert!(!h_obb.allowed);

        // 2. Rig sync residual >= 0.02 m trips RigSyncSteady.
        let mut drift = steady_inputs();
        drift.fusion_residual_m = Some(0.025);
        drift.residual_history_m = vec![]; // isolate Step 2
        let h_drift = il.dispatch_cue(CueTriggerSource::AutoTimecode, "c4", &drift).unwrap();
        assert!(!h_drift.allowed);

        // 3. Sudden residual spike inside allowed <0.02 m band triggers TemporalGateClear::Held.
        let mut spike = steady_inputs();
        spike.fusion_residual_m = Some(0.018); // < 0.02, but sudden spike over steady ~0.005 baseline
        let h_temp = il.dispatch_cue(CueTriggerSource::SandboxCueRemote, "c5", &spike).unwrap();
        assert!(!h_temp.allowed);
        if let InterlockDecision::Halt { reasons, .. } = &h_temp.decision {
            assert!(reasons.iter().any(|r| r.contains("temporal_gate_clear")));
        } else {
            panic!("expected TemporalGateClear halt");
        }

        let path = il.audit_path().expect("persistent log path");
        let verified_lines = verify_audit_chain(&path).expect("hash-chained audit log must verify");
        assert!(verified_lines >= 12);
        drop(il);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn steady_state_clear_ticks_avoid_per_frame_disk_amplification_v09() {
        let dir = std::env::temp_dir().join(format!("vision_interlock_v09_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut il = SandboxInterlock::new_persistent(Vec::new(), &dir, "interlock_v09", 128).unwrap();
        let steady = steady_inputs();
        for _ in 0..1_000 {
            assert!(matches!(il.evaluate(&steady), InterlockDecision::Clear { .. }));
        }
        // First clear + at most 1 heartbeat (600 ticks) = 2 lines on disk, ring capped at 128.
        assert_eq!(il.recent_clear_ring_len(), CLEAR_RING_CAP);
        let path = il.audit_path().unwrap();
        let clear_lines = verify_audit_chain(&path).unwrap();
        assert!(clear_lines <= 3, "expected <= 3 disk lines for 1000 steady clear ticks, got {clear_lines}");

        // Immediate halt must flush directly to disk.
        let mut bad = steady;
        bad.fusion_residual_m = Some(0.05);
        assert!(matches!(il.evaluate(&bad), InterlockDecision::Halt { .. }));
        let after_halt = verify_audit_chain(&path).unwrap();
        assert_eq!(after_halt, clear_lines + 1);
        drop(il);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn optical_dropout_triggers_sensory_reweight_only_without_hazard_intrusion() {
        let hazards = vec![SandboxHazardObb {
            name: "runway_lift".to_string(),
            min_xyz: [-0.6, 0.0, 2.4],
            max_xyz: [0.6, 2.0, 3.6],
        }];
        let mut il = SandboxInterlock::new_memory(hazards, 32)
            .with_optical_policy(InterlockOpticalPolicy::SensoryReweightSlowdown);
        let mut blinded = steady_inputs();
        blinded.metric_points_m = vec![[3.5, 1.0, 2.5]];
        blinded.active_view_valid_ratios = vec![0.42, 0.35];
        blinded.glare_hole_ratio = 0.60;

        let d = il.dispatch_cue(CueTriggerSource::AutoTimecode, "tactile_walk", &blinded).unwrap();
        assert!(d.allowed);
        match d.decision {
            InterlockDecision::SensoryReweightSlowdown {
                max_speed_mps,
                knee_preflex_deg,
                gpis_tactile_active,
                ..
            } => {
                assert!((max_speed_mps - 0.65).abs() < 1e-4);
                assert!((knee_preflex_deg - 11.0).abs() < 1e-4);
                assert!(gpis_tactile_active);
            }
            other => panic!("expected SensoryReweightSlowdown, got {other:?}"),
        }

        // Hazard OBB intrusion STILL forces immediate Halt even in SensoryReweightSlowdown.
        let mut hazard_blind = blinded;
        hazard_blind.metric_points_m = vec![[0.0, 1.0, 3.0]];
        let d_halt = il.dispatch_cue(CueTriggerSource::AutoTimecode, "tactile_walk", &hazard_blind).unwrap();
        assert!(!d_halt.allowed);
        assert!(matches!(d_halt.decision, InterlockDecision::Halt { .. }));
    }

    #[test]
    fn virtual_interaction_obb_never_triggers_l1_safety_park_halt() {
        let hazards = vec![SandboxHazardObb {
            name: "OBB-Lift-C".to_string(),
            min_xyz: [-1.0, 0.0, 4.0],
            max_xyz: [1.0, 2.0, 5.0],
        }];
        let virtual_zones = vec![VirtualInteractionObb {
            name: "virtual_dancer_grasp".to_string(),
            role: "grasp_ik".to_string(),
            min_xyz: [-0.4, 0.0, 1.2],
            max_xyz: [0.4, 1.8, 2.0],
        }];
        let mut il = SandboxInterlock::new_memory(hazards, 16);
        let mut inp = steady_inputs();
        // Live actor enters VirtualInteractionObb at [0.0, 1.0, 1.5]
        inp.metric_points_m = vec![[0.0, 1.0, 1.5]];
        let contacts = evaluate_virtual_interactions(&virtual_zones, &inp.metric_points_m);
        assert_eq!(contacts.len(), 1);
        assert_eq!(contacts[0].state_label, "ACTOR_IN_VIRTUAL_OBB");
        assert!(
            matches!(il.evaluate(&inp), InterlockDecision::Clear { .. }),
            "virtual character entry must not halt L1SafetyPark"
        );
    }

    #[test]
    fn optical_hysteresis_self_cargo_exclusion_and_decoupled_rider_rig_sync() {
        let mut hyst = OpticalRecoveryHysteresis::default();
        assert!(!hyst.update(false, 0.50, 0.0, 0));
        assert!(hyst.deficit_active);
        // Too soon (< 1,000 ms since recovery started at 500 ms) or fewer than 3 clean >= 0.90 ticks -> still held.
        assert!(!hyst.update(true, 0.92, 0.0, 500));
        assert!(!hyst.update(true, 0.92, 0.0, 1_100));
        assert!(!hyst.update(true, 0.92, 0.0, 1_450));
        assert!(hyst.update(true, 0.92, 0.0, 1_500));

        assert!((LockdownSpeedCap::compute(1.5, 0.11, true) - 0.73425).abs() < 1e-3);

        let self_cargo = SandboxHazardObb {
            name: "fork_cargo".into(),
            min_xyz: [-0.2, 0.0, 0.2],
            max_xyz: [0.2, 0.8, 0.6],
        };
        let filtered = filter_self_cargo_points(&[[0.0, 0.4, 0.4], [1.5, 0.4, 0.4]], Some(&self_cargo));
        assert_eq!(filtered, vec![[1.5, 0.4, 0.4]]);

        let mut monitor = RigSyncSteadyMonitor::default();
        assert_eq!(monitor.evaluate(0.010, 1.5, RiderInterlockState::Mounted), RigSyncVerdict::RigidClear);
        assert_eq!(monitor.evaluate(0.021, 1.5, RiderInterlockState::Mounted), RigSyncVerdict::RigidFault);
        assert_eq!(monitor.evaluate(0.080, 1.5, RiderInterlockState::Dismounted), RigSyncVerdict::DecoupledEgoExo);

        // End-to-end wiring inside SandboxInterlock::evaluate_at_ms
        let mut wired_il = SandboxInterlock::new_memory(
            vec![SandboxHazardObb {
                name: "stage_pit".into(),
                min_xyz: [-1.0, 0.0, 4.0],
                max_xyz: [1.0, 2.0, 5.0],
            }],
            16,
        )
        .with_optical_policy(InterlockOpticalPolicy::SensoryReweightSlowdown);
        wired_il.self_cargo_obb = Some(self_cargo);
        wired_il.virtual_zones = vec![VirtualInteractionObb {
            name: "actor_zone".into(),
            role: "grasp_ik".into(),
            min_xyz: [1.0, 0.0, 0.0],
            max_xyz: [2.0, 1.0, 1.0],
        }];
        let mut inp_e2e = steady_inputs();
        inp_e2e.active_view_valid_ratios = vec![0.40, 0.45];
        inp_e2e.metric_points_m = vec![[0.0, 0.4, 0.4], [1.5, 0.5, 0.5]];
        assert!(matches!(wired_il.evaluate_at_ms(&inp_e2e, 0), InterlockDecision::SensoryReweightSlowdown { .. }));
        assert_eq!(wired_il.last_virtual_contacts.len(), 1);
        inp_e2e.active_view_valid_ratios = vec![0.95, 0.94];
        // Still held in slowdown until >= 1000 ms & >= 3 clean ticks
        assert!(matches!(wired_il.evaluate_at_ms(&inp_e2e, 500), InterlockDecision::SensoryReweightSlowdown { .. }));
        assert!(matches!(wired_il.evaluate_at_ms(&inp_e2e, 900), InterlockDecision::SensoryReweightSlowdown { .. }));
        assert!(matches!(wired_il.evaluate_at_ms(&inp_e2e, 1_600), InterlockDecision::Clear { .. }));
    }

    #[test]
    fn pallet_loto_transitions_join_the_interlock_audit_chain() {
        use sandbox_world::site::{PalletAuditEntry, PalletBayState};

        let dir = std::env::temp_dir().join(format!("vision_pallet_loto_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut il = SandboxInterlock::new_persistent(Vec::new(), &dir, "pallet_loto", 32).unwrap();
        il.record_pallet_loto(&PalletAuditEntry {
            seq: 0,
            at_s: 1.0,
            pallet: 1,
            from: Some(PalletBayState::Empty),
            to: PalletBayState::ReservedByPicker(7),
        });
        il.record_pallet_loto(&PalletAuditEntry {
            seq: 1,
            at_s: 2.0,
            pallet: 1,
            from: Some(PalletBayState::ReservedByPicker(7)),
            to: PalletBayState::LoadingLocked,
        });
        let path = il.audit_path().expect("persistent audit path");
        assert_eq!(verify_audit_chain(&path).unwrap(), 2, "both LOTO entries must verify in the hash chain");
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("pallet_loto_transition") && text.contains("\"pallet\":1"), "{text}");
    }
}

/// Asymmetric optical recovery hysteresis: immediate deficit entry, recovery only after
/// `>= 1,000 ms` AND `>= 3` consecutive clean ticks (`valid_ratio >= 0.90`, `glare <= 0.25`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OpticalRecoveryHysteresis {
    pub deficit_active: bool,
    pub recovery_start_ms: Option<u64>,
    pub consecutive_clean_ticks: u32,
}

impl OpticalRecoveryHysteresis {
    pub fn update(&mut self, all_views_valid: bool, min_valid_ratio: f32, glare_hole_ratio: f32, now_ms: u64) -> bool {
        let clean = all_views_valid
            && min_valid_ratio.is_finite()
            && min_valid_ratio >= 0.90
            && glare_hole_ratio.is_finite()
            && glare_hole_ratio <= 0.25;
        if !clean {
            self.deficit_active = true;
            self.recovery_start_ms = None;
            self.consecutive_clean_ticks = 0;
            return false;
        }
        if !self.deficit_active {
            return true;
        }
        let start = *self.recovery_start_ms.get_or_insert(now_ms);
        self.consecutive_clean_ticks = self.consecutive_clean_ticks.saturating_add(1);
        if now_ms.saturating_sub(start) >= 1_000 && self.consecutive_clean_ticks >= 3 {
            self.deficit_active = false;
            self.recovery_start_ms = None;
            self.consecutive_clean_ticks = 0;
            true
        } else {
            false
        }
    }
}

pub struct LockdownSpeedCap;

impl LockdownSpeedCap {
    pub fn compute(base_max_mps: f32, slip_ratio: f32, active: bool) -> f32 {
        let slip_scale = (1.0 - slip_ratio.clamp(0.0, 0.5)).max(0.5);
        if active {
            (base_max_mps.max(0.0) * 0.55 * slip_scale).min(0.85)
        } else {
            base_max_mps.max(0.0) * slip_scale
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiderInterlockState {
    Mounted,
    Handover,
    Dismounted,
}

/// Excludes points belonging to the robot's own carried cargo OBB from `MetricZoneClear` hazard checks.
pub fn filter_self_cargo_points(
    metric_points_m: &[[f32; 3]],
    self_cargo_obb: Option<&SandboxHazardObb>,
) -> Vec<[f32; 3]> {
    let Some(cargo) = self_cargo_obb else {
        return metric_points_m.to_vec();
    };
    metric_points_m
        .iter()
        .copied()
        .filter(|&p| !cargo.contains(p))
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RigSyncVerdict {
    RigidClear,
    DecoupledEgoExo,
    RigidFault,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RigSyncSteadyMonitor {
    jitter_history_ms: VecDeque<f32>,
}

impl RigSyncSteadyMonitor {
    /// Enforces `< 0.02 m` rigid XR fusion residual + `<= 2.0 ms` 4-frame MA jitter when mounted,
    /// switching cleanly to `DecoupledEgoExo` when the forklift rider is dismounted on foot.
    pub fn evaluate(
        &mut self,
        fusion_residual_m: f64,
        frame_jitter_ms: f32,
        rider_state: RiderInterlockState,
    ) -> RigSyncVerdict {
        if rider_state == RiderInterlockState::Dismounted {
            return RigSyncVerdict::DecoupledEgoExo;
        }
        if self.jitter_history_ms.len() >= 4 {
            self.jitter_history_ms.pop_front();
        }
        self.jitter_history_ms.push_back(frame_jitter_ms.max(0.0));
        let avg_jitter_ms = self.jitter_history_ms.iter().sum::<f32>()
            / self.jitter_history_ms.len().max(1) as f32;
        if fusion_residual_m.is_finite()
            && fusion_residual_m < MAX_FUSION_RESIDUAL_M
            && avg_jitter_ms <= 2.0
        {
            RigSyncVerdict::RigidClear
        } else {
            RigSyncVerdict::RigidFault
        }
    }
}

/// Evaluates non-halting live-actor contacts inside `VirtualInteractionObb` zones.
pub fn evaluate_virtual_interactions(
    zones: &[VirtualInteractionObb],
    points_m: &[[f32; 3]],
) -> Vec<VirtualInteractionContact> {
    zones
        .iter()
        .filter_map(|z| {
            let count = points_m.iter().filter(|&&p| z.contains(p)).count();
            if count > 0 {
                Some(VirtualInteractionContact {
                    zone_name: z.name.clone(),
                    role: z.role.clone(),
                    point_count: count,
                    state_label: "ACTOR_IN_VIRTUAL_OBB".to_string(),
                })
            } else {
                None
            }
        })
        .collect()
}
