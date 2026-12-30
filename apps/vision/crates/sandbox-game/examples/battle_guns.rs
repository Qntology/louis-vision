//! The handling of guns, with and without a rule: `battle_guns range|kits|duels|rooms|late|matches|left FIRST_SEED TIMES [LEVEL]`, one line of JSON a case.
//! What is left out is named as ever: `BATTLE_TRY=one-recoil,fresh-arms,fresh-legs`. The player is told what there is: a diagnosis, never a score.

use rayon::prelude::*;
use sandbox_game::battleground::gun_drills::{duel, late, range, Case};
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::{Battle, BattleConfig, Level};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (first, times): (u64, u64) = (args[2].parse().unwrap(), args[3].parse().unwrap());
    let level = args.get(4).map_or(Level::High, |id| Level::from_id(id).expect("low, middle, high, mixed, calm"));
    let config = BattleConfig { bots_play: level, ..BattleConfig::official_close() };
    let seeds = first..first + times;
    match args[1].as_str() {
        "range" => {
            for gun in 0..4u8 {
                for stance in 0..3 {
                    for far in [20.0, 50.0, 100.0, 150.0] {
                        let case = Case { gun, stance, far, parts: Default::default() };
                        let all: Vec<_> = seeds.clone().into_par_iter().map(|seed| range(seed, config, case, 4).expect("a lawful act")).collect();
                        let (fired, hit) = all.iter().fold((0, 0), |a, r| (a.0 + r.fired, a.1 + r.hit));
                        let part = |r: &sandbox_game::battleground::gun_drills::Rounds| r.hit as f32 / r.fired.max(1) as f32;
                        let mean = all.iter().map(part).sum::<f32>() / all.len() as f32;
                        let off = (all.iter().map(|r| (part(r) - mean).powi(2)).sum::<f32>() / (all.len().max(2) - 1) as f32 / all.len() as f32).sqrt();
                        println!("{}", serde_json::json!({"case": case, "fired": fired, "hit": hit, "part": mean, "off": off, "believes": all.iter().map(|r| r.believes).sum::<f32>() / all.len() as f32}));
                    }
                }
            }
        }
        // The first gun with some parts on it, standing.
        "kits" => {
            for (name, parts) in [("bare", [0; 5]), ("dot", [1, 0, 0, 0, 0]), ("four", [5, 0, 0, 0, 0]), ("six", [6, 0, 0, 0, 0]), ("compensator", [0, 1, 0, 0, 0]), ("upright", [0, 0, 1, 0, 0]), ("angled", [0, 0, 2, 0, 0]), ("both", [0, 1, 1, 0, 0])] {
                for far in [30.0, 80.0, 120.0] {
                    let case = Case { gun: 0, stance: 0, far, parts: sandbox_game::battleground::kit::Parts(parts) };
                    let all: Vec<f32> = seeds.clone().into_par_iter().map(|seed| range(seed, config, case, 2).expect("a lawful act")).map(|r| r.hit as f32 / r.fired.max(1) as f32).collect();
                    let mean = all.iter().sum::<f32>() / all.len() as f32;
                    let off = (all.iter().map(|p| (p - mean).powi(2)).sum::<f32>() / (all.len().max(2) - 1) as f32 / all.len() as f32).sqrt();
                    println!("{name} {far} m: {mean:.3} +- {off:.3}");
                }
            }
        }
        "duels" => seeds.into_par_iter().for_each(|seed| match duel(seed, config, level) {
            Ok(end) => println!("{}", serde_json::to_string(&end).unwrap()),
            Err(e) => eprintln!("{seed}: {e}"),
        }),
        "rooms" => seeds.into_par_iter().for_each(|seed| match sandbox_game::battleground::gun_drills::room(seed, config, level) {
            Ok(end) => println!("{}", serde_json::to_string(&end).unwrap()),
            Err(e) => eprintln!("{seed}: {e}"),
        }),
        "late" => seeds.into_par_iter().for_each(|seed| println!("{}", serde_json::json!({"seed": seed, "inside_s": late(seed, config).unwrap_or(None)}))),
        "matches" => seeds.into_par_iter().for_each(|seed| {
            let mut game = Battle::new(seed, config);
            let mut player = Survivor::of(&game.config);
            player.thinks = 2;
            // Seconds on the ground in stretches of a second and a half or more that brought it nowhere.
            let mut still = 0;
            while !game.over() {
                let (step, gone, aloft) = (game.step, game.truth().walked_m, game.aloft().is_some());
                play_on(&mut game, &mut player, &mut Numb, step + 45, Told { people: true, things: true, ways: true, sounds: true }, false).expect("lawful acts");
                still += if !aloft && game.truth().walked_m - gone < 0.5 { game.step - step } else { 0 };
            }
            let t = game.truth();
            println!("{}", serde_json::json!({"seed": seed, "place": t.place, "kills": t.kills, "points": t.points, "died_of": t.died_of, "hands": player.hands.counts, "still_s": still as f32 / 30.0, "picked_up": t.picked_up, "stuck_s": t.stuck_s, "empty_s": t.empty_s, "survival_s": t.survival_s, "outside_zone_s": t.outside_zone_s, "walked_m": t.walked_m, "shots": t.shots, "hits": t.hits}));
        }),
        "left" => seeds.into_par_iter().for_each(|seed| println!("{}", serde_json::json!({"seed": seed, "left": Battle::left_after(seed, config, &[300, 600, 850])}))),
        other => panic!("range, kits, duels, rooms, late, matches or left, not {other}"),
    }
}
