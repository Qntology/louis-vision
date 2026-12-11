//! Canonical Avatar IR bridging VRM 1.0 skeletons, SolidCraft `.urdf` joint/socket frames,
//! and `louis-vision` XR Stage `DecomposedZBg` + Hazard OBB safety interlocks.

use serde::{Deserialize, Serialize};

use lv_sds::avatar_schema::{AvatarTrack, ExpressionTier};

use crate::mesh::MeshData;

/// Axis-aligned / oriented physical safety bounding box (lift, moving-head, U64 pyro).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HazardObbSpec {
    pub name: String,
    pub link_name: String,
    pub center_m: [f32; 3],
    pub half_extents_m: [f32; 3],
    pub axis_euler_rad: [f32; 3],
}

pub type VenueHazardObbSpec = HazardObbSpec;

/// Functional role for a virtual character interaction zone (exempt from `L1SafetyPark` halt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VirtualObbRole {
    ActorOcclusionMask,
    GraspIk,
    VaceRoi,
}

/// Virtual character interaction OBB (`actor_occlusion_mask`, `grasp_ik`, `vace_roi`).
/// Type-separated from physical [`HazardObbSpec`] so live performers can touch or occlude
/// virtual characters without triggering physical machinery `L1SafetyPark`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VirtualInteractionObbSpec {
    pub name: String,
    pub link_name: String,
    pub role: VirtualObbRole,
    pub center_m: [f32; 3],
    pub half_extents_m: [f32; 3],
    pub axis_euler_rad: [f32; 3],
    pub exempt_from_l1_halt: bool,
}

/// Exported attachment socket frame (`export_frame: true` in SolidCraft `.urdf` / glTF node).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SocketFrameSpec {
    pub socket_name: String,
    pub parent_link: String,
    pub local_offset_m: [f32; 3],
    pub local_quat_xyzw: [f32; 4],
}

/// Rigid link description with mass and inertia diagonal for URDF physics / FK depth synthesis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UrdfLinkSpec {
    pub name: String,
    pub mass_kg: f32,
    pub inertia_diag: [f32; 3],
    /// Symmetric 6-component inertia `[ixx, iyy, izz, ixy, ixz, iyz]` in `kg*m^2`.
    #[serde(default)]
    pub inertia_sym6: [f32; 6],
    pub bbox_min_m: [f32; 3],
    pub bbox_max_m: [f32; 3],
}

/// Articulated joint specification matching VRM 1.0 humanoid bones and SolidCraft `joint.create`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UrdfJointSpec {
    pub name: String,
    pub joint_type: String,
    pub parent_link: String,
    pub child_link: String,
    pub origin_xyz_m: [f32; 3],
    pub axis: [f32; 3],
    pub lower_rad: f32,
    pub upper_rad: f32,
}

/// Single canonical representation consumed by XR Stage (`DecomposedZBg` + Hazard OBB),
/// `raon-zena` overlay renderers, and `lv-avatar-wgpu` snapshot auditing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CanonicalAvatarIr {
    pub actor_id: String,
    pub track: AvatarTrack,
    pub expression_tier: ExpressionTier,
    pub grounded_y_m: f32,
    pub bounds_min_m: [f32; 3],
    pub bounds_max_m: [f32; 3],
    pub links: Vec<UrdfLinkSpec>,
    pub joints: Vec<UrdfJointSpec>,
    pub sockets: Vec<SocketFrameSpec>,
    /// Physical venue hazard OBBs (`L1SafetyPark` Halt on intrusion).
    pub hazard_obbs: Vec<HazardObbSpec>,
    /// Explicit physical machinery / U64 pyro OBB list (mirrors `hazard_obbs` for XR HUD layer).
    #[serde(default)]
    pub venue_hazard_obbs: Vec<HazardObbSpec>,
    /// Virtual character VACE ROI / grasp IK / actor occlusion OBBs (exempt from `L1SafetyPark`).
    #[serde(default)]
    pub virtual_interaction_obbs: Vec<VirtualInteractionObbSpec>,
}

impl CanonicalAvatarIr {
    /// Registers a physical stage hazard OBB that triggers `L1SafetyPark` when entered.
    pub fn push_venue_hazard_obb(&mut self, obb: HazardObbSpec) {
        self.hazard_obbs.push(obb.clone());
        self.venue_hazard_obbs.push(obb);
    }

    /// Registers a virtual character interaction zone that never triggers `L1SafetyPark`.
    pub fn push_virtual_interaction_obb(&mut self, mut obb: VirtualInteractionObbSpec) {
        obb.exempt_from_l1_halt = true;
        self.virtual_interaction_obbs.push(obb);
    }
}

/// Derive a [`CanonicalAvatarIr`] directly from a unified [`MeshData`].
pub fn ir_from_mesh(
    actor_id: impl Into<String>,
    mesh: &MeshData,
    track: AvatarTrack,
    expression_tier: ExpressionTier,
) -> CanonicalAvatarIr {
    let (bounds_min_m, bounds_max_m) = mesh.bounds();
    let cx = 0.5 * (bounds_min_m[0] + bounds_max_m[0]);
    let cy = 0.5 * (bounds_min_m[1] + bounds_max_m[1]);
    let cz = 0.5 * (bounds_min_m[2] + bounds_max_m[2]);
    let hx = 0.5 * (bounds_max_m[0] - bounds_min_m[0]).max(0.05);
    let hy = 0.5 * (bounds_max_m[1] - bounds_min_m[1]).max(0.05);
    let hz = 0.5 * (bounds_max_m[2] - bounds_min_m[2]).max(0.05);

    let mut links = Vec::new();
    let mut joints = Vec::new();
    let mut sockets = Vec::new();

    if let Some(skel) = &mesh.skeleton {
        for node in &skel.nodes {
            links.push(UrdfLinkSpec {
                name: node.name.clone(),
                mass_kg: 1.5,
                inertia_diag: [0.02, 0.02, 0.02],
                inertia_sym6: [0.02, 0.02, 0.02, 0.0, 0.0, 0.0],
                bbox_min_m: [-0.08, -0.08, -0.08],
                bbox_max_m: [0.08, 0.08, 0.08],
            });
            if let Some(p_idx) = node.parent {
                if let Some(parent) = skel.nodes.get(p_idx) {
                    joints.push(UrdfJointSpec {
                        name: format!("joint_{}_{}", parent.name, node.name),
                        joint_type: "revolute".to_string(),
                        parent_link: parent.name.clone(),
                        child_link: node.name.clone(),
                        origin_xyz_m: node.translation,
                        axis: [0.0, 1.0, 0.0],
                        lower_rad: -1.5708,
                        upper_rad: 1.5708,
                    });
                }
            }
            if node.name.eq_ignore_ascii_case("head") {
                sockets.push(SocketFrameSpec {
                    socket_name: "socket_head_top".to_string(),
                    parent_link: node.name.clone(),
                    local_offset_m: [0.0, 0.42, 0.0],
                    local_quat_xyzw: [0.0, 0.0, 0.0, 1.0],
                });
                sockets.push(SocketFrameSpec {
                    socket_name: "socket_eyes_front".to_string(),
                    parent_link: node.name.clone(),
                    local_offset_m: [0.0, 0.0, 0.45],
                    local_quat_xyzw: [0.0, 0.0, 0.0, 1.0],
                });
            }
        }
    }

    if links.is_empty() {
        links.push(UrdfLinkSpec {
            name: "base_link".to_string(),
            mass_kg: 8.0,
            inertia_diag: [0.2, 0.2, 0.2],
            inertia_sym6: [0.2, 0.2, 0.2, 0.0, 0.0, 0.0],
            bbox_min_m: bounds_min_m,
            bbox_max_m: bounds_max_m,
        });
        sockets.push(SocketFrameSpec {
            socket_name: "socket_head_top".to_string(),
            parent_link: "base_link".to_string(),
            local_offset_m: [cx, bounds_max_m[1], cz],
            local_quat_xyzw: [0.0, 0.0, 0.0, 1.0],
        });
    }

    let root_link = links[0].name.clone();
    // Virtual avatar contact / occlusion / VACE tracking zones belong strictly to
    // `virtual_interaction_obbs` (L1SafetyPark-exempt) so live performer contact never halts stage lifts.
    let virtual_interaction_obbs = vec![VirtualInteractionObbSpec {
        name: "actor_virtual_interaction_obb".to_string(),
        link_name: root_link,
        role: VirtualObbRole::ActorOcclusionMask,
        center_m: [cx, cy, cz],
        half_extents_m: [hx + 0.05, hy, hz + 0.05],
        axis_euler_rad: [0.0, 0.0, 0.0],
        exempt_from_l1_halt: true,
    }];

    CanonicalAvatarIr {
        actor_id: actor_id.into(),
        track,
        expression_tier,
        grounded_y_m: bounds_min_m[1],
        bounds_min_m,
        bounds_max_m,
        links,
        joints,
        sockets,
        hazard_obbs: Vec::new(),
        venue_hazard_obbs: Vec::new(),
        virtual_interaction_obbs,
    }
}

/// Emit valid URDF XML representing the articulated skeleton and exported sockets (`fixed` frames).
pub fn export_canonical_ir_urdf_xml(ir: &CanonicalAvatarIr) -> String {
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\"?>\n");
    xml.push_str(&format!("<robot name=\"{}\">\n", ir.actor_id));
    for link in &ir.links {
        let s = link.inertia_sym6;
        let (ixx, iyy, izz, ixy, ixz, iyz) = if s[0] > 0.0 || s[1] > 0.0 || s[2] > 0.0 {
            (s[0], s[1], s[2], s[3], s[4], s[5])
        } else {
            (link.inertia_diag[0], link.inertia_diag[1], link.inertia_diag[2], 0.0, 0.0, 0.0)
        };
        xml.push_str(&format!(
            "  <link name=\"{}\">\n    <inertial>\n      <mass value=\"{:.4}\"/>\n      <inertia ixx=\"{:.6}\" iyy=\"{:.6}\" izz=\"{:.6}\" ixy=\"{:.6}\" ixz=\"{:.6}\" iyz=\"{:.6}\"/>\n    </inertial>\n  </link>\n",
            link.name, link.mass_kg, ixx, iyy, izz, ixy, ixz, iyz
        ));
    }
    for sock in &ir.sockets {
        xml.push_str(&format!(
            "  <link name=\"{}\"/>\n  <joint name=\"fixed_{}\" type=\"fixed\">\n    <parent link=\"{}\"/>\n    <child link=\"{}\"/>\n    <origin xyz=\"{:.4} {:.4} {:.4}\" rpy=\"0 0 0\"/>\n  </joint>\n",
            sock.socket_name,
            sock.socket_name,
            sock.parent_link,
            sock.socket_name,
            sock.local_offset_m[0],
            sock.local_offset_m[1],
            sock.local_offset_m[2]
        ));
    }
    for j in &ir.joints {
        xml.push_str(&format!(
            "  <joint name=\"{}\" type=\"{}\">\n    <parent link=\"{}\"/>\n    <child link=\"{}\"/>\n    <origin xyz=\"{:.4} {:.4} {:.4}\" rpy=\"0 0 0\"/>\n    <axis xyz=\"{:.4} {:.4} {:.4}\"/>\n    <limit lower=\"{:.4}\" upper=\"{:.4}\" effort=\"40\" velocity=\"6\"/>\n  </joint>\n",
            j.name,
            j.joint_type,
            j.parent_link,
            j.child_link,
            j.origin_xyz_m[0],
            j.origin_xyz_m[1],
            j.origin_xyz_m[2],
            j.axis[0],
            j.axis[1],
            j.axis[2],
            j.lower_rad,
            j.upper_rad
        ));
    }
    xml.push_str("</robot>\n");
    xml
}

/// Converts an in-process `lv_solidcraft::CompiledSolidAsset` into `CanonicalAvatarIr` with exact
/// symmetric 6-element inertia tensors (`inertia_sym6`) mapped into XR coordinates.
#[cfg(feature = "solidcraft-inproc")]
pub fn ir_from_solidcraft_asset(
    asset: &lv_solidcraft::CompiledSolidAsset,
    track: AvatarTrack,
    expression_tier: ExpressionTier,
) -> CanonicalAvatarIr {
    let mut links = Vec::with_capacity(asset.physics_snapshot.links.len());
    let mut mn = [f32::INFINITY; 3];
    let mut mx = [f32::NEG_INFINITY; 3];
    for (idx, link) in asset.physics_snapshot.links.values().enumerate() {
        let mut lmn = [f32::INFINITY; 3];
        let mut lmx = [f32::NEG_INFINITY; 3];
        if let Some(m) = asset.meshes.get(idx) {
            for &v_mm in &m.vertices_mm {
                let p = lv_solidcraft::cad_mm_to_xr_m(v_mm);
                for k in 0..3 {
                    let pf = p[k] as f32;
                    lmn[k] = lmn[k].min(pf);
                    lmx[k] = lmx[k].max(pf);
                    mn[k] = mn[k].min(pf);
                    mx[k] = mx[k].max(pf);
                }
            }
        }
        if !lmn[0].is_finite() {
            lmn = [-0.05; 3];
            lmx = [0.05; 3];
        }
        let s6 = link.inertia_xr_sym6.map(|v| v as f32);
        links.push(UrdfLinkSpec {
            name: link.part_id.clone(),
            mass_kg: link.mass_kg as f32,
            inertia_diag: [s6[0], s6[1], s6[2]],
            inertia_sym6: s6,
            bbox_min_m: lmn,
            bbox_max_m: lmx,
        });
    }
    if !mn[0].is_finite() {
        mn = [-0.5, 0.0, -0.5];
        mx = [0.5, 1.5, 0.5];
    }
    CanonicalAvatarIr {
        actor_id: asset.asset_name.clone(),
        track,
        expression_tier,
        grounded_y_m: mn[1],
        bounds_min_m: mn,
        bounds_max_m: mx,
        links,
        joints: Vec::new(),
        sockets: Vec::new(),
        hazard_obbs: Vec::new(),
        venue_hazard_obbs: Vec::new(),
        virtual_interaction_obbs: Vec::new(),
    }
}
