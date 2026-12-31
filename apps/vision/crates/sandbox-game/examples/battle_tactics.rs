//! Is a plan worth it? `battle_tactics FIRST COUNT LEVEL`: every scene of battleground/tactics.rs on the same seeds, as the player is and
//! with the plan told everything; a fourth word names the scenes and ways, as `room0,cover0,crossfire2`. The player has its own ears and is told what can be seen.

use rayon::prelude::*;
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::tactics::{play, set, set_by, Outcome, Plan, Scene};
use sandbox_game::battleground::Level;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // `battle_tactics throws FIRST COUNT LEVEL`: a rock and a room with the official keys: as it is, thrown at once, and held back with the fuse burning.
    // `battle_tactics own FIRST COUNT LEVEL`: the same scenes with the player as it is, a line of JSON for each, to be set beside another BATTLE_TRY.
    if args[1] == "own" {
        let (first, count, level) = (args[2].parse::<u64>().unwrap(), args[3].parse::<u64>().unwrap(), Level::from_id(&args[4]).unwrap());
        // A fifth word `crossfire`: three about it, for the rules of smoke.
        let scenes = if args.get(5).is_some_and(|w| w == "crossfire") { vec![Scene::Crossfire] } else { vec![Scene::Cover, Scene::Room] };
        for scene in scenes {
            (first..first + count).into_par_iter().for_each_init(|| Learned::own(&candle_core::Device::Cpu).unwrap(), |senses, seed| {
                let Some(b) = set_by(scene, seed, level, true) else { return };
                let had = b.player().grenades;
                let o = play(b, scene, Plan::Usual, senses, 60);
                println!("{}", serde_json::json!({"scene": format!("{scene:?}"), "seed": seed, "alive": o.alive, "kills": o.kills, "seconds": o.seconds, "had": had}));
            });
        }
        return;
    }
    if args[1] == "throws" {
        let (first, count, level) = (args[2].parse::<u64>().unwrap(), args[3].parse::<u64>().unwrap(), Level::from_id(&args[4]).unwrap());
        for scene in [Scene::Cover, Scene::Room] {
            let all: Vec<[Outcome; 3]> = (first..first + count).into_par_iter().map_init(|| Learned::own(&candle_core::Device::Cpu).unwrap(), |senses, seed| {
                let b = set_by(scene, seed, level, true)?;
                Some([Plan::Usual, Plan::Throws { burns: false }, Plan::Throws { burns: true }].map(|plan| play(b.clone(), scene, plan, senses, 60)))
            }).flatten().collect();
            let used: Vec<_> = all.iter().filter(|o| o[2].planned > 0).collect();
            let n = used.len().max(1) as f64;
            let mean = |f: &dyn Fn(&[Outcome; 3]) -> f64| { let v: Vec<f64> = used.iter().map(|o| f(o)).collect(); let m = v.iter().sum::<f64>() / n; (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / n).sqrt() / n.sqrt()) };
            let alive = |k: usize| mean(&|o| f64::from(u8::from(o[k].alive))).0;
            let kills = |k: usize| mean(&|o| f64::from(o[k].kills)).0;
            let more = |a: usize, b: usize| mean(&|o| f64::from(u8::from(o[a].alive)) - f64::from(u8::from(o[b].alive)));
            println!("{scene:?} {level:?}: {} scenes, thrown in {}: alive as it is {:.2}, thrown at once {:.2}, burnt first {:.2}; kills {:.2} {:.2} {:.2}; burnt against at once {:+.3} ± {:.3}, against as it is {:+.3} ± {:.3}", all.len(), used.len(), alive(0), alive(1), alive(2), kills(0), kills(1), kills(2), more(2, 1).0, more(2, 1).1, more(2, 0).0, more(2, 0).1);
        }
        return;
    }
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
