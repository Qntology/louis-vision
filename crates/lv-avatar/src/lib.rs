//! Tier 1 Zero-Net / Zero-DB / Zero-Async unified character core shared between
//! `louis-vision` (`apps/vision`, XR Stage) and `raon-zena`.
//!
//! Covers:
//! - [`math`]: column-major matrix / quaternion transforms and `CAD (mm, Z-up, -Y)` <-> `glTF (m, Y-up, +Z)` isometries.
//! - [`mesh`]: glTF 2.0 / GLB reader & writer, node-local face grafting, Y=0.0 grounding, primitive deduplication, skin-weight audit.
//! - [`vrm`]: VRM 0.x / 1.0 metadata parser, `VRMC_materials_mtoon`, and `VRMC_springBone` serializers.
//! - [`puppet`]: gaze-to-Live2D / VRM frame mapper and Korean Hangul + English viseme timeline generator.
//! - [`chibi`]: in-memory 8-layer SD stamp composer + 4x4 UV decal facial expression atlas.
//! - [`forge`]: procedural Track A hard-surface Zena robot (articulated + node-local face) and Keith Haring Rule 6 stage dancer.
//! - [`solidcraft_spec`]: SolidCraft v0.48-v0.57 headless structured typed script compiler & candidate CLI lookup list.
//! - [`urdf_bridge`]: [`CanonicalAvatarIr`] linking glTF/VRM skeletons, SolidCraft URDF joints/frames, and XR Stage Hazard OBBs.

pub mod chibi;
pub mod forge;
pub mod math;
pub mod mesh;
pub mod puppet;
pub mod solidcraft_spec;
pub mod urdf_bridge;
pub mod vrm;
pub mod vrma;

pub use lv_sds::avatar_schema::{
    AssetAction, AvatarComponentProvenance, AvatarPart, AvatarTrack, BodyMotion, CharacterEmote,
    EmoteForm, EmotionState, ExpressionTier, FinishDetail, GazeTarget, Gen3dEngine,
    MotionClipProvenance, MotionProvenanceZone, ProvenanceLicensePolicy, SpringPreset, ZenaAssetArgs,
    ZenaAvatarArgs, MAX_SPEECH_CHARS,
};
pub use mesh::{AlphaMode, Material, MeshData, MorphTarget, Primitive, SkelNode, Skeleton, Texture};
pub use puppet::{
    live2d_expression, live2d_gaze_params, live2d_motion, live2d_mouth, look_at_event,
    look_at_point, to_live2d, to_vrm, viseme_of, viseme_timeline, AvatarPlacement, Live2DFrame,
    LookAt, Viseme, VrmFrame, MAX_PITCH, MAX_YAW,
};
pub use urdf_bridge::{
    export_canonical_ir_urdf_xml, ir_from_mesh, CanonicalAvatarIr, HazardObbSpec, SocketFrameSpec,
    UrdfJointSpec, UrdfLinkSpec, VenueHazardObbSpec, VirtualInteractionObbSpec, VirtualObbRole,
};
pub use vrm::{VrmExpression, VrmInfo, VrmVersion};

#[cfg(test)]
mod integration_tests {
    use super::*;

    #[test]
    fn articulated_robot_grafts_face_grounds_y0_and_exports_ir() {
        let mut robot = forge::robot_zena_articulated();
        mesh::deduplicate_primitives(&mut robot);
        mesh::validate_skin_weights_finite(&robot).expect("finite weights");
        let (mn, _mx) = robot.bounds();
        assert!(mn[1].abs() < 1e-4, "expected Y=0 grounding, got {}", mn[1]);
        assert!(!robot.morphs.is_empty(), "expected grafted morph targets");
        let ir = ir_from_mesh(
            "zena_robot_01",
            &robot,
            AvatarTrack::ArticulatedUrdf,
            ExpressionTier::FaceGraft,
        );
        assert!(ir.sockets.iter().any(|s| s.socket_name == "socket_head_top"));
        let xml = export_canonical_ir_urdf_xml(&ir);
        assert!(xml.contains("socket_head_top") && xml.contains("<robot name=\"zena_robot_01\">"));
    }

    #[test]
    fn haring_avatar_and_uv_decal_atlas_compiles() {
        let haring = forge::build_haring_avatar_mesh(&forge::HaringAvatarConfig::default());
        mesh::validate_skin_weights_finite(&haring).expect("finite haring mesh");
        let (mn, mx) = haring.bounds();
        assert!(mn[1].abs() < 1e-4, "haring feet not grounded: {}", mn[1]);
        assert!(mx[1] > 1.25 && mx[1] < 1.40, "expected V2 1.320m stature crown height, got {}", mx[1]);
        let sk = haring.skeleton.as_ref().expect("22-bone VRM 1.0 skeleton");
        assert_eq!(sk.nodes.len(), forge::haring::HARING_V2_BONE_COUNT);
        assert_eq!(sk.joints.len(), forge::haring::HARING_V2_BONE_COUNT);
        let mut ir = ir_from_mesh(
            "haring_v2",
            &haring,
            AvatarTrack::HaringStage,
            ExpressionTier::UvDecal,
        );
        assert!(ir.grounded_y_m.abs() < 1e-4);
        assert!(
            ir.hazard_obbs.is_empty() && ir.venue_hazard_obbs.is_empty(),
            "virtual avatar must not auto-register physical L1 hazard OBBs"
        );
        assert_eq!(ir.virtual_interaction_obbs.len(), 1);
        assert!(ir.virtual_interaction_obbs[0].exempt_from_l1_halt);
        ir.push_venue_hazard_obb(HazardObbSpec {
            name: "OBB-Lift-C".into(),
            link_name: "stage_lift".into(),
            center_m: [0.0, 0.5, -1.2],
            half_extents_m: [0.6, 0.5, 0.6],
            axis_euler_rad: [0.0, 0.0, 0.0],
        });
        assert_eq!(ir.venue_hazard_obbs.len(), 1);
        assert_eq!(ir.hazard_obbs.len(), 1);

        let kit = chibi::ChibiKit::builtin();
        let atlas = kit.compose_uv_decal_atlas_4x4();
        assert_eq!(atlas.width(), 640);
        assert_eq!(atlas.height(), 640);
        let (off, sc) = chibi::uv_decal_slot_transform(5);
        assert_eq!(off, [0.25, 0.25]);
        assert_eq!(sc, [0.25, 0.25]);
    }
}
