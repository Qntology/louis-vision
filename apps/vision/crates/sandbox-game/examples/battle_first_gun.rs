//! From the ground to the first rifle with the player's own eyes and ears, on the processor alone: `battle_first_gun SECONDS SEED...`. What it took for a
//! searched house, whether it was in it and what lay there still, is in the log ([BATTLE HOUSE]); every match ends in a line of JSON.

use candle_core::Device;
use rayon::prelude::*;
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::{Battle, BattleConfig, Level};

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("SECONDS SEED...")).collect();
    a[1..].par_iter().for_each(|&seed| {
        let config = BattleConfig { bots_play: Level::High, streamed: true, ..BattleConfig::official_close() };
        let (mut game, mut player) = (Battle::new(seed, config), Survivor::of(&config));
        let mut senses = Learned::own(&Device::Cpu).expect("the eyes inside the program");
        // As many steps go by while it looks and thinks as on the machine the matches are measured on.
        player.thinks = 3;
        while game.step < 30 * a[0] && !game.over() && !game.player().armed {
            let until = game.step + 1;
            play_on(&mut game, &mut player, &mut senses, until, Told::default(), true).expect("a lawful match");
        }
        let t = game.truth();
        println!("{}", serde_json::json!({"seed": seed, "landed_s": t.landed_s, "rifle_s": t.rifle_s, "alive": game.player().alive, "ended_s": game.step as f32 / 30.0, "picked_up": t.picked_up, "stuck_s": t.stuck_s, "doors": t.doors_opened, "vaults": t.vaults}));
    });
}
