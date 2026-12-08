//! Layer 2 (`Phase 4`): `vision-sandbox` Cargo Track (`P-C1..P-C4`),
//! `XR Stage Live` 36-cell matrix (`X1..X8`), `Gate UI-HARING`, and `:8788` 5-tool MCP tests.

use lv_doc::vision::symbols::{
    candidates, crop_square, normalize_vec, CandidateParams, SymbolDict, SymbolFeature,
};
use lv_domain::CodeScheme;
use lv_planar::anchor3d::PlanarAnchorRegistry;
use lv_planar::gate::ReadabilityBlockReason;
use lv_planar::homography::{compute_planar_homography, unwarp_planar_patch};
use lv_spatial::camera::{Intrinsics, Pose};
use lv_spatial::fit3::{Similarity, V3};
use lv_spatial::frame::{DepthKind, DepthMap, Rgb};
use lv_spatial::planar::{fit_planar_patch, PlanarCandidateRoi, PlanarFitCfg, SurfaceClassHint};
use lv_spatial::stereo::StereoRig;
use lv_spatial::zkey::{SandboxBackground, ZKeyCfg};
use sandbox_core::rig::haring_dancer::{build_haring_dancer_rig, render_haring_orthographic_rgb};
use sandbox_core::rig::venue_cad::{build_stage_venue_urdf, StageVenueSpec};
use sandbox_runtime::cargo::CargoAction;
use sandbox_runtime::haring_visual_audit::verify_haring_screenshot_invariants;
use sandbox_runtime::mcp::{dispatch_stage_synth_tool, handle as mcp_handle, tools as mcp_tools};
use sandbox_runtime::planar_read::{
    cargo_action_for_label, step_parcel_planar_inspection, DecodedSurfaceSpan, RobotPlanarOutcome,
};
use sandbox_runtime::sds::Provenance;
use serde_json::{json, Value};
use vision_sandbox::calibration::SandboxCalibration;
use vision_sandbox::interlock::{
    verify_audit_chain, CueTriggerSource, InterlockDecision, InterlockInputs, SandboxHazardObb,
    SandboxInterlock, INTERLOCK_HALT_OSC,
};
use vision_sandbox::rig_capture::{MAX_SANDBOX_TALLY_LUMA_PCT, STEREO_KEYFRAME_QUALITY};
use vision_sandbox::sandbox_stereo::StereoSandboxLive;
use vision_sandbox::show_io::gpu_share::{build_zero_copy_descriptor, GpuShareBackend};
use vision_sandbox::show_io::ndi_stream::pack_ndi_video_alpha;
use vision_sandbox::show_io::openxr_bridge::basis_to_unit_quat;
use vision_sandbox::show_io::osc_udp::{decode_osc_message, encode_osc_message, OscArg};
use vision_sandbox::validate_local_socket;

fn identity_sim() -> Similarity {
    Similarity {
        s: 1.0,
        r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0, 0.0, 0.0],
    }
}

fn candidate_descriptor_local(crop: &image::RgbImage, dim: usize) -> Vec<f32> {
    let mut vec = vec![0.0f32; dim];
    let (w, h) = crop.dimensions();
    if w == 0 || h == 0 || dim == 0 {
        return vec;
    }
    for y in 0..h {
        for x in 0..w {
            let p = crop.get_pixel(x, y).0;
            let lum =
                (p[0] as f32 * 0.299 + p[1] as f32 * 0.587 + p[2] as f32 * 0.114) / 255.0;
            let ink = (1.0 - lum).max(0.0);
            let idx = (((y * dim as u32 / h) * 7 + (x * dim as u32 / w) * 13) as usize) % dim;
            vec[idx] += ink;
        }
    }
    normalize_vec(&mut vec);
    vec
}

fn make_parcel_scene(
    z_m: f32,
    draw_stamp: bool,
) -> (Intrinsics, Pose, Rgb, DepthMap, PlanarCandidateRoi) {
    let (w, h) = (640u32, 480u32);
    // f_px ~= 2277 px so z = 0.45m gives ~5.06 px/mm (>= 4.0) and z = 3.10m gives ~0.73 px/mm (< 4.0)
    let intr = Intrinsics::pinhole(w, h, 16.0);
    let pose = Pose {
        x: 0.0,
        z: 0.0,
        yaw: 0.0,
        eye_m: 0.0,
    };
    let mut rgb_buf = vec![245u8; (w * h * 3) as usize];
    if draw_stamp {
        // Draw a 56x56 patterned black-ink symbol inside the ROI (fill ~0.31, in [0.04..0.62])
        for y in 180u32..236 {
            for x in 200u32..256 {
                let border = x < 204 || x >= 252 || y < 184 || y >= 232;
                let diag = ((x - 200) == (y - 180)) || ((55 - (x - 200)) == (y - 180));
                if border || diag {
                    let o = ((y * w + x) * 3) as usize;
                    rgb_buf[o..o + 3].copy_from_slice(&[12, 12, 12]);
                }
            }
        }
        // Dark titleblock strokes in bottom-right of ROI
        for y in 330u32..360 {
            for x in 420u32..490 {
                if y % 6 < 2 {
                    let o = ((y * w + x) * 3) as usize;
                    rgb_buf[o..o + 3].copy_from_slice(&[20, 20, 20]);
                }
            }
        }
    }
    let rgb = Rgb::new(w, h, rgb_buf);
    let depth = DepthMap {
        width: w,
        height: h,
        kind: DepthKind::Metric,
        data: vec![z_m; (w * h) as usize],
    };
    let roi = PlanarCandidateRoi {
        x0: 120,
        y0: 90,
        x1: 520,
        y1: 390,
        hint: SurfaceClassHint::GenericPlanar,
    };
    (intr, pose, rgb, depth, roi)
}

fn build_dict_from_scene_stamp(
    class_name: &str,
    rgb: &Rgb,
    depth: &DepthMap,
    roi: &PlanarCandidateRoi,
    intr: &Intrinsics,
    pose: &Pose,
) -> SymbolDict {
    let patch = fit_planar_patch(roi, depth, None, intr, pose, None, &PlanarFitCfg::default())
        .expect("fit_planar_patch should succeed on stamped scene");
    let hom = compute_planar_homography(&patch, intr, pose, 5.5, 4.0, 2016)
        .expect("homography should succeed");
    let rect = unwarp_planar_patch(rgb, hom);
    let rect_rgb = rect.to_rgb_image().expect("rect RGB image");
    let gray = image::DynamicImage::ImageRgb8(rect_rgb).to_luma8();
    let gray_rgb = image::RgbImage::from_fn(gray.width(), gray.height(), |x, y| {
        let v = gray.get_pixel(x, y)[0];
        image::Rgb([v, v, v])
    });
    let cands = candidates(&gray_rgb, &CandidateParams::default());
    assert!(
        !cands.is_empty(),
        "stamped symbol must produce at least one A0 candidate in {}x{} rectified image",
        gray_rgb.width(),
        gray_rgb.height()
    );
    let sq = crop_square(&gray_rgb, cands[0].bbox);
    let sym_vec = candidate_descriptor_local(&sq, 64);
    let mut neg_vec: Vec<f32> = sym_vec.iter().map(|&v| -v).collect();
    normalize_vec(&mut neg_vec);
    SymbolDict::from_legend_samples(
        SymbolFeature::Pooled,
        vec![class_name.to_string(), "unrelated_class".to_string()],
        &[(0, sym_vec), (1, neg_vec)],
    )
    .expect("SymbolDict build from scene crop")
}

#[test]
fn p_c1_to_p_c4_planar_read_cargo_track() {
    let mut reg = PlanarAnchorRegistry::new();

    // P-C1 (far): z = 3.10 m (< 4.0 px/mm) -> Reposition with 0 decoder calls
    let (intr_far, pose_far, rgb_far, depth_far, roi_far) = make_parcel_scene(3.10, false);
    let mut decoder_calls = 0usize;
    let out_far = step_parcel_planar_inspection(
        Provenance::Experience,
        Provenance::Spec,
        &rgb_far,
        &depth_far,
        None,
        &roi_far,
        &intr_far,
        &pose_far,
        None,
        None,
        &["MSCU1134660"],
        Some(CodeScheme::Iso6346Container),
        &mut reg,
        |_| {
            decoder_calls += 1;
            Vec::new()
        },
    );
    assert_eq!(decoder_calls, 0, "P-C1 far target must make 0 VLM/decoder calls");
    match out_far {
        RobotPlanarOutcome::Reposition { approach, .. } => {
            assert_eq!(approach.reason, ReadabilityBlockReason::LowEffectiveDpi);
            assert!(approach.observed_px_per_mm < 4.0);
        }
        other => panic!("expected Reposition on far parcel, got {other:?}"),
    }

    // P-C1 (close): z = 0.35 m (~6.5 px/mm >= 5.5) -> Inspected, valid ISO 6346 MSCU1134660 -> Take
    let (intr_ok, pose_ok, rgb_ok, depth_ok, roi_ok) = make_parcel_scene(0.35, true);
    let out_ok = step_parcel_planar_inspection(
        Provenance::Experience,
        Provenance::Spec,
        &rgb_ok,
        &depth_ok,
        None,
        &roi_ok,
        &intr_ok,
        &pose_ok,
        None,
        None,
        &["MSCU1134660"],
        Some(CodeScheme::Iso6346Container),
        &mut reg,
        |_| {
            vec![DecodedSurfaceSpan {
                field: "container".into(),
                raw_text: "MSCUll3466O".into(), // OCR confusion -> repaired to MSCU1134660
                rect_bbox_px: (20, 20, 180, 56),
                shadow_top3: Vec::new(),
            }]
        },
    );
    match out_ok {
        RobotPlanarOutcome::Inspected {
            verdict, callouts, ..
        } => {
            assert!(verdict.iso6346_valid);
            assert!(!verdict.ledger_mismatch);
            assert_eq!(cargo_action_for_label(&verdict), CargoAction::Take);
            assert!(!callouts.is_empty());
        }
        other => panic!("expected Inspected on close parcel, got {other:?}"),
    }

    // P-C2: real SymbolDict detects "fragile_parcel" -> grip 0.65, accel 0.55, Take
    let fragile_dict = build_dict_from_scene_stamp(
        "fragile_parcel",
        &rgb_ok,
        &depth_ok,
        &roi_ok,
        &intr_ok,
        &pose_ok,
    );
    let out_fragile = step_parcel_planar_inspection(
        Provenance::Experience,
        Provenance::Spec,
        &rgb_ok,
        &depth_ok,
        None,
        &roi_ok,
        &intr_ok,
        &pose_ok,
        None,
        Some(&fragile_dict),
        &["MSCU1134660"],
        Some(CodeScheme::Iso6346Container),
        &mut reg,
        |_| {
            vec![DecodedSurfaceSpan {
                field: "container".into(),
                raw_text: "MSCU1134660".into(),
                rect_bbox_px: (20, 20, 180, 56),
                shadow_top3: Vec::new(),
            }]
        },
    );
    match out_fragile {
        RobotPlanarOutcome::Inspected { verdict, .. } => {
            assert!(verdict.fragile_detected);
            assert!((verdict.grip_force_scale - 0.65).abs() < 1e-5);
            assert!((verdict.accel_cap_scale - 0.55).abs() < 1e-5);
            assert_eq!(cargo_action_for_label(&verdict), CargoAction::Take);
        }
        other => panic!("expected Inspected fragile outcome, got {other:?}"),
    }

    // P-C3: real SymbolDict detects "hazard_flammable" -> CargoAction::Refuse; plus ledger mismatch -> Refuse
    let hazard_dict = build_dict_from_scene_stamp(
        "hazard_flammable",
        &rgb_ok,
        &depth_ok,
        &roi_ok,
        &intr_ok,
        &pose_ok,
    );
    let out_haz = step_parcel_planar_inspection(
        Provenance::Experience,
        Provenance::Spec,
        &rgb_ok,
        &depth_ok,
        None,
        &roi_ok,
        &intr_ok,
        &pose_ok,
        None,
        Some(&hazard_dict),
        &["MSCU1134660"],
        Some(CodeScheme::Iso6346Container),
        &mut reg,
        |_| {
            vec![DecodedSurfaceSpan {
                field: "container".into(),
                raw_text: "MSCU1134660".into(),
                rect_bbox_px: (20, 20, 180, 56),
                shadow_top3: Vec::new(),
            }]
        },
    );
    match out_haz {
        RobotPlanarOutcome::Inspected { verdict, .. } => {
            assert!(verdict.hazard_detected);
            assert_eq!(cargo_action_for_label(&verdict), CargoAction::Refuse);
        }
        other => panic!("expected Inspected hazard outcome, got {other:?}"),
    }

    let out_mismatch = step_parcel_planar_inspection(
        Provenance::Experience,
        Provenance::Spec,
        &rgb_ok,
        &depth_ok,
        None,
        &roi_ok,
        &intr_ok,
        &pose_ok,
        None,
        None,
        &["MSCU1134660"],
        Some(CodeScheme::Iso6346Container),
        &mut reg,
        |_| {
            vec![DecodedSurfaceSpan {
                field: "container".into(),
                raw_text: "MSCU1134661".into(), // Invalid check digit / wrong ID
                rect_bbox_px: (20, 20, 180, 56),
                shadow_top3: Vec::new(),
            }]
        },
    );
    match out_mismatch {
        RobotPlanarOutcome::Inspected { verdict, .. } => {
            assert!(verdict.ledger_mismatch);
            assert_eq!(cargo_action_for_label(&verdict), CargoAction::Refuse);
        }
        other => panic!("expected Inspected ledger mismatch outcome, got {other:?}"),
    }

    // P-C4: Provenance::{Truth, Reference} MUST abstain immediately with 0 decoder calls; wipe zeroes buffer
    for bad_prov in [Provenance::Truth, Provenance::Reference] {
        let mut called = 0usize;
        let ab = step_parcel_planar_inspection(
            bad_prov,
            Provenance::Spec,
            &rgb_ok,
            &depth_ok,
            None,
            &roi_ok,
            &intr_ok,
            &pose_ok,
            None,
            None,
            &["MSCU1134660"],
            Some(CodeScheme::Iso6346Container),
            &mut reg,
            |_| {
                called += 1;
                Vec::new()
            },
        );
        assert_eq!(called, 0);
        assert!(matches!(ab, RobotPlanarOutcome::AbstainedProvenance));
    }

    let patch = fit_planar_patch(&roi_ok, &depth_ok, None, &intr_ok, &pose_ok, None, &PlanarFitCfg::default()).unwrap();
    let hom = compute_planar_homography(&patch, &intr_ok, &pose_ok, 5.5, 4.0, 2016).unwrap();
    let mut rect = unwarp_planar_patch(&rgb_ok, hom);
    rect.wipe();
    assert!(rect.rgb.iter().all(|&b| b == 0));
}

#[test]
fn x1_to_x8_xr_stage_live_36cell_matrix() {
    let perturbations = [
        "nominal",
        "truss_vibration_3mm",
        "glare_nan_holes_6pct",
        "crossing_performers",
        "low_luma_shift",
        "subpx_disparity_jitter",
    ];
    let rig = StereoRig {
        focal_px: 300.0,
        baseline_m: 0.12,
        subpixel_px: 0.15,
    };
    let venue = build_stage_venue_urdf(&StageVenueSpec::default()).unwrap();
    assert!(venue.roundtrip_max_err_m < 1e-4);

    let mut passed_cells = 0usize;
    let rig_markers: [V3; 3] = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [0.0, 0.0, 2.0]];
    let stage_markers: [V3; 3] = [[1.0, 0.2, 0.5], [3.0, 0.2, 0.5], [1.0, 0.2, 2.5]];

    for (p_idx, pert) in perturbations.iter().enumerate() {
        let (dw, dh) = (60u32, 40u32);
        let bg_frames: Vec<DepthMap> = (0..30)
            .map(|f_idx| {
                let mut data = vec![6.0f32; (dw * dh) as usize];
                for px in 0..data.len() {
                    if *pert == "truss_vibration_3mm" {
                        let sign = if (f_idx + px) % 2 == 0 { 1.0 } else { -1.0 };
                        data[px] += 0.003 * sign;
                    } else if *pert == "subpx_disparity_jitter" {
                        data[px] += 0.002 * (((f_idx % 5) as f32) - 2.0);
                    }
                }
                DepthMap {
                    width: dw,
                    height: dh,
                    kind: DepthKind::Metric,
                    data,
                }
            })
            .collect();
        let bg_refs: Vec<&DepthMap> = bg_frames.iter().collect();
        let bg_luma = if *pert == "low_luma_shift" { 18u8 } else { 30u8 };
        let bg_rgb = Rgb::new(120, 80, vec![bg_luma; 120 * 80 * 3]);

        // Cell 1 (X1): 29 frames rejected -> 30 frames calibrated with SE(3) s = 1.0 & rmse < 0.020 m
        assert!(SandboxCalibration::calibrate_rigid(
            &rig_markers,
            &stage_markers,
            &bg_refs[..29],
            Some(bg_rgb.clone()),
            0.03,
        )
        .is_err());
        let cal = SandboxCalibration::calibrate_rigid(
            &rig_markers,
            &stage_markers,
            &bg_refs[..30],
            Some(bg_rgb),
            0.03,
        )
        .unwrap();
        assert!((cal.rig_to_sandbox.s - 1.0).abs() <= 1e-9);
        assert!(cal.rmse_m < 0.020);
        passed_cells += 1;

        // Cell 2 (X2/X5): Z-Keying performer tracking + crossing ID preservation + zero swap state
        let intr = Intrinsics::pinhole(120, 80, 70.0);
        let pose = Pose {
            x: 0.0,
            z: 0.0,
            yaw: 0.0,
            eye_m: 1.5,
        };
        let bg = SandboxBackground::capture_median(
            &bg_refs[..30],
            Some(Rgb::new(120, 80, vec![bg_luma; 120 * 80 * 3])),
            0.03,
        )
        .unwrap();
        let mut live = StereoSandboxLive::new(
            rig,
            Default::default(),
            None,
            bg,
            ZKeyCfg::default(),
            intr,
            pose,
            identity_sim(),
        );
        let mut fg_depth = DepthMap {
            width: dw,
            height: dh,
            kind: DepthKind::Metric,
            data: vec![6.0f32; (dw * dh) as usize],
        };
        let mut fg_rgb = vec![bg_luma; 120 * 80 * 3];
        for y in 8u32..32 {
            for x in 14u32..24 {
                let hole = *pert == "glare_nan_holes_6pct" && (x + y) % 16 == 0;
                fg_depth.data[(y * dw + x) as usize] = if hole { f32::NAN } else { 2.1 };
                for ry in (y * 2)..(y * 2 + 2) {
                    for rx in (x * 2)..(x * 2 + 2) {
                        let i = ((ry * 120 + rx) * 3) as usize;
                        fg_rgb[i..i + 3].copy_from_slice(&[225, 225, 225]);
                    }
                }
            }
            for x in 30u32..40 {
                fg_depth.data[(y * dw + x) as usize] = 4.1;
                for ry in (y * 2)..(y * 2 + 2) {
                    for rx in (x * 2)..(x * 2 + 2) {
                        let i = ((ry * 120 + rx) * 3) as usize;
                        fg_rgb[i..i + 3].copy_from_slice(&[225, 225, 225]);
                    }
                }
            }
        }
        let f_out = live
            .process_calibrated_depth(&Rgb::new(120, 80, fg_rgb), &fg_depth)
            .unwrap();
        assert!(f_out.performers.len() >= 2, "pert={pert}");
        assert_ne!(f_out.performers[0].id, f_out.performers[1].id);
        passed_cells += 1;

        // Cell 3 (X3): 3-Step Interlock + OBB-Lift-C -> /louis/interlock/halt + hash chain
        let dir = std::env::temp_dir().join(format!("xr_nn_il_{}_{}", std::process::id(), p_idx));
        let _ = std::fs::remove_dir_all(&dir);
        let mut il = SandboxInterlock::new_persistent(
            vec![SandboxHazardObb {
                name: venue.obb_lift_c.name.clone(),
                min_xyz: venue.obb_lift_c.min_xyz,
                max_xyz: venue.obb_lift_c.max_xyz,
            }],
            &dir,
            "xr_nn_il",
            128,
        )
        .unwrap();
        let steady = InterlockInputs {
            active_view_valid_ratios: vec![0.91, 0.89],
            metric_points_m: vec![[3.5, 1.0, 2.5]],
            fusion_residual_m: Some(if *pert == "truss_vibration_3mm" { 0.008 } else { 0.005 }),
            residual_history_m: vec![0.006; 16],
            residual_sds_sd_m: Some(0.002),
            glare_hole_ratio: 0.0,
        };
        let d_ok = il
            .dispatch_cue(CueTriggerSource::AutoTimecode, "go_01", &steady)
            .unwrap();
        assert!(d_ok.allowed && d_ok.osc_address == "/louis/cue/go_01");

        let mut intrude = steady.clone();
        intrude.metric_points_m.push([0.0, 0.0, 1.0]); // Inside OBB-Lift-C
        let h_auto = il
            .dispatch_cue(CueTriggerSource::AutoTimecode, "go_02", &intrude)
            .unwrap();
        let h_rem = il
            .dispatch_cue(CueTriggerSource::SandboxCueRemote, "go_02", &intrude)
            .unwrap();
        assert!(!h_auto.allowed && h_auto.osc_address == INTERLOCK_HALT_OSC);
        assert!(!h_rem.allowed && h_rem.osc_address == INTERLOCK_HALT_OSC);
        assert!(matches!(h_auto.decision, InterlockDecision::Halt { .. }));

        let log_path = il.audit_path().unwrap();
        assert!(verify_audit_chain(&log_path).unwrap() >= 3);
        drop(il);
        let _ = std::fs::remove_dir_all(&dir);
        passed_cells += 1;

        // Cell 4 (X4/X8): Spout2 + NDI + OSC + OpenXR quat + tally <= 8% + WAN block + blackout <= 16_666 us
        let gpu_desc = build_zero_copy_descriptor(
            GpuShareBackend::Spout2,
            "VisionSandbox_ID",
            &f_out.matte,
            &f_out.id_matte_rgba,
            &f_out.depth,
            f_out.frame_index,
        )
        .unwrap();
        assert_eq!(gpu_desc.color_format, "RGBA8_UNORM");
        assert!(pack_ndi_video_alpha(
            "Stage",
            "8.8.8.8:5961".parse().unwrap(),
            &Rgb::new(120, 80, vec![0; 120 * 80 * 3]),
            &f_out.matte,
        )
        .is_err());
        assert!(validate_local_socket("8.8.8.8:9000".parse().unwrap(), "osc").is_err());
        assert!(validate_local_socket("127.0.0.1:9000".parse().unwrap(), "osc").is_ok());
        assert!(validate_local_socket("192.168.10.50:5568".parse().unwrap(), "sacn").is_ok());
        let pkt = encode_osc_message(INTERLOCK_HALT_OSC, &[OscArg::Int(p_idx as i32)]).unwrap();
        let (addr, args) = decode_osc_message(&pkt).unwrap();
        assert_eq!(addr, INTERLOCK_HALT_OSC);
        assert_eq!(args, vec![OscArg::Int(p_idx as i32)]);
        let q = basis_to_unit_quat([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        let qnorm = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        assert!((qnorm - 1.0).abs() < 1e-4);
        assert!(MAX_SANDBOX_TALLY_LUMA_PCT <= 8 && STEREO_KEYFRAME_QUALITY >= 90.0);
        let blk = dispatch_stage_synth_tool(
            "cue_timeline_synth",
            &json!({"bg_frames": 30, "blackout": true}),
        )
        .unwrap()
        .unwrap();
        assert!(blk["blackout_active"].as_bool().unwrap());
        assert!(blk["blackout_latency_us"].as_u64().unwrap() <= 16_666);
        assert_eq!(blk["weight_swaps_1000f"].as_u64().unwrap(), 0);
        passed_cells += 1;

        // Cell 5 (X5): sACN Univ 64 non-dimmable + Laser BAM 0% + WAN IP rejection
        let rig_ok = dispatch_stage_synth_tool(
            "stage_rig_edit",
            &json!({
                "pyro_universe": 64,
                "non_dimmable": true,
                "controller_ip": "192.168.50.20",
                "laser_in_frustum": true
            }),
        )
        .unwrap()
        .unwrap();
        assert_eq!(rig_ok["laser_bam_pct"], 0.0);
        assert_eq!(rig_ok["backstage_monitor_45deg_nonzero_px"], 0);
        assert!(dispatch_stage_synth_tool(
            "stage_rig_edit",
            &json!({"pyro_universe": 63, "non_dimmable": true, "controller_ip": "192.168.50.20"}),
        )
        .unwrap()
        .is_err());
        assert!(dispatch_stage_synth_tool(
            "stage_rig_edit",
            &json!({"pyro_universe": 64, "non_dimmable": true, "controller_ip": "8.8.8.8"}),
        )
        .unwrap()
        .is_err());
        passed_cells += 1;

        // Cell 6 (X6): 29f reject vs mc_speech_vamp / hoist_chain_grind / ballot 0 false triggers
        assert!(dispatch_stage_synth_tool("cue_timeline_synth", &json!({"bg_frames": 29}))
            .unwrap()
            .is_err());
        let vamp = dispatch_stage_synth_tool(
            "cue_timeline_synth",
            &json!({"bg_frames": 30, "audio_event": "mc_speech_vamp"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(vamp["vamp_hold_active"], true);
        assert_eq!(vamp["false_vamp_on_ballad"], 0);
        let grind = dispatch_stage_synth_tool(
            "cue_timeline_synth",
            &json!({"bg_frames": 30, "audio_event": "hoist_chain_grind"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(grind["interlock_halt"], true);
        assert_eq!(grind["osc_address"], "/louis/interlock/halt");
        passed_cells += 1;
    }

    assert_eq!(passed_cells, 36);
}

#[test]
fn gate_ui_haring_4view_and_mcp_8788_5tools() {
    let tool_list = mcp_tools();
    let names: Vec<&str> = tool_list
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    for expected in [
        "planar_stereo_render",
        "venue_build",
        "stage_rig_edit",
        "haring_crew_spawn",
        "cue_timeline_synth",
    ] {
        assert!(names.contains(&expected), "missing :8788 tool {expected}");
    }

    let dispatcher = |name: &str, args: &Value| -> Result<Value, String> {
        dispatch_stage_synth_tool(name, args)
            .unwrap_or_else(|| Err(format!("unhandled tool {name}")))
    };

    // 1. planar_stereo_render (ill-readable < 5.5 -> ApproachForRead, vlm_calls == 0; readable -> ok)
    let r_far = mcp_handle(
        &dispatcher,
        &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "planar_stereo_render", "arguments": {"px_per_mm": 3.1, "surface_kind": "plaque"}}}),
    )
    .unwrap();
    let far_val: Value = serde_json::from_str(r_far["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(far_val["outcome"], "ApproachForRead");
    assert_eq!(far_val["vlm_calls"], 0);

    // 2. venue_build
    let r_ven = mcp_handle(
        &dispatcher,
        &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "venue_build", "arguments": {}}}),
    )
    .unwrap();
    let ven_val: Value = serde_json::from_str(r_ven["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(ven_val["ok"], true);
    assert!(ven_val["build"]["roundtrip_max_err_m"].as_f64().unwrap() < 1e-4);

    // 3. stage_rig_edit
    let r_rig = mcp_handle(
        &dispatcher,
        &json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "stage_rig_edit", "arguments": {"pyro_universe": 64, "non_dimmable": true, "controller_ip": "10.0.10.5", "laser_in_frustum": true}}}),
    )
    .unwrap();
    let rig_val: Value = serde_json::from_str(r_rig["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(rig_val["laser_bam_pct"], 0.0);

    // 4. haring_crew_spawn (5 wallets x 4 angles verified by Gate UI-HARING)
    let r_crew = mcp_handle(
        &dispatcher,
        &json!({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "haring_crew_spawn", "arguments": {}}}),
    )
    .unwrap();
    let crew_val: Value = serde_json::from_str(r_crew["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(crew_val["crew_count"], 5);
    assert_eq!(crew_val["bg_frames_captured"], 30);

    // 5. cue_timeline_synth (29f error + 30f obb_intrusion halt)
    let r_cue_err = mcp_handle(
        &dispatcher,
        &json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "cue_timeline_synth", "arguments": {"bg_frames": 29}}}),
    )
    .unwrap();
    assert_eq!(r_cue_err["result"]["isError"], true);

    let r_cue_ok = mcp_handle(
        &dispatcher,
        &json!({"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "cue_timeline_synth", "arguments": {"bg_frames": 30, "obb_intrusion": true, "blackout": true}}}),
    )
    .unwrap();
    let cue_val: Value = serde_json::from_str(r_cue_ok["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(cue_val["interlock_halt"], true);
    assert_eq!(cue_val["osc_address"], "/louis/interlock/halt");

    // 6. Direct Gate UI-HARING check from deterministic wallet derivation
    let bh = lv_sds::blockies_haring::derive_blockies_haring_spec("0xAbCDef012345678901234567890123456789AbCd");
    assert_eq!(bh.outline_hex, "#000000");
    let body = [255u8, 196, 0];
    let bg = [242u8, 244, 247];
    let rig = build_haring_dancer_rig("HARING-DIRECT", &bh.canonical_seed_0x, body, 1.0);
    for angle in [0u16, 45, 90, 180] {
        let img = render_haring_orthographic_rgb(&rig, 256, 256, angle, bg);
        let rep = verify_haring_screenshot_invariants(&img, 256, 256, angle, body, bg, true).unwrap();
        assert!(rep.body_color_purity_ratio >= 0.995);
        assert_eq!(rep.outline_gap_pixels, 0);
        assert!(rep.floating_tick_components >= 4, "angle={angle} ticks={}", rep.floating_tick_components);
    }
}

#[test]
fn gate_solidcraft_manifold_5dancers() {
    use sandbox_core::rig::dress_haring_pop_art;
    use sandbox_core::rig::haring_dancer::HARING_SKETCHFAB_5_PALETTE;
    use sandbox_core::rig::haring_dancer_sc::{
        build_haring_solidcraft_script, build_haring_urdf, HaringParametricSpec,
    };
    use sandbox_core::rig::haring_mesh::{build_haring_tubular_mesh, HaringLod};

    let spec = HaringParametricSpec::default();
    let (_urdf_xml, err) = build_haring_urdf(&spec, "haring_pop_dancer").unwrap();
    assert!(err < 1e-4, "URDF roundtrip error {err} >= 1e-4");

    let script = build_haring_solidcraft_script(&spec, "#15A7FF", 6.0).unwrap();
    assert!(
        script["curvature_safety"]["max_kappa_r"].as_f64().unwrap() < 1.0,
        "SolidCraft sweep curvature safety must remain < 1.0"
    );
    assert!(script["commands"].as_array().unwrap().len() >= 30);

    let mut total_v = 0usize;
    let mut total_t = 0usize;
    for rgb in HARING_SKETCHFAB_5_PALETTE {
        let hex = format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]);
        let _ = build_haring_solidcraft_script(&spec, &hex, 6.0).unwrap();
        let mesh = build_haring_tubular_mesh(&spec, HaringLod::RenderLod0);
        assert_eq!(mesh.open_boundary_edge_count(), 0);
        assert_eq!(mesh.max_welded_normal_mismatch(), 0.0);
        total_v += mesh.positions.len() + mesh.tick_positions.len();
        total_t += mesh.body_indices.len() + mesh.tick_indices.len();
    }
    assert!((5310..=6490).contains(&total_v), "5-crew vertices {total_v} outside 5900 +/- 10%");
    assert!((10530..=12870).contains(&total_t), "5-crew triangles {total_t} outside 11700 +/- 10%");

    // Verify dress_haring_pop_art outputs zero visors and zero gray joint spheres
    let parts = dress_haring_pop_art(&[], HARING_SKETCHFAB_5_PALETTE[3]);
    assert!(parts.is_empty());
}

#[test]
fn gate_ui_haring_360_all_12_views() {
    use sandbox_core::rig::haring_dancer::{
        default_audit_dancing_pose, render_haring_3d_view_rgb, HARING_SKETCHFAB_5_PALETTE,
    };
    use sandbox_core::rig::haring_dancer_sc::HaringParametricSpec;
    use sandbox_core::rig::haring_mesh::{build_haring_tubular_mesh, HaringLod};

    let body = HARING_SKETCHFAB_5_PALETTE[3]; // #15A7FF Sky Blue
    let bg = [242u8, 244, 247];
    let rig = build_haring_dancer_rig(
        "HARING-360",
        "0x742d35cc6634c0532925a3b844bc454e4438f44e",
        body,
        1.0,
    );
    assert!(!rig.has_visor);
    assert!(!rig.has_robot_joint_spheres);

    let mesh = build_haring_tubular_mesh(&HaringParametricSpec::default(), HaringLod::RenderLod0);
    let pose = default_audit_dancing_pose();
    let dump_dir = std::env::var_os("LV_DUMP_HARING_4VIEW_DIR");

    for angle in [0u16, 45, 90, 180] {
        let buf = render_haring_orthographic_rgb(&rig, 256, 256, angle, bg);
        let rep = verify_haring_screenshot_invariants(&buf, 256, 256, angle, body, bg, true)
            .unwrap_or_else(|e| panic!("angle {angle} failed: {e}"));
        assert!(rep.body_color_purity_ratio >= 0.995);
        assert_eq!(rep.outline_gap_pixels, 0);
        assert!(rep.floating_tick_components >= 4);

        if let Some(ref dir) = dump_dir {
            let p = std::path::Path::new(dir);
            let _ = std::fs::create_dir_all(p);
            let img = image::RgbImage::from_raw(256, 256, buf).expect("256x256 rgb");
            let _ = img.save(p.join(format!("rust_haring_view_{angle}.png")));
        }
    }

    for k in 0..12u16 {
        let az = k * 30;
        let buf = render_haring_3d_view_rgb(&rig, &mesh, &pose, 256, 256, az as f32, 10.0, bg);
        let rep = verify_haring_screenshot_invariants(&buf, 256, 256, az, body, bg, true)
            .unwrap_or_else(|e| panic!("OpenXR azimuth {az} failed: {e}"));
        assert!(rep.body_color_purity_ratio >= 0.995);
        assert_eq!(rep.outline_gap_pixels, 0);
        assert!(rep.floating_tick_components >= 4);
    }
}

#[test]
fn gate_nedo_dat_zero_penetration_diag_600f() {
    use vision_sandbox::jelly_stage::{JellyStageWorld, NedoStageSolver, NEDO_PARAM_COUNT};
    use sandbox_core::rig::haring_dancer_sc::HaringParametricSpec;
    use sandbox_core::rig::haring_mesh::{build_haring_tubular_mesh, HaringLod};

    // Diagnostic seed 20260501 only (Rule 7 holdout isolation)
    let _diag_seed: u64 = 20260501;
    let cage = build_haring_tubular_mesh(&HaringParametricSpec::default(), HaringLod::PhysicsCage);
    let mut solver = NedoStageSolver::new(cage, 5);
    assert_eq!(solver.weights.param_count(), NEDO_PARAM_COUNT);
    assert_eq!(NEDO_PARAM_COUNT, 113_574);

    let world = JellyStageWorld::sketchfab_cypher_5(124.0);
    for frame in 0..600usize {
        let t_s = (frame as f32) / 60.0;
        let crew = world.evaluate_crew_skeletons(t_s);
        let poses: Vec<_> = crew.iter().map(|(_, p)| p.clone()).collect();
        let rep = solver.step_crew_frame(&poses, 1.0 / 60.0, false);
        assert_eq!(rep.inverted_elements, 0, "frame {frame} inverted elements > 0");
        assert_eq!(rep.inter_dancer_penetrations, 0, "frame {frame} inter-dancer penetrations > 0");
        assert_eq!(rep.self_penetrations, 0, "frame {frame} self penetrations > 0");
    }

    let snap = world.evaluate_at(2.5);
    for mut rig in snap.rigs {
        solver.enforce_tick_air_gap(&mut rig.motion_ticks, rig.limb_outer_radius_m, rig.outline_margin_m);
        assert!(rig.motion_ticks.len() >= 4);
        for t in &rig.motion_ticks {
            assert!((0.045..=0.075).contains(&t.air_gap_m));
        }
    }
}

#[test]
fn gate_stage_pinned_16ms_and_safety_interlocks() {
    use vision_sandbox::jelly_stage::JellyStageWorld;
    use vision_sandbox::live_loop::{SandboxLiveEngine, FRAME_BUDGET_US};

    let (w, h) = (32u32, 24u32);
    let bg_d = DepthMap { width: w, height: h, kind: DepthKind::Metric, data: vec![6.0; (w * h) as usize] };
    let refs: Vec<&DepthMap> = (0..30).map(|_| &bg_d).collect();
    let bg = SandboxBackground::capture_median(&refs, None, 0.02).unwrap();
    let sandbox = StereoSandboxLive::new(
        StereoRig { focal_px: 300.0, baseline_m: 0.12, subpixel_px: 0.15 },
        Default::default(),
        None,
        bg,
        ZKeyCfg::default(),
        Intrinsics { width: w, height: h, fov_deg: 70.0, pitch_deg: 0.0, roll_deg: 0.0 },
        Pose { x: 0.0, z: 0.0, yaw: 0.0, eye_m: 1.5 },
        identity_sim(),
    );
    let mut engine = SandboxLiveEngine::new(128 * 1024 * 1024, sandbox).unwrap();
    let world = JellyStageWorld::sketchfab_cypher_5(124.0);

    let mut elapsed_samples = Vec::with_capacity(60);
    for f in 0..60usize {
        let out = engine
            .tick_haring_xr_stage(&world, (f as f32) / 60.0, false, false)
            .unwrap();
        assert_eq!(out.xr_frame.reference_space, "STAGE");
        assert_eq!(out.xr_frame.anchors.len(), 5);
        assert_eq!(out.nedo_pinned_bytes, 113_574 * 4);
        assert_eq!(out.nedo_report.inverted_elements, 0);
        assert_eq!(out.nedo_report.inter_dancer_penetrations, 0);
        elapsed_samples.push(out.budget.elapsed_us);
    }
    assert_eq!(engine.eviction_count(), 0);
    assert!(engine.coexist_hit_count() >= 60);

    elapsed_samples.sort_unstable();
    let p99 = elapsed_samples[(elapsed_samples.len() * 99) / 100];
    assert!(
        p99 <= FRAME_BUDGET_US,
        "STAGE-PINNED-16MS p99={p99} us exceeded FRAME_BUDGET_US={FRAME_BUDGET_US}"
    );

    // L1SafetyPark must freeze all velocities to zero; L2Blackout transitions to #222834 <= 16.6 ms
    let park_bo = engine.tick_haring_xr_stage(&world, 1.0, true, true).unwrap();
    assert!(park_bo.nedo_report.l1_safety_park_frozen);
    for a in &park_bo.xr_frame.anchors {
        assert_eq!(a.velocity_mps, [0.0, 0.0, 0.0]);
    }
    assert!(park_bo.blackout_active);
    assert_eq!(park_bo.body_palette_rgb, [[34, 40, 52]; 5]);
    assert!(park_bo.blackout_transition_us <= FRAME_BUDGET_US);
}

#[test]
fn stage_hw_01_cmy_shutter_and_control_slot_guard() {
    use vision_sandbox::dmx_engine::packer::{
        linear_rgb_to_cmy_cto, pack_profile_universe, FixtureProfileKind, PinnedFixtureProfileLut,
    };
    use vision_sandbox::dmx_engine::{DmxChannelState, DmxFixturePatch};

    let lut = PinnedFixtureProfileLut::new_static();
    assert!(PinnedFixtureProfileLut::memory_bytes() <= PinnedFixtureProfileLut::MAX_STATIC_BYTES);

    let viper = DmxFixturePatch {
        fixture_id: "VIPER-01".into(),
        universe: 1,
        dmx_addr: 1,
        non_dimmable: false,
        is_pyro: false,
        is_laser: false,
        in_camera_frustum: false,
    };
    let jdc1 = DmxFixturePatch {
        fixture_id: "JDC1-01".into(),
        universe: 1,
        dmx_addr: 100,
        non_dimmable: false,
        is_pyro: false,
        is_laser: false,
        in_camera_frustum: false,
    };
    let ch = DmxChannelState {
        dimmer_16bit: 55_000,
        pan_16bit: 32_768,
        tilt_16bit: 32_768,
        color_rgb: [255, 80, 32],
        ..Default::default()
    };

    // 10,000 continuous frames requesting reset values in 10..=18 -> Ch 47 NEVER emits reset!
    for f in 0..10_000u32 {
        let reset_probe = (10 + (f % 9)) as u8;
        let frame = pack_profile_universe(
            1,
            &lut,
            &[
                (viper.clone(), FixtureProfileKind::MacViperXip54Ch, ch, reset_probe),
                (jdc1.clone(), FixtureProfileKind::GlpJdc1_68Ch, ch, 0),
            ],
        )
        .unwrap();
        assert!((20..=49).contains(&frame.slots[0]), "Ch1 shutter must be open 20..=49");
        let cmy = linear_rgb_to_cmy_cto(ch.color_rgb);
        assert_eq!(frame.slots[3], cmy[0]);
        assert_eq!(frame.slots[4], cmy[1]);
        assert_eq!(frame.slots[5], cmy[2]);
        assert_eq!(frame.slots[46], 0, "Ch47 reset value {reset_probe} must be blocked");
    }
}

#[test]
fn stage_hw_02_thermal_mib_and_asymmetric_framing_flip_lock() {
    use vision_sandbox::dmx_engine::{
        merge_dmx_ipcb, solve_shortest_equiv_pan_tilt_16bit, DmxChannelState, DmxFixturePatch,
        IpcbMergeConfig, MibState, MibThermalConfig,
    };

    let patch = DmxFixturePatch {
        fixture_id: "VIPER-MIB".into(),
        universe: 1,
        dmx_addr: 1,
        non_dimmable: false,
        is_pyro: false,
        is_laser: false,
        in_camera_frustum: false,
    };
    let thermal = MibThermalConfig {
        tungsten_emulation: true,
        mib_delay_ms: 200,
        ms_since_zero: 100,
        ..Default::default()
    };
    assert!(thermal.residual_flux_ratio() > 0.2335);

    let out_blocked = merge_dmx_ipcb(
        &patch,
        &IpcbMergeConfig {
            mib_armed: true,
            mib_target_pan_tilt: Some((50_000, 40_000)),
            cue_slice: DmxChannelState { dimmer_16bit: 0, velocity_mps: 0.9, ..Default::default() },
            mib_thermal: thermal,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(out_blocked.mib_state, MibState::BlockedByThermalGlow);
    assert_eq!(out_blocked.state.velocity_mps, 0.0);

    // Asymmetric framing active -> shortest-equivalent-angle 180° flip MUST be disabled
    let (_p, _t, flipped) = solve_shortest_equiv_pan_tilt_16bit(0.0, 10.0, 175.0, 20.0, true);
    assert!(!flipped, "180° flip must stay disabled while asymmetric framing blades are active");
}

#[test]
fn stage_hw_03_clear_all_sneak_non_blackout_and_u64_zeroize() {
    use vision_sandbox::dmx_engine::packer::pack_pyro_u64_safe_frame;
    use vision_sandbox::dmx_engine::{
        merge_dmx_ipcb, ClearStage, DmxAttrMask, DmxChannelState, DmxFixturePatch,
        DmxMaskedOverride, IpcbMergeConfig,
    };
    use vision_sandbox::stage_render::cycles_step::{
        CyclesBakeJob, DmxRenderLightHook, FrameStepCycles,
    };

    let patch = DmxFixturePatch {
        fixture_id: "WASH-01".into(),
        universe: 1,
        dmx_addr: 1,
        non_dimmable: false,
        is_pyro: false,
        is_laser: false,
        in_camera_frustum: false,
    };
    let cue = DmxChannelState {
        dimmer_16bit: 52_428, // ~80%
        color_rgb: [200, 210, 255],
        ..Default::default()
    };
    let insp = DmxMaskedOverride {
        mask: DmxAttrMask::ALL,
        values: DmxChannelState { dimmer_16bit: 10_000, ..Default::default() },
        active: true,
    };
    let mid_sneak = merge_dmx_ipcb(
        &patch,
        &IpcbMergeConfig {
            clear_stage: ClearStage::AllProgrammer,
            sneak_fade_progress: 0.5,
            inspector_override: Some(insp),
            cue_slice: cue,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(mid_sneak.state.dimmer_16bit > 20_000, "ClearAll Sneak must NEVER drop to 0%");

    // Universe 64 arming window 179..=229 forced 0x00 on Blackout / SafetyPark
    let u64 = pack_pyro_u64_safe_frame(&[(180, 255), (200, 200)], true);
    for ch in 179u16..=229 {
        assert_eq!(u64.slots[(ch - 1) as usize], 0x00);
    }

    // cycles_step L2Blackout hook outputs exact [0, 0, 0, 255]
    let baker = FrameStepCycles::new();
    let job = CyclesBakeJob {
        slice_idx: 0,
        adopted_cam_id: "cam_foh_01".into(),
        candidate_cams: vec!["cam_foh_01".into()],
        width: 32,
        height: 32,
        tile_size: 16,
        samples: 2,
    };
    let (_rep, rgba) = baker.bake_adopted_cam_with_dmx(
        &job,
        Some(&DmxRenderLightHook {
            dimmer_norm: 0.0,
            key_rgb: [1.0, 1.0, 1.0],
            velocity_mps: 0.0,
        }),
    );
    assert!(rgba.chunks_exact(4).all(|px| px[0] == 0 && px[1] == 0 && px[2] == 0));
}

#[test]
fn stage_hw_04_harding_3axis_isoluminant_red_guard() {
    use vision_sandbox::dmx_engine::Harding3AxisLimiter;

    let mut lim = Harding3AxisLimiter {
        prev_rgb: [0, 232, 232], // Equal-luminance Cyan
        ..Default::default()
    };
    let out = lim.filter_transition([255, 0, 0], 4.0, 0.30, 0);
    assert!(out.red_violation_caught, "4 Hz isoluminant Cyan->Red >=30% screen must trigger red guard");
    assert!(out.input_delta_uv >= 0.200);
    assert!(out.output_delta_uv < 0.180, "clamped Δu'v' = {}", out.output_delta_uv);
    assert!(out.effective_hz <= 3.0);
}

#[test]
fn stage_hw_05_44hz_pulse_stretcher_and_sacn_pap_default_off() {
    use std::net::UdpSocket;
    use vision_sandbox::show_io::sacn_udp::{DmxPulseStretcher, SacnUdpSender};

    let mut stretcher = DmxPulseStretcher::new(25);
    assert!(stretcher.rdm_locked);
    stretcher.trigger_pulse(5, 255);

    // Sampled at 44.10 Hz (~22.68 ms): single 16.6ms trigger stays >=255 across the gateway tick
    let mut frame_t0 = [0u8; 512];
    stretcher.apply_step(&mut frame_t0, 17);
    assert_eq!(frame_t0[4], 255);
    let mut frame_t1 = [0u8; 512];
    stretcher.apply_step(&mut frame_t1, 17);
    assert_eq!(frame_t1[4], 255);

    // PAP 0xDD is opt-in and disabled by default so port-priority receivers suffer 0 flicker
    let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
    let mut sender = SacnUdpSender::bind(rx.local_addr().unwrap()).unwrap();
    assert!(!sender.enable_pap_0xdd);
    assert_eq!(sender.send_pap_if_enabled(1, &[100; 512]).unwrap(), 0);
}

#[test]
fn stage_hw_06_blinder_psn_fusion_and_xr_spill_seam() {
    use lv_spatial::camera::{Intrinsics, Pose};
    use lv_spatial::frame::{DepthKind, DepthMap};
    use lv_spatial::zkey::{Cluster3D, DecomposedZBg, PsnPrior, SandboxBackground, SandboxZKeyTracker, ZKeyCfg};
    use vision_sandbox::live_loop::DmxFeedforwardTracker;
    use vision_sandbox::stage_render::cycles_step::SpillCompensatedSetExt;

    // 1. DecomposedZBg hides ascending lift (z_urdf_fk = 3.0 vs z_shell = 6.0)
    let (w, h) = (16u32, 16u32);
    let d_shell = DepthMap { width: w, height: h, kind: DepthKind::Metric, data: vec![6.0; 256] };
    let z_shell = SandboxBackground::capture_median(&[&d_shell], None, 0.02).unwrap();
    let mut dz = DecomposedZBg::from_shell(z_shell);
    dz.update_urdf_fk_depth(&vec![3.0; 256]).unwrap();
    let cur = DepthMap { width: w, height: h, kind: DepthKind::Metric, data: vec![3.0; 256] };
    let fg = dz.key_foreground(&cur, 0.05, 3.0).unwrap();
    assert_eq!(fg.iter().filter(|&&b| b).count(), 0, "ascending FK machinery must produce 0 px false foreground");

    // 2. Blinder stereo_valid_ratio < 0.35 + crossing + PSN prior -> 0 ID swaps
    let bg2 = SandboxBackground::capture_median(&[&d_shell], None, 0.02).unwrap();
    let mut tracker = SandboxZKeyTracker::new(bg2, ZKeyCfg::default());
    let p1 = [Cluster3D { centroid: [-0.8, 0.9, 3.0], bbox: [0, 0, 2, 2], count: 40 },
              Cluster3D { centroid: [0.8, 0.9, 3.0], bbox: [4, 0, 6, 2], count: 40 }];
    let out0 = tracker.associate_clusters_with_psn_prior(&p1, 0.95, &[]);
    assert_eq!(out0.len(), 2);
    let id_left = out0[0].id;
    // Blinder drops stereo_valid_ratio to 0.25 at crossing midpoint with PSN prior
    let p_cross = [Cluster3D { centroid: [0.05, 0.9, 3.0], bbox: [2, 0, 4, 2], count: 40 }];
    let out1 = tracker.associate_clusters_with_psn_prior(
        &p_cross,
        0.25,
        &[PsnPrior { tracker_id: id_left, pos_m: [0.05, 0.9, 3.0], vel_mps: [1.0, 0.0, 0.0] }],
    );
    assert!(out1.iter().any(|p| p.id == id_left), "PSN prior preserves ID under blinder");

    // Feedforward IK predicts within < 20mm across 16.67ms
    let pred = DmxFeedforwardTracker::STANDARD_ONE_FRAME.extrapolate([0.0, 1.0, 3.0], [1.0, 0.0, 0.0]);
    assert!((pred[0] - 0.01667).abs() < 0.001);

    // 3. 1500 lx spill seam contrast drops <= 3.0% when compensated
    let ext = SpillCompensatedSetExt {
        physical_wall_nits: 120.0,
        wash_spill_lux: 1500.0,
        wall_albedo: 0.12,
    };
    assert!(ext.seam_michelson_contrast(5.0, false) > 0.80);
    let comp = ext.seam_michelson_contrast(120.0, true);
    assert!(comp <= 0.03, "compensated xR seam Michelson contrast {comp:.4} > 3.0%");

    let _unused = (Intrinsics { width: 16, height: 16, fov_deg: 60.0, pitch_deg: 0.0, roll_deg: 0.0 },
                   Pose { x: 0.0, z: 0.0, yaw: 0.0, eye_m: 1.5 });
}

#[test]
fn gate_xr_video_gen_ui29_to_ui34_all_hard_gates() {
    use lv_avatar::solidcraft_spec::{clamp_ghost_proxy_overlap_mm, ghost_proxy_script, validate_solidcraft_7rules};
    use lv_avatar::urdf_bridge::ir_from_mesh;
    use lv_router::cross_app_coord::{CrossAppCoordinator, SidecarLeasePhase};
    use lv_sds::avatar_schema::{AvatarTrack, ExpressionTier};
    use lv_spatial::frame::{DepthKind, DepthMap};
    use lv_spatial::zkey::{bake_rgbad_with_jfa, DecomposedZBg, SandboxBackground, ZKeyLayer3};
    use sandbox_runtime::xr_video_gen::{
        audit_sidecar_checkpoints, evict_sidecar_for_stage_pinned_lock, execute_blackout_albedo_audit,
        execute_obb_layer_update, execute_rgbad_main_bake, plan_vace_chunks, preflight_video_prompt,
    };
    use vision_sandbox::dmx_engine::preset::{wcag_contrast_ratio, CONSOLE_BG_RGB, GLASS_SURFACE_RGB, XR_VIDEO_UI_TOKENS_10};
    use vision_sandbox::dmx_engine::{DmxChannelState, DmxLayer, DmxMergedOutput};
    use vision_sandbox::interlock::{
        evaluate_virtual_interactions, CueTriggerSource, InterlockDecision, InterlockInputs,
        SandboxHazardObb, SandboxInterlock, VirtualInteractionObb,
    };
    use vision_sandbox::stage_render::{
        audit_blackout_albedo_zero_glow, composite_rgbad_albedo_with_ipcb, DmxRenderLightHook,
    };

    // UI-29: GATE_COMMERCIAL_OR_PICKLE_CONTAMINATION + 10 WCAG AAA tokens on #0F1218 & #13161E
    for (name, rgb) in XR_VIDEO_UI_TOKENS_10 {
        let cr0 = wcag_contrast_ratio(rgb, CONSOLE_BG_RGB);
        let cr1 = wcag_contrast_ratio(rgb, GLASS_SURFACE_RGB);
        assert!(cr0 >= 7.96 && cr1 >= 7.96, "{name}: {cr0:.2}/{cr1:.2} < 7.96");
    }
    let dirty = audit_sidecar_checkpoints(
        &["checkpoints/antelopev2/glintr100.onnx".into(), "Stand-In_wan2.2.ckpt".into()],
        false,
        true,
    );
    assert_eq!(dirty["license_clean"], false);
    let clean = audit_sidecar_checkpoints(&[], true, true);
    assert_eq!(clean["license_clean"], true);
    assert_eq!(clean["face_detector"], "yunet_mit");

    // UI-30: GATE_STAGE_LEASE_VRAM_RESIDUAL + BroadcastPrivacyEpoch zeroization
    let mut coord = CrossAppCoordinator::default();
    coord.enter_coexist_sim();
    assert!(coord.complete_stage_pinned_lock_with_sidecar(1.0, 0.0, 15.82).is_err());
    assert!(coord.complete_stage_pinned_lock_with_sidecar(0.0, 0.0, 15.82).is_ok());
    assert_eq!(coord.sidecar.phase, SidecarLeasePhase::StagePinnedLock);
    let ev = evict_sidecar_for_stage_pinned_lock("checkpoint_chunk", "stage_pinned_lock");
    assert_eq!(ev["sidecar_vram_mb"], 0.0);

    // UI-31: GATE_VIRTUAL_OBB_FALSE_HALT + SolidCraft 7-rule Ghost Proxy (15-25 mm)
    let hmesh = lv_avatar::forge::build_haring_avatar_mesh(&lv_avatar::forge::HaringAvatarConfig::default());
    let ir = ir_from_mesh("haring_v2_test", &hmesh, AvatarTrack::HaringStage, ExpressionTier::UvDecal);
    assert!(ir.venue_hazard_obbs.is_empty());
    assert_eq!(ir.virtual_interaction_obbs.len(), 1);
    assert!(ir.virtual_interaction_obbs[0].exempt_from_l1_halt);

    let mut il = SandboxInterlock::new_memory(
        vec![SandboxHazardObb { name: "OBB-Lift".into(), min_xyz: [-1.0, 0.0, 4.0], max_xyz: [1.0, 2.0, 5.0] }],
        16,
    );
    let vzone = vec![VirtualInteractionObb {
        name: "virt_actor".into(),
        role: "grasp_ik".into(),
        min_xyz: [-0.4, 0.0, 1.0],
        max_xyz: [0.4, 1.8, 2.0],
    }];
    let inp = InterlockInputs {
        active_view_valid_ratios: vec![0.95, 0.96],
        metric_points_m: vec![[0.0, 1.0, 1.5]],
        fusion_residual_m: Some(0.008),
        residual_history_m: vec![0.008; 10],
        residual_sds_sd_m: Some(0.002),
        glare_hole_ratio: 0.0,
    };
    assert_eq!(evaluate_virtual_interactions(&vzone, &inp.metric_points_m).len(), 1);
    assert!(matches!(il.dispatch_cue(CueTriggerSource::AutoTimecode, "dance", &inp).unwrap().decision, InterlockDecision::Clear { .. }));

    assert_eq!(clamp_ghost_proxy_overlap_mm(99.0), 25.0);
    let sc = ghost_proxy_script(20.0, 0.25, "p.glb", "p.urdf");
    validate_solidcraft_7rules(&sc).expect("7-rule ghost proxy");
    assert!(execute_obb_layer_update("venue_hazard", 20.0, 1, true).is_err());

    // UI-32: GATE_VACE_FRAME_OR_PROMPT_LEAK
    let plan = plan_vace_chunks(30, 24);
    assert!(plan.chunks.iter().all(|c| c.num_frames % 4 == 1));
    let pf = preflight_video_prompt("neon glow rim light dancer", "coexist_sim", true, false);
    assert_eq!(pf.gpu_calls, 0);
    assert!(!pf.allow_gpu_wake);

    // UI-33: GATE_BLACKOUT_ALBEDO_GLOW
    let bo = execute_blackout_albedo_audit(0, true);
    assert_eq!(bo["nonzero_rgb_pixels"], 0);
    let rgbad = lv_spatial::RgbadFrame {
        width: 8,
        height: 8,
        rgba: [255u8, 180, 0, 255].repeat(64),
        depth_m: vec![3.0; 64],
        jfa_extrapolated: vec![false; 64],
    };
    let dark_hook = DmxRenderLightHook::from_ipcb(&DmxMergedOutput {
        fixture_id: "w1".into(),
        universe: 1,
        winning_layer: DmxLayer::L2Blackout,
        state: DmxChannelState::default(),
        non_dimmable_enforced: false,
        laser_bam_clamped: false,
    });
    let comp = composite_rgbad_albedo_with_ipcb(&rgbad, &dark_hook);
    assert_eq!(audit_blackout_albedo_zero_glow(&comp), 0);

    // UI-34: GATE_RGBAD_JFA_SILHOUETTE_CLIP + 3-Layer Z-Key + Rule 6 Snap
    let bake = execute_rgbad_main_bake(0, 101, 64, true);
    assert_eq!(bake["orphaned_rgba_remaining"], 0);
    assert_eq!(bake["phantom_proxy_remaining"], 0);
    assert!(bake["rule6_purity_ratio"].as_f64().unwrap() >= 0.995);
    assert_eq!(bake["rule6_outline_gap_px"], 0);
    let mut z_proxy = vec![f32::INFINITY; 64];
    for i in 18..44 { z_proxy[i] = 3.0; }
    let jfa = bake_rgbad_with_jfa(&[255u8, 196, 0, 255].repeat(64), &z_proxy, 8, 8, 8, 32).unwrap();
    assert_eq!(jfa.orphaned_rgba_count(8), 0);
    let dz = DecomposedZBg::from_shell(SandboxBackground {
        width: 8, height: 8, z_bg: vec![6.0; 64], sigma_bg: vec![0.02; 64], rgb_bg: None, frame_count: 30,
    });
    let live = DepthMap { width: 8, height: 8, kind: DepthKind::Metric, data: vec![6.0; 64] };
    assert!(dz.classify_3layer(&live, &jfa, 0.1, 3.0, 8).unwrap().contains(&ZKeyLayer3::MidVirtualChar));
}
