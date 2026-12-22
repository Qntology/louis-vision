//! Local `minecraft_like` ladder baseline.
//!
//! Usage (from apps/vision):
//!   cargo run --offline -p sandbox-game --example ladder_baseline -- --seed 20261222 --out report.json
//!
//! Builds the `minecraft_like` state over a real sandbox-world terrain, runs the
//! `api_assisted` scripted baseline for all 13 rungs and prints a JSON
//! report. This is a LOCAL simulator result. It is NOT an official CUA-bench score
//! and never claims one.

use std::collections::BTreeMap;

use sandbox_game::baseline::run_supported_ladder;
use sandbox_game::{GameEvent, GameState};
use sandbox_world::world::WorldConfig;
use sandbox_world::World;
use serde_json::json;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut seed: u64 = 20261222;
    let mut out: Option<String> = None;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" => {
                seed = args.get(i + 1).and_then(|s| s.parse().ok()).expect("--seed <u64>");
                i += 1;
            }
            "--out" => {
                out = args.get(i + 1).cloned();
                i += 1;
            }
            other => panic!("unknown argument: {other}"),
        }
        i += 1;
    }

    let world = World::new(WorldConfig { seed, ..WorldConfig::default() }).expect("sandbox world");
    let mut state = GameState::from_world(&world, seed);
    let initial_hash = state.oracle_snapshot().state_hash;
    let initial_blocks = state.blocks.len();

    let report = run_supported_ladder(&mut state).expect("supported ladder");
    let oracle = state.oracle_snapshot();

    let mut event_counts: BTreeMap<String, u32> = BTreeMap::new();
    for record in &oracle.events {
        let key = match &record.event {
            GameEvent::PlayerMoved { .. } => "player_moved",
            GameEvent::BlockBroken { .. } => "block_broken",
            GameEvent::BlockPlaced { .. } => "block_placed",
            GameEvent::ItemCrafted { .. } => "item_crafted",
            GameEvent::SmeltStarted { .. } => "smelt_started",
            GameEvent::ItemSmelted { .. } => "item_smelted",
            GameEvent::ItemEquipped { .. } => "item_equipped",
            GameEvent::ToolBroken { .. } => "tool_broken",
            GameEvent::PlayerDied { .. } => "player_died",
            GameEvent::PlayerRespawned { .. } => "player_respawned",
            GameEvent::MilestoneReached { .. } => "milestone_reached",
            GameEvent::CommandUsed { .. } => "command_used",
            GameEvent::GameModeChangeRequested { .. } => "game_mode_change_requested",
            GameEvent::MobHit { .. } => "mob_hit",
            GameEvent::MobSlain { .. } => "mob_slain",
            GameEvent::PortalIgnited { .. } => "portal_ignited",
            GameEvent::EnteredNether => "entered_nether",
        };
        *event_counts.entry(key.to_string()).or_insert(0) += 1;
    }

    let rungs: Vec<serde_json::Value> = oracle
        .milestones
        .rungs
        .iter()
        .map(|r| {
            json!({
                "index": r.index,
                "id": r.id.id(),
                "label": r.label,
                "supported": r.supported,
                "reached": r.reached,
                "reached_tick": r.reached_tick,
            })
        })
        .collect();

    let report_json = json!({
        "schema": "minecraft_like_local_baseline_v1",
        "profile": "minecraft_like",
        "interface_mode": "api_assisted",
        "seed": seed,
        "world": {"cells": world.terrain.w, "block_dims": state.dims, "blocks_generated": initial_blocks},
        "initial_state_hash": initial_hash,
        "state_hash": report.state_hash,
        "actions": report.actions,
        "tick": report.tick,
        "events": oracle.events.len(),
        "event_counts": event_counts,
        "audit_command_probe": report.rejected,
        "milestones_reached": report.milestones.reached_count,
        "ladder_len": report.milestones.ladder_len,
        "supported_rungs": report.milestones.supported_count,
        "score_pct": report.milestones.score_pct,
        "next": report.milestones.next.map(|m| m.id()),
        "rungs": rungs,
        "inventory": oracle.inventory,
        "official_leaderboard": false,
        "official_score": null,
        "note": "local sandbox-game minecraft_like simulator baseline; NOT an official CUA-bench Game score",
    });

    let text = serde_json::to_string_pretty(&report_json).unwrap();
    if let Some(path) = out {
        std::fs::write(&path, &text).expect("write report");
        eprintln!("wrote {path}");
    }
    println!("{text}");
}
