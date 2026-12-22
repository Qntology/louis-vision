//! `minecraft_like` profile through the sandbox-runtime API.
//!
//! These tests are the runtime-level proof that the Sim Sandbox can opt into the
//! isolated game layer without touching the default profile:
//! * the default profile has no game state and its trajectory is unchanged;
//! * `world_new profile=minecraft_like` activates `game_snapshot` / `game_action` /
//!   `game_oracle_snapshot`;
//! * the full 13-rung ladder is reachable through those calls and smelting
//!   finishes on the `sim_step` clock;
//! * the oracle snapshot's hash verifies and the observation carries no oracle field.
//!
//! This is a LOCAL simulator result, not an official CUA-bench score.

use serde_json::json;

use sandbox_runtime::{NoiseCfg, Runtime, RuntimeConfig};

const LEXICON: &str = include_str!("../../../data/world_lexicon.json");

fn runtime(seed: u64) -> Runtime {
    Runtime::new(RuntimeConfig { seed, noise: NoiseCfg::none(), ..RuntimeConfig::default() }, LEXICON, None).expect("runtime")
}

#[test]
fn default_profile_has_no_game_state_and_the_game_api_is_opt_in() {
    let mut rt = runtime(7);
    assert!(rt.game().is_none(), "the default profile must not create a game state");
    assert!(rt.api_call("game_snapshot", &json!({})).is_err());
    assert!(rt.api_call("game_oracle_snapshot", &json!({})).is_err());
    assert!(rt.api_call("game_action", &json!({"type": "command", "command": "/give"})).is_err());

    let step = rt.api_call("sim_step", &json!({"ticks": 1})).unwrap();
    assert!(step["game"].is_null(), "default sim_step response keeps game=null: {}", step["game"]);
}

#[test]
fn world_new_profile_minecraft_like_activates_the_game_state() {
    let mut rt = runtime(7);
    rt.api_call("world_new", &json!({"seed": 20261222, "size": 64, "profile": "minecraft_like"})).unwrap();
    let obs = rt.api_call("game_snapshot", &json!({})).unwrap();
    assert_eq!(obs["profile"], "minecraft_like");
    assert_eq!(obs["view_radius"], 8);
    assert!(obs.get("milestones").is_none(), "observation must not expose the milestone oracle");
    assert!(obs.get("state_hash").is_none());

    // An invalid profile is rejected before any reset, and the current profile is kept.
    assert!(rt.api_call("world_new", &json!({"seed": 1, "size": 64, "profile": "nope"})).is_err());
    assert!(rt.game().is_some(), "a rejected profile switch must not destroy the game state");

    // Going back to default removes the game state again.
    rt.api_call("world_new", &json!({"seed": 7, "size": 64, "profile": "default"})).unwrap();
    assert!(rt.game().is_none());
    assert!(rt.api_call("game_snapshot", &json!({})).is_err());
}

#[test]
fn runtime_config_can_select_minecraft_like_directly() {
    let mut cfg = RuntimeConfig { seed: 7, noise: NoiseCfg::none(), ..RuntimeConfig::default() };
    cfg.profile = sandbox_game::GameProfile::MinecraftLike;
    let mut rt = Runtime::new(cfg, LEXICON, None).expect("runtime");
    assert!(rt.game().is_some());
    let obs = rt.api_call("game_snapshot", &json!({})).unwrap();
    assert_eq!(obs["profile"], "minecraft_like");
}

#[test]
fn minecraft_like_ladder_runs_through_game_action_and_sim_step() {
    let mut rt = runtime(7);
    rt.api_call("world_new", &json!({"seed": 20261222, "size": 64, "profile": "minecraft_like"})).unwrap();

    let ops = sandbox_game::baseline::supported_ladder_actions(rt.game().expect("game state")).expect("ladder plan");
    assert!(ops.len() > 20, "the ladder should need a meaningful action sequence: {}", ops.len());

    let mut waited = 0u64;
    let mut first_wait_seen = false;
    for op in &ops {
        match op {
            sandbox_game::LadderOp::Action { action } => {
                let value = serde_json::to_value(action).unwrap();
                let last = rt.api_call("game_action", &value).unwrap();
                assert_eq!(last["ok"], true);
                assert_eq!(last["observation"]["profile"], "minecraft_like");
            }
            sandbox_game::LadderOp::Wait { ticks } => {
                if !first_wait_seen {
                    // Before the first smelt finishes: seven rungs reached, iron ingot still pending.
                    let oracle = rt.api_call("game_oracle_snapshot", &json!({})).unwrap();
                    assert_eq!(oracle["milestones"]["reached_count"], 7, "{}", oracle["milestones"]);
                    assert_eq!(oracle["milestones"]["next"], "iron_ingot");
                    first_wait_seen = true;
                }
                // sim_step clamps one call to 200 ticks, so replay a wait in <= 200-tick chunks.
                let mut remaining = *ticks;
                while remaining > 0 {
                    let chunk = remaining.min(200);
                    let step = rt.api_call("sim_step", &json!({"ticks": chunk})).unwrap();
                    waited += chunk;
                    remaining -= chunk;
                    assert_eq!(step["game"]["profile"], "minecraft_like");
                    assert_eq!(rt.world().tick, waited);
                    assert_eq!(rt.game().unwrap().tick, waited, "the game clock follows the sim clock");
                }
            }
        }
    }
    assert_eq!(waited, 400, "100 ticks for the first ingot + 300 for the iron pickaxe ingots");

    let step = rt.api_call("sim_step", &json!({"ticks": 1})).unwrap();
    assert_eq!(step["game"]["milestones_reached"], 13, "{}", step["game"]);
    assert_eq!(step["game"]["ladder_len"], 13);
    assert_eq!(step["game"]["next"], serde_json::Value::Null);
    assert_eq!(rt.world().tick, 401);

    let oracle = rt.api_call("game_oracle_snapshot", &json!({})).unwrap();
    assert_eq!(oracle["milestones"]["reached_count"], 13);
    assert!((oracle["milestones"]["score_pct"].as_f64().unwrap() - 100.0).abs() < 1e-9);
    assert_eq!(oracle["entered_nether"], true);
    assert_eq!(oracle["mobs_slain"], 1);
    assert_eq!(oracle["inventory"].as_array().unwrap().iter().any(|s| s["item"] == "iron_ingot"), false);

    // The oracle hash is canonical and verifies after a serde round-trip.
    let snap: sandbox_game::GameOracleSnapshot = serde_json::from_value(oracle.clone()).unwrap();
    assert!(snap.verify_hash());
    assert_eq!(snap.state_hash.len(), 64);
    assert_eq!(snap.milestones.reached_count, 13);
    for rung in &snap.milestones.rungs {
        assert!(rung.supported && rung.reached, "rung {} must be reached", rung.id.id());
    }

    // The command probe was audited and rejected.
    assert!(snap.events.iter().any(|e| matches!(&e.event, sandbox_game::GameEvent::CommandUsed { allowed: false, .. })));
    assert!(snap.events.iter().any(|e| matches!(&e.event, sandbox_game::GameEvent::EnteredNether)));

    // And the agent-visible observation still has no oracle field.
    let obs = rt.api_call("game_snapshot", &json!({})).unwrap();
    assert!(obs.get("milestones").is_none());
    assert!(obs.get("events").is_none());
    assert_eq!(obs["tick"], 401);
    assert_eq!(obs["player"]["alive"], true);
}

#[test]
fn switching_profiles_back_and_forth_leaves_the_default_world_identical() {
    let mut a = runtime(7);
    let mut b = runtime(7);

    a.api_call("world_new", &json!({"seed": 7, "size": 64, "profile": "minecraft_like"})).unwrap();
    a.api_call("world_new", &json!({"seed": 7, "size": 64, "profile": "default"})).unwrap();
    b.api_call("world_new", &json!({"seed": 7, "size": 64})).unwrap();

    assert_eq!(a.world().snapshot(), b.world().snapshot(), "returning to default must reproduce the plain world");
    for _ in 0..60 {
        a.tick();
        b.tick();
    }
    assert_eq!(a.world().snapshot(), b.world().snapshot());
    assert_eq!(a.traj_digests(), b.traj_digests(), "default trajectory digests must stay bit-identical");
    assert!(a.game().is_none() && b.game().is_none());
}

#[test]
fn default_world_ticks_are_unchanged_when_minecraft_like_is_not_selected() {
    // Two plain default runtimes: the game extension must not add a tick to the default path.
    let mut a = runtime(11);
    let mut b = runtime(11);
    for _ in 0..80 {
        a.tick();
        b.tick();
    }
    assert_eq!(a.world().snapshot(), b.world().snapshot());
    assert_eq!(a.traj_digests(), b.traj_digests());
    assert!(!a.traj_digests().is_empty());
}

#[test]
fn game_frame_returns_a_top_down_rgb_frame_of_the_observation() {
    let mut rt = runtime(7);
    assert!(rt.api_call("game_frame", &json!({})).is_err(), "default profile has no game frame");
    rt.api_call("world_new", &json!({"seed": 20261222, "size": 64, "profile": "minecraft_like"})).unwrap();
    let frame = rt.api_call("game_frame", &json!({})).unwrap();
    assert_eq!(frame["format"], "rgb8");
    assert_eq!(frame["tile_px"], 8);
    assert_eq!(frame["width"], 17 * 8);
    assert_eq!(frame["height"], 17 * 8);
    let b64 = frame["rgb_base64"].as_str().unwrap();
    assert_eq!(b64.len(), (136 * 136 * 3 + 2) / 3 * 4);
}
