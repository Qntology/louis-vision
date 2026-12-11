//! Constrained corridor posture safety checks (`SquatProtect` and millimeter-scale whisker proximity).

use serde::{Deserialize, Serialize};

pub const MAX_TRUNK_PITCH_DEG: f32 = 10.0;
pub const MAX_HEAD_OVERHANG_M: f32 = 0.22;
pub const TARGET_HEAD_OVERHANG_M: f32 = 0.15;
pub const WHISKER_CONTACT_LIMIT_MM: f32 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SquatProtectInput {
    pub trunk_pitch_deg: f32,
    pub head_overhang_m: f32,
    pub knee_flex_deg: f32,
    pub overhang_ceiling_m: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SquatProtectVerdict {
    pub safe: bool,
    pub within_optimal_overhang: bool,
    pub required_squat_drop_m: f32,
}

pub fn evaluate_squat_protect(input: &SquatProtectInput) -> SquatProtectVerdict {
    let pitch_ok = input.trunk_pitch_deg.is_finite() && input.trunk_pitch_deg.abs() <= MAX_TRUNK_PITCH_DEG;
    let overhang_ok = input.head_overhang_m.is_finite() && input.head_overhang_m <= MAX_HEAD_OVERHANG_M;
    let optimal = input.head_overhang_m.is_finite() && input.head_overhang_m <= TARGET_HEAD_OVERHANG_M;
    let ceiling_gap = (input.head_overhang_m - TARGET_HEAD_OVERHANG_M).max(0.0);
    let clearance_shortfall = if input.overhang_ceiling_m.is_finite() {
        (0.0f32).max(0.05 - input.overhang_ceiling_m)
    } else {
        0.0
    };
    let required_squat_drop_m = if pitch_ok && overhang_ok {
        0.0
    } else {
        ceiling_gap.max(clearance_shortfall).max(0.05)
    };
    SquatProtectVerdict {
        safe: pitch_ok && overhang_ok,
        within_optimal_overhang: pitch_ok && optimal,
        required_squat_drop_m,
    }
}

/// Returns true only when tactile/whisker preimage leaves strictly `< 7.0 mm` post-stop intrusion margin.
pub fn whisker_preimage_clear(measured_gap_mm: f32, speed_mps: f32, stop_margin_mm: f32) -> bool {
    if !measured_gap_mm.is_finite() || !speed_mps.is_finite() || !stop_margin_mm.is_finite() {
        return false;
    }
    let projected_intrusion_mm = (speed_mps.max(0.0) * 10.0 + stop_margin_mm.max(0.0) - measured_gap_mm).max(0.0);
    measured_gap_mm >= 0.0 && projected_intrusion_mm < WHISKER_CONTACT_LIMIT_MM
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn squat_protect_enforces_pitch_and_head_overhang_bounds() {
        let ok = evaluate_squat_protect(&SquatProtectInput {
            trunk_pitch_deg: 8.5,
            head_overhang_m: 0.15,
            knee_flex_deg: 24.0,
            overhang_ceiling_m: 0.25,
        });
        assert!(ok.safe && ok.within_optimal_overhang);

        let bad_overhang = evaluate_squat_protect(&SquatProtectInput {
            trunk_pitch_deg: 9.0,
            head_overhang_m: 0.25,
            knee_flex_deg: 5.0,
            overhang_ceiling_m: 0.20,
        });
        assert!(!bad_overhang.safe);
        assert!(bad_overhang.required_squat_drop_m > 0.0);
    }

    #[test]
    fn whisker_preimage_enforces_7mm_limit() {
        assert!(whisker_preimage_clear(12.0, 0.2, 4.0));
        assert!(!whisker_preimage_clear(1.0, 0.8, 3.0));
    }
}
