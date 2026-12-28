//! One-second pieces of what a player of the `battleground` hears, with what really sounded:
//! `battle_sounds SEED PIECES VOICES OUT` writes `OUT.pcm` (32 kHz, 16 bit, left and right in turn) and `OUT.jsonl`.
//!
//! The player walks about and cannot die, so that near and far, own and foreign sounds mix as they do in a match.

use std::io::Write;

use sandbox_game::battleground::{Battle, BattleConfig, Repeat, SoundKind, StepInput, AUDIO_RATE};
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
        let config = if whole { BattleConfig { voices, ..BattleConfig::default() } } else { BattleConfig { size_m: rng.range_f32(90.0, 260.0), bots: 24, first_wait_s: 40.0, voices, ..BattleConfig::default() } };
        let mut game = Battle::new(seed * 10_007 + round, config);
        if whole {
            game.act(&[StepInput { repeat: Repeat(rng.below(300) + 1), ..Default::default() }]).expect("a lawful act");
            game.fighters[0].health = 100.0;
        }
        for _ in 0..40 {
            let keys: &[&str] = [&["w", "LeftShift"][..], &["w"], &[], &[], &["LeftControl", "w"]][rng.below(5) as usize];
            let begun = game.step * u64::from(AUDIO_RATE) / 30;
            let known = game.mixer.heard.len();
            let turn = if rng.below(2) == 0 { 0 } else { rng.below(120) as i32 - 60 };
            // Loading, pins and steps close by are rare in a match and matter most: some are put in.
            let me = (game.fighters[0].x, game.fighters[0].y, game.fighters[0].z);
            let put = |rng: &mut Rng, far: f32| { let (a, d) = (rng.range_f32(-3.14, 3.14), rng.range_f32(1.5, far)); [me.0 + a.sin() * d, me.1 + 1.0, me.2 + a.cos() * d] };
            match rng.below(12) {
                0 | 1 => { let (at, step) = (put(&mut rng, 21.0), game.step + 1 + u64::from(rng.below(20))); game.mixer.make(SoundKind::Reload, 1001, at, step); }
                2 | 3 => { let (at, step) = (put(&mut rng, 19.0), game.step + 1 + u64::from(rng.below(24))); game.mixer.make(SoundKind::Pin, 1002, at, step); }
                4 | 5 => {
                    let (at, first, every) = (put(&mut rng, 40.0), game.step + 1, 10 + u64::from(rng.below(4)));
                    let kind = if rng.below(3) > 0 { SoundKind::Run } else { SoundKind::Walk };
                    (0..3).for_each(|i| game.mixer.make(kind, 1003, at, first + i * every));
                }
                6 => { let (at, step) = (put(&mut rng, 120.0), game.step + 1 + u64::from(rng.below(20))); game.mixer.make(SoundKind::Blast, 1004, at, step); }
                // One round, or a few with a pause between, as people shoot and bots do not.
                7 | 8 | 9 => {
                    let (at, first, every) = (put(&mut rng, 150.0), game.step + 1 + u64::from(rng.below(16)), 3 + u64::from(rng.below(9)));
                    (0..1 + u64::from(rng.below(4))).for_each(|i| game.mixer.make(SoundKind::Shot, 1005, at, first + i * every));
                }
                _ => {}
            }
            // Several shoot at once, each with a rhythm of his own, and somebody walks: whoever hears one direction only is lost here.
            if rng.below(3) == 0 {
                for who in 0..2 + rng.below(3) as usize {
                    let (at, first) = (put(&mut rng, 130.0), game.step + 1 + u64::from(rng.below(18)));
                    let (rounds, every) = if rng.below(2) == 0 { (3 + rng.below(6), 3) } else { (1 + rng.below(3), 6 + rng.below(9)) };
                    (0..u64::from(rounds)).for_each(|i| game.mixer.make(SoundKind::Shot, 1010 + who, at, first + i * u64::from(every)));
                }
                for who in 0..rng.below(3) as usize {
                    let (at, first) = (put(&mut rng, 30.0), game.step + 1 + u64::from(rng.below(8)));
                    (0..3).for_each(|i| game.mixer.make(SoundKind::Run, 1020 + who, at, first + i * 11));
                }
            }
            let shown = game.act(&[StepInput { dx: turn, repeat: Repeat(30), ..StepInput::hold(keys, 1) }]).expect("a lawful act");
            if shown.over || written == pieces {
                break;
            }
            game.fighters[0].health = 100.0;
            sound.write_all(&shown.audio.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
            let heard: Vec<_> = game.mixer.heard[known..].iter().map(|h| serde_json::json!({"kind": h.kind, "own": h.own, "by": h.by, "at": h.sample as i64 - begun as i64, "bearing": h.bearing, "far": h.distance_m, "level": h.level, "wall": h.behind_wall})).collect();
            writeln!(told, "{}", serde_json::json!({"match": round, "turn": turn, "heard": heard}))?;
            written += 1;
        }
    }
    Ok(())
}
