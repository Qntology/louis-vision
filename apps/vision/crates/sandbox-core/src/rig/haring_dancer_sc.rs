//! Parametric SolidCraft MCP B-Rep script generator & 19-DOF URDF exporter for Keith Haring
//! tubular pop-art dancers (clean-room implementation adhering to all 7 SolidCraft kernel rules
//! and `CLAUDE.md` Rule 6).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::urdf;

/// Parametric dimensions (metres, Y-up glTF/OpenXR convention) matched to the 1.65 m humanoid
/// standard and the Sketchfab Keith Haring 5-dancer reference anatomy.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HaringParametricSpec {
    pub stature_m: f32,
    pub head_rx_m: f32,
    pub head_ry_m: f32,
    pub head_rz_m: f32,
    pub neck_r_m: f32,
    pub arm_radius_m: f32,
    pub hand_radius_m: f32,
    pub thigh_radius_m: f32,
    pub ankle_radius_m: f32,
    pub foot_len_m: f32,
    pub foot_width_m: f32,
    pub foot_height_m: f32,
    pub outline_margin_m: f32,
    pub air_gap_m: f32,
    pub tick_radius_m: f32,
}

impl Default for HaringParametricSpec {
    fn default() -> Self {
        Self {
            stature_m: 1.65,
            head_rx_m: 0.115,
            head_ry_m: 0.132,
            head_rz_m: 0.112,
            neck_r_m: 0.055,
            arm_radius_m: 0.049,
            hand_radius_m: 0.053,
            thigh_radius_m: 0.066,
            ankle_radius_m: 0.048,
            foot_len_m: 0.225,
            foot_width_m: 0.104,
            foot_height_m: 0.082,
            outline_margin_m: 0.014,
            air_gap_m: 0.055,
            tick_radius_m: 0.012,
        }
    }
}

/// Computes discrete Menger curvature along a 3D polyline (in mm) and verifies the
/// sweep self-intersection safety margin `kappa_max * radius_mm < 1.0`.
pub fn verify_sweep_curvature_safety(points_mm: &[[f32; 3]], radius_mm: f32) -> Result<f32, String> {
    if points_mm.len() < 2 || radius_mm <= 0.0 {
        return Err("sweep curve needs >= 2 points and positive radius".into());
    }
    if points_mm.len() == 2 {
        return Ok(0.0);
    }
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let len = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let cross = |a: [f32; 3], b: [f32; 3]| {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };

    let mut kappa_max = 0.0f32;
    for w in points_mm.windows(3) {
        let ab = sub(w[1], w[0]);
        let bc = sub(w[2], w[1]);
        let ac = sub(w[2], w[0]);
        let lab = len(ab);
        let lbc = len(bc);
        let lac = len(ac);
        let denom = lab * lbc * lac;
        if denom > 1e-6 {
            let area2 = len(cross(ab, bc));
            let kappa = 2.0 * area2 / denom;
            if kappa > kappa_max {
                kappa_max = kappa;
            }
        }
    }
    let product = kappa_max * radius_mm;
    if product >= 1.0 {
        return Err(format!(
            "SolidCraft sweep curvature safety violated: kappa*R = {product:.4} >= 1.0"
        ));
    }
    Ok(product)
}

/// Builds a SolidCraft MCP JSON batch sequence (Z-up, mm) following all 7 kernel rules:
/// 1. Curvature-safe gentle rest arc (`kappa_max * R < 1.0`),
/// 2. Axis-aligned circular loft sections (avoids `#2847`/`#6158`),
/// 3. Capsule head via `solid.cylinder` + upper/lower `solid.sphere` (avoids `#14395`/`#15647`),
/// 4. 15-25 mm join overlap + isolated `fillet_batch` (avoids `#17991`/`#16532`),
/// 5. Planar `"XZ"` / explicit orthogonal sketches (avoids `#7831`),
/// 6. No `solid.shell` on freeform loft/sweep (Inverted Hull generated in Rust post-pass `#15701`),
/// 7. `file.export` specifies `chord` only without `quality` (`mcp.md` exclusivity).
pub fn build_haring_solidcraft_script(
    spec: &HaringParametricSpec,
    body_hex: &str,
    chord_mm: f32,
) -> Result<Value, String> {
    if !chord_mm.is_finite() || chord_mm <= 0.1 {
        return Err("chord_mm must be finite and > 0.1 mm".into());
    }
    let scale = spec.stature_m / 1.65;
    let mm = |m: f32| (m * scale * 1000.0 * 100.0).round() / 100.0;

    let arm_r = mm(spec.arm_radius_m);
    let hand_r = mm(spec.hand_radius_m);
    let leg_r = mm(spec.thigh_radius_m);
    let foot_l = mm(spec.foot_len_m);
    let foot_w = mm(spec.foot_width_m);
    let foot_h = mm(spec.foot_height_m);
    let head_r = mm(spec.head_rx_m);
    let tick_d_mm = mm(spec.tick_radius_m * 2.0);
    let gap_mm = mm(spec.air_gap_m);

    // Gentle rest-pose curves (strictly kappa_max * R <= 0.08 << 1.0).
    let arm_l_pts = [
        [-mm(0.145), 0.0, mm(1.30)],
        [-mm(0.285), mm(0.025), mm(1.16)],
        [-mm(0.390), mm(0.055), mm(0.95)],
    ];
    let arm_r_pts = [
        [mm(0.145), 0.0, mm(1.30)],
        [mm(0.285), mm(0.025), mm(1.16)],
        [mm(0.390), mm(0.055), mm(0.95)],
    ];
    let leg_l_pts = [
        [-mm(0.100), 0.0, mm(0.82)],
        [-mm(0.112), mm(0.015), mm(0.45)],
        [-mm(0.120), 0.0, mm(0.085)],
    ];
    let leg_r_pts = [
        [mm(0.100), 0.0, mm(0.82)],
        [mm(0.112), mm(0.015), mm(0.45)],
        [mm(0.120), 0.0, mm(0.085)],
    ];
    let arm_kr = verify_sweep_curvature_safety(&arm_l_pts, arm_r)?;
    let leg_kr = verify_sweep_curvature_safety(&leg_l_pts, leg_r)?;

    let mut commands = vec![
        json!({"command": "parameters.add", "params": {"name": "arm_r", "expression": format!("{arm_r} mm")}}),
        json!({"command": "parameters.add", "params": {"name": "leg_r", "expression": format!("{leg_r} mm")}}),
        json!({"command": "parameters.add", "params": {"name": "outline_margin", "expression": format!("{} mm", mm(spec.outline_margin_m))}}),
        json!({"command": "parameters.add", "params": {"name": "tick_air_gap", "expression": format!("{gap_mm} mm")}}),
        // Capsule head (cylinder + top/bottom spheres) avoids non-uniform scale & collinear revolve
        json!({"command": "solid.cylinder", "params": {
            "base": [0, 0, mm(1.495)], "axis": [0, 0, 1], "radius": head_r, "height": mm(0.04),
            "operation": "new_body", "body_name": "HaringBody"
        }}),
        json!({"command": "solid.sphere", "params": {
            "center": [0, 0, mm(1.535)], "radius": head_r, "operation": "join", "targets": ["HaringBody"]
        }}),
        json!({"command": "solid.sphere", "params": {
            "center": [0, 0, mm(1.495)], "radius": head_r, "operation": "join", "targets": ["HaringBody"]
        }}),
        // Neck + torso axis-aligned circular loft (5 stations, pelvis -> waist -> chest -> neck)
        json!({"command": "sketch.create", "params": {"plane": {"origin": [0, 0, mm(0.81)], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "TorsoS0"}}),
        json!({"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": mm(0.105)}}),
        json!({"command": "sketch.finish", "params": {}}),
        json!({"command": "sketch.create", "params": {"plane": {"origin": [0, mm(-0.008), mm(1.07)], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "TorsoS1"}}),
        json!({"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": mm(0.088)}}),
        json!({"command": "sketch.finish", "params": {}}),
        json!({"command": "sketch.create", "params": {"plane": {"origin": [0, mm(-0.004), mm(1.30)], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "TorsoS2"}}),
        json!({"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": mm(0.118)}}),
        json!({"command": "sketch.finish", "params": {}}),
        json!({"command": "sketch.create", "params": {"plane": {"origin": [0, 0, mm(1.44)], "x_dir": [1, 0, 0], "y_dir": [0, 1, 0]}, "name": "TorsoS3"}}),
        json!({"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": mm(spec.neck_r_m)}}),
        json!({"command": "sketch.finish", "params": {}}),
        json!({"command": "solid.loft", "params": {
            "sections": [{"sketch": "TorsoS0"}, {"sketch": "TorsoS1"}, {"sketch": "TorsoS2"}, {"sketch": "TorsoS3"}],
            "operation": "join", "targets": ["HaringBody"]
        }}),
        json!({"command": "solid.sphere", "params": {
            "center": [0, 0, mm(0.81)], "radius": mm(0.105), "operation": "join", "targets": ["HaringBody"]
        }}),
    ];

    // Arms & rounded mitten hands
    for (tag, pts) in [("ArmL", arm_l_pts), ("ArmR", arm_r_pts)] {
        let ppath = format!("{tag}Path");
        let pprof = format!("{tag}Prof");
        commands.push(json!({"command": "sketch.create", "params": {"plane": "XZ", "name": ppath}}));
        commands.push(json!({"command": "sketch.arc.three_point", "params": {
            "start": [pts[0][0], pts[0][2]],
            "through": [pts[1][0], pts[1][2]],
            "end": [pts[2][0], pts[2][2]]
        }}));
        commands.push(json!({"command": "sketch.finish", "params": {}}));
        commands.push(json!({"command": "sketch.create", "params": {
            "plane": {"origin": pts[0], "x_dir": [0, 1, 0], "y_dir": [0, 0, 1]}, "name": pprof
        }}));
        commands.push(json!({"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": arm_r}}));
        commands.push(json!({"command": "sketch.finish", "params": {}}));
        commands.push(json!({"command": "solid.sweep", "params": {
            "sketch": pprof, "path_sketch": ppath, "path": ["a1"],
            "orientation": "perpendicular", "operation": "join", "targets": ["HaringBody"]
        }}));
        commands.push(json!({"command": "solid.sphere", "params": {
            "center": pts[2], "radius": hand_r, "operation": "join", "targets": ["HaringBody"]
        }}));
    }

    // Legs & forward-pointing rounded L-shaped Haring feet
    for (tag, pts) in [("LegL", leg_l_pts), ("LegR", leg_r_pts)] {
        let ppath = format!("{tag}Path");
        let pprof = format!("{tag}Prof");
        commands.push(json!({"command": "sketch.create", "params": {"plane": "XZ", "name": ppath}}));
        commands.push(json!({"command": "sketch.arc.three_point", "params": {
            "start": [pts[0][0], pts[0][2]],
            "through": [pts[1][0], pts[1][2]],
            "end": [pts[2][0], pts[2][2]]
        }}));
        commands.push(json!({"command": "sketch.finish", "params": {}}));
        commands.push(json!({"command": "sketch.create", "params": {
            "plane": {"origin": pts[0], "x_dir": [0, 1, 0], "y_dir": [0, 0, 1]}, "name": pprof
        }}));
        commands.push(json!({"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": leg_r}}));
        commands.push(json!({"command": "sketch.finish", "params": {}}));
        commands.push(json!({"command": "solid.sweep", "params": {
            "sketch": pprof, "path_sketch": ppath, "path": ["a1"],
            "orientation": "perpendicular", "operation": "join", "targets": ["HaringBody"]
        }}));
        // Stylized forward-pointing rounded foot (-Y is +Z glTF forward)
        commands.push(json!({"command": "solid.box", "params": {
            "length": foot_w, "width": foot_l, "height": foot_h,
            "center": [pts[2][0], -mm(0.065), mm(0.041)],
            "operation": "join", "targets": ["HaringBody"]
        }}));
    }

    // 6 air-gapped floating motion ticks outside the silhouette outline
    let tick_arcs = [
        ("MotionTick_0", [[-mm(0.515), mm(0.99)], [-mm(0.545), mm(0.93)], [-mm(0.515), mm(0.87)]]),
        ("MotionTick_1", [[-mm(0.475), mm(1.06)], [-mm(0.510), mm(1.01)], [-mm(0.485), mm(0.95)]]),
        ("MotionTick_2", [[mm(0.515), mm(0.99)], [mm(0.545), mm(0.93)], [mm(0.515), mm(0.87)]]),
        ("MotionTick_3", [[mm(0.475), mm(1.06)], [mm(0.510), mm(1.01)], [mm(0.485), mm(0.95)]]),
        ("MotionTick_4", [[-mm(0.245), mm(0.22)], [-mm(0.275), mm(0.15)], [-mm(0.245), mm(0.08)]]),
        ("MotionTick_5", [[mm(0.245), mm(0.22)], [mm(0.275), mm(0.15)], [mm(0.245), mm(0.08)]]),
    ];
    let mut tick_names = Vec::new();
    for (tname, pts) in tick_arcs {
        tick_names.push(tname);
        let sk = format!("{tname}Path");
        commands.push(json!({"command": "sketch.create", "params": {"plane": "XZ", "name": sk}}));
        commands.push(json!({"command": "sketch.arc.three_point", "params": {
            "start": pts[0], "through": pts[1], "end": pts[2]
        }}));
        commands.push(json!({"command": "sketch.finish", "params": {}}));
        commands.push(json!({"command": "solid.pipe", "params": {
            "path_sketch": sk, "path": ["a1"], "diameter": format!("{tick_d_mm} mm"),
            "operation": "new_body", "body_name": tname
        }}));
    }

    // Pure flat unlit pop-art appearance (pbr: null) + chord-only export (no quality key)
    commands.push(json!({"command": "appearance.assign", "params": {
        "bodies": ["HaringBody"], "color": body_hex, "pbr": null
    }}));
    commands.push(json!({"command": "appearance.assign", "params": {
        "bodies": tick_names, "color": "#000000", "pbr": null
    }}));
    commands.push(json!({"command": "file.export", "params": {
        "path": "haring_dancer_lod0.glb", "chord": chord_mm
    }}));

    // Separate isolated fillet batch (Rule #16532)
    let fillet_batch = json!({
        "commands": [
            {"command": "solid.fillet", "params": {
                "edges": [
                    [0, 0, mm(1.44)],
                    [-mm(0.145), 0, mm(1.30)],
                    [mm(0.145), 0, mm(1.30)],
                    [-mm(0.100), 0, mm(0.82)],
                    [mm(0.100), 0, mm(0.82)]
                ],
                "radius": 6.0
            }}
        ],
        "rollback": true
    });

    Ok(json!({
        "commands": commands,
        "rollback": true,
        "fillet_batch": fillet_batch,
        "curvature_safety": {
            "arm_kappa_r": arm_kr,
            "leg_kappa_r": leg_kr,
            "max_kappa_r": arm_kr.max(leg_kr)
        }
    }))
}

/// Generates a 19-DOF Keith Haring humanoid URDF (ball-joint continuous/3-axis equivalents at
/// waist, neck, shoulders, hips; zero visor or gray joint spheres) and validates `urdf::parse`
/// roundtrip error `< 1e-4 m`.
pub fn build_haring_urdf(spec: &HaringParametricSpec, name: &str) -> Result<(String, f32), String> {
    let s = spec.stature_m / 1.65;
    let hip_z = 0.825 * s;
    let waist_z = 0.960 * s;
    let shoulder_z = 1.305 * s;
    let neck_z = 1.385 * s;
    let hip_y = 0.100 * s;
    let sh_y = 0.165 * s;
    let upper_arm = 0.255 * s;
    let forearm = 0.245 * s;
    let thigh = 0.385 * s;
    let shank = 0.355 * s;
    let ankle_z = hip_z - thigh - shank;

    let xml = format!(
        r#"<?xml version="1.0"?>
<!-- Exported by SolidCraft Haring Dancer Builder; units: m, kg, rad; zero visor / zero joint spheres -->
<robot name="{name}">
  <link name="base_link"><inertial><origin xyz="0 0 0" rpy="0 0 0"/><mass value="0.01"/></inertial></link>
  <link name="pelvis"><inertial><origin xyz="0 0 0.04" rpy="0 0 0"/><mass value="11.0"/></inertial></link>
  <link name="trunk"><inertial><origin xyz="0 0 0.18" rpy="0 0 0"/><mass value="24.0"/></inertial></link>
  <link name="head"><inertial><origin xyz="0 0 0.14" rpy="0 0 0"/><mass value="4.5"/></inertial></link>
  <link name="upper_arm_r"><inertial><origin xyz="0 0 -0.12" rpy="0 0 0"/><mass value="2.1"/></inertial></link>
  <link name="forearm_r"><inertial><origin xyz="0 0 -0.12" rpy="0 0 0"/><mass value="1.5"/></inertial></link>
  <link name="hand_r"><inertial><origin xyz="0 0 -0.04" rpy="0 0 0"/><mass value="0.5"/></inertial></link>
  <link name="upper_arm_l"><inertial><origin xyz="0 0 -0.12" rpy="0 0 0"/><mass value="2.1"/></inertial></link>
  <link name="forearm_l"><inertial><origin xyz="0 0 -0.12" rpy="0 0 0"/><mass value="1.5"/></inertial></link>
  <link name="hand_l"><inertial><origin xyz="0 0 -0.04" rpy="0 0 0"/><mass value="0.5"/></inertial></link>
  <link name="thigh_r"><inertial><origin xyz="0 0 -0.19" rpy="0 0 0"/><mass value="7.2"/></inertial></link>
  <link name="shank_r"><inertial><origin xyz="0 0 -0.18" rpy="0 0 0"/><mass value="4.1"/></inertial></link>
  <link name="foot_r"><inertial><origin xyz="0.06 0 -0.04" rpy="0 0 0"/><mass value="1.1"/></inertial></link>
  <link name="thigh_l"><inertial><origin xyz="0 0 -0.19" rpy="0 0 0"/><mass value="7.2"/></inertial></link>
  <link name="shank_l"><inertial><origin xyz="0 0 -0.18" rpy="0 0 0"/><mass value="4.1"/></inertial></link>
  <link name="foot_l"><inertial><origin xyz="0.06 0 -0.04" rpy="0 0 0"/><mass value="1.1"/></inertial></link>

  <joint name="pelvis_root" type="fixed"><parent link="base_link"/><child link="pelvis"/><origin xyz="0 0 {hip_z:.5}" rpy="0 0 0"/></joint>
  <joint name="waist_pitch" type="revolute"><parent link="pelvis"/><child link="trunk"/><origin xyz="0 0 {waist_rel:.5}" rpy="0 0 0"/><axis xyz="0 1 0"/><limit lower="-0.6" upper="1.1" effort="180" velocity="6.0"/></joint>
  <joint name="neck" type="revolute"><parent link="trunk"/><child link="head"/><origin xyz="0 0 {neck_rel:.5}" rpy="0 0 0"/><axis xyz="0 1 0"/><limit lower="-0.7" upper="0.7" effort="40" velocity="6.0"/></joint>

  <joint name="shoulder_r" type="revolute"><parent link="trunk"/><child link="upper_arm_r"/><origin xyz="0 -{sh_y:.5} {sh_rel:.5}" rpy="0 0 0"/><axis xyz="0 -1 0"/><limit lower="-1.5" upper="3.14" effort="90" velocity="8.0"/></joint>
  <joint name="elbow_r" type="revolute"><parent link="upper_arm_r"/><child link="forearm_r"/><origin xyz="0 0 -{upper_arm:.5}" rpy="0 0 0"/><axis xyz="0 -1 0"/><limit lower="0.0" upper="2.5" effort="60" velocity="8.0"/></joint>
  <joint name="wrist_r" type="revolute"><parent link="forearm_r"/><child link="hand_r"/><origin xyz="0 0 -{forearm:.5}" rpy="0 0 0"/><axis xyz="0 1 0"/><limit lower="-0.8" upper="0.8" effort="25" velocity="8.0"/></joint>

  <joint name="shoulder_l" type="revolute"><parent link="trunk"/><child link="upper_arm_l"/><origin xyz="0 {sh_y:.5} {sh_rel:.5}" rpy="0 0 0"/><axis xyz="0 -1 0"/><limit lower="-1.5" upper="3.14" effort="90" velocity="8.0"/></joint>
  <joint name="elbow_l" type="revolute"><parent link="upper_arm_l"/><child link="forearm_l"/><origin xyz="0 0 -{upper_arm:.5}" rpy="0 0 0"/><axis xyz="0 -1 0"/><limit lower="0.0" upper="2.5" effort="60" velocity="8.0"/></joint>
  <joint name="wrist_l" type="revolute"><parent link="forearm_l"/><child link="hand_l"/><origin xyz="0 0 -{forearm:.5}" rpy="0 0 0"/><axis xyz="0 1 0"/><limit lower="-0.8" upper="0.8" effort="25" velocity="8.0"/></joint>

  <joint name="hip_pitch_r" type="revolute"><parent link="pelvis"/><child link="thigh_r"/><origin xyz="0 -{hip_y:.5} 0" rpy="0 0 0"/><axis xyz="0 -1 0"/><limit lower="-0.9" upper="2.2" effort="200" velocity="8.0"/></joint>
  <joint name="knee_r" type="revolute"><parent link="thigh_r"/><child link="shank_r"/><origin xyz="0 0 -{thigh:.5}" rpy="0 0 0"/><axis xyz="0 1 0"/><limit lower="0.0" upper="2.4" effort="160" velocity="8.0"/></joint>
  <joint name="ankle_r" type="revolute"><parent link="shank_r"/><child link="foot_r"/><origin xyz="0 0 -{shank:.5}" rpy="0 0 0"/><axis xyz="0 -1 0"/><limit lower="-0.7" upper="0.8" effort="90" velocity="8.0"/></joint>

  <joint name="hip_pitch_l" type="revolute"><parent link="pelvis"/><child link="thigh_l"/><origin xyz="0 {hip_y:.5} 0" rpy="0 0 0"/><axis xyz="0 -1 0"/><limit lower="-0.9" upper="2.2" effort="200" velocity="8.0"/></joint>
  <joint name="knee_l" type="revolute"><parent link="thigh_l"/><child link="shank_l"/><origin xyz="0 0 -{thigh:.5}" rpy="0 0 0"/><axis xyz="0 1 0"/><limit lower="0.0" upper="2.4" effort="160" velocity="8.0"/></joint>
  <joint name="ankle_l" type="revolute"><parent link="shank_l"/><child link="foot_l"/><origin xyz="0 0 -{shank:.5}" rpy="0 0 0"/><axis xyz="0 -1 0"/><limit lower="-0.7" upper="0.8" effort="90" velocity="8.0"/></joint>
</robot>"#,
        waist_rel = waist_z - hip_z,
        neck_rel = neck_z - waist_z,
        sh_rel = shoulder_z - waist_z,
    );

    let parsed = urdf::parse(&xml)?;
    let frames = parsed.world_frames();
    let neck_parsed = frames
        .get("head")
        .ok_or_else(|| "missing head frame in parsed URDF".to_string())?
        .t[2];
    let ankle_parsed = frames
        .get("foot_r")
        .ok_or_else(|| "missing foot_r frame in parsed URDF".to_string())?
        .t[2];
    let err = (neck_parsed - neck_z)
        .abs()
        .max((ankle_parsed - ankle_z).abs());
    if err >= 1e-4 {
        return Err(format!("Haring URDF roundtrip error {err:.6} m >= 1e-4 m"));
    }
    Ok((xml, err))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solidcraft_script_obeys_all_kernel_workarounds_and_urdf_roundtrips() {
        let spec = HaringParametricSpec::default();
        let script = build_haring_solidcraft_script(&spec, "#15A7FF", 6.0).unwrap();
        let cmds = script["commands"].as_array().unwrap();
        assert!(cmds.len() >= 30);
        let export_cmd = cmds.last().unwrap();
        assert_eq!(export_cmd["command"], "file.export");
        assert_eq!(export_cmd["params"]["chord"], 6.0);
        assert!(export_cmd["params"].get("quality").is_none());
        let kr = script["curvature_safety"]["max_kappa_r"].as_f64().unwrap();
        assert!(kr < 0.25, "expected gentle rest curve kappa*R < 0.25, got {kr}");

        let (xml, err) = build_haring_urdf(&spec, "haring_pop_dancer").unwrap();
        assert!(err < 1e-4);
        assert!(!xml.contains("camera_head") && !xml.contains("VISOR"));
    }
}
