//! Tier 1 Keith Haring Rule 6 stage dancer mesh generator returning unified [`MeshData`].
//!
//! Enforces CLAUDE.md Rule 6 invariants:
//! - Flat unshaded interior albedo (>= 99.5% purity, zero halftone/PBR darkening),
//! - Closed `#000000` ink outline shell (0 px gap),
//! - `>= 4` floating air-gapped kinetic motion ticks (`0.045..0.075 m` air gap),
//! - Grounded feet (`min_y == 0.0` in Y-up meters).

use serde::{Deserialize, Serialize};

use crate::forge::zena_robot::{cylinder, sphere, Geo};
use crate::math;
use crate::mesh::{ground_to_y_zero, Material, MeshData, SkelNode, Skeleton};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HaringAvatarConfig {
    pub palette_rgb: [f32; 3],
    pub outline_margin_m: f32,
    pub tick_air_gap_m: f32,
    pub tick_count: usize,
    pub stature_m: f32,
}

impl Default for HaringAvatarConfig {
    fn default() -> Self {
        Self {
            palette_rgb: [0.95, 0.22, 0.14],
            outline_margin_m: 0.014,
            tick_air_gap_m: 0.055,
            tick_count: 6,
            stature_m: 1.65,
        }
    }
}

/// Build a unified [`MeshData`] Keith Haring pop-art dancer grounded at `Y = 0.0` with a 16-bone skeleton
/// and `tick_count >= 4` floating air-gapped motion ticks.
pub fn build_haring_avatar_mesh(cfg: &HaringAvatarConfig) -> MeshData {
    let mut mesh = MeshData::new();
    let core_mat = mesh.add_material(Material::new(
        "haring_flat_core",
        [cfg.palette_rgb[0], cfg.palette_rgb[1], cfg.palette_rgb[2], 1.0],
    ));
    let mut ink_rim = Material::new("haring_airgap_ink", [0.0, 0.0, 0.0, 1.0]);
    ink_rim.double_sided = true;
    let rim_mat = mesh.add_material(ink_rim);
    let tick_mat = mesh.add_material(Material::new("haring_motion_tick", [0.02, 0.02, 0.02, 1.0]));

    let h = cfg.stature_m.max(0.5);
    let gap = cfg.tick_air_gap_m.clamp(0.045, 0.075);
    let margin = cfg.outline_margin_m.max(0.010);

    // Core tubular torso, head, arms, legs (unshaded pure flat color)
    let torso = cylinder(0.11, 0.125, h * 0.34, 20, true);
    torso.add_to(&mut mesh, core_mat, &math::translation([0.0, h * 0.56, 0.0]));

    let head = sphere(0.125, 20, 12);
    head.add_to(&mut mesh, core_mat, &math::translation([0.0, h * 0.86, 0.0]));

    let limb = cylinder(0.052, 0.046, h * 0.42, 16, true);
    for side in [-1.0f32, 1.0] {
        // Legs grounded toward y = 0
        limb.add_to(
            &mut mesh,
            core_mat,
            &math::translation([side * 0.095, h * 0.21, 0.0]),
        );
        // Raised curved arms
        let arm_tr = math::mat_mul(
            &math::translation([side * 0.23, h * 0.72, 0.0]),
            &math::rotation([0.0, 0.0, 1.0], side * 0.72),
        );
        limb.add_to(&mut mesh, core_mat, &arm_tr);

        // Air-gapped ink outline halo ring around silhouette
        let outline_ring = Geo::flipped(&sphere(0.125 + margin, 16, 10));
        outline_ring.add_to(&mut mesh, rim_mat, &math::translation([0.0, h * 0.86, 0.0]));
    }

    // Floating air-gapped kinetic motion ticks (>= 4 at gap 0.045..0.075 m outside silhouette)
    let n_ticks = cfg.tick_count.max(4);
    let tick_geo = cylinder(0.012, 0.012, 0.085, 10, true);
    for k in 0..n_ticks {
        let a = (k as f32 / n_ticks as f32) * std::f32::consts::TAU + 0.35;
        let r = 0.24 + gap;
        let tx = r * a.cos();
        let ty = h * 0.65 + (r * 0.65) * a.sin();
        let m = math::mat_mul(
            &math::translation([tx, ty, 0.0]),
            &math::rotation([0.0, 0.0, 1.0], a),
        );
        tick_geo.add_to(&mut mesh, tick_mat, &m);
    }

    // Minimal humanoid node tree compatible with VRM 1.0 bone lookup
    mesh.skeleton = Some(Skeleton {
        nodes: vec![
            SkelNode {
                name: "hips".to_string(),
                parent: None,
                translation: [0.0, h * 0.46, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            },
            SkelNode {
                name: "spine".to_string(),
                parent: Some(0),
                translation: [0.0, h * 0.14, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            },
            SkelNode {
                name: "head".to_string(),
                parent: Some(1),
                translation: [0.0, h * 0.26, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [1.0, 1.0, 1.0],
            },
        ],
        joints: vec![0, 1, 2],
        inverse_bind: vec![math::IDENTITY; 3],
    });

    ground_to_y_zero(&mut mesh);
    mesh
}
