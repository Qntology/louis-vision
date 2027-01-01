//! Cars, the box with what somebody had, and the things that lie about, each as large as it is.

use sandbox_world::rng::{hash2, Rng};

use super::super::world::LootKind;
use super::solid::{add, frame, lerp, mul, paint, unit, Heap, Kind, Paint, V};
use super::{dark as patch, people, Dark, Model};

const UPRIGHT: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

fn heap(point: f32) -> Heap {
    Heap { all: Vec::with_capacity(40), least: point * 0.3, ..Heap::default() }
}

/// The crate that is left of somebody: boards with a lid, two ledges and metal at the corners.
pub fn crate_of(at: V, yaw: f32, seed: u64, who: usize, point: f32) -> Model {
    let odd = hash2(seed ^ 0x6372_6174, who as i32, 1);
    let mut all = heap(point);
    let boards = Paint { seed: odd as u32, ..paint(Kind::Wood, [[128.0, 104.0, 70.0], [96.0, 98.0, 66.0], [112.0, 92.0, 66.0]][(hash2(seed, 6, 6) % 3) as usize]) };
    let (dark, iron) = (Paint { c: mul(boards.c, 0.78), ..boards }, paint(Kind::Metal, [70.0, 68.0, 64.0]));
    all.cube([0.0, 0.17, 0.0], [0.34, 0.16, 0.2], UPRIGHT, boards);
    all.cube([0.0, 0.375, 0.0], [0.36, 0.045, 0.22], UPRIGHT, dark);
    for x in [-0.2, 0.2] {
        all.cube([x, 0.18, 0.0], [0.035, 0.15, 0.216], UPRIGHT, dark);
        all.cube([x, 0.33, 0.22], [0.02, 0.05, 0.012], UPRIGHT, iron);
    }
    for (x, z) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        all.cube([x * 0.335, 0.05, z * 0.195], [0.02, 0.05, 0.02], UPRIGHT, iron);
    }
    all.cube([0.0, 0.012, 0.0], [0.33, 0.012, 0.19], UPRIGHT, dark);
    let mut m = Model::new(at, yaw + (odd % 100) as f32 * 0.012 - 0.6, all.all);
    m.dark = vec![patch([-0.18, 0.0], [0.18, 0.0], 0.29, 0.14, 0.5)];
    m
}

/// How many pieces of a pane are drawn, and how high they are thrown up at most, metres a second.
const PIECES: i32 = 46;

/// The pieces of a pane `since` seconds after it was struck along `way`: they fall out of their places, turning, most of them the way the blow went,
/// and lie flat where they come down. `lies`: how high the ground or a floor is under a place, for what comes from a height.
pub fn shards(at: V, pane: &super::super::world::Block, way: [f32; 2], since: f32, lies: &dyn Fn(f32, f32, f32) -> f32, point: f32) -> Model {
    let key = hash2(91, (pane.lo[0] * 16.0) as i32, (pane.lo[1] * 16.0 + pane.y[0]) as i32);
    let along = if pane.hi[0] - pane.lo[0] > pane.hi[1] - pane.lo[1] { 0 } else { 1 };
    let mut all = Heap { all: Vec::with_capacity(PIECES as usize), least: point * 0.12, ..Heap::default() };
    // Thin as they are, a shadow of them would only cost time.
    all.fine = true;
    for k in 0..PIECES {
        let one = |n: i32| (hash2(key, k, n) & 0xffff) as f32 / 65535.0;
        // Where it was in the pane, when it comes loose, and how it goes.
        let (s, up) = (pane.lo[along] + (pane.hi[along] - pane.lo[along]) * one(1), pane.y[0] + (pane.y[1] - pane.y[0]) * one(2));
        let mut from = [(pane.lo[0] + pane.hi[0]) / 2.0, up, (pane.lo[1] + pane.hi[1]) / 2.0];
        from[along * 2] = s;
        let fast = if one(3) < 0.8 { 0.3 + 2.0 * one(4) } else { -0.3 - 0.7 * one(4) };
        let goes = [way[0] * fast + 0.5 * (one(5) - 0.5), 0.5 * one(6), way[1] * fast + 0.5 * (one(7) - 0.5)];
        let t = (since - 0.16 * one(8) * one(8)).max(0.0);
        let place = |t: f32| [from[0] + goes[0] * t, from[1] + goes[1] * t - 4.9 * t * t, from[2] + goes[2] * t];
        // It comes down where it is after the time that so high a fall takes; on the sill, if it has not got past that by then.
        let falls = |high: f32| (goes[1] + (goes[1] * goes[1] + 19.6 * high.max(0.0)).sqrt()) / 9.8;
        let over = falls(up - pane.y[0]);
        let bed = if (goes[(1 - along) * 2] * over).abs() < 0.13 { pane.y[0] } else { let p = place(falls(up - at[1])); lies(p[0], p[2], pane.y[0]) };
        let down = falls(up - bed);
        let p = place(t.min(down));
        // It turns as it falls and lies flat then.
        let (round, lies_so) = (one(9) * std::f32::consts::TAU, t >= down);
        let tilt = if lies_so { std::f32::consts::FRAC_PI_2 } else { (one(10) - 0.5) * 9.0 * t };
        let axis = if along == 0 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
        let aside = if along == 0 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let n = if lies_so { [0.0, 1.0, 0.0] } else { unit(add(mul(axis, tilt.cos()), mul([0.0, 1.0, 0.0], tilt.sin()))) };
        let [x, y, z] = frame(n, if lies_so { aside } else { unit(add(mul(aside, 0.3), [0.0, tilt.cos(), 0.0])) });
        let o = add([p[0] - at[0], p[1].max(bed) + 0.006 - at[1], p[2] - at[2]], [0.0; 3]);
        // Three uneven corners.
        let big = 0.03 + 0.1 * one(11) * one(12);
        let corner = |k: i32| { let a = round + (k as f32 + 0.55 * one(13 + k)) * std::f32::consts::TAU / 3.0; add(mul(x, a.cos() * big * (0.6 + 0.8 * one(16 + k))), mul(y, a.sin() * big)) };
        let c = [corner(0), corner(1), corner(2)];
        let flat = |v: V| v[0] * o[0] + v[1] * o[1] + v[2] * o[2];
        let mut planes = vec![(z, flat(z) + 0.003), (mul(z, -1.0), 0.003 - flat(z))];
        for i in 0..3 {
            let (a, b) = (c[i], c[(i + 1) % 3]);
            let out = unit(super::solid::cross(super::solid::sub(b, a), z));
            planes.push((out, flat(out) + out[0] * a[0] + out[1] * a[1] + out[2] * a[2]));
        }
        let r = big * 1.45;
        all.hull(planes, o.map(|v| v - r), o.map(|v| v + r), paint(Kind::Glass, [176.0, 198.0, 200.0]));
    }
    Model::new(at, 0.0, all.all)
}

/// A car: an off-road one with an upright cabin, or a small one with a hatch. Four metres long, and no higher than the flat picture of one was,
/// so that nobody more is hidden behind it.
pub fn car(at: V, yaw: f32, seed: u64, number: usize, steer: f32, lean: [f32; 2], point: f32) -> Model {
    let mut dice = Rng::new(hash2(seed ^ 0x6361_7273, number as i32, 9));
    let rough = dice.below(2) == 0;
    let paints: [V; 9] = [[214.0, 214.0, 208.0], [104.0, 110.0, 78.0], [168.0, 148.0, 108.0], [140.0, 52.0, 42.0], [62.0, 92.0, 124.0], [136.0, 140.0, 144.0], [58.0, 74.0, 62.0], [196.0, 156.0, 62.0], [52.0, 54.0, 60.0]];
    let c = mul(paints[dice.below(9) as usize], dice.range_f32(0.88, 1.08));
    let lacquer = Paint { c, c2: [128.0, 108.0, 82.0], c3: c, kind: Kind::Lacquer, seed: dice.next_u64() as u32 };
    let dark = Paint { seed: 8, ..paint(Kind::Rubber, [40.0, 40.0, 42.0]) };
    let hole = paint(Kind::Rubber, [20.0, 20.0, 21.0]);
    let bright = paint(Kind::Metal, [150.0, 152.0, 154.0]);
    let mut all = heap(point);
    let slope = |x: f32, y: f32, z: f32, on: V| { let n = unit([x, y, z]); (n, n[0] * on[0] + n[1] * on[1] + n[2] * on[2]) };
    // Half its width, how high the body lies and ends, where the axles are, how large the wheels.
    let (w, low, belt, axle, wheel) = if rough { (0.82f32, 0.42f32, 1.0f32, 1.2f32, 0.37f32) } else { (0.8, 0.3, 0.88, 1.2, 0.3) };
    let (tail, nose) = if rough { (-1.95f32, 1.92f32) } else { (-1.85, 1.95) };
    // The body, drawn in a little above and below; the bonnet falls to the front.
    let falls = if rough { 0.05 } else { 0.17 };
    let mut body = vec![
        ([0.0, -1.0, 0.0], -low),
        slope(0.0, 0.0, -1.0, [0.0, 0.0, tail]),
        slope(0.0, 0.12, 1.0, [0.0, 0.7, nose]),
        slope(0.0, 1.0, falls, [0.0, belt, 0.75]),
        ([0.0, 1.0, 0.0], belt),
    ];
    for s in [-1.0f32, 1.0] {
        body.push(slope(s, 0.1, 0.0, [s * w, 0.75, 0.0]));
        body.push(slope(s, -0.35, 0.0, [s * w, 0.55, 0.0]));
        body.push(slope(s, 0.0, 0.28, [s * w, 0.0, nose - 0.3]));
        body.push(slope(s, 0.0, -0.18, [s * w, 0.0, tail + 0.25]));
    }
    all.hull(body, [-w - 0.03, low, tail], [w + 0.03, belt, nose + 0.06], lacquer);
    // The cabin: panes between pillars.
    let (back, front, roof) = if rough { (-1.88f32, 0.52f32, 1.5f32) } else { (-1.72, 0.72, 1.4) };
    let (rake, hatch) = if rough { (0.42, 0.06) } else { (0.95, 0.42) };
    let mut cabin = vec![([0.0, -1.0, 0.0], -(belt - 0.04)), ([0.0, 1.0, 0.0], roof), slope(0.0, rake, 1.0, [0.0, belt, front]), slope(0.0, hatch, -1.0, [0.0, belt, back])];
    let inward = if rough { 0.1 } else { 0.26 };
    for s in [-1.0f32, 1.0] {
        cabin.push(slope(s, inward, 0.0, [s * (w - 0.03), belt, 0.0]));
        cabin.push(slope(s, 1.6, 0.0, [s * (w - 0.1), roof - 0.02, 0.0]));
    }
    all.hull(cabin, [-w, belt - 0.04, back], [w, roof, front], Paint { kind: Kind::Cabin, ..lacquer });
    // The panes stand a hair out of it.
    let glass = paint(Kind::Glass, [30.0, 38.0, 42.0]);
    let up = roof - 0.09;
    let (sill, high) = (belt + 0.035, up - belt - 0.035);
    for s in [-1.0f32, 1.0] {
        // In front of the middle pillar and behind it, cut along the slope of the windscreen and the hatch.
        for (a, b, ra, rb) in if rough { [(-1.76f32, -0.78f32, 0.02f32, 0.0f32), (-0.68, 0.42, 0.0, rake)] } else { [(-1.45, -0.42, hatch, 0.0), (-0.33, 0.6, 0.0, rake)] } {
            let out = slope(s, inward, 0.0, [s * (w - 0.026), belt, 0.0]);
            let inner = ([-out.0[0], -out.0[1], 0.0], -(out.1 - 0.02));
            all.hull(vec![out, inner, ([0.0, -1.0, 0.0], -sill), ([0.0, 1.0, 0.0], up), slope(0.0, ra, -1.0, [0.0, belt, a]), slope(0.0, rb, 1.0, [0.0, belt, b])], [s * w - 0.2, sill, a], [s * w + 0.2, up, b], glass);
        }
    }
    for (z, lies, way) in [(front, rake, 1.0f32), (back, hatch, -1.0)] {
        let n = unit([0.0, lies, way]);
        let along = unit([0.0, way * -n[2] * -1.0, -n[1] * way]);
        let (along, half) = (if along[1] < 0.0 { mul(along, -1.0) } else { along }, high / 2.0 / n[2].abs().max(0.2));
        let foot = add([0.0, belt, z], mul(along, 0.045 + half));
        all.cube(add(foot, mul(n, 0.0)), [w - 0.16 - if rough { 0.0 } else { 0.06 }, half, 0.006], frame(n, along), glass);
    }
    // Wheels in dark arches, tyres with a bright middle.
    for (z, s) in [(axle, -1.0f32), (axle, 1.0), (-axle, -1.0), (-axle, 1.0)] {
        let turn = if z > 0.0 { steer } else { 0.0 };
        let (out, mid) = ([turn.cos() * s, 0.0, -turn.sin() * s], [s * (w - 0.1), wheel, z]);
        all.drum([s * (w - 0.3), wheel + 0.03, z], [s * (w + 0.022), wheel + 0.03, z], wheel * 1.2, hole);
        all.drum(add(mid, mul(out, -0.1)), add(mid, mul(out, 0.135)), wheel, dark);
        all.drum(add(mid, mul(out, 0.0)), add(mid, mul(out, 0.142)), wheel * 0.6, if rough { Paint { c: mul(c, 0.7), ..bright } } else { bright });
        all.drum(add(mid, mul(out, 0.0)), add(mid, mul(out, 0.152)), wheel * 0.2, hole);
    }
    // Bumpers, lights, a grille, plates, mirrors.
    let lamp = paint(Kind::Lamp, [232.0, 230.0, 214.0]);
    let red = paint(Kind::Lamp, [168.0, 28.0, 24.0]);
    let face = nose + if rough { 0.0 } else { -0.01 };
    let strip = if rough { dark } else { Paint { c: mul(c, 0.9), ..lacquer } };
    all.cube([0.0, low + 0.09, nose + 0.0], [w - 0.12, 0.085, 0.07], UPRIGHT, strip);
    all.cube([0.0, low + 0.09, tail - 0.02], [w - 0.06, 0.085, 0.06], UPRIGHT, strip);
    let eyes = if rough { 0.78 } else { 0.62 };
    all.cube([0.0, eyes, face], [0.36, if rough { 0.09 } else { 0.05 }, 0.022], UPRIGHT, hole);
    all.cube([0.0, low + 0.1, nose + 0.07], [0.22, 0.05, 0.008], UPRIGHT, paint(Kind::Plain, [206.0, 206.0, 196.0]));
    all.cube([0.0, low + 0.22, tail - 0.012], [0.22, 0.05, 0.008], UPRIGHT, paint(Kind::Plain, [206.0, 206.0, 196.0]));
    for s in [-1.0f32, 1.0] {
        if rough {
            all.drum([s * 0.54, eyes, face - 0.05], [s * 0.54, eyes, face + 0.03], 0.095, lamp);
        } else {
            all.cube([s * 0.55, eyes + 0.02, face - 0.035], [0.14, 0.05, 0.05], frame([s * 0.4, 0.0, 1.0], [0.0, 1.0, 0.0]), lamp);
        }
        all.cube([s * (w - 0.1), belt - 0.18, tail + 0.005], [0.06, 0.1, 0.022], UPRIGHT, red);
        all.cube([s * (w + 0.09), belt + 0.08, front - 0.08], [0.075, 0.055, 0.03], UPRIGHT, dark);
    }
    if rough {
        // The spare wheel on its back and two rails on the roof.
        all.drum([0.0, 0.86, tail - 0.18], [0.0, 0.86, tail - 0.0], 0.33, dark);
        all.drum([0.0, 0.86, tail - 0.19], [0.0, 0.86, tail - 0.1], 0.18, Paint { c: mul(c, 0.7), ..bright });
        for s in [-1.0f32, 1.0] {
            all.limb([s * 0.6, roof + 0.02, -1.6], [s * 0.6, roof + 0.02, 0.1], 0.018, 0.018, dark);
        }
    }
    let mut m = Model::new(at, yaw, all.all);
    (m.stands, m.lean) = (false, lean);
    m.ground = lean;
    m.dark = vec![patch([-0.35, -1.45], [-0.35, 1.45], 0.62, 0.5, 0.7), patch([0.35, -1.45], [0.35, 1.45], 0.62, 0.5, 0.7)];
    m
}

/// A small drone about its own middle: a body with a camera under its nose, four arms, and the discs its screws are when they turn. Its eye says which one it is.
pub(in super::super) fn quad(all: &mut Heap, camera: u8, turns: f32) {
    let body = Paint { seed: 3, ..paint(Kind::Metal, [58.0, 60.0, 64.0]) };
    all.flat_limb([0.0, 0.075, -0.09], [0.0, 0.075, 0.09], 0.045, 0.035, [1.0, 0.0, 0.0], 0.6, body);
    let eye = [[60.0, 74.0, 110.0], [120.0, 60.0, 60.0], [60.0, 130.0, 70.0], [170.0, 190.0, 200.0], [90.0, 170.0, 190.0], [220.0, 120.0, 60.0], [240.0, 170.0, 70.0]][camera as usize % 7];
    all.drum([0.0, 0.035, 0.07], [0.0, 0.035, 0.1], 0.026, body);
    all.drum([0.0, 0.035, 0.1], [0.0, 0.035, 0.106], 0.019, paint(Kind::Glass, eye));
    for (a, b) in [(-1.0f32, -1.0f32), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
        let end = [a * 0.13, 0.09, b * 0.13];
        all.limb([a * 0.03, 0.08, b * 0.05], end, 0.011, 0.009, body);
        all.drum([end[0], 0.085, end[2]], [end[0], 0.112, end[2]], 0.016, body);
        all.drum([end[0], 0.112, end[2]], [end[0], 0.115, end[2]], 0.02 + 0.045 * turns, paint(Kind::Metal, [112.0, 114.0, 118.0]));
    }
}

/// One in the air, or lying where it came down.
pub fn drone(at: V, camera: u8, way: f32, turns: bool, point: f32) -> Model {
    let mut all = heap(point);
    quad(&mut all, camera, if turns { 1.0 } else { 0.0 });
    Model::new(at, way, all.all)
}

/// A wire from one end to the other, a peg at each, and the grenade tied to the first.
pub fn trip([a, b]: [V; 2], point: f32) -> Model {
    let mut all = heap(point);
    let to = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    all.limb([0.0; 3], to, 0.0025, 0.0025, paint(Kind::Metal, [176.0, 178.0, 180.0]));
    let wood = Paint { seed: 3, ..paint(Kind::Metal, [92.0, 74.0, 50.0]) };
    for end in [[0.0; 3], to] {
        all.limb([end[0], end[1] - 0.24, end[2]], [end[0], end[1] + 0.03, end[2]], 0.012, 0.01, wood);
    }
    all.ball([0.03, -0.03, 0.03], [0.034, 0.046, 0.034], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], Paint { seed: 3, ..paint(Kind::Metal, [62.0, 74.0, 46.0]) });
    Model::new(a, 0.0, all.all)
}

/// A gun with what is on it, or a part by itself, twice as large as on the gun: small as they are nobody would find them.
/// Something for the eyes or the ears as it lies there, twice as large as it is, as the parts are.
fn worn(all: &mut Heap, item: super::super::wear::Item) {
    use super::super::earwear::{HEADSET, WIRELESS};
    use super::super::wear::{EARS, EYES, NIGHT};
    let dark = Paint { seed: 3, ..paint(Kind::Metal, [34.0, 34.0, 37.0]) };
    if item.place as usize == EYES {
        for s in [-1.0f32, 1.0] {
            all.drum([s * 0.07, 0.05, 0.0], [s * 0.07, 0.05, 0.012], 0.055, paint(Kind::Glass, [36.0, 30.0, 26.0]));
            all.limb([s * 0.125, 0.07, 0.0], [s * 0.13, 0.02, -0.2], 0.008, 0.008, dark);
        }
        all.limb([-0.13, 0.085, 0.004], [0.13, 0.085, 0.004], 0.009, 0.009, dark);
    } else if item.place as usize == NIGHT {
        // The mount, and as many tubes as it has.
        let at: &[f32] = match item.kind { 3 => &[-0.06, 0.06], 4 => &[-0.15, -0.05, 0.05, 0.15], _ => &[0.0] };
        let r = if item.kind == 4 { 0.04 } else { 0.05 };
        for x in at {
            all.drum([*x, 0.055, -0.1], [*x, 0.055, 0.1], r, dark);
            all.drum([*x, 0.055, 0.1], [*x, 0.055, 0.108], r * 0.8, paint(Kind::Glass, if item.kind == 5 { [170.0, 90.0, 50.0] } else { [50.0, 110.0, 66.0] }));
        }
        all.cube([0.0, 0.11, -0.02], [0.03 + at.len() as f32 * 0.02, 0.012, 0.04], frame([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]), dark);
    } else if item.place as usize == EARS && item.kind == HEADSET {
        let round = |k: i32| { let a = k as f32 * 0.35; [0.14 * a.sin(), 0.035, 0.14 * a.cos()] };
        (-4..4).for_each(|k| all.limb(round(k), round(k + 1), 0.012, 0.012, dark));
        for s in [-1.0f32, 1.0] {
            all.drum([s * 0.1, 0.05, -0.04], [s * 0.165, 0.05, -0.04], 0.05, Paint { c: [58.0, 64.0, 52.0], ..dark });
        }
    } else if item.place as usize == EARS {
        let c = if item.kind == WIRELESS { Paint { c: [206.0, 206.0, 204.0], ..dark } } else { dark };
        for s in [-1.0f32, 1.0] {
            all.ball([s * 0.06, 0.03, 0.05], [0.026, 0.022, 0.026], frame([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]), c);
            all.limb([s * 0.06, 0.02, 0.05], [s * 0.05, 0.012, if item.kind == WIRELESS { -0.02 } else { -0.12 }], 0.008, 0.006, c);
        }
        if item.kind == WIRELESS {
            all.cube([0.0, 0.022, -0.09], [0.06, 0.022, 0.035], frame([0.0, 0.0, 1.0], [0.0, 1.0, 0.0]), c);
        }
    }
}

pub fn find(what: &super::super::kit::Find, at: V, seed: u64, point: f32) -> Model {
    use super::super::kit::{Find, Parts, GRIP, MAGAZINE, MUZZLE, SIGHT};
    let odd = hash2(seed ^ 0x6669_6e64, (at[0] * 50.0) as i32, (at[2] * 50.0) as i32);
    let mut all = heap(point);
    let side = [if odd & 1 == 0 { 1.0 } else { -1.0 }, 0.0, 0.0];
    let dark = match what {
        Find::Gun(p) => {
            let grip = [0.0, 0.032, -0.12];
            people::rifle(&mut all, grip, [0.0, 0.0, 1.0], side, p.gun, p.parts.times() > 1.0, odd >> 8);
            super::fittings::fit(&mut all, grip, [0.0, 0.0, 1.0], side, p.gun, p.parts, false);
            patch([0.0, -0.36], [0.0, 0.3], 0.055, 0.05, 0.55)
        }
        Find::Part { slot, kind } => {
            let s = *slot as usize;
            // Taken from its place on the first gun and laid down before one.
            let place: V = match s { SIGHT => [0.0, 0.07, 0.04], MUZZLE => [0.0, 0.006, 0.56], GRIP => [0.0, -0.07, 0.305], MAGAZINE => [0.0, -0.2, 0.125], _ => [0.034, 0.004, 0.33] };
            const LARGE: f32 = 2.0;
            let turned = frame([0.0, 0.0, 1.0], side);
            let o = add(add(mul(turned[0], -place[0]), mul(turned[1], -place[1])), mul(turned[2], -place[2]));
            if s == SIGHT && *kind >= super::super::kit::TWO {
                let black = Paint { seed: 3, ..paint(Kind::Metal, [40.0, 41.0, 44.0]) };
                let long = [0.0, 0.0, 0.0, 0.05, 0.07, 0.1, 0.12][*kind as usize % 7];
                all.drum([0.0, 0.0, -long], [0.0, 0.0, long], 0.017, black);
                all.drum([0.0, 0.0, long - 0.05], [0.0, 0.0, long + 0.01], 0.025, black);
                all.drum([0.0, 0.0, long + 0.0095], [0.0, 0.0, long + 0.0125], 0.02, paint(Kind::Glass, [70.0, 88.0, 140.0]));
            }
            if s == MAGAZINE {
                let (body, long) = (Paint { seed: 3, ..paint(Kind::Metal, [58.0, 60.0, 62.0]) }, if *kind == super::super::kit::LONGER { 0.12 } else { 0.08 });
                all.flat_limb([-long, 0.0, 0.0], [long * 0.8, 0.0, 0.02], 0.028, 0.028, [0.0, 0.0, 1.0], 0.42, body);
            }
            let kind = if s == SIGHT && *kind >= super::super::kit::TWO { 0 } else { *kind };
            super::fittings::fit(&mut all, o, [0.0, 0.0, 1.0], side, 0, Parts::default().with(s, kind), false);
            for k in &mut all.all {
                k.scale(LARGE);
            }
            let low = all.all.iter().flat_map(|k| k.ends).map(|(p, r)| p[1] - r * 0.6).fold(f32::INFINITY, f32::min).min(0.0);
            let mut up = Heap::default();
            std::mem::swap(&mut up.all, &mut all.all);
            let mut m = Model::new([at[0], at[1] - low, at[2]], (odd >> 8 & 255) as f32 * 0.0246, up.all);
            m.dark = vec![patch([0.0, -0.06], [0.0, 0.06], 0.1, 0.06, 0.5)];
            return m;
        }
        Find::Wear(item) => {
            worn(&mut all, *item);
            patch([0.0, -0.1], [0.0, 0.1], 0.13, 0.08, 0.5)
        }
        Find::Drone { camera, .. } => {
            quad(&mut all, *camera, 1.0);
            patch([0.0, -0.12], [0.0, 0.12], 0.17, 0.08, 0.5)
        }
        Find::Wire => {
            // A spool on its side, and an end that has come loose.
            all.drum([-0.03, 0.05, 0.0], [0.03, 0.05, 0.0], 0.034, paint(Kind::Metal, [150.0, 152.0, 156.0]));
            for s in [-1.0f32, 1.0] {
                all.drum([s * 0.034, 0.05, 0.0], [s * 0.042, 0.05, 0.0], 0.05, Paint { seed: 3, ..paint(Kind::Metal, [46.0, 60.0, 44.0]) });
            }
            all.limb([0.0, 0.02, 0.03], [0.05, 0.004, 0.16], 0.004, 0.004, paint(Kind::Metal, [170.0, 172.0, 176.0]));
            patch([0.0, -0.05], [0.0, 0.05], 0.06, 0.06, 0.5)
        }
    };
    let mut m = Model::new(at, (odd >> 8 & 255) as f32 * 0.0246, all.all);
    m.dark = vec![dark];
    m
}

/// Something that lies there to be picked up. A few are a little larger than they are in the hand, as such games draw them.
pub fn thing(kind: LootKind, gun: u8, at: V, seed: u64, point: f32) -> Model {
    let odd = hash2(seed ^ 0x7468_696e, (at[0] * 50.0) as i32, (at[2] * 50.0) as i32);
    let mut all = heap(point);
    let part = |k: u32| (odd >> (k * 8) & 255) as f32 / 255.0;
    let metal = |c: V| Paint { seed: 3, ..paint(Kind::Metal, c) };
    // What touches the ground: two ends and half its width. It is dark there and hardly beyond.
    let mut lies: Vec<([f32; 2], [f32; 2], f32)> = Vec::new();
    match kind {
        LootKind::Rifle => {
            // On its side.
            people::rifle(&mut all, [0.0, 0.032, -0.12], [0.0, 0.0, 1.0], [if odd & 1 == 0 { 1.0 } else { -1.0 }, 0.0, 0.0], gun, false, odd >> 8);
            lies.push(([0.0, -0.36], [0.0, 0.3], 0.03));
        }
        LootKind::Ammo => {
            // Two cartons, one open with rounds in it.
            let carton = Paint { seed: 4, ..paint(Kind::Rubber, [[118.0, 116.0, 72.0], [150.0, 122.0, 78.0], [84.0, 98.0, 70.0]][(odd % 3) as usize]) };
            let label = paint(Kind::Plain, [214.0, 184.0, 88.0]);
            all.cube([-0.065, 0.06, 0.0], [0.06, 0.06, 0.09], UPRIGHT, carton);
            all.cube([-0.065, 0.07, 0.0], [0.0615, 0.022, 0.0915], UPRIGHT, label);
            let turned = frame([0.35, 0.0, 1.0], [0.0, 1.0, 0.0]);
            all.cube([0.085, 0.045, 0.02], [0.06, 0.045, 0.085], turned, carton);
            for k in 0..8 {
                let p = add([0.085, 0.085, 0.02], add(mul(turned[0], (k % 2) as f32 * 0.05 - 0.025), mul(turned[2], (k / 2) as f32 * 0.038 - 0.057)));
                all.drum(p, add(p, [0.0, 0.022, 0.0]), 0.013, metal([204.0, 158.0, 72.0]));
            }
            lies.extend([([-0.065, -0.03], [-0.065, 0.03], 0.062), ([0.075, -0.01], [0.095, 0.05], 0.058)]);
        }
        LootKind::Vest => {
            let c = Paint { seed: odd as u32, ..paint(Kind::Canvas, lerp([72.0, 80.0, 62.0], [58.0, 66.0, 84.0], part(1))) };
            let dark = Paint { c: mul(c.c, 0.74), ..c };
            // On its back, the opening for the neck at one end.
            all.flat_limb([0.0, 0.035, -0.07], [0.0, 0.035, 0.05], 0.175, 0.165, [1.0, 0.0, 0.0], 0.19, c);
            all.cube([0.0, 0.05, -0.03], [0.135, 0.026, 0.16], UPRIGHT, c);
            all.cube([0.0, 0.066, 0.075], [0.1, 0.016, 0.05], UPRIGHT, dark);
            for x in [-0.09, 0.0, 0.09] {
                all.cube([x, 0.082, -0.07], [0.037, 0.018, 0.065], UPRIGHT, dark);
                all.cube([x, 0.1, -0.02], [0.038, 0.004, 0.018], UPRIGHT, c);
            }
            for s in [-1.0f32, 1.0] {
                all.flat_limb([s * 0.1, 0.055, 0.11], [s * 0.088, 0.028, 0.25], 0.034, 0.03, [1.0, 0.0, 0.0], 0.45, c);
            }
            all.ball([0.0, 0.022, 0.19], [0.062, 0.02, 0.07], UPRIGHT, paint(Kind::Rubber, [30.0, 30.0, 30.0]));
            lies.extend([([-0.08, -0.1], [-0.08, 0.08], 0.08), ([0.08, -0.1], [0.08, 0.08], 0.08)]);
        }
        LootKind::Helmet => {
            let c = Paint { seed: odd as u32, ..paint(if odd & 2 == 0 { Kind::Cloth } else { Kind::Metal }, lerp([78.0, 92.0, 62.0], [92.0, 90.0, 80.0], part(1))) };
            all.dome([0.0, 0.055, 0.0], [0.12, 0.118, 0.138], UPRIGHT, Some((unit([0.0, 1.0, -0.2]), -0.42)), c);
            all.drum([0.0, 0.03, 0.0], [0.0, 0.034, 0.0], 0.118, paint(Kind::Rubber, [26.0, 26.0, 26.0]));
            all.cube([0.0, 0.1, 0.13], [0.025, 0.028, 0.012], UPRIGHT, metal([46.0, 46.0, 46.0]));
            for s in [-1.0f32, 1.0] {
                all.cube([s * 0.122, 0.055, 0.0], [0.008, 0.014, 0.07], UPRIGHT, metal([48.0, 48.0, 46.0]));
            }
            lies.push(([0.0, -0.02], [0.0, 0.02], 0.115));
        }
        LootKind::Grenade => {
            let c = Paint { seed: 2, ..paint(Kind::Rubber, [74.0, 86.0, 52.0]) };
            all.ball([0.0, 0.055, 0.0], [0.046, 0.058, 0.046], UPRIGHT, c);
            all.drum([0.0, 0.1, 0.0], [0.0, 0.132, 0.0], 0.018, metal([128.0, 126.0, 116.0]));
            all.cube([0.03, 0.1, 0.0], [0.007, 0.042, 0.012], frame([0.0, 0.0, 1.0], [-0.35, 1.0, 0.0]), metal([150.0, 146.0, 128.0]));
            all.limb([-0.022, 0.125, -0.016], [-0.022, 0.125, 0.016], 0.008, 0.008, metal([196.0, 188.0, 150.0]));
            lies.push(([0.0; 2], [0.0; 2], 0.035));
        }
        LootKind::Smoke | LootKind::Stun => {
            let smoke = kind == LootKind::Smoke;
            let (c, band) = if smoke { ([112.0, 122.0, 112.0], [220.0, 220.0, 210.0]) } else { ([62.0, 66.0, 72.0], [84.0, 118.0, 176.0]) };
            all.drum([0.0, 0.0, 0.0], [0.0, 0.135, 0.0], 0.034, metal(c));
            all.drum([0.0, 0.082, 0.0], [0.0, 0.112, 0.0], 0.0355, paint(Kind::Plain, band));
            if !smoke {
                all.drum([0.0, 0.0, 0.0], [0.0, 0.016, 0.0], 0.04, metal(c));
                all.drum([0.0, 0.126, 0.0], [0.0, 0.142, 0.0], 0.04, metal(c));
            }
            all.drum([0.0, 0.135, 0.0], [0.0, 0.165, 0.0], 0.014, metal([150.0, 146.0, 132.0]));
            all.cube([0.026, 0.12, 0.0], [0.006, 0.05, 0.011], frame([0.0, 0.0, 1.0], [-0.12, 1.0, 0.0]), metal([164.0, 160.0, 142.0]));
            lies.push(([0.0; 2], [0.0; 2], 0.035));
        }
        LootKind::Medkit => {
            let shell = Paint { seed: 6, ..paint(Kind::Plain, [226.0, 224.0, 216.0]) };
            let red = paint(Kind::Plain, [196.0, 40.0, 38.0]);
            all.cube([0.0, 0.08, 0.0], [0.16, 0.078, 0.11], UPRIGHT, shell);
            all.cube([0.0, 0.098, 0.0], [0.162, 0.005, 0.112], UPRIGHT, paint(Kind::Rubber, [126.0, 124.0, 118.0]));
            // The cross on its lid and on both long sides.
            all.cube([0.0, 0.1585, 0.0], [0.055, 0.0015, 0.017], UPRIGHT, red);
            all.cube([0.0, 0.1585, 0.0], [0.017, 0.0015, 0.055], UPRIGHT, red);
            all.cube([0.0, 0.055, 0.0], [0.034, 0.011, 0.1125], UPRIGHT, red);
            all.cube([0.0, 0.055, 0.0], [0.011, 0.034, 0.1125], UPRIGHT, red);
            for (a, b) in [([-0.05, 0.158, 0.09], [-0.05, 0.185, 0.09]), ([-0.05, 0.185, 0.09], [0.05, 0.185, 0.09]), ([0.05, 0.185, 0.09], [0.05, 0.158, 0.09])] {
                all.limb(a, b, 0.009, 0.009, paint(Kind::Rubber, [70.0, 70.0, 72.0]));
            }
            lies.push(([-0.06, 0.0], [0.06, 0.0], 0.108));
        }
        LootKind::Scope => {
            let black = metal([44.0, 45.0, 48.0]);
            all.drum([0.0, 0.055, -0.1], [0.0, 0.055, 0.1], 0.022, black);
            all.drum([0.0, 0.055, 0.05], [0.0, 0.055, 0.13], 0.038, black);
            all.drum([0.0, 0.055, -0.13], [0.0, 0.055, -0.07], 0.032, black);
            for z in [0.131, -0.131] {
                all.drum([0.0, 0.055, z - 0.002], [0.0, 0.055, z + 0.002], 0.029, paint(Kind::Glass, [58.0, 74.0, 120.0]));
            }
            all.drum([0.0, 0.055, 0.0], [0.0, 0.098, 0.0], 0.016, black);
            all.cube([0.0, 0.017, 0.0], [0.022, 0.017, 0.05], UPRIGHT, black);
            lies.push(([0.0, -0.08], [0.0, 0.08], 0.025));
        }
    }
    let mut m = Model::new(at, part(0) * std::f32::consts::TAU, all.all);
    m.dark = lies.into_iter().map(|(a, b, half)| Dark { from: a, to: b, wide: half + 0.025, soft: 0.05, deep: 0.55 }).collect();
    m
}
