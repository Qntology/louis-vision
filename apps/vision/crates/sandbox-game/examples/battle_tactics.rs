//! Is a plan worth it? `battle_tactics FIRST COUNT LEVEL`: every scene of battleground/tactics.rs on the same seeds, as the player is and
//! with the plan told everything; a fourth word names the scenes and ways, as `room0,cover0,crossfire2`. The player has its own ears and is told what can be seen.

use rayon::prelude::*;
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::tactics::{play, set, Outcome, Plan, Scene};
use sandbox_game::battleground::Level;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (first, count) = (args[1].parse::<u64>().unwrap(), args[2].parse::<u64>().unwrap());
    let level = Level::from_id(&args[3]).unwrap();
    for (scene, way) in [(Scene::Room, 0), (Scene::Cover, 0), (Scene::Crossfire, 0), (Scene::Crossfire, 1), (Scene::Crossfire, 2), (Scene::Passing, 0), (Scene::Passing, 1), (Scene::Passing, 2), (Scene::Outnumbered, 0), (Scene::Outnumbered, 1), (Scene::Outnumbered, 2), (Scene::Above, 0), (Scene::Above, 1), (Scene::Above, 2)] {
        if args.get(4).is_some_and(|only| !only.split(',').any(|o| o == format!("{scene:?}{way}").to_lowercase())) {
            continue;
        }
        let both: Vec<(Outcome, Outcome)> = (first..first + count)
            .into_par_iter()
            .map_init(|| Learned::own(&candle_core::Device::Cpu).unwrap(), |senses, seed| {
                let b = set(scene, seed, level)?;
                Some((play(b.clone(), scene, Plan::Usual, senses, 60), play(b, scene, Plan::Best(way), senses, 60)))
            })
            .flatten()
            .collect();
        let n = both.len() as f64;
        // Of those in which the plan was carried out: did it live, and did it win?
        let used: Vec<_> = both.iter().filter(|o| o.1.planned > 0).collect();
        let mean = |f: &dyn Fn(&Outcome) -> f64, which: usize| used.iter().map(|o| f(if which == 0 { &o.0 } else { &o.1 })).sum::<f64>() / used.len().max(1) as f64;
        let gain = |f: &dyn Fn(&Outcome) -> f64| {
            let d: Vec<f64> = used.iter().map(|o| f(&o.1) - f(&o.0)).collect();
            let m = d.iter().sum::<f64>() / d.len().max(1) as f64;
            (m, (d.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (d.len().max(2) - 1) as f64).sqrt() / (d.len().max(1) as f64).sqrt())
        };
        let alive = |o: &Outcome| f64::from(u8::from(o.alive));
        let kills = |o: &Outcome| f64::from(o.kills);
        let (a, k) = (gain(&alive), gain(&kills));
        println!("{scene:?} way {way} {level:?}: {n} scenes, planned in {}: alive {:.3} -> {:.3} ({:+.3}, off by {:.3}); kills {:.2} -> {:.2} ({:+.2}, off by {:.2}); seconds {:.0} -> {:.0}", used.len(), mean(&alive, 0), mean(&alive, 1), a.0, a.1, mean(&kills, 0), mean(&kills, 1), k.0, k.1, mean(&|o| f64::from(o.seconds), 0), mean(&|o| f64::from(o.seconds), 1));
    }
}
