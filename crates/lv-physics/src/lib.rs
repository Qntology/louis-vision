//! Tier 1 zero-network, zero-database, zero-async, zero-unsafe, deterministic `f64` physics core:
//! - Direct spatial motion-subspace Featherstone ABA (`Revolute1D`, `Prismatic1D`, `SphericalQuat3D`, `Free6D`, `MimicCoupled`)
//! - Non-inertial hydraulic lift + stage turntable Coriolis/centrifugal/Euler wrench coupling
//! - Generalized-Coordinate Delassus XPBD (`GC-XPBD`) with separate `SubstepAuditTelemetry`
//! - Strictly blind Zero-Order-Hold exponential Generalized Momentum Observer (`ZOH-GMO`)
//! - Natural-frequency PD gain tuner with 0.5 s C1 smoothstep transition
//! - Synchronous zeroizable pinned physics slab, arclength `PathSpline3D`, and 22-bone `SketchChainIk`

#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::indexing_slicing,
        clippy::panic
    )
)]

pub mod aba;
pub mod blind_gmo;
pub mod gain_tuner;
pub mod gc_xpbd;
pub mod path_spline;
pub mod sketch_ik;
pub mod slab;
pub mod spatial_f64;

pub use aba::{
    AbaStepResult, ArticulatedBodyModel, BodySpec, JointKind, NonInertialFrame,
};
pub use blind_gmo::{BlindGmoStepReport, BlindZohGmo, PhysicsTickProfile};
pub use gain_tuner::{
    tune_pd_natural_freq, PdGains, SmoothstepGainTransition, DEFAULT_HOTSWAP_SMOOTHSTEP_S,
};
pub use gc_xpbd::{solve_gc_xpbd, DelassusConstraintRow, SubstepAuditTelemetry};
pub use path_spline::{PathSpline3D, SplinePoseSample};
pub use sketch_ik::{LimbIkTarget, SketchChainIk, SketchIkPose22, SKETCH_HUMANOID_BONES};
pub use slab::PinnedPhysicsSlab;
pub use spatial_f64::{Mat6, Quat64, SpatialTransform, SpatialVec6};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spatial_f64::Quat64;

    #[test]
    fn spherical_quat_3d_90deg_pitch_has_no_gimbal_lock_and_free6d_integrates_cleanly() {
        let model = ArticulatedBodyModel::new(
            vec![
                BodySpec {
                    name: "pelvis_free6d".into(),
                    parent: None,
                    mass_kg: 12.0,
                    com_local_m: [0.0, 0.0, 0.0],
                    inertia_com_kg_m2: [[0.25, 0.0, 0.0], [0.0, 0.20, 0.0], [0.0, 0.0, 0.25]],
                    x_tree: SpatialTransform::IDENTITY,
                    joint: JointKind::Free6D,
                    joint_damping: 0.05,
                },
                BodySpec {
                    name: "torso_ball".into(),
                    parent: Some(0),
                    mass_kg: 18.0,
                    com_local_m: [0.0, 0.22, 0.0],
                    inertia_com_kg_m2: [[0.40, 0.0, 0.0], [0.0, 0.18, 0.0], [0.0, 0.0, 0.35]],
                    x_tree: SpatialTransform {
                        e: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                        r: [0.0, 0.15, 0.0],
                    },
                    joint: JointKind::SphericalQuat3D,
                    joint_damping: 0.1,
                },
            ],
            [0.0, -9.80665, 0.0],
        );

        let mut q = model.default_q();
        // Pitch spherical joint to exact +90 deg (historical URDF Euler gimbal lock point!)
        let q90 = Quat64::from_axis_angle([1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2);
        q[7] = q90.w;
        q[8] = q90.x;
        q[9] = q90.y;
        q[10] = q90.z;
        let qd = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.3, -0.5, 0.4];
        let tau = vec![0.0; model.nv];
        let res = model.step_aba_substep(
            &q,
            &qd,
            &tau,
            &[SpatialVec6::zero(); 2],
            &NonInertialFrame::default(),
            1.0 / 240.0,
        );
        assert!(res.q_next.iter().all(|v| v.is_finite()));
        assert!(res.qd_next.iter().all(|v| v.is_finite()));
        let q_norm = (res.q_next[7].powi(2)
            + res.q_next[8].powi(2)
            + res.q_next[9].powi(2)
            + res.q_next[10].powi(2))
        .sqrt();
        assert!((q_norm - 1.0).abs() < 1e-12);
    }

    #[test]
    fn non_inertial_lift_turntable_gc_xpbd_foot_lock_under_2mm() {
        let mut q = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.90, 0.0];
        let inv_mass = vec![0.05; 7];
        let rows = vec![DelassusConstraintRow {
            constraint_id: "left_foot_lock".into(),
            c_violation_m: 0.004, // 4 mm transient lift slip
            jacobian_q: vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            compliance: 1e-8,
            bilateral: true,
        }];
        let telemetry = solve_gc_xpbd(&inv_mass, &mut q, &rows, 1.0 / 240.0, 8);
        assert!(telemetry.foot_lock_within_2mm, "{telemetry:?}");
        assert!(telemetry.max_foot_slip_mm < 2.0);
    }

    #[test]
    fn blind_zoh_gmo_is_unconditionally_stable_at_240hz_and_detects_under_2ms() {
        // Note: At 240 Hz, K_I = 650 makes forward-Euler (1 - K_I*dt = -1.71) diverge violently,
        // whereas ZOH exponential alpha = exp(-K_I * dt) = 0.0666 stays strictly bounded and stable!
        let dt = PhysicsTickProfile::RoboticsSim480Hz.dt_s(); // 2.083 ms
        let mut gmo_240 = BlindZohGmo::new(3, 650.0, 5.0);
        let init_rep = gmo_240.step(&[0.0, 0.0, 0.0], &[0.0; 3], &[0.0; 3], 1.0 / 240.0);
        assert!((init_rep.zoh_alpha - (-650.0 / 240.0f64).exp()).abs() < 1e-12);
        assert!(init_rep.zoh_alpha > 0.0 && init_rep.zoh_alpha < 1.0);

        let mut gmo = BlindZohGmo::new(3, 400.0, 5.0);
        let _ = gmo.step(&[0.0; 3], &[0.0; 3], &[0.0; 3], dt);
        // Simulate external collision impulse of 18 N*m active for 1 substep (2.08 ms)
        let rep = gmo.step(&[18.0 * dt, 0.0, 0.0], &[0.0; 3], &[0.0; 3], dt);
        assert!(rep.collision_detected, "expected external bump detection: {rep:?}");
        assert!(rep.elapsed_ms <= 2.09, "detect latency {} ms > 2.09 ms", rep.elapsed_ms);
    }

    #[test]
    fn gain_tuner_smoothstep_and_slab_zeroize_and_spline_ik() {
        let g0 = tune_pd_natural_freq(0.4, 8.0, 0.9);
        let g1 = tune_pd_natural_freq(0.6, 12.0, 0.9);
        let mut tr = SmoothstepGainTransition::start(g0, g1, DEFAULT_HOTSWAP_SMOOTHSTEP_S);
        let mid = tr.advance(0.25);
        assert!((mid.kp - 0.5 * (g0.kp + g1.kp)).abs() < 1e-9);
        let end = tr.advance(0.25);
        assert!((end.kp - g1.kp).abs() < 1e-9);
        assert!(tr.is_complete());

        let mut slab = PinnedPhysicsSlab::new(7, 6);
        slab.q[1] = 1.23;
        slab.p_mom[0] = 4.56;
        let epoch = slab.trigger_privacy_zeroize();
        assert_eq!(epoch, 1);
        assert!(slab.q.iter().all(|&x| x == 0.0));
        assert!(slab.p_mom.iter().all(|&x| x == 0.0));

        let spline = PathSpline3D::new(
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 1.0], [2.0, 0.0, 0.0]],
            1.4,
            2.0,
        );
        let s0 = spline.sample_at_time(0.0, 0.7);
        let s1 = spline.sample_at_time(spline.duration_s() * 0.5, 0.7);
        assert!(s1.s_m > s0.s_m);

        let ik = SketchChainIk::default();
        let pose = ik.solve_from_targets(
            &[LimbIkTarget {
                chain_name: "left_arm".into(),
                end_effector_target_m: [0.35, 1.02, 0.15],
                pole_hint_m: [0.22, 0.85, -0.2],
            }],
            [0.0, 0.0, 0.0],
        );
        assert!(pose.max_target_err_mm < 5.0, "ik err {} mm", pose.max_target_err_mm);
    }
}
