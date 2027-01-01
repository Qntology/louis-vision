//! How far off the band on somebody's arm tells his side: `battle_armbands FIRST_SEED PEOPLE [PART OF A NAME]`. For every distance, light and way of looking so many
//! people of all six sides are put before the player, and his pictures are read by [`armband::worn_by_somebody`], which knows where somebody stands and not how
//! far he is. DUMP=folder keeps the pictures. One line for each: how many were read right, wrongly and not at all; and of as many who wear no band how many were given a side.

use rayon::prelude::*;

use sandbox_game::battleground::armband::{worn_by, worn_by_somebody, Read};
use sandbox_game::battleground::bodycam_eyes::{for_the_eye, level_on};
use sandbox_game::battleground::kit::{Parts, LAMP, RAIL};
use sandbox_game::battleground::look::Style;
use sandbox_game::battleground::senses::{people_shown, turn_to};
use sandbox_game::battleground::video::streamed;
use sandbox_game::battleground::wear::{Before, NIGHT};
use sandbox_game::battleground::{Battle, BattleConfig};

#[derive(Clone, Copy, PartialEq)]
enum By {
    Eye,
    Stream,
    Chest,
    ChestStream,
}

struct Case {
    name: &'static str,
    dark: f32,
    overcast: Option<bool>,
    lamp: bool,
    tube: u8,
    by: By,
}

fn look(case: &Case, seed: u64, far: f32, side: u8) -> Option<(Read, Read)> {
    let grey = |s: u64| Style::of(s, false).skylight[0] > 0.388;
    let seed = case.overcast.map_or(Some(seed), |want| (0..40).map(|k| seed * 41 + k).find(|s| grey(*s) == want)).unwrap_or(seed);
    let chest = matches!(case.by, By::Chest | By::ChestStream);
    let mut b = Battle::new(seed, BattleConfig { size_m: 400.0, bots: 1, dark: case.dark, body_camera: chest, like: false, streamed: false, ..BattleConfig::field() });
    b.third = false;
    b.loot.clear();
    // Somewhere on the island as it is, where he can be seen.
    let odd = |k: u32| (sandbox_world::rng::hash2(seed, k as i32, 7) & 0xffff) as f32 / 65535.0;
    for n in 0..60u32 {
        let (x, z, way) = (60.0 + 280.0 * odd(n * 5), 60.0 + 280.0 * odd(n * 5 + 1), odd(n * 5 + 2) * 6.28);
        let aside = if case.lamp { 0.0 } else { (odd(n * 5 + 3) - 0.5) * 0.9 };
        let (tx, tz) = (x + (way + aside).sin() * far, z + (way + aside).cos() * far);
        if !(20.0..380.0).contains(&tx) || !(20.0..380.0).contains(&tz) || !b.free(x, z) || !b.free(tx, tz) || b.land.height(x, z) < 0.6 || b.land.height(tx, tz) < 0.6 {
            continue;
        }
        b.set_down(x, z, way);
        let y = b.land.surface(tx, tz);
        let him = &mut b.fighters[1];
        (him.x, him.y, him.z, him.yaw, him.stance, him.alive, him.side) = (tx, y, tz, odd(n * 5 + 4) * 6.28, usize::from(odd(n * 5 + 2) > 0.7), true, side);
        (him.armed, him.vest, him.helmet) = (true, seed % 2 == 0, seed % 3 == 0);
        let me = &mut b.fighters[0];
        me.pitch = 0.0;
        if case.lamp {
            (me.armed, me.mag) = (true, 30);
            me.kit.parts = Parts::default().with(RAIL, LAMP);
            me.kit.lamp_on = true;
        }
        if case.tube > 0 {
            (me.helmet, me.worn.helmet, me.helmet_left) = (true, 2, 150.0);
            me.kit.gear.has[NIGHT] = case.tube;
            (me.kit.gear.charge, me.kit.gear.before) = (90_000, Before::Night);
        }
        let Some(shown) = people_shown(&b).into_iter().find(|s| s.who == 1 && s.part > 0.45) else { continue };
        let frame = b.clear_frame();
        let frame = if matches!(case.by, By::Stream | By::ChestStream) { streamed(&frame, 10.0) } else { frame };
        let (frame, at) = if chest {
            let (right, up) = turn_to(&b, shown.x, shown.y);
            (for_the_eye(&frame, &level_on(&frame)?, 0.0), (512.0 + 512.0 * right.tan(), 288.0 - 512.0 * up.tan() / right.cos()))
        } else {
            (frame, (shown.x, shown.y))
        };
        // An eye puts him a few points beside where he is.
        let at = (at.0 + (odd(n + 400) - 0.5) * 0.25 * 512.0 / far, at.1 + (odd(n + 401) - 0.5) * 0.2 * 512.0 / far);
        if let Ok(folder) = std::env::var("DUMP") {
            // The pictures themselves, to look at and to weigh other ways of reading: what is about him, and where he is in it.
            let m = 512.0 / far;
            let (x0, y0) = ((at.0 - 1.7 * m).max(0.0) as u32, (at.1 - 1.1 * m).max(0.0) as u32);
            let (x1, y1) = (((at.0 + 1.7 * m) as u32).min(frame.width), ((at.1 + 1.3 * m) as u32).min(frame.height));
            let rgb: Vec<u8> = (y0..y1).flat_map(|y| (x0..x1).map(move |x| (x, y))).flat_map(|(x, y)| frame.pixel(x, y)).collect();
            let name = format!("{folder}/{}_{far}_{side}_{seed}_{:.1}_{:.1}.ppm", case.name.replace(", ", "-").replace(' ', "-"), at.0 - x0 as f32, at.1 - y0 as f32);
            std::fs::write(name, [format!("P6 {} {} 255\n", x1 - x0, y1 - y0).into_bytes(), rgb].concat()).expect("the folder is there");
        }
        let stream = matches!(case.by, By::Stream | By::ChestStream);
        return Some((worn_by(&frame, at, 512.0 / far, stream), worn_by_somebody(&frame, at, 512.0, stream)));
    }
    None
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (first, people) = (args[1].parse::<u64>().expect("a seed"), args[2].parse::<u64>().expect("how many"));
    let case = |name, dark, overcast, lamp, tube, by| Case { name, dark, overcast, lamp, tube, by };
    let mut all = vec![
        case("sun", 0.0, Some(false), false, 0, By::Eye),
        case("clouds", 0.0, Some(true), false, 0, By::Eye),
        case("dusk", 0.5, None, false, 0, By::Eye),
        case("night, own lamp", 1.0, None, true, 0, By::Eye),
        case("day, chest camera", 0.0, None, false, 0, By::Chest),
        case("day, chest camera, stream", 0.0, None, false, 0, By::ChestStream),
        case("dusk, chest camera, stream", 0.5, None, false, 0, By::ChestStream),
        case("day, stream", 0.0, None, false, 0, By::Stream),
        case("night", 1.0, None, false, 0, By::Eye),
        case("night, own lamp, chest camera", 1.0, None, true, 0, By::Chest),
        case("night, green tube", 1.0, None, false, 2, By::Eye),
        case("night, white tube", 1.0, None, false, 3, By::Eye),
        case("night, warmth", 1.0, None, false, 5, By::Eye),
    ];
    if let Some(part) = args.get(3) {
        all.retain(|c| c.name.contains(part.as_str()));
    }
    println!("{:32} {:>5} | {:>6} {:>6} {:>8} | no band: {:>4} {:>6} | by its true distance: right, wrong", "", "m", "right", "wrong", "unknown", "of", "named");
    for case in &all {
        for far in [5.0f32, 10.0, 20.0, 30.0, 40.0] {
            let reads: Vec<(u8, Read, Read)> = (0..people).into_par_iter().filter_map(|k| { let side = (k % 7) as u8; look(case, first + k, far, side).map(|(known, r)| (side, known, r)) }).collect();
            let (with, without): (Vec<_>, Vec<_>) = reads.iter().partition(|r| r.0 > 0);
            let n = |f: &dyn Fn(&&(u8, Read, Read)) -> bool| with.iter().filter(|r| f(r)).count();
            let (right, wrong) = (n(&|r| r.2.side == Some(r.0)), n(&|r| r.2.side.is_some_and(|s| s != r.0)));
            let each: Vec<String> = (1..=6u8).map(|s| format!("{}/{}/{}", with.iter().filter(|r| r.0 == s && r.2.side == Some(s)).count(), with.iter().filter(|r| r.0 == s && r.2.side.is_some_and(|k| k != s)).count(), with.iter().filter(|r| r.0 == s).count())).collect();
            println!("{:32} {far:5.0} | {right:6} {wrong:6} {:8} | {:13} {:6} | {:4} {:4} | {}", case.name, with.len() - right - wrong, without.len(), without.iter().filter(|r| r.2.side.is_some()).count(), n(&|r| r.1.side == Some(r.0)), n(&|r| r.1.side.is_some_and(|s| s != r.0)), each.join(" "));
        }
    }
}
