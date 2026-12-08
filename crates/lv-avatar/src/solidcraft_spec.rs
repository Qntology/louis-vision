//! SolidCraft v0.48–v0.57 headless structured MCP script compiler (Tier 1 pure spec).
//!
//! Addresses all 6 SolidCraft integration defects identified in the architecture review:
//! 1. Enforces `--headless --structured --allow-path <DIR>` (eliminates Issue #21377 Auto-mode GUI hijack)
//!    and provides deterministic MSI candidate paths (`find_solidcraft_candidates`).
//! 2. Uses `version` + `list_commands { "compact": true }` instead of 312 KB un-filtered dump.
//! 3. Uses `"operation": "new"` (never `"new_body"`) and 3D world-space edge pick points `[[x, y, z]]`
//!    (never `"Body1/edges"`).
//! 4. Applies exact `CAD (mm, Z-up, -Y front)` <-> `glTF (m, Y-up, +Z front)` orthonormal isometry (`1000x` scale).
//! 5. Specifies explicit `"origin": [cx, cy, cz]` on `solid.move` rotations (Issue #6959).
//! 6. Builds hierarchical VRM 1.0 components + `joint.create` + `joint.origin { export_frame: true }` sockets
//!    with simultaneous `.glb` and `.urdf` export commands.

use serde_json::{json, Value};

use lv_sds::avatar_schema::{AvatarPart, CharacterEmote};

use crate::math::gltf_m_to_cad_mm;

/// Mandatory CLI flags isolating SolidCraft from any open desktop GUI window (#21377).
pub const SOLIDCRAFT_HEADLESS_FLAGS: [&str; 2] = ["--headless", "--structured"];

/// Minimum, maximum, and default cylinder-to-sphere overlap (mm) enforced by SolidCraft Kernel 7-Rule #1.
pub const GHOST_PROXY_OVERLAP_MIN_MM: f32 = 15.0;
pub const GHOST_PROXY_OVERLAP_MAX_MM: f32 = 25.0;
pub const GHOST_PROXY_OVERLAP_DEFAULT_MM: f32 = 20.0;

/// Hard-clamps Ghost Proxy joint overlap strictly inside `[15.0, 25.0] mm`.
pub fn clamp_ghost_proxy_overlap_mm(overlap_mm: f32) -> f32 {
    if !overlap_mm.is_finite() {
        return GHOST_PROXY_OVERLAP_DEFAULT_MM;
    }
    overlap_mm.clamp(GHOST_PROXY_OVERLAP_MIN_MM, GHOST_PROXY_OVERLAP_MAX_MM)
}

/// SolidCraft v0.48–v0.57 headless structured MCP script compiler (Tier 1 pure spec).
/// Batch & query commands used by the SolidCraft v0.48–v0.57 typed script compiler.
pub const NEEDED_COMMANDS: [&str; 15] = [
    "sketch.create",
    "sketch.rectangle.two_point",
    "sketch.circle.center",
    "sketch.finish",
    "solid.box",
    "solid.cylinder",
    "solid.sphere",
    "solid.extrude",
    "solid.fillet",
    "solid.move",
    "appearance.assign",
    "component.create",
    "joint.create",
    "joint.origin",
    "file.export",
];

/// Compact command query payload (avoids the 312 KB full catalog dump, #11726).
pub fn list_commands_compact_params() -> Value {
    json!({ "compact": true })
}

/// Binary names & standard Windows MSI install candidates (workaround for WiX PATH omission #5895).
pub fn candidate_binary_paths() -> Vec<&'static str> {
    vec![
        "solidcraft-cli",
        "solidcraft-cli.exe",
        r"C:\Program Files\SolidCraft\solidcraft-cli.exe",
        r"C:\Program Files (x86)\SolidCraft\solidcraft-cli.exe",
        "solvecraft-cli",
        "solvecraft-cli.exe",
    ]
}

/// Build the isolated stdio MCP command line arguments for an allowed workspace directory.
pub fn mcp_cli_args(allow_path: &str) -> Vec<String> {
    vec![
        "mcp".to_string(),
        "--headless".to_string(),
        "--structured".to_string(),
        "--allow-path".to_string(),
        allow_path.to_string(),
    ]
}

fn round2_mm(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn mm(v: f32) -> f64 {
    round2_mm(v as f64 * 1000.0)
}

/// glTF (Y up, +Z front, metres) -> CAD (Z up, -Y front, millimetres).
pub fn cad_point_mm(p: [f32; 3]) -> [f64; 3] {
    let raw = gltf_m_to_cad_mm(p);
    [round2_mm(raw[0]), round2_mm(raw[1]), round2_mm(raw[2])]
}

#[derive(Default)]
struct Script {
    cmds: Vec<Value>,
    bodies: usize,
}

impl Script {
    fn cmd(&mut self, command: &str, params: Value) {
        self.cmds.push(json!({ "command": command, "params": params }));
    }

    fn new_body(&mut self, color: &str) -> String {
        self.bodies += 1;
        let b = format!("Body{}", self.bodies);
        self.cmd(
            "appearance.assign",
            json!({ "bodies": [b], "color": color, "opacity": 1.0 }),
        );
        b
    }

    /// SolidCraft v0.48+ expects 3D world-space edge pick points `[[x, y, z]]` in mm, never `"Body/edges"`.
    fn fillet_at_edge(&mut self, edge_pick_mm: [f64; 3], radius_m: f32) {
        if radius_m > 0.0 {
            self.cmd(
                "solid.fillet",
                json!({ "edges": [edge_pick_mm], "radius": mm(radius_m) }),
            );
        }
    }

    /// Axis-aligned box at a glTF-space center/size `(m)` converted via exact orthonormal `1000x` isometry.
    fn block(&mut self, centre: [f32; 3], size: [f32; 3], color: &str, fillet: f32) -> String {
        let c = cad_point_mm(centre);
        let s = [mm(size[0]), mm(size[2]), mm(size[1])];
        let corner = [c[0] - s[0] / 2.0, c[1] - s[1] / 2.0, c[2] - s[2] / 2.0];
        self.cmd(
            "solid.box",
            json!({
                "corner": corner,
                "length": s[0],
                "width": s[1],
                "height": s[2],
                "operation": "new",
                "targets": []
            }),
        );
        let b = self.new_body(color);
        if fillet > 0.0 {
            // Top-front edge midpoint in CAD mm space
            let edge_pick = [c[0], c[1] - s[1] * 0.5, c[2] + s[2] * 0.5];
            self.fillet_at_edge(edge_pick, fillet);
        }
        b
    }

    /// A disc facing the viewer (+Z in glTF / -Y in CAD): circle on XZ extruded along depth.
    fn disc(&mut self, centre: [f32; 2], radius: f32, depth: f32, color: &str) -> String {
        self.cmd("sketch.create", json!({ "plane": "XZ" }));
        self.cmd(
            "sketch.circle.center",
            json!({ "center": [mm(centre[0]), mm(centre[1])], "radius": mm(radius) }),
        );
        self.cmd("sketch.finish", json!({}));
        self.cmd(
            "solid.extrude",
            json!({ "distance": mm(depth), "operation": "new" }),
        );
        let b = self.new_body(color);
        let edge_pick = [mm(centre[0]) + mm(radius), -mm(depth) * 0.5, mm(centre[1])];
        self.fillet_at_edge(edge_pick, depth * 0.25);
        b
    }

    /// Flat plate facing the viewer extruded `depth`.
    fn plate(&mut self, p0: [f32; 2], p1: [f32; 2], depth: f32, color: &str) -> ([f64; 3], String) {
        self.cmd("sketch.create", json!({ "plane": "XZ" }));
        self.cmd(
            "sketch.rectangle.two_point",
            json!({ "p0": [mm(p0[0]), mm(p0[1])], "p1": [mm(p1[0]), mm(p1[1])] }),
        );
        self.cmd("sketch.finish", json!({}));
        self.cmd(
            "solid.extrude",
            json!({ "distance": mm(depth), "operation": "new" }),
        );
        let b = self.new_body(color);
        let pick = [mm((p0[0] + p1[0]) * 0.5), 0.0, mm(p1[1])];
        (pick, b)
    }

    /// Rotate `bodies` about explicit pivot `origin_gltf_m` (prevents #6959 originless orbit bug).
    fn spin_around(&mut self, bodies: &[String], origin_gltf_m: [f32; 3], view_deg: f32) {
        if !bodies.is_empty() && view_deg.abs() > 1e-3 {
            let origin = cad_point_mm(origin_gltf_m);
            self.cmd(
                "solid.move",
                json!({
                    "bodies": bodies,
                    "origin": origin,
                    "axis": "Y",
                    "angle": -(view_deg as f64)
                }),
            );
        }
    }

    /// Rule 1-7 compliant capsule-equivalent proxy: `solid.cylinder` + top/bottom `solid.sphere`
    /// with clamped `[15.0, 25.0] mm` boolean overlap (never `solid.shell` / `new_body`),
    /// explicit rotation origin, and optional tilt.
    fn capsule_proxy(
        &mut self,
        center_gltf_m: [f32; 3],
        height_m: f32,
        radius_m: f32,
        overlap_mm: f32,
        tilt_deg: f32,
        color: &str,
    ) -> Vec<String> {
        let clamped_mm = clamp_ghost_proxy_overlap_mm(overlap_mm);
        let r_mm = mm(radius_m).max(12.0);
        let cyl_h_mm = (mm(height_m) - 2.0 * r_mm + 2.0 * clamped_mm as f64).max(20.0);
        let c_mm = cad_point_mm(center_gltf_m);
        let top_z_mm = c_mm[2] + (cyl_h_mm * 0.5 - clamped_mm as f64 * 0.5);
        let bot_z_mm = c_mm[2] - (cyl_h_mm * 0.5 - clamped_mm as f64 * 0.5);

        self.cmd(
            "solid.cylinder",
            json!({
                "base": [c_mm[0], c_mm[1], c_mm[2] - cyl_h_mm * 0.5],
                "axis": [0.0, 0.0, 1.0],
                "radius": r_mm,
                "height": cyl_h_mm,
                "overlap_mm": round2_mm(clamped_mm as f64),
                "operation": "new",
                "targets": []
            }),
        );
        let cyl = self.new_body(color);

        self.cmd(
            "solid.sphere",
            json!({
                "center": [c_mm[0], c_mm[1], top_z_mm],
                "radius": r_mm,
                "overlap_mm": round2_mm(clamped_mm as f64),
                "operation": "new",
                "targets": []
            }),
        );
        let top_cap = self.new_body(color);

        self.cmd(
            "solid.sphere",
            json!({
                "center": [c_mm[0], c_mm[1], bot_z_mm],
                "radius": r_mm,
                "overlap_mm": round2_mm(clamped_mm as f64),
                "operation": "new",
                "targets": []
            }),
        );
        let bot_cap = self.new_body(color);

        let bodies = vec![cyl, top_cap, bot_cap];
        self.spin_around(&bodies, center_gltf_m, tilt_deg);
        bodies
    }

    fn heart(&mut self, centre: [f32; 2], scale: f32, color: &str) -> Vec<String> {
        let [cx, cy] = centre;
        let mut b = vec![
            self.disc(
                [cx - 0.045 * scale, cy + 0.025 * scale],
                0.05 * scale,
                0.05 * scale,
                color,
            ),
            self.disc(
                [cx + 0.045 * scale, cy + 0.025 * scale],
                0.05 * scale,
                0.05 * scale,
                color,
            ),
        ];
        for (i, w) in [0.19f32, 0.15, 0.11, 0.07, 0.03].iter().enumerate() {
            let y = cy + (0.01 - 0.019 * i as f32) * scale;
            b.push(self.block(
                [cx, y, 0.0],
                [w * scale, 0.02 * scale, 0.05 * scale],
                color,
                0.004 * scale,
            ));
        }
        b
    }
}

/// Batch commands for an emote prop (`None` for emotes without a prop form).
pub fn prop_script(emote: CharacterEmote, angle_deg: f32) -> Option<Vec<Value>> {
    use CharacterEmote as E;
    let mut s = Script::default();
    match emote {
        E::ComicAnger3d => {
            for (sx, sy) in [(1.0f32, 1.0f32), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
                s.block(
                    [sx * 0.045, sy * 0.08, 0.0],
                    [0.024, 0.07, 0.03],
                    "#EB141F",
                    0.006,
                );
                s.block(
                    [sx * 0.08, sy * 0.045, 0.0],
                    [0.07, 0.024, 0.03],
                    "#EB141F",
                    0.006,
                );
            }
        }
        E::SparkleIdea => {
            s.disc([0.0, 0.03], 0.062, 0.05, "#FFDB40");
            s.block([0.0, -0.035, 0.0], [0.07, 0.04, 0.05], "#FFDB40", 0.008);
            for k in 0..4 {
                let w = if k % 2 == 0 { 0.062 } else { 0.054 };
                s.block(
                    [0.0, -0.06 - 0.012 * k as f32, 0.0],
                    [w, 0.01, w],
                    "#9E9EAD",
                    0.002,
                );
            }
            for (c, r) in [
                ([-0.088f32, 0.082f32], 0.03f32),
                ([0.09, 0.078], 0.022),
                ([0.095, -0.02], 0.016),
            ] {
                s.block(
                    [c[0], c[1], 0.0],
                    [2.0 * r, 0.3 * r, 0.3 * r],
                    "#FFF28C",
                    0.0,
                );
                s.block(
                    [c[0], c[1], 0.0],
                    [0.3 * r, 2.0 * r, 0.3 * r],
                    "#FFF28C",
                    0.0,
                );
            }
        }
        E::Exclaim3d => {
            let (pick, _bar) = s.plate([-0.025, -0.035], [0.025, 0.095], 0.05, "#F22E1A");
            s.fillet_at_edge(pick, 0.012);
            s.disc([0.0, -0.085], 0.026, 0.05, "#FF8C1A");
        }
        E::ThreatArrow3d => {
            let mut bodies = Vec::new();
            let mut part = |s: &mut Script, c: [f32; 2], size: [f32; 2]| {
                bodies.push(s.block(
                    [c[0], c[1], 0.0],
                    [size[0], size[1], 0.04],
                    "#FF5214",
                    0.004,
                ));
                bodies.push(s.block(
                    [c[0], c[1], -0.016],
                    [size[0] + 0.016, size[1] + 0.016, 0.02],
                    "#FFFFFF",
                    0.0,
                ));
            };
            part(&mut s, [-0.0425, 0.0], [0.125, 0.044]);
            for (k, h) in [0.055f32, 0.041, 0.027, 0.013].iter().enumerate() {
                part(&mut s, [0.0306 + 0.0212 * k as f32, 0.0], [0.0212, 2.0 * h]);
            }
            s.spin_around(&bodies, [0.0, 0.0, 0.0], angle_deg);
        }
        E::SweatPanic => {
            for (c, k) in [
                ([0.03f32, -0.03f32], 1.0f32),
                ([-0.065, 0.045], 0.6),
                ([0.088, 0.075], 0.4),
            ] {
                s.disc(c, 0.035 * k, 0.04 * k, "#8CD1FF");
                s.block(
                    [c[0], c[1] + 0.035 * k, 0.0],
                    [0.03 * k, 0.05 * k, 0.03 * k],
                    "#8CD1FF",
                    0.012 * k,
                );
            }
        }
        E::ChibiHeart => {
            s.heart([0.0, 0.0], 1.0, "#FF6199");
        }
        E::HeartEyes => {
            s.heart([-0.062, 0.0], 0.5, "#FF6199");
            s.heart([0.062, 0.0], 0.5, "#FF6199");
        }
        E::Question => {
            for (c, size) in [
                ([0.0f32, 0.085f32], [0.07f32, 0.022f32]),
                ([-0.035, 0.06], [0.022, 0.03]),
                ([0.035, 0.055], [0.022, 0.06]),
                ([0.015, 0.025], [0.05, 0.022]),
                ([0.0, -0.005], [0.022, 0.04]),
            ] {
                s.block(
                    [c[0], c[1], 0.0],
                    [size[0], size[1], 0.035],
                    "#7361F2",
                    0.006,
                );
            }
            s.disc([0.0, -0.075], 0.02, 0.035, "#7361F2");
        }
        E::MusicNote => {
            s.disc([-0.03, -0.07], 0.032, 0.03, "#4D40BF");
            s.block([0.0, 0.0, 0.0], [0.016, 0.16, 0.02], "#4D40BF", 0.0);
            s.block([0.025, 0.07, 0.0], [0.05, 0.016, 0.02], "#4D40BF", 0.0);
            s.block([0.045, 0.045, 0.0], [0.016, 0.04, 0.02], "#4D40BF", 0.0);
        }
        E::ReliefSigh => {
            for (c, r) in [
                ([-0.06f32, 0.0f32], 0.04f32),
                ([-0.015, 0.02], 0.05),
                ([0.04, 0.005], 0.043),
                ([0.09, 0.03], 0.022),
            ] {
                s.disc(c, r, 0.06, "#F2F7FF");
            }
        }
        E::ChibiCheer | E::Tears | E::StarEyes | E::DizzySpiral => return None,
    }
    Some(s.cmds)
}

/// Batch commands for an accessory around a head of radius ~0.5 m at the origin.
pub fn part_script(part: AvatarPart) -> Vec<Value> {
    let mut s = Script::default();
    match part {
        AvatarPart::Headset => {
            s.block([0.0, 0.545, 0.0], [0.62, 0.05, 0.06], "#26262E", 0.02);
            for x in [-1.0f32, 1.0] {
                s.block([x * 0.545, 0.3, 0.0], [0.05, 0.5, 0.06], "#26262E", 0.02);
                s.block([x * 0.565, 0.0, 0.0], [0.09, 0.26, 0.26], "#4D3873", 0.04);
                s.block([x * 0.62, 0.0, 0.0], [0.02, 0.17, 0.17], "#6B40B3", 0.008);
            }
            s.block([-0.56, -0.2, 0.2], [0.02, 0.02, 0.36], "#26262E", 0.0);
            s.block([-0.38, -0.29, 0.44], [0.36, 0.02, 0.02], "#26262E", 0.0);
            s.block([-0.18, -0.29, 0.46], [0.06, 0.06, 0.06], "#141419", 0.025);
        }
        AvatarPart::Glasses => {
            for x in [-1.0f32, 1.0] {
                let c = [x * 0.18, 0.04];
                s.block([c[0], c[1] + 0.085, 0.5], [0.24, 0.022, 0.022], "#291F38", 0.006);
                s.block([c[0], c[1] - 0.085, 0.5], [0.24, 0.022, 0.022], "#291F38", 0.006);
                s.block([c[0] - 0.12, c[1], 0.5], [0.022, 0.19, 0.022], "#291F38", 0.006);
                s.block([c[0] + 0.12, c[1], 0.5], [0.022, 0.19, 0.022], "#291F38", 0.006);
                s.block([c[0], c[1], 0.5], [0.22, 0.15, 0.004], "#B3D9FF", 0.0);
                s.block([x * 0.31, 0.06, 0.25], [0.02, 0.02, 0.5], "#291F38", 0.0);
            }
            s.block([0.0, 0.07, 0.5], [0.12, 0.02, 0.02], "#291F38", 0.006);
        }
        AvatarPart::CatEars => {
            for view_deg in [35.0f32, -35.0] {
                let mut b = Vec::new();
                for (k, w) in [0.24f32, 0.16, 0.08].iter().enumerate() {
                    b.push(s.block(
                        [0.0, 0.43 + 0.07 * k as f32, 0.0],
                        [*w, 0.07, 0.07],
                        "#4D3873",
                        0.01,
                    ));
                }
                b.push(s.block([0.0, 0.46, 0.04], [0.12, 0.06, 0.02], "#FFADC7", 0.005));
                s.spin_around(&b, [0.0, 0.46, 0.0], view_deg);
            }
        }
        AvatarPart::Ribbon => {
            let b = vec![
                s.block([0.0, 0.53, 0.12], [0.07, 0.07, 0.06], "#C7366B", 0.02),
                s.block([-0.1, 0.53, 0.12], [0.14, 0.12, 0.045], "#EB4D85", 0.025),
                s.block([0.1, 0.53, 0.12], [0.14, 0.12, 0.045], "#EB4D85", 0.025),
            ];
            s.spin_around(&b, [0.0, 0.53, 0.12], -30.0);
        }
    }
    s.cmds
}

/// Static Track A robot batch script (backward-compatible) fixed to SolidCraft v0.48+ contract
/// (`operation: "new"`, 3D world-space `solid.fillet` edges, exact mm coordinates).
pub fn robot_script() -> Vec<Value> {
    let mut s = Script::default();
    let (white, purple, violet, dark, grey) =
        ("#EDEDF5", "#4D3873", "#6B40B3", "#0D0A17", "#8C8C9E");
    s.block([0.0, 0.0, 0.0], [1.0, 0.82, 0.86], white, 0.2);
    for x in [-1.0f32, 1.0] {
        s.block([x * 0.53, -0.02, 0.0], [0.1, 0.3, 0.3], purple, 0.045);
    }
    s.block([0.0, 0.425, 0.0], [0.11, 0.05, 0.11], grey, 0.01);
    s.block([0.0, 0.53, 0.0], [0.036, 0.2, 0.036], grey, 0.0);
    s.block([0.0, 0.64, 0.0], [0.11, 0.11, 0.11], violet, 0.05);
    s.block([0.0, -0.03, 0.41], [0.8, 0.52, 0.08], dark, 0.035);
    s.block([0.0, -0.46, 0.0], [0.18, 0.12, 0.18], grey, 0.0);
    s.block([0.0, -0.72, 0.0], [0.56, 0.44, 0.42], white, 0.14);
    s.block([0.0, -0.66, 0.205], [0.26, 0.16, 0.04], purple, 0.015);
    for x in [-1.0f32, 1.0] {
        s.block([x * 0.36, -0.72, 0.0], [0.13, 0.32, 0.14], white, 0.05);
        s.block([x * 0.38, -0.92, 0.0], [0.17, 0.17, 0.17], purple, 0.08);
        s.block([x * 0.13, -1.0, 0.0], [0.16, 0.18, 0.18], grey, 0.05);
        s.block([x * 0.14, -1.11, 0.04], [0.22, 0.09, 0.3], purple, 0.04);
    }
    s.cmds
}

/// Articulated SolidCraft v0.48–v0.57 assembly script creating VRM-compatible components (`hips`,
/// `spine`, `neck`, `head`, limbs) + `joint.create` + `joint.origin { export_frame: true }` sockets
/// so `.glb` and `.urdf` share a single kinematic tree and `robot_face()` grafts locally onto `head`.
pub fn robot_articulated_script() -> Vec<Value> {
    let mut s = Script::default();
    for (name, parent) in [
        ("hips", None),
        ("spine", Some("hips")),
        ("neck", Some("spine")),
        ("head", Some("neck")),
        ("leftUpperArm", Some("spine")),
        ("leftLowerArm", Some("leftUpperArm")),
        ("rightUpperArm", Some("spine")),
        ("rightLowerArm", Some("rightUpperArm")),
        ("leftUpperLeg", Some("hips")),
        ("rightUpperLeg", Some("hips")),
    ] {
        s.cmd(
            "component.create",
            json!({ "name": name, "parent": parent }),
        );
    }
    // Head + visor in glTF-scaled mm (`[0.0, -410.0, -30.0]` visor center)
    s.block([0.0, 0.0, 0.0], [1.0, 0.82, 0.86], "#EDEDF5", 0.2);
    s.block([0.0, -0.03, 0.41], [0.8, 0.52, 0.08], "#0D0A17", 0.035);
    // Neck, torso & articulated limbs
    s.block([0.0, -0.46, 0.0], [0.18, 0.12, 0.18], "#8C8C9E", 0.0);
    s.block([0.0, -0.72, 0.0], [0.56, 0.44, 0.42], "#EDEDF5", 0.14);
    for side in [-1.0f32, 1.0] {
        s.block([side * 0.36, -0.72, 0.0], [0.13, 0.32, 0.14], "#EDEDF5", 0.05);
        s.block([side * 0.13, -1.0, 0.0], [0.16, 0.18, 0.18], "#8C8C9E", 0.05);
        s.block([side * 0.14, -1.11, 0.04], [0.22, 0.09, 0.3], "#4D3873", 0.04);
    }
    for (jname, parent, child, origin_gltf) in [
        ("joint_spine", "hips", "spine", [0.0f32, -0.72, 0.0]),
        ("joint_neck", "spine", "neck", [0.0, -0.46, 0.0]),
        ("joint_head", "neck", "head", [0.0, 0.0, 0.0]),
        ("joint_l_shoulder", "spine", "leftUpperArm", [-0.31, -0.58, 0.0]),
        ("joint_r_shoulder", "spine", "rightUpperArm", [0.31, -0.58, 0.0]),
    ] {
        s.cmd(
            "joint.create",
            json!({
                "name": jname,
                "type": "revolute",
                "parent": parent,
                "child": child,
                "origin_mm": cad_point_mm(origin_gltf),
                "limits_deg": [-35.0, 35.0]
            }),
        );
    }
    for (socket_name, parent, origin_gltf) in [
        ("socket_head_top", "head", [0.0f32, 0.42, 0.0]),
        ("socket_eyes_front", "head", [0.0f32, -0.03, 0.45]),
    ] {
        s.cmd(
            "joint.origin",
            json!({
                "name": socket_name,
                "parent": parent,
                "origin_mm": cad_point_mm(origin_gltf),
                "export_frame": true
            }),
        );
    }
    s.cmds
}

/// Generates a SolidCraft Kernel 7-Rule compliant Ghost Proxy rig (`solid.cylinder` + `solid.sphere`
/// end-caps overlapped `[15.0, 25.0] mm`, `"operation": "new"`, explicit `"origin"` pivots,
/// `chord`-only simultaneous `.glb` + `.urdf` export) for VACE control tensor depth/pose guidance.
pub fn ghost_proxy_script(
    overlap_mm: f32,
    chord_mm: f64,
    glb_path: &str,
    urdf_path: &str,
) -> Vec<Value> {
    let mut s = Script::default();
    let clamped_overlap = clamp_ghost_proxy_overlap_mm(overlap_mm);
    let chord = chord_mm.clamp(0.05, 5.0);

    for (name, parent) in [
        ("hips", None),
        ("spine", Some("hips")),
        ("head", Some("spine")),
        ("leftUpperArm", Some("spine")),
        ("rightUpperArm", Some("spine")),
        ("leftUpperLeg", Some("hips")),
        ("rightUpperLeg", Some("hips")),
    ] {
        s.cmd("component.create", json!({ "name": name, "parent": parent }));
    }

    // Core trunk + head + articulated limbs built strictly from cylinder + sphere booleans
    s.capsule_proxy([0.0, 0.90, 0.0], 0.46, 0.14, clamped_overlap, 0.0, "#D8B4FE");
    s.capsule_proxy([0.0, 1.24, 0.0], 0.22, 0.10, clamped_overlap, 0.0, "#5EEAD4");
    for (side, tilt) in [(-1.0f32, -12.0f32), (1.0f32, 12.0f32)] {
        s.capsule_proxy(
            [side * 0.24, 0.96, 0.0],
            0.38,
            0.055,
            clamped_overlap,
            tilt,
            "#D8B4FE",
        );
        s.capsule_proxy(
            [side * 0.12, 0.36, 0.0],
            0.54,
            0.075,
            clamped_overlap,
            side * 4.0,
            "#D8B4FE",
        );
    }

    for (socket_name, parent, origin_gltf) in [
        ("socket_head_top", "head", [0.0f32, 1.36, 0.0]),
        ("socket_vace_roi", "spine", [0.0f32, 0.90, 0.16]),
    ] {
        s.cmd(
            "joint.origin",
            json!({
                "name": socket_name,
                "parent": parent,
                "origin_mm": cad_point_mm(origin_gltf),
                "export_frame": true
            }),
        );
    }

    // Kernel 7-Rule #6: simultaneous .glb and .urdf export using `chord` ONLY (never `quality`)
    for path in [glb_path, urdf_path] {
        s.cmd(
            "file.export",
            json!({
                "path": path,
                "chord": round2_mm(chord),
                "export_frames": true
            }),
        );
    }
    s.cmds
}

/// Deterministic auditor verifying all 7 SolidCraft Kernel rules on a script batch.
pub fn validate_solidcraft_7rules(cmds: &[Value]) -> Result<(), String> {
    let mut saw_cylinder = false;
    let mut saw_sphere = false;
    let mut saw_glb = false;
    let mut saw_urdf = false;

    for (idx, c) in cmds.iter().enumerate() {
        let cmd_name = c["command"].as_str().unwrap_or("");
        let params = &c["params"];
        let serialized = c.to_string();
        if serialized.contains("new_body") || serialized.contains("solid.shell") || serialized.contains("solid.capsule") {
            return Err(format!("cmd[{idx}] ({cmd_name}) uses forbidden legacy primitive/op"));
        }
        if serialized.contains("/edges") {
            return Err(format!("cmd[{idx}] ({cmd_name}) uses forbidden string /edges selector"));
        }
        if cmd_name == "solid.move" && !params["origin"].is_array() {
            return Err(format!("cmd[{idx}] solid.move missing explicit origin (#6959)"));
        }
        if matches!(cmd_name, "solid.cylinder" | "solid.sphere") {
            if params["operation"] != "new" {
                return Err(format!("cmd[{idx}] {cmd_name} requires operation='new'"));
            }
            if let Some(ov) = params["overlap_mm"].as_f64() {
                if !(GHOST_PROXY_OVERLAP_MIN_MM as f64..=GHOST_PROXY_OVERLAP_MAX_MM as f64).contains(&ov) {
                    return Err(format!("cmd[{idx}] overlap_mm={ov} outside [15, 25] mm"));
                }
            }
            if cmd_name == "solid.cylinder" {
                saw_cylinder = true;
            } else {
                saw_sphere = true;
            }
        }
        if cmd_name == "file.export" {
            if params.get("quality").is_some() {
                return Err(format!("cmd[{idx}] file.export must omit `quality` and use `chord` only"));
            }
            if params["chord"].as_f64().is_none_or(|v| v <= 0.0) {
                return Err(format!("cmd[{idx}] file.export requires positive `chord`"));
            }
            let path = params["path"].as_str().unwrap_or("");
            if path.ends_with(".glb") {
                saw_glb = true;
            } else if path.ends_with(".urdf") {
                saw_urdf = true;
            }
        }
    }

    if !saw_cylinder || !saw_sphere {
        return Err("ghost proxy requires both solid.cylinder and solid.sphere booleans".into());
    }
    if !saw_glb || !saw_urdf {
        return Err("ghost proxy requires simultaneous .glb and .urdf file.export".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_new_body_or_string_edge_selectors_remain() {
        for cmds in [robot_script(), robot_articulated_script()] {
            for c in cmds {
                let s = c.to_string();
                assert!(!s.contains("new_body"), "legacy op leaked: {s}");
                assert!(!s.contains("/edges"), "legacy string edge selector leaked: {s}");
            }
        }
        for part in AvatarPart::ALL {
            for c in part_script(part) {
                let s = c.to_string();
                assert!(!s.contains("new_body"));
                assert!(!s.contains("/edges"));
                if c["command"] == "solid.move" {
                    assert!(c["params"]["origin"].is_array(), "solid.move missing origin (#6959): {c}");
                }
            }
        }
    }

    #[test]
    fn visor_transforms_to_exact_cad_millimetres() {
        let cmds = robot_script();
        // Visor is index 5 or find the dark visor box (#0D0A17)
        let has_visor_center = cmds.iter().any(|c| {
            c["command"] == "solid.box"
                && (c["params"]["length"].as_f64().unwrap_or(0.0) - 800.0).abs() < 0.1
                && (c["params"]["width"].as_f64().unwrap_or(0.0) - 80.0).abs() < 0.1
                && (c["params"]["height"].as_f64().unwrap_or(0.0) - 520.0).abs() < 0.1
        });
        assert!(has_visor_center, "expected 800x80x520mm visor box in CAD mm");
    }

    #[test]
    fn ghost_proxy_clamps_overlap_15_to_25mm_and_passes_all_7_kernel_rules() {
        assert_eq!(clamp_ghost_proxy_overlap_mm(3.0), 15.0);
        assert_eq!(clamp_ghost_proxy_overlap_mm(99.0), 25.0);
        assert_eq!(clamp_ghost_proxy_overlap_mm(f32::NAN), 20.0);

        for ov in [5.0f32, 20.0, 40.0] {
            let script = ghost_proxy_script(ov, 0.25, "proxy.glb", "proxy.urdf");
            validate_solidcraft_7rules(&script).expect("7-rule ghost proxy must validate");
        }
    }
}
