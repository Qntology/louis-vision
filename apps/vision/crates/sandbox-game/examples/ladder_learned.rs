//! The live first-person ladder, read by EmbeddingGemma 2 (with `--head`: and the patch head
//! distilled from TIPSv2, which did not help; see `docs/research/ml-dense-head.md`).
//!
//!   cargo run --release -p sandbox-game --features rocm --example ladder_learned -- \
//!     --gemma DIR --head head.safetensors --reader reader.safetensors \
//!     --from 1001 --count 40 --size 48 --hills 3 --budget 6000 --think 2 --jobs 6 [--packs]
//!
//! `--think N`: tenths of a second between the last picture and the answer. Pictures are read
//! while the player turns to the next direction, so this is the time for one picture; measure
//! it with `--time` on the machine the claim is about.
//! Without `--head` the reader gets the tower's own patch vectors (it must have been trained
//! that way): this is how the distillation is told apart from everything else.
//! `--packs` draws every map with its own texture pack. `--mobs N` adds mobs up to N (a map
//! has eight at most).
//! LOCAL simulator result. It is NOT an official CUA-bench score.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use sandbox_game::fps::{render, Light, Pose};
use sandbox_game::learned_view::{LearnedView, LookReader};
use sandbox_game::observer::{run_ladder_live_reader, Tactics};
use sandbox_game::stereo_view::StereoColumn;
use sandbox_game::{GameFrame, GameState};
use sandbox_world::world::WorldConfig;
use sandbox_world::World;
use serde_json::json;

/// One model for all games; each look still pays its own thinking time.
struct Shared<'a> {
    view: &'a Mutex<LearnedView>,
    think: u64,
}

impl LookReader for Shared<'_> {
    fn read(&mut self, shots: &[(GameFrame, Pose)]) -> (Vec<StereoColumn>, u64) {
        let columns = self.view.lock().expect("reader").columns(shots).expect("reading a look");
        (columns, self.think)
    }
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let text = |name: &str| args.iter().position(|a| a == name).map(|i| args[i + 1].clone());
    let value = |name: &str, default: f64| text(name).map_or(default, |v| v.parse().expect("a number"));
    let flag = |name: &str| args.iter().any(|a| a == name);
    let device = lv_core::device::select_device()?;
    let path = |name: &str| std::path::PathBuf::from(text(name).unwrap_or_else(|| panic!("{name} is missing")));
    let mut view = LearnedView::load(&path("--gemma"), text("--head").map(std::path::PathBuf::from).as_deref(), &path("--reader"), &device)?;
    view.caution = value("--caution", 0.0) as f32;
    let (from, count, size) = (value("--from", 1.0) as u64, value("--count", 10.0) as u64, value("--size", 48.0) as i32);
    let (budget, hills, think) = (value("--budget", 6000.0) as u64, value("--hills", 0.0) as i32, value("--think", 3.0) as u64);
    // Read the looks written by `export_looks`: [looks, 19, 19, 2] kind and level, -1 hidden.
    if let Some(dir) = text("--check") {
        let dir = std::path::Path::new(&dir);
        let (frames, looks) = (std::fs::read(dir.join("frames.rgb"))?, std::fs::read(dir.join("looks.f32"))?);
        let mut out = Vec::new();
        for (four, at) in frames.chunks_exact(4 * 320 * 240 * 3).zip(looks.chunks_exact(16)) {
            let v = |i: usize| f32::from_le_bytes(at[i * 4..i * 4 + 4].try_into().expect("4 bytes"));
            let shots: Vec<_> = four.chunks_exact(320 * 240 * 3).enumerate().map(|(i, rgb)| {
                (GameFrame { width: 320, height: 240, rgb: rgb.to_vec() }, Pose { x: v(0), z: v(1), yaw: i as f32 * std::f32::consts::FRAC_PI_2, pitch: -0.45 })
            }).collect();
            let mut table = vec![-1i8; 19 * 19 * 2];
            for c in view.columns(&shots)? {
                let at = ((c.cell.1 - v(1).floor() as i32 + 9) * 19 + c.cell.0 - v(0).floor() as i32 + 9) as usize * 2;
                table[at] = match c.seen { None => 0, Some(sandbox_game::fps::Seen::Mob) => 100, Some(sandbox_game::fps::Seen::Block(b)) => 1 + b as i8 };
                table[at + 1] = c.level as i8;
            }
            out.extend(table.iter().map(|v| *v as u8));
        }
        std::fs::write(dir.join("learned.i8"), &out)?;
        println!("{} pictures, {:.0} ms each", view.pictures, view.total_ms / view.pictures.max(1) as f64);
        lv_core::device::rocm_exit_now_if_used(0);
        return Ok(());
    }
    if flag("--time") {
        let g = GameState::new(from, (size, size), (size as f32 / 2.0, size as f32 / 2.0));
        let pose = Pose { x: 24.5, z: 24.5, yaw: 0.0, pitch: -0.45 };
        let shots = vec![(render(&g, &pose, &Light { seed: 1, min_level: 0.5, noise: 8 }, 1), pose); 12];
        view.columns(&shots[..4])?;
        (view.pictures, view.total_ms) = (0, 0.0);
        view.columns(&shots)?;
        println!("{:.0} ms per picture on {}", view.total_ms / view.pictures as f64, lv_core::device::device_label(&device));
        lv_core::device::rocm_exit_now_if_used(0);
        return Ok(());
    }
    let (view, next, runs) = (Mutex::new(view), AtomicU64::new(from), Mutex::new(Vec::new()));
    std::thread::scope(|scope| {
        for _ in 0..value("--jobs", 6.0) as usize {
            scope.spawn(|| loop {
                let seed = next.fetch_add(1, Ordering::Relaxed);
                if seed >= from + count {
                    return;
                }
                let mut game = if size > 0 {
                    GameState::new(seed, (size, size), (size as f32 / 2.0, size as f32 / 2.0))
                } else {
                    // The usual terrain, as in `ladder_observer` without --size.
                    let world = World::new(WorldConfig { seed, ..WorldConfig::default() }).expect("sandbox world");
                    GameState::from_world(&world, seed)
                };
                if hills > 0 {
                    game.raise_hills(hills);
                }
                game.crowd(value("--mobs", 0.0) as usize);
                if flag("--packs") {
                    game.pack = 0x5041_434B_0000 + seed;
                }
                let light = Light { seed, min_level: 0.5, noise: if hills > 0 { 8 } else { 20 } };
                let tactics = Tactics { look_behind: flag("--look-behind"), natural_only: flag("--natural"), flee: flag("--flee"), persist: flag("--persist"), track: flag("--track"), rove: flag("--rove"), wary: flag("--wary"), alert: flag("--alert"), trace: flag("--trace"), ..Tactics::default() };
                let report = run_ladder_live_reader(&mut game, budget, light, tactics, &mut Shared { view: &view, think });
                let score = game.milestones.score_pct;
                eprintln!("seed {seed} score {score:.1} tick {} health {:.1}", game.tick, game.player.health);
                runs.lock().expect("runs").push((seed, score, json!({"seed": seed, "dims": game.dims, "score_pct": score, "rungs": game.milestones.reached_count, "tick": game.tick,
                    "health": game.player.health, "next": game.milestones.next.map(|m| m.id()), "agent": report})));
            });
        }
    });
    let mut runs = runs.into_inner().expect("runs");
    runs.sort_by_key(|r| r.0);
    let view = view.into_inner().expect("reader");
    println!("{}", json!({
        "schema": "minecraft_like_observation_ladder_v1", "profile": "minecraft_like", "interface_mode": "observation_only", "eyes": "learned", "budget": budget, "size": size,
        "hills": hills, "packs": flag("--packs"), "think_ticks": think, "seeds": [from, from + count - 1], "score_pct_mean": runs.iter().map(|r| r.1).sum::<f64>() / runs.len().max(1) as f64,
        "pictures": view.pictures, "ms_per_picture": view.total_ms / view.pictures.max(1) as f64, "official_leaderboard": false, "official_score": null,
        "runs": runs.into_iter().map(|r| r.2).collect::<Vec<_>>(),
    }));
    lv_core::device::rocm_exit_now_if_used(0);
    Ok(())
}
