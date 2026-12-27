//! One-second pieces of what a player of the `battleground` hears, with what really sounded:
//! `battle_sounds SEED PIECES VOICES OUT` writes `OUT.pcm` (32 kHz, 16 bit, left and right in turn) and `OUT.jsonl`.
//!
//! The player walks about and cannot die, so that near and far, own and foreign sounds mix as they do in a match.

use std::io::Write;

use sandbox_game::battleground::{Battle, BattleConfig, Repeat, StepInput, AUDIO_RATE};
use sandbox_world::rng::Rng;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let number = |i: usize| args.get(i).and_then(|s| s.parse::<u64>().ok()).expect("SEED PIECES VOICES OUT");
    let (seed, pieces, voices, out) = (number(1), number(2), number(3) as u32, args.get(4).expect("OUT"));
    let mut sound = std::io::BufWriter::new(std::fs::File::create(format!("{out}.pcm"))?);
    let mut told = std::io::BufWriter::new(std::fs::File::create(format!("{out}.jsonl"))?);
    let mut rng = Rng::new(seed);
    let mut written = 0;
    let mut round = 0;
    while written < pieces {
        round += 1;
        // Two of three pieces come from the island matches are played on, where most shots are far away.
        let whole = rng.below(3) > 0;
        let config = if whole { BattleConfig { voices, ..BattleConfig::default() } } else { BattleConfig { size_m: rng.range_f32(90.0, 260.0), bots: 24, first_wait_s: 40.0, voices } };
        let mut game = Battle::new(seed * 10_007 + round, config);
        if whole {
            game.act(&[StepInput { repeat: Repeat(rng.below(300) + 1), ..Default::default() }]).expect("a lawful act");
            game.fighters[0].health = 100.0;
        }
        for _ in 0..40 {
            let keys: &[&str] = [&["w", "LeftShift"][..], &["w"], &[], &[], &["LeftControl", "w"]][rng.below(5) as usize];
            let begun = game.step * u64::from(AUDIO_RATE) / 30;
            let known = game.mixer.heard.len();
            let turn = rng.below(120) as i32 - 60;
            let shown = game.act(&[StepInput { dx: turn, repeat: Repeat(30), ..StepInput::hold(keys, 1) }]).expect("a lawful act");
            if shown.over || written == pieces {
                break;
            }
            game.fighters[0].health = 100.0;
            sound.write_all(&shown.audio.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
            let heard: Vec<_> = game.mixer.heard[known..].iter().map(|h| serde_json::json!({"kind": h.kind, "own": h.own, "at": h.sample as i64 - begun as i64, "bearing": h.bearing, "far": h.distance_m, "level": h.level, "wall": h.behind_wall})).collect();
            writeln!(told, "{}", serde_json::json!({"match": round, "turn": turn, "heard": heard}))?;
            written += 1;
        }
    }
    Ok(())
}
