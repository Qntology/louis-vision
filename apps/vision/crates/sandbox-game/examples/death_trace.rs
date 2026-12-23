//! Debug aid: replay one live run and print the event log around the player's death.
//!   cargo run --release -p sandbox-game --example death_trace -- SEED [SIZE] [HILLS] [stereo|told]   (THINK=n: ticks per reading with told; FLAGS="track rove in-view")

use sandbox_game::fps::Light;
use sandbox_game::observer::{run_ladder_live_with, Tactics};
use sandbox_game::{GameEvent, GameState};
use sandbox_world::{world::WorldConfig, World};

fn main() {
    let seed: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).expect("a seed");
    let size: i32 = std::env::args().nth(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let world = World::new(WorldConfig { seed, ..WorldConfig::default() }).expect("sandbox world");
    let mut game = if size > 0 {
        GameState::new(seed, (size, size), (size as f32 / 2.0, size as f32 / 2.0))
    } else {
        GameState::from_world(&world, seed)
    };
    let hills: i32 = std::env::args().nth(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    if hills > 0 {
        game.raise_hills(hills);
    }
    let flags = std::env::var("FLAGS").unwrap_or_default();
    let flag = |name: &str| flags.split_whitespace().any(|f| f == name);
    let tactics = Tactics { stereo: std::env::args().nth(4).is_some_and(|a| a == "stereo"), told: std::env::args().nth(4).is_some_and(|a| a == "told"), look_behind: hills > 0, natural_only: hills > 0, persist: true, track: flag("track"), rove: flag("rove"), in_view: flag("in-view"), think: std::env::var("THINK").ok().and_then(|v| v.parse().ok()).unwrap_or(0), ..Tactics::default() };
    println!("seed {seed} spawn {:?} mobs {:?}", game.spawn, game.mobs.iter().map(|m| (m.x, m.z)).collect::<Vec<_>>());
    let report = run_ladder_live_with(&mut game, 6000, Light { seed, min_level: 0.5, noise: if hills > 0 { 8 } else { 20 } }, tactics);
    for record in &game.events {
        let line = match &record.event {
            GameEvent::PlayerMoved { x, z } => format!("move ({x:.1},{z:.1})"),
            GameEvent::MobHit { id, hp_left, .. } => format!("hit mob {id}, {hp_left} left"),
            GameEvent::BlockBroken { .. } => "mine".into(),
            GameEvent::MilestoneReached { id, .. } => format!("RUNG {}", id.id()),
            GameEvent::PlayerDied { .. } => "DIED".into(),
            GameEvent::MobSlain { id, .. } => format!("slain {id}"),
            GameEvent::BlockPlaced { .. } => "place".into(),
            GameEvent::ItemCrafted { recipe, .. } => format!("craft {recipe}"),
            _ => continue,
        };
        println!("t{:<5} {line}", record.tick);
    }
    println!("{report:?} mobs now {:?} player ({:.1},{:.1})", game.mobs.iter().map(|m| (m.x, m.z, m.hp)).collect::<Vec<_>>(), game.player.x, game.player.z);
}
