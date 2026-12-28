use std::sync::Arc;

use sandbox_core::{BodyPlan, SandboxConfig};
use sandbox_runtime::Runtime;
use serde_json::{json, Value};
use tauri::{Emitter, State};

use crate::state::{bank_dir, default_store_dir, tips_dir, ttm_dir, AppState};

type App<'a> = State<'a, Arc<AppState>>;

#[tauri::command]
pub async fn world_new(state: App<'_>, seed: u64, size: usize, config: Option<SandboxConfig>, base: Option<String>, body: Option<BodyPlan>, terrain: Option<String>, profile: Option<String>) -> Result<Value, String> {
    state.require_models()?;
    state.with_world(|rt| {
        if let Some(b) = body {
            rt.cfg.body = b;
        }
        if let Some(t) = terrain.as_deref().filter(|t| !t.is_empty()) {
            rt.cfg.terrain = sandbox_runtime::world_terrain_kind(t)?;
        }
        rt.api_world_new_profile(seed, size, config, base.as_deref(), profile.as_deref())
    })
}

const RUNS_WORLD: [&str; 2] = ["test_start", "test_step"];

#[tauri::command]
pub async fn rt_call(state: App<'_>, cmd: String, args: Option<Value>) -> Result<Value, String> {
    if RUNS_WORLD.contains(&cmd.as_str()) {
        state.require_models()?;
    }
    let a = args.unwrap_or(Value::Null);
    // Serve lock-free cached snapshots when fresh (Phase 5 – Part 2 · D5).
    if cmd == "rt_revs" {
        if let Ok(c) = state.read_cache.read() {
            if let Some(revs) = &c.revs {
                return Ok(revs.clone());
            }
        }
    } else if cmd == "sds_tree" && a.get("parent").and_then(Value::as_str).unwrap_or("").is_empty() {
        if let Ok(c) = state.read_cache.read() {
            if let Some((rev, val)) = &c.sds_tree_root {
                if a.get("if_rev").and_then(Value::as_u64) == Some(*rev) {
                    return Ok(json!({"unchanged": true, "rev": rev}));
                }
                return Ok(val.clone());
            }
        }
    } else if cmd == "ts_series" && a.get("key").is_none() {
        if let Ok(c) = state.read_cache.read() {
            if let Some((rev, val)) = &c.ts_series_list {
                if a.get("if_rev").and_then(Value::as_u64) == Some(*rev) {
                    return Ok(json!({"unchanged": true, "rev": rev}));
                }
                return Ok(val.clone());
            }
        }
    }
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        if cmd == "game_play" || cmd == "battle_play" || cmd == "battle_drill" || cmd == "battle_curve" {
            shared.show_game_eyes()?;
        }
        shared.with_world(|rt| {
            let out = rt.api_call(&cmd, &a);
            // The eye's camera count decides which models are needed: keep the app's copy in step with the runtime.
            shared.set_stereo(rt.stereo());
            shared.set_tactile_blind(rt.is_tactile_blind());
            if matches!(cmd.as_str(), "test_step" | "test_start" | "test_cancel" | "world_new" | "world_reset") {
                shared.refresh_read_cache(rt);
            }
            out
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn test_db_mirror(state: App<'_>, store_dir: Option<String>) -> Result<Value, String> {
    let (batch, stats) = state.with_world(|rt| {
        let db = rt.test_db_mut();
        Ok((db.take_mirror(), db.stats()))
    })?;
    let dir = store_dir.filter(|s| !s.trim().is_empty()).map(std::path::PathBuf::from).unwrap_or_else(default_store_dir);
    let store = sandbox_data::LanceStore::open(dir.to_str().ok_or("저장 경로가 UTF-8 이 아닙니다")?).await.map_err(|e| format!("{e:#}"))?;
    let counts = sandbox_data::test_tables::write_mirror(&store, &batch, &stats).await.map_err(|e| format!("{e:#}"))?;
    Ok(json!({"store_dir": dir.display().to_string(), "written": counts}))
}

#[tauri::command]
pub async fn tips_use(state: App<'_>, enabled: Option<bool>) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        if enabled == Some(false) {
            return shared.with_world(|rt| {
                rt.use_depth_stand_in();
                models_json(&shared, rt)
            });
        }
        let device = selected_device(&shared)?;
        let dir = tips_dir();
        shared.with_world(|rt| {
            rt.use_tips(&dir, &device).map_err(|e| format!("{e:#}"))?;
            models_json(&shared, rt)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn stereo_mode_use(state: App<'_>, enabled: Option<bool>) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        shared.with_world(|rt| {
            if enabled == Some(false) {
                rt.use_stereo_fast_tick();
            } else {
                rt.use_stereo_metric_grasp();
            }
            models_json(&shared, rt)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Backward-compatible internal forwarding alias for [`stereo_mode_use`].
#[tauri::command]
pub async fn sam_use(state: App<'_>, enabled: Option<bool>) -> Result<Value, String> {
    stereo_mode_use(state, enabled).await
}

#[tauri::command]
pub async fn sensory_mode_use(state: App<'_>, mode: String) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        let parsed = match mode.as_str() {
            "degraded_or_blind_tactile" | "blind" | "tactile" => {
                sandbox_runtime::RuntimeSensoryMode::DegradedOrBlindTactile
            }
            "full_multimodal" | "full" => sandbox_runtime::RuntimeSensoryMode::FullMultimodal,
            other => {
                return Err(format!(
                    "모르는 감각 모드 '{other}' (full_multimodal | degraded_or_blind_tactile)"
                ))
            }
        };
        shared.with_world(|rt| {
            rt.set_sensory_mode(parsed);
            shared.set_tactile_blind(rt.is_tactile_blind());
            models_json(&shared, rt)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// V-07: Direct Tauri link to `vision-sandbox::stage_render::FrameStepCycles` tiled CPU raycaster.
#[tauri::command]
pub async fn vision_stage_bake_adopted_cam(
    slice_idx: u32,
    adopted_cam_id: String,
    candidate_cams: Vec<String>,
    width: Option<u32>,
    height: Option<u32>,
    samples: Option<u32>,
) -> Result<Value, String> {
    let job = vision_sandbox::stage_render::CyclesBakeJob {
        slice_idx,
        adopted_cam_id,
        candidate_cams,
        width: width.unwrap_or(160).clamp(32, 640),
        height: height.unwrap_or(90).clamp(32, 360),
        tile_size: 32,
        samples: samples.unwrap_or(8).clamp(1, 32),
    };
    tauri::async_runtime::spawn_blocking(move || {
        let cycles = vision_sandbox::stage_render::FrameStepCycles::new();
        let (report, rgba) = cycles.bake_adopted_cam(&job);
        json!({
            "report": report,
            "rgba_bytes": rgba.len(),
        })
    })
    .await
    .map_err(|e| e.to_string())
}

/// V-07: Direct Tauri link to `vision-sandbox::validate_local_socket` (blocks public WAN IPs).
#[tauri::command]
pub fn vision_stage_validate_local_addr(addr: String) -> Result<bool, String> {
    let parsed: std::net::SocketAddr = addr.parse().map_err(|e| format!("invalid socket addr: {e}"))?;
    Ok(vision_sandbox::validate_local_socket(parsed, "Tauri show I/O").is_ok())
}

fn selected_device(state: &AppState) -> Result<candle_core::Device, String> {
    let (backend, ordinal) = state.selected();
    state.device().map_err(|e| format!("{}:{ordinal} 장치를 열 수 없습니다: {e:#}", backend.name()))
}

#[tauri::command]
pub async fn sim_step(app: tauri::AppHandle, state: App<'_>, ticks: u32, focus: Option<u32>) -> Result<Value, String> {
    state.require_models()?;
    let focus = focus.unwrap_or(1);
    let shared: Arc<AppState> = state.inner().clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        shared.with_world(|rt| {
            let out = rt.api_sim_step_focus(ticks, focus)?;
            shared.refresh_read_cache(rt);
            Ok(out)
        })
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Some(revs) = res.get("revs") {
        let _ = app.emit("rt-revs", revs);
    }
    Ok(res)
}

#[tauri::command]
pub async fn world_frame(state: App<'_>, width: u32, height: u32, quality: f32, view: Option<String>) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        shared.with_world(|rt| rt.api_world_frame(width, height, quality, view.as_deref().unwrap_or("agent")))
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn command_submit(state: App<'_>, text: String, record: Option<bool>) -> Result<Value, String> {
    state.require_models()?;
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        shared.with_world(|rt| {
            let out = rt.api_command_submit_rec(&text, record.unwrap_or(false))?;
            shared.refresh_read_cache(rt);
            Ok(out)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn quest_list(state: App<'_>) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || shared.with_world(|rt| rt.api_quest_list()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn perception_scan(state: App<'_>, top_k: usize) -> Result<Value, String> {
    state.require_models()?;
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        shared.with_world(|rt| {
            let out = rt.api_perception_scan(top_k)?;
            shared.refresh_read_cache(rt);
            Ok(out)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn body_status(state: App<'_>) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || shared.with_world(|rt| rt.api_body_status()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn sds_status(state: App<'_>) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || shared.with_world(|rt| rt.api_sds_status()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn ts_forecast(state: App<'_>, scope: String, axis: String) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || shared.with_world(|rt| rt.api_ts_forecast(&scope, &axis)))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn log_tail(state: App<'_>, after_seq: u64, limit: usize, category: Option<String>) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || shared.with_world(|rt| rt.api_log_tail(after_seq, limit, category.as_deref())))
        .await
        .map_err(|e| e.to_string())?
}

pub(crate) fn all_live(rt: &Runtime) -> bool {
    rt.stand_ins().is_empty()
}

pub(crate) fn models_json(state: &AppState, rt: &Runtime) -> Result<Value, String> {
    if state.models_ready() && !all_live(rt) {
        state.set_models_ready(false);
    }
    let mut v = rt.api_models_status()?;
    let (backend, ordinal) = state.selected();
    let gemma = crate::state::gemma_dir();
    let head = crate::state::dense_head_dir();
    let ttm = ttm_dir();
    v["device"] = json!({"backend": backend.name(), "ordinal": ordinal});
    v["gemma2_files"] = json!({"dir": gemma.display().to_string(), "present": gemma.join("model.safetensors").is_file()});
    v["dense_head_files"] = json!({"dir": head.display().to_string(), "present": head.join("gemma_dense_patch_head.safetensors").is_file()});
    v["siglip_files"] = json!({"dir": gemma.display().to_string(), "present": gemma.join("model.safetensors").is_file()});
    v["ttm_files"] = json!({"dir": ttm.display().to_string(), "present": ttm.join("config.json").is_file()});
    v["ttm_observe_only"] = json!(rt.gates_cfg().ttm_observe_only);
    let tips = tips_dir();
    v["tips_files"] = json!({"dir": tips.display().to_string(), "present": tips.join("model.safetensors").is_file()});
    v["stereo_tier"] = json!(rt.stereo_tier_name());
    let s = state.startup();
    v["startup"] = json!({"backend": s.backend.name(), "ordinal": s.ordinal, "reason": s.reason});
    v["sensory_mode"] = json!(rt.sensory_mode);
    v["ready"] = json!(state.models_ready() || state.is_tactile_blind());
    Ok(v)
}

#[tauri::command]
pub async fn models_status(state: App<'_>) -> Result<Value, String> {
    state.with_world(|rt| models_json(&state, rt))
}

#[tauri::command]
pub async fn recognizer_use(state: App<'_>, mode: String) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        match mode.as_str() {
            "embedding" => {
                let engine = shared.gemma_engine().map_err(|e| format!("EmbeddingGemma-2 를 불러오지 못했습니다 ({}): {e:#}", crate::state::gemma_dir().display()))?;
                shared.with_world(|rt| {
                    rt.use_gemma2(
                        Arc::clone(&engine.embedder),
                        Arc::clone(&engine.head),
                        &engine.device_label,
                        Some(&bank_dir()),
                    )
                    .map_err(|e| format!("{e:#}"))?;
                    models_json(&shared, rt)
                })
            }
            "oracle" => shared.with_world(|rt| {
                rt.use_oracle();
                models_json(&shared, rt)
            }),
            other => Err(format!("모르는 인식기 {other}: embedding 또는 oracle")),
        }
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn ttm_use(state: App<'_>, enabled: bool) -> Result<Value, String> {
    let shared: Arc<AppState> = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || -> Result<Value, String> {
        if !enabled {
            return shared.with_world(|rt| {
                rt.attach_ttm(None);
                models_json(&shared, rt)
            });
        }
        let device = selected_device(&shared)?;
        let dir = ttm_dir();
        shared.with_world(|rt| {
            rt.load_ttm(&dir, &device).map_err(|e| format!("{e:#}"))?;
            models_json(&shared, rt)
        })
    })
    .await
    .map_err(|e| e.to_string())?
}
