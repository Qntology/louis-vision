//! Helmets and vests of three levels as they are worn and as they lie there, how wear shows on them, and the pieces that fly when one breaks. Every level has
//! its own outline, so that it is told from afar: a round shell with a peak, a covered one with a rail and ear cups, a heavy one with a steel visor;
//! two bare plates, a rig with pouches, and one with collar, shoulders and a flap below.

use sandbox_world::rng::hash2;

use super::super::armour::{Bits, Kit, Piece, VISOR};
use super::super::world::LootKind;
use super::solid::{add, cross, frame, lerp, mul, paint, sub, unit, Heap, Kind, Paint, V};
use super::{dark as patch, Model};

const STRAP: V = [44.0, 42.0, 40.0];
/// Bare metal and fibre under the paint.
const BARE: V = [176.0, 170.0, 156.0];

/// The paint of somebody's helmet or vest by its level. `own`: the colour he likes.
pub fn helmet_paint(level: u8, own: V, odd: u64) -> V {
    match level {
        1 => [[196.0, 192.0, 182.0], [150.0, 48.0, 40.0], [52.0, 74.0, 112.0], [196.0, 150.0, 58.0]][(odd % 4) as usize],
        2 => own,
        _ => lerp([64.0, 70.0, 60.0], own, 0.25),
    }
}

pub fn vest_paint(level: u8, own: V) -> V {
    match level {
        1 => lerp([54.0, 62.0, 84.0], own, 0.25),
        2 => own,
        _ => lerp([74.0, 78.0, 62.0], own, 0.35),
    }
}

fn part(kit: &Kit, helmet: bool) -> f32 {
    kit.part(if helmet { LootKind::Helmet } else { LootKind::Vest })
}

/// Marks on a shell: scratches first, a few dents, and cracks when little of it is left. `place`: from two angles, over the crown and round it, to a place on
/// its skin and the way out of it.
fn wear(all: &mut Heap, left: f32, seed: u64, place: &dyn Fn(f32, f32) -> (V, V), marks: V) {
    let one = |k: i32, n: i32| (hash2(seed ^ 0x7363_7261, k, n) & 0xffff) as f32 / 65535.0;
    let fine = std::mem::replace(&mut all.fine, true);
    let scratches = ((1.0 - left) * 15.0).ceil() as i32;
    for k in 0..scratches {
        let (up, round) = (0.3 + 1.1 * one(k, 1), one(k, 2) * std::f32::consts::TAU);
        let (a, n) = place(up, round);
        let (b, _) = place(up + 0.3 * (one(k, 3) - 0.5), round + 0.1 + 0.28 * one(k, 4));
        let long = sub(b, a);
        all.cube(lerp(a, b, 0.5), [super::solid::len(long) / 2.0, 0.0022 + 0.0028 * one(k, 5), 0.0018], frame(n, cross(n, unit(long))), paint(Kind::Plain, marks));
        if k % 5 == 3 {
            // Where a round struck and went off: a dark dent with a bright rim.
            all.ball(a, [0.012, 0.012, 0.0035], frame(n, unit(long)), paint(Kind::Plain, marks));
            all.ball(add(a, mul(n, 0.0012)), [0.007, 0.007, 0.0035], frame(n, unit(long)), paint(Kind::Rubber, [30.0, 28.0, 26.0]));
        }
    }
    for c in 0..if left < 0.18 { 3 } else if left < 0.4 { 2 } else { 0 } {
        // From one place over the shell, every piece a little beside the way of the last.
        let (mut up, mut round, way) = (0.35 + 0.3 * one(c, 21), 2.1 * c as f32 + one(c, 22) * 1.4 - 0.7, one(c, 23) * std::f32::consts::TAU);
        let (mut from, _) = place(up, round);
        for k in 0..5 {
            let bend = way + 1.5 * (one(c * 10 + k, 24) - 0.5);
            (up, round) = (up + 0.17 * bend.cos(), round + 0.2 * bend.sin());
            let (to, _) = place(up, round);
            all.limb(from, to, 0.0042 - 0.0006 * k as f32, 0.0036 - 0.0006 * k as f32, paint(Kind::Rubber, [24.0, 23.0, 22.0]));
            from = to;
        }
    }
    all.fine = fine;
}

/// A shell about a head: `o` its middle, `half` its size, with its marks.
fn shell(all: &mut Heap, o: V, half: V, axes: [V; 3], cut: (V, f32), c: Paint, left: f32, seed: u64) {
    all.dome(o, half, axes, Some((unit(cut.0), cut.1)), c);
    let place = |up: f32, round: f32| {
        let v = [up.sin() * round.sin(), up.cos(), up.sin() * round.cos()];
        let p = [v[0] * half[0], v[1] * half[1], v[2] * half[2]];
        let n = unit([v[0] / half[0], v[1] / half[1], v[2] / half[2]]);
        let world = |q: V| add(add(mul(axes[0], q[0]), mul(axes[1], q[1])), mul(axes[2], q[2]));
        (add(o, world(p)), world(n))
    };
    wear(all, left, seed, &place, if c.kind == Kind::Cloth { lerp(c.c, [28.0; 3], 0.6) } else if c.c[1] > 140.0 { lerp(c.c, [52.0, 48.0, 44.0], 0.7) } else { lerp(c.c, BARE, 0.75) });
}

/// A helmet on a head: `head` its middle, `axes` its right, up and the way it looks.
pub fn helmet(all: &mut Heap, kit: Kit, head: V, axes: [V; 3], own: V, seed: u64) {
    let at = |x: f32, y: f32, z: f32| add(add(add(head, mul(axes[0], x)), mul(axes[1], y)), mul(axes[2], z));
    let c = helmet_paint(kit.level, own, seed);
    let (left, strap) = (part(&kit, true), paint(Kind::Rubber, STRAP));
    all.fine = true;
    for s in [-1.0f32, 1.0] {
        all.limb(at(s * 0.079, 0.0, 0.0), at(s * 0.03, -0.112, 0.045), 0.009, 0.009, strap);
    }
    all.limb(at(-0.03, -0.112, 0.045), at(0.03, -0.112, 0.045), 0.011, 0.011, strap);
    all.fine = false;
    match kit.level {
        1 => {
            // Smooth and round, deep over the ears, a padded rim, a short peak and a stripe over the crown.
            let lacquer = Paint { seed: 5, ..paint(Kind::Metal, c) };
            shell(all, at(0.0, 0.034, -0.006), [0.119, 0.111, 0.134], axes, ([0.0, 1.0, -0.62], -0.36), lacquer, left, seed);
            all.fine = true;
            all.flat_drum(at(0.0, 0.056, 0.119), at(0.0, 0.064, 0.123), 0.066, axes[0], 0.62, Paint { c: mul(c, 0.55), ..lacquer });
            for k in 0..7 {
                let a = -0.95 + k as f32 * 0.34;
                let (y, z) = (0.034 + 0.1125 * a.cos(), -0.006 + 0.1355 * a.sin());
                all.cube(at(0.0, y, z), [0.015, 0.0015, 0.025], frame(add(mul(axes[2], a.cos()), mul(axes[1], -a.sin())), add(mul(axes[1], a.cos()), mul(axes[2], a.sin()))), Paint { c: lerp(c, [232.0; 3], if c[0] > 180.0 { 0.0 } else { 0.8 }), ..paint(Kind::Plain, mul(c, 0.4)) });
            }
        }
        2 => {
            // Cloth over it, cut high at the brow, a mount before, a rail at each side, cups on the ears and a band behind.
            let cloth = Paint { seed: 5, c2: mul(c, 0.72), ..paint(Kind::Camo, c) };
            shell(all, at(0.0, 0.038, -0.004), [0.118, 0.108, 0.132], axes, ([0.0, 1.0, -0.5], -0.12), cloth, left, seed);
            all.fine = true;
            all.cube(at(0.0, 0.085, 0.113), [0.022, 0.026, 0.014], axes, strap);
            for s in [-1.0f32, 1.0] {
                all.cube(at(s * 0.114, 0.045, -0.01), [0.007, 0.011, 0.06], axes, strap);
                all.ball(at(s * 0.098, -0.008, 0.0), [0.03, 0.048, 0.039], axes, paint(Kind::Rubber, [58.0, 62.0, 54.0]));
            }
            all.flat_limb(at(-0.05, 0.02, -0.112), at(0.05, 0.02, -0.112), 0.014, 0.014, axes[1], 0.6, strap);
        }
        _ => {
            // Heavy and smooth, down to the neck behind, with a hinge at each side and a steel visor with one narrow pane.
            let steel = Paint { seed: 5, ..paint(Kind::Metal, c) };
            shell(all, at(0.0, 0.034, -0.008), [0.127, 0.115, 0.141], axes, ([0.0, 1.0, -0.8], -0.3), steel, left, seed);
            all.ball(at(0.0, -0.05, -0.075), [0.098, 0.052, 0.062], axes, Paint { c: mul(c, 0.72), ..paint(Kind::Canvas, c) });
            all.fine = true;
            for s in [-1.0f32, 1.0] {
                all.drum(at(s * 0.112, 0.045, 0.028), at(s * 0.136, 0.045, 0.028), 0.021, paint(Kind::Metal, [96.0, 94.0, 88.0]));
            }
            all.fine = false;
            if kit.visor > 0.0 {
                let (o, half) = (at(0.0, -0.006, 0.0), [0.118, 0.128, 0.146]);
                let plate = Paint { seed: 9, ..paint(Kind::Metal, mul(c, 0.82)) };
                all.dome(o, half, axes, Some((unit([0.0, -0.18, 1.0]), 0.42)), plate);
                all.fine = true;
                // One narrow pane in its frame, bent round the face, and holes to breathe through.
                for (x, turned, wide) in [(0.0f32, 0.0f32, 0.031f32), (-0.051, -0.5, 0.026), (0.051, 0.5, 0.026)] {
                    let to = frame(add(mul(axes[2], turned.cos()), mul(axes[0], turned.sin())), axes[1]);
                    let z = 0.1435 * (1.0 - (x / 0.118).powi(2)).sqrt();
                    all.cube(at(x, 0.008, z), [wide + 0.004, 0.02, 0.005], to, Paint { c: mul(c, 0.5), ..plate });
                    all.cube(at(x * 1.01, 0.008, z + 0.0035), [wide, 0.0135, 0.005], to, paint(Kind::Glass, [30.0, 38.0, 44.0]));
                }
                for k in 0..4 {
                    all.ball(at(-0.027 + 0.018 * k as f32, -0.066, 0.1265), [0.005, 0.005, 0.005], axes, paint(Kind::Rubber, [22.0; 3]));
                }
                let place = |up: f32, round: f32| {
                    // On the front half only.
                    let (h, a) = ((up - 0.7) * 1.1, (round * 0.5).sin() * 0.85);
                    let v = unit([a.sin(), -h * 0.7, a.cos()]);
                    let p = at(v[0] * half[0], -0.006 + v[1] * half[1], v[2] * half[2]);
                    (p, unit(sub(p, o)))
                };
                wear(all, (kit.visor / VISOR).clamp(0.0, 1.0), seed ^ 77, &place, [206.0, 204.0, 196.0]);
            } else {
                // What the hinges still hold of it.
                all.fine = true;
                for s in [-1.0f32, 1.0] {
                    all.cube(at(s * 0.113, 0.02, 0.058), [0.005, 0.024, 0.021], frame(add(axes[2], mul(axes[0], -s * 0.4)), axes[1]), Paint { seed: 9, ..paint(Kind::Metal, mul(c, 0.82)) });
                }
            }
        }
    }
    all.fine = false;
}

/// Where a vest sits: from the neck to his right, up along the spine and before him; how long the trunk is, how broad he is, and how far a jacket stands off.
pub struct Trunk<'a> {
    pub chest: &'a dyn Fn(f32, f32, f32) -> V,
    pub axes: [V; 3],
    pub long: f32,
    pub broad: f32,
    pub coat: f32,
    /// How deep the padding between the plates is, of how wide: nobody is in one that lies there.
    pub deep: f32,
}

pub fn vest(all: &mut Heap, kit: Kit, t: &Trunk, own: V, seed: u64) {
    let Trunk { chest, axes, long, broad: b, coat, deep } = *t;
    let base = vest_paint(kit.level, own);
    let left = part(&kit, false);
    let c = Paint { seed: seed as u32 ^ 7, ..paint(Kind::Canvas, base) };
    let dark = Paint { c: mul(base, 0.78), ..c };
    let whole = left > 0.0;
    // How far before and behind his chest the plates lie.
    let (fore, back) = (0.118 * b + coat, -0.122 * b - coat);
    let thick = [0.0, 0.017, 0.026, 0.034][usize::from(kit.level.min(3))];
    match kit.level {
        1 => {
            // Two flat plates in their covers, held by bands: the sides are bare.
            all.cube(chest(0.0, -0.225, fore), [0.122 * b, 0.128, thick], axes, c);
            all.cube(chest(0.0, -0.215, back), [0.126 * b, 0.138, thick], axes, c);
            all.fine = true;
            all.cube(chest(0.0, -0.12, fore + thick + 0.002), [0.07, 0.018, 0.003], axes, paint(Kind::Plain, mul(base, 1.5)));
            for s in [-1.0f32, 1.0] {
                all.limb(chest(s * 0.09, -0.12, 0.098), chest(s * 0.1, 0.0, 0.0), 0.019, 0.021, dark);
                all.limb(chest(s * 0.1, 0.0, 0.0), chest(s * 0.09, -0.12, -0.11), 0.021, 0.019, dark);
                for y in [-0.24, -0.32] {
                    all.flat_limb(chest(s * 0.11 * b, y, fore - 0.01), chest(s * (0.172 * b + coat), y, 0.0), 0.014, 0.014, axes[1], 0.5, dark);
                    all.flat_limb(chest(s * (0.172 * b + coat), y, 0.0), chest(s * 0.11 * b, y, back + 0.01), 0.014, 0.014, axes[1], 0.5, dark);
                }
            }
        }
        level => {
            let heavy = level > 2;
            all.flat_limb(chest(0.0, -long * 0.62, 0.0), chest(0.0, -0.215, 0.0), 0.165 * b + coat, 0.183 * b + coat, axes[0], deep, c);
            all.cube(chest(0.0, -0.235, fore), [0.128 * b, 0.145, thick], axes, c);
            all.cube(chest(0.0, -0.225, back), [0.135 * b, 0.155, thick - 0.002], axes, c);
            for s in [-1.0f32, 1.0] {
                all.fine = !heavy;
                all.limb(chest(s * 0.095, -0.12, 0.105), chest(s * 0.1, 0.0, 0.0), 0.028, 0.03, c);
                all.limb(chest(s * 0.1, 0.0, 0.0), chest(s * 0.095, -0.12, -0.115), 0.03, 0.028, c);
                if heavy {
                    // A guard over each shoulder, in two pieces.
                    all.ball(chest(s * (0.196 * b + coat), -0.055, 0.0), [0.062, 0.066, 0.08], [unit(add(axes[0], mul(axes[1], s * -0.5))), unit(add(axes[1], mul(axes[0], s * 0.5))), axes[2]], c);
                    all.ball(chest(s * (0.226 * b + coat), -0.122, 0.0), [0.036, 0.058, 0.069], axes, dark);
                }
                all.fine = true;
                all.cube(chest(s * (0.17 * b + coat), -long * 0.62, 0.0), [0.022, 0.06, 0.055], axes, dark);
            }
            all.fine = true;
            for x in [-0.085, 0.0, 0.085] {
                all.cube(chest(x * b, -0.3, fore + thick + 0.014), [0.036, 0.062, 0.022], axes, dark);
                all.cube(chest(x * b, -0.262, fore + thick + 0.017), [0.037, 0.016, 0.022], axes, c);
            }
            all.cube(chest(0.06 * b, -0.15, fore + thick + 0.006), [0.05, 0.03, 0.014], axes, dark);
            if heavy {
                // A collar that stands about the neck, open before the chin, and a flap below the belt.
                for k in 0..7 {
                    let a = 0.62 + k as f32 * 0.84;
                    let (s, z) = a.sin_cos();
                    let out = unit(add(mul(axes[0], s), mul(axes[2], z)));
                    all.cube(chest(s * 0.092, 0.012, z * 0.082 - 0.006), [0.041, 0.034, 0.011], frame(out, add(axes[1], mul(out, 0.25))), if k % 2 == 0 { c } else { dark });
                }
                all.fine = false;
                all.cube(chest(0.0, -long * 0.62 - 0.17, fore + 0.012), [0.078, 0.08, 0.014], axes, c);
                all.fine = true;
                all.cube(chest(0.0, -long * 0.62 - 0.17, fore + 0.028), [0.05, 0.01, 0.003], axes, dark);
            }
        }
    }
    all.fine = true;
    let one = |k: i32, n: i32| (hash2(seed ^ 0x686f_6c65, k, n) & 0xffff) as f32 / 65535.0;
    // Holes with torn edges, and the plate that shows through; of a broken one whole pieces are gone.
    for k in 0..((1.0 - left) * 9.0).ceil() as i32 {
        let before = k % 3 != 2;
        let (x, y) = ((one(k, 1) - 0.5) * 0.2 * b, -0.13 - 0.2 * one(k, 2));
        let far = if before { fore + thick + if kit.level > 1 && y < -0.23 { 0.037 } else { 0.001 } } else { back - thick - 0.001 };
        let big = (0.007 + 0.009 * one(k, 3)) * if whole { 1.0 } else { 2.2 };
        let turned = frame(axes[2], unit(add(axes[1], mul(axes[0], one(k, 4) - 0.5))));
        all.cube(chest(x, y, far), [big * 1.5, big * 1.1, 0.0025], turned, paint(Kind::Canvas, mul(base, 0.42)));
        all.ball(chest(x, y, far + 0.001), [big * 0.8, big * 0.8, 0.0035], axes, paint(Kind::Metal, if whole { [70.0, 68.0, 64.0] } else { BARE }));
    }
    if left < 0.35 {
        // The plate itself is split.
        let mut from = chest(-0.09 * b, -0.13, fore + thick + 0.002);
        for k in 0..5 {
            let to = chest((-0.09 + 0.04 * (k + 1) as f32) * b, -0.13 - 0.022 * (k + 1) as f32 + 0.03 * (one(k, 9) - 0.5), fore + thick + 0.002);
            all.limb(from, to, 0.0046, 0.004, paint(Kind::Rubber, [24.0, 23.0, 22.0]));
            from = to;
        }
    }
    all.fine = false;
}

/// One that lies there to be picked up.
pub fn thing(kind: LootKind, kit: Kit, at: V, seed: u64, point: f32) -> Model {
    let odd = hash2(seed ^ 0x7468_696e, (at[0] * 50.0) as i32, (at[2] * 50.0) as i32);
    let mut all = Heap { all: Vec::with_capacity(60), least: point * 0.3, ..Heap::default() };
    let own = lerp([78.0, 92.0, 62.0], [92.0, 90.0, 80.0], (odd >> 8 & 255) as f32 / 255.0);
    let marks;
    if kind == LootKind::Helmet {
        // On its rim, a little to one side.
        let axes = frame([0.0, 0.0, 1.0], unit([0.1, 1.0, 0.0]));
        helmet(&mut all, kit, [0.0, if kit.level == 3 { 0.115 } else { 0.05 }, 0.0], axes, own, odd);
        // Without a head in it one sees the lining, and no strap under a chin.
        all.all.retain(|s| !(s.paint.kind == Kind::Rubber && s.paint.c == STRAP && s.ends[1].0[1] < -0.04));
        all.drum([0.0, 0.026, -0.004], [0.0, 0.03, -0.004], 0.108, paint(Kind::Rubber, [26.0; 3]));
        marks = vec![patch([0.0, -0.02], [0.0, 0.02], 0.14, 0.05, 0.55)];
    } else {
        // On its back.
        let thick = [0.0, 0.017, 0.024, 0.032][usize::from(kit.level.min(3))];
        // The front falls on the back; what is sewn on it stands off as it did.
        let front = 2.4 * thick + 0.012;
        let chest = |x: f32, y: f32, z: f32| [x, thick + if z > 0.118 { front + z - 0.118 } else { front * (z + 0.122) / 0.24 }, y + 0.22];
        let axes = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];
        vest(&mut all, kit, &Trunk { chest: &chest, axes, long: 0.545, broad: 1.0, coat: 0.0, deep: 0.22 }, own, odd);
        marks = vec![patch([-0.06, -0.14], [-0.06, 0.12], 0.12, 0.05, 0.55), patch([0.06, -0.14], [0.06, 0.12], 0.12, 0.05, 0.55)];
    }
    let mut m = Model::new(at, (odd & 255) as f32 / 255.0 * std::f32::consts::TAU, all.all);
    m.dark = marks;
    m
}

/// The pieces of one that broke, `since` seconds after it did. `lies`: how high the ground is under a place.
pub fn bits(b: &Bits, since: f32, lies: &dyn Fn(f32, f32, f32) -> f32, point: f32) -> Model {
    let mut all = Heap { all: Vec::with_capacity(16), least: point * 0.12, fine: true, ..Heap::default() };
    let key = hash2(b.step ^ 0x6269_7473, (b.at[0] * 16.0) as i32, (b.at[2] * 16.0) as i32);
    for k in 0..if b.piece == Piece::Vest { 9 } else { 13 } {
        let one = |n: i32| (hash2(key, k, n) & 0xffff) as f32 / 65535.0;
        let round = one(1) * std::f32::consts::TAU;
        // Out to all sides, more of them on with the round.
        let goes = [b.way[0] * 1.6 + round.sin() * (0.6 + 1.6 * one(2)), 0.8 + 2.2 * one(3), b.way[1] * 1.6 + round.cos() * (0.6 + 1.6 * one(2))];
        let bed = lies(b.at[0] + goes[0] * 0.5, b.at[2] + goes[2] * 0.5, b.at[1] - 0.5);
        let down = (goes[1] + (goes[1] * goes[1] + 19.6 * (b.at[1] - bed).max(0.0)).sqrt()) / 9.8;
        let t = since.min(down);
        let p = [b.at[0] + goes[0] * t, (b.at[1] + goes[1] * t - 4.9 * t * t).max(bed) + 0.008, b.at[2] + goes[2] * t];
        let still = since >= down;
        let tilt = if still { 0.0 } else { 14.0 * (one(4) - 0.5) * t };
        let axes = frame(unit([round.cos(), tilt.sin(), round.sin()]), unit([0.3 * tilt.sin(), tilt.cos(), 0.2]));
        let big = 0.014 + 0.032 * one(5) * one(6);
        let (kind, c) = match b.piece { Piece::Vest => (Kind::Canvas, if k % 3 == 0 { BARE } else { b.c }), Piece::Visor if k % 2 == 0 => (Kind::Glass, b.c), _ => (Kind::Metal, if k % 4 == 0 { BARE } else { b.c }) };
        all.cube(sub(p, b.at), [big, 0.004, big * (0.5 + 0.7 * one(7))], axes, paint(kind, c));
    }
    Model::new(b.at, 0.0, all.all)
}

