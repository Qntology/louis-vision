//! Cars, vans, lorries, buses and trams of no maker, each true in its measures. A thing here looks with its x forward, y up from the road it stands on and z
//! across. What is round is drawn round; the hull is two to four boxes that lie within the drawing, and none where glass is: rounds and looks go through windows.

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, Paint, V};
use super::outdoor_things::{beam, dim, glass, mix, rubber, slant, wheel, Hull, MUD, RUST, SOOT, Sketch};
use super::props::{metal, of};

type C = [f32; 3];

/// How a thing that drove has fared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Whole,
    /// Left to rust: tyres gone from some wheels or all, doors open, panes smashed.
    Wrecked,
    Burnt,
}

/// The shapes of small road vehicles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Hatchback,
    Saloon,
    Estate,
    Pickup,
    Van,
    Minibus,
}

/// What a lorry carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bed {
    Flat,
    Box,
    Tank,
}

/// The measures of a small vehicle, x from its middle.
struct Measures {
    long: f32,
    wide: f32,
    /// Lower edge of the doors, lower edge of the windows, top.
    sill: f32,
    belt: f32,
    roof: f32,
    wheel: f32,
    front_axle: f32,
    rear_axle: f32,
    /// Foot and head of the windscreen, head and foot of the rear window.
    screen: [f32; 2],
    back: [f32; 2],
}

impl Body {
    fn measures(self) -> Measures {
        let m = |long, wide, sill, belt, roof, wheel, front_axle, rear_axle, screen, back| Measures { long, wide, sill, belt, roof, wheel, front_axle, rear_axle, screen, back };
        match self {
            Body::Hatchback => m(4.0, 1.76, 0.26, 0.96, 1.48, 0.31, 1.28, -1.28, [0.98, 0.25], [-1.52, -1.94]),
            Body::Saloon => m(4.56, 1.78, 0.25, 0.94, 1.45, 0.31, 1.42, -1.33, [1.08, 0.35], [-0.72, -1.42]),
            Body::Estate => m(4.62, 1.78, 0.25, 0.95, 1.49, 0.31, 1.43, -1.34, [1.08, 0.33], [-2.0, -2.24]),
            Body::Pickup => m(5.24, 1.86, 0.36, 1.14, 1.82, 0.39, 1.7, -1.52, [1.28, 0.74], [-0.46, -0.6]),
            Body::Van => m(5.0, 2.0, 0.34, 1.22, 2.3, 0.34, 1.68, -1.42, [1.96, 1.38], [-2.44, -2.48]),
            Body::Minibus => m(5.0, 2.0, 0.34, 1.2, 2.28, 0.34, 1.68, -1.42, [1.96, 1.38], [-2.4, -2.47]),
        }
    }
}

/// How one car differs from the next, all from its number.
struct Lot {
    state: State,
    /// Which wheels have no tyre: front left, front right, rear left, rear right.
    bare: [bool; 4],
    /// So much lower it sits than on its tyres.
    drop: f32,
    open: [bool; 2],
    old: f32,
    seed: u32,
}

impl Lot {
    fn of(state: State, seed: u32) -> Lot {
        let mut dice = Rng::new(u64::from(seed) ^ 0x6361_7273);
        let lot = dice.below(4);
        let bare = match state {
            State::Whole => [false; 4],
            State::Burnt => [true; 4],
            State::Wrecked => [lot != 1, lot == 0 || lot == 2, lot == 0 || lot == 3, lot == 0],
        };
        let all = bare.iter().all(|b| *b);
        let open = [state == State::Wrecked && dice.next_f32() < 0.6, state != State::Whole && dice.next_f32() < 0.35];
        Lot { state, bare, drop: if all { 0.14 } else { 0.0 }, open, old: dice.next_f32(), seed }
    }

    fn dead(&self) -> bool {
        self.state != State::Whole
    }

    /// The paint of the body in this state.
    fn body(&self, c: C) -> Paint {
        // Old paint, the rust that takes it, and where it is bare.
        let patched = |a: C, b: C, bare: C| Paint { c: a, c2: b, c3: bare, kind: Kind::Weathered, seed: self.seed };
        match self.state {
            // Lacquer: one clean colour with a high shine.
            State::Whole => of(Kind::Lamp, c),
            State::Wrecked => patched(mix(c, [150.0, 142.0, 128.0], 0.22), [134.0, 70.0, 36.0], [128.0, 126.0, 120.0]),
            State::Burnt => patched([52.0, 46.0, 42.0], [142.0, 78.0, 40.0], [112.0, 104.0, 96.0]),
        }
    }
}

/// A wheel on its axle, or what is left of it: the bare rim on the ground's side of it.
fn road_wheel(b: &mut Sketch, x: f32, z: f32, side: f32, r: f32, bare: bool, drop: f32, rim: C) {
    if bare {
        let y = r - drop;
        b.drum([x, y, z - side * 0.14], [x, y, z - side * 0.03], r * 0.56, metal(mix(RUST, SOOT, 0.4)));
        b.drum([x, y, z - side * 0.05], [x, y, z - side * 0.015], r * 0.2, metal(SOOT));
        return;
    }
    wheel(b, x, r, z, side, r, 0.21, rim);
}

/// A car, van or pick-up.
pub(super) fn car(b: &mut Sketch, body: Body, c: C, state: State, seed: u32) {
    let (m, lot) = (body.measures(), Lot::of(state, seed));
    let (front, rear, w, d) = (m.long / 2.0, -m.long / 2.0, m.wide / 2.0, lot.drop);
    let (sill, belt, roof) = (m.sill - d, m.belt - d, m.roof - d);
    let paint = lot.body(c);
    let shade = lot.body(dim(c, 0.86));
    let trim = metal(if lot.dead() { [58.0, 48.0, 40.0] } else { [36.0, 37.0, 38.0] });
    let dark = metal([22.0, 22.0, 22.0]);
    let arch = m.wheel + 0.07;
    let van = matches!(body, Body::Van | Body::Minibus);
    let nose = if van { belt - 0.22 } else { belt - 0.17 };
    // The underside of the wheel wells, and the floor between them.
    b.cube([rear + 0.25, sill + 0.02, -(w - 0.27)], [front - 0.3, m.wheel * 2.0 + 0.08 - d, w - 0.27], dark);
    // The lower body, cut out over the wheels.
    let over = m.wheel * 2.0 + 0.05 - d;
    // Its nose leans back and its corners are drawn in.
    b.frustum([m.front_axle + arch, front - 0.03], [m.front_axle + arch, front - 0.13], [sill + 0.06, nose], [-w + 0.03, w - 0.03], [-w + 0.005, w - 0.005], paint);
    b.tube([front - 0.15, nose - 0.035, -w + 0.06], [front - 0.15, nose - 0.035, w - 0.06], 0.045, paint);
    b.cube([m.front_axle - arch, over, -w], [m.front_axle + arch, nose, w], paint);
    b.cube([m.rear_axle + arch, sill, -w], [m.front_axle - arch, belt, w], paint);
    let bed = body == Body::Pickup;
    let tail = if bed { belt + 0.02 } else { belt };
    if bed {
        // The load bed is open: a floor and three walls.
        let (f0, f1) = (rear + 0.03, m.back[1] - 0.05);
        for z in [-w, w - 0.09] {
            b.cube([f0, over, z], [f1, tail + 0.14, z + 0.09], paint);
            b.cube([f0, tail + 0.14, z - 0.005], [f1, tail + 0.19, z + 0.095], trim);
        }
        b.cube([f0, sill + 0.1, -w + 0.02], [f0 + 0.08, tail + 0.14, w - 0.02], shade);
        b.cube([f0, over - 0.06, -w + 0.08], [f1, over + 0.02, w - 0.08], trim);
        b.cube([f1, over, -w], [m.rear_axle + arch, belt, w], paint);
        b.cube([f1, sill, -w], [m.rear_axle - arch, over, w], paint);
        if !lot.dead() && seed % 2 == 0 {
            b.cube([f0 + 0.3, over + 0.02, -0.5], [f0 + 1.0, over + 0.35, 0.2], metal([96.0, 92.0, 70.0]));
        }
    } else {
        b.cube([m.rear_axle - arch, over, -w], [m.rear_axle + arch, tail, w], paint);
        b.frustum([rear + 0.07, m.rear_axle - arch], [rear + 0.11, m.rear_axle - arch], [sill + 0.08, tail], [-w + 0.03, w - 0.03], [-w + 0.005, w - 0.005], paint);
        b.tube([rear + 0.12, tail - 0.035, -w + 0.06], [rear + 0.12, tail - 0.035, w - 0.06], 0.045, paint);
        // The seam of the boot or the hatch.
        let x = rear + 0.07;
        for z in [-w + 0.38, w - 0.38] {
            b.cube([x - 0.006, sill + 0.34, z - 0.007], [x + 0.04, tail - 0.06, z + 0.007], dark);
        }
        b.cube([x - 0.006, sill + 0.34, -w + 0.38], [x + 0.04, sill + 0.355, w - 0.38], dark);
        b.cube([x - 0.012, tail - 0.2, -0.09], [x + 0.04, tail - 0.17, 0.09], trim);
    }
    // The bonnet falls to the nose.
    let cowl = m.screen[0];
    b.trapezoid([cowl - 0.35, front - 0.06], [cowl - 0.35, cowl + 0.04], nose, belt, -w + 0.02, w - 0.02, paint);
    // Rounded shoulders along the whole side, and the arches.
    for side in [-1.0f32, 1.0] {
        let z = side * (w - 0.035);
        b.tube([rear + 0.1, belt - 0.04, z], [cowl, belt - 0.04, z], 0.048, paint);
        b.tube([cowl, belt - 0.04, z], [front - 0.1, nose - 0.03, z], 0.046, paint);
        for x in [m.front_axle, m.rear_axle] {
            let at = |a: f32| [x + arch * a.cos(), m.wheel - d + arch * a.sin(), side * (w + 0.004)];
            (0..3).for_each(|k| beam(b, at(0.22 + k as f32 * 0.9), at(0.22 + (k + 1) as f32 * 0.9), 0.016, 0.055, trim));
        }
        // Road dirt along the sill; of a dead one the paint itself is foul there.
        if !lot.dead() {
            b.cube([m.rear_axle + arch, sill - 0.01, side * (w - 0.04)], [m.front_axle - arch, sill + 0.13, side * (w + 0.006)], metal(mix(dim(c, 0.6), MUD, 0.6)));
        }
    }
    // Bumpers, lamps, grille, plate without a word on it.
    let bumper = sill + 0.2;
    for (x, way) in [(front, 1.0f32), (rear, -1.0)] {
        if !(lot.state == State::Wrecked && way > 0.0 && seed % 3 == 0) {
            b.cube([x - way * 0.12, bumper - 0.13, -w + 0.12], [x + way * 0.045, bumper + 0.08, w - 0.12], trim);
            for side in [-1.0f32, 1.0] {
                b.limb([x - way * 0.05, bumper - 0.02, side * (w - 0.14)], [x - way * 0.3, bumper - 0.02, side * (w - 0.045)], 0.1, 0.07, trim);
            }
        }
        for side in [-1.0f32, 1.0] {
            let (lo, hi) = (side * (w - 0.42), side * (w - 0.09));
            let lamp = |c: C| if lot.dead() { dark } else { of(Kind::Lamp, c) };
            if way > 0.0 {
                let y = nose - 0.12;
                b.cube([front - 0.14, y - 0.075, lo.min(hi)], [front - 0.05, y + 0.055, lo.max(hi)], trim);
                b.cube([front - 0.14, y - 0.06, lo.min(hi) + 0.02], [front - 0.035, y + 0.04, lo.max(hi) - 0.09], lamp([206.0, 208.0, 198.0]));
                b.cube([front - 0.14, y - 0.06, side * (w - 0.16) - 0.035], [front - 0.035, y + 0.04, side * (w - 0.16) + 0.035], lamp([196.0, 128.0, 40.0]));
            } else {
                let y = tail - 0.17;
                b.cube([rear - 0.002, y - 0.08, lo.min(hi)], [rear + 0.12, y + 0.08, lo.max(hi)], lamp([156.0, 34.0, 26.0]));
                b.cube([rear - 0.01, y - 0.075, side * (w - 0.37) - 0.04], [rear + 0.1, y - 0.02, side * (w - 0.37) + 0.04], lamp([190.0, 188.0, 180.0]));
            }
        }
    }
    // The shade that stays under a car whatever the sky.
    b.cube([rear + 0.35, 0.0, -w + 0.2], [front - 0.35, 0.026, w - 0.2], of(Kind::Rubber, [46.0, 42.0, 36.0]));
    if van {
        b.cube([rear + 0.028, sill + 0.2, -0.008], [rear + 0.08, roof - 0.12, 0.008], dark);
        b.cube([rear - 0.004, belt - 0.22, -0.2], [rear + 0.08, belt - 0.185, -0.04], trim);
    }
    b.cube([front - 0.08, nose - 0.2, -0.34], [front - 0.03, nose - 0.05, 0.34], dark);
    (0..2).for_each(|k| b.cube([front - 0.05, nose - 0.16 + k as f32 * 0.06, -0.32], [front - 0.025, nose - 0.14 + k as f32 * 0.06, 0.32], metal([120.0, 122.0, 122.0])));
    b.cube([rear - 0.012, bumper - 0.03, -0.24], [rear + 0.04, bumper + 0.07, 0.24], metal([150.0, 150.0, 142.0]));
    b.cube([front + 0.03, bumper - 0.07, -0.24], [front + 0.056, bumper + 0.04, 0.24], metal([150.0, 150.0, 142.0]));
    b.tube([rear + 0.2, sill - 0.02, 0.45], [rear - 0.01, sill - 0.02, 0.45], 0.035, metal([70.0, 62.0, 54.0]));
    // Wheels.
    let rim = if lot.old < 0.4 { [142.0, 142.0, 138.0] } else { [86.0, 88.0, 92.0] };
    for (k, (x, side)) in [(m.front_axle, -1.0f32), (m.front_axle, 1.0), (m.rear_axle, -1.0), (m.rear_axle, 1.0)].into_iter().enumerate() {
        road_wheel(b, x, side * (w - 0.015), side, m.wheel, lot.bare[k], d, rim);
        if lot.bare[k] && lot.state == State::Wrecked && d == 0.0 {
            // Somebody took the wheel and left it on bricks.
            let brick = metal([128.0, 82.0, 62.0]);
            b.cube([x - 0.11, 0.0, side * (w - 0.32)], [x + 0.11, m.wheel - 0.1, side * (w - 0.14)], brick);
        }
    }
    cabin(b, body, &m, &lot, c, paint, belt, roof);
    // Where the doors shut, and their handles.
    let second = if body == Body::Pickup { m.back[1] + 0.03 } else { m.rear_axle + arch - 0.02 };
    let mid = if van { cowl - 1.25 } else { (cowl - 0.05 + second) / 2.0 };
    for (n, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let z = |out: f32| side * (w + out);
        for x in [cowl - 0.12, mid, second] {
            b.cube([x - 0.007, sill + 0.14, z(-0.01)], [x + 0.007, belt - 0.07, z(0.004)], dark);
        }
        for x in [mid + 0.14, second + 0.12] {
            if x < cowl - 0.2 {
                b.cube([x - 0.07, belt - 0.17, z(-0.01)], [x + 0.07, belt - 0.14, z(0.022)], trim);
            }
        }
        if lot.open[n] {
            // The front door swung out on its front edge; where it was one looks into the dark inside.
            let (hinge, long) = (cowl - 0.14, cowl - 0.14 - mid);
            b.cube([mid + 0.03, sill + 0.15, z(-0.01)], [hinge, belt - 0.05, z(0.008)], dark);
            let swing: f32 = 0.9 + 0.35 * lot.old;
            let end = [hinge - long * swing.cos(), side * (w + long * swing.sin())];
            let at = |t: f32, y: f32| [hinge + (end[0] - hinge) * t, y, side * w + (end[1] - side * w) * t];
            beam(b, at(0.0, (sill + belt) / 2.0), at(1.0, (sill + belt) / 2.0), 0.07, belt - sill - 0.06, shade);
            b.tube(at(0.04, belt), at(0.35, roof - 0.12), 0.025, shade);
            b.tube(at(0.35, roof - 0.12), at(0.95, roof - 0.14), 0.025, shade);
            b.tube(at(0.95, roof - 0.14), at(0.98, belt), 0.025, shade);
        }
        if !(lot.dead() && n == 1) {
            let y = belt + 0.07;
            b.tube([cowl - 0.16, y - 0.04, z(-0.06)], [cowl - 0.22, y, z(0.1)], 0.022, trim);
            b.cube([cowl - 0.3, y - 0.06, z(0.05)], [cowl - 0.19, y + 0.09, z(0.2)], if van { trim } else { shade });
            if !lot.dead() {
                b.cube([cowl - 0.305, y - 0.045, z(0.065)], [cowl - 0.298, y + 0.075, z(0.185)], glass([120.0, 130.0, 136.0]));
            }
        }
    }
    // Rust that has come through an old paint, here and there.
    if lot.state == State::Whole && lot.old > 0.55 {
        let mut dice = Rng::new(u64::from(seed) ^ 0x7275_7374);
        for _ in 0..4 {
            let (x, side) = (dice.range_f32(m.rear_axle + arch, m.front_axle - arch), if dice.below(2) == 0 { -1.0 } else { 1.0 });
            let (long, high) = (dice.range_f32(0.05, 0.16), dice.range_f32(0.02, 0.07));
            let y = sill + 0.14 + dice.next_f32() * 0.08;
            b.cube([x - long, y, side * (w - 0.01)], [x + long, y + high, side * (w + 0.008)], metal(mix(RUST, c, 0.35)));
        }
    }
}

/// What stands on the lower body: narrower above, panes between pillars; of a dead one the bare frame and the seats.
#[allow(clippy::too_many_arguments)]
fn cabin(b: &mut Sketch, body: Body, m: &Measures, lot: &Lot, c: C, paint: Paint, belt: f32, roof: f32) {
    let w = m.wide / 2.0;
    let van = matches!(body, Body::Van | Body::Minibus);
    let (low, high) = (w - 0.07, w - if van { 0.12 } else { 0.22 });
    let ([foot, head], [tail_head, tail_foot]) = (m.screen, m.back);
    // The roof with rounded edges. Of a dead one it has sunk in the middle.
    let sag = match lot.state { State::Whole => 0.0, State::Wrecked => 0.07, State::Burnt => 0.12 };
    if sag == 0.0 {
        b.cube([tail_head, roof - 0.07, -high], [head, roof, high], paint);
    } else {
        let middle = (tail_head + head) / 2.0 - 0.15;
        slant(b, [tail_head, roof - 0.035], [middle, roof - 0.035 - sag], -high, high, 0.06, paint);
        slant(b, [middle, roof - 0.035 - sag], [head, roof - 0.035], -high, high, 0.06, paint);
        // Soot that came out of the holes of the windows lies black above them.
        if lot.state == State::Burnt {
            for side in [-1.0f32, 1.0] {
                b.cube([head - 0.55, roof - 0.085, side * (high + 0.03)], [head - 0.08, roof - 0.01, side * (high + 0.052)], metal(SOOT));
            }
        }
        // Their glass lies about its foot.
        let mut dice = Rng::new(u64::from(lot.seed) ^ 0x676c_6173);
        for _ in 0..3 {
            let (x, side) = (dice.range_f32(tail_foot, foot), if dice.below(2) == 0 { -1.0 } else { 1.0 });
            let z = side * (w + dice.range_f32(0.05, 0.5));
            b.leaning([x, 0.012, z], [dice.range_f32(0.025, 0.08), 0.006, dice.range_f32(0.02, 0.05)], [[0.8, 0.0, 0.6], [0.0, 1.0, 0.0], [-0.6, 0.0, 0.8]], glass([150.0, 176.0, 180.0]));
        }
    }
    // The edges along it are straight only as long as it is.
    if !lot.dead() {
        for side in [-1.0f32, 1.0] {
            b.tube([tail_head + 0.02, roof - 0.045, side * high], [head - 0.02, roof - 0.045, side * high], 0.048, paint);
        }
    }
    b.tube([head - 0.02, roof - 0.045, -high], [head - 0.02, roof - 0.045, high], 0.048, paint);
    b.tube([tail_head + 0.02, roof - 0.045, -high], [tail_head + 0.02, roof - 0.045, high], 0.048, paint);
    // Pillars: before, between, behind.
    let mid = if van { foot - 1.25 } else if body == Body::Pickup { (head + tail_head) / 2.0 + 0.1 } else { (head + tail_head) / 2.0 + 0.12 };
    for side in [-1.0f32, 1.0] {
        let at = |x: f32, y: f32, t: f32| [x, y, side * (low + (high - low) * t)];
        b.tube(at(foot, belt, 0.0), at(head, roof - 0.05, 1.0), 0.028, paint);
        b.tube(at(mid, belt, 0.0), at(mid - 0.03, roof - 0.05, 1.0), 0.03, paint);
        b.tube(at(tail_foot, belt, 0.0), at(tail_head, roof - 0.05, 1.0), if body == Body::Saloon { 0.055 } else { 0.045 }, paint);
        if matches!(body, Body::Estate | Body::Minibus) {
            let x = tail_head * 0.55 + mid * 0.45 - 0.35;
            b.tube(at(x, belt, 0.0), at(x, roof - 0.05, 1.0), 0.026, paint);
        }
    }
    if body == Body::Van {
        // Behind the cab a panel van is closed, with pressed ribs.
        b.cube([tail_head - 0.02, belt - 0.02, -w + 0.04], [mid, roof - 0.04, w - 0.04], paint);
        for side in [-1.0f32, 1.0] {
            for k in 0..if lot.dead() { 1 } else { 2 } {
                let y = belt + 0.28 + k as f32 * 0.36;
                b.cube([tail_head + 0.15, y, side * (w - 0.05)], [mid - 0.16, y + 0.05, side * (w - 0.028)], lot.body(dim(c, 0.9)));
            }
        }
        b.cube([tail_head - 0.03, belt + 0.05, -0.006], [tail_head, roof - 0.15, 0.006], metal([24.0, 24.0, 24.0]));
    }
    if !lot.dead() {
        let pane = glass([44.0, 52.0, 58.0]);
        let back = if body == Body::Van { mid } else { tail_foot + 0.05 };
        let back_head = if body == Body::Van { mid } else { tail_head + 0.04 };
        // One body of glass that leans in on all sides: windscreen, side panes and rear window are its faces.
        b.frustum([back, foot - 0.02], [back_head, head], [belt - 0.02, roof - 0.065], [-low + 0.004, low - 0.004], [-high + 0.004, high - 0.004], pane);
        for z in [-0.35f32, 0.25] {
            b.tube([foot + 0.005, belt + 0.02, z], [foot - (foot - head) * 0.16 + 0.015, belt + (roof - belt) * 0.16, z + 0.4], 0.009, metal([20.0, 20.0, 20.0]));
        }
        // A rail or an aerial, as the car may have.
        if matches!(body, Body::Estate) || lot.seed % 5 == 0 {
            for side in [-1.0f32, 1.0] {
                b.tube([tail_head + 0.2, roof + 0.045, side * (high - 0.1)], [head - 0.2, roof + 0.045, side * (high - 0.1)], 0.018, metal([60.0, 62.0, 64.0]));
                for x in [tail_head + 0.24, head - 0.24] {
                    b.tube([x, roof - 0.03, side * (high - 0.1)], [x, roof + 0.045, side * (high - 0.1)], 0.016, metal([40.0, 40.0, 40.0]));
                }
            }
        }
    } else {
        // Seats and a wheel to steer with stand in the open.
        let seat = metal(if lot.state == State::Burnt { [40.0, 34.0, 30.0] } else { [70.0, 62.0, 52.0] });
        let x = foot - 1.0;
        for z in [-0.42f32, 0.42] {
            b.cube([x - 0.2, belt - 0.3, z - 0.24], [x + 0.25, belt - 0.16, z + 0.24], seat);
            beam(b, [x - 0.2, belt - 0.2, z], [x - 0.36, belt + 0.28, z], 0.48, 0.1, seat);
        }
        let hub = [foot - 0.42, belt + 0.07, -0.4];
        let rim = |k: usize| { let a = k as f32 * std::f32::consts::TAU / 8.0; [hub[0] - 0.08 * a.sin(), hub[1] + 0.17 * a.sin(), hub[2] + 0.19 * a.cos()] };
        (0..8).for_each(|k| b.tube(rim(k), rim(k + 1), 0.018, metal([26.0, 24.0, 22.0])));
        // Splinters of the panes still in their frames.
        let mut dice = Rng::new(u64::from(lot.seed) ^ 0x7061_6e65);
        for _ in 0..2 {
            let (z, reach) = (dice.range_f32(-high + 0.08, high - 0.08), dice.range_f32(0.04, 0.16));
            let tall = (roof - belt).max(0.1);
            slant(b, [foot, belt], [foot - (foot - head) * reach / tall, belt + reach], z - 0.04, z + dice.range_f32(0.0, 0.08), 0.008, glass([96.0, 110.0, 112.0]));
        }
    }
}

pub(super) fn car_hull(body: Body, c: C, state: State, seed: u32) -> Vec<Hull> {
    let (m, lot) = (body.measures(), Lot::of(state, seed));
    let (front, rear, w, d) = (m.long / 2.0, -m.long / 2.0, m.wide / 2.0, lot.drop);
    let (arch, c) = (m.wheel + 0.1, match state { State::Whole => dim(c, 0.85), State::Wrecked => mix(c, RUST, 0.6), State::Burnt => [56.0, 46.0, 40.0] });
    let nose = m.belt - d - 0.24;
    let top = if body == Body::Van { m.roof - d - 0.14 } else { m.belt - d - 0.08 };
    let mut all = vec![
        ([m.rear_axle + arch, m.sill - d + 0.05, -w + 0.04], [m.front_axle - arch, m.belt - d - 0.06, w - 0.04], c),
        ([m.front_axle - arch, m.sill - d + 0.1, -w + 0.3], [front - 0.14, nose, w - 0.3], c),
    ];
    // Behind: of a pick-up the floor of the bed only, of a panel van the whole closed body.
    match body {
        Body::Pickup => all.push(([rear + 0.12, m.sill - d + 0.14, -w + 0.3], [m.rear_axle + arch, m.wheel * 2.0 - d, w - 0.3], c)),
        Body::Van => {
            all.push(([rear + 0.12, m.sill - d + 0.14, -w + 0.3], [m.rear_axle + arch, m.belt - d - 0.06, w - 0.3], c));
            all.push(([m.back[0] + 0.05, m.belt - d - 0.06, -w + 0.08], [m.screen[0] - 1.3, top, w - 0.08], c));
        }
        _ => all.push(([rear + 0.12, m.sill - d + 0.14, -w + 0.3], [m.rear_axle + arch, m.belt - d - 0.08, w - 0.3], c)),
    }
    all
}

/// The cab of a lorry or of another heavy thing: its front at `front`, on a floor `low` high.
fn lorry_cab(b: &mut Sketch, front: f32, low: f32, c: C, lot: &Lot) {
    let (paint, dark, trim) = (lot.body(c), metal([22.0, 22.0, 22.0]), metal([40.0, 42.0, 44.0]));
    let (back, w, belt, roof) = (front - 2.1, 1.22, low + 0.95, low + 2.0);
    b.cube([back, low, -w], [front - 0.05, belt, w], paint);
    // Above the belt: pillars, the roof, and what is behind the seats.
    b.cube([back, belt, -w], [back + 0.55, roof, w], paint);
    b.cube([back, roof - 0.12, -w + 0.03], [front - 0.28, roof + 0.02, w - 0.03], paint);
    b.tube([front - 0.28, roof - 0.05, -w + 0.1], [front - 0.28, roof - 0.05, w - 0.1], 0.08, paint);
    for side in [-1.0f32, 1.0] {
        let z = side * (w - 0.07);
        b.tube([back + 0.1, roof - 0.04, z], [front - 0.3, roof - 0.04, z], 0.065, paint);
        b.tube([front - 0.08, belt, z], [front - 0.28, roof - 0.07, z], 0.065, paint);
        b.tube([back + 1.25, belt, z], [back + 1.23, roof - 0.1, z], 0.05, paint);
        // Door, handle, step and mirror on its arm.
        for x in [back + 0.55, front - 0.35] {
            b.cube([x - 0.008, low + 0.06, side * (w - 0.01)], [x + 0.008, belt - 0.03, side * (w + 0.005)], dark);
        }
        b.cube([back + 0.65, belt - 0.16, side * (w - 0.01)], [back + 0.85, belt - 0.12, side * (w + 0.025)], trim);
        b.cube([front - 0.95, low - 0.33, side * (w - 0.3)], [front - 0.4, low - 0.28, side * (w - 0.02)], trim);
        b.tube([front - 0.2, belt + 0.1, z], [front + 0.06, belt + 0.16, side * (w + 0.2)], 0.018, trim);
        b.tube([front - 0.25, roof - 0.2, z], [front + 0.06, belt + 0.72, side * (w + 0.2)], 0.018, trim);
        b.cube([front + 0.02, belt + 0.12, side * (w + 0.12)], [front + 0.1, belt + 0.72, side * (w + 0.28)], trim);
        // Lamps in the bumper.
        let lens = if lot.dead() { dark } else { glass([196.0, 198.0, 190.0]) };
        b.cube([front + 0.08, low - 0.2, side * (w - 0.45)], [front + 0.115, low - 0.06, side * (w - 0.15)], lens);
    }
    b.cube([front - 0.15, low - 0.28, -w - 0.01], [front + 0.1, low + 0.02, w + 0.01], trim);
    b.cube([front - 0.08, low + 0.2, -0.75], [front - 0.035, low + 0.66, 0.75], dark);
    (0..4).for_each(|k| b.cube([front - 0.06, low + 0.25 + k as f32 * 0.1, -0.7], [front - 0.02, low + 0.28 + k as f32 * 0.1, 0.7], metal([112.0, 114.0, 114.0])));
    if !lot.dead() {
        let pane = glass([44.0, 52.0, 58.0]);
        b.trapezoid([back + 0.5, front - 0.12], [back + 0.5, front - 0.3], belt - 0.01, roof - 0.1, -w + 0.06, w - 0.06, pane);
        slant(b, [front - 0.08, belt + 0.01], [front - 0.27, roof - 0.12], -w + 0.08, w - 0.08, 0.03, pane);
        b.cube([front - 0.15, belt, -0.025], [front - 0.09, roof - 0.5, 0.025], paint);
        for z in [-0.6f32, 0.3] {
            b.tube([front - 0.055, belt + 0.03, z], [front - 0.12, belt + 0.4, z + 0.45], 0.012, dark);
        }
    } else {
        b.cube([back + 0.55, belt - 0.02, -w + 0.15], [back + 0.7, belt + 0.5, w - 0.15], metal([46.0, 40.0, 34.0]));
        for z in [-0.6f32, 0.6] {
            b.cube([back + 0.7, belt, z - 0.25], [back + 1.1, belt + 0.14, z + 0.25], metal([50.0, 42.0, 34.0]));
        }
    }
}

const LORRY_WHEEL: f32 = 0.52;

/// A lorry of seven and a half metres: flat with boards, a closed box, or a tank.
pub(super) fn lorry(b: &mut Sketch, bed: Bed, c: C, state: State, seed: u32) {
    let lot = Lot::of(state, seed);
    let mut dice = Rng::new(u64::from(seed) ^ 0x6c6f_7272);
    let (front, rear) = (3.7f32, -3.7f32);
    let frame = metal([34.0, 34.0, 34.0]);
    let d = lot.drop;
    for z in [-0.48f32, 0.4] {
        b.cube([rear + 0.1, 0.72 - d, z], [front - 0.5, 0.98 - d, z + 0.08], frame);
    }
    lorry_cab(b, front, 1.02 - d, c, &lot);
    let rim = [96.0, 98.0, 96.0];
    for (k, x) in [2.55f32, -1.5, -2.75].into_iter().enumerate() {
        b.tube([x, LORRY_WHEEL - d, -1.0], [x, LORRY_WHEEL - d, 1.0], 0.07, frame);
        for side in [-1.0f32, 1.0] {
            let bare = lot.bare[(k.min(1)) * 2 + usize::from(side > 0.0)];
            if bare {
                road_wheel(b, x, side * 1.18, side, LORRY_WHEEL, true, d, rim);
            } else {
                wheel(b, x, LORRY_WHEEL, side * 1.2, side, LORRY_WHEEL, 0.3, rim);
            }
        }
    }
    // Mudguards over the rear pair, flaps behind them.
    for side in [-1.0f32, 1.0] {
        b.cube([-3.35, 1.08 - d, side * 0.8], [-0.9, 1.13 - d, side * 1.24], frame);
        b.cube([-3.42, 0.45 - d, side * 0.82], [-3.39, 1.08 - d, side * 1.22], rubber([30.0, 30.0, 30.0]));
    }
    // The tank for fuel, a box of tools, the exhaust.
    b.drum([0.1, 0.72 - d, 0.86], [1.25, 0.72 - d, 0.86], 0.29, metal([92.0, 96.0, 96.0]));
    b.cube([0.2, 0.5 - d, -1.15], [1.1, 0.96 - d, -0.65], frame);
    b.tube([1.6, 0.85 - d, -0.75], [1.6, 2.7 - d, -0.75], 0.07, metal([86.0, 72.0, 60.0]));
    b.cube([rear, 0.55 - d, -1.1], [rear + 0.1, 0.72 - d, 1.1], frame);
    for side in [-1.0f32, 1.0] {
        b.cube([rear - 0.02, 0.57 - d, side * 0.75], [rear, 0.69 - d, side * 1.05], if lot.dead() { frame } else { glass([118.0, 34.0, 28.0]) });
    }
    let (x0, x1, floor) = (rear, 1.42f32, 1.18 - d);
    let faded = |c: C, k: f32| lot.body(dim(c, k));
    match bed {
        Bed::Flat => {
            b.cube([x0, floor - 0.14, -1.24], [x1, floor, 1.24], lot.body([112.0, 90.0, 64.0]));
            b.cube([x1 - 0.08, floor, -1.24], [x1, floor + 1.0, 1.24], faded(c, 0.8));
            // Boards in three sections, between stakes; one side may hang down.
            let hangs = if dice.next_f32() < 0.3 || lot.dead() { dice.below(6) as i32 } else { -1 };
            for (n, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                for k in 0..3 {
                    let (a, e) = (x0 + k as f32 * 1.68, x0 + (k + 1) as f32 * 1.68 - 0.09);
                    let down = hangs == (n * 3 + k) as i32;
                    let (y0, y1) = if down { (floor - 0.62, floor - 0.06) } else { (floor, floor + 0.56) };
                    for j in 0..3 {
                        let y = y0 + (y1 - y0) * j as f32 / 3.0;
                        b.cube([a, y + 0.008, side * 1.2], [e, y + (y1 - y0) / 3.0 - 0.008, side * if down { 1.29 } else { 1.26 }], faded(c, 0.72 + 0.1 * dice.next_f32()));
                    }
                }
                for k in 0..4 {
                    let x = (x0 + k as f32 * 1.68 - 0.06).max(x0);
                    b.cube([x, floor, side * 1.17], [x + 0.08, floor + 0.62, side * 1.27], frame);
                }
            }
            b.cube([x0, floor, -1.22], [x0 + 0.06, floor + 0.56, 1.22], faded(c, 0.76));
            // What was left on it.
            if !lot.dead() || dice.next_f32() < 0.5 {
                for k in 0..dice.below(3) {
                    let x = x0 + 0.7 + k as f32 * 1.4;
                    b.cube([x, floor, -0.8], [x + 0.9, floor + 0.5 + 0.2 * dice.next_f32(), 0.5], metal([124.0, 104.0, 72.0]));
                }
            }
        }
        Bed::Box => {
            let (y0, y1) = (floor, 3.42 - d);
            let skin = if seed % 2 == 0 { [150.0, 150.0, 142.0] } else { mix(c, [150.0, 148.0, 138.0], 0.55) };
            b.cube([x0 + 0.02, y0, -1.23], [x1 - 0.02, y1, 1.23], lot.body(skin));
            for side in [-1.0f32, 1.0] {
                for y in [y0, y1 - 0.08] {
                    b.cube([x0, y, side * 1.21], [x1, y + 0.08, side * 1.255], frame);
                }
                for k in 0..=8 {
                    let x = x0 + k as f32 * (x1 - x0 - 0.05) / 8.0;
                    b.cube([x, y0, side * 1.22], [x + 0.05, y1, side * if k % 8 == 0 { 1.258 } else { 1.244 }], faded(skin, 0.82));
                }
                // The doors behind: rods and hinges.
                b.cube([x0 - 0.025, y0 + 0.05, side * 0.35], [x0 + 0.03, y1 - 0.08, side * 0.39], frame);
                b.cube([x0 - 0.035, y0 + 0.9, side * 0.2], [x0 + 0.02, y0 + 0.95, side * 0.4], frame);
                (0..3).for_each(|k| b.cube([x0 - 0.012, y0 + 0.25 + k as f32 * 0.8, side * 1.05], [x0 + 0.03, y0 + 0.33 + k as f32 * 0.8, side * 1.23], frame));
            }
            b.cube([x0 + 0.005, y0, -0.012], [x0 + 0.03, y1, 0.012], frame);
        }
        Bed::Tank => {
            let (y, r) = (floor + 0.86, 0.9);
            let skin = if seed % 2 == 0 { [140.0, 140.0, 132.0] } else { c };
            b.drum([x0 + 0.4, y, 0.0], [x1 - 0.4, y, 0.0], r, lot.body(skin));
            for (x, way) in [(x0 + 0.4, -1.0f32), (x1 - 0.4, 1.0)] {
                b.drum([x, y, 0.0], [x + way * 0.12, y, 0.0], r * 0.86, lot.body(skin));
                b.drum([x + way * 0.12, y, 0.0], [x + way * 0.2, y, 0.0], r * 0.6, lot.body(skin));
            }
            for x in [x0 + 0.7, -1.15, x1 - 0.75] {
                b.drum([x, y, 0.0], [x + 0.09, y, 0.0], r + 0.016, faded(skin, 0.7));
                b.cube([x - 0.03, floor - 0.1, -0.75], [x + 0.12, y - 0.55, 0.75], frame);
            }
            for x in [-2.2f32, -0.2] {
                b.drum([x, y + r - 0.03, 0.0], [x, y + r + 0.13, 0.0], 0.27, faded(skin, 0.8));
            }
            b.cube([x0 + 0.4, y + r - 0.02, -0.42], [x1 - 0.4, y + r + 0.015, -0.18], frame);
            // A ladder at its end and the hose along its side.
            for z in [0.3f32, 0.62] {
                b.tube([x0 + 0.17, floor - 0.2, z], [x0 + 0.17, y + r + 0.15, z], 0.018, frame);
            }
            (0..6).for_each(|k| b.tube([x0 + 0.17, floor + k as f32 * 0.31, 0.3], [x0 + 0.17, floor + k as f32 * 0.31, 0.62], 0.014, frame));
            b.tube([x0 + 0.4, floor + 0.05, 1.05], [x1 - 0.5, floor + 0.05, 1.05], 0.09, rubber([32.0, 34.0, 30.0]));
        }
    }
    // Rust runs down an old one.
    for _ in 0..if lot.dead() { 0 } else { 6 } {
        let (x, side) = (dice.range_f32(front - 2.0, front - 0.5), if dice.below(2) == 0 { -1.0 } else { 1.0 });
        let y = 1.05 + dice.next_f32() * 0.2;
        b.cube([x, y, side * 1.21], [x + 0.02 + 0.08 * dice.next_f32(), y + 0.05 + 0.25 * dice.next_f32(), side * 1.226], metal(mix(RUST, c, 0.45)));
    }
}

pub(super) fn lorry_hull(bed: Bed, c: C, state: State, seed: u32) -> Vec<Hull> {
    let (d, c) = (Lot::of(state, seed).drop, match state { State::Whole => dim(c, 0.85), State::Wrecked => mix(c, RUST, 0.6), State::Burnt => [56.0, 46.0, 40.0] });
    let cab = ([1.62, 1.02 - d, -1.18], [3.6, 1.93 - d, 1.18], c);
    let behind = ([1.62, 1.93 - d, -1.18], [2.1, 2.9 - d, 1.18], c);
    let frame = ([-3.6, 0.74 - d, -0.46], [1.62, 1.0 - d, 0.46], [40.0, 40.0, 40.0]);
    let load = match bed {
        Bed::Flat => ([-3.65, 1.05 - d, -1.22], [1.4, 1.17 - d, 1.22], [96.0, 80.0, 60.0]),
        Bed::Box => ([-3.65, 1.19 - d, -1.21], [1.38, 3.4 - d, 1.21], [140.0, 140.0, 132.0]),
        Bed::Tank => ([-3.25, 1.42 - d, -0.62], [0.98, 2.68 - d, 0.62], c),
    };
    vec![cab, behind, frame, load]
}

/// A town bus of eleven and a half metres, its doors on the side of +z.
pub(super) fn bus(b: &mut Sketch, c: C, state: State, seed: u32) {
    let lot = Lot::of(state, seed);
    let d = lot.drop;
    let (paint, low) = (lot.body(c), lot.body(dim(c, 0.7)));
    let cream = lot.body(mix(c, [176.0, 170.0, 152.0], 0.7));
    let (dark, trim) = (metal([22.0, 22.0, 22.0]), metal([44.0, 46.0, 48.0]));
    let (front, rear, w) = (5.75f32, -5.75f32, 1.27f32);
    let (floor, belt, head, roof) = (0.38 - d, 1.32 - d, 2.52 - d, 3.02 - d);
    let axles = [3.1f32, -3.0];
    b.cube([rear + 0.3, floor, -0.95], [front - 0.3, 1.2 - d, 0.95], dark);
    // The lower wall, cut out over the wheels.
    let mut from = rear + 0.06;
    for x in [axles[1], axles[0]] {
        b.cube([from, floor, -w], [x - 0.62, belt, w], paint);
        b.cube([x - 0.62, 1.12 - d, -w], [x + 0.62, belt, w], paint);
        from = x + 0.62;
    }
    b.cube([from, floor, -w], [front - 0.06, belt, w], paint);
    b.cube([rear + 0.04, belt - 0.1, -w - 0.008], [front - 0.04, belt - 0.02, w + 0.008], cream);
    b.cube([rear + 0.04, floor, -w - 0.004], [front - 0.04, floor + 0.16, w + 0.004], low);
    // The roof, with rounded edges and boxes on it.
    b.cube([rear + 0.06, head, -w + 0.04], [front - 0.12, roof - 0.08, w - 0.04], cream);
    b.cube([rear + 0.2, roof - 0.1, -w + 0.22], [front - 0.35, roof, w - 0.22], cream);
    for side in [-1.0f32, 1.0] {
        b.tube([rear + 0.2, roof - 0.18, side * (w - 0.16)], [front - 0.35, roof - 0.18, side * (w - 0.16)], 0.16, cream);
        for x in [rear + 0.09, front - 0.15] {
            b.tube([x, floor + 0.06, side * (w - 0.1)], [x, roof - 0.2, side * (w - 0.1)], 0.1, paint);
        }
        // Pillars of the windows.
        for k in 1..8 {
            let x = rear + 0.25 + k as f32 * 1.38;
            b.cube([x - 0.045, belt, side * (w - 0.07)], [x + 0.045, head, side * (w - 0.005)], trim);
        }
    }
    b.cube([-1.6, roof - 0.04, -0.6], [0.2, roof + 0.14, 0.6], metal([120.0, 120.0, 114.0]));
    // Windows: dark glass, or empty frames with seats.
    if !lot.dead() {
        let pane = glass([46.0, 54.0, 60.0]);
        b.cube([rear + 0.1, belt, -w + 0.04], [front - 0.4, head, w - 0.04], pane);
        slant(b, [front - 0.09, belt], [front - 0.2, head + 0.02], -w + 0.12, w - 0.12, 0.04, pane);
        b.cube([front - 0.4, belt, -w + 0.12], [front - 0.22, head, w - 0.12], pane);
        b.cube([front - 0.16, head - 0.02, -0.03], [front - 0.1, belt, 0.03], trim);
        for z in [-0.75f32, 0.35] {
            b.tube([front - 0.07, belt + 0.02, z], [front - 0.12, belt + 0.6, z + 0.5], 0.014, dark);
        }
    } else {
        let seat = metal([58.0, 48.0, 40.0]);
        for k in 0..9 {
            let x = rear + 0.9 + k as f32 * 1.05;
            for z in [-0.75f32, 0.75] {
                if z < 0.0 || !(-1.2..=0.4).contains(&x) {
                    beam(b, [x, 1.2 - d, z], [x - 0.1, 1.78 - d, z], 0.8, 0.07, seat);
                }
            }
        }
        b.cube([rear + 0.1, 1.15 - d, -w + 0.05], [front - 0.3, 1.24 - d, w - 0.05], seat);
        for side in [-1.0f32, 1.0] {
            b.cube([rear + 0.06, belt, side * (w - 0.1)], [rear + 0.16, head, side * (w - 0.02)], paint);
        }
    }
    // Two doors of two leaves each.
    for x in [4.35f32, -0.55] {
        b.cube([x - 0.66, floor + 0.02, w - 0.02], [x + 0.66, head - 0.06, w + 0.012], trim);
        if !lot.dead() {
            for a in [-0.6f32, 0.04] {
                b.cube([x + a, floor + 0.14, w + 0.005], [x + a + 0.56, head - 0.14, w + 0.022], glass([40.0, 48.0, 54.0]));
            }
        } else {
            b.cube([x - 0.6, floor + 0.08, w + 0.005], [x + 0.6, head - 0.12, w + 0.016], dark);
        }
    }
    // The box for the number of the line, empty; lamps, bumpers, mirrors.
    b.cube([front - 0.18, head + 0.06, -0.7], [front - 0.085, head + 0.32, 0.7], dark);
    for (x, way) in [(front, 1.0f32), (rear, -1.0)] {
        b.cube([x - way * 0.18, floor, -w + 0.08], [x + way * 0.04, floor + 0.28, w - 0.08], trim);
        for side in [-1.0f32, 1.0] {
            let lens = if lot.dead() { dark } else if way > 0.0 { glass([196.0, 198.0, 190.0]) } else { glass([118.0, 34.0, 28.0]) };
            b.cube([x - way * 0.08, floor + 0.38, side * 0.72], [x - way * 0.045, floor + 0.56, side * 1.05], lens);
        }
    }
    for side in [-1.0f32, 1.0] {
        b.tube([front - 0.2, head + 0.05, side * (w - 0.1)], [front + 0.35, head - 0.1, side * (w + 0.12)], 0.025, trim);
        b.cube([front + 0.31, head - 0.5, side * (w + 0.04)], [front + 0.4, head - 0.06, side * (w + 0.22)], trim);
    }
    b.cube([rear - 0.02, 1.35 - d, -0.7], [rear + 0.08, 1.95 - d, 0.7], low);
    (0..5).for_each(|k| b.cube([rear - 0.035, 1.42 - d + k as f32 * 0.1, -0.6], [rear, 1.45 - d + k as f32 * 0.1, 0.6], dark));
    for (k, x) in axles.into_iter().enumerate() {
        for side in [-1.0f32, 1.0] {
            let bare = lot.bare[k * 2 + usize::from(side > 0.0)];
            if bare {
                road_wheel(b, x, side * 1.24, side, 0.5, true, d, [130.0, 130.0, 126.0]);
            } else {
                wheel(b, x, 0.5, side * 1.25, side, 0.5, 0.3, [130.0, 130.0, 126.0]);
            }
        }
    }
    if lot.state != State::Burnt {
        let mut dice = Rng::new(u64::from(seed) ^ 0x0062_7573);
        for _ in 0..8 {
            let (x, side) = (dice.range_f32(-2.2, 2.2), if dice.below(2) == 0 { -1.0 } else { 1.0 });
            let y = floor + 0.17 + dice.next_f32() * 0.2;
            b.cube([x, y, side * (w - 0.01)], [x + 0.03 + 0.2 * dice.next_f32(), y + 0.04 + 0.2 * dice.next_f32(), side * (w + 0.007)], metal(mix(RUST, c, 0.4)));
        }
    }
}

pub(super) fn bus_hull(c: C, state: State, seed: u32) -> Vec<Hull> {
    let (d, c) = (Lot::of(state, seed).drop, match state { State::Whole => dim(c, 0.85), State::Wrecked => mix(c, RUST, 0.6), State::Burnt => [56.0, 46.0, 40.0] });
    vec![
        ([-2.3, 0.4 - d, -1.22], [2.4, 1.28 - d, 1.22], c),
        ([-5.65, 0.4 - d, -1.22], [-3.72, 1.28 - d, 1.22], c),
        ([3.82, 0.4 - d, -1.22], [5.65, 1.28 - d, 1.22], c),
        ([-5.4, 2.55 - d, -1.1], [5.4, 2.92 - d, 1.1], c),
    ]
}

/// A tram car of fourteen metres with its pantograph. It stands on its rails: wheels down to 0.18.
pub(super) fn tram(b: &mut Sketch, c: C, state: State, seed: u32) {
    let lot = Lot::of(state, seed);
    let (paint, cream) = (lot.body(c), lot.body([168.0, 160.0, 136.0]));
    let (dark, trim) = (metal([22.0, 22.0, 22.0]), metal([48.0, 48.0, 48.0]));
    let (w, floor, belt, head, roof) = (1.2f32, 0.75f32, 1.65f32, 2.75f32, 3.25f32);
    // Two bogies.
    for x in [-4.3f32, 4.3] {
        b.cube([x - 1.15, 0.42, -0.9], [x + 1.15, floor, 0.9], dark);
        for dx in [-0.72f32, 0.72] {
            for side in [-1.0f32, 1.0] {
                b.drum([x + dx, 0.52, side * 0.68], [x + dx, 0.52, side * 0.8], 0.34, metal([70.0, 60.0, 52.0]));
                b.drum([x + dx, 0.52, side * 0.8], [x + dx, 0.52, side * 0.85], 0.12, trim);
            }
        }
        for side in [-1.0f32, 1.0] {
            b.cube([x - 1.0, 0.5, side * 0.88], [x + 1.0, 0.64, side * 0.98], trim);
        }
    }
    // The body, its ends drawn in.
    b.cube([-6.5, floor, -w], [6.5, belt, w], paint);
    b.cube([-6.5, belt - 0.07, -w - 0.01], [6.5, belt + 0.03, w + 0.01], cream);
    b.cube([-6.6, head, -w + 0.02], [6.6, head + 0.24, w - 0.02], cream);
    b.cube([-6.2, head + 0.22, -w + 0.25], [6.2, roof, w - 0.25], cream);
    for side in [-1.0f32, 1.0] {
        b.tube([-6.4, head + 0.24, side * (w - 0.2)], [6.4, head + 0.24, side * (w - 0.2)], 0.19, cream);
        for x in [-6.5f32, 6.5] {
            let end = x.signum() * 7.0;
            beam(b, [x - x.signum() * 0.1, (floor + belt) / 2.0, side * (w - 0.04)], [end, (floor + belt) / 2.0, side * 0.75], 0.08, belt - floor, paint);
            b.tube([end - x.signum() * 0.03, belt, side * 0.74], [x + x.signum() * 0.1, head, side * (w - 0.18)], 0.06, paint);
        }
        for k in 0..=9 {
            let x = -6.45 + k as f32 * 1.43;
            b.cube([x, belt, side * (w - 0.08)], [x + 0.09, head, side * (w - 0.005)], paint);
        }
    }
    for x in [-6.98f32, 6.9] {
        b.cube([x, floor, -0.76], [x + 0.08, belt, 0.76], paint);
        b.cube([x - 0.005, floor - 0.15, -0.9], [x + 0.085, floor + 0.08, 0.9], trim);
    }
    if !lot.dead() {
        let pane = glass([46.0, 54.0, 60.0]);
        b.cube([-6.5, belt, -w + 0.05], [6.5, head, w - 0.05], pane);
        for way in [-1.0f32, 1.0] {
            b.cube([way * 6.5, belt, -0.74], [way * 6.93, head, 0.74], pane);
            b.cube([way * 6.93, belt, -0.035], [way * 6.97, head, 0.035], trim);
            b.cube([way * 6.955, floor + 0.5, -0.12], [way * 7.01, floor + 0.74, 0.12], glass([200.0, 196.0, 176.0]));
        }
    } else {
        let seat = metal([58.0, 48.0, 40.0]);
        for k in 0..11 {
            for z in [-0.75f32, 0.75] {
                let x = -5.6 + k as f32 * 1.1;
                beam(b, [x, 1.5, z], [x - 0.08, 2.05, z], 0.75, 0.06, seat);
            }
        }
        b.cube([-6.45, 1.5, -w + 0.05], [6.45, 1.57, w - 0.05], seat);
    }
    // Doors, and the step before each.
    for x in [-5.5f32, 0.0, 5.5] {
        for side in [-1.0f32, 1.0] {
            b.cube([x - 0.62, floor - 0.02, side * (w - 0.02)], [x + 0.62, head, side * (w + 0.012)], trim);
            for a in [-0.57f32, 0.04] {
                let pane = if lot.dead() { dark } else { glass([40.0, 48.0, 54.0]) };
                b.cube([x + a, floor + 0.15, side * (w + 0.005)], [x + a + 0.53, head - 0.12, side * (w + 0.022)], pane);
            }
            b.cube([x - 0.6, floor - 0.28, side * (w - 0.18)], [x + 0.6, floor - 0.22, side * (w + 0.02)], trim);
        }
    }
    // The pantograph that takes the current.
    let bar = metal([58.0, 60.0, 62.0]);
    b.cube([-0.7, roof, -0.45], [0.7, roof + 0.12, 0.45], trim);
    for z in [-0.3f32, 0.3] {
        b.tube([0.4, roof + 0.1, z], [-0.5, roof + 0.75, z * 0.5], 0.025, bar);
        b.tube([-0.5, roof + 0.75, z * 0.5], [0.25, roof + 1.45, z], 0.022, bar);
    }
    b.tube([0.25, roof + 1.45, -0.75], [0.25, roof + 1.45, 0.75], 0.03, bar);
}

pub(super) fn tram_hull(c: C, state: State) -> Vec<Hull> {
    let c = match state { State::Whole => dim(c, 0.85), State::Wrecked => mix(c, RUST, 0.6), State::Burnt => [56.0, 46.0, 40.0] };
    vec![([-6.45, 0.78, -1.17], [6.45, 1.6, 1.17], c), ([-6.1, 2.78, -0.92], [6.1, 3.2, 0.92], c), ([-5.4, 0.45, -0.85], [-3.2, 0.74, 0.85], [30.0, 30.0, 30.0]), ([3.2, 0.45, -0.85], [5.4, 0.74, 0.85], [30.0, 30.0, 30.0])]
}

/// A paint of the cars that stand about: muted, no two lots alike.
pub fn car_colour(seed: u32) -> V {
    const SOLD: [C; 8] = [[168.0, 168.0, 162.0], [52.0, 56.0, 62.0], [112.0, 42.0, 36.0], [46.0, 66.0, 100.0], [120.0, 122.0, 124.0], [66.0, 86.0, 70.0], [158.0, 132.0, 82.0], [104.0, 138.0, 150.0]];
    let mut dice = Rng::new(u64::from(seed) ^ 0x636f_6c6f);
    let c = SOLD[dice.below(8) as usize];
    let k = dice.range_f32(0.9, 1.08);
    c.map(|v| v * k)
}
