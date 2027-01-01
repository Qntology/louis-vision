//! What a camera in the air sees: `battle_air SEED FOLDER [NAMES]` writes a village and a field with some people in them from 12, 25 and 50 m, tilted by 35, 60
//! and 90 degrees, by day, at dusk, at night and through every tube, and beside them the same places as somebody on the ground sees them.
//! `battle_air time SEED TIMES [DARK]` says how long one picture and one answer to who is seen take; `battle_air draw SEED TIMES village|field HIGH TILT` only
//! draws one so many times, to ask the system what that took of the processor.

use std::io::Write;

use sandbox_game::battleground::from_air::{picture, shown, AirCam};
use sandbox_game::battleground::kit::Parts;
use sandbox_game::battleground::world::Cloud;
use sandbox_game::battleground::{Battle, BattleConfig};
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
            let first = spent(&|| { picture(&g, &cam); }).1;
            println!("dark {dark} {place} {high} m {tilt}: quickest and middle of {times}, ms: a picture {:.0?} (before {first:.0}), who is seen {:.0?}, the main painter on the ground {:.0?}", spent(&|| { picture(&g, &cam); }), spent(&|| { shown(&g, &cam); }), spent(&|| { g.clear_frame(); }));
        }
    }
    Ok(())
}
