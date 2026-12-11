//! Dual-tier spatio-temporal PD-Verdict ledger, Dynamic CN-09 stall/yield exemption budget,
//! and wrist-macro optical read standoff planner.

use std::collections::BTreeMap;

use lv_spatial::rof::{classify_dynamic_flow, foreground_rof_decay, ROF_OCCLUDE_HALF_LIFE_MS};
use sandbox_core::rig::SensorOptics;
use serde::{Deserialize, Serialize};

pub const STATIC_HALF_LIFE_MS: f32 = 15_000.0;
pub const DYNAMIC_ROF_HALF_LIFE_MS: f32 = ROF_OCCLUDE_HALF_LIFE_MS;
pub const QUARANTINE_THRESHOLD: f32 = -0.35;
pub const MAX_POST_CLEAR_REHAB_S: f32 = 0.150;

pub const CN09_TRAFFIC_YIELD_MAX_MS: u64 = 20_000;
pub const CN09_DYNAMIC_OCCLUDER_MAX_MS: u64 = 4_000;
pub const CN09_BRAKE_SETTLE_MAX_MS: u64 = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerdictTier {
    Tier1Static,
    Tier2DynamicRof,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct VerdictLedgerEntry {
    pub cell_key: (i32, i32, u8),
    pub tier: VerdictTier,
    pub score: f32,
    pub depth_m: f32,
    pub a1_physical_veto: bool,
    pub foreground_rof_mps: f32,
    pub last_occluded_ms: u64,
    pub cleared_at_ms: Option<u64>,
    pub rehab_latency_s: f32,
}

impl VerdictLedgerEntry {
    pub fn is_quarantined(&self) -> bool {
        self.a1_physical_veto || self.score <= QUARANTINE_THRESHOLD
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PdVerdictLedger {
    entries: BTreeMap<(i32, i32, u8), VerdictLedgerEntry>,
}

impl PdVerdictLedger {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn record_occlusion(
        &mut self,
        cell_key: (i32, i32, u8),
        depth_m: f32,
        flow_speed_mps: f32,
        a1_physical_veto: bool,
        now_ms: u64,
    ) {
        let tier = if classify_dynamic_flow(flow_speed_mps) && !a1_physical_veto {
            VerdictTier::Tier2DynamicRof
        } else {
            VerdictTier::Tier1Static
        };
        let score = if a1_physical_veto { -1.0 } else { -0.80 };
        self.entries.insert(
            cell_key,
            VerdictLedgerEntry {
                cell_key,
                tier,
                score,
                depth_m: depth_m.max(0.05),
                a1_physical_veto,
                foreground_rof_mps: flow_speed_mps.abs(),
                last_occluded_ms: now_ms,
                cleared_at_ms: None,
                rehab_latency_s: 0.0,
            },
        );
    }

    /// Updates quarantine weights with dual-tier half-lives (`15,000 ms` static vs `1,200 ms` dynamic ROF)
    /// and immediately clears Tier-2 entries when ray-through visibility sees behind `entry.depth_m`.
    /// Non-decaying A1 physical vetoes persist until `clear_static_veto`.
    pub fn step_ray_and_decay(
        &mut self,
        cell_key: (i32, i32, u8),
        observed_ray_depth_m: Option<f32>,
        foreground_flow_mps: f32,
        dt_ms: u64,
        now_ms: u64,
    ) -> Option<VerdictLedgerEntry> {
        let entry = self.entries.get_mut(&cell_key)?;
        if entry.a1_physical_veto {
            return Some(*entry);
        }
        let fg_active = classify_dynamic_flow(foreground_flow_mps);
        entry.foreground_rof_mps = foreground_flow_mps.abs();

        if entry.tier == VerdictTier::Tier2DynamicRof {
            if let Some(z_ray) = observed_ray_depth_m {
                if z_ray.is_finite() && z_ray > entry.depth_m + 0.08 && !fg_active {
                    let clr_ms = entry.cleared_at_ms.get_or_insert(now_ms);
                    entry.score = 0.0;
                    entry.rehab_latency_s =
                        ((now_ms.saturating_sub(*clr_ms)) as f32 * 0.001).min(MAX_POST_CLEAR_REHAB_S);
                    return Some(*entry);
                }
            }
            if fg_active {
                entry.score = -foreground_rof_decay(entry.score.abs(), dt_ms as f32, true);
                entry.last_occluded_ms = now_ms;
            } else {
                let mag = foreground_rof_decay(entry.score.abs(), dt_ms as f32, false);
                entry.score = -mag;
                if entry.score > QUARANTINE_THRESHOLD {
                    let clr_ms = entry.cleared_at_ms.get_or_insert(now_ms);
                    entry.rehab_latency_s =
                        ((now_ms.saturating_sub(*clr_ms)) as f32 * 0.001).min(MAX_POST_CLEAR_REHAB_S);
                }
            }
        } else {
            let lambda = (2.0f32).ln() / STATIC_HALF_LIFE_MS;
            let mag = entry.score.abs() * (-lambda * dt_ms as f32).exp();
            entry.score = -mag;
        }
        Some(*entry)
    }

    pub fn clear_static_veto(&mut self, cell_key: (i32, i32, u8)) {
        self.entries.remove(&cell_key);
    }

    pub fn is_quarantined(&self, cell_key: (i32, i32, u8)) -> bool {
        self.entries.get(&cell_key).is_some_and(VerdictLedgerEntry::is_quarantined)
    }
}

/// Dynamic CN-09 stall/yield exemption budget preventing false starvation deductions during valid yields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cn09ExemptionBudget {
    pub traffic_yield_ms: u64,
    pub dynamic_occluder_ms: u64,
    pub brake_settle_ms: u64,
}

impl Cn09ExemptionBudget {
    pub fn within_budget(&self) -> bool {
        self.traffic_yield_ms <= CN09_TRAFFIC_YIELD_MAX_MS
            && self.dynamic_occluder_ms <= CN09_DYNAMIC_OCCLUDER_MAX_MS
            && self.brake_settle_ms <= CN09_BRAKE_SETTLE_MAX_MS
    }

    pub fn net_overrun_ms(&self, raw_wait_ms: u64) -> u64 {
        let exempt = self
            .traffic_yield_ms
            .min(CN09_TRAFFIC_YIELD_MAX_MS)
            .saturating_add(self.dynamic_occluder_ms.min(CN09_DYNAMIC_OCCLUDER_MAX_MS))
            .saturating_add(self.brake_settle_ms.min(CN09_BRAKE_SETTLE_MAX_MS));
        raw_wait_ms.saturating_sub(exempt)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpticalReadPlan {
    pub sensor_name: &'static str,
    pub use_wrist_macro: bool,
    pub target_standoff_m: f32,
    pub achieved_px_per_mm: f32,
    pub reachable: bool,
}

/// Computes optical standoff `z = f_px / (req_px_per_mm * 1000)` and selects `fallback_wrist`
/// (e.g. `SensorOptics::wrist_macro_stereo()`, `min_depth_m = 0.070 m`) when the head camera
/// falls into its minimum depth blindzone or fails density.
pub fn plan_optical_read_distance_m(
    primary: &SensorOptics,
    req_px_per_mm: f32,
    fallback_wrist: Option<&SensorOptics>,
) -> OpticalReadPlan {
    let req = req_px_per_mm.max(0.25);
    let eval_cam = |cam: &SensorOptics| -> (f32, bool, f32) {
        let z_ideal = (cam.f_px / (req * 1000.0)).max(0.01);
        let z_clamped = z_ideal.clamp(cam.min_depth_m, cam.max_depth_m);
        let achieved = cam.f_px / (z_clamped * 1000.0);
        let ok = z_ideal >= cam.min_depth_m && achieved >= req - 1e-3;
        (z_clamped, ok, achieved)
    };
    let (z_p, ok_p, px_p) = eval_cam(primary);
    if ok_p {
        return OpticalReadPlan {
            sensor_name: primary.name,
            use_wrist_macro: primary.is_wrist_macro,
            target_standoff_m: z_p,
            achieved_px_per_mm: px_p,
            reachable: true,
        };
    }
    if let Some(wrist) = fallback_wrist {
        let (z_w, ok_w, px_w) = eval_cam(wrist);
        if ok_w {
            return OpticalReadPlan {
                sensor_name: wrist.name,
                use_wrist_macro: true,
                target_standoff_m: z_w,
                achieved_px_per_mm: px_w,
                reachable: true,
            };
        }
    }
    OpticalReadPlan {
        sensor_name: primary.name,
        use_wrist_macro: false,
        target_standoff_m: z_p,
        achieved_px_per_mm: px_p,
        reachable: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dual_tier_ledger_clears_dynamic_occluder_under_150ms_and_keeps_a1_veto() {
        let mut ledger = PdVerdictLedger::new();
        let dyn_cell = (3, 4, 1);
        let static_cell = (9, 2, 0);

        ledger.record_occlusion(dyn_cell, 1.8, 0.85, false, 100);
        assert!(ledger.is_quarantined(dyn_cell));
        // Still actively foreground-occluded -> quarantine stays active.
        let held = ledger.step_ray_and_decay(dyn_cell, Some(1.6), 0.85, 125, 225).unwrap();
        assert!(held.is_quarantined());

        // Ray passes cleanly through to Z=2.6m > 1.8m with foreground cleared -> immediate release.
        let cleared = ledger.step_ray_and_decay(dyn_cell, Some(2.6), 0.0, 50, 275).unwrap();
        assert!(!cleared.is_quarantined());
        assert!(cleared.rehab_latency_s <= MAX_POST_CLEAR_REHAB_S);

        // Static A1 physical veto never decays passively.
        ledger.record_occlusion(static_cell, 1.1, 0.0, true, 0);
        let stuck = ledger.step_ray_and_decay(static_cell, Some(3.0), 0.0, 60_000, 60_000).unwrap();
        assert!(stuck.is_quarantined());
    }

    #[test]
    fn cn09_exemptions_and_wrist_macro_fallback_work() {
        let cn = Cn09ExemptionBudget {
            traffic_yield_ms: 2_200,
            dynamic_occluder_ms: 500,
            brake_settle_ms: 150,
        };
        assert!(cn.within_budget());
        assert_eq!(cn.net_overrun_ms(2_800), 0);

        // Wide-global head camera at 5.5 px/mm requires z = 640 / 5500 = 0.116m < min_depth 0.52m -> falls back to wrist macro!
        let plan = plan_optical_read_distance_m(
            &SensorOptics::stereo_rgbd_wide_global(),
            5.5,
            Some(&SensorOptics::wrist_macro_stereo()),
        );
        assert!(plan.reachable && plan.use_wrist_macro);
        assert!(plan.target_standoff_m >= 0.070 && plan.achieved_px_per_mm >= 5.5 - 1e-3);
    }
}
