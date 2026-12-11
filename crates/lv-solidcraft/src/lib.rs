//! Tier 1 zero-network, zero-database, zero-async, zero-unsafe, 0.0 MB VRAM in-process SolidCraft CAD engine.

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

pub mod accel;
pub mod asset;
pub mod brep;
pub mod budget;
pub mod coord_seam;
pub mod det_math;
pub mod hazard;
pub mod mass_props;
pub mod param_dag;
pub mod sketch2d;
pub mod tessellate;

use thiserror::Error;

#[derive(Clone, Debug, Error, PartialEq)]
pub enum SolidCraftError {
    #[error("fuel budget exhausted (initial={initial}, requested={requested})")]
    FuelExhausted { initial: u64, requested: u64 },
    #[error("operation cancelled via cooperative token")]
    Cancelled,
    #[error("cyclic parameter dependency on '{0}'")]
    CyclicParam(String),
    #[error("parameter '{0}' not found")]
    ParamNotFound(String),
    #[error("non-finite floating value in '{0}'")]
    NonFiniteFloat(String),
    #[error("invalid CAD dimension: {0}")]
    InvalidDimension(String),
    #[error("invalid semantic matte ID {0} (must be 0..=20)")]
    InvalidMatteId(u8),
    #[error("degenerate CAD geometry: {0}")]
    DegenerateGeometry(String),
    #[error("monotonic hazard guard blocked commit: req_depth_ack={req_depth_ack} < required={required}")]
    HazardGuardBlocked { req_depth_ack: u32, required: u32 },
    #[error("dual mass props mismatch on '{part_id}': vol_err={rel_vol_err:.6}, inertia_err={rel_inertia_err:.6}")]
    MassPropsMismatch {
        part_id: String,
        rel_vol_err: f64,
        rel_inertia_err: f64,
    },
}

pub use accel::{FlatSahBvh32B, FlatSahBvhNode32B, SparseBrickSdf, TriPrim};
pub use asset::{compile_solid_assembly, CompiledSolidAsset, DeterministicPhysicsSnapshot, LinkSnapshot};
pub use brep::{
    BlendContinuity, BrepPartSpec, CsgOp, ExactBlendSpec, LoftSectionMm, PersistentFaceId,
    SemanticMatteId, SolidPrimitive, SEMANTIC_MATTE_COUNT,
};
pub use budget::FuelAndCancelToken;
pub use coord_seam::{
    assert_so3, cad_mm_to_flu_m, cad_mm_to_xr_m, dir_cad_to_flu, dir_cad_to_xr, flu_m_to_cad_mm,
    transform_inertia_mm5_rho_to_flu, transform_inertia_mm5_rho_to_xr,
    transform_inertia_sym6_to_flu, transform_inertia_sym6_to_xr, xr_m_to_cad_mm, InertiaSym6,
    M_TO_MM, MM_TO_M, R_CAD_TO_FLU, R_CAD_TO_XR,
};
pub use hazard::{
    audit_ghost_proxy_7rules, A11yAnchor3D, GhostProxyReport, MonotonicHazardGuard,
    SolidVolumeKind, GHOST_PROXY_MAX_MM, GHOST_PROXY_MIN_MM, MIN_MONOTONIC_REQ_DEPTH_ACK,
};
pub use mass_props::{compute_mesh_volume_and_inertia_mm, DualMassPropsAuditor, DualMassPropsReport};
pub use param_dag::{ParamDag, ParamExpr};
pub use sketch2d::{Sketch2D, SketchConstraint, SketchPoint2D, SketchSolveReport};
pub use tessellate::{tessellate_part, TessellatedCadMesh, TessellationTier};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    #[test]
    fn flat_sah_bvh_node_is_exact_32_bytes_aligned() {
        assert_eq!(std::mem::size_of::<FlatSahBvhNode32B>(), 32);
        assert_eq!(std::mem::align_of::<FlatSahBvhNode32B>(), 32);
    }

    #[test]
    fn so3_coord_seams_and_inertia_transforms_are_exact() {
        assert_so3(R_CAD_TO_XR).expect("R_CAD_TO_XR is SO(3)");
        assert_so3(R_CAD_TO_FLU).expect("R_CAD_TO_FLU is SO(3)");

        let p_cad = [120.0, -350.0, 820.0];
        let p_xr = cad_mm_to_xr_m(p_cad);
        assert!((p_xr[0] - 0.120).abs() < 1e-12);
        assert!((p_xr[1] - 0.820).abs() < 1e-12);
        assert!((p_xr[2] - 0.350).abs() < 1e-12);
        let back_xr = xr_m_to_cad_mm(p_xr);
        for k in 0..3 {
            assert!((back_xr[k] - p_cad[k]).abs() < 1e-9);
        }

        let p_flu = cad_mm_to_flu_m(p_cad);
        assert!((p_flu[0] - 0.350).abs() < 1e-12);
        assert!((p_flu[1] - 0.120).abs() < 1e-12);
        assert!((p_flu[2] - 0.820).abs() < 1e-12);
        let back_flu = flu_m_to_cad_mm(p_flu);
        for k in 0..3 {
            assert!((back_flu[k] - p_cad[k]).abs() < 1e-9);
        }

        let i_cad = InertiaSym6::from_array([120_000.0, 85_000.0, 50_000.0, 1_200.0, -800.0, 600.0]);
        let i_xr = transform_inertia_sym6_to_xr(i_cad);
        let i_flu = transform_inertia_sym6_to_flu(i_cad);
        assert!(i_xr.min_eigenvalue() > 0.0);
        assert!(i_flu.min_eigenvalue() > 0.0);
        assert!((i_xr.ixx - 0.120).abs() < 1e-9);
        assert!((i_xr.iyy - 0.050).abs() < 1e-9);
        assert!((i_xr.izz - 0.085).abs() < 1e-9);
    }

    #[test]
    fn two_tier_tessellation_and_dual_mass_props_pass_under_01_pct() {
        let mut tok = FuelAndCancelToken::default();
        let parts = [
            BrepPartSpec {
                part_id: "torso".into(),
                face_base_id: 100,
                matte_id: SemanticMatteId::new(0).unwrap(),
                face_roi_mask: false,
                is_rigid: true,
                density_kg_m3: 1_050.0,
                rgba: [255, 200, 0, 255],
                blend: Some(ExactBlendSpec {
                    radius_mm: 2.0,
                    continuity: BlendContinuity::ExactClassG1,
                }),
                primitive: SolidPrimitive::BoxMm {
                    center_mm: [0.0, 0.0, 900.0],
                    size_mm: [280.0, 180.0, 420.0],
                },
            },
            BrepPartSpec {
                part_id: "lift_col".into(),
                face_base_id: 200,
                matte_id: SemanticMatteId::new(4).unwrap(),
                face_roi_mask: false,
                is_rigid: true,
                density_kg_m3: 2_700.0,
                rgba: [180, 190, 200, 255],
                blend: None,
                primitive: SolidPrimitive::CylinderMm {
                    base_mm: [0.0, 0.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    radius_mm: 160.0,
                    height_mm: 800.0,
                },
            },
            BrepPartSpec {
                part_id: "head".into(),
                face_base_id: 300,
                matte_id: SemanticMatteId::new(1).unwrap(),
                face_roi_mask: true,
                is_rigid: false,
                density_kg_m3: 1_020.0,
                rgba: [255, 210, 180, 255],
                blend: None,
                primitive: SolidPrimitive::SphereMm {
                    center_mm: [0.0, 0.0, 1_320.0],
                    radius_mm: 115.0,
                },
            },
        ];

        let mut params = BTreeMap::new();
        params.insert("lift_h_m".into(), 0.8);
        let guard = MonotonicHazardGuard {
            req_depth_ack: 2,
            operator_id: "op_01".into(),
            allow_stage_blackout_bypass: false,
        };

        let a1 = compile_solid_assembly(
            "stage_rig_v21",
            &parts,
            &params,
            TessellationTier::CommitRuppertDelaunay,
            &guard,
            &mut tok,
        )
        .expect("commit tier assembly");
        assert_eq!(a1.vram_mb, 0.0);
        for mesh in &a1.meshes {
            assert!(
                mesh.min_angle_deg >= 25.0,
                "{} min_angle {} < 25",
                mesh.part_id,
                mesh.min_angle_deg
            );
            assert_eq!(mesh.non_manifold_edges, 0);
        }
        for rep in &a1.mass_reports {
            assert!(rep.passed);
            assert!(rep.rel_volume_err <= 1e-3, "{}: {}", rep.part_id, rep.rel_volume_err);
        }

        // Bit-identical determinism check
        let mut tok2 = FuelAndCancelToken::default();
        let a2 = compile_solid_assembly(
            "stage_rig_v21",
            &parts,
            &params,
            TessellationTier::CommitRuppertDelaunay,
            &guard,
            &mut tok2,
        )
        .unwrap();
        assert_eq!(a1.sha256_hex, a2.sha256_hex);
        assert_eq!(a1.twin_seed, a2.twin_seed);

        // SAH-BVH raycast + preemption check
        let hit = a1.bvh.raycast([0.0, 0.9, -2.0], [0.0, 0.0, 1.0], 10.0);
        assert!(hit.is_some(), "expected BVH ray hit on torso");
        let abort = Arc::new(AtomicBool::new(true));
        let rays = vec![([0.0, 0.9, -2.0], [0.0, 0.0, 1.0], 10.0); 128];
        let preempted = a1.bvh.raycast_batch_preemptible(&rays, &abort);
        assert_eq!(preempted, Err(SolidCraftError::Cancelled));

        // SparseBrickSdf accuracy check on head sphere center (0, 1.320, 0) XR
        let d_surface = a1.brick_sdf.sample_m([0.0, 1.320 + 0.115, 0.0]);
        assert!(d_surface.abs() < 0.03, "sparse SDF surface distance err: {d_surface}");
        assert!(a1.brick_sdf.brick_count() > 0);
    }

    #[test]
    fn hazard_guard_and_fuel_exhaustion_fail_closed_without_panic() {
        let mut low_fuel = FuelAndCancelToken::new(3);
        let mut dag = ParamDag::new();
        dag.define("a", ParamExpr::Constant(10.0)).unwrap();
        dag.define("b", ParamExpr::Linear { input: "a".into(), scale: 2.0, offset: 1.0 }).unwrap();
        dag.define("c", ParamExpr::Sum(vec!["a".into(), "b".into()])).unwrap();
        dag.define("d", ParamExpr::Alias("c".into())).unwrap();
        assert!(matches!(dag.evaluate_all(&mut low_fuel), Err(SolidCraftError::FuelExhausted { .. })));

        let weak_guard = MonotonicHazardGuard {
            req_depth_ack: 1,
            operator_id: "op_01".into(),
            allow_stage_blackout_bypass: false,
        };
        assert!(matches!(
            audit_ghost_proxy_7rules(SolidVolumeKind::GhostProxyObb, 99.0, &weak_guard),
            Err(SolidCraftError::HazardGuardBlocked { .. })
        ));
        let strong_guard = MonotonicHazardGuard {
            req_depth_ack: 2,
            operator_id: "op_01".into(),
            allow_stage_blackout_bypass: false,
        };
        let gp = audit_ghost_proxy_7rules(SolidVolumeKind::VirtualInteractionObb, 99.0, &strong_guard).unwrap();
        assert_eq!(gp.clamped_overlap_mm, 25.0);
        assert!(!gp.l1_safety_park_linked);
    }

    #[test]
    fn sketch2d_solves_triangle_constraints() {
        let mut sk = Sketch2D::default();
        sk.add_point(SketchPoint2D { id: 0, x_mm: 0.0, y_mm: 0.0, fixed: true });
        sk.add_point(SketchPoint2D { id: 1, x_mm: 120.0, y_mm: 5.0, fixed: false });
        sk.add_point(SketchPoint2D { id: 2, x_mm: 110.0, y_mm: 95.0, fixed: false });
        sk.add_constraint(SketchConstraint::Horizontal { a: 0, b: 1 });
        sk.add_constraint(SketchConstraint::Distance { a: 0, b: 1, dist_mm: 100.0 });
        sk.add_constraint(SketchConstraint::Vertical { a: 1, b: 2 });
        sk.add_constraint(SketchConstraint::Distance { a: 1, b: 2, dist_mm: 80.0 });
        let mut tok = FuelAndCancelToken::default();
        let rep = sk.solve(40, 1e-4, &mut tok).unwrap();
        assert!(rep.converged, "{rep:?}");
        assert!((sk.points[&1].x_mm - 100.0).abs() < 1e-3);
        assert!(sk.points[&1].y_mm.abs() < 1e-3);
        assert!((sk.points[&2].x_mm - 100.0).abs() < 1e-3);
        assert!((sk.points[&2].y_mm - 80.0).abs() < 1e-3);
    }

    #[test]
    fn slender_commit_box_meets_ruppert_25deg_min_angle() {
        let part = BrepPartSpec {
            part_id: "slender_carriage".into(),
            face_base_id: 400,
            matte_id: SemanticMatteId::new(2).unwrap(),
            face_roi_mask: false,
            is_rigid: true,
            density_kg_m3: 7_850.0,
            rgba: [150, 160, 170, 255],
            blend: None,
            primitive: SolidPrimitive::BoxMm {
                center_mm: [0.0, 0.0, 50.0],
                size_mm: [1_000.0, 25.0, 25.0],
            },
        };
        let mut tok = FuelAndCancelToken::default();
        let mesh = tessellate_part(&part, TessellationTier::CommitRuppertDelaunay, &mut tok)
            .expect("slender 40:1 carriage box must pass Ruppert 25-deg check");
        assert!(
            mesh.min_angle_deg >= 25.0,
            "expected min_angle_deg >= 25.0, got {}",
            mesh.min_angle_deg
        );
        assert_eq!(mesh.non_manifold_edges, 0);
    }
}
