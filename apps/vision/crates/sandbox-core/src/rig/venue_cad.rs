//! Procedural SolidCraft Concert Stage & Rigging URDF builder (`venue_build`).

use serde::{Deserialize, Serialize};

use super::urdf;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StageVenueSpec {
    pub venue_name: String,
    pub max_lift_stroke_m: f32,
    pub max_lift_payload_kg: u32,
    pub mothergrid_elev_m: f32,
    pub servo_hoist_count: u32,
    pub deck_width_m: f32,
    pub deck_depth_m: f32,
    pub turntable_radius_m: f32,
}

impl Default for StageVenueSpec {
    fn default() -> Self {
        Self {
            venue_name: "xr_arena_stage_2026".into(),
            max_lift_stroke_m: 2.50,
            max_lift_payload_kg: 500,
            mothergrid_elev_m: 14.0,
            servo_hoist_count: 16,
            deck_width_m: 16.0,
            deck_depth_m: 12.0,
            turntable_radius_m: 3.5,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VenueHazardObb {
    pub name: String,
    pub min_xyz: [f32; 3],
    pub max_xyz: [f32; 3],
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VenueCadBuild {
    pub urdf_xml: String,
    pub obb_lift_c: VenueHazardObb,
    pub mothergrid_hoists: Vec<[f32; 3]>,
    pub roundtrip_max_err_m: f32,
}

pub fn build_stage_venue_urdf(spec: &StageVenueSpec) -> Result<VenueCadBuild, String> {
    if !spec.max_lift_stroke_m.is_finite() || spec.max_lift_stroke_m <= 0.0 {
        return Err("max_lift_stroke_m must be finite and > 0".into());
    }
    if spec.max_lift_payload_kg == 0 {
        return Err("max_lift_payload_kg must be > 0".into());
    }
    if !spec.mothergrid_elev_m.is_finite() || spec.mothergrid_elev_m <= spec.max_lift_stroke_m {
        return Err("mothergrid_elev_m must exceed max_lift_stroke_m".into());
    }
    if spec.servo_hoist_count < 4 {
        return Err("servo_hoist_count must be >= 4".into());
    }

    let urdf_xml = format!(
        r#"<?xml version="1.0"?>
<!-- Exported by SolidCraft Stage CAD; units: m, kg, rad -->
<robot name="{name}">
  <link name="base_link">
    <inertial><origin xyz="0 0 0" rpy="0 0 0"/><mass value="2500.0"/></inertial>
  </link>
  <link name="stage_deck">
    <inertial><origin xyz="0 0 0.5" rpy="0 0 0"/><mass value="1800.0"/></inertial>
  </link>
  <link name="center_spiral_lift">
    <inertial><origin xyz="0 0 0" rpy="0 0 0"/><mass value="{payload:.1}"/></inertial>
  </link>
  <link name="center_turntable">
    <inertial><origin xyz="0 0 0.1" rpy="0 0 0"/><mass value="450.0"/></inertial>
  </link>
  <link name="mothergrid_truss">
    <inertial><origin xyz="0 0 0" rpy="0 0 0"/><mass value="3200.0"/></inertial>
  </link>
  <joint name="deck_fixed" type="fixed">
    <parent link="base_link"/>
    <child link="stage_deck"/>
    <origin xyz="0 0 0" rpy="0 0 0"/>
  </joint>
  <joint name="sl01_lift_prismatic" type="prismatic">
    <parent link="stage_deck"/>
    <child link="center_spiral_lift"/>
    <origin xyz="0 0 0" rpy="0 0 0"/>
    <axis xyz="0 0 1"/>
    <limit lower="0.00000" upper="{stroke:.5}" effort="15000" velocity="0.8"/>
  </joint>
  <joint name="stage_turntable_revolute" type="revolute">
    <parent link="stage_deck"/>
    <child link="center_turntable"/>
    <origin xyz="0 0 1.00000" rpy="0 0 0"/>
    <axis xyz="0 0 1"/>
    <limit lower="-3.14159" upper="3.14159" effort="8000" velocity="1.2"/>
  </joint>
  <joint name="mothergrid_fixed" type="fixed">
    <parent link="base_link"/>
    <child link="mothergrid_truss"/>
    <origin xyz="0 0 {elev:.5}" rpy="0 0 0"/>
  </joint>
</robot>"#,
        name = spec.venue_name,
        payload = spec.max_lift_payload_kg as f32,
        stroke = spec.max_lift_stroke_m,
        elev = spec.mothergrid_elev_m,
    );

    let parsed = urdf::parse(&urdf_xml)?;
    let frames = parsed.world_frames();
    let grid_z = frames
        .get("mothergrid_truss")
        .ok_or_else(|| "missing mothergrid_truss frame".to_string())?
        .t[2];
    let lift_upper = parsed
        .joints
        .iter()
        .find(|j| j.name == "sl01_lift_prismatic")
        .and_then(|j| j.limit)
        .ok_or_else(|| "missing sl01_lift_prismatic limit".to_string())?[1];
    let roundtrip_max_err_m = (grid_z - spec.mothergrid_elev_m)
        .abs()
        .max((lift_upper - spec.max_lift_stroke_m).abs());

    let mut mothergrid_hoists = Vec::with_capacity(spec.servo_hoist_count as usize);
    let cols = 4usize.max((spec.servo_hoist_count as usize) / 4);
    for i in 0..spec.servo_hoist_count as usize {
        let r = i / cols;
        let c = i % cols;
        let x = -0.4 * spec.deck_width_m + (c as f32 / (cols.max(2) - 1) as f32) * 0.8 * spec.deck_width_m;
        let rows_tot = ((spec.servo_hoist_count as usize) + cols - 1) / cols;
        let y = -0.4 * spec.deck_depth_m + (r as f32 / (rows_tot.max(2) - 1) as f32) * 0.8 * spec.deck_depth_m;
        mothergrid_hoists.push([x, y, spec.mothergrid_elev_m]);
    }

    let obb_lift_c = VenueHazardObb {
        name: "OBB-Lift-C".into(),
        min_xyz: [-1.20, -1.20, 0.0],
        max_xyz: [1.20, 1.20, spec.max_lift_stroke_m],
    };

    Ok(VenueCadBuild {
        urdf_xml,
        obb_lift_c,
        mothergrid_hoists,
        roundtrip_max_err_m,
    })
}

/// Canonicalizes legacy / v1.8 stage joint aliases into the URDF joint name.
/// - `"joint_lift_sl01"` <-> `"sl01_lift_prismatic"`
/// - `"joint_turntable_tt01"` <-> `"stage_turntable_revolute"`
pub fn resolve_stage_joint_alias(name: &str) -> &str {
    match name.trim() {
        "joint_lift_sl01" | "sl01_lift_prismatic" => "sl01_lift_prismatic",
        "joint_turntable_tt01" | "stage_turntable_revolute" => "stage_turntable_revolute",
        "joint_split_led_left" | "split_led_left_prismatic" => "split_led_left_prismatic",
        "joint_split_led_right" | "split_led_right_prismatic" => "split_led_right_prismatic",
        other => other,
    }
}

/// EN 17206 hoist velocity classification (m/s).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoistClass {
    Standard,
    Dynamic,
    HighSpeed,
}

impl HoistClass {
    pub fn max_velocity_mps(self) -> f32 {
        match self {
            HoistClass::Standard => 0.467,
            HoistClass::Dynamic => 1.500,
            HoistClass::HighSpeed => 2.400,
        }
    }
}

/// Synchronized kinetic pod spec enforced by EN 17206 group skew guard (`<= 0.02 m`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KineticPodSpec {
    pub pod_id: String,
    pub group_id: String,
    pub hoist_class: HoistClass,
    pub elevation_m: f32,
    pub target_elevation_m: f32,
    pub velocity_mps: f32,
}

impl KineticPodSpec {
    /// Checks max pairwise elevation skew in a hoist group; returns `Err` (triggering L1SafetyPark)
    /// when any two pods diverge by more than `0.02 m`.
    pub fn verify_group_sync(pods: &[Self]) -> Result<f32, String> {
        if pods.len() <= 1 {
            return Ok(0.0);
        }
        let mut mn = f32::INFINITY;
        let mut mx = f32::NEG_INFINITY;
        for p in pods {
            if !p.elevation_m.is_finite() {
                return Err(format!("pod '{}' non-finite elevation", p.pod_id));
            }
            mn = mn.min(p.elevation_m);
            mx = mx.max(p.elevation_m);
        }
        let skew = (mx - mn).max(0.0);
        if skew > 0.02 {
            return Err(format!(
                "EN 17206 kinetic pod group skew {skew:.4} m exceeds 0.020 m safety limit"
            ));
        }
        Ok(skew)
    }
}

/// GDTF 1.2 kinematic timing resolver (`RealFade` / `RealAcceleration` with deterministic fallback).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GdtfKinematicResolver {
    pub real_fade_s: f32,
    pub real_accel_s: f32,
}

impl GdtfKinematicResolver {
    /// Resolve GDTF 1.2 timing attributes, falling back to physical fixture table values when zeroed.
    pub fn resolve(gdtf_real_fade_s: f32, gdtf_real_accel_s: f32, fallback_pan_s: f32, fallback_accel_s: f32) -> Self {
        let fade = if gdtf_real_fade_s.is_finite() && gdtf_real_fade_s > 0.0 {
            gdtf_real_fade_s
        } else {
            fallback_pan_s.max(0.05)
        };
        let accel = if gdtf_real_accel_s.is_finite() && gdtf_real_accel_s > 0.0 {
            gdtf_real_accel_s
        } else {
            fallback_accel_s.max(0.02)
        };
        Self {
            real_fade_s: fade,
            real_accel_s: accel,
        }
    }
}

/// Convert MVR 1.6 scene coordinates `(Z-up mm, -Y front)` into stage renderer space `(Y-up m, +Z front)`.
#[inline]
pub fn mvr_mm_to_stage_m(p_mm: [f64; 3]) -> [f32; 3] {
    [
        (p_mm[0] * 0.001) as f32,
        (p_mm[2] * 0.001) as f32,
        (-p_mm[1] * 0.001) as f32,
    ]
}

/// Thermal & spark exclusion OBB protecting performers from Universe 64 pyrotechnic fixtures.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PyroThermalObb {
    pub fixture_id: String,
    pub universe: u16,
    pub nozzle_xyz: [f32; 3],
    pub plume_height_m: f32,
    pub radius_m: f32,
}

impl PyroThermalObb {
    pub fn to_hazard_obb(&self) -> VenueHazardObb {
        VenueHazardObb {
            name: format!("OBB-PyroThermal-{}", self.fixture_id),
            min_xyz: [
                self.nozzle_xyz[0] - self.radius_m,
                self.nozzle_xyz[1] - self.radius_m,
                self.nozzle_xyz[2],
            ],
            max_xyz: [
                self.nozzle_xyz[0] + self.radius_m,
                self.nozzle_xyz[1] + self.radius_m,
                self.nozzle_xyz[2] + self.plume_height_m,
            ],
        }
    }

    pub fn contains_point(&self, pos_m: [f32; 3]) -> bool {
        let obb = self.to_hazard_obb();
        pos_m[0] >= obb.min_xyz[0]
            && pos_m[0] <= obb.max_xyz[0]
            && pos_m[1] >= obb.min_xyz[1]
            && pos_m[1] <= obb.max_xyz[1]
            && pos_m[2] >= obb.min_xyz[2]
            && pos_m[2] <= obb.max_xyz[2]
    }
}

/// Unified geometry + rigging graph merging `StageVenueSpec`, `stage_cad` props, kinetic pods,
/// pyro exclusion OBBs, and actor OBBs for FK depth (`DecomposedZBg`) and `stage_cad_prompt`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneRigGraph {
    pub venue: StageVenueSpec,
    pub kinetic_pods: Vec<KineticPodSpec>,
    pub pyro_obbs: Vec<PyroThermalObb>,
    pub hazard_obbs: Vec<VenueHazardObb>,
    pub mount_slots_xyz: Vec<[f32; 3]>,
}

impl SceneRigGraph {
    pub fn from_venue(venue: &StageVenueSpec) -> Result<Self, String> {
        let build = build_stage_venue_urdf(venue)?;
        Ok(Self {
            venue: venue.clone(),
            kinetic_pods: Vec::new(),
            pyro_obbs: Vec::new(),
            hazard_obbs: vec![build.obb_lift_c],
            mount_slots_xyz: build.mothergrid_hoists,
        })
    }

    pub fn push_hazard_obbs(&mut self, obbs: impl IntoIterator<Item = VenueHazardObb>) {
        self.hazard_obbs.extend(obbs);
    }

    pub fn check_safety(&self, actor_positions_m: &[[f32; 3]]) -> Result<(), String> {
        KineticPodSpec::verify_group_sync(&self.kinetic_pods)?;
        for pyro in &self.pyro_obbs {
            for &pos in actor_positions_m {
                if pyro.contains_point(pos) {
                    return Err(format!(
                        "actor position {pos:?} enters PyroThermalObb '{}' (L1SafetyPark)",
                        pyro.fixture_id
                    ));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stage_venue_urdf_roundtrips_under_one_tenth_mm() {
        let spec = StageVenueSpec::default();
        let build = build_stage_venue_urdf(&spec).unwrap();
        assert!(build.roundtrip_max_err_m < 1e-4, "err={}", build.roundtrip_max_err_m);
        assert_eq!(build.mothergrid_hoists.len(), 16);
        assert_eq!(build.obb_lift_c.name, "OBB-Lift-C");
        assert!((build.obb_lift_c.max_xyz[2] - 2.50).abs() < 1e-5);
        assert_eq!(resolve_stage_joint_alias("joint_lift_sl01"), "sl01_lift_prismatic");
        assert_eq!(resolve_stage_joint_alias("sl01_lift_prismatic"), "sl01_lift_prismatic");
        assert_eq!(resolve_stage_joint_alias("joint_turntable_tt01"), "stage_turntable_revolute");
        assert_eq!(resolve_stage_joint_alias("stage_turntable_revolute"), "stage_turntable_revolute");
    }
}
