//! Matches in the field with the whole game in them (a bag, seven parts of a body, hunger and thirst, kinds of rounds) and the same ones without:
//! `battle_whole FIRST_SEED MATCHES [STEPS]`, a line of JSON for each. The player is told what is to be seen and heard: a diagnosis and no score. It asks whether
//! he can live with it: what he dies of, whether he bleeds or starves for long, whether he sees to himself, and what he drags along.

use rayon::prelude::*;
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::{Battle, BattleConfig, Level};

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("FIRST_SEED MATCHES [STEPS]")).collect();
    let until = a.get(2).copied().unwrap_or(u64::MAX);
    let each: Vec<(u64, bool)> = (a[0]..a[0] + a[1]).flat_map(|s| [(s, true), (s, false)]).collect();
    each.into_par_iter().for_each(|(seed, whole)| {
        let mut b = Battle::new(seed, BattleConfig { bots_play: Level::High, whole, ..BattleConfig::field() });
        let mut player = Survivor::of(&b.config);
        // Seconds: alive, bleeding, hungry or thirsty, with nothing left of either, slowed by what he carries.
        let (mut alive, mut bleeds, mut hungry, mut empty, mut slowed) = (0u32, 0u32, 0u32, 0u32, 0u32);
        let mut kg = 0.0f32;
        while !b.over() && b.step < until {
            let next = b.step + 30;
            play_on(&mut b, &mut player, &mut Numb, next, Told { people: true, things: true, ways: true, sounds: true }, false).expect("lawful acts");
            if !b.player().alive {
                continue;
            }
            alive += 1;
            if let Some(r) = &b.raid {
                if let Some(body) = r.bodies.first() {
                    bleeds += u32::from(body.limbs.iter().any(|l| l.bleeds > 0));
                    hungry += u32::from(body.meters.iter().any(|m| *m < 30.0));
                    empty += u32::from(body.meters.iter().any(|m| *m <= 0.0));
                }
                kg = kg.max(r.bag.kg() + b.worn_kg());
                slowed += u32::from(sandbox_game::battleground::bag::pace(r.bag.kg() + b.worn_kg()) < 0.97);
            }
        }
        let t = b.truth();
        let wasted = b.fighters.iter().skip(1).filter(|f| format!("{:?}", f.died_of) == "Some(Wasted)").count();
        println!("{}", serde_json::json!({"seed": seed, "whole": whole, "survived_s": t.survival_s, "place": t.place, "kills": t.kills, "over": b.over(), "died_of": format!("{:?}", b.player().died_of),
            "alive_s": alive, "bleeds_s": bleeds, "hungry_s": hungry, "empty_s": empty, "slowed_s": slowed, "most_kg": kg, "treated": b.raid.as_ref().map(|r| r.treated), "bots_wasted": wasted}));
    });
}
