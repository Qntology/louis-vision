//! How well the player's eye sees where it is dark: `battle_dim FIRST COUNT [FOLDER]`. The same places in a room without windows by the light of day, dim, and
//! dim with its lamp on; and before the house by day, at dusk and at night. Each as it is, and lifted in several ways (lifts.rs);
//! run it with `BATTLE_TRY=no-lift` for nothing but the pictures as they are.

use candle_core::Device;
use rayon::prelude::*;
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::kit::{Parts, LAMP, RAIL};
use sandbox_game::battleground::lifts::{lifted_by, middle_light};
use sandbox_game::battleground::senses::{same_way, told_sights, told_ways, Senses, SightKind};
use sandbox_game::battleground::{Battle, BattleConfig, Level};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (first, count): (u64, u64) = (args[1].parse()?, args[2].parse()?);
    let names = ["room, day", "room, dim", "room, lamp", "out, day", "out, dusk", "out, night"];
    let ways_to_lift = [(80.0, 1.0), (80.0, 1.4), (80.0, 2.0), (80.0, 3.0)];
    // Ways right and asked; things and people right, there and invented; and in how many hundredths of the pictures it was dark.
    let all: Vec<Vec<[f32; 9]>> = (first..first + count).into_par_iter().map(|seed| {
        let mut eyes = Learned::own(&Device::Cpu).expect("the eye is inside the program");
        eyes.painted(sandbox_game::battleground::BattleConfig::official_close().drawn());
        let mut sums = vec![[0.0f32; 9]; names.len() * ways_to_lift.len()];
        let mut game = Battle::new(seed, BattleConfig { bots: 1, bots_play: Level::High, ..BattleConfig::official_close() });
        let houses: Vec<_> = game.houses.iter().filter(|h| h.openings.iter().all(|o| !o.window)).take(4).cloned().collect();
        for (n, h) in houses.iter().enumerate() {
            for k in 0..8 {
                let part = [0.3, 0.5, 0.7][k % 3];
                let (x, z) = (h.lo[0] + (h.hi[0] - h.lo[0]) * part, h.lo[1] + (h.hi[1] - h.lo[1]) * (1.0 - part));
                let yaw = k as f32 * std::f32::consts::FRAC_PI_4;
                game.set_down(x, z, yaw);
                game.fighters[0].y = h.floor;
                game.third = k % 2 == 1;
                // Somebody else before it, as far as the room lets him stand.
                let far = game.first_for_feet([x, h.floor + 0.6, z], [yaw.sin(), 0.0, yaw.cos()], 8.0) - 0.5;
                let there = far > 1.8 && k % 4 < 2;
                let other = &mut game.fighters[1];
                (other.x, other.z, other.y, other.alive) = (x + yaw.sin() * far, z + yaw.cos() * far, h.floor, there);
                for i in 0..names.len() {
                    if i == 3 {
                        // Before the house, and he up to sixty metres off.
                        let far = [12.0, 25.0, 40.0, 60.0][k % 4];
                        let (x, z) = (h.hi[0] + 4.0, h.hi[1] + 4.0);
                        game.set_down(x, z, yaw);
                        let (ox, oz) = (x + yaw.sin() * far, z + yaw.cos() * far);
                        let ground = game.land.height(ox, oz);
                        let other = &mut game.fighters[1];
                        (other.x, other.z, other.y, other.alive) = (ox, oz, ground, true);
                    }
                    game.config.dim_rooms = i > 0;
                    game.config.dark = [0.0, 0.0, 0.0, 0.0, 0.5, 1.0][i];
                    (game.fighters[0].armed, game.fighters[0].kit.parts) = (i == 2, Parts::default().with(RAIL, LAMP));
                    game.fighters[0].kit.lamp_on = i == 2;
                    let f = game.frame();
                    let (ways, people, things) = (told_ways(&game), told_sights(&game, SightKind::Person), told_sights(&game, SightKind::Thing));
                    if let Some(folder) = args.get(3).filter(|_| n == 0 && k < 4) {
                        let _ = std::fs::write(format!("{folder}/{seed}_{k}_{i}.ppm"), [format!("P6\n{} {}\n255\n", f.width, f.height).into_bytes(), f.rgb.clone()].concat());
                    }
                    for (w, (below, pale)) in ways_to_lift.into_iter().enumerate() {
                    let (sum, look) = (&mut sums[w * names.len() + i], eyes.look_at_picture(&lifted_by(&f, below, pale)));
                    sum[0] += look.ways.iter().zip(&ways).filter(|(a, b)| same_way(**a, **b)).count() as f32;
                    sum[1] += ways.len() as f32;
                    for (at, kind, truth) in [(2, SightKind::Person, &people), (5, SightKind::Thing, &things)] {
                        let said: Vec<_> = look.sights.iter().filter(|s| s.kind == kind).collect();
                        let hit = |a: &sandbox_game::battleground::senses::Sight, b: &sandbox_game::battleground::senses::Sight| (a.right - b.right).abs() < 0.06 && (a.up - b.up).abs() < 0.09;
                        sum[at] += truth.iter().filter(|t| said.iter().any(|s| hit(s, t))).count() as f32;
                        sum[at + 1] += truth.len() as f32;
                        sum[at + 2] += said.iter().filter(|s| !truth.iter().any(|t| hit(s, t))).count() as f32;
                    }
                    sum[8] += f32::from(u8::from(middle_light(&f) < below)) / 8.0 / houses.len() as f32;
                    }
                }
            }
        }
        sums
    }).collect();
    for (i, name) in names.iter().enumerate() {
        for (w, way) in ways_to_lift.iter().enumerate() {
        let s: Vec<f32> = (0..9).map(|k| all.iter().map(|a| a[w * names.len() + i][k]).sum()).collect();
        println!("{name:10} {way:?} ways {:.3} of {} | people {}/{} invented {} | things {}/{} invented {} | dark {:.2}", s[0] / s[1], s[1], s[2], s[3], s[4], s[5], s[6], s[7], s[8] / count as f32);
        }
    }
    Ok(())
}
