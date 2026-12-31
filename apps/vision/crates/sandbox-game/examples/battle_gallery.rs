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
    let config = BattleConfig { green: how != "plain", close: matches!(how, "close" | "strange"), strange: how == "strange", graded: std::env::var_os("GRADED").is_some(), ..BattleConfig::official_like() };
    let new = || {
        let mut game = Battle::new(seed, config);
        game.fighters.iter_mut().skip(1).for_each(|f| (f.x, f.z) = (5.0, 5.0));
        game
    };
    let save = |name: &str, game: &Battle| -> std::io::Result<()> {
        // The quickest of seven: the others say more of what else runs on the computer.
        let mut took: Vec<f32> = (0..7).map(|_| { let t = std::time::Instant::now(); let _ = game.clear_frame(); t.elapsed().as_secs_f32() * 1000.0 }).collect();
        took.sort_by(f32::total_cmp);
        println!("{name}: {:.1} ms", took[0]);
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
        f.raised = f32::from(u8::from(who % 3 == 1));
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
    // Ground, water and sky by themselves.
    let mut game = new();
    let size = game.config.size_m;
    let look = |game: &mut Battle, x: f32, z: f32, yaw: f32, pitch: f32| {
        game.set_down(x, z, yaw);
        game.fighters[0].pitch = pitch;
    };
    let all: Vec<(f32, f32)> = (0..60_000u32).map(|i| (size * (f64::from(i) * 0.754_877_666).fract() as f32, size * (f64::from(i) * 0.569_840_29).fract() as f32)).collect();
    let clear = |game: &Battle, x: f32, z: f32| !game.blocks.iter().any(|b| b.lo[0] < x + 5.0 && b.hi[0] > x - 5.0 && b.lo[1] < z + 5.0 && b.hi[1] > z - 5.0);
    if let Some(&(x, z)) = all.iter().find(|(x, z)| *x < size * 0.12 && (0.7..1.0).contains(&game.land.height(*x, *z)) && game.land.height(x - 25.0, *z) < -1.0 && clear(&game, *x, *z)) {
        look(&mut game, x, z, -1.57, -0.12);
        save("sea", &game)?;
        look(&mut game, x, z, -0.5, -0.35);
        save("sand", &game)?;
    }
    if let Some(&(x, z)) = all.iter().find(|(x, z)| *x > size * 0.2 && *x < size * 0.8 && *z > size * 0.2 && *z < size * 0.8 && (0.4..1.2).contains(&game.land.height(*x, *z)) && clear(&game, *x, *z)) {
        let way = (0..16).map(|k| k as f32 * 0.393).min_by(|a, b| game.land.height(x + a.sin() * 12.0, z + a.cos() * 12.0).total_cmp(&game.land.height(x + b.sin() * 12.0, z + b.cos() * 12.0))).unwrap_or(0.0);
        look(&mut game, x, z, way + 0.6, -0.15);
        save("river", &game)?;
    }
    let (a, b) = (game.land.villages[1], game.land.villages[0]);
    let far = (a.x - b.x).hypot(a.z - b.z);
    let t = (a.r + 12.0) / far;
    look(&mut game, a.x + (b.x - a.x) * t, a.z + (b.z - a.z) * t, (b.x - a.x).atan2(b.z - a.z) + 0.12, -0.18);
    save("road", &game)?;
    let top = all.iter().copied().filter(|(x, z)| clear(&game, *x, *z)).max_by(|a, b| game.land.height(a.0, a.1).total_cmp(&game.land.height(b.0, b.1))).unwrap_or((x, z));
    look(&mut game, top.0, top.1, (size / 2.0 - top.0).atan2(size / 2.0 - top.1), -0.12);
    save("overlook", &game)?;
    // The bare ground under the grass.
    game.green = None;
    let (x, z) = place(&game, Cover::Forest, 4.0);
    look(&mut game, x, z, 0.4, -0.25);
    save("bare_wood", &game)?;
    let (x, z) = place(&game, Cover::Field, 14.0);
    look(&mut game, x, z, 0.9, -0.25);
    save("bare_field", &game)?;
    let steep = |x: f32, z: f32| (game.land.height(x + 3.0, z) - game.land.height(x - 3.0, z)).hypot(game.land.height(x, z + 3.0) - game.land.height(x, z - 3.0)) / 6.0;
    if let Some(&(x, z)) = all.iter().find(|(x, z)| steep(*x, *z) > 0.5 && game.land.height(*x, *z) > 6.0 && clear(&game, *x, *z)) {
        let up = (game.land.height(x + 3.0, z) - game.land.height(x - 3.0, z)).atan2(game.land.height(x, z + 3.0) - game.land.height(x, z - 3.0));
        look(&mut game, x, z, up + 1.0, 0.0);
        save("bare_slope", &game)?;
    }
    // Along a road from its middle, where it is most level.
    let mut game = new();
    let all = game.land.villages.clone();
    let near = |i: usize| (0..i).min_by(|a, b| (all[*a].x - all[i].x).hypot(all[*a].z - all[i].z).total_cmp(&(all[*b].x - all[i].x).hypot(all[*b].z - all[i].z))).unwrap_or(0);
    let ways = (1..all.len()).flat_map(|i| (1..20).map(move |k| (i, k as f32 / 20.0))).map(|(i, t)| (all[i], all[near(i)], t));
    let uneven = |(a, b, t): &(sandbox_game::battleground::land::Village, sandbox_game::battleground::land::Village, f32)| {
        let far = (a.x - b.x).hypot(a.z - b.z);
        let at = |m: f32, side: f32| (a.x + (b.x - a.x) * (t + m / far) + side * (b.z - a.z) / far, a.z + (b.z - a.z) * (t + m / far) - side * (b.x - a.x) / far);
        let high = |m: f32, side: f32| { let (x, z) = at(m, side); game.land.height(x, z) };
        let away = (t * far < a.r + 10.0 || (1.0 - t) * far < b.r + 60.0 || high(0.0, 0.0) < 1.5) as u32 as f32;
        away * 1000.0 + [10.0f32, 25.0, 45.0].iter().map(|m| (high(*m, 0.0) - high(0.0, 0.0)).abs()).sum::<f32>() + (high(10.0, 7.0) - high(10.0, -7.0)).abs()
    };
    if let Some((a, b, t)) = ways.min_by(|p, q| uneven(p).total_cmp(&uneven(q))) {
        look(&mut game, a.x + (b.x - a.x) * t, a.z + (b.z - a.z) * t, (b.x - a.x).atan2(b.z - a.z), -0.16);
        save("road_along", &game)?;
    }
    // The wall of the zone, near and farther off.
    let (x, z) = place(&game, Cover::Field, 26.0);
    look(&mut game, x, z, 0.6, 0.05);
    for (name, far) in [("zone_40m", 40.0f32), ("zone_250m", 250.0)] {
        (game.zone.x, game.zone.z, game.zone.r) = (x, z, far);
        save(name, &game)?;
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

    // On bare ground, where nothing stands before their feet.
    let mut game = new();
    let size = game.config.size_m;
    let (x, z) = (0..400_000u32)
        .map(|i| (size * (0.1 + 0.8 * (f64::from(i) * 0.754_877_666).fract() as f32), size * (0.1 + 0.8 * (f64::from(i) * 0.569_840_29).fract() as f32)))
        .find(|(x, z)| {
            let around = || (-2..=2).flat_map(|a| (0..5).map(move |b| (x + 1.7 * a as f32, z + 2.4 * b as f32)));
            let h = game.land.height(*x, *z);
            h > 0.6 && around().all(|(a, b)| (game.land.height(a, b) - h).abs() < 0.35 && matches!(game.land.cover(a, b), Cover::Sand | Cover::Road)) && !game.blocks.iter().any(|b| b.lo[0] < x + 5.0 && b.hi[0] > x - 5.0 && b.lo[1] < z + 12.0 && b.hi[1] > z - 6.0)
        })
        .unwrap_or_else(|| place(&game, Cover::Sand, 12.0));
    game.set_down(x, z, 0.0);
    let clear = |game: &mut Battle| (1..12).for_each(|k| (game.fighters[k].x, game.fighters[k].z, game.fighters[k].fell) = (5.0, 5.0, None));
    for (k, yaw) in [3.14f32, 3.14, 2.6, 1.57, -1.57, 0.4, 3.9, 0.0].into_iter().enumerate() {
        stand(&mut game, 1 + k, x - 3.5 + k as f32, z + 3.8, yaw, 0);
        game.fighters[1 + k].armed = k != 4;
        game.fighters[1 + k].flash_left = u32::from(k == 2 || k == 3);
        game.fighters[1 + k].gun = k as u8 % 4;
    }
    save("bare_standing_4m", &game)?;
    clear(&mut game);
    for (k, (yaw, stance)) in [(3.14f32, 1), (1.57, 1), (0.5, 1), (-1.57, 2), (3.14, 2), (0.3, 2)].into_iter().enumerate() {
        stand(&mut game, 1 + k, x - 3.4 + 1.3 * k as f32, z + 3.8 + 0.3 * (k % 2) as f32, yaw, stance);
        game.fighters[1 + k].flash_left = u32::from(k == 1);
    }
    game.fighters[0].pitch = -0.12;
    save("bare_low_4m", &game)?;
    clear(&mut game);
    // Two crawl: each in four moments of one double step, one row from the side and one from behind.
    for k in 0..8 {
        stand(&mut game, 1 + k, x - 3.0 + 2.0 * (k % 4) as f32, z + 3.2 + 2.2 * (k / 4) as f32, if k < 4 { 1.57 } else { 0.0 }, 2);
        (game.fighters[1 + k].moving, game.fighters[1 + k].armed, game.fighters[1 + k].gone) = (true, k % 2 == 0, 0.9 * 0.25 * (k % 4) as f32);
    }
    save("bare_crawl_4m", &game)?;
    clear(&mut game);
    (game.third, game.fighters[0].stance) = (true, 2);
    save("own_lying", &game)?;
    (game.fighters[0].moving, game.fighters[0].gone, game.fighters[0].armed) = (true, 0.3, true);
    save("own_crawling", &game)?;
    (game.third, game.fighters[0].stance, game.fighters[0].moving, game.fighters[0].armed) = (false, 0, false, false);
    clear(&mut game);
    for k in 0..6 {
        let far = 3.6 + 2.0 * (k / 3) as f32;
        stand(&mut game, 1 + k, x - 2.6 + 2.4 * (k % 3) as f32, z + far, 0.9 * k as f32, 0);
        game.fighters[1 + k].alive = false;
        game.fighters[1 + k].fell = Some(game.step);
    }
    game.fighters[0].pitch = -0.25;
    save("bare_fallen_4m", &game)?;
    clear(&mut game);
    for (k, kind) in LootKind::ALL.into_iter().chain([LootKind::Scope, LootKind::Rifle, LootKind::Rifle, LootKind::Rifle]).enumerate() {
        let (lx, lz) = (x - 1.6 + 0.8 * (k % 5) as f32, z + 1.8 + 1.0 * (k / 5) as f32);
        game.loot.push(Loot { kind, x: lx, y: game.land.height(lx, lz), z: lz, taken: false, gun: (k % 4) as u8 });
    }
    game.fighters[0].pitch = -0.6;
    save("bare_things_2m", &game)?;
    game.fighters[0].pitch = -0.1;
    game.set_down(x, z - 5.0, 0.0);
    save("bare_things_7m", &game)?;
    game.loot.clear();
    for (k, far) in [12.0f32, 18.0, 25.0, 35.0, 50.0, 50.0, 70.0, 100.0].into_iter().enumerate() {
        stand(&mut game, 1 + k, x + (k as f32 - 3.5) * far * 0.12, z + far, 1.3 * k as f32, usize::from(k == 5));
    }
    game.set_down(x, z, 0.0);
    save("bare_12_to_100m", &game)?;
    clear(&mut game);
    if game.cars.len() > 3 {
        for (k, yaw) in [2.3f32, 0.8, 1.57, 3.0].into_iter().enumerate() {
            (game.cars[k].x, game.cars[k].z, game.cars[k].yaw) = (x - 6.0 + 4.2 * k as f32, z + 8.0 + 1.5 * (k % 2) as f32, yaw);
        }
        save("bare_cars_8m", &game)?;
        (0..4).for_each(|k| (game.cars[k].x, game.cars[k].z) = (5.0, 5.0));
    }
    // One double step in six pictures, seen from the side; the same from above; and in the water.
    for k in 0..6 {
        stand(&mut game, 1 + k, x - 4.0 + 1.6 * k as f32, z + 5.0, 1.57, 0);
        (game.fighters[1 + k].moving, game.fighters[1 + k].armed, game.fighters[1 + k].gone) = (true, k % 3 != 2, 0.45 * k as f32);
    }
    save("bare_running_5m", &game)?;
    (game.fighters[0].y, game.fighters[0].pitch) = (game.fighters[0].y + 5.0, -0.75);
    save("bare_from_above", &game)?;
    clear(&mut game);
    if let Some((x, z)) = (0..200_000u32).map(|i| (size * (f64::from(i) * 0.754_877_666).fract() as f32, size * (f64::from(i) * 0.569_840_29).fract() as f32)).find(|(x, z)| (0..6).all(|k| game.land.swims(*x, z + 2.0 * k as f32))) {
        game.set_down(x, z, 0.0);
        game.fighters[0].y = -0.6;
        for k in 0..4 {
            stand(&mut game, 1 + k, x - 2.5 + 1.7 * k as f32, z + 4.0 + k as f32, 1.1 * k as f32, 0);
            (game.fighters[1 + k].y, game.fighters[1 + k].swims, game.fighters[1 + k].gone) = (-1.35, true, k as f32 * 0.5);
        }
        save("bare_swimming", &game)?;
    }
    clear(&mut game);
    // Heads near by, from before, aside and behind.
    game.set_down(x, z, 0.0);
    for (k, yaw) in [3.14f32, 2.6, 3.7, 1.57, 0.3].into_iter().enumerate() {
        stand(&mut game, 1 + k, x - 1.2 + 0.6 * k as f32, z + 2.0, yaw, 0);
        (game.fighters[1 + k].moving, game.fighters[1 + k].helmet, game.fighters[1 + k].raised, game.fighters[1 + k].swims) = (false, false, 0.0, false);
    }
    save("bare_heads_2m", &game)?;
    for k in 0..5 {
        stand(&mut game, 6 + k, x - 1.2 + 0.6 * k as f32, z + 2.0, 3.0, 0);
        (game.fighters[6 + k].moving, game.fighters[6 + k].helmet, game.fighters[6 + k].raised) = (false, k == 4, 0.0);
        (game.fighters[1 + k].x, game.fighters[1 + k].z) = (5.0, 5.0);
    }
    save("bare_more_heads_2m", &game)?;
    clear(&mut game);
    Ok(())
}
