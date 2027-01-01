//! The four guns from near, to look at: `battle_gunsmith SEED FOLDER [WHAT]` writes PPMs whose name has WHAT in it. By themselves before a grey wall, by the painter's own
//! forms and light (figure/); before the camera on his chest, low and shouldered; in hands at 1, 3 and 8 m; on the ground at 1.5 m. COST=1: what the picture
//! before the chest takes, in milliseconds; MOVES=1: how much of a picture changes when the gun is moved by little.

use rayon::prelude::*;
use sandbox_game::battleground::figure::rifles::{self, Cycle};
use sandbox_game::battleground::figure::solid::{add, cross, dot, lights, mul, skin, sub, unit, Heap, Hit, Solid, V};
use sandbox_game::battleground::kit::{Find, Lying, Parts, Piece, DOT, FOUR, GRIP, HOLO, LAMP, LASER, MAGAZINE, MUZZLE, RAIL, SIGHT, SIX, THREE, TWO};
use sandbox_game::battleground::look::Style;
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};

struct Shot {
    eye: V,
    at: V,
    /// Metres across the picture where it looks at.
    wide: f32,
    size: [usize; 2],
}

fn saves(folder: &str, wants: &str, name: &str, [w, h]: [usize; 2], make: impl FnOnce() -> Vec<u8>) {
    if name.contains(wants) {
        std::fs::write(format!("{folder}/{name}.ppm"), [format!("P6 {w} {h} 255\n").into_bytes(), make()].concat()).expect("the folder is there");
    }
}

fn first(all: &[Solid], o: V, d: V, fine: bool) -> Option<(usize, Hit)> {
    all.iter().enumerate().filter(|(_, s)| (fine || !s.fine) && s.may_meet(o, d)).filter_map(|(i, s)| s.meets(o, d).map(|h| (i, h))).min_by(|a, b| a.1.t.total_cmp(&b.1.t))
}

/// Something of steel before a wall, nine lines of sight to a point.
fn studio(all: &[Solid], style: &Style, shot: &Shot) -> Vec<u8> {
    let [w, h] = shot.size;
    let ahead = unit(sub(shot.at, shot.eye));
    let right = unit(cross([0.0, 1.0, 0.0], ahead));
    let up = cross(ahead, right);
    let far = { let d = sub(shot.at, shot.eye); dot(d, d).sqrt() };
    let each = shot.wide / w as f32;
    (0..h).into_par_iter().flat_map_iter(|y| (0..w).flat_map(move |x| {
        let mut sum = [0.0f32; 3];
        for k in 0..9 {
            let (u, v) = ((x as f32 + (k % 3) as f32 / 3.0 + 0.167 - w as f32 / 2.0) * each, (h as f32 / 2.0 - y as f32 - (k / 3) as f32 / 3.0 - 0.167) * each);
            let d = unit(add(mul(ahead, far), add(mul(right, u), mul(up, v))));
            let wall = 120.0 + 50.0 * (1.0 - y as f32 / h as f32);
            let c = first(all, shot.eye, d, true).map_or([wall, wall * 1.01, wall * 1.03], |(i, hit)| {
                let s = &all[i];
                let at = add(shot.eye, mul(d, hit.t));
                let bare = s.normal(&hit);
                let (c, n, gloss) = skin(s, &hit, add(at, [0.0, 1.2, 0.0]), hit.t * each / far, dot(bare, d).abs());
                let from = add(at, mul(bare, 0.0015));
                let open = if dot(bare, style.sun) > 0.0 && first(all, from, style.sun, false).is_none() { 1.0 } else { 0.0 };
                lights(style, s.paint.kind, c, n, gloss, open, 1.0, mul(d, -1.0))
            });
            sum = add(sum, c.map(|v| v.clamp(0.0, 255.0)));
        }
        sum.map(|v| (v / 9.0) as u8)
    })).collect()
}

fn gun(gun: u8, parts: Parts, point: f32) -> Vec<Solid> {
    let mut all = Heap::default();
    let scope = parts.times() > 1.0;
    rifles::rifle(&mut all, [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], gun, parts, scope, 3 + u64::from(gun), point, Cycle::default(), false);
    rifles::fit(&mut all, [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], gun, parts, false, point);
    all.all
}

fn stage(seed: u64, body_camera: bool) -> Battle {
    let mut b = Battle::new(seed, BattleConfig { bots: 12, size_m: 400.0, body_camera, graded: std::env::var_os("RAW").is_none(), ..BattleConfig::field() });
    b.sets_up(Vec::new());
    b.lying.clear();
    b.set_down(200.0, 200.0, 0.0);
    b.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
    b.config.like = false;
    b.third = false;
    b
}

/// What is on each gun in these pictures.
fn dressed(gun: usize) -> Parts {
    let p = Parts::default();
    [p.with(SIGHT, DOT).with(GRIP, 1).with(RAIL, LAMP), p, p.with(SIGHT, HOLO).with(MUZZLE, 3).with(RAIL, LASER), p.with(SIGHT, FOUR).with(MUZZLE, 1)][gun]
}

fn chest(seed: u64, gun: usize, parts: Parts, aims: bool) -> Battle {
    let mut b = stage(seed, true);
    let me = &mut b.fighters[0];
    (me.armed, me.mag, me.spare, me.gun, me.scope) = (true, 20, 90, gun as u8, parts.times() > 1.0);
    me.kit.parts = parts;
    // Somebody has to be left, or the match is over and nothing moves.
    (b.fighters[1].alive, b.fighters[1].armed, b.fighters[1].x, b.fighters[1].z) = (true, false, 20.0, 20.0);
    b.act(&[StepInput { buttons: if aims { vec!["1".into()] } else { Vec::new() }, ..StepInput::wait(16) }]).expect("lawful");
    b
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let first_seed = args[1].parse::<u64>().expect("a seed");
    let (folder, wants) = (args[2].clone(), args.get(3).cloned().unwrap_or_default());
    std::fs::create_dir_all(&folder).expect("a folder");
    let day = |grey: bool| (first_seed..).find(|s| (Style::of(*s, false).skylight[0] > 0.40) == grey && Style::of(*s, false).sun[1] > 0.7).expect("there is one");
    let seeds = [day(false), day(true)];
    if std::env::var("COST").is_ok_and(|v| v == "2") {
        return wholes(first_seed, &folder, &wants);
    }
    if std::env::var_os("COST").is_some() {
        return costs(seeds[0]);
    }
    if std::env::var_os("MOVES").is_some() {
        moves(&Style::of(seeds[0], false));
        return glitters(seeds);
    }
    let sunny = Style { sun: unit([-0.55, 0.72, -0.20]), ..Style::of(seeds[0], false) };
    let other = Style { sun: unit([0.55, 0.72, 0.25]), ..sunny };
    let save = |name: &str, size: [usize; 2], make: &dyn Fn() -> Vec<u8>| saves(&folder, &wants, name, size, make);
    // ---- By themselves: from the left, from the right, from behind and above as he has it, and near to their middle.
    for g in 0..4u8 {
        let mid = [0.13, 0.13, 0.05, 0.205][g as usize];
        for (word, parts) in [("bare", Parts::default()), ("fitted", dressed(if g == 1 { 1 } else { g as usize }).with(SIGHT, [DOT, TWO, HOLO, SIX][g as usize]))] {
            let size = [1400, 520];
            let point = 0.0006;
            save(&format!("side_left_{g}_{word}"), size, &|| studio(&gun(g, parts, point), &sunny, &Shot { eye: [-1.6, 0.10, mid], at: [0.0, -0.03, mid], wide: if g == 3 { 1.06 } else { 0.95 }, size }));
            save(&format!("side_right_{g}_{word}"), size, &|| studio(&gun(g, parts, point), &other, &Shot { eye: [1.6, 0.10, mid], at: [0.0, -0.03, mid], wide: if g == 3 { 1.06 } else { 0.95 }, size }));
            let size = [1000, 700];
            save(&format!("side_over_{g}_{word}"), size, &|| studio(&gun(g, parts, 0.0004), &sunny, &Shot { eye: [-0.30, 0.28, -0.34], at: [0.0, 0.0, 0.10], wide: 0.42, size }));
            save(&format!("side_near_{g}_{word}"), size, &|| studio(&gun(g, parts, 0.0003), &sunny, &Shot { eye: [-0.55, 0.10, 0.02], at: [0.0, 0.0, 0.05], wide: 0.30, size }));
            save(&format!("side_before_{g}_{word}"), size, &|| studio(&gun(g, parts, 0.0004), &other, &Shot { eye: [0.55, 0.22, 0.95], at: [0.0, 0.0, 0.25], wide: 0.60, size }));
        }
    }
    // ---- Parts, each on a gun it may be on, and from its own side.
    let tiles: [(&str, usize, u8, u8); 12] = [("dot", SIGHT, DOT, 0), ("holo", SIGHT, HOLO, 0), ("two", SIGHT, TWO, 0), ("three", SIGHT, THREE, 0), ("four", SIGHT, FOUR, 3), ("six", SIGHT, SIX, 3), ("comp", MUZZLE, 1, 0), ("hider", MUZZLE, 2, 1), ("silent", MUZZLE, 3, 0), ("upright", GRIP, 1, 0), ("lamp", RAIL, LAMP, 0), ("laser", RAIL, LASER, 0)];
    for (word, slot, kind, g) in tiles {
        let z = match slot { SIGHT => 0.05, MUZZLE => [0.57, 0.57, 0.40, 0.70][g as usize], GRIP => 0.30, _ => 0.33 };
        let y = match slot { SIGHT => 0.065, GRIP => -0.05, _ => 0.01 };
        let size = [480, 360];
        for (view, eye) in [("back", [-0.34, 0.20, z - 0.42]), ("front", [0.36, 0.16, z + 0.44])] {
            save(&format!("part_{word}_{view}"), size, &|| studio(&gun(g, Parts::default().with(slot, kind), 0.0004), if view == "back" { &sunny } else { &other }, &Shot { eye, at: [0.0, y, z], wide: 0.30, size }));
        }
    }
    let whole = |b: &Battle| b.frame().rgb;
    for g in 0..4usize {
        for (word, aims) in [("hip", false), ("aimed", true)] {
            save(&format!("chest_{g}_{word}"), [1024, 576], &|| whole(&chest(seeds[1], g, dressed(g), aims)));
            save(&format!("chest_sun_{g}_{word}"), [1024, 576], &|| whole(&chest(seeds[0], g, dressed((g + 1) % 4).with(SIGHT, [0, DOT, 0, TWO][g]), aims)));
        }
    }
    for far in [1.0f32, 3.0, 8.0] {
        let make = || {
            let mut b = stage(seeds[0], false);
            for g in 0..4usize {
                let (x, z) = (200.0 + (g as f32 - 1.5) * if far < 2.0 { 0.72 } else { 0.35 + far * 0.22 }, 200.3 + far);
                let y = b.land.height(x, z);
                let f = &mut b.fighters[1 + g];
                (f.x, f.y, f.z, f.yaw, f.pitch, f.stance, f.alive, f.health, f.fell) = (x, y, z, std::f32::consts::FRAC_PI_2 + 0.5, 0.0, 0, true, 100.0, None);
                (f.armed, f.mag, f.moving, f.raised, f.gun) = (true, 20, false, 1.0, g as u8);
                f.legs = Default::default();
                f.kit.parts = dressed(g);
                f.scope = f.kit.parts.times() > 1.0;
            }
            let ground = b.land.height(200.0, 200.0);
            (b.fighters[0].y, b.fighters[0].armed) = (ground + 1.45 - 1.62, false);
            b
        };
        save(&format!("hands_{far:02}m"), [1024, 576], &|| whole(&make()));
    }
    let lies = || {
        let mut b = stage(seeds[0], false);
        for g in 0..4u8 {
            let (x, z) = (200.0 + (f32::from(g % 2) - 0.5) * 1.05, 201.15 + 0.55 * f32::from(g / 2));
            let y = b.land.height(x, z);
            b.lying.push(Lying { at: [x, y, z], what: Find::Gun(Piece { gun: g, mag: 30, parts: dressed(g as usize) }), taken: false });
        }
        let ground = b.land.height(200.0, 200.0);
        let f = &mut b.fighters[0];
        (f.y, f.pitch, f.armed) = (ground + 1.5 - 1.62, -0.80, false);
        b
    };
    save("ground", [1024, 576], &|| whole(&lies()));
    save("ground_scopes", [1024, 576], &|| {
        let mut b = lies();
        b.lying.clear();
        for (k, (slot, kind)) in [(0u8, DOT), (0, HOLO), (0, TWO), (0, THREE), (0, FOUR), (0, SIX), (1, 1), (1, 2), (1, 3), (2, 1), (2, 2), (2, 3), (3, 1), (3, 2), (4, 1), (4, 2)].into_iter().enumerate() {
            let (x, z) = (200.0 + (k % 8) as f32 * 0.24 - 0.84, 201.15 + 0.45 * (k / 8) as f32);
            b.lying.push(Lying { at: [x, b.land.height(x, z), z], what: Find::Part { slot, kind }, taken: false });
        }
        whole(&b)
    });
    let _ = MAGAZINE;
}

/// What his arms and his gun take before the camera on his chest: the least and the middle of some times.
fn costs(seed: u64) {
    for g in 0..4usize {
        for aims in [false, true] {
            let b = chest(seed, g, dressed(g), aims);
            let mut none = b.clone();
            none.fighters[0].armed = false;
            let mut took: Vec<f32> = (0..std::env::var("TIMES").ok().and_then(|v| v.parse().ok()).unwrap_or(40)).filter_map(|_| b.his_arms_take()).collect();
            took.sort_by(f32::total_cmp);
            // How much of the picture they hide, and of the strip about the horizon where others are seen.
            let (a, c) = (b.clear_frame().rgb, none.clear_frame().rgb);
            let hides = |rows: std::ops::Range<usize>| { let n = rows.len() * 1024; rows.flat_map(|y| (0..1024).map(move |x| (y * 1024 + x) * 3)).filter(|i| (0..3).any(|k| a[i + k].abs_diff(c[i + k]) > 7)).count() as f32 / n as f32 * 100.0 };
            println!("    hides {:.1} % of the picture, {:.1} % of rows 200 to 340", hides(0..576), hides(200..340));
            println!("gun {g} {}: {:.1} ms (middle {:.1})", if aims { "aimed" } else { "low" }, took[0], took[took.len() / 2]);
        }
    }
}

/// How much a point of the picture changes on the mean when the gun goes on by a third of a point: what glitters changes much.
fn moves(style: &Style) {
    for g in 0..4u8 {
        let all = gun(g, dressed(g as usize), 0.0009);
        let size = [420, 300];
        let at = |by: f32| studio(&all, style, &Shot { eye: [-0.30 + by, 0.28, -0.34], at: [by, 0.0, 0.10], wide: 0.38, size });
        let (a, b) = (at(0.0), at(0.0003));
        let off: f32 = a.iter().zip(&b).map(|(a, b)| (f32::from(*a) - f32::from(*b)).abs()).sum::<f32>() / a.len() as f32;
        println!("gun {g}: {off:.2} of 255 a point for a third of a point");
    }
}

/// The gun and the hands before the camera on his chest go three centimetres to the right and up in steps of half a millimetre. What goes smoothly changes from
/// one picture to the next as it did to the one before; how far it does not, on the mean over the points that show them, is what one sees as glitter.
fn glitters(seeds: [u64; 2]) {
    for (word, seed) in [("sunny", seeds[0]), ("grey", seeds[1])] {
        for g in 0..4usize {
            for aims in [false, true] {
                let b = chest(seed, g, dressed(g), aims);
                let at = |k: usize| b.his_arms_set_off([k as f32 * 0.00035, k as f32 * 0.00035, 0.0]).expect("he has arms");
                let all: Vec<Vec<u8>> = (0..61).map(at).collect();
                let (mut sum, mut large, mut n) = (0.0f64, 0u64, 0u64);
                for three in all.windows(3) {
                    for ((a, b), c) in three[0].chunks_exact(3).zip(three[1].chunks_exact(3)).zip(three[2].chunks_exact(3)) {
                        if [a, b, c].iter().any(|p| p[0] != 120 || p[2] != 120) {
                            let off = (i32::from(a[1]) - 2 * i32::from(b[1]) + i32::from(c[1])).abs();
                            (sum, large, n) = (sum + f64::from(off), large + u64::from(off > 24), n + 1);
                        }
                    }
                }
                println!("{word}, gun {g} {}: {:.3} of 255 a point, {:.3} % of points by more than 24", if aims { "aimed" } else { "low" }, sum / n as f64, large as f64 / n as f64 * 100.0);
            }
        }
    }
}

/// The camera on his chest in eight places of a whole island: villages, woods and open land, with somebody about, his gun low or up.
fn places(seed: u64) -> Vec<(String, Battle)> {
    let base = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 6, like: false, drones: false, ..BattleConfig::field() });
    (0..8usize).map(|k| {
        let mut b = base.clone();
        let v = b.land.villages[k % b.land.villages.len()];
        let way = k as f32 * 2.4;
        let (x, z) = (0..200).map(|n| { let a = way + n as f32 * 0.37; let far = v.r * [0.55, 1.5][k / 2 % 2] + n as f32 * 0.4; (v.x + far * a.sin(), v.z + far * a.cos()) }).find(|(x, z)| b.free(*x, *z) && b.land.height(*x, *z) > 1.0).expect("a place");
        b.set_down(x, z, (v.x - x).atan2(v.z - z) + if k % 4 == 3 { 2.5 } else { 0.0 });
        b.config.like = false;
        let yaw = b.fighters[0].yaw;
        for i in 1..b.fighters.len() {
            let (far, aside) = (2.5 + i as f32 * 3.1, 0.5 * (i as f32 * 1.7).sin());
            let (px, pz) = (x + (yaw + aside).sin() * far, z + (yaw + aside).cos() * far);
            let y = b.land.surface(px, pz);
            let f = &mut b.fighters[i];
            (f.x, f.y, f.z, f.yaw, f.stance, f.alive, f.health, f.armed, f.mag, f.gun) = (px, y, pz, i as f32, 0, true, 100.0, i != 1, 0, (i % 4) as u8);
        }
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare, me.gun, me.kit.parts) = (true, 20, 0, (k % 4) as u8, dressed(k % 4));
        b.act_unseen(&[StepInput { buttons: if k % 2 == 1 { vec!["1".into()] } else { Vec::new() }, ..StepInput::wait(10) }]).expect("lawful");
        (format!("whole_{k}_{}_{}", ["village", "before"][k / 2 % 2], if k % 2 == 1 { "aimed" } else { "low" }), b)
    }).collect()
}

/// Where the ticks of such a picture go, in millions, over all threads; TIMES: how many of each. With a WHAT it writes them too.
fn wholes(seed: u64, folder: &str, wants: &str) {
    use sandbox_game::battleground::took;
    let times: usize = std::env::var("TIMES").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let mut sums = [0.0f64; took::NAMES.len()];
    let all = places(seed);
    for (name, b) in &all {
        let f = b.clear_frame();
        if !wants.is_empty() {
            saves(folder, wants, name, [1024, 576], || f.rgb);
        }
        took::taken();
        let mut best = [f64::INFINITY; took::NAMES.len()];
        for _ in 0..times {
            std::hint::black_box(b.clear_frame());
            took::taken().iter().zip(&mut best).for_each(|(t, best)| *best = best.min(*t as f64 / 1e6));
        }
        sums.iter_mut().zip(best).for_each(|(s, b)| *s += b / all.len() as f64);
    }
    for (name, much) in took::NAMES.iter().zip(sums) {
        println!("{name:<26} {much:>7.0}");
    }
    println!("{:<26} {:>7.0}", "all", sums.iter().sum::<f64>());
}
