//! What a street keeps for those who wait, call or play, and what a guard or a camp puts up. Measured as the other things out of doors: x along, y up, z across.

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, Paint, V};
use super::outdoor_things::{beam, dim, glass, lattice, mix, rubber, slant, wheel, Hull, Sketch, RUST, SOOT};
use super::props::{metal, of, plain, printed};

type C = [f32; 3];

const STEEL: C = [84.0, 86.0, 86.0];
const GALVANISED: C = [132.0, 136.0, 136.0];
const WOOD: C = [150.0, 118.0, 80.0];
const CONCRETE: C = [142.0, 138.0, 128.0];

fn worn(c: C, k: f32, seed: u32) -> Paint {
    Paint { c, c2: dim(c, k), c3: c, kind: Kind::Enamel, seed }
}

fn dice(seed: u32, what: u64) -> Rng {
    Rng::new(u64::from(seed).wrapping_mul(2_654_435_761) ^ what)
}

fn wood(dice: &mut Rng, c: C) -> Paint {
    let k = dice.range_f32(0.72, 1.12);
    of(Kind::Wood, dim(c, k))
}

/// A bus stop: a shelter open to +z with a bench, panes behind and at one end, and a post with an empty sign.
pub(super) fn bus_stop(b: &mut Sketch, c: C, seed: u32) {
    let mut d = dice(seed, 16);
    let (frame, roof) = (metal(c), metal(dim(c, 0.8)));
    let pane = glass([112.0, 128.0, 134.0]);
    for x in [-1.75f32, 0.0, 1.75] {
        b.cube([x - 0.035, 0.0, -0.74], [x + 0.035, 2.35, -0.67], frame);
    }
    for x in [-1.75f32, 1.75] {
        b.cube([x - 0.03, 0.0, 0.55], [x + 0.03, 2.35, 0.61], frame);
    }
    slant(b, [-1.92, 2.38], [1.92, 2.38], -0.86, 0.82, 0.09, roof);
    b.cube([-1.9, 2.42, -0.8], [1.9, 2.47, 0.76], metal([92.0, 92.0, 88.0]));
    for y in [0.35f32, 2.1] {
        b.cube([-1.75, y, -0.73], [1.75, y + 0.05, -0.69], frame);
    }
    // Panes: one of them gone or whole.
    let gone = d.below(4);
    for (n, (x0, x1)) in [(-1.69f32, -0.06f32), (0.06, 1.69)].into_iter().enumerate() {
        if gone != n as u32 {
            b.cube([x0, 0.4, -0.716], [x1, 2.1, -0.704], pane);
        } else {
            b.trapezoid([x0, x0 + 0.4], [x0, x0 + 0.08], 0.4, 1.0, -0.716, -0.704, pane);
        }
    }
    b.cube([-1.757, 0.4, -0.64], [-1.743, 2.1, 0.5], pane);
    // A bench along the back.
    for k in 0..3 {
        b.cube([-1.5, 0.45, -0.62 + k as f32 * 0.13], [1.1, 0.49, -0.51 + k as f32 * 0.13], wood(&mut d, [134.0, 96.0, 62.0]));
    }
    for x in [-1.3f32, 0.9] {
        b.cube([x - 0.025, 0.0, -0.6], [x + 0.025, 0.45, -0.3], frame);
    }
    // A timetable behind glass and the post with the sign.
    b.cube([1.76, 1.0, -0.45], [1.8, 1.9, 0.35], frame);
    b.cube([1.8, 1.06, -0.39], [1.806, 1.84, 0.29], printed([196.0, 192.0, 178.0], [50.0, 50.0, 60.0], seed));
    b.tube([2.45, 0.0, 0.7], [2.45, 2.7, 0.7], 0.035, metal(STEEL));
    b.drum([2.45, 2.7, 0.68], [2.45, 2.7, 0.72], 0.24, metal([176.0, 146.0, 40.0]));
    b.drum([2.45, 2.7, 0.675], [2.45, 2.7, 0.725], 0.17, metal([56.0, 80.0, 120.0]));
}

pub(super) fn bus_stop_hull(c: C) -> Vec<Hull> {
    let mut all: Vec<Hull> = [(-1.75f32, -0.705f32), (0.0, -0.705), (1.75, -0.705), (-1.75, 0.58), (1.75, 0.58)].into_iter().map(|(x, z)| ([x - 0.022, 0.0, z - 0.022], [x + 0.022, 2.33, z + 0.022], c)).collect();
    all.push(([-1.45, 0.38, -0.58], [1.05, 0.47, -0.28], [110.0, 82.0, 56.0]));
    all.push(([-1.85, 2.355, -0.78], [1.85, 2.42, 0.74], c));
    all
}

/// A park bench with slats, on two cast ends; it looks to +z.
pub(super) fn bench(b: &mut Sketch, c: C, seed: u32) {
    let mut d = dice(seed, 17);
    let iron = metal([46.0, 48.0, 48.0]);
    for x in [-0.82f32, 0.82] {
        beam(b, [x, 0.0, 0.2], [x, 0.45, 0.22], 0.05, 0.05, iron);
        beam(b, [x, 0.0, -0.3], [x, 0.43, -0.16], 0.05, 0.05, iron);
        beam(b, [x, 0.43, -0.16], [x, 0.88, -0.33], 0.05, 0.045, iron);
        b.cube([x - 0.025, 0.39, -0.2], [x + 0.025, 0.44, 0.26], iron);
        b.tube([x, 0.44, 0.2], [x, 0.63, 0.22], 0.022, iron);
        b.tube([x, 0.63, 0.23], [x, 0.64, -0.24], 0.028, iron);
    }
    let gone = if seed % 4 == 3 { d.below(6) } else { 9 };
    for k in 0..3u32 {
        if k != gone {
            let z = -0.13 + k as f32 * 0.16;
            b.cube([-0.92, 0.44, z - 0.06], [0.92, 0.475, z + 0.06], wood(&mut d, c));
        }
    }
    for k in 0..3u32 {
        if k + 3 != gone {
            let t = 0.2 + k as f32 * 0.33;
            let (y, z) = (0.47 + 0.4 * t, -0.15 - 0.15 * t);
            beam(b, [-0.92, y, z], [0.92, y, z], 0.03, 0.11, wood(&mut d, c));
        }
    }
}

pub(super) fn bench_hull(c: C) -> Vec<Hull> {
    vec![([-0.88, 0.4, -0.18], [0.88, 0.47, 0.23], dim(c, 0.8)), ([-0.84, 0.0, -0.18], [-0.8, 0.4, 0.2], [46.0, 48.0, 48.0]), ([0.8, 0.0, -0.18], [0.84, 0.4, 0.2], [46.0, 48.0, 48.0])]
}

/// A round pillar for notices with its cap, papered over and torn.
pub(super) fn notice_pillar(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 18);
    let (base, cap) = (of(Kind::Rubber, CONCRETE), metal([66.0, 86.0, 74.0]));
    b.drum([0.0, 0.0, 0.0], [0.0, 0.3, 0.0], 0.66, base);
    b.drum([0.0, 0.3, 0.0], [0.0, 2.75, 0.0], 0.57, metal([156.0, 150.0, 132.0]));
    b.drum([0.0, 2.75, 0.0], [0.0, 2.95, 0.0], 0.68, cap);
    b.drum([0.0, 2.95, 0.0], [0.0, 3.08, 0.0], 0.56, cap);
    b.limb([0.0, 2.95, 0.0], [0.0, 3.35, 0.0], 0.4, 0.06, cap);
    b.ball([0.0, 3.46, 0.0], 0.09, cap);
    // Bills on it, each a flat sheet on the round.
    for k in 0..9 {
        let a = k as f32 * 0.72 + d.range_f32(-0.2, 0.2);
        let y = d.range_f32(0.75, 2.2);
        let c = [[190.0, 186.0, 170.0], [160.0, 70.0, 54.0], [70.0, 100.0, 140.0], [180.0, 152.0, 76.0], [96.0, 120.0, 82.0]][d.below(5) as usize];
        let out = [a.cos(), 0.0, a.sin()];
        let r = 0.558 + k as f32 * 0.0022;
        b.leaning([out[0] * r, y, out[2] * r], [d.range_f32(0.15, 0.24), d.range_f32(0.2, 0.4), 0.015], [[-out[2], 0.0, out[0]], [0.0, 1.0, 0.0], out], printed(c, [40.0, 36.0, 34.0], seed + k));
    }
}

pub(super) fn notice_pillar_hull() -> Vec<Hull> {
    vec![([-0.4, 0.0, -0.4], [0.4, 2.7, 0.4], [150.0, 144.0, 128.0])]
}

/// A telephone box with glazed sides, its door to +z.
pub(super) fn phone_box(b: &mut Sketch, c: C, seed: u32) {
    let mut d = dice(seed, 19);
    let (paint, pane) = (worn(c, 0.8, seed), glass([110.0, 124.0, 128.0]));
    let w = 0.46f32;
    b.cube([-w, 0.0, -w], [w, 0.08, w], metal([70.0, 70.0, 68.0]));
    for x in [-w, w - 0.07] {
        for z in [-w, w - 0.07] {
            b.cube([x, 0.08, z], [x + 0.07, 2.25, z + 0.07], paint);
        }
    }
    b.cube([-w - 0.02, 2.22, -w - 0.02], [w + 0.02, 2.42, w + 0.02], paint);
    b.cube([-w + 0.08, 2.42, -w + 0.08], [w - 0.08, 2.5, w - 0.08], paint);
    // Three sides: a low panel and panes in bars; the door stands a little open.
    for (axis, side) in [(0usize, -1.0f32), (0, 1.0), (1, -1.0)] {
        let at = |u: f32, y: f32, out: f32| -> V { if axis == 0 { [side * (w - out), y, u] } else { [u, y, side * (w - out)] } };
        beam(b, at(-w + 0.07, 0.38, 0.035), at(w - 0.07, 0.38, 0.035), 0.03, 0.6, paint);
        for y in [1.15f32, 1.68] {
            beam(b, at(-w + 0.07, y, 0.035), at(w - 0.07, y, 0.035), 0.025, 0.035, paint);
        }
        if d.next_f32() < 0.8 {
            beam(b, at(-w + 0.07, 1.45, 0.035), at(w - 0.07, 1.45, 0.035), 0.008, 1.52, pane);
        }
    }
    let (hinge, swing) = (-w + 0.08, d.range_f32(0.1, 0.9));
    let end = [hinge + 0.76 * swing.cos(), w - 0.03 + 0.76 * swing.sin()];
    let door = |t: f32, y: f32| -> V { [hinge + (end[0] - hinge) * t, y, w - 0.03 + (end[1] - w + 0.03) * t] };
    beam(b, door(0.0, 0.4), door(1.0, 0.4), 0.03, 0.62, paint);
    beam(b, door(0.04, 1.42), door(0.96, 1.42), 0.008, 1.42, pane);
    for t in [0.03f32, 0.97] {
        b.tube(door(t, 0.1), door(t, 2.18), 0.025, paint);
    }
    b.tube(door(0.0, 2.16), door(1.0, 2.16), 0.028, paint);
    // The telephone on the back wall.
    b.cube([-0.18, 1.05, -w + 0.05], [0.18, 1.55, -w + 0.16], metal([50.0, 52.0, 56.0]));
    b.tube([-0.12, 1.45, -w + 0.18], [-0.12, 1.2, -w + 0.18], 0.028, rubber([24.0, 24.0, 24.0]));
}

pub(super) fn phone_box_hull(c: C) -> Vec<Hull> {
    let c = dim(c, 0.85);
    let mut all: Vec<Hull> = [(-0.425f32, -0.425f32), (0.425, -0.425), (-0.425, 0.425), (0.425, 0.425)].into_iter().map(|(x, z)| ([x - 0.028, 0.08, z - 0.028], [x + 0.028, 2.22, z + 0.028], c)).collect();
    all.extend([([-0.44, 0.08, -0.4], [-0.42, 0.66, 0.4], c), ([0.42, 0.08, -0.4], [0.44, 0.66, 0.4], c), ([-0.4, 0.08, -0.44], [0.4, 0.66, -0.42], c), ([-0.44, 2.23, -0.44], [0.44, 2.4, 0.44], c)]);
    all
}

/// A kiosk of sheet metal, its counter to +z, with an awning; shuttered or with goods in the window.
pub(super) fn kiosk(b: &mut Sketch, c: C, seed: u32) {
    let mut d = dice(seed, 20);
    let (skin, trim) = (worn(c, 0.84, seed), metal(dim(c, 0.65)));
    let open = seed % 3 != 0;
    b.cube([-1.35, 0.0, -1.0], [1.35, 1.0, 1.0], skin);
    b.cube([-1.35, 1.0, -1.0], [1.35, 2.35, 0.62], skin);
    for x in [-1.35f32, 1.25] {
        b.cube([x, 1.0, 0.62], [x + 0.1, 2.35, 1.0], skin);
    }
    b.cube([-1.35, 2.05, 0.62], [1.35, 2.35, 1.0], skin);
    b.cube([-1.47, 2.35, -1.1], [1.47, 2.52, 1.12], trim);
    b.cube([-1.38, 2.52, -1.02], [1.38, 2.72, 1.04], metal(mix(c, [180.0, 172.0, 150.0], 0.6)));
    for k in 0..12 {
        let x = -1.32 + k as f32 * 0.23;
        b.cube([x, 0.08, 1.0], [x + 0.1, 0.92, 1.012], trim);
    }
    // The counter and what is behind it.
    b.cube([-1.28, 0.98, 0.9], [1.28, 1.04, 1.14], metal(STEEL));
    if open {
        b.cube([-1.25, 1.04, 0.63], [1.25, 2.05, 0.66], plain([30.0, 28.0, 26.0]));
        for row in 0..3 {
            b.cube([-1.2, 1.2 + row as f32 * 0.28, 0.66], [1.2, 1.22 + row as f32 * 0.28, 0.82], metal(STEEL));
            let mut x = -1.18f32;
            while x < 0.35 + row as f32 * 0.4 {
                let wide = d.range_f32(0.1, 0.24);
                let c = [[150.0, 60.0, 44.0], [60.0, 90.0, 130.0], [176.0, 150.0, 70.0], [90.0, 120.0, 80.0], [180.0, 176.0, 166.0]][d.below(5) as usize];
                b.cube([x, 1.22 + row as f32 * 0.28, 0.68], [x + wide - 0.03, 1.22 + row as f32 * 0.28 + d.range_f32(0.1, 0.22), 0.8], metal(c));
                x += wide + 0.04;
            }
        }
        for x in [-0.42f32, 0.42] {
            b.cube([x - 0.02, 1.04, 0.95], [x + 0.02, 2.05, 0.99], trim);
        }
    } else {
        for k in 0..13 {
            let y = 1.05 + k as f32 * 0.077;
            b.cube([-1.25, y, 0.9], [1.25, y + 0.065, 0.95], metal(GALVANISED.map(|v| v * 0.9)));
        }
    }
    slant(b, [0.0, 0.0], [0.0, 0.0], 0.0, 0.001, 0.001, trim);
    // An awning over the counter.
    let tall = 0.25f32.hypot(0.6);
    b.leaning([0.0, 2.22, 1.34], [1.42, 0.015, tall / 2.0], [[1.0, 0.0, 0.0], [0.0, 0.6 / tall, 0.25 / tall], [0.0, -0.25 / tall, 0.6 / tall]], skin);
}

pub(super) fn kiosk_hull(c: C) -> Vec<Hull> {
    let c = dim(c, 0.85);
    vec![([-1.32, 0.0, -0.97], [1.32, 0.98, 0.97], c), ([-1.32, 0.98, -0.97], [1.32, 2.34, 0.6], c), ([-1.42, 2.37, -1.05], [1.42, 2.5, 1.06], c)]
}

/// A swing of tubes with two seats, one hanging askew.
pub(super) fn swing(b: &mut Sketch, c: C, seed: u32) {
    let mut d = dice(seed, 21);
    let (paint, chain) = (worn(c, 0.65, seed), metal([90.0, 86.0, 80.0]));
    for x in [-1.9f32, 1.9] {
        for z in [-0.9f32, 0.9] {
            b.tube([x * 1.06, 0.0, z], [x, 2.35, 0.0], 0.045, paint);
        }
        b.tube([x, 1.1, -0.47], [x, 1.1, 0.47], 0.03, paint);
    }
    b.tube([-2.0, 2.35, 0.0], [2.0, 2.35, 0.0], 0.05, paint);
    for (n, x) in [-0.85f32, 0.85].into_iter().enumerate() {
        let (swung, broken) = (d.range_f32(-0.18, 0.18), n as u32 == seed % 3);
        let seat = [x, 0.52, swung];
        for (k, dx) in [-0.24f32, 0.24].into_iter().enumerate() {
            let end = if broken && k == 1 { [x + 0.2, 0.08, swung + 0.1] } else { [x + dx, seat[1], seat[2]] };
            b.tube([x + dx, 2.32, 0.0], end, 0.009, chain);
        }
        let to = if broken { [x + 0.2, 0.08, swung + 0.1] } else { [x + 0.24, seat[1], seat[2]] };
        beam(b, [x - 0.24, seat[1], seat[2]], to, 0.18, 0.035, wood(&mut d, [134.0, 92.0, 58.0]));
    }
}

pub(super) fn swing_hull(c: C) -> Vec<Hull> {
    let c = dim(c, 0.8);
    vec![([-1.92, 2.31, -0.03], [1.92, 2.39, 0.03], c)]
}

/// A slide: a ladder up to a small deck and the chute down to +x.
pub(super) fn slide(b: &mut Sketch, c: C, seed: u32) {
    let (paint, steel) = (worn(c, 0.7, seed), metal(GALVANISED));
    for z in [-0.3f32, 0.3] {
        b.tube([-1.75, 0.0, z], [-0.95, 1.6, z], 0.03, paint);
        b.tube([-0.95, 0.0, z], [-0.95, 2.4, z], 0.03, paint);
        b.tube([-0.25, 0.0, z], [-0.25, 2.4, z], 0.03, paint);
        b.tube([-0.95, 2.4, z], [-0.25, 2.4, z], 0.025, paint);
        b.tube([-0.95, 2.0, z], [-0.25, 2.0, z], 0.018, paint);
        b.tube([-1.22, 1.9, z], [-0.95, 2.4, z], 0.018, paint);
        b.tube([-1.75, 0.8, z], [-1.22, 1.9, z], 0.018, paint);
        // The cheeks of the chute.
        beam(b, [-0.25, 1.68, z], [1.35, 0.5, z], 0.03, 0.18, paint);
        beam(b, [1.35, 0.5, z], [2.05, 0.42, z], 0.03, 0.18, paint);
        b.tube([1.5, 0.0, z], [1.5, 0.45, z], 0.025, paint);
    }
    (1..6).for_each(|k| { let t = k as f32 / 6.0; b.tube([-1.75 + 0.8 * t, 1.6 * t, -0.3], [-1.75 + 0.8 * t, 1.6 * t, 0.3], 0.02, steel); });
    b.cube([-0.98, 1.56, -0.32], [-0.22, 1.62, 0.32], steel);
    beam(b, [-0.25, 1.6, 0.0], [1.35, 0.42, 0.0], 0.58, 0.025, steel);
    beam(b, [1.35, 0.42, 0.0], [2.05, 0.34, 0.0], 0.58, 0.025, steel);
}

pub(super) fn slide_hull(c: C) -> Vec<Hull> {
    let c = dim(c, 0.8);
    let mut all: Vec<Hull> = [(-0.95f32, -0.3f32), (-0.95, 0.3), (-0.25, -0.3), (-0.25, 0.3)].into_iter().map(|(x, z)| ([x - 0.02, 0.0, z - 0.02], [x + 0.02, 1.55, z + 0.02], c)).collect();
    all.push(([-0.95, 1.562, -0.3], [-0.25, 1.616, 0.3], GALVANISED));
    all
}

/// A climbing frame: a dome of bars or a ladder-like cage.
pub(super) fn climbing_frame(b: &mut Sketch, c: C, seed: u32) {
    let paint = worn(c, 0.65, seed);
    if seed % 2 == 0 {
        // A dome of arches and rings.
        let (r, high) = (1.6f32, 1.6f32);
        let at = |ring: u32, k: u32| -> V {
            let (up, a) = (ring as f32 * 0.42, k as f32 * std::f32::consts::TAU / 8.0);
            [r * up.cos() * a.cos(), high * up.sin(), r * up.cos() * a.sin()]
        };
        for k in 0..8 {
            (0..3).for_each(|ring| b.tube(at(ring, k), at(ring + 1, k), 0.025, paint));
            b.tube(at(3, k), [0.0, high, 0.0], 0.025, paint);
        }
        for ring in 1..4 {
            (0..8).for_each(|k| b.tube(at(ring, k), at(ring, k + 1), 0.022, paint));
        }
    } else {
        for x in [-1.5f32, 0.0, 1.5] {
            for z in [-0.6f32, 0.6] {
                b.tube([x, 0.0, z], [x, 2.0, z], 0.035, paint);
            }
        }
        for y in [1.0f32, 2.0] {
            for z in [-0.6f32, 0.6] {
                b.tube([-1.5, y, z], [1.5, y, z], 0.03, paint);
            }
        }
        for k in 0..11 {
            let x = -1.5 + k as f32 * 0.3;
            b.tube([x, 2.0, -0.6], [x, 2.0, 0.6], 0.018, paint);
        }
        for y in [0.35f32, 0.7, 1.35, 1.7] {
            b.tube([1.5, y, -0.6], [1.5, y, 0.6], 0.018, paint);
        }
    }
}

pub(super) fn climbing_frame_hull(c: C, seed: u32) -> Vec<Hull> {
    let c = dim(c, 0.8);
    if seed % 2 == 0 {
        return Vec::new();
    }
    [-1.5f32, 0.0, 1.5].into_iter().flat_map(|x| [-0.6f32, 0.6].map(|z| ([x - 0.022, 0.0, z - 0.022], [x + 0.022, 1.98, z + 0.022], c))).collect()
}

/// A monument: steps, a plinth with a dark tablet, and on it an obelisk with a star or a column with a ball.
pub(super) fn monument(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 22);
    let stone = of(Kind::Rubber, [156.0, 150.0, 138.0].map(|v| v * d.range_f32(0.88, 1.05)));
    let dark = of(Kind::Rubber, [86.0, 78.0, 74.0]);
    for k in 0..3 {
        let r = 2.1 - k as f32 * 0.35;
        b.cube([-r, k as f32 * 0.18, -r], [r, (k + 1) as f32 * 0.18, r], stone);
    }
    b.cube([-0.95, 0.54, -0.95], [0.95, 0.74, 0.95], dark);
    b.cube([-0.75, 0.74, -0.75], [0.75, 2.0, 0.75], stone);
    b.cube([-0.88, 2.0, -0.88], [0.88, 2.18, 0.88], dark);
    for side in [-1.0f32, 1.0] {
        b.cube([-0.5, 0.95, side * 0.74], [0.5, 1.75, side * 0.765], metal([58.0, 60.0, 50.0]));
        (0..6).for_each(|k| b.cube([-0.4, 1.08 + k as f32 * 0.1, side * 0.76], [0.4 - d.range_f32(0.0, 0.2), 1.11 + k as f32 * 0.1, side * 0.772], metal([128.0, 112.0, 76.0])));
    }
    if seed % 2 == 0 {
        b.frustum([-0.45, 0.45], [-0.25, 0.25], [2.18, 6.6], [-0.45, 0.45], [-0.25, 0.25], stone);
        b.frustum([-0.25, 0.25], [0.0, 0.0], [6.6, 7.1], [-0.25, 0.25], [0.0, 0.0], stone);
        // A star of five points on its face.
        let point = |k: u32, r: f32| -> V { let a = k as f32 * std::f32::consts::TAU / 5.0; [r * a.sin(), 5.6 + r * a.cos(), 0.31] };
        (0..5).for_each(|k| b.limb([0.0, 5.6, 0.31], point(k, 0.3), 0.07, 0.008, metal([136.0, 50.0, 40.0])));
    } else {
        b.drum([0.0, 2.18, 0.0], [0.0, 2.45, 0.0], 0.55, stone);
        b.limb([0.0, 2.45, 0.0], [0.0, 5.9, 0.0], 0.38, 0.3, stone);
        b.cube([-0.48, 5.95, -0.48], [0.48, 6.18, 0.48], stone);
        b.ball([0.0, 6.65, 0.0], 0.48, metal([104.0, 118.0, 96.0]));
        b.tube([0.0, 7.05, 0.0], [0.0, 7.7, 0.0], 0.035, metal([104.0, 118.0, 96.0]));
    }
}

pub(super) fn monument_hull(seed: u32) -> Vec<Hull> {
    let c = [146.0, 140.0, 128.0];
    let mut all = vec![([-2.05, 0.0, -2.05], [2.05, 0.18, 2.05], c), ([-1.7, 0.18, -1.7], [1.7, 0.36, 1.7], c), ([-1.35, 0.36, -1.35], [1.35, 0.54, 1.35], c), ([-0.72, 0.54, -0.72], [0.72, 2.15, 0.72], c)];
    all.push(if seed % 2 == 0 { ([-0.22, 2.15, -0.22], [0.22, 6.4, 0.22], c) } else { ([-0.2, 2.15, -0.2], [0.2, 5.9, 0.2], c) });
    all
}

/// A flag pole with a flag of two plain stripes that hangs in folds.
pub(super) fn flag_pole(b: &mut Sketch, high: f32, c: C, seed: u32) {
    let mut d = dice(seed, 23);
    let pole = metal([150.0, 152.0, 150.0]);
    b.drum([0.0, 0.0, 0.0], [0.0, 0.18, 0.0], 0.22, of(Kind::Rubber, CONCRETE));
    b.limb([0.0, 0.18, 0.0], [0.0, high, 0.0], 0.065, 0.03, pole);
    b.ball([0.0, high + 0.05, 0.0], 0.06, metal([160.0, 134.0, 70.0]));
    b.tube([0.07, 1.1, 0.0], [0.04, high - 0.05, 0.0], 0.004, metal([60.0, 60.0, 60.0]));
    let (long, tall) = (high * 0.18, high * 0.12);
    let mut was = [0.05f32, 0.0, 0.0];
    for k in 0..6 {
        let t = (k + 1) as f32 / 6.0;
        let next = [0.05 + long * t * 0.85, -long * 0.45 * t * t, (t * 7.0 + d.range_f32(0.0, 1.0)).sin() * 0.1];
        for (n, c) in [c, mix(c, [168.0, 166.0, 156.0], 0.75)].into_iter().enumerate() {
            let y = high - 0.1 - tall * (0.25 + 0.5 * n as f32);
            beam(b, [was[0], y + was[1], was[2]], [next[0], y + next[1], next[2]], 0.012, tall * 0.5, of(Kind::Cloth, c));
        }
        was = next;
    }
}

/// A radar dome of plates on a squat round house with its door.
pub(super) fn radar_dome(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 24);
    let r: f32 = d.range_f32(2.3, 2.7);
    let house = of(Kind::Rubber, CONCRETE);
    b.drum([0.0, 0.0, 0.0], [0.0, 3.0, 0.0], r * 0.82, house);
    b.drum([0.0, 3.0, 0.0], [0.0, 3.25, 0.0], r * 0.92, metal(STEEL));
    let mid = 3.25 + r * 0.72;
    b.ball([0.0, mid, 0.0], r, metal([162.0, 162.0, 154.0]));
    // The seams between its plates: thin hoops a finger proud.
    let seam = metal([110.0, 112.0, 108.0]);
    let at = |up: f32, a: f32| -> V { let k = r + 0.004; [k * up.cos() * a.cos(), mid + k * up.sin(), k * up.cos() * a.sin()] };
    for up in [-0.25f32, 0.3, 0.85] {
        (0..14).for_each(|k| b.tube(at(up, k as f32 * 0.4488), at(up, (k + 1) as f32 * 0.4488), 0.018, seam));
    }
    for k in 0..7 {
        let a = k as f32 * 0.8976 + 0.2;
        for (p, q) in [(-0.7f32, -0.25f32), (-0.25, 0.3), (0.3, 0.85), (0.85, 1.4)] {
            b.tube(at(p, a), at(q, a), 0.018, seam);
        }
    }
    b.cube([-0.55, 0.0, r * 0.78], [0.55, 2.2, r * 0.86], metal([88.0, 92.0, 88.0]));
    b.cube([-0.4, 0.0, r * 0.86], [0.4, 2.0, r * 0.87], metal([52.0, 60.0, 56.0]));
    b.tube([0.0, mid + r, 0.0], [0.0, mid + r + 1.1, 0.0], 0.03, metal(STEEL));
    b.ball([0.0, mid + r + 1.15, 0.0], 0.08, glass([170.0, 50.0, 40.0]));
}

pub(super) fn radar_dome_hull(seed: u32) -> Vec<Hull> {
    let r: f32 = dice(seed, 24).range_f32(2.3, 2.7);
    let (a, mid) = (r * 0.57, 3.25 + r * 0.72);
    vec![([-a, 0.0, -a], [a, 3.0, a], CONCRETE), ([-a, mid - a, -a], [a, mid + a, a], [150.0, 150.0, 144.0])]
}

/// A watch tower: four braced legs, a deck with a hut that has a slit all round, a roof, a lamp and a ladder.
pub(super) fn guard_tower(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 25);
    let timber = seed % 2 == 0;
    let (leg, plank) = if timber { (of(Kind::Wood, [98.0, 76.0, 52.0]), of(Kind::Wood, [128.0, 104.0, 72.0])) } else { (metal([86.0, 92.0, 84.0]), metal([104.0, 110.0, 96.0])) };
    let deck = 4.6f32;
    let at = |k: usize, y: f32| -> V {
        let r = 1.55 - 0.35 * y / deck;
        [[-r, r, r, -r][k], y, [-r, -r, r, r][k]]
    };
    lattice(b, &|k| at(k, 0.0), &|k| at(k, deck), 2, if timber { 0.1 } else { 0.06 }, if timber { 0.055 } else { 0.03 }, leg);
    b.cube([-1.6, deck, -1.6], [1.6, deck + 0.14, 1.6], plank);
    // The hut: a breast wall, posts, a roof.
    for side in [-1.0f32, 1.0] {
        b.cube([-1.45, deck + 0.14, side * 1.37], [1.45, deck + 1.25, side * 1.45], plank);
        b.cube([side * 1.37, deck + 0.14, -1.37], [side * 1.45, deck + 1.25, 1.37], plank);
        for x in [-1.41f32, 1.41] {
            b.cube([x - 0.05, deck + 1.25, side * 1.41 - 0.05], [x + 0.05, deck + 2.25, side * 1.41 + 0.05], leg);
        }
        for k in 0..6 {
            let x = -1.2 + k as f32 * 0.48;
            b.cube([x - 0.015, deck + 0.2, side * 1.45], [x + 0.015, deck + 1.2, side * 1.47], leg);
        }
        b.cube([-1.48, deck + 1.23, side * 1.34], [1.48, deck + 1.3, side * 1.52], leg);
    }
    b.frustum([-1.85, 1.85], [-0.2, 0.2], [deck + 2.25, deck + 3.0], [-1.85, 1.85], [-0.2, 0.2], metal(mix([90.0, 94.0, 90.0], RUST, d.range_f32(0.1, 0.6))));
    b.drum([1.52, deck + 1.55, 1.3], [1.72, deck + 1.52, 1.48], 0.17, metal([70.0, 72.0, 70.0]));
    b.drum([1.72, deck + 1.52, 1.48], [1.74, deck + 1.517, 1.5], 0.14, glass([200.0, 200.0, 180.0]));
    // The ladder.
    for z in [-0.25f32, 0.25] {
        b.tube([2.15, 0.0, z], [1.5, deck + 0.9, z], 0.028, leg);
    }
    (1..16).for_each(|k| { let t = k as f32 / 16.0; b.tube([2.15 - 0.65 * t, (deck + 0.9) * t, -0.25], [2.15 - 0.65 * t, (deck + 0.9) * t, 0.25], 0.016, leg); });
}

pub(super) fn guard_tower_hull(seed: u32) -> Vec<Hull> {
    let c = if seed % 2 == 0 { [108.0, 86.0, 60.0] } else { [92.0, 98.0, 88.0] };
    let mut all = vec![([-1.55, 4.61, -1.55], [1.55, 4.72, 1.55], c)];
    for side in [-1.0f32, 1.0] {
        all.push(([-1.42, 4.74, (side * 1.38).min(side * 1.44)], [1.42, 5.82, (side * 1.38).max(side * 1.44)], c));
        all.push(([(side * 1.38).min(side * 1.44), 4.74, -1.38], [(side * 1.38).max(side * 1.44), 5.82, 1.38], c));
    }
    for k in 0..4 {
        let (x, z) = ([-1.0f32, 1.0, 1.0, -1.0][k], [-1.0f32, -1.0, 1.0, 1.0][k]);
        // A leg draws in as it rises: two posts follow it.
        for (y0, y1, r) in [(0.0f32, 2.3f32, 1.46f32), (2.3, 4.6, 1.29)] {
            all.push(([x * r - 0.04, y0, z * r - 0.04], [x * r + 0.04, y1, z * r + 0.04], c));
        }
    }
    all
}

/// A tent of a camp: a ridge roof on low walls, 4 by 5 m, its flap at +x open or shut; or with `seed` odd a small ridge tent.
pub(super) fn tent(b: &mut Sketch, c: C, seed: u32) {
    let mut d = dice(seed, 26);
    let canvas = Paint { c, c2: dim(c, 0.82), c3: c, kind: Kind::Cloth, seed };
    let (half, w, wall, ridge) = if seed % 2 == 0 { (2.5f32, 2.0f32, 1.1f32, 2.65f32) } else { (1.2, 0.95, 0.12, 1.25) };
    if wall > 0.5 {
        b.frustum([-half, half], [-half + 0.08, half - 0.08], [0.0, wall], [-w, w], [-w + 0.08, w - 0.08], canvas);
    }
    b.frustum([-half + 0.08, half - 0.08], [-half + 0.1, half - 0.1], [wall, ridge], [-w + 0.02, w - 0.02], [-0.02, 0.02], canvas);
    b.tube([-half + 0.02, ridge, 0.0], [half - 0.02, ridge, 0.0], 0.04, of(Kind::Rubber, dim(c, 0.8)));
    // Ropes and pegs.
    let rope = plain([150.0, 140.0, 112.0]);
    for x in [-half + 0.3, 0.0, half - 0.3] {
        for side in [-1.0f32, 1.0] {
            let from = [x, if wall > 0.5 { wall } else { ridge * 0.55 }, side * if wall > 0.5 { w - 0.08 } else { w * 0.45 }];
            let peg = [x, 0.02, side * (w + 0.55)];
            b.tube(from, peg, 0.008, rope);
            b.tube([x, 0.0, side * (w + 0.55)], [x, 0.16, side * (w + 0.62)], 0.018, of(Kind::Wood, WOOD));
        }
    }
    // The way in, and a stove pipe in the large one.
    let door = if wall > 0.5 { 1.75 } else { 0.8 };
    let dark = plain([26.0, 24.0, 20.0]);
    b.frustum([half - 0.09, half - 0.068], [half - 0.105, half - 0.088], [0.0, door], [-0.5 * door / 1.75, 0.5 * door / 1.75], [-0.06, 0.06], dark);
    if d.next_f32() < 0.6 {
        b.tube([half - 0.06, door, 0.07], [half + 0.1, 0.05, 0.62 * door / 1.75 + 0.12], 0.06, canvas);
    }
    if wall > 0.5 {
        b.tube([-1.4, 1.9, 0.6], [-1.4, 3.0, 0.6], 0.07, metal([56.0, 48.0, 40.0]));
        b.drum([-1.4, 3.0, 0.6], [-1.4, 3.06, 0.6], 0.12, metal([56.0, 48.0, 40.0]));
        for side in [-1.0f32, 1.0] {
            for x in [-1.2f32, 0.9] {
                b.cube([x, 0.5, side * (w - 0.06)], [x + 0.5, 0.85, side * (w - 0.02)], glass([90.0, 100.0, 96.0]));
            }
        }
    }
}

pub(super) fn tent_hull(c: C, seed: u32) -> Vec<Hull> {
    let c = dim(c, 0.88);
    if seed % 2 == 0 {
        vec![([-2.38, 0.0, -1.9], [2.38, 1.1, 1.9], c), ([-2.34, 1.1, -0.9], [2.34, 1.8, 0.9], c)]
    } else {
        vec![([-1.05, 0.0, -0.45], [1.05, 0.6, 0.45], c)]
    }
}

/// A camouflage net on poles, sagging between them: drawn as a ragged roof of patches that one looks under.
pub(super) fn camo_net(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 27);
    let pole = metal([76.0, 74.0, 56.0]);
    let (a, c2) = if seed % 3 == 0 { ([128.0, 108.0, 72.0], [86.0, 74.0, 50.0]) } else { ([84.0, 90.0, 56.0], [96.0, 74.0, 48.0]) };
    let high = |i: u32, j: u32| -> f32 {
        let post = i % 2 == 0 && j % 2 == 0;
        let edge = i == 0 || i == 4 || j == 0 || j == 2;
        if post { 2.5 } else if edge { 1.9 } else { 2.15 }
    };
    let (dx, dz) = (1.6f32, 2.0f32);
    let node = |i: u32, j: u32| -> V { [(i as f32 - 2.0) * dx, high(i, j), (j as f32 - 1.0) * dz] };
    for i in [0u32, 2, 4] {
        for j in [0u32, 2] {
            let p = node(i, j);
            b.tube([p[0], 0.0, p[2]], [p[0], p[1] + 0.06, p[2]], 0.04, pole);
            let out = [p[0] * 1.35, 0.03, p[2] * 1.5];
            b.tube(p, out, 0.007, plain([100.0, 94.0, 70.0]));
        }
    }
    // The cords of the net from knot to knot, and on them rags of every size that hang every way, so that the sky is seen in ragged holes.
    let cord = plain([92.0, 86.0, 62.0]);
    for j in 0..3u32 {
        (0..4u32).for_each(|i| b.tube(node(i, j), node(i + 1, j), 0.008, cord));
    }
    for i in 0..5u32 {
        (0..2u32).for_each(|j| b.tube(node(i, j), node(i, j + 1), 0.008, cord));
    }
    for i in 0..4u32 {
        fringe(b, &mut d, node(i, 0), node(i + 1, 0), [a, c2]);
        fringe(b, &mut d, node(i, 2), node(i + 1, 2), [a, c2]);
    }
    for j in 0..2u32 {
        fringe(b, &mut d, node(0, j), node(0, j + 1), [a, c2]);
    }
    for i in 0..4u32 {
        for j in 0..2u32 {
            let q = [node(i, j), node(i + 1, j), node(i, j + 1), node(i + 1, j + 1)];
            let on = |u: f32, v: f32| -> V { std::array::from_fn(|k| (q[0][k] * (1.0 - u) + q[1][k] * u) * (1.0 - v) + (q[2][k] * (1.0 - u) + q[3][k] * u) * v) };
            for n in 0..14 {
                let (u, v) = (((n % 4) as f32 + d.range_f32(0.1, 0.9)) / 4.0, ((n / 4) as f32 + d.range_f32(0.1, 0.9)) / 4.25);
                let p = on(u.min(1.0), v.min(1.0));
                let c = if d.below(2) == 0 { a } else { c2 };
                let (turn, tip) = (d.range_f32(0.0, 6.28), d.range_f32(-0.45, 0.45));
                let (s, co) = turn.sin_cos();
                let (ts, tc) = tip.sin_cos();
                b.leaning([p[0], p[1] - d.range_f32(0.0, 0.07), p[2]], [d.range_f32(0.18, 0.36), 0.006, d.range_f32(0.11, 0.24)], [[co * tc, ts, s * tc], [-co * ts, tc, -s * ts], [-s, 0.0, co]], of(Kind::Cloth, c.map(|k| k * d.range_f32(0.75, 1.2))));
            }
        }
    }
}

/// Rags that hang down from the outer cords.
fn fringe(b: &mut Sketch, d: &mut Rng, from: V, to: V, colours: [C; 2]) {
    for n in 0..3 {
        let t = (n as f32 + d.range_f32(0.15, 0.85)) / 3.0;
        let p: V = std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t);
        let long = d.range_f32(0.1, 0.34);
        let turn = d.range_f32(0.0, 3.1);
        let (s, c) = turn.sin_cos();
        b.leaning([p[0], p[1] - long * 0.8, p[2]], [d.range_f32(0.1, 0.24), long * 0.8, 0.006], [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]], of(Kind::Cloth, colours[d.below(2) as usize].map(|k| k * d.range_f32(0.7, 1.1))));
    }
}

pub(super) fn camo_net_hull() -> Vec<Hull> {
    let mut all = Vec::new();
    for x in [-3.2f32, 0.0, 3.2] {
        for z in [-2.0f32, 2.0] {
            all.push(([x - 0.025, 0.0, z - 0.025], [x + 0.025, 2.45, z + 0.025], [76.0, 74.0, 56.0]));
        }
    }
    all
}

/// A camp fire: a ring of stones, charred logs, ash and, when it burns, embers and flames.
pub(super) fn camp_fire(b: &mut Sketch, burns: bool, seed: u32) {
    let mut d = dice(seed, 28);
    for k in 0..8 {
        let a = k as f32 * 0.785 + d.range_f32(-0.15, 0.15);
        // A stone has flat faces and corners: two boxes of it that lie across one another.
        let (at, r) = ([0.48 * a.cos(), 0.055, 0.48 * a.sin()], d.range_f32(0.08, 0.125));
        let paint = of(Kind::Rubber, [108.0, 106.0, 102.0].map(|v| v * d.range_f32(0.65, 1.1)));
        b.egg(at, [r * d.range_f32(0.8, 1.15), r * d.range_f32(0.5, 0.7), r * d.range_f32(0.7, 1.0)], paint);
        let (turn, tip) = (d.range_f32(0.0, 6.28), d.range_f32(-0.5, 0.5));
        let (s, c) = turn.sin_cos();
        let (ts, tc) = tip.sin_cos();
        b.leaning([at[0] + 0.02 * c, at[1] + 0.012, at[2] + 0.02 * s], [r * 0.6, r * 0.42, r * 0.55], [[c * tc, ts, s * tc], [-c * ts, tc, -s * ts], [-s, 0.0, c]], paint);
    }
    b.drum([0.0, 0.0, 0.0], [0.0, 0.035, 0.0], 0.42, of(Kind::Rubber, [58.0, 54.0, 50.0]));
    for k in 0..4 {
        let a = k as f32 * 1.57 + d.range_f32(-0.4, 0.4);
        b.limb([0.36 * a.cos(), 0.06, 0.36 * a.sin()], [-0.06 * a.cos(), 0.17, -0.06 * a.sin()], 0.05, 0.04, of(Kind::Wood, [50.0, 38.0, 28.0]));
    }
    if burns {
        for _ in 0..4 {
            let (x, z) = (d.range_f32(-0.14, 0.14), d.range_f32(-0.14, 0.14));
            b.ball([x, 0.07, z], 0.06, of(Kind::Lamp, [255.0, 128.0, 30.0]));
            b.limb([x, 0.1, z], [x * 0.4, d.range_f32(0.35, 0.6), z * 0.4], 0.07, 0.008, of(Kind::Lamp, [255.0, d.range_f32(140.0, 200.0), 60.0]));
        }
    }
}

/// A field kitchen on its two wheels: kettles with lids, a fire box, a chimney.
pub(super) fn field_kitchen(b: &mut Sketch, seed: u32) {
    let (paint, shade) = (worn([88.0, 94.0, 62.0], 0.8, seed), metal([62.0, 66.0, 46.0]));
    b.cube([-0.9, 0.55, -0.7], [0.9, 1.15, 0.7], paint);
    b.cube([-0.95, 1.13, -0.74], [0.95, 1.19, 0.74], shade);
    for (x, r) in [(-0.42f32, 0.34f32), (0.38, 0.29)] {
        b.drum([x, 1.18, 0.0], [x, 1.36, 0.0], r, metal([92.0, 96.0, 70.0]));
        let up = if seed % 2 == 0 && x > 0.0 { 0.12 } else { 0.0 };
        b.limb([x, 1.38 + up, 0.0], [x, 1.47 + up, 0.0], r, r * 0.5, shade);
        b.tube([x - 0.08, 1.52 + up, 0.0], [x + 0.08, 1.52 + up, 0.0], 0.016, metal(STEEL));
    }
    b.tube([-0.82, 1.15, -0.55], [-0.82, 2.5, -0.55], 0.075, metal([54.0, 48.0, 40.0]));
    b.limb([-0.82, 2.55, -0.55], [-0.82, 2.64, -0.55], 0.15, 0.03, metal([54.0, 48.0, 40.0]));
    for side in [-1.0f32, 1.0] {
        wheel(b, 0.1, 0.46, side * 0.9, side, 0.46, 0.14, [92.0, 96.0, 66.0]);
        b.cube([-0.35, 0.92, side * 0.7], [0.55, 0.97, side * 0.92], shade);
        beam(b, [0.9, 0.62, side * 0.45], [2.0, 0.55, side * 0.06], 0.07, 0.07, shade);
    }
    b.tube([0.1, 0.46, -0.8], [0.1, 0.46, 0.8], 0.045, metal(SOOT));
    b.cube([1.95, 0.5, -0.08], [2.15, 0.6, 0.08], shade);
    b.tube([1.85, 0.55, 0.0], [1.9, 0.02, 0.0], 0.03, shade);
    b.tube([-0.85, 0.55, 0.0], [-0.95, 0.02, 0.0], 0.03, shade);
    b.cube([-0.92, 0.66, -0.3], [-0.9, 0.98, 0.3], metal(SOOT));
}

pub(super) fn field_kitchen_hull() -> Vec<Hull> {
    let c = [70.0, 76.0, 50.0];
    vec![([-0.88, 0.57, -0.68], [0.88, 1.17, 0.68], c), ([-0.64, 1.17, -0.22], [-0.2, 1.36, 0.22], c), ([0.2, 1.17, -0.18], [0.56, 1.36, 0.18], c)]
}
