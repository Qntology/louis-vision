//! What a lamp on a gun is good for at night: `battle_night hits FIRST SEEDS` how often somebody is hit who shows one, by how far off he is and where it shines;
//! `battle_night duels FIRST SEEDS`, and `near` for those who meet within 17 m, `facing` who have each other before them at once, who wins one against one at night by when the player puts it on. It is told people, ways and sounds, and how light it is.

use rayon::prelude::*;
use sandbox_game::battleground::night_drills::{duel, set, shot_at, Fought, Shines};
use sandbox_game::battleground::own_kit::LampBy;
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::Told;

fn mean(v: &[f32]) -> (f32, f32) {
    let n = v.len().max(1) as f32;
    let m = v.iter().sum::<f32>() / n;
    (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / (n - 1.0).max(1.0) / n).sqrt())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let (first, seeds) = (args[2].parse::<u64>()?, args[3].parse::<u64>()?);
    if args[1] == "hits" {
        for far in [5.0f32, 8.0, 12.0, 16.0, 20.0, 35.0, 50.0, 70.0] {
            for shines in [Shines::Off, Shines::AtHim, Shines::Past] {
                let all: Vec<_> = (first..first + seeds).into_par_iter().map(|s| shot_at(s, 1.0, far, shines)).collect();
                let (rounds, hits) = (all.iter().map(|s| s.rounds).sum::<u32>(), mean(&all.iter().map(|s| s.hits as f32).collect::<Vec<_>>()));
                println!("{far:4} m {:6} hit {:4.1} +- {:.1} times in 10 s, {:3.0} of 100 rounds, first after {:.1} s", format!("{shines:?}"), hits.0, hits.1, hits.0 * seeds as f32 * 100.0 / rounds.max(1) as f32, mean(&all.iter().map(|s| s.first).collect::<Vec<_>>()).0);
            }
        }
        return Ok(());
    }
    let told = Told { people: true, things: true, ways: true, sounds: true };
    let arms = [LampBy::Eye, LampBy::Ear, LampBy::Never, LampBy::Always];
    let all: Vec<[Fought; 4]> = (first..first + seeds).into_par_iter().filter_map(|s| { let b = set(s, args[1] != "duels", args[1] == "facing")?; Some(arms.map(|by| duel(b.clone(), by, &mut Numb, told).expect("a duel"))) }).collect();
    let part = |k: usize, f: &dyn Fn(&Fought) -> f32| mean(&all.iter().map(|a| f(&a[k])).collect::<Vec<_>>());
    for (k, by) in arms.iter().enumerate() {
        let (won, alive) = (part(k, &|f| f32::from(u8::from(f.won))), part(k, &|f| f32::from(u8::from(f.alive))));
        let more = mean(&all.iter().map(|a| f32::from(u8::from(a[k].won)) - f32::from(u8::from(a[0].won))).collect::<Vec<_>>());
        println!("{:6} won {:.2} +- {:.2}, lived {:.2}, {:+.3} +- {:.3} against by eye; {:.0} s, lamp on {:.1} s, the other blind {:.2} s ({} duels)", format!("{by:?}"), won.0, won.1, alive.0, more.0, more.1, part(k, &|f| f.seconds).0, part(k, &|f| f.lit_s).0, part(k, &|f| f.blinded_s).0, all.len());
    }
    Ok(())
}
