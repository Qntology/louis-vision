//! The flight, doors and windows in numbers, on the processor alone: `battle_doors flight|match|bots FIRST MATCHES [SECONDS] [drawn] [THINKS]`.
//! `flight`: from the plane to the ground with told senses. `match`: SECONDS of a match, what became of the player as JSON. `bots`: how long the bots
//! stand, how long they go up and down before something, and how many are left. `drawn`: the signs are read off the whole picture, not off black.

use std::sync::{Arc, Mutex};

use rayon::prelude::*;
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::world::films;
use sandbox_game::battleground::{Battle, BattleConfig, Level, StepInput};

fn middle(all: &mut [f32]) -> (f32, f32) {
    all.sort_by(f32::total_cmp);
    (all.get(all.len() / 2).copied().unwrap_or(f32::NAN), all.last().copied().unwrap_or(f32::NAN))
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (first, n): (u64, u64) = (a[1].parse().expect("FIRST"), a[2].parse().expect("MATCHES"));
    let seconds: u64 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(240);
    let drawn = a.iter().any(|w| w == "drawn");
    let thinks: u32 = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(0);
    let config = BattleConfig { bots_play: Level::High, ..BattleConfig::official_close() };
    match a[0].as_str() {
        "bots" => {
            let games: Vec<_> = (first..first + n).into_par_iter().map(|seed| {
                let mut b = Battle::new(seed, config);
                let mut was: Vec<Vec<(f32, f32, f32)>> = vec![Vec::new(); b.fighters.len()];
                let mut count = [0u32; 4];
                for _ in 0..seconds {
                    if b.act_unseen(&[StepInput::wait(30)]).expect("a lawful act").2 {
                        break;
                    }
                    b.fighters[0].health = 100.0;
                    for (i, f) in b.fighters.iter().enumerate().skip(1).filter(|(_, f)| f.alive) {
                        let w = &mut was[i];
                        w.push((f.x, f.z, f.gone));
                        let since = |s: usize| w.len().checked_sub(s + 1).map(|k| w[k]);
                        if let Some(p) = since(10) {
                            count[0] += 1;
                            count[1] += u32::from((f.x - p.0).hypot(f.z - p.1) < 0.5);
                        }
                        if let Some(p) = since(30) {
                            count[2] += 1;
                            count[3] += u32::from((f.x - p.0).hypot(f.z - p.1) < 4.0 && f.gone - p.2 > 30.0);
                        }
                    }
                }
                let armed = b.fighters.iter().skip(1).filter(|f| f.alive && f.armed).count();
                (count, b.alive(), armed, b.loot.iter().filter(|l| l.taken).count())
            }).collect();
            let sum = |k: usize| games.iter().map(|g| g.0[k]).sum::<u32>() as f32;
            println!("{n} islands, {seconds} s: stood {:.2} % of the time, went up and down {:.2} %, left {:?}, armed {:?}, things taken {:?}", 100.0 * sum(1) / sum(0), 100.0 * sum(3) / sum(2), games.iter().map(|g| g.1).collect::<Vec<_>>(), games.iter().map(|g| g.2).collect::<Vec<_>>(), games.iter().map(|g| g.3).collect::<Vec<_>>());
        }
        "match" => {
            for line in (first..first + n).into_par_iter().map(|seed| {
                let mut game = Battle::new(seed, config);
                let mut player = Survivor::of(&config);
                player.thinks = thinks;
                let told = Told { people: true, things: true, ways: true, sounds: true };
                play_on(&mut game, &mut player, &mut Numb, 30 * seconds, told, false).expect("a lawful match");
                let mut truth = serde_json::to_value(game.truth()).expect("numbers");
                truth.as_object_mut().expect("an object").remove("under_fire");
                truth["seed"] = seed.into();
                truth.to_string()
            }).collect::<Vec<_>>() {
                println!("{line}");
            }
        }
        _ => {
            // One after the other: a film is made of one match at a time.
            let steps = Arc::new(Mutex::new([0u32; 2]));
            let count = steps.clone();
            films(Box::new(move |b, _| if b.aloft().is_some() { let mut s = count.lock().unwrap(); s[0] += 1; s[1] += u32::from(b.map_open) }));
            let (mut far, mut open, mut long) = (Vec::new(), Vec::new(), Vec::new());
            for seed in first..first + n {
                *steps.lock().unwrap() = [0; 2];
                let mut game = Battle::new(seed, BattleConfig { bots: 1, ..config });
                let mut player = Survivor::of(&config);
                player.thinks = thinks;
                let told = Told { people: true, things: !drawn, ways: true, sounds: true };
                while game.aloft().is_some() && game.step < 30 * 200 {
                    let until = game.step + 1;
                    play_on(&mut game, &mut player, &mut Numb, until, told, false).expect("a lawful match");
                }
                let truth = game.truth();
                let s = *steps.lock().unwrap();
                let (m, part, secs) = (truth.landed_from_house_m.unwrap_or(999.0), s[1] as f32 / s[0].max(1) as f32, s[0] as f32 / 30.0);
                println!("seed {seed}: {m:.1} m from a house, map open {:.0} % of {secs:.0} s, looked about {:.0} s, houses given up {}", part * 100.0, truth.free_look_s, player.gave_up_houses());
                (far.push(m), open.push(part), long.push(secs));
            }
            let within = |m: f32| far.iter().filter(|f| **f < m).count();
            let near = [2.0, 5.0, 10.0, 25.0].map(within);
            println!("{n} flights: from a house middle and worst {:?} m, nearer than 2, 5, 10, 25 m {near:?}; map open {:?}; seconds {:?}", middle(&mut far), middle(&mut open), middle(&mut long));
        }
    }
}
