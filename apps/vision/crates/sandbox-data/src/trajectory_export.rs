//! A robot's motion as a training episode: per sample the time, the observation it pairs with and the joint command
//! that makes the robot's servo follow the recorded motion, written as JSON lines in a format of this repository's own.
//!
//! **Latency.** A command reaches the joint after the link's delay Δ, and the servo then follows it by its own law. The
//! label that reproduces the motion inverts both: evaluate the target at t + Δ and undo the servo —
//! - a computed-torque servo (`sandbox_core::dynamics`: the reference's acceleration and velocity fed forward, PD on the
//!   error) follows its reference without lag, so the label is the target itself at t + Δ;
//! - a PD servo with no feedforward, critically damped at ω_n, follows q̈ = ω_n²(u − q) − 2ω_n q̇, so
//!   u = q + (2/ω_n)·q̇ + q̈/ω_n²;
//! - a first-order servo with time constant τ follows τ·q̇ + q = u, so u = q + τ·q̇ (the phase-lead label).
//!
//! **Augmentation.** One rigid transform (a turn about the vertical and a shift) applied on the left of the item's and
//! the wrists' poses keeps every wrist's pose in the item's frame; a time scale resamples the motion (its velocities by
//! 1/α, its accelerations by 1/α²: a faster copy must be checked against the actuators again).

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;

use anyhow::Result;
use sandbox_core::act::retarget::{Demo, Rigid};
use serde::{Deserialize, Serialize};

/// How the target robot's joint follows its command.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ServoModel {
    ComputedTorque { bandwidth_hz: f32 },
    Pd { bandwidth_hz: f32 },
    FirstOrder { tau_s: f32 },
}

/// The rule that turns the target motion into labels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum LeadRule {
    /// The target as it is (no delay, no servo inverse).
    None,
    /// q(t + Δ) + τ·q̇(t + Δ), whatever the servo.
    PhaseLead { tau_s: f32 },
    /// The inverse of the servo model at t + Δ.
    Exact(ServoModel),
}

/// q, q̇, q̈ of a sampled signal at time `t` (linear between samples, central differences, ends held).
fn at(q: &[f32], dt: f32, t: f32) -> (f32, f32, f32) {
    let n = q.len();
    if n == 0 {
        return (0.0, 0.0, 0.0);
    }
    let val = |k: i64| q[k.clamp(0, n as i64 - 1) as usize];
    let x = (t / dt).clamp(0.0, (n - 1) as f32);
    let k = x.floor() as i64;
    let u = x - k as f32;
    let lerp = |f: &dyn Fn(i64) -> f32| f(k) * (1.0 - u) + f(k + 1) * u;
    let v = lerp(&|i| val(i));
    let d = lerp(&|i| (val(i + 1) - val(i - 1)) / (2.0 * dt));
    let a = lerp(&|i| (val(i + 1) - 2.0 * val(i) + val(i - 1)) / (dt * dt));
    (v, d, a)
}

/// The label sequence of one joint's target `q` (sampled every `dt`), for a link delay `delay_s`.
pub fn latency_labels(q: &[f32], dt: f32, delay_s: f32, rule: LeadRule) -> Vec<f32> {
    (0..q.len())
        .map(|i| {
            let t = i as f32 * dt;
            match rule {
                LeadRule::None => q[i],
                LeadRule::PhaseLead { tau_s } => {
                    let (v, d, _) = at(q, dt, t + delay_s);
                    v + tau_s * d
                }
                LeadRule::Exact(ServoModel::ComputedTorque { .. }) => at(q, dt, t + delay_s).0,
                LeadRule::Exact(ServoModel::Pd { bandwidth_hz }) => {
                    let wn = std::f32::consts::TAU * bandwidth_hz;
                    let (v, d, a) = at(q, dt, t + delay_s);
                    v + 2.0 / wn * d + a / (wn * wn)
                }
                LeadRule::Exact(ServoModel::FirstOrder { tau_s }) => {
                    let (v, d, _) = at(q, dt, t + delay_s);
                    v + tau_s * d
                }
            }
        })
        .collect()
}

/// One joint of `servo` driven by the labels `u` (sampled every `dt`) through a link delay `delay_s`, from rest at `u[0]`;
/// the joint angle at each sample. A computed-torque servo feeds the delayed command's velocity and acceleration forward.
pub fn simulate_servo(u: &[f32], dt: f32, delay_s: f32, servo: ServoModel) -> Vec<f32> {
    let h = 1e-4f32;
    let steps = (dt / h).round().max(1.0) as usize;
    let (mut q, mut qd) = (u.first().copied().unwrap_or(0.0), 0.0f32);
    let mut out = Vec::with_capacity(u.len());
    for i in 0..u.len() {
        out.push(q);
        for s in 0..steps {
            let t = i as f32 * dt + s as f32 * h - delay_s;
            let (c, cd, cdd) = at(u, dt, t.max(0.0));
            let qdd = match servo {
                ServoModel::ComputedTorque { bandwidth_hz } => {
                    let wn = std::f32::consts::TAU * bandwidth_hz;
                    cdd + wn * wn * (c - q) + 2.0 * wn * (cd - qd)
                }
                ServoModel::Pd { bandwidth_hz } => {
                    let wn = std::f32::consts::TAU * bandwidth_hz;
                    wn * wn * (c - q) - 2.0 * wn * qd
                }
                ServoModel::FirstOrder { tau_s } => {
                    // τ·q̇ + q = c, integrated on the velocity directly.
                    qd = (c - q) / tau_s.max(1e-6);
                    0.0
                }
            };
            qd += qdd * h;
            q += qd * h;
        }
    }
    out
}

/// A rigid transform on the left of every pose and a time scale.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Augment {
    /// Turn about the vertical (the demonstration frame's z), rad.
    pub yaw_rad: f64,
    pub shift_m: [f64; 3],
    /// α > 1 plays the motion slower: the copy's sample k is the original at k/α.
    pub time_scale: f64,
}

impl Augment {
    pub fn transform(&self) -> Rigid {
        let (c, s) = (self.yaw_rad.cos(), self.yaw_rad.sin());
        Rigid { r: [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]], t: self.shift_m }
    }
}

/// `demo` moved by `aug`: every item and wrist pose left-multiplied by the transform, the frames resampled at the
/// same spacing on the scaled clock (the nearest earlier original frame's rotation, the translation interpolated).
/// The contacts are in the item's frame and do not change.
pub fn augment_demo(demo: &Demo, aug: &Augment) -> Demo {
    let tf = aug.transform();
    let n = demo.obj.len();
    let frames = ((n.max(1) - 1) as f64 * aug.time_scale.max(1e-6)).round() as usize + 1;
    let pick = |poses: &dyn Fn(usize) -> Option<Rigid>, k: usize| -> Option<Rigid> {
        let x = (k as f64 / aug.time_scale.max(1e-6)).min((n.max(1) - 1) as f64);
        let (i, u) = (x.floor() as usize, x - x.floor());
        let a = poses(i)?;
        let b = poses((i + 1).min(n - 1)).unwrap_or(a);
        Some(Rigid { r: a.r, t: [0, 1, 2].map(|j| a.t[j] * (1.0 - u) + b.t[j] * u) })
    };
    let obj = (0..frames).map(|k| tf.then(&pick(&|i| Some(demo.obj[i]), k).unwrap_or(Rigid::ID))).collect();
    let wrist = (0..frames).map(|k| [0, 1].map(|s| pick(&|i| demo.wrist[i][s], k).map(|w| tf.then(&w)))).collect();
    Demo { obj, wrist, ..demo.clone() }
}

/// One sample of an episode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlignedStep {
    pub t_s: f32,
    /// The observation this sample pairs with (a frame file, a keyframe id).
    pub obs: String,
    /// The command per joint (`AlignedEpisode::joints` order).
    pub action: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AlignedEpisode {
    pub task: String,
    pub embodiment: String,
    pub joints: Vec<String>,
    pub dt_s: f32,
    pub delay_s: f32,
    pub rule: LeadRule,
    pub steps: Vec<AlignedStep>,
}

impl AlignedEpisode {
    /// Pairs each observation with the labels of the joint targets `q[joint][sample]` under `rule`.
    pub fn build(task: &str, embodiment: &str, joints: Vec<String>, q: &[Vec<f32>], obs: &[String], dt_s: f32, delay_s: f32, rule: LeadRule) -> AlignedEpisode {
        let labels: Vec<Vec<f32>> = q.iter().map(|j| latency_labels(j, dt_s, delay_s, rule)).collect();
        let n = obs.len().min(labels.iter().map(Vec::len).min().unwrap_or(0));
        let steps = (0..n).map(|i| AlignedStep { t_s: i as f32 * dt_s, obs: obs[i].clone(), action: labels.iter().map(|l| l[i]).collect() }).collect();
        AlignedEpisode { task: task.into(), embodiment: embodiment.into(), joints, dt_s, delay_s, rule, steps }
    }

    /// A header line (everything but the steps), then one line per step.
    pub fn write_jsonl(&self, out: &mut dyn Write) -> Result<()> {
        let head = serde_json::json!({"task": self.task, "embodiment": self.embodiment, "joints": self.joints, "dt_s": self.dt_s, "delay_s": self.delay_s, "rule": self.rule, "steps": self.steps.len()});
        writeln!(out, "{head}")?;
        for s in &self.steps {
            writeln!(out, "{}", serde_json::to_string(s)?)?;
        }
        Ok(())
    }
}

/// `LeRobotDataset v3.0` sharded metadata schema (`meta/info.json`), replacing archived RLDS tooling.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LeRobotV3Meta {
    pub codebase_version: String,
    pub robot_type: String,
    pub fps: f32,
    pub data_path: String,
    pub video_path: String,
    pub delta_timestamps_s: BTreeMap<String, Vec<f32>>,
    pub features: BTreeMap<String, String>,
    pub total_episodes: usize,
    pub total_frames: usize,
}

/// Per-episode indexing record capturing acclimation duration, 4-trial protocol index, TCXO clock ppm, and hardware track.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LeRobotV3EpisodeRecord {
    pub episode_index: usize,
    pub task: String,
    pub disability_profile: String,
    pub adaptation_duration_min: f32,
    pub trial_index_1based: u32,
    pub clock_tcxo_ppm: f32,
    pub length_frames: usize,
    #[serde(default)]
    pub hardware_track: String,
    #[serde(default)]
    pub servo_model: String,
}

/// Croissant 1.1 + Responsible AI (RAI) descriptor for NeurIPS ED & public assistive benchmark releases.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CroissantRaiDescriptor {
    pub name: String,
    pub description: String,
    pub license: String,
    pub has_synthetic_data: bool,
    pub data_limitations: String,
    pub data_biases: String,
    pub data_use_cases: String,
    pub storage_tier_gb: (f64, f64),
}

pub fn build_lerobot_v3_info(
    episodes: &[(&AlignedEpisode, &LeRobotV3EpisodeRecord)],
    robot_type: &str,
) -> LeRobotV3Meta {
    let total_episodes = episodes.len();
    let total_frames: usize = episodes.iter().map(|(ep, rec)| ep.steps.len().max(rec.length_frames)).sum();
    let fps = episodes
        .first()
        .map(|(ep, _)| (1.0 / ep.dt_s.max(1e-4)).round())
        .unwrap_or(50.0);
    let mut delta_timestamps_s = BTreeMap::new();
    delta_timestamps_s.insert("observation.image".into(), vec![-0.2, -0.1, 0.0]);
    delta_timestamps_s.insert("observation.state".into(), vec![-0.1, -0.05, 0.0]);
    let mut features = BTreeMap::new();
    features.insert("observation.state".into(), "float32[joints]".into());
    features.insert("observation.depth_zstd16".into(), "uint16_zstd_sidecar".into());
    features.insert("action".into(), "float32[joints]".into());
    features.insert("adaptation_duration_min".into(), "float32".into());
    features.insert("trial_index_1based".into(), "uint32".into());
    features.insert("clock_tcxo_ppm".into(), "float32".into());
    LeRobotV3Meta {
        codebase_version: "v3.0".into(),
        robot_type: robot_type.into(),
        fps,
        data_path: "data/chunk-{chunk_index:03d}/file-{file_index:03d}.parquet".into(),
        video_path: "videos/{video_key}/chunk-{chunk_index:03d}/file-{file_index:03d}.mp4".into(),
        delta_timestamps_s,
        features,
        total_episodes,
        total_frames,
    }
}

/// Writes `meta/info.json`, `meta/episodes.jsonl`, and `croissant_rai.jsonld` under `dir`.
pub fn write_lerobot_v3_bundle(
    dir: &Path,
    info: &LeRobotV3Meta,
    records: &[LeRobotV3EpisodeRecord],
    croissant: &CroissantRaiDescriptor,
) -> Result<()> {
    let meta_dir = dir.join("meta");
    std::fs::create_dir_all(&meta_dir)?;
    std::fs::write(meta_dir.join("info.json"), serde_json::to_string_pretty(info)?)?;
    let mut ep_lines = String::new();
    for r in records {
        ep_lines.push_str(&serde_json::to_string(r)?);
        ep_lines.push('\n');
    }
    std::fs::write(meta_dir.join("episodes.jsonl"), ep_lines)?;
    let jsonld = serde_json::json!({
        "@context": {
            "@vocab": "https://schema.org/",
            "rai": "http://mlcommons.org/croissant/RAI/"
        },
        "@type": "Dataset",
        "conformsTo": [
            "http://mlcommons.org/croissant/1.1",
            "http://mlcommons.org/croissant/RAI/1.0"
        ],
        "name": croissant.name,
        "description": croissant.description,
        "license": croissant.license,
        "rai:hasSyntheticData": croissant.has_synthetic_data,
        "rai:dataLimitations": croissant.data_limitations,
        "rai:dataBiases": croissant.data_biases,
        "rai:dataUseCases": croissant.data_use_cases,
        "rai:storageTierGb": {
            "tier1_clean_tb": croissant.storage_tier_gb.0,
            "tier2_full_tb": croissant.storage_tier_gb.1
        }
    });
    std::fs::write(dir.join("croissant_rai.jsonld"), serde_json::to_string_pretty(&jsonld)?)?;
    Ok(())
}

/// 50 Hz dynamic waveform sample emitted by physical hardware logs or `sandbox_core::dynamics::simulate_for_track`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaveformLogSample {
    pub t_s: f32,
    pub v_grf_bw: f64,
    pub ap_grf_bw: f64,
    pub ml_grf_bw: f64,
    pub sagittal_moment_nm_kg: f64,
    pub foot_sliding_pct: f64,
    pub zmp_margin: f32,
    pub gmo_residual_nm: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaveformAxisScore {
    pub pearson_r: f64,
    pub nrmse_pct: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WaveformReplayAudit {
    pub v_grf: WaveformAxisScore,
    pub ap_grf: WaveformAxisScore,
    pub sagittal_moment: WaveformAxisScore,
    pub ml_grf: WaveformAxisScore,
    pub best_lag_frames: i32,
    pub sync_aligned: bool,
    pub passed: bool,
}

fn axis_score(real: &[f64], sim: &[f64]) -> Option<WaveformAxisScore> {
    if real.len() < 2 || real.len() != sim.len() || real.iter().chain(sim).any(|x| !x.is_finite()) {
        return None;
    }
    let n = real.len() as f64;
    let mr = real.iter().sum::<f64>() / n;
    let ms = sim.iter().sum::<f64>() / n;
    let (mut cov, mut vr, mut vs, mut mse) = (0.0, 0.0, 0.0, 0.0);
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (&r, &s) in real.iter().zip(sim.iter()) {
        let dr = r - mr;
        let ds = s - ms;
        cov += dr * ds;
        vr += dr * dr;
        vs += ds * ds;
        let e = r - s;
        mse += e * e;
        lo = lo.min(r);
        hi = hi.max(r);
    }
    let range = hi - lo;
    if vr <= 1e-18 || vs <= 1e-18 || range <= 1e-12 {
        return None;
    }
    Some(WaveformAxisScore {
        pearson_r: (cov / (vr.sqrt() * vs.sqrt())).clamp(-1.0, 1.0),
        nrmse_pct: 100.0 * (mse / n).sqrt() / range,
    })
}

fn shift_corr(a: &[f64], b: &[f64], lag: i32) -> Option<f64> {
    let n = a.len().min(b.len());
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for i in 0..n {
        let j = i as isize + lag as isize;
        if j >= 0 && (j as usize) < n {
            xs.push(a[i]);
            ys.push(b[j as usize]);
        }
    }
    axis_score(&xs, &ys).map(|s| s.pearson_r)
}

pub fn write_waveform_log_jsonl(out: &mut dyn Write, rows: &[WaveformLogSample]) -> Result<()> {
    for row in rows {
        writeln!(out, "{}", serde_json::to_string(row)?)?;
    }
    Ok(())
}

pub fn read_waveform_log_jsonl(text: &str) -> Result<Vec<WaveformLogSample>> {
    let mut rows = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if !t.is_empty() {
            rows.push(serde_json::from_str::<WaveformLogSample>(t)?);
        }
    }
    Ok(rows)
}

/// Audits a 50 Hz simulated vs hardware `WaveformLogSample` replay across all 4 axes and lag-0 Shift Test.
pub fn audit_waveform_replay(
    real: &[WaveformLogSample],
    sim: &[WaveformLogSample],
    max_lag: usize,
) -> Option<WaveformReplayAudit> {
    if real.len() < 4 || real.len() != sim.len() {
        return None;
    }
    let col = |rows: &[WaveformLogSample], f: fn(&WaveformLogSample) -> f64| -> Vec<f64> {
        rows.iter().map(f).collect()
    };
    let vr = col(real, |r| r.v_grf_bw);
    let vs = col(sim, |r| r.v_grf_bw);
    let v_grf = axis_score(&vr, &vs)?;
    let ap_grf = axis_score(&col(real, |r| r.ap_grf_bw), &col(sim, |r| r.ap_grf_bw))?;
    let sagittal_moment = axis_score(&col(real, |r| r.sagittal_moment_nm_kg), &col(sim, |r| r.sagittal_moment_nm_kg))?;
    let ml_grf = axis_score(&col(real, |r| r.ml_grf_bw), &col(sim, |r| r.ml_grf_bw))?;

    let c0 = shift_corr(&vr, &vs, 0)?;
    let (mut best_lag_frames, mut max_c) = (0i32, c0);
    let m = max_lag.min(16) as i32;
    for lag in -m..=m {
        if let Some(c) = shift_corr(&vr, &vs, lag) {
            if c > max_c + 1e-9 || (c > max_c && lag == 0) {
                max_c = c;
                best_lag_frames = lag;
            }
        }
    }
    let sync_aligned = best_lag_frames == 0;
    let slide_max = real
        .iter()
        .chain(sim.iter())
        .map(|s| s.foot_sliding_pct)
        .fold(0.0f64, f64::max);
    let primary_ok = |a: WaveformAxisScore| a.pearson_r >= 0.94 && a.nrmse_pct <= 8.0;
    let passed = primary_ok(v_grf)
        && primary_ok(ap_grf)
        && primary_ok(sagittal_moment)
        && (ml_grf.pearson_r >= 0.80 && ml_grf.nrmse_pct <= 15.0)
        && slide_max.is_finite()
        && slide_max < 10.0
        && sync_aligned;

    Some(WaveformReplayAudit {
        v_grf,
        ap_grf,
        sagittal_moment,
        ml_grf,
        best_lag_frames,
        sync_aligned,
        passed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sandbox_core::act::retarget::{object_relative, DemoContact};
    use sandbox_core::sim::ShapeKind;

    /// A minimum-jerk reach of 1 rad in 0.6 s, held 0.3 s, at 50 Hz.
    fn reach() -> Vec<f32> {
        (0..46)
            .map(|i| {
                let u = (i as f32 * 0.02 / 0.6).min(1.0);
                10.0 * u.powi(3) - 15.0 * u.powi(4) + 6.0 * u.powi(5)
            })
            .collect()
    }

    fn rms(a: &[f32], b: &[f32]) -> f32 {
        (a.iter().zip(b).map(|(x, y)| (x - y).powi(2)).sum::<f32>() / a.len() as f32).sqrt()
    }

    /// Tracking error of each servo under each label rule (printed with --nocapture): the phase-lead label is the exact
    /// inverse of a first-order servo only.
    #[test]
    fn the_phase_lead_label_fits_a_first_order_servo_and_not_the_engines() {
        let q = reach();
        let (dt, delay) = (0.02f32, 0.02f32);
        let servos = [ServoModel::ComputedTorque { bandwidth_hz: 4.0 }, ServoModel::Pd { bandwidth_hz: 4.0 }, ServoModel::FirstOrder { tau_s: 0.08 }];
        let mut table = Vec::new();
        for servo in servos {
            let err = |rule| rms(&simulate_servo(&latency_labels(&q, dt, delay, rule), dt, delay, servo), &q);
            let row = (err(LeadRule::None), err(LeadRule::PhaseLead { tau_s: 0.08 }), err(LeadRule::Exact(servo)));
            println!("{servo:?}: none {:.4} · phase lead τ=0.08 {:.4} · exact {:.4} rad", row.0, row.1, row.2);
            table.push(row);
        }
        let (ct, pd, fo) = (table[0], table[1], table[2]);
        assert!(fo.2 < 0.25 * fo.0 && (fo.1 - fo.2).abs() < 1e-3, "for a first-order servo the phase lead is the exact label: {fo:?}");
        assert!(pd.2 < pd.1 && pd.2 < 0.25 * pd.0, "a PD servo wants its second-order inverse: {pd:?}");
        assert!(ct.2 < ct.1, "the engine's computed-torque servo needs no lead, only the delay: {ct:?}");
    }

    #[test]
    fn an_augmented_demo_keeps_each_wrist_on_the_item_and_its_length_scales() {
        let obj: Vec<Rigid> = (0..10).map(|i| Rigid { r: Rigid::ID.r, t: [0.5, 0.0, 0.2 + 0.05 * i as f64] }).collect();
        let wrist: Vec<[Option<Rigid>; 2]> = obj.iter().map(|o| [Some(Rigid { r: Rigid::ID.r, t: [o.t[0] - 0.1, -0.15, o.t[2]] }), None]).collect();
        let demo = Demo { dt_s: 0.1, obj, wrist, contacts: [vec![DemoContact { finger: 0, point: [0.0; 3], force: [0.0, 1.0, 0.0] }], vec![]], size_m: [0.3, 0.2, 0.2], shape: ShapeKind::Box, mass_kg: 1.0, mu: 0.5, hand_k: 1.0 };
        let aug = Augment { yaw_rad: 0.7, shift_m: [0.3, -0.2, 0.0], time_scale: 1.5 };
        let out = augment_demo(&demo, &aug);
        assert_eq!(out.obj.len(), 15);
        for (o, w) in out.obj.iter().zip(&out.wrist) {
            let rel = object_relative(o, &w[0].unwrap());
            assert!((rel.t[0] + 0.1).abs() < 1e-9 && (rel.t[1] + 0.15).abs() < 1e-9 && rel.t[2].abs() < 1e-9, "{rel:?}");
            assert!(w[1].is_none());
        }
        // The episode file: a header and a line per step.
        let ep = AlignedEpisode::build("lift", "compact", vec!["shoulder".into()], &[reach()], &(0..46).map(|i| format!("kf{i}")).collect::<Vec<_>>(), 0.02, 0.02, LeadRule::Exact(ServoModel::ComputedTorque { bandwidth_hz: 4.0 }));
        let mut buf = Vec::new();
        ep.write_jsonl(&mut buf).unwrap();
        assert_eq!(String::from_utf8(buf).unwrap().lines().count(), 47);
    }

    #[test]
    fn lerobot_v3_and_croissant_rai_bundle_export_has_required_metadata() {
        let ep = AlignedEpisode::build(
            "stair_descent",
            "exosuit",
            vec!["knee_l".into()],
            &[reach()],
            &(0..46).map(|i| format!("kf{i}")).collect::<Vec<_>>(),
            0.02,
            0.02,
            LeadRule::None,
        );
        let rec = LeRobotV3EpisodeRecord {
            episode_index: 0,
            task: "stair_descent".into(),
            disability_profile: "D2".into(),
            adaptation_duration_min: 105.0,
            trial_index_1based: 2,
            clock_tcxo_ppm: 0.5,
            length_frames: 46,
            hardware_track: "high_end_waveform_fidelity".into(),
            servo_model: "computed_torque".into(),
        };
        let info = build_lerobot_v3_info(&[(&ep, &rec)], "biped_exo");
        assert_eq!(info.codebase_version, "v3.0");
        assert!(info.features.contains_key("adaptation_duration_min"));
        let desc = CroissantRaiDescriptor {
            name: "track_a_assistive_gait".into(),
            description: "synchronized assistive locomotion trajectories".into(),
            license: "Apache-2.0".into(),
            has_synthetic_data: true,
            data_limitations: "simulated perturbations and proxy contact".into(),
            data_biases: "single-center controlled track".into(),
            data_use_cases: "offline assistive gait controller validation".into(),
            storage_tier_gb: (719.2, 1820.0),
        };
        let tmp = std::env::temp_dir().join(format!("lv-lerobot-v3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        write_lerobot_v3_bundle(&tmp, &info, &[rec], &desc).unwrap();
        let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(tmp.join("meta/info.json")).unwrap()).unwrap();
        let rai: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(tmp.join("croissant_rai.jsonld")).unwrap()).unwrap();
        assert_eq!(meta["codebase_version"], "v3.0");
        assert_eq!(rai["rai:hasSyntheticData"], true);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
