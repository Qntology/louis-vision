//! Whole matches of the `battleground` by a player: `battle_matches PLAYER FIRST_SEED MATCHES [LEVEL]`, one line of JSON each.
//! LEVEL is how the bots play: old, low, middle, high, mixed.
//! With PLAYER `learned` it plays with its own eyes and ears.
//! PLAYER is `waits` (does nothing), `walker` (reads the map only), `numb` (the survivor without eyes and ears), or,
//! for diagnosis and never as a score, `told-` and what it is told: `people`, `things`, `ways`, `sounds` joined by `+`; `learned+told-…` has its own senses for the rest.

use sandbox_game::battleground::player::Walker;
use sandbox_game::battleground::battle_eyes::Learned;
use sandbox_game::battleground::senses::{Numb, Senses};
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::{Battle, BattleConfig, Level, StepInput};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (player, first, matches) = (args[1].as_str(), args[2].parse::<u64>().unwrap(), args[3].parse::<u64>().unwrap());
    let mut senses: Box<dyn Senses> = if player.starts_with("learned") {
        Box::new(Learned::own(&lv_core::device::select_device().expect("a device")).expect("eyes and ears"))
    } else {
        Box::new(Numb)
    };
    let level = args.get(4).map_or(Level::Old, |id| Level::from_id(id).expect("old, low, middle, high, mixed"));
    for seed in first..first + matches {
        let mut game = Battle::new(seed, if std::env::var_os("LIKE").is_some() { BattleConfig { bots_play: level, ..BattleConfig::official_like() } } else { BattleConfig { bots_play: level, throwables: std::env::var_os("THROWABLES").is_some(), real: std::env::var_os("REAL").is_some(), ..BattleConfig::default() } });
        let mut looks = None;
        match player {
            "waits" => while !game.over() { game.act(&[StepInput::wait(60)]).expect("a lawful act"); },
            "walker" => {
                let mut walker = Walker::default();
                while !game.over() {
                    let act = walker.decide(&game.frame());
                    game.act(&act).expect("a lawful act");
                }
            }
            _ => {
                let words = player.split_once("told-").map(|(_, w)| w).map(|w| w.split('+').collect()).unwrap_or(Vec::new());
                assert!(["numb", "learned"].contains(&player) || !words.is_empty(), "no player '{player}'");
                let told = Told::of(words).expect("people, things, ways, sounds");
                let mut survivor = match std::env::var("BATTLE_ADVICE") {
                    // Advice on trial.
                    Ok(path) => Survivor::advised(Some(std::sync::Arc::new(serde_json::from_slice(&std::fs::read(path).expect("advice")).expect("advice")))),
                    Err(_) => Survivor::of(&game.config),
                };
                survivor.thinks = std::env::var("THINKS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
                survivor.views = std::env::var("VIEWS").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
                survivor.leads = std::env::var_os("LEADS").is_some();
                play_on(&mut game, &mut survivor, senses.as_mut(), u64::MAX, told, true).expect("lawful acts");
                looks = Some(survivor.looks);
            }
        }
        let mut end = serde_json::to_value(game.truth()).unwrap();
        (end["player"], end["seed"], end["looks"], end["level"]) = (player.into(), seed.into(), serde_json::to_value(looks).unwrap(), serde_json::to_value(level).unwrap());
        println!("{end}");
    }
}
