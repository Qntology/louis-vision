//! What a camera in the air sees: `battle_air SEED FOLDER [NAMES]` writes a village and a field with some people in them from 12, 25 and 50 m, tilted by 35, 60
//! and 90 degrees, by day, at dusk, at night and through every tube, and beside them the same places as somebody on the ground sees them.
//! `battle_air time SEED TIMES [DARK]` says how long one picture and one answer to who is seen take; `battle_air draw SEED TIMES village|field HIGH TILT` only
//! draws one so many times, to ask the system what that took of the processor.

use std::io::Write;

use sandbox_game::battleground::from_air::{picture, shown, AirCam};
use sandbox_game::battleground::kit::Parts;
use sandbox_game::battleground::world::Cloud;
use sandbox_game::battleground::{StepInput, Battle, BattleConfig};
use sandbox_game::render::GameFrame;

fn island(seed: u64, dark: f32) -> Battle {
    let mut g = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 9, like: false, dark, graded: true, lamps_break: true, night_sights: true, ..BattleConfig::official_close() });
    g.config.like = true;
    g
}

/// Six people about a place, each in another stance, one with his lamp on and one who fires, and one who lies there dead.
fn people(g: &mut Battle, at: (f32, f32)) {
    let mut n = 0;
    for k in 0..400 {
        let (way, far) = (k as f32 * 2.4, 1.5 + (k as f32).sqrt() * 1.1);
        let (x, z) = (at.0 + way.sin() * far, at.1 + way.cos() * far);
        if n > 6 || !g.free(x, z) || g.land.height(x, z) < 0.4 || g.fighters[..n].iter().any(|f| (f.x - x).hypot(f.z - z) < 3.4) {
            continue;
        }
        let (y, step) = (g.land.height(x, z), g.step);
        let f = &mut g.fighters[n];
        (f.x, f.y, f.z, f.yaw, f.pitch, f.armed, f.mag, f.raised, f.health, f.alive) = (x, y, z, k as f32 * 1.3, 0.0, n != 3, 30, if n % 2 == 0 { 1.0 } else { 0.0 }, 100.0, true);
        (f.stance, f.vest, f.helmet, f.gun) = ([0, 1, 2, 0, 0, 2, 0][n], n != 3, n % 3 != 1, [0, 1, 2, 3][n % 4]);
        f.kit.parts = Parts([1, 2, 1, 1, if n == 4 { 1 } else { 0 }]);
        f.kit.lamp_on = n == 4;
        if n == 6 {
            (f.alive, f.fell) = (false, Some(step));
        }
        n += 1;
    }
    g.fighters[n..].iter_mut().for_each(|f| f.alive = false);
    g.fighters[0].flash_left = 2;
}

/// A place on a meadow at the edge of a wood, away from houses.
fn field(g: &Battle) -> (f32, f32) {
    use sandbox_game::battleground::land::Cover;
    let about = |x: f32, z: f32, c: Cover| (0..24).filter(|k| { let way = *k as f32 * 0.8; g.land.cover(x + way.sin() * (6.0 + *k as f32), z + way.cos() * (6.0 + *k as f32)) == c }).count();
    (0..3000).map(|k| (60.0 + (k * 37 % 680) as f32, 60.0 + (k * 91 % 680) as f32)).filter(|(x, z)| g.land.height(*x, *z) > 2.0 && about(*x, *z, Cover::Village) == 0).max_by_key(|(x, z)| { let (f, w, r) = (about(*x, *z, Cover::Field), about(*x, *z, Cover::Forest), about(*x, *z, Cover::Road)); f.min(13) + w.min(9) + r.min(3) }).expect("an island has meadows")
}

fn over(at: (f32, f32), g: &Battle, high: f32, tilt: f32, tube: u8) -> AirCam {
    let yaw = 0.6f32;
    let y = g.land.surface(at.0, at.1);
    let back = high / tilt.to_radians().tan().abs().max(1e-3);
    let back = if tilt < -89.0 { 0.0 } else { back };
    AirCam { at: [at.0 - yaw.sin() * back, y + high, at.1 - yaw.cos() * back], yaw, tilt: tilt.to_radians(), focal: 512.0, tube }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "fly" {
        return fly(args[2].parse()?, &args[3], args.get(4).map_or(Ok(0.0), |d| d.parse())?, args.get(5).map_or(Ok(0), |d| d.parse())?);
    }
    if args[1] == "time" {
        return time(args[2].parse()?, args[3].parse()?, args.get(4).map_or(Ok(0.0), |d| d.parse())?);
    }
    if args[1] == "draw" {
        let mut g = island(args[2].parse()?, 0.0);
        let at = if args[4] == "village" { let v = g.land.villages[0]; (v.x + 6.0, v.z + 4.0) } else { field(&g) };
        people(&mut g, at);
        let cam = over(at, &g, args[5].parse()?, args[6].parse()?, 0);
        (0..args[3].parse::<u32>()?).for_each(|_| { picture(&g, &cam); });
        return Ok(());
    }
    let (seed, folder) = (args[1].parse::<u64>()?, std::path::PathBuf::from(&args[2]));
    let wanted = |name: &str| args.get(3).is_none_or(|n| n.split(',').any(|n| name.starts_with(n)));
    std::fs::create_dir_all(&folder)?;
    let save = |name: &str, f: &GameFrame| -> std::io::Result<()> {
        let mut out = std::fs::File::create(folder.join(format!("{name}.ppm")))?;
        write!(out, "P6\n{} {}\n255\n", f.width, f.height)?;
        out.write_all(&f.rgb)
    };
    for (hour, dark) in [("day", 0.0), ("dusk", 0.5), ("night", 1.0)] {
        for place in ["village", "field"] {
            let mut g = island(seed, dark);
            let at = if place == "village" { let v = g.land.villages[0]; (v.x + 6.0, v.z + 4.0) } else { field(&g) };
            people(&mut g, at);
            for high in [12.0, 25.0, 50.0] {
                for tilt in [-35.0, -60.0, -90.0] {
                    let name = format!("{place}_{hour}_{high}_{}", -tilt);
                    if wanted(&name) {
                        let cam = over(at, &g, high, tilt, 0);
                        save(&name, &picture(&g, &cam))?;
                        println!("{name}: {:?}", shown(&g, &cam).iter().map(|s| (s.0, s.1, s.2.round(), s.3.round())).collect::<Vec<_>>());
                    }
                }
            }
            for tube in 1..=6 {
                let name = format!("{place}_{hour}_tube{tube}");
                if wanted(&name) && dark != 0.5 {
                    save(&name, &picture(&g, &over(at, &g, 25.0, -60.0, tube)))?;
                }
            }
            let name = format!("{place}_{hour}_smoke");
            if wanted(&name) {
                let mut g = g.clone();
                g.clouds.push(Cloud { at: [at.0, g.land.surface(at.0, at.1) + 1.5, at.1], age: 300 });
                save(&name, &picture(&g, &over(at, &g, 25.0, -60.0, 0)))?;
            }
            let name = format!("{place}_{hour}_ground");
            if wanted(&name) {
                g.set_down(at.0 - 11.0 * 0.6f32.sin(), at.1 - 11.0 * 0.6f32.cos(), 0.6);
                save(&name, &g.clear_frame())?;
            }
        }
    }
    Ok(())
}

fn time(seed: u64, times: usize, dark: f32) -> Result<(), Box<dyn std::error::Error>> {
    for place in ["village", "field"] {
        let mut g = island(seed, dark);
        let at = if place == "village" { let v = g.land.villages[0]; (v.x + 6.0, v.z + 4.0) } else { field(&g) };
        people(&mut g, at);
        for (high, tilt) in [(12.0, -60.0), (25.0, -60.0), (50.0, -90.0), (50.0, -35.0)] {
            let cam = over(at, &g, high, tilt, 0);
            // The quickest is what it takes when nothing else runs: other programs only make it longer.
            let spent = |f: &dyn Fn()| { let mut all: Vec<f64> = (0..times).map(|_| { let from = std::time::Instant::now(); f(); from.elapsed().as_secs_f64() * 1000.0 }).collect(); all.sort_by(f64::total_cmp); (all[0], all[all.len() / 2]) };
            let bent = sandbox_game::battleground::from_air::Hung { cam: AirCam { focal: 418.5, ..cam }, roll: 0.02 };
            println!("   through the glass and on film: {:.0?} ms", spent(&|| { sandbox_game::battleground::from_air::filmed(&g, &bent, [0.0; 2]); }));
            let first = spent(&|| { picture(&g, &cam); }).1;
            println!("dark {dark} {place} {high} m {tilt}: quickest and middle of {times}, ms: a picture {:.0?} (before {first:.0}), who is seen {:.0?}, the main painter on the ground {:.0?}", spent(&|| { picture(&g, &cam); }), spent(&|| { shown(&g, &cam); }), spent(&|| { g.clear_frame(); }));
        }
    }
    Ok(())
}

/// `battle_air fly SEED FOLDER [DARK] [CAMERA]`: somebody takes the box in his hands by the keys, looks at himself from behind and from above, goes round himself
/// and on to somebody else, and lets something fall on him. What is on his screen is written down on the way.
fn fly(seed: u64, folder: &str, dark: f32, camera: u8) -> Result<(), Box<dyn std::error::Error>> {
    use sandbox_game::battleground::world::LootKind;
    let mut g = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 3, like: false, dark, ..BattleConfig::field() });
    g.config.like = true;
    g.loot.clear();
    g.lying.clear();
    let v = g.land.villages[0];
    g.set_down(v.x + 6.0, v.z + 4.0, 0.6);
    let (me, yaw) = ([g.player().x, g.player().z], 0.6f32);
    for (i, far, off) in [(1usize, 26.0f32, 0.1f32), (2, 33.0, -0.25), (3, 41.0, 0.35)] {
        let (x, z) = (me[0] + (yaw + off).sin() * far, me[1] + (yaw + off).cos() * far);
        let y = g.land.surface(x, z);
        let f = &mut g.fighters[i];
        (f.x, f.y, f.z, f.yaw, f.armed, f.mag) = (x, y, z, off * 9.0, false, 0);
    }
    let f = &mut g.fighters[0];
    (f.armed, f.mag, f.spare, f.kit.pack.drone, f.kit.pack.left, f.kit.pack.load) = (true, 30, 90, camera + 1, sandbox_game::battleground::drone::LASTS, Some(LootKind::Grenade));
    std::fs::create_dir_all(folder)?;
    let save = |name: &str, f: &GameFrame| std::fs::write(format!("{folder}/fly_{name}.ppm"), [format!("P6\n{} {}\n255\n", f.width, f.height).into_bytes(), f.rgb.clone()].concat());
    let act = |keys: &[&str], dx: i32, dy: i32, scroll: i32, steps: u32| StepInput { dx, dy, scroll, ..StepInput::hold(keys, steps) };
    save("0_before", &g.frame())?;
    save("1_behind", &g.act(&[act(&["4"], 0, 0, 0, 1), act(&[], 0, 0, 0, 110)])?.frame)?;
    save("2_round", &g.act(&[act(&[], 24, 4, 0, 30), act(&[], 0, 0, 0, 70)])?.frame)?;
    save("3_over", &g.act(&[act(&[], -24, 30, -1, 12), act(&[], -24, 24, 0, 18), act(&[], 0, 0, 0, 90)])?.frame)?;
    save("3a_turns", &g.act(&[act(&[], 90, -22, 0, 8)])?.frame)?;
    save("3b_goes", &g.act(&[act(&[], -60, -10, 0, 12), act(&["d", "LeftShift"], 0, 0, 0, 40)])?.frame)?;
    save("3c_level", &g.act(&[act(&[], 0, 0, 0, 40), act(&[], 0, -60, 0, 10), act(&[], 0, 0, 0, 90)])?.frame)?;
    // On over the ground to the first of the others, and straight over him.
    let him = [g.fighters[1].x, g.fighters[1].z];
    for _ in 0..60 {
        let Some(d) = g.sees_from_above().copied() else { break };
        let (dx, dz) = (him[0] - d.about[0], him[1] - d.about[2]);
        let (along, aside) = (dx * d.round.sin() + dz * d.round.cos(), dx * d.round.cos() - dz * d.round.sin());
        let mut keys = Vec::new();
        if along.abs() > 0.5 { keys.push(if along > 0.0 { "w" } else { "s" }); }
        if aside.abs() > 0.5 { keys.push(if aside > 0.0 { "d" } else { "a" }); }
        if keys.is_empty() { break; }
        g.act_unseen(&[act(&keys, 0, 0, 0, 3)])?;
    }
    save("4_on_him", &g.act(&[act(&[], 0, 40, 0, 20), act(&[], 0, 0, 0, 100)])?.frame)?;
    let mut lets = act(&[], 0, 0, 0, 1);
    lets.buttons = vec!["0".into()];
    save("5_falls", &g.act(&[lets, act(&[], 0, 0, 0, 30)])?.frame)?;
    g.act_unseen(&[act(&[], 0, 0, 0, 95)])?;
    println!("drones {} he has {:.0} health, {:?}", g.drones.len(), g.fighters[1].health, g.box_says());
    save("6_after", &g.frame())?;
    save("7_home", &g.act(&[act(&["4"], 0, 0, 0, 1), act(&[], 0, 0, 0, 60)])?.frame)?;
    Ok(())
}
