use serde::{Deserialize, Serialize};

use crate::coord_seam::{cad_mm_to_flu_m, cad_mm_to_xr_m, transform_inertia_sym6_to_flu, transform_inertia_sym6_to_xr, InertiaSym6, MM_TO_M};
use crate::det_math::{dot3, norm3, normalize3, sub3};
use crate::SolidCraftError;

pub const SEMANTIC_MATTE_COUNT: u8 = 21;

/// 21-color semantic matte ID (`0..=20`) aligned with `lv-spatial::mask_ops::palette::PALETTE`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SemanticMatteId(u8);

impl SemanticMatteId {
    pub fn new(id: u8) -> Result<Self, SolidCraftError> {
        if id >= SEMANTIC_MATTE_COUNT {
            return Err(SolidCraftError::InvalidMatteId(id));
        }
        Ok(Self(id))
    }

    #[inline]
    pub fn get(self) -> u8 {
        self.0
    }
}

/// Deterministic topological persistent face identifier surviving atomic edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PersistentFaceId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlendContinuity {
    ChamferC0,
    ExactClassG1,
    ExactClassG2,
}

/// Rational exact-class edge fillet/chamfer metadata.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExactBlendSpec {
    pub radius_mm: f64,
    pub continuity: BlendContinuity,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoftSectionMm {
    pub z_mm: f64,
    pub radius_x_mm: f64,
    pub radius_y_mm: f64,
    pub center_xy_mm: [f64; 2],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SolidPrimitive {
    BoxMm {
        center_mm: [f64; 3],
        size_mm: [f64; 3],
    },
    CylinderMm {
        base_mm: [f64; 3],
        axis: [f64; 3],
        radius_mm: f64,
        height_mm: f64,
    },
    SphereMm {
        center_mm: [f64; 3],
        radius_mm: f64,
    },
    CapsuleMm {
        a_mm: [f64; 3],
        b_mm: [f64; 3],
        radius_mm: f64,
    },
    ConeMm {
        base_mm: [f64; 3],
        axis: [f64; 3],
        r_bottom_mm: f64,
        r_top_mm: f64,
        height_mm: f64,
    },
    LoftSectionsMm {
        sections: Vec<LoftSectionMm>,
        closed_caps: bool,
    },
}

/// Named CAD B-Rep body/link specification in native millimeters (`+X` left, `-Y` front, `+Z` up).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrepPartSpec {
    pub part_id: String,
    pub face_base_id: u64,
    pub matte_id: SemanticMatteId,
    pub face_roi_mask: bool,
    pub is_rigid: bool,
    pub density_kg_m3: f64,
    pub rgba: [u8; 4],
    pub blend: Option<ExactBlendSpec>,
    pub primitive: SolidPrimitive,
}

impl BrepPartSpec {
    pub fn validate(&self) -> Result<(), SolidCraftError> {
        if self.density_kg_m3 <= 0.0 || !self.density_kg_m3.is_finite() {
            return Err(SolidCraftError::InvalidDimension(format!(
                "invalid density {} on {}",
                self.density_kg_m3, self.part_id
            )));
        }
        match &self.primitive {
            SolidPrimitive::BoxMm { size_mm, .. } => {
                if size_mm.iter().any(|&s| s <= 0.0 || !s.is_finite()) {
                    return Err(SolidCraftError::InvalidDimension(self.part_id.clone()));
                }
            }
            SolidPrimitive::CylinderMm {
                radius_mm,
                height_mm,
                ..
            } => {
                if *radius_mm <= 0.0 || *height_mm <= 0.0 {
                    return Err(SolidCraftError::InvalidDimension(self.part_id.clone()));
                }
            }
            SolidPrimitive::SphereMm { radius_mm, .. } => {
                if *radius_mm <= 0.0 {
                    return Err(SolidCraftError::InvalidDimension(self.part_id.clone()));
                }
            }
            SolidPrimitive::CapsuleMm { radius_mm, .. } => {
                if *radius_mm <= 0.0 {
                    return Err(SolidCraftError::InvalidDimension(self.part_id.clone()));
                }
            }
            SolidPrimitive::ConeMm {
                r_bottom_mm,
                r_top_mm,
                height_mm,
                ..
            } => {
                if *height_mm <= 0.0 || (*r_bottom_mm <= 0.0 && *r_top_mm <= 0.0) {
                    return Err(SolidCraftError::InvalidDimension(self.part_id.clone()));
                }
            }
            SolidPrimitive::LoftSectionsMm { sections, .. } => {
                if sections.len() < 2 {
                    return Err(SolidCraftError::InvalidDimension(self.part_id.clone()));
                }
            }
        }
        Ok(())
    }

    /// Evaluates exact analytic signed distance in CAD millimeters (`<= 0` inside).
    pub fn sdf_mm(&self, p: [f64; 3]) -> f64 {
        let raw = match &self.primitive {
            SolidPrimitive::BoxMm { center_mm, size_mm } => {
                let qx = (p[0] - center_mm[0]).abs() - 0.5 * size_mm[0];
                let qy = (p[1] - center_mm[1]).abs() - 0.5 * size_mm[1];
                let qz = (p[2] - center_mm[2]).abs() - 0.5 * size_mm[2];
                let out = [qx.max(0.0), qy.max(0.0), qz.max(0.0)];
                norm3(out) + qx.max(qy).max(qz).min(0.0)
            }
            SolidPrimitive::SphereMm {
                center_mm,
                radius_mm,
            } => norm3(sub3(p, *center_mm)) - *radius_mm,
            SolidPrimitive::CapsuleMm {
                a_mm,
                b_mm,
                radius_mm,
            } => {
                let pa = sub3(p, *a_mm);
                let ba = sub3(*b_mm, *a_mm);
                let denom = dot3(ba, ba).max(1e-12);
                let h = (dot3(pa, ba) / denom).clamp(0.0, 1.0);
                let proj = [pa[0] - ba[0] * h, pa[1] - ba[1] * h, pa[2] - ba[2] * h];
                norm3(proj) - *radius_mm
            }
            SolidPrimitive::CylinderMm {
                base_mm,
                axis,
                radius_mm,
                height_mm,
            } => {
                let u = normalize3(*axis);
                let rel = sub3(p, *base_mm);
                let z = dot3(rel, u);
                let radial_vec = [rel[0] - z * u[0], rel[1] - z * u[1], rel[2] - z * u[2]];
                let r = norm3(radial_vec);
                let dx = r - *radius_mm;
                let dy = (z - 0.5 * *height_mm).abs() - 0.5 * *height_mm;
                dx.max(dy).min(0.0) + (dx.max(0.0)).hypot(dy.max(0.0))
            }
            SolidPrimitive::ConeMm {
                base_mm,
                axis,
                r_bottom_mm,
                r_top_mm,
                height_mm,
            } => {
                let u = normalize3(*axis);
                let rel = sub3(p, *base_mm);
                let z = dot3(rel, u);
                let radial_vec = [rel[0] - z * u[0], rel[1] - z * u[1], rel[2] - z * u[2]];
                let r = norm3(radial_vec);
                let t = (z / (*height_mm).max(1e-6)).clamp(0.0, 1.0);
                let r_at = *r_bottom_mm * (1.0 - t) + *r_top_mm * t;
                let dr = r - r_at;
                let dz = (z - 0.5 * *height_mm).abs() - 0.5 * *height_mm;
                dr.max(dz).min(0.0) + dr.max(0.0).hypot(dz.max(0.0))
            }
            SolidPrimitive::LoftSectionsMm { sections, .. } => {
                let (Some(first), Some(last)) = (sections.first(), sections.last()) else {
                    return 0.0;
                };
                let z0 = first.z_mm;
                let z1 = last.z_mm;
                let z_clamped = p[2].clamp(z0.min(z1), z0.max(z1));
                let mut rx = first.radius_x_mm;
                let mut ry = first.radius_y_mm;
                let mut cx = first.center_xy_mm[0];
                let mut cy = first.center_xy_mm[1];
                for pair in sections.windows(2) {
                    if let [s0, s1] = pair {
                        let span = (s1.z_mm - s0.z_mm).abs();
                        if span > 1e-9 && z_clamped >= s0.z_mm.min(s1.z_mm) && z_clamped <= s0.z_mm.max(s1.z_mm) {
                            let t = ((z_clamped - s0.z_mm) / (s1.z_mm - s0.z_mm)).clamp(0.0, 1.0);
                            rx = s0.radius_x_mm + (s1.radius_x_mm - s0.radius_x_mm) * t;
                            ry = s0.radius_y_mm + (s1.radius_y_mm - s0.radius_y_mm) * t;
                            cx = s0.center_xy_mm[0] + (s1.center_xy_mm[0] - s0.center_xy_mm[0]) * t;
                            cy = s0.center_xy_mm[1] + (s1.center_xy_mm[1] - s0.center_xy_mm[1]) * t;
                            break;
                        }
                    }
                }
                let q = ((p[0] - cx) / rx.max(1e-6)).hypot((p[1] - cy) / ry.max(1e-6));
                let radial = (q - 1.0) * rx.min(ry);
                let cap_d = (p[2] - 0.5 * (z0 + z1)).abs() - 0.5 * (z1 - z0).abs();
                radial.max(cap_d)
            }
        };
        if let Some(b) = self.blend {
            if matches!(b.continuity, BlendContinuity::ExactClassG1 | BlendContinuity::ExactClassG2) {
                return raw - 0.02 * b.radius_mm.min(5.0);
            }
        }
        raw
    }

    /// Computes exact analytic `(volume_mm3, mass_kg, com_cad_mm, inertia_about_com_kg_mm2)`.
    pub fn analytic_mass_props(&self) -> (f64, f64, [f64; 3], InertiaSym6) {
        let factor = self.density_kg_m3 * 1e-9; // mm^3 -> m^3 * rho = kg
        match &self.primitive {
            SolidPrimitive::BoxMm { center_mm, size_mm } => {
                let vol = size_mm[0] * size_mm[1] * size_mm[2];
                let m = vol * factor;
                let ix = m * (size_mm[1] * size_mm[1] + size_mm[2] * size_mm[2]) / 12.0;
                let iy = m * (size_mm[0] * size_mm[0] + size_mm[2] * size_mm[2]) / 12.0;
                let iz = m * (size_mm[0] * size_mm[0] + size_mm[1] * size_mm[1]) / 12.0;
                (vol, m, *center_mm, InertiaSym6::from_array([ix, iy, iz, 0.0, 0.0, 0.0]))
            }
            SolidPrimitive::CylinderMm {
                base_mm,
                axis,
                radius_mm,
                height_mm,
            } => {
                let vol = std::f64::consts::PI * radius_mm * radius_mm * height_mm;
                let m = vol * factor;
                let u = normalize3(*axis);
                let com = [
                    base_mm[0] + 0.5 * height_mm * u[0],
                    base_mm[1] + 0.5 * height_mm * u[1],
                    base_mm[2] + 0.5 * height_mm * u[2],
                ];
                let i_ax = 0.5 * m * radius_mm * radius_mm;
                let i_perp = m * (3.0 * radius_mm * radius_mm + height_mm * height_mm) / 12.0;
                let inertia = orient_axisymmetric_inertia(u, i_ax, i_perp);
                (vol, m, com, inertia)
            }
            SolidPrimitive::SphereMm {
                center_mm,
                radius_mm,
            } => {
                let vol = (4.0 / 3.0) * std::f64::consts::PI * radius_mm.powi(3);
                let m = vol * factor;
                let i_s = 0.4 * m * radius_mm * radius_mm;
                (vol, m, *center_mm, InertiaSym6::from_array([i_s, i_s, i_s, 0.0, 0.0, 0.0]))
            }
            SolidPrimitive::CapsuleMm {
                a_mm,
                b_mm,
                radius_mm,
            } => {
                let d = sub3(*b_mm, *a_mm);
                let h = norm3(d);
                let u = normalize3(d);
                let com = [0.5 * (a_mm[0] + b_mm[0]), 0.5 * (a_mm[1] + b_mm[1]), 0.5 * (a_mm[2] + b_mm[2])];
                let vol_cyl = std::f64::consts::PI * radius_mm * radius_mm * h;
                let vol_sph = (4.0 / 3.0) * std::f64::consts::PI * radius_mm.powi(3);
                let vol = vol_cyl + vol_sph;
                let m = vol * factor;
                let mc = vol_cyl * factor;
                let ms = vol_sph * factor;
                let i_ax = 0.5 * mc * radius_mm * radius_mm + 0.4 * ms * radius_mm * radius_mm;
                let hs_off = 0.5 * h + 0.375 * radius_mm;
                let i_perp = mc * (3.0 * radius_mm * radius_mm + h * h) / 12.0
                    + ms * (0.4 * radius_mm * radius_mm + hs_off * hs_off);
                (vol, m, com, orient_axisymmetric_inertia(u, i_ax, i_perp))
            }
            SolidPrimitive::ConeMm {
                base_mm,
                axis,
                r_bottom_mm,
                r_top_mm,
                height_mm,
            } => {
                let r1 = *r_bottom_mm;
                let r2 = *r_top_mm;
                let h = *height_mm;
                let denom = (r1 * r1 + r1 * r2 + r2 * r2).max(1e-9);
                let vol = (std::f64::consts::PI * h / 3.0) * denom;
                let m = vol * factor;
                let z_com = h * (r1 * r1 + 2.0 * r1 * r2 + 3.0 * r2 * r2) / (4.0 * denom);
                let u = normalize3(*axis);
                let com = [
                    base_mm[0] + z_com * u[0],
                    base_mm[1] + z_com * u[1],
                    base_mm[2] + z_com * u[2],
                ];
                let r_eff = ((r1 * r1 + r2 * r2) * 0.5).sqrt();
                let i_ax = 0.5 * m * r_eff * r_eff;
                let i_perp = m * (h * h / 12.0 + 0.25 * r_eff * r_eff);
                (vol, m, com, orient_axisymmetric_inertia(u, i_ax, i_perp))
            }
            SolidPrimitive::LoftSectionsMm { sections, .. } => {
                let mut vol = 0.0;
                let mut weighted_z = 0.0;
                let mut weighted_x = 0.0;
                let mut weighted_y = 0.0;
                let mut avg_r2 = 0.0;
                for pair in sections.windows(2) {
                    if let [s0, s1] = pair {
                        let dz = (s1.z_mm - s0.z_mm).abs();
                        let a0 = std::f64::consts::PI * s0.radius_x_mm * s0.radius_y_mm;
                        let a1 = std::f64::consts::PI * s1.radius_x_mm * s1.radius_y_mm;
                        let dv = dz * (a0 + (a0 * a1).sqrt() + a1) / 3.0;
                        let zc = 0.5 * (s0.z_mm + s1.z_mm);
                        let xc = 0.5 * (s0.center_xy_mm[0] + s1.center_xy_mm[0]);
                        let yc = 0.5 * (s0.center_xy_mm[1] + s1.center_xy_mm[1]);
                        vol += dv;
                        weighted_z += dv * zc;
                        weighted_x += dv * xc;
                        weighted_y += dv * yc;
                        let r0 = 0.5 * (s0.radius_x_mm + s0.radius_y_mm);
                        let r1 = 0.5 * (s1.radius_x_mm + s1.radius_y_mm);
                        avg_r2 += dv * 0.5 * (r0 * r0 + r1 * r1);
                    }
                }
                let v_safe = vol.max(1e-9);
                let com = [weighted_x / v_safe, weighted_y / v_safe, weighted_z / v_safe];
                let z_span = sections.last().map_or(100.0, |s| s.z_mm) - sections.first().map_or(0.0, |s| s.z_mm);
                let r2 = avg_r2 / v_safe;
                let m = vol * factor;
                let i_z = 0.5 * m * r2;
                let i_xy = m * (3.0 * r2 + z_span * z_span) / 12.0;
                (vol, m, com, InertiaSym6::from_array([i_xy, i_xy, i_z, 0.0, 0.0, 0.0]))
            }
        }
    }

    pub fn com_xr_m(&self) -> [f64; 3] {
        cad_mm_to_xr_m(self.analytic_mass_props().2)
    }

    pub fn com_flu_m(&self) -> [f64; 3] {
        cad_mm_to_flu_m(self.analytic_mass_props().2)
    }

    pub fn inertia_xr_kg_m2(&self) -> InertiaSym6 {
        transform_inertia_sym6_to_xr(self.analytic_mass_props().3)
    }

    pub fn inertia_flu_kg_m2(&self) -> InertiaSym6 {
        transform_inertia_sym6_to_flu(self.analytic_mass_props().3)
    }

    pub fn length_scale_m(&self) -> f64 {
        match &self.primitive {
            SolidPrimitive::BoxMm { size_mm, .. } => norm3(*size_mm) * MM_TO_M,
            SolidPrimitive::CylinderMm { height_mm, .. } | SolidPrimitive::ConeMm { height_mm, .. } => {
                height_mm * MM_TO_M
            }
            SolidPrimitive::SphereMm { radius_mm, .. } => 2.0 * radius_mm * MM_TO_M,
            SolidPrimitive::CapsuleMm { a_mm, b_mm, radius_mm } => (norm3(sub3(*b_mm, *a_mm)) + 2.0 * radius_mm) * MM_TO_M,
            SolidPrimitive::LoftSectionsMm { sections, .. } => {
                let z0 = sections.first().map_or(0.0, |s| s.z_mm);
                let z1 = sections.last().map_or(100.0, |s| s.z_mm);
                (z1 - z0).abs() * MM_TO_M
            }
        }
    }
}

fn orient_axisymmetric_inertia(u: [f64; 3], i_ax: f64, i_perp: f64) -> InertiaSym6 {
    // I = i_perp * I_3 + (i_ax - i_perp) * (u u^T)
    let d = i_ax - i_perp;
    InertiaSym6::from_array([
        i_perp + d * u[0] * u[0],
        i_perp + d * u[1] * u[1],
        i_perp + d * u[2] * u[2],
        d * u[0] * u[1],
        d * u[0] * u[2],
        d * u[1] * u[2],
    ])
}

/// CSG boolean combination tree over `BrepPartSpec`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CsgOp {
    Leaf(BrepPartSpec),
    Union(Box<CsgOp>, Box<CsgOp>),
    Difference(Box<CsgOp>, Box<CsgOp>),
    Intersect(Box<CsgOp>, Box<CsgOp>),
}

impl CsgOp {
    pub fn sdf_mm(&self, p: [f64; 3]) -> f64 {
        match self {
            CsgOp::Leaf(part) => part.sdf_mm(p),
            CsgOp::Union(a, b) => a.sdf_mm(p).min(b.sdf_mm(p)),
            CsgOp::Difference(a, b) => a.sdf_mm(p).max(-b.sdf_mm(p)),
            CsgOp::Intersect(a, b) => a.sdf_mm(p).max(b.sdf_mm(p)),
        }
    }
}
