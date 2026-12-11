use serde::{Deserialize, Serialize};

use crate::brep::BrepPartSpec;
use crate::coord_seam::{
    cad_mm_to_flu_m, cad_mm_to_xr_m, transform_inertia_mm5_rho_to_flu, transform_inertia_mm5_rho_to_xr,
    transform_inertia_sym6_to_flu, transform_inertia_sym6_to_xr, InertiaSym6,
};
use crate::det_math::{cross3, dot3, sub3};
use crate::tessellate::TessellatedCadMesh;
use crate::SolidCraftError;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DualMassPropsReport {
    pub part_id: String,
    pub analytic_mass_kg: f64,
    pub mesh_mass_kg: f64,
    pub analytic_com_xr_m: [f64; 3],
    pub mesh_com_xr_m: [f64; 3],
    pub analytic_com_flu_m: [f64; 3],
    pub inertia_xr_sym6: [f64; 6],
    pub inertia_flu_sym6: [f64; 6],
    pub rel_volume_err: f64,
    pub rel_inertia_err: f64,
    pub min_eigenvalue: f64,
    pub passed: bool,
}

/// Computes divergence-theorem volume, CoM, and volume-inertia tensor `(mm^5)` around CoM
/// from a closed triangular mesh (Eberly / Mirtich signed tetrahedron integration).
pub fn compute_mesh_volume_and_inertia_mm(
    verts_mm: &[[f64; 3]],
    tris: &[[u32; 3]],
) -> (f64, [f64; 3], InertiaSym6) {
    let mut vol6 = 0.0f64;
    let mut mom1 = [0.0f64; 3];

    for &[ia, ib, ic] in tris {
        let (Some(&a), Some(&b), Some(&c)) = (
            verts_mm.get(ia as usize),
            verts_mm.get(ib as usize),
            verts_mm.get(ic as usize),
        ) else {
            continue;
        };
        let dv6 = dot3(a, cross3(b, c));
        vol6 += dv6;
        mom1[0] += dv6 * (a[0] + b[0] + c[0]);
        mom1[1] += dv6 * (a[1] + b[1] + c[1]);
        mom1[2] += dv6 * (a[2] + b[2] + c[2]);
    }
    let vol = (vol6 / 6.0).abs().max(1e-12);
    let sign = if vol6 < 0.0 { -1.0 } else { 1.0 };
    let com = [
        sign * mom1[0] / (4.0 * 6.0 * vol),
        sign * mom1[1] / (4.0 * 6.0 * vol),
        sign * mom1[2] / (4.0 * 6.0 * vol),
    ];

    // Second moments around CoM (in mm^5)
    let mut cxx = 0.0f64;
    let mut cyy = 0.0f64;
    let mut czz = 0.0f64;
    let mut cxy = 0.0f64;
    let mut cxz = 0.0f64;
    let mut cyz = 0.0f64;

    for &[ia, ib, ic] in tris {
        let (Some(&va), Some(&vb), Some(&vc)) = (
            verts_mm.get(ia as usize),
            verts_mm.get(ib as usize),
            verts_mm.get(ic as usize),
        ) else {
            continue;
        };
        let a = sub3(va, com);
        let b = sub3(vb, com);
        let c = sub3(vc, com);
        let dv6 = sign * dot3(a, cross3(b, c));
        let factor = dv6 / 120.0;
        cxx += factor * (a[0] * a[0] + b[0] * b[0] + c[0] * c[0] + (a[0] + b[0] + c[0]).powi(2));
        cyy += factor * (a[1] * a[1] + b[1] * b[1] + c[1] * c[1] + (a[1] + b[1] + c[1]).powi(2));
        czz += factor * (a[2] * a[2] + b[2] * b[2] + c[2] * c[2] + (a[2] + b[2] + c[2]).powi(2));
        cxy += factor
            * (2.0 * (a[0] * a[1] + b[0] * b[1] + c[0] * c[1])
                + a[0] * b[1]
                + a[1] * b[0]
                + b[0] * c[1]
                + b[1] * c[0]
                + c[0] * a[1]
                + c[1] * a[0]);
        cxz += factor
            * (2.0 * (a[0] * a[2] + b[0] * b[2] + c[0] * c[2])
                + a[0] * b[2]
                + a[2] * b[0]
                + b[0] * c[2]
                + b[2] * c[0]
                + c[0] * a[2]
                + c[2] * a[0]);
        cyz += factor
            * (2.0 * (a[1] * a[2] + b[1] * b[2] + c[1] * c[2])
                + a[1] * b[2]
                + a[2] * b[1]
                + b[1] * c[2]
                + b[2] * c[1]
                + c[1] * a[2]
                + c[2] * a[1]);
    }
    let inertia_mm5 = InertiaSym6::from_array([
        cyy + czz,
        cxx + czz,
        cxx + cyy,
        -cxy,
        -cxz,
        -cyz,
    ]);
    (vol, com, inertia_mm5)
}

pub struct DualMassPropsAuditor;

impl DualMassPropsAuditor {
    pub fn audit(
        part: &BrepPartSpec,
        mesh: &TessellatedCadMesh,
        rel_tol: f64,
    ) -> Result<DualMassPropsReport, SolidCraftError> {
        let (a_vol, a_mass, a_com_mm, a_inertia_cad) = part.analytic_mass_props();
        let a_ixr = transform_inertia_sym6_to_xr(a_inertia_cad);
        let a_iflu = transform_inertia_sym6_to_flu(a_inertia_cad);

        let (m_vol, m_com_mm, m_imm5) =
            compute_mesh_volume_and_inertia_mm(&mesh.vertices_mm, &mesh.indices);
        let m_mass = m_vol * part.density_kg_m3 * 1e-9;
        let m_ixr = transform_inertia_mm5_rho_to_xr(m_imm5, part.density_kg_m3);
        let _m_iflu = transform_inertia_mm5_rho_to_flu(m_imm5, part.density_kg_m3);

        let rel_volume_err = ((m_vol - a_vol) / a_vol.max(1e-9)).abs();
        let trace_a = (a_ixr.ixx + a_ixr.iyy + a_ixr.izz).max(1e-12);
        let diff_norm = ((m_ixr.ixx - a_ixr.ixx).powi(2)
            + (m_ixr.iyy - a_ixr.iyy).powi(2)
            + (m_ixr.izz - a_ixr.izz).powi(2))
        .sqrt();
        let rel_inertia_err = diff_norm / trace_a;
        let min_eigenvalue = m_ixr.min_eigenvalue().min(a_ixr.min_eigenvalue());
        let passed =
            rel_volume_err <= rel_tol && rel_inertia_err <= rel_tol * 2.0 && min_eigenvalue > 0.0;

        if !passed {
            return Err(SolidCraftError::MassPropsMismatch {
                part_id: part.part_id.clone(),
                rel_vol_err: rel_volume_err,
                rel_inertia_err,
            });
        }

        Ok(DualMassPropsReport {
            part_id: part.part_id.clone(),
            analytic_mass_kg: a_mass,
            mesh_mass_kg: m_mass,
            analytic_com_xr_m: cad_mm_to_xr_m(a_com_mm),
            mesh_com_xr_m: cad_mm_to_xr_m(m_com_mm),
            analytic_com_flu_m: cad_mm_to_flu_m(a_com_mm),
            inertia_xr_sym6: a_ixr.to_array(),
            inertia_flu_sym6: a_iflu.to_array(),
            rel_volume_err,
            rel_inertia_err,
            min_eigenvalue,
            passed,
        })
    }
}
