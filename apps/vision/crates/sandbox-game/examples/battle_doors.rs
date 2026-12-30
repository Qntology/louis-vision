//! The flight, doors, windows and duels in numbers, on the processor alone: `battle_doors flight|match|bots|duel|enter FIRST MATCHES [SECONDS] [drawn] [THINKS]`.
//! `flight`: from the plane to the ground with told senses. `match`: SECONDS of a match, what became of the player as JSON. `bots`: how long the bots
//! stand, how long they go up and down before something, and how many are left. `drawn`: the signs are read off the whole picture as a stream leaves it, not off black.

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
    let config = BattleConfig { bots_play: Level::High, streamed: drawn, ..BattleConfig::official_close() };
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
        // Set down beside a house with shut doors: how long until he is in one, and how. SECONDS at most.
        "enter" => {
            let ends: Vec<(Option<f32>, u32, u32, f32)> = (first..first + n).into_par_iter().map(|seed| {
                let mut game = Battle::new(seed / 8, BattleConfig { bots: 1, ..config });
                let homes = game.houses.clone();
                let home = &homes[(seed as usize * 37) % homes.len()];
                let mid = [(home.lo[0] + home.hi[0]) / 2.0, (home.lo[1] + home.hi[1]) / 2.0];
                let at = (0..60).map(|k| ((seed + k) as f32 * 0.7, 12.0 + (k % 5) as f32)).map(|(a, r)| [mid[0] + a.sin() * r, mid[1] + a.cos() * r]).find(|p| game.free(p[0], p[1])).expect("room beside it");
                game.set_down(at[0], at[1], seed as f32);
                let mut player = Survivor::of(&config);
                player.thinks = thinks;
                let mut done = None;
                if n == 1 {
                    eprintln!("[HOUSE] {:.0},{:.0} to {:.0},{:.0}: {:?}", home.lo[0], home.lo[1], home.hi[0], home.hi[1], home.openings.iter().filter(|o| o.storey == 0).map(|o| format!("{} {:.0},{:.0}", if o.window { "window" } else { "door" }, o.at[0], o.at[2])).collect::<Vec<_>>());
                }
                while game.step < 30 * seconds && done.is_none() {
                    let until = game.step + 24;
                    play_on(&mut game, &mut player, &mut Numb, until, Told { people: true, things: true, ways: true, sounds: true }, false).expect("a lawful match");
                    let me = game.player();
                    done = game.room_of([me.x, me.y + 0.3, me.z]).map(|_| game.step as f32 / 30.0);
                }
                let t = game.truth();
                (done, t.doors_opened, t.vaults, t.walked_m)
            }).collect();
            let mut took: Vec<f32> = ends.iter().filter_map(|e| e.0).collect();
            took.sort_by(f32::total_cmp);
            let part = |k: usize| took.get(took.len() * k / 4).copied().unwrap_or(f32::NAN);
            println!("{n} houses: in {}, after {:.1} / {:.1} / {:.1} s (quarters), doors opened {}, vaults {}, walked {:.0} m", took.len(), part(1), part(2), part(3), ends.iter().map(|e| e.1).sum::<u32>(), ends.iter().map(|e| e.2).sum::<u32>(), ends.iter().map(|e| e.3).sum::<f32>() / n as f32);
            println!("not: {:?}", ends.iter().enumerate().filter(|(_, e)| e.0.is_none_or(|s| s > 25.0)).map(|(k, e)| (first + k as u64, e.0.map(|s| s as u32), e.1, e.2, e.3 as u32)).collect::<Vec<_>>());
        }
        // The player, told everything, against one high bot in the open at 15 to 70 m: as he is, kneeling to shoot, and kneeling at once.
        "duel" => {
            for (name, kneels, at_once) in [("standing", false, false), ("kneels in a quarter of a second", true, false), ("kneels at once", true, true)] {
                let ends: Vec<(bool, bool, f32)> = (first..first + n).into_par_iter().filter_map(|seed| {
                    let mut game = Battle::new(seed, BattleConfig { bots: 1, size_m: 400.0, like: false, first_wait_s: 600.0, ..config });
                    game.ducks_at_once = at_once;
                    let (far, turn) = (15.0 + (seed % 12) as f32 * 5.0, (seed % 7) as f32 * 0.9);
                    let (x, z) = (0..900u32).map(|k| (60.0 + (k % 30) as f32 * 9.0, 60.0 + (k / 30) as f32 * 9.0)).find(|(x, z)| {
                        let q = (x + far * turn.sin(), z + far * turn.cos());
                        let eye = |p: (f32, f32)| [p.0, game.land.height(p.0, p.1) + 1.5, p.1];
                        game.free(*x, *z) && game.free(q.0, q.1) && game.land.height(*x, *z) > 0.8 && game.land.height(q.0, q.1) > 0.8 && !game.blocked(eye((*x, *z)), eye(q)) && !game.blocked(eye(q), eye((*x, *z)))
                    })?;
                    game.set_down(x, z, turn + ((seed % 5) as f32 - 2.0) * 0.25);
                    let q = (x + far * turn.sin(), z + far * turn.cos());
                    let y = game.land.height(q.0, q.1);
                    let him = &mut game.fighters[1];
                    (him.x, him.y, him.z, him.yaw, him.health) = (q.0, y, q.1, turn + std::f32::consts::PI + ((seed % 3) as f32 - 1.0) * 0.4, 100.0);
                    for f in &mut game.fighters {
                        (f.armed, f.mag, f.spare) = (true, 30, 90);
                    }
                    let mut player = Survivor::of(&game.config);
                    (player.kneels, player.thinks) = (kneels, thinks);
                    play_on(&mut game, &mut player, &mut Numb, 30 * 60, Told { people: true, things: true, ways: true, sounds: true }, false).expect("a lawful match");
                    let t = game.truth();
                    Some((t.died_of.is_none(), t.kills > 0, t.damage))
                }).collect();
                let count = |f: &dyn Fn(&(bool, bool, f32)) -> bool| ends.iter().filter(|e| f(e)).count();
                println!("{name}: {} duels, the player lives {}, he kills {}, harm {:.1}", ends.len(), count(&|e| e.0), count(&|e| e.1), ends.iter().map(|e| e.2).sum::<f32>() / ends.len().max(1) as f32);
            }
        }
        "match" => {
            for line in (first..first + n).into_par_iter().map(|seed| {
                let mut game = Battle::new(seed, config);
                let mut player = Survivor::of(&config);
                player.thinks = thinks;
                let told = Told { people: true, things: true, ways: true, sounds: true };
                play_on(&mut game, &mut player, &mut Numb, 30 * seconds, told, false).expect("a lawful match");
                if n == 1 {
                    let me = game.player();
                    eprintln!("[WHERE] {:.2} {:.2} {:.2} on {:?} {:?}", me.x, me.y, me.z, me.legs, me.moving);
                    for (i, b) in game.blocks.iter().enumerate().filter(|(_, b)| me.x > b.lo[0] - 0.7 && me.x < b.hi[0] + 0.7 && me.z > b.lo[1] - 0.7 && me.z < b.hi[1] + 0.7) {
                        eprintln!("[WHERE] {i} {b:.2?} broken {}", game.broken.contains(&(i as u32)));
                    }
                }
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
