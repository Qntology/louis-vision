//! How the island looks, plain and with more detail (`detailed`): `battle_places SEED FOLDER [NAMES]` writes the same places with both, beside each other, and
//! says of each in numbers what was measured on real pictures: how dark and how light the near ground is, how full its colours are, how much a point differs
//! from the one beside it, and how much a picture changes when the eye moves by 3 cm. `battle_places time SEED TIMES [NAMES]` sets the time of both beside each other.

use std::io::Write;

use sandbox_game::battleground::from_air::{picture, AirCam};
use sandbox_game::battleground::kit::Parts;
use sandbox_game::battleground::land::Cover;
use sandbox_game::battleground::view::View;
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};
use sandbox_game::render::GameFrame;

type Any = Box<dyn std::error::Error>;
/// A place on the ground and the way one looks there, and how far up.
type Spot = ([f32; 3], f32, f32);

fn island(seed: u64, dark: f32) -> Battle {
    let mut g = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 1, like: false, dark, drones: false, body_camera: false, ..BattleConfig::field() });
    g.config.like = true;
    (g.third, g.fighters[1].x, g.fighters[1].z) = (false, 5.0, 5.0);
    g
}

/// The best of some thousand places, each looked from in eight ways, by what `good` says of it: below 0 it will not do.
fn best(g: &Battle, pitch: f32, good: &dyn Fn(&Battle, f32, f32, f32) -> f32) -> Spot {
    let mut best = (0.0f32, ([400.0, 0.0, 400.0], 0.0, pitch));
    for k in 0..2600u32 {
        let (x, z) = (60.0 + (k * 37 % 680) as f32, 60.0 + (k * 91 % 683) as f32);
        if !g.free(x, z) || g.land.height(x, z) < 0.5 {
            continue;
        }
        for way in (0..8).map(|w| w as f32 * 0.785 + 0.3) {
            let much = good(g, x, z, way);
            if much > best.0 {
                best = (much, ([x, g.land.surface(x, z), z], way, pitch));
            }
        }
    }
    best.1
}

/// How much of the ground before somebody is of a kind, up to so far.
fn before(_: &Battle, x: f32, z: f32, way: f32, from: f32, to: f32, is: &dyn Fn(f32, f32) -> bool) -> f32 {
    let all = (0..60).map(|i| (from + (to - from) * (i / 5) as f32 / 11.0, way + ((i % 5) as f32 - 2.0) * 0.25));
    all.filter(|(far, way)| is(x + way.sin() * far, z + way.cos() * far)).count() as f32 / 60.0
}

/// Nothing stands so near before the eye that it fills the picture.
fn open(g: &Battle, x: f32, z: f32, way: f32, far: f32) -> bool {
    let y = g.land.surface(x, z) + 1.5;
    (-2..=2).all(|k| { let w = way + k as f32 * 0.22; !g.blocked([x, y, z], [x + w.sin() * far, g.land.surface(x + w.sin() * far, z + w.cos() * far) + 1.2, z + w.cos() * far]) })
}

fn spots(g: &Battle) -> Vec<(&'static str, Spot)> {
    let is = |c: Cover| move |x: f32, z: f32| g.land.cover(x, z) == c;
    let mut all = vec![
        ("field", best(g, -0.16, &|g, x, z, w| if open(g, x, z, w, 14.0) { before(g, x, z, w, 1.0, 50.0, &is(Cover::Field)) } else { -1.0 })),
        ("forest_edge", best(g, -0.08, &|g, x, z, w| if open(g, x, z, w, 9.0) { before(g, x, z, w, 1.0, 13.0, &is(Cover::Field)) + before(g, x, z, w, 18.0, 50.0, &is(Cover::Forest)) } else { -1.0 })),
        ("in_forest", best(g, -0.12, &|g, x, z, w| if open(g, x, z, w, 5.0) { before(g, x, z, w, 0.0, 45.0, &is(Cover::Forest)) } else { -1.0 })),
        ("road", best(g, -0.15, &|g, x, z, w| if open(g, x, z, w, 16.0) && g.land.cover(x, z) == Cover::Road { let on = (0..12).filter(|i| g.land.cover(x + w.sin() * *i as f32 * 3.0, z + w.cos() * *i as f32 * 3.0) == Cover::Road).count(); on as f32 } else { -1.0 })),
        ("shore", best(g, -0.13, &|g, x, z, w| if g.land.height(x, z) < 1.4 && open(g, x, z, w, 6.0) { before(g, x, z, w, 4.0, 60.0, &|x, z| g.land.height(x, z) < 0.0) + before(g, x, z, w, 0.0, 4.0, &|x, z| g.land.height(x, z) > 0.1) + 0.5 * before(g, x, z, w, 90.0, 160.0, &|x, z| g.land.height(x, z) > 1.0) } else { -1.0 })),
    ];
    let v = g.land.villages[0];
    let near = move |x: f32, z: f32| (x - v.x).hypot(z - v.z) < v.r * 0.95;
    let houses = |x: f32, z: f32, w: f32| g.houses.iter().filter(|h| { let (dx, dz) = ((h.lo[0] + h.hi[0]) / 2.0 - x, (h.lo[1] + h.hi[1]) / 2.0 - z); let (a, s) = (dx * w.sin() + dz * w.cos(), dx * w.cos() - dz * w.sin()); (6.0..45.0).contains(&a) && s.abs() < a * 0.7 }).count() as f32;
    all.push(("village", best(g, -0.07, &|g, x, z, w| if near(x, z) && open(g, x, z, w, 11.0) { houses(x, z, w) } else { -1.0 })));
    let rocks: Vec<[f32; 3]> = g.blocks.iter().filter(|b| format!("{:?}", b.solid) == "Rock" && b.hi[0] - b.lo[0] > 2.0 && b.y[1] - b.y[0] > 1.2).map(|b| [(b.lo[0] + b.hi[0]) / 2.0, b.y[1], (b.lo[1] + b.hi[1]) / 2.0]).collect();
    all.push(("rocks", best(g, -0.16, &|g, x, z, w| { let n = rocks.iter().filter(|r| { let (dx, dz) = (r[0] - x, r[2] - z); let (a, s) = (dx * w.sin() + dz * w.cos(), dx * w.cos() - dz * w.sin()); (3.4..8.0).contains(&a) && s.abs() < a * 0.4 && (r[1] - 1.1 - g.land.height(x, z)).abs() < 0.7 }).count() as f32; if n > 0.0 && open(g, x, z, w, 2.0) { n + before(g, x, z, w, 1.0, 9.0, &|x, z| g.land.height(x, z) > 0.5) } else { -1.0 } })));
    // Houses whose wall one can stand before: the first few, for no two are alike.
    let mut walls = Vec::new();
    for h in g.houses.iter().filter(|h| near(h.lo[0], h.lo[1])) {
        for o in h.openings.iter().filter(|o| o.storey == 0) {
            let out = [o.out.sin(), o.out.cos()];
            // A step beside the opening, so that there is wall to be seen.
            let (x, z) = (o.at[0] + out[0] * 2.3 + out[1] * 0.9, o.at[2] + out[1] * 2.3 - out[0] * 0.9);
            if g.free(x, z) && walls.len() < 4 && walls.iter().all(|(s, _): &(Spot, _)| (s.0[0] - x).hypot(s.0[2] - z) > 8.0) {
                walls.push((([x, g.land.surface(x, z), z], o.out + std::f32::consts::PI, -0.05), 0));
            }
        }
    }
    all.extend(["wall", "wall_2", "wall_3", "wall_4"].into_iter().zip(walls.iter().map(|w| w.0)));
    // From higher up onto a roof: nobody stands there, but from a hill it looks like this.
    for (name, h) in ["roof", "roof_2"].into_iter().zip(g.houses.iter().filter(|h| near(h.lo[0], h.lo[1]))) {
        let (x, z) = (h.lo[0] - 7.0, h.lo[1] - 9.0);
        all.push((name, ([x, h.floor + h.storeys as f32 * 2.8 + 3.2, z], ((h.lo[0] + h.hi[0]) / 2.0 - x).atan2((h.lo[1] + h.hi[1]) / 2.0 - z), -0.34)));
    }
    let lived = g.houses.iter().filter(|h| h.openings.iter().filter(|o| o.window && o.storey == 0).count() > 1);
    for (name, h) in ["room", "room_2", "room_3"].into_iter().zip(lived) {
        let (x, z) = (h.lo[0] + 0.9, h.lo[1] + 0.9);
        all.push((name, ([x, h.floor, z], (h.hi[0] - x).atan2(h.hi[1] - z), -0.1)));
    }
    all
}

fn stand(g: &mut Battle, (at, yaw, pitch): Spot) {
    g.set_down(at[0], at[2], yaw);
    (g.fighters[0].y, g.fighters[0].pitch) = (at[1], pitch);
}

fn light(p: &[u8]) -> f32 {
    f32::from(p[0]) * 0.299 + f32::from(p[1]) * 0.587 + f32::from(p[2]) * 0.114
}

/// Of the lower middle of a picture: the darkest and the lightest twentieth, how full, and how much a point differs from the next one.
fn measure(f: &GameFrame) -> [f32; 4] {
    let w = f.width as usize;
    let at = |x: usize, y: usize| &f.rgb[(y * w + x) * 3..][..3];
    let all: Vec<(usize, usize)> = (360..540).flat_map(|y| (200..820).map(move |x| (x, y))).collect();
    let mut l: Vec<f32> = all.iter().map(|(x, y)| light(at(*x, *y))).collect();
    let beside = all.iter().map(|(x, y)| (light(at(*x, *y)) - light(at(x + 1, *y))).abs()).sum::<f32>() / all.len() as f32;
    let full = all.iter().map(|(x, y)| { let p = at(*x, *y); let (a, b) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2])); f32::from(a - b) / f32::from(a.max(1)) }).sum::<f32>() / all.len() as f32;
    l.sort_by(f32::total_cmp);
    [l[l.len() / 20], l[l.len() * 19 / 20], full, beside]
}

fn differ(a: &GameFrame, b: &GameFrame) -> f32 {
    a.rgb.chunks_exact(3).zip(b.rgb.chunks_exact(3)).map(|(p, q)| (light(p) - light(q)).abs()).sum::<f32>() / (a.rgb.len() / 3) as f32
}

/// What is left of that when every square of 8 points is looked for where it went, up to 20 points aside: what glitters, and not what has only moved.
fn glitters(a: &GameFrame, b: &GameFrame) -> f32 {
    let (w, h) = (a.width as usize, a.height as usize);
    let grey = |f: &GameFrame| -> Vec<f32> { f.rgb.chunks_exact(3).map(light).collect() };
    let (a, b) = (grey(a), grey(b));
    let mut sum = 0.0;
    let mut many = 0.0;
    for y in (40..h - 48).step_by(8) {
        for x in (24..w - 32).step_by(8) {
            // Half points between the whole ones: a thing seldom moves by whole points.
            let off = |by: i32| (0..64).map(|i| { let (at, half) = ((y + i / 8) * w + x + i % 8, by.rem_euclid(2) as f32 * 0.5); let to = (at as i32 + by.div_euclid(2)) as usize; (a[at] - b[to] * (1.0 - half) - b[to + 1] * half).abs() }).sum::<f32>();
            sum += (-40..=40).map(off).fold(f32::INFINITY, f32::min);
            many += 64.0;
        }
    }
    sum / many
}

/// A picture as a file, its points as they are: nothing here has to be small.
fn png(path: &std::path::Path, w: u32, h: u32, rgb: &[u8]) -> std::io::Result<()> {
    let crc = |all: &[u8]| !all.iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }));
    let mut raw = Vec::with_capacity(rgb.len() + h as usize);
    for row in rgb.chunks_exact(w as usize * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let (mut a, mut b) = (1u32, 0u32);
    raw.iter().for_each(|v| { a = (a + u32::from(*v)) % 65521; b = (b + a) % 65521; });
    let mut z = vec![0x78, 1];
    let parts = raw.chunks(65535).count();
    for (i, part) in raw.chunks(65535).enumerate() {
        z.push(u8::from(i + 1 == parts));
        z.extend((part.len() as u16).to_le_bytes());
        z.extend((!(part.len() as u16)).to_le_bytes());
        z.extend_from_slice(part);
    }
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    out.write_all(b"\x89PNG\r\n\x1a\n")?;
    let head = [&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    for (name, body) in [(b"IHDR", &head), (b"IDAT", &z), (b"IEND", &Vec::new())] {
        let all = [&name[..], body].concat();
        out.write_all(&(body.len() as u32).to_be_bytes())?;
        out.write_all(&all)?;
        out.write_all(&crc(&all).to_be_bytes())?;
    }
    out.flush()
}

struct Shoot {
    folder: std::path::PathBuf,
    names: Option<String>,
}

impl Shoot {
    fn wants(&self, name: &str) -> bool {
        self.names.as_ref().is_none_or(|n| n.split(',').any(|n| name.starts_with(n)))
    }

    /// Both pictures of a place beside each other, and what is measured of them; `moved`: the same with the eye 3 cm farther right.
    fn takes(&self, name: &str, g: &Battle, film: &dyn Fn(&Battle) -> [GameFrame; 2]) -> Result<(), Any> {
        let both = [false, true].map(|detailed| { let mut g = g.clone(); g.config.detailed = detailed; film(&g) });
        let (w, h) = (both[0][0].width, both[0][0].height);
        let mut rgb = Vec::with_capacity(both[0][0].rgb.len() * 2);
        for y in 0..h as usize {
            both.iter().for_each(|f| rgb.extend_from_slice(&f[0].rgb[y * w as usize * 3..][..w as usize * 3]));
        }
        png(&self.folder.join(format!("{name}.png")), w * 2, h, &rgb)?;
        let of = both.each_ref().map(|f| (measure(&f[0]), differ(&f[0], &f[1]), glitters(&f[0], &f[1])));
        let say = |m: &[f32; 4]| format!("{:3.0}-{:3.0} full {:.2} beside {:4.1}", m[0], m[1], m[2], m[3]);
        println!("{name:<12} plain {} | detailed {} | moved {:.2} -> {:.2} = {:.2} | glitters {:.2} -> {:.2} = {:.2}", say(&of[0].0), say(&of[1].0), of[0].1, of[1].1, of[1].1 / of[0].1.max(1e-3), of[0].2, of[1].2, of[1].2 / of[0].2.max(1e-3));
        Ok(())
    }
}

fn main() -> Result<(), Any> {
    let args: Vec<String> = std::env::args().collect();
    if args[1] == "time" {
        return time(args[2].parse()?, args[3].parse()?, args.get(4));
    }
    let (seed, folder) = (args[1].parse::<u64>()?, std::path::PathBuf::from(&args[2]));
    std::fs::create_dir_all(&folder)?;
    let shoot = Shoot { folder, names: args.get(3).cloned() };
    let eye = |g: &Battle| View::by_two_eyes(g, 0.03).0;
    let mut g = island(seed, 0.0);
    let all = spots(&g);
    for (name, spot) in all.iter().filter(|(name, _)| shoot.wants(name)) {
        stand(&mut g, *spot);
        shoot.takes(name, &g, &eye)?;
    }
    let dim = g.houses.iter().filter(|h| h.storeys == 1 && h.openings.iter().all(|o| !o.window)).nth(1).cloned();
    if let Some(h) = dim.filter(|_| shoot.wants("dim")) {
        let (x, z) = (h.lo[0] + 1.0, h.lo[1] + 1.0);
        stand(&mut g, ([x, h.floor, z], (h.hi[0] - x).atan2(h.hi[1] - z), -0.1));
        let f = &mut g.fighters[0];
        (f.armed, f.mag, f.kit.parts, f.kit.lamp_on) = (true, 30, Parts([1, 1, 1, 0, 1]), true);
        shoot.takes("dim_lamp", &g, &eye)?;
        g.fighters[0].kit.lamp_on = false;
    }
    let village = all.iter().find(|a| a.0 == "village").ok_or("no village")?.1;
    if shoot.wants("night") {
        let mut g = island(seed, 1.0);
        stand(&mut g, village);
        shoot.takes("night", &g, &eye)?;
        let f = &mut g.fighters[0];
        (f.armed, f.mag, f.kit.parts, f.kit.lamp_on) = (true, 30, Parts([1, 1, 1, 0, 1]), true);
        shoot.takes("night_lamp", &g, &eye)?;
    }
    for (name, high, tilt, at) in [("air_down", 20.0f32, -89.9f32, village.0), ("air_steep", 35.0, -50.0, village.0), ("air_wood", 35.0, -50.0, all[1].1.0)] {
        if shoot.wants(name) {
            let from = |aside: f32| AirCam { at: [at[0] + aside, at[1] + high, at[2] - if tilt < -89.0 { 0.0 } else { high / tilt.to_radians().tan().abs() }], yaw: 0.0, tilt: tilt.to_radians(), focal: 512.0, tube: 0 };
            shoot.takes(name, &g, &|g| [0.0, 0.03].map(|a| picture(g, &from(a))))?;
        }
    }
    for (name, spot) in [("chest_village", village), ("chest_wood", all[1].1), ("chest_room", all.iter().find(|a| a.0 == "room").ok_or("no room")?.1)] {
        if shoot.wants(name) {
            let mut g = g.clone();
            g.config.body_camera = true;
            stand(&mut g, spot);
            (g.fighters[0].armed, g.fighters[0].mag) = (true, 30);
            // Till the camera hangs still and has got used to the light.
            g.act_unseen(&[StepInput::wait(45)])?;
            shoot.takes(name, &g, &|g| { let f = g.frame(); let mut h = g.clone(); h.fighters[0].x += 0.03; [f, h.frame()] })?;
        }
    }
    Ok(())
}

/// Both in turn from the same place, so that whatever else runs meets them alike; the quickest of some.
fn time(seed: u64, times: usize, names: Option<&String>) -> Result<(), Any> {
    let mut g = island(seed, 0.0);
    let mut sums = [0.0f64; 2];
    let mut many = 0.0;
    for (name, spot) in spots(&g).into_iter().filter(|s| names.is_none_or(|n| n.split(',').any(|n| s.0.starts_with(n)))) {
        stand(&mut g, spot);
        let both = [false, true].map(|d| { let mut g = g.clone(); g.config.detailed = d; g });
        both.iter().for_each(|g| { View::by_two_eyes(g, 0.03); });
        let mut best = [f64::INFINITY; 2];
        for _ in 0..times {
            for (k, g) in both.iter().enumerate() {
                let from = std::time::Instant::now();
                std::hint::black_box(g.frame());
                best[k] = best[k].min(from.elapsed().as_secs_f64() * 1000.0);
            }
        }
        println!("{name:<12} plain {:.1} ms, detailed {:.1} ms, {:+.1}", best[0], best[1], best[1] - best[0]);
        (0..2).for_each(|k| sums[k] += best[k]);
        many += 1.0;
    }
    let village = spots(&g).into_iter().find(|s| s.0 == "village").ok_or("no village")?.1.0;
    for (name, high, tilt) in [("air_down", 20.0f32, -89.9f32), ("air_steep", 35.0, -50.0)] {
        let cam = AirCam { at: [village[0], village[1] + high, village[2] - high / tilt.to_radians().tan().abs()], yaw: 0.0, tilt: tilt.to_radians(), focal: 512.0, tube: 0 };
        let both = [false, true].map(|d| { let mut g = g.clone(); g.config.detailed = d; picture(&g, &cam); g });
        let mut best = [f64::INFINITY; 2];
        for _ in 0..times {
            for (k, g) in both.iter().enumerate() {
                let from = std::time::Instant::now();
                std::hint::black_box(picture(g, &cam));
                best[k] = best[k].min(from.elapsed().as_secs_f64() * 1000.0);
            }
        }
        println!("{name:<12} plain {:.1} ms, detailed {:.1} ms, {:+.1}", best[0], best[1], best[1] - best[0]);
    }
    println!("mean of {many}: {:.1} and {:.1} ms on {} threads", sums[0] / many, sums[1] / many, rayon::current_num_threads());
    Ok(())
}
