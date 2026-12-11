use serde::{Deserialize, Serialize};

use crate::det_math::{mat3_det, mat3_mul, mat3_transpose, mat3_vec};
use crate::SolidCraftError;

pub const MM_TO_M: f64 = 1e-3;
pub const M_TO_MM: f64 = 1e3;

/// Right-handed `SO(3)` rotation from native SolidCraft CAD (`+X` anatomical left, `-Y` front, `+Z` up)
/// to XR Stage / glTF / VRM 1.0 (`+X` anatomical left, `+Y` up, `+Z` forward):
/// `(x, y, z)_CAD -> (x, z, -y)_XR`, `det = +1.0`.
pub const R_CAD_TO_XR: [[f64; 3]; 3] = [
    [1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.0, -1.0, 0.0],
];

/// Right-handed `SO(3)` rotation from native SolidCraft CAD (`+X` anatomical left, `-Y` front, `+Z` up)
/// to `sandbox-core` robot FLU (`+X` forward, `+Y` left, `+Z` up):
/// `(x, y, z)_CAD -> (-y, x, z)_FLU`, `det = +1.0`.
pub const R_CAD_TO_FLU: [[f64; 3]; 3] = [
    [0.0, -1.0, 0.0],
    [1.0, 0.0, 0.0],
    [0.0, 0.0, 1.0],
];

/// Verifies `R in SO(3)`: `|det(R) - 1| < 1e-12` and `||R^T R - I||_max < 1e-12`.
pub fn assert_so3(r: [[f64; 3]; 3]) -> Result<(), SolidCraftError> {
    let det = mat3_det(r);
    if (det - 1.0).abs() > 1e-12 {
        return Err(SolidCraftError::InvalidDimension(format!(
            "rotation determinant {det} != +1.0"
        )));
    }
    let rt_r = mat3_mul(mat3_transpose(r), r);
    for (i, row) in rt_r.iter().enumerate() {
        for (j, val) in row.iter().enumerate() {
            let expected = if i == j { 1.0 } else { 0.0 };
            if (val - expected).abs() > 1e-12 {
                return Err(SolidCraftError::InvalidDimension(format!(
                    "rotation not orthogonal at ({i},{j}): {val}"
                )));
            }
        }
    }
    Ok(())
}

#[inline]
pub fn cad_mm_to_xr_m(p_mm: [f64; 3]) -> [f64; 3] {
    let v = mat3_vec(R_CAD_TO_XR, p_mm);
    [v[0] * MM_TO_M, v[1] * MM_TO_M, v[2] * MM_TO_M]
}

#[inline]
pub fn xr_m_to_cad_mm(p_xr: [f64; 3]) -> [f64; 3] {
    let v = mat3_vec(mat3_transpose(R_CAD_TO_XR), p_xr);
    [v[0] * M_TO_MM, v[1] * M_TO_MM, v[2] * M_TO_MM]
}

#[inline]
pub fn cad_mm_to_flu_m(p_mm: [f64; 3]) -> [f64; 3] {
    let v = mat3_vec(R_CAD_TO_FLU, p_mm);
    [v[0] * MM_TO_M, v[1] * MM_TO_M, v[2] * MM_TO_M]
}

#[inline]
pub fn flu_m_to_cad_mm(p_flu: [f64; 3]) -> [f64; 3] {
    let v = mat3_vec(mat3_transpose(R_CAD_TO_FLU), p_flu);
    [v[0] * M_TO_MM, v[1] * M_TO_MM, v[2] * M_TO_MM]
}

#[inline]
pub fn dir_cad_to_xr(d: [f64; 3]) -> [f64; 3] {
    mat3_vec(R_CAD_TO_XR, d)
}

#[inline]
pub fn dir_cad_to_flu(d: [f64; 3]) -> [f64; 3] {
    mat3_vec(R_CAD_TO_FLU, d)
}

/// Symmetric 6-component inertia tensor `[ixx, iyy, izz, ixy, ixz, iyz]`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InertiaSym6 {
    pub ixx: f64,
    pub iyy: f64,
    pub izz: f64,
    pub ixy: f64,
    pub ixz: f64,
    pub iyz: f64,
}

impl InertiaSym6 {
    pub fn from_array(v: [f64; 6]) -> Self {
        Self {
            ixx: v[0],
            iyy: v[1],
            izz: v[2],
            ixy: v[3],
            ixz: v[4],
            iyz: v[5],
        }
    }

    pub fn to_array(self) -> [f64; 6] {
        [self.ixx, self.iyy, self.izz, self.ixy, self.ixz, self.iyz]
    }

    pub fn to_mat3(self) -> [[f64; 3]; 3] {
        [
            [self.ixx, self.ixy, self.ixz],
            [self.ixy, self.iyy, self.iyz],
            [self.ixz, self.iyz, self.izz],
        ]
    }

    pub fn from_mat3(m: [[f64; 3]; 3]) -> Self {
        Self {
            ixx: m[0][0],
            iyy: m[1][1],
            izz: m[2][2],
            ixy: 0.5 * (m[0][1] + m[1][0]),
            ixz: 0.5 * (m[0][2] + m[2][0]),
            iyz: 0.5 * (m[1][2] + m[2][1]),
        }
    }

    /// Similarity transform `I' = scale * R * I * R^T`.
    pub fn similarity_transform(self, r: [[f64; 3]; 3], scale: f64) -> Self {
        let m = self.to_mat3();
        let rotated = mat3_mul(mat3_mul(r, m), mat3_transpose(r));
        let mut s = Self::from_mat3(rotated);
        s.ixx *= scale;
        s.iyy *= scale;
        s.izz *= scale;
        s.ixy *= scale;
        s.ixz *= scale;
        s.iyz *= scale;
        s
    }

    /// Computes exact minimum eigenvalue via 3x3 cyclic Jacobi iteration (24 sweeps).
    pub fn min_eigenvalue(self) -> f64 {
        let mut a = self.to_mat3();
        for _ in 0..24 {
            for &(p, q) in &[(0usize, 1usize), (0, 2), (1, 2)] {
                let apq = get_m(&a, p, q);
                if apq.abs() < 1e-18 {
                    continue;
                }
                let app = get_m(&a, p, p);
                let aqq = get_m(&a, q, q);
                let tau = (aqq - app) / (2.0 * apq);
                let t = if tau >= 0.0 {
                    1.0 / (tau + (1.0 + tau * tau).sqrt())
                } else {
                    -1.0 / (-tau + (1.0 + tau * tau).sqrt())
                };
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = t * c;

                set_m(&mut a, p, p, app - t * apq);
                set_m(&mut a, q, q, aqq + t * apq);
                set_m(&mut a, p, q, 0.0);
                set_m(&mut a, q, p, 0.0);

                for k in 0..3 {
                    if k != p && k != q {
                        let akp = get_m(&a, k, p);
                        let akq = get_m(&a, k, q);
                        let np = c * akp - s * akq;
                        let nq = s * akp + c * akq;
                        set_m(&mut a, k, p, np);
                        set_m(&mut a, p, k, np);
                        set_m(&mut a, k, q, nq);
                        set_m(&mut a, q, k, nq);
                    }
                }
            }
        }
        a[0][0].min(a[1][1]).min(a[2][2])
    }
}

#[inline]
fn get_m(m: &[[f64; 3]; 3], r: usize, c: usize) -> f64 {
    m.get(r).and_then(|row| row.get(c)).copied().unwrap_or(0.0)
}

#[inline]
fn set_m(m: &mut [[f64; 3]; 3], r: usize, c: usize, val: f64) {
    if let Some(slot) = m.get_mut(r).and_then(|row| row.get_mut(c)) {
        *slot = val;
    }
}

pub fn transform_inertia_sym6_to_xr(i_cad_kg_mm2: InertiaSym6) -> InertiaSym6 {
    i_cad_kg_mm2.similarity_transform(R_CAD_TO_XR, 1e-6)
}

pub fn transform_inertia_sym6_to_flu(i_cad_kg_mm2: InertiaSym6) -> InertiaSym6 {
    i_cad_kg_mm2.similarity_transform(R_CAD_TO_FLU, 1e-6)
}

pub fn transform_inertia_mm5_rho_to_xr(i_mm5: InertiaSym6, rho_kg_m3: f64) -> InertiaSym6 {
    i_mm5.similarity_transform(R_CAD_TO_XR, rho_kg_m3 * 1e-15)
}

pub fn transform_inertia_mm5_rho_to_flu(i_mm5: InertiaSym6, rho_kg_m3: f64) -> InertiaSym6 {
    i_mm5.similarity_transform(R_CAD_TO_FLU, rho_kg_m3 * 1e-15)
}
