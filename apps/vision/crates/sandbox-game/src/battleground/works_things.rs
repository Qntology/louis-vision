//! What carries power and heat about a works and a town: pylons and poles with their wires, a transformer, cabinets, lamps; pipes on their supports,
//! valves, tanks, towers and chimneys. Measured as the other things out of doors: x along a line, y up, z across.

use std::f32::consts::TAU;

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, Paint, V};
use super::outdoor_things::{beam, dim, glass, mix, rubber, Hull, Out, Sketch, Standing, RUST, SOOT};
use super::props::{metal, of, plain};

type C = [f32; 3];

const GALVANISED: C = [118.0, 122.0, 122.0];
const CONCRETE: C = [140.0, 136.0, 126.0];
const PORCELAIN: C = [92.0, 60.0, 46.0];

fn dice(seed: u32, what: u64) -> Rng {
    Rng::new(u64::from(seed).wrapping_mul(2_654_435_761) ^ what)
}

/// The heights of the three arms of a pylon and how far each reaches to either side.
fn arms(high: f32) -> [(f32, f32); 3] {
    [(high * 0.68, 4.4), (high * 0.79, 5.4), (high * 0.9, 3.6)]
}

/// Where the wires hang from, about the foot of the thing: of a pylon or a pole. What carries none has none.
pub(super) fn holds(what: &Out) -> Vec<V> {
    match what {
        Out::Pylon { high, .. } => arms(*high).into_iter().flat_map(|(y, out)| [-out, out].map(|z| [0.0, y - 1.35, z])).collect(),
        Out::PowerPole { high, concrete, .. } => {
            if *concrete {
                vec![[0.0, high + 0.2, -0.75], [0.0, high + 0.2, -0.25], [0.0, high + 0.2, 0.25], [0.0, high + 0.2, 0.75]]
            } else {
                vec![[0.0, high - 0.02, -0.8], [0.0, high + 0.38, 0.0], [0.0, high - 0.02, 0.8]]
            }
        }
        _ => Vec::new(),
    }
}

/// The wires from one pylon or pole to the next, sagging by `sags`: as many as both can hold. Both should have a foot height, or stand on flat land.
pub fn wires_between(a: &Standing, b: &Standing, sags: f32) -> Vec<Standing> {
    let over = |s: &Standing, p: V| -> V { [s.at[0] + s.x[0] * p[0] + s.z[0] * p[2], p[1], s.at[1] + s.x[1] * p[0] + s.z[1] * p[2]] };
    let rise = b.y.unwrap_or(0.0) - a.y.unwrap_or(0.0);
    let from: Vec<V> = holds(&a.what).into_iter().map(|p| over(a, p)).collect();
    let mut to: Vec<V> = holds(&b.what).into_iter().map(|p| over(b, p)).collect();
    let heavy = matches!(a.what, Out::Pylon { .. });
    from.into_iter().filter_map(|p| {
        // Each goes to the nearest free one of the other, as high: lines do not cross because one of the two was turned about.
        let k = (0..to.len()).min_by(|i, j| {
            let far = |q: &V| (q[0] - p[0]).hypot(q[2] - p[2]) + 4.0 * (q[1] - p[1]).abs();
            far(&to[*i]).total_cmp(&far(&to[*j]))
        })?;
        let q = to.swap_remove(k);
        let from = [p[0] - a.at[0], p[1], p[2] - a.at[1]];
        let to = [q[0] - a.at[0], q[1] + rise, q[2] - a.at[1]];
        let what = if heavy { Out::Line { from, to, sags } } else { Out::Wire { from, to, sags } };
        Some(Standing { what, at: a.at, y: a.y, x: [1.0, 0.0], z: [0.0, 1.0] })
    }).collect()
}

/// A thick cable of a high line: it is seen much farther than a wire of the streets.
pub(super) fn line(b: &mut Sketch, from: V, to: V, sags: f32) {
    let at = |t: f32| -> V { std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t - if k == 1 { 4.0 * sags * t * (1.0 - t) } else { 0.0 }) };
    (0..12).for_each(|k| b.tube(at(k as f32 / 12.0), at((k + 1) as f32 / 12.0), 0.045, plain([40.0, 40.0, 40.0])));
}

/// A string of insulators from a place downwards.
fn insulators(b: &mut Sketch, top: V, long: f32) {
    let end = [top[0], top[1] - long, top[2]];
    b.tube(top, end, 0.035, metal(GALVANISED));
    for k in 0..3 {
        let y = top[1] - long * (0.25 + 0.24 * k as f32);
        b.drum([top[0], y - 0.05, top[2]], [top[0], y + 0.05, top[2]], 0.13, glass([70.0, 104.0, 100.0]));
    }
}

/// A lattice pylon of a high line, `high` from 18 to 26 m, its three arms across (z).
pub(super) fn pylon(b: &mut Sketch, high: f32, seed: u32) {
    let mut d = dice(seed, 31);
    let steel = metal(mix(GALVANISED, RUST, d.range_f32(0.0, 0.3)).map(|v| v * 0.9));
    let (foot, waist, top) = (high * 0.13, 0.75f32, 0.55f32);
    let waist_at = high * 0.62;
    let leg = |k: usize, y: f32| -> V {
        let r = if y < waist_at { foot + (waist - foot) * y / waist_at } else { waist + (top - waist) * (y - waist_at) / (high * 0.92 - waist_at) };
        let (x, z) = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][k % 4];
        [x * r, y, z * r]
    };
    for (y0, y1, fields) in [(0.0, waist_at, 4u32), (waist_at, high * 0.92, 3)] {
        (0..4).for_each(|k| b.tube(leg(k, y0), leg(k, y1), 0.095, steel));
        // Fields grow shorter as the mast grows narrow.
        let share = |n: u32| 1.0 - (1.0 - n as f32 / fields as f32).powf(1.25);
        for n in 0..fields {
            let (a, e) = (y0 + (y1 - y0) * share(n), y0 + (y1 - y0) * share(n + 1));
            for k in 0..4usize {
                let (p, q) = if (n as usize + k) % 2 == 0 { (leg(k, a), leg(k + 1, e)) } else { (leg(k + 1, a), leg(k, e)) };
                b.tube(p, q, 0.05, steel);
                if y0 < 1.0 || k % 2 == 1 {
                    b.tube(leg(k, e), leg(k + 1, e), 0.05, steel);
                }
            }
        }
    }
    // The peak for the wire that takes the lightning.
    (0..4).for_each(|k| b.tube(leg(k, high * 0.92), [0.0, high, 0.0], 0.07, steel));
    for (y, out) in arms(high) {
        for side in [-1.0f32, 1.0] {
            let tip = [0.0, y, side * out];
            for x in [-1.0f32, 1.0] {
                b.tube([x * 0.65, y, side * 0.65], tip, 0.065, steel);
            }
            b.tube([0.0, y + 1.25, side * 0.55], tip, 0.05, steel);
            b.tube([0.0, y, side * out * 0.5], [0.0, y + 0.72, side * (0.55 + (out - 0.55) * 0.45)], 0.035, steel);
            insulators(b, tip, 1.35);
        }
    }
    // The blocks it stands on.
    (0..4).for_each(|k| { let p = leg(k, 0.0); b.cube([p[0] - 0.22, -0.05, p[2] - 0.22], [p[0] + 0.22, 0.3, p[2] + 0.22], of(Kind::Canvas, CONCRETE)); });
}

pub(super) fn pylon_hull(high: f32) -> Vec<Hull> {
    let foot = high * 0.13;
    let mut all = Vec::new();
    for x in [-1.0f32, 1.0] {
        for z in [-1.0f32, 1.0] {
            // Each leg leans in: four short posts follow it.
            for k in 0..4 {
                let (y0, y1) = (high * 0.15 * k as f32, high * 0.15 * (k + 1) as f32);
                let r = foot + (0.75 - foot) * (y0 + y1) / 2.0 / (high * 0.62);
                let (cx, cz) = (x * r, z * r);
                all.push(([cx - 0.05, y0, cz - 0.05], [cx + 0.05, y1, cz + 0.05], GALVANISED));
            }
        }
    }
    all
}

/// A pole of a line along the streets, 7 to 11 m: of concrete with a steel arm for four wires, or of wood with a cross bar for three.
pub(super) fn power_pole(b: &mut Sketch, high: f32, concrete: bool, seed: u32) {
    let mut d = dice(seed, 32);
    let steel = metal([84.0, 82.0, 78.0]);
    if concrete {
        let stone = of(Kind::Canvas, CONCRETE.map(|v| v * d.range_f32(0.85, 1.05)));
        b.frustum([-0.17, 0.17], [-0.11, 0.11], [0.0, high], [-0.14, 0.14], [-0.09, 0.09], stone);
        beam(b, [0.14, high, -0.85], [0.14, high, 0.85], 0.07, 0.07, steel);
        for z in [-0.75f32, -0.25, 0.25, 0.75] {
            b.drum([0.14, high + 0.02, z], [0.14, high + 0.2, z], 0.045, glass([70.0, 104.0, 100.0]));
        }
        b.tube([0.14, high - 0.02, -0.55], [0.0, high - 0.45, -0.1], 0.025, steel);
        b.tube([0.14, high - 0.02, 0.55], [0.0, high - 0.45, 0.1], 0.025, steel);
    } else {
        let wood = of(Kind::Wood, [96.0, 78.0, 58.0].map(|v| v * d.range_f32(0.8, 1.1)));
        b.limb([0.0, 0.0, 0.0], [0.0, high + 0.2, 0.0], 0.16, 0.11, wood);
        beam(b, [0.13, high - 0.15, -0.95], [0.13, high - 0.15, 0.95], 0.08, 0.1, wood);
        for (y, z, x) in [(high - 0.1, -0.8f32, 0.13f32), (high + 0.25, 0.0, 0.0), (high - 0.1, 0.8, 0.13)] {
            b.tube([x, y, z], [x, y + 0.08, z], 0.018, steel);
            b.drum([x, y + 0.04, z], [x, y + 0.14, z], 0.045, metal([180.0, 178.0, 170.0]));
        }
        for z in [-0.55f32, 0.55] {
            b.tube([0.13, high - 0.2, z], [0.05, high - 0.75, 0.0], 0.018, steel);
        }
    }
    // A band with a number painted out, and on some a box with a cable down.
    b.drum([0.0, 1.5, 0.0], [0.0, 1.75, 0.0], 0.17, metal([150.0, 140.0, 100.0]));
    if seed % 3 == 0 {
        b.cube([-0.34, high * 0.55, -0.16], [-0.14, high * 0.55 + 0.5, 0.16], metal([110.0, 112.0, 108.0]));
        b.tube([-0.2, high * 0.55, 0.0], [-0.17, 0.05, 0.0], 0.016, rubber(SOOT));
    }
}

pub(super) fn power_pole_hull(high: f32) -> Vec<Hull> {
    vec![([-0.08, 0.0, -0.08], [0.08, high, 0.08], CONCRETE)]
}

/// A transformer on its pad: the tank with fins, bushings on top, the vessel for its oil.
pub(super) fn transformer(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 33);
    let c = [[96.0, 104.0, 98.0], [120.0, 124.0, 122.0], [78.0, 90.0, 72.0]][(seed % 3) as usize];
    let (paint, shade) = (Paint { c, c2: mix(c, RUST, 0.3), c3: c, kind: Kind::Camo, seed }, metal(dim(c, 0.78)));
    b.cube([-1.6, 0.0, -1.25], [1.6, 0.28, 1.25], of(Kind::Canvas, CONCRETE));
    for x in [-0.8f32, 0.8] {
        b.cube([x - 0.08, 0.28, -0.85], [x + 0.08, 0.42, 0.85], metal(SOOT));
    }
    b.cube([-1.05, 0.42, -0.6], [1.05, 1.95, 0.6], paint);
    b.cube([-1.12, 1.95, -0.67], [1.12, 2.05, 0.67], shade);
    // Fins on both long sides, with the pipes that feed them.
    for side in [-1.0f32, 1.0] {
        for k in 0..9 {
            let x = -0.9 + k as f32 * 0.225;
            b.cube([x - 0.022, 0.6, side * 0.68], [x + 0.022, 1.7, side * 1.02], paint);
        }
        for y in [0.68f32, 1.62] {
            b.tube([-0.92, y, side * 0.72], [0.92, y, side * 0.72], 0.06, shade);
        }
    }
    // Three tall bushings of high voltage and three small ones.
    for (k, x) in [-0.6f32, 0.0, 0.6].into_iter().enumerate() {
        let (foot, top) = ([x, 2.05, -0.32], [x, 2.75, -0.38 - 0.04 * k as f32]);
        b.limb(foot, top, 0.08, 0.05, metal(PORCELAIN));
        for t in [0.3f32, 0.55, 0.8] {
            let p: V = std::array::from_fn(|i| foot[i] + (top[i] - foot[i]) * t);
            b.drum([p[0], p[1] - 0.025, p[2]], [p[0], p[1] + 0.025, p[2]], 0.12 - 0.03 * t, metal(PORCELAIN));
        }
        b.ball([top[0], top[1] + 0.04, top[2]], 0.045, metal(GALVANISED));
        b.limb([x * 0.6, 2.05, 0.36], [x * 0.6, 2.35, 0.36], 0.05, 0.035, metal(PORCELAIN));
    }
    b.drum([-1.0, 2.35, 0.12], [0.35, 2.35, 0.12], 0.2, shade);
    b.tube([0.3, 2.35, 0.12], [0.75, 2.05, 0.12], 0.035, shade);
    // A valve, a gauge, and a yellow plate that warns.
    b.drum([1.05, 0.65, 0.2], [1.18, 0.65, 0.2], 0.07, shade);
    b.drum([1.05, 1.55, -0.2], [1.09, 1.55, -0.2], 0.1, glass([190.0, 190.0, 180.0]));
    b.cube([1.05, 1.0, -0.18], [1.062, 1.32, 0.18], metal([184.0, 150.0, 40.0]));
    b.cube([1.06, 1.06, -0.02], [1.068, 1.26, 0.02], plain([30.0, 28.0, 24.0]));
    b.tube([1.3, 0.28, -1.0], [1.3, d.range_f32(0.6, 0.9), -1.0], 0.04, metal(SOOT));
}

pub(super) fn transformer_hull() -> Vec<Hull> {
    vec![([-1.57, 0.0, -1.22], [1.57, 0.27, 1.22], CONCRETE), ([-1.03, 0.42, -0.58], [1.03, 1.94, 0.58], [90.0, 96.0, 90.0]), ([-0.9, 0.62, -0.98], [0.9, 1.68, 0.98], [90.0, 96.0, 90.0])]
}

/// A switch cabinet on a plinth, its doors to +z; some stand open.
pub(super) fn switch_cabinet(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 34);
    let c = if seed % 2 == 0 { [128.0, 130.0, 124.0] } else { [92.0, 106.0, 90.0] };
    let (paint, shade, dark) = (metal(c.map(|v| v * d.range_f32(0.9, 1.06))), metal(dim(c, 0.75)), plain([28.0, 28.0, 28.0]));
    b.cube([-0.68, 0.0, -0.24], [0.68, 0.16, 0.24], of(Kind::Canvas, CONCRETE));
    b.cube([-0.62, 0.16, -0.2], [0.62, 1.52, 0.18], paint);
    b.frustum([-0.68, 0.68], [-0.66, 0.66], [1.52, 1.62], [-0.26, 0.27], [-0.22, 0.2], shade);
    let open = seed % 4 == 3;
    for (k, x) in [-0.31f32, 0.31].into_iter().enumerate() {
        if open && k == 1 {
            b.cube([0.02, 0.22, 0.17], [0.6, 1.47, 0.188], dark);
            for row in 0..4 {
                for n in 0..4 {
                    let (x, y) = (0.07 + n as f32 * 0.13, 0.4 + row as f32 * 0.26);
                    b.cube([x, y, 0.18], [x + 0.09, y + 0.14, 0.21], metal([150.0, 146.0, 134.0]));
                }
            }
            beam(b, [0.62, 0.85, 0.19], [1.0, 0.85, 0.62], 0.03, 1.28, paint);
        } else {
            b.cube([x - 0.29, 0.22, 0.17], [x + 0.29, 1.47, 0.2], paint);
            (0..4).for_each(|n| b.cube([x - 0.17, 1.22 + n as f32 * 0.05, 0.196], [x + 0.17, 1.24 + n as f32 * 0.05, 0.206], dark));
            b.cube([x + 0.16, 0.8, 0.2], [x + 0.2, 0.94, 0.225], shade);
        }
    }
    b.cube([-0.42, 0.9, 0.2], [-0.2, 1.1, 0.205], metal([184.0, 150.0, 40.0]));
    b.cube([-0.32, 0.93, 0.204], [-0.3, 1.06, 0.209], dark);
    b.tube([-0.5, 0.16, -0.18], [-0.75, 0.0, -0.22], 0.03, rubber(SOOT));
}

pub(super) fn switch_cabinet_hull() -> Vec<Hull> {
    vec![([-0.6, 0.0, -0.19], [0.6, 1.5, 0.17], [118.0, 120.0, 114.0])]
}

/// A work light on a tripod, some 2.5 m, its two lamps to +z. `lit` makes their faces bright.
pub(super) fn flood_light(b: &mut Sketch, lit: bool) {
    let (steel, yellow) = (metal([70.0, 72.0, 72.0]), metal([168.0, 134.0, 40.0]));
    for a in [1.57f32, 3.67, 5.76] {
        b.tube([0.62 * a.cos(), 0.02, 0.62 * a.sin()], [0.0, 0.72, 0.0], 0.022, steel);
        b.tube([0.33 * a.cos(), 0.36, 0.33 * a.sin()], [0.0, 0.32, 0.0], 0.012, steel);
    }
    b.tube([0.0, 0.25, 0.0], [0.0, 1.6, 0.0], 0.028, steel);
    b.tube([0.0, 1.55, 0.0], [0.0, 2.35, 0.0], 0.02, steel);
    b.tube([-0.38, 2.35, 0.0], [0.38, 2.35, 0.0], 0.022, steel);
    for x in [-0.3f32, 0.3] {
        b.cube([x - 0.19, 2.36, -0.09], [x + 0.19, 2.62, 0.06], yellow);
        let face = if lit { of(Kind::Lamp, [255.0, 244.0, 214.0]) } else { glass([170.0, 174.0, 170.0]) };
        b.cube([x - 0.16, 2.39, 0.055], [x + 0.16, 2.59, 0.075], face);
        (0..3).for_each(|k| b.cube([x - 0.17, 2.4 + k as f32 * 0.07, -0.13], [x + 0.17, 2.42 + k as f32 * 0.07, -0.09], steel));
    }
    b.tube([0.0, 2.3, -0.03], [0.5, 0.03, -0.35], 0.012, rubber(SOOT));
}

/// A street lamp with two arms, over both sides of a road (along x).
pub(super) fn double_lamp(b: &mut Sketch, high: f32) {
    let grey = metal([124.0, 124.0, 120.0]);
    b.limb([0.0, 0.0, 0.0], [0.0, high * 0.9, 0.0], 0.11, 0.065, grey);
    b.drum([0.0, 0.0, 0.0], [0.0, 0.6, 0.0], 0.16, grey);
    for s in [-1.0f32, 1.0] {
        let bow = |k: u32| -> V { let t = k as f32 / 5.0; [s * 1.5 * t, high * 0.9 + high * 0.1 * (t * std::f32::consts::FRAC_PI_2).sin(), 0.0] };
        (0..5).for_each(|k| b.tube(bow(k), bow(k + 1), 0.042, grey));
        b.cube([(s * 1.35).min(s * 2.05), high - 0.07, -0.13], [(s * 1.35).max(s * 2.05), high + 0.06, 0.13], metal([146.0, 146.0, 142.0]));
        b.cube([(s * 1.5).min(s * 1.98), high - 0.1, -0.1], [(s * 1.5).max(s * 1.98), high - 0.06, 0.1], glass([214.0, 208.0, 190.0]));
    }
}

/// A lamp of a park or a yard of flats, some 3.5 m: a post with a round or a hooded head.
pub(super) fn park_lamp(b: &mut Sketch, high: f32, seed: u32) {
    let iron = metal(if seed % 2 == 0 { [42.0, 50.0, 46.0] } else { [96.0, 98.0, 96.0] });
    b.limb([0.0, 0.0, 0.0], [0.0, 0.35, 0.0], 0.13, 0.08, iron);
    b.limb([0.0, 0.3, 0.0], [0.0, high - 0.35, 0.0], 0.055, 0.04, iron);
    b.drum([0.0, high - 0.38, 0.0], [0.0, high - 0.3, 0.0], 0.1, iron);
    if seed % 3 == 0 {
        b.ball([0.0, high - 0.08, 0.0], 0.23, glass([198.0, 196.0, 180.0]));
        b.drum([0.0, high + 0.12, 0.0], [0.0, high + 0.17, 0.0], 0.1, iron);
    } else {
        b.frustum([-0.12, 0.12], [-0.19, 0.19], [high - 0.3, high], [-0.12, 0.12], [-0.19, 0.19], glass([190.0, 188.0, 170.0]));
        for x in [-1.0f32, 1.0] {
            for z in [-1.0f32, 1.0] {
                b.tube([x * 0.12, high - 0.3, z * 0.12], [x * 0.19, high, z * 0.19], 0.012, iron);
            }
        }
        b.frustum([-0.27, 0.27], [-0.05, 0.05], [high, high + 0.16], [-0.27, 0.27], [-0.05, 0.05], iron);
        b.ball([0.0, high + 0.19, 0.0], 0.035, iron);
    }
}

/// The lagging of a heating pipe from a to e: silver sheet in lengths with bands, here and there new, torn or patched.
fn lagged(b: &mut Sketch, a: V, e: V, r: f32, d: &mut Rng) {
    use super::figure::solid::{add, len, mul, sub, unit};
    let long = len(sub(e, a));
    let way = unit(sub(e, a));
    let n = (long / 1.5).round().max(1.0) as u32;
    let at = |t: f32| add(a, mul(way, t));
    for k in 0..n {
        let (p, q) = (long * k as f32 / n as f32, long * (k + 1) as f32 / n as f32);
        let lot = d.below(9);
        let c: C = match lot {
            0 => [112.0, 92.0, 72.0],
            1 => [62.0, 58.0, 54.0],
            2 => [170.0, 172.0, 170.0],
            _ => [136.0, 138.0, 136.0],
        };
        let thick = if lot == 0 { r * 0.9 } else { r * d.range_f32(0.98, 1.02) };
        b.drum(at(p), at(q), thick, Paint { c: c.map(|v| v * d.range_f32(0.88, 1.08)), c2: mix(c, [96.0, 84.0, 70.0], 0.5), c3: c, kind: Kind::Camo, seed: d.below(1000) });
        b.drum(at(p), at(p + 0.06), thick + 0.012, metal([96.0, 96.0, 94.0]));
    }
    b.ball(a, r * 0.98, metal([130.0, 132.0, 130.0]));
    b.ball(e, r * 0.98, metal([130.0, 132.0, 130.0]));
}

/// A support of heating pipes: two posts (or one of concrete) and a cross bar under them.
fn support(b: &mut Sketch, x: f32, under: f32, concrete: bool) {
    let paint = if concrete { of(Kind::Canvas, CONCRETE) } else { metal([92.0, 70.0, 56.0]) };
    if concrete {
        b.cube([x - 0.18, 0.0, -0.18], [x + 0.18, under - 0.2, 0.18], paint);
    } else {
        for z in [-0.6f32, 0.6] {
            b.cube([x - 0.07, 0.0, z - 0.07], [x + 0.07, under - 0.12, z + 0.07], paint);
        }
        beam(b, [x, 0.25, -0.6], [x, under - 0.35, 0.6], 0.04, 0.04, paint);
        beam(b, [x, 0.25, 0.6], [x, under - 0.35, -0.6], 0.04, 0.04, paint);
    }
    b.cube([x - 0.12, under - 0.2, -0.9], [x + 0.12, under, 0.9], paint);
}

const PIPE: f32 = 0.27;
const APART: f32 = 0.46;

/// Two heating pipes of `long` m on supports every 6 m or so, their underside `high` above the ground.
pub(super) fn heat_pipes(b: &mut Sketch, long: f32, high: f32, seed: u32) {
    let mut d = dice(seed, 35);
    let half = long / 2.0;
    let n = (long / 6.0).round().max(1.0) as u32;
    for k in 0..=n {
        let x = -half + 0.25 + k as f32 * (long - 0.5) / n as f32;
        support(b, x, high, seed % 2 == 0);
    }
    for z in [-APART, APART] {
        lagged(b, [-half, high + PIPE, z], [half, high + PIPE, z], PIPE, &mut d);
    }
    // A rag of lagging that hangs.
    let x = d.range_f32(-half * 0.7, half * 0.7);
    beam(b, [x, high + 0.1, APART + 0.2], [x + 0.15, high - 0.45, APART + 0.27], 0.3, 0.015, of(Kind::Cloth, [110.0, 100.0, 82.0]));
}

pub(super) fn heat_pipes_hull(long: f32, high: f32, seed: u32) -> Vec<Hull> {
    let half = long / 2.0;
    let mut all = vec![
        ([-half + 0.05, high + 0.1, -APART - 0.16], [half - 0.05, high + 0.44, -APART + 0.16], [130.0, 130.0, 126.0]),
        ([-half + 0.05, high + 0.1, APART - 0.16], [half - 0.05, high + 0.44, APART + 0.16], [130.0, 130.0, 126.0]),
    ];
    let n = (long / 6.0).round().max(1.0) as u32;
    for k in 0..=n {
        let x = -half + 0.25 + k as f32 * (long - 0.5) / n as f32;
        if seed % 2 == 0 {
            all.push(([x - 0.16, 0.0, -0.16], [x + 0.16, high - 0.22, 0.16], CONCRETE));
        } else {
            for z in [-0.6f32, 0.6] {
                all.push(([x - 0.06, 0.0, z - 0.06], [x + 0.06, high - 0.14, z + 0.06], [92.0, 70.0, 56.0]));
            }
        }
    }
    all
}

/// Where the pipes go up and over a road: risers at both ends of `wide` m, the run between them `high` up. It joins runs whose underside is `low`.
pub(super) fn pipe_portal(b: &mut Sketch, wide: f32, low: f32, high: f32, seed: u32) {
    let mut d = dice(seed, 36);
    let half = wide / 2.0;
    for x in [-half - 0.35, half + 0.35] {
        support(b, x, low.max(0.5), seed % 2 == 0);
    }
    for (k, z) in [-APART, APART].into_iter().enumerate() {
        let inset = k as f32 * 0.04;
        let (x0, x1, y0, y1) = (-half + inset, half - inset, low + PIPE, high + PIPE);
        lagged(b, [x0 - 0.9, y0, z], [x0, y0, z], PIPE, &mut d);
        lagged(b, [x0, y0, z], [x0, y1, z], PIPE, &mut d);
        lagged(b, [x0, y1, z], [x1, y1, z], PIPE, &mut d);
        lagged(b, [x1, y1, z], [x1, y0, z], PIPE, &mut d);
        lagged(b, [x1, y0, z], [x1 + 0.9, y0, z], PIPE, &mut d);
    }
    // Braces that hold the risers together.
    let steel = metal([92.0, 70.0, 56.0]);
    for x in [-half + 0.02, half - 0.02] {
        for y in [(low + high) / 2.0, high] {
            b.cube([x - 0.05, y - 0.04, -APART - 0.32], [x + 0.05, y + 0.04, APART + 0.32], steel);
        }
    }
}

pub(super) fn pipe_portal_hull(wide: f32, low: f32, high: f32) -> Vec<Hull> {
    let half = wide / 2.0;
    let c = [130.0, 130.0, 126.0];
    let mut all = Vec::new();
    for z in [-APART, APART] {
        for x in [-half + 0.02, half - 0.02] {
            all.push(([x - 0.15, low + 0.12, z - 0.15], [x + 0.15, high + 0.1, z + 0.15], c));
        }
        all.push(([-half + 0.17, high + 0.1, z - 0.15], [half - 0.17, high + 0.44, z + 0.15], c));
    }
    all
}

/// A corner of the pipes: they come from -x and leave to +z, `high` above the ground.
pub(super) fn pipe_bend(b: &mut Sketch, high: f32, seed: u32) {
    let mut d = dice(seed, 37);
    support(b, -0.75, high, seed % 2 == 0);
    let y = high + PIPE;
    for off in [-APART, APART] {
        // Both turn about one middle, at x = -1.2 and z = 1.2.
        let r = 1.2 - off;
        let turn = |t: f32| -> V { let a = t * std::f32::consts::FRAC_PI_2; [-1.2 + r * a.sin(), y, 1.2 - r * a.cos()] };
        lagged(b, [-1.6, y, off], [-1.2, y, off], PIPE, &mut d);
        let paint = metal([134.0, 136.0, 134.0].map(|v| v * d.range_f32(0.88, 1.06)));
        (0..4).for_each(|k| b.tube(turn(k as f32 / 4.0), turn((k + 1) as f32 / 4.0), PIPE, paint));
        let end = turn(1.0);
        lagged(b, end, [end[0], y, 1.9], PIPE, &mut d);
    }
}

pub(super) fn pipe_bend_hull(high: f32) -> Vec<Hull> {
    let c = [130.0, 130.0, 126.0];
    vec![([-1.5, high + 0.1, -APART - 0.15], [-0.5, high + 0.44, -APART + 0.15], c), ([-1.5, high + 0.1, APART - 0.15], [-1.15, high + 0.44, APART + 0.15], c), ([-0.81, 0.0, -0.05], [-0.69, high - 0.22, 0.05], c)]
}

/// A hand wheel on a stem at a place, its face up.
fn hand_wheel(b: &mut Sketch, at: V, r: f32, paint: Paint) {
    let p = |k: u32| -> V { let a = k as f32 * TAU / 10.0; [at[0] + r * a.cos(), at[1], at[2] + r * a.sin()] };
    (0..10).for_each(|k| b.tube(p(k), p(k + 1), r * 0.1, paint));
    (0..4).for_each(|k| b.tube(at, [at[0] + r * (k as f32 * 1.571).cos(), at[1], at[2] + r * (k as f32 * 1.571).sin()], r * 0.07, paint));
    b.ball(at, r * 0.16, paint);
}

/// A big valve in a run of pipe along x, on a block, with its wheel.
pub(super) fn valve(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 38);
    let pipe = metal(mix([92.0, 96.0, 98.0], RUST, d.range_f32(0.1, 0.5)));
    let red = metal([128.0, 52.0, 40.0]);
    b.cube([-0.35, 0.0, -0.3], [0.35, 0.28, 0.3], of(Kind::Canvas, CONCRETE));
    b.drum([-1.0, 0.6, 0.0], [1.0, 0.6, 0.0], 0.19, pipe);
    for x in [-0.34f32, -0.26, 0.2, 0.28] {
        b.drum([x, 0.6, 0.0], [x + 0.06, 0.6, 0.0], 0.29, pipe);
    }
    b.limb([0.0, 0.42, 0.0], [0.0, 0.78, 0.0], 0.24, 0.24, red);
    b.drum([0.0, 0.8, 0.0], [0.0, 0.98, 0.0], 0.14, red);
    b.tube([0.0, 0.98, 0.0], [0.0, 1.28, 0.0], 0.028, metal([150.0, 150.0, 144.0]));
    hand_wheel(b, [0.0, 1.28, 0.0], 0.26, if seed % 2 == 0 { red } else { metal([50.0, 54.0, 56.0]) });
    for x in [-0.85f32, 0.85] {
        b.cube([x - 0.06, 0.0, -0.08], [x + 0.06, 0.42, 0.08], metal([70.0, 60.0, 52.0]));
    }
}

pub(super) fn valve_hull() -> Vec<Hull> {
    vec![([-0.97, 0.47, -0.12], [0.97, 0.73, 0.12], [92.0, 96.0, 98.0]), ([-0.33, 0.0, -0.28], [0.33, 0.27, 0.28], CONCRETE)]
}

/// A pipe on low concrete sleepers, along x.
pub(super) fn low_pipe(b: &mut Sketch, long: f32, seed: u32) {
    let mut d = dice(seed, 39);
    let half = long / 2.0;
    let n = (long / 2.5).round().max(1.0) as u32;
    for k in 0..n {
        let x = -half + (k as f32 + 0.5) * long / n as f32;
        b.cube([x - 0.15, 0.0, -0.4], [x + 0.15, 0.2, 0.4], of(Kind::Canvas, CONCRETE.map(|v| v * d.range_f32(0.8, 1.05))));
    }
    let r = 0.2;
    if seed % 2 == 0 {
        lagged(b, [-half, 0.2 + r, 0.0], [half, 0.2 + r, 0.0], r, &mut d);
    } else {
        let c = mix([86.0, 80.0, 70.0], RUST, d.range_f32(0.2, 0.7));
        b.drum([-half, 0.2 + r, 0.0], [half, 0.2 + r, 0.0], r, Paint { c, c2: dim(c, 0.7), c3: c, kind: Kind::Camo, seed });
        for k in 0..=n {
            let x = -half + k as f32 * (long - 0.08) / n as f32;
            b.drum([x, 0.2 + r, 0.0], [x + 0.08, 0.2 + r, 0.0], r + 0.06, metal(dim(c, 0.8)));
        }
    }
}

pub(super) fn low_pipe_hull(long: f32) -> Vec<Hull> {
    let half = long / 2.0;
    vec![([-half + 0.05, 0.08, -0.13], [half - 0.05, 0.52, 0.13], [110.0, 108.0, 100.0])]
}

/// A gas tank lying on two saddles, some 6.4 m long and 2.4 high.
pub(super) fn gas_tank(b: &mut Sketch, c: C, seed: u32) {
    let (paint, shade) = (Paint { c, c2: mix(c, RUST, 0.25), c3: c, kind: Kind::Camo, seed }, metal(dim(c, 0.72)));
    let (y, r) = (1.55f32, 1.05f32);
    b.drum([-2.5, y, 0.0], [2.5, y, 0.0], r, paint);
    for way in [-1.0f32, 1.0] {
        b.drum([way * 2.5, y, 0.0], [way * 2.8, y, 0.0], r * 0.88, paint);
        b.drum([way * 2.8, y, 0.0], [way * 3.02, y, 0.0], r * 0.66, paint);
        b.ball([way * 2.72, y, 0.0], 0.62, paint);
        let x = way * 1.6;
        b.cube([x - 0.22, 0.0, -0.75], [x + 0.22, 0.75, 0.75], of(Kind::Canvas, CONCRETE));
        b.drum([x - 0.12, y, 0.0], [x + 0.12, y, 0.0], r + 0.02, shade);
    }
    b.drum([0.4, y + r - 0.05, 0.0], [0.4, y + r + 0.22, 0.0], 0.34, shade);
    b.tube([-0.9, y + r - 0.05, 0.0], [-0.9, y + r + 0.35, 0.0], 0.05, shade);
    hand_wheel(b, [-0.9, y + r + 0.35, 0.0], 0.16, metal([128.0, 52.0, 40.0]));
    b.tube([-0.9, y + r + 0.2, 0.0], [-2.6, y + r + 0.2, 0.0], 0.04, shade);
    b.tube([-2.6, y + r + 0.2, 0.0], [-3.1, 0.1, 0.4], 0.04, shade);
    for x in [-0.25f32, 0.15] {
        b.tube([x, 0.0, 1.35], [x, y + r + 0.35, 0.65], 0.022, shade);
    }
    (1..9).for_each(|k| { let t = k as f32 / 9.5; b.tube([-0.25, (y + r + 0.35) * t, 1.35 - 0.7 * t], [0.15, (y + r + 0.35) * t, 1.35 - 0.7 * t], 0.015, shade); });
}

pub(super) fn gas_tank_hull(c: C) -> Vec<Hull> {
    vec![([-2.75, 0.9, -0.72], [2.75, 2.25, 0.72], c), ([-1.8, 0.0, -0.72], [-1.4, 0.74, 0.72], CONCRETE), ([1.4, 0.0, -0.72], [1.8, 0.74, 0.72], CONCRETE)]
}

/// A water tower: a shaft of brick or concrete that widens into its tank, a roof, a walk with a rail and a ladder. Some 20 m.
pub(super) fn water_tower(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 40);
    let brick = seed % 2 == 0;
    let c: C = if brick { [124.0, 78.0, 62.0] } else { [146.0, 142.0, 132.0] };
    let c = c.map(|v| v * d.range_f32(0.9, 1.08));
    let body = Paint { c, c2: dim(c, 0.82), c3: c, kind: Kind::Camo, seed };
    let (trim, steel) = (of(Kind::Canvas, [150.0, 144.0, 132.0]), metal([66.0, 58.0, 50.0]));
    b.drum([0.0, 0.0, 0.0], [0.0, 0.5, 0.0], 2.15, trim);
    b.limb([0.0, 0.5, 0.0], [0.0, 12.0, 0.0], 1.9, 1.55, body);
    for y in [4.4f32, 8.4] {
        b.drum([0.0, y, 0.0], [0.0, y + 0.25, 0.0], 1.9 - 0.35 * y / 12.0 + 0.08, trim);
    }
    for (k, y) in [2.6f32, 6.4, 10.2].into_iter().enumerate() {
        let r = 1.9 - 0.35 * y / 12.0;
        let a = k as f32 * 2.1 + 0.6;
        let (x, z) = (r * a.cos(), r * a.sin());
        b.leaning([x, y, z], [0.06, 0.55, 0.28], [[a.cos(), 0.0, a.sin()], [0.0, 1.0, 0.0], [-a.sin(), 0.0, a.cos()]], plain([34.0, 32.0, 30.0]));
    }
    b.cube([-0.5, 0.0, 1.86], [0.5, 2.2, 2.02], metal([84.0, 70.0, 56.0]));
    // The tank, its bottom swelling out, its roof.
    b.limb([0.0, 12.0, 0.0], [0.0, 13.6, 0.0], 1.6, 3.0, body);
    b.drum([0.0, 13.6, 0.0], [0.0, 17.4, 0.0], 3.1, body);
    b.drum([0.0, 13.55, 0.0], [0.0, 13.85, 0.0], 3.22, trim);
    b.drum([0.0, 17.4, 0.0], [0.0, 17.7, 0.0], 3.3, trim);
    b.limb([0.0, 16.2, 0.0], [0.0, 19.6, 0.0], 3.6, 0.2, metal([84.0, 72.0, 64.0]));
    b.tube([0.0, 19.6, 0.0], [0.0, 21.2, 0.0], 0.05, steel);
    for k in 0..8 {
        let a = k as f32 * 0.785;
        b.leaning([3.08 * a.cos(), 15.4, 3.08 * a.sin()], [0.06, 0.5, 0.22], [[a.cos(), 0.0, a.sin()], [0.0, 1.0, 0.0], [-a.sin(), 0.0, a.cos()]], plain([34.0, 32.0, 30.0]));
    }
    let rail = |k: u32, y: f32| -> V { let a = k as f32 * TAU / 16.0; [3.42 * a.cos(), y, 3.42 * a.sin()] };
    (0..16).for_each(|k| { b.tube(rail(k, 14.9), rail(k + 1, 14.9), 0.035, steel); b.tube(rail(k, 13.85), rail(k, 14.9), 0.025, steel); });
    for x in [-0.22f32, 0.22] {
        b.tube([x, 2.4, -1.95], [x, 12.0, -1.72], 0.025, steel);
    }
    (0..24).for_each(|k| { let y = 2.5 + k as f32 * 0.4; let z = -1.95 + 0.23 * (y - 2.4) / 9.6; b.tube([-0.22, y, z], [0.22, y, z], 0.018, steel); });
}

pub(super) fn water_tower_hull() -> Vec<Hull> {
    let c = [134.0, 110.0, 96.0];
    vec![([-1.2, 0.0, -1.2], [1.2, 12.0, 1.2], c), ([-2.1, 13.7, -2.1], [2.1, 17.4, 2.1], c)]
}

/// A silo of sheet on four legs with its funnel, a ladder and the pipe that fills it. Some 12 m.
pub(super) fn silo(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 41);
    let c = [[146.0, 146.0, 138.0], [112.0, 118.0, 120.0], [150.0, 132.0, 100.0]][(seed % 3) as usize];
    let c = c.map(|v: f32| v * d.range_f32(0.9, 1.05));
    let skin = Paint { c, c2: mix(c, RUST, 0.22), c3: c, kind: Kind::Camo, seed };
    let steel = metal([84.0, 78.0, 70.0]);
    for x in [-1.25f32, 1.25] {
        for z in [-1.25f32, 1.25] {
            b.cube([x - 0.1, 0.0, z - 0.1], [x + 0.1, 4.2, z + 0.1], steel);
        }
        beam(b, [x, 0.4, -1.25], [x, 3.6, 1.25], 0.06, 0.06, steel);
        beam(b, [x, 0.4, 1.25], [x, 3.6, -1.25], 0.06, 0.06, steel);
        beam(b, [-1.25, 2.1, x], [1.25, 2.1, x], 0.08, 0.08, steel);
    }
    b.limb([0.0, 2.6, 0.0], [0.0, 4.6, 0.0], 0.25, 1.7, skin);
    b.drum([0.0, 4.2, 0.0], [0.0, 11.0, 0.0], 1.75, skin);
    for y in [4.3f32, 6.5, 8.7, 10.85] {
        b.drum([0.0, y, 0.0], [0.0, y + 0.12, 0.0], 1.79, metal(dim(c, 0.72)));
    }
    b.limb([0.0, 10.4, 0.0], [0.0, 11.9, 0.0], 1.9, 0.2, metal(dim(c, 0.82)));
    b.tube([0.0, 2.4, 0.0], [0.0, 2.7, 0.0], 0.28, steel);
    b.tube([1.85, 0.3, 0.6], [1.85, 11.5, 0.6], 0.09, steel);
    b.tube([1.85, 11.5, 0.6], [0.5, 11.75, 0.2], 0.09, steel);
    for z in [-0.25f32, 0.25] {
        b.tube([-1.85, 1.8, z], [-1.85, 11.2, z], 0.025, steel);
    }
    (0..23).for_each(|k| b.tube([-1.85, 2.0 + k as f32 * 0.4, -0.25], [-1.85, 2.0 + k as f32 * 0.4, 0.25], 0.017, steel));
}

pub(super) fn silo_hull() -> Vec<Hull> {
    let mut all: Vec<Hull> = [(-1.25f32, -1.25f32), (1.25, -1.25), (-1.25, 1.25), (1.25, 1.25)].into_iter().map(|(x, z)| ([x - 0.08, 0.0, z - 0.08], [x + 0.08, 4.2, z + 0.08], [84.0, 78.0, 70.0])).collect();
    all.push(([-1.18, 4.4, -1.18], [1.18, 11.0, 1.18], [130.0, 130.0, 124.0]));
    all
}

/// A chimney of a boiler house, `high` m, of brick or concrete with bands of red and white at its head.
pub(super) fn chimney(b: &mut Sketch, high: f32, seed: u32) {
    let mut d = dice(seed, 42);
    let brick = seed % 2 == 0;
    let c: C = if brick { [128.0, 76.0, 58.0] } else { [142.0, 136.0, 126.0] };
    let c = c.map(|v| v * d.range_f32(0.88, 1.08));
    let (foot, top) = (high * 0.055 + 0.3, high * 0.028 + 0.25);
    let radius = |y: f32| foot + (top - foot) * y / high;
    b.cube([-foot - 0.35, 0.0, -foot - 0.35], [foot + 0.35, 1.2, foot + 0.35], of(Kind::Canvas, [134.0, 128.0, 116.0]));
    // Drums, not limbs: their round ends would swell at every joint.
    let n = 8;
    for k in 0..n {
        let (y0, y1) = (1.0 + (high - 1.0) * k as f32 / n as f32, 1.0 + (high - 1.0) * (k + 1) as f32 / n as f32);
        let band = if k >= n - 3 { if (n - k) % 2 == 1 { [140.0, 56.0, 44.0] } else { [168.0, 162.0, 148.0] } } else { c };
        b.drum([0.0, y0, 0.0], [0.0, y1, 0.0], radius((y0 + y1) / 2.0), Paint { c: band, c2: mix(band, SOOT, 0.25), c3: band, kind: Kind::Camo, seed: seed + k });
    }
    for y in [high * 0.34, high * 0.66, high - 0.35] {
        b.drum([0.0, y, 0.0], [0.0, y + 0.3, 0.0], radius(y) + 0.09, of(Kind::Canvas, [110.0, 102.0, 92.0]));
    }
    b.drum([0.0, high - 0.04, 0.0], [0.0, high + 0.012, 0.0], top * 0.8, plain([20.0, 18.0, 16.0]));
    let iron = metal([50.0, 44.0, 40.0]);
    for x in [-0.2f32, 0.2] {
        b.tube([x, 1.5, radius(1.5) + 0.07], [x, high, radius(high) + 0.07], 0.022, iron);
    }
    let rungs = (high as u32).min(30);
    (0..rungs).for_each(|k| { let y = 2.0 + k as f32 * (high - 2.5) / rungs as f32; b.tube([-0.2, y, radius(y) + 0.07], [0.2, y, radius(y) + 0.07], 0.016, iron); });
    // Rods against the lightning.
    for x in [-1.0f32, 1.0] {
        b.tube([x * top, high - 0.2, 0.0], [x * top, high + 1.0, 0.0], 0.025, iron);
    }
}

pub(super) fn chimney_hull(high: f32) -> Vec<Hull> {
    let (foot, top) = (high * 0.055 + 0.3, high * 0.028 + 0.25);
    (0..3).map(|k| {
        let (y0, y1) = (high * k as f32 / 3.0, high * (k + 1) as f32 / 3.0);
        // The square within the round at the top of this part.
        let a = (foot + (top - foot) * y1 / high) * 0.69;
        ([-a, y0, -a], [a, y1 - 0.01, a], [128.0, 90.0, 74.0])
    }).collect()
}

