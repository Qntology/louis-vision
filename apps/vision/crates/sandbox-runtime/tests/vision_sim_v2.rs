//! Integration tests for Vision Sim Mode N:N V2 improvements & Rule 7 CLI holdout guards.

use sandbox_core::{BaseKind, BodyPlan, FingerCount, SandboxConfig};
use sandbox_runtime::config::RuntimeConfig;
use sandbox_runtime::vision_eval_v2::{run_eval, run_selftest_9_axioms};
use sandbox_runtime::{Runtime, RuntimeSensoryMode};

fn lexicon() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/world_lexicon.json"))
        .expect("lexicon")
}

fn make_rt(seed: u64, base: BaseKind) -> Runtime {
    let mut cfg = RuntimeConfig::default();
    cfg.seed = seed;
    cfg.sandbox = SandboxConfig {
        base,
        fingers: FingerCount::Five,
        ..cfg.sandbox
    };
    cfg.body = BodyPlan::named("mid").unwrap_or_default();
    Runtime::new(cfg, &lexicon(), None).expect("runtime")
}

#[test]
fn vision_sim_v2_9_axiom_selftest_and_diag_eval_pass() {
    assert_eq!(run_selftest_9_axioms().expect("9 axioms"), 9);
    let dir = std::env::temp_dir().join(format!("vision_sim_v2_eval_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let rep = run_eval("diag_core4", false, true, Some(&dir)).expect("diag_core4");
    assert!(rep.passed);
    assert_eq!(rep.schema_version, "vision_sim_nn_v2");
    assert_eq!(rep.seed, 20260501);
    assert_eq!(rep.forms_evaluated, 4);
    assert_eq!(rep.selftest_axioms_passed, 9);
    assert_eq!(rep.sds_violations_total, 0);
    assert!(dir.join("vision_sim_v2_report.json").is_file());
    assert!(dir.join("vision_sim_v2_sds_trace.jsonl").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn vision_sim_v2_holdout_vh_refused_without_release_seal_and_cli_exits_2() {
    assert!(run_eval("holdout_vh", false, false, None).is_err());

    let bin = env!("CARGO_BIN_EXE_nn_vision_eval");
    let out = std::process::Command::new(bin)
        .args(["--split", "holdout_vh"])
        .output()
        .expect("run nn_vision_eval binary");
    assert_eq!(
        out.status.code(),
        Some(2),
        "Rule 7 guard must refuse --split holdout_vh without --release-seal (exit 2)"
    );
}

#[test]
fn tactile_blind_mode_api_roundtrip_and_sub_worker_isolation() {
    let mut rt = make_rt(7, BaseKind::HumanFoot);
    assert!(!rt.is_tactile_blind());
    let res = rt
        .api_call(
            "sensory_mode_set",
            &serde_json::json!({"mode": "degraded_or_blind_tactile"}),
        )
        .expect("sensory_mode_set");
    assert_eq!(res["ok"], true);
    assert_eq!(res["tactile_blind"], true);
    assert_eq!(rt.sensory_mode, RuntimeSensoryMode::DegradedOrBlindTactile);

    rt.tick();
    let st = rt
        .api_call("nn_status", &serde_json::json!({}))
        .expect("nn_status");
    assert_eq!(st["sensory_mode"], "degraded_or_blind_tactile");
    assert!(st["substep_envelope"].is_object());
    assert!(st["v2_defs_rev"].as_str().is_some_and(|s| !s.is_empty()));
    assert!(st["holds_summary"].is_object());
}
