//! v2.2 N:N mode-pair verification renderer.
//!
//! Sim surface : RealSpec dynamic-FOV cells C1..C8 (Cochrane I² gate, zero truth reads)
//!               + `vision_sim_nn_v2` catalog (8 canonical forms x live scenarios).
//! XR surface  : pop-cypher 5 dancers x 4 cameras beat-locked frame sequence with
//!               per-view screenshot invariant audits.
//!
//! Emits PNGs + `rust_metrics.json` into `artifacts/v22_verify_capture/rust/`.

use std::path::PathBuf;
use std::time::Instant;

use anyhow::{ensure, Result};
use image::RgbImage;
use sandbox_core::balance::{FeedForward, Body};
use sandbox_core::nn::{evaluate, live_scenarios, CanonicalForm, ScenarioResult};
use sandbox_core::rig::haring_dancer::{
    build_haring_dancer_rig, default_audit_dancing_pose, pop_cypher_5_slots,
    render_haring_3d_view_rgb, HARING_BACKDROP_YELLOW_RGB,
};
use sandbox_core::rig::haring_dancer_sc::HaringParametricSpec;
use sandbox_core::rig::haring_mesh::{
    build_haring_tubular_mesh, HaringLod, HaringMeshAsset, HaringSkeletonPose,
};
use sandbox_runtime::haring_visual_audit::verify_haring_screenshot_invariants;
use sandbox_runtime::realspec_nn::{
    compute_cochrane_i2, evaluate_realspec_diag_suite, heterogeneity_gate_passes,
    REALSPEC_DIAG_SEED, STRICT_I2_MAX,
};
use sandbox_runtime::vision_eval_v2;
use serde_json::json;

const N_BEATS: usize = 16;
const VIEW_W: usize = 384;
const VIEW_H: usize = 288;
const HARING_VIEWS: [(u16, f32, f32); 4] = [(0, 6.0, 0.0), (45, 45.0, 10.0), (90, 90.0, 8.0), (15, 15.0, 82.0)];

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

fn stroke_rect(buf: &mut [u8], w: usize, h: usize, x0: i32, y0: i32, x1: i32, y1: i32, rgb: [u8; 3]) {
    for x in x0.max(0)..x1.min(w as i32) {
        put_px(buf, w, h, x, y0, rgb);
        put_px(buf, w, h, x, y1 - 1, rgb);
    }
    for y in y0.max(0)..y1.min(h as i32) {
        put_px(buf, w, h, x0, y, rgb);
        put_px(buf, w, h, x1 - 1, y, rgb);
    }
}

fn save_rgb_png(path: &PathBuf, w: u32, h: u32, rgb: Vec<u8>) -> Result<()> {
    let img = RgbImage::from_raw(w, h, rgb)
        .ok_or_else(|| anyhow::anyhow!("invalid RGB buffer dimensions {w}x{h}"))?;
    img.save(path)?;
    Ok(())
}

const OK_RGB: [u8; 3] = [110, 231, 183];
const WARN_RGB: [u8; 3] = [252, 211, 77];
const BAD_RGB: [u8; 3] = [248, 113, 113];
const PANEL_RGB: [u8; 3] = [15, 22, 34];
const CELL_RGB: [u8; 3] = [30, 41, 59];

/// Scores a 0..100 value into a traffic-light colour against a `min_ok` threshold.
fn score_rgb(score: f32, min_ok: f32) -> [u8; 3] {
    if score >= min_ok {
        OK_RGB
    } else if score >= min_ok * 0.6 {
        WARN_RGB
    } else {
        BAD_RGB
    }
}

/// Beat-phase-driven cypher pose derived from the audited static dancing pose.
fn dance_pose_at(phase: f32) -> HaringSkeletonPose {
    let mut p = default_audit_dancing_pose();
    let (s, c) = phase.sin_cos();
    let (s2, c2) = (2.0 * phase).sin_cos();
    p.root_rot_pyr = [p.root_rot_pyr[0], p.root_rot_pyr[1] + 0.28 * s, p.root_rot_pyr[2] + 0.12 * c];
    p.spine_pyr = [p.spine_pyr[0], 0.16 * s, p.spine_pyr[2] + 0.09 * c2];
    p.chest_pyr = [p.chest_pyr[0], 0.13 * c, p.chest_pyr[2]];
    p.head_pyr = [p.head_pyr[0], 0.21 * s2, 0.14 * s];
    p.shoulder_l_pyr = [p.shoulder_l_pyr[0], p.shoulder_l_pyr[1] + 1.05 * (phase + 0.7).sin(), p.shoulder_l_pyr[2]];
    p.shoulder_r_pyr = [p.shoulder_r_pyr[0], p.shoulder_r_pyr[1] + 1.05 * (phase + 3.9).sin(), p.shoulder_r_pyr[2]];
    p.elbow_l_bend = p.elbow_l_bend + 0.62 * (phase + 1.1).sin();
    p.elbow_r_bend = p.elbow_r_bend + 0.62 * (phase + 4.3).sin();
    p.hip_l_pyr = [p.hip_l_pyr[0], p.hip_l_pyr[1] + 0.44 * s, p.hip_l_pyr[2]];
    p.hip_r_pyr = [p.hip_r_pyr[0], p.hip_r_pyr[1] + 0.44 * c, p.hip_r_pyr[2]];
    p.knee_l_bend = p.knee_l_bend + 0.36 * (phase + 0.4).sin();
    p.knee_r_bend = p.knee_r_bend + 0.36 * (phase + 3.5).sin();
    p.squash_y = 1.0 + 0.055 * s2;
    p.aerial_y_m = (0.048 * (phase - 0.9).sin()).max(0.0);
    p
}

fn render_dancer(
    mesh: &HaringMeshAsset,
    slot_rgb: [u8; 3],
    slot: &sandbox_core::rig::haring_dancer::HaringCrewSlot,
    pose: &HaringSkeletonPose,
    az: f32,
    el: f32,
) -> Vec<u8> {
    let rig = build_haring_dancer_rig(&slot.actor_id, "0x111122223333444455556666777788889999aaaa", slot_rgb, 0.85);
    render_haring_3d_view_rgb(&rig, mesh, pose, VIEW_W, VIEW_H, az, el, HARING_BACKDROP_YELLOW_RGB)
}

fn main() -> Result<()> {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
    let out_dir = repo_root.join("artifacts").join("v22_verify_capture").join("rust");
    std::fs::create_dir_all(&out_dir)?;
    let t_all = Instant::now();

    // =========================================================================
    // SIM SURFACE 1: RealSpec dynamic-FOV N:N cells C1..C8 + Cochrane I² gate
    // =========================================================================
    let rs = evaluate_realspec_diag_suite(REALSPEC_DIAG_SEED);
    ensure!(rs.cells.len() == 8, "expected 8 dynamic cells");
    ensure!(heterogeneity_gate_passes(rs.i2_heterogeneity), "Cochrane I² {} >= {STRICT_I2_MAX}", rs.i2_heterogeneity);
    ensure!(rs.truth_reads_on_control_path == 0, "oracle reads on control path");
    ensure!(rs.all_passed, "realspec diag suite not all-passed");

    {
        let (w, h) = (1280usize, 400usize);
        let mut buf = vec![12u8; w * h * 3];
        fill_rect(&mut buf, w, h, 0, 0, w as i32, h as i32, PANEL_RGB);
        let cell_w = ((w - 80) / 8) as i32;
        let base_y = 340i32;
        let max_h = 260i32;
        for (i, cell) in rs.cells.iter().enumerate() {
            let x0 = 40 + (i as i32) * cell_w;
            let frac = (cell.score / 100.0).clamp(0.0, 1.0);
            let bh = (max_h as f32 * frac).round() as i32;
            fill_rect(&mut buf, w, h, x0, base_y - max_h, x0 + cell_w - 16, base_y, CELL_RGB);
            let col = if cell.passed { score_rgb(cell.score, 90.0) } else { BAD_RGB };
            fill_rect(&mut buf, w, h, x0, base_y - bh, x0 + cell_w - 16, base_y, col);
            stroke_rect(&mut buf, w, h, x0 - 2, base_y - max_h - 2, x0 + cell_w - 14, base_y + 2, [51, 65, 85]);
            // pass tick inside the bar top
            if cell.passed {
                fill_rect(&mut buf, w, h, x0 + 8, base_y - bh + 10, x0 + cell_w - 26, base_y - bh + 18, [8, 51, 45]);
            }
        }
        // gate line at STRICT_I2_MAX-normalised score floor and 100-score reference
        fill_rect(&mut buf, w, h, 32, base_y - max_h, w as i32 - 32, base_y - max_h + 2, [148, 163, 184]);
        fill_rect(&mut buf, w, h, 32, base_y, w as i32 - 32, base_y + 2, [148, 163, 184]);
        save_rgb_png(&out_dir.join("sim_nn_realspec_c1c8.png"), w as u32, h as u32, buf)?;
    }

    // I² heterogeneity gauge (single wide bar, gate marker at STRICT_I2_MAX)
    {
        let (w, h) = (1280usize, 96usize);
        let mut buf = vec![12u8; w * h * 3];
        fill_rect(&mut buf, w, h, 0, 0, w as i32, h as i32, PANEL_RGB);
        fill_rect(&mut buf, w, h, 40, 32, w as i32 - 40, 64, CELL_RGB);
        let i2 = rs.i2_heterogeneity.clamp(0.0, 1.0);
        let fw = ((w as i32 - 80) as f32 * i2).round() as i32;
        fill_rect(&mut buf, w, h, 40, 32, 40 + fw, 64, if heterogeneity_gate_passes(rs.i2_heterogeneity) { OK_RGB } else { BAD_RGB });
        let gate_x = 40 + ((w as i32 - 80) as f32 * STRICT_I2_MAX).round() as i32;
        fill_rect(&mut buf, w, h, gate_x, 16, gate_x + 3, 80, [248, 113, 113]);
        save_rgb_png(&out_dir.join("sim_nn_i2_gauge.png"), w as u32, h as u32, buf)?;
    }

    // I² sanity: the same statistic the suite uses, recomputed from the emitted scores
    let scores: Vec<f32> = rs.cells.iter().map(|c| c.score).collect();
    let i2_recomputed = compute_cochrane_i2(&scores, 2.5);

    // =========================================================================
    // SIM SURFACE 2: vision_sim_nn_v2 catalog — 8 canonical forms x live scenarios
    // =========================================================================
    let ff = FeedForward::default();
    let mut form_rows: Vec<serde_json::Value> = Vec::new();
    let mut scenario_ids: Vec<&'static str> = Vec::new();
    let mut grid: Vec<Vec<Option<ScenarioResult>>> = Vec::new();
    let mut cells_evaluated = 0usize;
    let mut cells_passed = 0usize;

    for form in CanonicalForm::ALL_8 {
        let body: Body = form.to_body();
        let lib = live_scenarios(&body);
        for spec in &lib {
            if !scenario_ids.contains(&spec.id) {
                scenario_ids.push(spec.id);
            }
        }
    }
    let ncols = scenario_ids.len();

    for form in CanonicalForm::ALL_8 {
        let body = form.to_body();
        let lib = live_scenarios(&body);
        let mut row: Vec<Option<ScenarioResult>> = vec![None; ncols];
        let mut ok_n = 0usize;
        let mut run_n = 0usize;
        let mut skip_n = 0usize;
        let mut score_sum = 0.0f32;
        for spec in &lib {
            let idx = scenario_ids.iter().position(|s| *s == spec.id).unwrap();
            if spec.needs_legs && !body.legged() {
                skip_n += 1;
                continue;
            }
            let res = evaluate(&body, spec, &ff);
            cells_evaluated += 1;
            run_n += 1;
            score_sum += res.score;
            if res.passed {
                cells_passed += 1;
                ok_n += 1;
            }
            row[idx] = Some(res);
        }
        grid.push(row);
        form_rows.push(json!({
            "form_id": form.id,
            "base": format!("{:?}", form.base),
            "plan": form.plan,
            "is_rider": form.is_rider,
            "scenarios_run": run_n,
            "scenarios_skipped_legs": skip_n,
            "passed": ok_n,
            "mean_score": if run_n > 0 { score_sum / run_n as f32 } else { 0.0 },
        }));
    }

    {
        let (cw, ch) = (74i32, 46i32);
        let (w, h) = (
            (110 + ncols as i32 * cw) as usize,
            (96 + CanonicalForm::ALL_8.len() as i32 * ch) as usize,
        );
        let mut buf = vec![12u8; w * h * 3];
        fill_rect(&mut buf, w, h, 0, 0, w as i32, h as i32, PANEL_RGB);
        for (ri, row) in grid.iter().enumerate() {
            for (ci, cell) in row.iter().enumerate() {
                let x0 = 100 + (ci as i32) * cw;
                let y0 = 88 + (ri as i32) * ch;
                match cell {
                    Some(res) => {
                        let col = score_rgb(res.score, 75.0);
                        fill_rect(&mut buf, w, h, x0 + 2, y0 + 2, x0 + cw - 4, y0 + ch - 4, col);
                        if res.gated {
                            // gated cell: inner ring marks the gate hit
                            stroke_rect(&mut buf, w, h, x0 + 8, y0 + 8, x0 + cw - 10, y0 + ch - 10, PANEL_RGB);
                        }
                    }
                    None => fill_rect(&mut buf, w, h, x0 + 2, y0 + 2, x0 + cw - 4, y0 + ch - 4, CELL_RGB),
                }
            }
        }
        save_rgb_png(&out_dir.join(format!("sim_nn_catalog_8x{ncols}.png")), w as u32, h as u32, buf)?;
    }

    let v2_report = vision_eval_v2::run_eval("diag_all8", false, true, None)?;
    ensure!(v2_report.passed, "vision_sim_nn_v2 diag_all8 report not passed");
    let core4 = vision_eval_v2::run_eval("diag_core4", false, false, None)?;

    // =========================================================================
    // XR SURFACE: pop-cypher 5 dancers x 4 cameras x 16 beats = 320 audited cells
    // =========================================================================
    let slots = pop_cypher_5_slots();
    let mesh = build_haring_tubular_mesh(&HaringParametricSpec::default(), HaringLod::RenderHigh);
    let mut min_purity = f32::INFINITY;
    let mut max_gap = 0usize;
    let mut min_ticks = usize::MAX;
    let mut cells_audited = 0usize;
    let mut cells_hard_gate = 0usize;
    let mut per_view: Vec<serde_json::Value> = Vec::new();
    let mut view_purity = [f32::INFINITY; 4];
    let mut view_gate_hits = [0usize; 4];

    let t_seq = Instant::now();
    for f in 0..N_BEATS {
        let phase = std::f32::consts::TAU * (f as f32) / (N_BEATS as f32);
        let (w, h) = (VIEW_W * 5, VIEW_H);
        let mut strip = vec![12u8; w * h * 3];
        fill_rect(&mut strip, w, h, 0, 0, w as i32, h as i32, PANEL_RGB);
        let mut beat_views: Vec<Vec<Vec<u8>>> = Vec::new();

        for (si, slot) in slots.iter().enumerate() {
            let pose = dance_pose_at(phase + slot.phase_offset_rad);
            let mut per_dancer: Vec<Vec<u8>> = Vec::new();
            for (vi, &(angle_u16, az, el)) in HARING_VIEWS.iter().enumerate() {
                let rgb = render_dancer(&mesh, slot.pop_cypher_rgb, slot, &pose, az, el);
                let audit = verify_haring_screenshot_invariants(
                    &rgb, VIEW_W, VIEW_H, angle_u16, slot.pop_cypher_rgb, HARING_BACKDROP_YELLOW_RGB, true,
                )?;
                let purity = audit.body_color_purity_ratio * 100.0;
                let hard_hit = audit.outline_gap_pixels > 0 || audit.floating_tick_components < 4;
                cells_audited += 1;
                if hard_hit {
                    cells_hard_gate += 1;
                    view_gate_hits[vi] += 1;
                }
                view_purity[vi] = view_purity[vi].min(purity);
                min_purity = min_purity.min(purity);
                max_gap = max_gap.max(audit.outline_gap_pixels);
                min_ticks = min_ticks.min(audit.floating_tick_components);

                // Beat strip shows the 0 deg camera for all 5 dancers.
                if vi == 0 {
                    let ox = (si * VIEW_W) as i32;
                    for y in 0..VIEW_H {
                        for x in 0..VIEW_W {
                            let s = (y * VIEW_W + x) * 3;
                            put_px(&mut strip, w, h, ox + x as i32, y as i32, [rgb[s], rgb[s + 1], rgb[s + 2]]);
                        }
                    }
                    fill_rect(&mut strip, w, h, ox, (VIEW_H - 6) as i32, ox + 4, VIEW_H as i32, slot.pop_cypher_rgb);
                }
                per_dancer.push(rgb);
            }
            beat_views.push(per_dancer);
        }
        save_rgb_png(&out_dir.join(format!("xr_nn_cypher_f{f:02}.png")), w as u32, h as u32, strip)?;

        // Four-camera turnaround plate for the lead dancer on selected beats.
        if [0usize, 5, 11].contains(&f) {
            let (gw, gh) = (VIEW_W * 2, VIEW_H * 2);
            let mut plate = vec![12u8; gw * gh * 3];
            fill_rect(&mut plate, gw, gh, 0, 0, gw as i32, gh as i32, PANEL_RGB);
            for vi in 0..4 {
                let rgb = &beat_views[0][vi];
                let ox = ((vi % 2) * VIEW_W) as i32;
                let oy = ((vi / 2) * VIEW_H) as i32;
                for y in 0..VIEW_H {
                    for x in 0..VIEW_W {
                        let s = (y * VIEW_W + x) * 3;
                        put_px(&mut plate, gw, gh, ox + x as i32, oy + y as i32, [rgb[s], rgb[s + 1], rgb[s + 2]]);
                    }
                }
                stroke_rect(&mut plate, gw, gh, ox, oy, ox + VIEW_W as i32, oy + VIEW_H as i32, [51, 65, 85]);
            }
            let bi = [0usize, 5, 11].iter().position(|&b| b == f).unwrap();
            save_rgb_png(&out_dir.join(format!("xr_nn_4view_b{bi}.png")), gw as u32, gh as u32, plate)?;
        }
    }
    let xr_seq_ms = t_seq.elapsed().as_secs_f64() * 1000.0;

    for (vi, &(angle_u16, az, el)) in HARING_VIEWS.iter().enumerate() {
        per_view.push(json!({
            "view_deg": angle_u16,
            "azimuth_deg": az,
            "elevation_deg": el,
            "min_body_purity_pct": view_purity[vi],
            "hard_gate_hits": view_gate_hits[vi],
        }));
    }

    // =========================================================================
    // METRICS
    // =========================================================================
    let metrics = json!({
        "schema": "louis-vision-v22-nn-rust/v1",
        "sim": {
            "seed": rs.seed,
            "strict_i2_max": STRICT_I2_MAX,
            "cells": rs.cells.iter().map(|c| json!({
                "cell_id": c.cell_id, "scenario_id": c.scenario_id,
                "score": c.score, "passed": c.passed, "detail": c.detail,
            })).collect::<Vec<_>>(),
            "i2_heterogeneity": rs.i2_heterogeneity,
            "i2_recomputed": i2_recomputed,
            "i2_gate_passes": heterogeneity_gate_passes(rs.i2_heterogeneity),
            "truth_reads_on_control_path": rs.truth_reads_on_control_path,
            "all_passed": rs.all_passed,
            "v2": {
                "schema_version": v2_report.schema_version,
                "split": v2_report.split,
                "seed": v2_report.seed,
                "forms_evaluated": v2_report.forms_evaluated,
                "scenarios_evaluated": v2_report.scenarios_evaluated,
                "selftest_axioms_passed": v2_report.selftest_axioms_passed,
                "sds_lines": v2_report.sds_lines,
                "sds_violations_total": v2_report.sds_violations_total,
                "bench_ok_count": v2_report.bench_ok_count,
                "passed": v2_report.passed,
                "core4_scenarios": core4.scenarios_evaluated,
                "core4_bench_ok": core4.bench_ok_count,
            },
            "matrix": {
                "scenario_ids": scenario_ids,
                "forms": form_rows,
                "cells_evaluated": cells_evaluated,
                "cells_passed": cells_passed,
            },
        },
        "xr": {
            "dancers": slots.len(),
            "views": HARING_VIEWS.len(),
            "beats": N_BEATS,
            "cells_total": slots.len() * HARING_VIEWS.len() * N_BEATS,
            "view_audits": per_view,
            "cells_audited": cells_audited,
            "cells_hard_gate_hits": cells_hard_gate,
            "min_purity_pct": min_purity,
            "max_outline_gap_px": max_gap,
            "min_ticks": min_ticks,
            "seq_render_ms": xr_seq_ms,
        },
        "total_ms": t_all.elapsed().as_secs_f64() * 1000.0,
    });
    std::fs::write(out_dir.join("rust_metrics.json"), serde_json::to_string_pretty(&metrics)?)?;

    println!(
        "V22_VERIFY_RUST_OK: {}",
        json!({
            "ok": true,
            "out_dir": out_dir.to_string_lossy(),
            "realspec_cells": rs.cells.len(),
            "i2": rs.i2_heterogeneity,
            "truth_reads": rs.truth_reads_on_control_path,
            "v2_scenarios": v2_report.scenarios_evaluated,
            "v2_bench_ok": v2_report.bench_ok_count,
            "matrix_cells": cells_evaluated,
            "xr_cells": slots.len() * HARING_VIEWS.len() * N_BEATS,
            "png_count": std::fs::read_dir(&out_dir)?.count(),
        })
    );
    Ok(())
}
