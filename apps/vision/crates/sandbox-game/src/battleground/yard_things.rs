//! What lies and stands in yards, streets and camps: containers, skips, stacks and heaps of what is built with, bins and rubbish, what a street keeps for those
//! who wait or call or play, and what a guard or a camp puts up. Measured as the other things out of doors: x along, y up, z across.

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, Paint, V};
use super::outdoor_things::{beam, dim, glass, mix, rubber, slant, wheel, Hull, Sketch, RUST, SOOT};
use super::props::{metal, of, plain};

type C = [f32; 3];

const STEEL: C = [84.0, 86.0, 86.0];
const GALVANISED: C = [132.0, 136.0, 136.0];
const WOOD: C = [150.0, 118.0, 80.0];
const CONCRETE: C = [142.0, 138.0, 128.0];

/// What a heap is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spoil {
    Sand,
    Gravel,
    /// Broken concrete and brick with the rods of it sticking out.
    Rubble,
}

/// What rubbish is put into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bin {
    /// A tall one on two wheels.
    Wheeled,
    /// A big one on four small wheels with a lid.
    Large,
    /// A small one by a bench.
    Litter,
}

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

/// A sea container of 6.06 m, or 12.19 m with `long`, 2.44 wide and 2.59 high, its doors at +x, which may stand open.
pub(super) fn container(b: &mut Sketch, long: bool, c: C, open: bool, seed: u32) {
    let mut d = dice(seed, 1);
    let half = if long { 6.095 } else { 3.03 };
    let (w, high) = (1.22f32, 2.59f32);
    let (skin, frame, rib) = (worn(c, 0.86, seed), metal(dim(c, 0.7)), metal(dim(c, 1.55)));
    // The frame: posts at the corners and rails along the edges, with the blocks by which it is lifted.
    for x in [-half, half - 0.14] {
        for z in [-w, w - 0.12] {
            b.cube([x, 0.0, z], [x + 0.14, high, z + 0.12], frame);
        }
        for y in [0.0, high - 0.12] {
            b.cube([x, y, -w + 0.12], [x + 0.14, y + 0.12, w - 0.12], frame);
        }
    }
    for side in [-1.0f32, 1.0] {
        for (y0, y1) in [(0.0, 0.16), (high - 0.11, high)] {
            b.cube([-half + 0.14, y0, side * (w - 0.1)], [half - 0.14, y1, side * w], frame);
        }
        // The corrugated wall.
        b.cube([-half + 0.12, 0.14, side * (w - 0.08)], [half - 0.12, high - 0.1, side * (w - 0.05)], skin);
        let n = (2.0 * half / 0.56).floor() as u32;
        let step = (2.0 * half - 0.4) / n as f32;
        for k in 0..n {
            let x = -half + 0.22 + k as f32 * step;
            b.cube([x, 0.16, side * (w - 0.06)], [x + step * 0.5, high - 0.11, side * (w - 0.012)], rib);
        }
    }
    b.cube([-half + 0.1, high - 0.08, -w + 0.06], [half - 0.1, high - 0.035, w - 0.06], skin);
    b.cube([-half + 0.14, 0.0, -w + 0.1], [half - 0.14, 0.035, w - 0.1], of(Kind::Wood, [86.0, 66.0, 46.0]));
    // The end without doors.
    b.cube([-half + 0.05, 0.12, -w + 0.12], [-half + 0.08, high - 0.1, w - 0.12], skin);
    for k in 0..5 {
        let z = -0.98 + k as f32 * 0.44;
        b.cube([-half + 0.018, 0.14, z], [-half + 0.06, high - 0.12, z + 0.22], rib);
    }
    // Two doors, each with two rods, their grips and hinges.
    for side in [-1.0f32, 1.0] {
        let swing: f32 = if open && (side > 0.0 || seed % 3 != 0) { d.range_f32(1.7, 2.7) } else { 0.0 };
        let (hinge, wide) = ([half - 0.05, side * (w - 0.1)], w - 0.11);
        let (sin, cos) = swing.sin_cos();
        // From the hinge along the leaf and out of its face.
        let along = [sin, -side * cos];
        let out = [cos, side * sin];
        let at = |t: f32, y: f32, off: f32| -> V { [hinge[0] + along[0] * t + out[0] * off, y, hinge[1] + along[1] * t + out[1] * off] };
        beam(b, at(0.0, high / 2.0, 0.0), at(wide, high / 2.0, 0.0), 0.05, high - 0.24, skin);
        for y in [0.5f32, 1.3, 2.1] {
            beam(b, at(0.04, y, 0.03), at(wide - 0.03, y, 0.03), 0.02, 0.07, rib);
            b.cube([hinge[0] - 0.01, y - 0.06, hinge[1] + side * 0.01], [hinge[0] + 0.06, y + 0.06, hinge[1] + side * 0.07], frame);
        }
        for t in [wide * 0.4, wide * 0.78] {
            b.tube(at(t, 0.08, 0.055), at(t, high - 0.06, 0.055), 0.016, metal(GALVANISED));
            beam(b, at(t, 1.12, 0.075), at(t - 0.3, 1.08, 0.085), 0.02, 0.05, metal(GALVANISED));
        }
    }
    // Rust where paint was knocked off, and the boxes that somebody painted over.
    for _ in 0..6 {
        let (x, side) = (d.range_f32(-half + 0.3, half - 0.8), if d.below(2) == 0 { -1.0 } else { 1.0 });
        let y = if d.below(2) == 0 { d.range_f32(0.15, 0.4) } else { d.range_f32(1.6, 2.2) };
        b.cube([x, y, side * (w - 0.02)], [x + d.range_f32(0.03, 0.18), y + d.range_f32(0.05, 0.35), side * (w - 0.009)], metal(mix(RUST, c, 0.25)));
    }
    if seed % 2 == 0 {
        let side = if seed % 4 == 0 { -1.0 } else { 1.0 };
        b.cube([half - 2.2, 1.35, side * (w - 0.015)], [half - 0.9, 2.05, side * (w - 0.006)], metal(mix(c, [170.0, 168.0, 158.0], 0.6)));
    }
}

pub(super) fn container_hull(long: bool, c: C, open: bool, seed: u32) -> Vec<Hull> {
    let half: f32 = if long { 6.095 } else { 3.03 };
    let (w, c) = (1.22f32, dim(c, 0.82));
    if !open {
        return vec![([-half + 0.03, 0.0, -w + 0.03], [half - 0.03, 2.55, w - 0.03], c)];
    }
    let mut all = vec![
        ([-half + 0.03, 0.0, -w + 0.02], [half - 0.1, 2.52, -w + 0.09], c),
        ([-half + 0.03, 0.0, w - 0.09], [half - 0.1, 2.52, w - 0.02], c),
        ([-half + 0.02, 0.0, -w + 0.09], [-half + 0.1, 2.52, w - 0.09], c),
        ([-half + 0.1, 2.5, -w + 0.09], [half - 0.1, 2.56, w - 0.09], c),
    ];
    // A leaf that stayed shut.
    if seed % 3 == 0 {
        all.push(([half - 0.07, 0.15, -w + 0.12], [half - 0.035, 2.45, -0.02], c));
    }
    all
}

/// An open skip for rubble, 3.6 m, with what has been thrown in.
pub(super) fn skip(b: &mut Sketch, c: C, seed: u32) {
    let mut d = dice(seed, 2);
    let (skin, rim) = (worn(c, 0.75, seed), metal(dim(c, 0.65)));
    let w = 0.88f32;
    b.cube([-1.1, 0.12, -w + 0.05], [1.1, 0.22, w - 0.05], skin);
    for side in [-1.0f32, 1.0] {
        let (z0, z1) = if side > 0.0 { (w - 0.06, w) } else { (-w, -w + 0.06) };
        b.trapezoid([-1.15, 1.15], [-1.8, 1.8], 0.14, 1.25, z0, z1, skin);
        b.cube([-1.84, 1.23, side * (w - 0.08)], [1.84, 1.33, side * (w + 0.03)], rim);
        for x in [-0.8f32, 0.0, 0.8] {
            b.cube([x - 0.05, 0.16, side * w], [x + 0.05, 1.22, side * (w + 0.025)], rim);
        }
        for x in [-1.35f32, 1.35] {
            b.drum([x, 0.95, side * w], [x, 0.95, side * (w + 0.14)], 0.045, metal(STEEL));
        }
        b.cube([-1.0, 0.0, side * (w - 0.3)], [1.0, 0.13, side * (w - 0.18)], metal(SOOT));
    }
    for (a, e) in [(-1.15f32, -1.79f32), (1.15, 1.79)] {
        slant(b, [a, 0.17], [e, 1.24], -w + 0.06, w - 0.06, 0.06, skin);
        b.tube([e, 1.28, -w], [e, 1.28, w], 0.055, rim);
    }
    // Boards, lumps and a pipe in it.
    let full = d.range_f32(0.35, 0.9);
    b.trapezoid([-1.1, 1.1], [-1.4, 1.4], 0.2, full, -w + 0.07, w - 0.07, of(Kind::Canvas, [112.0, 102.0, 88.0]));
    for _ in 0..7 {
        let (x, z, a) = (d.range_f32(-1.1, 1.1), d.range_f32(-0.55, 0.55), d.range_f32(0.0, 6.28));
        if d.below(2) == 0 {
            let (sin, cos) = a.sin_cos();
            beam(b, [x - 0.5 * cos, full + 0.02, z - 0.28 * sin], [x + 0.5 * cos, full + d.range_f32(0.05, 0.45), z + 0.28 * sin], 0.14, 0.03, wood(&mut d, WOOD));
        } else {
            let lump = d.range_f32(0.08, 0.2);
            b.leaning([x, full + lump * 0.5, z], [lump, lump * 0.6, lump * 0.8], [[a.cos(), 0.0, a.sin()], [0.0, 1.0, 0.0], [-a.sin(), 0.0, a.cos()]], metal([128.0, 96.0, 80.0].map(|v| v * d.range_f32(0.8, 1.2))));
        }
    }
}

pub(super) fn skip_hull(c: C) -> Vec<Hull> {
    let c = dim(c, 0.75);
    vec![([-1.25, 0.14, -0.85], [1.25, 1.2, -0.81], c), ([-1.25, 0.14, 0.81], [1.25, 1.2, 0.85], c), ([-1.15, 0.13, -0.81], [1.15, 0.5, 0.81], [112.0, 102.0, 88.0])]
}

/// One pallet of 1.2 by 0.8 m with its top at y + 0.144, turned by a little.
fn pallet(b: &mut Sketch, x: f32, y: f32, z: f32, turn: f32, d: &mut Rng) {
    let (sin, cos) = turn.sin_cos();
    let at = |u: f32, v: f32, w: f32| -> V { [x + u * cos - w * sin, y + v, z + u * sin + w * cos] };
    let paint = wood(d, [164.0, 136.0, 96.0]);
    for w in [-0.34f32, 0.0, 0.34] {
        beam(b, at(-0.6, 0.061, w), at(0.6, 0.061, w), 0.1, 0.078, paint);
    }
    for u in [-0.5f32, -0.25, 0.0, 0.25, 0.5] {
        beam(b, at(u, 0.122, -0.4), at(u, 0.122, 0.4), 0.14, 0.044, paint);
    }
}

/// A stack of pallets, `n` of them (at most 12 are drawn).
pub(super) fn pallets(b: &mut Sketch, n: u32, seed: u32) {
    let mut d = dice(seed, 3);
    let n = n.clamp(1, 12);
    for k in 0..n {
        let (x, z, turn) = (d.range_f32(-0.04, 0.04), d.range_f32(-0.04, 0.04), d.range_f32(-0.06, 0.06));
        if k + 3 >= n {
            pallet(b, x, k as f32 * 0.144, z, turn, &mut d);
        } else {
            // Of those deep in the stack only the edge is seen.
            b.cube([x - 0.59, k as f32 * 0.144 + 0.02, z - 0.39], [x + 0.59, (k + 1) as f32 * 0.144 - 0.03, z + 0.39], wood(&mut d, [120.0, 96.0, 66.0]));
        }
    }
}

pub(super) fn pallets_hull(n: u32) -> Vec<Hull> {
    vec![([-0.52, 0.0, -0.33], [0.52, n.clamp(1, 12) as f32 * 0.144 - 0.03, 0.33], [140.0, 114.0, 80.0])]
}

/// Big pipes laid up in a pyramid on two timbers: concrete ones or steel.
pub(super) fn pipe_stack(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 4);
    let concrete = seed % 2 == 0;
    let (r, long) = if concrete { (0.34f32, 3.0f32) } else { (0.2, 5.0) };
    let rows: u32 = 3;
    for x in [-long * 0.32, long * 0.32] {
        b.cube([x - 0.08, 0.0, -r * 3.3], [x + 0.08, 0.1, r * 3.3], wood(&mut d, WOOD));
        for side in [-1.0f32, 1.0] {
            b.cube([x - 0.07, 0.1, side * r * 3.02], [x + 0.07, 0.24, side * r * 3.3], wood(&mut d, WOOD));
        }
    }
    for row in 0..rows {
        for k in 0..rows - row {
            let z = (k as f32 - (rows - row - 1) as f32 / 2.0) * 2.0 * r;
            let y = 0.1 + r + row as f32 * r * 1.74;
            let shift = d.range_f32(-0.2, 0.2);
            let c = if concrete { CONCRETE.map(|v| v * d.range_f32(0.85, 1.08)) } else { mix(STEEL, RUST, d.range_f32(0.1, 0.7)) };
            // Concrete keeps its grain; steel is what it is.
            b.drum([-long / 2.0 + shift, y, z], [long / 2.0 + shift, y, z], r * 0.99, if concrete { of(Kind::Rubber, c) } else { metal(c) });
            // The dark of the bore at both ends.
            for (x, way) in [(-long / 2.0 + shift, -1.0f32), (long / 2.0 + shift, 1.0)] {
                b.drum([x, y, z], [x + way * 0.006, y, z], r * 0.74, plain([30.0, 28.0, 26.0]));
            }
        }
    }
}

pub(super) fn pipe_stack_hull(seed: u32) -> Vec<Hull> {
    let (r, long): (f32, f32) = if seed % 2 == 0 { (0.34, 3.0) } else { (0.2, 5.0) };
    let (half, c) = (long / 2.0 - 0.25, if seed % 2 == 0 { CONCRETE } else { STEEL });
    vec![([-half, 0.1, -r * 2.6], [half, 0.1 + r * 1.8, r * 2.6], c), ([-half, 0.1 + r * 1.8, -r * 1.4], [half, 0.1 + r * 3.5, r * 1.4], c), ([-half, 0.1 + r * 3.5, -r * 0.6], [half, 0.1 + r * 5.0, r * 0.6], c)]
}

/// Steel beams of an I section stacked crosswise with spacers.
pub(super) fn beams(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 5);
    for row in 0..3u32 {
        let y = 0.08 + row as f32 * 0.27;
        for x in [-1.5f32, 1.5] {
            b.cube([x - 0.06, y - 0.08, -0.55], [x + 0.06, y, 0.55], wood(&mut d, WOOD));
        }
        for k in 0..if row == 2 { 2 } else { 3 } {
            let z = -0.34 + k as f32 * 0.34;
            let shift = d.range_f32(-0.25, 0.25);
            let c = metal(mix([92.0, 62.0, 50.0], STEEL, d.next_f32()));
            let (a, e) = (-2.4 + shift, 2.4 + shift);
            b.cube([a, y, z - 0.08], [e, y + 0.025, z + 0.08], c);
            b.cube([a, y + 0.025, z - 0.012], [e, y + 0.165, z + 0.012], c);
            b.cube([a, y + 0.165, z - 0.08], [e, y + 0.19, z + 0.08], c);
        }
    }
}

pub(super) fn beams_hull() -> Vec<Hull> {
    vec![([-2.1, 0.0, -0.4], [2.1, 0.74, 0.25], [90.0, 70.0, 60.0])]
}

/// A wooden cable drum on its rims, with what is left of the cable; some lie flat.
pub(super) fn cable_drum(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 6);
    let r: f32 = [0.55, 0.75, 1.0][seed as usize % 3];
    let flat = seed % 4 == 3;
    let wide = r * 0.9;
    let at = |u: f32, side: f32| -> V { if flat { [0.0, side + wide / 2.0, u] } else { [0.0, r + u, side] } };
    let axis = |t: f32| at(0.0, t);
    let paint = wood(&mut d, [146.0, 118.0, 82.0]);
    for side in [-wide / 2.0, wide / 2.0 - 0.07] {
        b.drum(axis(side), axis(side + 0.07), r, paint);
        // A hoop of iron, the hole in the middle, and bolts.
        b.drum(axis(side + 0.012), axis(side + 0.058), r + 0.008, metal([80.0, 66.0, 56.0]));
        let face = if side < 0.0 { side } else { side + 0.07 };
        let out = if side < 0.0 { -1.0 } else { 1.0 };
        b.drum(axis(face), axis(face + out * 0.01), r * 0.13, plain([28.0, 24.0, 20.0]));
    }
    b.drum(axis(-wide / 2.0 + 0.07), axis(wide / 2.0 - 0.07), r * 0.42, paint);
    let cable = d.range_f32(0.5, 0.85);
    b.drum(axis(-wide / 2.0 + 0.08), axis(wide / 2.0 - 0.08), r * cable, rubber(if seed % 2 == 0 { [30.0, 30.0, 32.0] } else { [150.0, 84.0, 40.0] }));
    if !flat {
        b.tube([r * cable * 0.9, r * (1.0 - cable * 0.4), 0.0], [r * 1.15, 0.02, 0.1], 0.02, rubber([30.0, 30.0, 32.0]));
    }
}

pub(super) fn cable_drum_hull(seed: u32) -> Vec<Hull> {
    let r: f32 = [0.55, 0.75, 1.0][seed as usize % 3];
    let (half, c) = (r * 0.45 - 0.02, [120.0, 96.0, 68.0]);
    if seed % 4 == 3 {
        return vec![([-r * 0.68, 0.0, -r * 0.68], [r * 0.68, half * 2.0, r * 0.68], c)];
    }
    vec![([-r * 0.68, r * 0.32, -half], [r * 0.68, r * 1.68, half], c), ([-r * 0.25, 0.05, -half], [r * 0.25, r * 0.32, half], c)]
}

/// A tyre that lies or stands: a ring of short round pieces about its middle, its hole open.
fn tyre(b: &mut Sketch, at: V, axis: V, r: f32, paint: Paint) {
    use super::figure::solid::{add, cross, mul, unit};
    let n = unit(axis);
    let u = unit(cross(n, if n[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
    let v = cross(n, u);
    let p = |k: u32| { let a = k as f32 * std::f32::consts::TAU / 9.0; add(at, add(mul(u, a.cos() * r * 0.72), mul(v, a.sin() * r * 0.72))) };
    (0..9).for_each(|k| b.tube(p(k), p(k + 1), r * 0.29, paint));
}

/// Old tyres in piles and one or two leaning on them.
pub(super) fn tyres(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 7);
    let r = 0.36f32;
    let piles = 1 + seed % 2;
    for pile in 0..piles {
        let x = if piles == 1 { 0.0 } else { -0.4 + pile as f32 * 0.8 };
        let n = 2 + d.below(if piles == 1 { 2 } else { 1 });
        for k in 0..n {
            let (dx, dz) = (d.range_f32(-0.05, 0.05), d.range_f32(-0.05, 0.05));
            let c = [34.0, 32.0, 30.0].map(|v| v * d.range_f32(0.75, 1.35));
            tyre(b, [x + dx, 0.105 + k as f32 * 0.2, dz], [0.0, 1.0, 0.0], r, rubber(c));
        }
    }
    if seed % 3 != 1 {
        tyre(b, [d.range_f32(-0.3, 0.3), r * 0.94, 0.52], [0.0, 0.35, 0.94], r, rubber([36.0, 34.0, 32.0]));
    }
}

pub(super) fn tyres_hull(seed: u32) -> Vec<Hull> {
    let half = if seed % 2 == 0 { 0.22 } else { 0.55 };
    vec![([-half, 0.0, -0.22], [half, 0.4, 0.22], [34.0, 32.0, 30.0])]
}

/// A heap: sand with smooth flanks, gravel with stones on it, or rubble with slabs and rods. Some 3 to 4 m across.
pub(super) fn spoil(b: &mut Sketch, what: Spoil, seed: u32) {
    let mut d = dice(seed, 8);
    let big = d.range_f32(0.85, 1.15);
    let (c, c2): (C, C) = match what {
        Spoil::Sand => ([168.0, 136.0, 90.0], [140.0, 112.0, 76.0]),
        Spoil::Gravel => ([128.0, 122.0, 110.0], [92.0, 88.0, 80.0]),
        Spoil::Rubble => ([126.0, 112.0, 100.0], [84.0, 76.0, 68.0]),
    };
    let body = Paint { c, c2, c3: c, kind: Kind::Drab, seed };
    // The body of it: cones that lie into one another, so that no two flanks are alike.
    for (x, z, r, high) in [(0.0f32, 0.0f32, 1.7f32, 1.15f32), (-0.9, 0.35, 1.05, 0.72), (0.95, -0.3, 1.1, 0.66), (0.35, 0.6, 0.9, 0.55)] {
        let (r, high) = (r * big * d.range_f32(0.9, 1.08), high * big * d.range_f32(0.85, 1.1));
        let (x, z) = (x * big, z * big);
        let top = r * 0.14;
        // Eight sides of it by two blocks turned against one another would cut; one round foot and a blunt head do.
        b.limb([x, -r * 0.93, z], [x, high - top, z], r * 1.34, top, body);
        let _ = high;
    }
    match what {
        Spoil::Sand => {
            // A shovel stuck in it.
            b.tube([0.9, 0.45, 0.75], [1.25, 1.25, 1.0], 0.018, wood(&mut d, WOOD));
            beam(b, [0.84, 0.3, 0.7], [0.93, 0.52, 0.77], 0.22, 0.02, metal(STEEL));
        }
        Spoil::Gravel => {
            for _ in 0..26 {
                let (a, t) = (d.range_f32(0.0, 6.28), d.next_f32());
                let r = d.range_f32(0.04, 0.09);
                let out = (0.25 + 1.55 * t) * big;
                b.ball([out * a.cos(), (1.1 * big * (1.0 - t * 0.95)).max(0.03), out * a.sin() * 0.8], r, metal(mix(c, c2, d.next_f32())));
            }
        }
        Spoil::Rubble => {
            for k in 0..20 {
                let (a, t) = (d.range_f32(0.0, 6.28), d.next_f32());
                let out = (0.15 + 1.7 * t) * big;
                let mid = [out * a.cos(), (1.0 * big * (1.0 - t)).max(0.08), out * a.sin() * 0.85];
                let (yaw, tip) = (d.range_f32(0.0, 6.28), d.range_f32(-0.7, 0.7));
                let right = [yaw.cos() * tip.cos(), tip.sin(), yaw.sin() * tip.cos()];
                let up = [-yaw.cos() * tip.sin(), tip.cos(), -yaw.sin() * tip.sin()];
                let fore = [-yaw.sin(), 0.0, yaw.cos()];
                let (half, paint) = if k % 3 == 0 {
                    ([0.13, 0.05, 0.065], metal([142.0, 82.0, 62.0].map(|v| v * d.range_f32(0.8, 1.15))))
                } else {
                    ([d.range_f32(0.12, 0.42), d.range_f32(0.04, 0.09), d.range_f32(0.1, 0.3)], of(Kind::Canvas, CONCRETE.map(|v| v * d.range_f32(0.78, 1.08))))
                };
                b.leaning(mid, half, [right, up, fore], paint);
            }
            for _ in 0..7 {
                let (a, t) = (d.range_f32(0.0, 6.28), d.range_f32(0.2, 0.8));
                let from = [t * a.cos(), 0.6, t * a.sin()];
                let bend = [from[0] + d.range_f32(-0.5, 0.5), d.range_f32(0.9, 1.35), from[2] + d.range_f32(-0.5, 0.5)];
                let end = [bend[0] + d.range_f32(-0.35, 0.35), bend[1] + d.range_f32(-0.3, 0.2), bend[2] + d.range_f32(-0.35, 0.35)];
                let rod = metal(mix(RUST, SOOT, 0.4));
                b.tube(from, bend, 0.011, rod);
                b.tube(bend, end, 0.011, rod);
            }
        }
    }
}

pub(super) fn spoil_hull(what: Spoil) -> Vec<Hull> {
    let c = match what { Spoil::Sand => [160.0, 130.0, 88.0], Spoil::Gravel => [118.0, 112.0, 102.0], Spoil::Rubble => [114.0, 102.0, 92.0] };
    vec![([-0.9, 0.0, -0.7], [0.9, 0.4, 0.7], c), ([-0.4, 0.4, -0.35], [0.4, 0.7, 0.35], c)]
}

/// Boards stacked with laths between, some slid off.
pub(super) fn planks(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 9);
    for row in 0..4u32 {
        let y = 0.07 + row as f32 * 0.085;
        if row < 3 {
            for x in [-1.3f32, 0.0, 1.3] {
                b.cube([x - 0.03, y - 0.03, -0.46], [x + 0.03, y, 0.46], wood(&mut d, [110.0, 88.0, 60.0]));
            }
        }
        for k in 0..4 {
            if row == 3 && d.next_f32() < 0.45 {
                continue;
            }
            let z = -0.33 + k as f32 * 0.22;
            let shift = d.range_f32(-0.2, 0.2);
            b.cube([-1.9 + shift, y, z - 0.1], [1.9 + shift, y + 0.05, z + 0.1], wood(&mut d, [176.0, 146.0, 100.0]));
        }
    }
    b.cube([-1.4, 0.0, -0.5], [-1.25, 0.04, 0.5], wood(&mut d, WOOD));
    b.cube([1.25, 0.0, -0.5], [1.4, 0.04, 0.5], wood(&mut d, WOOD));
    beam(b, [-1.2, 0.03, 0.9], [1.7, 0.33, 0.45], 0.2, 0.045, wood(&mut d, [166.0, 136.0, 94.0]));
}

pub(super) fn planks_hull() -> Vec<Hull> {
    vec![([-1.65, 0.0, -0.4], [1.65, 0.36, 0.4], [150.0, 122.0, 84.0])]
}

/// A cement mixer: a drum tipped on a frame with two wheels, a motor beside it.
pub(super) fn cement_mixer(b: &mut Sketch, c: C, seed: u32) {
    let (paint, frame) = (worn(c, 0.7, seed), metal(dim(c, 0.6)));
    let (a, e) = ([-0.1f32, 0.66], [0.34f32, 1.2]);
    let dir = [(e[0] - a[0]) * 0.5, (e[1] - a[1]) * 0.5];
    let on = |t: f32| -> V { [a[0] + dir[0] * t, a[1] + dir[1] * t, 0.0] };
    b.limb(on(0.0), on(0.9), 0.25, 0.4, paint);
    b.drum(on(0.72), on(1.28), 0.4, paint);
    b.limb(on(1.25), on(2.15), 0.4, 0.22, paint);
    b.drum(on(2.2), on(2.34), 0.23, metal(dim(c, 0.5)));
    b.drum(on(2.3), on(2.36), 0.18, plain([36.0, 32.0, 28.0]));
    b.drum(on(0.95), on(1.06), 0.43, metal([78.0, 70.0, 62.0]));
    for side in [-1.0f32, 1.0] {
        beam(b, [-0.6, 0.1, side * 0.45], [0.05, 1.0, side * 0.45], 0.05, 0.07, frame);
        beam(b, [0.65, 0.05, side * 0.45], [0.05, 1.0, side * 0.45], 0.05, 0.07, frame);
        beam(b, [-0.6, 0.22, side * 0.45], [0.65, 0.22, side * 0.45], 0.05, 0.05, frame);
        wheel(b, -0.58, 0.2, side * 0.58, side, 0.2, 0.09, [120.0, 120.0, 112.0]);
    }
    b.cube([-0.2, 0.72, 0.46], [0.22, 1.08, 0.72], paint);
    b.tube([0.02, 0.95, -0.48], [0.02, 0.95, -0.6], 0.15, metal(SOOT));
    b.tube([0.65, 0.22, -0.45], [0.65, 0.22, 0.45], 0.025, frame);
}

pub(super) fn cement_mixer_hull(c: C) -> Vec<Hull> {
    vec![([-0.25, 0.5, -0.3], [0.4, 1.2, 0.3], dim(c, 0.75))]
}

/// A scaffold of tubes against a wall: fields of 2.5 m along x, `tiers` of 2 m, boards on each, braces and a ladder. The wall is to -z.
pub(super) fn scaffold(b: &mut Sketch, fields: u32, tiers: u32, seed: u32) {
    let mut d = dice(seed, 10);
    let (fields, tiers) = (fields.clamp(1, 4), tiers.clamp(1, 4));
    let (tube, dull) = (metal(GALVANISED), metal(mix(GALVANISED, RUST, 0.35)));
    let half = fields as f32 * 1.25;
    for k in 0..=fields {
        let x = -half + k as f32 * 2.5;
        for z in [-0.4f32, 0.4] {
            b.tube([x, 0.0, z], [x, tiers as f32 * 2.0 + 1.05, z], 0.036, tube);
            b.cube([x - 0.09, 0.0, z - 0.09], [x + 0.09, 0.025, z + 0.09], dull);
        }
        for t in 1..=tiers {
            b.tube([x, t as f32 * 2.0 - 0.06, -0.4], [x, t as f32 * 2.0 - 0.06, 0.4], 0.028, tube);
        }
    }
    for t in 1..=tiers {
        let y = t as f32 * 2.0;
        for k in 0..3 {
            let z = -0.36 + k as f32 * 0.25;
            if !(t == tiers && d.next_f32() < 0.2) {
                b.cube([-half + 0.03, y - 0.04, z], [half - 0.03, y, z + 0.22], wood(&mut d, [150.0, 124.0, 88.0]));
            }
        }
        for up in [0.55f32, 1.05] {
            b.tube([-half, y + up, 0.4], [half, y + up, 0.4], 0.024, tube);
        }
        b.cube([-half, y, 0.37], [half, y + 0.14, 0.39], wood(&mut d, [150.0, 124.0, 88.0]));
    }
    for k in 0..fields {
        let x = -half + k as f32 * 2.5;
        for t in 0..tiers {
            let y = t as f32 * 2.0;
            let (p, q) = if (k + t) % 2 == 0 { (x, x + 2.5) } else { (x + 2.5, x) };
            b.tube([p, y + 0.15, -0.42], [q, y + 1.9, -0.42], 0.026, dull);
        }
    }
    // A ladder in the first field.
    for x in [-half + 0.25, -half + 0.65] {
        b.tube([x, 0.0, 0.72], [x, 2.9, 0.41], 0.026, dull);
    }
    (1..9).for_each(|k| { let t = k as f32 / 9.5; b.tube([-half + 0.25, 2.9 * t, 0.72 - 0.31 * t], [-half + 0.65, 2.9 * t, 0.72 - 0.31 * t], 0.013, dull); });
}

pub(super) fn scaffold_hull(fields: u32, tiers: u32) -> Vec<Hull> {
    let (fields, tiers) = (fields.clamp(1, 4), tiers.clamp(1, 4));
    let half = fields as f32 * 1.25;
    let mut all = Vec::new();
    for k in 0..=fields {
        let x = -half + k as f32 * 2.5;
        for z in [-0.4f32, 0.4] {
            all.push(([x - 0.017, 0.0, z - 0.017], [x + 0.017, tiers as f32 * 2.0, z + 0.017], GALVANISED));
        }
    }
    for t in 1..=tiers {
        all.push(([-half + 0.05, t as f32 * 2.0 - 0.036, -0.34], [half - 0.05, t as f32 * 2.0 - 0.004, 0.34], WOOD));
    }
    all
}

/// Wooden crates, three to five, piled as they were put down.
pub(super) fn crates(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 11);
    let one = |b: &mut Sketch, x: f32, y: f32, z: f32, s: [f32; 3], turn: f32, d: &mut Rng| {
        let (sin, cos) = turn.sin_cos();
        let ways = [[cos, 0.0, sin], [0.0, 1.0, 0.0], [-sin, 0.0, cos]];
        let at = |u: f32, v: f32, w: f32| -> V { [x + u * cos - w * sin, y + v, z + u * sin + w * cos] };
        let paint = wood(d, [150.0, 124.0, 86.0]);
        b.leaning(at(0.0, s[1], 0.0), s, ways, paint);
        // Battens round its two long faces.
        let batten = wood(d, [116.0, 94.0, 64.0]);
        for w in [-s[2], s[2]] {
            for v in [0.05, 2.0 * s[1] - 0.05] {
                b.leaning(at(0.0, v, w), [s[0] + 0.006, 0.045, 0.012], ways, batten);
            }
            beam(b, at(-s[0] + 0.06, 0.08, w * 1.01), at(s[0] - 0.06, 2.0 * s[1] - 0.08, w * 1.01), 0.07, 0.016, batten);
        }
    };
    one(b, -0.48, 0.0, 0.0, [0.44, 0.32, 0.34], d.range_f32(-0.12, 0.12), &mut d);
    one(b, 0.5, 0.0, 0.04, [0.42, 0.28, 0.36], d.range_f32(-0.2, 0.2), &mut d);
    if seed % 2 == 0 {
        one(b, -0.35, 0.64, 0.0, [0.34, 0.24, 0.28], d.range_f32(-0.4, 0.4), &mut d);
    } else {
        one(b, 0.45, 0.56, 0.0, [0.36, 0.22, 0.3], d.range_f32(-0.4, 0.4), &mut d);
    }
}

pub(super) fn crates_hull(seed: u32) -> Vec<Hull> {
    let c = [134.0, 110.0, 76.0];
    let upper = if seed % 2 == 0 { ([-0.55, 0.64, -0.17], [-0.15, 1.08, 0.17], c) } else { ([0.25, 0.56, -0.17], [0.65, 0.96, 0.17], c) };
    vec![([-0.82, 0.0, -0.27], [-0.14, 0.62, 0.27], c), ([0.2, 0.0, -0.25], [0.8, 0.54, 0.29], c), upper]
}

/// A few jerrycans, one of them fallen.
pub(super) fn jerrycans(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 12);
    let n = 2 + seed % 3;
    for k in 0..n {
        let x = (k as f32 - (n - 1) as f32 / 2.0) * 0.22;
        let c = if seed % 2 == 0 { [78.0, 88.0, 54.0] } else { [134.0, 58.0, 40.0] };
        let paint = metal(c.map(|v| v * d.range_f32(0.85, 1.1)));
        let z = d.range_f32(-0.05, 0.05);
        if k == n - 1 && seed % 3 == 0 {
            b.cube([x, 0.0, z - 0.2], [x + 0.44, 0.15, z + 0.14], paint);
            b.tube([x + 0.47, 0.08, z - 0.15], [x + 0.47, 0.08, z + 0.05], 0.016, paint);
            continue;
        }
        b.cube([x - 0.08, 0.0, z - 0.17], [x + 0.08, 0.4, z + 0.17], paint);
        b.cube([x - 0.083, 0.06, z - 0.11], [x + 0.083, 0.34, z + 0.11], paint);
        for dz in [-0.1f32, 0.02] {
            b.tube([x, 0.4, z + dz], [x, 0.46, z + dz], 0.014, paint);
        }
        b.tube([x, 0.46, z - 0.1], [x, 0.46, z + 0.02], 0.016, paint);
        b.tube([x, 0.39, z + 0.12], [x, 0.45, z + 0.15], 0.025, metal(SOOT));
    }
}

/// A bin for rubbish.
pub(super) fn bin(b: &mut Sketch, what: Bin, c: C, seed: u32) {
    let mut d = dice(seed, 13);
    let (paint, lid) = (metal(c.map(|v| v * d.range_f32(0.88, 1.08))), metal(dim(c, 0.7)));
    let black = rubber([30.0, 30.0, 30.0]);
    match what {
        Bin::Wheeled => {
            b.frustum([-0.24, 0.24], [-0.29, 0.29], [0.08, 0.98], [-0.28, 0.28], [-0.33, 0.33], paint);
            let up = if seed % 4 == 0 { 0.28 } else { 0.0 };
            slant(b, [-0.31, 1.0], [0.32, 1.01 + up], -0.35, 0.35, 0.07, lid);
            b.tube([-0.34, 0.98, -0.3], [-0.34, 0.98, 0.3], 0.022, black);
            b.cube([-0.3, 0.9, -0.335], [0.3, 0.95, 0.335], lid);
            for side in [-1.0f32, 1.0] {
                b.drum([-0.22, 0.11, side * 0.24], [-0.22, 0.11, side * 0.33], 0.11, black);
            }
            b.cube([0.14, 0.0, -0.22], [0.22, 0.09, 0.22], lid);
        }
        Bin::Large => {
            b.frustum([-0.6, 0.6], [-0.66, 0.66], [0.18, 1.12], [-0.46, 0.46], [-0.52, 0.52], paint);
            b.cube([-0.69, 1.08, -0.55], [0.69, 1.16, 0.55], lid);
            if seed % 3 == 0 {
                slant(b, [-0.66, 1.18], [0.2, 1.62], -0.52, 0.52, 0.05, lid);
                for _ in 0..4 {
                    b.ball([d.range_f32(-0.35, 0.45), 1.14, d.range_f32(-0.3, 0.3)], d.range_f32(0.13, 0.2), metal([40.0, 40.0, 44.0]));
                }
            } else {
                b.frustum([-0.66, 0.66], [-0.5, 0.5], [1.16, 1.3], [-0.52, 0.52], [-0.38, 0.38], lid);
            }
            for x in [-0.45f32, 0.45] {
                b.cube([x - 0.03, 0.3, -0.53], [x + 0.03, 1.0, 0.53], lid);
                for z in [-0.4f32, 0.4] {
                    b.drum([x, 0.09, z - 0.04], [x, 0.09, z + 0.04], 0.09, black);
                    b.cube([x - 0.025, 0.09, z - 0.06], [x + 0.025, 0.2, z + 0.06], metal(SOOT));
                }
            }
            for side in [-1.0f32, 1.0] {
                b.tube([side * 0.72, 0.9, -0.2], [side * 0.72, 0.9, 0.2], 0.022, metal(STEEL));
            }
        }
        Bin::Litter => {
            b.tube([0.0, 0.0, 0.26], [0.0, 1.05, 0.26], 0.03, metal(STEEL));
            b.cube([-0.06, 0.6, 0.12], [0.06, 0.68, 0.25], metal(STEEL));
            b.limb([0.0, 0.44, 0.0], [0.0, 0.82, 0.0], 0.15, 0.17, paint);
            b.drum([0.0, 0.4, 0.0], [0.0, 0.44, 0.0], 0.15, lid);
            b.drum([0.0, 0.94, 0.0], [0.0, 0.985, 0.0], 0.19, lid);
            b.drum([0.0, 0.985, 0.0], [0.0, 0.987, 0.0], 0.1, plain([20.0, 20.0, 20.0]));
        }
    }
}

pub(super) fn bin_hull(what: Bin, c: C) -> Vec<Hull> {
    let c = dim(c, 0.8);
    match what {
        Bin::Wheeled => vec![([-0.23, 0.08, -0.27], [0.23, 0.98, 0.27], c)],
        Bin::Large => vec![([-0.59, 0.2, -0.45], [0.59, 1.1, 0.45], c)],
        Bin::Litter => vec![([-0.11, 0.45, -0.11], [0.11, 0.9, 0.11], c)],
    }
}

/// Full sacks of rubbish put down together.
pub(super) fn rubbish_bags(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 14);
    let n = 3 + seed % 4;
    for k in 0..n {
        let a = k as f32 * 2.4 + d.next_f32();
        let out = if k == 0 { 0.0 } else { d.range_f32(0.25, 0.5) };
        let (x, z, r) = (out * a.cos(), out * a.sin(), d.range_f32(0.18, 0.28));
        let c = [[38.0, 38.0, 42.0], [44.0, 44.0, 46.0], [52.0, 66.0, 90.0], [140.0, 138.0, 130.0]][d.below(if seed % 5 == 0 { 4 } else { 2 }) as usize];
        let paint = Paint { c, c2: dim(c, 0.7), c3: c, kind: Kind::Cloth, seed: seed + k };
        b.ball([x, r * 0.8, z], r, paint);
        b.limb([x, r, z], [x + d.range_f32(-0.08, 0.08), r * 2.0, z + d.range_f32(-0.08, 0.08)], r * 0.8, 0.045, paint);
        b.limb([x, r * 2.0, z], [x + d.range_f32(-0.1, 0.1), r * 2.25, z + d.range_f32(-0.1, 0.1)], 0.02, 0.05, paint);
    }
}

/// A shopping trolley of wire.
pub(super) fn trolley(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 15);
    let wire = metal(if seed % 3 == 0 { mix(GALVANISED, RUST, 0.45) } else { GALVANISED });
    let grip = rubber(if seed % 2 == 0 { [128.0, 48.0, 40.0] } else { [50.0, 70.0, 110.0] });
    // Rims of the basket, which narrows to its nose.
    let corner = |k: usize, up: bool| -> V {
        let (x, z, y) = match (k % 4, up) { (0, true) => (-0.42, -0.27, 1.0), (1, true) => (0.46, -0.22, 0.92), (2, true) => (0.46, 0.22, 0.92), (3, true) => (-0.42, 0.27, 1.0), (0, false) => (-0.3, -0.21, 0.58), (1, false) => (0.36, -0.16, 0.62), (2, false) => (0.36, 0.16, 0.62), _ => (-0.3, 0.21, 0.58) };
        [x, y, z]
    };
    for up in [false, true] {
        (0..4).for_each(|k| b.tube(corner(k, up), corner(k + 1, up), if up { 0.012 } else { 0.007 }, wire));
    }
    (0..4).for_each(|k| b.tube(corner(k, false), corner(k, true), 0.007, wire));
    // The wires of its sides and floor, as far as one tells them apart.
    for t in [0.33f32, 0.66] {
        let mid = |k: usize, up: bool| -> V { let (a, e) = (corner(k, up), corner(k + 1, up)); std::array::from_fn(|i| a[i] + (e[i] - a[i]) * t) };
        (0..4).for_each(|k| b.tube(mid(k, false), mid(k, true), 0.005, wire));
        let between = |k: usize| -> V { let (a, e) = (corner(k, false), corner(k, true)); std::array::from_fn(|i| a[i] + (e[i] - a[i]) * t) };
        (0..4).for_each(|k| b.tube(between(k), between(k + 1), 0.005, wire));
    }
    for side in [-1.0f32, 1.0] {
        b.tube([-0.42, 1.0, side * 0.24], [-0.5, 1.06, side * 0.24], 0.011, wire);
        b.tube([-0.3, 0.58, side * 0.21], [-0.38, 0.14, side * 0.24], 0.013, wire);
        b.tube([-0.38, 0.14, side * 0.24], [0.4, 0.14, side * 0.17], 0.013, wire);
        b.tube([0.36, 0.62, side * 0.16], [0.18, 0.14, side * 0.19], 0.01, wire);
        for (x, z) in [(-0.36f32, 0.25f32), (0.38, 0.18)] {
            b.drum([x, 0.062, side * z - 0.018], [x, 0.062, side * z + 0.018], 0.062, rubber([28.0, 28.0, 28.0]));
        }
    }
    b.tube([-0.5, 1.06, -0.27], [-0.5, 1.06, 0.27], 0.02, grip);
    if d.next_f32() < 0.4 {
        b.ball([d.range_f32(-0.1, 0.2), 0.7, 0.0], 0.13, metal([150.0, 146.0, 132.0]));
    }
}

/// The shelter where the trolleys are left, with a few in it: rails, posts and a roof.
pub(super) fn trolley_shelter(b: &mut Sketch, seed: u32) {
    let (steel, roof) = (metal(STEEL), glass([128.0, 142.0, 150.0]));
    for x in [-1.6f32, 0.0, 1.6] {
        for z in [-0.65f32, 0.65] {
            b.tube([x, 0.0, z], [x, 2.05, z], 0.045, steel);
        }
        b.tube([x, 2.05, -0.65], [x, 2.28, 0.0], 0.025, steel);
        b.tube([x, 2.28, 0.0], [x, 2.05, 0.65], 0.025, steel);
    }
    for z in [-0.65f32, 0.65] {
        for y in [0.35f32, 1.0] {
            b.tube([-1.6, y, z], [1.6, y, z], 0.028, steel);
        }
        let tall = 0.23f32.hypot(0.72);
        let s = z.signum();
        let up = [0.0, 0.23 / tall, -s * 0.72 / tall];
        b.leaning([0.0, 2.185, s * 0.36], [1.72, 0.01, tall / 2.0 + 0.01], [[1.0, 0.0, 0.0], [0.0, up[2].abs(), s * up[1]], [0.0, up[1], up[2]]], roof);
    }
    // Trolleys pushed into one another.
    let n = 1 + seed % 3;
    let wire = metal(GALVANISED);
    for k in 0..n {
        let x = -1.2 + k as f32 * 0.32;
        for side in [-1.0f32, 1.0] {
            b.tube([x - 0.1, 1.0, side * 0.26], [x + 0.75, 0.93, side * 0.22], 0.012, wire);
            b.tube([x + 0.02, 0.58, side * 0.2], [x + 0.65, 0.62, side * 0.17], 0.009, wire);
            b.tube([x + 0.02, 0.58, side * 0.2], [x - 0.08, 0.06, side * 0.24], 0.013, wire);
        }
        b.tube([x - 0.16, 1.05, -0.27], [x - 0.16, 1.05, 0.27], 0.02, rubber([128.0, 48.0, 40.0]));
        b.tube([x + 0.75, 0.93, -0.22], [x + 0.75, 0.93, 0.22], 0.012, wire);
        b.cube([x + 0.05, 0.57, -0.18], [x + 0.65, 0.585, 0.18], metal([96.0, 100.0, 102.0]));
    }
}

pub(super) fn trolley_shelter_hull() -> Vec<Hull> {
    let mut all = Vec::new();
    for z in [-0.65f32, 0.65] {
        for y in [0.35f32, 1.0] {
            all.push(([-1.55, y - 0.018, z - 0.018], [1.55, y + 0.018, z + 0.018], STEEL));
        }
        for x in [-1.6f32, 1.6] {
            all.push(([x - 0.02, 0.0, z - 0.02], [x + 0.02, 2.0, z + 0.02], STEEL));
        }
    }
    all
}

