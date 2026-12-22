//! benchbridge_v1 JSONL adapter for louis-vision.
//!
//! Embedding commands use `GemmaEmbedder` when a model directory is supplied
//! (`BENCH_LOUIS_VISION_MODEL` or `PD_MODEL_DIR`).  Without a model directory
//! they use the explicit deterministic 768d test backend so the bridge remains
//! testable on a bare host.  The response always reports which backend ran.

use std::io::{self, BufRead, Write};
use std::path::Path;

use lv_core::gemma_embed::{
    select_perforated_document_text, EmbedIntent, GemmaEmbedder, GemmaPart, Role,
};
use lv_core::gemma_vision::RgbImage;
use sandbox_runtime::{NoiseCfg, Runtime, RuntimeConfig};
use serde_json::{json, Value};

const LEXICON: &str = include_str!("../../../data/world_lexicon.json");

fn arg_str(args: &Value, key: &str) -> Option<String> {
    args.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
}

fn role_from(args: &Value) -> Role {
    match arg_str(args, "role").as_deref() {
        Some("query") => Role::Query,
        Some("similarity") => Role::Similarity,
        Some("factcheck") | Some("fact_check") => Role::FactCheck,
        _ => Role::Document,
    }
}

fn load_embedder() -> Result<(GemmaEmbedder, String), (String, String)> {
    let model_dir = std::env::var("BENCH_LOUIS_VISION_MODEL")
        .ok()
        .or_else(|| std::env::var("PD_MODEL_DIR").ok());
    if let Some(dir) = model_dir {
        let path = Path::new(&dir);
        if !path.is_dir() {
            return Err((
                "not_ready".to_string(),
                format!("model directory does not exist: {dir}"),
            ));
        }
        let embedder = GemmaEmbedder::load(path).map_err(|error| {
            ("not_ready".to_string(), format!("failed to load GemmaEmbedder: {error}"))
        })?;
        return Ok((embedder, "gemma".to_string()));
    }
    Ok((
        GemmaEmbedder::deterministic_for_tests(0xC0FFEE),
        "deterministic_768".to_string(),
    ))
}

fn embed_text(embedder: &GemmaEmbedder, text: &str, role: Role) -> Result<(Vec<f32>, String), String> {
    let (vector, mode) = embedder
        .embed_parts_auto(&[GemmaPart::Text(text)], EmbedIntent::CanonicalShared, role)
        .map_err(|error| error.to_string())?;
    Ok((vector, format!("{mode:?}")))
}

fn embed_image(
    embedder: &GemmaEmbedder,
    path: &str,
    role: Role,
) -> Result<(Vec<f32>, String), String> {
    let rgb = image::open(path)
        .map_err(|error| format!("failed to open image {path}: {error}"))?
        .to_rgb8();
    let image = RgbImage::new(
        rgb.width() as usize,
        rgb.height() as usize,
        rgb.into_raw(),
    )
    .map_err(|error| error.to_string())?;
    let (vector, mode) = embedder
        .embed_parts_auto(&[GemmaPart::Image(&image)], EmbedIntent::LocalExplore, role)
        .map_err(|error| error.to_string())?;
    Ok((vector, format!("{mode:?}")))
}

fn l2_norm(vector: &[f32]) -> f32 {
    vector.iter().map(|value| value * value).sum::<f32>().sqrt()
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let denom = l2_norm(a) * l2_norm(b);
    if denom <= f32::EPSILON {
        0.0
    } else {
        dot / denom
    }
}

fn sandbox_step(args: &Value) -> Result<Value, (String, String)> {
    let seed = args.get("seed").and_then(|v| v.as_u64()).unwrap_or(20261222);
    let size = args.get("size").and_then(|v| v.as_u64()).unwrap_or(64) as usize;
    let profile = arg_str(args, "profile").unwrap_or_else(|| "minecraft_like".to_string());
    let ticks = args.get("ticks").and_then(|v| v.as_u64()).unwrap_or(0);
    let include_frame = args
        .get("include_frame")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);
    let actions = args
        .get("actions")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    let mut runtime = Runtime::new(
        RuntimeConfig {
            seed,
            noise: NoiseCfg::none(),
            ..RuntimeConfig::default()
        },
        LEXICON,
        None,
    )
    .map_err(|error| ("internal".to_string(), format!("runtime init: {error}")))?;
    runtime
        .api_call(
            "world_new",
            &json!({"seed": seed, "size": size, "profile": profile}),
        )
        .map_err(|error| ("internal".to_string(), error))?;
    for action in &actions {
        runtime
            .api_call("game_action", action)
            .map_err(|error| ("internal".to_string(), error))?;
    }
    if ticks > 0 {
        runtime
            .api_call("sim_step", &json!({"ticks": ticks}))
            .map_err(|error| ("internal".to_string(), error))?;
    }
    let snapshot = runtime
        .api_call("game_snapshot", &json!({}))
        .map_err(|error| ("internal".to_string(), error))?;
    let oracle = runtime
        .api_call("game_oracle_snapshot", &json!({}))
        .map_err(|error| ("internal".to_string(), error))?;
    let frame = if include_frame {
        Some(
            runtime
                .api_call("game_frame", &json!({}))
                .map_err(|error| ("internal".to_string(), error))?,
        )
    } else {
        None
    };
    Ok(json!({
        "seed": seed,
        "profile": profile,
        "actions_applied": actions.len(),
        "ticks": ticks,
        "snapshot": snapshot,
        "oracle": oracle,
        "frame": frame,
    }))
}

fn capabilities() -> Value {
    json!({
        "protocol": "benchbridge_v1",
        "project": "louis-vision",
        "commands": [
            {"cmd": "bench_capabilities", "status": "implemented"},
            {"cmd": "bench_embed_text", "status": "implemented"},
            {"cmd": "bench_embed_image", "status": "implemented"},
            {"cmd": "bench_embed_score", "status": "implemented"},
            {"cmd": "bench_perforate_text", "status": "implemented"},
            {"cmd": "bench_sandbox_step", "status": "implemented_probe"},
            {"cmd": "cmd_shutdown", "status": "implemented"}
        ],
        "model_env": ["BENCH_LOUIS_VISION_MODEL", "PD_MODEL_DIR"],
        "fallback": "deterministic_768 when no model directory is set"
    })
}

fn dispatch(cmd: &str, args: &Value) -> Result<Value, (String, String)> {
    match cmd {
        "bench_capabilities" => Ok(capabilities()),
        "bench_embed_text" => {
            let text = arg_str(args, "text")
                .ok_or_else(|| ("invalid_input".to_string(), "text is required".to_string()))?;
            let role = role_from(args);
            let (embedder, backend) = load_embedder()?;
            let (vector, mode) = embed_text(&embedder, &text, role)
                .map_err(|error| ("internal".to_string(), error))?;
            Ok(json!({
                "vector": vector,
                "dim": vector.len(),
                "l2_norm": l2_norm(&vector),
                "role": format!("{role:?}").to_lowercase(),
                "embed_mode": mode,
                "backend": backend,
            }))
        }
        "bench_embed_image" => {
            let path = arg_str(args, "path")
                .ok_or_else(|| ("invalid_input".to_string(), "path is required".to_string()))?;
            let role = role_from(args);
            let (embedder, backend) = load_embedder()?;
            let (vector, mode) = embed_image(&embedder, &path, role)
                .map_err(|error| ("internal".to_string(), error))?;
            Ok(json!({
                "vector": vector,
                "dim": vector.len(),
                "l2_norm": l2_norm(&vector),
                "role": format!("{role:?}").to_lowercase(),
                "embed_mode": mode,
                "backend": backend,
            }))
        }
        "bench_embed_score" => {
            let candidate = arg_str(args, "candidate").ok_or_else(|| {
                ("invalid_input".to_string(), "candidate is required".to_string())
            })?;
            let anchors = args.get("anchors").cloned().unwrap_or_else(|| json!({}));
            let (embedder, backend) = load_embedder()?;
            let (candidate_vec, mode) = embed_text(&embedder, &candidate, Role::Similarity)
                .map_err(|error| ("internal".to_string(), error))?;
            let mut best = 0.0f32;
            if let Some(vector) = anchors.get("vector").and_then(|v| v.as_array()) {
                let anchor: Vec<f32> = vector
                    .iter()
                    .filter_map(|value| value.as_f64())
                    .map(|value| value as f32)
                    .collect();
                best = cosine(&anchor, &candidate_vec);
            } else if let Some(text) = anchors.get("text").and_then(|v| v.as_str()) {
                let (anchor_vec, _) = embed_text(&embedder, text, Role::Similarity)
                    .map_err(|error| ("internal".to_string(), error))?;
                best = cosine(&anchor_vec, &candidate_vec);
            } else if let Some(texts) = anchors.get("texts").and_then(|v| v.as_array()) {
                for text in texts.iter().filter_map(|value| value.as_str()) {
                    let (anchor_vec, _) = embed_text(&embedder, text, Role::Similarity)
                        .map_err(|error| ("internal".to_string(), error))?;
                    best = best.max(cosine(&anchor_vec, &candidate_vec));
                }
            } else {
                return Err((
                    "invalid_input".to_string(),
                    "anchors must contain text, texts, or vector".to_string(),
                ));
            }
            Ok(json!({
                "score": best,
                "candidate": candidate,
                "embed_mode": mode,
                "backend": backend,
            }))
        }
        "bench_sandbox_step" => sandbox_step(args),
        "cmd_shutdown" => Ok(json!({"status": "shutdown"})),
        "bench_perforate_text" => {
            let text = arg_str(args, "text")
                .ok_or_else(|| ("invalid_input".to_string(), "text is required".to_string()))?;
            let max_ratio = args
                .get("max_ratio")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.65)
                .clamp(0.05, 1.0) as f32;
            let selected = select_perforated_document_text(&text, max_ratio);
            Ok(json!({
                "text": selected,
                "original_chars": text.chars().count(),
                "max_ratio": max_ratio,
            }))
        }
        other => Err((
            "unknown_command".to_string(),
            format!("unknown command: {other}"),
        )),
    }
}

fn main() {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let request: Value = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(error) => {
                let response = json!({
                    "id": Value::Null,
                    "ok": false,
                    "error": {"kind": "invalid_json", "message": error.to_string()}
                });
                println!("{response}");
                let _ = stdout.flush();
                continue;
            }
        };
        let id = request.get("id").cloned().unwrap_or(Value::Null);
        let cmd = request.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
        let args = request.get("args").cloned().unwrap_or_else(|| json!({}));
        let response = match dispatch(cmd, &args) {
            Ok(result) => json!({"id": id, "ok": true, "result": result}),
            Err((kind, message)) => {
                json!({"id": id, "ok": false, "error": {"kind": kind, "message": message}})
            }
        };
        println!("{response}");
        let _ = stdout.flush();
        if cmd == "cmd_shutdown" {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capabilities_are_available() {
        let caps = capabilities();
        assert_eq!(caps["project"], "louis-vision");
        assert!(caps["commands"].as_array().unwrap().len() >= 5);
    }

    #[test]
    fn deterministic_text_embedding_is_unit_norm() {
        let (embedder, backend) = load_embedder().unwrap();
        let (vector, _) = embed_text(&embedder, "hello benchmark", Role::Document).unwrap();
        assert_eq!(backend, "deterministic_768");
        assert_eq!(vector.len(), 768);
        assert!((l2_norm(&vector) - 1.0).abs() < 1e-4);
    }

    #[test]
    fn embed_score_handles_text_anchor() {
        let result = dispatch(
            "bench_embed_score",
            &json!({"anchors": {"text": "same"}, "candidate": "same"}),
        )
        .unwrap();
        assert!(result["score"].as_f64().unwrap() > 0.99);
    }

    #[test]
    fn perforation_preserves_short_text() {
        let result = dispatch(
            "bench_perforate_text",
            &json!({"text": "short text", "max_ratio": 0.65}),
        )
        .unwrap();
        assert_eq!(result["text"], "short text");
    }

    #[test]
    fn sandbox_probe_runs_minecraft_like() {
        let result = sandbox_step(&json!({"seed": 20261222, "size": 64, "ticks": 1})).unwrap();
        assert_eq!(result["profile"], "minecraft_like");
        assert_eq!(result["snapshot"]["profile"], "minecraft_like");
        assert!(result["oracle"].is_object());
    }
}
