//! Does the rule to wait behind a trunk win by the player's own senses? `battle_waits FIRST COUNT own|told LEVEL MANY [cover]`: the same islands and passers-by, the
//! player as it is and with the rule. Its ears are its own; `own` its eyes too, `told` it knows what is in the picture.

use rayon::prelude::*;
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::tactics::{passes, set_ambush, Outcome, Spot};
use sandbox_game::battleground::Level;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (first, count, own, many) = (args[1].parse::<u64>().unwrap(), args[2].parse::<u64>().unwrap(), args[3] == "own", args[5].parse::<u32>().unwrap());
    // `cover`: told the nearest thing to stand behind, instead of the rule.
    let cover = args.get(6).is_some();
    let level = Level::from_id(&args[4]).unwrap();
    let both: Vec<(Outcome, Outcome, (u32, u32))> = (first..first + count)
        .into_par_iter()
        .map_init(|| Learned::own(&candle_core::Device::Cpu).unwrap(), |senses, seed| {
            let b = set_ambush(seed, level, Spot::Near, many, false)?;
            let was = passes(b.clone(), false, false, own, senses, 45).0;
            let (is, waited) = passes(b, !cover, cover, own, senses, 45);
            Some((was, is, waited))
        })
        .flatten()
        .collect();
    for (name, only) in [("all", false), ("where the rule was used", true)] {
        let some: Vec<_> = both.iter().filter(|o| !only || o.2 .0 > 0 || o.2 .1 > 0).collect();
        let n = some.len().max(1) as f64;
        let say = |f: &dyn Fn(&Outcome) -> f64| {
            let d: Vec<f64> = some.iter().map(|o| f(&o.1) - f(&o.0)).collect();
            let m = d.iter().sum::<f64>() / n;
            let off = (d.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt() / n.sqrt();
            format!("{:.2} -> {:.2} ({m:+.2}, off by {off:.2})", some.iter().map(|o| f(&o.0)).sum::<f64>() / n, some.iter().map(|o| f(&o.1)).sum::<f64>() / n)
        };
        println!("{} eyes, {many} {level:?}, {name}, {n} scenes: alive {}; felled {}; went behind {}, waited {} looks", if own { "own" } else { "told" }, say(&|o| f64::from(u8::from(o.alive))), say(&|o| f64::from(o.kills)), some.iter().map(|o| o.2 .0).sum::<u32>(), some.iter().map(|o| o.2 .1).sum::<u32>());
    }
}
