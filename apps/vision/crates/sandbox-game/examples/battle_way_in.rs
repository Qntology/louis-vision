//! How well windows and shut doors are found in a picture by rules alone: `battle_way_in SEED LOOKS [streamed] [FOLDER]`. The player is set down before
//! a house or in one and looks at a wall; the ways are told, the picture is as he sees it.

use sandbox_game::battleground::senses::told_ways;
use sandbox_game::battleground::video::streamed;
use sandbox_game::battleground::way_in::ways_in;
use sandbox_game::battleground::world::turn_between;
use sandbox_game::battleground::{Battle, BattleConfig};
use sandbox_world::rng::Rng;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (seed, looks): (u64, u32) = (args[1].parse().expect("SEED"), args[2].parse().expect("LOOKS"));
    let through = args.iter().any(|a| a == "streamed");
    let folder = args.get(3).filter(|a| *a != "streamed").or(args.get(4));
    let mut game = Battle::new(seed, BattleConfig { bots: 1, ..BattleConfig::official_close() });
    let mut rng = Rng::new(seed ^ 0x77_6179);
    // Of windows and of doors: there, found of those, said. Outside and inside.
    let mut count = [[[0u32; 3]; 2]; 2];
    let mut done = 0;
    while done < looks {
        let h = game.houses[rng.below(game.houses.len() as u32) as usize].clone();
        let inside = done % 2 == 1;
        let (x, z) = if inside {
            (rng.range_f32(h.lo[0] + 0.6, h.hi[0] - 0.6), rng.range_f32(h.lo[1] + 0.6, h.hi[1] - 0.6))
        } else {
            (rng.range_f32(h.lo[0] - 6.0, h.hi[0] + 6.0), rng.range_f32(h.lo[1] - 6.0, h.hi[1] + 6.0))
        };
        let within = x > h.lo[0] - 0.5 && x < h.hi[0] + 0.5 && z > h.lo[1] - 0.5 && z < h.hi[1] + 0.5;
        if !inside && within || !game.free(x, z) {
            continue;
        }
        let yaw = if inside { rng.range_f32(-3.1, 3.1) } else { ((h.lo[0] + h.hi[0]) / 2.0 - x).atan2((h.lo[1] + h.hi[1]) / 2.0 - z) + rng.range_f32(-0.4, 0.4) };
        game.set_down(x, z, yaw);
        game.third = false;
        done += 1;
        let frame = if through { streamed(&game.clear_frame(), 10.0) } else { game.clear_frame() };
        let ways = told_ways(&game);
        let found = ways_in(&frame, &ways, game.focal());
        let eye = game.player().eye();
        // What is truly there: whole in the picture, not too far and not too much from the side.
        let there = h.openings.iter().filter(|o| o.storey == 0 && (o.window || game.door_shut(o))).filter_map(|o| {
            let (dx, dz) = (o.at[0] - eye[0], o.at[2] - eye[2]);
            let (far, right) = (dx.hypot(dz), turn_between(yaw, dx.atan2(dz)));
            let facing = turn_between(o.out + if inside { 0.0 } else { std::f32::consts::PI }, dx.atan2(dz)).abs();
            let clear = !game.blocked(eye, [o.at[0] - 0.25 * dx / far, o.at[1], o.at[2] - 0.25 * dz / far]);
            ((1.2..7.5).contains(&far) && facing < 0.9 && right.abs() + (1.2 / far).atan() < 0.75 && clear).then_some((o.window, right, far, turn_between(yaw, o.out + if inside { 0.0 } else { std::f32::consts::PI })))
        }).collect::<Vec<_>>();
        // What is said counts as right also for one that is not wholly in the picture.
        let real = |w: &sandbox_game::battleground::way_in::WayIn| h.openings.iter().chain(game.houses.iter().flat_map(|h| &h.openings)).any(|o| {
            let (dx, dz) = (o.at[0] - eye[0], o.at[2] - eye[2]);
            o.window == w.window && (dx - w.metres * (yaw + w.right).sin()).hypot(dz - w.metres * (yaw + w.right).cos()) < 1.0
        });
        for (k, window) in [(0, true), (1, false)] {
            let c = &mut count[usize::from(inside)][k];
            c[2] += found.iter().filter(|w| w.window == window).count() as u32;
            c[0] += found.iter().filter(|w| w.window == window && real(w)).count() as u32;
            c[1] += there.iter().filter(|t| t.0 == window).count() as u32;
        }
        if let Some(folder) = folder.filter(|_| done <= 40) {
            println!("{done}: there {there:.2?} found {found:.2?}");
            std::fs::write(format!("{folder}/look_{done:02}.ppm"), [format!("P6 {} {} 255\n", frame.width, frame.height).into_bytes(), frame.rgb].concat()).expect("the folder is there");
        }
    }
    for (side, c) in ["outside", "inside"].iter().zip(count) {
        println!("{side}: windows {} right of {} said, {} wholly in the picture; shut doors {} right of {} said, {} in the picture", c[0][0], c[0][2], c[0][1], c[1][0], c[1][2], c[1][1]);
    }
}
