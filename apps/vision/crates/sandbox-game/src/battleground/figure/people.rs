//! Somebody: what he wears, how he stands, and the solids of it. Grown up, seven and a half heads high.

use sandbox_world::rng::{hash2, Rng};

use super::super::climb::How;
use super::super::legs::Gait;
use super::super::moves::{soft, Lands};
use super::super::world::{turn_between, Fighter};
use super::solid::{add, cross, frame, lerp, mul, paint, sub, unit, Heap, Kind, Paint, V};
use super::{dark, Model};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Head {
    Bald,
    Short,
    Long,
    Cap,
    Beanie,
    Hood,
}

/// What somebody looks like in this match: always the same for the same one.
#[derive(Clone, Copy, Debug)]
pub struct Wear {
    /// How broad and how high he is, of the common size.
    pub(super) broad: f32,
    pub(super) tall: f32,
    /// What the sun and the wind have made of it, in detail (persons.rs); see [`weathered`].
    pub(super) skin: V,
    pub(super) hair: V,
    pub(super) beard: bool,
    pub(super) head: Head,
    pub(super) top: Paint,
    /// Sleeves end above the elbow, trousers above the knee.
    pub(super) short_sleeves: bool,
    /// Stands off the body and ends over the hips.
    pub(super) jacket: bool,
    /// A shirt that is not tucked in.
    pub(super) loose: bool,
    /// Pockets on the thighs.
    pub(super) pockets: bool,
    pub(super) pads: bool,
    pub(super) legs: Paint,
    pub(super) short_legs: bool,
    pub(super) shoes: V,
    pub(super) high_boots: bool,
    pub(super) gloves: bool,
    pub(super) vest: V,
    pub(super) helmet: (u32, V),
    pub(super) pack: Option<(f32, V)>,
}

fn pick(dice: &mut Rng, of: &[V]) -> V {
    let c = of[dice.below(of.len() as u32) as usize];
    // Dyed and washed: never quite the same colour twice.
    let (light, warm) = (dice.range_f32(0.82, 1.16), dice.range_f32(-0.05, 0.05));
    lifted([c[0] * light * (1.0 + warm), c[1] * light, c[2] * light * (1.0 - warm)].map(|v| v.min(238.0)))
}

/// No cloth in the open is as dark as a hole: arms, vest and rifle have to stay apart on the side away from the sun.
fn lifted(c: V) -> V {
    let most = c[0].max(c[1]).max(c[2]);
    if most < 66.0 { lerp(c, [66.0, 66.0, 68.0], 0.75 * (1.0 - most / 66.0).max(0.12)) } else { c }
}

const FIELD: [V; 8] = [[86.0, 88.0, 62.0], [104.0, 94.0, 68.0], [70.0, 78.0, 58.0], [124.0, 112.0, 84.0], [92.0, 76.0, 56.0], [62.0, 64.0, 60.0], [142.0, 128.0, 100.0], [78.0, 84.0, 74.0]];
const TOWN: [V; 12] = [
    [44.0, 46.0, 52.0], [58.0, 66.0, 86.0], [126.0, 128.0, 130.0], [150.0, 52.0, 46.0], [206.0, 204.0, 196.0], [46.0, 78.0, 118.0], [96.0, 62.0, 44.0], [176.0, 142.0, 62.0], [60.0, 94.0, 74.0], [112.0, 58.0, 78.0], [214.0, 122.0, 54.0], [84.0, 90.0, 100.0],
];
const DENIM: [V; 5] = [[62.0, 78.0, 106.0], [44.0, 54.0, 78.0], [98.0, 114.0, 136.0], [48.0, 50.0, 56.0], [80.0, 94.0, 118.0]];

impl Wear {
    pub fn of(seed: u64, who: usize) -> Self {
        let mut dice = Rng::new(hash2(seed ^ 0x7765_6172, who as i32, 3));
        let d = &mut dice;
        let skins: [V; 6] = [[222.0, 178.0, 148.0], [206.0, 160.0, 126.0], [188.0, 140.0, 104.0], [152.0, 108.0, 78.0], [112.0, 76.0, 54.0], [82.0, 56.0, 42.0]];
        let k = d.next_f32() * 4.99;
        let skin = lerp(skins[k as usize], skins[k as usize + 1], k.fract());
        let hair = [[34.0, 28.0, 26.0], [62.0, 44.0, 32.0], [100.0, 74.0, 48.0], [166.0, 134.0, 86.0], [120.0, 60.0, 36.0], [140.0, 138.0, 134.0]][if k > 3.0 { [0, 0, 0, 1, 1, 5] } else { [0, 1, 2, 3, 4, 5] }[d.below(6) as usize]];
        let seeds = |d: &mut Rng, p: Paint| Paint { seed: d.next_u64() as u32, ..p };
        // Half of them come from the army shop, the others as they went out of the house.
        let army = d.next_f32() < 0.5;
        let kind = d.below(10);
        let (top, short_sleeves, jacket) = if army {
            let (a, b) = (pick(d, &FIELD), pick(d, &FIELD));
            (Paint { c2: lifted(mul(b, 0.8)), ..paint(if kind < 5 { Kind::Camo } else { Kind::Cloth }, a) }, kind % 4 == 3, kind % 2 == 0)
        } else {
            let (a, b) = (pick(d, &TOWN), pick(d, &TOWN));
            match kind {
                0..=2 => (paint(Kind::Cloth, a), true, false),
                3 | 4 => (Paint { c2: b, ..paint(Kind::Check, a) }, kind == 4, false),
                5 | 6 => (Paint { c2: [212.0; 3], ..paint(Kind::Striped, a) }, false, true),
                7 => (paint(Kind::Rubber, [76.0, 56.0, 44.0]), false, true),
                _ => (paint(Kind::Cloth, a), false, true),
            }
        };
        let legs = match d.below(10) {
            _ if army && kind < 5 => top,
            0..=3 => paint(Kind::Cloth, pick(d, &FIELD)),
            4..=6 => paint(Kind::Cloth, pick(d, &DENIM)),
            7 if !army => Paint { c2: [206.0; 3], ..paint(Kind::Striped, pick(d, &TOWN[..2])) },
            _ => paint(Kind::Cloth, pick(d, &FIELD)),
        };
        let (top, legs) = (seeds(d, top), seeds(d, legs));
        let head = [Head::Bald, Head::Short, Head::Short, Head::Short, Head::Long, Head::Cap, Head::Beanie, if jacket { Head::Hood } else { Head::Short }][d.below(8) as usize];
        Wear {
            broad: d.range_f32(0.93, 1.08),
            tall: d.range_f32(0.965, 1.0),
            skin,
            hair,
            beard: d.below(3) == 0 && head != Head::Long,
            head,
            top,
            short_sleeves,
            jacket,
            loose: d.below(5) < 3,
            pockets: army || d.below(3) == 0,
            pads: d.below(5) == 0,
            legs,
            short_legs: !army && d.below(5) == 0,
            shoes: pick(d, &[[40.0, 34.0, 30.0], [74.0, 56.0, 40.0], [54.0, 52.0, 48.0], [150.0, 148.0, 144.0], [104.0, 84.0, 58.0]]),
            high_boots: army || d.below(3) == 0,
            gloves: d.below(3) == 0,
            vest: pick(d, &[[64.0, 68.0, 54.0], [58.0, 60.0, 62.0], [134.0, 118.0, 90.0], [92.0, 94.0, 78.0], [64.0, 71.0, 85.0]]),
            helmet: (d.below(3), pick(d, &[[72.0, 78.0, 58.0], [52.0, 54.0, 52.0], [126.0, 114.0, 88.0], [88.0, 92.0, 94.0], [98.0, 58.0, 46.0]])),
            pack: (d.below(3) > 0).then(|| (d.range_f32(0.8, 1.1), pick(d, &[[92.0, 94.0, 70.0], [62.0, 64.0, 66.0], [136.0, 118.0, 86.0], [80.0, 94.0, 112.0], [112.0, 82.0, 58.0], [140.0, 66.0, 52.0]]))),
        }
    }
}

/// Where the joints of somebody are, left before right.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pose {
    pub hips: V,
    pub(super) neck: V,
    /// To his right, at the hips and at the shoulders.
    pub across: [V; 2],
    pub(super) head: V,
    pub(super) looks: V,
    pub(super) crown: V,
    pub(super) hand: [V; 2],
    pub(super) elbow_to: [V; 2],
    pub foot: [V; 2],
    pub knee_to: [V; 2],
    pub(super) toe: [V; 2],
    /// Where the grip of the rifle is and where it points.
    pub gun: Option<(V, V, V)>,
}

#[cfg(test)]
impl Pose {
    pub(crate) fn neck(&self) -> V {
        self.neck
    }

    pub(crate) fn head_at(&self) -> V {
        self.head
    }
}

/// The joint between two ends, bent towards `to`. Where the end is too far it is drawn nearer.
pub fn bend(from: V, end: &mut V, first: f32, second: f32, to: V) -> V {
    let way = sub(*end, from);
    let far = super::solid::len(way).max(1e-3);
    let long = far.clamp((first - second).abs() + 0.02, (first + second) * 0.995);
    let along = mul(way, 1.0 / far);
    *end = add(from, mul(along, long));
    let a = (first * first - second * second + long * long) / (2.0 * long);
    let off = (first * first - a * a).max(0.0).sqrt();
    let aside = sub(to, mul(along, super::solid::dot(to, along)));
    // Told to bend the way it already goes, it bends aside.
    let aside = if super::solid::len(aside) > 0.01 { aside } else { cross(along, if along[0].abs() < 0.8 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }) };
    add(add(from, mul(along, a)), mul(unit(aside), off))
}

pub(super) const THIGH: f32 = 0.43;
pub(super) const SHIN: f32 = 0.42;
pub(super) const UPPER: f32 = 0.29;
pub(super) const FORE: f32 = 0.27;
pub(super) const SHOULDER: f32 = 0.185;
pub(super) const HIP: f32 = 0.095;


/// Somebody under way: where he goes, against where he looks, the part of a double step gone, whether he runs, and how his feet go.
#[derive(Clone, Copy, Debug)]
struct Going {
    way: f32,
    turn: f32,
    run: f32,
    gait: Gait,
    /// The finer one (persons.rs): his hips come round farther at a run, and his rifle goes with the way he takes.
    fine: bool,
}

/// Where his feet are when he stands or kneels, the left one before the right: to the right and before him. `low`: 0 upright, 1 crouched.
pub fn feet_at_rest(low: f32, raised: f32) -> [[f32; 2]; 2] {
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    [[mix(-0.14, -0.13, low), mix(mix(0.05, 0.2, raised), 0.2, low)], [0.15, mix(mix(-0.07, -0.2, raised), -0.42, low)]]
}

/// How somebody holds himself. `stance`: which one of the three. `room`: how far behind him something stands, for who lies.
#[allow(clippy::too_many_arguments)]
fn holds(f: &Fighter, stance: usize, aims: bool, going: Option<Going>, turn: f32, ground: [f32; 2], room: f32, odd: u64) -> Pose {
    let (way, runs) = (going.map(|g| g.way), going.is_none_or(|g| g.run > 0.5));
    let bed = |x: f32, z: f32| (x * ground[0] + z * ground[1]).clamp(-0.35, 0.35);
    let part = |k: u32| (odd >> (k * 8) & 255) as f32 / 255.0;
    let slant = f.pitch.clamp(-1.0, 1.0);
    let aim = [0.0, slant.sin(), slant.cos()];
    let up = [0.0, 1.0, 0.0];
    let turned = |a: f32| [a.cos(), 0.0, -a.sin()];
    if stance == 2 {
        // On his front: the head over the place where a round meets it, on his elbows with the back a little hollow, the legs behind him.
        let phase = turn * std::f32::consts::TAU;
        let crawl = if way.is_some() { phase.sin() } else { 0.0 };
        let armed = f.armed;
        // One knee is drawn up a little, on the side that he likes.
        let side = if part(1) < 0.5 { 0 } else { 1 };
        // With a wall behind him he draws the legs in, the knees go out, and he sets the toes aside.
        let behind = |z: f32| z.max(0.14 - room);
        let tight = room < 1.45;
        let reach = -1.33;
        let mut foot = [[-0.15, 0.07, behind(reach)], [0.17, 0.07, behind(reach + 0.02)]];
        if way.is_some() {
            // The left knee with the right elbow, then the other two: a leg is drawn up beside him and pushes him on.
            for (k, push) in [crawl, -crawl].into_iter().enumerate() {
                let drawn = push.max(0.0);
                let aside = if k == 0 { -1.0 } else { 1.0 };
                foot[k] = [aside * (0.15 + 0.13 * drawn), 0.07 + 0.02 * drawn, behind(reach + 0.36 * drawn)];
            }
        } else {
            foot[side][2] = behind(reach + 0.1 + 0.1 * part(2));
            foot[side][0] *= 1.35;
        }
        if tight {
            foot[0][0] = -0.17;
            foot[1][0] = 0.17;
        }
        // The body rolls from one elbow to the other.
        let sway = 0.035 * crawl;
        return Pose {
            hips: [-sway, 0.125 + 0.012 * crawl.abs(), (-0.5f32).max(0.24 - room)],
            neck: [sway, 0.225, -0.02],
            across: [turned(0.2 * crawl), turned(-0.24 * crawl)],
            head: [0.0, 0.33, 0.08],
            looks: unit([0.0, slant.sin().max(-0.2) + 0.05, 1.0]),
            crown: [0.0, 1.0, -0.15],
            // Crawling he has the rifle across his forearms, and one arm after the other goes before him.
            hand: match (armed, way.is_some()) {
                (true, false) => [[-0.04, 0.2, 0.5], [0.09, 0.2, 0.3]],
                (true, true) => [[-0.17, 0.11, 0.4 - 0.12 * crawl], [0.15, 0.11, 0.34 + 0.12 * crawl]],
                _ => [[-0.2, 0.06, 0.36 - 0.14 * crawl], [0.2, 0.06, 0.36 + 0.14 * crawl]],
            },
            elbow_to: [[-0.7, -1.0, 0.2], [0.8, -1.0, 0.1]],
            foot,
            // Flat on the ground a leg bends to the side.
            knee_to: [[-1.0, -0.3, 0.15], [1.0, -0.3, 0.15]],
            toe: { let back = if room < 1.4 { -0.2 } else { -1.0 }; [[-0.45, -0.35, back], [0.45, -0.35, back]] },
            gun: armed.then(|| if way.is_some() { ([0.15, 0.17, 0.3 + 0.12 * crawl], unit([-0.8, 0.12, 0.42 - 0.25 * crawl]), up) } else { ([0.08, 0.26, 0.28], unit([0.0, slant.sin().clamp(-0.1, 0.5), 1.0]), up) }),
        };
    }
    let low = stance == 1;
    // Legs first.
    let (mut hips, mut lean) = ([0.0, 0.93, 0.0], 0.03);
    let mut foot = [[-0.12 - 0.04 * part(0), 0.09, 0.05], [0.13 + 0.04 * part(0), 0.09, -0.07]];
    let mut knee_to = [[-0.25, 0.0, 1.0], [0.25, 0.0, 1.0]];
    let mut toe = [unit([-0.25, 0.0, 1.0]), unit([0.35, 0.0, 1.0])];
    if aims && !low {
        // Left foot before, knees a little bent.
        (hips, lean) = ([0.0, 0.9, -0.02], 0.1);
        (foot[0], foot[1]) = ([-0.13, 0.09, 0.2], [0.15, 0.09, -0.2]);
    }
    if low {
        (hips, lean) = ([0.0, 0.41, -0.1], 0.18);
        (foot[0], foot[1]) = ([-0.13, 0.09, 0.2], [0.15, 0.12, -0.42]);
        (knee_to[0], knee_to[1]) = ([-0.2, 0.3, 1.0], [0.25, -1.0, 0.7]);
        toe[1] = [0.1, -0.8, 0.5];
    }
    let mut pelvis = None;
    if let Some(Going { way, turn, run, gait, fine }) = going {
        let (wx, wz) = way.sin_cos();
        // The hips come round to the way he goes, or to the way he comes from if that is nearer: about 30 degrees when he goes to a side.
        let faces = soft(-0.45, 0.2, wz) * 2.0 - 1.0;
        // Nobody runs to a side with his hips square: the legs run forward there and the trunk is turned back to where he looks.
        let round = (0.58 + if fine && !low { 0.50 * run } else { 0.0 }) * wx * faces;
        let full = turn * std::f32::consts::TAU;
        for (k, t) in [turn, turn + 0.5].into_iter().enumerate() {
            let (gone, high) = gait.foot(t);
            let side = if k == 0 { -1.0 } else { 1.0 };
            foot[k] = [side * gait.beside[0] + wx * gone, 0.09 + high, side * gait.beside[1] + wz * gone];
            // Toes and knees go with the hips, and out a little: more when he steps to a side.
            let out = round + side * (0.12 + 0.3 * wx * wx * if low { 1.0 } else { 0.4 });
            // In the air a toe hangs. Going forward he comes down on the heel, going back on the toe.
            let s = ((t.rem_euclid(1.0) - gait.stands()) / (1.0 - gait.stands())).clamp(0.0, 1.0);
            let hangs = -1.4 * high * (1.0 - 0.6 * s) + if s > 0.75 { 1.2 * (s - 0.75) * wz.max(-0.7) } else { 0.0 } - 0.5 * run * (-gone / gait.long).max(0.0);
            toe[k] = unit([out.sin(), hangs, out.cos()]);
            knee_to[k] = [(out * 1.15).sin(), if low { 0.12 } else { 0.0 }, (out * 1.15).cos()];
        }
        let bob = 0.013 * (full * 2.0).cos();
        // Over the foot that stands, the left one in the first half.
        let sways = -0.015 * (full - gait.stands() * std::f32::consts::PI).cos();
        let back = (-wz).max(0.0);
        let stands = 0.89 + (0.855 - 0.89) * run;
        hips = if low { [sways, 0.57 - 0.045 * wx * wx + bob, -0.13] } else { [sways, stands - 0.02 * wx * wx + bob * (1.0 + run), -0.02] };
        lean = if low { 0.6 + 0.1 * back } else { 0.07 + 0.13 * run * (1.0 - back) + 0.1 * back };
        // Hips and shoulders turn against each other a few degrees.
        pelvis = Some(round + 0.08 * full.cos());
    }
    for foot in &mut foot {
        foot[1] += bed(foot[0], foot[2]);
    }
    if f.swims {
        // Upright in the water, legs behind, arms before him.
        lean = 0.4;
        hips = [0.0, 0.98, -0.25];
        foot = [[-0.14, 0.35 + 0.1 * (turn * 6.3).sin(), -0.75], [0.14, 0.35 - 0.1 * (turn * 6.3).sin(), -0.75]];
        toe = [[0.0, -1.0, -0.4]; 2];
    }
    let high = if low { 1.2 - 0.27 } else { 1.78 - 0.27 };
    // The neck comes to stand under the head box whatever the hips do.
    let neck = [0.0, high - 0.035, (hips[2] + (high - hips[1]) * lean).clamp(-0.06, 0.05)];
    let head = [0.0, high + 0.125, (neck[2] + 0.035).clamp(-0.02, 0.05)];
    let twist = if aims { 0.45 } else if f.armed { 0.22 } else { 0.0 };
    let swing = if way.is_some() && !f.armed { (turn * std::f32::consts::TAU).cos() } else { 0.0 };
    let shoulders = turned(twist + 0.12 * swing - going.map_or(0.0, |g| 0.05 * (g.turn * std::f32::consts::TAU).cos()));
    // Then the arms and what they hold.
    let of_gun = |grip: V, dir: V, fore: f32| (Some((grip, dir, up)), [add(add(grip, mul(dir, fore)), [0.0, -0.035, 0.0]), add(grip, [0.0, -0.05, 0.0])]);
    let mut looks = aim;
    let (mut gun, mut hand) = if f.swims {
        let s = (turn * std::f32::consts::TAU).sin();
        looks = [0.0, 0.0, 1.0];
        (None, [[-0.28 - 0.1 * s, high - 0.1, 0.42 + 0.1 * s], [0.28 + 0.1 * s, high - 0.1, 0.42 + 0.1 * s]])
    } else if f.armed && aims {
        of_gun(add([0.085, high + 0.055, 0.05], mul(aim, 0.29)), aim, 0.25)
    } else if f.armed && runs && way.is_some() {
        let s = (turn * std::f32::consts::TAU).sin() * 0.05;
        let across = of_gun([0.17 + s, high - 0.36 + 0.3 * s.abs(), 0.17], unit([-0.75, 0.42, 0.42 + s]), 0.24);
        // Before him it lies across his chest. To a side or back he runs with the muzzle low and ready, towards where he looks.
        let ahead = soft(0.15, 0.75, way.map_or(1.0, f32::cos));
        if going.is_some_and(|g| g.fine) && ahead < 1.0 {
            let (bob, side) = (0.018 * (2.0 * turn * std::f32::consts::TAU).cos(), way.map_or(0.0, f32::sin));
            let ready = of_gun([0.115 + 0.6 * s, high - 0.225 + bob, 0.205], unit([-0.16 - 0.18 * side, -0.34 - bob, 0.92]), 0.24);
            let mix = |a: V, b: V| lerp(b, a, ahead);
            let gun = across.0.zip(ready.0).map(|(a, b)| (mix(a.0, b.0), unit(mix(a.1, b.1)), up));
            (gun, [mix(across.1[0], ready.1[0]), mix(across.1[1], ready.1[1])])
        } else {
            across
        }
    } else if f.armed {
        // At ease: the muzzle down to the left, as low as each likes it.
        let drop = 0.35 + 0.75 * part(3);
        // It swings with his steps.
        let s = going.map_or(0.0, |g| (g.turn * std::f32::consts::TAU).sin());
        of_gun([0.13 + 0.022 * s, high - if low { 0.22 } else { 0.27 } + 0.012 * (2.0 * s * s - 1.0), 0.21], unit([-0.35 - 0.2 * part(4), -drop, 0.8]), 0.23)
    } else {
        let s = if way.is_some() { swing } else { 0.15 * (part(5) - 0.5) };
        let up = if runs && way.is_some() { 0.24 } else { 0.0 };
        (None, [[-0.27, high - 0.56 + up, 0.03 - 0.3 * s + up * 0.6], [0.27, high - 0.56 + up, 0.03 + 0.3 * s + up * 0.6]])
    };
    let mut elbow_to = if f.armed { [[-0.6, -1.0, 0.0], [1.0, -0.9, -0.2]] } else { [[-0.3, -0.1, -1.0], [0.3, -0.1, -1.0]] };
    if f.reload_left > 0 && f.armed {
        // The left hand at the magazine, going down to the belt and up again.
        let down = (f.reload_left as f32 * 0.16).sin().abs() * 0.18;
        if let Some((grip, dir, _)) = gun {
            hand[0] = add(add(grip, mul(dir, 0.08)), [-0.02, -0.17 - down, 0.0]);
        }
    }
    if f.throw_left > 0 {
        // The arm drawn back to throw, the other one held out; the rifle hangs before him.
        hand = [[-0.22, high + 0.02, 0.42], [0.36, high + 0.12, -0.26]];
        elbow_to[1] = [1.0, 0.2, -0.3];
        gun = gun.map(|(_, _, up)| ([0.05, high - 0.42, 0.18], unit([-0.6, -0.7, 0.1]), up));
    }
    Pose { hips, neck, across: [turned(pelvis.unwrap_or(twist * 0.4) - 0.1 * swing), shoulders], head, looks, crown: up, hand, elbow_to, foot, knee_to, toe, gun }
}

/// Between two ways to hold oneself: a rifle comes up in a moment, not from one picture to the next.
fn between(a: &Pose, b: &Pose, t: f32) -> Pose {
    let two = |a: [V; 2], b: [V; 2]| [lerp(a[0], b[0], t), lerp(a[1], b[1], t)];
    Pose {
        hips: lerp(a.hips, b.hips, t),
        neck: lerp(a.neck, b.neck, t),
        across: two(a.across, b.across).map(unit),
        head: lerp(a.head, b.head, t),
        looks: unit(lerp(a.looks, b.looks, t)),
        crown: b.crown,
        hand: two(a.hand, b.hand),
        elbow_to: two(a.elbow_to, b.elbow_to),
        foot: two(a.foot, b.foot),
        knee_to: two(a.knee_to, b.knee_to),
        toe: two(a.toe, b.toe),
        gun: match (a.gun, b.gun) {
            (Some(a), Some(b)) => Some((lerp(a.0, b.0, t), unit(lerp(a.1, b.1, t)), b.2)),
            (_, b) => b,
        },
    }
}

/// Over a thing (climb.rs), through the air and down on the ground: what becomes of the way he stands or runs.
fn moves(f: &Fighter, stands: Pose) -> Pose {
    if let Some((body, part, foot)) = f.body_of_a_kick() {
        // The rifle held close across his chest, and both hands on it.
        let gun = stands.gun.map(|_| (add(body.neck, [0.13, -0.27, 0.2]), unit([-0.72, 0.5, 0.3]), [0.0, 1.0, 0.0]));
        let hand = gun.map_or(body.hand, |(grip, dir, _)| [add(add(grip, mul(dir, 0.24)), [0.0, -0.035, 0.0]), add(grip, [0.0, -0.05, 0.0])]);
        let kicks = Pose { hips: body.hips, neck: body.neck, across: body.across, head: body.head, looks: body.looks, crown: body.crown, hand, elbow_to: body.elbow_to, foot: body.foot, knee_to: body.knee_to, toe: body.toe, gun };
        // His feet are where the kick has them from the first moment on: the one that carries him never moves.
        let mixed = between(&stands, &kicks, part);
        let mut pose = Pose { foot: kicks.foot, ..mixed };
        (pose.knee_to[foot], pose.toe[foot]) = (kicks.knee_to[foot], kicks.toe[foot]);
        return pose;
    }
    if let Some((v, c)) = f.vault.and_then(|v| v.over.map(|c| (v, c))) {
        // The keys say where everything is in the frame of the thing he goes over; he himself is drawn from his own place, turned the same way.
        let (body, (root, _)) = (c.over.body(v.part()), c.over.stands_at(v.part()));
        let at = |p: V| sub(p, root);
        let spine = unit(sub(body.neck, body.hips));
        let back = cross(spine, body.across[1]);
        let pose = Pose {
            hips: at(body.hips), neck: at(body.neck), across: body.across, head: at(body.head), looks: body.looks, crown: body.crown, hand: body.hand.map(at), elbow_to: body.elbow_to, foot: body.foot.map(at), knee_to: body.knee_to, toe: body.toe,
            // The rifle hangs on his back meanwhile.
            gun: stands.gun.map(|_| {
                let hung = (at(add(add(lerp(body.hips, body.neck, 0.35), mul(back, 0.2)), mul(body.across[1], 0.12))), unit(add(spine, mul(body.across[1], -0.45))), back);
                // Who leaps has it in his hand again as he falls.
                let t = if c.over.how == How::Leaps { soft(0.72, 1.0, v.part()) } else { 0.0 };
                (lerp(hung.0, IN_THE_AIR.0, t), unit(lerp(hung.1, IN_THE_AIR.1, t)), unit(lerp(hung.2, [0.0, 1.0, 0.0], t)))
            }),
        };
        return between(&stands, &pose, c.over.takes_over(v.part()));
    }
    if let Some(l) = f.lands {
        // He comes to the ground as he flew.
        let comes = 1.0 - (l.part() * 3.5).min(1.0);
        let stands = if l.hung { between(&stands, &hangs(stands), comes) } else { flies(stands, l.spread * comes, 0) };
        let high = 1.0 - 0.27;
        let up = [0.0, 1.0, 0.0];
        let gun = stands.gun.map(|_| ([0.34, 0.34, 0.12], unit([-0.25, -0.12, 1.0]), up));
        let both = l.how == Lands::Hard;
        // Deep in the knees, the left hand on the ground; who comes down hard goes on both.
        let deep = Pose {
            hips: [0.0, 0.36, -0.27],
            neck: [0.0, high - 0.05, 0.06],
            across: [[1.0, 0.0, 0.0], unit([1.0, 0.16, 0.0])],
            head: [0.0, high + 0.12, 0.09],
            looks: unit([0.0, -0.25, 1.0]),
            crown: unit([0.0, 1.0, 0.25]),
            hand: [[-0.2, 0.06, 0.27], if both && gun.is_none() { [0.22, 0.06, 0.25] } else if gun.is_some() { [0.34, 0.29, 0.12] } else { [0.52, 0.42, -0.12] }],
            elbow_to: [[-1.0, 0.2, 0.0], [1.0, -0.2, -0.4]],
            foot: [[-0.17, 0.09, 0.1], [0.18, 0.12, -0.2]],
            knee_to: [[-0.55, 0.4, 1.0], [0.6, 0.1, 1.0]],
            toe: [unit([-0.3, 0.0, 1.0]), unit([0.3, -0.4, 0.9])],
            gun,
        };
        if l.how == Lands::Rolls {
            // Drawn together he goes over his shoulder once, and comes up on his feet.
            let ball = Pose {
                hips: [0.05, 0.36, -0.2],
                neck: [0.0, 0.62, 0.14],
                head: [0.0, 0.7, 0.24],
                looks: unit([0.0, -0.8, 0.6]),
                crown: unit([0.0, 0.6, 0.8]),
                hand: [[-0.16, 0.3, 0.34], [0.2, 0.32, 0.3]],
                foot: [[-0.1, 0.1, 0.06], [0.12, 0.1, 0.0]],
                knee_to: [[-0.2, 0.6, 1.0], [0.2, 0.6, 1.0]],
                gun: gun.map(|_| ([0.18, 0.36, 0.24], unit([-0.9, 0.2, 0.2]), up)),
                ..deep
            };
            let turn = ((l.part() - 0.2) / 0.55).clamp(0.0, 1.0) * std::f32::consts::TAU;
            return tumbles(between(&stands, &ball, l.deep()), turn, 0.38 * l.deep());
        }
        return between(&stands, &deep, l.deep());
    }
    flies(stands, f.spreads(), f.flies)
}

/// Under the canopy: upright, both hands up at the lines, the legs hanging a little before him.
fn hangs(stands: Pose) -> Pose {
    Pose {
        hips: [0.0, 0.94, -0.02],
        neck: [0.0, 1.475, 0.03],
        across: [[1.0, 0.0, 0.0]; 2],
        head: [0.0, 1.635, 0.06],
        looks: unit([0.0, -0.35, 1.0]),
        crown: [0.0, 1.0, 0.0],
        hand: [[-0.24, 1.86, 0.12], [0.24, 1.86, 0.12]],
        elbow_to: [[-1.0, -0.2, 0.3], [1.0, -0.2, 0.3]],
        foot: [[-0.13, 0.15, 0.2], [0.12, 0.12, 0.06]],
        knee_to: [[-0.15, 0.0, 1.0], [0.15, 0.0, 1.0]],
        toe: [unit([-0.1, -0.9, 0.6]), unit([0.1, -1.0, 0.5])],
        // It hangs across his chest.
        gun: stands.gun.map(|_| ([0.12, 1.12, 0.17], unit([-0.85, 0.35, 0.1]), [0.0, 1.0, 0.0])),
    }
}

/// On the way down from the plane.
fn comes_down(stands: Pose, how: Aloft) -> Pose {
    let gun = |grip: V, dir: V| stands.gun.map(|_| (grip, unit(dir), [0.0, 0.0, -1.0]));
    // On his belly on the air, hollow in the back, arms and legs out and bent up.
    let spread = Pose {
        hips: [0.0, 1.12, -0.12],
        neck: [0.0, 1.22, 0.42],
        across: [[1.0, 0.0, 0.0]; 2],
        head: [0.0, 1.32, 0.58],
        looks: unit([0.0, -0.3, 1.0]),
        crown: unit([0.0, 1.0, 0.3]),
        hand: [[-0.6, 1.4, 0.72], [0.6, 1.4, 0.72]],
        elbow_to: [[-1.0, -0.4, -0.2], [1.0, -0.4, -0.2]],
        foot: [[-0.38, 1.5, -0.7], [0.38, 1.5, -0.7]],
        knee_to: [[-0.4, -1.0, -0.5], [0.4, -1.0, -0.5]],
        toe: [unit([-0.2, 0.5, -1.0]), unit([0.2, 0.5, -1.0])],
        gun: gun([0.05, 1.02, 0.12], [-0.9, 0.0, 0.5]),
    };
    // Head first, the arms back along his sides and the legs together.
    let dives = Pose {
        hips: [0.0, 1.2, -0.16],
        neck: [0.0, 0.78, 0.18],
        across: [[1.0, 0.0, 0.0]; 2],
        head: [0.0, 0.66, 0.29],
        looks: unit([0.0, -1.0, 0.15]),
        crown: unit([0.0, -0.1, 1.0]),
        hand: [[-0.3, 1.15, -0.2], [0.3, 1.15, -0.2]],
        elbow_to: [[-1.0, 0.2, -0.3], [1.0, 0.2, -0.3]],
        foot: [[-0.1, 1.84, -0.62], [0.1, 1.86, -0.66]],
        knee_to: [[-0.1, -0.6, -1.0], [0.1, -0.6, -1.0]],
        toe: [unit([0.0, 0.8, -0.5]), unit([0.0, 0.8, -0.5])],
        gun: gun([0.05, 1.0, -0.12], [-0.6, -0.5, 0.4]),
    };
    match how {
        Aloft::Falls(down) => between(&spread, &dives, down),
        Aloft::Hangs(part) => between(&spread, &hangs(stands), part),
    }
}

/// Where the rifle is, held out in one hand, and where it points.
const IN_THE_AIR: (V, V) = ([0.5, 1.2, 0.2], [-0.1, 0.35, 0.9]);

/// In the air: arms out to the sides for balance, legs bent under him and apart, and he looks where he comes down.
fn flies(stands: Pose, part: f32, steps: u32) -> Pose {
    if part <= 0.0 {
        return stands;
    }
    let gun = stands.gun.map(|_| (IN_THE_AIR.0, unit(IN_THE_AIR.1), [0.0, 1.0, 0.0]));
    // He paddles for his balance as long as it lasts.
    let s = (steps.saturating_sub(9) as f32 * 0.33).sin();
    let falls = Pose {
        hips: [0.0, 0.92, -0.08],
        neck: [0.0, 1.475, 0.05],
        head: [0.0, 1.635, 0.08],
        looks: unit([0.0, -0.6, 1.0]),
        hand: [[-0.66, 1.46 + 0.1 * s, 0.14 - 0.1 * s], if gun.is_some() { [0.5, 1.15 - 0.04 * s, 0.2] } else { [0.64, 1.52 - 0.1 * s, 0.02 + 0.1 * s] }],
        elbow_to: [[-0.2, -1.0, -0.5], [0.2, -1.0, -0.5]],
        foot: [[-0.21, 0.34 + 0.05 * s, -0.3 + 0.13 * s], [0.22, 0.24 + 0.05 * s, 0.16 - 0.13 * s]],
        knee_to: [[-0.35, 0.0, 1.0], [0.3, 0.2, 1.0]],
        toe: [unit([-0.1, -1.0, 0.4]), unit([0.1, -0.7, 0.8])],
        gun,
        ..stands
    };
    between(&stands, &falls, part)
}

/// Head over heels, forwards, by so much about a middle that lies `high`.
fn tumbles(p: Pose, by: f32, high: f32) -> Pose {
    let (s, c) = by.sin_cos();
    let way = |v: V| [v[0], v[1] * c - v[2] * s, v[2] * c + v[1] * s];
    let at = |v: V| add(way(sub(v, [0.0, high, 0.0])), [0.0, high, 0.0]);
    Pose {
        hips: at(p.hips), neck: at(p.neck), across: p.across.map(way), head: at(p.head), looks: way(p.looks), crown: way(p.crown), hand: p.hand.map(at), elbow_to: p.elbow_to.map(way),
        foot: p.foot.map(at), knee_to: p.knee_to.map(way), toe: p.toe.map(way), gun: p.gun.map(|(grip, dir, up)| (at(grip), way(dir), way(up))),
    }
}

/// How somebody who fell lies: on his back, on his front or on his side, arms and legs where they came to be.
pub(super) fn lies(odd: u64) -> Pose {
    let part = |k: u32| (odd >> (8 + k * 7) & 127) as f32 / 127.0 - 0.5;
    let base = Pose {
        hips: [0.0, 0.13, -0.08],
        neck: [0.03 * part(0), 0.15, 0.47],
        across: [[1.0, 0.0, 0.0]; 2],
        head: [0.12 * part(0), 0.115, 0.67],
        looks: unit([0.9 * part(1), 1.0, 0.1]),
        crown: [0.0, 0.1, 1.0],
        hand: [[-0.62, 0.05, 0.4 + 0.5 * part(2)], [0.5, 0.05, 0.2 + 0.6 * part(3)]],
        elbow_to: [[0.0, 0.0, -1.0], [0.3, 0.0, 1.0]],
        foot: [[-0.24 + 0.2 * part(4), 0.08, -0.88], [0.22 + 0.2 * part(5), 0.08, -0.86]],
        knee_to: [[-1.0, 0.4, 0.0], [1.0, 0.4, 0.0]],
        toe: [[-0.6, 0.8, -0.2], [0.6, 0.8, -0.2]],
        gun: None,
    };
    // Said as seen from above with the left hand to the left: who lies on his back has it on the other side.
    let over = |v: V| [-v[0], v[1], v[2]];
    let turned = |p: Pose| Pose { across: p.across.map(over), head: over(p.head), looks: over(p.looks), hand: p.hand.map(over), elbow_to: p.elbow_to.map(over), foot: p.foot.map(over), knee_to: p.knee_to.map(over), toe: p.toe.map(over), ..p };
    match odd % 4 {
        0 => turned(base),
        // One knee drawn up, an arm over the chest.
        1 => turned(Pose { foot: [[-0.2, 0.08, -0.5], base.foot[1]], knee_to: [[-0.8, 1.0, 0.0], base.knee_to[1]], toe: [[-0.3, 0.1, -1.0], base.toe[1]], hand: [base.hand[0], [0.05, 0.3, 0.2]], elbow_to: [base.elbow_to[0], [1.0, 0.2, 0.0]], ..base }),
        // On his front, the head to one side.
        2 => turned(Pose {
            across: [[-1.0, 0.0, 0.0]; 2],
            looks: unit([0.8 * part(1).signum(), -0.5, 0.2]),
            hand: [[0.42, 0.05, 0.86 + 0.2 * part(2)], [-0.5, 0.05, 0.16 + 0.3 * part(3)]],
            elbow_to: [[1.0, 0.0, 0.3], [-1.0, 0.0, 0.0]],
            foot: [[0.3 + 0.2 * part(4), 0.07, -0.8], [-0.2, 0.07, -0.9]],
            knee_to: [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0]],
            toe: [[0.7, -0.5, -0.5], [-0.5, -0.5, -0.7]],
            ..base
        }),
        // On his side, drawn together.
        _ => Pose {
            hips: [0.0, 0.17, -0.12],
            neck: [0.06, 0.17, 0.38],
            across: [[0.1, 1.0, 0.0], [-0.15, 1.0, 0.0]],
            head: [0.15, 0.13, 0.58],
            looks: unit([1.0, 0.0, 0.2]),
            hand: [[0.5, 0.05, 0.42], [0.42, 0.06, 0.1]],
            elbow_to: [[0.3, -0.2, -1.0], [0.0, 0.3, 1.0]],
            foot: [[-0.1, 0.07, -0.78], [0.02, 0.15, -0.6]],
            knee_to: [[1.0, 0.0, 0.0], [1.0, 0.2, 0.3]],
            toe: [[0.8, 0.0, -0.5], [0.8, 0.0, -0.5]],
            ..base
        },
    }
}

/// The paint of the vest and the helmet of somebody, of this level.
pub fn wears_paint(seed: u64, who: usize, level: u8) -> (V, V) {
    let w = Wear::of(seed, who);
    (super::armour::vest_paint(level, w.vest), super::armour::helmet_paint(level, w.helmet.1, u64::from(w.top.seed)))
}

fn dress(all: &mut Heap, w: &Wear, p: &Pose, f: &Fighter, pack: bool) {
    let (vest, helmet) = (f.vest, f.helmet);
    let (b, skin) = (w.broad, paint(Kind::Skin, w.skin));
    let leather = |c: V| paint(Kind::Rubber, c);
    let spine = sub(p.neck, p.hips);
    let up = unit(spine);
    let square = |across: V| unit(sub(across, mul(up, super::solid::dot(across, up))));
    let (low, high) = (square(p.across[0]), square(p.across[1]));
    let on = |t: f32| lerp(p.hips, p.neck, t);
    let fore = cross(high, up);
    let chest = |x: f32, y: f32, z: f32| add(add(add(p.neck, mul(high, x)), mul(up, y)), mul(fore, z));
    // The trunk: hips, waist and chest, flat before and behind.
    let coat = if w.jacket { 0.014 } else { 0.0 };
    let long = super::solid::len(spine);
    all.flat_limb(on(0.03), on(0.24), 0.156 * b, 0.14 * b, low, 0.74, w.legs);
    let from = all.all.len();
    all.flat_limb(on(0.22), add(p.neck, mul(up, -0.17)), 0.148 * b + coat, 0.176 * b + coat, high, 0.66, w.top);
    all.with(from, |s| s.crease = [0.7, 0.0]);
    all.fine = true;
    if w.jacket || w.loose {
        // It hangs over the hips and ends in an uneven hem.
        let from = all.all.len();
        all.flat_drum(add(p.hips, mul(up, if w.jacket { -0.09 } else { -0.05 })), on(0.32), 0.166 * b + coat, low, 0.76, w.top);
        all.with(from, |s| s.rag = 0.42);
        if w.jacket {
            all.cube(chest(0.0, -0.29, 0.122 * b + coat), [0.007, 0.23, 0.004], [high, up, fore], Paint { c: mul(w.top.c, 0.55), ..w.top });
        }
    } else {
        all.flat_drum(on(0.15), on(0.225), 0.163 * b, low, 0.76, leather([52.0, 46.0, 38.0]));
        all.cube(add(on(0.187), mul(fore, 0.125 * b)), [0.025, 0.02, 0.006], [high, up, fore], paint(Kind::Metal, [128.0, 122.0, 104.0]));
    }
    all.fine = false;
    all.limb(add(p.neck, mul(up, -0.05)), sub(p.head, mul(p.crown, 0.05)), 0.056, 0.05, skin);
    // Collar, or the hood that lies on the back.
    if w.head == Head::Hood && !helmet {
        all.limb(chest(-0.07, 0.0, -0.07), chest(0.07, 0.0, -0.07), 0.055, 0.055, w.top);
    } else if w.jacket || !w.short_sleeves {
        all.limb(chest(0.0, -0.035, 0.0), chest(0.0, 0.03, 0.005), 0.078, 0.064, w.top);
    }
    head(all, w, p, f);
    all.fine = false;
    // Arms.
    for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let shoulder = chest(side * (SHOULDER * b - 0.012), -0.075, 0.0);
        let mut hand = p.hand[k];
        let elbow = bend(shoulder, &mut hand, UPPER, FORE + 0.03, p.elbow_to[k]);
        let wrist = lerp(elbow, hand, 0.9);
        all.limb(chest(side * 0.07, -0.035, 0.0), add(shoulder, mul(up, 0.012)), 0.058, 0.06 * b, w.top);
        // The outer side of a sleeve stays the outer side below the elbow. The ball of the forearm is a little smaller than that of the upper arm, so
        // that at the elbow only one of them is seen.
        let out = mul(high, side);
        if w.short_sleeves {
            let hem = lerp(shoulder, elbow, 0.62);
            all.sleeve(shoulder, hem, 0.066 * b, 0.063 * b, out, 0.0, [0.4, 0.8], w.top);
            all.limb(shoulder, elbow, 0.05, 0.043, skin);
            all.limb(elbow, wrist, 0.0415, 0.03, skin);
        } else {
            let (r, thin) = (0.053 + coat * 0.6, 0.039 + coat * 0.4);
            all.sleeve(shoulder, elbow, 0.064 * b + coat * 0.6, r, out, 0.0, [0.5, 1.0], w.top);
            all.sleeve(elbow, wrist, r - 0.0015, thin, out, UPPER, [1.0, 0.7], w.top);
            // The cuff.
            all.fine = true;
            all.sleeve(lerp(elbow, hand, 0.8), lerp(elbow, hand, 0.86), thin + 0.0055, thin + 0.004, out, UPPER + 0.22, [0.0; 2], Paint { c: mul(w.top.c, 0.86), ..w.top });
            all.fine = false;
        }
        let c = if w.gloves { leather([46.0, 44.0, 42.0]) } else { skin };
        let palm = add(hand, mul(unit(sub(hand, elbow)), 0.03));
        all.limb(wrist, palm, 0.03, 0.038, c);
        all.fine = true;
        // Fingers close about what is held.
        if p.gun.is_some() {
            all.limb(palm, add(palm, mul(unit(sub([0.0, p.head[1], palm[2] + 0.2], palm)), 0.045)), 0.03, 0.02, c);
        } else {
            // The open hand: flat fingers and a thumb before them.
            let ahead = unit(sub(hand, elbow));
            all.flat_limb(palm, add(palm, mul(ahead, 0.075)), 0.036, 0.024, fore, 0.45, c);
            all.limb(add(palm, mul(fore, 0.02)), add(palm, add(mul(ahead, 0.04), mul(fore, 0.045))), 0.014, 0.01, c);
        }
        all.fine = false;
    }
    // Legs.
    for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
        let hip = add(add(p.hips, mul(low, side * HIP * b)), mul(up, -0.02));
        let mut foot = p.foot[k];
        let knee = bend(hip, &mut foot, THIGH, SHIN, p.knee_to[k]);
        let out = mul(low, side);
        if w.short_legs {
            all.sleeve(hip, lerp(hip, knee, 0.85), 0.098 * b, 0.084, out, 0.0, [0.8, 0.5], w.legs);
            all.limb(hip, knee, 0.08, 0.056, skin);
            all.limb(knee, foot, 0.0545, 0.038, skin);
            // The calf.
            all.fine = true;
            all.ball(add(lerp(knee, foot, 0.3), mul(unit(p.knee_to[k]), -0.014)), [0.05, 0.12, 0.052], frame(out, sub(knee, foot)), skin);
            all.fine = false;
        } else {
            all.sleeve(hip, knee, 0.097 * b, 0.069, out, 0.0, [1.0, 1.0], w.legs);
            // Over the boot the cloth lies in heavy folds, or it is tucked in and bulges above it.
            let end = if w.high_boots { 0.64 } else { 0.93 };
            all.sleeve(knee, lerp(knee, foot, end), 0.0675, if w.high_boots { 0.066 } else { 0.058 }, out, THIGH, [0.9, 1.0], w.legs);
        }
        let ahead = unit(sub(p.knee_to[k], mul(unit(sub(foot, hip)), super::solid::dot(p.knee_to[k], unit(sub(foot, hip))))));
        all.fine = true;
        if w.pockets && !w.short_legs {
            let along = unit(sub(hip, knee));
            let out = unit(cross(along, ahead));
            all.cube(add(lerp(hip, knee, 0.62), mul(out, side * 0.082)), [0.012, 0.075, 0.058], [out, along, cross(out, along)], Paint { c: mul(w.legs.c, 0.9), ..w.legs });
        }
        if w.pads {
            all.ball(add(knee, mul(ahead, 0.035)), [0.062, 0.08, 0.05], frame(ahead, sub(hip, foot)), leather([52.0, 54.0, 50.0]));
        }
        let shoe = leather(w.shoes);
        let shin = unit(sub(foot, knee));
        if w.high_boots {
            all.limb(lerp(knee, foot, 0.62), foot, 0.061, 0.05, shoe);
        }
        all.fine = false;
        let toe = unit(p.toe[k]);
        let sole = sub(shin, mul(toe, super::solid::dot(shin, toe)));
        let sole = if super::solid::len(sole) > 0.2 { unit(sole) } else { [0.0, -1.0, 0.0] };
        let heel = add(foot, add(mul(toe, -0.045), mul(sole, 0.03)));
        let tip = add(foot, add(mul(toe, 0.155), mul(sole, 0.043)));
        all.limb(heel, tip, 0.046, 0.036, shoe);
        let axes = frame(toe, mul(sole, -1.0));
        all.fine = true;
        all.cube(add(foot, add(mul(toe, 0.055), mul(sole, 0.076))), [0.042, 0.013, 0.135], axes, leather([44.0, 41.0, 38.0]));
        all.fine = false;
    }
    // What is worn over it.
    let axes = [high, up, fore];
    if let Some(kit) = f.vest_worn() {
        super::armour::vest(all, kit, &super::armour::Trunk { chest: &chest, axes, long, broad: b, coat, deep: 0.72 }, w.vest, u64::from(w.top.seed));
    } else if vest {
        let c = Paint { seed: w.top.seed ^ 7, ..paint(Kind::Canvas, w.vest) };
        let dark = Paint { c: mul(w.vest, 0.8), ..c };
        all.flat_limb(chest(0.0, -long * 0.62, 0.0), chest(0.0, -0.215, 0.0), 0.165 * b + coat, 0.183 * b + coat, high, 0.72, c);
        all.cube(chest(0.0, -0.235, 0.118 * b + coat), [0.128 * b, 0.145, 0.026], axes, c);
        all.cube(chest(0.0, -0.225, -0.122 * b - coat), [0.135 * b, 0.155, 0.024], axes, c);
        all.fine = true;
        for x in [-0.085, 0.0, 0.085] {
            all.cube(chest(x * b, -0.3, 0.158 * b + coat), [0.036, 0.062, 0.022], axes, dark);
        }
        all.cube(chest(0.06 * b, -0.15, 0.148 * b + coat), [0.05, 0.03, 0.014], axes, dark);
        for s in [-1.0f32, 1.0] {
            all.limb(chest(s * 0.095, -0.12, 0.105), chest(s * 0.1, 0.0, 0.0), 0.028, 0.03, c);
            all.limb(chest(s * 0.1, 0.0, 0.0), chest(s * 0.095, -0.12, -0.115), 0.03, 0.028, c);
            all.cube(chest(s * (0.17 * b + coat), -long * 0.62, 0.0), [0.022, 0.06, 0.055], axes, dark);
        }
        all.fine = false;
    }
    if let Some((big, c)) = w.pack.filter(|_| pack) {
        let c = Paint { seed: w.top.seed ^ 13, ..paint(Kind::Canvas, c) };
        let dark = Paint { c: mul(c.c, 0.74), ..c };
        let back = -0.13 * b - coat - if vest { 0.035 } else { 0.0 };
        let (half, deep) = (0.215 * big, 0.075 * big);
        let mid = chest(0.0, -0.2, back - deep);
        // The bag bulges: a box inside of a ball that is too big for it.
        all.cube(mid, [0.135 * big, half, deep], axes, c);
        all.ball(chest(0.0, -0.22, back - deep), [0.158 * big, half * 1.08, deep * 1.36], axes, c);
        all.limb(chest(-0.1 * big, half - 0.19, back - deep), chest(0.1 * big, half - 0.19, back - deep), deep * 1.02, deep * 1.02, dark);
        all.fine = true;
        all.cube(chest(0.0, -0.29, back - deep * 2.2), [0.09 * big, 0.085, 0.03], axes, dark);
        for s in [-1.0f32, 1.0] {
            all.cube(chest(s * 0.152 * big, -0.29, back - deep), [0.024, 0.085, deep * 0.7], axes, dark);
            let out = if vest { 0.035 } else { 0.0 };
            all.limb(chest(s * 0.112, -0.005, -0.05), chest(s * 0.118, -0.1, 0.108 + out + coat), 0.022, 0.02, dark);
            all.limb(chest(s * 0.118, -0.1, 0.108 + out + coat), chest(s * 0.158, -0.29, 0.05), 0.02, 0.016, dark);
        }
        all.fine = false;
    }
}

pub(super) fn head(all: &mut Heap, w: &Wear, p: &Pose, f: &Fighter) {
    let axes = frame(p.looks, p.crown);
    let at = |x: f32, y: f32, z: f32| add(add(add(p.head, mul(axes[0], x)), mul(axes[1], y)), mul(axes[2], z));
    let hair = Paint { seed: w.top.seed ^ 3, ..paint(Kind::Hair, w.hair) };
    let bald = w.head == Head::Bald;
    let face = Paint {
        // Shaved, the head still shows where hair would grow.
        c2: if bald { lerp(w.skin, w.hair, 0.22) } else { w.hair },
        c3: if w.beard { mul(w.hair, 0.95) } else { lerp(w.skin, w.hair, if w.head == Head::Long { 0.0 } else { (hair.seed >> 9 & 3) as f32 * 0.07 }) },
        seed: hair.seed,
        ..paint(Kind::Face, w.skin)
    };
    // The skull is the only part of the head that throws a shadow, so that no hair darkens the brow.
    all.on = Some((axes, p.head));
    all.ball(at(0.0, 0.028, -0.008), [0.084, 0.103, 0.105], axes, face);
    all.fine = true;
    all.ball(at(0.0, -0.022, 0.012), [0.071, 0.095, 0.082], axes, face);
    for s in [-1.0f32, 1.0] {
        // Corners of the jaw, cheekbones, brows, ears.
        all.limb(at(s * 0.052, -0.054, 0.0), at(s * 0.014, -0.095, 0.057), 0.024, 0.021, face);
        all.ball(at(s * 0.037, -0.013, 0.049), [0.0245, 0.021, 0.0245], axes, face);
        all.limb(at(s * 0.012, 0.027, 0.082), at(s * 0.045, 0.025, 0.06), 0.0115, 0.011, face);
        all.ball(at(s * 0.085, -0.004, -0.006), [0.012, 0.031, 0.02], axes, face);
    }
    all.limb(at(0.0, 0.01, 0.088), at(0.0, -0.026, 0.104), 0.0085, 0.013, face);
    all.on = None;
    if let Some(kit) = f.helmet_worn() {
        super::armour::helmet(all, kit, p.head, axes, w.helmet.1, u64::from(w.top.seed));
        return;
    }
    if f.helmet {
        let (kind, c) = w.helmet;
        let shell = Paint { seed: 5, ..paint(if kind == 0 { Kind::Cloth } else { Kind::Metal }, c) };
        let strap = paint(Kind::Rubber, [44.0, 42.0, 40.0]);
        // Lower behind than before.
        let cut = (unit([0.0, 1.0, -0.5]), if kind == 1 { -0.3 } else { -0.12 });
        all.dome(at(0.0, 0.038, -0.004), [0.118, 0.108, 0.132], axes, Some(cut), shell);
        all.limb(at(-0.075, -0.0, 0.0), at(-0.03, -0.112, 0.045), 0.009, 0.009, strap);
        all.limb(at(0.075, -0.0, 0.0), at(0.03, -0.112, 0.045), 0.009, 0.009, strap);
        match kind {
            // Cloth over it, a mount in front and a rail at the side.
            0 => {
                all.cube(at(0.0, 0.085, 0.112), [0.022, 0.026, 0.014], axes, strap);
                all.ball(at(-0.1, 0.0, 0.0), [0.026, 0.045, 0.036], axes, strap);
                all.ball(at(0.1, 0.0, 0.0), [0.026, 0.045, 0.036], axes, strap);
            }
            // A visor.
            1 => all.dome(at(0.0, 0.03, 0.006), [0.122, 0.1, 0.137], axes, Some(([0.0, 0.0, 1.0], 0.5)), paint(Kind::Glass, [34.0, 38.0, 44.0])),
            // A brim all round.
            _ => all.drum(at(0.0, 0.016, 0.0), at(0.0, 0.026, 0.004), 0.128, shell),
        }
        return;
    }
    let cloth = Paint { seed: w.top.seed ^ 31, ..paint(Kind::Cloth, w.pack.map_or([54.0, 56.0, 60.0], |p| p.1)) };
    // Hair lies over the crown and the back of the head and leaves the face free. It grows out of the painted edge: at the front it is as thin as a
    // finger nail, on the crown it is thick, and its rim is torn.
    let mane = (unit([0.0, 0.62, -0.78]), -0.33);
    let from = all.all.len();
    let tuft = |all: &mut Heap, a: V, b: V, ra: f32, rb: f32| all.flat_limb(at(a[0], a[1], a[2]), at(b[0], b[1], b[2]), ra, rb, axes[1], 0.8, hair);
    match w.head {
        Head::Bald => {}
        Head::Short | Head::Hood => {
            let cut = hair.seed >> 5 & 3;
            let thick = if cut == 3 { 0.0 } else { 0.004 };
            all.dome(at(0.0, 0.034 + thick * 0.5, -0.014 - thick * 0.5), [0.087 + thick, 0.104 + thick, 0.107 + thick], axes, Some(mane), hair);
            let s = if hair.seed & 1 == 0 { 1.0f32 } else { -1.0 };
            match cut {
                // Combed up at the front.
                0 => {
                    tuft(all, [-0.04, 0.104, 0.052], [0.04, 0.11, 0.05], 0.02, 0.022);
                    tuft(all, [-0.03, 0.118, 0.02], [0.03, 0.12, 0.015], 0.021, 0.021);
                }
                // Parted at one side and laid over.
                1 => {
                    tuft(all, [s * 0.042, 0.098, 0.058], [s * -0.05, 0.088, 0.045], 0.016, 0.021);
                    tuft(all, [s * 0.03, 0.115, 0.02], [s * -0.058, 0.09, 0.0], 0.02, 0.024);
                    tuft(all, [s * 0.02, 0.118, -0.03], [s * -0.055, 0.092, -0.05], 0.02, 0.022);
                }
                // As he got up.
                2 => {
                    for k in 0..7 {
                        let v = |n: u32| (hair.seed.rotate_left(k * 5 + n * 11) & 255) as f32 / 255.0 - 0.5;
                        let (x, z) = (v(0) * 0.1, 0.05 - 0.02 * k as f32);
                        tuft(all, [x, 0.108 - x.abs() * 0.3, z], [x + v(1) * 0.05, 0.12 - x.abs() * 0.5, z + v(2) * 0.05], 0.017, 0.014);
                    }
                }
                _ => {}
            }
        }
        Head::Long => {
            all.dome(at(0.0, 0.034, -0.014), [0.093, 0.108, 0.113], axes, Some(mane), hair);
            tuft(all, [0.02, 0.11, 0.045], [-0.066, 0.05, 0.03], 0.018, 0.018);
            tuft(all, [0.02, 0.11, 0.045], [0.07, 0.05, 0.03], 0.018, 0.018);
            if hair.seed & 8 == 0 {
                // Loose over the neck.
                all.flat_limb(at(0.0, 0.02, -0.07), at(0.0, -0.16, -0.085), 0.075, 0.056, axes[0], 0.55, hair);
                for s in [-1.0f32, 1.0] {
                    all.limb(at(s * 0.076, 0.03, -0.01), at(s * 0.066, -0.13, -0.035), 0.021, 0.015, hair);
                }
            } else {
                // Tied at the back.
                all.ball(at(0.0, 0.03, -0.118), [0.026, 0.026, 0.022], axes, hair);
                all.flat_limb(at(0.0, 0.02, -0.13), at(0.0, -0.15, -0.115), 0.027, 0.015, axes[0], 0.7, hair);
            }
        }
        Head::Cap => {
            all.dome(at(0.0, 0.034, -0.014), [0.088, 0.103, 0.108], axes, Some(mane), hair);
            all.dome(at(0.0, 0.03, -0.004), [0.095, 0.112, 0.114], axes, Some((unit([0.0, 1.0, -0.12]), 0.2)), cloth);
            // The peak bends down at its sides.
            for s in [-1.0f32, 1.0] {
                all.cube(at(s * 0.032, 0.052, 0.13), [0.036, 0.005, 0.046], frame(add(axes[2], mul(axes[1], -0.12)), add(axes[1], mul(axes[0], s * 0.22))), Paint { c: mul(cloth.c, 0.85), ..cloth });
            }
        }
        Head::Beanie => all.dome(at(0.0, 0.028, -0.004), [0.096, 0.118, 0.115], axes, Some((unit([0.0, 1.0, -0.35]), 0.05)), cloth),
    }
    all.with(from, |s| if s.paint.kind == Kind::Hair { (s.rag, s.on) = (0.26, Some((axes, p.head))) });
}

/// How far before its grip a rifle ends, by its number.
pub const MUZZLE: [f32; 4] = [0.56, 0.56, 0.38, 0.7];

/// A rifle by its grip, the way it points and what is up for it. Every number is another make.
pub fn rifle(all: &mut Heap, grip: V, dir: V, up: V, gun: u8, scope: bool, odd: u64) {
    let axes = frame(dir, up);
    let at = |x: f32, y: f32, z: f32| add(add(add(grip, mul(axes[0], x)), mul(axes[1], y)), mul(axes[2], z));
    let black = Paint { seed: odd as u32, ..paint(Kind::Metal, [[40.0, 41.0, 44.0], [50.0, 48.0, 46.0], [34.0, 35.0, 37.0], [58.0, 58.0, 54.0]][gun as usize % 4]) };
    let stock = Paint {
        seed: odd as u32 ^ 1,
        ..match gun % 4 {
            0 => [paint(Kind::Metal, [44.0, 45.0, 47.0]), paint(Kind::Metal, [128.0, 112.0, 84.0]), paint(Kind::Metal, [78.0, 80.0, 62.0])][(odd % 3) as usize],
            1 => paint(Kind::Wood, [138.0, 84.0, 46.0]),
            2 => paint(Kind::Metal, [40.0, 40.0, 42.0]),
            _ => [paint(Kind::Wood, [104.0, 66.0, 40.0]), paint(Kind::Rubber, [84.0, 88.0, 66.0])][(odd % 2) as usize],
        }
    };
    let cube = |all: &mut Heap, x: f32, y: f32, z: [f32; 2], w: f32, h: f32, c: Paint| all.cube(at(x, y, (z[0] + z[1]) / 2.0), [w, h, (z[1] - z[0]) / 2.0], axes, c);
    // How long the fore end and the barrel are.
    let (hand, muzzle) = ([0.38, 0.36, 0.26, 0.44][gun as usize % 4], MUZZLE[gun as usize % 4]);
    cube(all, 0.0, 0.0, [-0.07, 0.17], 0.019, 0.034, black);
    cube(all, 0.0, 0.002, [0.17, hand], 0.021, if gun % 4 == 1 { 0.022 } else { 0.027 }, stock);
    all.drum(at(0.0, 0.006, hand), at(0.0, 0.006, muzzle - 0.06), 0.0095, black);
    all.drum(at(0.0, 0.006, muzzle - 0.06), at(0.0, 0.006, muzzle), 0.015, black);
    // The stock with its butt, the grip, the magazine.
    if gun % 4 == 2 {
        cube(all, 0.0, 0.012, [-0.27, -0.07], 0.007, 0.008, black);
    } else {
        all.limb(at(0.0, -0.004, -0.06), at(0.0, -0.02, -0.22), 0.021, 0.026, stock);
    }
    cube(all, 0.0, -0.022, [-0.285, -0.25], 0.018, 0.058, stock);
    all.limb(at(0.0, -0.035, -0.02), at(0.0, -0.105, -0.05), 0.019, 0.018, if gun % 4 == 1 { stock } else { black });
    match gun % 4 {
        1 => {
            all.flat_limb(at(0.0, -0.03, 0.1), at(0.0, -0.11, 0.115), 0.03, 0.03, axes[2], 0.42, black);
            all.flat_limb(at(0.0, -0.11, 0.115), at(0.0, -0.185, 0.155), 0.03, 0.029, axes[2], 0.42, black);
        }
        3 => all.flat_limb(at(0.0, -0.03, 0.09), at(0.0, -0.1, 0.095), 0.034, 0.034, axes[2], 0.36, black),
        2 => all.flat_limb(at(0.0, -0.03, 0.12), at(0.0, -0.2, 0.125), 0.024, 0.024, axes[2], 0.5, black),
        _ => all.flat_limb(at(0.0, -0.03, 0.09), at(0.0, -0.165, 0.115), 0.029, 0.029, axes[2], 0.4, black),
    }
    let small = std::mem::replace(&mut all.fine, true);
    // Sights: a tube with a lens, or a small housing and a post.
    if scope {
        all.drum(at(0.0, 0.07, -0.05), at(0.0, 0.07, 0.13), 0.015, black);
        all.drum(at(0.0, 0.07, 0.09), at(0.0, 0.07, 0.15), 0.022, black);
        cube(all, 0.0, 0.045, [0.0, 0.06], 0.01, 0.014, black);
    } else if gun % 4 == 0 || odd % 3 == 0 {
        cube(all, 0.0, 0.055, [0.02, 0.08], 0.015, 0.021, black);
    }
    cube(all, 0.0, 0.038, [hand - 0.03, hand - 0.015], 0.005, 0.022, black);
    all.fine = small;
}

/// Falling free, and how far his head is down; or hanging under a canopy.
#[derive(Clone, Copy, Debug)]
pub enum Aloft {
    Falls(f32),
    Hangs(f32),
}

/// Nobody who lives out of doors for weeks is pale: the lighter a skin is the more the sun has browned and reddened it, and dark skin stays as it is.
pub(super) fn weathered(skin: V) -> V {
    let light = (2.0 * skin[0] + 5.0 * skin[1] + skin[2]) / 8.0;
    lerp(skin, [158.0, 106.0, 73.0], ((light - 92.0) / 68.0).clamp(0.0, 0.86))
}

/// What somebody does with his body beyond what the fighter says of himself.
#[derive(Clone, Copy, Debug, Default)]
pub struct Doing {
    /// 0 to 1: how far the rifle has come up to his shoulder.
    pub raised: f32,
    /// The way he goes in the world and how fast, when it is known.
    pub goes: Option<(f32, f32)>,
    /// How far his body is turned from where he looks, over a sill and in a roll.
    pub turned: f32,
    /// How he comes down from the plane, if he does.
    pub aloft: Option<Aloft>,
    /// How far behind him a wall stands, if one is near.
    pub room: Option<f32>,
    /// He is drawn by persons.rs, with the band of this side (armband.rs; 0: none), so many steps after his last shot if that was just now.
    pub detailed: bool,
    pub side: u8,
    pub since_shot: Option<u32>,
    /// Seconds since the match began: whoever lives breathes and does not stand like a post.
    pub clock: f32,
}

/// What somebody always does his own way: how low he lets the muzzle hang, how he sets his feet.
fn habits(seed: u64, who: usize) -> u64 {
    hash2(seed ^ 0x706f_7365, who as i32, 11)
}

/// Three of ten go about with the rifle up although they see nobody. Not while they run, and not the player.
pub fn carries_it_up(seed: u64, who: usize) -> bool {
    who > 0 && habits(seed, who) >> 50 & 15 < 5
}

fn runs(f: &Fighter, goes: Option<(f32, f32)>) -> bool {
    f.stance == 0 && goes.is_none_or(|g| g.1 > 3.2)
}

/// Where the rifle of somebody goes to: 1 to his shoulder.
pub fn raises(seed: u64, f: &Fighter, who: usize, aims: bool, goes: Option<(f32, f32)>) -> f32 {
    f32::from(u8::from(f.armed && (aims || carries_it_up(seed, who) && !(f.moving && runs(f, goes)))))
}

/// So many metres a point of the picture has at him: less of him is made when he is far.
fn heap(point: f32) -> Heap {
    Heap { all: Vec::with_capacity(88), least: (point * 0.4).min(0.035), ..Heap::default() }
}

/// How somebody alive holds himself just now. `lean`: how the ground rises a metre to his right and before him.
pub(crate) fn pose_of(seed: u64, f: &Fighter, who: usize, doing: Doing, lean: [f32; 2]) -> Pose {
    let (odd, runs) = (habits(seed, who), runs(f, doing.goes));
    let dice = (hash2(seed, who as i32, 77) & 255) as f32 / 255.0;
    let level = f.level();
    // Where nobody has kept count of his legs they go as one who goes evenly: from how far he has come.
    let l = &f.legs;
    let moving = (f.moving || f.swims) && !f.vault.is_some_and(|v| v.over.is_some());
    let way = if l.set { turn_between(f.yaw, l.way) } else { doing.goes.map_or(0.0, |g| turn_between(f.yaw, g.0)) };
    let run = if l.set { l.run } else { f32::from(u8::from(runs)) };
    let gait = Gait::of(level.min(1.0), run, way);
    let turn = if l.set { l.turn } else { f.gone / if f.swims { 1.6 } else if f.stance == 2 { 0.9 } else { gait.double } + dice };
    let going = Going { way, turn, run, gait, fine: doing.detailed };
    let goes = if l.set { soft(0.0, 1.0, l.goes) } else { f32::from(u8::from(moving)) };
    let room = doing.room.unwrap_or(9.0);
    // From one stance to the next, from rest to going and from a lowered rifle to a raised one: always something between the two.
    let blend = |t: f32, of: &dyn Fn(bool) -> Pose| match t { t if t <= 0.0 => of(false), t if t >= 1.0 => of(true), t => between(&of(false), &of(true), t) };
    let one = |stance: usize, aims: bool| blend(goes, &|goes| holds(f, stance, aims, goes.then_some(going), if stance == 2 { f.gone / 0.9 + dice } else { turn }, lean, room, odd));
    let raised = if f.armed { doing.raised.clamp(0.0, 1.0) } else { 0.0 };
    let up = |stance: usize| blend(soft(0.0, 1.0, raised), &|aims| one(stance, aims));
    let mut pose = blend(soft(0.0, 1.0, level), &|low| up(usize::from(low)));
    if let Some(feet) = f.feet() {
        // His feet are where he has set them down.
        let bed = |x: f32, z: f32| (x * lean[0] + z * lean[1]).clamp(-0.35, 0.35);
        for (k, [x, high, z]) in feet.into_iter().enumerate() {
            let kneels = if k == 1 { 0.03 * level.min(1.0) * (1.0 - goes) } else { 0.0 };
            pose.foot[k] = [x, 0.09 + kneels + high + bed(x, z), z];
        }
    }
    if doing.detailed && level < 1.5 && !f.swims {
        pose = carried(pose, f, going, goes, soft(0.0, 1.0, raised), level.min(1.0));
        pose = at_rest(pose, f, 1.0 - goes, soft(0.0, 1.0, raised), level.min(1.0), odd, doing.clock);
    }
    if level > 1.0 {
        let lies = up(2);
        pose = if level >= 2.0 { lies } else { between(&pose, &lies, soft(0.0, 1.0, level - 1.0)) };
    }
    if f.leaning() != 0.0 {
        pose = leans(pose, f.leaning(), f.hips());
    }
    if let Some(how) = doing.aloft { comes_down(pose, how) } else { moves(f, pose) }
}

/// What his speed and the rifle at his shoulder make of it. He leans into every push of his legs, before him, back or to a side, and into the way he runs; his
/// head stays where a round meets it, so it is the hips that go the other way, and lower the harder he brakes. With the rifle up he stands behind it: half turned,
/// elbows down and close, the weight on the fore foot, and as he goes his knees take the steps.
fn carried(mut p: Pose, f: &Fighter, going: Going, goes: f32, raised: f32, low: f32) -> Pose {
    let (s, c) = f.yaw.sin_cos();
    let [px, pz] = f.momentum.pulls;
    // To his right and before him.
    let pulls = [px * c - pz * s, px * s + pz * c];
    let (wx, wz) = going.way.sin_cos();
    let fast = goes * going.run * (1.0 - 0.8 * low);
    let leans = [pulls[0] / 9.8 + 0.06 * fast * wx, pulls[1] / 9.8 + 0.05 * fast * wz];
    let much = leans[0].hypot(leans[1]);
    let most = (0.36 / much.max(1e-3)).min(1.0);
    let leans = leans.map(|v| v * most);
    let high = (p.neck[1] - p.hips[1]).max(0.2);
    // A little of it the neck takes, as far as its box lets it.
    p.hips[0] -= leans[0] * high * 0.80;
    p.hips[2] -= leans[1] * high * 0.80;
    let brakes = (-(pulls[0] * wx + pulls[1] * wz) / 8.0).clamp(0.0, 1.0) * (1.0 - low);
    p.hips[1] -= 0.075 * brakes + 0.05 * raised * goes * (1.0 - low);
    for (k, l) in [(0, leans[0]), (2, leans[1])] {
        p.neck[k] += (l * 0.13).clamp(-0.045, 0.045);
        p.head[k] += (l * 0.15).clamp(-0.05, 0.05);
    }
    // His shoulders drop on the side he leans to.
    let drops = (leans[0] * 0.55).clamp(-0.16, 0.16);
    p.across[1] = unit(add(p.across[1], [0.0, -drops, 0.0]));
    p.across[0] = unit(add(p.across[0], [0.0, 0.5 * drops + 0.05 * fast * (going.turn * std::f32::consts::TAU).sin(), 0.0]));
    if f.armed && f.throw_left == 0 {
        let to = |a: V, b: V, t: f32| lerp(a, b, t);
        // Elbows: the right one under the stock, the left one under the fore end.
        p.elbow_to = [to(p.elbow_to[0], [-0.34, -1.0, 0.10], raised), to(p.elbow_to[1], [0.50, -1.0, -0.22], raised)];
        let blade = |v: V, by: f32| { let (s, c) = by.sin_cos(); [v[0] * c + v[2] * s, v[1], v[2] * c - v[0] * s] };
        p.across[1] = blade(p.across[1], 0.16 * raised);
        p.across[0] = blade(p.across[0], 0.20 * raised * (1.0 - goes));
        // The weight is before him.
        p.hips[2] += 0.035 * raised * (1.0 - goes) * (1.0 - low);
    }
    p
}

/// How somebody stands who has nothing to do just now: `still` and with the rifle not `raised`. His elbows hang at his sides and not out like wings, empty hands
/// beside his thighs or, when he kneels, on them; his weight is on the one leg and after a while on the other, and he breathes. His head stays where a round meets it.
fn at_rest(mut p: Pose, f: &Fighter, still: f32, raised: f32, low: f32, odd: u64, clock: f32) -> Pose {
    if f.throw_left > 0 || f.reload_left > 0 {
        return p;
    }
    let (ease, own) = (1.0 - raised, (odd >> 20 & 255) as f32 / 255.0);
    let to = |a: V, b: V, t: f32| lerp(a, b, t);
    if f.armed {
        // The grip lies before his right ribs: that elbow hangs behind it, the other one under the fore end.
        p.elbow_to = [to(p.elbow_to[0], [-0.38, -1.0, -0.10], ease), to(p.elbow_to[1], [0.34, -0.80, -0.75], ease)];
    } else {
        let high = p.neck[1];
        let hangs = [[-0.255, high - 0.625, 0.045], [0.255, high - 0.625, 0.045]];
        // Kneeling the left hand lies on the knee that is up and the right one on the thigh of the other leg.
        let lies = [[-0.165, 0.565, 0.27], [0.19, 0.455, 0.11]];
        for k in 0..2 {
            p.hand[k] = to(p.hand[k], to(hangs[k], lies[k], low), still);
            let aside = if k == 0 { -1.0 } else { 1.0 };
            p.elbow_to[k] = to(p.elbow_to[k], [aside * (0.22 + 0.4 * low), -0.15, -1.0], still);
        }
    }
    // From one leg to the other every five to eight seconds, and a breath every four.
    let shifts = (clock / (0.8 + 0.5 * own) + own * 6.0).sin();
    let side = shifts.signum() * shifts.abs().powf(0.35) * still * (1.0 - low) * (1.0 - 0.7 * raised);
    p.hips[0] += 0.026 * side;
    p.hips[1] += 0.014 * still * ease * (1.0 - low);
    if !f.armed {
        // With nothing in his hands he stands at his full height, the legs straight and the feet beside each other, a little open.
        let stands = still * (1.0 - low);
        p.hips[1] += 0.034 * stands;
        p.hips[2] += 0.012 * stands;
        for k in 0..2 {
            let aside = if k == 0 { -1.0 } else { 1.0 };
            if f.feet().is_none() {
                p.foot[k] = to(p.foot[k], [aside * 0.115, p.foot[k][1], if k == 0 { 0.012 } else { -0.012 }], stands);
            }
            p.toe[k] = unit(to(p.toe[k], [aside * 0.24, 0.0, 1.0], stands));
            p.knee_to[k] = to(p.knee_to[k], [aside * 0.16, 0.0, 1.0], stands);
        }
    }
    p.across[0] = unit(add(p.across[0], [0.0, 0.07 * side, 0.0]));
    let breath = 0.0045 * (clock * 1.55 + own * 40.0).sin() * (1.0 + f.arms.puffs());
    for hand in &mut p.hand {
        hand[1] += breath;
    }
    if let Some((grip, _, _)) = &mut p.gun {
        grip[1] += breath;
    }
    p.neck[1] += 0.5 * breath;
    p
}

/// The hips go aside, the trunk rolls over them with all that hangs on it, and the feet stay.
fn leans(p: Pose, much: f32, hips: f32) -> Pose {
    let (s, c) = (much * super::super::lean::ROLL).sin_cos();
    let way = |v: V| [v[0] * c + v[1] * s, v[1] * c - v[0] * s, v[2]];
    let aside = [super::super::lean::HIPS * much, 0.0, 0.0];
    let at = |v: V| add(add(way(sub(v, [0.0, hips, 0.0])), [0.0, hips, 0.0]), aside);
    let half = |v: V| unit(lerp(v, way(v), 0.4));
    Pose {
        hips: add(p.hips, aside), neck: at(p.neck), across: [half(p.across[0]), way(p.across[1])], head: at(p.head), crown: way(p.crown), hand: p.hand.map(at), elbow_to: p.elbow_to.map(way),
        // He looks and points where he did, with the rifle on its side by as much.
        gun: p.gun.map(|(grip, dir, up)| (at(grip), dir, way(up))),
        ..p
    }
}

/// Somebody alive. `lean`: how the ground rises a metre to his right and before him.
pub fn somebody(seed: u64, f: &Fighter, who: usize, doing: Doing, lean: [f32; 2], point: f32) -> Model {
    if doing.detailed {
        return super::persons::somebody(seed, f, who, doing, lean, point);
    }
    let wear = Wear::of(seed, who);
    let (level, pose) = (f.level(), pose_of(seed, f, who, doing, lean));
    let mut all = heap(point);
    // Who lies has it flat on his back, so that it does not look out of the grass that hides him.
    let mut wear = wear;
    if f.stance == 2 {
        wear.pack = wear.pack.map(|(big, c)| (big * 0.62, c));
    }
    dress(&mut all, &wear, &pose, f, !f.swims);
    let mut flash = None;
    if let Some((grip, dir, up)) = pose.gun {
        rifle(&mut all, grip, dir, up, f.gun, f.scope, hash2(seed, who as i32, 5));
        super::fittings::fit(&mut all, grip, dir, up, f.gun, f.kit.parts, f.kit.lamp_on);
        flash = f.kit.flashes(f.flash_left).then(|| add(grip, mul(dir, MUZZLE[f.gun as usize % 4] + 0.08)));
    }
    if let Some(other) = f.kit.other.filter(|_| f.armed && f.stance < 2 && !f.swims && f.vault.is_none() && doing.aloft.is_none()) {
        super::fittings::on_the_back(&mut all, pose.hips, pose.neck, &other, hash2(seed, who as i32, 6));
    }
    let shrinks = 1.0 + (wear.tall - 1.0) * (1.0 - level.min(1.0));
    if shrinks < 1.0 && !f.swims {
        shrink(&mut all, shrinks);
    }
    let mut m = Model::new([f.x, f.y, f.z], f.yaw + doing.turned, all.all);
    m.face = Some((mul(pose.head, shrinks.min(1.0)), frame(pose.looks, pose.crown)));
    stands_on(&mut m, f, &pose, doing, lean, flash.map(|p| mul(p, shrinks)));
    m
}

/// Where the ground is under him and where it is dark, and where his shot leaves the rifle.
pub(super) fn stands_on(m: &mut Model, f: &Fighter, pose: &Pose, doing: Doing, lean: [f32; 2], flash: Option<V>) {
    m.ground = lean;
    m.flash = flash;
    if doing.aloft.is_some() {
        // Nothing is under him that could be dark.
        m.stands = true;
    } else if f.stance == 2 {
        (m.stands, m.lean) = (false, lean);
        m.dark = vec![dark([0.0, pose.hips[2] - 0.35], [0.0, 0.1], 0.32, 0.26, 0.5)];
    } else if !f.swims {
        m.dark = pose.foot.iter().map(|p| dark([p[0], p[2] - 0.05], [p[0], p[2] + 0.12], 0.13, 0.12, 0.6 * (1.0 - (p[1] - 0.09).clamp(0.0, 0.2) * 4.0))).collect();
        m.dark.push(dark([0.0; 2], [0.0; 2], 0.45, 0.45, 0.25));
    } else {
        m.from_y = 0.0;
    }
}

/// What he sees of himself while he kicks: the leg from the knee on.
pub fn own_leg(seed: u64, f: &Fighter, doing: Doing, point: f32) -> Model {
    let mut m = somebody(seed, f, 0, doing, [0.0; 2], point);
    if let Some((_, _, foot)) = f.body_of_a_kick() {
        let pose = pose_of(seed, f, 0, doing, [0.0; 2]);
        let side = if foot == 1 { 1.0 } else { -1.0 };
        let hip = add(pose.hips, mul(pose.across[0], side * HIP));
        let mut ankle = pose.foot[foot];
        let knee = bend(hip, &mut ankle, THIGH, SHIN, pose.knee_to[foot]);
        let near = |p: V, a: V, b: V| { let (d, v) = (sub(b, a), sub(p, a)); let t = (super::solid::dot(d, v) / super::solid::dot(d, d).max(1e-6)).clamp(0.0, 1.0); super::solid::len(sub(v, mul(d, t))) };
        m.all.retain(|s| { let p = lerp(s.ends[0].0, s.ends[1].0, 0.5); near(p, lerp(hip, knee, 0.45), knee).min(near(p, knee, add(ankle, mul(unit(pose.toe[foot]), 0.12)))) < 0.13 });
        m = Model::new([f.x, f.y, f.z], m.yaw, m.all);
    }
    m
}

fn shrink(all: &mut Heap, by: f32) {
    for s in &mut all.all {
        s.scale(by);
    }
}

/// Somebody who fell, as he fell.
pub fn fallen(seed: u64, f: &Fighter, who: usize, lean: [f32; 2], point: f32) -> Model {
    let wear = Wear::of(seed, who);
    let odd = hash2(seed ^ 0x6661_6c6c, who as i32, (f.x * 3.0) as i32 ^ (f.z * 7.0) as i32);
    let mut all = heap(point);
    dress(&mut all, &wear, &lies(odd), f, odd % 4 >= 2);
    let mut m = Model::new([f.x, f.y, f.z], f.yaw, all.all);
    m.face = Some((lies(odd).head, frame(lies(odd).looks, lies(odd).crown)));
    (m.stands, m.lean) = (false, lean);
    m.ground = lean;
    m.dark = vec![dark([0.0, -0.75], [0.0, 0.65], 0.3, 0.25, 0.5)];
    m
}


#[cfg(test)]
mod tests {
    use super::super::super::view::person;
    use super::super::super::world::{hits, HEAD_H, TALL};
    use super::super::super::{Battle, BattleConfig};
    use super::*;

    fn one(stance: usize) -> Fighter {
        let mut f = Battle::new(3, BattleConfig { size_m: 200.0, bots: 1, ..BattleConfig::default() }).fighters[1].clone();
        (f.x, f.y, f.z, f.yaw, f.pitch, f.stance, f.alive, f.moving, f.swims, f.armed) = (0.0, 0.0, 0.0, 0.0, 0.0, stance, true, false, false, true);
        f.stretched = true;
        f
    }

    /// Of the lines that a round could take into the head and into the body, how many meet the figure and how many the flat one, from all sides.
    /// `raised`: who holds the rifle up, of those with an odd number and those with an even one.
    fn filled(stance: usize, detailed: bool, raised: [f32; 2]) -> [f32; 4] {
        let (mut head, mut body) = ([0u32; 3], [0u32; 3]);
        for who in 0..24 {
            let mut f = one(stance);
            f.yaw = who as f32 * 0.9;
            f.moving = who % 3 == 0;
            f.gone = who as f32 * 0.37;
            (f.vest, f.helmet) = (who % 2 == 0, who % 4 == 0);
            let m = somebody(5, &f, who, Doing { raised: raised[who % 2], detailed, side: 1, ..Doing::default() }, [0.0; 2], 0.0);
            for side in 0..6 {
                let a = side as f32 * 1.047;
                let (dx, dz) = (a.sin(), a.cos());
                for i in 0..20 {
                    for k in 0..36 {
                        let (u, h) = ((i as f32 - 9.5) * 0.035, (k as f32 + 0.5) * 0.05);
                        let (o, d) = ([-dx * 8.0 + dz * u, h, -dz * 8.0 - dx * u], [dx, 0.0, dz]);
                        let Some((_, is_head)) = hits(o, d, &f) else { continue };
                        let n = if is_head { &mut head } else { &mut body };
                        let turned = turn_between(a, f.yaw);
                        n[0] += 1;
                        n[1] += u32::from(m.first(o, d).is_some());
                        n[2] += u32::from(person(&f, who, u, h, turned, true).is_some());
                    }
                }
            }
        }
        [head[1], head[2], body[1], body[2]].iter().zip([head[0], head[0], body[0], body[0]]).map(|(a, b)| *a as f32 / b as f32).collect::<Vec<_>>().try_into().expect("four")
    }

    #[test]
    fn a_figure_fills_what_a_round_meets() {
        // About as well as the flat picture of before did.
        for (stance, detailed) in (0..3).flat_map(|s| [(s, false), (s, true)]) {
            let [head, flat_head, body, flat_body] = filled(stance, detailed, if detailed { [0.0; 2] } else { [0.0, 1.0] });
            println!("stance {stance}, detailed {detailed}: head {head:.2} (flat {flat_head:.2}), body {body:.2} (flat {flat_body:.2})");
            // The plainer one with the rifle down, for the detailed one: with it up his stock goes through his neck and counts as head.
            let wants = if detailed { let bare = filled(stance, false, [0.0; 2])[0]; println!("stance {stance}, plain, rifle down: head {bare:.2}"); 0.95 * bare } else { 0.85 * flat_head };
            assert!(head > wants && body > 0.85 * flat_body, "stance {stance}: head {head:.2} (flat {flat_head:.2}), body {body:.2} (flat {flat_body:.2})");
            if detailed {
                // With the rifle up the head goes to the stock by a finger's breadth and fills its place as well as before. The plainer one's stock goes through his neck and counts as head there.
                let [up, _, body_up, _] = filled(stance, true, [1.0; 2]);
                println!("stance {stance}, rifle up: head {up:.2}, body {body_up:.2}");
                assert!(up > 0.95 * head && body_up > 0.95 * body, "stance {stance}: with the rifle up head {up:.2} against {head:.2}, body {body_up:.2} against {body:.2}");
            }
        }
    }

    #[test]
    fn nothing_but_the_rifle_and_the_arms_stands_out_above_and_the_head_is_where_a_round_meets_it() {
        for (stance, detailed) in (0..3).flat_map(|s| [(s, false), (s, true)]) {
            for who in 0..60 {
                let mut f = one(stance);
                (f.vest, f.helmet, f.moving, f.gone) = (who % 2 == 0, who % 3 == 0, who % 4 == 1, who as f32 * 0.21);
                let m = somebody(who as u64 * 7, &f, who, Doing { detailed, side: 2, ..Doing::default() }, [0.0; 2], 0.0);
                let face = m.all.iter().find(|s| s.paint.kind == Kind::Face).expect("he has a face").ends[0].0;
                assert!(face[0].abs() < 0.08 && face[2].abs() < 0.13, "stance {stance}: {face:?}");
                assert!((TALL[stance] - HEAD_H - 0.03..TALL[stance]).contains(&face[1]), "stance {stance}: {face:?}");
                // From above: nothing higher than the head may be, with a hand's breadth for a helmet.
                for i in 0..400 {
                    let (x, z) = ((i % 20) as f32 * 0.03 - 0.285, (i / 20) as f32 * 0.03 - 0.285);
                    if let Some(t) = m.first([x, 5.0, z], [0.0, -1.0, 0.0]) {
                        assert!(5.0 - t < TALL[stance] + 0.05, "stance {stance}, {who}: {} at {x} {z}", 5.0 - t);
                    }
                }
            }
        }
    }

    #[test]
    fn little_of_a_figure_lies_where_no_round_meets_it() {
        // Of all lines that meet somebody from the side, those that pass the boxes of a round. The rest is arms, rifle, pack and spread legs.
        for (stance, most, detailed) in [(0, 0.08, false), (1, 0.12, false), (2, 0.32, false), (0, 0.10, true), (1, 0.15, true), (2, 0.34, true)] {
            let mut n = [0u32; 2];
            for who in 0..24 {
                let mut f = one(stance);
                (f.yaw, f.moving, f.gone) = (who as f32 * 0.9, who % 3 == 0, who as f32 * 0.37);
                (f.vest, f.helmet) = (who % 2 == 0, who % 4 == 0);
                let m = somebody(5, &f, who, Doing { raised: (who % 2) as f32, detailed, side: 1, ..Doing::default() }, [0.0; 2], 0.0);
                for side in 0..6 {
                    let (dx, dz) = (side as f32 * 1.047).sin_cos();
                    for (i, k) in (0..70).flat_map(|i| (0..40).map(move |k| (i, k))) {
                        let u = (i as f32 - 34.5) * 0.05;
                        let (o, d) = ([-dx * 8.0 + dz * u, (k as f32 + 0.5) * 0.05, -dz * 8.0 - dx * u], [dx, 0.0, dz]);
                        if m.first(o, d).is_some() {
                            n[0] += 1;
                            n[1] += u32::from(hits(o, d, &f).is_none());
                        }
                    }
                }
            }
            let part = n[1] as f32 / n[0] as f32;
            println!("stance {stance}, detailed {detailed}: {part:.3} of the figure lies outside");
            assert!(part < most, "stance {stance}: {part}");
        }
    }

    #[test]
    fn legs_of_who_lies_do_not_go_into_the_wall_behind_him() {
        for who in 0..20 {
            for room in [0.6f32, 0.8, 1.0] {
                let mut f = one(2);
                (f.moving, f.gone) = (who % 2 == 0, who as f32 * 0.1);
                let m = somebody(5, &f, who, Doing { room: Some(room), detailed: who % 4 > 1, ..Doing::default() }, [0.0; 2], 0.0);
                // Looked at from above, nothing of him lies more than a hand's breadth behind the face of the wall.
                for (i, k) in (0..60).flat_map(|i| (0..30).map(move |k| (i, k))) {
                    let (x, z) = ((i as f32 - 29.5) * 0.025, -room - 0.05 - k as f32 * 0.025);
                    assert!(m.first([x, 3.0, z], [0.0, -1.0, 0.0]).is_none(), "{who}: {x} {z} with {room}");
                }
            }
        }
    }

    #[test]
    fn nobody_leaps_from_one_picture_to_the_next() {
        // Over the lines of any net on the ground, and while a rifle comes up in four pictures.
        let ends = |f: &Fighter, raised: f32| somebody(5, f, 7, Doing { raised, ..Doing::default() }, [0.0; 2], 0.0).all.iter().flat_map(|s| s.ends).map(|e| e.0).collect::<Vec<_>>();
        let most = |a: &[V], b: &[V]| a.iter().zip(b).map(|(a, b)| super::super::solid::len(sub(*a, *b))).fold(0.0, f32::max);
        for stance in 0..2 {
            let mut f = one(stance);
            let still = ends(&f, 0.0);
            for k in 1..200 {
                (f.x, f.z) = (k as f32 * 0.7, k as f32 * 0.4);
                assert!(most(&still, &ends(&f, 0.0)) < 1e-6);
            }
            for k in 0..10 {
                let (a, b) = (ends(&f, k as f32 / 10.0), ends(&f, (k + 1) as f32 / 10.0));
                assert!(a.len() == b.len() && most(&a, &b) < 0.3, "{}", most(&a, &b));
            }
        }
    }

    #[test]
    fn everybody_has_his_own_clothes_and_keeps_them() {
        let all: Vec<Wear> = (0..100).map(|who| Wear::of(9, who)).collect();
        for (who, w) in all.iter().enumerate() {
            assert_eq!(format!("{w:?}"), format!("{:?}", Wear::of(9, who)));
        }
        let packs = all.iter().filter(|w| w.pack.is_some()).count();
        assert!((50..85).contains(&packs), "{packs} of a hundred have a pack");
        let mut tops: Vec<[u32; 3]> = all.iter().map(|w| w.top.c.map(|v| (v / 24.0) as u32)).collect();
        tops.sort_unstable();
        tops.dedup();
        assert!(tops.len() > 30, "{} kinds of tops", tops.len());
        assert_ne!(format!("{:?}", Wear::of(9, 1)), format!("{:?}", Wear::of(10, 1)));
    }

    #[test]
    fn arms_and_legs_keep_their_length() {
        for i in 0..100 {
            let to = [(i % 10) as f32 * 0.1 - 0.5, (i / 10) as f32 * 0.1 - 0.5, 0.2];
            let mut end = to;
            let joint = bend([0.0; 3], &mut end, 0.3, 0.26, [0.0, 0.0, 1.0]);
            assert!((super::super::solid::len(joint) - 0.3).abs() < 1e-3 && (super::super::solid::len(sub(end, joint)) - 0.26).abs() < 1e-3);
        }
    }

    #[test]
    fn a_foot_on_the_ground_goes_back_as_fast_as_he_goes_forward() {
        for low in [0.0, 1.0] {
            for (run, eighth) in [0.0f32, 1.0].into_iter().flat_map(|r| (0..8).map(move |k| (r, k as f32 * std::f32::consts::FRAC_PI_4))) {
                let g = Gait::of(low, run, eighth);
                let (a, b) = (g.foot(0.05), g.foot(0.15));
                assert!((a.0 - b.0 - 0.1 * g.double).abs() < 1e-4 && a.1 == 0.0 && b.1 == 0.0 && g.foot(0.5 + g.stands() / 2.0).1 > 0.05, "{g:?}");
                // It neither leaps where it leaves the ground nor where it comes down.
                for t in [0.0, g.stands(), 1.0] {
                    let (a, b) = (g.foot(t - 1e-4), g.foot(t + 1e-4));
                    assert!((a.0 - b.0).abs() < 1e-2 && (a.1 - b.1).abs() < 1e-2, "{g:?} at {t}");
                }
            }
        }
    }
}
