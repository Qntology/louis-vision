//! End-to-end physical D1-D6 disability biomechanics & assistive-aid constraint scenarios
//! covering white-cane proximal inertia, high-load Sit-to-Stand / stair descent knee moments,
//! unilateral locking/weakness torque masking, internal KCF co-contraction, prosthesis socket shear,
//! multi-contact SCI crutch/walker BoS MoS, trunk gyro active vs sham damping, harness fall thresholds,
//! and strict 3-level Lexicographic CMDP enforcement.

use sandbox_core::act::assistive::{
    advance_gait_phase, apply_joint_mask, check_lexicographic_step, classify_overhead_harness, estimate_internal_kcf_bw,
    mtc_clearance_delta_m, multi_contact_mos_m, nmf_synergy_reconstruct, tip_contact_torque_nm, AssistiveAidKind,
    HarnessRecoveryState, HighLoadLocomotionTask, SocketInterfaceState, TrunkStabilizerMode, UnilateralTorqueMask,
    WhiteCaneRig, PELVIC_PERTURBATION_N, STEP_WIDTH_SD_CUTOFF_CM,
};

#[test]
fn scenario_d1_white_cane_proximal_vs_distal_inertia_and_tip_torque() {
    let proximal = WhiteCaneRig::proximal_standard();
    let distal = WhiteCaneRig::distal_heavy();

    let i0 = proximal.bare_inertia_kg_m2();
    assert!((i0 - 0.1014).abs() < 1e-3);
    // Proximal handle mounting keeps inertia inflation < 3% whereas distal sensor inflates > 200%
    assert!(proximal.inertia_increase_pct() < 3.0);
    assert!(distal.inertia_increase_pct() > 200.0);

    // Forward-rightward tip contact force induces restoring torque vector r x F
    let tau_curb = tip_contact_torque_nm([1.30, 0.0, -0.35], [0.0, 4.5, 0.0]);
    assert!((tau_curb[0] - 1.575).abs() < 1e-4);
    assert!((tau_curb[2] - 5.85).abs() < 1e-4);
}

#[test]
fn scenario_d2_knee_oa_high_load_tasks_and_kcf_cocontraction() {
    let flat = HighLoadLocomotionTask::FlatWalk.nominal_knee_flexion_moment_nm_kg();
    let sts = HighLoadLocomotionTask::SitToStand.nominal_knee_flexion_moment_nm_kg();
    let stair_up = HighLoadLocomotionTask::StairAscent.nominal_knee_flexion_moment_nm_kg();
    let stair_down = HighLoadLocomotionTask::StairDescent.nominal_knee_flexion_moment_nm_kg();
    let slope5 = HighLoadLocomotionTask::Slope5Deg.nominal_knee_flexion_moment_nm_kg();
    let slope10 = HighLoadLocomotionTask::Slope10Deg.nominal_knee_flexion_moment_nm_kg();

    assert!(sts > 2.5 * flat && stair_up > 2.5 * flat);
    assert!((stair_down / flat - 3.35).abs() < 1e-2);
    assert!(slope10 > slope5 && slope5 > flat);

    // Joint locking torque opposes deviation from contracture angle
    let locked_tau = apply_joint_mask(
        UnilateralTorqueMask::JointLocking { kp: 150.0, kd: 12.0, q_lock_rad: 0.30 },
        80.0,
        0.10,
        0.50,
    );
    assert!((locked_tau - 24.0).abs() < 1e-4);

    // High muscle co-contraction sharply raises internal KCF even at fixed external moment
    let kcf_normal = estimate_internal_kcf_bw(0.8, 0.15);
    let kcf_spastic = estimate_internal_kcf_bw(0.8, 0.95);
    assert!(kcf_spastic > kcf_normal + 1.1);

    // Lexicographic CMDP Level 2 blocks painful knee overload despite acceptable MoS
    let blocked = check_lexicographic_step(
        0.07,
        0.04,
        10.0,
        2.6,
        1.8,
        None,
        15.0,
        AssistiveAidKind::Walker,
    );
    assert!(blocked.level1_safety_ok && !blocked.level2_load_ok && !blocked.feasible);
}

#[test]
fn scenario_d3_stroke_power_loss_phase_modulation_mtc_and_nmf() {
    let nominal = apply_joint_mask(UnilateralTorqueMask::Nominal, 60.0, 0.0, 0.0);
    let paretic = apply_joint_mask(UnilateralTorqueMask::PowerLoss { scale: 0.30 }, 60.0, 0.0, 0.0);
    assert!((nominal - 60.0).abs() < 1e-5 && (paretic - 18.0).abs() < 1e-5);

    let next_phi = advance_gait_phase(0.94, 0.02, 1.0, 0.09);
    assert!((next_phi - 0.05).abs() < 1e-5);

    // Hemiparetic MTC knee-flexion sensitivity collapse (0.01 vs 0.16 m/deg)
    let healthy_clear = mtc_clearance_delta_m(5.0, false);
    let stroke_clear = mtc_clearance_delta_m(5.0, true);
    assert!((healthy_clear - 0.80).abs() < 1e-5 && (stroke_clear - 0.05).abs() < 1e-5);

    // Subject-specific NMF synergy reconstruction a = W * c_t
    let merged_w: [&[f32]; 3] = [&[0.7, 0.3], &[0.6, 0.4], &[0.1, 0.9]];
    let act = nmf_synergy_reconstruct(&merged_w, &[0.5, 0.4]);
    assert_eq!(act.len(), 3);
    assert!((act[0] - 0.47).abs() < 1e-5);
    assert!((act[1] - 0.46).abs() < 1e-5);
    assert!((act[2] - 0.41).abs() < 1e-5);
}

#[test]
fn scenario_d4_prosthesis_socket_pistoning_tilt_and_6kpa_shear_gate() {
    let safe_socket = SocketInterfaceState {
        axial_pistoning_mm: 24.0,
        sagittal_tilt_deg: 7.5,
        shear_kpa: 5.4,
        socket_force_n: [25.0, 12.0, 620.0],
    };
    assert!(safe_socket.is_within_comfort_envelope());
    let ok = check_lexicographic_step(
        0.06,
        0.04,
        9.0,
        1.2,
        1.8,
        Some(&safe_socket),
        12.0,
        AssistiveAidKind::SingleCane,
    );
    assert!(ok.feasible);

    let excess_shear = SocketInterfaceState { shear_kpa: 6.8, ..safe_socket };
    assert!(!excess_shear.is_within_comfort_envelope());
    let fail = check_lexicographic_step(
        0.06,
        0.04,
        9.0,
        1.2,
        1.8,
        Some(&excess_shear),
        12.0,
        AssistiveAidKind::SingleCane,
    );
    assert!(!fail.level2_load_ok && !fail.feasible);
}

#[test]
fn scenario_d5_sci_multi_contact_load_share_and_convex_bos_mos() {
    let none = AssistiveAidKind::None.nominal_upper_limb_bw_pct();
    let cane = AssistiveAidKind::SingleCane.nominal_upper_limb_bw_pct();
    let crutches = AssistiveAidKind::ForearmCrutches.nominal_upper_limb_bw_pct();
    let walker = AssistiveAidKind::Walker.nominal_upper_limb_bw_pct();
    assert!(none < cane && cane < crutches && crutches < walker);

    // 4-point walker rectangular BoS [-0.25..0.25] x [-0.15..0.35]
    let walker_bos = [[-0.25, -0.15], [0.25, -0.15], [0.25, 0.35], [-0.25, 0.35]];
    assert!(multi_contact_mos_m([0.0, 0.05], &walker_bos) >= 0.19);
    assert!(multi_contact_mos_m([0.32, 0.05], &walker_bos) < 0.0);

    // Overload above 50% BW ceiling rejected at Level 2
    let overload = check_lexicographic_step(
        0.10,
        0.04,
        12.0,
        1.0,
        1.8,
        None,
        56.0,
        AssistiveAidKind::Walker,
    );
    assert!(overload.level1_safety_ok && !overload.level2_load_ok);
}

#[test]
fn scenario_d6_ataxia_active_vs_sham_damping_and_harness_fall_classes() {
    assert!((STEP_WIDTH_SD_CUTOFF_CM - 2.14).abs() < 1e-4);
    assert!((PELVIC_PERTURBATION_N - 90.0).abs() < 1e-4);
    assert!((TrunkStabilizerMode::Active.damping_power_w() - (-0.19)).abs() < 1e-5);
    assert!((TrunkStabilizerMode::SingleBlindSham.damping_power_w() - (-0.02)).abs() < 1e-5);

    assert_eq!(classify_overhead_harness(14.5, 4.1), HarnessRecoveryState::SelfRecovery);
    assert_eq!(classify_overhead_harness(26.0, 4.51), HarnessRecoveryState::HarnessAssisted);
    assert_eq!(classify_overhead_harness(30.02, 3.0), HarnessRecoveryState::TerminalFall);

    // Terminal harness load violates Level 1 safety even with low knee torque
    let fall = check_lexicographic_step(
        0.05,
        0.04,
        30.5,
        0.6,
        1.8,
        None,
        20.0,
        AssistiveAidKind::Walker,
    );
    assert!(!fall.level1_safety_ok && !fall.feasible);
}
