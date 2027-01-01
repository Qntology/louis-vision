//! From the ground to the first rifle with the player's own eyes and ears, on the processor alone: `battle_first_gun SECONDS SEED...`. What it took for a
//! searched house, whether it was in it and what lay there still, is in the log ([BATTLE HOUSE]); every match ends in a line of JSON.
//! GROUND=1: it begins on its feet twelve metres from the wall of a house of a village, with nobody else about. Where one comes down is luck, and moved the
//! time by forty seconds from match to match: sixteen matches said -17 s, and sixteen others +15 s, of the same change.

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
        if std::env::var_os("GROUND").is_some() {
            game.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
            game.fighters[1].alive = true;
            let near = |h: &sandbox_game::battleground::rooms::House| game.houses.iter().filter(|o| (o.lo[0] - h.lo[0]).hypot(o.lo[1] - h.lo[1]) < 60.0).count();
            let villages: Vec<_> = game.houses.iter().filter(|h| near(h) > 4).cloned().collect();
            let h = villages[(seed as usize * 7) % villages.len()].clone();
            let middle = ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
            let at = (0..40).map(|k| (seed + k) as f32 * 0.7).map(|a| (middle.0 + 18.0 * a.sin(), middle.1 + 18.0 * a.cos())).find(|p| game.free(p.0, p.1)).expect("room beside it");
            game.set_down(at.0, at.1, (middle.0 - at.0).atan2(middle.1 - at.1));
            // The other one is far off and stays there.
            let far = (0..4000).map(|k| (((k * 37) % 4000) as f32 + 20.0, ((k * 91) % 4000) as f32 + 20.0)).find(|p| (p.0 - at.0).hypot(p.1 - at.1) > 900.0 && game.free(p.0, p.1)).expect("room far off");
            let y = game.land.surface(far.0, far.1);
            (game.fighters[1].x, game.fighters[1].y, game.fighters[1].z) = (far.0, y, far.1);
        }
        while game.step < 30 * a[0] && !game.over() && !game.player().armed {
            let until = game.step + 1;
            play_on(&mut game, &mut player, &mut senses, until, Told::default(), true).expect("a lawful match");
        }
        let t = game.truth();
        println!("{}", serde_json::json!({"seed": seed, "landed_s": t.landed_s, "rifle_s": t.rifle_s, "alive": game.player().alive, "walked_m": t.walked_m, "ended_s": game.step as f32 / 30.0, "picked_up": t.picked_up, "stuck_s": t.stuck_s, "doors": t.doors_opened, "vaults": t.vaults}));
    });
}
