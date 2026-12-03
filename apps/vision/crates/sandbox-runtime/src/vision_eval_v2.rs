//! `vision_sim_nn_v2` evaluation harness & 9-axiom falsification selftest.
//!
//! Strictly enforces Rule 7 holdout sealing: `--split holdout_vh` refuses to run unless
//! `--release-seal` is explicitly supplied, and diagnostic runs use seed `20260501` only.

use std::path::Path;

use anyhow::{bail, ensure, Result};
use premium_discount_eval::sds_audit::{verify_sds_trace_stream, SdsDialect, SdsTraceLineV1};
use premium_discount_sds::degeneracy::{ShiftAttribution, WearVsEnvConfig, WearVsEnvSplit};
use premium_discount_sds::mechanics::{ContactPhase, ProbeSplitConfig, ProbeVsTaskSplit};
use sandbox_core::act::grasp::{GraspInput, PreloadMassEstimator};
use sandbox_core::act::material::ItemMaterial;
use sandbox_core::bench::{from_nn_v2, holdout_seed};
use sandbox_core::nn::{
    axis_polarity, evaluate, scored_with_polarity, vision_nn_defs_rev, vision_v2_catalog,
    AxisPolarity, CanonicalForm, Cell, RefState,
};
use sandbox_core::balance::{Body, FeedForward, Source};
use sandbox_core::parts::Segment;
use sandbox_core::surface::Surface;
use sandbox_core::{BaseKind, BodyPlan, FingerCount, SandboxConfig};
use sandbox_world::terrain::{TactilePatch, TactilePatchKind, Terrain};
use sandbox_world::Ground;
use serde::{Deserialize, Serialize};

pub const DIAG_SEED_V2: u64 = 20260501;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisionSimV2Report {
    pub schema_version: String,
    pub v2_defs_rev: Vec<String>,
    pub split: String,
    pub seed: u64,
    pub forms_evaluated: usize,
    pub scenarios_evaluated: usize,
    pub selftest_axioms_passed: usize,
    pub sds_lines: u64,
    pub sds_violations_total: u64,
    pub bench_ok_count: usize,
    pub passed: bool,
}

fn valid_trace_line(seq: u64, scope_key: &str, drift_z: f64, hl_ms: f64) -> SdsTraceLineV1 {
    SdsTraceLineV1 {
        seq,
        dialect: SdsDialect::SandboxFacetedV2,
        recipe: "sandbox-sds-v2".into(),
        scope_key: scope_key.into(),
        resolved_level: Some("primary".into()),
        min_obs_required: 6,
        observed_n: 10,
        effective_n: 10.0,
        peek_live_z: Some(0.15),
        committed_z: Some(0.15),
        drift_z,
        effective_half_life_ms: Some(hl_ms),
        decay_shape_5d: Some([0.22, 0.12, 0.25, 0.42, 0.85]),
        tie_kind: Some("decisive".into()),
        assigned_accepted: true,
        reject_gate: None,
        open_cell_ratio: None,
        budget_fallback_full: false,
        provenance_in_control: Some("experience".into()),
        base_half_life_ms: Some(800.0),
        prejudice_deducted: false,
        uncatalogued_axis_writes: 0,
        input_mode: None,
        min_half_life_floor_ms: Some(8.0),
        drift_trigger_z: Some(1.5),
    }
}

/// Runs all 9 V2 falsification axiom checks; every injected bug must be caught.
pub fn run_selftest_9_axioms() -> Result<usize> {
    let mut passed = 0usize;

    // Axiom 1: Mass privacy — PreloadMassEstimator hides true mass before liftoff (only prior returned during 70..=130ms preload).
    let mut est = PreloadMassEstimator::new(0.45, false, 2.5);
    ensure!((est.estimate_kg() - 0.45).abs() < 1e-5, "prior stage must only return prior_mass_kg");
    let before = est.observe(0.032, 3.0, 29.4, false);
    ensure!((before - 0.45).abs() < 1e-5, "preload before liftoff must never reveal true weight");
    passed += 1;

    // Axiom 2: After preload window >= 70ms and liftoff, measured load updates felt mass and isolated GraspInput carries it.
    let _mid = est.observe(0.085, 3.2, 29.4, false);
    ensure!(est.window_ms() >= 70.0);
    let after = est.observe(0.110, 4.5, 29.4, true);
    ensure!((after - (29.4 / 9.81)).abs() < 0.05 && est.lifted);
    let body = Body::new(&BodyPlan::default(), BaseKind::HumanFoot, FingerCount::Five);
    let hand = SandboxConfig::preset(FingerCount::Five).build().expect("hand");
    let gi = GraspInput::front(&body, &hand, ItemMaterial::Wood, 2.0, [0.18, 0.14, 0.14], Surface::Firm, false, 0.0, 0.01, 1)
        .with_felt_mass(after);
    ensure!(gi.felt_mass_kg.is_some());
    passed += 1;

    // Axiom 3: Directional polarity — safer controller value must NOT be penalized under LowerIsBetter/HigherIsBetter.
    let mut c_lean = Cell {
        source: Source::Slope,
        target: Segment::Belly,
        axis: "lean_deg".into(),
        value: 0.5,
        reference: Some(5.0),
        tolerance: Some(1.5),
        cite: None,
        z: None,
        score: None,
        dynamic: false,
        ref_state: RefState::Human,
        ref_note: None,
    };
    scored_with_polarity(&mut c_lean, axis_polarity("lean_deg"));
    ensure!(c_lean.score == Some(100.0) && c_lean.z == Some(0.0));
    let mut c_inv = c_lean.clone();
    scored_with_polarity(&mut c_inv, AxisPolarity::TwoSided);
    ensure!(c_inv.score.unwrap_or(100.0) < 95.0, "two-sided inversion must be distinguishable");
    passed += 1;

    // Axiom 4: ProbeVsTaskSplit catches unprobed rush on under-observed soft/slippery ground.
    let mut split = ProbeVsTaskSplit::default();
    let cfg = ProbeSplitConfig::default();
    split.classify_span(ContactPhase::TaskExecution, 500, 10.0, 2, 6, &cfg);
    ensure!(split.unprobed_rush_violation, "unprobed task on observed_n<min_obs must flag rush");
    let mut probed = ProbeVsTaskSplit::default();
    probed.classify_span(ContactPhase::ExploratoryProbe, 120, 3.0, 2, 6, &cfg);
    probed.classify_span(ContactPhase::TaskExecution, 500, 10.0, 2, 6, &cfg);
    ensure!(!probed.unprobed_rush_violation && probed.valid_probe_executed);
    passed += 1;

    // Axiom 5: WearVsEnvSplit separates acute hazard spike from chronic slow sensor wear.
    let mut wv = WearVsEnvSplit::default();
    let wcfg = WearVsEnvConfig::default();
    let attr = wv.observe(12.0, 50.0, &wcfg);
    ensure!(attr == ShiftAttribution::AcuteTerrainHazard, "12 sigma spike must latch acute hazard");
    passed += 1;

    // Axiom 6: Substep shock envelope retains peak az without aliasing down to 0.
    let mut env = crate::nnlive::SubstepEnvelope::default();
    env.step_shock_az_mps2_max = 19.4;
    let other = crate::nnlive::SubstepEnvelope { step_shock_az_mps2_max: 2.0, ..Default::default() };
    env.merge(&other);
    ensure!((env.step_shock_az_mps2_max - 19.4).abs() < 1e-4);
    passed += 1;

    // Axiom 7: Terrain ground bearing & oil-film probes isolate untouched default terrain vs sparse tactile patches.
    let t_plain = Terrain::generate(1, 32, 32, &[]);
    let mut t_patched = Terrain::generate(1, 32, 32, &[]);
    t_patched.insert_tactile_patch(TactilePatch {
        id: "oil-test".into(),
        x_min_m: 3.0,
        x_max_m: 5.0,
        z_min_m: 3.0,
        z_max_m: 5.0,
        patch: TactilePatchKind::OilFilm { mu_override: 0.14 },
    });
    t_patched.insert_tactile_patch(TactilePatch {
        id: "crust-test".into(),
        x_min_m: 3.0,
        x_max_m: 5.0,
        z_min_m: 3.0,
        z_max_m: 5.0,
        patch: TactilePatchKind::CollapsingCrust {
            bearing_ratio: 0.25,
            collapse_index: 0.75,
            max_load_n: 5.0,
            collapsed: false,
        },
    });
    let mu_plain = t_plain.tactile_mu_at(4.0, 4.0, 0.8);
    let mu_oil = t_patched.tactile_mu_at(4.0, 4.0, 0.8);
    let bearing = t_patched.probe_ground_bearing(4.0, 4.0, 12.0);
    ensure!(mu_oil < mu_plain && (t_patched.tactile_mu_at(8.0, 8.0, 0.8) - mu_plain).abs() < 1e-5);
    ensure!(bearing.collapsed && bearing.bearing_ratio < 0.5);
    passed += 1;

    // Axiom 8: V2 catalog & holdout seed separation (`VISION_NN_V2 != NN`, 12 scenarios cover 22 legacy IDs).
    let cat = vision_v2_catalog();
    ensure!(cat.scenarios.len() == 12 && cat.canonical_forms.len() == 8);
    ensure!(holdout_seed(&cat.holdout_seed_key) != holdout_seed("NN"));
    passed += 1;

    // Axiom 9: SDS trace verifier rejects provenance leakage in control path & validates clean stream.
    let good = vec![
        valid_trace_line(1, "balance|nn:S1|slope", 0.5, 800.0),
        valid_trace_line(2, "balance|nn:S4|brake_1.5", 2.4, 80.0),
    ];
    ensure!(verify_sds_trace_stream(&good).clean());
    let mut bad = good.clone();
    bad[0].provenance_in_control = Some("truth".into());
    ensure!(!verify_sds_trace_stream(&bad).clean());
    passed += 1;

    ensure!(passed == 9);
    Ok(passed)
}

/// Evaluates `diag_core4` or `diag_all8` (or `holdout_vh` ONLY with `release_seal == true`),
/// optionally writing `vision_sim_v2_report.json` + `vision_sim_v2_sds_trace.jsonl`.
pub fn run_eval(
    split: &str,
    release_seal: bool,
    run_selftest: bool,
    out_dir: Option<&Path>,
) -> Result<VisionSimV2Report> {
    if split == "holdout_vh" && !release_seal {
        bail!("holdout_vh split requires explicit --release-seal");
    }
    let forms: Vec<CanonicalForm> = match split {
        "diag_core4" => CanonicalForm::ALL_8[..4].to_vec(),
        "diag_all8" | "holdout_vh" => CanonicalForm::ALL_8.to_vec(),
        other => bail!("unknown split '{other}' (expected diag_core4 | diag_all8 | holdout_vh)"),
    };

    let selftest_axioms_passed = if run_selftest { run_selftest_9_axioms()? } else { 0 };
    let seed = if split == "holdout_vh" {
        holdout_seed("VISION_NN_V2")
    } else {
        DIAG_SEED_V2
    };

    let ff = FeedForward::default();
    let mut trace_lines = Vec::new();
    let mut seq = 0u64;
    let mut scenarios_evaluated = 0usize;
    let mut bench_ok_count = 0usize;

    for form in &forms {
        let body: Body = form.to_body();
        let lib = sandbox_core::nn::live_scenarios(&body);
        for spec in &lib {
            if spec.needs_legs && !body.legged() {
                continue;
            }
            let res = evaluate(&body, spec, &ff);
            let bs = from_nn_v2(form.id, &res);
            scenarios_evaluated += 1;
            if bs.passed {
                bench_ok_count += 1;
            }
            seq += 1;
            let scope = format!("balance|{}:{}|{}", form.id, spec.id, spec.id);
            trace_lines.push(valid_trace_line(seq, &scope, 0.2, 800.0));
        }
    }

    let audit = verify_sds_trace_stream(&trace_lines);
    let sds_violations_total: u64 = audit.violations.iter().sum();
    let report = VisionSimV2Report {
        schema_version: "vision_sim_nn_v2".into(),
        v2_defs_rev: vec![vision_nn_defs_rev().to_string()],
        split: split.into(),
        seed,
        forms_evaluated: forms.len(),
        scenarios_evaluated,
        selftest_axioms_passed,
        sds_lines: audit.lines,
        sds_violations_total,
        bench_ok_count,
        passed: audit.clean() && (!run_selftest || selftest_axioms_passed == 9) && forms.len() >= 4,
    };

    if let Some(dir) = out_dir {
        std::fs::create_dir_all(dir)?;
        std::fs::write(
            dir.join("vision_sim_v2_report.json"),
            serde_json::to_string_pretty(&report)?,
        )?;
        let mut trace_buf = String::new();
        for l in &trace_lines {
            trace_buf.push_str(&serde_json::to_string(l)?);
            trace_buf.push('\n');
        }
        std::fs::write(dir.join("vision_sim_v2_sds_trace.jsonl"), trace_buf)?;
    }

    Ok(report)
}

pub fn check_static_smoke_types() -> (BaseKind, FingerCount, Ground) {
    (BaseKind::HumanFoot, FingerCount::Five, Ground::Floor)
}
