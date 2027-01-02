//! Somebody as `detailed` draws him: the same person in the same pose as in people.rs, with muscles under his clothes, seams and pockets on them, fingers
//! about what he holds, laces in his boots, and what he carries on his vest. What is thinner than a part of a point is left out, so that from afar he costs
//! no more than the plainer one.

use sandbox_world::rng::hash2;

use super::super::armband;
use super::super::armour::Kit;
use super::super::wear::{Before, EARS, EYES, NIGHT};
use super::super::world::Fighter;
use super::armour::{helmet_paint, vest_paint, Trunk};
use super::people::{bend, lies, Doing, Head, Pose, Wear, HIP, MUZZLE, SHIN, THIGH};
use super::gloves::{at_the_fore_end, at_the_grip, free, Soft};
use super::rifles::{self, of, steel, Bench, Cycle, POLY, RUBBER, STEEL};
use super::reloads::{Frame, Moment};
use super::rig::{self, Hand, Rig};
use super::solid::{add, cross, dot, frame, len, lerp, mul, paint, sub, unit, Heap, Kind, Paint, V};
use super::{dark, Model};

/// Nobody is made finer than a point of this many metres shows, and nothing thinner than this part of a point.
const LEAST: f32 = 0.55;

/// The cloth of somebody as it is drawn here.
fn finer(p: Paint) -> Paint {
    let earth = |c: V, by: f32| lerp(mul(c, by), [104.0, 84.0, 58.0], 0.30);
    match p.kind {
        Kind::Camo => Paint { c2: earth(p.c2, 0.92), c3: lerp(mul(p.c, 1.22), [150.0, 140.0, 108.0], 0.35), kind: Kind::Drab, ..p },
        Kind::Cloth => Paint { c2: p.c, c3: p.c, kind: Kind::Drab, ..p },
        Kind::Rubber => Paint { kind: Kind::Hide, ..p },
        Kind::Canvas => Paint { kind: Kind::Nylon, ..p },
        Kind::Metal => Paint { kind: Kind::Steel, c2: rifles::BARE, ..p },
        _ => p,
    }
}

/// The same cloth, darker in all its colours.
fn dim(p: Paint, by: f32) -> Paint {
    Paint { c: mul(p.c, by), c2: mul(p.c2, by), c3: mul(p.c3, by), ..p }
}

/// What people.rs does not say about somebody, always the same for the same one.
struct More {
    scarf: Option<Paint>,
    gloves: Option<V>,
    watch: bool,
    holster: bool,
    /// Sleeves and trousers a little wider or closer.
    loose: f32,
    /// How heavy he is.
    heavy: f32,
    webbing: V,
}

impl More {
    fn of(seed: u64, who: usize, w: &Wear) -> Self {
        let odd = hash2(seed ^ 0x6d6f_7265, who as i32, 21);
        let part = |k: u32| (odd >> (k * 8) & 255) as f32 / 255.0;
        let scarfs: [V; 4] = [[142.0, 126.0, 94.0], [84.0, 90.0, 70.0], [98.0, 92.0, 88.0], [120.0, 82.0, 64.0]];
        More {
            scarf: (odd >> 50 & 7 < 3).then(|| of(Kind::Drab, scarfs[(odd >> 53 & 3) as usize], odd as u32)),
            gloves: (w.gloves || odd >> 56 & 3 > 0).then(|| [[62.0, 60.0, 56.0], [122.0, 104.0, 76.0], [82.0, 84.0, 68.0]][(odd >> 58 & 255) as usize % 3]),
            watch: odd >> 47 & 1 == 0,
            holster: odd >> 48 & 3 == 0,
            loose: 0.95 + 0.14 * part(1),
            heavy: 0.95 + 0.13 * part(2),
            webbing: [[96.0, 92.0, 70.0], [72.0, 74.0, 72.0], [134.0, 116.0, 84.0]][(odd >> 40 & 255) as usize % 3],
        }
    }
}

/// A hand that is made, in its leather or its skin.
fn puts(all: &mut Heap, soft: &Soft, o: V, axes: [V; 3], c: Paint, backs: Paint) {
    let airs = soft.airs();
    let small = std::mem::replace(&mut all.fine, false);
    let gloved = c.kind == Kind::Mitt;
    all.made(o, axes, &soft.forms[0], &airs, if gloved { Paint { kind: Kind::Glove, ..c } } else { c });
    all.fine = true;
    if gloved {
        all.made(o, axes, &soft.forms[1], &airs, Paint { kind: Kind::Pad, ..backs });
    }
    all.fine = small;
}

/// A sleeve that is made, over an arm by its shoulder, elbow and wrist. `wide`: how thick it is at the shoulder, at the elbow and at the wrist, and `low`: what
/// of it the forearm has, which another garment may cover. The gauntlet of a glove and its strap look out of it.
#[allow(clippy::too_many_arguments)]
fn made_sleeve(all: &mut Heap, shoulder: V, elbow: V, wrist: V, out: V, wide: [f32; 2], cloth: Paint, hem: Paint, glove: Option<(Paint, Paint)>) {
    use super::gloves::{sleeve, upper_sleeve, FOREARM, UPPER_ARM};
    let axes = |from: V, to: V| { let y = unit(sub(to, from)); let x = unit(sub(out, mul(y, dot(out, y)))); [x, y, cross(x, y)] };
    let small = std::mem::replace(&mut all.fine, false);
    let (up, low) = (upper_sleeve(), sleeve());
    let woven = |p: Paint| Paint { kind: if p.kind == Kind::Drab { Kind::Woven } else { p.kind }, ..p };
    all.made_as(shoulder, axes(shoulder, elbow), [wide[0] / 0.0615, len(sub(elbow, shoulder)) / UPPER_ARM, wide[0] / 0.0615], &up.forms[0], &up.airs(), woven(cloth));
    let (by, ways, airs) = ([wide[1] / 0.0560, len(sub(wrist, elbow)) / FOREARM * 1.10, wide[1] / 0.0560], axes(elbow, wrist), low.airs());
    all.made_as(elbow, ways, by, &low.forms[0], &airs, woven(cloth));
    all.fine = true;
    all.made_as(elbow, ways, by, &low.forms[1], &airs, woven(hem));
    if let Some((glove, strap)) = glove {
        let by = [1.0, by[1], 1.0];
        all.made_as(elbow, ways, by, &low.forms[2], &airs, Paint { kind: Kind::Glove, ..glove });
        all.made_as(elbow, ways, by, &low.forms[3], &airs, Paint { kind: Kind::Pad, ..strap });
    }
    all.fine = small;
}

/// Both hands about a gun: palms, and fingers of two joints that close round the grip and the fore end. `left`: how far before the grip the left one holds.
pub fn hands(b: &mut Bench, right: bool, left: Option<f32>, c: Paint, backs: Paint) {
    if b.near(0.0075) {
        if right {
            puts(b.all, at_the_grip(), b.o, b.axes, c, backs);
        }
        if let Some(z) = left {
            puts(b.all, at_the_fore_end(), b.at(0.0, 0.0, z), b.axes, c, backs);
        }
        return;
    }
    let all_of_them = b.near(0.009);
    let from = b.all.all.len();
    b.limb([0.010, -0.040, -0.062], [0.012, -0.096, -0.080], 0.027, 0.027, c);
    b.all.fine = true;
    b.limb([0.030, -0.048, -0.064], [0.030, -0.088, -0.078], 0.0145, 0.0140, backs);
    b.drum([0.014, -0.098, -0.086], [0.016, -0.106, -0.101], 0.0300, backs);
    if all_of_them {
        for k in 0..3 {
            let y = -0.054 - 0.0205 * k as f32;
            b.limb([0.033, y, -0.056], [0.0295, y - 0.004, -0.008], 0.0110, 0.0100, c);
            b.limb([0.0295, y - 0.004, -0.008], [0.006, y - 0.006, 0.0055], 0.0100, 0.0092, c);
            b.limb([0.006, y - 0.006, 0.0055], [-0.018, y - 0.006, -0.008], 0.0092, 0.0080, c);
        }
        // The thumb over the other side, and the finger along the gun: it is not on the trigger.
        b.limb([-0.004, -0.030, -0.070], [-0.022, -0.026, -0.038], 0.0135, 0.0115, c);
        b.limb([-0.022, -0.026, -0.038], [-0.0215, -0.019, -0.006], 0.0110, 0.0090, c);
        b.limb([0.032, -0.036, -0.046], [0.0265, -0.018, 0.006], 0.0112, 0.0100, c);
        b.limb([0.0265, -0.018, 0.006], [0.0215, -0.014, 0.050], 0.0098, 0.0080, c);
    } else {
        b.limb([0.028, -0.070, -0.030], [0.000, -0.078, 0.000], 0.026, 0.022, c);
    }
    b.all.fine = false;
    if !right {
        b.all.all.truncate(from);
    }
    if let Some(z) = left {
        b.limb([-0.020, -0.050, z - 0.048], [-0.003, -0.049, z + 0.032], 0.0245, 0.0225, c);
        b.all.fine = true;
        b.limb([-0.034, -0.050, z - 0.040], [-0.027, -0.048, z + 0.016], 0.0145, 0.0135, backs);
        b.drum([-0.030, -0.060, z - 0.062], [-0.028, -0.058, z - 0.046], 0.0290, backs);
        if all_of_them {
            for k in 0..4 {
                let (z, short) = (z - 0.030 + 0.0215 * k as f32, if k == 0 { 0.006 } else { 0.0 });
                b.limb([0.010, -0.048, z], [0.0315, -0.030, z + 0.005], 0.0110, 0.0104, c);
                b.limb([0.0315, -0.030, z + 0.005], [0.0305, -0.002 - short, z + 0.007], 0.0100, 0.0092, c);
                b.limb([0.0305, -0.002 - short, z + 0.007], [0.0225, 0.018 - short, z + 0.007], 0.0090, 0.0076, c);
            }
            b.limb([-0.030, -0.040, z - 0.030], [-0.0320, -0.008, z + 0.002], 0.0130, 0.0112, c);
            b.limb([-0.0320, -0.008, z + 0.002], [-0.0275, 0.012, z + 0.034], 0.0108, 0.0088, c);
        } else {
            b.limb([0.026, -0.024, z], [0.024, 0.002, z + 0.01], 0.020, 0.016, c);
        }
        b.all.fine = false;
    }
}

/// A hand that holds nothing of a gun: open, or closed about something. `ahead` from the wrist on, `back` out of the back of the hand.
pub fn free_hand(all: &mut Heap, palm: V, ahead: V, back: V, side: f32, shut: bool, c: Paint, point: f32) {
    let across = unit(cross(ahead, back));
    let back = cross(across, ahead);
    if point < 0.0075 {
        return puts(all, free(-side, shut), palm, [across, back, ahead], c, Paint { c: mul(c.c, 0.62), ..c });
    }
    let at = |x: f32, y: f32, z: f32| add(palm, add(add(mul(across, x), mul(back, y)), mul(ahead, z)));
    all.flat_limb(at(0.0, 0.0, -0.03), at(0.0, 0.0, 0.035), 0.031, 0.039, across, 0.48, c);
    all.fine = true;
    if point < 0.009 {
        for k in 0..4 {
            let (x, long) = (0.029 - 0.0195 * k as f32, [0.86, 1.0, 0.94, 0.74][if side > 0.0 { k } else { 3 - k }]);
            let bent = if shut { 1.0 } else { 0.28 + 0.05 * k as f32 };
            let (a, b) = (at(x, 0.0, 0.052), at(x, -0.018 * bent, 0.052 + 0.036 * long * (1.0 - 0.3 * bent)));
            all.limb(a, b, 0.0098, 0.0092, c);
            all.limb(b, at(x * 0.95, -0.052 * bent, 0.052 + (0.036 + 0.034 * (1.0 - 1.7 * bent)) * long), 0.0090, 0.0074, c);
        }
        let s = -side;
        all.limb(at(s * 0.026, -0.006, -0.010), at(s * 0.042, -0.018, 0.022), 0.0130, 0.0108, c);
        all.limb(at(s * 0.042, -0.018, 0.022), at(s * if shut { 0.018 } else { 0.044 }, -0.034, 0.050), 0.0104, 0.0084, c);
    } else {
        all.flat_limb(at(0.0, 0.0, 0.04), at(0.0, if shut { -0.03 } else { -0.01 }, if shut { 0.06 } else { 0.11 }), 0.034, 0.024, across, 0.5, c);
    }
    all.fine = false;
}

/// His own hand before the camera on his chest, closed about something at `to`.
pub fn shut_hand(all: &mut Heap, wrist: V, to: V, c: Paint) {
    let ahead = unit(sub(to, wrist));
    all.limb(wrist, to, 0.0290, 0.0320, c);
    free_hand(all, to, ahead, [0.0, 1.0, 0.0], -1.0, true, c, 0.0009);
}

/// A boot from the shin to its toe: shaft, vamp, cap, laces, and a sole with a heel.
fn boot(all: &mut Heap, w: &Wear, knee: V, foot: V, toe: V, side: f32, point: f32) {
    // Boots that go up the shin are of leather, and nobody has white ones.
    let c = if w.high_boots && w.shoes[2] > 70.0 { [w.shoes[0] * 0.66, w.shoes[1] * 0.56, w.shoes[2] * 0.42] } else { w.shoes };
    let shoe = of(Kind::Hide, c, w.top.seed ^ 51);
    let shin = unit(sub(foot, knee));
    let sole = sub(shin, mul(toe, dot(shin, toe)));
    let sole = if len(sole) > 0.2 { unit(sole) } else { [0.0, -1.0, 0.0] };
    let axes = frame(toe, mul(sole, -1.0));
    let at = |x: f32, y: f32, z: f32| add(foot, add(add(mul(axes[0], x), mul(axes[1], y)), mul(axes[2], z)));
    let tread = of(Kind::Tread, [48.0, 45.0, 42.0], 9);
    if w.high_boots {
        all.limb(lerp(knee, foot, 0.66), at(0.0, 0.004, -0.006), 0.056, 0.046, shoe);
        all.fine = true;
        all.limb(lerp(knee, foot, 0.655), lerp(knee, foot, 0.69), 0.0595, 0.0595, Paint { c: mul(shoe.c, 0.8), ..shoe });
        all.fine = false;
    } else {
        all.fine = true;
        all.limb(at(0.0, 0.035, -0.010), at(0.0, 0.015, -0.006), 0.047, 0.046, Paint { c: mul(shoe.c, 0.82), ..shoe });
        all.fine = false;
    }
    // The heel, the instep that falls to the toes, and the cap over them, a little turned out.
    all.ball(at(0.0, -0.024, -0.036), [0.041, 0.047, 0.047], axes, shoe);
    all.flat_limb(at(0.0, -0.014, 0.005), at(side * 0.006, -0.046, 0.118), 0.044, 0.041, axes[0], 0.82, shoe);
    all.ball(at(side * 0.008, -0.046, 0.128), [0.0465, 0.031, 0.056], axes, Paint { c: mul(shoe.c, 0.9), ..shoe });
    all.fine = true;
    // The sole in two pieces with an arch between them.
    let b = &mut Bench { all, o: foot, axes, point };
    b.plate(side * 0.005, &[(0.036, -0.066), (0.168, -0.066), (0.184, -0.074), (0.176, -0.088), (0.040, -0.089)], 0.0455, 0.004, tread);
    b.plate(0.0, &[(-0.084, -0.062), (0.040, -0.064), (0.036, -0.076), (-0.006, -0.079), (-0.012, -0.090), (-0.080, -0.090)], 0.0400, 0.004, tread);
    if point < 0.0045 {
        // Laces over the tongue and up the shaft.
        let lace = of(Kind::Nylon, if w.shoes[0] < 70.0 { [34.0, 32.0, 30.0] } else { [92.0, 78.0, 58.0] }, 3);
        for k in 0..4 {
            let z = 0.032 + 0.021 * k as f32;
            let y = 0.0225 - 0.265 * (z - 0.005);
            b.limb([-0.019, y - 0.003, z + 0.004], [0.019, y - 0.003, z - 0.003], 0.0026, 0.0026, lace);
        }
        if w.high_boots {
            let up = mul(shin, -1.0);
            let front = unit(sub(toe, mul(up, dot(toe, up))));
            for k in 0..4 {
                let o = add(add(foot, mul(up, 0.050 + 0.024 * k as f32)), mul(front, 0.0475 + 0.0016 * k as f32));
                b.all.limb(add(o, mul(axes[0], -0.017)), add(add(o, mul(axes[0], 0.017)), mul(up, 0.006)), 0.0027, 0.0027, lace);
            }
        }
    }
    b.all.fine = false;
}

/// What he wears over his chest: as armour.rs has it, of webbing, with what one carries on it.
#[allow(clippy::too_many_arguments)]
fn vest(all: &mut Heap, kit: Option<Kit>, t: &Trunk, w: &Wear, m: &More, f: &Fighter, point: f32) {
    let gun = f.gun;
    let from = all.all.len();
    let seed = u64::from(w.top.seed);
    let kit = kit.unwrap_or(Kit::new(super::super::world::LootKind::Vest, 2));
    super::armour::vest(all, kit, t, w.vest, seed);
    let base = vest_paint(kit.level, w.vest);
    for s in &mut all.all[from..] {
        // The plates carry rows of bands, all else is plain webbing.
        let flat = s.paint.c == base;
        if s.paint.kind == Kind::Canvas {
            s.paint.kind = if flat && s.is_boxy() { Kind::Molle } else { Kind::Nylon };
        }
    }
    let Trunk { chest, axes, long, broad, coat, .. } = *t;
    let front = 0.118 * broad + coat + [0.0, 0.017, 0.026, 0.034][usize::from(kit.level.min(3))];
    let dark = of(Kind::Nylon, mul(base, 0.78), w.top.seed ^ 17);
    all.fine = true;
    if kit.level > 1 && point < 0.012 {
        // Magazines stand out of their pouches, with a cord over each.
        // As many as he has, side by side.
        let carried = super::reloads::carried(f);
        let n = carried.pouches.min(6);
        let apart = (0.255 / n.max(1) as f32).min(0.085);
        let high = 0.026 * super::reloads::length(usize::from(gun), carried.size);
        for x in (0..n).map(|k| (k as f32 - (n as f32 - 1.0) / 2.0) * apart) {
            let (o, c) = (chest(x * broad, -0.232, front + 0.012), if gun % 4 == 1 { steel([66.0, 62.0, 58.0], 3) } else { of(Kind::Poly, [62.0, 62.0, 62.0], 3) });
            all.cube(add(o, mul(axes[1], high - 0.026)), [(apart * 0.38).min(0.029), high, 0.0105], axes, c);
            if point < 0.005 {
                all.limb(chest((x - 0.012) * broad, -0.252, front + 0.036), chest((x - 0.004) * broad, -0.205, front + 0.018), 0.0022, 0.0022, dark);
                all.limb(chest((x + 0.012) * broad, -0.252, front + 0.036), chest((x + 0.004) * broad, -0.205, front + 0.018), 0.0022, 0.0022, dark);
                all.cube(chest(x * broad, -0.352, front + 0.0365), [0.014, 0.004, 0.0012], axes, Paint { c: mul(base, 0.6), ..dark });
            }
        }
    }
    if point < 0.016 {
        // A radio high on his left, its aerial, and the cord to what he speaks into.
        let box_at = chest(-0.118 * broad, -0.155, front - 0.004);
        all.cube(box_at, [0.026, 0.046, 0.017], axes, of(Kind::Poly, [56.0, 58.0, 56.0], 5));
        all.limb(chest(-0.132 * broad, -0.110, front - 0.004), chest(-0.140 * broad, 0.045, front - 0.030), 0.0042, 0.0026, of(Kind::Poly, [40.0; 3], 5));
        if point < 0.005 {
            all.drum(chest(-0.108 * broad, -0.109, front - 0.004), chest(-0.108 * broad, -0.096, front - 0.004), 0.0062, of(Kind::Poly, [40.0; 3], 5));
            all.cube(chest(0.085 * broad, -0.085, front * 0.9), [0.014, 0.021, 0.010], axes, of(Kind::Poly, [46.0; 3], 6));
            for (a, b) in [((-0.100, -0.120), (-0.04, -0.098)), ((-0.04, -0.098), (0.03, -0.098)), ((0.03, -0.098), (0.080, -0.100))] {
                all.limb(chest(a.0 * broad, a.1, front + 0.004), chest(b.0 * broad, b.1, front + 0.004), 0.0028, 0.0028, of(Kind::Poly, [38.0; 3], 6));
            }
            // A band to stop blood, a field for a patch, buckles at the shoulders.
            all.cube(chest(0.126 * broad, -0.205, front - 0.016), [0.010, 0.044, 0.016], axes, of(Kind::Nylon, [176.0, 96.0, 44.0], 7));
            all.cube(chest(-0.012 * broad, -0.136, front + 0.0016), [0.040, 0.016, 0.0016], axes, of(Kind::Nylon, mul(base, 0.62), 8));
            for s in [-1.0f32, 1.0] {
                all.cube(chest(s * 0.097, -0.072, front * 0.72), [0.0165, 0.011, 0.006], frame(unit(add(axes[2], mul(axes[1], 0.9))), axes[1]), of(Kind::Poly, [42.0; 3], 4));
            }
        }
    }
    if kit.level > 1 && point < 0.016 {
        // At his left hip a bag for empty ones, at the right one for dressings.
        let y = -long * 0.66;
        all.cube(chest(-0.176 * broad - coat, y, 0.030), [0.026, 0.062, 0.060], axes, dark);
        all.cube(chest(0.178 * broad + coat, y + 0.006, -0.010), [0.028, 0.055, 0.056], axes, of(Kind::Nylon, mul(m.webbing, 0.9), 9));
        if point < 0.005 {
            all.cube(chest(0.206 * broad + coat, y + 0.010, -0.010), [0.0012, 0.006, 0.018], axes, of(Kind::Plain, [176.0, 52.0, 46.0], 1));
            all.cube(chest(0.206 * broad + coat, y + 0.010, -0.010), [0.0012, 0.018, 0.006], axes, of(Kind::Plain, [176.0, 52.0, 46.0], 1));
        }
    }
    all.fine = false;
}

/// His helmet with what is on it, glasses, headset and the sight for the night.
fn on_the_head(all: &mut Heap, w: &Wear, p: &Pose, f: &Fighter, band: Option<V>, point: f32) {
    let axes = frame(p.looks, p.crown);
    let at = |x: f32, y: f32, z: f32| add(add(add(p.head, mul(axes[0], x)), mul(axes[1], y)), mul(axes[2], z));
    let seed = u64::from(w.top.seed);
    let kit = f.helmet.then(|| f.helmet_worn().unwrap_or(Kit::new(super::super::world::LootKind::Helmet, 2)));
    let gear = &f.kit.gear;
    let poly = of(Kind::Poly, [48.0, 49.0, 50.0], 4);
    if let Some(kit) = kit {
        let from = all.all.len();
        super::armour::helmet(all, kit, p.head, axes, w.helmet.1, seed);
        let c = helmet_paint(kit.level, w.helmet.1, seed);
        for s in &mut all.all[from..] {
            s.paint = match s.paint.kind {
                Kind::Camo => finer(Paint { c2: mul(c, 0.7), ..s.paint }),
                Kind::Metal => Paint { c2: lerp(s.paint.c, rifles::BARE, 0.6), ..of(if kit.level == 1 { Kind::Poly } else { Kind::Steel }, s.paint.c, 5) },
                Kind::Canvas => Paint { kind: Kind::Nylon, ..s.paint },
                Kind::Rubber => Paint { kind: Kind::Poly, ..s.paint },
                _ => s.paint,
            };
        }
        all.fine = true;
        if kit.level == 2 && point < 0.007 {
            // The plate before, with its three screws and the shroud; slots in the rails; fields for patches; the seam of the cover and its rim.
            all.cube(at(0.0, 0.086, 0.1265), [0.0140, 0.0150, 0.0035], axes, steel([62.0, 62.0, 62.0], 2));
            for (x, y) in [(0.0, 0.111), (-0.016, 0.073), (0.016, 0.073)] {
                all.drum(at(x, y, 0.110 + 0.1 * (0.1 - y)), at(x, y, 0.1285 - 0.25 * (y - 0.073)), 0.0032, steel([96.0, 96.0, 94.0], 2));
            }
            for s in [-1.0f32, 1.0] {
                for k in 0..4 {
                    all.cube(at(s * 0.1215, 0.045, -0.052 + 0.028 * k as f32), [0.0008, 0.0052, 0.0080], axes, of(Kind::Poly, [20.0; 3], 1));
                }
                all.cube(at(s * 0.072, 0.118, 0.010), [0.020, 0.0016, 0.030], frame(axes[2], unit(add(axes[1], mul(axes[0], s * 0.85)))), of(Kind::Nylon, mul(c, 0.72), 3));
                all.ball(at(s * 0.126, -0.010, 0.0), [0.007, 0.030, 0.025], axes, of(Kind::Poly, [74.0, 78.0, 66.0], 3));
            }
            for k in 0..8 {
                let a = -1.25 + 0.357 * k as f32;
                let p = |a: f32| at(0.1185 * a.sin(), 0.020 - 0.028 * (1.0 - a.cos()) * 0.3, -0.004 + 0.1325 * a.cos());
                all.limb(p(a), p(a + 0.357), 0.0046, 0.0046, of(Kind::Nylon, mul(c, 0.62), 2));
            }
        }
        if point < 0.007 {
            // The cup under the chin.
            all.flat_limb(at(-0.016, -0.116, 0.052), at(0.016, -0.116, 0.052), 0.0165, 0.0165, axes[1], 0.5, of(Kind::Nylon, [58.0, 56.0, 50.0], 2));
        }
        if let Some(c) = band {
            // A patch of his side's colour at the back of it and one over the crown: seen from behind and from above.
            let (high, deep) = match kit.level { 1 => (0.034, 0.1355), 2 => (0.038, 0.1295), _ => (0.034, 0.1495) };
            let to = unit(add(mul(axes[2], -1.0), mul(axes[1], 0.42)));
            all.cube(at(0.0, high + 0.045, -deep * 0.930), [0.036, 0.024, 0.0042], frame(to, axes[1]), of(Kind::Band, c, 3));
            all.cube(at(0.0, high + [0.0, 0.113, 0.110, 0.117][usize::from(kit.level.min(3))], -0.030), [0.030, 0.030, 0.0042], frame(unit(add(axes[1], mul(axes[2], -0.20))), axes[2]), of(Kind::Band, c, 3));
        }
        all.fine = false;
    }
    all.fine = true;
    match gear.before {
        Before::Night if gear.has[NIGHT] > 0 => {
            let n: &[f32] = match gear.has[NIGHT] { 3 => &[-0.032, 0.032], 4 => &[-0.066, -0.026, 0.026, 0.066], _ => &[0.0] };
            all.cube(at(0.0, 0.062, 0.135), [0.0105, 0.030, 0.0125], axes, poly);
            all.cube(at(0.0, 0.034, 0.138), [0.012 + 0.012 * n.len() as f32, 0.0075, 0.0140], axes, poly);
            for x in n {
                let out = if n.len() > 2 && x.abs() > 0.05 { x.signum() * 0.03 } else { 0.0 };
                all.drum(at(*x, 0.008, 0.104), at(*x + out, 0.008, 0.178), 0.0190, poly);
                all.drum(at(*x + out * 0.6, 0.008, 0.160), at(*x + out, 0.008, 0.182), 0.0215, poly);
                all.drum(at(*x + out, 0.008, 0.1815), at(*x + out * 1.02, 0.008, 0.1830), 0.0165, Paint { c2: if gear.has[NIGHT] == 5 { [190.0, 90.0, 40.0] } else { [50.0, 150.0, 80.0] }, ..paint(Kind::Lens, [22.0, 26.0, 24.0]) });
            }
        }
        Before::Shades if gear.has[EYES] > 0 => {
            for s in [-1.0f32, 1.0] {
                all.ball(at(s * 0.032, 0.007, 0.083), [0.029, 0.021, 0.0165], axes, Paint { c2: [120.0, 86.0, 50.0], ..paint(Kind::Lens, [26.0, 24.0, 24.0]) });
                all.limb(at(s * 0.060, 0.014, 0.072), at(s * 0.085, 0.010, -0.002), 0.0036, 0.0036, poly);
            }
            all.limb(at(-0.056, 0.024, 0.082), at(0.056, 0.024, 0.082), 0.0036, 0.0036, poly);
        }
        _ => {}
    }
    if gear.has[EARS] == super::super::earwear::HEADSET && !kit.is_some_and(|k| k.level != 1) {
        for s in [-1.0f32, 1.0] {
            all.ball(at(s * 0.099, -0.006, -0.002), [0.024, 0.042, 0.034], axes, of(Kind::Poly, [72.0, 78.0, 62.0], 6));
        }
        if kit.is_none() {
            let arc = |k: i32| { let a = k as f32 * 0.42; at(0.101 * a.sin(), 0.030 + 0.112 * a.cos(), -0.004) };
            (-4..4).for_each(|k| all.limb(arc(k), arc(k + 1), 0.0062, 0.0062, poly));
        }
        all.limb(at(-0.096, -0.030, 0.012), at(-0.030, -0.066, 0.092), 0.0030, 0.0036, poly);
    }
    all.fine = false;
}

/// A pack with a lid, pockets, straps with buckles and a mat under it.
#[allow(clippy::too_many_arguments)]
fn pack(all: &mut Heap, chest: &dyn Fn(f32, f32, f32) -> V, axes: [V; 3], big: f32, c: V, back: f32, out: f32, seed: u32, band: Option<V>, point: f32) {
    let bag = of(Kind::Nylon, c, seed ^ 13);
    let (darker, strap) = (Paint { c: mul(c, 0.78), ..bag }, of(Kind::Nylon, mul(c, 0.62), seed ^ 14));
    let (half, deep) = (0.215 * big, 0.075 * big);
    let b = &mut Bench { all, o: chest(0.0, -0.2, back - deep), axes: [mul(axes[0], -1.0), axes[1], mul(axes[2], -1.0)], point };
    // Full things bulge: a box with its corners taken off, and a ball that looks out of it on every side.
    b.plate(0.0, &[(-deep, -half * 0.94), (-deep, half * 0.86), (deep * 0.55, half * 0.92), (deep * 1.02, half * 0.62), (deep * 1.10, -half * 0.70), (deep * 0.7, -half)], 0.140 * big, 0.022, bag);
    b.ball([0.0, -0.02, deep * 0.12], [0.152 * big, half * 1.0, deep * 1.16], bag);
    // The lid, drawn down over it.
    b.plate(0.0, &[(-deep, half * 0.72), (-deep, half * 1.06), (deep * 0.5, half * 1.10), (deep * 1.16, half * 0.84), (deep * 1.20, half * 0.56)], 0.136 * big, 0.018, darker);
    b.all.fine = true;
    b.plate(0.0, &[(deep * 0.9, -half * 0.72), (deep * 0.9, half * 0.18), (deep * 1.44, half * 0.06), (deep * 1.52, -half * 0.60), (deep * 1.34, -half * 0.74)], 0.094 * big, 0.014, darker);
    for s in [-1.0f32, 1.0] {
        b.plate(s * 0.150 * big, &[(-deep * 0.6, -half * 0.78), (-deep * 0.6, half * 0.02), (deep * 0.6, -half * 0.06), (deep * 0.66, -half * 0.74)], 0.027 * big, 0.010, darker);
        if b.near(0.010) {
            // Straps that draw it together, each with its buckle.
            for y in [half * 0.34, -half * 0.44] {
                b.cube([s * 0.1505 * big, y, 0.0], [0.0024, 0.0110, deep * 0.98], strap);
            }
            b.cube([s * 0.062 * big, half * 0.30, deep * 1.13], [0.0105, half * 0.46, 0.0032], strap);
            b.cube([s * 0.062 * big, half * 0.20, deep * 1.17], [0.0150, 0.0135, 0.0050], of(Kind::Poly, [40.0; 3], 2));
        }
    }
    if b.near(0.006) {
        b.cube([0.0, -half * 0.02, deep * 1.48], [0.080 * big, 0.0026, 0.0040], of(Kind::Poly, [34.0; 3], 2));
        b.limb([-0.030, half * 1.05, -deep * 0.5], [0.0, half * 1.05 + 0.022, -deep * 0.5], 0.0060, 0.0060, strap);
        b.limb([0.0, half * 1.05 + 0.022, -deep * 0.5], [0.030, half * 1.05, -deep * 0.5], 0.0060, 0.0060, strap);
    }
    b.all.fine = false;
    // A mat rolled up below.
    b.drum([-0.165 * big, -half * 1.06, 0.004], [0.165 * big, -half * 1.06, 0.004], 0.043 * big, of(Kind::Drab, lerp(c, [84.0, 92.0, 70.0], 0.6), seed ^ 15));
    b.all.fine = true;
    for s in [-1.0f32, 1.0] {
        b.drum([s * 0.090 * big - 0.008, -half * 1.06, 0.004], [s * 0.090 * big + 0.008, -half * 1.06, 0.004], 0.0450 * big, strap);
    }
    if let Some(c) = band {
        b.cube([0.0, half * 0.66, deep * 1.200], [0.058 * big, 0.026, 0.0050], of(Kind::Band, c, 3));
        b.cube([0.0, half * 1.085, -deep * 0.1], [0.058 * big, 0.0045, 0.030], of(Kind::Band, c, 3));
    }
    let all = &mut *b.all;
    for s in [-1.0f32, 1.0] {
        let wide = of(Kind::Nylon, mul(c, 0.84), seed ^ 16);
        all.flat_limb(chest(s * 0.108, -0.020, back + 0.020), chest(s * 0.112, 0.004, -0.020), 0.030, 0.030, axes[0], 0.42, wide);
        all.flat_limb(chest(s * 0.112, 0.004, -0.020), chest(s * 0.118, -0.100, 0.106 + out), 0.030, 0.027, axes[0], 0.42, wide);
        all.flat_limb(chest(s * 0.118, -0.100, 0.106 + out), chest(s * 0.158, -0.290, 0.050), 0.0150, 0.0130, axes[1], 0.34, strap);
    }
    all.fine = false;
}

fn dress(all: &mut Heap, w: &Wear, m: &More, r: &Rig, f: &Fighter, with_pack: bool, band: Option<V>, point: f32) {
    let p = &r.pose;
    let (b, skin) = (broad(w, m), paint(Kind::Skin, w.skin));
    let (top, legs) = (finer(w.top), finer(w.legs));
    let spine = sub(p.neck, p.hips);
    let up = unit(spine);
    let square = |across: V| unit(sub(across, mul(up, dot(across, up))));
    let (low, high) = (square(p.across[0]), square(p.across[1]));
    let on = |t: f32| lerp(p.hips, p.neck, t);
    let fore = cross(high, up);
    let chest = |x: f32, y: f32, z: f32| add(add(add(p.neck, mul(high, x)), mul(up, y)), mul(fore, z));
    let axes = [high, up, fore];
    let hip_axes = [low, up, cross(low, up)];
    let coat = if w.jacket { 0.014 } else { 0.0 };
    let long = len(spine);
    let webbing = of(Kind::Nylon, mul(m.webbing, 0.85), w.top.seed ^ 61);

    // ---- The trunk. Broad over the ribs, drawn in above the hips, with a seat and shoulders that slope.
    all.flat_limb(on(0.03), on(0.24), 0.155 * b, 0.140 * b, low, 0.74, legs);
    let hip = |x: f32, y: f32, z: f32| add(add(add(p.hips, mul(hip_axes[0], x)), mul(hip_axes[1], y)), mul(hip_axes[2], z));
    all.limb(hip(-0.050 * b, -0.050, -0.032), hip(0.050 * b, -0.050, -0.032), 0.094, 0.094, legs);
    let from = all.all.len();
    all.flat_limb(on(0.22), add(p.neck, mul(up, -0.17)), 0.145 * b * (0.4 + 0.6 * m.heavy) + coat, 0.173 * b + coat, high, 0.67, top);
    all.with(from, |s| s.crease = [1.0, 0.25]);
    for s in [-1.0f32, 1.0] {
        // From the neck down to the shoulders, in one slope before and behind.
        all.limb(chest(s * 0.026, 0.004, -0.014), chest(s * 0.150 * b, -0.064, -0.004), 0.050, 0.0585 + coat * 0.5, top);
        all.limb(chest(s * 0.050, -0.090, -0.012), chest(s * 0.150 * b, -0.084, -0.004), 0.098 + coat * 0.6, 0.0620 + coat * 0.5, top);
    }
    all.fine = true;
    if w.jacket || w.loose {
        let from = all.all.len();
        all.flat_drum(add(p.hips, mul(up, if w.jacket { -0.085 } else { -0.045 })), on(0.34), 0.164 * b + coat, low, 0.77, top);
        all.with(from, |s| s.rag = 0.34);
        if w.jacket {
            // The zip under its flap, two pockets on the chest and two below, each with its lid.
            all.cube(chest(0.0, -0.29, 0.1205 * b + coat), [0.0170, 0.230, 0.0036], axes, dim(top, 0.88));
            all.cube(chest(0.0155, -0.29, 0.1245 * b + coat), [0.0016, 0.225, 0.0012], axes, steel([104.0, 102.0, 96.0], 2));
            for s in [-1.0f32, 1.0] {
                all.cube(chest(s * 0.082, -0.180, 0.1110 * b + coat), [0.046, 0.052, 0.0110], axes, dim(top, 0.95));
                all.cube(chest(s * 0.082, -0.140, 0.1165 * b + coat), [0.048, 0.0165, 0.0110], axes, dim(top, 0.84));
                all.cube(hip(s * 0.092, 0.035, 0.1060 * b + coat), [0.052, 0.046, 0.0150], frame(add(hip_axes[2], mul(hip_axes[0], s * 0.45)), up), dim(top, 0.93));
            }
        } else if point < 0.006 {
            // A row of buttons.
            for k in 0..5 {
                all.drum(chest(0.0, -0.10 - 0.075 * k as f32, 0.110 * b), chest(0.0, -0.10 - 0.075 * k as f32, 0.1275 * b), 0.0052, of(Kind::Poly, mul(top.c, 0.6), 2));
            }
        }
    } else {
        all.flat_drum(on(0.150), on(0.222), 0.161 * b, low, 0.77, of(Kind::Nylon, [72.0, 64.0, 50.0], 2));
        all.cube(add(on(0.186), mul(fore, 0.126 * b)), [0.024, 0.019, 0.0055], axes, steel([124.0, 120.0, 104.0], 2));
        if point < 0.006 {
            for a in [-0.9f32, -0.45, 0.45, 0.9, 2.2, 3.14, 4.08] {
                let out = add(mul(low, a.sin()), mul(cross(low, up), a.cos()));
                all.cube(add(on(0.186), add(mul(low, a.sin() * 0.162 * b), mul(cross(low, up), a.cos() * 0.1255 * b))), [0.0062, 0.0270, 0.0035], frame(out, up), legs);
            }
        }
    }
    all.fine = false;

    // ---- Neck and collar.
    all.limb(add(p.neck, mul(up, -0.05)), sub(p.head, mul(p.crown, 0.05)), 0.0620, 0.0570, skin);
    if let Some(c) = m.scarf {
        // Wound twice about his neck, with an end that hangs down before.
        for (row, (r, y)) in [(0.072f32, 0.020f32), (0.064, 0.052)].into_iter().enumerate() {
            let at = |k: i32| { let a = k as f32 * 0.898 + row as f32 * 0.4; chest(a.sin() * r, y + 0.008 * (a * 2.0 + row as f32).sin(), a.cos() * r * 0.86 + 0.008) };
            (0..7).for_each(|k| all.limb(at(k), at(k + 1), 0.0275, 0.0265, c));
        }
        all.fine = true;
        all.flat_limb(chest(0.030, 0.005, 0.088), chest(0.050, -0.085, 0.122), 0.030, 0.040, high, 0.4, c);
        all.fine = false;
    } else if w.head == Head::Hood && !f.helmet {
        all.limb(chest(-0.070, 0.0, -0.070), chest(0.070, 0.0, -0.070), 0.055, 0.055, top);
        all.limb(chest(-0.070, 0.0, -0.065), chest(-0.050, -0.010, 0.055), 0.034, 0.020, top);
        all.limb(chest(0.070, 0.0, -0.065), chest(0.050, -0.010, 0.055), 0.034, 0.020, top);
    } else if w.jacket || !w.short_sleeves {
        // A collar that stands open before.
        all.limb(chest(0.0, -0.035, 0.0), chest(0.0, 0.018, 0.0), 0.0770, 0.0650, top);
        all.fine = true;
        let at = |k: i32| { let a = 0.42 + (k as f32 / 8.0) * (std::f32::consts::TAU - 0.84); chest(a.sin() * 0.0640, 0.024 - 0.022 * (0.5 + 0.5 * a.cos()).powi(3), a.cos() * 0.0600 + 0.004) };
        (0..8).for_each(|k| all.flat_limb(at(k), at(k + 1), 0.0250, 0.0250, up, 0.34, dim(top, 0.94)));
        all.fine = false;
    }
    let from = all.all.len();
    super::people::head(all, w, p, f);
    if f.helmet {
        // The head by itself; what is on it is made here.
        let skull = all.all[from..].iter().take_while(|s| matches!(s.paint.kind, Kind::Face)).count();
        all.all.truncate(from + skull);
    }
    for s in &mut all.all[from..] {
        if s.paint.kind == Kind::Hair {
            s.paint.kind = Kind::Strands;
        } else if s.paint.kind != Kind::Face {
            s.paint = finer(s.paint);
        }
    }
    all.fine = false;
    on_the_head(all, w, p, f, band, point);

    // ---- Arms.
    let grip = p.gun.map(|(grip, dir, up)| (grip, frame(dir, up)));
    let glove = m.gloves.map_or(skin, |c| of(Kind::Mitt, c, w.top.seed ^ 23));
    let backs = m.gloves.map_or(skin, |c| of(Kind::Nylon, mul(c, 0.82), w.top.seed ^ 24));
    for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let (shoulder, elbow, wrist) = (r.shoulder[k], r.elbow[k], r.wrist[k]);
        let out = mul(high, side);
        let wide = m.loose;
        if w.short_sleeves {
            let hem = lerp(shoulder, elbow, 0.60);
            all.sleeve(shoulder, hem, 0.063 * b, 0.060 * b * wide, out, 0.0, [0.5, 0.9], top);
            all.limb(shoulder, elbow, 0.050, 0.041, skin);
            all.sleeve(elbow, lerp(elbow, wrist, 0.36), 0.0400, 0.0440, out, 0.0, [0.0; 2], skin);
            all.limb(lerp(elbow, wrist, 0.34), wrist, 0.0438, 0.0275, skin);
            all.fine = true;
            all.sleeve(lerp(shoulder, elbow, 0.55), lerp(shoulder, elbow, 0.61), 0.0618 * b * wide, 0.0618 * b * wide, out, 0.15, [0.0; 2], dim(top, 0.88));
            all.fine = false;
        } else {
            let (r, thin) = (0.0535 * wide + coat * 0.6, 0.0385 * wide + coat * 0.4);
            let made = point < 0.0075;
            if made {
                made_sleeve(all, shoulder, elbow, wrist, out, [0.0625 * b + coat * 0.6, r + 0.0015], top, dim(top, 0.84), m.gloves.is_some().then_some((glove, backs)));
            } else {
                all.sleeve(shoulder, elbow, 0.0625 * b + coat * 0.6, r, out, 0.0, [0.7, 1.0], top);
                all.sleeve(elbow, wrist, r - 0.0015, thin, out, rig::UPPER_ARM, [1.0, 0.9], top);
            }
            all.fine = true;
            // Cloth gathers over the elbow and before the cuff.
            if !made {
                all.sleeve(lerp(elbow, wrist, 0.90), lerp(elbow, wrist, 0.985), thin + 0.0045, thin + 0.0035, out, rig::UPPER_ARM + 0.22, [0.0; 2], dim(top, 0.84));
            }
            if w.pads {
                let bent = unit(add(unit(sub(elbow, shoulder)), unit(sub(elbow, wrist))));
                all.ball(add(elbow, mul(bent, 0.030)), [0.043, 0.060, 0.029], frame(bent, sub(shoulder, wrist)), of(Kind::Poly, [66.0, 68.0, 60.0], 4));
            } else if top.c2 == top.c && point < 0.01 {
                // A patch where sleeves wear through.
                let bent = unit(add(unit(sub(elbow, shoulder)), unit(sub(elbow, wrist))));
                all.ball(add(elbow, mul(bent, 0.0125)), [0.040, 0.058, 0.043 * wide + coat * 0.6], frame(bent, sub(shoulder, wrist)), dim(top, 0.82));
            }
            all.fine = false;
        }
        if let Some(c) = band {
            // Seven centimetres wide, round the middle of the upper arm, over whatever he wears there.
            let (a, z) = (lerp(shoulder, elbow, 0.36), lerp(shoulder, elbow, 0.36 + 0.07 / rig::UPPER_ARM));
            let r = if w.short_sleeves { 0.0665 * b.max(wide * b) } else { 0.0620 * b.max(1.0) * wide.max(1.0) + coat * 0.6 } + 0.0035;
            all.fine = false;
            all.sleeve(a, z, r, r - 0.0012, out, 0.0, [0.0; 2], of(Kind::Band, c, 3));
        }
        if m.watch && k == 0 && point < 0.006 {
            all.fine = true;
            let way = unit(sub(wrist, elbow));
            let o = lerp(elbow, wrist, if w.short_sleeves { 0.90 } else { 1.0 });
            all.drum(sub(o, mul(way, 0.010)), add(o, mul(way, 0.010)), 0.0345 + if w.short_sleeves { 0.0 } else { 0.0095 }, of(Kind::Poly, [38.0; 3], 2));
            all.drum(add(o, mul(out, 0.030)), add(o, mul(out, 0.047)), 0.0190, of(Kind::Poly, [30.0, 32.0, 32.0], 2));
            all.fine = false;
        }
        match (r.hand[k], grip) {
            (Hand::Grip, Some((o, a))) | (Hand::Fore(_), Some((o, a))) => {
                let v = if k == 1 { [0.011, -0.070, -0.074] } else { [-0.016, -0.052, match r.hand[k] { Hand::Fore(z) => z, _ => 0.2 } - 0.040] };
                all.limb(wrist, add(o, add(add(mul(a[0], v[0]), mul(a[1], v[1])), mul(a[2], v[2]))), 0.0290, 0.0285, glove);
            }
            (Hand::Free(palm, shut), _) => {
                all.limb(wrist, sub(palm.at, mul(palm.ahead, 0.020)), 0.0275, 0.0300, glove);
                // The thumb of the left hand is on the other side of it from that of the right one.
                free_hand(all, palm.at, palm.ahead, palm.back, -side, shut, glove, point);
            }
            (hand, _) => {
                let hand = match hand { Hand::Loose(h) => h, _ => p.hand[k] };
                let ahead = unit(sub(hand, elbow));
                let palm = add(hand, mul(ahead, 0.030));
                all.limb(wrist, palm, 0.0275, 0.0300, glove);
                free_hand(all, palm, ahead, out, -side, false, glove, point);
            }
        }
    }
    if let Some((o, a)) = grip {
        let right = matches!(r.hand[1], Hand::Grip);
        let left = match r.hand[0] { Hand::Fore(z) => Some(z), _ => None };
        hands(&mut Bench { all, o, axes: a, point }, right, left, glove, backs);
    }

    // ---- Legs.
    for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let hip = add(add(p.hips, mul(low, side * HIP * b)), mul(up, -0.02));
        let mut foot = p.foot[k];
        let knee = bend(hip, &mut foot, THIGH, SHIN, p.knee_to[k]);
        let out = mul(low, side);
        let line = unit(sub(foot, hip));
        let ahead = unit(sub(p.knee_to[k], mul(line, dot(p.knee_to[k], line))));
        let (along, shin) = (unit(sub(hip, knee)), unit(sub(knee, foot)));
        if w.short_legs {
            all.sleeve(hip, lerp(hip, knee, 0.84), 0.0970 * b, 0.0840 * m.loose, out, 0.0, [1.0, 0.6], legs);
            all.limb(hip, knee, 0.079, 0.054, skin);
            all.limb(knee, foot, 0.0510, 0.0370, skin);
            all.ball(add(lerp(knee, foot, 0.30), mul(ahead, -0.018)), [0.0490, 0.1150, 0.0520], frame(out, shin), skin);
            all.fine = true;
            all.ball(add(knee, mul(ahead, 0.022)), [0.0400, 0.0460, 0.0350], frame(ahead, along), skin);
            all.sleeve(lerp(hip, knee, 0.795), lerp(hip, knee, 0.835), 0.0862 * m.loose, 0.0862 * m.loose, out, 0.3, [0.0; 2], dim(legs, 0.86));
            // Socks.
            all.limb(lerp(knee, foot, 0.72), foot, 0.0430, 0.0405, of(Kind::Drab, [120.0, 118.0, 110.0], 3));
            all.fine = false;
        } else {
            let wide = m.loose;
            all.sleeve(hip, knee, 0.0965 * b, 0.0665 * wide, out, 0.0, [1.0, 1.0], legs);
            let end = if w.high_boots { 0.66 } else { 0.90 };
            all.sleeve(knee, lerp(knee, foot, end), 0.0650 * wide, if w.high_boots { 0.0600 } else { 0.0560 } * wide, out, THIGH, [1.0, 1.0], legs);
            all.ball(add(lerp(knee, foot, 0.32), mul(ahead, -0.016)), [0.0580 * wide, 0.1150, 0.0590 * wide], frame(ahead, shin), legs);
            all.fine = true;
            // Cloth stands out over the boot, where it is tucked in or lies on the laces.
            let o = lerp(knee, foot, if w.high_boots { 0.645 } else { 0.90 });
            all.ball(o, [0.0690 * wide, 0.0360, 0.0690 * wide], frame(ahead, shin), legs);
            if !w.high_boots {
                all.ball(lerp(knee, foot, 0.82), [0.0610 * wide, 0.0280, 0.0620 * wide], frame(ahead, shin), legs);
            }
            all.fine = false;
        }
        all.fine = true;
        if w.pockets && !w.short_legs {
            let out = unit(cross(along, ahead));
            let way = mul(out, side);
            let axes = [way, along, cross(way, along)];
            let bag = dim(legs, 0.94);
            all.cube(add(lerp(hip, knee, 0.64), mul(way, 0.0800 * b)), [0.0130, 0.0720, 0.0600], axes, bag);
            all.cube(add(lerp(hip, knee, 0.50), mul(way, 0.0880 * b)), [0.0115, 0.0190, 0.0620], axes, dim(legs, 0.82));
            if point < 0.004 {
                for z in [-0.034f32, 0.034] {
                    all.ball(add(add(lerp(hip, knee, 0.50), mul(way, 0.0995 * b)), mul(axes[2], z)), [0.0026, 0.0056, 0.0056], axes, of(Kind::Poly, mul(legs.c, 0.5), 2));
                }
            }
        }
        if w.pads {
            let axes = frame(ahead, sub(hip, foot));
            all.ball(add(knee, mul(ahead, 0.030)), [0.0620, 0.0820, 0.0480], axes, of(Kind::Nylon, [70.0, 72.0, 62.0], 3));
            all.ball(add(knee, mul(ahead, 0.044)), [0.0500, 0.0640, 0.0440], axes, of(Kind::Poly, [60.0, 62.0, 56.0], 4));
            for y in [0.050f32, -0.052] {
                let o = add(knee, mul(axes[1], y));
                all.drum(sub(o, mul(if y > 0.0 { along } else { shin }, 0.011)), add(o, mul(if y > 0.0 { along } else { shin }, 0.011)), 0.0690 * m.loose, webbing);
            }
        }
        if m.holster && k == 1 && w.pockets && !w.short_legs {
            // A pistol in its case, strapped to the thigh.
            let way = mul(unit(cross(along, ahead)), side);
            let axes = [way, along, cross(way, along)];
            let o = add(lerp(hip, knee, 0.34), mul(way, 0.100 * b));
            all.cube(o, [0.0170, 0.0780, 0.0330], axes, of(Kind::Poly, [54.0, 54.0, 52.0], 7));
            all.cube(add(o, add(mul(along, 0.088), mul(axes[2], -0.020))), [0.0120, 0.0420, 0.0170], frame(add(axes[2], mul(along, -0.25)), along), of(Kind::Grip, POLY, 7));
            for t in [0.25f32, 0.42] {
                let (a, z) = (lerp(hip, knee, t), lerp(hip, knee, t + 0.05));
                all.drum(a, z, (0.0965 * b + (0.0665 * m.loose - 0.0965 * b) * t) * 1.06, webbing);
            }
        }
        all.fine = false;
        boot(all, w, knee, foot, unit(p.toe[k]), side, point);
    }

    // ---- What is worn over it.
    if f.vest {
        vest(all, f.vest_worn(), &Trunk { chest: &chest, axes, long, broad: b, coat, deep: 0.72 }, w, m, f, point);
    } else if m.holster || w.pockets {
        // A belt with a few pouches.
        all.fine = true;
        all.flat_drum(on(0.105), on(0.185), 0.170 * b + coat, low, 0.78, webbing);
        for a in [-0.75f32, 0.72, 2.3, 3.9] {
            let back = cross(low, up);
            let way = add(mul(low, a.sin()), mul(back, a.cos()));
            let o = add(on(0.135), add(mul(low, a.sin() * (0.182 * b + coat)), mul(back, a.cos() * (0.145 * b + coat))));
            all.cube(o, [0.0330, 0.0520, 0.0200], frame(way, up), of(Kind::Nylon, m.webbing, w.top.seed ^ 62));
            all.cube(add(o, add(mul(up, 0.036), mul(way, 0.004))), [0.0345, 0.0190, 0.0200], frame(way, up), webbing);
        }
        all.fine = false;
    }
    let swung = r.act.map_or((0.0, 0.0), |a| (a.bag, a.open));
    // Whoever takes a magazine out of a bag has one.
    let bag = w.pack.or((swung.0 > 0.0).then_some((0.85, [92.0, 94.0, 70.0])));
    if let Some((big, c)) = bag.filter(|_| with_pack || swung.0 > 0.0) {
        let back = -0.130 * b - coat - if f.vest { 0.035 } else { 0.0 };
        let out = if f.vest { 0.035 } else { 0.0 } + coat;
        if swung.0 <= 0.0 {
            pack(all, &chest, axes, big, c, back, out, w.top.seed, band, point);
        } else {
            swung_round(all, &r.chest, &chest, axes, big, c, back, out, w.top.seed, band, point, swung);
        }
    }
}

/// Balls that keep the light of the sky from what is near them: the head over the neck, the trunk beside the arms, one thigh beside the other.
fn shades(p: &Pose, by: f32, packed: bool) -> Vec<(V, f32)> {
    let up = unit(sub(p.neck, p.hips));
    let knees: [V; 2] = [0, 1].map(|k| { let hip = add(p.hips, mul(p.across[0], if k == 0 { -HIP } else { HIP })); let mut foot = p.foot[k]; bend(hip, &mut foot, THIGH, SHIN, p.knee_to[k]) });
    let mut all = vec![(p.head, 0.105), (add(p.neck, mul(up, -0.17)), 0.150), (add(p.neck, mul(up, -0.38)), 0.135), (p.hips, 0.135), (lerp(p.hips, knees[0], 0.62), 0.072), (lerp(p.hips, knees[1], 0.62), 0.072)];
    if packed {
        let back = cross(up, unit(p.across[1]));
        all.push((add(add(p.neck, mul(up, -0.2)), mul(back, 0.20)), 0.155));
    }
    all.into_iter().map(|(o, r)| (mul(o, by), r * by)).collect()
}

fn heap(point: f32) -> Heap {
    Heap { all: Vec::with_capacity(320), least: (point * LEAST).min(0.035), ..Heap::default() }
}

/// His bag as he sees it come round before him: none of it is drawn while it is on his back.
pub fn own_bag(all: &mut Heap, seed: u64, who: usize, of_chest: &Frame, swung: (f32, f32), point: f32) {
    let w = Wear::of(seed, who);
    let (big, c) = w.pack.unwrap_or((0.85, [92.0, 94.0, 70.0]));
    let chest = |x: f32, y: f32, z: f32| of_chest.at([x, y, z]);
    swung_round(all, of_chest, &chest, of_chest.a, big, c, -0.165, 0.035, w.top.seed, None, point, swung);
}

/// How broad his trunk and shoulders are.
fn broad(w: &Wear, m: &More) -> f32 {
    w.broad * (0.5 + 0.5 * m.heavy)
}

/// What is in his hands or falls out of them besides the gun: magazines, a cartridge and the carton it came out of, a grenade.
pub fn in_his_hands(all: &mut Heap, (act, grenade, chest): (Option<Moment>, Option<V>, &Frame), f: &Fighter, odd: u64, point: f32) {
    if let Some(a) = act {
        for m in [a.held, a.fallen].into_iter().flatten() {
            rifles::magazine_by_itself(all, m.top, m.down, m.fore, f.gun, odd, m.length, point, m.rounds > 0);
        }
        let brass = of(Kind::Brass, [206.0, 158.0, 78.0], 2);
        let (copper, small) = (of(Kind::Brass, [176.0, 104.0, 66.0], 2), std::mem::replace(&mut all.fine, true));
        if let Some((at, way)) = a.cartridge {
            all.drum(sub(at, mul(way, 0.026)), add(at, mul(way, 0.012)), 0.0056, brass);
            all.limb(add(at, mul(way, 0.012)), add(at, mul(way, 0.029)), 0.0046, 0.0015, copper);
        }
        if let Some(c) = a.carton {
            // Open at its top, the rounds stand in rows with their bottoms up.
            let axes = frame(chest.a[2], chest.a[1]);
            let card = of(Kind::Canvas, [150.0, 118.0, 74.0], 5);
            let at = |x: f32, y: f32, z: f32| add(c, add(add(mul(axes[0], x), mul(axes[1], y)), mul(axes[2], z)));
            all.cube(at(0.0, -0.030, 0.0), [0.048, 0.004, 0.034], axes, card);
            for s in [-1.0f32, 1.0] {
                all.cube(at(s * 0.046, -0.010, 0.0), [0.003, 0.022, 0.034], axes, card);
                all.cube(at(0.0, -0.010, s * 0.033), [0.048, 0.022, 0.002], axes, card);
            }
            for (i, k) in (0..6).flat_map(|i| (0..4).map(move |k| (i, k))) {
                let (x, z) = (-0.033 + 0.013 * i as f32, -0.021 + 0.014 * k as f32);
                all.drum(at(x, -0.024, z), at(x, 0.012, z), 0.0054, brass);
            }
        }
        all.fine = small;
    }
    if let Some(at) = grenade {
        let green = of(Kind::Poly, [76.0, 84.0, 60.0], 3);
        all.ball(at, [0.031, 0.038, 0.031], frame(chest.a[2], chest.a[1]), green);
        all.drum(add(at, mul(chest.a[1], 0.030)), add(at, mul(chest.a[1], 0.055)), 0.012, steel(STEEL, 3));
    }
}

fn c_of(p: Paint) -> V {
    p.c
}

/// His bag on its way round under his left arm, and its flap up while he is in it.
#[allow(clippy::too_many_arguments)]
pub fn swung_round(all: &mut Heap, of_chest: &Frame, chest: &dyn Fn(f32, f32, f32) -> V, axes: [V; 3], big: f32, c: V, back: f32, out: f32, seed: u32, band: Option<V>, point: f32, (swung, open): (f32, f32)) {
    // About the upright through him, so that the back of the bag stays outward.
    let (s, cs) = (swung * super::reloads::BAG_ROUND).sin_cos();
    let turned = |v: V| [v[0] * cs + v[2] * s, v[1], -v[0] * s + v[2] * cs];
    let rest = back - 0.075 * big;
    let there = super::reloads::bag_at(swung);
    let part = super::super::moves::soft(0.0, 0.15, swung);
    let moved = |x: f32, y: f32, z: f32| lerp(chest(x, y, z), of_chest.at(add(there, turned([x, y + 0.20, z - rest]))), part);
    let along = axes.map(|a| unit(lerp(a, of_chest.way(turned(a)), part)));
    pack(all, &moved, along, big, c, back, out * (1.0 - part), seed, band, point);
    if open > 0.0 {
        let cloth = of(Kind::Canvas, mul(c, 0.82), seed ^ 13);
        let inside = of(Kind::Hole, [16.0, 16.0, 14.0], 1);
        let top = 0.215 * big - 0.20;
        all.cube(moved(0.0, top + 0.004, rest), [0.105 * big, 0.006, 0.045 * big], along, inside);
        // The flap is thrown back over the far side, away from him, and hangs a little down: he looks into the mouth.
        let (down, over) = (along[1], along[2]);
        let thrown = 2.25 * open;
        let (s, c) = thrown.sin_cos();
        // Hinged at the edge that lies away from his body, which is the bag's own front.
        let hinge = rest - 0.060 * big;
        let lies = frame(add(mul(over, c), mul(down, s)), add(mul(down, c), mul(over, -s)));
        let mid = add(moved(0.0, top + 0.012, hinge), mul(add(mul(over, c), mul(down, s)), -0.055 * big));
        all.cube(mid, [0.100 * big, 0.007, 0.055 * big], lies, cloth);
        all.limb(add(mid, mul(lies[0], -0.075 * big)), add(mid, mul(lies[0], 0.075 * big)), 0.012, 0.012, of(Kind::Nylon, mul(c_of(cloth), 0.7), 5));
    }
}

/// As [`super::people::somebody`], who is the plainer one.
pub fn somebody(seed: u64, f: &Fighter, who: usize, doing: Doing, lean: [f32; 2], point: f32) -> Model {
    let mut wear = Wear::of(seed, who);
    wear.skin = super::people::weathered(wear.skin);
    let more = More::of(seed, who, &wear);
    let (level, r) = (f.level(), rig::rig(rig::posed(seed, f, who, doing, lean), f, doing, broad(&wear, &more)));
    let pose = r.pose;
    let mut all = heap(point);
    if f.stance == 2 {
        wear.pack = wear.pack.map(|(big, c)| (big * 0.62, c));
    }
    let band = armband::colour(doing.side);
    let act = r.act;
    let cycle = Cycle { since: doing.since_shot, empty: act.is_some_and(|a| !a.in_gun), bolt: act.map_or(0.0, |a| a.bolt), handle: act.map_or(0.0, |a| a.handle), length: act.map_or_else(|| super::reloads::own_length(f), |a| a.length) };
    dress(&mut all, &wear, &more, &r, f, !f.swims, band, point);
    let mut flash = None;
    if let Some((grip, dir, up)) = pose.gun {
        let odd = hash2(seed, who as i32, 5);
        // The sling hangs on it while a hand is at the fore end, or while it hangs on him.
        let hung = matches!(r.hand[0], Hand::Fore(_)) || act.is_some();
        rifles::rifle(&mut all, grip, dir, up, f.gun, f.kit.parts, f.scope, odd, point, cycle, hung);
        if cycle.empty {
            rifles::fit_without_magazine(&mut all, grip, dir, up, f.gun, f.kit.parts, f.kit.lamp_on, point);
        } else {
            rifles::fit(&mut all, grip, dir, up, f.gun, f.kit.parts, f.kit.lamp_on, point);
        }
        flash = f.kit.flashes(f.flash_left).then(|| add(grip, mul(dir, MUZZLE[f.gun as usize % 4] + 0.08)));
    }
    in_his_hands(&mut all, (r.act, r.grenade, &r.chest), f, hash2(seed, who as i32, 5), point);
    if let Some(other) = f.kit.other.filter(|_| f.armed && f.stance < 2 && !f.swims && f.vault.is_none() && doing.aloft.is_none()) {
        rifles::on_the_back(&mut all, pose.hips, pose.neck, &other, hash2(seed, who as i32, 6), point);
    }
    let shrinks = if f.swims { 1.0 } else { 1.0 + (wear.tall - 1.0) * (1.0 - level.min(1.0)) };
    if shrinks < 1.0 {
        all.all.iter_mut().for_each(|s| s.scale(shrinks));
    }
    let mut m = Model::new([f.x, f.y, f.z], f.yaw + doing.turned, all.all);
    m.in_detail(shades(&pose, shrinks, wear.pack.is_some() && !f.swims));
    m.face = Some((mul(pose.head, shrinks), frame(pose.looks, pose.crown)));
    super::people::stands_on(&mut m, f, &pose, doing, lean, flash.map(|p| mul(p, shrinks)));
    m
}

/// As [`super::people::fallen`].
pub fn fallen(seed: u64, f: &Fighter, who: usize, side: u8, lean: [f32; 2], point: f32) -> Model {
    let mut wear = Wear::of(seed, who);
    wear.skin = super::people::weathered(wear.skin);
    let more = More::of(seed, who, &wear);
    let odd = hash2(seed ^ 0x6661_6c6c, who as i32, (f.x * 3.0) as i32 ^ (f.z * 7.0) as i32);
    let mut all = heap(point);
    let mut dead = f.clone();
    (dead.reload_left, dead.heal_left, dead.armed) = (0, 0, false);
    let r = rig::rig(lies(odd), &dead, Doing::default(), broad(&wear, &more));
    let pose = r.pose;
    dress(&mut all, &wear, &more, &r, &dead, odd % 4 >= 2, armband::colour(side), point);
    let mut m = Model::new([f.x, f.y, f.z], f.yaw, all.all);
    m.in_detail(shades(&pose, 1.0, false));
    m.face = Some((pose.head, frame(pose.looks, pose.crown)));
    (m.stands, m.lean) = (false, lean);
    m.ground = lean;
    m.dark = vec![dark([0.0, -0.75], [0.0, 0.65], 0.3, 0.25, 0.5)];
    m
}

/// His own sleeve and glove before the camera on his chest: (sleeve, its cuff, glove, back of the glove).
pub fn own_sleeve(seed: u64, who: usize) -> (Paint, Paint, Paint, Paint) {
    let w = Wear::of(seed, who);
    let top = finer(w.top);
    let c = More::of(seed, who, &w).gloves.unwrap_or([82.0, 78.0, 66.0]);
    (top, dim(top, 0.84), of(Kind::Mitt, mul(c, 0.82), 23), of(Kind::Nylon, mul(c, 0.52), 24))
}

/// Dark parts of a thing that lies about, for goods.
pub fn dark_poly() -> Paint {
    of(Kind::Poly, lerp(POLY, STEEL, 0.5), 3)
}

pub fn dark_rubber() -> Paint {
    of(Kind::Tread, RUBBER, 3)
}
