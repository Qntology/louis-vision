use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::accel::{FlatSahBvh32B, SparseBrickSdf, TriPrim};
use crate::brep::BrepPartSpec;
use crate::budget::FuelAndCancelToken;
use crate::coord_seam::cad_mm_to_xr_m;
use crate::det_math::derive_twin_seed;
use crate::hazard::{A11yAnchor3D, MonotonicHazardGuard};
use crate::mass_props::{DualMassPropsAuditor, DualMassPropsReport};
use crate::tessellate::{tessellate_part, TessellatedCadMesh, TessellationTier};
use crate::SolidCraftError;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkSnapshot {
    pub part_id: String,
    pub is_rigid: bool,
    pub mass_kg: f64,
    pub com_xr_m: [f64; 3],
    pub com_flu_m: [f64; 3],
    pub inertia_xr_sym6: [f64; 6],
    pub inertia_flu_sym6: [f64; 6],
    pub matte_id: u8,
}

/// Canonical deterministic physics snapshot emitted from `lv-solidcraft` (`BTreeMap` ordered).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DeterministicPhysicsSnapshot {
    pub asset_name: String,
    pub twin_seed: u64,
    pub total_mass_kg: f64,
    pub links: BTreeMap<String, LinkSnapshot>,
    pub sha256_hex: String,
}

/// Complete compiled SolidCraft in-process CAD asset (`0.0 MB` VRAM).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompiledSolidAsset {
    pub asset_name: String,
    pub twin_seed: u64,
    pub sha256_hex: String,
    pub tier: TessellationTier,
    pub vram_mb: f32,
    pub meshes: Vec<TessellatedCadMesh>,
    pub mass_reports: Vec<DualMassPropsReport>,
    pub bvh: FlatSahBvh32B,
    pub brick_sdf: SparseBrickSdf,
    pub a11y_anchors: Vec<A11yAnchor3D>,
    pub physics_snapshot: DeterministicPhysicsSnapshot,
}

pub fn compile_solid_assembly(
    asset_name: &str,
    parts: &[BrepPartSpec],
    params: &BTreeMap<String, f64>,
    tier: TessellationTier,
    guard: &MonotonicHazardGuard,
    token: &mut FuelAndCancelToken,
) -> Result<CompiledSolidAsset, SolidCraftError> {
    guard.validate()?;
    if parts.is_empty() {
        return Err(SolidCraftError::InvalidDimension(
            "assembly requires at least one B-Rep part".into(),
        ));
    }

    let mut canonical_parts: Vec<&BrepPartSpec> = parts.iter().collect();
    canonical_parts.sort_by(|a, b| a.part_id.cmp(&b.part_id));

    let rel_tol = match tier {
        TessellationTier::InteractiveCoonsPreview => 0.05,
        TessellationTier::CommitRuppertDelaunay => 1e-3,
    };

    let mut meshes = Vec::with_capacity(canonical_parts.len());
    let mut mass_reports = Vec::with_capacity(canonical_parts.len());
    let mut bvh_prims = Vec::new();
    let mut links = BTreeMap::new();
    let mut total_mass_kg = 0.0;
    let mut anchors = Vec::with_capacity(canonical_parts.len());
    let mut mn_xr = [f32::INFINITY; 3];
    let mut mx_xr = [f32::NEG_INFINITY; 3];

    for (slot_idx, part) in canonical_parts.iter().enumerate() {
        let mesh = tessellate_part(part, tier, token)?;
        let report = DualMassPropsAuditor::audit(part, &mesh, rel_tol)?;
        total_mass_kg += report.analytic_mass_kg;

        for &[ia, ib, ic] in &mesh.indices {
            let (Some(&va), Some(&vb), Some(&vc)) = (
                mesh.vertices_mm.get(ia as usize),
                mesh.vertices_mm.get(ib as usize),
                mesh.vertices_mm.get(ic as usize),
            ) else {
                continue;
            };
            let xa = cad_mm_to_xr_m(va);
            let xb = cad_mm_to_xr_m(vb);
            let xc = cad_mm_to_xr_m(vc);
            for p in [xa, xb, xc] {
                mn_xr[0] = mn_xr[0].min(p[0] as f32);
                mn_xr[1] = mn_xr[1].min(p[1] as f32);
                mn_xr[2] = mn_xr[2].min(p[2] as f32);
                mx_xr[0] = mx_xr[0].max(p[0] as f32);
                mx_xr[1] = mx_xr[1].max(p[1] as f32);
                mx_xr[2] = mx_xr[2].max(p[2] as f32);
            }
            bvh_prims.push(TriPrim {
                a: [xa[0] as f32, xa[1] as f32, xa[2] as f32],
                b: [xb[0] as f32, xb[1] as f32, xb[2] as f32],
                c: [xc[0] as f32, xc[1] as f32, xc[2] as f32],
                surface_id: part.matte_id.get() as u32,
            });
        }

        links.insert(
            part.part_id.clone(),
            LinkSnapshot {
                part_id: part.part_id.clone(),
                is_rigid: part.is_rigid,
                mass_kg: report.analytic_mass_kg,
                com_xr_m: report.analytic_com_xr_m,
                com_flu_m: report.analytic_com_flu_m,
                inertia_xr_sym6: report.inertia_xr_sym6,
                inertia_flu_sym6: report.inertia_flu_sym6,
                matte_id: part.matte_id.get(),
            },
        );
        anchors.push(A11yAnchor3D {
            anchor_id: format!("a11y_{}", part.part_id),
            slot_num: (slot_idx + 1) as u16,
            label: part.part_id.clone(),
            pos_xr_m: [
                report.analytic_com_xr_m[0] as f32,
                report.analytic_com_xr_m[1] as f32,
                report.analytic_com_xr_m[2] as f32,
            ],
            part_id: part.part_id.clone(),
        });
        mass_reports.push(report);
        meshes.push(mesh);
    }

    let bvh = FlatSahBvh32B::build(bvh_prims);
    let brick_sdf = SparseBrickSdf::from_sdf_fn(mn_xr, mx_xr, 0.04, 0.25, |px_xr| {
        let p_mm = crate::coord_seam::xr_m_to_cad_mm([px_xr[0] as f64, px_xr[1] as f64, px_xr[2] as f64]);
        let mut best_d = f64::INFINITY;
        for part in &canonical_parts {
            best_d = best_d.min(part.sdf_mm(p_mm));
        }
        (best_d * 1e-3) as f32
    });

    let twin_seed = derive_twin_seed(asset_name, params);
    let mut hasher = Sha256::new();
    hasher.update(asset_name.as_bytes());
    hasher.update(twin_seed.to_le_bytes());
    for (k, v) in &links {
        hasher.update(k.as_bytes());
        hasher.update(v.mass_kg.to_le_bytes());
        for c in v.inertia_xr_sym6 {
            hasher.update(c.to_le_bytes());
        }
    }
    let digest = hasher.finalize();
    let sha256_hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();

    let physics_snapshot = DeterministicPhysicsSnapshot {
        asset_name: asset_name.to_string(),
        twin_seed,
        total_mass_kg,
        links,
        sha256_hex: sha256_hex.clone(),
    };

    Ok(CompiledSolidAsset {
        asset_name: asset_name.to_string(),
        twin_seed,
        sha256_hex,
        tier,
        vram_mb: 0.0,
        meshes,
        mass_reports,
        bvh,
        brick_sdf,
        a11y_anchors: anchors,
        physics_snapshot,
    })
}
