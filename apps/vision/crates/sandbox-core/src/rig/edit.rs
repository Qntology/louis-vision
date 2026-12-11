//! Changing a robot without a CAD window. A design is the body's dimensions drawn out (`design_of`), so an edit is a
//! change of those dimensions: longer arms, a longer tine, a taller mast. The edited design goes out as the same URDF
//! and meshes a CAD export would give and comes back through the same measuring (`RigSpec::from_urdf`), so a robot
//! edited here and one drawn in an editor are the same kind of thing.

use std::collections::HashMap;

use serde::Serialize;

use crate::balance::Body;

use super::{add, design_of, cross, norm, scale, sub, DesignSolid, RigDesign, RigForm, V3};

/// What an edit can change. The ranges keep a body the moves still work for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Param {
    ArmLen,
    LegLen,
    TorsoLen,
    ShoulderWidth,
    TineLen,
    TineSpread,
    MastTop,
    Wheelbase,
    TruckWidth,
    WheelRadius,
}

impl Param {
    pub const ALL: [Param; 10] = [Param::ArmLen, Param::LegLen, Param::TorsoLen, Param::ShoulderWidth, Param::TineLen, Param::TineSpread, Param::MastTop, Param::Wheelbase, Param::TruckWidth, Param::WheelRadius];

    pub fn id(self) -> &'static str {
        match self {
            Param::ArmLen => "arm_len_m",
            Param::LegLen => "leg_len_m",
            Param::TorsoLen => "torso_len_m",
            Param::ShoulderWidth => "shoulder_width_m",
            Param::TineLen => "tine_len_m",
            Param::TineSpread => "tine_spread_m",
            Param::MastTop => "mast_top_m",
            Param::Wheelbase => "wheelbase_m",
            Param::TruckWidth => "truck_width_m",
            Param::WheelRadius => "wheel_radius_m",
        }
    }

    pub fn from_id(id: &str) -> Option<Param> {
        Param::ALL.into_iter().find(|p| p.id() == id)
    }

    pub fn label_ko(self) -> &'static str {
        match self {
            Param::ArmLen => "팔 길이",
            Param::LegLen => "다리 길이",
            Param::TorsoLen => "몸통 길이",
            Param::ShoulderWidth => "어깨 폭",
            Param::TineLen => "포크 길이",
            Param::TineSpread => "포크 간격",
            Param::MastTop => "마스트 높이",
            Param::Wheelbase => "축거",
            Param::TruckWidth => "차체 폭",
            Param::WheelRadius => "바퀴 반지름",
        }
    }

    pub fn form(self) -> RigForm {
        match self {
            Param::ArmLen | Param::LegLen | Param::TorsoLen | Param::ShoulderWidth => RigForm::Humanoid,
            _ => RigForm::Forklift,
        }
    }

    /// The values this can take (m).
    pub fn range(self) -> [f32; 2] {
        match self {
            Param::ArmLen => [0.30, 1.20],
            Param::LegLen => [0.40, 1.20],
            Param::TorsoLen => [0.25, 0.90],
            Param::ShoulderWidth => [0.25, 0.70],
            Param::TineLen => [0.60, 2.00],
            Param::TineSpread => [0.12, 0.90],
            Param::MastTop => [1.40, 4.50],
            Param::Wheelbase => [0.70, 2.20],
            Param::TruckWidth => [0.70, 1.60],
            Param::WheelRadius => [0.12, 0.40],
        }
    }

    pub fn value(self, b: &Body) -> f32 {
        let d = &b.dims;
        match self {
            Param::ArmLen => d.upper_arm_m + d.forearm_m,
            Param::LegLen => d.hip_m - d.ankle_m,
            Param::TorsoLen => d.shoulder_m - d.hip_m,
            Param::ShoulderWidth => 2.0 * d.shoulder_half_m,
            Param::TineLen => d.tine_len_m,
            Param::TineSpread => d.tine_spread_m,
            Param::MastTop => d.mast_top_m,
            Param::Wheelbase => b.support_len_m,
            Param::TruckWidth => b.support_width_m,
            Param::WheelRadius => d.wheel_r_m,
        }
    }

    fn set(self, b: &mut Body, v: f32) {
        let d = &mut b.dims;
        match self {
            Param::ArmLen => {
                let k = v / (d.upper_arm_m + d.forearm_m).max(1e-3);
                d.upper_arm_m *= k;
                d.forearm_m *= k;
            }
            Param::LegLen => {
                let up = v - (d.hip_m - d.ankle_m);
                d.hip_m += up;
                d.waist_m += up;
                d.shoulder_m += up;
            }
            Param::TorsoLen => {
                let up = v - (d.shoulder_m - d.hip_m);
                d.waist_m += 0.4 * up;
                d.shoulder_m += up;
            }
            Param::ShoulderWidth => d.shoulder_half_m = 0.5 * v,
            Param::TineLen => d.tine_len_m = v,
            Param::TineSpread => d.tine_spread_m = v,
            Param::MastTop => d.mast_top_m = v,
            Param::Wheelbase => {
                d.wheelbase_m = Some(v);
                b.support_len_m = v;
            }
            Param::TruckWidth => {
                d.chassis_w_m = v;
                b.support_width_m = v;
            }
            Param::WheelRadius => d.wheel_r_m = v,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct RigEdit {
    pub param: Param,
    /// The value it takes (m).
    pub value_m: f32,
}

/// The parameters of a body of its form, with what they are now.
pub fn params_of(body: &Body) -> Vec<(Param, f32)> {
    let form = if body.legged() { RigForm::Humanoid } else { RigForm::Forklift };
    Param::ALL.into_iter().filter(|p| p.form() == form).map(|p| (p, p.value(body))).collect()
}

/// The design of `body` with `edits` made.
pub fn edited_design(body: &Body, edits: &[RigEdit]) -> Result<RigDesign, String> {
    let form = if body.legged() { RigForm::Humanoid } else { RigForm::Forklift };
    let mut b = body.clone();
    for e in edits {
        if e.param.form() != form {
            return Err(format!("{}은(는) {} 몸에 없는 치수입니다", e.param.label_ko(), form.label_ko()));
        }
        let [lo, hi] = e.param.range();
        if !(lo..=hi).contains(&e.value_m) {
            return Err(format!("{} {:.2} m는 범위({lo:.2} ~ {hi:.2} m) 밖입니다", e.param.label_ko(), e.value_m));
        }
        e.param.set(&mut b, e.value_m);
    }
    Ok(design_of(&b))
}

fn solid_tris(s: &DesignSolid) -> Vec<[V3; 3]> {
    match *s {
        DesignSolid::Box { center, size } => {
            let (lo, hi) = (sub(center, scale(size, 0.5)), add(center, scale(size, 0.5)));
            let c = |x: usize, y: usize, z: usize| [if x == 0 { lo[0] } else { hi[0] }, if y == 0 { lo[1] } else { hi[1] }, if z == 0 { lo[2] } else { hi[2] }];
            let quads = [[c(0, 0, 0), c(0, 1, 0), c(1, 1, 0), c(1, 0, 0)], [c(0, 0, 1), c(1, 0, 1), c(1, 1, 1), c(0, 1, 1)], [c(0, 0, 0), c(1, 0, 0), c(1, 0, 1), c(0, 0, 1)], [c(0, 1, 0), c(0, 1, 1), c(1, 1, 1), c(1, 1, 0)], [c(0, 0, 0), c(0, 0, 1), c(0, 1, 1), c(0, 1, 0)], [c(1, 0, 0), c(1, 1, 0), c(1, 1, 1), c(1, 0, 1)]];
            quads.iter().flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]).collect()
        }
        DesignSolid::Cylinder { base, axis, height, radius } => {
            const SIDES: usize = 18;
            let up = scale(axis, 1.0 / norm(axis).max(1e-6));
            let other = if up[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
            let u = cross(up, other);
            let u = scale(u, 1.0 / norm(u).max(1e-6));
            let v = cross(up, u);
            let top = add(base, scale(up, height));
            let rim = |c: V3, k: usize| {
                let a = k as f32 * std::f32::consts::TAU / SIDES as f32;
                add(add(c, scale(u, radius * a.cos())), scale(v, radius * a.sin()))
            };
            (0..SIDES).flat_map(|k| [[base, rim(base, k + 1), rim(base, k)], [top, rim(top, k), rim(top, k + 1)], [rim(base, k), rim(base, k + 1), rim(top, k + 1)], [rim(base, k), rim(top, k + 1), rim(top, k)]]).collect()
        }
    }
}

fn binary_stl(tris: &[[V3; 3]]) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out.extend((tris.len() as u32).to_le_bytes());
    for t in tris {
        let n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let n = scale(n, 1.0 / norm(n).max(1e-9));
        for v in std::iter::once(n).chain(t.iter().copied()) {
            for c in v {
                out.extend(c.to_le_bytes());
            }
        }
        out.extend([0u8; 2]);
    }
    out
}

fn solid_volume(s: &DesignSolid) -> f32 {
    match *s {
        DesignSolid::Box { size, .. } => size[0] * size[1] * size[2],
        DesignSolid::Cylinder { height, radius, .. } => std::f32::consts::PI * radius * radius * height,
    }
}

fn solid_centre(s: &DesignSolid) -> V3 {
    match *s {
        DesignSolid::Box { center, .. } => center,
        DesignSolid::Cylinder { base, axis, height, .. } => add(base, scale(axis, 0.5 * height / norm(axis).max(1e-6))),
    }
}

/// A design as a CAD package would export it: a URDF, with each link's frame at the joint that carries it, and an STL
/// of each link in that frame.
pub fn export(design: &RigDesign) -> (String, HashMap<String, Vec<u8>>) {
    let mut at: HashMap<&str, V3> = HashMap::new();
    for j in &design.joints {
        at.insert(j.b.as_str(), j.at);
    }
    let frame = |name: &str| at.get(name).copied().unwrap_or([0.0; 3]);
    let mut files = HashMap::new();
    let mut xml = format!("<robot name=\"{}\"><link name=\"base_link\"/>", design.name);
    for c in &design.components {
        let o = frame(&c.name);
        let tris: Vec<[V3; 3]> = c.solids.iter().flat_map(solid_tris).map(|t| t.map(|p| sub(p, o))).collect();
        let file = format!("{}.stl", c.name);
        files.insert(file.clone(), binary_stl(&tris));
        let vol: f32 = c.solids.iter().map(solid_volume).sum::<f32>().max(1e-9);
        let com = sub(c.solids.iter().fold([0.0; 3], |a, s| add(a, scale(solid_centre(s), solid_volume(s) / vol))), o);
        let [r, g, b] = c.color.map(|v| v as f32 / 255.0);
        xml += &format!(
            "<link name=\"{}\"><inertial><origin xyz=\"{} {} {}\"/><mass value=\"{}\"/></inertial><visual><origin xyz=\"0 0 0\" rpy=\"0 0 0\"/><geometry><mesh filename=\"{file}\"/></geometry><material name=\"{}\"><color rgba=\"{r} {g} {b} 1\"/></material></visual></link>",
            c.name, com[0], com[1], com[2], c.mass_kg, c.name
        );
    }
    let root = &design.components[0].name;
    xml += &format!("<joint name=\"{root}_fixed\" type=\"fixed\"><parent link=\"base_link\"/><child link=\"{root}\"/></joint>");
    for j in &design.joints {
        let kind = match (j.kind, j.limits) {
            ("rigid", _) => "fixed",
            ("slider", _) => "prismatic",
            (_, None) => "continuous",
            _ => "revolute",
        };
        let o = sub(j.at, frame(&j.a));
        let limit = j.limits.map_or(String::new(), |[lo, hi]| {
            let (lo, hi) = if j.kind == "slider" { (lo, hi) } else { (lo.to_radians(), hi.to_radians()) };
            format!("<limit lower=\"{lo}\" upper=\"{hi}\" effort=\"1000\" velocity=\"10\"/>")
        });
        xml += &format!("<joint name=\"{}\" type=\"{kind}\"><parent link=\"{}\"/><child link=\"{}\"/><origin xyz=\"{} {} {}\" rpy=\"0 0 0\"/><axis xyz=\"{} {} {}\"/>{limit}</joint>", j.name, j.a, j.b, o[0], o[1], o[2], j.axis[0], j.axis[1], j.axis[2]);
    }
    xml += "</robot>";
    (xml, files)
}

/// Atomic hot-swap patch for in-place robot/hand/tier/PD-gain updates without world reset.
#[derive(Clone, Debug, PartialEq, Serialize, serde::Deserialize)]
pub struct AtomicRigHotSwapPatch {
    pub unit: u32,
    pub finger_count: Option<u8>,
    pub tier: Option<String>,
    pub natural_freq_radps: f32,
    pub damping_ratio: f32,
    pub smoothstep_s: f32,
}

/// Compiles a `RigDesign` purely in-process via `lv-solidcraft` (`0-iframe`, `0.0 MB` VRAM)
/// preserving EVERY component solid (including `CylinderMm`) and enforcing `DualMassPropsAuditor`
/// + `MonotonicHazardGuard` (`req_depth_ack >= 2`).
pub fn inproc_compile_design(
    design: &RigDesign,
    req_depth_ack: u32,
) -> Result<lv_solidcraft::CompiledSolidAsset, String> {
    let mut parts = Vec::new();
    let mut params = std::collections::BTreeMap::new();
    let mut part_seq = 0usize;
    for c in &design.components {
        params.insert(format!("{}.mass_kg", c.name), c.mass_kg as f64);
        let n_solids = c.solids.len().max(1);
        let mass_each = ((c.mass_kg as f64).max(0.2) / n_solids as f64).max(0.05);
        let solids_iter: Vec<(usize, DesignSolid)> = if c.solids.is_empty() {
            vec![(
                0,
                DesignSolid::Box {
                    center: [0.0, 0.0, 0.0],
                    size: [0.12, 0.12, 0.12],
                },
            )]
        } else {
            c.solids.iter().copied().enumerate().collect()
        };
        for (s_idx, solid) in solids_iter {
            let (vol_m3, primitive) = match solid {
                DesignSolid::Box { center, size } => {
                    // FLUP / FLU robot (+X fwd, +Y left, +Z up) -> CAD (+X left, -Y front, +Z up) in mm
                    let center_mm = [
                        center[1] as f64 * 1_000.0,
                        -center[0] as f64 * 1_000.0,
                        center[2] as f64 * 1_000.0,
                    ];
                    let size_mm = [
                        (size[1].abs().max(0.02)) as f64 * 1_000.0,
                        (size[0].abs().max(0.02)) as f64 * 1_000.0,
                        (size[2].abs().max(0.02)) as f64 * 1_000.0,
                    ];
                    let vol = (size_mm[0] * size_mm[1] * size_mm[2] * 1e-9).max(1e-6);
                    (
                        vol,
                        lv_solidcraft::SolidPrimitive::BoxMm {
                            center_mm,
                            size_mm,
                        },
                    )
                }
                DesignSolid::Cylinder {
                    base,
                    axis,
                    height,
                    radius,
                } => {
                    let r_m = radius.abs().max(0.015) as f64;
                    let h_m = height.abs().max(0.02) as f64;
                    let base_mm = [
                        base[1] as f64 * 1_000.0,
                        -base[0] as f64 * 1_000.0,
                        base[2] as f64 * 1_000.0,
                    ];
                    let ax_cad = [axis[1] as f64, -axis[0] as f64, axis[2] as f64];
                    let ax_len = (ax_cad[0] * ax_cad[0] + ax_cad[1] * ax_cad[1] + ax_cad[2] * ax_cad[2]).sqrt();
                    let axis_unit = if ax_len > 1e-6 {
                        [ax_cad[0] / ax_len, ax_cad[1] / ax_len, ax_cad[2] / ax_len]
                    } else {
                        [0.0, 0.0, 1.0]
                    };
                    let vol = (std::f64::consts::PI * r_m * r_m * h_m).max(1e-6);
                    (
                        vol,
                        lv_solidcraft::SolidPrimitive::CylinderMm {
                            base_mm,
                            axis: axis_unit,
                            radius_mm: r_m * 1_000.0,
                            height_mm: h_m * 1_000.0,
                        },
                    )
                }
            };
            let density = (mass_each / vol_m3).clamp(150.0, 12_000.0);
            let matte = lv_solidcraft::SemanticMatteId::new((part_seq % 21) as u8)
                .map_err(|e| e.to_string())?;
            let part_id = if n_solids == 1 {
                c.name.clone()
            } else {
                format!("{}_{}", c.name, s_idx)
            };
            parts.push(lv_solidcraft::BrepPartSpec {
                part_id,
                face_base_id: (part_seq as u64 + 1) * 100,
                matte_id: matte,
                face_roi_mask: c.name.contains("head"),
                is_rigid: true,
                density_kg_m3: density,
                rgba: [c.color[0], c.color[1], c.color[2], 255],
                blend: None,
                primitive,
            });
            part_seq += 1;
        }
    }
    let guard = lv_solidcraft::MonotonicHazardGuard {
        req_depth_ack,
        operator_id: "inproc_rig_commit".into(),
        allow_stage_blackout_bypass: false,
    };
    let mut token = lv_solidcraft::FuelAndCancelToken::default();
    lv_solidcraft::compile_solid_assembly(
        &design.name,
        &parts,
        &params,
        lv_solidcraft::TessellationTier::CommitRuppertDelaunay,
        &guard,
        &mut token,
    )
    .map_err(|e| e.to_string())
}

pub fn validate_ghost_proxy_7rules(
    overlap_mm: f64,
    req_depth_ack: u32,
) -> Result<lv_solidcraft::GhostProxyReport, String> {
    let guard = lv_solidcraft::MonotonicHazardGuard {
        req_depth_ack,
        operator_id: "ghost_proxy".into(),
        allow_stage_blackout_bypass: false,
    };
    lv_solidcraft::audit_ghost_proxy_7rules(
        lv_solidcraft::SolidVolumeKind::VirtualInteractionObb,
        overlap_mm,
        &guard,
    )
    .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::{register, urdf, RigSpec};
    use super::*;
    use crate::base::BaseKind;
    use crate::dims::Build;
    use crate::hand::FingerCount;
    use crate::parts::BodyPlan;

    fn body(base: BaseKind) -> Body {
        Body::new(&BodyPlan::standard(), base, FingerCount::Five)
    }

    fn measured(design: &RigDesign) -> RigSpec {
        let (text, files) = export(design);
        RigSpec::from_urdf(&urdf::parse(&text).unwrap(), "t", &files).unwrap()
    }

    #[test]
    fn an_unedited_design_comes_back_as_the_body_it_was_made_from() {
        let b = body(BaseKind::HumanFoot);
        let r = measured(&edited_design(&b, &[]).unwrap());
        assert_eq!(r.form, RigForm::Humanoid);
        assert!((r.dims.upper_arm_m - b.dims.upper_arm_m).abs() < 1e-3 && (r.dims.hip_m - b.dims.hip_m).abs() < 1e-3, "{:?}", r.dims);
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let t = body(BaseKind::Wheel);
        let r = measured(&edited_design(&t, &[]).unwrap());
        assert_eq!(r.form, RigForm::Forklift);
        assert!((r.dims.tine_len_m - t.dims.tine_len_m).abs() < 1e-3 && (r.dims.wheelbase_m.unwrap() - t.support_len_m).abs() < 1e-3, "{:?}", r.dims);
    }

    #[test]
    fn a_longer_arm_measures_longer_and_a_body_built_from_it_reaches_further() {
        let b = body(BaseKind::HumanFoot);
        let want = Param::ArmLen.value(&b) + 0.15;
        let r = measured(&edited_design(&b, &[RigEdit { param: Param::ArmLen, value_m: want }]).unwrap());
        assert!((r.dims.upper_arm_m + r.dims.forearm_m - want).abs() < 1e-3);
        let id = register(r);
        let new = Body::new(&BodyPlan { build: Build::Rig(id), ..BodyPlan::standard() }, BaseKind::HumanFoot, FingerCount::Five);
        assert!((Param::ArmLen.value(&new) - want).abs() < 1e-3);
        assert!(!new.rig().unwrap().visuals.is_empty(), "the meshes are drawn");
    }

    #[test]
    fn a_tine_edit_on_a_truck_measures_and_an_arm_edit_on_it_is_refused() {
        let t = body(BaseKind::Wheel);
        let r = measured(&edited_design(&t, &[RigEdit { param: Param::TineLen, value_m: 1.5 }]).unwrap());
        assert!((r.dims.tine_len_m - 1.5).abs() < 1e-3);
        assert!(edited_design(&t, &[RigEdit { param: Param::ArmLen, value_m: 0.8 }]).unwrap_err().contains("몸에 없는"));
        assert!(edited_design(&t, &[RigEdit { param: Param::TineLen, value_m: 9.0 }]).unwrap_err().contains("범위"));
    }

    #[test]
    fn inproc_compile_design_preserves_multi_solids_and_real_cylinders() {
        let mut design = design_of(&body(BaseKind::HumanFoot));
        design.components.push(super::super::DesignComponent {
            name: "head_cluster".into(),
            mass_kg: 3.0,
            color: [255, 196, 0],
            solids: vec![
                DesignSolid::Box {
                    center: [0.0, 0.0, 1.0],
                    size: [0.2, 0.2, 0.2],
                },
                DesignSolid::Cylinder {
                    base: [0.0, 0.0, 1.15],
                    axis: [0.0, 0.0, 1.0],
                    height: 0.24,
                    radius: 0.10,
                },
            ],
        });
        let asset = inproc_compile_design(&design, 2).expect("multi-solid compile");
        assert!(asset.meshes.iter().any(|m| m.part_id == "head_cluster_0"));
        assert!(asset.meshes.iter().any(|m| m.part_id == "head_cluster_1"));
        assert!(asset.meshes.len() >= design.components.len() + 1);
    }
}
