//! What carries the player down: the plane, and the canopy with its lines. Plain shapes of our own.

use super::solid::{add, frame, lerp, mul, paint, unit, Heap, Kind, Paint, V};
use super::Model;

/// Rows and columns of the canopy, how far over his feet its middle hangs, and how far it is round its bow.
const CELLS: i32 = 11;
const OVER: f32 = 6.6;
const BOW: f32 = 5.4;

/// A canopy of cells side by side, bent about him who hangs under it. `open`: 0 to 1, how far it has filled. `down`: 0 to 1, how far it has sunk to
/// the ground behind him after he landed.
pub fn canopy(at: V, yaw: f32, seed: u64, open: f32, down: f32, point: f32) -> Model {
    let mut all = Heap { all: Vec::with_capacity(48), least: point * 0.2, ..Heap::default() };
    all.fine = true;
    let greens = [[104.0, 108.0, 78.0], [86.0, 92.0, 70.0], [122.0, 116.0, 88.0]];
    let c: V = greens[(seed % 3) as usize];
    // It fills from the middle out, and comes up over him as it does. On the ground it lies flat behind him.
    let wide = (0.12 + 0.88 * open) * (1.0 + 0.25 * down);
    let (high, back) = ((OVER - 1.4 * (1.0 - open)) * (1.0 - down).max(0.0) + 0.25 * down, -0.4 - 4.6 * down - 1.6 * (1.0 - open));
    let flat = 1.0 - 0.75 * down;
    let edge = |k: f32| {
        let a = (k / CELLS as f32 - 0.5) * 1.42 * wide;
        [a.sin() * BOW, high + (a.cos() - 1.0) * BOW * flat, back]
    };
    for k in 0..CELLS {
        let (a, b) = (edge(k as f32), edge(k as f32 + 1.0));
        let mid = lerp(a, b, 0.5);
        let along = unit([b[0] - a[0], b[1] - a[1], 0.0]);
        // Its nose stands a little lower than its tail.
        let axes = [along, unit([-along[1], along[0], -0.12]), unit([0.0, 0.12, 1.0])];
        let half = ((b[0] - a[0]).hypot(b[1] - a[1])) * 0.62;
        let tone = if k % 2 == 0 { 1.0 } else { 0.84 };
        let end = (k == 0 || k == CELLS - 1) as u8 as f32;
        all.ball(mid, [half.max(0.05), 0.2 * flat + 0.03, 1.35 - 0.25 * end], axes, Paint { seed: k as u32, ..paint(Kind::Cloth, mul(if k == CELLS / 2 { [188.0, 172.0, 126.0] } else { c }, tone)) });
    }
    if down < 0.35 {
        // The lines run together over his shoulders.
        let line = paint(Kind::Plain, [58.0, 56.0, 50.0]);
        for k in 0..=6 {
            let from = edge(k as f32 * CELLS as f32 / 6.0);
            let side = if k * 2 < 6 { -0.24 } else { 0.24 };
            for z in [0.95, -0.8] {
                all.drum(add(from, [0.0, -0.1, z]), [side, 1.62, 0.02], (0.4 * point).clamp(0.006, 0.02), line);
            }
        }
        for side in [-0.24f32, 0.24] {
            all.drum([side, 1.62, 0.02], [side * 0.75, 1.4, 0.0], 0.018, line);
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
