//! Whole matches of the `battleground` by a player: `battle_matches PLAYER FIRST_SEED MATCHES`, one line of JSON each.
//! PLAYER is `waits` (does nothing) or `walker`.

use sandbox_game::battleground::player::Walker;
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (player, first, matches) = (args[1].as_str(), args[2].parse::<u64>().unwrap(), args[3].parse::<u64>().unwrap());
    for seed in first..first + matches {
        let mut game = Battle::new(seed, BattleConfig::default());
        let mut walker = Walker::default();
        while !game.over() {
            let act = match player {
                "waits" => vec![StepInput::wait(60)],
                "walker" => walker.decide(&game.frame()),
                other => panic!("no player '{other}'"),
            };
            game.act(&act).expect("a lawful act");
        }
        let mut end = serde_json::to_value(game.truth()).unwrap();
        (end["player"], end["seed"]) = (player.into(), seed.into());
        println!("{end}");
    }
}
