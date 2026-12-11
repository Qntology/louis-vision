//! End-to-End Integrated Verification Renderer for louis-vision v2.1:
//! Exercises `lv-solidcraft`, `lv-avatar`, `lv-physics`, `lv-spatial` (RGBADN),
//! `lv-core` (Sparse 96ch VACE), `lv-kernels` (Temporal-EMA Delighter),
//! `sandbox-core`/`sandbox-runtime` (Haring Rule-6 3D + CCL audit), and
//! `vision-sandbox` (`nedo_cage`, `cycles_step` + `FlatSahBvh32B` + DMX 0-Glow + `Zeroize`).
//!
//! Emits 11 PNGs + `rust_metrics.json` into `artifacts/v21_verify_capture/rust/`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use anyhow::{ensure, Result};
use image::RgbImage;
use lv_avatar::{
    assert_commercial_source_allowed, build_trim_safe_morph, forge, mesh, normalize_vrm1_plus_x_left,
    render_4view_r2v_slot0_turnaround, solve_three_way_skinning, write_skinned_vrm_glb,
    DynamicHumanoidMetrics, SkinningComponentKind,
};
use lv_core::wan_vace::{pack_sparse_timeline_vace_96ch, SparseTimelineSketchKey};
use lv_kernels::{delight_frame_temporal_ema, TemporalDelighterState};
use lv_physics::{
    solve_gc_xpbd, tune_pd_natural_freq, ArticulatedBodyModel, BlindZohGmo, BodySpec,
    DelassusConstraintRow, JointKind, LimbIkTarget, NonInertialFrame, PathSpline3D,
    PhysicsTickProfile, PinnedPhysicsSlab, Quat64, SketchChainIk, SmoothstepGainTransition,
    SpatialTransform, SpatialVec6, DEFAULT_HOTSWAP_SMOOTHSTEP_S,
};
use lv_solidcraft::{
    audit_ghost_proxy_7rules, compile_solid_assembly, BlendContinuity, BrepPartSpec,
    ExactBlendSpec, FlatSahBvhNode32B, FuelAndCancelToken, MonotonicHazardGuard, SemanticMatteId,
    SolidPrimitive, SolidVolumeKind, TessellationTier,
};
use lv_spatial::{
    bake_alpha_dome_rgbadn_plane, classify_camera_deviation_zone, shade_unified_deferred_rgbadn,
    CameraDeviationZone, RgbadnPixel,
};
use sandbox_core::rig::haring_dancer::{
    build_haring_dancer_rig, default_audit_dancing_pose, render_haring_3d_view_rgb,
    HARING_BACKDROP_YELLOW_RGB, HARING_POP_CYPHER_5_PALETTE,
};
use sandbox_core::rig::haring_dancer_sc::HaringParametricSpec;
use sandbox_core::rig::haring_mesh::{build_haring_tubular_mesh, HaringLod};
use sandbox_runtime::haring_visual_audit::verify_haring_screenshot_invariants;
use serde_json::json;
use vision_sandbox::jelly_stage::{NedoStageSolver, NEDO_PARAM_COUNT};
use vision_sandbox::live_loop::BroadcastPrivacyEpoch;
use vision_sandbox::stage_render::cycles_step::{
    audit_blackout_albedo_zero_glow, CyclesBakeJob, DmxRenderLightHook, FrameStepCycles,
    TrackBPlaneProxy,
};

fn put_px(buf: &mut [u8], w: usize, h: usize, x: i32, y: i32, rgb: [u8; 3]) {
    if x >= 0 && y >= 0 && (x as usize) < w && (y as usize) < h {
        let i = ((y as usize) * w + (x as usize)) * 3;
        buf[i..i + 3].copy_from_slice(&rgb);
    }
}

fn fill_rect(buf: &mut [u8], w: usize, h: usize, x0: i32, y0: i32, x1: i32, y1: i32, rgb: [u8; 3]) {
    for y in y0.max(0)..y1.min(h as i32) {
        for x in x0.max(0)..x1.min(w as i32) {
            put_px(buf, w, h, x, y, rgb);
        }
    }
}

fn draw_line(buf: &mut [u8], w: usize, h: usize, x0: f32, y0: f32, x1: f32, y1: f32, rgb: [u8; 3]) {
    let steps = (x1 - x0).abs().max((y1 - y0).abs()).ceil().max(1.0) as i32;
    for s in 0..=steps {
        let t = s as f32 / steps as f32;
        let x = (x0 + (x1 - x0) * t).round() as i32;
        let y = (y0 + (y1 - y0) * t).round() as i32;
        put_px(buf, w, h, x, y, rgb);
    }
}

fn save_rgb_png(path: &PathBuf, w: u32, h: u32, rgb: Vec<u8>) -> Result<()> {
    let img = RgbImage::from_raw(w, h, rgb)
        .ok_or_else(|| anyhow::anyhow!("invalid RGB buffer dimensions {w}x{h}"))?;
    img.save(path)?;
    Ok(())
}

fn mean_luma(rgba: &[u8]) -> f64 {
    let mut acc = 0.0f64;
    let mut cnt = 0usize;
    for px in rgba.chunks_exact(4) {
        if px[3] > 0 {
            acc += 0.2126 * (px[0] as f64) + 0.7152 * (px[1] as f64) + 0.0722 * (px[2] as f64);
            cnt += 1;
        }
    }
    if cnt == 0 {
        0.0
    } else {
        acc / cnt as f64
    }
}

fn main() -> Result<()> {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    let out_dir = repo_root
        .join("artifacts")
        .join("v21_verify_capture")
        .join("rust");
    fs::create_dir_all(&out_dir)?;

    // =========================================================================
    // SCENE 1: SolidCraft In-Process CAD + DualMassProps + VRM 1.0 + 4-View R2V
    // =========================================================================
    assert_eq!(std::mem::size_of::<FlatSahBvhNode32B>(), 32);
    let parts = [
        BrepPartSpec {
            part_id: "torso".into(),
            face_base_id: 100,
            matte_id: SemanticMatteId::new(0)?,
            face_roi_mask: false,
            is_rigid: true,
            density_kg_m3: 1_050.0,
            rgba: [255, 200, 0, 255],
            blend: Some(ExactBlendSpec {
                radius_mm: 2.0,
                continuity: BlendContinuity::ExactClassG1,
            }),
            primitive: SolidPrimitive::BoxMm {
                center_mm: [0.0, 0.0, 900.0],
                size_mm: [280.0, 180.0, 420.0],
            },
        },
        BrepPartSpec {
            part_id: "lift_col".into(),
            face_base_id: 200,
            matte_id: SemanticMatteId::new(4)?,
            face_roi_mask: false,
            is_rigid: true,
            density_kg_m3: 2_700.0,
            rgba: [180, 190, 200, 255],
            blend: None,
            primitive: SolidPrimitive::CylinderMm {
                base_mm: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius_mm: 160.0,
                height_mm: 800.0,
            },
        },
        BrepPartSpec {
            part_id: "head".into(),
            face_base_id: 300,
            matte_id: SemanticMatteId::new(1)?,
            face_roi_mask: true,
            is_rigid: false,
            density_kg_m3: 1_020.0,
            rgba: [255, 210, 180, 255],
            blend: None,
            primitive: SolidPrimitive::SphereMm {
                center_mm: [0.0, 0.0, 1_320.0],
                radius_mm: 115.0,
            },
        },
    ];
    let mut params = BTreeMap::new();
    params.insert("lift_h_m".into(), 0.8);
    let guard = MonotonicHazardGuard {
        req_depth_ack: 2,
        operator_id: "verify_bot".into(),
        allow_stage_blackout_bypass: false,
    };
    let mut tok = FuelAndCancelToken::default();
    let solid_asset = compile_solid_assembly(
        "stage_rig_v21",
        &parts,
        &params,
        TessellationTier::CommitRuppertDelaunay,
        &guard,
        &mut tok,
    )?;
    ensure!(solid_asset.vram_mb == 0.0);
    let max_mass_rel_err = solid_asset
        .mass_reports
        .iter()
        .map(|r| r.rel_volume_err)
        .fold(0.0f64, f64::max);
    ensure!(max_mass_rel_err < 1e-3);
    let min_angle_deg = solid_asset
        .meshes
        .iter()
        .map(|m| m.min_angle_deg)
        .fold(f64::INFINITY, f64::min);
    ensure!(min_angle_deg >= 25.0);
    let gp = audit_ghost_proxy_7rules(SolidVolumeKind::VirtualInteractionObb, 42.0, &guard)?;
    ensure!((15.0..=25.0).contains(&gp.clamped_overlap_mm) && !gp.l1_safety_park_linked);

    let mut haring_av = forge::build_haring_avatar_mesh(&forge::HaringAvatarConfig::default());
    let _flipped = normalize_vrm1_plus_x_left(&mut haring_av);
    let vrm_glb = write_skinned_vrm_glb(&haring_av, true, None);
    let loaded_vrm = mesh::load_glb(&vrm_glb)?;
    ensure!(loaded_vrm.skeleton.is_some());
    assert_commercial_source_allowed("solidcraft_synth_v21").map_err(anyhow::Error::msg)?;
    let _metrics_compat = DynamicHumanoidMetrics::haring_v2_default();

    let nv = haring_av.positions.len();
    let kinds = vec![SkinningComponentKind::SoftOrganicPoisson; nv];
    let sk = haring_av.skeleton.as_ref().unwrap();
    let worlds = sk.world_matrices(&[]);
    let mut bone_segs = Vec::new();
    for (idx, node) in sk.nodes.iter().enumerate() {
        let p_c = [worlds[idx][3][0], worlds[idx][3][1], worlds[idx][3][2]];
        let p_p = node
            .parent
            .map_or(p_c, |pi| [worlds[pi][3][0], worlds[pi][3][1], worlds[pi][3][2]]);
        bone_segs.push((idx as u16, p_p, p_c));
    }
    let skin = solve_three_way_skinning(&haring_av.positions, &haring_av.indices, &kinds, &bone_segs, 22);
    ensure!(skin.weights.len() == nv);
    let mut morph_pos = haring_av.positions.clone();
    for p in morph_pos.iter_mut().take(12) {
        p[1] += 0.015;
    }
    let trim_morph = build_trim_safe_morph(
        "smile",
        &haring_av,
        &morph_pos,
        &vec![false; nv],
        &vec![true; nv],
    );
    ensure!(!trim_morph.position_deltas.is_empty());

    let pw = 240u32;
    let ph = 270u32;
    let turnaround = render_4view_r2v_slot0_turnaround(&haring_av, pw, ph);
    let s1_w = turnaround.width as usize;
    let s1_h = (turnaround.height * 2) as usize;
    let mut s1_rgb = vec![16u8; s1_w * s1_h * 3];
    // Top row: Albedo-Unlit over slate backdrop; Bottom row: 40-deg crease silhouette guide
    for y in 0..turnaround.height as usize {
        for x in 0..s1_w {
            let si = (y * s1_w + x) * 4;
            let a = turnaround.albedo_unlit_rgba[si + 3];
            let bg = if (x / 16 + y / 16) % 2 == 0 {
                [22u8, 28, 42]
            } else {
                [17u8, 22, 34]
            };
            let top_c = if a > 128 {
                [
                    turnaround.albedo_unlit_rgba[si],
                    turnaround.albedo_unlit_rgba[si + 1],
                    turnaround.albedo_unlit_rgba[si + 2],
                ]
            } else {
                bg
            };
            put_px(&mut s1_rgb, s1_w, s1_h, x as i32, y as i32, top_c);
            let bot_c = [
                turnaround.crease_guide_rgba[si],
                turnaround.crease_guide_rgba[si + 1],
                turnaround.crease_guide_rgba[si + 2],
            ];
            put_px(
                &mut s1_rgb,
                s1_w,
                s1_h,
                x as i32,
                (y + turnaround.height as usize) as i32,
                bot_c,
            );
        }
    }
    for k in 1..4 {
        let vx = (k * (pw as usize)) as i32;
        fill_rect(&mut s1_rgb, s1_w, s1_h, vx - 1, 0, vx + 1, s1_h as i32, [56, 189, 248]);
    }
    fill_rect(
        &mut s1_rgb,
        s1_w,
        s1_h,
        0,
        turnaround.height as i32 - 1,
        s1_w as i32,
        turnaround.height as i32 + 1,
        [56, 189, 248],
    );
    save_rgb_png(
        &out_dir.join("scene1_solidcraft_turnaround.png"),
        s1_w as u32,
        s1_h as u32,
        s1_rgb,
    )?;

    // =========================================================================
    // SCENE 2: Track A Unified f64 Physics + Blind ZOH-GMO + NeDO + Haring Multi-Angle
    // =========================================================================
    let aba_model = ArticulatedBodyModel::new(
        vec![
            BodySpec {
                name: "pelvis_free6d".into(),
                parent: None,
                mass_kg: 12.0,
                com_local_m: [0.0, 0.0, 0.0],
                inertia_com_kg_m2: [[0.25, 0.0, 0.0], [0.0, 0.20, 0.0], [0.0, 0.0, 0.25]],
                x_tree: SpatialTransform::IDENTITY,
                joint: JointKind::Free6D,
                joint_damping: 0.05,
            },
            BodySpec {
                name: "torso_ball".into(),
                parent: Some(0),
                mass_kg: 18.0,
                com_local_m: [0.0, 0.22, 0.0],
                inertia_com_kg_m2: [[0.40, 0.0, 0.0], [0.0, 0.18, 0.0], [0.0, 0.0, 0.35]],
                x_tree: SpatialTransform {
                    e: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                    r: [0.0, 0.15, 0.0],
                },
                joint: JointKind::SphericalQuat3D,
                joint_damping: 0.1,
            },
        ],
        [0.0, -9.80665, 0.0],
    );
    let mut q = aba_model.default_q();
    let q90 = Quat64::from_axis_angle([1.0, 0.0, 0.0], std::f64::consts::FRAC_PI_2);
    q[7] = q90.w;
    q[8] = q90.x;
    q[9] = q90.y;
    q[10] = q90.z;
    let qd = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.2, -0.4, 0.3];
    let tau = vec![0.0; aba_model.nv];
    let ni = NonInertialFrame {
        linear_accel_mps2: [0.0, 2.2, 0.0],
        angular_vel_radps: [0.0, 1.1, 0.0],
        angular_accel_radps2: [0.0, 0.4, 0.0],
        pivot_m: [0.0, 0.0, 0.0],
    };
    let aba_res = aba_model.step_aba_substep(&q, &qd, &tau, &[SpatialVec6::zero(); 2], &ni, 1.0 / 240.0);
    ensure!(aba_res.q_next.iter().all(|v| v.is_finite()));

    let mut q_xpbd = vec![0.0, 0.0, 0.0, 0.0, 0.0, 0.90, 0.0];
    let xpbd_tel = solve_gc_xpbd(
        &vec![0.05; 7],
        &mut q_xpbd,
        &[DelassusConstraintRow {
            constraint_id: "foot_lock".into(),
            c_violation_m: 0.004,
            jacobian_q: vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0],
            compliance: 1e-8,
            bilateral: true,
        }],
        1.0 / 240.0,
        8,
    );
    ensure!(xpbd_tel.foot_lock_within_2mm && xpbd_tel.max_foot_slip_mm < 2.0);

    let dt480 = PhysicsTickProfile::RoboticsSim480Hz.dt_s();
    let mut gmo = BlindZohGmo::new(3, 550.0, 5.0);
    let _ = gmo.step(&[0.0; 3], &[0.0; 3], &[0.0; 3], dt480);
    let gmo_rep = gmo.step(&[18.0 * dt480, 0.0, 0.0], &[0.0; 3], &[0.0; 3], dt480);
    ensure!(gmo_rep.collision_detected && gmo_rep.elapsed_ms <= 5.0);

    let pd0 = tune_pd_natural_freq(0.45, 8.0, 0.9);
    let pd1 = tune_pd_natural_freq(0.45, 12.0, 0.9);
    let mut smooth = SmoothstepGainTransition::start(pd0, pd1, DEFAULT_HOTSWAP_SMOOTHSTEP_S);
    let _ = smooth.advance(0.25);

    let cage_template = build_haring_tubular_mesh(&HaringParametricSpec::default(), HaringLod::RenderLod0);
    let mut nedo = NedoStageSolver::new(cage_template, 5);
    let dance_pose = default_audit_dancing_pose();
    let nedo_rep = nedo.step_crew_frame(&[dance_pose.clone(), dance_pose.clone(), dance_pose.clone(), dance_pose.clone(), dance_pose.clone()], 1.0 / 60.0, false);
    ensure!(nedo_rep.inverted_elements == 0);

    let h_mesh = build_haring_tubular_mesh(&HaringParametricSpec::default(), HaringLod::RenderHigh);
    let body_rgb = HARING_POP_CYPHER_5_PALETTE[0];
    let rig = build_haring_dancer_rig("HARING-RED-01", "0x111122223333444455556666777788889999aaaa", body_rgb, 0.85);
    let views = [
        ("scene2_track_a_0deg.png", 0u16, 0.0f32, 6.0f32),
        ("scene2_track_a_45deg.png", 45u16, 45.0f32, 10.0f32),
        ("scene2_track_a_90deg.png", 90u16, 90.0f32, 8.0f32),
        ("scene2_track_a_top.png", 82u16, 15.0f32, 82.0f32),
    ];
    let mut min_purity = f32::INFINITY;
    let mut max_gap = 0usize;
    let mut min_ticks = usize::MAX;
    for (fname, angle_u16, az, el) in views {
        let vw = 640usize;
        let vh = 480usize;
        let pure_rgb = render_haring_3d_view_rgb(&rig, &h_mesh, &dance_pose, vw, vh, az, el, HARING_BACKDROP_YELLOW_RGB);
        let audit = verify_haring_screenshot_invariants(
            &pure_rgb,
            vw,
            vh,
            angle_u16,
            body_rgb,
            HARING_BACKDROP_YELLOW_RGB,
            true,
        )?;
        min_purity = min_purity.min(audit.body_color_purity_ratio * 100.0);
        max_gap = max_gap.max(audit.outline_gap_pixels);
        min_ticks = min_ticks.min(audit.floating_tick_components);

        // Append right 128px Track-A telemetry sidebar outside the audited 640x480 buffer
        let cw = 768usize;
        let ch = 480usize;
        let mut comp = vec![14u8; cw * ch * 3];
        for y in 0..vh {
            for x in 0..vw {
                let s = (y * vw + x) * 3;
                put_px(&mut comp, cw, ch, x as i32, y as i32, [pure_rgb[s], pure_rgb[s + 1], pure_rgb[s + 2]]);
            }
        }
        fill_rect(&mut comp, cw, ch, 642, 0, 768, 480, [15, 22, 34]);
        // Draw metric fill bars: purity, slip, zoh-gmo latency, nedo
        let bar_vals = [
            ((audit.body_color_purity_ratio * 100.0).min(100.0) / 100.0, [110u8, 231, 183]),
            ((2.0 - xpbd_tel.max_foot_slip_mm).max(0.0) as f32 / 2.0, [56, 189, 248]),
            ((5.0 - gmo_rep.elapsed_ms).max(0.0) as f32 / 5.0, [252, 211, 77]),
            ((audit.floating_tick_components.min(12) as f32) / 12.0, [244, 114, 182]),
        ];
        for (bi, (frac, col)) in bar_vals.iter().enumerate() {
            let y0 = 40 + (bi as i32) * 90;
            fill_rect(&mut comp, cw, ch, 654, y0, 754, y0 + 26, [30, 41, 59]);
            let fw = (100.0 * frac.clamp(0.05, 1.0)).round() as i32;
            fill_rect(&mut comp, cw, ch, 654, y0, 654 + fw, y0 + 26, *col);
        }
        save_rgb_png(&out_dir.join(fname), cw as u32, ch as u32, comp)?;
    }

    // =========================================================================
    // SCENE 3: Track B 8B RGBADN + 3-Zone Camera FSM + Sparse 96ch VACE + Spline IK
    // =========================================================================
    let mut oct_max_err = 0.0f32;
    let golden = std::f64::consts::PI * (3.0 - 5.0f64.sqrt());
    for i in 0..512usize {
        let y = 1.0 - (i as f64 / 511.0) * 2.0;
        let r = (1.0 - y * y).max(0.0).sqrt();
        let th = golden * i as f64;
        let n = [(th.cos() * r) as f32, y as f32, (th.sin() * r) as f32];
        let oct = RgbadnPixel::encode_oct16(n);
        let dec = RgbadnPixel::decode_oct16(oct);
        let dot = (n[0] * dec[0] + n[1] * dec[1] + n[2] * dec[2]).clamp(-1.0, 1.0);
        oct_max_err = oct_max_err.max(dot.acos().to_degrees());
    }

    let rw_tex = 128u32;
    let rh_tex = 128u32;
    let mut rel_rgba = vec![0u8; (rw_tex * rh_tex * 4) as usize];
    for y in 0..rh_tex {
        for x in 0..rw_tex {
            let dx = (x as f32 - 64.0) / 40.0;
            let dy = (y as f32 - 64.0) / 48.0;
            let r2 = dx * dx + dy * dy;
            if r2 <= 1.0 {
                let i = ((y * rw_tex + x) * 4) as usize;
                let col = if (dx * 5.0).sin() * (dy * 5.0).cos() > 0.0 {
                    [21u8, 167, 255, 255]
                } else {
                    [255u8, 133, 18, 255]
                };
                rel_rgba[i..i + 4].copy_from_slice(&col);
            }
        }
    }
    let rgbadn_buf = bake_alpha_dome_rgbadn_plane(&rel_rgba, rw_tex, rh_tex, [0.0, 1.15, 0.8], 0.36, 128);
    let _lit_sample = shade_unified_deferred_rgbadn(
        [0.9, 0.7, 0.2],
        [0.0, 0.0, 1.0],
        [0.12, 0.12, 0.14],
        &[([0.0, 0.3, 0.95], [1.0, 0.95, 0.9], 1.0)],
        [0.04, 0.04, 0.04],
        1.0,
        false,
    );

    let spline = PathSpline3D::new(vec![[0.0, 0.0, 0.0], [1.1, 0.0, 0.85], [2.2, 0.0, -0.3]], 1.4, 2.0);
    let _s_mid = spline.sample_at_time(spline.duration_s() * 0.5, 0.7);
    let ik = SketchChainIk::default();
    let ik_pose = ik.solve_from_targets(
        &[LimbIkTarget {
            chain_name: "left_arm".into(),
            end_effector_target_m: [0.35, 1.02, 0.15],
            pole_hint_m: [0.22, 0.85, -0.2],
        }],
        [0.0, 0.0, 0.0],
    );

    let vw = 64usize;
    let vh = 36usize;
    let mut k0 = SparseTimelineSketchKey {
        frame_idx: 0,
        v_unlit_rgb: vec![0.1; vw * vh * 3],
        g_track_rgb: vec![0.8; vw * vh * 3],
        mask_m: vec![0.0; vw * vh],
    };
    let mut k1 = SparseTimelineSketchKey {
        frame_idx: 16,
        v_unlit_rgb: vec![0.1; vw * vh * 3],
        g_track_rgb: vec![0.2; vw * vh * 3],
        mask_m: vec![0.0; vw * vh],
    };
    for y in 8..28 {
        for x in 10..24 {
            k0.mask_m[y * vw + x] = 1.0;
        }
        for x in 38..54 {
            k1.mask_m[y * vw + x] = 1.0;
        }
    }
    let num_frames_4k1 = 17usize;
    let (_fk, _fc, m_blur) = pack_sparse_timeline_vace_96ch(&[k0, k1], num_frames_4k1, vw, vh, 2, 1.0)?;

    for (z_fname, yaw_deg) in [
        ("scene3_track_b_zone1.png", 10.0f32),
        ("scene3_track_b_zone2.png", 28.0f32),
        ("scene3_track_b_zone3.png", 60.0f32),
    ] {
        let zone = classify_camera_deviation_zone(yaw_deg, 10.0, yaw_deg);
        let cw = 768usize;
        let ch = 480usize;
        let mut canvas = vec![12u8; cw * ch * 3];
        // Grid backdrop in top 360px
        for y in 0..360 {
            for x in 0..cw {
                let grid = if x % 32 == 0 || y % 32 == 0 { [24u8, 32, 48] } else { [12u8, 17, 28] };
                put_px(&mut canvas, cw, ch, x as i32, y as i32, grid);
            }
        }
        let rad = yaw_deg.to_radians();
        let mut zbuf = vec![f32::INFINITY; cw * 360];
        // Project 8B RGBADN buffer with parallax depth relief + Zone disocclusion highlight
        for py in 0..rh_tex as usize {
            for px in 0..rw_tex as usize {
                let p = rgbadn_buf.pixels[py * rw_tex as usize + px];
                if p.rgba[3] < 64 {
                    continue;
                }
                let depth_m = RgbadnPixel::decode_depth_m(p.depth_q16);
                let x3 = (px as f32 - 64.0) / 48.0;
                let y3 = -(py as f32 - 64.0) / 48.0;
                let z3 = depth_m;
                let xr = x3 * rad.cos() + z3 * rad.sin();
                let zr = -x3 * rad.sin() + z3 * rad.cos() + 2.2;
                let sx = (384.0 + (xr / zr) * 440.0).round() as i32;
                let sy = (180.0 - (y3 / zr) * 440.0).round() as i32;
                for oy in -1..=1 {
                    for ox in -1..=1 {
                        let gx = sx + ox;
                        let gy = sy + oy;
                        if gx >= 0 && gx < cw as i32 && gy >= 0 && gy < 360 {
                            let zi = (gy as usize) * cw + (gx as usize);
                            if zr < zbuf[zi] {
                                zbuf[zi] = zr;
                                let mut rgb = [p.rgba[0], p.rgba[1], p.rgba[2]];
                                if matches!(zone, CameraDeviationZone::Zone2DisoccInpaint { .. }) && depth_m < 0.08 {
                                    // Visualize M_disocc inpaint seam boundary
                                    rgb = [250, 204, 21];
                                } else if matches!(zone, CameraDeviationZone::Zone3OctantImpostor { .. }) {
                                    // Tint to show octant impostor slot switch
                                    rgb = [(rgb[0] as u16 / 2 + 80) as u8, rgb[1], 240];
                                }
                                put_px(&mut canvas, cw, ch, gx, gy, rgb);
                            }
                        }
                    }
                }
            }
        }
        // Track A Foreground Solid Occluder Capsule in closer Z-depth (zr = 1.65m)
        for dy in -68..=68i32 {
            for dx in -22..=22i32 {
                let d2 = (dx as f32 / 22.0).powi(2) + (dy as f32 / 68.0).powi(2);
                if d2 <= 1.0 {
                    let gx = 450 + dx;
                    let gy = 200 + dy;
                    let zr = 1.65;
                    let zi = (gy as usize) * cw + (gx as usize);
                    if zr < zbuf[zi] {
                        zbuf[zi] = zr;
                        let col = if d2 > 0.78 { [0u8, 0, 0] } else { [228, 35, 34] };
                        put_px(&mut canvas, cw, ch, gx, gy, col);
                    }
                }
            }
        }
        // Bottom 120px strip: 5 Sparse VACE 96ch feathered mask frames (f0, f4, f8, f12, f16)
        fill_rect(&mut canvas, cw, ch, 0, 360, cw as i32, 480, [10, 14, 22]);
        for (slot, fi) in [0usize, 4, 8, 12, 16].iter().enumerate() {
            let bx = 24 + (slot as i32) * 148;
            let by = 376;
            for my in 0..vh {
                for mx in 0..vw {
                    let m = m_blur[fi * (vw * vh) + my * vw + mx];
                    let v = (m * 255.0).round().clamp(0.0, 255.0) as u8;
                    fill_rect(
                        &mut canvas,
                        cw,
                        ch,
                        bx + (mx as i32) * 2,
                        by + (my as i32) * 2,
                        bx + (mx as i32) * 2 + 2,
                        by + (my as i32) * 2 + 2,
                        [v / 3, (v / 2).saturating_add(20), v],
                    );
                }
            }
            draw_line(&mut canvas, cw, ch, bx as f32, by as f32, (bx + 128) as f32, by as f32, [56, 189, 248]);
        }
        save_rgb_png(&out_dir.join(z_fname), cw as u32, ch as u32, canvas)?;
    }

    // =========================================================================
    // SCENE 4: Unified DMX + FlatSahBvh32B + Temporal-EMA Delighter + L2Blackout + Zeroize
    // =========================================================================
    let cycles = FrameStepCycles::new();
    let job = CyclesBakeJob {
        slice_idx: 1,
        adopted_cam_id: "cam_foh_main".into(),
        candidate_cams: vec!["cam_foh_main".into(), "cam_stage_l".into()],
        width: 640,
        height: 360,
        tile_size: 64,
        samples: 2,
    };
    let dmx_active = DmxRenderLightHook {
        dimmer_norm: 1.0,
        key_rgb: [1.0, 0.92, 0.78],
        velocity_mps: 0.4,
    };
    let proxy = TrackBPlaneProxy {
        origin_xr_m: [0.0, 1.15, 0.8],
        width_m: 1.6,
        height_m: 1.6,
        buffer: &rgbadn_buf,
        zone: CameraDeviationZone::Zone1RealtimeParallax,
    };
    let (_rep_act, act_rgba) = cycles.bake_adopted_cam_with_dmx_and_track_b(&job, Some(&dmx_active), Some(&proxy));
    let active_mean_luma = mean_luma(&act_rgba);
    let mut act_rgb = Vec::with_capacity(640 * 360 * 3);
    for px in act_rgba.chunks_exact(4) {
        act_rgb.extend_from_slice(&px[0..3]);
    }
    save_rgb_png(&out_dir.join("scene4_dmx_bvh_active.png"), 640, 360, act_rgb)?;

    // Temporal-EMA Delighter test across 12 unclipped flickering frames (split-screen comparison)
    let dw = 128u32;
    let dh = 72u32;
    let mut delighter = TemporalDelighterState::new(dw, dh, 0.85);
    let mut out_lumas = Vec::new();
    let mut sample_in = Vec::new();
    let mut sample_out = Vec::new();
    for f in 0..12usize {
        let gain = if f % 2 == 0 { 0.78f32 } else { 1.12f32 };
        let mut frame = vec![0u8; (dw * dh * 4) as usize];
        for y in 0..dh {
            for x in 0..dw {
                let cx = ((x * 640) / dw) as usize;
                let cy = ((y * 360) / dh) as usize;
                let si = (cy * 640 + cx) * 4;
                let i = ((y * dw + x) * 4) as usize;
                for c in 0..3 {
                    let base = 36.0 + (act_rgba[si + c] as f32) * 0.42;
                    frame[i + c] = (base * gain).round().clamp(1.0, 254.0) as u8;
                }
                frame[i + 3] = 255;
            }
        }
        let out = delight_frame_temporal_ema(&frame, None, dw, dh, 0.45, &mut delighter);
        out_lumas.push(mean_luma(&out));
        if f == 11 {
            sample_in = frame;
            sample_out = out;
        }
    }
    let tail = &out_lumas[6..];
    let m_in_out = tail.iter().sum::<f64>() / tail.len().max(1) as f64;
    let var_out = tail.iter().map(|v| (v - m_in_out).powi(2)).sum::<f64>() / tail.len().max(1) as f64;
    let flicker_pct = ((var_out.sqrt() / m_in_out.max(1e-3)) * 100.0) as f32;
    ensure!(flicker_pct < 0.5, "Temporal-EMA flicker {flicker_pct:.4}% >= 0.5%");
    let mut split_rgb = vec![0u8; 640 * 360 * 3];
    for y in 0..360usize {
        for x in 0..640usize {
            let sx = (x * dw as usize) / 640;
            let sy = (y * dh as usize) / 360;
            let si = (sy * dw as usize + sx) * 4;
            let c = if x < 319 {
                [sample_in[si], sample_in[si + 1], sample_in[si + 2]]
            } else if x > 321 {
                [sample_out[si], sample_out[si + 1], sample_out[si + 2]]
            } else {
                [56, 189, 248]
            };
            put_px(&mut split_rgb, 640, 360, x as i32, y as i32, c);
        }
    }
    save_rgb_png(&out_dir.join("scene4_dmx_bvh_delight.png"), 640, 360, split_rgb)?;

    // L2Blackout Strict 0-Glow + BroadcastPrivacyEpoch Zeroize
    let dmx_bo = DmxRenderLightHook {
        dimmer_norm: 0.0,
        key_rgb: [1.0, 1.0, 1.0],
        velocity_mps: 0.0,
    };
    let (_rep_bo, bo_rgba) = cycles.bake_adopted_cam_with_dmx_and_track_b(&job, Some(&dmx_bo), Some(&proxy));
    let blackout_nonzero_px = audit_blackout_albedo_zero_glow(&bo_rgba);
    ensure!(blackout_nonzero_px == 0, "L2Blackout leaked {blackout_nonzero_px} pixels");
    let mut bo_rgb = Vec::with_capacity(640 * 360 * 3);
    for px in bo_rgba.chunks_exact(4) {
        bo_rgb.extend_from_slice(&px[0..3]);
    }
    save_rgb_png(&out_dir.join("scene4_blackout_zero_glow.png"), 640, 360, bo_rgb)?;

    let priv_epoch = BroadcastPrivacyEpoch::default();
    let mut b1 = vec![0xAAu8; 1024];
    let mut b2 = vec![0xBBu8; 1024];
    let mut df1 = vec![1.25f32; 256];
    let mut df2 = vec![-0.5f32; 256];
    let mut mb = vec![0xFFu8; 256];
    let mut ec = vec![0xEEu8; 512];
    let _ep = priv_epoch.trigger_zeroize_all(&mut b1, &mut b2, &mut df1, &mut df2, &mut mb, &mut ec);
    let mut slab = PinnedPhysicsSlab::new(28, 22);
    slab.q[0] = 0.88;
    let _ = slab.trigger_privacy_zeroize();
    let residual_bytes = b1.iter().filter(|&&b| b != 0).count()
        + b2.iter().filter(|&&b| b != 0).count()
        + mb.iter().filter(|&&b| b != 0).count()
        + ec.iter().filter(|&&b| b != 0).count()
        + slab.q.iter().filter(|&&v| v != 0.0).count();
    ensure!(residual_bytes == 0);

    // Preemption contract check
    let abort = Arc::new(AtomicBool::new(true));
    let rays = vec![([0.0, 0.9, -2.0], [0.0, 0.0, 1.0], 10.0); 128];
    ensure!(solid_asset.bvh.raycast_batch_preemptible(&rays, &abort).is_err());

    let metrics = json!({
        "solidcraft": {
            "vram_mb": solid_asset.vram_mb,
            "mesh_count": solid_asset.meshes.len(),
            "min_angle_deg": min_angle_deg,
            "max_mass_rel_err": max_mass_rel_err,
            "ghost_proxy_mm": gp.clamped_overlap_mm,
        },
        "physics": {
            "gc_xpbd_foot_slip_mm": xpbd_tel.max_foot_slip_mm,
            "zoh_alpha": gmo_rep.zoh_alpha,
            "zoh_gmo_detect_ms": gmo_rep.elapsed_ms,
        },
        "nedo": {
            "param_count": NEDO_PARAM_COUNT,
            "inverted_tets": nedo_rep.inverted_elements,
        },
        "haring": {
            "min_purity_pct": min_purity,
            "max_outline_gap_px": max_gap,
            "min_ticks": min_ticks,
        },
        "rgbadn": {
            "bytes_per_px": std::mem::size_of::<RgbadnPixel>(),
            "culled_tris": rgbadn_buf.culled_elongated_triangles,
            "oct16_max_err_deg": oct_max_err,
        },
        "vace": {
            "num_frames_4k1": num_frames_4k1,
            "ik_err_mm": ik_pose.max_target_err_mm,
        },
        "cycles": {
            "active_mean_luma": active_mean_luma,
            "blackout_nonzero_px": blackout_nonzero_px,
        },
        "delight": {
            "flicker_pct": flicker_pct,
        },
        "privacy": {
            "residual_bytes": residual_bytes,
        }
    });
    fs::write(
        out_dir.join("rust_metrics.json"),
        serde_json::to_string_pretty(&metrics)?,
    )?;
    println!("V21_VERIFY_RUST_OK: {}", serde_json::to_string(&metrics)?);
    Ok(())
}
