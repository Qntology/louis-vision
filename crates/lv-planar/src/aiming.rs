//! Staged non-visual aiming derived from successive readability verdicts, and the read admission it mints.
//!
//! The readability gate (`crate::gate::evaluate_readability`) is a single-frame function. This module keeps
//! the short history the gate cannot: while a surface is unreadable it emits staged guidance events
//! (an optional hearing-aid wake pre-pad, a continuous coarse tempo cue, then an on-demand hand-relative
//! prompt), and once the surface stays readable for the hold window it freezes the sharpest frame and mints
//! a `VlmReadAdmission` that no other code can forge. No admission is ever minted while the gate blocks the frame.

use crate::gate::{evaluate_readability, ApproachForRead, ReadabilityBlockReason, ReadabilityGateCfg, ReadabilityVerdict};
use lv_spatial::camera::{wrap_angle, Intrinsics, Pose};
use lv_spatial::planar::PlanarPatch3D;
use serde::{Deserialize, Serialize};
use smallvec::SmallVec;

/// Timing for the staged aiming loop.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct AimingCfg {
    /// Pre-pad inserted after a hearing-aid wake is detected, before the next audio this tracker emits:
    /// a guidance cue, or the read announced by `ReadyForSingleRead`.
    pub wake_pre_pad_ms: u16,
    /// How long successive readable verdicts must hold before the sharpest frame is frozen.
    pub freeze_hold_ms: u32,
}

impl Default for AimingCfg {
    fn default() -> Self {
        Self {
            wake_pre_pad_ms: 650,
            freeze_hold_ms: 350,
        }
    }
}

/// Staged aiming events. Rendering (tone, pan, speech text, vibration) is left to the caller.
///
/// Hand frame: the device axes from `Intrinsics::camera_axes` are taken as the hand frame, which is
/// right for a hand-held phone. Other mounts need their own transform (not defined here).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum ActiveAimingEvent {
    /// Pre-pad after a detected hearing-aid wake, placed just before the next audio event of this tracker.
    WakePrePad { pre_pad_ms: u16 },
    /// Continuous coarse direction cue. `turn_deg` > 0 means turn toward the camera right.
    CoarseTempoCue {
        turn_deg: f32,
        pitch_error_deg: f32,
        distance_m: f32,
        reason: ReadabilityBlockReason,
    },
    /// On-demand hand-relative correction in the device frame. `turn_deg` > 0 means turn toward the camera right.
    HandRelativePrompt {
        delta_right_cm: f32,
        delta_up_cm: f32,
        delta_forward_cm: f32,
        turn_deg: f32,
        reason: ReadabilityBlockReason,
    },
    /// The readable hold completed and the sharpest frame of the hold is frozen.
    /// `max_corner_shift_px` is a sensed diagnostic only; it never restarts the hold.
    ElasticTremorFreeze {
        locked_frame_seq: u64,
        held_ms: u32,
        max_corner_shift_px: f32,
    },
    /// The frozen frame may be read once.
    ReadyForSingleRead { locked_frame_seq: u64, min_px_per_mm: f32 },
}

/// Sensed or user inputs for one step. These are never ground truth.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AimingCues {
    /// A hearing-aid wake was detected on this step; latched until the next audio event
    /// (a guidance cue or the read admission).
    pub hearing_aid_wake_detected: bool,
    /// The caller judges the device to be in the near, precise zone. The hand-relative prompt fires once per
    /// entry into the zone; readable frames inside the zone do not re-arm it.
    pub precise_zone: bool,
    /// The user asked for a spoken correction (for example a volume-down click).
    pub verbal_requested: bool,
}

/// Permission to read the one frozen frame.
///
/// The admission covers reading the one frozen frame, including any model promotion on that frame.
/// A new admission needs a new readable hold. Only `AimingTracker` can mint it, and never while the gate
/// blocks the frame. It is consumed only where a read entry point takes it by value; the values it returns
/// are plain numbers, so nothing here stops a caller from reusing them.
///
/// ```
/// fn take(a: lv_planar::aiming::VlmReadAdmission) -> (u64, f32) {
///     let _ = (a.locked_frame_seq(), a.min_px_per_mm());
///     a.into_parts()
/// }
/// let _ = take;
/// ```
///
/// ```compile_fail,E0451
/// let _ = lv_planar::aiming::VlmReadAdmission { locked_frame_seq: 0, min_px_per_mm: 9.0 };
/// ```
///
/// ```compile_fail,E0277
/// fn need_clone<T: Clone>() {}
/// need_clone::<lv_planar::aiming::VlmReadAdmission>();
/// ```
#[derive(Debug)]
#[must_use]
pub struct VlmReadAdmission {
    locked_frame_seq: u64,
    min_px_per_mm: f32,
}

impl VlmReadAdmission {
    pub fn locked_frame_seq(&self) -> u64 {
        self.locked_frame_seq
    }

    pub fn min_px_per_mm(&self) -> f32 {
        self.min_px_per_mm
    }

    pub fn into_parts(self) -> (u64, f32) {
        (self.locked_frame_seq, self.min_px_per_mm)
    }
}

/// Result of one tracker step.
#[derive(Debug)]
pub struct AimingStep {
    pub verdict: ReadabilityVerdict,
    pub events: SmallVec<[ActiveAimingEvent; 3]>,
    pub admission: Option<VlmReadAdmission>,
}

#[derive(Clone, Copy, Debug)]
enum Phase {
    Idle,
    Guiding,
    Holding {
        start_ts_ms: u64,
        anchor_px: [[f32; 2]; 4],
        best_seq: u64,
        best_sharpness: f32,
        best_dpi: f32,
        max_shift_px: f32,
    },
    Admitted,
}

/// Staged aiming state machine for one tracked surface.
///
/// - `ts_ms` must be a monotonic sensor clock.
/// - The caller keeps the frames of the current hold window, so it can fetch `locked_frame_seq`.
/// - The caller uses one tracker per tracked surface.
/// - `sharpness` is caller-measured; ties keep the earliest frame and non-finite values never win.
#[derive(Debug)]
pub struct AimingTracker {
    cfg: AimingCfg,
    phase: Phase,
    pending_pre_pad: bool,
    zone_prompted: bool,
}

struct Guidance {
    delta_right_cm: f32,
    delta_up_cm: f32,
    delta_forward_cm: f32,
    distance_m: f32,
    turn_deg: f32,
    pitch_error_deg: f32,
}

fn derive_guidance(app: &ApproachForRead, intr: &Intrinsics, pose: &Pose) -> Guidance {
    let (fwd, right, up) = intr.camera_axes(pose.yaw);
    let d = app.delta_move_w;
    let dot = |a: [f32; 3]| d[0] * a[0] as f64 + d[1] * a[1] as f64 + d[2] * a[2] as f64;
    Guidance {
        delta_right_cm: (100.0 * dot(right)) as f32,
        delta_up_cm: (100.0 * dot(up)) as f32,
        delta_forward_cm: (100.0 * dot(fwd)) as f32,
        distance_m: (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() as f32,
        turn_deg: wrap_angle(app.target_yaw_rad - pose.yaw).to_degrees(),
        pitch_error_deg: app.target_pitch_deg - intr.pitch_deg,
    }
}

impl AimingTracker {
    pub fn new(cfg: AimingCfg) -> Self {
        Self {
            cfg,
            phase: Phase::Idle,
            pending_pre_pad: false,
            zone_prompted: false,
        }
    }

    pub fn reset(&mut self) {
        self.phase = Phase::Idle;
        self.pending_pre_pad = false;
        self.zone_prompted = false;
    }

    /// Evaluates the gate on this frame and advances the aiming state.
    ///
    /// The tracker calls the gate itself and never trusts a caller verdict, so an admission is only
    /// minted after a readable hold of `freeze_hold_ms`. Runs in O(1), stores no pixels and does not
    /// allocate on the heap.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        frame_seq: u64,
        ts_ms: u64,
        patch: &PlanarPatch3D,
        intr: &Intrinsics,
        pose: &Pose,
        gate_cfg: &ReadabilityGateCfg,
        cues: AimingCues,
        sharpness: f32,
    ) -> AimingStep {
        if cues.hearing_aid_wake_detected {
            self.pending_pre_pad = true;
        }
        if !cues.precise_zone {
            self.zone_prompted = false;
        }
        let verdict = evaluate_readability(patch, intr, pose, gate_cfg);
        let mut events: SmallVec<[ActiveAimingEvent; 3]> = SmallVec::new();
        let mut admission = None;

        match verdict {
            ReadabilityVerdict::NeedReposition(app) => {
                self.phase = Phase::Guiding;
                let g = derive_guidance(&app, intr, pose);
                let audio = if cues.verbal_requested || (cues.precise_zone && !self.zone_prompted) {
                    self.zone_prompted = true;
                    Some(ActiveAimingEvent::HandRelativePrompt {
                        delta_right_cm: g.delta_right_cm,
                        delta_up_cm: g.delta_up_cm,
                        delta_forward_cm: g.delta_forward_cm,
                        turn_deg: g.turn_deg,
                        reason: app.reason,
                    })
                } else if !cues.precise_zone {
                    Some(ActiveAimingEvent::CoarseTempoCue {
                        turn_deg: g.turn_deg,
                        pitch_error_deg: g.pitch_error_deg,
                        distance_m: g.distance_m,
                        reason: app.reason,
                    })
                } else {
                    None
                };
                if let Some(ev) = audio {
                    if self.pending_pre_pad {
                        events.push(ActiveAimingEvent::WakePrePad {
                            pre_pad_ms: self.cfg.wake_pre_pad_ms,
                        });
                        self.pending_pre_pad = false;
                    }
                    events.push(ev);
                }
            }
            ReadabilityVerdict::Pass { min_px_per_mm } => {
                let s = if sharpness.is_finite() {
                    sharpness
                } else {
                    f32::NEG_INFINITY
                };
                match &mut self.phase {
                    Phase::Admitted => {}
                    Phase::Idle | Phase::Guiding => {
                        self.phase = Phase::Holding {
                            start_ts_ms: ts_ms,
                            anchor_px: patch.corners_px,
                            best_seq: frame_seq,
                            best_sharpness: s,
                            best_dpi: min_px_per_mm,
                            max_shift_px: 0.0,
                        };
                    }
                    Phase::Holding {
                        anchor_px,
                        best_seq,
                        best_sharpness,
                        best_dpi,
                        max_shift_px,
                        ..
                    } => {
                        let mut shift = 0.0f32;
                        for (c, a) in patch.corners_px.iter().zip(anchor_px.iter()) {
                            shift = shift.max((c[0] - a[0]).hypot(c[1] - a[1]));
                        }
                        *max_shift_px = max_shift_px.max(shift);
                        if s > *best_sharpness {
                            *best_seq = frame_seq;
                            *best_sharpness = s;
                            *best_dpi = min_px_per_mm;
                        }
                    }
                }
                if let Phase::Holding {
                    start_ts_ms,
                    best_seq,
                    best_dpi,
                    max_shift_px,
                    ..
                } = self.phase
                {
                    let elapsed = ts_ms.saturating_sub(start_ts_ms);
                    if elapsed >= u64::from(self.cfg.freeze_hold_ms) {
                        events.push(ActiveAimingEvent::ElasticTremorFreeze {
                            locked_frame_seq: best_seq,
                            held_ms: elapsed.min(u32::MAX as u64) as u32,
                            max_corner_shift_px: max_shift_px,
                        });
                        if self.pending_pre_pad {
                            events.push(ActiveAimingEvent::WakePrePad {
                                pre_pad_ms: self.cfg.wake_pre_pad_ms,
                            });
                            self.pending_pre_pad = false;
                        }
                        events.push(ActiveAimingEvent::ReadyForSingleRead {
                            locked_frame_seq: best_seq,
                            min_px_per_mm: best_dpi,
                        });
                        admission = Some(VlmReadAdmission {
                            locked_frame_seq: best_seq,
                            min_px_per_mm: best_dpi,
                        });
                        self.phase = Phase::Admitted;
                    }
                }
            }
        }

        AimingStep {
            verdict,
            events,
            admission,
        }
    }

    /// Evaluates `step` with real-optics motion blur (`< 28 px`, `<= 5.45 mrad`) and stereo coverage
    /// (`>= 0.85`) guards while keeping default `step(...)` backwards-compatible.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn step_with_blur_guard(
        &mut self,
        frame_seq: u64,
        ts_ms: u64,
        patch: &PlanarPatch3D,
        intr: &Intrinsics,
        pose: &Pose,
        gate_cfg: &ReadabilityGateCfg,
        cues: AimingCues,
        sharpness: f32,
        blur_px: f32,
        stereo_valid_ratio: f32,
    ) -> AimingStep {
        let f_rgb_px = intr.focal_px() as f32;
        if !crate::gate::planar_blur_and_stereo_ok(blur_px, f_rgb_px, stereo_valid_ratio) {
            self.phase = Phase::Guiding;
            return AimingStep {
                verdict: ReadabilityVerdict::NeedReposition(ApproachForRead {
                    target_eye_w: [pose.x as f64, pose.eye_m as f64, pose.z as f64],
                    delta_move_w: [0.0, 0.0, 0.0],
                    target_yaw_rad: pose.yaw,
                    target_pitch_deg: intr.pitch_deg,
                    required_px_per_mm: crate::gate::required_density_px_per_mm(patch, gate_cfg),
                    observed_px_per_mm: patch.effective_px_per_mm_u.min(patch.effective_px_per_mm_v),
                    reason: ReadabilityBlockReason::LowEffectiveDpi,
                }),
                events: SmallVec::new(),
                admission: None,
            };
        }
        self.step(frame_seq, ts_ms, patch, intr, pose, gate_cfg, cues, sharpness)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lv_spatial::egoexo::ViewObs;
    use lv_spatial::planar::{PhysicalFormFactor, SurfaceClassHint};

    fn patch(center_z: f64, px_per_mm: f32, dx_px: f32, hole: f32) -> PlanarPatch3D {
        let center_w = [0.0, 1.5, center_z];
        PlanarPatch3D {
            center_w,
            normal_w: [0.0, 0.0, -1.0],
            tangent_u_w: [-1.0, 0.0, 0.0],
            tangent_v_w: [0.0, -1.0, 0.0],
            width_mm: 120.0,
            height_mm: 80.0,
            form_factor: PhysicalFormFactor::IndustrialPlaque,
            hint: SurfaceClassHint::IndustrialNameplate,
            corners_w: [
                [center_w[0] - 0.06, center_w[1] - 0.04, center_w[2]],
                [center_w[0] + 0.06, center_w[1] - 0.04, center_w[2]],
                [center_w[0] + 0.06, center_w[1] + 0.04, center_w[2]],
                [center_w[0] - 0.06, center_w[1] + 0.04, center_w[2]],
            ],
            corners_px: [
                [120.0 + dx_px, 120.0],
                [520.0 + dx_px, 120.0],
                [520.0 + dx_px, 360.0],
                [120.0 + dx_px, 360.0],
            ],
            effective_px_per_mm_u: px_per_mm,
            effective_px_per_mm_v: px_per_mm,
            view_cos: 0.99,
            depth_hole_frac: hole,
            plane_rmse_m: 0.001,
            sigma_z_m: 0.005,
            inliers: 100,
            view_obs: ViewObs {
                origin: [0.0, 1.5, 0.0],
                point: center_w,
                sigma_z: 0.005,
                sigma_theta: 0.003,
                weight: 1.0,
            },
        }
    }

    fn rig() -> (Intrinsics, Pose, ReadabilityGateCfg) {
        let intr = Intrinsics::pinhole(640, 480, 62.0);
        let mut pose = Pose::at_pos(0.0, 1.5, 0.0);
        pose.yaw = std::f32::consts::FRAC_PI_2;
        (intr, pose, ReadabilityGateCfg::default())
    }

    fn run(tr: &mut AimingTracker, seq: u64, ts: u64, p: &PlanarPatch3D, cues: AimingCues, sharp: f32) -> AimingStep {
        let (intr, pose, gate) = rig();
        tr.step(seq, ts, p, &intr, &pose, &gate, cues, sharp)
    }

    fn kinds(events: &[ActiveAimingEvent]) -> Vec<&'static str> {
        events
            .iter()
            .map(|e| match e {
                ActiveAimingEvent::WakePrePad { .. } => "wake",
                ActiveAimingEvent::CoarseTempoCue { .. } => "tempo",
                ActiveAimingEvent::HandRelativePrompt { .. } => "prompt",
                ActiveAimingEvent::ElasticTremorFreeze { .. } => "freeze",
                ActiveAimingEvent::ReadyForSingleRead { .. } => "ready",
            })
            .collect()
    }

    fn cues(wake: bool, precise: bool, verbal: bool) -> AimingCues {
        AimingCues {
            hearing_aid_wake_detected: wake,
            precise_zone: precise,
            verbal_requested: verbal,
        }
    }

    #[test]
    fn unreadable_frames_never_admit_and_coarse_stage_is_tempo_only() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let far = patch(3.1, 1.55, 0.0, 0.1);
        for i in 0..5u64 {
            let st = run(&mut tr, i, i * 100, &far, AimingCues::default(), 1.0);
            assert!(matches!(st.verdict, ReadabilityVerdict::NeedReposition(_)));
            assert!(st.admission.is_none());
            assert_eq!(kinds(&st.events), vec!["tempo"]);
            match st.events[0] {
                ActiveAimingEvent::CoarseTempoCue {
                    turn_deg,
                    distance_m,
                    reason,
                    ..
                } => {
                    assert_eq!(reason, ReadabilityBlockReason::LowEffectiveDpi);
                    assert!((distance_m - 2.88).abs() < 0.01, "distance_m = {distance_m}");
                    assert!(turn_deg.abs() < 1e-3, "turn_deg = {turn_deg}");
                }
                other => panic!("expected tempo cue, got {other:?}"),
            }
        }
    }

    #[test]
    fn wake_pre_pad_latched_until_next_audio_cue() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let far = patch(3.1, 1.55, 0.0, 0.1);
        let near = patch(0.72, 6.0, 0.0, 0.1);

        let s1 = run(&mut tr, 1, 0, &far, cues(true, false, false), 1.0);
        assert_eq!(kinds(&s1.events), vec!["wake", "tempo"]);
        assert_eq!(s1.events[0], ActiveAimingEvent::WakePrePad { pre_pad_ms: 650 });

        let s2 = run(&mut tr, 2, 100, &far, cues(false, false, false), 1.0);
        assert_eq!(kinds(&s2.events), vec!["tempo"]);

        let s3 = run(&mut tr, 3, 200, &near, cues(true, false, false), 1.0);
        assert!(matches!(s3.verdict, ReadabilityVerdict::Pass { .. }));
        assert!(!kinds(&s3.events).contains(&"wake"));
        assert!(s3.admission.is_none());

        let s4 = run(&mut tr, 4, 300, &far, cues(false, false, false), 1.0);
        assert_eq!(kinds(&s4.events), vec!["wake", "tempo"]);
        assert_eq!(s4.events[0], ActiveAimingEvent::WakePrePad { pre_pad_ms: 650 });

        let s5 = run(&mut tr, 5, 400, &far, cues(true, false, false), 1.0);
        assert_eq!(kinds(&s5.events), vec!["wake", "tempo"]);
    }

    #[test]
    fn precise_zone_entry_and_verbal_request_emit_hand_relative_prompt() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let mid = patch(1.2, 4.5, 0.0, 0.1);

        let a = run(&mut tr, 1, 0, &mid, cues(false, false, false), 1.0);
        assert_eq!(kinds(&a.events), vec!["tempo"]);
        assert!(a.admission.is_none());

        let b = run(&mut tr, 2, 100, &mid, cues(false, true, false), 1.0);
        assert_eq!(kinds(&b.events), vec!["prompt"]);
        match b.events[0] {
            ActiveAimingEvent::HandRelativePrompt {
                delta_right_cm,
                delta_up_cm,
                delta_forward_cm,
                reason,
                ..
            } => {
                assert_eq!(reason, ReadabilityBlockReason::LowEffectiveDpi);
                assert!((delta_forward_cm - 98.0).abs() < 1.0, "forward = {delta_forward_cm}");
                assert!(delta_right_cm.abs() < 1.0, "right = {delta_right_cm}");
                assert!(delta_up_cm.abs() < 1.0, "up = {delta_up_cm}");
            }
            other => panic!("expected hand prompt, got {other:?}"),
        }
        assert!(b.admission.is_none());

        let c = run(&mut tr, 3, 200, &mid, cues(false, true, false), 1.0);
        assert!(!kinds(&c.events).contains(&"prompt"));
        assert!(c.admission.is_none());

        let d = run(&mut tr, 4, 300, &mid, cues(false, true, true), 1.0);
        assert_eq!(kinds(&d.events), vec!["prompt"]);
        assert!(d.admission.is_none());

        let e = run(&mut tr, 5, 400, &mid, cues(false, false, false), 1.0);
        assert_eq!(kinds(&e.events), vec!["tempo"]);
        assert!(e.admission.is_none());

        let f = run(&mut tr, 6, 500, &mid, cues(false, true, false), 1.0);
        assert_eq!(kinds(&f.events), vec!["prompt"]);
        assert!(f.admission.is_none());
    }

    #[test]
    fn glare_holes_block_and_prompt_the_10_degree_sidestep() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let glare = patch(0.72, 6.0, 0.0, 0.48);
        let st = run(&mut tr, 1, 0, &glare, cues(false, false, true), 1.0);
        match st.verdict {
            ReadabilityVerdict::NeedReposition(app) => {
                assert_eq!(app.reason, ReadabilityBlockReason::SpecularGlareHoles);
            }
            other => panic!("expected reposition, got {other:?}"),
        }
        assert!(st.admission.is_none());
        assert_eq!(kinds(&st.events), vec!["prompt"]);
        match st.events[0] {
            ActiveAimingEvent::HandRelativePrompt {
                delta_right_cm,
                delta_forward_cm,
                reason,
                ..
            } => {
                assert_eq!(reason, ReadabilityBlockReason::SpecularGlareHoles);
                assert!((delta_right_cm.abs() - 3.82).abs() < 0.05, "right = {delta_right_cm}");
                assert!((delta_forward_cm - 50.3).abs() < 0.3, "forward = {delta_forward_cm}");
            }
            other => panic!("expected hand prompt, got {other:?}"),
        }
    }

    #[test]
    fn readable_hold_admits_once_at_350_ms() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let near = patch(0.72, 6.0, 0.0, 0.1);
        let frames = [(10u64, 0u64, 0.5f32), (11, 120, 0.9), (12, 240, 0.9), (13, 340, 0.7)];
        for (seq, ts, sharp) in frames {
            let st = run(&mut tr, seq, ts, &near, AimingCues::default(), sharp);
            assert!(matches!(st.verdict, ReadabilityVerdict::Pass { .. }));
            assert!(st.admission.is_none(), "admitted early at ts {ts}");
            assert!(st.events.is_empty());
        }
        let st = run(&mut tr, 14, 350, &near, AimingCues::default(), 0.6);
        assert_eq!(kinds(&st.events), vec!["freeze", "ready"]);
        assert!(matches!(
            st.events[0],
            ActiveAimingEvent::ElasticTremorFreeze {
                locked_frame_seq: 11,
                held_ms: 350,
                ..
            }
        ));
        assert_eq!(
            st.events[1],
            ActiveAimingEvent::ReadyForSingleRead {
                locked_frame_seq: 11,
                min_px_per_mm: 6.0
            }
        );
        let adm = st.admission.expect("admission at 350 ms");
        assert_eq!(adm.into_parts(), (11, 6.0));

        let again = run(&mut tr, 15, 470, &near, AimingCues::default(), 1.0);
        assert!(again.admission.is_none());
        assert!(again.events.is_empty());
    }

    #[test]
    fn unreadable_frame_inside_hold_resets_it() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let near = patch(0.72, 6.0, 0.0, 0.1);
        let glare = patch(0.72, 6.0, 0.0, 0.48);

        assert!(run(&mut tr, 1, 0, &near, AimingCues::default(), 1.0).admission.is_none());
        assert!(run(&mut tr, 2, 200, &near, AimingCues::default(), 1.0).admission.is_none());
        let g = run(&mut tr, 3, 300, &glare, AimingCues::default(), 1.0);
        assert!(g.admission.is_none());
        assert!(!g.events.is_empty());
        assert!(kinds(&g.events).iter().all(|k| *k == "tempo" || *k == "prompt" || *k == "wake"));
        assert!(run(&mut tr, 4, 360, &near, AimingCues::default(), 1.0).admission.is_none());
        assert!(run(&mut tr, 5, 600, &near, AimingCues::default(), 1.0).admission.is_none());
        let st = run(&mut tr, 6, 710, &near, AimingCues::default(), 1.0);
        assert!(st.admission.is_some());
    }

    #[test]
    fn tremor_jitter_at_the_stated_30_px_bound_does_not_restart_the_hold() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let frames = [(0u64, 0.0f32), (90, 30.0), (180, 0.0), (270, 30.0)];
        for (i, (ts, dx)) in frames.into_iter().enumerate() {
            let p = patch(0.72, 6.0, dx, 0.1);
            let st = run(&mut tr, i as u64, ts, &p, AimingCues::default(), 1.0);
            assert!(st.admission.is_none());
        }
        let st = run(&mut tr, 4, 350, &patch(0.72, 6.0, 0.0, 0.1), AimingCues::default(), 1.0);
        assert!(st.admission.is_some());
        match st.events[0] {
            ActiveAimingEvent::ElasticTremorFreeze {
                max_corner_shift_px, ..
            } => assert!((max_corner_shift_px - 30.0).abs() < 1e-3, "shift = {max_corner_shift_px}"),
            other => panic!("expected freeze, got {other:?}"),
        }
    }

    #[test]
    fn non_finite_sharpness_never_wins() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let near = patch(0.72, 6.0, 0.0, 0.1);
        let frames = [(0u64, 0u64, f32::NAN), (1, 100, 0.2), (2, 200, f32::INFINITY), (3, 350, 0.1)];
        let mut locked = None;
        for (seq, ts, sharp) in frames {
            let st = run(&mut tr, seq, ts, &near, AimingCues::default(), sharp);
            if let Some(a) = st.admission {
                locked = Some(a.locked_frame_seq());
            }
        }
        assert_eq!(locked, Some(1));
    }

    #[test]
    fn readable_frames_inside_the_precise_zone_do_not_re_arm_the_prompt() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let mid = patch(1.2, 4.5, 0.0, 0.1);
        let near = patch(0.72, 6.0, 0.0, 0.1);
        let mut prompts = 0;
        for i in 0..12u64 {
            let p = if i % 2 == 0 { &mid } else { &near };
            let st = run(&mut tr, i, i * 33, p, cues(false, true, false), 1.0);
            assert!(st.admission.is_none(), "frame {i}: a hold broken every other frame never admits");
            prompts += kinds(&st.events).iter().filter(|k| **k == "prompt").count();
        }
        assert_eq!(prompts, 1, "one hand-relative prompt per entry into the precise zone");
        let out = run(&mut tr, 12, 400, &mid, cues(false, false, false), 1.0);
        assert_eq!(kinds(&out.events), vec!["tempo"]);
        let back = run(&mut tr, 13, 433, &mid, cues(false, true, false), 1.0);
        assert_eq!(kinds(&back.events), vec!["prompt"], "leaving and re-entering the zone re-arms it");
    }

    #[test]
    fn a_wake_during_the_hold_pads_the_read_and_does_not_linger() {
        let mut tr = AimingTracker::new(AimingCfg::default());
        let near = patch(0.72, 6.0, 0.0, 0.1);
        let far = patch(3.1, 1.55, 0.0, 0.1);
        let s0 = run(&mut tr, 0, 0, &near, AimingCues::default(), 1.0);
        assert!(s0.events.is_empty());
        let s1 = run(&mut tr, 1, 200, &near, cues(true, false, false), 1.0);
        assert!(s1.events.is_empty() && s1.admission.is_none(), "no audio yet, so the pad waits");
        let s2 = run(&mut tr, 2, 350, &near, AimingCues::default(), 1.0);
        assert_eq!(kinds(&s2.events), vec!["freeze", "wake", "ready"]);
        assert_eq!(s2.events[1], ActiveAimingEvent::WakePrePad { pre_pad_ms: 650 });
        assert!(s2.admission.is_some());
        let s3 = run(&mut tr, 3, 2_000, &far, AimingCues::default(), 1.0);
        assert_eq!(kinds(&s3.events), vec!["tempo"], "the pad was spent on the read");
    }

    #[test]
    fn blur_guard_blocks_high_blur_and_admits_clean_hold() {
        let near = patch(0.72, 6.0, 0.0, 0.1);
        let mut tr = AimingTracker::new(AimingCfg::default());
        let (intr, pose, gate) = rig();

        let bad = tr.step_with_blur_guard(
            1,
            0,
            &near,
            &intr,
            &pose,
            &gate,
            AimingCues::default(),
            1.0,
            30.0,
            0.95,
        );
        assert!(bad.admission.is_none());
        assert!(matches!(bad.verdict, ReadabilityVerdict::NeedReposition(_)));

        let mut admitted = false;
        for (seq, ts) in [(2u64, 100u64), (3, 250), (4, 460)] {
            let st = tr.step_with_blur_guard(
                seq,
                ts,
                &near,
                &intr,
                &pose,
                &gate,
                AimingCues::default(),
                1.0,
                1.2,
                0.92,
            );
            if st.admission.is_some() {
                admitted = true;
            }
        }
        assert!(admitted, "clean blur and stereo coverage must admit after hold");
    }
}
