//! `observation_only` ladder over many seeds; prints one JSON summary.
//!
//!   cargo run -p sandbox-game --example ladder_observer -- --from 1 --count 30 --budget 2000
//!
//! `--eyes structured|first-person`: first person sees only 3D camera frames with changing
//! light and noise, and acts on what the crosshair hits.
//! `--eyes live` adds hunting mobs and real time; `--budget` is then game ticks (0.1 s).
//! `--hills N` raises hills of up to N blocks; `--stereo` measures depth with SGBM.
//! `--told --slips 1 --think 1` plays with the odds of the learned reader's mistakes instead
//! of reading pictures (diagnosis, to try tactics quickly; never a score); 2 is twice as many.
//! `--mobs N` adds mobs up to N (a map has eight at most).
//! `--size N` uses an N x N world instead of the default terrain. Resources are capped,
//! so a larger world is sparser and harder to search.
//! LOCAL simulator result. It is NOT an official CUA-bench score.

use sandbox_game::observer::{run_ladder_live_with, run_ladder_with, Eyes, Tactics};
use sandbox_game::fps::Light;
use sandbox_game::GameState;
use sandbox_world::world::WorldConfig;
use sandbox_world::World;
use serde_json::json;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let value = |name: &str, default: u64| {
        args.iter().position(|a| a == name).map_or(default, |i| args[i + 1].parse().expect("a number"))
    };
    let size = value("--size", 0) as i32;
    let (from, count, budget) = (value("--from", 1), value("--count", 30), value("--budget", 2000));
    let eyes_name = args.iter().position(|a| a == "--eyes").map_or("structured", |i| args[i + 1].as_str()).to_string();
    let mut runs = Vec::new();
    let mut total = 0.0;
    for seed in from..from + count {
        let mut game = if size > 0 {
            GameState::new(seed, (size, size), (size as f32 / 2.0, size as f32 / 2.0))
        } else {
            let world = World::new(WorldConfig { seed, ..WorldConfig::default() }).expect("sandbox world");
            GameState::from_world(&world, seed)
        };
        let hills = value("--hills", 0) as i32;
        if hills > 0 {
            game.raise_hills(hills);
        }
        game.crowd(value("--mobs", 0) as usize);
        // On hills a view is a tenth of a second of pictures averaged: less noise.
        let noise = if hills > 0 { 8 } else { 20 };
        let eyes = match eyes_name.as_str() {
            "structured" => Eyes::Structured,
            "live" => Eyes::Structured, // replaced below: first person with a time limit
            "first-person" => Eyes::FirstPerson(Light { seed, min_level: 0.5, noise }),
            other => panic!("unknown --eyes {other}"),
        };
        let report = if eyes_name == "live" {
            let number = |name: &str, default: f32| {
                args.iter().position(|a| a == name).map_or(default, |i| args[i + 1].parse().expect("a number"))
            };
            let base = Tactics::default();
            let tactics = Tactics {
                retreat_below: number("--retreat-below", base.retreat_below),
                room: number("--room", base.room),
                rest_below: number("--rest-below", base.rest_below),
                partial_retreat: args.iter().any(|a| a == "--partial-retreat"),
                look_behind: args.iter().any(|a| a == "--look-behind"),
                focus: args.iter().any(|a| a == "--focus"),
                give_up: args.iter().any(|a| a == "--give-up"),
                stereo: args.iter().any(|a| a == "--stereo"),
                recall: args.iter().any(|a| a == "--recall"),
                natural_only: args.iter().any(|a| a == "--natural"),
                flee: args.iter().any(|a| a == "--flee"),
                persist: args.iter().any(|a| a == "--persist"),
                told: args.iter().any(|a| a == "--told"),
                told_mobs: args.iter().any(|a| a == "--told-mobs"),
                told_blocks: args.iter().any(|a| a == "--told-blocks"),
                think: value("--think", 0),
                track: args.iter().any(|a| a == "--track"),
                rove: args.iter().any(|a| a == "--rove"),
                wary: args.iter().any(|a| a == "--wary"),
                alert: args.iter().any(|a| a == "--alert"),
                in_view: args.iter().any(|a| a == "--in-view" || a == "--slips"),
                slips: number("--slips", 0.0),
                trace: args.iter().any(|a| a == "--trace"),
            };
            run_ladder_live_with(&mut game, budget, Light { seed, min_level: 0.5, noise }, tactics)
        } else {
            run_ladder_with(&mut game, budget as u32, eyes)
        };
        let score = game.milestones.score_pct;
        total += score;
        runs.push(json!({"seed": seed, "dims": game.dims, "score_pct": score, "rungs": game.milestones.reached_count, "tick": game.tick, "health": game.player.health,
                         "next": game.milestones.next.map(|m| m.id()), "agent": report}));
    }
    println!("{}", serde_json::to_string(&json!({
        "schema": "minecraft_like_observation_ladder_v1", "profile": "minecraft_like",
        "interface_mode": "observation_only", "eyes": eyes_name, "budget": budget, "size": size, "seeds": [from, from + count - 1],
        "score_pct_mean": total / count as f64, "official_leaderboard": false, "official_score": null, "runs": runs,
    })).unwrap());
}
