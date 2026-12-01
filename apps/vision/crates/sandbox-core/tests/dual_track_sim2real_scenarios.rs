//! End-to-end dual-track (`LowEndBudgetEnvelope` vs `HighEndWaveformFidelity`) dynamics,
//! actuator non-ideality, GMO contact latency, and gel-pad Laplacian tactile curvature tests.

use sandbox_core::act::material::pad_indentation_m;
use sandbox_core::balance::{Body, FeedForward, Posture, Source};
use sandbox_core::base::BaseKind;
use sandbox_core::dynamics::{simulate_for_track, DynCfg};
use sandbox_core::hand::{FingerCount, SandboxConfig};
use sandbox_core::parts::{ActuatorNonIdealities, BodyPlan, HardwareSim2RealTrack, Tier, RS03, STS3215};
use sandbox_core::sim::{top_grasp_shaped, ShapeKind};
use sandbox_core::tactile::{pad_geometry, tactile_curvature_grid};

#[test]
fn track_l_applies_spur_nonidealities_and_low_battery_derating_while_track_h_sustains_load() {
    let mut plan_low = BodyPlan::uniform(Tier::Budget);
    plan_low.battery_low = true;
    assert_eq!(HardwareSim2RealTrack::from_body_plan(&plan_low), HardwareSim2RealTrack::LowEndBudgetEnvelope);

    let plan_hi = BodyPlan::uniform(Tier::Pro);
    assert_eq!(HardwareSim2RealTrack::from_body_plan(&plan_hi), HardwareSim2RealTrack::HighEndWaveformFidelity);

    let spur_ni: ActuatorNonIdealities = STS3215.non_idealities();
    let qdd_ni: ActuatorNonIdealities = RS03.non_idealities();
    assert!(spur_ni.backlash_rad > 5.0 * qdd_ni.backlash_rad);
    assert!(STS3215.effective_torque_at(0.0, true) < STS3215.peak_nm * 0.85);

    let from = Posture { hand_load_kg: [2.4, 0.0], ..Posture::quiet(0.0) };
    let to = Posture::arm_lift(2.4, false, 0.0);
    let body_low = Body::new(&plan_low, BaseKind::Wheel, FingerCount::Five);
    let body_hi = Body::new(&plan_hi, BaseKind::Wheel, FingerCount::Five);

    let r_low = simulate_for_track(&body_low, &from, &to, &FeedForward::default(), 200.0, &DynCfg::default(), None);
    let r_hi = simulate_for_track(&body_hi, &from, &to, &FeedForward::default(), 200.0, &DynCfg::default(), None);

    assert_eq!(r_low.track, HardwareSim2RealTrack::LowEndBudgetEnvelope);
    assert!(!r_low.rollout.feasible, "budget spur servo with low battery must refuse overload");
    assert!(r_low.backlash_lag_deg > r_hi.backlash_lag_deg);
    assert!(r_low.thermal_endurance_s < r_hi.thermal_endurance_s);
    assert!(r_hi.rollout.feasible && r_hi.rollout.reached);
}

#[test]
fn track_h_produces_normalized_waveforms_and_fast_gmo_contact_detection_under_5ms() {
    let body_hi = Body::new(&BodyPlan::uniform(Tier::Pro), BaseKind::HumanFoot, FingerCount::Five);
    let body_low = Body::new(&BodyPlan::uniform(Tier::Budget), BaseKind::HumanFoot, FingerCount::Five);
    let from = Posture::quiet(0.0);
    let to = Posture { source: Source::Accel, accel_mps2: 0.9, ..Posture::arm_raise(0.0) };

    let tr_hi = simulate_for_track(
        &body_hi,
        &from,
        &to,
        &FeedForward::default(),
        400.0,
        &DynCfg::default(),
        Some((0.20, 6.0)),
    );
    let tr_low = simulate_for_track(
        &body_low,
        &from,
        &to,
        &FeedForward::default(),
        400.0,
        &DynCfg::default(),
        Some((0.20, 6.0)),
    );

    assert!(!tr_hi.waveform.t_s.is_empty());
    assert!(tr_hi.waveform.v_grf_bw.iter().all(|v| v.is_finite() && *v > 0.5));
    assert!(tr_hi.waveform.ap_grf_bw.iter().all(|v| v.is_finite()));
    assert!(tr_hi.waveform.ml_grf_bw.iter().all(|v| v.is_finite()));
    assert!(tr_hi.waveform.sagittal_moment_nm_kg.iter().all(|v| v.is_finite()));

    let lat = tr_hi.gmo_detect_latency_ms.expect("backdrivable QDD detects disturbance");
    assert!(lat <= 5.0, "GMO detection latency {lat:.2} ms exceeded 5.0 ms budget");
    assert!(tr_hi.gmo_max_residual_nm > 4.0);
    // Non-backdrivable Spur Track L lacks direct GMO force reflection
    assert_eq!(tr_low.gmo_detect_latency_ms, None);
}

#[test]
fn tactile_curvature_grid_maps_hertz_press_into_laplacian_patch() {
    let hand = SandboxConfig::preset(FingerCount::Five).build().unwrap();
    let tg = top_grasp_shaped(&hand, [0.08, 0.06, 0.06], ShapeKind::Box);
    // 2 mm compliant pad contact overlap compresses the gel layer for Hertz indentation > 0
    let pressed = pad_geometry(
        &hand,
        &tg.angles,
        tg.center,
        tg.half + sandbox_core::Vec3::new(0.002, 0.002, 0.002),
        tg.shape,
    );
    let curv_pressed = tactile_curvature_grid(&pressed, 5, 4);
    assert_eq!(curv_pressed.len(), 20);
    assert!(curv_pressed.iter().any(|&v| v.abs() > 1e-3), "{curv_pressed:?}");

    // Unpressed open hand returns zero curvature grid
    let open: Vec<_> = hand.fingers.iter().map(|f| vec![Default::default(); f.joint_count()]).collect();
    let far = pad_geometry(&hand, &open, tg.center + sandbox_core::Vec3::new(0.0, 0.4, 0.0), tg.half, tg.shape);
    let curv_open = tactile_curvature_grid(&far, 5, 4);
    assert!(curv_open.iter().all(|&v| v == 0.0));
    assert!(pad_indentation_m(5.0) > 0.0);
}
