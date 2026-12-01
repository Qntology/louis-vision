//! End-to-end LeRobotDataset v3.0 & Croissant 1.1 + RAI metadata export scenario across D1-D6 profiles.

use sandbox_data::trajectory_export::{
    build_lerobot_v3_info, write_lerobot_v3_bundle, AlignedEpisode, CroissantRaiDescriptor, LeadRule,
    LeRobotV3EpisodeRecord,
};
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
