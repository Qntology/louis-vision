//! Region-of-Flow (ROF) pure motion classifier and half-life decay helper for dynamic occluders.

use serde::{Deserialize, Serialize};

pub const ROF_DYNAMIC_THRESHOLD_MPS: f32 = 0.15;
pub const ROF_OCCLUDE_HALF_LIFE_MS: f32 = 1_200.0;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RofSample {
    pub flow_speed_mps: f32,
    pub depth_m: f32,
    pub dt_ms: f32,
}

/// Returns true when observed optical flow velocity indicates a dynamically moving foreground actor/robot.
pub fn classify_dynamic_flow(speed_mps: f32) -> bool {
    speed_mps.is_finite() && speed_mps.abs() >= ROF_DYNAMIC_THRESHOLD_MPS
}

/// Holds quarantine weight while an active foreground dynamic ROF (`>= 0.15 m/s`) occludes the ray;
/// otherwise decays exponentially with `ROF_OCCLUDE_HALF_LIFE_MS = 1200 ms`.
pub fn foreground_rof_decay(weight: f32, elapsed_ms: f32, foreground_dynamic_active: bool) -> f32 {
    if !weight.is_finite() || !elapsed_ms.is_finite() || weight <= 0.0 {
        return 0.0;
    }
    if foreground_dynamic_active || elapsed_ms <= 0.0 {
        return weight;
    }
    let lambda = (2.0f32).ln() / ROF_OCCLUDE_HALF_LIFE_MS;
    weight * (-lambda * elapsed_ms).exp()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rof_classifies_dynamic_threshold_and_decays_half_life() {
        assert!(!classify_dynamic_flow(0.05));
        assert!(classify_dynamic_flow(0.15));
        assert_eq!(foreground_rof_decay(1.0, 600.0, true), 1.0);
        let half = foreground_rof_decay(1.0, ROF_OCCLUDE_HALF_LIFE_MS, false);
        assert!((half - 0.5).abs() < 1e-4);
    }
}
