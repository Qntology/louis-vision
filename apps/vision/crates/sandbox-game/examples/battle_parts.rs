//! Parts, lamps and dark rooms to look at: `battle_parts pictures SEED FOLDER [NAMES]` writes one picture a scene; `battle_parts contrast FIRST TIMES` says how far
//! somebody stands out from what is about him, by day, at dusk and at night, in the open and in rooms without windows, without and with a lamp;
//! `battle_parts draw FIRST LOOKS` sets the time of a picture with all of this beside that without, from the same places among houses.

use std::io::Write;

use sandbox_game::battleground::kit::{Find, Lying, Parts, Piece, KINDS};
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::senses::{pixel_of, turn_by, Senses, SightKind};
use sandbox_game::battleground::view::focal;
use sandbox_game::battleground::world::Cloud;
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};
use sandbox_game::render::GameFrame;

fn island(seed: u64, dark: f32) -> Battle {
    let mut g = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 3, like: false, dark, ..BattleConfig::official_close() });
    g.config.like = true;
    g.fighters.iter_mut().skip(1).for_each(|f| (f.x, f.z) = (5.0, 5.0));
    let me = &mut g.fighters[0];
    (me.armed, me.mag, me.spare) = (true, 30, 60);
    g
}

/// Puts one of the others somewhere, looking some way.
fn put(g: &mut Battle, i: usize, at: [f32; 3], yaw: f32) {
    let f = &mut g.fighters[i];
    (f.x, f.y, f.z, f.yaw, f.pitch, f.armed, f.mag, f.raised, f.health) = (at[0], at[1], at[2], yaw, 0.0, true, 30, 1.0, 100.0);
    f.kit.parts = Parts([1, 2, 1, 1, 1]);
}

/// A house without windows, or one with: before its first door, looking in.
fn house(g: &Battle, shut: bool, nth: usize) -> Option<([f32; 3], f32, [f32; 3])> {
    let all = g.houses.iter().filter(|h| h.storeys == 1 && h.openings.iter().any(|o| o.window) != shut);
    let h = all.filter(|h| h.openings.iter().any(|o| !o.window)).nth(nth)?;
    let o = h.openings.iter().find(|o| !o.window)?;
    let middle = [(h.lo[0] + h.hi[0]) / 2.0, h.floor, (h.lo[1] + h.hi[1]) / 2.0];
    Some((o.at, (middle[0] - o.at[0]).atan2(middle[2] - o.at[2]), middle))
}

fn look(g: &mut Battle, at: [f32; 3], yaw: f32) {
    g.set_down(at[0], at[2], yaw);
    g.fighters[0].y = at[1];
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "contrast" {
        return contrast(args[2].parse()?, args[3].parse()?);
    }
    if args[1] == "draw" {
        return draw(args[2].parse()?, args[3].parse()?);
    }
    let (seed, folder) = (args[2].parse::<u64>()?, std::path::PathBuf::from(&args[3]));
    let wanted = |name: &str| args.get(4).is_none_or(|n| n.split(',').any(|n| name.starts_with(n)));
    std::fs::create_dir_all(&folder)?;
    let save = |name: &str, f: &GameFrame| -> std::io::Result<()> {
        let mut out = std::fs::File::create(folder.join(format!("{name}.ppm")))?;
        write!(out, "P6\n{} {}\n255\n", f.width, f.height)?;
        out.write_all(&f.rgb)
    };
    for (name, dark, shut) in [("room_day", 0.0, true), ("room_dusk", 0.5, false), ("room_night", 1.0, false)] {
        if !wanted(name) { continue; }
        let mut g = island(seed, dark);
        let (door, yaw, middle) = house(&g, shut, 1).ok_or("no such house")?;
        put(&mut g, 1, [middle[0] + 1.2 * yaw.cos(), middle[1], middle[2] - 1.2 * yaw.sin()], yaw + 2.6);
        let back = [door[0] - 0.5 * yaw.sin(), middle[1], door[2] - 0.5 * yaw.cos()];
        look(&mut g, back, yaw);
        g.fighters[0].kit.parts = Parts([1, 0, 0, 0, 1]);
        for (k, on) in [("off", false), ("on", true)] {
            g.fighters[0].kit.lamp_on = on;
            save(&format!("{name}_{k}"), &g.frame())?;
        }
        // From inside, the doors as they are.
        look(&mut g, [middle[0] - 2.0 * yaw.sin(), middle[1], middle[2] - 2.0 * yaw.cos()], yaw + 0.3);
        for (k, on) in [("in_off", false), ("in_on", true)] {
            g.fighters[0].kit.lamp_on = on;
            save(&format!("{name}_{k}"), &g.frame())?;
        }
    }
    for (name, dark) in [("open_day", 0.0), ("open_dusk", 0.5), ("open_night", 1.0)] {
        if !wanted(name) { continue; }
        let mut g = island(seed, dark);
        let v = g.land.villages[0];
        let from = (0..400).map(|k| (v.x + v.r * 1.2 * (k as f32 * 0.7).sin(), v.z + v.r * 1.2 * (k as f32 * 0.7).cos())).find(|p| g.free(p.0, p.1) && g.land.height(p.0, p.1) > 1.0 && (1..12).all(|m| { let t = m as f32 / (v.r * 1.2); let q = (p.0 + (v.x - p.0) * t, p.1 + (v.z - p.1) * t); (g.land.height(q.0, q.1) - g.land.height(p.0, p.1)).abs() < 0.5 && g.free(q.0, q.1) })).ok_or("no place")?;
        let yaw = (v.x - from.0).atan2(v.z - from.1);
        let at = [from.0, g.land.height(from.0, from.1), from.1];
        look(&mut g, at, yaw);
        for (i, far, aside) in [(1, 9.0f32, 0.32f32), (2, 18.0, 0.12), (3, 35.0, -0.08)] {
            let (x, z) = (from.0 + (yaw + aside).sin() * far, from.1 + (yaw + aside).cos() * far);
            let y = g.land.surface(x, z);
            put(&mut g, i, [x, y, z], yaw + 3.14 + aside);
        }
        g.fighters[0].kit.parts = Parts([0, 0, 0, 0, 1]);
        save(&format!("{name}_off"), &g.frame())?;
        g.fighters[0].kit.lamp_on = true;
        save(&format!("{name}_on"), &g.frame())?;
        // One of them looks this way with his own on, for a step and for a while.
        g.fighters[0].kit.lamp_on = false;
        let to = g.fighters[2].clone();
        (g.fighters[2].kit.lamp_on, g.fighters[2].kit.parts) = (true, Parts([1, 0, 0, 0, 1]));
        save(&format!("{name}_glare"), &g.frame())?;
        let mut near = g.clone();
        let (x, z) = (from.0 + (yaw + 0.05).sin() * 7.0, from.1 + (yaw + 0.05).cos() * 7.0);
        let y = near.land.surface(x, z);
        put(&mut near, 2, [x, y, z], yaw + 3.19);
        near.fighters[2].kit.lamp_on = true;
        near.fighters[0].kit.dazzled = 0.0;
        near.blinds_for(12);
        save(&format!("{name}_blind"), &near.frame())?;
        near.fighters[2].kit.lamp_on = false;
        near.blinds_for(15);
        save(&format!("{name}_after"), &near.frame())?;
        if dark > 0.9 {
            g.clouds.push(Cloud { at: [(from.0 + to.x) / 2.0, g.land.surface(to.x, to.z) + 1.5, (from.1 + to.z) / 2.0], age: 300 });
            g.fighters[2].kit.lamp_on = false;
            g.fighters[0].kit.lamp_on = true;
            save("open_night_smoke", &g.frame())?;
        }
    }
    if wanted("corner") {
        // A lamp behind the corner of a house: only what it lights is seen.
        let mut g = island(seed, 1.0);
        let h = g.houses.iter().find(|h| h.storeys == 1 && h.lo[0] > 60.0).ok_or("no house")?.clone();
        let y = |g: &Battle, x: f32, z: f32| g.land.surface(x, z);
        let him = (h.hi[0] + 2.0, h.hi[1] - 1.0);
        let at = [him.0, y(&g, him.0, him.1), him.1];
        put(&mut g, 1, at, 0.35);
        g.fighters[1].kit.lamp_on = true;
        let me = (h.lo[0] + 2.0, h.hi[1] + 7.0);
        let at = [me.0, y(&g, me.0, me.1), me.1];
        look(&mut g, at, 1.55);
        save("corner", &g.frame())?;
    }
    if wanted("ground") {
        let mut g = island(seed, 0.0);
        let (_, _, middle) = house(&g, false, 1).ok_or("no house")?;
        look(&mut g, [middle[0], middle[1], middle[2] - 2.2], 0.0);
        g.fighters[0].pitch = -0.5;
        g.loot.clear();
        g.lying.clear();
        let mut n = 0;
        for (slot, kinds) in KINDS.iter().enumerate() {
            for kind in 1..=*kinds {
                let at = [middle[0] - 1.5 + (n % 6) as f32 * 0.6, middle[1], middle[2] - 0.6 + (n / 6) as f32 * 0.7];
                g.lying.push(Lying { what: Find::Part { slot: slot as u8, kind }, at, taken: false });
                n += 1;
            }
        }
        g.lying.push(Lying { what: Find::Gun(Piece { gun: 0, mag: 30, parts: Parts([5, 1, 1, 1, 1]) }), at: [middle[0] - 0.8, middle[1], middle[2] - 1.2], taken: false });
        g.lying.push(Lying { what: Find::Gun(Piece { gun: 1, mag: 30, parts: Parts([1, 3, 0, 2, 2]) }), at: [middle[0] + 0.8, middle[1], middle[2] - 1.2], taken: false });
        save("ground", &g.frame())?;
    }
    if wanted("guns") {
        let mut g = island(seed, 0.0);
        let (_, _, middle) = house(&g, false, 1).ok_or("no house")?;
        look(&mut g, [middle[0], middle[1], middle[2] - 2.0], 0.0);
        for (i, gun, parts) in [(1, 0u8, Parts([1, 1, 1, 1, 1])), (2, 1, Parts([6, 3, 0, 1, 2])), (3, 2, Parts([2, 2, 2, 2, 1]))] {
            put(&mut g, i, [middle[0] - 1.7 + 1.1 * (i - 1) as f32, middle[1], middle[2] + 0.2], 1.4);
            let f = &mut g.fighters[i];
            (f.gun, f.kit.parts, f.kit.lamp_on, f.scope) = (gun, parts, i == 1, parts.times() > 1.0);
            f.kit.other = Some(Piece { gun: 3, mag: 10, parts: Parts([5, 3, 0, 0, 0]) });
        }
        save("guns", &g.frame())?;
    }
    if wanted("sight") {
        for kind in 0..=KINDS[0] {
            let mut g = island(seed, 0.0);
            let v = g.land.villages[0];
            let from = (0..400).map(|k| (v.x + v.r * 1.3 * (k as f32 * 0.7).sin(), v.z + v.r * 1.3 * (k as f32 * 0.7).cos())).find(|p| g.free(p.0, p.1) && g.land.height(p.0, p.1) > 1.0).ok_or("no place")?;
            let at = [from.0, g.land.height(from.0, from.1), from.1];
            look(&mut g, at, (v.x - from.0).atan2(v.z - from.1));
            (g.fighters[0].kit.parts, g.fighters[0].scope) = (Parts([kind, 0, 0, 0, 0]), kind > 2);
            let tap = StepInput { buttons: vec!["1".into()], ..StepInput::wait(1) };
            save(&format!("sight_{kind}"), &g.act(&[tap, StepInput::wait(14)])?.frame)?;
            if kind == 6 {
                let less = [StepInput::hold(&["Minus"], 1), StepInput::wait(1), StepInput::hold(&["Minus"], 1), StepInput::wait(1), StepInput::hold(&["Minus"], 1), StepInput::wait(1)];
                save("sight_6_low", &g.act(&less)?.frame)?;
            }
        }
    }
    Ok(())
}

/// The least of three times from the same place, one after the other, so that whatever else runs meets both alike.
fn draw(first: u64, looks: u64) -> Result<(), Box<dyn std::error::Error>> {
    for (name, dark, lamp) in [("day", 0.0, false), ("day, lamp on", 0.0, true), ("night", 1.0, false), ("night, lamp on", 1.0, true)] {
        let (mut with, mut without, mut parts) = (Vec::new(), Vec::new(), Vec::new());
        for look in 0..looks {
            let mut g = Battle::new(first + look / 6, BattleConfig { bots: 40, like: false, dark, ..BattleConfig::official_close() });
            g.config.like = true;
            let v = g.land.villages[look as usize % g.land.villages.len()];
            let a = look as f32 * 2.4;
            g.set_down(v.x + v.r * 0.6 * a.sin(), v.z + v.r * 0.6 * a.cos(), a * 1.7);
            (g.fighters[0].armed, g.fighters[0].mag, g.fighters[0].kit.parts, g.fighters[0].kit.lamp_on) = (true, 30, Parts([1, 1, 1, 1, 1]), lamp);
            let mut old = g.clone();
            (old.config.two_guns, old.config.parts, old.config.lamps, old.config.dim_rooms, old.config.dark) = (false, false, false, false, 0.0);
            old.fighters[0].kit = Default::default();
            old.lying.clear();
            let _ = (g.frame(), old.frame());
            let mut best = [f32::INFINITY; 2];
            for _ in 0..3 {
                for (k, g) in [&g, &old].into_iter().enumerate() {
                    let begun = std::time::Instant::now();
                    let _ = g.frame();
                    best[k] = best[k].min(begun.elapsed().as_secs_f32() * 1000.0);
                }
            }
            with.push(best[0]);
            without.push(best[1]);
            parts.push(best[0] / best[1]);
        }
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        let m = mean(&parts);
        let off = (parts.iter().map(|p| (p - m).powi(2)).sum::<f32>() / (parts.len().max(2) - 1) as f32 / parts.len() as f32).sqrt();
        println!("{name}: {:.1} -> {:.1} ms, {:.3} +- {off:.3} times as long ({looks} looks)", mean(&without), mean(&with), m);
    }
    Ok(())
}

/// Somebody at a few distances, with him and without: how much his points differ from what they were, and from what is right about him.
fn contrast(first: u64, times: u64) -> Result<(), Box<dyn std::error::Error>> {
    // And whether the player's own eye, which was taught by day, finds him.
    let mut eyes = Learned::own(&candle_core::Device::Cpu)?;
    eyes.painted(sandbox_game::battleground::BattleConfig::official_close().drawn());
    for (place, shut) in [("open", None), ("room without windows", Some(true)), ("room with windows", Some(false))] {
        for (light, dark) in [("day, no room dim", -1.0f32), ("day", 0.0), ("dusk", 0.5), ("night", 1.0)] {
            for lamp in [false, true] {
                let (mut sum, mut square, mut n, mut faint, mut found, mut ghosts) = (0.0f32, 0.0f32, 0, 0, 0, 0);
                for seed in first..first + times {
                    let mut g = island(seed, dark.max(0.0));
                    g.config.dim_rooms = dark >= 0.0;
                    let far = if shut.is_some() { 4.5 } else { 8.0 + (seed % 4) as f32 * 6.0 };
                    let (at, yaw) = match shut {
                        Some(shut) => {
                            let Some((_, yaw, m)) = house(&g, shut, (seed % 5) as usize) else { continue };
                            ([m[0] - 2.2 * yaw.sin(), m[1], m[2] - 2.2 * yaw.cos()], yaw)
                        }
                        None => {
                            let Some(p) = (0..400).map(|k| { let a = (seed * 31 + k * 17) as f32; (400.0 + 260.0 * a.sin(), 400.0 + 260.0 * (a * 1.3).cos(), a) }).find(|p| g.land.height(p.0, p.1) > 1.0 && (0..6).all(|k| g.free(p.0 + p.2.sin() * k as f32 * far / 5.0, p.1 + p.2.cos() * k as f32 * far / 5.0))) else { continue };
                            ([p.0, g.land.height(p.0, p.1), p.1], p.2)
                        }
                    };
                    look(&mut g, at, yaw);
                    (g.fighters[0].kit.parts, g.fighters[0].kit.lamp_on) = (Parts([0, 0, 0, 0, 1]), lamp);
                    // Beside its own back.
                    let (x, z) = (at[0] + (yaw + 0.2).sin() * far, at[2] + (yaw + 0.2).cos() * far);
                    let without = g.frame();
                    let y = if shut.is_some() { at[1] } else { g.land.surface(x, z) };
                    put(&mut g, 1, [x, y, z], yaw + 2.0);
                    let with = g.frame();
                    let part = focal() / g.focal();
                    let at = pixel_of(&g, g.fighters[1].chest()).map(|(x, y, _)| turn_by(x, y, 0.0, g.focal())).unwrap_or((9.0, 9.0));
                    let people: Vec<(f32, f32)> = eyes.look_at_picture(&with).sights.iter().filter(|s| s.kind == SightKind::Person).map(|s| ((s.right.tan() * part).atan(), (s.up.tan() * part).atan())).collect();
                    let near = |p: &&(f32, f32)| (p.0 - at.0).hypot(p.1 - at.1) < 0.09;
                    let light = |f: &GameFrame, i: usize| (f32::from(f.rgb[i * 3]) * 2.0 + f32::from(f.rgb[i * 3 + 1]) * 5.0 + f32::from(f.rgb[i * 3 + 2])) / 8.0;
                    let his: Vec<usize> = (0..1024 * 520).filter(|i| with.rgb[i * 3..i * 3 + 3] != without.rgb[i * 3..i * 3 + 3]).collect();
                    if his.len() < 40 { continue; }
                    found += u32::from(people.iter().any(|p| near(&p)));
                    ghosts += people.iter().filter(|p| !near(p)).count();
                    let differs = his.iter().map(|i| (light(&with, *i) - light(&without, *i)).abs()).sum::<f32>() / his.len() as f32;
                    (sum, square, n, faint) = (sum + differs, square + differs * differs, n + 1, faint + u32::from(differs < 3.0));
                }
                let m = sum / n.max(1) as f32;
                println!("{place}, {light}, lamp {}: {m:.1} +- {:.1} of 255 between him and what was there ({n} looks, under 3 in {faint}); its eye finds him in {found} and {ghosts} others", if lamp { "on" } else { "off" }, ((square / n.max(1) as f32 - m * m).max(0.0) / n.max(2) as f32).sqrt());
            }
        }
    }
    Ok(())
}
