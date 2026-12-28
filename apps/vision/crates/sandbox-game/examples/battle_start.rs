//! How far the first rifle is: `battle_start FIRST MATCHES`. For every match the way to the nearest house, the nearest rifle and the houses within 150 m.

use sandbox_game::battleground::world::{LootKind, Solid};
use sandbox_game::battleground::{Battle, BattleConfig, Level, StepInput};

fn main() {
    let args: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("FIRST MATCHES")).collect();
    for seed in args[0]..args[0] + args[1] {
        let mut game = Battle::new(seed, BattleConfig { bots_play: Level::High, ..BattleConfig::default() });
        let me = (game.player().x, game.player().z);
        let mut homes: Vec<f32> = game.blocks.iter().filter(|b| b.solid == Solid::Roof).map(|b| ((b.lo[0] + b.hi[0]) / 2.0 - me.0).hypot((b.lo[1] + b.hi[1]) / 2.0 - me.1)).collect();
        homes.sort_by(f32::total_cmp);
        let rifles = |g: &Battle, reach: f32| g.loot.iter().filter(|l| !l.taken && l.kind == LootKind::Rifle && (l.x - me.0).hypot(l.z - me.1) < reach).count();
        let armed = |g: &Battle| g.fighters.iter().skip(1).filter(|f| f.alive && f.armed).count();
        print!("{seed}: nearest house {:.0} m, third {:.0} m, within 150 m {}, rifles within 150 m {}", homes[0], homes[2], homes.iter().filter(|h| **h < 150.0).count(), rifles(&game, 150.0));
        for s in [20, 40, 60] {
            for _ in 0..20 {
                game.act(&[StepInput::wait(30)]).ok();
            }
            print!(" | {s} s: rifles {}, armed bots {}, alive {}", rifles(&game, 150.0), armed(&game), game.alive());
        }
        println!();
    }
}
