//! What carries the player down: the plane, and the canopy with its lines. Plain shapes of our own.

use super::solid::{add, cross, frame, len, lerp, mul, paint, sub, unit, Heap, Kind, Paint, V};
use super::Model;

/// Cells of the canopy side by side, how far over his feet its middle hangs, and how far it is round its bow.
const CELLS: i32 = 11;
const OVER: f32 = 6.8;
const BOW: f32 = 5.4;
/// A cell from its open nose to its tail: how far before the middle, and how high its upper cloth stands there over the lower.
const WING: [(f32, f32); 6] = [(1.35, 0.2), (1.05, 0.37), (0.45, 0.42), (-0.2, 0.33), (-0.85, 0.17), (-1.4, 0.0)];

/// One curved cloth bent about him who hangs under it: an upper and a lower one with ribs between them, open in front. `open`: 0 to 1, how far it has filled.
/// `down`: 0 to 1, how far it has sunk to the ground behind him after he landed.
pub fn canopy(at: V, yaw: f32, seed: u64, open: f32, down: f32, point: f32) -> Model {
    let mut all = Heap { all: Vec::with_capacity(200), least: point * 0.12, ..Heap::default() };
    all.fine = true;
    let greens = [[126.0, 130.0, 92.0], [104.0, 112.0, 84.0], [146.0, 138.0, 104.0]];
    let c: V = greens[(seed % 3) as usize];
    // It fills from the middle out, and comes up over him as it does. On the ground it lies flat behind him.
    let wide = (0.12 + 0.88 * open) * (1.0 + 0.25 * down);
    let (high, back) = ((OVER - 1.4 * (1.0 - open)) * (1.0 - down).max(0.0) + 0.1 * down, -0.4 - 4.6 * down - 1.6 * (1.0 - open));
    let flat = 1.0 - 0.8 * down;
    // Where a rib stands: its foot, and which way is up along it.
    let rib = |k: f32| {
        let a = (k / CELLS as f32 - 0.5) * 1.42 * wide;
        ([a.sin() * BOW, high + (a.cos() - 1.0) * BOW * flat, back], unit([a.sin() * flat, a.cos(), 0.0]))
    };
    // A piece of cloth between two ribs and two places on them, as thin as cloth is.
    let mut cloth = |p: V, q: V, r: V, s: V, paint: Paint| {
        let (mid, across, on) = (lerp(lerp(p, q, 0.5), lerp(r, s, 0.5), 0.5), sub(lerp(q, s, 0.5), lerp(p, r, 0.5)), sub(lerp(r, s, 0.5), lerp(p, q, 0.5)));
        let (x, z) = (unit(across), unit(on));
        let y = unit(cross(z, x));
        all.cube(mid, [len(across) * 0.5 + 0.012, 0.012, len(on) * 0.5 + 0.012], [x, y, cross(x, y)], paint);
    };
    for k in 0..CELLS {
        let ((a, ua), (b, ub)) = (rib(k as f32), rib(k as f32 + 1.0));
        let (m, um) = rib(k as f32 + 0.5);
        let main = if k == CELLS / 2 { [196.0, 178.0, 128.0] } else { c };
        let tone = if k % 2 == 0 { 1.0 } else { 0.9 };
        // The air bulges every cell between its ribs, above more than below.
        let of = |foot: V, up: V, i: usize, upper: bool, more: f32| add(add(foot, mul(up, if upper { (WING[i].1 + more * if i == 0 || i == 5 { 0.3 } else { 1.0 }) * flat } else { -more * 0.5 * flat })), [0.0, -0.05 * WING[i].0, WING[i].0]);
        for i in 0..WING.len() - 1 {
            let shade = 1.0 - 0.03 * i as f32;
            for (p, up, q, uq, [mp, mq]) in [(a, ua, m, um, [0.0, 0.07]), (m, um, b, ub, [0.07, 0.0])] {
                cloth(of(p, up, i, true, mp), of(q, uq, i, true, mq), of(p, up, i + 1, true, mp), of(q, uq, i + 1, true, mq), Paint { seed: k as u32, ..paint(Kind::Cloth, mul(main, tone * shade)) });
            }
            if i > 0 {
                cloth(of(a, ua, i, false, 0.0), of(b, ub, i, false, 0.0), of(a, ua, i + 1, false, 0.0), of(b, ub, i + 1, false, 0.0), Paint { seed: k as u32 + 40, ..paint(Kind::Cloth, mul(main, tone * 0.86)) });
            }
        }
        // In front one looks into the cell, where it is dark.
        cloth(of(a, ua, 1, false, 0.0), of(b, ub, 1, false, 0.0), of(a, ua, 1, true, -0.05), of(b, ub, 1, true, -0.05), paint(Kind::Plain, mul(main, 0.32)));
    }
    let seam = paint(Kind::Plain, mul(c, 0.62));
    for k in 0..=CELLS {
        // The ribs show as seams above and below, and as the edge between two mouths.
        let (foot, up) = rib(k as f32);
        let on = |i: usize, upper: bool| add(add(foot, mul(up, if upper { WING[i].1 * flat + 0.012 } else { -0.012 })), [0.0, -0.05 * WING[i].0, WING[i].0]);
        for i in 0..WING.len() - 1 {
            all.drum(on(i, true), on(i + 1, true), 0.014, seam);
        }
        all.drum(on(1, false), on(5, false), 0.014, seam);
        all.drum(on(1, false), on(0, true), 0.018, seam);
    }
    if down < 0.35 {
        // The lines run together over his shoulders.
        let line = paint(Kind::Plain, [58.0, 56.0, 50.0]);
        for k in 0..=6 {
            let foot = rib(k as f32 * CELLS as f32 / 6.0).0;
            let side = if k * 2 < 6 { -0.24 } else { 0.24 };
            for z in [0.95, -0.2, -1.1] {
                all.drum(add(foot, [0.0, -0.05 * z, z]), [side, 1.72, 0.02], (0.5 * point).clamp(0.006, 0.02), line);
            }
        }
        for side in [-0.24f32, 0.24] {
            all.drum([side, 1.72, 0.02], [side * 0.75, 1.4, 0.0], 0.016, line);
        }
    }
    Model::new(at, yaw, all.all)
}

/// The plane as one sees it from behind: a grey carrier with four engines and a high tail.
pub fn plane(at: V, yaw: f32, point: f32) -> Model {
    let mut all = Heap { all: Vec::with_capacity(40), least: point * 0.3, ..Heap::default() };
    let grey = Paint { seed: 3, ..paint(Kind::Plain, [128.0, 134.0, 130.0]) };
    let (pale, dark) = (Paint { c: [146.0, 150.0, 146.0], ..grey }, paint(Kind::Plain, [58.0, 60.0, 62.0]));
    let level = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    // The body, drawn up to the tail, and the nose.
    all.limb([0.0, 0.2, -5.0], [0.0, 0.2, 9.5], 2.0, 1.9, grey);
    all.limb([0.0, 0.2, 9.5], [0.0, -0.1, 12.0], 1.85, 1.2, pale);
    all.limb([0.0, 0.3, -5.0], [0.0, 1.5, -14.5], 1.95, 0.55, grey);
    all.cube([0.0, 1.05, 11.7], [1.0, 0.35, 0.6], frame([0.0, -0.5, 1.0], [0.0, 1.0, 0.0]), dark);
    // Wings over it, each a little raised, with two engines before them.
    for s in [-1.0f32, 1.0] {
        let along = unit([s, 0.045, -0.03]);
        let axes = [along, unit([-0.045 * s, 1.0, 0.0]), [0.0, 0.0, 1.0]];
        all.cube(add([0.0, 2.1, 1.6], mul(along, 9.4)), [9.4, 0.17, 1.5], axes, pale);
        all.cube(add([0.0, 2.1, 0.1], mul(along, 9.6)), [9.0, 0.1, 0.45], axes, dark);
        for far in [5.0f32, 10.2] {
            let o = add([0.0, 1.75, 1.6], mul(along, far));
            all.limb(add(o, [0.0, 0.0, -0.6]), add(o, [0.0, 0.0, 2.6]), 0.4, 0.5, grey);
            // The blades are a pale round of air.
            all.drum(add(o, [0.0, 0.0, 3.16]), add(o, [0.0, 0.0, 3.2]), 0.16, dark);
            for k in 0..4 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4 + at[0] * 0.7 + far;
                all.cube(add(o, [0.0, 0.0, 3.18]), [1.75, 0.07, 0.02], [[a.cos(), a.sin(), 0.0], [-a.sin(), a.cos(), 0.0], [0.0, 0.0, 1.0]], dark);
            }
        }
        all.cube([s * 3.6, 2.0, -13.6], [3.5, 0.1, 0.95], level, pale);
    }
    // The fin, slanting back, and the open door in its tail.
    all.hull(vec![([1.0, 0.0, 0.0], 0.13), ([-1.0, 0.0, 0.0], 0.13), ([0.0, 1.0, 0.0], 6.6), ([0.0, -1.0, 0.0], -1.2), (unit([0.0, 0.62, 1.0]), unit([0.0, 0.62, 1.0])[2] * -9.6 + unit([0.0, 0.62, 1.0])[1] * 1.6), (unit([0.0, -0.1, -1.0]), 15.0)], [-0.13, 1.2, -16.0], [0.13, 6.6, -9.0], grey);
    all.cube([0.0, -1.0, -8.4], [1.2, 0.06, 2.6], frame([0.0, 0.34, -1.0], [0.0, 1.0, 0.0]), dark);
    Model::new(at, yaw, all.all)
}
