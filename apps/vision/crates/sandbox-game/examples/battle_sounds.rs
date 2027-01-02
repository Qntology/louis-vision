//! One-second pieces of what a player of the `battleground` hears, with what really sounded:
//! `battle_sounds SEED PIECES VOICES OUT [field [raids]]` writes `OUT.pcm` (32 kHz, 16 bit, left and right in turn) and `OUT.jsonl`.
//!
//! `raids`: half of the pieces come from raids on all six maps, with their rooms, stairs and cellars.
//!
//! `field`: by the rules of the field, where steps sound after what one steps on; then half of what is put in are steps on every floor there is.
//!
//! The player walks about and cannot die, so that near and far, own and foreign sounds mix as they do in a match.

use std::io::Write;

use sandbox_game::battleground::{Battle, BattleConfig, Repeat, SoundKind, StepInput, AUDIO_RATE};
use sandbox_game::battleground::rooms::STOREY;
use sandbox_world::rng::Rng;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let number = |i: usize| args.get(i).and_then(|s| s.parse::<u64>().ok()).expect("SEED PIECES VOICES OUT");
    let (seed, pieces, voices, out) = (number(1), number(2), number(3) as u32, args.get(4).expect("OUT"));
    let field = args.get(5).is_some_and(|a| a == "field");
    let raids = args.get(6).is_some_and(|a| a == "raids");
    let rules = || if field { BattleConfig { size_m: 800.0, bots: 99, first_wait_s: 60.0, drones: false, like: false, ..BattleConfig::field() } } else { BattleConfig::default() };
    let mut sound = std::io::BufWriter::new(std::fs::File::create(format!("{out}.pcm"))?);
    let mut told = std::io::BufWriter::new(std::fs::File::create(format!("{out}.jsonl"))?);
    let mut rng = Rng::new(seed);
    let mut written = 0;
    let mut round = 0;
    while written < pieces {
        round += 1;
        // Two of three pieces come from the island matches are played on, where most shots are far away.
        let whole = rng.below(3) > 0;
        let config = if whole { BattleConfig { voices, ..rules() } } else { BattleConfig { size_m: rng.range_f32(90.0, 260.0), bots: 24, first_wait_s: 40.0, voices, ..rules() } };
        let config = if raids && round % 2 == 0 {
            BattleConfig { voices, ..BattleConfig::raid_on(sandbox_game::battleground::maps::Map::ALL[(round / 2 % 6) as usize], 0.0) }
        } else {
            config
        };
        let whole = whole || !config.mode.is_zone();
        let mut game = Battle::new(seed * 10_007 + round, config);
        if whole {
            game.act(&[StepInput { repeat: Repeat(rng.below(300) + 1), ..Default::default() }]).expect("a lawful act");
            game.fighters[0].health = 100.0;
        }
        for piece in 0..40 {
            // Two of five stretches are heard from inside a house, on either floor.
            if piece % 8 == 0 && rng.below(5) < 2 && !game.houses.is_empty() {
                let h = game.houses[rng.below(game.houses.len() as u32) as usize].clone();
                let at = (rng.range_f32(h.lo[0] + 0.8, h.hi[0] - 0.8), rng.range_f32(h.lo[1] + 0.8, h.hi[1] - 0.8));
                let up = if h.storeys > 1 && rng.below(2) == 0 { STOREY } else { 0.0 };
                let f = &mut game.fighters[0];
                (f.x, f.y, f.z, f.swims) = (at.0, h.floor + up, at.1, false);
            }
            let keys: &[&str] = [&["w", "LeftShift"][..], &["w"], &[], &[], &["LeftControl", "w"]][rng.below(5) as usize];
            let begun = game.step * u64::from(AUDIO_RATE) / 30;
            let known = game.mixer.heard.len();
            let turn = if rng.below(2) == 0 { 0 } else { rng.below(120) as i32 - 60 };
            // Loading, pins and steps close by are rare in a match and matter most: some are put in.
            let me = (game.fighters[0].x, game.fighters[0].y, game.fighters[0].z);
            // On what lies there: the ground, or one of the floors of a house.
            let houses = game.houses.clone();
            let ground = |x: f32, z: f32, rng: &mut Rng| houses.iter().find(|h| x > h.lo[0] && x < h.hi[0] && z > h.lo[1] && z < h.hi[1]).map(|h| h.floor + if h.storeys > 1 && rng.below(2) == 0 { STOREY } else { 0.0 });
            let land = std::sync::Arc::clone(&game.land);
            let put = |rng: &mut Rng, far: f32| {
                let (a, d) = (rng.range_f32(-3.14, 3.14), rng.range_f32(1.5, far));
                let (x, z) = (me.0 + a.sin() * d, me.2 + a.cos() * d);
                let on = ground(x, z, rng).unwrap_or_else(|| land.surface(x, z));
                [x, on + 0.1, z]
            };
            let held = |at: [f32; 3]| [at[0], at[1] + 1.2, at[2]];
            // Somebody new every time, so that no voice belongs to a place in this list.
            let who_ever = 1000 + rng.below(90_000) as usize * 100;
            match rng.below(12) {
                0 | 1 => { let (at, step) = (put(&mut rng, 21.0), game.step + 1 + u64::from(rng.below(20))); game.make_sound(SoundKind::Reload, who_ever + 1, held(at), step); }
                2 | 3 => { let (at, step) = (put(&mut rng, 19.0), game.step + 1 + u64::from(rng.below(24))); game.make_sound(SoundKind::Pin, who_ever + 2, held(at), step); }
                4 | 5 => {
                    let (at, first, every) = (put(&mut rng, 40.0), game.step + 1, 10 + u64::from(rng.below(4)));
                    let kind = if rng.below(3) > 0 { SoundKind::Run } else { SoundKind::Walk };
                    (0..3).for_each(|i| game.make_sound(kind, who_ever + 3, at, first + i * every));
                }
                6 => { let (at, step) = (put(&mut rng, 120.0), game.step + 1 + u64::from(rng.below(20))); game.make_sound(SoundKind::Blast, who_ever + 4, at, step); }
                // One round, or a few with a pause between, as people shoot and bots do not.
                7 | 8 | 9 => {
                    let (at, first, every) = (put(&mut rng, 150.0), game.step + 1 + u64::from(rng.below(16)), 3 + u64::from(rng.below(9)));
                    (0..1 + u64::from(rng.below(4))).for_each(|i| game.make_sound(SoundKind::Shot, who_ever + 5, held(at), first + i * every));
                }
                _ => {}
            }
            // Somebody calls or answers, and wire rattles.
            if field && rng.below(4) == 0 {
                let kind = [SoundKind::Call, SoundKind::Answer, SoundKind::Wire][rng.below(3) as usize];
                let (at, step) = (put(&mut rng, 45.0), game.step + 1 + u64::from(rng.below(18)));
                game.make_sound(kind, who_ever + 7, if kind == SoundKind::Wire { at } else { [at[0], at[1] + 1.5, at[2]] }, step);
            }
            if field && rng.below(2) == 0 {
                use sandbox_game::battleground::Floor::{Asphalt, Concrete, Grass, Gravel, Leaves, Mud, Puddle, Sand, Soil, Steel, Tile, Wood};
                let floor = [Soil, Wood, Steel, Concrete, Tile, Asphalt, Grass, Leaves, Gravel, Sand, Mud, Puddle][rng.below(12) as usize];
                let (at, first, every) = (put(&mut rng, 46.0 * floor.carries().sqrt()), game.step + 1 + u64::from(rng.below(6)), 9 + u64::from(rng.below(5)));
                let kind = if rng.below(3) > 0 { SoundKind::Run } else { SoundKind::Walk };
                (0..3).for_each(|i| game.mixer.make_with(kind, who_ever + 40, at, first + i * every, 0, floor));
            }
            // Several shoot at once, each with a rhythm of his own, and somebody walks: whoever hears one direction only is lost here.
            if rng.below(3) == 0 {
                for who in 0..2 + rng.below(3) as usize {
                    let (at, first) = (put(&mut rng, 130.0), game.step + 1 + u64::from(rng.below(18)));
                    let (rounds, every) = if rng.below(2) == 0 { (3 + rng.below(6), 3) } else { (1 + rng.below(3), 6 + rng.below(9)) };
                    (0..u64::from(rounds)).for_each(|i| game.make_sound(SoundKind::Shot, who_ever + 10 + who, held(at), first + i * u64::from(every)));
                }
                for who in 0..rng.below(3) as usize {
                    let (at, first) = (put(&mut rng, 30.0), game.step + 1 + u64::from(rng.below(8)));
                    (0..3).for_each(|i| game.make_sound(SoundKind::Run, who_ever + 20 + who, at, first + i * 11));
                }
            }
            let (_, audio, over) = game.act_unseen(&[StepInput { dx: turn, repeat: Repeat(30), ..StepInput::hold(keys, 1) }]).expect("a lawful act");
            if over || written == pieces {
                break;
            }
            game.fighters[0].health = 100.0;
            sound.write_all(&audio.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
            let heard: Vec<_> = game.mixer.heard[known..].iter().map(|h| serde_json::json!({"kind": h.kind, "own": h.own, "by": h.by, "at": h.sample as i64 - begun as i64, "bearing": h.bearing, "seems": h.seems, "rises": h.rises, "up": h.up, "far": h.distance_m, "level": h.level, "wall": h.behind_wall, "floor": h.floor})).collect();
            let me = &game.fighters[0];
            let room = game.room_of([me.x, me.y + 0.2, me.z]).map(|r| r.1);
            writeln!(told, "{}", serde_json::json!({"room": room, "match": round, "turn": turn, "heard": heard}))?;
            written += 1;
        }
    }
    Ok(())
}
