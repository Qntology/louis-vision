//! What several ways of hearing make of the same matches: `battle_hears FIRST_SEED MATCHES LEVEL`. The player is told everything, so every
//! way hears the same sounds with the same turns of the head. For each kind: is what it believes in one of those who were there, the
//! same place mirrored front to back, or nobody; and of all who were there, how many does it know of?

use sandbox_game::battleground::ears::Ears;
use sandbox_game::battleground::hearing::{held, Noise, NoiseKind, SoundMap, TONES};
use sandbox_game::battleground::onsets::Onsets;
use sandbox_game::battleground::senses::{kind_of, Numb, SHOTS_M};
use sandbox_game::battleground::survivor::{Survivor, Told};
use sandbox_game::battleground::{Battle, BattleConfig, Level, AUDIO_RATE};

fn between(a: f32, b: f32) -> f32 {
    (b - a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let level = Level::from_id(&args[3]).expect("a level");
    let (ears, onsets) = (Ears::own()?, Onsets::own()?);
    let ways: [(&str, Box<dyn Fn(&[i16]) -> Vec<Noise>>); 3] = [("one of a kind", Box::new(|a| ears.hear_piece(a).unwrap())), ("each beginning", Box::new(|a| onsets.hear_piece(a).unwrap().into_iter().map(|n| Noise { tone: [0.0; TONES], ..n }).collect())),
        ("and its tone", Box::new(|a| onsets.hear_piece(a).unwrap()))];
    // there, right, mirrored, nobody, silent though somebody was there, known, known at all, sureness
    let mut found = vec![[[0.0f64; 8]; 2]; ways.len()];
    for seed in args[1].parse::<u64>()?..args[1].parse::<u64>()? + args[2].parse::<u64>()? {
        let mut game = Battle::new(seed, BattleConfig { bots_play: level, ..Default::default() });
        let mut player = Survivor::of(&game.config);
        let mut maps = vec![SoundMap::default(); ways.len()];
        let (mut frame, mut audio, mut known) = (game.frame(), Vec::new(), 0);
        while !game.over() {
            let went = player.went().to_vec();
            let (me, begun) = (game.player().yaw, game.step - (went.len() as u64).min(game.step));
            let sample = |s: usize| (begun + s as u64) * u64::from(AUDIO_RATE) / 30;
            let pieces = held(&went);
            for ((_, hear), map) in ways.iter().zip(&mut maps) {
                for &(from, n, turn) in &pieces {
                    let cut = |s: usize| ((sample(s) - sample(0)) as usize * 2).min(audio.len());
                    for noise in hear(&audio[cut(from)..cut(from + n)]) {
                        map.add(&noise, me - turn, begun + (from + n) as u64);
                    }
                }
            }
            for (k, kind) in [NoiseKind::Shot, NoiseKind::Steps].into_iter().enumerate() {
                let reach = if k == 0 { SHOTS_M } else { 40.0 };
                let mut there: Vec<(usize, f32)> = Vec::new();
                for h in game.mixer.heard[known..].iter().filter(|h| !h.own && kind_of(h.kind) == Some(kind) && h.distance_m < reach && pieces.iter().any(|(from, n, _)| (sample(*from)..sample(from + n)).contains(&h.sample))) {
                    if there.iter().all(|t| t.0 != h.by) {
                        there.push((h.by, h.world));
                    }
                }
                for (map, found) in maps.iter().zip(&mut found) {
                    let f = &mut found[k];
                    let fresh = |b: &f32| b * 30.0 < went.len() as f32;
                    let is = |at: f32| there.iter().any(|t| between(t.1, at).abs() < 0.5);
                    match map.belief(kind, game.step).filter(|b| fresh(&b.age) && b.metres < reach) {
                        Some(b) => {
                            let last = game.player().yaw;
                            f[if is(b.at) { 1 } else if is(last + std::f32::consts::PI - between(last, b.at)) { 2 } else { 3 }] += 1.0;
                            f[7] += f64::from(b.sure);
                        }
                        None if !there.is_empty() => f[4] += 1.0,
                        None => {}
                    }
                    let all = map.beliefs(kind, game.step);
                    f[5] += there.iter().filter(|t| all.iter().any(|b| fresh(&b.age) && between(t.1, b.at).abs() < 0.5)).count() as f64;
                    f[6] += there.len() as f64;
                }
            }
            let now = game.mixer.heard.len();
            let shown = player.turn_of(&mut game, &mut Numb, &frame, &audio, known, Told { people: true, things: true, ways: true, sounds: true }, false)?;
            (frame, audio, known) = (shown.frame, shown.audio, now);
        }
    }
    for ((name, _), found) in ways.iter().zip(&found) {
        for (kind, f) in ["shots", "steps"].iter().zip(found) {
            let said = (f[1] + f[2] + f[3]).max(1.0);
            println!("{name:15} {kind}: believes {said:.0} times, right {:.3}, front for back {:.3}, nobody there {:.3}; silent {:.0}; knows {:.3} of {:.0}; sure {:.2}", f[1] / said, f[2] / said, f[3] / said, f[4], f[5] / f[6].max(1.0), f[6], f[7] / said);
        }
    }
    Ok(())
}
