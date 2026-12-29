//! The same scenes of our own island, to look at and to set two ways of drawing beside each other: `battle_gallery FOLDER [plain|green|close|strange] [SEED]`.
//! People at every stance and distance, a street, a house from outside and inside, a wood, a field, water, a car, things on the ground.

use std::io::Write;

use sandbox_game::battleground::land::Cover;
use sandbox_game::battleground::world::{Loot, LootKind};
use sandbox_game::battleground::{Battle, BattleConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let (folder, how) = (std::path::PathBuf::from(&args[1]), args.get(2).map_or("plain", String::as_str));
    let seed: u64 = args.get(3).map_or(Ok(7001), |s| s.parse())?;
    std::fs::create_dir_all(&folder)?;
    let config = BattleConfig { green: how != "plain", close: matches!(how, "close" | "strange"), strange: how == "strange", ..BattleConfig::official_like() };
    let new = || {
        let mut game = Battle::new(seed, config);
        game.fighters.iter_mut().skip(1).for_each(|f| (f.x, f.z) = (5.0, 5.0));
        game
    };
    let save = |name: &str, game: &Battle| -> std::io::Result<()> {
        let f = game.clear_frame();
        let mut out = std::fs::File::create(folder.join(format!("{name}.ppm")))?;
        write!(out, "P6\n{} {}\n255\n", f.width, f.height)?;
        out.write_all(&f.rgb)
    };
    // The first dry place of a kind with nothing solid within some metres before it.
    let place = |game: &Battle, want: Cover, free: f32| -> (f32, f32) {
        let size = game.config.size_m;
        (0..200_000u32)
            .map(|i| (size * (0.15 + 0.7 * (f64::from(i) * 0.754_877_666).fract() as f32), size * (0.15 + 0.7 * (f64::from(i) * 0.569_840_29).fract() as f32)))
            .find(|(x, z)| {
                let flat = game.land.height(*x, *z) > 1.5 && (game.land.height(*x, z + 20.0) - game.land.height(*x, *z)).abs() < 1.0;
                flat && game.land.cover(*x, *z) == want && !game.blocks.iter().any(|b| b.lo[0] < x + free * 0.6 && b.hi[0] > x - free * 0.6 && b.lo[1] < z + free && b.hi[1] > z - 2.0)
            })
            .expect("there is such a place")
    };
    let stand = |game: &mut Battle, who: usize, x: f32, z: f32, yaw: f32, stance: usize| {
        let y = game.land.height(x, z);
        let f = &mut game.fighters[who];
        (f.x, f.y, f.z, f.yaw, f.stance, f.alive) = (x, y, z, yaw, stance, true);
        (f.armed, f.vest, f.helmet, f.moving) = (who % 5 != 4, who % 2 == 0, who % 3 == 0, stance == 0 && who % 2 == 1);
    };

    let mut game = new();
    let (x, z) = place(&game, Cover::Field, 26.0);
    game.set_down(x, z, 0.0);
    for (k, yaw) in [0.0f32, 0.8, 1.57, 2.4, 3.14, 4.7].into_iter().enumerate() {
        stand(&mut game, 1 + k, x - 3.0 + 1.2 * k as f32, z + 5.0, yaw, 0);
    }
    save("people_standing_5m", &game)?;
    for (k, yaw) in [0.0f32, 0.8, 1.57, 3.14, 4.0, 1.57].into_iter().enumerate() {
        stand(&mut game, 1 + k, x - 3.4 + 1.4 * k as f32, z + 5.5, yaw, if k < 3 { 1 } else { 2 });
    }
    save("people_low_5m", &game)?;
    for (k, far) in [10.0f32, 15.0, 20.0, 25.0, 40.0, 60.0].into_iter().enumerate() {
        stand(&mut game, 1 + k, x + (k as f32 - 2.5) * far * 0.2, z + far, 1.2 * k as f32, 0);
    }
    save("people_10_to_60m", &game)?;
    for k in 1..8 {
        stand(&mut game, k, 5.0, 5.0, 0.0, 0);
    }
    for (k, kind) in LootKind::ALL.into_iter().chain([LootKind::Scope]).enumerate() {
        let (lx, lz) = (x - 1.6 + 0.8 * (k % 5) as f32, z + 2.4 + 1.2 * (k / 5) as f32);
        game.loot.push(Loot { kind, x: lx, y: game.land.height(lx, lz), z: lz, taken: false, gun: 0 });
    }
    game.fighters[0].pitch = -0.35;
    save("things_3m", &game)?;
    game.fighters[0].pitch = 0.0;
    game.third = true;
    save("own_back", &game)?;

    let mut game = new();
    let house = game.houses.iter().filter(|h| h.storeys == 2).nth(1).cloned().expect("a house of two storeys");
    let (mx, mz) = ((house.lo[0] + house.hi[0]) / 2.0, (house.lo[1] + house.hi[1]) / 2.0);
    for (name, far) in [("house_9m", 9.0f32), ("house_25m", 25.0)] {
        game.set_down(mx - 3.0, house.lo[1] - far, 0.12);
        save(name, &game)?;
    }
    game.set_down(mx, mz, 0.6);
    game.fighters[0].y = house.floor;
    save("house_inside", &game)?;
    let v = game.land.villages[0];
    game.set_down(v.x - v.r * 0.9, v.z - v.r * 0.4, 1.2);
    save("village", &game)?;

    let mut game = new();
    let (x, z) = place(&game, Cover::Forest, 4.0);
    game.set_down(x, z, 0.4);
    stand(&mut game, 1, x + 4.0, z + 14.0, 2.5, 0);
    stand(&mut game, 2, x - 3.0, z + 18.0, 1.0, 1);
    save("wood", &game)?;
    let (x, z) = place(&game, Cover::Field, 14.0);
    game.set_down(x, z, 0.9);
    save("field", &game)?;
    let (x, z) = place(&game, Cover::Sand, 6.0);
    let to = (game.config.size_m / 2.0 - x).atan2(game.config.size_m / 2.0 - z);
    game.set_down(x, z, to + std::f32::consts::PI);
    save("shore", &game)?;
    if let Some(car) = game.cars.first() {
        let (cx, cz) = (car.x, car.z);
        game.set_down(cx - 5.0, cz - 6.0, 0.7);
        save("car_8m", &game)?;
    }

    // Houses, one after the other, from a corner with nothing between; rooms with stairs; and rocks.
    let mut game = new();
    let homes = game.houses.clone();
    let clear = |game: &Battle, x: f32, z: f32, to: [f32; 3]| {
        let eye = [x, game.land.height(x, z) + 1.6, z];
        let way: [f32; 3] = std::array::from_fn(|k| to[k] - eye[k]);
        let far = way.iter().map(|v| v * v).sum::<f32>().sqrt();
        eye[1] > 2.0 && game.first_block(eye, way.map(|v| v / far), far) > far - 9.0 && !game.blocks.iter().any(|b| x > b.lo[0] - 0.8 && x < b.hi[0] + 0.8 && z > b.lo[1] - 0.8 && z < b.hi[1] + 0.8)
    };
    let mut shown = 0;
    for (i, h) in homes.iter().enumerate().step_by(7) {
        let (mx, mz) = ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
        let turn = i as f32 * 1.3;
        let far = [15.0f32, 21.0, 34.0][shown % 3];
        let (x, z) = (mx - turn.sin() * far, mz - turn.cos() * far);
        if shown == 12 || !clear(&game, x, z, [mx, h.floor + 2.0, mz]) {
            continue;
        }
        game.set_down(x, z, turn);
        game.fighters[0].pitch = 0.08;
        save(&format!("home_{shown:02}"), &game)?;
        shown += 1;
    }
    for (k, h) in homes.iter().filter(|h| h.stairs.is_some()).step_by(5).take(4).enumerate() {
        let (foot, head) = h.stairs.expect("asked for");
        let (mx, mz) = ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
        // From below across the room, or from above.
        let (x, z) = (mx * 1.6 - foot[0] * 0.6, mz * 1.6 - foot[2] * 0.6);
        game.set_down(x, z, (head[0] - x).atan2(head[2] - z));
        game.fighters[0].y = if k % 2 == 0 { h.floor } else { head[1] };
        save(&format!("room_{k}"), &game)?;
    }
    let rocks: Vec<_> = game.blocks.iter().filter(|b| b.solid == sandbox_game::battleground::world::Solid::Rock && b.hi[0] - b.lo[0] > 2.2).copied().collect();
    let mut shown = 0;
    for (i, b) in rocks.iter().enumerate().step_by(11) {
        let (mx, mz) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0);
        let (turn, far) = (i as f32 * 0.9, [5.0f32, 9.0, 16.0, 6.0][shown % 4]);
        let (x, z) = (mx - turn.sin() * far, mz - turn.cos() * far);
        if shown == 4 || !clear(&game, x, z, [mx, b.y[1], mz]) {
            continue;
        }
        game.set_down(x, z, turn);
        game.fighters[0].pitch = -0.1;
        save(&format!("rock_{shown}"), &game)?;
        shown += 1;
    }
    // A village from above, as one comes down on it.
    let v = game.land.villages[1];
    game.set_down(v.x - v.r - 30.0, v.z - 14.0, 1.4);
    game.fighters[0].y += 22.0;
    game.fighters[0].pitch = -0.25;
    save("village_above", &game)?;
    game.set_down(v.x - v.r - 75.0, v.z, 1.57);
    game.fighters[0].y += 4.0;
    save("village_far", &game)?;
    Ok(())
}
