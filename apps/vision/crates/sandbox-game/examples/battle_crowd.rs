//! Among several: `battle_crowd PLAYER FIRST TIMES LEVEL`, one line of JSON for one, two, three and five foes. PLAYER as in `battle_drills`.

use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::drills::crowd;
use sandbox_game::battleground::senses::{Numb, Senses};
use sandbox_game::battleground::survivor::{Survivor, Told};
use sandbox_game::battleground::{BattleConfig, Level};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (player, first, times, level) = (args[1].as_str(), args[2].parse::<u64>().unwrap(), args[3].parse::<u64>().unwrap(), Level::from_id(&args[4]).unwrap());
    let mut senses: Box<dyn Senses> = if player.starts_with("learned") {
        Box::new(Learned::own(&lv_core::device::select_device().unwrap()).unwrap())
    } else {
        Box::new(Numb)
    };
    let told = Told::of(player.split_once("told-").map(|(_, w)| w.split('+').collect()).unwrap_or(Vec::new())).unwrap();
    let thinks = std::env::var("THINKS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    for foes in [1, 2, 3, 5] {
        for seed in first..first + times {
            match crowd(seed, level, foes, &mut { let mut s = if std::env::var_os("OFFICIAL").is_some() { Survivor::of(&BattleConfig { official_screen: true, real: true, ..BattleConfig::default() }) } else { Survivor::trained() }; s.thinks = thinks; s.leads = std::env::var_os("LEADS").is_some(); s }, senses.as_mut(), told) {
                Ok(end) => println!("{}", serde_json::to_string(&end).unwrap()),
                Err(e) => eprintln!("{foes} {seed}: {e}"),
            }
        }
    }
}
