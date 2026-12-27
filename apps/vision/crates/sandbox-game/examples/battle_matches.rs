//! Whole matches of the `battleground` by a player: `battle_matches PLAYER FIRST_SEED MATCHES`, one line of JSON each.
//! PLAYER is `waits` (does nothing), `walker` (reads the map only), `numb` (the survivor without eyes and ears), or,
//! for diagnosis and never as a score, `told-` and what it is told: `people`, `things`, `sounds` joined by `+`.

use sandbox_game::battleground::player::Walker;
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (player, first, matches) = (args[1].as_str(), args[2].parse::<u64>().unwrap(), args[3].parse::<u64>().unwrap());
    for seed in first..first + matches {
        let mut game = Battle::new(seed, BattleConfig::default());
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
                let told = player.strip_prefix("told-").unwrap_or("");
                assert!(player == "numb" || !told.is_empty(), "no player '{player}'");
                let has = |what: &str| told.split('+').any(|t| t == what);
                let mut survivor = Survivor::default();
                play_on(&mut game, &mut survivor, &mut Numb, u64::MAX, Told { people: has("people"), things: has("things"), sounds: has("sounds") }, true).expect("lawful acts");
                looks = Some(survivor.looks);
            }
        }
        let mut end = serde_json::to_value(game.truth()).unwrap();
        (end["player"], end["seed"], end["looks"]) = (player.into(), seed.into(), serde_json::to_value(looks).unwrap());
        println!("{end}");
    }
}
