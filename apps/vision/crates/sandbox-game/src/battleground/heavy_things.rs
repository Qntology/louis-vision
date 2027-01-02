//! What is heavier than the road carries, or goes on tracks and rails: a tank and an armoured carrier left standing, goods wagons, a shunting engine, rails and
//! their end, a fork lift, an excavator, a tower crane. Measured as in vehicles.rs: x forward, y up, z across. Things of no army and no maker.

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, Paint, V};
use super::outdoor_things::{beam, dim, glass, lattice, mix, rubber, slant, wheel, Hull, RUST, Sketch};
use super::props::{metal, of};
use super::vehicles::State;

type C = [f32; 3];

/// What a wagon of goods is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wagon {
    Open,
    Closed,
    Tank,
}

const STEEL: C = [40.0, 38.0, 36.0];
/// The head of a rail above the ground.
pub const RAIL_TOP: f32 = 0.2;

fn worn(c: C, state: State, seed: u32) -> Paint {
    let (a, b, bare) = match state {
        State::Whole => return Paint { c, c2: dim(c, 0.82), c3: c, kind: Kind::Enamel, seed },
        State::Wrecked => (mix(c, [140.0, 134.0, 118.0], 0.2), [134.0, 70.0, 36.0], [124.0, 122.0, 116.0]),
        State::Burnt => ([52.0, 46.0, 42.0], [142.0, 78.0, 40.0], [112.0, 104.0, 96.0]),
    };
    Paint { c: a, c2: b, c3: bare, kind: Kind::Weathered, seed }
}

/// A band of links round two wheels, on one side: from x0 to x1, `high` above the ground, `wide` across from z.
fn track(b: &mut Sketch, x0: f32, x1: f32, high: f32, z: f32, wide: f32, links: u32) {
    let (steel, dirt) = (metal([52.0, 46.0, 40.0]), metal([76.0, 66.0, 54.0]));
    let r = high / 2.0;
    let (a, e) = (x0 + r, x1 - r);
    b.cube([a + 0.3, 0.0, z], [e - 0.3, 0.07, z + wide], steel);
    b.cube([a, high - 0.07, z], [e, high, z + wide], steel);
    slant(b, [a + 0.32, 0.035], [x0 + 0.08, r * 0.7], z, z + wide, 0.07, steel);
    slant(b, [x0 + 0.08, r * 0.7], [a, high - 0.035], z, z + wide, 0.07, steel);
    slant(b, [e - 0.32, 0.035], [x1 - 0.08, r * 0.7], z, z + wide, 0.07, steel);
    slant(b, [x1 - 0.08, r * 0.7], [e, high - 0.035], z, z + wide, 0.07, steel);
    for k in 0..=links {
        let x = a + (e - a) * k as f32 / links as f32;
        b.cube([x - 0.045, high - 0.005, z - 0.006], [x + 0.045, high + 0.03, z + wide + 0.006], dirt);
        if x > a + 0.3 && x < e - 0.3 {
            b.cube([x - 0.045, -0.005, z - 0.006], [x + 0.045, 0.09, z + wide + 0.006], dirt);
        }
    }
}

/// A battle tank that was left: hull of 6.8 m, a low turret and a long gun.
pub(super) fn tank(b: &mut Sketch, c: C, state: State, seed: u32) {
    let mut dice = Rng::new(u64::from(seed) ^ 0x7461_6e6b);
    let (paint, shade) = (worn(c, state, seed), worn(dim(c, 0.78), state, seed + 1));
    let (dark, wheel_c) = (metal([26.0, 24.0, 22.0]), worn(dim(c, 0.7), state, seed + 2));
    for side in [-1.0f32, 1.0] {
        let z = if side > 0.0 { 1.1 } else { -1.68 };
        track(b, -3.35, 3.35, 0.98, z, 0.58, 19);
        // Six road wheels, the wheel that drives behind and the one that leads before.
        let face = side * 1.62;
        for k in 0..6 {
            let x = -2.05 + k as f32 * 0.8;
            b.drum([x, 0.44, side * 1.18], [x, 0.44, face], 0.37, rubber([30.0, 28.0, 26.0]));
            b.drum([x, 0.44, face], [x, 0.44, face + side * 0.02], 0.27, wheel_c);
            b.drum([x, 0.44, face], [x, 0.44, face + side * 0.07], 0.09, dark);
        }
        for x in [-2.86f32, 2.86] {
            b.drum([x, 0.52, side * 1.2], [x, 0.52, face + side * 0.015], 0.31, wheel_c);
            b.drum([x, 0.52, face], [x, 0.52, face + side * 0.06], 0.12, dark);
        }
        // The guard over the track with its boxes and the tools on it.
        b.cube([-3.4, 1.04, side * 1.02], [3.38, 1.1, side * 1.78], paint);
        slant(b, [3.38, 1.08], [3.62, 0.86], (side * 1.1).min(side * 1.76), (side * 1.1).max(side * 1.76), 0.04, paint);
        for k in 0..3 {
            let x = -2.9 + k as f32 * 1.45 + dice.range_f32(-0.1, 0.1);
            b.cube([x, 1.1, side * 1.18], [x + 1.0, 1.36, side * 1.72], shade);
            b.cube([x + 0.45, 1.24, side * 1.72], [x + 0.55, 1.34, side * 1.74], dark);
        }
        b.tube([1.5, 1.16, side * 1.66], [2.9, 1.16, side * 1.66], 0.035, metal([92.0, 72.0, 50.0]));
    }
    // The hull: a sloped front, and the deck of the engine behind.
    b.cube([-3.2, 0.5, -1.08], [2.7, 1.08, 1.08], shade);
    b.trapezoid([-3.32, 3.38], [-3.25, 2.05], 1.06, 1.55, -1.5, 1.5, paint);
    b.trapezoid([2.7, 2.9], [2.7, 3.36], 0.6, 1.08, -1.1, 1.1, paint);
    for k in 0..6 {
        let x = -3.05 + k as f32 * 0.22;
        b.cube([x, 1.54, -1.1], [x + 0.1, 1.575, 1.1], dark);
    }
    for z in [-0.9f32, 0.9] {
        b.drum([-3.32, 1.3, z], [-3.48, 1.3, z], 0.17, metal(mix(RUST, [30.0, 26.0, 22.0], 0.5)));
        b.ball([2.55, 1.58, z * 1.3], 0.11, glass([150.0, 150.0, 130.0]));
    }
    // The turret, turned a little as it was left.
    let turn: f32 = dice.range_f32(-0.35, 0.35) + if state == State::Whole { 0.0 } else { dice.range_f32(-0.9, 0.9) };
    let (sin, cos) = turn.sin_cos();
    let at = |x: f32, y: f32, z: f32| -> V { [0.1 + x * cos - z * sin, y, x * sin + z * cos] };
    let ways = [[cos, 0.0, sin], [0.0, 1.0, 0.0], [-sin, 0.0, cos]];
    b.drum(at(0.0, 1.55, 0.0), at(0.0, 1.66, 0.0), 1.28, dark);
    b.drum(at(0.0, 1.64, 0.0), at(0.0, 2.12, 0.0), 1.12, paint);
    b.leaning(at(-0.75, 1.93, 0.0), [0.75, 0.27, 0.95], ways, paint);
    b.leaning(at(0.85, 1.9, 0.0), [0.35, 0.24, 0.62], ways, paint);
    b.ball(at(0.75, 1.88, 0.62), 0.34, paint);
    b.ball(at(0.75, 1.88, -0.62), 0.34, paint);
    b.drum(at(0.0, 2.1, 0.0), at(0.0, 2.24, 0.0), 0.9, paint);
    // Mantlet and gun.
    b.leaning(at(1.22, 1.9, 0.0), [0.14, 0.23, 0.36], ways, shade);
    b.tube(at(1.3, 1.9, 0.0), at(3.6, 1.93, 0.0), 0.11, paint);
    b.tube(at(3.6, 1.93, 0.0), at(4.25, 1.94, 0.0), 0.14, paint);
    b.tube(at(4.25, 1.94, 0.0), at(5.6, 1.96, 0.0), 0.09, paint);
    b.drum(at(5.6, 1.96, 0.0), at(5.66, 1.961, 0.0), 0.06, dark);
    // Hatches, the lookout of the commander, tubes for smoke, a roll and an aerial.
    b.drum(at(-0.35, 2.22, 0.45), at(-0.35, 2.4, 0.45), 0.36, paint);
    b.drum(at(-0.35, 2.4, 0.45), at(-0.35, 2.45, 0.45), 0.27, shade);
    for k in 0..4 {
        let a = k as f32 * 1.57 + 0.3;
        b.cube(at(-0.35 + 0.33 * a.cos() - 0.05, 2.3, 0.45 + 0.33 * a.sin() - 0.05), at(-0.35 + 0.33 * a.cos() + 0.05, 2.38, 0.45 + 0.33 * a.sin() + 0.05), glass([40.0, 52.0, 50.0]));
    }
    b.drum(at(-0.2, 2.22, -0.48), at(-0.2, 2.28, -0.48), 0.3, shade);
    for side in [-1.0f32, 1.0] {
        for k in 0..3 {
            let x = 0.35 + k as f32 * 0.17;
            b.tube(at(x, 2.02, side * 1.06), at(x + 0.14, 2.2, side * 1.2), 0.055, shade);
        }
    }
    b.leaning(at(-1.6, 1.9, 0.0), [0.14, 0.2, 0.9], ways, shade);
    b.tube(at(-1.76, 2.12, -0.7), at(-1.76, 2.12, 0.7), 0.13, of(Kind::Canvas, [96.0, 92.0, 66.0]));
    if state == State::Whole {
        b.tube(at(-1.2, 2.1, -0.7), at(-1.4, 3.6, -0.75), 0.012, dark);
    }
}

pub(super) fn tank_hull(c: C) -> Vec<Hull> {
    vec![
        ([-3.15, 0.08, -1.6], [3.0, 1.06, 1.6], dim(c, 0.6)),
        ([-3.15, 1.06, -1.4], [2.2, 1.5, 1.4], dim(c, 0.8)),
        ([-0.65, 1.6, -0.75], [0.85, 2.18, 0.75], dim(c, 0.8)),
    ]
}

/// An armoured carrier on eight wheels, 7.6 m long.
pub(super) fn carrier(b: &mut Sketch, c: C, state: State, seed: u32) {
    let mut dice = Rng::new(u64::from(seed) ^ 0x6170_6300);
    let (paint, shade) = (worn(c, state, seed), worn(dim(c, 0.78), state, seed + 1));
    let dark = metal([24.0, 22.0, 20.0]);
    for (k, x) in [-2.6f32, -1.15, 0.75, 2.2].into_iter().enumerate() {
        b.tube([x, 0.58, -1.1], [x, 0.58, 1.1], 0.1, dark);
        for side in [-1.0f32, 1.0] {
            if state == State::Burnt || state == State::Wrecked && (k * 2 + usize::from(side > 0.0)) as u32 == seed % 8 {
                b.drum([x, 0.58, side * 1.05], [x, 0.58, side * 1.3], 0.34, metal(mix(RUST, [30.0, 28.0, 26.0], 0.45)));
            } else {
                wheel(b, x, 0.58, side * 1.45, side, 0.58, 0.38, [92.0, 90.0, 72.0]);
            }
        }
    }
    // The body: narrow between the wheels, wide above them, sides leaning in, a nose like the bow of a boat.
    b.cube([-3.6, 0.55, -1.0], [2.9, 1.2, 1.0], shade);
    b.trapezoid([-3.75, 3.35], [-3.75, 3.8], 0.8, 1.35, -1.42, 1.42, paint);
    b.trapezoid([-3.75, 3.8], [-3.6, 2.1], 1.33, 2.2, -1.22, 1.22, paint);
    for side in [-1.0f32, 1.0] {
        let lean = |x0: f32, x1: f32, b: &mut Sketch| {
            let tall = 0.87f32.hypot(0.23);
            let up = [0.0, 0.87 / tall, -side * 0.23 / tall];
            b.leaning([(x0 + x1) / 2.0, 1.76, side * 1.33], [(x1 - x0) / 2.0, tall / 2.0, 0.04], [[1.0, 0.0, 0.0], up, [0.0, -up[2] * side, up[1] * side]], paint);
        };
        lean(-3.6, 2.15, b);
        // Doors, firing ports and stowage.
        b.cube([-0.45, 0.9, side * 1.4], [0.1, 1.33, side * 1.44], dark);
        for x in [-2.6f32, -1.7, -0.9, 0.6] {
            b.drum([x, 1.62, side * 1.36], [x, 1.62, side * 1.42], 0.07, dark);
        }
        for k in 0..2 {
            let x = -3.2 + k as f32 * 3.6 + dice.range_f32(-0.2, 0.2);
            b.cube([x, 1.4, side * 1.32], [x + 0.9, 1.75, side * 1.5], shade);
        }
        b.ball([3.65, 1.42, side * 0.9], 0.1, glass([150.0, 150.0, 130.0]));
        b.cube([1.75, 2.14, side * 0.3], [2.05, 2.26, side * 0.8], glass([40.0, 52.0, 50.0]));
    }
    // Rounded edges along the body and the nose, lamps in guards, hooks, hatches and what is strapped outside.
    for side in [-1.0f32, 1.0] {
        b.tube([-3.6, 2.16, side * 1.15], [2.08, 2.16, side * 1.15], 0.07, paint);
        b.tube([-3.72, 1.36, side * 1.36], [3.4, 1.36, side * 1.36], 0.07, shade);
        b.tube([2.1, 2.16, side * 1.12], [3.72, 1.4, side * 1.15], 0.06, paint);
        b.tube([3.68, 1.28, side * 0.72], [3.92, 1.18, side * 0.72], 0.03, dark);
        b.drum([3.52, 1.52, side * 1.05], [3.66, 1.5, side * 1.05], 0.085, metal([190.0, 192.0, 180.0]));
        b.tube([-3.5, 1.75, side * 1.42], [-2.4, 1.75, side * 1.42], 0.1, of(Kind::Canvas, [96.0, 92.0, 66.0]));
    }
    b.tube([3.82, 0.95, -0.9], [3.82, 0.95, 0.9], 0.05, dark);
    // Behind: two doors with their hinges and grips, lamps, steps up, and the spare wheel strapped beside them.
    for side in [-1.0f32, 1.0] {
        b.cube([-3.79, 0.95, side * 0.07], [-3.74, 1.86, side * 0.62], shade);
        b.tube([-3.81, 1.05, side * 0.6], [-3.81, 1.76, side * 0.6], 0.028, dark);
        b.tube([-3.82, 1.4, side * 0.14], [-3.82, 1.4, side * 0.3], 0.022, metal([96.0, 96.0, 90.0]));
        b.drum([-3.8, 1.18, side * 1.05], [-3.74, 1.18, side * 1.05], 0.08, glass([140.0, 36.0, 28.0]));
        b.tube([-3.84, 0.62, side * 0.5], [-3.84, 0.62, side * 1.0], 0.022, dark);
    }
    b.drum([-3.93, 1.95, -0.55], [-3.74, 1.95, -0.55], 0.4, rubber([28.0, 27.0, 26.0]));
    b.drum([-3.95, 1.95, -0.55], [-3.93, 1.95, -0.55], 0.2, shade);
    // A small turret with a thin gun.
    let turn: f32 = dice.range_f32(-0.8, 0.8);
    let (sin, cos) = turn.sin_cos();
    let at = |x: f32, y: f32| -> V { [0.4 + x * cos, y, x * sin] };
    b.drum(at(0.0, 2.18, ), at(0.0, 2.62), 0.72, paint);
    b.drum(at(0.0, 2.62), at(0.0, 2.72), 0.5, shade);
    b.tube(at(0.6, 2.42), at(2.5, 2.46), 0.055, dark);
    b.tube(at(0.6, 2.42), at(1.1, 2.43), 0.09, shade);
    b.drum([-2.3, 2.18, 0.4], [-2.3, 2.27, 0.4], 0.38, shade);
    b.drum([-2.3, 2.18, -0.5], [-2.3, 2.27, -0.5], 0.38, shade);
    b.tube([-3.78, 1.9, -0.8], [-3.78, 1.9, 0.8], 0.14, of(Kind::Canvas, [96.0, 92.0, 66.0]));
}

pub(super) fn carrier_hull(c: C) -> Vec<Hull> {
    vec![([-3.55, 0.6, -0.95], [2.85, 1.2, 0.95], dim(c, 0.6)), ([-3.55, 1.2, -1.18], [2.1, 2.14, 1.18], dim(c, 0.8)), ([-0.05, 2.18, -0.45], [0.85, 2.6, 0.45], dim(c, 0.8))]
}

/// A bogie of two axles on the rails.
fn bogie(b: &mut Sketch, x: f32) {
    let (steel, rust) = (metal(STEEL), metal(mix(RUST, STEEL, 0.55)));
    for dx in [-0.9f32, 0.9] {
        b.tube([x + dx, RAIL_TOP + 0.46, -0.9], [x + dx, RAIL_TOP + 0.46, 0.9], 0.06, steel);
        for side in [-1.0f32, 1.0] {
            b.drum([x + dx, RAIL_TOP + 0.46, side * 0.7], [x + dx, RAIL_TOP + 0.46, side * 0.83], 0.46, rust);
            b.drum([x + dx, RAIL_TOP + 0.46, side * 0.66], [x + dx, RAIL_TOP + 0.46, side * 0.7], 0.5, rust);
            b.cube([x + dx - 0.17, RAIL_TOP + 0.33, side * 0.9], [x + dx + 0.17, RAIL_TOP + 0.62, side * 1.12], rust);
        }
    }
    for side in [-1.0f32, 1.0] {
        b.cube([x - 1.15, RAIL_TOP + 0.55, side * 0.93], [x + 1.15, RAIL_TOP + 0.75, side * 1.06], steel);
        b.cube([x - 0.3, RAIL_TOP + 0.32, side * 0.95], [x + 0.3, RAIL_TOP + 0.55, side * 1.04], steel);
    }
    b.cube([x - 0.25, RAIL_TOP + 0.6, -0.95], [x + 0.25, RAIL_TOP + 0.9, 0.95], steel);
}

/// The frame of anything on rails with its buffers and coupling.
fn underframe(b: &mut Sketch, half: f32) {
    let steel = metal(STEEL);
    b.cube([-half, 1.08, -1.4], [half, 1.32, 1.4], steel);
    for way in [-1.0f32, 1.0] {
        for side in [-1.0f32, 1.0] {
            b.drum([way * half, 1.17, side * 0.87], [way * (half + 0.38), 1.17, side * 0.87], 0.08, steel);
            b.drum([way * (half + 0.38), 1.17, side * 0.87], [way * (half + 0.44), 1.17, side * 0.87], 0.2, metal([74.0, 60.0, 48.0]));
        }
        b.tube([way * half, 1.1, 0.0], [way * (half + 0.3), 1.0, 0.0], 0.06, steel);
    }
}

/// A goods wagon: open, closed or a tank, some twelve metres over its buffers.
pub(super) fn wagon(b: &mut Sketch, kind: Wagon, c: C, seed: u32) {
    let mut dice = Rng::new(u64::from(seed) ^ 0x7761_676f);
    let paint = worn(c, State::Whole, seed);
    let (rib, steel) = (worn(dim(c, 1.6), State::Whole, seed + 1), metal(STEEL));
    let half = 5.9f32;
    bogie(b, -3.9);
    bogie(b, 3.9);
    underframe(b, half);
    match kind {
        Wagon::Open => {
            let top = 3.05;
            for side in [-1.0f32, 1.0] {
                b.cube([-half + 0.05, 1.32, side * 1.42], [half - 0.05, top, side * 1.5], paint);
                b.cube([-half, top - 0.04, side * 1.38], [half, top + 0.09, side * 1.56], rib);
                for k in 0..=8 {
                    let x = -half + 0.05 + k as f32 * (2.0 * half - 0.18) / 8.0;
                    b.cube([x, 1.16, side * 1.49], [x + 0.09, top, side * 1.57], rib);
                }
                // A door in the middle.
                b.cube([-0.75, 1.34, side * 1.495], [0.75, 2.6, side * 1.52], worn(dim(c, 0.88), State::Whole, seed + 3));
            }
            for x in [-half, half - 0.08] {
                b.cube([x, 1.32, -1.46], [x + 0.08, top, 1.46], paint);
                b.cube([x - 0.01, top - 0.04, -1.5], [x + 0.09, top + 0.09, 1.5], rib);
            }
            // What is left of a load.
            if dice.next_f32() < 0.6 {
                let coal = metal(if seed % 2 == 0 { [38.0, 36.0, 34.0] } else { [112.0, 92.0, 70.0] });
                for _ in 0..7 {
                    b.ball([dice.range_f32(-4.5, 4.5), 1.25 + 0.2 * dice.next_f32(), dice.range_f32(-0.4, 0.4)], dice.range_f32(0.6, 0.95), coal);
                }
            }
        }
        Wagon::Closed => {
            let (top, open) = (3.75, dice.next_f32() < 0.4);
            b.cube([-half + 0.06, 1.32, -1.4], [half - 0.06, top, 1.4], paint);
            // A barrel roof.
            let roof = metal([104.0, 100.0, 92.0]);
            b.drum([-half, top - 1.05, 0.0], [half, top - 1.05, 0.0], 1.42, roof);
            b.cube([-half + 0.02, top - 0.06, -1.5], [half - 0.02, top + 0.06, 1.5], rib);
            for side in [-1.0f32, 1.0] {
                for k in 0..=8 {
                    let x = -half + 0.06 + k as f32 * (2.0 * half - 0.2) / 8.0;
                    if (x + 0.04).abs() > 1.2 {
                        b.cube([x, 1.16, side * 1.39], [x + 0.08, top, side * 1.47], rib);
                    }
                }
                // The sliding door on its rails.
                let shift = if open && side > 0.0 { 1.7 } else { 0.0 };
                if shift > 0.0 {
                    b.cube([-1.1, 1.36, side * 1.38], [1.1, 3.45, side * 1.41], metal([18.0, 16.0, 14.0]));
                }
                b.cube([-1.1 + shift, 1.35, side * 1.45], [1.1 + shift, 3.5, side * 1.51], rib);
                for x in [-0.75f32, 0.0, 0.75] {
                    b.cube([x - 0.04 + shift, 1.4, side * 1.505], [x + 0.04 + shift, 3.45, side * 1.535], paint);
                }
                for y in [1.3f32, 3.52] {
                    b.cube([-1.2, y, side * 1.47], [3.0, y + 0.07, side * 1.54], steel);
                }
                // Small hatches high up.
                for x in [-3.8f32, 3.2] {
                    b.cube([x, 2.85, side * 1.4], [x + 0.75, 3.35, side * 1.45], worn(dim(c, 0.65), State::Whole, seed + 2));
                }
            }
        }
        Wagon::Tank => {
            let (y, r) = (2.68, 1.4);
            let skin = worn(if seed % 2 == 0 { [62.0, 62.0, 60.0] } else { c }, State::Whole, seed);
            b.drum([-half + 0.5, y, 0.0], [half - 0.5, y, 0.0], r, skin);
            for way in [-1.0f32, 1.0] {
                let x = way * (half - 0.5);
                b.drum([x, y, 0.0], [x + way * 0.2, y, 0.0], r * 0.86, skin);
                b.drum([x + way * 0.2, y, 0.0], [x + way * 0.32, y, 0.0], r * 0.55, skin);
                b.cube([way * 3.4, 1.3, -1.0], [way * 4.4, 1.62, 1.0], steel);
            }
            for x in [-3.2f32, 0.0, 3.2] {
                b.drum([x, y, 0.0], [x + 0.1, y, 0.0], r + 0.015, metal([50.0, 44.0, 38.0]));
            }
            b.drum([0.0, y + r - 0.05, 0.0], [0.0, y + r + 0.3, 0.0], 0.48, skin);
            b.drum([0.0, y + r + 0.3, 0.0], [0.0, y + r + 0.36, 0.0], 0.35, steel);
            // Ladders up both sides to the dome, and the spill of what it carried.
            for side in [-1.0f32, 1.0] {
                for x in [-0.72f32, -0.42] {
                    b.tube([x, 1.32, side * 1.5], [x, y + r - 0.1, side * 0.75], 0.022, steel);
                    b.tube([x, y + r - 0.1, side * 0.75], [x, y + r + 0.4, side * 0.5], 0.022, steel);
                }
                (0..7).for_each(|k| { let t = k as f32 / 7.0; b.tube([-0.72, 1.4 + t * (y + r - 1.6), side * (1.5 - 0.72 * t)], [-0.42, 1.4 + t * (y + r - 1.6), side * (1.5 - 0.72 * t)], 0.016, steel); });
                b.cube([0.15, y - 0.2, side * (r - 0.06)], [0.15 + dice.range_f32(0.2, 0.5), y + 0.75, side * (r + 0.004)], metal([30.0, 28.0, 24.0]));
            }
        }
    }
    // Rust and dirt in streaks.
    if kind != Wagon::Tank {
        for _ in 0..10 {
            let (x, side) = (dice.range_f32(-5.4, 5.2), if dice.below(2) == 0 { -1.0 } else { 1.0 });
            let y = dice.range_f32(1.4, 2.4);
            let z = if kind == Wagon::Open { 1.505 } else { 1.405 };
            b.cube([x, y, side * (z - 0.01)], [x + dice.range_f32(0.03, 0.12), y + dice.range_f32(0.2, 0.65), side * z], metal(mix(RUST, c, 0.3)));
        }
    }
}

pub(super) fn wagon_hull(kind: Wagon, c: C) -> Vec<Hull> {
    let mut all = vec![([-5.85, 1.1, -1.36], [5.85, 1.3, 1.36], STEEL)];
    match kind {
        Wagon::Open => {
            for side in [-1.0f32, 1.0] {
                all.push(([-5.8, 1.3, (side * 1.43).min(side * 1.49)], [5.8, 3.0, (side * 1.43).max(side * 1.49)], dim(c, 0.85)));
            }
        }
        Wagon::Closed => all.push(([-5.8, 1.3, -1.36], [5.8, 3.65, 1.36], dim(c, 0.85))),
        Wagon::Tank => all.push(([-5.35, 1.65, -0.98], [5.35, 3.7, 0.98], [60.0, 60.0, 58.0])),
    }
    all.push(([-5.0, 0.5, -0.9], [-2.8, 1.08, 0.9], STEEL));
    all.push(([2.8, 0.5, -0.9], [5.0, 1.08, 0.9], STEEL));
    all
}

/// A shunting engine: a long narrow hood, a cab at its back end, walkways with rails about them.
pub(super) fn locomotive(b: &mut Sketch, c: C, seed: u32) {
    let paint = worn(c, State::Whole, seed);
    let (shade, steel, dark) = (worn(dim(c, 0.75), State::Whole, seed + 1), metal(STEEL), metal([20.0, 20.0, 20.0]));
    let half = 6.4f32;
    bogie(b, -3.8);
    bogie(b, 3.8);
    underframe(b, half);
    b.drum([-1.6, 0.85, 0.0], [1.6, 0.85, 0.0], 0.52, steel);
    // Hazard bands on the beams at both ends.
    for way in [-1.0f32, 1.0] {
        b.cube([way * (half - 0.02), 1.02, -1.45], [way * (half + 0.03), 1.4, 1.45], metal([168.0, 138.0, 40.0]));
        for k in 0..6 {
            let z = -1.3 + k as f32 * 0.5;
            b.leaning([way * (half + 0.035), 1.21, z], [0.006, 0.24, 0.07], [[1.0, 0.0, 0.0], [0.0, 0.7, 0.71], [0.0, -0.71, 0.7]], dark);
        }
    }
    // The hood of the engine, with louvres and fans.
    b.cube([-2.5, 1.32, -0.92], [5.9, 3.05, 0.92], paint);
    for side in [-1.0f32, 1.0] {
        b.tube([-2.5, 3.02, side * 0.8], [5.85, 3.02, side * 0.8], 0.16, paint);
        for k in 0..6 {
            let x = -2.2 + k as f32 * 1.35;
            b.cube([x, 1.5, side * 0.9], [x + 1.15, 2.7, side * 0.935], shade);
            (0..4).for_each(|j| b.cube([x + 0.12, 1.75 + j as f32 * 0.18, side * 0.93], [x + 1.03, 1.82 + j as f32 * 0.18, side * 0.945], dark));
        }
    }
    for x in [2.2f32, 4.3] {
        b.drum([x, 3.1, 0.0], [x, 3.24, 0.0], 0.62, shade);
        b.drum([x, 3.24, 0.0], [x, 3.26, 0.0], 0.5, dark);
    }
    b.tube([0.0, 3.1, 0.35], [0.0, 3.7, 0.35], 0.17, metal([60.0, 50.0, 42.0]));
    b.cube([5.88, 1.6, -0.6], [5.93, 2.7, 0.6], dark);
    // The cab.
    b.cube([-5.6, 1.32, -1.38], [-2.5, 2.55, 1.38], paint);
    for x in [-5.6f32, -4.1, -2.65] {
        for side in [-1.0f32, 1.0] {
            b.cube([x, 2.55, side * 1.26], [x + 0.15, 3.75, side * 1.38], paint);
        }
    }
    for x in [-5.58f32, -2.58] {
        b.cube([x, 2.55, -0.06], [x + 0.06, 3.75, 0.06], paint);
    }
    b.cube([-5.75, 3.72, -1.46], [-2.35, 3.95, 1.46], shade);
    b.tube([-5.6, 3.88, 0.0], [-2.5, 3.88, 0.0], 0.28, shade);
    b.cube([-5.5, 2.55, -1.28], [-2.6, 3.72, 1.28], glass([46.0, 54.0, 60.0]));
    for side in [-1.0f32, 1.0] {
        b.cube([-4.0, 1.4, side * 1.37], [-3.15, 2.55, side * 1.4], shade);
        // Walkway, its posts and rail, and the steps.
        b.cube([-half, 1.32, side * 0.92], [half, 1.4, side * 1.48], steel);
        for k in 0..6 {
            let x = -2.2 + k as f32 * 1.68;
            b.tube([x, 1.4, side * 1.44], [x, 2.4, side * 1.44], 0.022, metal([168.0, 138.0, 40.0]));
        }
        b.tube([-2.2, 2.4, side * 1.44], [6.25, 2.4, side * 1.44], 0.022, metal([168.0, 138.0, 40.0]));
        for x in [-5.9f32, 5.75] {
            for y in [0.45f32, 0.8] {
                b.cube([x, y, side * 1.2], [x + 0.5, y + 0.05, side * 1.5], steel);
            }
            b.cube([x - 0.03, 0.45, side * 1.2], [x, 1.32, side * 1.24], steel);
        }
        for (x, out) in [(-half - 0.03, -1.0f32), (half + 0.03, 1.0)] {
            b.drum([x, 1.65, side * 0.8], [x + out * 0.06, 1.65, side * 0.8], 0.1, glass([196.0, 198.0, 180.0]));
        }
    }
    // The tank for its oil between the bogies.
    for side in [-1.0f32, 1.0] {
        b.cube([-1.7, 0.62, side * 0.5], [1.7, 1.08, side * 1.25], shade);
    }
}

pub(super) fn locomotive_hull(c: C) -> Vec<Hull> {
    let c = dim(c, 0.85);
    vec![([-6.35, 1.1, -1.38], [6.35, 1.36, 1.38], STEEL), ([-2.5, 1.36, -0.88], [5.85, 3.0, 0.88], c), ([-5.55, 1.36, -1.34], [-2.5, 2.52, 1.34], c), ([-4.9, 0.5, -0.9], [-2.7, 1.08, 0.9], STEEL), ([2.7, 0.5, -0.9], [4.9, 1.08, 0.9], STEEL)]
}

/// A length of line: sleepers in their bed of stones and two rails. It has no hull: one steps over it.
pub(super) fn rails(b: &mut Sketch, long: f32, seed: u32) {
    let mut dice = Rng::new(u64::from(seed) ^ 0x7261_696c);
    let half = long / 2.0;
    b.cube([-half, -0.04, -1.55], [half, 0.035, 1.55], of(Kind::Canvas, [92.0, 84.0, 72.0]));
    let n = (long / 0.62).floor().max(1.0) as u32;
    for k in 0..n {
        let x = -half + (k as f32 + 0.5) * long / n as f32;
        let (a, skew) = (dice.range_f32(-0.06, 0.06), dice.range_f32(-0.02, 0.02));
        let wood = of(Kind::Wood, [78.0, 62.0, 48.0].map(|v| v * dice.range_f32(0.8, 1.15)));
        beam(b, [x - skew, 0.05, -1.3 + a], [x + skew, 0.05, 1.3 + a], 0.25, 0.1, wood);
        for z in [-0.76f32, 0.76] {
            b.cube([x - 0.08, 0.09, z - 0.11], [x + 0.08, 0.115, z + 0.11], metal(mix(RUST, STEEL, 0.5)));
        }
    }
    let (rust, bright) = (metal(mix(RUST, STEEL, 0.35)), metal([138.0, 134.0, 128.0]));
    for z in [-0.76f32, 0.76] {
        b.cube([-half, 0.1, z - 0.07], [half, 0.125, z + 0.07], rust);
        b.cube([-half, 0.12, z - 0.012], [half, RAIL_TOP - 0.03, z + 0.012], rust);
        b.cube([-half, RAIL_TOP - 0.04, z - 0.035], [half, RAIL_TOP - 0.006, z + 0.035], rust);
        b.cube([-half, RAIL_TOP - 0.008, z - 0.027], [half, RAIL_TOP, z + 0.027], bright);
    }
}

/// The end of a line: bent rails that hold a beam with two buffers. Its face looks to -x.
pub(super) fn buffer_stop(b: &mut Sketch, c: C) {
    let (rust, beam_paint) = (metal(mix(RUST, STEEL, 0.35)), metal(c));
    for z in [-0.76f32, 0.76] {
        beam(b, [-0.75, 0.15, z], [0.05, 1.2, z], 0.12, 0.14, rust);
        beam(b, [1.0, 0.1, z], [0.05, 1.2, z], 0.12, 0.14, rust);
        b.cube([-0.9, 0.0, z - 0.09], [1.15, 0.16, z + 0.09], rust);
    }
    b.cube([-0.14, 0.98, -1.4], [0.12, 1.34, 1.4], beam_paint);
    for k in 0..5 {
        let z = -1.15 + k as f32 * 0.55;
        b.leaning([-0.148, 1.16, z], [0.006, 0.2, 0.08], [[1.0, 0.0, 0.0], [0.0, 0.75, 0.66], [0.0, -0.66, 0.75]], metal([30.0, 28.0, 26.0]));
    }
    for z in [-0.87f32, 0.87] {
        b.drum([-0.14, 1.17, z], [-0.48, 1.17, z], 0.08, rust);
        b.drum([-0.48, 1.17, z], [-0.55, 1.17, z], 0.19, metal([80.0, 64.0, 50.0]));
    }
}

/// A fork lift with its mast at the front.
pub(super) fn fork_lift(b: &mut Sketch, c: C, seed: u32) {
    let mut dice = Rng::new(u64::from(seed) ^ 0x666f_726b);
    let (paint, shade) = (worn(c, State::Whole, seed), worn(dim(c, 0.75), State::Whole, seed + 1));
    let (steel, dark) = (metal([62.0, 62.0, 62.0]), metal([24.0, 22.0, 20.0]));
    b.cube([-1.1, 0.3, -0.55], [0.6, 0.95, 0.55], paint);
    b.drum([-0.95, 0.72, -0.56], [-0.95, 0.72, 0.56], 0.44, paint);
    b.cube([-1.28, 0.3, -0.5], [-0.9, 1.0, 0.5], shade);
    b.cube([-1.0, 0.95, -0.5], [-0.25, 1.1, 0.5], shade);
    for side in [-1.0f32, 1.0] {
        wheel(b, 0.42, 0.33, side * 0.64, side, 0.33, 0.22, [150.0, 130.0, 60.0]);
        wheel(b, -0.88, 0.25, side * 0.6, side, 0.25, 0.18, [150.0, 130.0, 60.0]);
        b.cube([0.1, 0.62, side * 0.5], [0.75, 0.72, side * 0.66], shade);
        // The cage over the driver.
        b.tube([0.45, 0.9, side * 0.5], [0.3, 2.12, side * 0.48], 0.03, dark);
        b.tube([-0.95, 1.05, side * 0.5], [-0.82, 2.12, side * 0.48], 0.03, dark);
        b.tube([0.3, 2.12, side * 0.48], [-0.82, 2.12, side * 0.48], 0.03, dark);
        // The two rails of the mast.
        b.cube([0.72, 0.12, side * 0.3], [0.82, 2.25, side * 0.37], steel);
    }
    (0..4).for_each(|k| b.tube([0.28 - k as f32 * 0.36, 2.13, -0.48], [0.28 - k as f32 * 0.36, 2.13, 0.48], 0.022, dark));
    b.ball([-0.75, 2.2, 0.35], 0.06, glass([220.0, 140.0, 40.0]));
    // Seat and levers.
    b.cube([-0.75, 1.1, -0.22], [-0.35, 1.2, 0.22], dark);
    b.cube([-0.85, 1.15, -0.22], [-0.75, 1.6, 0.22], dark);
    b.tube([0.3, 0.9, 0.0], [0.12, 1.4, 0.0], 0.025, dark);
    b.drum([0.12, 1.4, 0.0], [0.1, 1.43, 0.0], 0.14, dark);
    // Cross bars of the mast, the ram, the carriage and the forks at a height of their own.
    let lift = if seed % 3 == 0 { dice.range_f32(0.4, 1.2) } else { 0.0 };
    for y in [0.4f32, 1.4, 2.2] {
        b.cube([0.74, y, -0.3], [0.8, y + 0.07, 0.3], steel);
    }
    b.tube([0.7, 0.3, 0.0], [0.7, 1.9, 0.0], 0.04, metal([170.0, 172.0, 170.0]));
    b.cube([0.82, 0.14 + lift, -0.52], [0.9, 0.62 + lift, 0.52], dark);
    for z in [-0.3f32, 0.3] {
        b.cube([0.9, 0.06 + lift, z - 0.06], [0.96, 0.66 + lift, z + 0.06], steel);
        b.cube([0.9, 0.04 + lift, z - 0.06], [1.95, 0.09 + lift, z + 0.06], steel);
    }
}

pub(super) fn fork_lift_hull(c: C) -> Vec<Hull> {
    vec![([-1.2, 0.32, -0.5], [0.55, 0.95, 0.5], dim(c, 0.8)), ([0.73, 0.15, -0.35], [0.81, 2.2, -0.31], STEEL), ([0.73, 0.15, 0.31], [0.81, 2.2, 0.35], STEEL)]
}

/// An excavator: tracks, a house that has turned, a boom in two arms and a bucket that rests on the ground.
pub(super) fn excavator(b: &mut Sketch, c: C, seed: u32) {
    let (paint, shade) = (worn(c, State::Whole, seed), worn(dim(c, 0.72), State::Whole, seed + 1));
    let (steel, dark) = (metal([58.0, 54.0, 50.0]), metal([24.0, 22.0, 20.0]));
    for side in [-1.0f32, 1.0] {
        track(b, -2.2, 2.2, 0.85, if side > 0.0 { 0.85 } else { -1.4 }, 0.55, 18);
        let face = side * 1.34;
        for x in [-1.75f32, 1.75] {
            b.drum([x, 0.43, side * 0.9], [x, 0.43, face], 0.33, steel);
            b.drum([x, 0.43, face], [x, 0.43, face + side * 0.05], 0.12, dark);
        }
        for x in [-0.9f32, 0.0, 0.9] {
            b.drum([x, 0.24, side * 0.9], [x, 0.24, face], 0.18, steel);
        }
        b.cube([-1.6, 0.4, side * 0.95], [1.6, 0.68, side * 1.25], dark);
    }
    b.cube([-1.0, 0.45, -0.9], [1.0, 0.85, 0.9], dark);
    b.drum([0.0, 0.85, 0.0], [0.0, 1.05, 0.0], 0.95, steel);
    // The house: engine and counterweight behind, the cab on the left before them.
    b.cube([-2.2, 1.05, -1.35], [0.2, 1.95, 1.35], paint);
    b.drum([-2.05, 1.05, -0.0], [-2.05, 1.95, 0.0], 0.62, shade);
    // The weight behind is rounded off and slopes to the deck.
    b.trapezoid([-2.62, -2.15], [-2.3, -2.15], 1.05, 1.9, -1.15, 1.15, shade);
    for side in [-1.0f32, 1.0] {
        b.tube([-2.46, 1.08, side * 1.12], [-2.22, 1.86, side * 1.12], 0.16, shade);
        b.drum([-2.63, 1.35, side * 0.72], [-2.5, 1.35, side * 0.72], 0.085, glass([150.0, 40.0, 30.0]));
    }
    b.tube([-2.64, 1.12, -0.95], [-2.64, 1.12, 0.95], 0.08, steel);
    b.cube([-2.35, 1.9, -1.15], [-0.6, 2.08, 0.2], paint);
    (0..5).for_each(|k| b.cube([-1.9 + k as f32 * 0.22, 1.25, 1.34], [-1.8 + k as f32 * 0.22, 1.75, 1.365], dark));
    b.tube([-1.7, 2.0, -0.8], [-1.7, 2.6, -0.8], 0.08, dark);
    b.cube([0.2, 1.05, 0.25], [1.5, 1.3, 1.35], paint);
    for (x, z) in [(0.22f32, 0.42f32), (0.22, 1.31), (1.4, 0.42), (1.4, 1.31)] {
        b.cube([x, 1.3, z - 0.035], [x + 0.08, 2.85, z + 0.035], paint);
    }
    b.cube([0.18, 2.82, 0.36], [1.52, 2.98, 1.37], paint);
    b.cube([0.28, 1.3, 0.45], [1.42, 2.82, 1.29], glass([50.0, 60.0, 66.0]));
    b.cube([0.2, 1.3, -1.35], [1.3, 1.6, -0.35], paint);
    // The edges of the house are rounded, its back is drawn round, and what a walker on it holds on to runs along it.
    for side in [-1.0f32, 1.0] {
        b.tube([-2.18, 1.93, side * 1.33], [0.18, 1.93, side * 1.33], 0.075, paint);
        b.tube([-2.18, 1.1, side * 1.33], [0.18, 1.1, side * 1.33], 0.07, shade);
        b.tube([-2.3, 1.05, side * 1.18], [-2.3, 1.9, side * 1.18], 0.17, shade);
        b.tube([-2.0, 2.32, side * 1.22], [-0.7, 2.32, side * 1.22], 0.016, steel);
        for x in [-2.0f32, -0.7] {
            b.tube([x, 1.95, side * 1.22], [x, 2.32, side * 1.22], 0.016, steel);
        }
    }
    // The roof of the cab and its lamps, the window frame, hoses to the rams, a step.
    b.tube([1.5, 2.9, 0.4], [1.5, 2.9, 1.33], 0.075, paint);
    b.tube([0.22, 2.9, 0.4], [0.22, 2.9, 1.33], 0.07, paint);
    b.cube([0.28, 2.05, 1.295], [1.42, 2.11, 1.31], paint);
    for z in [0.55f32, 1.2] {
        b.drum([1.52, 2.9, z], [1.6, 2.9, z], 0.065, metal([196.0, 198.0, 188.0]));
    }
    b.cube([0.3, 0.9, 1.35], [1.1, 0.96, 1.52], steel);
    let hose = rubber([26.0, 26.0, 26.0]);
    b.tube([0.75, 1.5, -0.38], [1.35, 2.75, -0.36], 0.024, hose);
    b.tube([1.35, 2.75, -0.36], [2.35, 3.25, -0.36], 0.024, hose);
    // Boom, stick and bucket: two arms of plate with their rams.
    let (foot, knee, wrist) = ([0.6, 1.25, -0.15], [2.6, 3.5, -0.15], [4.35, 1.15, -0.15]);
    let bend = [1.4, 3.1, -0.15];
    beam(b, foot, bend, 0.36, 0.42, paint);
    beam(b, bend, knee, 0.36, 0.4, paint);
    beam(b, knee, wrist, 0.28, 0.28, paint);
    for at in [foot, bend, knee, wrist] {
        b.drum([at[0], at[1], at[2] - 0.24], [at[0], at[1], at[2] + 0.24], 0.11, dark);
    }
    let ram = metal([180.0, 182.0, 180.0]);
    for z in [-0.42f32, 0.12] {
        b.tube([1.1, 1.2, z], [1.72, 2.2, z], 0.08, shade);
        b.tube([1.72, 2.2, z], [2.15, 2.9, z], 0.045, ram);
    }
    b.tube([2.0, 3.6, -0.15], [2.9, 3.65, -0.15], 0.075, shade);
    b.tube([2.9, 3.65, -0.15], [3.45, 2.75, -0.15], 0.042, ram);
    for z in [-0.36f32, 0.06] {
        b.tube([2.15, 3.3, z], [1.5, 3.25, z], 0.018, dark);
    }
    // The bucket: a curved back, two cheeks and teeth.
    let curve = [[4.4, 1.2], [4.9, 0.85], [4.95, 0.35], [4.6, 0.08], [3.95, 0.05]];
    curve.windows(2).for_each(|w| slant(b, w[0], w[1], -0.65, 0.35, 0.07, steel));
    for z in [-0.65f32, 0.29] {
        b.trapezoid([4.05, 4.92], [4.3, 4.6], 0.06, 0.9, z, z + 0.06, steel);
    }
    for k in 0..5 {
        let z = -0.55 + k as f32 * 0.2;
        b.limb([3.98, 0.06, z], [3.7, 0.01, z], 0.035, 0.012, metal([130.0, 120.0, 108.0]));
    }
}

pub(super) fn excavator_hull(c: C) -> Vec<Hull> {
    let c = dim(c, 0.8);
    vec![
        ([-2.1, 0.1, -1.36], [2.1, 0.8, -0.9], STEEL),
        ([-2.1, 0.1, 0.9], [2.1, 0.8, 1.36], STEEL),
        ([-2.45, 1.08, -1.3], [0.2, 1.9, 1.3], c),
        ([4.1, 0.1, -0.6], [4.75, 0.75, 0.3], STEEL),
    ]
}

/// A tower crane: a lattice mast `high`, a jib of `jib` before it along +x, a short one behind with its weights.
pub(super) fn tower_crane(b: &mut Sketch, high: f32, jib: f32, c: C, seed: u32) {
    let mut dice = Rng::new(u64::from(seed) ^ 0x6372_616e);
    let paint = metal(c);
    let (shade, stone, dark) = (metal(dim(c, 0.75)), of(Kind::Canvas, [128.0, 124.0, 112.0]), metal([28.0, 26.0, 24.0]));
    // Feet: a cross of beams with blocks on it.
    for (x, z) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        beam(b, [0.0, 0.25, 0.0], [x * 2.6, 0.25, z * 2.6], 0.35, 0.3, shade);
        b.cube([x * 2.6 - 0.45, 0.0, z * 2.6 - 0.45], [x * 2.6 + 0.45, 0.12, z * 2.6 + 0.45], stone);
    }
    for z in [-1.35f32, 0.65] {
        b.cube([-1.35, 0.4, z], [1.35, 1.25, z + 0.7], stone);
    }
    // The mast.
    let foot = |k: usize, y: f32| -> V { [[-0.7, 0.7, 0.7, -0.7][k], y, [-0.7, -0.7, 0.7, 0.7][k]] };
    lattice(b, &|k| foot(k, 0.4), &|k| foot(k, high), ((high - 0.4) / 2.4).round().clamp(1.0, 9.0) as u32, 0.07, 0.035, paint);
    // The turning head, the cab under the jib, the peak.
    b.cube([-1.0, high, -1.0], [1.0, high + 0.5, 1.0], shade);
    b.cube([0.75, high - 1.5, 0.75], [2.0, high + 0.1, 1.9], paint);
    b.cube([1.2, high - 1.25, 0.9], [2.03, high - 0.2, 1.93], glass([60.0, 72.0, 80.0]));
    let peak = [0.0, high + 5.0, 0.0];
    for (x, z) in [(-0.6f32, -0.6f32), (0.6, -0.6), (0.6, 0.6), (-0.6, 0.6)] {
        b.tube([x, high + 0.5, z], peak, 0.07, paint);
    }
    // The jib: three chords with their zigzag.
    let y = high + 0.65;
    for z in [-0.55f32, 0.55] {
        b.tube([0.8, y, z], [jib, y, z], 0.06, paint);
    }
    b.tube([0.8, y + 0.95, 0.0], [jib, y + 0.95, 0.0], 0.06, paint);
    let n = (jib / 2.2).round().clamp(4.0, 12.0) as u32;
    let step = (jib - 0.8) / n as f32;
    for k in 0..n {
        let x = 0.8 + k as f32 * step;
        for z in [-0.55f32, 0.55] {
            b.tube([x, y, z], [x + step / 2.0, y + 0.95, 0.0], 0.025, paint);
            b.tube([x + step / 2.0, y + 0.95, 0.0], [x + step, y, z], 0.025, paint);
        }
    }
    // Behind: a deck with weights, and the ties that hold both.
    let back = -jib * 0.3;
    for z in [-0.6f32, 0.6] {
        b.tube([-0.8, y, z], [back, y, z], 0.08, paint);
        b.tube([-0.8, y + 0.9, z], [back, y + 0.9, z], 0.022, paint);
    }
    for k in 0..4 {
        let x = back + k as f32 * 0.5;
        b.cube([x, y - 0.75, -0.55], [x + 0.42, y + 0.65, 0.55], stone);
    }
    b.tube(peak, [jib * 0.62, y + 0.98, 0.0], 0.025, dark);
    b.tube(peak, [back + 0.3, y + 0.1, 0.0], 0.03, dark);
    // The trolley with its hook.
    let out = jib * dice.range_f32(0.3, 0.85);
    let hang = high - dice.range_f32(4.0, high * 0.65);
    b.cube([out - 0.3, y - 0.25, -0.5], [out + 0.3, y - 0.08, 0.5], dark);
    for z in [-0.12f32, 0.12] {
        b.tube([out, y - 0.2, z], [out, hang + 0.5, 0.0], 0.014, dark);
    }
    b.cube([out - 0.2, hang + 0.2, -0.12], [out + 0.2, hang + 0.55, 0.12], metal([168.0, 138.0, 40.0]));
    b.tube([out, hang + 0.2, 0.0], [out, hang - 0.1, 0.0], 0.045, dark);
    b.tube([out, hang - 0.1, 0.0], [out + 0.18, hang - 0.02, 0.0], 0.04, dark);
}

pub(super) fn tower_crane_hull(high: f32, c: C) -> Vec<Hull> {
    let mut all = vec![([-1.3, 0.05, -1.3], [1.3, 1.2, -0.7], [128.0, 124.0, 112.0]), ([-1.3, 0.05, 0.7], [1.3, 1.2, 1.3], [128.0, 124.0, 112.0])];
    for x in [-0.74f32, 0.66] {
        for z in [-0.74f32, 0.66] {
            all.push(([x + 0.01, 1.2, z + 0.01], [x + 0.07, high, z + 0.07], c));
        }
    }
    all
}
