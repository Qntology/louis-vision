//! Non-colliding Dynamic Real-Spec & Sight-Loop N:N integration test suite (`DYN-01..DYN-06`,
//! `SL-01..SL-05`, cells `C1..C8`, diagnostic seed `20260501` ONLY).

use sandbox_core::act::gaze::evaluate_sync_freeze;
use sandbox_core::surface::Surface;
use sandbox_core::BaseKind;
use sandbox_core::act::drive::downhill_sight_speed_cap;
use sandbox_runtime::realspec_nn::{
    evaluate_realspec_diag_suite, heterogeneity_gate_passes, REALSPEC_DIAG_SEED, STRICT_I2_MAX,
};
use sandbox_runtime::{
    record_truth_read_on_control_path, reset_truth_reads_on_control_path,
    truth_reads_on_control_path,
};
use vision_sandbox::interlock::{
    filter_self_cargo_points, LockdownSpeedCap, OpticalRecoveryHysteresis, RiderInterlockState,
    RigSyncSteadyMonitor, RigSyncVerdict, SandboxHazardObb,
};
use vision_sandbox::live_loop::{propagate_locked_slot_se3, LockedSlotSe3};

#[test]
fn realspec_dynamic_cells_c1_to_c8_and_interlock_live_loop_pass() {
    let summary = evaluate_realspec_diag_suite(REALSPEC_DIAG_SEED);
    assert!(summary.all_passed, "realspec summary failed: {summary:?}");
    assert_eq!(summary.cells.len(), 8);
    assert!(summary.i2_heterogeneity < STRICT_I2_MAX);
    assert_eq!(summary.truth_reads_on_control_path, 0);

    // Optical recovery hysteresis (1000 ms + 3 clean ticks >= 0.90) & lockdown speed cap
    let mut hyst = OpticalRecoveryHysteresis::default();
    assert!(!hyst.update(false, 0.52, 0.48, 0));
    assert!(!hyst.update(true, 0.91, 0.05, 600));
    assert!(!hyst.update(true, 0.92, 0.05, 1_050));
    assert!(!hyst.update(true, 0.92, 0.05, 1_550));
    assert!(hyst.update(true, 0.93, 0.02, 1_600));
    assert!(LockdownSpeedCap::compute(2.0, 0.14, true) <= 0.85);

    // Self-cargo mask exclusion + Dismounted Rider DecoupledEgoExo + strict rigid XR (< 0.02 m)
    let self_cargo = SandboxHazardObb {
        name: "carried_pallet".into(),
        min_xyz: [-0.3, 0.0, 0.1],
        max_xyz: [0.3, 0.9, 0.8],
    };
    let filtered = filter_self_cargo_points(&[[0.0, 0.5, 0.5], [2.5, 0.5, 0.5]], Some(&self_cargo));
    assert_eq!(filtered, vec![[2.5, 0.5, 0.5]]);

    let mut rig_sync = RigSyncSteadyMonitor::default();
    assert_eq!(
        rig_sync.evaluate(0.012, 1.4, RiderInterlockState::Mounted),
        RigSyncVerdict::RigidClear
    );
    assert_eq!(
        rig_sync.evaluate(0.085, 1.8, RiderInterlockState::Dismounted),
        RigSyncVerdict::DecoupledEgoExo
    );

    // Live-loop PrivacyEpoch SE(3) zero-pixel slot propagation & widened recovery radius after 3s + 3 clean ticks
    let mut slot = LockedSlotSe3::new([1.2, 0.4, 2.2], 0.0, 0.25);
    for _ in 0..30 {
        propagate_locked_slot_se3(&mut slot, [0.03, 0.0, 0.0], 0.0, 100, true, false);
    }
    assert_eq!(slot.pixel_reads_during_lock, 0);
    for _ in 0..3 {
        propagate_locked_slot_se3(&mut slot, [0.0, 0.0, 0.0], 0.0, 50, false, true);
    }
    assert!(slot.search_radius_m >= 0.50);
}

#[test]
fn negative_controls_reject_unsafe_ice_oil_blur_i2_and_oracle_reads() {
    // 1. IceOil 12-deg downhill must command 0.0 (any positive speed fails)
    assert_eq!(downhill_sight_speed_cap(Surface::IceOil, BaseKind::Wheel, 12.0, 3.0, 0.25), 0.0);

    // 2. Excess blur >= 28 px or > 5.45 mrad must reject freeze
    assert!(!evaluate_sync_freeze(true, 0.30, 32.0, 1396.8).admitted);

    // 3. Relaxed I^2 >= 0.50 must fail heterogeneity gate
    assert!(!heterogeneity_gate_passes(0.50));
    assert!(!heterogeneity_gate_passes(0.95));

    // 4. Mounted RigSync >= 0.02 m must fault (no tolerance relaxation)
    let mut rig_sync = RigSyncSteadyMonitor::default();
    assert_eq!(
        rig_sync.evaluate(0.020, 0.5, RiderInterlockState::Mounted),
        RigSyncVerdict::RigidFault
    );

    // 5. Truth read counter catches injected oracle read then resets cleanly
    reset_truth_reads_on_control_path();
    assert_eq!(truth_reads_on_control_path(), 0);
    record_truth_read_on_control_path();
    assert_eq!(truth_reads_on_control_path(), 1);
    reset_truth_reads_on_control_path();
}
