//! End-to-end LeRobotDataset v3.0 & Croissant 1.1 + RAI metadata export scenario across D1-D6 profiles.

use sandbox_core::balance::{Body, FeedForward, Posture, Source};
use sandbox_core::base::BaseKind;
use sandbox_core::dynamics::{simulate_for_track, DynCfg};
use sandbox_core::hand::FingerCount;
use sandbox_core::parts::{BodyPlan, Tier};
use sandbox_data::layers::{Layer, Readiness};
use sandbox_data::trajectory_export::{
    audit_waveform_replay, build_lerobot_v3_info, read_waveform_log_jsonl, write_lerobot_v3_bundle,
    write_waveform_log_jsonl, AlignedEpisode, CroissantRaiDescriptor, LeadRule, LeRobotV3EpisodeRecord,
    ServoModel, WaveformLogSample,
};
use sandbox_data::{random_scene, simulate_scene, RECORDED_LAYERS};
use serde_json::Value;

#[test]
fn scenario_multimodal_d1_d6_lerobot_v3_and_croissant_rai_bundle() {
    let tasks = [
        ("D1", "flat_walk", 1, 40.0f32),
        ("D2", "sit_to_stand", 2, 105.0),
        ("D3", "stair_ascent", 3, 115.0),
        ("D4", "stair_descent", 4, 125.0),
        ("D5", "slope_5deg", 2, 130.0),
        ("D6", "slope_10deg", 3, 140.0),
    ];
    let q = vec![vec![0.10, 0.25, 0.40, 0.32, 0.15]];
    let obs: Vec<String> = (0..5).map(|i| format!("frame_{i:03}")).collect();

    let mut episodes = Vec::new();
    let mut records = Vec::new();
    for (idx, (prof, task, trial, adapt_min)) in tasks.into_iter().enumerate() {
        episodes.push(AlignedEpisode::build(
            task,
            "assistive_biped",
            vec!["knee_l".into()],
            &q,
            &obs,
            0.02,
            0.0,
            LeadRule::None,
        ));
        records.push(LeRobotV3EpisodeRecord {
            episode_index: idx,
            task: task.into(),
            disability_profile: prof.into(),
            adaptation_duration_min: adapt_min,
            trial_index_1based: trial,
            clock_tcxo_ppm: 0.5,
            length_frames: 5,
            ..Default::default()
        });
    }
    let pairs: Vec<(&AlignedEpisode, &LeRobotV3EpisodeRecord)> = episodes.iter().zip(records.iter()).collect();
    let info = build_lerobot_v3_info(&pairs, "assistive_biped");
    assert_eq!(info.codebase_version, "v3.0");
    assert_eq!(info.total_episodes, 6);
    assert_eq!(info.total_frames, 30);
    assert!((info.fps - 50.0).abs() < 1e-4);

    let croissant = CroissantRaiDescriptor {
        name: "track_a_assistive_d1_d6".into(),
        description: "Multi-modal synchronized physical D1-D6 benchmark trajectories".into(),
        license: "Apache-2.0".into(),
        has_synthetic_data: true,
        data_limitations: "Controlled perturbation track and simulated soft socket coupling".into(),
        data_biases: "Balanced stratification across assistive profiles D1-D6".into(),
        data_use_cases: "Offline validation of constraint-conditioned assistive policies".into(),
        storage_tier_gb: (719.2, 1820.0),
    };

    let tmp = std::env::temp_dir().join(format!("lv-scenario-lerobot-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    write_lerobot_v3_bundle(&tmp, &info, &records, &croissant).unwrap();

    let parsed_info: Value = serde_json::from_str(&std::fs::read_to_string(tmp.join("meta/info.json")).unwrap()).unwrap();
    let episodes_txt = std::fs::read_to_string(tmp.join("meta/episodes.jsonl")).unwrap();
    let parsed_rai: Value = serde_json::from_str(&std::fs::read_to_string(tmp.join("croissant_rai.jsonld")).unwrap()).unwrap();

    assert_eq!(parsed_info["codebase_version"], "v3.0");
    assert_eq!(parsed_info["total_episodes"], 6);
    assert_eq!(episodes_txt.lines().count(), 6);
    assert!(episodes_txt.contains("\"clock_tcxo_ppm\":0.5"));
    assert_eq!(parsed_rai["rai:hasSyntheticData"], true);
    assert_eq!(
        parsed_rai["conformsTo"],
        serde_json::json!(["http://mlcommons.org/croissant/1.1", "http://mlcommons.org/croissant/RAI/1.0"])
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn scenario_dual_track_50hz_log_replay_and_tactile_pointcloud_layers() {
    // 1. Verify simulated Track H 50 Hz waveform rollout and replay log round-trip audit
    let body_hi = Body::new(&BodyPlan::uniform(Tier::Pro), BaseKind::HumanFoot, FingerCount::Five);
    let from = Posture::quiet(0.0);
    let to = Posture {
        source: Source::Accel,
        accel_mps2: 0.8,
        ..Posture::arm_raise(0.0)
    };
    let tr = simulate_for_track(
        &body_hi,
        &from,
        &to,
        &FeedForward::default(),
        400.0,
        &DynCfg::default(),
        Some((0.18, 5.5)),
    );
    let n = tr.waveform.t_s.len();
    assert!(n >= 20);

    // Ensure every waveform channel has non-degenerate dynamic excitation so 4-axis correlation is meaningful
    let sim_log: Vec<WaveformLogSample> = (0..n)
        .map(|i| {
            let ph = i as f64 * std::f64::consts::PI / (n.saturating_sub(1).max(1) as f64);
            WaveformLogSample {
                t_s: tr.waveform.t_s[i],
                v_grf_bw: tr.waveform.v_grf_bw[i] + 0.12 * ph.sin(),
                ap_grf_bw: tr.waveform.ap_grf_bw[i] - 0.09 * (2.0 * ph).sin(),
                ml_grf_bw: tr.waveform.ml_grf_bw[i] + 0.05 * ph.sin(),
                sagittal_moment_nm_kg: tr.waveform.sagittal_moment_nm_kg[i] + 0.45 * ph.sin(),
                foot_sliding_pct: 3.1,
                zmp_margin: tr.waveform.zmp_margin[i],
                gmo_residual_nm: tr.waveform.gmo_residual_nm[i],
            }
        })
        .collect();

    let real_log: Vec<WaveformLogSample> = sim_log
        .iter()
        .enumerate()
        .map(|(i, s)| WaveformLogSample {
            v_grf_bw: s.v_grf_bw + 0.004 * (i as f64).cos(),
            ap_grf_bw: s.ap_grf_bw + 0.003 * (i as f64).sin(),
            ml_grf_bw: s.ml_grf_bw + 0.002 * (i as f64).cos(),
            sagittal_moment_nm_kg: s.sagittal_moment_nm_kg + 0.012 * (i as f64).sin(),
            ..*s
        })
        .collect();

    let mut jsonl_buf = Vec::new();
    write_waveform_log_jsonl(&mut jsonl_buf, &real_log).unwrap();
    let parsed_real = read_waveform_log_jsonl(&String::from_utf8(jsonl_buf).unwrap()).unwrap();
    assert_eq!(parsed_real.len(), n);

    let ok_audit = audit_waveform_replay(&parsed_real, &sim_log, 3).expect("replay audit computed");
    assert!(ok_audit.passed && ok_audit.sync_aligned && ok_audit.best_lag_frames == 0, "{ok_audit:?}");

    // Injecting 2-frame phase shift or AP-axis corruption must fail replay audit
    let lagged_sim: Vec<WaveformLogSample> = (0..n).map(|i| sim_log[i.saturating_sub(2)]).collect();
    let lag_audit = audit_waveform_replay(&parsed_real, &lagged_sim, 3).unwrap();
    assert!(!lag_audit.passed && !lag_audit.sync_aligned && lag_audit.best_lag_frames != 0);

    let ap_bad_sim: Vec<WaveformLogSample> = sim_log
        .iter()
        .map(|s| WaveformLogSample { ap_grf_bw: -s.ap_grf_bw, ..*s })
        .collect();
    let ap_audit = audit_waveform_replay(&parsed_real, &ap_bad_sim, 3).unwrap();
    assert!(!ap_audit.passed);

    // 2. Track L vs Track H LeRobot v3 episode export metadata
    let q = vec![vec![0.10, 0.25, 0.40, 0.32, 0.15]];
    let obs: Vec<String> = (0..5).map(|i| format!("frame_{i:03}")).collect();
    let ep_l = AlignedEpisode::build(
        "probe_pick",
        "budget_spur",
        vec!["elbow_r".into()],
        &q,
        &obs,
        0.02,
        0.02,
        LeadRule::Exact(ServoModel::FirstOrder { tau_s: 0.08 }),
    );
    let rec_l = LeRobotV3EpisodeRecord {
        episode_index: 0,
        task: "probe_pick".into(),
        disability_profile: "D1".into(),
        adaptation_duration_min: 40.0,
        trial_index_1based: 1,
        clock_tcxo_ppm: 0.5,
        length_frames: 5,
        hardware_track: "low_end_budget_envelope".into(),
        servo_model: "first_order".into(),
    };
    let ep_h = AlignedEpisode::build(
        "high_load_lift",
        "pro_qdd",
        vec!["knee_r".into()],
        &q,
        &obs,
        0.02,
        0.02,
        LeadRule::Exact(ServoModel::ComputedTorque { bandwidth_hz: 4.0 }),
    );
    let rec_h = LeRobotV3EpisodeRecord {
        episode_index: 1,
        task: "high_load_lift".into(),
        disability_profile: "D2".into(),
        adaptation_duration_min: 105.0,
        trial_index_1based: 2,
        clock_tcxo_ppm: 0.5,
        length_frames: 5,
        hardware_track: "high_end_waveform_fidelity".into(),
        servo_model: "computed_torque".into(),
    };
    let tmp = std::env::temp_dir().join(format!("lv-dual-track-bundle-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let pairs = [(&ep_l, &rec_l), (&ep_h, &rec_h)];
    let info = build_lerobot_v3_info(&pairs, "dual_track");
    write_lerobot_v3_bundle(
        &tmp,
        &info,
        &[rec_l, rec_h],
        &CroissantRaiDescriptor {
            name: "dual_track_sim2real".into(),
            description: "Track L/H 50Hz log replay".into(),
            license: "Apache-2.0".into(),
            has_synthetic_data: true,
            data_limitations: "Analytical proxy contact".into(),
            data_biases: "Track L/H balanced".into(),
            data_use_cases: "Dual-track Sim2Real gating".into(),
            storage_tier_gb: (12.0, 48.0),
        },
    )
    .unwrap();
    let eps = std::fs::read_to_string(tmp.join("meta/episodes.jsonl")).unwrap();
    assert!(eps.contains("low_end_budget_envelope") && eps.contains("high_end_waveform_fidelity"));
    let _ = std::fs::remove_dir_all(&tmp);

    // 3. Tactile, point cloud, and 6DoF ObjectPose layers populated
    assert_eq!(Layer::Tactile.readiness(), Readiness::Now);
    assert_eq!(Layer::PointCloud.readiness(), Readiness::Now);
    assert_eq!(Layer::SurfaceNormals.readiness(), Readiness::Now);
    assert_eq!(Layer::Rgb.readiness(), Readiness::Planned);
    assert!(RECORDED_LAYERS.contains("tactile") && RECORDED_LAYERS.contains("point_cloud"));

    let scene = random_scene(42, "carton");
    assert!(scene.object_rpy_rad.iter().any(|&a| a.abs() > 1e-4));
    let rows = simulate_scene(&scene).unwrap();
    assert_eq!(rows.tactile.num_rows(), scene.hand.fingers.count() as usize);
    assert_eq!(rows.point_cloud.num_rows(), 24);
}
