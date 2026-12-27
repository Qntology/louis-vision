//! The drills of the `battleground`: `battle_drills PLAYER FIRST_SEED TIMES [DRILL,...]`, one line of JSON for every trial.
//! PLAYER is `numb`, `learned` (with GEMMA2_DIR) or `told-...` as in `battle_matches`.

use sandbox_game::battleground::battle_eyes::Learned;
use sandbox_game::battleground::drills::{run, Drill};
use sandbox_game::battleground::senses::{Numb, Senses};
use sandbox_game::battleground::survivor::{Survivor, Told};
use sandbox_game::battleground::Level;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (player, first, times) = (args[1].as_str(), args[2].parse::<u64>().unwrap(), args[3].parse::<u64>().unwrap());
    let drills: Vec<Drill> = args.get(4).map_or(Drill::ALL.to_vec(), |list| list.split(',').map(|id| Drill::from_id(id).expect("source, duel, house, zone")).collect());
    let mut senses: Box<dyn Senses> = if player.starts_with("learned") {
        let folder = std::env::var("GEMMA2_DIR").expect("GEMMA2_DIR");
        Box::new(Learned::own(folder.as_ref(), &lv_core::device::select_device().expect("a device")).expect("eyes and ears"))
    } else {
        Box::new(Numb)
    };
    let told = Told::of(player.split_once("told-").map(|(_, w)| w.split('+').collect()).unwrap_or(Vec::new())).expect("people, things, ways, sounds");
    // The advice on trial, if there is any.
    let advice = std::env::var("BATTLE_ADVICE").ok().map(|p| std::sync::Arc::new(serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()));
    for drill in drills {
        for level in [Level::Low, Level::Middle, Level::High] {
            for seed in first..first + times {
                match run(drill, seed, level, &mut Survivor::advised(advice.clone()), senses.as_mut(), told, false) {
                    Ok(end) => println!("{}", serde_json::to_string(&end).unwrap()),
                    Err(e) => eprintln!("{drill:?} {level:?} {seed}: {e}"),
                }
            }
        }
    }
}
