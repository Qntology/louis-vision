//! What shuts off and holds back: concrete panel fences with wire on top, chain link, iron park fences, road barriers and blocks, crossed girders,
//! sandbags, gates and a lifting barrier with its booth. Measured as the other things out of doors: x along the fence, y up, z across.

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, Paint, V};
use super::outdoor_things::{beam, dim, glass, mix, slant, Hull, Sketch, RUST, SOOT};
use super::props::{metal, of, plain};

type C = [f32; 3];

const CONCRETE: C = [138.0, 134.0, 124.0];
const GALVANISED: C = [128.0, 132.0, 132.0];
const IRON: C = [38.0, 42.0, 40.0];

/// How a panel of a fence stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    Upright,
    /// Pushed out of plumb towards +z.
    Leaning,
    /// Flat on the ground towards +z.
    Fallen,
}

/// The line a wall of sandbags follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sandbags {
    Straight,
    /// A half ring open to -z.
    Curved,
    /// Straight, with a slot to fire through.
    Slot,
}

fn dice(seed: u32, what: u64) -> Rng {
    Rng::new(u64::from(seed).wrapping_mul(2_654_435_761) ^ what)
}

fn stone(c: C, seed: u32) -> Paint {
    Paint { c, c2: dim(c, 0.84), c3: c, kind: Kind::Rubber, seed }
}

/// A coil of razor wire along x about the height `y`: turns of wire with their barbs.
fn coil(b: &mut Sketch, long: f32, y: f32, z: f32, r: f32, seed: u32) {
    let mut d = dice(seed, 51);
    let wire = metal(mix(GALVANISED, RUST, if seed % 3 == 0 { 0.4 } else { 0.08 }));
    // Loop after loop, each leaning a little one way or the other, so that they are seen as loops and cross one another.
    let loops = (long / 0.3).round().max(1.0) as u32;
    let sides = 10u32;
    for n in 0..loops {
        let x = -long / 2.0 + long * (n as f32 + 0.5) / loops as f32;
        let lean: f32 = if n % 2 == 0 { 0.42 } else { -0.42 } + d.range_f32(-0.12, 0.12);
        let r = r * d.range_f32(0.9, 1.06);
        let at = |k: u32| -> V {
            let a = k as f32 * std::f32::consts::TAU / sides as f32;
            [x + r * a.cos() * lean.sin(), y + r * a.sin(), z + r * a.cos() * lean.cos()]
        };
        (0..sides).for_each(|k| b.tube(at(k), at(k + 1), 0.009, wire));
        // Barbs where the eye would find them.
        let p = at(d.below(sides));
        b.cube([p[0] - 0.035, p[1] - 0.008, p[2] - 0.022], [p[0] + 0.035, p[1] + 0.008 + d.range_f32(0.0, 0.02), p[2] + 0.022], wire);
    }
}

/// A coil of razor wire of `long` m lying on the ground.
pub(super) fn razor_coil(b: &mut Sketch, long: f32, seed: u32) {
    coil(b, long, 0.4, 0.0, 0.4, seed);
    for x in [-long / 2.0 + 0.1, 0.0, long / 2.0 - 0.1] {
        b.tube([x, 0.0, 0.0], [x, 0.84, 0.0], 0.02, metal(IRON));
    }
}

pub(super) fn razor_coil_hull(long: f32) -> Vec<Hull> {
    let half = long / 2.0;
    vec![([-half + 0.15, 0.05, -0.2], [half - 0.15, 0.68, 0.2], [96.0, 100.0, 100.0])]
}

/// One panel of a concrete fence with its post at -x: 2.5 m wide, 2.5 high, squares pressed out of it; with `wire` a coil on brackets over it.
pub(super) fn panel(b: &mut Sketch, stance: Stance, wire: bool, seed: u32) {
    let mut d = dice(seed, 52);
    let c = CONCRETE.map(|v| v * d.range_f32(0.86, 1.08));
    let paint = stone(dim(c, 0.84), seed);
    let raised = stone(dim(c, 1.16), seed + 1);
    let lean: f32 = match stance {
        Stance::Upright => 0.0,
        Stance::Leaning => d.range_f32(0.16, 0.34),
        Stance::Fallen => std::f32::consts::FRAC_PI_2,
    };
    let (sin, cos) = lean.sin_cos();
    // About its lower edge: u along, v up the panel, w out of its face; flat on the ground it lies on its face.
    let lift = if stance == Stance::Fallen { 0.11 } else { 0.0 };
    let at = |u: f32, v: f32, w: f32| -> V { [u, v * cos - w * sin + lift, v * sin + w * cos] };
    let ways = [[1.0, 0.0, 0.0], [0.0, cos, sin], [0.0, -sin, cos]];
    let part = |b: &mut Sketch, u: [f32; 2], v: [f32; 2], w: [f32; 2], paint: Paint| {
        b.leaning(at((u[0] + u[1]) / 2.0, (v[0] + v[1]) / 2.0, (w[0] + w[1]) / 2.0), [(u[1] - u[0]) / 2.0, (v[1] - v[0]) / 2.0, (w[1] - w[0]) / 2.0], ways, paint);
    };
    part(b, [-1.17, 1.24], [0.06, 2.46], [-0.05, 0.05], paint);
    // A coping along its head and a footing rib.
    part(b, [-1.18, 1.25], [2.36, 2.5], [-0.075, 0.075], raised);
    part(b, [-1.18, 1.25], [0.05, 0.22], [-0.07, 0.07], raised);
    // The squares, in rows, on both faces; each stands a finger out.
    for (row, v) in [0.32f32, 0.84, 1.36, 1.88].into_iter().enumerate() {
        for k in 0..4 {
            let u = -1.08 + k as f32 * 0.58;
            let lost = d.next_f32() < 0.04;
            let w = if lost { 0.056 } else { 0.095 };
            let paint = if lost { stone(dim(c, 0.74), seed + 2) } else { raised };
            part(b, [u, u + 0.46], [v, v + 0.4], [0.04, w], paint);
            if row % 2 == 0 || k % 2 == 0 {
                part(b, [u, u + 0.46], [v, v + 0.4], [-w, -0.04], paint);
            }
        }
    }
    if stance != Stance::Fallen {
        // The post it is set in.
        b.cube([-1.3, 0.0, -0.09], [-1.16, 2.56, 0.09], stone(dim(c, 0.9), seed + 3));
        b.cube([-1.36, 0.0, -0.22], [-1.12, 0.18, 0.22], stone(dim(c, 0.8), seed + 4));
    }
    if wire && stance == Stance::Upright {
        for x in [-1.22f32, 0.02, 1.18] {
            let iron = metal([62.0, 50.0, 42.0]);
            b.tube([x, 2.48, 0.0], [x, 2.76, 0.16], 0.018, iron);
            b.tube([x, 2.48, 0.0], [x, 2.76, -0.16], 0.018, iron);
        }
        coil(b, 2.5, 2.74, 0.0, 0.2, seed);
    }
    // Rubble at the foot of one that fell or leans.
    if stance != Stance::Upright {
        for _ in 0..4 {
            let (x, z, r) = (d.range_f32(-1.1, 1.1), d.range_f32(-0.25, 0.1), d.range_f32(0.05, 0.11));
            b.leaning([x, r * 0.7, z], [r, r * 0.7, r * 0.8], [[0.8, 0.0, 0.6], [0.0, 1.0, 0.0], [-0.6, 0.0, 0.8]], stone(c, seed + 5));
        }
    }
}

pub(super) fn panel_hull(stance: Stance) -> Vec<Hull> {
    let post = ([-1.29, 0.0, -0.08], [-1.17, 2.5, 0.08], CONCRETE);
    match stance {
        Stance::Upright => vec![([-1.17, 0.05, -0.045], [1.23, 2.45, 0.045], CONCRETE), post],
        // Out of plumb: only what is low is still where a box can say it.
        Stance::Leaning => vec![([-1.14, 0.08, 0.02], [1.2, 0.36, 0.06], CONCRETE), post],
        Stance::Fallen => Vec::new(),
    }
}

/// A field of chain link, 2.5 m, with its post at -x; with `gap` the wire is cut and bent back so that one can slip through.
pub(super) fn chain_link(b: &mut Sketch, gap: bool, seed: u32) {
    let mut d = dice(seed, 53);
    let post = metal(mix(GALVANISED, RUST, d.range_f32(0.0, 0.45)));
    let wire = metal(mix(GALVANISED, RUST, if seed % 4 == 0 { 0.35 } else { 0.05 }));
    b.tube([-1.25, 0.0, 0.0], [-1.25, 2.12, 0.0], 0.035, post);
    b.cube([-1.33, 0.0, -0.08], [-1.17, 0.06, 0.08], stone(CONCRETE, seed));
    b.tube([-1.25, 2.05, 0.0], [1.25, 2.05, 0.0], 0.022, post);
    let hole = |x: f32| gap && (-0.45..=0.45).contains(&x);
    // Upright wires, which are what the hull says, and the slants across them.
    for k in 1..9 {
        let x = -1.25 + k as f32 * 0.278;
        if !hole(x) {
            b.tube([x, 0.04, 0.0], [x, 2.03, 0.0], 0.016, wire);
        } else {
            b.tube([x, 1.55, 0.0], [x, 2.03, 0.0], 0.016, wire);
            b.tube([x, 1.55, 0.0], [x + d.range_f32(-0.1, 0.1), 1.25, d.range_f32(0.2, 0.4)], 0.016, wire);
        }
    }
    for way in [-1.0f32, 1.0] {
        for k in -3..9 {
            // The line y = way (x - x0) within the field.
            let x0 = -1.25 + k as f32 * 0.4 + if way < 0.0 { 0.7 } else { 0.0 };
            let (a, e) = if way > 0.0 { (x0.max(-1.25), (x0 + 2.0).min(1.25)) } else { ((x0 - 2.0).max(-1.25), x0.min(1.25)) };
            if e - a < 0.1 {
                continue;
            }
            let y = |x: f32| (way * (x - x0)).clamp(0.0, 2.0) + 0.03;
            if gap && a < 0.45 && e > -0.45 {
                for (a, e) in [(a, e.min(-0.45)), (a.max(0.45), e)] {
                    if e - a > 0.1 {
                        b.tube([a, y(a), 0.0], [e, y(e), 0.0], 0.011, wire);
                    }
                }
            } else {
                b.tube([a, y(a), 0.0], [e, y(e), 0.0], 0.011, wire);
            }
        }
    }
    // Three strands of barbed wire on arms that lean out.
    if seed % 2 == 0 {
        b.tube([-1.25, 2.1, 0.0], [-1.25, 2.42, 0.26], 0.022, post);
        for k in 1..4 {
            let t = k as f32 / 3.0;
            b.tube([-1.25, 2.1 + 0.3 * t, 0.25 * t], [1.25, 2.1 + 0.3 * t, 0.25 * t], 0.009, wire);
        }
    }
}

pub(super) fn chain_link_hull(gap: bool) -> Vec<Hull> {
    let mut all = vec![([-1.27, 0.0, -0.02], [-1.23, 2.05, 0.02], GALVANISED)];
    for k in 1..9 {
        let x = -1.25 + k as f32 * 0.278;
        if !(gap && (-0.45..=0.45).contains(&x)) {
            all.push(([x - 0.006, 0.05, -0.006], [x + 0.006, 2.0, 0.006], GALVANISED));
        }
    }
    all
}

/// A field of an iron park fence, 2.5 m, with its post at -x: bars with points between two rails.
pub(super) fn iron_fence(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 54);
    let iron = metal(if seed % 3 == 0 { [52.0, 70.0, 58.0] } else { IRON });
    b.cube([-1.31, 0.0, -0.06], [-1.19, 1.72, 0.06], iron);
    b.ball([-1.25, 1.8, 0.0], 0.085, iron);
    b.cube([-1.36, 0.0, -0.11], [-1.14, 0.12, 0.11], stone(CONCRETE, seed));
    for y in [0.24f32, 1.32] {
        b.cube([-1.2, y, -0.02], [1.25, y + 0.045, 0.02], iron);
    }
    let bent = if seed % 4 == 1 { d.below(14) as i32 + 1 } else { -1 };
    for k in 1..16 {
        let x = -1.25 + k as f32 * 0.156;
        let lean = if k == bent { 0.22 } else { 0.0 };
        b.tube([x, 0.1, 0.0], [x + lean * 0.3, 1.55, lean], 0.012, iron);
        b.limb([x + lean * 0.3, 1.55, lean], [x + lean * 0.33, 1.69, lean * 1.1], 0.027, 0.003, iron);
    }
}

pub(super) fn iron_fence_hull() -> Vec<Hull> {
    let mut all = vec![([-1.3, 0.0, -0.05], [-1.2, 1.7, 0.05], IRON), ([-1.18, 0.245, -0.015], [1.23, 0.28, 0.015], IRON)];
    for k in (1..16).step_by(2) {
        let x = -1.25 + k as f32 * 0.156;
        all.push(([x - 0.006, 0.28, -0.006], [x + 0.006, 1.3, 0.006], IRON));
    }
    all
}

/// A length of crash barrier of a road: 4 m of pressed rail on posts.
pub(super) fn guard_rail(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 55);
    let sheet = stone(mix(GALVANISED, RUST, d.range_f32(0.0, 0.3)), seed);
    let dent = if seed % 3 == 2 { d.range_f32(0.06, 0.18) } else { 0.0 };
    for x in [-1.9f32, 0.0, 1.9] {
        let back = if x == 0.0 { dent } else { 0.0 };
        b.cube([x - 0.03, 0.0, -0.13 - back], [x + 0.03, 0.74, -0.05 - back], metal([90.0, 90.0, 86.0]));
    }
    for (x0, x1, z0, z1) in [(-2.0f32, 0.0f32, 0.0, -dent), (0.0, 2.0, -dent, 0.0)] {
        for (y, out) in [(0.5f32, 0.0f32), (0.6, -0.032), (0.7, 0.0)] {
            beam(b, [x0, y, z0 + out], [x1, y, z1 + out], 0.012, 0.095, sheet);
        }
    }
    for x in [-1.9f32, 0.0, 1.9] {
        let back = if x == 0.0 { dent } else { 0.0 };
        b.cube([x - 0.025, 0.6, 0.0 - back], [x + 0.025, 0.66, 0.022 - back], glass([180.0, 130.0, 50.0]));
    }
}

pub(super) fn guard_rail_hull() -> Vec<Hull> {
    vec![([-1.95, 0.47, -0.04], [1.95, 0.72, -0.012], GALVANISED), ([-1.925, 0.0, -0.11], [-1.875, 0.47, -0.07], GALVANISED), ([1.875, 0.0, -0.11], [1.925, 0.47, -0.07], GALVANISED)]
}

/// A block of concrete that is set on a road: long with a broad foot, or a cube with `cube`.
pub(super) fn block(b: &mut Sketch, cube: bool, seed: u32) {
    let mut d = dice(seed, 56);
    let c = CONCRETE.map(|v| v * d.range_f32(0.88, 1.1));
    let paint = stone(c, seed);
    let iron = metal([70.0, 50.0, 40.0]);
    // Some are painted in bands.
    let banded = seed % 3 == 0;
    if cube {
        b.frustum([-0.6, 0.6], [-0.52, 0.52], [0.0, 0.9], [-0.6, 0.6], [-0.52, 0.52], paint);
        for x in [-0.25f32, 0.25] {
            b.tube([x, 0.88, -0.1], [x, 1.0, 0.0], 0.016, iron);
            b.tube([x, 1.0, 0.0], [x, 0.88, 0.1], 0.016, iron);
        }
    } else {
        b.cube([-1.0, 0.0, -0.3], [1.0, 0.14, 0.3], paint);
        b.frustum([-1.0, 1.0], [-1.0, 1.0], [0.14, 0.34], [-0.3, 0.3], [-0.14, 0.14], paint);
        b.frustum([-1.0, 1.0], [-0.99, 0.99], [0.34, 0.84], [-0.14, 0.14], [-0.09, 0.09], paint);
        for x in [-0.6f32, 0.6] {
            b.cube([x - 0.18, 0.0, -0.31], [x + 0.18, 0.08, 0.31], plain([36.0, 34.0, 30.0]));
        }
        b.tube([-0.5, 0.82, 0.0], [-0.4, 0.92, 0.0], 0.016, iron);
        b.tube([-0.4, 0.92, 0.0], [-0.3, 0.82, 0.0], 0.016, iron);
    }
    if banded {
        for k in 0..3 {
            let x = if cube { -0.33 + k as f32 * 0.33 } else { -0.66 + k as f32 * 0.66 };
            let (wide, high, z) = if cube { (0.08, 0.72, 0.565) } else { (0.16, 0.74, 0.14) };
            for side in [-1.0f32, 1.0] {
                slant(b, [x - wide, 0.4], [x + wide, high], side * (z - 0.012), side * (z + 0.004), 0.1, metal(mix([150.0, 60.0, 44.0], c, 0.25)));
            }
        }
    }
    // A corner knocked off.
    let x = if cube { 0.48 } else { 0.94 };
    b.leaning([x, if cube { 0.86 } else { 0.8 }, 0.07], [0.06, 0.05, 0.04], [[0.7, 0.7, 0.14], [-0.7, 0.71, 0.0], [-0.1, -0.1, 0.99]], stone(dim(c, 0.7), seed + 1));
}

pub(super) fn block_hull(cube: bool) -> Vec<Hull> {
    if cube {
        vec![([-0.52, 0.0, -0.52], [0.52, 0.88, 0.52], CONCRETE)]
    } else {
        vec![([-0.98, 0.0, -0.28], [0.98, 0.16, 0.28], CONCRETE), ([-0.97, 0.16, -0.09], [0.97, 0.82, 0.09], CONCRETE)]
    }
}

/// Three girders crossed against tanks.
pub(super) fn hedgehog(b: &mut Sketch, seed: u32) {
    let mut d = dice(seed, 57);
    let paint = stone(mix([78.0, 68.0, 58.0], RUST, d.range_f32(0.25, 0.75)), seed);
    let a = d.range_f32(0.0, 2.0);
    let mid = 0.62;
    for k in 0..3 {
        let turn = a + k as f32 * 2.094;
        let dir = [0.816 * turn.cos(), 0.577, 0.816 * turn.sin()];
        let from: V = [-dir[0] * 1.05, mid - dir[1] * 1.05, -dir[2] * 1.05];
        let to: V = [dir[0] * 1.05, mid + dir[1] * 1.05, dir[2] * 1.05];
        // An I section: two flanges and the web.
        let side = [-turn.sin(), 0.0, turn.cos()];
        for s in [-0.055f32, 0.055] {
            let off = |p: V| -> V { [p[0] + side[0] * s, p[1], p[2] + side[2] * s] };
            beam(b, off(from), off(to), 0.022, 0.13, paint);
        }
        beam(b, from, to, 0.11, 0.022, paint);
    }
    b.ball([0.0, mid, 0.0], 0.13, metal([60.0, 46.0, 38.0]));
}

pub(super) fn hedgehog_hull() -> Vec<Hull> {
    vec![([-0.16, 0.2, -0.16], [0.16, 0.95, 0.16], [90.0, 66.0, 50.0])]
}

/// One sack of sand lying from a to e.
fn sack(b: &mut Sketch, a: V, e: V, d: &mut Rng, seed: u32) {
    let c = [[146.0, 126.0, 88.0], [128.0, 112.0, 80.0], [110.0, 106.0, 76.0], [158.0, 142.0, 106.0]][d.below(4) as usize];
    let paint = Paint { c, c2: dim(c, 0.78), c3: c, kind: Kind::Cloth, seed: seed + d.below(900) };
    let sag = d.range_f32(-0.012, 0.012);
    let lerp = |t: f32| -> V { std::array::from_fn(|k| a[k] + (e[k] - a[k]) * t) };
    let (p, q) = (lerp(0.2), lerp(0.8));
    b.limb([p[0], p[1] + sag, p[2]], [q[0], q[1] - sag, q[2]], 0.105, 0.1, paint);
    // Its flat belly.
    beam(b, lerp(0.14), lerp(0.86), 0.25, 0.14, paint);
}

const COURSE: f32 = 0.17;

/// A wall of sandbags: straight (2.6 m), a half ring (3.6 m across) or with a slot. Six courses, 1.05 m.
pub(super) fn sandbags(b: &mut Sketch, line: Sandbags, seed: u32) {
    let mut d = dice(seed, 58);
    for row in 0..6u32 {
        let y = 0.09 + row as f32 * COURSE;
        let half = row % 2 == 1;
        if line == Sandbags::Curved {
            let n = if half { 9 } else { 10 };
            let (r, step) = (1.65f32, std::f32::consts::PI / 10.0);
            let from = if half { step / 2.0 } else { 0.0 };
            for k in 0..n {
                let at = |t: f32| -> V { let a = from + step * (k as f32 + t); [r * a.cos(), y, r * a.sin() - 0.8] };
                sack(b, at(0.02), at(0.98), &mut d, seed);
            }
        } else {
            let n = if half { 4 } else { 5 };
            let from = if half { -1.04 } else { -1.3 };
            for k in 0..n {
                let x = from + k as f32 * 0.52;
                if line == Sandbags::Slot && row == 4 && (x + 0.26).abs() < 0.3 {
                    continue;
                }
                let z = d.range_f32(-0.025, 0.025);
                sack(b, [x + 0.01, y, z], [x + 0.51, y, z + d.range_f32(-0.02, 0.02)], &mut d, seed);
            }
        }
    }
}

pub(super) fn sandbags_hull(line: Sandbags) -> Vec<Hull> {
    let c = [124.0, 108.0, 76.0];
    match line {
        Sandbags::Straight => vec![([-1.14, 0.0, -0.07], [1.14, 1.0, 0.07], c)],
        // Below the slot, beside it, and over it.
        Sandbags::Slot => vec![([-1.14, 0.0, -0.07], [1.14, 0.68, 0.07], c), ([-1.14, 0.68, -0.07], [-0.36, 0.84, 0.07], c), ([0.36, 0.68, -0.07], [1.14, 0.84, 0.07], c), ([-1.14, 0.86, -0.07], [1.14, 1.0, 0.07], c)],
        Sandbags::Curved => (1..10).map(|k| {
            let a = std::f32::consts::PI * k as f32 / 10.0;
            let (x, z) = (1.65 * a.cos(), 1.65 * a.sin() - 0.8);
            ([x - 0.09, 0.0, z - 0.09], [x + 0.09, 1.0, z + 0.09], c)
        }).collect(),
    }
}

/// A works gate of two leaves of sheet and bars between two posts, 4 m clear; `open` from 0 shut to 1 swung right back towards +z.
pub(super) fn gate(b: &mut Sketch, open: f32, c: C, seed: u32) {
    let paint = Paint { c, c2: mix(c, RUST, 0.35), c3: c, kind: Kind::Metal, seed };
    let iron = metal(dim(c, 0.65));
    let swing = open.clamp(0.0, 1.0) * 1.75;
    for side in [-1.0f32, 1.0] {
        let x = side * 2.14;
        b.cube([x - 0.12, 0.0, -0.12], [x + 0.12, 2.65, 0.12], stone(CONCRETE, seed));
        b.cube([x - 0.15, 2.65, -0.15], [x + 0.15, 2.75, 0.15], stone(dim(CONCRETE, 0.85), seed));
        let (sin, cos) = swing.sin_cos();
        let at = |t: f32, y: f32| -> V { [side * (2.0 - 1.96 * t * cos), y, 1.96 * t * sin] };
        beam(b, at(0.01, 0.78), at(0.99, 0.78), 0.04, 1.28, paint);
        for y in [0.14f32, 1.42, 2.25] {
            beam(b, at(0.0, y), at(1.0, y), 0.06, 0.08, iron);
        }
        for t in [0.02f32, 0.5, 0.98] {
            beam(b, at(t, 0.1), at(t, 2.28), 0.06, 0.06, iron);
        }
        beam(b, at(0.04, 0.2), at(0.96, 1.38), 0.055, 0.05, iron);
        for k in 1..12 {
            let t = k as f32 / 12.0;
            b.tube(at(t, 1.42), at(t, 2.42), 0.016, iron);
        }
        for y in [0.4f32, 1.9] {
            b.drum([side * 2.02, y - 0.08, 0.0], [side * 2.02, y + 0.08, 0.0], 0.045, iron);
        }
    }
}

pub(super) fn gate_hull(open: f32) -> Vec<Hull> {
    let mut all: Vec<Hull> = [-1.0f32, 1.0].into_iter().map(|s| ([s * 2.14 - 0.11, 0.0, -0.11], [s * 2.14 + 0.11, 2.64, 0.11], CONCRETE)).collect();
    // Shut, or swung back square: anything between is drawn and stops nobody.
    if open < 0.02 {
        all.push(([-1.98, 0.14, -0.015], [1.98, 1.4, 0.015], IRON));
        for k in -6..=6 {
            let x = k as f32 * 0.3;
            all.push(([x - 0.012, 1.4, -0.012], [x + 0.012, 2.25, 0.012], IRON));
        }
    }
    all
}

/// A lifting barrier of a check point: its pier at -x, the striped arm of 4 m along +x, down or up.
pub(super) fn lift_barrier(b: &mut Sketch, up: bool, seed: u32) {
    let (white, red) = (metal([176.0, 172.0, 162.0]), metal([146.0, 48.0, 38.0]));
    let body = Paint { c: [168.0, 134.0, 46.0], c2: [118.0, 90.0, 40.0], c3: [168.0, 134.0, 46.0], kind: Kind::Metal, seed };
    b.cube([-2.35, 0.0, -0.18], [-1.95, 1.05, 0.18], body);
    b.cube([-2.42, 0.0, -0.24], [-1.88, 0.08, 0.24], stone(CONCRETE, seed));
    let angle: f32 = if up { 1.4 } else { 0.0 };
    let (sin, cos) = angle.sin_cos();
    let at = |r: f32| -> V { [-2.15 + r * cos, 0.98 + r * sin, 0.22] };
    for k in 0..10 {
        let (a, e) = (k as f32 * 0.43, (k + 1) as f32 * 0.43);
        beam(b, at(a), at(e), 0.06, 0.1 - 0.004 * k as f32, if k % 2 == 0 { white } else { red });
    }
    beam(b, at(-0.65), at(0.0), 0.1, 0.1, metal(IRON));
    let w = at(-0.62);
    b.cube([w[0] - 0.14, w[1] - 0.2, 0.15], [w[0] + 0.14, w[1] + 0.06, 0.32], metal(IRON));
    b.drum([-2.15, 0.98, 0.18], [-2.15, 0.98, 0.3], 0.06, metal(IRON));
    // The rest for its end on the other side.
    b.cube([2.08, 0.0, 0.14], [2.18, 0.9, 0.3], metal(IRON));
    for z in [0.15f32, 0.27] {
        b.cube([2.06, 0.9, z], [2.2, 1.06, z + 0.02], metal(IRON));
    }
}

pub(super) fn lift_barrier_hull(up: bool) -> Vec<Hull> {
    let mut all = vec![([-2.33, 0.0, -0.16], [-1.97, 1.04, 0.16], [150.0, 120.0, 44.0]), ([2.09, 0.0, 0.15], [2.17, 0.9, 0.29], IRON)];
    if !up {
        all.push(([-1.95, 0.955, 0.2], [2.1, 1.0, 0.24], [160.0, 110.0, 100.0]));
    }
    all
}

/// The booth of a guard: 2 by 2 m, windows round its upper half, its door to +z left open.
pub(super) fn booth(b: &mut Sketch, c: C, seed: u32) {
    let paint = Paint { c, c2: dim(c, 0.82), c3: c, kind: Kind::Metal, seed };
    let (trim, pane) = (metal(dim(c, 0.6)), glass([92.0, 106.0, 112.0]));
    let w = 1.0f32;
    b.cube([-w - 0.08, 0.0, -w - 0.08], [w + 0.08, 0.12, w + 0.08], stone(CONCRETE, seed));
    // Three walls: breast high, panes above.
    for (axis, side) in [(0usize, -1.0f32), (0, 1.0), (1, -1.0)] {
        let quad = |b: &mut Sketch, u: [f32; 2], y: [f32; 2], out: [f32; 2], paint: Paint| {
            let (a, e) = (side * (w - out[0]), side * (w - out[1]));
            let (n0, n1) = (a.min(e), a.max(e));
            if axis == 0 {
                b.cube([n0, y[0], u[0]], [n1, y[1], u[1]], paint);
            } else {
                b.cube([u[0], y[0], n0], [u[1], y[1], n1], paint);
            }
        };
        quad(b, [-w, w], [0.12, 1.1], [0.0, 0.07], paint);
        quad(b, [-w + 0.06, w - 0.06], [1.1, 2.0], [0.028, 0.036], pane);
        for u in [-w, -0.03, w - 0.06] {
            quad(b, [u, u + 0.06], [1.1, 2.05], [0.0, 0.06], trim);
        }
        quad(b, [-w, w], [1.08, 1.14], [-0.015, 0.08], trim);
        quad(b, [-w, w], [2.0, 2.3], [0.0, 0.07], paint);
    }
    // The front: a strip beside the door.
    b.cube([-w, 0.12, w - 0.07], [-0.35, 1.1, w], paint);
    b.cube([-w + 0.06, 1.1, w - 0.036], [-0.41, 2.0, w - 0.028], pane);
    b.cube([-0.41, 0.12, w - 0.07], [-0.33, 2.3, w], trim);
    b.cube([w - 0.07, 0.12, w - 0.07], [w, 2.3, w], trim);
    b.cube([-w, 2.0, w - 0.07], [w, 2.3, w], paint);
    b.cube([-w - 0.2, 2.3, -w - 0.2], [w + 0.2, 2.42, w + 0.25], trim);
    b.frustum([-w - 0.16, w + 0.16], [-0.5, 0.5], [2.42, 2.62], [-w - 0.16, w + 0.2], [-0.5, 0.5], trim);
    // The door, swung out; a desk with a lamp.
    beam(b, [w - 0.08, 1.06, w], [w + 0.35, 1.06, w + 0.72], 0.04, 1.92, paint);
    b.cube([-w + 0.08, 0.78, -w + 0.08], [0.2, 0.83, -0.45], of(Kind::Wood, [128.0, 100.0, 68.0]));
    b.tube([-0.6, 0.83, -0.75], [-0.6, 1.14, -0.7], 0.012, metal(SOOT));
    b.limb([-0.6, 1.15, -0.68], [-0.6, 1.1, -0.6], 0.03, 0.07, metal([70.0, 90.0, 70.0]));
}

pub(super) fn booth_hull(c: C) -> Vec<Hull> {
    let c = dim(c, 0.85);
    let mut all = vec![
        ([-0.99, 0.12, -0.98], [-0.94, 1.08, 0.98], c),
        ([0.94, 0.12, -0.98], [0.99, 1.08, 0.98], c),
        ([-0.94, 0.12, -0.99], [0.94, 1.08, -0.94], c),
        ([-0.98, 0.12, 0.94], [-0.36, 1.08, 0.99], c),
        ([-1.17, 2.31, -1.17], [1.17, 2.41, 1.22], c),
    ];
    for (x, z) in [(-0.97f32, -0.97f32), (0.97, -0.97), (-0.97, 0.97), (0.965, 0.965)] {
        all.push(([x - 0.022, 1.08, z - 0.022], [x + 0.022, 2.3, z + 0.022], c));
    }
    all
}
