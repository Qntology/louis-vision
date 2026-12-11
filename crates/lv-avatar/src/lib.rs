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
pub mod morph_trim;
pub mod puppet;
pub mod skinning;
pub mod solidcraft_spec;
pub mod turnaround;
pub mod urdf_bridge;
pub mod vrm;
pub mod vrma;

pub use lv_sds::avatar_schema::{
    AssetAction, AvatarComponentProvenance, AvatarPart, AvatarTrack, BodyMotion, CharacterEmote,
    EmoteForm, EmotionState, ExpressionTier, FinishDetail, GazeTarget, Gen3dEngine,
    MotionClipProvenance, MotionProvenanceZone, ProvenanceLicensePolicy, SpringPreset, ZenaAssetArgs,
    ZenaAvatarArgs, MAX_SPEECH_CHARS,
};
pub use mesh::{
    normalize_vrm1_plus_x_left, write_skinned_vrm_glb, AlphaMode, Material, MeshData, MorphTarget,
    Primitive, SkelNode, Skeleton, Texture,
};
pub use morph_trim::{build_trim_safe_morph, TrimSafeMorph};
pub use puppet::{
    live2d_expression, live2d_gaze_params, live2d_motion, live2d_mouth, look_at_event,
    look_at_point, to_live2d, to_vrm, viseme_of, viseme_timeline, AvatarPlacement, Live2DFrame,
    LookAt, Viseme, VrmFrame, MAX_PITCH, MAX_YAW,
};
pub use skinning::{solve_three_way_skinning, SkinWeightsOut, SkinningComponentKind};
pub use turnaround::{
    render_4view_r2v_slot0_turnaround, Turnaround4ViewOut, CREASE_ANGLE_THRESHOLD_DEG,
    R2V_TURNAROUND_ANGLES_DEG,
};
pub use urdf_bridge::{
    export_canonical_ir_urdf_xml, ir_from_mesh, CanonicalAvatarIr, HazardObbSpec, SocketFrameSpec,
    UrdfJointSpec, UrdfLinkSpec, VenueHazardObbSpec, VirtualInteractionObbSpec, VirtualObbRole,
};
#[cfg(feature = "solidcraft-inproc")]
pub use urdf_bridge::ir_from_solidcraft_asset;
pub use forge::haring::{
    haring_rest_origins_for_metrics, DynamicHumanoidMetrics,
};
pub use vrma::DynamicArticulatedMetrics;

/// 2-Zone motion & avatar asset provenance guard blocking Zone B/Tier X (`mixamo`/`vroid`/`smpl`/`aist++`)
/// from commercial generative/distillation pipelines while permitting synthetic SolidCraft assets.
pub fn assert_commercial_source_allowed(source_tag: &str) -> Result<(), String> {
    let lower = source_tag.to_ascii_lowercase();
    for blocked in ["mixamo", "vroid", "smpl", "aist++", "aistpp"] {
        if lower.contains(blocked) {
            return Err(format!(
                "quarantined source '{source_tag}' matched non-commercial/restricted zone '{blocked}'"
            ));
        }
    }
    Ok(())
}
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

    #[test]
    fn vrm1_skinned_glb_roundtrip_and_3way_skinning_and_4view_turnaround_work() {
        let mut haring = forge::build_haring_avatar_mesh(&forge::HaringAvatarConfig::default());
        assert!(!normalize_vrm1_plus_x_left(&mut haring), "already +X left");
        let glb = write_skinned_vrm_glb(&haring, true, None);
        let back = mesh::load_glb(&glb).expect("load_glb roundtrip");
        let back_skel = back.skeleton.as_ref().expect("skinned skeleton preserved");
        assert_eq!(back_skel.joints.len(), forge::haring::HARING_V2_BONE_COUNT);
        assert_eq!(back.joints.len(), back.positions.len());

        // 4-view (0/45/90/180 deg) Albedo-Unlit + 40 deg crease turnaround
        let turn = render_4view_r2v_slot0_turnaround(&haring, 96, 128);
        assert_eq!(turn.width, 96 * 4);
        assert_eq!(turn.height, 128);
        assert!(turn.foreground_pixels_per_view.iter().all(|&cnt| cnt > 200));
        let vivid_red_px = turn
            .albedo_unlit_rgba
            .chunks_exact(4)
            .filter(|p| p[3] > 200 && p[0] > 180 && p[1] < 90)
            .count();
        assert!(vivid_red_px > 500, "expected unlit red interior pixels, got {vivid_red_px}");

        // 3-Way Skinning Solver (soft + rigid + floating tick)
        let n = haring.positions.len();
        let kinds = vec![SkinningComponentKind::SoftOrganicPoisson; n];
        let sk = haring.skeleton.as_ref().unwrap();
        let worlds = sk.world_matrices(&[]);
        let mut segs = Vec::new();
        for (idx, node) in sk.nodes.iter().enumerate() {
            let p_child = [worlds[idx][3][0], worlds[idx][3][1], worlds[idx][3][2]];
            let p_parent = node.parent.map_or(p_child, |pi| [worlds[pi][3][0], worlds[pi][3][1], worlds[pi][3][2]]);
            segs.push((idx as u16, p_parent, p_child));
        }
        let skin = solve_three_way_skinning(&haring.positions, &haring.indices, &kinds, &segs, 22);
        assert_eq!(skin.weights.len(), n);
        for w in &skin.weights {
            let s: f32 = w.iter().sum();
            assert!((s - 1.0).abs() < 1e-3 && w.iter().all(|&x| x >= 0.0));
        }

        // TrimSafeMorph + UV boundary pin + face ROI mask
        let mut target_pos = haring.positions.clone();
        for p in &mut target_pos[..10.min(n)] {
            p[1] += 0.015;
        }
        let pins = vec![false; n];
        let face_roi = vec![true; n];
        let morph = build_trim_safe_morph("joy", &haring, &target_pos, &pins, &face_roi);
        assert!(!morph.position_deltas.is_empty());
        assert!(!morph.normal_deltas.is_empty());

        // Dynamic metrics exact V2 backward compat (< 1e-6 m) & 2-Zone quarantine
        let m = DynamicHumanoidMetrics::haring_v2_default();
        assert!((m.stature_m - 1.320).abs() < 1e-6);
        assert!((m.thigh_len_m - 0.2500).abs() < 1e-6);
        assert!((m.shin_len_m - 0.2493).abs() < 1e-6);
        assert!(assert_commercial_source_allowed("mixamo_walk_01").is_err());
        assert!(assert_commercial_source_allowed("vroid_sample").is_err());
        assert!(assert_commercial_source_allowed("smpl_beta").is_err());
        assert!(assert_commercial_source_allowed("aist++_dance").is_err());
        assert!(assert_commercial_source_allowed("solidcraft_synth_v21").is_ok());
    }
}
