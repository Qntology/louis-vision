//! The high bots choose their own habits: `battle_habits ROUNDS DUELS`. Candidates near the best so far fight the bots as they are
//! written; the mean of the best is the next middle (a cross-entropy search). Reaction and aim stay the same: only what
//! they do is learned. The last lines ask the learned habits on duels nobody has seen.

use rayon::prelude::*;
use sandbox_game::battleground::{Battle, BattleConfig, Habits, Level};
use sandbox_world::rng::Rng;

/// Share of the duels that the second wins, each place played from both sides.
fn wins(first: (Level, Habits), second: (Level, Habits), seeds: std::ops::Range<u64>) -> f64 {
    let duel = |seed: u64, turned: bool| {
        let mut game = Battle::new(seed, BattleConfig { size_m: 220.0, bots: 2, first_wait_s: 600.0, ..BattleConfig::default() });
        let far = 14.0 + 60.0 * (seed % 11) as f32 / 11.0;
        let (a, b) = if turned { (second, first) } else { (first, second) };
        match game.duel_of(a, b, far) {
            Some(who) => f64::from(u8::from((who == 2) != turned)),
            None => 0.5,
        }
    };
    let n = (seeds.end - seeds.start) as f64 * 2.0;
    seeds.map(|s| duel(s, false) + duel(s, true)).sum::<f64>() / n
}

fn main() {
    let number = |i: usize, or: u64| std::env::args().nth(i).and_then(|s| s.parse().ok()).unwrap_or(or);
    let (rounds, duels) = (number(1, 8), number(2, 24));
    let written = Habits::default();
    let mut rng = Rng::new(77);
    let mut normal = move || (0..12).map(|_| rng.next_f32()).sum::<f32>() - 6.0;
    let mut middle = written.to_array();
    let mut wide: [f32; Habits::COUNT] = std::array::from_fn(|i| (Habits::SPAN[i].1 - Habits::SPAN[i].0) * 0.22);
    for round in 0..rounds {
        let tried: Vec<Habits> = (0..24).map(|n| Habits::from_array(std::array::from_fn(|i| middle[i] + if n == 0 { 0.0 } else { wide[i] * normal() }))).collect();
        // Half against the written high bots, half against the middle ones: it must not learn to beat only itself.
        let seeds = 1_000 * (round + 1)..1_000 * (round + 1) + duels;
        let mut ranked: Vec<(f64, Habits)> = tried.par_iter().map(|h| ((wins((Level::High, written), (Level::High, *h), seeds.clone()) + wins((Level::Middle, written), (Level::High, *h), seeds.clone())) / 2.0, *h)).collect();
        ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
        let best = &ranked[..6];
        let mean: [f32; Habits::COUNT] = std::array::from_fn(|i| best.iter().map(|b| b.1.to_array()[i]).sum::<f32>() / 6.0);
        wide = std::array::from_fn(|i| ((best.iter().map(|b| (b.1.to_array()[i] - mean[i]).powi(2)).sum::<f32>() / 6.0).sqrt() * 0.8 + wide[i] * 0.3).max((Habits::SPAN[i].1 - Habits::SPAN[i].0) * 0.03));
        middle = std::array::from_fn(|i| middle[i] * 0.3 + mean[i] * 0.7);
        println!("round {round}: best {:.3}, middle {:?}", ranked[0].0, middle.map(|v| (v * 10.0).round() / 10.0));
    }
    let learned = Habits::from_array(middle);
    let parts: Vec<u64> = (0..12).collect();
    for (name, other) in [("written high", (Level::High, written)), ("middle", (Level::Middle, written)), ("low", (Level::Low, written))] {
        let ask = |h: Habits| parts.par_iter().map(|p| wins(other, (Level::High, h), 900_000 + p * 25..900_025 + p * 25)).sum::<f64>() / parts.len() as f64;
        println!("600 unseen duels against {name}: learned wins {:.3}, written wins {:.3}", ask(learned), ask(written));
    }
    println!("{}", serde_json::to_string(&learned).unwrap());
}
