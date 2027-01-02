//! Garrison: an abandoned post in the woods, under a grey sky, laid out by ourselves. A parade ground with flag poles and a platform in the middle, four barracks of
//! three storeys about it, a hill with a radar dome in the north-west, and bunkers under the parade ground that come up into the barracks. South of them the
//! vehicle park and the gate, east the railway siding, north-east the ranges, south-east the boiler house with its chimney.
//!
//! What is open ground is decided once, on a grid of metres: where a road or a yard is asked for it is a slab, where a house stands the house has its own floor,
//! and all the rest is real land with grass and spruces. So nothing can be left without a floor, and nothing has two.
//!
//! Barracks are laid out in their own measure: `u` along the house and `v` across it, from the side that looks at the yard.

use sandbox_world::rng::Rng;

use super::foundry::{amid, Area, Exit, Gap, Kind, Meadow, Plan, Room, Tree, ABOVE, BARRED, BOXES, GATE, GROUND, PRESS, RACK, RUN, STEEL, TABLE, TREAD, UNDER};
use super::land::Cover;
use super::maps::{self, About};
use super::outdoor_things::Out;
use super::rooms::{House, Opening, Works, HIGH, SLAB, STOREY};
use super::wares::{Chest, Use, EAST_KEY, STRONG_KEY, WEST_KEY};
use super::world::Solid;

const SIZE: f32 = 264.0;
/// The fence stands so far in from the edge of the land; behind it are the woods.
const EDGE: f32 = 22.0;
/// The floor of the top storey of the barracks, and the platform on which the radar stands.
const THIRD: f32 = GROUND + 2.0 * STOREY;
const CROWN: f32 = GROUND + 2.0 * STOREY;

pub const ABOUT: About = About { id: "garrison", built: true, size_m: SIZE, open: true, bots: 8, build };

type C = [f32; 3];
const DADO: C = [84.0, 100.0, 88.0];
const WHITEWASH: C = [168.0, 164.0, 150.0];
const FRAME: C = [92.0, 78.0, 62.0];
const SILL: C = [150.0, 146.0, 136.0];
const OLIVE: C = [82.0, 90.0, 62.0];
const OLIVE_DARK: C = [58.0, 64.0, 46.0];
const RUST: C = [128.0, 78.0, 52.0];
const TYRE: C = [34.0, 34.0, 36.0];
const GLASS_DARK: C = [56.0, 66.0, 74.0];
const BRICK: C = [128.0, 78.0, 62.0];
const DIRTY_WHITE: C = [176.0, 172.0, 160.0];
const RED: C = [150.0, 62.0, 52.0];
const SACK: C = [142.0, 124.0, 92.0];
const BLANKETS: [C; 3] = [[96.0, 96.0, 74.0], [74.0, 86.0, 104.0], [118.0, 92.0, 78.0]];

// ---------------------------------------------------------------- the ground

#[derive(Clone, Copy, PartialEq)]
enum Lies {
    /// Real land, with so much grass or needles.
    Land(Cover),
    /// A slab of this paint.
    Slab(usize),
    /// A house, or anything that brings its own floor.
    Own,
}

const PAINTS: [C; 7] = [maps::ASPHALT, maps::CONCRETE, maps::PAVING, maps::GRAVEL, maps::SOIL, [196.0, 192.0, 178.0], maps::PLANKS];
const ASPHALT: usize = 0;
const CONCRETE: usize = 1;
const PAVING: usize = 2;
const GRAVEL: usize = 3;
const SOIL: usize = 4;

/// What lies on every square metre within the fence.
struct Ground {
    cells: Vec<Lies>,
}

const WIDE: usize = (SIZE - 2.0 * EDGE) as usize;

impl Ground {
    fn new() -> Self {
        Ground { cells: vec![Lies::Land(Cover::Field); WIDE * WIDE] }
    }

    fn cell(v: f32) -> usize {
        (v - EDGE).round().clamp(0.0, WIDE as f32) as usize
    }

    fn fill(&mut self, x: [f32; 2], z: [f32; 2], what: Lies) {
        for j in Self::cell(z[0])..Self::cell(z[1]) {
            for i in Self::cell(x[0])..Self::cell(x[1]) {
                self.cells[j * WIDE + i] = what;
            }
        }
    }

    fn slab(&mut self, x: [f32; 2], z: [f32; 2], paint: usize) {
        self.fill(x, z, Lies::Slab(paint));
    }

    fn own(&mut self, lo: [f32; 2], hi: [f32; 2]) {
        self.fill([lo[0], hi[0]], [lo[1], hi[1]], Lies::Own);
    }

    /// Only over what is still land: so much other grass.
    fn cover(&mut self, x: [f32; 2], z: [f32; 2], cover: Cover) {
        for j in Self::cell(z[0])..Self::cell(z[1]) {
            for i in Self::cell(x[0])..Self::cell(x[1]) {
                if matches!(self.cells[j * WIDE + i], Lies::Land(_)) {
                    self.cells[j * WIDE + i] = Lies::Land(cover);
                }
            }
        }
    }

    /// Whether the land is free so far about a place.
    fn open(&self, at: [f32; 2], about: f32) -> bool {
        (Self::cell(at[1] - about)..Self::cell(at[1] + about)).all(|j| (Self::cell(at[0] - about)..Self::cell(at[0] + about)).all(|i| matches!(self.cells[j * WIDE + i], Lies::Land(_))))
    }

    /// All alike squares together, as few rectangles as a greedy sweep finds.
    fn rects(&self) -> Vec<(Lies, [f32; 2], [f32; 2])> {
        let mut done = vec![false; WIDE * WIDE];
        let mut out = Vec::new();
        for j in 0..WIDE {
            for i in 0..WIDE {
                if done[j * WIDE + i] {
                    continue;
                }
                let what = self.cells[j * WIDE + i];
                let alike = |k: usize, done: &[bool]| !done[k] && self.cells[k] == what;
                let mut w = 1;
                while i + w < WIDE && alike(j * WIDE + i + w, &done) {
                    w += 1;
                }
                let mut h = 1;
                while j + h < WIDE && (i..i + w).all(|x| alike((j + h) * WIDE + x, &done)) {
                    h += 1;
                }
                (j..j + h).for_each(|z| (i..i + w).for_each(|x| done[z * WIDE + x] = true));
                let lo = [EDGE + i as f32, EDGE + j as f32];
                out.push((what, lo, [lo[0] + w as f32, lo[1] + h as f32]));
            }
        }
        out
    }

    fn lay(&self, p: &mut Plan) {
        for (what, lo, hi) in self.rects() {
            match what {
                Lies::Land(cover) => p.meadows.push(Meadow { lo, hi, cover, rise: 0.3, open: [false, false] }),
                Lies::Slab(n) => p.stands(lo, hi, [GROUND - SLAB, GROUND], Solid::Floor, PAINTS[n]),
                Lies::Own => {}
            }
        }
    }
}

// ---------------------------------------------------------------- small things

/// A box by its two corners on the ground, from and to a height above it.
fn bx(p: &mut Plan, x: [f32; 2], z: [f32; 2], y: [f32; 2], c: C) {
    p.stands([x[0], z[0]], [x[1], z[1]], [GROUND + y[0], GROUND + y[1]], Solid::Wall, c);
}

/// A box by its middle, in the measure of something that is turned by quarters: `a` along it, `b` across.
fn turned(p: &mut Plan, at: [f32; 2], quarter: u32, a: [f32; 2], b: [f32; 2], y: [f32; 2], c: C) {
    let (x, z) = [([1.0, 0.0], [0.0, 1.0]), ([0.0, 1.0], [-1.0, 0.0]), ([-1.0, 0.0], [0.0, -1.0]), ([0.0, -1.0], [1.0, 0.0])][quarter as usize % 4];
    let at_ = |u: f32, v: f32| [at[0] + x[0] * u + z[0] * v, at[1] + x[1] * u + z[1] * v];
    let (q, r) = (at_(a[0], b[0]), at_(a[1], b[1]));
    bx(p, [q[0].min(r[0]), q[0].max(r[0])], [q[1].min(r[1]), q[1].max(r[1])], y, c);
}

fn shade(dice: &mut Rng, c: C, by: f32) -> C {
    let k = dice.range_f32(1.0 - by, 1.0 + by * 0.7);
    c.map(|v| v * k)
}

/// A lorry: wheels, frame, cab with panes and lamps, and a bed with a canvas top or bare boards.
fn lorry(p: &mut Plan, dice: &mut Rng, at: [f32; 2], q: u32) {
    let body = if dice.below(3) == 0 { [96.0, 92.0, 70.0] } else { OLIVE };
    let body = shade(dice, body, 0.1);
    for a in [-2.5, 1.1, 2.4] {
        for b in [-1.18, 0.86] {
            turned(p, at, q, [a - 0.45, a + 0.45], [b, b + 0.32], [0.0, 0.9], TYRE);
        }
    }
    turned(p, at, q, [-3.3, 3.2], [-0.85, 0.85], [0.6, 1.0], OLIVE_DARK);
    // The cab, the bonnet, panes on three sides, lamps and a bumper.
    turned(p, at, q, [-3.4, -1.7], [-1.2, 1.2], [1.0, 2.0], body);
    turned(p, at, q, [-3.15, -1.7], [-1.2, 1.2], [2.0, 2.6], GLASS_DARK);
    turned(p, at, q, [-3.2, -1.65], [-1.25, 1.25], [2.6, 2.75], body);
    for b in [-0.95, 0.65] {
        turned(p, at, q, [-3.46, -3.4], [b, b + 0.3], [1.3, 1.55], [208.0, 200.0, 168.0]);
    }
    turned(p, at, q, [-3.55, -3.4], [-1.2, 1.2], [0.75, 1.0], TYRE);
    turned(p, at, q, [-1.4, 3.3], [-1.25, 1.25], [1.1, 1.3], OLIVE_DARK);
    for b in [-1.25, 1.17] {
        turned(p, at, q, [-1.4, 3.3], [b, b + 0.08], [1.3, 1.9], body);
    }
    if dice.below(3) > 0 {
        let canvas = shade(dice, [100.0, 98.0, 74.0], 0.12);
        turned(p, at, q, [-1.38, 3.28], [-1.22, 1.22], [1.9, 2.9], canvas);
        turned(p, at, q, [-1.3, 3.2], [-0.95, 0.95], [2.9, 3.1], canvas.map(|v| v * 0.9));
    } else {
        turned(p, at, q, [3.22, 3.3], [-1.17, 1.17], [1.3, 1.9], body);
        turned(p, at, q, [0.0, 1.0], [-0.5, 0.4], [1.3, 1.9], BOXES[1]);
    }
}

/// A tank: two tracks with their wheels, a hull with a slant made of two steps, a turret with its hatch, and a long gun.
fn tank(p: &mut Plan, dice: &mut Rng, at: [f32; 2], q: u32) {
    let c = shade(dice, OLIVE, 0.1);
    for b in [-1.75, 1.15] {
        turned(p, at, q, [-3.3, 3.3], [b, b + 0.6], [0.15, 1.0], TYRE);
        turned(p, at, q, [-2.9, 2.9], [b + 0.02, b + 0.58], [0.0, 0.15], [50.0, 46.0, 42.0]);
        for k in 0..5 {
            let a = -2.7 + 1.35 * k as f32;
            turned(p, at, q, [a - 0.4, a + 0.4], [if b < 0.0 { b - 0.04 } else { b + 0.6 }, if b < 0.0 { b } else { b + 0.64 }], [0.18, 0.82], OLIVE_DARK);
        }
        turned(p, at, q, [-3.35, 3.35], [b - 0.05, b + 0.65], [1.0, 1.1], c);
    }
    turned(p, at, q, [-3.0, 2.7], [-1.15, 1.15], [0.55, 1.55], c);
    turned(p, at, q, [2.7, 3.1], [-1.15, 1.15], [0.65, 1.25], c.map(|v| v * 0.9));
    turned(p, at, q, [-1.5, 1.1], [-1.2, 1.2], [1.55, 2.3], c.map(|v| v * 0.94));
    turned(p, at, q, [-1.1, 0.7], [-0.85, 0.85], [2.3, 2.45], c);
    turned(p, at, q, [-0.8, -0.1], [0.15, 0.75], [2.45, 2.6], OLIVE_DARK);
    turned(p, at, q, [1.1, 1.6], [-0.4, 0.4], [1.7, 2.15], OLIVE_DARK);
    turned(p, at, q, [1.6, 5.2], [-0.1, 0.1], [1.82, 2.02], c.map(|v| v * 0.85));
    turned(p, at, q, [4.9, 5.3], [-0.14, 0.14], [1.78, 2.06], OLIVE_DARK);
    turned(p, at, q, [-3.3, -3.0], [-0.9, 0.9], [1.0, 1.4], RUST);
}

/// An armoured carrier on eight wheels, with a sloped nose, slits and a small turret.
fn carrier(p: &mut Plan, at: [f32; 2], q: u32) {
    let c = [90.0, 96.0, 74.0];
    for a in [-2.3, -0.8, 0.8, 2.3] {
        for b in [-1.5, 1.14] {
            turned(p, at, q, [a - 0.52, a + 0.52], [b, b + 0.36], [0.0, 1.04], TYRE);
        }
    }
    turned(p, at, q, [-3.2, 2.6], [-1.15, 1.15], [0.6, 2.2], c);
    turned(p, at, q, [2.6, 3.1], [-1.1, 1.1], [0.7, 1.9], c.map(|v| v * 0.94));
    turned(p, at, q, [3.1, 3.45], [-1.0, 1.0], [0.8, 1.4], c.map(|v| v * 0.88));
    for b in [-1.17, 1.15] {
        for a in [-2.0, 0.0, 2.0] {
            turned(p, at, q, [a, a + 0.5], [b, b + 0.02], [1.6, 1.75], TYRE);
        }
    }
    turned(p, at, q, [0.0, 1.4], [-0.7, 0.7], [2.2, 2.65], c.map(|v| v * 0.9));
    turned(p, at, q, [1.4, 3.0], [-0.07, 0.07], [2.38, 2.52], TYRE);
}

/// A goods wagon on the track: two bogies, a frame and a box of ribbed boards with its sliding doors open on both sides, so that one goes in from the platform.
fn wagon(p: &mut Plan, dice: &mut Rng, x: f32, z: f32) {
    let c = [[118.0, 72.0, 52.0], [84.0, 92.0, 100.0], [96.0, 84.0, 64.0]][dice.below(3) as usize];
    let c = shade(dice, c, 0.08);
    for a in [-4.2, -3.0, 3.0, 4.2] {
        for s in [-1.05, 0.81] {
            bx(p, [x + s, x + s + 0.24], [z + a - 0.4, z + a + 0.4], [0.0, 0.62], TYRE);
        }
    }
    bx(p, [x - 1.1, x + 1.1], [z - 5.0, z + 5.0], [0.62, 0.9], [52.0, 48.0, 44.0]);
    p.stands([x - 1.4, z - 5.2], [x + 1.4, z + 5.2], [GROUND + 0.9, GROUND + 1.1], Solid::Floor, [108.0, 86.0, 62.0]);
    for s in [-1.4, 1.32] {
        for (a, b) in [(-5.2, -1.1), (1.1, 5.2)] {
            bx(p, [x + s, x + s + 0.08], [z + a, z + b], [1.1, 3.4], c);
            for k in 0..4 {
                let r = a + 0.4 + k as f32 * 1.05;
                bx(p, [x + s - 0.03, x + s + 0.11], [z + r, z + r + 0.08], [1.1, 3.4], c.map(|v| v * 0.72));
            }
        }
        // The door, slid aside, and its rail.
        let out = if s < 0.0 { s - 0.1 } else { s + 0.1 };
        bx(p, [x + out, x + out + 0.06], [z + 1.2, z + 3.4], [1.1, 3.2], c.map(|v| v * 0.86));
        bx(p, [x + s, x + s + 0.08], [z - 1.1, z + 1.1], [3.2, 3.4], c.map(|v| v * 0.72));
    }
    for a in [-5.2, 5.12] {
        bx(p, [x - 1.32, x + 1.32], [z + a, z + a + 0.08], [1.1, 3.4], c.map(|v| v * 0.9));
    }
    bx(p, [x - 1.45, x + 1.45], [z - 5.25, z + 5.25], [3.4, 3.55], [84.0, 80.0, 74.0]);
    bx(p, [x - 0.9, x + 0.9], [z - 5.15, z + 5.15], [3.55, 3.7], [74.0, 72.0, 68.0]);
}

/// Sandbags in two courses with the joints staggered, in an arc of straight pieces.
fn sandbags(p: &mut Plan, dice: &mut Rng, from: [f32; 2], axis: usize, long: f32, high: u32) {
    for course in 0..high {
        let mut a = if course % 2 == 0 { 0.0 } else { 0.3 };
        while a < long - 0.3 {
            let w = 0.62f32.min(long - a);
            let (mut lo, mut hi) = ([from[0] - 0.28, from[1] - 0.28], [from[0] + 0.28, from[1] + 0.28]);
            (lo[axis], hi[axis]) = (from[axis] + a, from[axis] + a + w - 0.03);
            let y = course as f32 * 0.22;
            bx(p, [lo[0], hi[0]], [lo[1], hi[1]], [y, y + 0.22], shade(dice, SACK, 0.14));
            a += 0.62;
        }
    }
}

/// A block of concrete as stands before gates, with its lifting loop.
fn block(p: &mut Plan, dice: &mut Rng, at: [f32; 2], axis: usize) {
    let (a, b) = if axis == 0 { (0.9, 0.32) } else { (0.32, 0.9) };
    let c = shade(dice, maps::CONCRETE, 0.15);
    bx(p, [at[0] - a, at[0] + a], [at[1] - b, at[1] + b], [0.0, 0.35], c);
    bx(p, [at[0] - a * 0.88, at[0] + a * 0.88], [at[1] - b * 0.7, at[1] + b * 0.7], [0.35, 0.85], c);
    bx(p, [at[0] - 0.1, at[0] + 0.1], [at[1] - 0.05, at[1] + 0.05], [0.85, 0.94], RUST);
}

/// Crates and barrels and pallets, as they are left about.
fn clutter(p: &mut Plan, dice: &mut Rng, at: [f32; 2]) {
    match dice.below(5) {
        0 => {
            for k in 0..3 {
                p.things.push(Out::Barrel { c: [[60.0, 84.0, 110.0], [128.0, 62.0, 40.0], [88.0, 96.0, 70.0]][dice.below(3) as usize] }.stands([at[0] + 0.65 * k as f32, at[1] + dice.range_f32(-0.2, 0.2)], Some(GROUND), 0));
            }
        }
        1 => {
            for k in 0..4 {
                let y = 0.16 * k as f32;
                bx(p, [at[0], at[0] + 1.2], [at[1], at[1] + 0.8], [y + 0.1, y + 0.14], shade(dice, [146.0, 118.0, 82.0], 0.2));
                bx(p, [at[0] + 0.05, at[0] + 1.15], [at[1] + 0.35, at[1] + 0.45], [y, y + 0.1], [110.0, 88.0, 62.0]);
            }
        }
        2 => {
            for (dx, dz, h) in [(0.0, 0.0, 0.8), (0.95, 0.1, 0.6), (0.3, 0.0, 0.0)] {
                let c = shade(dice, OLIVE, 0.15);
                let y = if h == 0.0 { 0.8 } else { 0.0 };
                let h = if h == 0.0 { 0.55 } else { h };
                bx(p, [at[0] + dx, at[0] + dx + 0.85], [at[1] + dz, at[1] + dz + 0.6], [y, y + h], c);
                bx(p, [at[0] + dx - 0.02, at[0] + dx + 0.87], [at[1] + dz - 0.02, at[1] + dz + 0.62], [y + h * 0.7, y + h * 0.76], TYRE);
            }
        }
        3 => {
            // A stack of tyres.
            for k in 0..3 {
                let y = 0.22 * k as f32;
                bx(p, [at[0], at[0] + 0.8], [at[1], at[1] + 0.8], [y, y + 0.21], TYRE);
                bx(p, [at[0] + 0.2, at[0] + 0.6], [at[1] + 0.2, at[1] + 0.6], [y + 0.18, y + 0.215], [58.0, 58.0, 60.0]);
            }
        }
        _ => {
            // Sacks and planks.
            bx(p, [at[0], at[0] + 0.9], [at[1], at[1] + 0.5], [0.0, 0.28], shade(dice, SACK, 0.1));
            bx(p, [at[0] + 0.15, at[0] + 0.75], [at[1] + 0.05, at[1] + 0.45], [0.28, 0.5], shade(dice, SACK, 0.1));
            for k in 0..3 {
                bx(p, [at[0] - 0.4, at[0] + 1.9], [at[1] + 0.7 + 0.2 * k as f32, at[1] + 0.85 + 0.2 * k as f32], [0.0, 0.05 + 0.03 * k as f32], shade(dice, [132.0, 106.0, 74.0], 0.2));
            }
        }
    }
}

/// A guard tower: four legs with braces, a cabin floor reached by a flight, half walls to shoot over, and a roof. `way`: towards which side the stairs go down.
fn tower(p: &mut Plan, at: [f32; 2], way: f32) {
    let [x, z] = at;
    let wood = [102.0, 86.0, 66.0];
    for (a, b) in [(-1.5, -1.5), (1.3, -1.5), (-1.5, 1.3), (1.3, 1.3)] {
        bx(p, [x + a, x + a + 0.2], [z + b, z + b + 0.2], [0.0, STOREY + 2.3], wood);
    }
    p.stands([x - 1.6, z - 1.6], [x + 1.6, z + 1.6], [ABOVE - 0.14, ABOVE], Solid::Floor, [116.0, 96.0, 72.0]);
    // Boards to the waist, but for where the stairs come up.
    for (a, b) in [([-1.6, -1.6], [-1.5, 1.6]), ([1.5, -1.6], [1.6, 1.6])] {
        bx(p, [x + a[0], x + b[0]], [z + a[1], z + b[1]], [STOREY, STOREY + 1.05], [108.0, 92.0, 70.0]);
    }
    let back = z - 1.6 * way;
    bx(p, [x - 1.5, x + 1.5], [back - 0.05, back + 0.05], [STOREY, STOREY + 1.05], [108.0, 92.0, 70.0]);
    bx(p, [x - 1.9, x + 1.9], [z - 1.9, z + 1.9], [STOREY + 2.3, STOREY + 2.42], [74.0, 68.0, 62.0]);
    bx(p, [x - 1.2, x + 1.2], [z - 1.2, z + 1.2], [STOREY + 2.42, STOREY + 2.62], [84.0, 78.0, 70.0]);
    // A search lamp on the rail, and braces.
    bx(p, [x - 0.2, x + 0.2], [back - 0.22 * way - 0.18, back - 0.22 * way + 0.18], [STOREY + 1.05, STOREY + 1.4], [70.0, 74.0, 70.0]);
    for y in [1.2, 2.2] {
        bx(p, [x - 1.4, x + 1.4], [z - 1.45, z - 1.37], [y, y + 0.09], wood);
        bx(p, [x - 1.45, x - 1.37], [z - 1.4, z + 1.4], [y + 0.3, y + 0.39], wood);
        bx(p, [x + 1.37, x + 1.45], [z - 1.4, z + 1.4], [y + 0.3, y + 0.39], wood);
    }
    let head = z + 1.6 * way;
    // A flat stone before the lowest step: without it the first stride would be two steps high.
    let foot = head + RUN * way;
    p.stands([x - 0.65, foot.min(foot + 0.9 * way)], [x + 0.65, foot.max(foot + 0.9 * way)], [GROUND - 0.1, GROUND + 0.12], Solid::Floor, maps::CONCRETE);
    p.flight([x, head + RUN * way], 1, -way, 0.65, GROUND, Some([112.0, 94.0, 70.0]));
    p.rail([x - 0.72, head + RUN * way], [x - 0.72, head], GROUND);
    p.floors.push(([x, ABOVE, z], Use::Passage));
}

/// A chimney of brick with its white and red bands near the top.
fn chimney(p: &mut Plan, x: f32, z: f32, high: f32) {
    let mut y = 0.0;
    let mut k = 0;
    while y < high {
        let h = 2.4f32.min(high - y);
        let r = 1.5 - 0.55 * y / high;
        let c = if y > high - 7.5 { [DIRTY_WHITE, RED][k % 2] } else { BRICK.map(|v| v * (0.92 + 0.08 * (k % 3) as f32)) };
        bx(p, [x - r, x + r], [z - r * 0.62, z + r * 0.62], [y, y + h], c);
        bx(p, [x - r * 0.62, x + r * 0.62], [z - r, z + r], [y, y + h], c);
        y += h;
        k += 1;
    }
    bx(p, [x - 1.15, x + 1.15], [z - 1.15, z + 1.15], [high, high + 0.25], [62.0, 58.0, 54.0]);
}

/// A lattice pylon behind the fence, and the height its wires hang from.
fn pylon(p: &mut Plan, x: f32, z: f32) {
    let c = [86.0, 90.0, 92.0];
    for k in 0..6 {
        let y = k as f32 * 4.0;
        let r = 2.6 - 0.34 * k as f32;
        for (a, b) in [(-r, -r), (r - 0.18, -r), (-r, r - 0.18), (r - 0.18, r - 0.18)] {
            bx(p, [x + a, x + a + 0.18], [z + b, z + b + 0.18], [y, y + 4.0], c);
        }
        bx(p, [x - r, x + r], [z - r, z - r + 0.1], [y + 3.8, y + 3.92], c);
        bx(p, [x - r, x + r], [z + r - 0.1, z + r], [y + 3.8, y + 3.92], c);
        bx(p, [x - r, x - r + 0.1], [z - r, z + r], [y + 1.9, y + 2.02], c);
        bx(p, [x + r - 0.1, x + r], [z - r, z + r], [y + 1.9, y + 2.02], c);
    }
    for y in [19.5, 23.0] {
        bx(p, [x - 3.4, x + 3.4], [z - 0.1, z + 0.1], [y, y + 0.18], c);
    }
}

/// Pipes on supports from one place to another along an axis, and where they cross a road they climb over it.
fn pipes(p: &mut Plan, from: [f32; 2], axis: usize, long: f32, roads: &[[f32; 2]]) {
    let (k, o) = (axis, 1 - axis);
    let place = |a: f32| from[k] + a;
    let part = |p: &mut Plan, a: f32, b: f32, y: f32, off: f32, r: f32, c: C| {
        let (mut lo, mut hi) = ([from[o] + off - r; 2], [from[o] + off + r; 2]);
        (lo[k], hi[k]) = (place(a), place(b));
        bx(p, [lo[0], hi[0]], [lo[1], hi[1]], [y - r, y + r], c);
    };
    let (silver, wrapped) = ([132.0, 132.0, 126.0], [146.0, 124.0, 78.0]);
    let mut a = 0.0;
    while a < long - 0.5 {
        let over = roads.iter().find(|r| a + 0.5 > r[0] && a < r[1]);
        let end = over.map_or_else(|| roads.iter().map(|r| r[0]).filter(|s| *s > a).fold(long, f32::min), |r| r[1]);
        let y = if over.is_some() { 4.6 } else { 2.9 };
        part(p, a, end, y, -0.3, 0.17, silver);
        part(p, a, end, y, 0.3, 0.14, wrapped);
        if over.is_some() {
            for e in [a, end] {
                for off in [-0.3, 0.3] {
                    let (mut lo, mut hi) = ([from[o] + off - 0.15; 2], [from[o] + off + 0.15; 2]);
                    (lo[k], hi[k]) = (place(e) - 0.15, place(e) + 0.15);
                    bx(p, [lo[0], hi[0]], [lo[1], hi[1]], [2.75, 4.77], silver.map(|v| v * 0.85));
                }
            }
        } else {
            let mut s = a + 1.0;
            while s < end {
                for off in [-0.55, 0.45] {
                    part(p, s, s + 0.12, (y - 0.2) / 2.0, off + 0.05, 0.05, RUST);
                    let (mut lo, mut hi) = ([from[o] + off; 2], [from[o] + off + 0.1; 2]);
                    (lo[k], hi[k]) = (place(s), place(s) + 0.12);
                    bx(p, [lo[0], hi[0]], [lo[1], hi[1]], [0.0, y - 0.15], RUST);
                }
                part(p, s, s + 0.14, y - 0.22, 0.0, 0.07, RUST);
                s += 4.5;
            }
        }
        a = end;
    }
}

/// A window of a house: its glass as a pane of its own, frame, bars, a sill outside and a lintel. `side`: as the walls count them.
fn dresses_window(p: &mut Plan, home: &mut House, n: usize) {
    let o = home.openings[n];
    let side = ((o.out / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
    let (k, out) = (side % 2, if side < 2 { 1.0 } else { -1.0 });
    let (along, off, base) = (o.at[k * 2], o.at[(1 - k) * 2], o.at[1] - 1.6);
    let piece = |p: &mut Plan, a: [f32; 2], d: [f32; 2], y: [f32; 2], c: C| {
        let (mut lo, mut hi) = ([0.0; 2], [0.0; 2]);
        (lo[k], hi[k]) = (along + a[0], along + a[1]);
        (lo[1 - k], hi[1 - k]) = (off + (out * d[0]).min(out * d[1]), off + (out * d[0]).max(out * d[1]));
        p.stands(lo, hi, [base + y[0], base + y[1]], Solid::Wall, c);
    };
    // The sill and the lintel stand out of the wall, the frame sits in it.
    piece(p, [-1.0, 1.0], [0.1, 0.24], [0.9, 1.0], SILL);
    piece(p, [-1.0, 1.0], [0.1, 0.16], [2.2, 2.34], SILL);
    piece(p, [-0.04, 0.04], [-0.03, 0.06], [1.0, 2.2], FRAME);
    piece(p, [-0.9, 0.9], [-0.03, 0.05], [1.74, 1.82], FRAME);
    let (mut lo, mut hi) = ([off - 0.01; 2], [off + 0.01; 2]);
    (lo[k], hi[k]) = (along - 0.9, along + 0.9);
    home.openings[n].pane = Some(p.blocks.len() as u32);
    // One window in five has lost its glass but for a strip at the foot.
    let top = if (along * 7.0 + o.at[1] * 13.0 + off) as i32 % 5 == 0 { 1.08 } else { 2.2 };
    p.solid(lo, hi, [base + 1.0, base + top], Solid::Glass);
}

// ---------------------------------------------------------------- barracks

const LONG: f32 = 44.0;
const DEEP: f32 = 13.0;
/// The corridor runs between these.
const HALL_V: [f32; 2] = [5.3, 7.7];
/// The rooms on both sides of it: from and to along the house.
const BAYS: [[f32; 2]; 4] = [[5.0, 13.5], [13.5, 22.0], [22.0, 30.5], [30.5, 39.0]];

/// Where a barrack stands: `long` the axis along which it runs, `from` its low end on that axis, `front` the wall towards the yard and `dir` from it to the back.
#[derive(Clone, Copy)]
struct Frame {
    long: usize,
    from: f32,
    front: f32,
    dir: f32,
}

impl Frame {
    fn at(&self, u: f32, v: f32) -> [f32; 2] {
        let mut p = [0.0; 2];
        p[self.long] = self.from + u;
        p[1 - self.long] = self.front + self.dir * v;
        p
    }

    fn rect(&self, u: [f32; 2], v: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let (a, b) = (self.at(u[0], v[0]), self.at(u[1], v[1]));
        ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])])
    }

    /// The side of the house that is the front, the back, the end at u = 0 and the one at u = LONG, as walls count them.
    fn sides(&self) -> [usize; 4] {
        let front = match (self.long, self.dir > 0.0) { (0, true) => 2, (0, false) => 0, (_, true) => 3, (_, false) => 1 };
        let (low, high) = if self.long == 0 { (3, 1) } else { (2, 0) };
        [front, (front + 2) % 4, low, high]
    }

    fn put(&self, p: &mut Plan, u: [f32; 2], v: [f32; 2], y: [f32; 2], c: C) {
        let (lo, hi) = self.rect(u, v);
        p.stands(lo, hi, y, Solid::Wall, c);
    }

    /// A wall inside, along `u` (or across), at `at`, from one end to the other with gaps of 1.3 m at the given places: dark to the shoulder, limewashed above.
    fn partition(&self, p: &mut Plan, floor: f32, across: bool, at: f32, span: [f32; 2], gaps: &[f32]) {
        let mut cuts = vec![span[0]];
        let mut holes: Vec<f32> = gaps.to_vec();
        holes.sort_by(f32::total_cmp);
        for g in &holes {
            cuts.extend([g - 0.65, g + 0.65]);
        }
        cuts.push(span[1]);
        let wall = |p: &mut Plan, a: f32, b: f32, y: [f32; 2], c: C| {
            if b - a < 0.05 {
                return;
            }
            let (u, v) = if across { ([at - 0.08, at + 0.08], [a, b]) } else { ([a, b], [at - 0.08, at + 0.08]) };
            self.put(p, u, v, [floor + y[0], floor + y[1]], c);
        };
        for s in cuts.chunks(2) {
            wall(p, s[0], s[1], [0.0, 1.2], DADO);
            wall(p, s[0], s[1], [1.2, HIGH], WHITEWASH);
        }
        for g in &holes {
            wall(p, g - 0.65, g + 0.65, [2.2, HIGH], WHITEWASH);
        }
    }

    /// An iron bed against a wall: head at `u`, its length along v towards `way`.
    fn bed(&self, p: &mut Plan, floor: f32, u: f32, v: f32, way: f32, cover: C) {
        let span = |a: f32, b: f32| [v + way * a.min(b), v + way * a.max(b)];
        let ordered = |s: [f32; 2]| [s[0].min(s[1]), s[0].max(s[1])];
        let lay = |p: &mut Plan, du: f32, a: f32, b: f32, y: [f32; 2], c: C| self.put(p, [u - du, u + du], ordered(span(a, b)), [floor + y[0], floor + y[1]], c);
        lay(p, 0.46, 0.0, 0.08, [0.0, 0.95], [54.0, 56.0, 58.0]);
        lay(p, 0.46, 1.95, 2.02, [0.0, 0.62], [54.0, 56.0, 58.0]);
        lay(p, 0.44, 0.08, 1.95, [0.28, 0.46], [120.0, 116.0, 104.0]);
        lay(p, 0.45, 0.62, 1.96, [0.4, 0.5], cover);
        lay(p, 0.3, 0.12, 0.5, [0.46, 0.56], [190.0, 188.0, 180.0]);
    }
}

/// What a barrack's rooms are for, by storey: the ground floor has the offices and the washrooms, above them sleep the companies.
fn room_of(storey: u32, n: usize) -> Use {
    match (storey, n) {
        (0, 0) => Use::Office,
        (0, 1) => Use::Canteen,
        (0, 6) => Use::Stores,
        (0, 7) => Use::Workshop,
        (0, _) => Use::Office,
        (_, 3) => Use::FirstAid,
        (2, 6) => Use::Stores,
        (_, _) => Use::Lockers,
    }
}

/// Where the stairs from the bunkers come up in every barrack, in its own measure: along the house, and where they end, towards the back wall.
const CELLAR_U: f32 = 24.25;
const CELLAR_HEAD: f32 = 11.5;

/// A barrack of three storeys: a corridor from end to end, a stairwell at each end, four rooms on each side, and in one of the back rooms the head of the
/// stairs that come up from the bunkers.
fn barrack(p: &mut Plan, dice: &mut Rng, f: Frame) {
    let (lo, hi) = f.rect([0.0, LONG], [0.0, DEEP]);
    let [front, back, low, high] = f.sides();
    // Absolute places along a side: along the house, or across it.
    let along = |u: f32| f.from + u;
    let across = |v: f32| f.front + f.dir * v;
    let mut gaps: Vec<(u32, usize, Gap)> = Vec::new();
    for s in 0..3u32 {
        for (n, bay) in BAYS.into_iter().enumerate() {
            let mid = (bay[0] + bay[1]) / 2.0;
            for d in [-2.2, 2.2] {
                if !(s == 0 && n == 2) {
                    gaps.push((s, front, Gap::Window(along(mid + d))));
                }
                gaps.push((s, back, Gap::Window(along(mid + d))));
            }
        }
        for u in [2.5, LONG - 2.5] {
            gaps.push((s, front, Gap::Window(along(u))));
            if s > 0 {
                gaps.push((s, back, Gap::Window(along(u))));
            }
        }
        if s > 0 {
            gaps.push((s, low, Gap::Window(across(6.5))));
            gaps.push((s, high, Gap::Window(across(6.5))));
        }
    }
    // The way in from the yard, into the entrance hall; one at each end, and one at the back.
    gaps.push((0, front, Gap::Door(along((BAYS[2][0] + BAYS[2][1]) / 2.0))));
    gaps.push((0, low, Gap::Door(across(10.5))));
    gaps.push((0, high, Gap::Door(across(10.5))));
    gaps.push((0, back, Gap::Door(along(2.5))));
    gaps.push((0, back, Gap::Door(along(LONG - 2.5))));
    let mut home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 3, works: Works::Lit, gaps: &gaps });
    // The floors: holes over the flights, and on the ground floor where the cellar stairs come up.
    let stair = |u: [f32; 2]| f.rect(u, [4.0, 4.0 + RUN]);
    let (west, east) = (|lane: usize| [[0.25, 1.55], [1.75, 3.05]][lane], |lane: usize| [[LONG - 1.55, LONG - 0.25], [LONG - 3.05, LONG - 1.75]][lane]);
    let cellar = f.rect([CELLAR_U - 1.0, CELLAR_U + 1.0], [CELLAR_HEAD - RUN, CELLAR_HEAD]);
    p.slab(lo, hi, [GROUND - SLAB, GROUND], &[cellar]);
    p.slab(lo, hi, [ABOVE - SLAB, ABOVE], &[stair(west(0)), stair(east(0))]);
    p.slab(lo, hi, [THIRD - SLAB, THIRD], &[stair(west(1)), stair(east(1))]);
    for lanes in [west, east] {
        // Up in one lane, turn on the landing, on up in the other.
        let u0 = (lanes(0)[0] + lanes(0)[1]) / 2.0;
        let u1 = (lanes(1)[0] + lanes(1)[1]) / 2.0;
        p.flight(f.at(u0, 4.0), 1 - f.long, f.dir, 0.65, GROUND, None);
        p.flight(f.at(u1, 4.0 + RUN), 1 - f.long, -f.dir, 0.65, ABOVE, None);
    }
    let on = |u: f32, v: f32, y: f32| { let q = f.at(u, v); [q[0], y, q[1]] };
    home.stairs = Some((on(0.9, 3.4, GROUND), on(0.9, 4.0 + RUN + 0.6, ABOVE)));
    home.upper = Some((on(2.4, 4.0 + RUN + 0.6, ABOVE), on(2.4, 3.4, THIRD)));
    for n in 0..home.openings.len() {
        if home.openings[n].window {
            dresses_window(p, &mut home, n);
        }
    }
    // Lamps in the corridor, which is dim, as holes over one's head that let light down.
    p.roof(home);

    // Rooms of the whole storey first: by it the furniture is chosen.
    for (s, floor) in [GROUND, ABOVE, THIRD].into_iter().enumerate() {
        p.rooms.push((if s == 0 { Use::Office } else { Use::Lockers }, Area { lo, hi, y: floor }));
    }
    // Rails about the wells, on the sides one does not come from.
    let rail = |p: &mut Plan, a: [f32; 2], b: [f32; 2], y: f32| p.rail(f.at(a[0], a[1]), f.at(b[0], b[1]), y);
    for end in [false, true] {
        let m = |u: f32| if end { LONG - u } else { u };
        rail(p, [m(1.65), 4.0], [m(1.65), 4.0 + RUN], ABOVE);
        rail(p, [m(0.2), 4.0], [m(1.5), 4.0], ABOVE);
        rail(p, [m(3.15), 4.0], [m(3.15), 4.0 + RUN], THIRD);
        rail(p, [m(1.75), 4.0 + RUN], [m(3.05), 4.0 + RUN], THIRD);
        rail(p, [m(1.65), 4.0], [m(1.65), 4.0 + RUN], THIRD);
        // Mats on the landings, so that nothing is set down where one turns.
        for (v, y) in [([2.6, 4.0], GROUND), ([4.0 + RUN, 9.0], ABOVE), ([2.6, 4.0], THIRD)] {
            let u = [m(0.2), m(3.1)];
            let (lo, hi) = f.rect([u[0].min(u[1]), u[0].max(u[1])], v);
            p.stands(lo, hi, [y, y + 0.07], Solid::Floor, [62.0, 58.0, 54.0]);
        }
    }

    for (s, floor) in [GROUND, ABOVE, THIRD].into_iter().enumerate() {
        let s = s as u32;
        // The walls of the corridor, with a door to every room; the entrance hall is open to it in front.
        let doors: Vec<f32> = BAYS.iter().map(|b| (b[0] + b[1]) / 2.0 + if dice.below(2) == 0 { -1.8 } else { 1.8 }).collect();
        let mut doors = doors;
        let mut rear = doors.clone();
        if s == 0 {
            // Away from the well of the cellar stairs.
            rear[2] = (BAYS[2][0] + BAYS[2][1]) / 2.0 + 2.4;
        }
        if s == 0 {
            f.partition(p, floor, false, HALL_V[0], [5.0, BAYS[2][0]], &doors[..2]);
            f.partition(p, floor, false, HALL_V[0], [BAYS[2][1], 39.0], &doors[3..]);
        } else {
            f.partition(p, floor, false, HALL_V[0], [5.0, 39.0], &doors);
        }
        f.partition(p, floor, false, HALL_V[1], [5.0, 39.0], &rear);
        doors.truncate(4);
        // Between the rooms, and towards the stairwells, each with a way through into the next.
        for u in [BAYS[0][0], BAYS[0][1], BAYS[1][1], BAYS[2][1], BAYS[3][1]] {
            let ways: &[f32] = if u == 5.0 || u == 39.0 { &[] } else { &[1.6] };
            f.partition(p, floor, true, u, [0.1, HALL_V[0]], ways);
            let ways: &[f32] = if u == 5.0 || u == 39.0 { &[] } else { &[11.4] };
            f.partition(p, floor, true, u, [HALL_V[1], DEEP - 0.1], ways);
        }
        // What stands in the rooms.
        for (n, bay) in BAYS.into_iter().chain(BAYS).enumerate() {
            let rear = n >= 4;
            if s == 0 && n == 2 {
                // The entrance hall: a board of keys, a desk of the guard and benches.
                f.put(p, [bay[0] + 0.5, bay[0] + 2.4], [0.5, 1.2], [floor, floor + 0.46], TABLE.map(|v| v * 0.8));
                continue;
            }
            if s == 0 && n == 6 {
                continue;
            }
            let what = room_of(s, n);
            let (from, way) = if rear { (DEEP - 0.14, -1.0) } else { (0.14, 1.0) };
            let cover = shade(dice, BLANKETS[(s as usize + n) % 3], 0.08);
            match what {
                Use::Lockers => {
                    // Iron beds, head to the outer wall, between the windows.
                    for u in [bay[0] + 0.75, bay[0] + 4.25, bay[1] - 0.75] {
                        f.bed(p, floor, u, from + way * 0.02, way, cover);
                    }
                    f.put(p, [bay[0] + 2.2, bay[0] + 2.9], if rear { [DEEP - 0.65, DEEP - 0.14] } else { [0.14, 0.65] }, [floor, floor + 0.8], OLIVE_DARK);
                }
                Use::Office => {
                    let u = bay[0] + 2.0 + dice.range_f32(0.0, 2.0);
                    f.put(p, [u, u + 1.6], if rear { [10.2, 11.0] } else { [1.9, 2.7] }, [floor, floor + 0.76], TABLE);
                    f.put(p, [u + 3.0, u + 4.4], if rear { [9.6, 10.3] } else { [2.6, 3.3] }, [floor, floor + 0.76], TABLE);
                    f.put(p, [u + 0.5, u + 1.0], if rear { [9.5, 10.0] } else { [3.0, 3.5] }, [floor, floor + 0.46], [70.0, 74.0, 76.0]);
                }
                Use::Canteen => {
                    for v in [2.3, 4.0] {
                        let v = if rear { DEEP - v - 0.8 } else { v };
                        f.put(p, [bay[0] + 1.2, bay[0] + 5.0], [v, v + 0.8], [floor, floor + 0.76], TABLE);
                        f.put(p, [bay[0] + 1.2, bay[0] + 5.0], [v - 0.35, v - 0.1], [floor, floor + 0.44], [112.0, 92.0, 70.0]);
                    }
                }
                Use::FirstAid => {
                    // A washroom: a row of basins under mirrors, stalls, tiles.
                    let wall = if rear { DEEP - 0.62 } else { 0.14 };
                    for k in 0..5 {
                        let u = bay[0] + 0.8 + 1.1 * k as f32;
                        f.put(p, [u, u + 0.7], [wall, wall + 0.48], [floor + 0.72, floor + 0.88], DIRTY_WHITE);
                        f.put(p, [u + 0.28, u + 0.42], [wall + 0.2, wall + 0.28], [floor, floor + 0.72], [150.0, 150.0, 146.0]);
                    }
                    for k in 0..3 {
                        let u = bay[0] + 1.6 + 1.3 * k as f32;
                        let v = if rear { [8.6, 10.2] } else { [2.6, 4.2] };
                        f.put(p, [u, u + 0.06], v, [floor + 0.15, floor + 2.0], [140.0, 156.0, 150.0]);
                    }
                }
                _ => {
                    let v = if rear { [9.9, 10.5] } else { [2.5, 3.1] };
                    f.put(p, [bay[0] + 1.4, bay[0] + 4.4], v, [floor, floor + 2.0], RACK);
                }
            }
            if dice.below(5) < 2 {
                let q = f.at(bay[0] + 6.0, if rear { 9.2 } else { 3.9 });
                p.floors.push(([q[0], floor, q[1]], what));
            }
        }
        // The corridor: lockers along it, a fire stand, and what somebody dropped.
        let mut u = 6.0 + dice.range_f32(0.0, 3.0);
        while u < 37.0 {
            if !doors.iter().any(|d| (d - u - 0.6).abs() < 1.6) && !(s == 0 && u > 21.0 && u < 31.0) {
                f.put(p, [u, u + 1.2], [HALL_V[0] + 0.08, HALL_V[0] + 0.52], [floor, floor + 1.8], OLIVE.map(|v| v * 1.15));
                for k in 1..3 {
                    f.put(p, [u + 0.4 * k as f32 - 0.01, u + 0.4 * k as f32 + 0.01], [HALL_V[0] + 0.52, HALL_V[0] + 0.53], [floor + 0.1, floor + 1.75], TYRE);
                }
            }
            u += 5.5;
        }
        let q = f.at(dice.range_f32(10.0, 34.0), 6.5);
        p.floors.push(([q[0], floor, q[1]], Use::Passage));
        // What is to be searched stands against the outer walls between windows.
        for (n, bay) in BAYS.into_iter().chain(BAYS).enumerate() {
            let rear = n >= 4;
            if (n + s as usize * 3 + f.long) % 4 == 1 && !(s == 0 && (n == 2 || n == 6)) {
                let what = room_of(s, n);
                let q = f.at(bay[0] + 2.6, if rear { DEEP - 0.1 } else { 0.1 });
                let side = if rear { front } else { back };
                p.chest(what.furniture(), q, side, floor, what);
            }
        }
    }
    // The roof: a parapet, vents, a tank on legs and the head of a ladder.
    let top = GROUND + 3.0 * STOREY;
    for (u, v) in [([-0.1, LONG + 0.1], [-0.1, 0.2]), ([-0.1, LONG + 0.1], [DEEP - 0.2, DEEP + 0.1]), ([-0.1, 0.2], [0.2, DEEP - 0.2]), ([LONG - 0.2, LONG + 0.1], [0.2, DEEP - 0.2])] {
        let (lo, hi) = f.rect(u, v);
        p.stands(lo, hi, [top - 0.02, top + 0.55], Solid::Wall, [110.0, 100.0, 90.0]);
        p.stands([lo[0] - 0.05, lo[1] - 0.05], [hi[0] + 0.05, hi[1] + 0.05], [top + 0.55, top + 0.64], Solid::Wall, SILL);
    }
    for k in 0..4 {
        let u = 7.0 + 9.0 * k as f32 + dice.range_f32(-1.0, 1.0);
        f.put(p, [u, u + 0.9], [5.5, 6.4], [top, top + 0.9], BRICK);
        f.put(p, [u - 0.05, u + 0.95], [5.45, 6.45], [top + 0.9, top + 1.0], [70.0, 66.0, 60.0]);
    }
    let u = 18.0 + dice.range_f32(0.0, 14.0);
    for (du, dv) in [(0.0, 0.0), (2.4, 0.0), (0.0, 2.4), (2.4, 2.4)] {
        f.put(p, [u + du, u + du + 0.15], [2.0 + dv, 2.15 + dv], [top, top + 1.2], RUST);
    }
    f.put(p, [u - 0.1, u + 2.65], [1.9, 4.65], [top + 1.2, top + 2.6], [118.0, 104.0, 88.0]);
    // A dark plinth, and a band of concrete at each floor: they give the long front its measure.
    for (v, out) in [([-0.17, -0.1], true), ([DEEP + 0.1, DEEP + 0.17], false)] {
        let door = (BAYS[2][0] + BAYS[2][1]) / 2.0;
        let spans: &[[f32; 2]] = if out { &[[-0.1, door - 0.8], [door + 0.8, LONG + 0.1]] } else { &[[-0.1, 1.7], [3.3, LONG - 3.3], [LONG - 1.7, LONG + 0.1]] };
        for u in spans {
            f.put(p, *u, v, [GROUND, GROUND + 0.55], [96.0, 88.0, 80.0]);
        }
        for y in [ABOVE, THIRD] {
            f.put(p, [-0.15, LONG + 0.15], v, [y - 0.14, y + 0.02], SILL);
        }
    }
    // Tubes under the ceilings of the corridor, one in four still whole.
    for floor in [GROUND, ABOVE, THIRD] {
        for k in 0..4 {
            let u = 9.0 + 9.0 * k as f32;
            f.put(p, [u - 0.65, u + 0.65], [6.4, 6.6], [floor + HIGH - 0.08, floor + HIGH - 0.01], [70.0, 72.0, 70.0]);
            f.put(p, [u - 0.6, u + 0.6], [6.45, 6.55], [floor + HIGH - 0.11, floor + HIGH - 0.08], if k == 1 { [236.0, 232.0, 206.0] } else { [150.0, 150.0, 140.0] });
        }
    }
    // A canopy over the way in, on two posts, with a step.
    let mid = (BAYS[2][0] + BAYS[2][1]) / 2.0;
    f.put(p, [mid - 2.0, mid + 2.0], [-1.8, 0.0], [GROUND + 2.75, GROUND + 2.92], [92.0, 88.0, 80.0]);
    for u in [mid - 1.9, mid + 1.75] {
        f.put(p, [u, u + 0.15], [-1.7, -1.55], [GROUND, GROUND + 2.75], STEEL);
    }
    let (lo, hi) = f.rect([mid - 1.9, mid + 1.9], [-1.5, -0.1]);
    p.stands(lo, hi, [GROUND, GROUND + 0.12], Solid::Floor, maps::CONCRETE);
    // Drain pipes at the corners and between.
    for u in [0.4, 13.5, 30.5, LONG - 0.5] {
        f.put(p, [u, u + 0.12], [-0.24, -0.1], [GROUND, top], [92.0, 98.0, 100.0]);
        f.put(p, [u, u + 0.12], [DEEP + 0.1, DEEP + 0.24], [GROUND, top], [92.0, 98.0, 100.0]);
    }
}

// ---------------------------------------------------------------- the bunkers

/// A wall of a bunker inside it: concrete, with gaps of 1.4 m, and a stripe.
fn thick(p: &mut Plan, across: usize, at: f32, span: [f32; 2], gaps: &[f32]) {
    let mut from = span[0];
    let mut holes = gaps.to_vec();
    holes.sort_by(f32::total_cmp);
    let wall = |p: &mut Plan, a: f32, b: f32, y: [f32; 2], c: C| {
        if b - a < 0.05 {
            return;
        }
        let (mut lo, mut hi) = ([at - 0.15; 2], [at + 0.15; 2]);
        (lo[1 - across], hi[1 - across]) = (a, b);
        p.stands(lo, hi, [UNDER + y[0], UNDER + y[1]], Solid::Wall, c);
    };
    for g in holes.iter().copied().chain([f32::INFINITY]) {
        let end = (g - 0.7).min(span[1]);
        wall(p, from, end, [0.0, 1.0], [96.0, 98.0, 92.0]);
        wall(p, from, end, [1.0, 1.15], [150.0, 120.0, 60.0]);
        wall(p, from, end, [1.15, HIGH], [128.0, 126.0, 118.0]);
        if g.is_finite() {
            wall(p, g - 0.7, g + 0.7, [2.3, HIGH], [128.0, 126.0, 118.0]);
        }
        from = g + 0.7;
    }
}

/// A house of the bunkers, with a dim ceiling: its floor is the land.
/// `stair`: a flight up to the ground in it: its foot, the axis along which it climbs, and which way.
fn cave(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], gaps: &[(u32, usize, Gap)], lamps: &[[f32; 2]], stair: Option<([f32; 2], usize, f32)>) {
    let mut home = p.walls(&Room { lo, hi, floor: UNDER, storeys: 1, works: Works::Lit, gaps });
    // No slab for its floor: the land is as low. A slab there is drawn over the ground above where that ground is laid in pieces.
    if let Some((foot, axis, way)) = stair {
        p.flight(foot, axis, way, 1.0, UNDER, None);
    }
    // A few lamps: a little light falls where one stands.
    for l in lamps {
        home.openings.push(Opening { storey: 0, at: [l[0], UNDER + HIGH, l[1]], out: 0.0, window: true, pane: None });
    }
    p.solid([lo[0], lo[1]], [lo[0] + 0.3, hi[1]], [UNDER + HIGH - 0.15, UNDER + HIGH], Solid::Roof);
    p.houses.push(home);
}

const MAIN: [[f32; 2]; 2] = [[94.0, 114.0], [170.0, 150.0]];
/// The corridors from the bunker under the four barracks, and what comes of them: house by house.
const ARM_X: [f32; 2] = [130.0, 134.4];
const ARM_Z: [f32; 2] = [130.0, 134.0];

fn bunkers(p: &mut Plan, dice: &mut Rng, barracks: [Frame; 4]) {
    let [lo, hi] = MAIN;
    let (az, ax) = (amid((ARM_Z[0] + ARM_Z[1]) / 2.0), amid((ARM_X[0] + ARM_X[1]) / 2.0));
    let hole = |c: f32| Gap::Hole(c - 1.3, c + 1.3, 0.0, 2.6);
    // The arms first: south, north, west and east to the barracks, in each the stairs that come up in one of them.
    let arms = [
        ([ARM_X[0], 80.4], [ARM_X[1], lo[1] - 0.2], 0usize, hole(ax), [[ax, 98.0], [ax, 110.0]]),
        ([ARM_X[0], hi[1] + 0.2], [ARM_X[1], 184.6], 2, hole(ax), [[ax, 158.0], [ax, 170.0]]),
        ([74.4, ARM_Z[0]], [lo[0] - 0.2, ARM_Z[1]], 1, hole(az), [[80.0, az], [88.0, az]]),
        ([hi[0] + 0.2, ARM_Z[0]], [189.6, ARM_Z[1]], 3, hole(az), [[176.0, az], [184.0, az]]),
    ];
    for (f, (a, b, side, gap, lamps)) in barracks.into_iter().zip(arms) {
        cave(p, a, b, &[(0, side, gap)], &lamps, Some((f.at(CELLAR_U, CELLAR_HEAD - RUN), 1 - f.long, f.dir)));
    }
    // The strongroom, behind a locked door off the north wall.
    let door = 108.0;
    cave(p, [102.0, hi[1] + 0.2], [114.0, hi[1] + 8.2], &[(0, 2, Gap::Door(door))], &[[108.0, hi[1] + 4.0]], None);
    p.locks.push(([amid(door), UNDER, hi[1] + 0.2], STRONG_KEY));
    // The sally port: a tunnel to the south from the south-west corner, and its steel door.
    cave(p, [96.0, 100.0], [100.0, lo[1] - 0.2], &[(0, 0, hole(amid(98.0)))], &[[98.0, 106.0]], None);
    let gaps = [(0, 3, hole(az)), (0, 1, hole(az)), (0, 2, hole(ax)), (0, 0, hole(ax)), (0, 0, Gap::Hole(door - 0.9, door + 0.9, 0.0, 2.4)), (0, 2, hole(amid(98.0)))];
    let mut lamps = vec![];
    for x in [99.0, 108.0, 119.0, 125.0, 140.0, 152.0, 164.0] {
        lamps.extend([[x, 121.0], [x, az], [x, 142.0]]);
    }
    cave(p, lo, hi, &gaps, &lamps, None);
    p.rooms.push((Use::Passage, Area { lo: [lo[0], ARM_Z[0]], hi: [hi[0], ARM_Z[1]], y: UNDER }));
    for (what, a, b) in [
        (Use::Pumps, [94.0, 134.0], [116.0, 150.0]), (Use::Stores, [146.0, 134.0], [170.0, 150.0]), (Use::Office, [94.0, 114.0], [120.0, 130.0]), (Use::Lockers, [134.0, 114.0], [170.0, 130.0]),
        (Use::Strongroom, [102.0, 150.2], [114.0, 158.2]), (Use::Workshop, [116.0, 134.0], [130.0, 150.0]), (Use::Hall, [134.0, 134.0], [146.0, 150.0]), (Use::Stores, [120.0, 114.0], [130.0, 130.0]),
    ] {
        p.rooms.push((what, Area { lo: a, hi: b, y: UNDER }));
    }
    p.rooms.push((Use::Passage, Area { lo: [ARM_X[0], 80.4], hi: [ARM_X[1], MAIN[0][1]], y: UNDER }));

    // The walls of the rooms along the corridor, and between them.
    thick(p, 1, ARM_Z[0] - 0.15, [lo[0], ARM_X[0] - 0.15], &[102.0, 124.0]);
    thick(p, 1, ARM_Z[0] - 0.15, [ARM_X[1] + 0.15, hi[0]], &[140.0, 160.0]);
    thick(p, 1, ARM_Z[1] + 0.15, [lo[0], ARM_X[0] - 0.15], &[108.0, 122.0]);
    thick(p, 1, ARM_Z[1] + 0.15, [ARM_X[1] + 0.15, hi[0]], &[140.0, 156.0]);
    thick(p, 0, ARM_X[0] - 0.15, [lo[1], ARM_Z[0]], &[120.0]);
    thick(p, 0, ARM_X[1] + 0.15, [lo[1], ARM_Z[0]], &[124.0]);
    thick(p, 0, ARM_X[0] - 0.15, [ARM_Z[1], hi[1]], &[144.0]);
    thick(p, 0, ARM_X[1] + 0.15, [ARM_Z[1], hi[1]], &[138.0]);
    thick(p, 0, 116.0, [ARM_Z[1] + 0.3, hi[1]], &[146.0]);
    thick(p, 0, 120.0, [lo[1], ARM_Z[0] - 0.3], &[118.0]);
    thick(p, 0, 146.0, [ARM_Z[1] + 0.3, hi[1]], &[146.0]);

    // Pump room: tanks, pumps on bases, pipes under the ceiling.
    let g = |p: &mut Plan, x: [f32; 2], z: [f32; 2], y: [f32; 2], c: C| p.stands([x[0], z[0]], [x[1], z[1]], [UNDER + y[0], UNDER + y[1]], Solid::Wall, c);
    for k in 0..3 {
        let x = 97.0 + 5.5 * k as f32;
        g(p, [x, x + 2.4], [145.0, 148.6], [0.0, 2.2], PRESS[1]);
        g(p, [x + 0.2, x + 2.2], [145.2, 148.4], [2.2, 2.35], PRESS[1].map(|v| v * 0.8));
        g(p, [x + 0.3, x + 1.7], [138.6, 139.8], [0.0, 0.35], maps::CONCRETE);
        g(p, [x + 0.5, x + 1.5], [138.8, 139.6], [0.35, 0.95], PRESS[k]);
        g(p, [x + 1.0, x + 1.16], [139.6, 145.0], [0.9, 1.06], RUST);
        g(p, [x + 1.0, x + 1.16], [139.2, 145.0], [2.5, 2.66], [132.0, 132.0, 126.0]);
    }
    g(p, [94.3, 116.0], [141.9, 142.15], [2.6, 2.85], RUST);
    // The ammunition store: racks of boxes in rows.
    for z in [138.0, 141.4, 144.8] {
        for x in [148.5, 154.5, 161.0] {
            let w = 4.2;
            for y in [0.0, 0.7, 1.4] {
                g(p, [x, x + w], [z, z + 0.7], [y + 0.5, y + 0.56], RACK);
                for k in 0..5 {
                    if dice.below(6) > 0 {
                        let a = x + 0.15 + 0.8 * k as f32;
                        g(p, [a, a + 0.65], [z + 0.06, z + 0.62], [y + if y == 0.0 { 0.0 } else { -0.14 }, y + 0.38], shade(dice, OLIVE, 0.2));
                    }
                }
            }
            for a in [x, x + w - 0.08] {
                g(p, [a, a + 0.08], [z, z + 0.7], [0.0, 2.1], RACK.map(|v| v * 0.8));
            }
        }
    }
    // Command room: a map table, desks with sets, a board on the wall.
    g(p, [102.0, 106.0], [120.0, 122.6], [0.0, 0.82], [86.0, 70.0, 52.0]);
    g(p, [102.15, 105.85], [120.15, 122.45], [0.82, 0.84], [150.0, 158.0, 120.0]);
    for x in [96.0, 110.0, 114.0] {
        p.stands([x, 114.3], [x + 1.8, 115.1], [UNDER, UNDER + 0.76], Solid::Wall, TABLE);
        g(p, [x + 0.4, x + 1.2], [114.35, 114.75], [0.76, 1.15], [70.0, 76.0, 62.0]);
    }
    g(p, [94.15, 94.3], [117.0, 125.0], [0.9, 2.3], [62.0, 74.0, 66.0]);
    for z in [118.0, 120.4, 122.8] {
        g(p, [94.3, 94.34], [z, z + 1.6], [1.15 + 0.2 * (z % 2.0), 1.9], [150.0, 150.0, 128.0]);
    }
    // Sleeping shelter: bunks of two.
    for x in [143.0, 148.0, 153.0, 158.0, 163.0] {
        for (y, c) in [(0.3, BLANKETS[0]), (1.4, BLANKETS[1])] {
            g(p, [x, x + 0.9], [114.3, 116.3], [y, y + 0.14], c);
        }
        for a in [x - 0.04, x + 0.9] {
            g(p, [a, a + 0.05], [116.3, 116.36], [0.0, 1.9], [54.0, 56.0, 58.0]);
            g(p, [a, a + 0.05], [114.3, 114.36], [0.0, 1.9], [54.0, 56.0, 58.0]);
        }
    }
    // The shop below and the generator.
    g(p, [118.0, 121.0], [147.4, 148.8], [0.0, 1.6], [110.0, 104.0, 60.0]);
    g(p, [118.3, 120.6], [147.2, 147.4], [0.4, 1.4], TYRE);
    g(p, [124.5, 128.5], [148.7, 149.6], [0.0, 0.9], TABLE.map(|v| v * 0.9));
    // Pipes and cables along the corridor ceiling, and a pilaster now and then.
    g(p, [74.6, 189.4], [ARM_Z[0] + 0.15, ARM_Z[0] + 0.35], [2.5, 2.7], [132.0, 132.0, 126.0]);
    g(p, [74.6, 189.4], [ARM_Z[0] + 0.45, ARM_Z[0] + 0.55], [2.75, 2.85], TYRE);
    for x in [98.0, 112.0, 142.0, 154.0, 166.0] {
        g(p, [x, x + 0.5], [ARM_Z[0], ARM_Z[0] + 0.14], [0.0, HIGH], maps::CONCRETE);
        g(p, [x, x + 0.5], [ARM_Z[1] - 0.14, ARM_Z[1]], [0.0, HIGH], maps::CONCRETE);
        g(p, [x + 0.1, x + 0.4], [ARM_Z[1] - 0.22, ARM_Z[1] - 0.14], [2.0, 2.16], [236.0, 200.0, 120.0]);
    }
    for (x, z, what, side) in [(94.1, 137.0, Use::Pumps, 1usize), (169.9, 147.0, Use::Stores, 3), (150.0, 149.9, Use::Stores, 2), (165.0, 149.9, Use::Stores, 2), (99.0, 114.1, Use::Office, 0), (94.1, 127.0, Use::Office, 1), (169.9, 120.0, Use::Lockers, 3), (137.0, 114.1, Use::Lockers, 0), (122.0, 114.1, Use::Stores, 0), (112.0, 158.1, Use::Strongroom, 2), (104.0, 158.1, Use::Strongroom, 2), (102.1, 154.0, Use::Strongroom, 1), (113.9, 154.0, Use::Strongroom, 3), (127.0, 134.5, Use::Workshop, 0), (136.0, 149.9, Use::Hall, 2)] {
        p.chest(what.furniture(), [x, z], side, UNDER, what);
    }
    for (x, z, what) in [(100.0, 137.0, Use::Pumps), (158.0, 147.6, Use::Stores), (110.0, 126.0, Use::Office), (152.0, 122.0, Use::Lockers), (108.0, 154.0, Use::Strongroom), (ax, 104.0, Use::Passage), (ax, 166.0, Use::Passage)] {
        p.floors.push(([x, UNDER, z], what));
    }
}

// ---------------------------------------------------------------- the hill

const RADAR_X: [f32; 2] = [48.0, 72.0];
const RADAR_Z: [f32; 2] = [206.0, 230.0];

/// The radar on the hill: a platform of concrete that the slopes bury to the waist, stairs up to it out of the grass, a low house and a dome.
fn radar(p: &mut Plan, dice: &mut Rng) {
    let (x, z) = (RADAR_X, RADAR_Z);
    p.stands([x[0], z[0]], [x[1], z[1]], [GROUND - 1.0, CROWN], Solid::Floor, maps::CONCRETE);
    // Stairs from the foot of the hill: those low down lie in it.
    let steps = 22;
    for n in 0..steps {
        let y = CROWN - (steps - n) as f32 * (CROWN - GROUND) / steps as f32 + (CROWN - GROUND) / steps as f32;
        let a = z[0] - (steps - n) as f32 * TREAD;
        p.stands([55.0, a], [59.0, a + TREAD], [GROUND - 0.5, y], Solid::Floor, [140.0, 136.0, 126.0]);
        let b = x[1] + (steps - n - 1) as f32 * TREAD;
        p.stands([b, 214.0], [b + TREAD, 217.0], [GROUND - 0.5, y], Solid::Floor, [140.0, 136.0, 126.0]);
        if n % 3 == 0 {
            for sx in [54.9, 59.05] {
                p.stands([sx, a + 0.1], [sx + 0.05, a + 0.16], [y, y + 1.0], Solid::Wall, STEEL);
                p.stands([sx, a], [sx + 0.05, a + TREAD * 3.0], [y + 0.95, y + 1.0], Solid::Wall, [196.0, 160.0, 60.0]);
            }
        }
    }
    p.rail([x[0] + 0.1, z[0] + 0.1], [54.6, z[0] + 0.1], CROWN);
    p.rail([59.4, z[0] + 0.1], [x[1] - 0.1, z[0] + 0.1], CROWN);
    p.rail([x[0] + 0.1, z[1] - 0.1], [x[1] - 0.1, z[1] - 0.1], CROWN);
    p.rail([x[0] + 0.1, z[0] + 0.1], [x[0] + 0.1, z[1] - 0.1], CROWN);
    p.rail([x[1] - 0.1, z[0] + 0.1], [x[1] - 0.1, 213.6], CROWN);
    p.rail([x[1] - 0.1, 217.4], [x[1] - 0.1, z[1] - 0.1], CROWN);
    // The dome: a ring of concrete, then rings that draw in, each three boxes so that it is round from every side. A band and a hatch.
    let (cx, cz, r) = (55.0, 222.0, 5.4);
    for (a, b) in [(4.6, 4.6), (5.2, 3.0), (3.0, 5.2)] {
        p.stands([cx - a, cz - b], [cx + a, cz + b], [CROWN, CROWN + 1.6], Solid::Wall, [128.0, 124.0, 114.0]);
    }
    let n = 16;
    for k in 0..n {
        let (t0, t1) = (-0.35 + k as f32 * (1.92 / n as f32), -0.35 + (k + 1) as f32 * (1.92 / n as f32));
        let y = [CROWN + 1.6 + r * (t0.sin() + 0.343), CROWN + 1.6 + r * (t1.sin() + 0.343)];
        let w = r * ((t0 + t1) / 2.0).cos();
        let tone = if k % 4 == 3 { [150.0, 152.0, 148.0] } else { [188.0, 190.0, 184.0] };
        for (a, b) in [(0.92, 0.40), (0.40, 0.92), (0.78, 0.62), (0.62, 0.78), (0.99, 0.16), (0.16, 0.99)] {
            p.stands([cx - w * a, cz - w * b], [cx + w * a, cz + w * b], [y[0], y[1]], Solid::Wall, tone);
        }
    }
    let crest = CROWN + 1.6 + r * 1.34;
    p.stands([cx - 0.1, cz - 0.1], [cx + 0.1, cz + 0.1], [crest - 0.3, crest + 2.2], Solid::Wall, RUST);
    p.stands([cx - 0.18, cz - 0.18], [cx + 0.18, cz + 0.18], [crest + 2.2, crest + 2.5], Solid::Wall, RED);
    // The low house beside it: the room of the sets.
    let (lo, hi) = ([62.0, 209.0], [70.0, 225.0]);
    let gaps = [(0, 3, Gap::Door(213.0)), (0, 2, Gap::Window(66.0)), (0, 1, Gap::Window(212.0)), (0, 1, Gap::Window(222.0)), (0, 3, Gap::Window(220.0))];
    let mut home = p.walls(&Room { lo, hi, floor: CROWN, storeys: 1, works: Works::Lit, gaps: &gaps });
    for n in 0..home.openings.len() {
        if home.openings[n].window {
            dresses_window(p, &mut home, n);
        }
    }
    p.roof(home);
    p.rooms.push((Use::Office, Area { lo, hi, y: CROWN }));
    let top = CROWN + STOREY;
    p.stands([lo[0] - 0.4, lo[1] - 0.4], [hi[0] + 0.4, lo[1] + 0.1], [top, top + 0.25], Solid::Wall, SILL);
    p.stands([64.0, 216.0], [66.0, 219.0], [top, top + 0.8], Solid::Wall, [110.0, 112.0, 108.0]);
    // A mast with its arms, and a dish on a post.
    p.stands([68.4, 222.4], [68.6, 222.6], [top, top + 9.0], Solid::Wall, STEEL);
    for (y, w) in [(4.0, 1.4), (6.0, 1.1), (8.0, 0.8)] {
        p.stands([68.5 - w, 222.45], [68.5 + w, 222.55], [top + y, top + y + 0.1], Solid::Wall, STEEL);
    }
    for (x_, z_) in [(50.0, 208.5), (51.4, 208.5), (50.0, 210.2)] {
        p.stands([x_, z_], [x_ + 1.1, z_ + 1.2], [CROWN, CROWN + 0.9], Solid::Wall, shade(dice, OLIVE, 0.15));
    }
    for (q, what, side) in [([63.0, 224.9], Use::Office, 2usize), ([69.9, 217.0], Use::Office, 3), ([69.9, 209.9], Use::Stores, 3)] {
        p.chest(what.furniture(), q, side, CROWN, what);
    }
    p.floors.push(([52.0, CROWN, 214.0], Use::Office));
}

// ---------------------------------------------------------------- the rest

/// A house of one storey with its floor, windows dressed, and a roof with a lip.
fn hut(p: &mut Plan, dice: &mut Rng, lo: [f32; 2], hi: [f32; 2], works: Works, gaps: &[(u32, usize, Gap)], what: Use) {
    let mut home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 1, works, gaps });
    p.solid(lo, hi, [GROUND - SLAB, GROUND], Solid::Floor);
    for n in 0..home.openings.len() {
        if home.openings[n].window {
            dresses_window(p, &mut home, n);
        }
    }
    p.roof(home);
    p.rooms.push((what, Area { lo, hi, y: GROUND }));
    let top = GROUND + STOREY;
    let c = shade(dice, [96.0, 88.0, 78.0], 0.1);
    for (a, b) in [([lo[0] - 0.35, lo[1] - 0.35], [hi[0] + 0.35, lo[1] + 0.05]), ([lo[0] - 0.35, hi[1] - 0.05], [hi[0] + 0.35, hi[1] + 0.35]), ([lo[0] - 0.35, lo[1]], [lo[0] + 0.05, hi[1]]), ([hi[0] - 0.05, lo[1]], [hi[0] + 0.35, hi[1]])] {
        p.stands(a, b, [top - 0.02, top + 0.22], Solid::Wall, c);
    }
    for k in 0..1 + ((hi[0] - lo[0]) / 9.0) as u32 {
        let x = lo[0] + 2.0 + 8.0 * k as f32;
        p.stands([x, lo[1] + 1.5], [x + 0.6, lo[1] + 2.1], [top, top + 0.9], Solid::Wall, [110.0, 110.0, 106.0]);
    }
}

/// The garages: five bays open to the park, a lorry or a car in some, benches along the back.
fn garages(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = ([32.0, 30.0], [72.0, 42.0]);
    let mut gaps: Vec<(u32, usize, Gap)> = (0..5).map(|k| (0, 0, Gap::Hole(33.0 + 8.0 * k as f32, 39.0 + 8.0 * k as f32, 0.0, 2.85))).collect();
    gaps.push((0, 1, Gap::Door(36.0)));
    gaps.push((0, 3, Gap::Door(36.0)));
    for k in 0..5 {
        gaps.push((0, 2, Gap::Window(36.0 + 8.0 * k as f32)));
    }
    hut(p, dice, lo, hi, Works::Lit, &gaps, Use::Workshop);
    let full = dice.below(5);
    for k in 0..5 {
        let x = 36.0 + 8.0 * k as f32;
        if (k + full) % 5 < 2 {
            lorry(p, dice, [x, 37.5], 3);
        } else {
            bx(p, [x - 2.6, x - 0.6], [30.3, 31.2], [0.0, 0.86], TABLE);
            bx(p, [x - 2.4, x - 2.1], [30.35, 30.8], [0.86, 1.12], RUST);
            bx(p, [x + 0.6, x + 2.6], [30.3, 30.9], [0.0, 1.9], RACK);
            let z = 33.0 + dice.range_f32(0.0, 3.0);
            clutter(p, dice, [x - 1.6, z]);
            // An engine on its trestle.
            bx(p, [x + 1.0, x + 2.1], [36.0, 36.8], [0.5, 1.15], [88.0, 82.0, 74.0]);
            bx(p, [x + 1.15, x + 1.95], [36.15, 36.65], [0.0, 0.5], RUST);
        }
        // Number boards and doors hung back beside the bays.
        bx(p, [x - 3.6, x - 3.0], [42.12, 42.2], [0.0, 2.85], [92.0, 104.0, 88.0]);
        bx(p, [x - 0.4, x + 0.4], [42.1, 42.16], [2.9, 3.1], DIRTY_WHITE);
    }
    for (x, what) in [(39.0, Use::Workshop), (55.0, Use::Workshop), (68.0, Use::Stores)] {
        p.chest(what.furniture(), [x, 30.1], 0, GROUND, what);
        p.floors.push(([x + 1.5, GROUND, 38.0], what));
    }
}

/// Vehicles, fences and things of the park, each at its place: kept in one table so that they can be changed for better ones.
fn park(p: &mut Plan, dice: &mut Rng) {
    for (x, z, q) in [(40.0, 56.0, 1u32), (46.0, 56.5, 1), (52.0, 55.5, 1), (84.0, 58.0, 3)] {
        lorry(p, dice, [x, z], q);
    }
    tank(p, dice, [62.0, 58.0], 1);
    tank(p, dice, [69.5, 59.0], 1);
    carrier(p, [78.0, 70.0], 0);
    // The petrol pumps under their roof.
    for x in [30.0, 36.0] {
        bx(p, [x, x + 0.25], [68.0, 68.25], [0.0, 3.4], STEEL);
        bx(p, [x, x + 0.25], [73.75, 74.0], [0.0, 3.4], STEEL);
    }
    bx(p, [29.0, 37.5], [67.0, 75.0], [3.4, 3.65], [150.0, 140.0, 120.0]);
    bx(p, [29.0, 37.5], [66.9, 67.0], [3.3, 3.75], RED);
    bx(p, [31.0, 35.0], [70.0, 72.0], [0.0, 0.16], maps::CONCRETE);
    for x in [31.6, 33.8] {
        bx(p, [x, x + 0.5], [70.75, 71.25], [0.16, 1.45], RED);
        bx(p, [x + 0.04, x + 0.46], [70.72, 70.76], [1.0, 1.35], DIRTY_WHITE);
        bx(p, [x - 0.03, x + 0.53], [70.72, 71.28], [1.45, 1.55], TYRE);
    }
    // A tank of fuel on saddles.
    bx(p, [82.0, 88.0], [30.0, 32.4], [0.7, 2.7], [126.0, 128.0, 118.0]);
    bx(p, [82.3, 87.7], [30.3, 32.1], [2.7, 2.95], [126.0, 128.0, 118.0]);
    for x in [82.8, 86.6] {
        bx(p, [x, x + 0.5], [30.1, 32.3], [0.0, 0.7], RUST);
    }
    // Painted bays.
    for k in 0..8 {
        let x = 37.0 + 5.0 * k as f32 + if k > 3 { 2.0 } else { 0.0 };
        p.stands([x, 51.0], [x + 0.12, 61.0], [GROUND, GROUND + 0.012], Solid::Floor, [196.0, 192.0, 178.0]);
    }
    for k in 0..26 {
        let at = [[30.0, 47.0], [74.5, 31.0], [89.0, 47.0], [30.0, 62.0], [56.0, 70.0], [88.0, 72.0], [44.0, 70.0], [73.0, 46.0]][k % 8];
        let at = [at[0] + dice.range_f32(-1.0, 1.0) + (k / 8) as f32 * 1.6, at[1] + dice.range_f32(-1.0, 1.0)];
        clutter(p, dice, at);
    }
}

/// The railway: track with sleepers, a platform with steps at both ends and a ramp for loading, wagons, and a crane of steel.
fn siding(p: &mut Plan, dice: &mut Rng) {
    for x in [218.0, 227.0] {
        let mut z = 30.0;
        while z < 232.0 {
            bx(p, [x - 1.3, x + 1.3], [z, z + 0.28], [0.0, 0.07], shade(dice, [74.0, 60.0, 48.0], 0.18));
            z += 1.5;
        }
        for r in [-0.75, 0.68] {
            bx(p, [x + r, x + r + 0.07], [30.0, 232.0], [0.07, 0.16], [118.0, 92.0, 76.0]);
        }
        for z in [30.0, 231.4] {
            bx(p, [x - 1.0, x + 1.0], [z, z + 0.5], [0.16, 0.9], RUST);
            bx(p, [x - 1.0, x + 1.0], [z - 0.05, z + 0.55], [0.7, 0.86], RED);
        }
    }
    // The platform, level with the floors of the wagons.
    p.stands([208.0, 96.0], [216.4, 170.0], [GROUND, GROUND + 1.1], Solid::Floor, maps::CONCRETE);
    bx(p, [216.4, 216.5], [96.0, 170.0], [0.95, 1.1], [188.0, 160.0, 60.0]);
    for k in 0..4 {
        let h = 1.1 - 0.22 * (k + 1) as f32;
        let a = 0.4 * k as f32;
        p.stands([209.0, 170.0 + a], [212.0, 170.4 + a], [GROUND, GROUND + h], Solid::Floor, maps::CONCRETE);
    }
    // The loading ramp: shallow steps up from the south.
    for k in 0..9 {
        let h = 1.1 * (k + 1) as f32 / 10.0;
        let z = 87.0 + k as f32;
        p.stands([208.0, z], [216.4, z + 1.0], [GROUND, GROUND + h], Solid::Floor, [132.0, 128.0, 118.0]);
    }
    for z in [106.0, 119.0, 132.0, 150.0] {
        let z = z + dice.range_f32(-1.0, 1.0);
        wagon(p, dice, 218.0, z);
    }
    for z in [60.0, 72.0, 190.0, 202.0] {
        wagon(p, dice, 227.0, z);
    }
    // On the platform: crates, drums, a shed's worth of stores.
    for z in [100.0, 112.5, 126.0, 141.0, 160.0] {
        let y = GROUND + 1.1;
        let mut x = 209.0;
        for _ in 0..3 {
            let (w, d, h) = (dice.range_f32(0.8, 1.5), dice.range_f32(0.7, 1.3), dice.range_f32(0.6, 1.4));
            let c = BOXES[dice.below(3) as usize];
            let c = shade(dice, c, 0.12);
            p.stands([x, z], [x + w, z + d], [y, y + h], Solid::Wall, c);
            p.stands([x - 0.02, z - 0.02], [x + w + 0.02, z + d + 0.02], [y + h - 0.12, y + h - 0.04], Solid::Wall, [84.0, 66.0, 46.0]);
            x += w + 0.15;
        }
    }
    for (x, z) in [(209.0, 104.0), (213.0, 135.0), (209.5, 150.0), (214.0, 166.0)] {
        p.stands([x, z], [x + 0.9, z + 0.6], [GROUND + 1.1, GROUND + 1.55], Solid::Wall, OLIVE);
        p.floors.push(([x - 0.7, GROUND + 1.1, z + 1.4], Use::Stores));
    }
    // Lamps along the platform and a gantry crane over both tracks.
    for z in [100.0, 128.0, 156.0] {
        p.things.push(Out::Lamp { high: 7.0 }.stands([207.4, z], Some(GROUND), 0));
    }
    for x in [206.6, 231.4] {
        bx(p, [x, x + 0.4], [178.0, 178.4], [0.0, 7.0], [196.0, 160.0, 60.0]);
        bx(p, [x, x + 0.4], [182.0, 182.4], [0.0, 7.0], [196.0, 160.0, 60.0]);
        bx(p, [x - 0.1, x + 0.5], [178.0, 182.4], [0.0, 0.5], TYRE);
    }
    bx(p, [206.6, 231.8], [179.6, 180.8], [7.0, 7.7], [196.0, 160.0, 60.0]);
    bx(p, [220.0, 221.4], [179.4, 181.0], [6.4, 7.0], STEEL);
    bx(p, [220.65, 220.75], [180.15, 180.25], [2.6, 6.4], TYRE);
    bx(p, [219.9, 221.5], [179.6, 180.8], [1.6, 2.6], RUST);
    // Sleepers and rails in stacks, and the signal.
    for (x, z) in [(212.0, 44.0), (212.0, 200.0), (232.0, 120.0), (232.0, 150.0)] {
        for k in 0..4 {
            bx(p, [x, x + 2.6], [z + 0.05 * k as f32, z + 1.4], [0.22 * k as f32, 0.22 * k as f32 + 0.18], shade(dice, [80.0, 64.0, 50.0], 0.2));
        }
    }
    bx(p, [222.4, 222.55], [84.0, 84.15], [0.0, 5.0], STEEL);
    bx(p, [222.2, 222.75], [83.9, 84.1], [5.0, 5.9], TYRE);
    bx(p, [222.4, 222.55], [83.86, 83.9], [5.5, 5.7], RED);
}

/// The gate: a house for the guard, the barrier, blocks set so that a car has to weave, sandbags.
fn gate(p: &mut Plan, dice: &mut Rng) {
    let gaps = [(0, 1, Gap::Door(31.0)), (0, 0, Gap::Window(122.0)), (0, 1, Gap::Window(28.0)), (0, 2, Gap::Window(122.0)), (0, 3, Gap::Door(29.0))];
    hut(p, dice, [118.0, 26.0], [126.0, 34.0], Works::Lit, &gaps, Use::Office);
    p.chest(Chest::Cabinet, [119.0, 33.9], 2, GROUND, Use::Office);
    p.chest(Chest::Locker, [125.0, 26.1], 0, GROUND, Use::Office);
    // The barrier: post, weight, and the striped boom down over half the road.
    bx(p, [127.2, 127.6], [35.8, 36.2], [0.0, 1.15], [188.0, 160.0, 60.0]);
    bx(p, [126.7, 127.2], [35.85, 36.15], [0.75, 1.1], TYRE);
    for k in 0..9 {
        let x = 127.6 + 0.65 * k as f32;
        bx(p, [x, x + 0.65], [35.94, 36.06], [0.98, 1.1], [DIRTY_WHITE, RED][k % 2]);
    }
    bx(p, [136.4, 136.6], [35.9, 36.1], [0.0, 1.0], STEEL);
    for (x, z, a) in [(129.5, 44.0, 0), (134.0, 50.0, 0), (126.6, 41.0, 1), (137.4, 41.0, 1), (130.0, 56.0, 0)] {
        block(p, dice, [x, z], a);
    }
    sandbags(p, dice, [137.6, 30.0], 1, 4.0, 5);
    sandbags(p, dice, [137.6, 34.0], 0, 3.0, 5);
    sandbags(p, dice, [121.0, 38.0], 0, 4.5, 5);
    // The gate itself, two leaves of green steel with ribs, and its posts.
    for (a, b) in [(128.0, 131.95), (132.05, 136.0)] {
        bx(p, [a, b], [22.4, 22.52], [0.15, 2.7], GATE);
        for k in 0..6 {
            bx(p, [a + 0.6 * k as f32 + 0.2, a + 0.6 * k as f32 + 0.3], [22.52, 22.58], [0.15, 2.7], GATE.map(|v| v * 0.7));
        }
        bx(p, [a, b], [22.52, 22.6], [1.3, 1.45], GATE.map(|v| v * 0.7));
    }
    for x in [127.4, 136.0] {
        bx(p, [x, x + 0.6], [22.3, 22.9], [0.0, 3.4], maps::CONCRETE);
        bx(p, [x - 0.1, x + 0.7], [22.2, 23.0], [3.4, 3.6], SILL);
    }
    p.exits.push(Exit { area: Area { lo: [129.0, 23.0], hi: [135.0, 28.0], y: GROUND }, asks: None });
    for (a, b) in [([129.0, 27.9], [135.0, 28.1]), ([129.0, 23.0], [129.15, 28.0]), ([134.85, 23.0], [135.0, 28.0])] {
        p.stands(a, b, [GROUND, GROUND + 0.012], Solid::Floor, GATE);
    }
    for x in [117.0, 139.0] {
        p.things.push(Out::Lamp { high: 7.0 }.stands([x, 40.0], Some(GROUND), 0));
    }
}

/// The parade ground: lines, flag poles, the platform for the reviewers with steps, and benches under the spruces.
fn parade(p: &mut Plan, dice: &mut Rng) {
    let white = [188.0, 184.0, 170.0];
    let line = |p: &mut Plan, x: [f32; 2], z: [f32; 2]| p.stands([x[0], z[0]], [x[1], z[1]], [GROUND, GROUND + 0.012], Solid::Floor, white);
    for (x, z) in [([100.0, 164.0], [104.0, 104.15]), ([100.0, 164.0], [157.0, 157.15]), ([100.0, 100.15], [104.15, 157.0]), ([163.85, 164.0], [104.15, 157.0])] {
        line(p, x, z);
    }
    for k in 0..12 {
        let x = 104.0 + 5.0 * k as f32;
        line(p, [x, x + 1.6], [118.0, 118.12]);
        line(p, [x, x + 1.6], [140.0, 140.12]);
    }
    // The platform with its steps, rail and desk.
    p.stands([124.0, 159.0], [140.0, 163.0], [GROUND, GROUND + 1.0], Solid::Floor, maps::CONCRETE);
    for k in 0..3 {
        let h = 0.75 - 0.25 * k as f32;
        let a = 0.4 * k as f32;
        p.stands([140.0 + a, 159.5], [140.4 + a, 162.5], [GROUND, GROUND + h], Solid::Floor, maps::CONCRETE);
        p.stands([123.6 - a, 159.5], [124.0 - a, 162.5], [GROUND, GROUND + h], Solid::Floor, maps::CONCRETE);
    }
    p.rail([124.1, 162.9], [139.9, 162.9], GROUND + 1.0);
    bx(p, [131.4, 132.6], [159.4, 160.0], [1.0, 2.1], [112.0, 58.0, 46.0]);
    bx(p, [124.2, 139.8], [158.95, 159.0], [0.5, 0.9], RED.map(|v| v * 0.85));
    // Three flag poles on stepped bases, one with a torn flag, one leaning rope.
    for (k, x) in [126.0, 132.0, 138.0].into_iter().enumerate() {
        bx(p, [x - 0.5, x + 0.5], [154.0, 155.0], [0.0, 0.25], maps::CONCRETE);
        bx(p, [x - 0.3, x + 0.3], [154.2, 154.8], [0.25, 0.45], maps::CONCRETE);
        let high = if k == 1 { 12.0 } else { 10.0 };
        bx(p, [x - 0.06, x + 0.06], [154.44, 154.56], [0.45, high], [172.0, 172.0, 166.0]);
        bx(p, [x - 0.11, x + 0.11], [154.39, 154.61], [high, high + 0.22], [188.0, 158.0, 80.0]);
        if k != 2 {
            let c = if k == 1 { RED } else { [74.0, 92.0, 70.0] };
            bx(p, [x + 0.06, x + 1.9], [154.48, 154.52], [high - 1.3, high - 0.1], c);
            bx(p, [x + 1.9, x + 2.5], [154.48, 154.52], [high - 1.1, high - 0.6], c.map(|v| v * 0.85));
        }
    }
    // A memorial stone, and a gun left as a monument.
    bx(p, [108.0, 111.0], [160.0, 161.2], [0.0, 0.3], maps::CONCRETE);
    bx(p, [108.5, 110.5], [160.3, 160.9], [0.3, 2.4], [96.0, 92.0, 90.0]);
    bx(p, [152.0, 156.0], [159.5, 161.5], [0.0, 0.3], maps::CONCRETE);
    for z in [159.7, 161.0] {
        bx(p, [153.4, 154.2], [z, z + 0.35], [0.3, 1.1], TYRE);
    }
    bx(p, [153.0, 154.6], [160.0, 161.0], [0.7, 1.2], OLIVE);
    bx(p, [154.6, 157.4], [160.4, 160.6], [1.05, 1.25], OLIVE_DARK);
    // Cover on the open ground: what was left when they went.
    lorry(p, dice, [112.0, 112.0], 0);
    carrier(p, [150.0, 148.0], 2);
    for (x, z) in [(106.0, 128.0), (120.0, 146.0), (143.0, 112.0), (157.0, 126.0), (126.0, 124.0), (140.0, 136.0)] {
        if dice.below(2) == 0 {
            sandbags(p, dice, [x, z], 0, 3.6, 5);
            sandbags(p, dice, [x, z + 0.6], 1, 2.0, 5);
        } else {
            block(p, dice, [x, z], 0);
            block(p, dice, [x + 2.1, z + 0.5], 0);
            clutter(p, dice, [x + 0.3, z + 1.2]);
        }
    }
    // A tent of the last days, and stretched over it a net.
    for (x, z) in [(116.0, 134.0), (148.0, 118.0)] {
        let c = [92.0, 98.0, 70.0];
        for (a, b, h) in [(-2.0, -1.4, 1.5), (1.4, 2.0, 1.5)] {
            bx(p, [x - 2.5, x + 2.5], [z + a, z + b], [0.0, h], c);
        }
        bx(p, [x - 2.5, x - 2.2], [z - 1.4, z + 1.4], [0.0, 1.9], c);
        bx(p, [x - 2.6, x + 2.6], [z - 1.6, z + 1.6], [1.9, 2.1], c.map(|v| v * 0.9));
        bx(p, [x - 2.6, x + 2.6], [z - 0.8, z + 0.8], [2.1, 2.35], c.map(|v| v * 0.82));
        bx(p, [x - 1.6, x - 0.2], [z - 1.2, z - 0.4], [0.0, 0.7], TABLE);
        p.floors.push(([x + 1.0, GROUND, z], Use::Stores));
        p.chest(Chest::Crate, [x + 1.4, z - 1.35], 0, GROUND, Use::Stores);
    }
}

/// The ranges in the north-east: firing points behind sandbags, targets before a bank of earth, and a course of obstacles.
fn range(p: &mut Plan, dice: &mut Rng) {
    for k in 0..7 {
        let x = 160.0 + 6.0 * k as f32;
        sandbags(p, dice, [x - 1.0, 204.0], 0, 2.2, 3);
        bx(p, [x + 1.8, x + 1.9], [202.0, 206.0], [0.0, 1.5], [110.0, 92.0, 70.0]);
        // A target on its two posts.
        let z = 226.0 + dice.range_f32(-0.6, 0.6);
        for a in [-0.4, 0.34] {
            bx(p, [x + a, x + a + 0.06], [z, z + 0.06], [0.0, 1.2], [110.0, 92.0, 70.0]);
        }
        bx(p, [x - 0.5, x + 0.5], [z - 0.03, z], [0.9, 1.9], DIRTY_WHITE);
        bx(p, [x - 0.2, x + 0.2], [z - 0.05, z - 0.03], [1.2, 1.6], TYRE);
    }
    // A wall to climb, posts to weave, a crawl of pipe and a beam.
    for (x, z) in [(164.0, 214.0), (176.0, 217.0), (190.0, 213.0)] {
        bx(p, [x, x + 3.5], [z, z + 0.3], [0.0, 1.3], [116.0, 96.0, 72.0]);
        bx(p, [x, x + 3.5], [z - 0.05, z + 0.35], [1.3, 1.42], [94.0, 78.0, 58.0]);
    }
    for k in 0..8 {
        let x = 160.0 + 1.5 * k as f32;
        bx(p, [x, x + 0.2], [212.0 + (k % 2) as f32 * 1.2, 212.2 + (k % 2) as f32 * 1.2], [0.0, 1.1], RUST);
    }
    for x in [182.0, 186.0] {
        bx(p, [x, x + 1.4], [219.0, 221.6], [0.9, 1.15], maps::CONCRETE);
        bx(p, [x, x + 0.25], [219.0, 221.6], [0.0, 0.9], maps::CONCRETE);
        bx(p, [x + 1.15, x + 1.4], [219.0, 221.6], [0.0, 0.9], maps::CONCRETE);
    }
    bx(p, [194.0, 202.0], [218.0, 218.25], [0.7, 0.92], [110.0, 90.0, 68.0]);
    for x in [194.0, 197.8, 201.7] {
        bx(p, [x, x + 0.25], [218.0, 218.25], [0.0, 0.7], [90.0, 74.0, 56.0]);
    }
    p.floors.push(([170.0, GROUND, 209.0], Use::Hall));
}

/// The boiler house with its chimney, the coal beside it, and the pipes that go from it to the houses.
fn boilers(p: &mut Plan, dice: &mut Rng) {
    let gaps = [(0, 0, Gap::Door(176.0)), (0, 3, Gap::Door(48.0)), (0, 2, Gap::Window(174.0)), (0, 2, Gap::Window(184.0)), (0, 1, Gap::Window(52.0)), (0, 0, Gap::Window(186.0)), (0, 1, Gap::Door(44.0))];
    hut(p, dice, [170.0, 38.0], [192.0, 58.0], Works::Dim, &gaps, Use::Pumps);
    for k in 0..2 {
        let z = 41.0 + 7.5 * k as f32;
        bx(p, [180.0, 188.0], [z, z + 3.2], [0.3, 2.4], RUST.map(|v| v * 0.8));
        bx(p, [180.5, 187.5], [z + 0.5, z + 2.7], [2.4, 2.75], RUST.map(|v| v * 0.7));
        bx(p, [179.4, 180.0], [z + 0.7, z + 2.5], [0.4, 1.8], [54.0, 48.0, 44.0]);
        bx(p, [179.35, 179.4], [z + 1.2, z + 2.0], [0.6, 1.2], [220.0, 120.0, 50.0]);
        bx(p, [184.0, 184.5], [z + 1.4, z + 1.9], [2.75, HIGH], STEEL);
        for x in [181.0, 186.5] {
            bx(p, [x, x + 0.6], [z + 0.2, z + 3.0], [0.0, 0.3], maps::CONCRETE);
        }
    }
    for (q, side) in [([171.0, 57.9], 2usize), ([191.9, 55.0], 3), ([172.0, 38.1], 0)] {
        p.chest(Chest::Tools, q, side, GROUND, Use::Pumps);
    }
    p.floors.push(([175.0, GROUND, 48.0], Use::Pumps));
    chimney(p, 196.5, 45.0, 22.0);
    for k in 0..9 {
        let (x, z) = (196.0 + dice.range_f32(0.0, 5.0), 53.0 + dice.range_f32(0.0, 5.0));
        let w = 0.6 + 0.2 * (k % 3) as f32;
        bx(p, [x - w, x + w], [z - w, z + w], [0.0, 0.25 + 0.16 * (k % 4) as f32], [44.0, 42.0, 40.0]);
    }
    // North from the boiler house to the barracks, and west along the south of the yard.
    pipes(p, [174.0, 58.4], 1, 45.0, &[[6.6, 15.6]]);
    pipes(p, [92.0, 74.0], 0, 82.0, &[[34.0, 47.0]]);
    pipes(p, [70.0, 104.0], 1, 52.0, &[]);
    pipes(p, [193.5, 100.0], 1, 90.0, &[[27.0, 37.0]]);
}

/// The other houses: the mess, the staff house, stores, a sick bay, and sheds at the edges.
fn others(p: &mut Plan, dice: &mut Rng) {
    // The mess: long, with rows of tables.
    let gaps: Vec<(u32, usize, Gap)> = [Gap::Window(100.0), Gap::Window(105.0), Gap::Window(111.0), Gap::Window(116.0)].into_iter().flat_map(|w| [(0, 0, w), (0, 2, w)]).chain([(0, 0, Gap::Door(108.0)), (0, 1, Gap::Door(50.0)), (0, 3, Gap::Door(56.0))]).collect();
    hut(p, dice, [96.0, 44.0], [120.0, 62.0], Works::Lit, &gaps, Use::Canteen);
    for z in [47.0, 51.0, 55.0] {
        for x in [99.0, 110.5] {
            bx(p, [x, x + 6.0], [z, z + 0.9], [0.0, 0.76], TABLE);
            bx(p, [x, x + 6.0], [z - 0.45, z - 0.15], [0.0, 0.45], [112.0, 92.0, 70.0]);
            bx(p, [x, x + 6.0], [z + 1.05, z + 1.35], [0.0, 0.45], [112.0, 92.0, 70.0]);
        }
    }
    for (x, side) in [(98.0, 2usize), (118.0, 2), (99.0, 0), (117.0, 0)] {
        p.chest(Chest::Cabinet, [x, if side == 2 { 61.9 } else { 44.1 }], side, GROUND, Use::Canteen);
    }
    p.floors.push(([107.0, GROUND, 59.0], Use::Canteen));
    // The staff house.
    let gaps = [(0, 0, Gap::Door(156.0)), (0, 3, Gap::Door(52.0)), (0, 0, Gap::Window(150.0)), (0, 0, Gap::Window(163.0)), (0, 2, Gap::Window(151.0)), (0, 2, Gap::Window(161.0)), (0, 1, Gap::Door(50.0)), (0, 3, Gap::Window(58.0))];
    hut(p, dice, [146.0, 44.0], [168.0, 62.0], Works::Lit, &gaps, Use::Office);
    thick_ground(p, 157.0, [44.1, 61.9], &[50.0, 58.0]);
    for (x, z) in [(149.0, 48.0), (149.0, 56.0), (161.0, 47.0), (163.0, 55.0)] {
        bx(p, [x, x + 1.8], [z, z + 0.85], [0.0, 0.76], TABLE);
    }
    for (q, side) in [([147.0, 61.9], 2usize), ([167.9, 60.0], 3), ([153.0, 44.1], 0), ([167.9, 47.0], 3)] {
        p.chest(Chest::Cabinet, q, side, GROUND, Use::Office);
    }
    p.floors.push(([152.0, GROUND, 53.0], Use::Office));
    // A sick bay north of the parade, and two stores at the west and the north.
    for (lo, hi, what) in [([164.0, 172.0], [176.0, 184.0], Use::FirstAid), ([30.0, 98.0], [44.0, 112.0], Use::Stores), ([30.0, 130.0], [44.0, 150.0], Use::Stores), ([112.0, 206.0], [134.0, 216.0], Use::Workshop), ([178.0, 72.0], [188.0, 82.0], Use::Stores)] {
        let (cx, cz) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
        let gaps = [(0, 2, Gap::Door(cx)), (0, 1, Gap::Door(cz)), (0, 0, Gap::Window(cx - 3.0)), (0, 0, Gap::Window(cx + 3.0)), (0, 3, Gap::Window(cz))];
        hut(p, dice, lo, hi, if what == Use::Stores { Works::Dim } else { Works::Lit }, &gaps, what);
        for z in [lo[1] + 3.0, hi[1] - 4.0] {
            if what == Use::Stores {
                bx(p, [lo[0] + 1.8, lo[0] + 5.0], [z, z + 0.6], [0.0, 2.1], RACK);
                bx(p, [hi[0] - 5.0, hi[0] - 1.8], [z, z + 0.6], [0.0, 2.1], RACK);
            }
        }
        p.chest(what.furniture(), [lo[0] + 1.2, hi[1] - 0.1], 2, GROUND, what);
        p.chest(what.furniture(), [hi[0] - 1.2, hi[1] - 0.1], 2, GROUND, what);
        p.floors.push(([cx, GROUND, cz], what));
        clutter(p, dice, [hi[0] + 0.9, lo[1] + 1.0]);
        clutter(p, dice, [lo[0] - 1.9, hi[1] - 2.0]);
    }
}

/// A wall inside a hut, across it along z.
fn thick_ground(p: &mut Plan, x: f32, z: [f32; 2], gaps: &[f32]) {
    let mut from = z[0];
    for g in gaps.iter().copied().chain([f32::INFINITY]) {
        let end = (g - 0.65).min(z[1]);
        if end > from {
            bx(p, [x - 0.08, x + 0.08], [from, end], [0.0, 1.2], DADO);
            bx(p, [x - 0.08, x + 0.08], [from, end], [1.2, HIGH], WHITEWASH);
        }
        if g.is_finite() {
            bx(p, [x - 0.08, x + 0.08], [g - 0.65, g + 0.65], [2.2, HIGH], WHITEWASH);
        }
        from = g + 0.65;
    }
}

/// Along the roads: lamps with their wires; along the fence: panels of concrete; behind it: pylons and their lines.
fn lines(p: &mut Plan, dice: &mut Rng) {
    for x in [66.0, 196.0] {
        let mut z = 42.0;
        while z < 200.0 {
            p.things.push(Out::Lamp { high: 7.0 }.stands([x, z], Some(GROUND), if x < 100.0 { 0 } else { 2 }));
            p.things.push(Out::Wire { from: [0.0, 6.6, 0.0], to: [0.0, 6.6, if x < 100.0 { 30.0 } else { -30.0 }], sags: 0.7 }.stands([x, z], Some(GROUND), 0));
            z += 30.0;
        }
    }
    for (x, z) in [(10.0, 60.0), (10.0, 132.0), (10.0, 204.0), (254.0, 60.0), (254.0, 132.0), (254.0, 204.0)] {
        pylon(p, x, z);
    }
    for (x, z) in [(10.0, 60.0), (10.0, 132.0), (254.0, 60.0), (254.0, 132.0)] {
        for dx in [-3.2, 3.2] {
            p.things.push(Out::Wire { from: [0.0, 23.0, 0.0], to: [0.0, 23.0, 72.0], sags: 2.5 }.stands([x + dx, z], Some(GROUND), 0));
        }
    }
    // Pilasters and wire along the fence, seen from inside.
    let (a, b) = (EDGE + 0.3, SIZE - EDGE - 0.3);
    let mut s = EDGE + 2.0;
    while s < b - 1.0 {
        let c = shade(dice, [118.0, 114.0, 104.0], 0.12);
        bx(p, [s, s + 0.35], [a, a + 0.18], [0.0, 3.35], c);
        bx(p, [s, s + 0.35], [b - 0.18, b], [0.0, 3.35], c);
        bx(p, [a, a + 0.18], [s, s + 0.35], [0.0, 3.35], c);
        bx(p, [b - 0.18, b], [s, s + 0.35], [0.0, 3.35], c);
        s += 8.0;
    }
    for y in [3.15, 3.4] {
        bx(p, [a, b], [a, a + 0.03], [y, y + 0.03], TYRE);
        bx(p, [a, b], [b - 0.03, b], [y, y + 0.03], TYRE);
        bx(p, [a, a + 0.03], [a, b], [y, y + 0.03], TYRE);
        bx(p, [b - 0.03, b], [a, b], [y, y + 0.03], TYRE);
    }
}

/// What lies where: roads, yards and paths. The rest stays land.
fn ground(g: &mut Ground) {
    // The parade ground, with paving about it up to the doors of the barracks.
    g.slab([87.0, 177.0], [93.0, 172.0], PAVING);
    g.slab([96.0, 168.0], [100.0, 166.0], CONCRETE);
    // Over the bunkers no land.
    g.slab([MAIN[0][0] - 1.0, MAIN[1][0] + 1.0], [MAIN[0][1] - 1.0, MAIN[1][1] + 10.0], CONCRETE);
    g.slab([100.0, 164.0], [102.0, 160.0], CONCRETE);
    for (x, z) in [([78.0, 94.0], [128.0, 136.0]), ([170.0, 186.0], [128.0, 136.0]), ([128.0, 136.0], [82.0, 114.0]), ([128.0, 136.0], [150.0, 182.0]), ([94.0, 102.0], [99.0, 114.0])] {
        g.slab(x, z, PAVING);
    }
    // The ring road and the road from the gate.
    g.slab([60.0, 68.0], [66.0, 194.0], ASPHALT);
    g.slab([194.0, 201.0], [66.0, 194.0], ASPHALT);
    g.slab([60.0, 201.0], [64.0, 72.0], ASPHALT);
    g.slab([60.0, 201.0], [188.0, 194.0], ASPHALT);
    g.slab([128.0, 136.0], [22.0, 80.0], ASPHALT);
    g.slab([68.0, 74.0], [127.0, 133.0], ASPHALT);
    g.slab([190.0, 194.0], [127.0, 133.0], ASPHALT);
    // Gravel at the edges of the roads.
    for (x, z) in [([58.0, 60.0], [64.0, 194.0]), ([201.0, 203.0], [64.0, 194.0]), ([60.0, 128.0], [62.0, 64.0]), ([136.0, 201.0], [62.0, 64.0]), ([60.0, 201.0], [194.0, 196.0]), ([126.0, 128.0], [34.0, 62.0]), ([136.0, 138.0], [36.0, 62.0])] {
        g.slab(x, z, GRAVEL);
    }
    // The vehicle park, the boiler yard, the houses of the south and their fronts.
    g.slab([28.0, 92.0], [28.0, 78.0], CONCRETE);
    g.slab([92.0, 128.0], [40.0, 48.0], GRAVEL);
    g.slab([94.0, 128.0], [62.0, 64.0], PAVING);
    g.slab([136.0, 206.0], [34.0, 64.0], GRAVEL);
    g.slab([114.0, 128.0], [24.0, 38.0], CONCRETE);
    g.slab([136.0, 142.0], [26.0, 36.0], GRAVEL);
    // The siding with its ballast, and the way to it.
    g.slab([204.0, 234.0], [28.0, 234.0], GRAVEL);
    g.slab([201.0, 208.0], [84.0, 96.0], CONCRETE);
    g.slab([201.0, 204.0], [127.0, 133.0], CONCRETE);
    // The ranges.
    g.slab([156.0, 202.0], [198.0, 210.0], GRAVEL);
    g.slab([158.0, 202.0], [210.0, 224.0], SOIL);
    g.slab([176.0, 180.0], [194.0, 198.0], SOIL);
    // Trodden paths through the meadows.
    for (x, z) in [
        ([44.0, 60.0], [104.0, 106.0]), ([36.0, 38.0], [112.0, 130.0]), ([44.0, 60.0], [140.0, 142.0]), ([56.0, 58.0], [142.0, 188.0]), ([122.0, 124.0], [196.0, 206.0]),
        ([68.0, 104.0], [180.0, 182.0]), ([152.0, 164.0], [177.0, 179.0]), ([87.0, 90.0], [94.0, 128.0]), ([87.0, 128.0], [96.0, 98.0]), ([178.0, 194.0], [96.0, 98.0]),
        ([30.0, 60.0], [162.0, 164.0]), ([54.0, 60.0], [174.0, 176.0]), ([55.0, 59.0], [172.0, 190.0]), ([55.0, 59.0], [194.0, 196.0]), ([100.0, 112.0], [210.0, 212.0]),
    ] {
        g.slab(x, z, SOIL);
    }
    // Under the spruces needles and leaves, between the barracks and the fence of the park trodden earth.
    for (x, z) in [([22.0, 60.0], [80.0, 196.0]), ([100.0, 160.0], [196.0, 242.0]), ([206.0, 242.0], [22.0, 28.0]), ([22.0, 60.0], [22.0, 28.0]), ([68.0, 200.0], [196.0, 198.0]), ([138.0, 160.0], [72.0, 80.0])] {
        g.cover(x, z, Cover::Forest);
    }
    for (x, z) in [([68.0, 86.0], [80.0, 104.0]), ([180.0, 194.0], [160.0, 188.0]), ([96.0, 128.0], [64.0, 80.0])] {
        g.cover(x, z, Cover::Village);
    }
}

pub fn build(seed: u64) -> Plan {
    let mut dice = Rng::new(seed ^ 0x6761_7272_6973_6f6e);
    let mut p = Plan { size: SIZE, furnished: true, ..Plan::default() };
    let mut g = Ground::new();
    ground(&mut g);

    // The barracks: south, north, west, east; each with its front to the yard.
    let barracks = [
        Frame { long: 0, from: 108.0, front: 93.0, dir: -1.0 },
        Frame { long: 0, from: 108.0, front: 172.0, dir: 1.0 },
        Frame { long: 1, from: 108.0, front: 87.0, dir: -1.0 },
        Frame { long: 1, from: 108.0, front: 177.0, dir: 1.0 },
    ];
    // What lies lowest first.
    bunkers(&mut p, &mut dice, barracks);
    for f in barracks {
        let (lo, hi) = f.rect([0.0, LONG], [0.0, DEEP]);
        g.own(lo, hi);
        barrack(&mut p, &mut dice, f);
        // Rails about the well in the ground floor, but where one comes up.
        let rail = |p: &mut Plan, a: [f32; 2], b: [f32; 2]| p.rail(f.at(a[0], a[1]), f.at(b[0], b[1]), GROUND);
        for u in [CELLAR_U - 1.06, CELLAR_U + 1.06] {
            rail(&mut p, [u, CELLAR_HEAD - RUN], [u, CELLAR_HEAD]);
        }
        rail(&mut p, [CELLAR_U - 1.06, CELLAR_HEAD - RUN - 0.05], [CELLAR_U + 1.06, CELLAR_HEAD - RUN - 0.05]);
    }
    radar(&mut p, &mut dice);
    g.own([RADAR_X[0], RADAR_Z[0]], [RADAR_X[1], RADAR_Z[1]]);
    garages(&mut p, &mut dice);
    gate(&mut p, &mut dice);
    boilers(&mut p, &mut dice);
    others(&mut p, &mut dice);
    for (lo, hi) in [([32.0, 30.0], [72.0, 42.0]), ([118.0, 26.0], [126.0, 34.0]), ([170.0, 38.0], [192.0, 58.0]), ([96.0, 44.0], [120.0, 62.0]), ([146.0, 44.0], [168.0, 62.0]), ([164.0, 172.0], [176.0, 184.0]), ([30.0, 98.0], [44.0, 112.0]), ([30.0, 130.0], [44.0, 150.0]), ([112.0, 206.0], [134.0, 216.0]), ([178.0, 72.0], [188.0, 82.0])] {
        g.own(lo, hi);
    }

    // From here on all is loose.
    g.lay(&mut p);
    parade(&mut p, &mut dice);
    park(&mut p, &mut dice);
    siding(&mut p, &mut dice);
    range(&mut p, &mut dice);
    for (x, z, way) in [(30.0, 86.0, 1.0), (30.0, 186.0, -1.0), (108.0, 233.0, -1.0), (150.0, 234.0, -1.0), (238.0, 160.0, -1.0), (238.0, 40.0, 1.0), (142.0, 26.0, 1.0)] {
        tower(&mut p, [x, z], way);
    }
    lines(&mut p, &mut dice);
    // Along the walls of the meadows between the houses: what is thrown out, and blocks and sandbags for cover.
    for (x, z) in [(52.0, 90.0), (50.0, 120.0), (52.0, 154.0), (76.0, 172.0), (96.0, 178.0), (160.0, 196.0), (112.0, 198.0), (88.0, 86.0), (180.0, 90.0), (188.0, 172.0), (152.0, 72.0), (100.0, 72.0), (46.0, 84.0), (140.0, 196.0), (92.0, 166.0), (180.0, 166.0), (66.0, 220.0), (186.0, 106.0), (90.0, 110.0), (192.0, 150.0)] {
        match dice.below(4) {
            0 => {
                block(&mut p, &mut dice, [x, z], 0);
                block(&mut p, &mut dice, [x + 2.2, z], 0);
            }
            1 => {
                let axis = dice.below(2) as usize;
                sandbags(&mut p, &mut dice, [x, z], axis, 3.2, 5);
            }
            _ => {
                clutter(&mut p, &mut dice, [x, z]);
                clutter(&mut p, &mut dice, [x + 2.0, z + 1.2]);
            }
        }
    }

    // The bunker's own way out, and the siding's.
    p.exits.push(Exit { area: Area { lo: [96.4, 100.4], hi: [99.6, 104.0], y: UNDER }, asks: Some(EAST_KEY) });
    p.stands([96.6, 100.12], [99.4, 100.24], [UNDER, UNDER + 2.6], Solid::Wall, BARRED);
    for x in [97.0, 98.4] {
        p.stands([x, 100.24], [x + 0.2, 100.3], [UNDER, UNDER + 2.6], Solid::Wall, BARRED.map(|v| v * 0.6));
    }
    p.exits.push(Exit { area: Area { lo: [208.0, 196.0], hi: [214.0, 203.0], y: GROUND }, asks: Some(WEST_KEY) });
    for (a, b) in [([208.0, 195.9], [214.0, 196.1]), ([208.0, 202.9], [214.0, 203.1]), ([207.9, 196.0], [208.1, 203.0])] {
        p.stands(a, b, [GROUND, GROUND + 0.012], Solid::Floor, BARRED);
    }
    p.stands([213.6, 196.0], [213.8, 196.2], [GROUND, GROUND + 3.0], Solid::Wall, BARRED);
    p.stands([213.5, 195.9], [213.9, 196.3], [GROUND + 3.0, GROUND + 3.5], Solid::Wall, BARRED);

    // Rooms out of doors.
    for (what, lo, hi) in [(Use::Hall, [96.0, 100.0], [168.0, 166.0]), (Use::Gate, [118.0, 22.0], [142.0, 40.0]), (Use::Workshop, [28.0, 44.0], [92.0, 78.0]), (Use::Stores, [204.0, 80.0], [234.0, 180.0])] {
        p.rooms.push((what, Area { lo, hi, y: GROUND }));
    }
    p.starts = vec![[50.0, GROUND, 190.0], [120.0, GROUND, 191.0], [197.0, GROUND, 186.0], [210.0, GROUND, 220.0], [210.0, GROUND, 50.0], [63.0, GROUND, 130.0], [180.0, GROUND, 204.0]];
    let part = |lo: [f32; 2], hi: [f32; 2], y: f32| Area { lo, hi, y };
    p.parts = vec![
        part([96.0, 100.0], [168.0, 166.0], GROUND), part([28.0, 30.0], [94.0, 80.0], GROUND), part([204.0, 60.0], [234.0, 190.0], GROUND),
        part([60.0, 186.0], [140.0, 196.0], GROUND), part([108.0, 80.0], [152.0, 93.0], ABOVE), part([156.0, 198.0], [202.0, 224.0], GROUND), part([94.0, 114.0], [170.0, 150.0], UNDER),
    ];

    // The fence and the woods behind it.
    p.fences([EDGE, EDGE], [SIZE - EDGE, SIZE - EDGE], [GROUND, GROUND + 3.0], [116.0, 112.0, 102.0]);
    woods(&mut p, &mut dice);
    // The hill under the radar, banks behind the targets and beside the fence.
    let hill = |lo: [f32; 2], hi: [f32; 2], cover, rise| Meadow { lo, hi, cover, rise, open: [false, false] };
    p.meadows.push(hill([28.0, 196.0], [100.0, 240.0], Cover::Field, 5.0));
    p.meadows.push(hill([156.0, 228.0], [204.0, 240.0], Cover::Sand, 2.8));
    p.meadows.push(hill([24.0, 112.0], [29.0, 180.0], Cover::Field, 1.2));
    p.meadows.push(hill([96.0, 226.0], [150.0, 240.0], Cover::Forest, 1.8));
    plant(&mut p, &mut g, &mut dice);
    // A mat before everything that is searched, so that no furniture is set down there.
    for n in 0..p.chests.len() {
        let [x, y, z] = p.chests[n].before;
        p.stands([x - 0.4, z - 0.4], [x + 0.4, z + 0.4], [y - 0.01, y + 0.07], Solid::Floor, [74.0, 66.0, 56.0]);
    }
    if dice.below(2) == 0 {
        p.mirrors(0);
    }
    if dice.below(2) == 0 {
        p.mirrors(1);
    }
    loose_last(&mut p);
    p
}

/// The renderer counts the blocks of a house from one roof to the next, and they have to stand before all that is loose. The places above were laid out one by
/// one, each with its loose things, so at the end all painted blocks are put behind the unpainted ones, in the same order, and the panes are found again.
fn loose_last(p: &mut Plan) {
    let mut order: Vec<u32> = (0..p.blocks.len() as u32).collect();
    order.sort_by_key(|i| p.paint.contains_key(i));
    let mut now = vec![0u32; order.len()];
    for (new, old) in order.iter().enumerate() {
        now[*old as usize] = new as u32;
    }
    p.blocks = order.iter().map(|i| p.blocks[*i as usize]).collect();
    p.paint = p.paint.iter().map(|(i, c)| (now[*i as usize], *c)).collect();
    for o in p.houses.iter_mut().flat_map(|h| &mut h.openings) {
        o.pane = o.pane.map(|i| now[i as usize]);
    }
}

/// The woods behind the fence: as `Plan::woods_about`, but farther apart, for this land is wide and every tree is counted.
fn woods(p: &mut Plan, dice: &mut Rng) {
    use Kind::*;
    let (lo, hi) = (EDGE, SIZE - EDGE);
    for (a, b) in [([0.0, 0.0], [SIZE, lo]), ([0.0, hi], [SIZE, SIZE]), ([0.0, lo], [lo, hi]), ([hi, lo], [SIZE, hi])] {
        p.meadows.push(Meadow { lo: a, hi: b, cover: Cover::Forest, rise: 1.2, open: [true, true] });
        p.plants(dice, a.map(|v| v + 1.5), b.map(|v| v - 1.5), 4.6, &[Spruce, Spruce, Spruce, Spruce, Pine, Autumn], [10.0, 18.0]);
    }
}

/// Spruces between the houses and along the fence, birches and red trees in the open, dead ones on the hill; woods where the land is wide.
fn plant(p: &mut Plan, g: &mut Ground, dice: &mut Rng) {
    use Kind::*;
    let first = p.trees.len();
    let stands: Vec<([f32; 2], [f32; 2])> = p.blocks.iter().filter(|b| b.y[1] > GROUND + 0.4 && b.y[0] < GROUND + 3.0).map(|b| (b.lo, b.hi)).collect();
    for (lo, hi, apart, kinds, high) in [
        ([24.0, 80.0], [60.0, 174.0], 4.2, &[Spruce, Spruce, Spruce, Pine, Autumn][..], [8.0, 15.0]),
        ([66.0, 196.0], [156.0, 240.0], 4.6, &[Spruce, Spruce, Spruce, Birch, Dead][..], [7.0, 15.0]),
        ([68.0, 72.0], [196.0, 188.0], 7.0, &[Spruce, Spruce, Spruce, Birch, Autumn][..], [6.0, 13.0]),
        ([24.0, 24.0], [240.0, 240.0], 6.5, &[Spruce, Spruce, Spruce, Pine, Birch, Autumn][..], [6.0, 13.0]),
    ] {
        p.plants(dice, lo, hi, apart, kinds, high);
    }
    // On the hill: a few pines and dead trunks about the platform.
    for (x, z) in [(40.0, 200.0), (34.0, 214.0), (42.0, 232.0), (80.0, 232.0), (90.0, 218.0), (84.0, 202.0), (36.0, 226.0), (66.0, 236.0), (94.0, 210.0), (54.0, 237.0), (34.0, 202.0), (92.0, 230.0)] {
        p.trees.push(Tree { at: [x, z], kind: [Pine, Spruce, Dead][dice.below(3) as usize], high: dice.range_f32(6.0, 11.0) });
    }
    let on_hill = p.trees.len() - 12;
    let keep: Vec<bool> = p.trees.iter().enumerate().map(|(n, t)| {
        n < first || t.at[0] < EDGE || t.at[0] > SIZE - EDGE || t.at[1] < EDGE || t.at[1] > SIZE - EDGE || n >= on_hill
            || g.open(t.at, 1.6) && !stands.iter().any(|(lo, hi)| (0..2).all(|k| t.at[k] > lo[k] - 1.2 && t.at[k] < hi[k] + 1.2))
    }).collect();
    let mut n = 0;
    p.trees.retain(|_| {
        n += 1;
        keep[n - 1]
    });
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn walks(b: &mut Battle, to: [f32; 3]) {
        let stage = b.raid.as_ref().unwrap().stage.clone();
        let me = b.player();
        let mut way = stage.ways.way([me.x, me.y, me.z], to, &[]).unwrap_or_else(|| panic!("no way from {},{},{} to {to:?}", me.x, me.y, me.z));
        for _ in 0..8000 {
            let me = b.player();
            let here = [me.x, me.y, me.z];
            let Some(next) = stage.ways.next(&mut way, here) else { break };
            b.walk(0, (next[0] - here[0]).atan2(next[2] - here[2]), 3.0);
        }
        let me = b.player();
        assert!((me.x - to[0]).hypot(me.z - to[2]) < 1.5 && (me.y - to[1]).abs() < 0.2, "at {},{},{} and not {to:?}", me.x, me.y, me.z);
    }

    #[test]
    fn one_walks_from_the_yard_to_the_top_floor_down_to_the_bunkers_and_up_to_the_radar() {
        for seed in 0..3 {
            let mut b = Battle::new(seed, BattleConfig::raid_on(super::super::maps::Map::Garrison, 0.0));
            b.fighters.truncate(1);
            (0..b.doors.len()).for_each(|d| b.sets_door(d, 1.0));
            let stage = b.raid.as_ref().unwrap().stage.clone();
            let plan = &stage.plan;
            let find = |y: f32, what: Use| plan.rooms.iter().find(|r| r.0 == what && (r.1.y - y).abs() < 0.1).unwrap().1;
            let yard = find(GROUND, Use::Hall).middle();
            b.set_down(yard[0], yard[2], 0.0);
            b.fighters[0].y = GROUND;
            // The top storey of the first barrack, near the middle of its corridor.
            let barrack = find(THIRD, Use::Lockers).middle();
            walks(&mut b, barrack);
            walks(&mut b, find(UNDER, Use::Strongroom).middle());
            walks(&mut b, find(CROWN, Use::Office).middle());
        }
    }

    #[test]
    fn nothing_of_the_bunkers_lies_under_open_land_and_the_barracks_have_three_storeys() {
        for seed in 0..6 {
            let p = build(seed);
            let under: Vec<&House> = p.houses.iter().filter(|h| h.floor == UNDER).collect();
            assert!(under.len() >= 5);
            for m in &p.meadows {
                assert!(under.iter().all(|h| (0..2).any(|k| m.hi[k] <= h.lo[k] + 0.01 || m.lo[k] >= h.hi[k] - 0.01)), "seed {seed}: land {:?} {:?} over a bunker", m.lo, m.hi);
            }
            assert!(p.houses.iter().filter(|h| h.storeys == 3 && h.upper.is_some()).count() == 4);
            assert!(p.chests.len() >= 30 && p.chests.len() <= 90, "{}", p.chests.len());
            assert!(p.floors.len() >= 15, "{}", p.floors.len());
        }
    }
}
