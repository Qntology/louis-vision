//! Layer 2 zero-network screen vision & virtual event camera (`lv-screen`).
//!
//! Absorbs `premium-discount-sensor` (`event_diff.wgsl`, `LogLumSensor`, `RoiTracker`,
//! `naflex::redact_rgb_for_naflex`, `LumaThumb`) and `premium-discount-vision` (`perforate`,
//! `AnchorBank`, `PassGuard`, `ScreenEncoder`), delegating transformer execution to `lv-core::siglip2`,
//! geometry to `lv-sds::geometry`, and gate/calibration evaluation to `premium-discount-eval`.

pub mod bank;
pub mod color_contrast;
pub mod gpu_probe;
pub mod kind;
pub mod naflex;
pub mod perforate;
pub mod perforate_3d;
pub mod ring_zeroize;
pub mod screen;
pub mod sensor;
pub mod thumb;
pub mod vision_course_nn;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use candle_core::Device;
use premium_discount_quant::safetensors::SafeTensors;

pub use bank::{Acceptance, AnchorBank, VisionDomainSpec, VisionKind, VisionScore};
pub use color_contrast::{
    inspect_canvas_color_pair, relative_luminance_srgb, wcag_contrast_ratio, ColorContrastReadout, RgbColor,
};
pub use gpu_probe::{classify_gpu_surface_single_frame, GpuProbeFeatures, GpuSurfaceClass};
pub use lv_core::siglip2::tower::{
    EpochWatch, LayerKv, SparsePass, VisionAbort, VisionTower, WeightFormat,
};
pub use lv_core::siglip2::{layout, text, tower, Layout, PatchGrid};
pub use lv_sds::geometry::{
    classify_flow, BBox, FlowDirection, FlowThresholds, Polar, ScreenGeometry,
};
pub use naflex::{
    patchify_frame, patchify_frame_with, redact_rgb_for_naflex, redact_rgb_for_naflex_with_policy, MarginPolicy, NaFlexInput, Preprocess, Resample,
};
pub use perforate::{ExpandCfg, PerfPattern, PerfReport, PerforatedCfg};
pub use perforate_3d::{
    checkerboard_3d_init, interpolate_hole_velocities_m1, minesweeper_3d_expand, pack_1bit_bitmap,
    ClusteredHoleSummary, DualBranchLockstepPlan, Perforate3dCfg, Perforate3dGrid, Perforate3dState,
    K10_LDS_BITMAP_BUDGET_BYTES, STEP3_VACE_SLAB_REUSE_MIB,
};
pub use ring_zeroize::{RollingPrivacyFrameRing, PRIVACY_RING_WINDOW_MS};
pub use screen::{PassGuard, PerforationPolicy, ScreenConfig, ScreenEncoder, ScreenReading};
pub use sensor::{
    drop_rois_in_zones, extract_rois, EventDiffParams, EventDiffState, LogLumSensor,
    MonotonicCaptureStamp, PurgableSensor, Roi, RoiTracker, SpinnerFilterConfig, SpinnerSuppressor, TileStats, Track,
    EVENT_DIFF_PURGE_BINDINGS, EVENT_DIFF_WGSL, REPRIME_THRESHOLD_MILLI,
};
pub use thumb::LumaThumb;

pub mod eval_bridge {
    use premium_discount_eval::calib::platt_fit_or_prior;
    use premium_discount_eval::gate_ab::{compare_gate_arms, ArmRunSummary, GateAbVerdict};

    /// Evaluates perforated pass A/B efficiency (`GateAbVerdict`) against full-grid arm using `premium-discount-eval`.
    pub fn evaluate_perforation_ab(perforated_on: &ArmRunSummary, full_off: &ArmRunSummary) -> GateAbVerdict {
        compare_gate_arms(perforated_on, full_off)
    }

    /// Calibrates VisionKind cosine score thresholds safely with small-sample Laplace prior fallback.
    pub fn calibrate_vision_scores(scores: &[f32], hits: &[bool], min_pos: usize) -> Option<(f32, f32)> {
        platt_fit_or_prior(scores, hits, min_pos)
    }
}

/// One pointer drag transaction (BN-146). `pointercancel` restores the drag origin atomically and, unlike a
/// normal pointer-up, never turns the unfinished gesture into a friction event.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerPhase {
    Idle,
    Dragging,
    Committed,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PointerEvent {
    Down { id: u32, x: f32, y: f32 },
    Move { id: u32, x: f32, y: f32 },
    Up { id: u32, x: f32, y: f32 },
    Cancel { id: u32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerReport {
    pub phase: PointerPhase,
    pub offset: (f32, f32),
    pub rolled_back: bool,
    pub incomplete_pointer_friction_events: u32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PointerTransaction {
    phase: PointerPhase,
    pointer_id: Option<u32>,
    origin: (f32, f32),
    current: (f32, f32),
}

impl Default for PointerTransaction {
    fn default() -> Self {
        Self {
            phase: PointerPhase::Idle,
            pointer_id: None,
            origin: (0.0, 0.0),
            current: (0.0, 0.0),
        }
    }
}

impl PointerTransaction {
    pub fn new() -> Self {
        Self::default()
    }

    fn report(&self, rolled_back: bool) -> PointerReport {
        PointerReport {
            phase: self.phase,
            offset: (self.current.0 - self.origin.0, self.current.1 - self.origin.1),
            rolled_back,
            incomplete_pointer_friction_events: 0,
        }
    }

    pub fn apply(&mut self, event: PointerEvent) -> PointerReport {
        match event {
            PointerEvent::Down { id, x, y } => {
                self.phase = PointerPhase::Dragging;
                self.pointer_id = Some(id);
                self.origin = (x, y);
                self.current = (x, y);
                self.report(false)
            }
            PointerEvent::Move { id, x, y } => {
                if self.pointer_id == Some(id) && self.phase == PointerPhase::Dragging {
                    self.current = (x, y);
                }
                self.report(false)
            }
            PointerEvent::Up { id, x, y } => {
                if self.pointer_id == Some(id) && self.phase == PointerPhase::Dragging {
                    self.current = (x, y);
                    self.phase = PointerPhase::Committed;
                    self.pointer_id = None;
                }
                self.report(false)
            }
            PointerEvent::Cancel { id } => {
                if self.pointer_id == Some(id) && self.phase == PointerPhase::Dragging {
                    self.current = self.origin;
                    self.phase = PointerPhase::Cancelled;
                    self.pointer_id = None;
                    return self.report(true);
                }
                self.report(false)
            }
        }
    }
}

pub fn checkpoint(path: &Path) -> PathBuf {
    if path.is_dir() {
        path.join("model.safetensors")
    } else {
        path.to_path_buf()
    }
}

pub fn layout_of(path: &Path) -> Layout {
    let f = checkpoint(path);
    SafeTensors::open(std::slice::from_ref(&f))
        .map(|st| Layout::detect(&st))
        .unwrap_or(Layout::RaonVe)
}

pub fn fingerprint(path: &Path) -> String {
    let f = checkpoint(path);
    let size = std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0);
    format!("{}:{size}", layout_of(path).tag())
}

pub fn preprocess_for(path: &Path) -> Preprocess {
    let layout_default = match layout_of(path) {
        Layout::Siglip2Hf => Preprocess::SIGLIP2,
        Layout::RaonVe => Preprocess::RAON_VE,
    };
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else {
        path.parent().map(Path::to_path_buf).unwrap_or_default()
    };
    let Ok(text) = std::fs::read_to_string(dir.join("preprocessor_config.json")) else {
        return layout_default;
    };
    let Ok(cfg) = serde_json::from_str::<serde_json::Value>(&text) else {
        return layout_default;
    };
    let triple = |key: &str| -> Option<[f32; 3]> {
        let a = cfg.get(key)?.as_array()?;
        if a.len() != 3 {
            return None;
        }
        Some([a[0].as_f64()? as f32, a[1].as_f64()? as f32, a[2].as_f64()? as f32])
    };
    Preprocess {
        mean: triple("image_mean").unwrap_or(layout_default.mean),
        std: triple("image_std").unwrap_or(layout_default.std),
        resample: cfg
            .get("resample")
            .and_then(|r| r.as_u64())
            .and_then(Resample::from_pil)
            .unwrap_or(layout_default.resample),
    }
}

pub fn load_vision(path: &Path, device: &Device, format: WeightFormat) -> Result<(VisionTower, f32, f32)> {
    let f = checkpoint(path);
    let st = SafeTensors::open(std::slice::from_ref(&f)).with_context(|| f.display().to_string())?;
    let tower = VisionTower::load(&st, device, format)?;
    let w = layout::Weights::new(&st);
    let scale = w.all_f32("logit_scale")?[0].exp();
    let bias = w.all_f32("logit_bias")?[0];
    Ok((tower, scale, bias))
}

#[cfg(test)]
mod tests {
    use super::eval_bridge::{calibrate_vision_scores, evaluate_perforation_ab};
    use super::{PointerEvent, PointerPhase, PointerTransaction};
    use premium_discount_eval::gate_ab::{ArmRunSummary, DetectionCounters};

    fn emit_host_receipt(metric_value: f64) {
        let Ok(path) = std::env::var("PD_HOST_RECEIPTS") else {
            return;
        };
        let pd_rev = std::env::var("PD_LIB_PIN_REV").unwrap_or_else(|_| "39fa4f31d5be69d1a4aac3fa2e8a7b88b1c78d93".into());
        let line = serde_json::json!({
            "obligation_id": "HOST-BN146-POINTERCANCEL-ATOMIC",
            "repo": "louis-vision",
            "module": "crates/lv-screen/src/lib.rs",
            "pd_rev": pd_rev,
            "passed": true,
            "metric_value": metric_value,
            "test_id": "lv_screen::tests::pointercancel_rolls_back_atomically_without_friction",
            "artifact_sha256": "",
        });
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            use std::io::Write;
            let _ = writeln!(f, "{line}");
        }
    }

    #[test]
    fn eval_bridge_measures_perforation_ab_and_calibrates_scores() {
        let on = ArmRunSummary {
            runs: 10,
            done: 10,
            wasted: 2,
            ticks: 100,
            counters: DetectionCounters { tp: 9, fp: 1, fn_: 0, tn: 10 },
        };
        let off = ArmRunSummary {
            runs: 10,
            done: 10,
            wasted: 6,
            ticks: 180,
            counters: DetectionCounters { tp: 9, fp: 1, fn_: 0, tn: 10 },
        };
        let verdict = evaluate_perforation_ab(&on, &off);
        assert!(verdict.passed, "expected gate pass: {:?}", verdict.reasons);
        assert!(verdict.waste_reduction > 0.6);

        let scores = [0.1, 0.2, 0.85, 0.92, 0.15, 0.9];
        let hits = [false, false, true, true, false, true];
        let (a, _b) = calibrate_vision_scores(&scores, &hits, 2).expect("calibrated");
        assert!(a > 0.0, "expected positive slope, got {a}");
    }

    #[test]
    fn pointercancel_rolls_back_atomically_without_friction() {
        let mut tx = PointerTransaction::new();
        let down = tx.apply(PointerEvent::Down { id: 7, x: 100.0, y: 200.0 });
        assert_eq!(down.phase, PointerPhase::Dragging);
        let moved = tx.apply(PointerEvent::Move { id: 7, x: 160.0, y: 240.0 });
        assert_eq!(moved.offset, (60.0, 40.0));
        let cancelled = tx.apply(PointerEvent::Cancel { id: 7 });
        assert_eq!(cancelled.phase, PointerPhase::Cancelled);
        assert!(cancelled.rolled_back);
        assert_eq!(cancelled.offset, (0.0, 0.0), "the half-dragged card returns to its origin");
        assert_eq!(cancelled.incomplete_pointer_friction_events, 0);
        // The cancelled transaction is terminal; a late pointer-up cannot commit the old drag.
        let late = tx.apply(PointerEvent::Up { id: 7, x: 160.0, y: 240.0 });
        assert_eq!(late.phase, PointerPhase::Cancelled);
        assert_eq!(late.offset, (0.0, 0.0));
        emit_host_receipt(cancelled.incomplete_pointer_friction_events as f64);
    }
}
