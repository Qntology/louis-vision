//! Is it better to fire from hiding by the eye or from behind the shoulder? `battle_ambush FIRST COUNT [bush|trunk|open]`: the same islands and the same people who
//! come by (a fourth word, `usual`: the player as it is, told what is in the picture, against lying in wait by the eye), in a bush and behind a trunk, one or two of them, at two levels.

use rayon::prelude::*;
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::tactics::{ambush, play, set_ambush, Outcome, Plan, Scene, Spot};
use sandbox_game::battleground::Level;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (first, count) = (args[1].parse::<u64>().unwrap(), args[2].parse::<u64>().unwrap());
    let usual = args.get(4).is_some_and(|a| a == "usual");
    for at in [Spot::Bush, Spot::Trunk, Spot::Open, Spot::Near] {
        let trunk = at == Spot::Trunk;
        if args.get(3).is_some_and(|only| *only != format!("{at:?}").to_lowercase()) {
            continue;
        }
        for near in [15.0f32, 35.0] {
            if usual && near < 20.0 {
                continue;
            }
            for many in [1u32, 2] {
                for level in ["low", "high"] {
                    let both: Vec<(Outcome, Outcome)> = (first..first + count)
                        .into_par_iter()
                        .map_init(|| usual.then(|| Learned::own(&candle_core::Device::Cpu).unwrap()), |senses, seed| {
                            let b = set_ambush(seed, Level::from_id(level)?, at, many, true)?;
                            if let Some(senses) = senses {
                                return Some((play(b.clone(), Scene::Passing, Plan::Usual, senses, 45), ambush(b, false, trunk, near, 45)));
                            }
                            Some((ambush(b.clone(), false, trunk, near, 45), ambush(b, true, trunk, near, 45)))
                        })
                        .flatten()
                        .collect();
                    let n = both.len() as f64;
                    let say = |f: &dyn Fn(&Outcome) -> f64| {
                        let d: Vec<f64> = both.iter().map(|o| f(&o.1) - f(&o.0)).collect();
                        let m = d.iter().sum::<f64>() / n;
                        let off = (d.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0)).sqrt() / n.sqrt();
                        format!("{:.2} -> {:.2} ({m:+.2}, off by {off:.2})", both.iter().map(|o| f(&o.0)).sum::<f64>() / n, both.iter().map(|o| f(&o.1)).sum::<f64>() / n)
                    };
                    println!("{} fires within {near} m, {many} {level}, {n} scenes: alive {}; felled {}; fired in {} and {}", format!("{at:?}").to_uppercase(), say(&|o| f64::from(u8::from(o.alive))), say(&|o| f64::from(o.kills)), both.iter().filter(|o| o.0.planned > 0).count(), both.iter().filter(|o| o.1.planned > 0).count());
                }
            }
        }
    }
}
