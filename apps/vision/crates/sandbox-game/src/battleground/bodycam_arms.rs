//! His arms and his rifle before the camera on his chest (bodycam.rs): two forearms out of the lower corners, gloves, and between them the rifle as others
//! see it in his hands (figure/), with everything that is fixed to it. It is not nailed to the picture. It points where his rounds go, to the last bit, and
//! the camera comes after it; so it wanders over the picture while he turns, and that is how one sees where he aims.
//!
//! Where hands and rifle are is assumed: low before the chest, a hand's breadth higher and nearer the middle at the shoulder, across the chest while he runs.
//! He could not hold it so and see his sights as the lens does; what is seen is what matters here.

use std::sync::Arc;

use rayon::prelude::*;

use super::bodycam::{Lens, Pose, Worn, H, V, W};
use super::figure::fittings;
use super::figure::form::Airs;
use super::figure::people::{self, bend};
use super::figure::{gloves, persons, reloads, rifles, rig};
use super::figure::rig::{FOREARM, UPPER_ARM};
use super::figure::solid::{add, cross, dot, frame, len, lerp, lights, mul, paint, skin, sub, unit, Heap, Hit, Kind, Paint, Solid};
use super::look::Style;
use super::moves::soft;
use super::outdoors::Tone;
use super::took;
use super::world::{heading, Battle, Fighter};

/// The picture is asked in squares of so many points which solids may be there at all.
const TILE: usize = 16;
const ACROSS: usize = W / TILE;

/// Where the pivot of the rifle is before the camera: to its right, up and ahead, low and at the shoulder; and so far from there to its grip.
const LOW: V = [0.13, -0.185, 0.07];
const UP: V = [0.118, -0.03, 0.03];
const RUNS: V = [0.17, -0.19, 0.09];
/// While he loads it he lifts it, so that he sees what his hands do.
const LOADS: V = [0.05, -0.085, 0.10];
const TO_GRIP: f32 = 0.27;
/// How far before its grip the left hand holds each gun.
const FORE_HAND: [f32; 4] = [0.225, 0.215, 0.165, 0.235];
/// Where the middle between his shoulders is taken to be from the camera, for what his hands do.
const OWN_CHEST: V = [0.0, 0.06, -0.03];
/// His shoulders beside the camera, left and right.
const SHOULDERS: [V; 2] = [[-0.16, 0.0, 0.06], [0.21, 0.03, -0.10]];
const ARM: f32 = 0.31;

/// Where the rifle is: its grip against the camera, the way it points and what is up for it, in the ways of the world.
#[derive(Clone, Copy, Debug)]
pub(super) struct Held {
    pub grip: V,
    pub dir: V,
    pub up: V,
}

/// All of it as solids about the camera, which stands in the middle of them.
pub(super) struct Arms<'a> {
    game: &'a Battle,
    pose: Pose,
    all: Vec<Solid>,
    /// Which of them may be met in each square of the picture.
    near: Vec<Vec<u16>>,
    flash: Option<V>,
    /// How full of matter the room about his gun is, with the frame and the place of that (figure/form.rs).
    held_at: Option<(Arc<Airs>, [V; 3], V)>,
    style: Style,
}

/// A place said to the right, up and ahead, in the frame `axes`.
fn place(axes: &[V; 3], p: V) -> V {
    add(add(mul(axes[0], p[0]), mul(axes[1], p[1])), mul(axes[2], p[2]))
}

fn tilted(axes: [V; 3], by: f32) -> [V; 3] {
    let (s, c) = by.sin_cos();
    [sub(mul(axes[0], c), mul(axes[1], s)), add(mul(axes[1], c), mul(axes[0], s)), axes[2]]
}

/// Where he holds his rifle. The way it points is that of his rounds unless he runs, loads or has his hands elsewhere.
fn held(f: &Fighter, w: &Worn, pose: &Pose) -> Held {
    // His trunk rolls with the camera, but his hands hold against it.
    let body = tilted(pose.axes(), pose.roll * 0.75);
    let (up, low, loads) = (soft(0.0, 1.0, w.up), soft(0.0, 1.0, w.low), soft(0.0, 1.0, w.loads));
    let aim = heading(f.yaw, f.pitch);
    let at = lerp(lerp(lerp(LOW, UP, up), RUNS, low), LOADS, loads);
    // While he runs it swings with his steps.
    let s = (f.legs.turn * std::f32::consts::TAU).sin() * f.legs.goes;
    let at = add(at, [0.012 * s, 0.006 * (2.0 * s * s - 1.0) * f.legs.goes, 0.0]);
    let dir = if low > 0.0 { unit(lerp(aim, place(&body, unit([-0.66, 0.30 + 0.05 * s, 0.62])), low)) } else { aim };
    // Loading he draws it in and lays it over.
    let dir = if loads > 0.0 { unit(lerp(dir, unit(add(dir, place(&body, [-0.30, 0.34, 0.0]))), loads)) } else { dir };
    let lies = 0.55 * loads + 0.25 * low - 0.05 * (1.0 - up);
    let axes = tilted(frame(dir, body[1]), -lies);
    // A shot drives it back, and before a wall there is no room for it.
    let back = 0.17 * w.near + 1.6 * w.recoil() + 0.05 * loads;
    Held { grip: add(place(&body, at), mul(dir, TO_GRIP - back)), dir, up: axes[1] }
}

const SLEEVE: V = [58.0, 62.0, 68.0];
const GLOVE: V = [50.0, 50.0, 52.0];

/// One arm from the elbow on, with its cuff and the back of its glove.
fn forearm(all: &mut Heap, shoulder: V, mut wrist: V, down: V, seed: u32) {
    let elbow = bend(shoulder, &mut wrist, ARM, ARM, down);
    let cloth = Paint { seed, ..paint(Kind::Cloth, SLEEVE) };
    let out = cross(unit(sub(wrist, elbow)), down);
    let near = lerp(elbow, wrist, 0.84);
    all.sleeve(elbow, near, 0.057, 0.040, out, 0.0, [1.0, 0.8], cloth);
    all.fine = true;
    all.sleeve(lerp(elbow, wrist, 0.80), lerp(elbow, wrist, 0.86), 0.0435, 0.0425, out, 0.2, [0.0; 2], Paint { c: mul(SLEEVE, 0.8), ..cloth });
    all.fine = false;
    all.limb(near, wrist, 0.034, 0.033, paint(Kind::Rubber, GLOVE));
}

/// The same in his own clothes, with `detailed`.
fn own_forearm(all: &mut Heap, mut shoulder: V, mut wrist: V, down: V, (sleeve, cuff, glove, strap): (Paint, Paint, Paint, Paint)) {
    // His shoulder is never seen: it comes forward as far as the hand needs it, so that the arm is as long as a man's and ends in the glove.
    let far = len(sub(wrist, shoulder));
    let most = (UPPER_ARM + FOREARM) * 0.975;
    if far > most {
        shoulder = lerp(shoulder, wrist, 1.0 - most / far);
    }
    let elbow = bend(shoulder, &mut wrist, UPPER_ARM, FOREARM, down);
    let long = len(sub(wrist, elbow)) / gloves::FOREARM * 1.10;
    let out = cross(unit(sub(wrist, elbow)), down);
    let y = unit(sub(wrist, elbow));
    let x = unit(sub(out, mul(y, dot(out, y))));
    let axes = [x, y, cross(x, y)];
    // The upper arm is left out: with his shoulder where it is assumed to be it would fill the left sixth of the picture.
    let made = gloves::sleeve();
    let airs = made.airs();
    let kinds = [Paint { kind: Kind::Woven, ..sleeve }, Paint { kind: Kind::Woven, ..cuff }, Paint { kind: Kind::Glove, ..glove }, Paint { kind: Kind::Pad, ..strap }];
    for (form, c) in made.forms.iter().zip(kinds) {
        all.made_as(elbow, axes, [1.0, long, 1.0], form, &airs, c);
        all.fine = true;
    }
    all.fine = false;
}

/// What is nearer than this to the glass is out of its focus: nothing finer is seen on it than on what is so far off.
const NEAR_FOCUS: f32 = 0.42;

/// How wide a point of the picture is at his hands.
const AT_HAND: f32 = 0.0009;

/// The right hand about the grip, the finger along the gun; the left one under the fore end or wherever it is just now.
fn hands(all: &mut Heap, at: &dyn Fn(f32, f32, f32) -> V, left: Option<f32>) {
    let glove = paint(Kind::Rubber, GLOVE);
    let worn = paint(Kind::Canvas, mul(GLOVE, 1.35));
    all.limb(at(0.012, -0.04, -0.062), at(0.014, -0.10, -0.078), 0.029, 0.028, glove);
    for k in 0..3 {
        let y = -0.055 - 0.021 * k as f32;
        all.limb(at(0.034, y, -0.055), at(0.029, y - 0.004, -0.006), 0.0115, 0.011, glove);
        all.limb(at(0.029, y - 0.004, -0.006), at(-0.016, y - 0.006, 0.0), 0.011, 0.010, glove);
    }
    all.limb(at(-0.008, -0.028, -0.066), at(-0.028, -0.018, -0.012), 0.013, 0.011, glove);
    all.limb(at(0.034, -0.036, -0.045), at(0.026, -0.014, 0.012), 0.012, 0.0105, glove);
    all.limb(at(0.026, -0.014, 0.012), at(0.025, -0.012, 0.052), 0.0105, 0.009, glove);
    if let Some(z) = left {
        all.limb(at(-0.024, -0.052, z - 0.05), at(-0.004, -0.053, z + 0.03), 0.027, 0.025, glove);
        all.limb(at(-0.036, -0.045, z - 0.035), at(-0.030, -0.040, z + 0.018), 0.016, 0.015, worn);
        for k in 0..4 {
            let z = z - 0.028 + 0.0225 * k as f32;
            all.limb(at(0.012, -0.047, z), at(0.034, -0.022, z + 0.004), 0.0115, 0.011, glove);
            all.limb(at(0.034, -0.022, z + 0.004), at(0.027, 0.016, z + 0.006), 0.0105, 0.009, glove);
        }
        all.limb(at(-0.033, -0.036, z - 0.034), at(-0.034, 0.002, z + 0.004), 0.0135, 0.012, glove);
        all.limb(at(-0.034, 0.002, z + 0.004), at(-0.029, 0.018, z + 0.032), 0.012, 0.010, glove);
    }
}

/// What nobody sees of a rifle from afar and everybody who looks along it: teeth of the rail, the lever, screws, the ears of its sights.
fn close_by(all: &mut Heap, at: &dyn Fn(f32, f32, f32) -> V, axes: [V; 3], gun: usize, bare: bool) {
    let (black, grey) = (paint(Kind::Metal, [30.0, 31.0, 33.0]), paint(Kind::Metal, [72.0, 73.0, 76.0]));
    all.fine = true;
    let end = [0.36, 0.17, 0.24, 0.17][gun % 4];
    let teeth = ((end + 0.05) / 0.021) as i32;
    for k in 0..teeth {
        all.cube(at(0.0, 0.0375, -0.05 + 0.021 * k as f32), [0.0105, 0.0035, 0.0062], axes, black);
    }
    // The lever at the back, and the hole at the right where the empty ones come out.
    all.cube(at(0.0, 0.026, -0.076), [0.021, 0.0045, 0.007], axes, grey);
    all.cube(at(0.0195, 0.008, 0.075), [0.0012, 0.011, 0.031], axes, paint(Kind::Metal, [104.0, 104.0, 104.0]));
    for (y, z) in [(-0.02, -0.03), (-0.018, 0.13), (0.012, -0.045)] {
        all.drum(at(-0.0205, y, z), at(0.0205, y, z), 0.0042, grey);
    }
    // The guard before the trigger.
    for (a, b) in [((-0.036, 0.0), (-0.064, 0.006)), ((-0.064, 0.006), (-0.064, 0.05)), ((-0.064, 0.05), (-0.032, 0.062))] {
        all.limb(at(0.0, a.0, a.1), at(0.0, b.0, b.1), 0.0042, 0.0042, black);
    }
    if bare {
        for x in [-0.0125, 0.0125] {
            all.cube(at(x, 0.053, -0.035), [0.0028, 0.013, 0.006], axes, black);
        }
        all.cube(at(0.0, 0.045, -0.035), [0.012, 0.006, 0.006], axes, black);
    }
    all.fine = false;
}

impl Worn {
    /// How far back the last shot still holds it, in metres.
    fn recoil(&self) -> f32 {
        self.back().clamp(0.0, 0.03)
    }
}

impl Battle {
    /// His arms and what they hold, before the camera on his chest. None: nothing is drawn of them, or he sees nothing.
    pub(super) fn arms_before<'a>(&'a self, pose: &Pose) -> Option<Arms<'a>> {
        self.arms_moved(pose, [0.0; 3])
    }

    /// The same, all of it set off by so much.
    fn arms_moved<'a>(&'a self, pose: &Pose, by: V) -> Option<Arms<'a>> {
        let f = self.player();
        // Also where no picture is painted: whoever is told what there is to be seen does not see through his own gun (2027-01-01: he did).
        if f.blind > 0 || f.is_kicking() {
            return None;
        }
        let w = self.worn_by(self.me);
        let mut all = Heap::default();
        let body = tilted(pose.axes(), pose.roll * 0.75);
        let shoulders = SHOULDERS.map(|p| place(&body, p));
        let down = [place(&body, [-0.55, -1.0, 0.1]), place(&body, [0.75, -1.0, -0.1])];
        let (mut flash, mut held_at) = (None, None);
        let clothes = persons::own_sleeve(self.seed, self.me);
        if self.air.is_some() || self.drives.is_some() || f.swims {
            return None;
        }
        if f.armed && f.vault.is_none() && self.config.detailed {
            held_at = self.own_hands(&mut all, pose, &body, &down, clothes);
            let mut calm = w;
            calm.loads = 0.0;
            let h = held(f, &calm, pose);
            flash = f.kit.flashes(f.flash_left).then(|| add(h.grip, mul(h.dir, people::MUZZLE[f.gun as usize % 4] + 0.05)));
        } else if f.armed && f.vault.is_none() {
            let h = held(f, &w, pose);
            let axes = frame(h.dir, h.up);
            let at = |x: f32, y: f32, z: f32| add(h.grip, place(&axes, [x, y, z]));
            let gun = f.gun as usize % 4;
            let odd = sandbox_world::rng::hash2(self.seed, self.me as i32, 5);
            people::rifle(&mut all, h.grip, h.dir, h.up, f.gun, f.scope, odd);
            let in_gun = |p: V| { let d = sub(p, h.grip); [0, 1, 2].map(|k| dot(axes[k], d)) };
            let middle = |s: &Solid| in_gun(lerp(s.ends[0].0, s.ends[1].0, 0.5));
            // So near the glass a whole stock would hide half of the world: a thin one, as it can be drawn out and in.
            all.all.retain(|s| middle(s)[2] > -0.085 || middle(s)[1] < -0.05 && middle(s)[2] > -0.1);
            all.drum(at(0.0, 0.0, -0.07), at(0.0, -0.004, -0.235), 0.0125, paint(Kind::Metal, [44.0, 45.0, 48.0]));
            let busy = soft(0.0, 1.0, w.loads);
            let holds = (busy == 0.0).then_some(FORE_HAND[gun]);
            fittings::fit(&mut all, h.grip, h.dir, h.up, f.gun, f.kit.parts, f.kit.lamp_on);
            close_by(&mut all, &at, axes, gun, !f.scope && f.kit.parts.0[super::kit::SIGHT] == 0);
            hands(&mut all, &at, holds);
            let mut left = at(-0.045, -0.088, FORE_HAND[gun] - 0.085);
            if busy > 0.0 {
                // At the magazine, down to the belt and up again with another, as others see him do it.
                let away = (f.reload_left as f32 * 0.16).sin().abs();
                let gone = if f.reload_left > 0 { soft(0.25, 1.0, away) } else { 0.0 };
                if gone > 0.0 {
                    // What he has in his hand is not in the gun.
                    all.all.retain(|s| { let m = middle(s); !(m[1] < -0.055 && (0.06..0.20).contains(&m[2]) && m[0].abs() < 0.008) });
                }
                let mag = add(at(-0.01, -0.13, 0.10), place(&body, [-0.10 * gone, -0.17 * gone, -0.08 * gone]));
                let to = lerp(at(-0.004, -0.053, FORE_HAND[gun]), mag, busy);
                left = lerp(left, add(to, place(&body, [-0.045, -0.045, -0.07])), busy);
                fist(&mut all, left, to);
                if gone > 0.0 {
                    let black = paint(Kind::Metal, [52.0, 53.0, 56.0]);
                    all.flat_limb(add(to, mul(axes[1], 0.015)), add(to, mul(axes[1], 0.135)), 0.028, 0.028, axes[2], 0.4, black);
                }
            }
            let right = at(0.03, -0.095, -0.115);
            forearm(&mut all, shoulders[0], left, down[0], 3);
            forearm(&mut all, shoulders[1], right, down[1], 4);
                        flash = f.kit.flashes(f.flash_left).then(|| at(0.0, 0.006, people::MUZZLE[gun] + 0.05));
        } else {
            // Empty hands go with his steps.
            let s = (f.legs.turn * std::f32::consts::TAU).sin() * f.legs.goes * (0.4 + 0.6 * f.legs.run);
            for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
                let hand = place(&body, [side * 0.21, -0.30 + 0.05 * f.legs.run * f.legs.goes, 0.33 + 0.10 * s * side]);
                let to = add(hand, place(&body, [-side * 0.02, 0.02, 0.07]));
                if self.config.detailed {
                    persons::shut_hand(&mut all, hand, to, clothes.2);
                    own_forearm(&mut all, shoulders[k], hand, down[k], clothes);
                    continue;
                }
                fist(&mut all, hand, to);
                forearm(&mut all, shoulders[k], hand, down[k], 3 + k as u32);
            }
        }
        // The butt at his shoulder is beside the glass and behind it: no camera sees that.
        all.all.retain(|s| dot(lerp(s.ends[0].0, s.ends[1].0, 0.5), body[2]) > 0.075);
        if by != [0.0; 3] {
            all.all.iter_mut().for_each(|s| s.shift(by));
            held_at = held_at.map(|(air, axes, grip)| (air, axes, add(grip, by)));
        }
        let near = squares(&all.all, pose);
        Some(Arms { game: self, pose: *pose, all: all.all, near, flash, held_at, style: Style::of(self.seed, self.config.strange) })
    }

    /// With `detailed`: the gun and both arms, doing what others see him do (figure/rig.rs). Gives the air about the gun.
    fn own_hands(&self, all: &mut Heap, pose: &Pose, body: &[V; 3], down: &[V; 2], clothes: (Paint, Paint, Paint, Paint)) -> Option<(Arc<Airs>, [V; 3], V)> {
        let mut f = self.player().clone();
        // What a hurt arm adds to a reload only slows it.
        f.reload_left = reloads::left_when_sound(&f, self.wounds_load(self.me));
        let w = self.worn_by(self.me);
        let mut calm = w;
        calm.loads = 0.0;
        let h = held(&f, &calm, pose);
        let holds = (add(h.grip, reloads::trembles(f.shaken.hold(), self.step as f32 * super::STEP_S)), h.dir, h.up);
        let chest = reloads::Frame { o: place(body, OWN_CHEST), a: *body };
        let lies = soft(0.0, 1.0, f.level() - 1.0);
        let done = rig::does(&f, holds, &chest, rig::fore_at(f.gun), lies, f.vault.is_none() && !f.is_kicking(), f.y - pose.at[1]);
        let (gun, hand, act, grenade) = done.map_or((holds, [rig::Hand::Fore(rig::fore_at(f.gun)), rig::Hand::Grip], None, None), |d| (d.gun, d.hand, d.act, d.grenade));
        let axes = frame(gun.1, gun.2);
        let at = |p: V| add(gun.0, place(&axes, p));
        let odd = sandbox_world::rng::hash2(self.seed, self.me as i32, 5);
        let since = f.fired_at.map(|at| self.step.saturating_sub(at) as u32).filter(|k| *k < rifles::THROWN_FOR);
        let cycle = rifles::Cycle { since, empty: act.is_some_and(|a| !a.in_gun), bolt: act.map_or(0.0, |a| a.bolt), handle: act.map_or(0.0, |a| a.handle), length: act.map_or_else(|| reloads::own_length(&f), |a| a.length) };
        rifles::rifle_before_him(all, gun.0, gun.1, gun.2, f.gun, f.kit.parts, f.scope, odd, AT_HAND, cycle);
        if cycle.empty {
            rifles::fit_without_magazine(all, gun.0, gun.1, gun.2, f.gun, f.kit.parts, f.kit.lamp_on, AT_HAND);
        } else {
            rifles::fit(all, gun.0, gun.1, gun.2, f.gun, f.kit.parts, f.kit.lamp_on, AT_HAND);
        }
        let fore = match hand[0] { rig::Hand::Fore(z) => Some(z), _ => None };
        let grips = matches!(hand[1], rig::Hand::Grip);
        persons::hands(&mut rifles::Bench { all: &mut *all, o: gun.0, axes, point: AT_HAND }, grips, fore, clothes.2, clothes.3);
        // All of it lies in one frame, and each part keeps the sky from the others.
        let mut airs = all.all.first().and_then(|s| s.air.clone()).map_or_else(Airs::default, |a| (*a).clone());
        airs.all.extend(grips.then(|| (gloves::at_the_grip().air.clone(), [0.0; 3])));
        airs.all.extend(fore.map(|z| (gloves::at_the_fore_end().air.clone(), [0.0, 0.0, z])));
        let airs = Arc::new(airs);
        all.all.iter_mut().filter(|s| s.air.is_some()).for_each(|s| s.air = Some(airs.clone()));
        for (k, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let wrist = match hand[k] {
                rig::Hand::Grip => at(rig::GRIP_WRIST),
                rig::Hand::Fore(z) => at(add(rig::FORE_WRIST, [0.0, 0.0, z])),
                rig::Hand::Free(palm, shut) => {
                    persons::free_hand(all, palm.at, palm.ahead, palm.back, -side, shut, clothes.2, AT_HAND);
                    palm.wrist()
                }
                rig::Hand::Loose(p) => p,
            };
            own_forearm(all, place(body, SHOULDERS[k]), wrist, down[k], clothes);
        }
        persons::in_his_hands(all, (act, grenade, &chest), &f, odd, AT_HAND);
        if let Some(a) = act.filter(|a| a.bag > 0.0) {
            persons::own_bag(all, self.seed, self.me, &chest, (a.bag, a.open), AT_HAND);
        }
        Some((airs, axes, gun.0))
    }

    /// How many milliseconds his arms and his gun take by themselves, for who measures it (examples/battle_gunsmith.rs). None: none are seen.
    pub fn his_arms_take(&self) -> Option<f32> {
        let pose = self.worn_camera()?;
        let (mut rgb, mut whose) = (vec![120u8; W * H * 3], vec![[0u16; H]; W]);
        let from = std::time::Instant::now();
        self.arms_before(&pose)?.paint(&mut rgb, &mut whose, true);
        Some(from.elapsed().as_secs_f32() * 1000.0)
    }

    /// His arms and his gun before a grey wall, set off by so many metres to his right, up and ahead: for who measures how still they stay while they move.
    pub fn his_arms_set_off(&self, by: V) -> Option<Vec<u8>> {
        let pose = self.worn_camera()?;
        let (mut rgb, mut whose) = (vec![120u8; W * H * 3], vec![[0u16; H]; W]);
        self.arms_moved(&pose, place(&pose.axes(), by))?.paint(&mut rgb, &mut whose, true);
        Some(rgb)
    }

    /// The muzzle before the camera and the way the rifle there points, in the world.
    #[cfg(test)]
    pub(super) fn muzzle_drawn(&self) -> Option<(V, V)> {
        let pose = self.worn_camera()?;
        let h = held(self.player(), &self.worn_by(self.me), &pose);
        let grip = add(pose.at, h.grip);
        Some((add(grip, mul(h.dir, people::MUZZLE[self.player().gun as usize % 4])), h.dir))
    }
}

/// A closed hand from the wrist on.
fn fist(all: &mut Heap, wrist: V, to: V) {
    let glove = paint(Kind::Rubber, GLOVE);
    all.limb(wrist, to, 0.031, 0.036, glove);
    let ahead = unit(sub(to, wrist));
    let aside = unit(cross(ahead, [0.0, 1.0, 0.0]));
    let over = cross(aside, ahead);
    for k in 0..4 {
        let from = add(to, add(mul(aside, 0.024 - 0.016 * k as f32), mul(over, 0.012)));
        all.limb(from, add(from, add(mul(ahead, 0.036), mul(over, -0.014))), 0.0115, 0.010, glove);
    }
}

/// From the middle of a square to its corner, wherever it lies in the picture (radians).
const HALF_SQUARE: f32 = 0.030;

/// Which solids may be met in each square of the picture: those of whose balls one comes near enough to the way through its middle.
fn squares(all: &[Solid], pose: &Pose) -> Vec<Vec<u16>> {
    let balls: Vec<Vec<(V, f32)>> = all.iter().map(|s| {
        let [(a, ra), (b, rb)] = s.ends;
        let (long, r) = (len(sub(b, a)), ra.max(rb));
        let n = (long / r.max(0.01)).ceil().min(12.0) as usize + 1;
        (0..n).map(|k| {
            let p = lerp(a, b, k as f32 / (n - 1).max(1) as f32);
            let far = len(p).max(1e-4);
            // Between two of them its skin is no farther out than this.
            let r = r.hypot(long / (n - 1).max(1) as f32 / 2.0) * 1.03;
            // By the cosine of how wide it is and half of a square beside it: 0 is a quarter of the way round.
            (mul(p, 1.0 / far), if r >= far { -2.0 } else { ((r / far).asin() + HALF_SQUARE).cos() })
        }).collect()
    }).collect();
    let formed = all.iter().any(|s| s.air.is_some());
    (0..ACROSS * (H / TILE)).into_par_iter().map(|k| {
        let (x, y) = ((k % ACROSS * TILE) as f32, (k / ACROSS * TILE) as f32);
        let t = TILE as f32;
        let mid = pose.way(x + t / 2.0, y + t / 2.0);
        let mut some: Vec<u16> = (0..all.len() as u16).filter(|i| balls[*i as usize].iter().any(|(d, least)| dot(*d, mid) > *least) && all[*i as usize].is_near([0.0; 3], mid, HALF_SQUARE * 1.05)).collect();
        if formed {
            // What begins nearer is asked first, so that what lies behind it need not be.
            let mut far: Vec<(f32, u16)> = some.iter().map(|i| (all[*i as usize].begins([0.0; 3], mid), *i)).collect();
            far.sort_by(|a, b| a.0.total_cmp(&b.0));
            some = far.into_iter().map(|f| f.1).collect();
        }
        some
    }).collect()
}

/// Cloth and leather have no edges but where they end: between two points of them there is nothing to be missed.
fn is_soft(kind: Kind) -> bool {
    matches!(kind, Kind::Woven | Kind::Glove)
}

/// What may stand before the sun of each place, by a net across its way.
struct Casts {
    right: V,
    up: V,
    from: [f32; 2],
    n: [usize; 2],
    cells: Vec<Vec<u16>>,
}

const NET: f32 = 0.014;

impl Casts {
    fn of(all: &[Solid], sun: V) -> Self {
        let [right, up, _] = frame(sun, if sun[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] });
        let large: Vec<(u16, [(f32, f32, f32); 2])> = all.iter().enumerate().filter(|(_, s)| s.thick() > 0.0045 && s.paint.kind != Kind::Glassy).map(|(i, s)| (i as u16, s.ends.map(|(p, r)| (dot(p, right), dot(p, up), r + NET)))).collect();
        let range = |k: usize| large.iter().flat_map(|(_, e)| e).map(|e| ([e.0, e.1][k], e.2)).fold((f32::INFINITY, f32::NEG_INFINITY), |s, (v, r)| (s.0.min(v - r), s.1.max(v + r)));
        let (a, b) = (range(0), range(1));
        let n = [a, b].map(|r| (((r.1 - r.0) / NET).max(0.0) as usize + 1).min(160));
        let mut cells = vec![Vec::new(); n[0] * n[1]];
        for (i, [p, q]) in &large {
            let wide = p.2.max(q.2);
            let reach = |v: f32, w: f32, from: f32, n: usize| (((v.min(w) - wide - from) / NET).max(0.0) as usize, (((v.max(w) + wide - from) / NET).max(0.0) as usize).min(n - 1));
            let ((x0, x1), (y0, y1)) = (reach(p.0, q.0, a.0, n[0]), reach(p.1, q.1, b.0, n[1]));
            let (dx, dy) = (q.0 - p.0, q.1 - p.1);
            for (x, y) in (y0..=y1).flat_map(|y| (x0..=x1).map(move |x| (x, y))) {
                let (u, v) = (a.0 + (x as f32 + 0.5) * NET - p.0, b.0 + (y as f32 + 0.5) * NET - p.1);
                let t = ((u * dx + v * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
                if (u - dx * t).hypot(v - dy * t) < wide {
                    cells[y * n[0] + x].push(*i);
                }
            }
        }
        Casts { right, up, from: [a.0, b.0], n, cells }
    }

    fn shade(&self, all: &[Solid], from: V, sun: V) -> bool {
        let at = [(dot(from, self.right) - self.from[0]) / NET, (dot(from, self.up) - self.from[1]) / NET];
        if at[0] < 0.0 || at[1] < 0.0 || at[0] as usize >= self.n[0] || at[1] as usize >= self.n[1] {
            return false;
        }
        self.cells[at[1] as usize * self.n[0] + at[0] as usize].iter().map(|i| &all[*i as usize]).any(|s| s.may_meet(from, sun) && !s.holds(from) && s.meets(from, sun).is_some())
    }
}

/// What of his hands lies so close to a place of his gun that it keeps the sky from it: 1 nothing.
fn touched(limbs: &[(V, V, f32, f32, f32)], at: V, n: V) -> f32 {
    const REACH: f32 = 0.011;
    let mut left = 1.0;
    for (a, u, by, r, more) in limbs {
        let v = sub(at, *a);
        let t = (dot(*u, v) * by).clamp(0.0, 1.0);
        let to = sub(mul(*u, t), v);
        let (square, most) = (dot(to, to), r + more * t + REACH);
        if square < most * most {
            let far = square.sqrt().max(1e-4);
            let gap = ((far - most + REACH) / REACH).clamp(0.0, 1.0);
            left *= 1.0 - 0.62 * (1.0 - gap).powi(2) * (0.25 + 0.75 * (dot(to, n) / far).max(0.0));
        }
    }
    left.max(0.25)
}

impl Arms<'_> {
    fn at_square(&self, x: f32, y: f32) -> &[u16] {
        &self.near[(y.clamp(0.0, H as f32 - 1.0) as usize / TILE) * ACROSS + x.clamp(0.0, W as f32 - 1.0) as usize / TILE]
    }

    /// Which squares of so many points they hide wholly, row by row: asked at every fourth point. Glass hides nothing.
    pub fn hides(&self, cell: usize) -> Vec<bool> {
        const EACH: usize = 4;
        let (wide, high) = (W / EACH + 1, H / EACH + 1);
        let met: Vec<bool> = (0..wide * high).into_par_iter().map(|k| {
            let (x, y) = ((k % wide * EACH) as f32, (k / wide * EACH) as f32);
            // A little inside of its square, so that the same solids are asked as for the square itself.
            let some = self.at_square(x.min(W as f32 - 0.5), y.min(H as f32 - 0.5));
            !some.is_empty() && self.first(some, self.pose.way(x.min(W as f32 - 0.5), y.min(H as f32 - 0.5))).is_some_and(|(i, _)| self.all[i as usize].paint.kind != Kind::Glassy)
        }).collect();
        let n = cell / EACH;
        (0..W / cell * (H / cell)).map(|k| { let (x, y) = (k % (W / cell) * n, k / (W / cell) * n); (0..=n).all(|b| (0..=n).all(|a| met[(y + b) * wide + x + a])) }).collect()
    }

    /// Whether they stand before a place of the picture.
    pub fn covers(&self, x: f32, y: f32) -> bool {
        let some = self.at_square(x, y);
        !some.is_empty() && self.first(some, self.pose.way(x, y)).is_some()
    }

    fn first(&self, some: &[u16], d: V) -> Option<(u16, Hit)> {
        self.first_from(some, [0.0; 3], d)
    }

    fn first_from(&self, some: &[u16], o: V, d: V) -> Option<(u16, Hit)> {
        let mut best: Option<(u16, Hit)> = None;
        for &i in some {
            let s = &self.all[i as usize];
            if s.may_meet(o, d) {
                if let Some(h) = s.meets_before(o, d, best.as_ref().map_or(f32::INFINITY, |b| b.1.t)) {
                    best = Some((i, h));
                }
            }
        }
        best
    }

    /// His hands and sleeves in this square: where each begins, which way it goes, one over the square of how long that is, and how thick it is at its ends.
    fn limbs(&self, some: &[u16]) -> Vec<(V, V, f32, f32, f32)> {
        some.iter().map(|i| &self.all[*i as usize]).filter(|s| s.air.is_none() && s.paint.kind != Kind::Lamp).map(|s| {
            let [(a, ra), (b, rb)] = s.ends;
            let u = sub(b, a);
            (a, u, 1.0 / dot(u, u).max(1e-9), ra, rb - ra)
        }).collect()
    }

    /// Into the picture as it comes through the lens, before the film has it. What was somebody's there is nobody's then.
    /// `kept`: the picture holds the light that comes onto the film and not paint (bodycam.rs).
    pub fn paint(&self, rgb: &mut [u8], whose: &mut [[u16; H]], kept: bool) {
        let game = self.game;
        let tone = Tone::new();
        // The light where he stands, and what comes back of his own lamp from whatever it shines on.
        let dark = game.config.dark.clamp(0.0, 1.0);
        let here = game.light_at(self.pose.at);
        let tint = [0.78, 0.92, 1.24].map(|v: f32| 1.0 + (v - 1.0) * dark);
        let back = game.lamp_of(game.me).map_or(0.0, |l| 0.42 / (1.0 + 0.30 * game.first_solid(l.at, l.way, 12.0)));
        // In a room as light as it is there by day. Under the sky at night a little more comes to him than the ground gives back.
        let about = if kept { super::falling_light::Falling::about(game, self.pose.at, self.style.sun, super::bodycam::is_overcast(game)).at_his_hands(self.pose.at).max(0.5) } else { 1.0 };
        let here = if dark > 0.0 && game.room_of(self.pose.at).is_none() { here * 1.7 } else { here };
        let fire = if self.flash.is_some() { 0.8 } else { 0.0 };
        let gain = super::view::View::tube_light(game).0;
        let shine = [0, 1, 2].map(|k| super::night_sights::made_lighter(here * tint[k] + (1.0 - here) * (back + fire * [1.0, 0.72, 0.42][k]), gain).min(1.2));
        let open = game.outdoors.sunny(game, &self.style, self.pose.at);
        // Of the many small ones a detailed gun is made of none throws a shadow that is missed.
        let least = if game.config.detailed { 0.026 } else { 0.018 };
        let detailed = game.config.detailed;
        // On a grey day the sky is one large lamp: what it throws has no edges, and is read off the matter about a place.
        let grey = detailed && super::bodycam::is_overcast(game);
        let casts = (detailed && open > 0.0 && !grey).then(|| Casts::of(&self.all, self.style.sun));
        let large: Vec<&Solid> = self.all.iter().filter(|s| !s.fine && s.thick() > least).collect();
        // Whether something of it stands before the sun there.
        let in_shade = |i: u16, h: &Hit, d: V| -> bool {
            let Some(casts) = &casts else { return false };
            let s = &self.all[i as usize];
            let bare = s.normal(h);
            dot(bare, self.style.sun) > 0.0 && casts.shade(&self.all, add(mul(d, h.t), mul(bare, if s.air.is_some() { 0.0007 } else { 0.006 })), self.style.sun)
        };
        let colour = |limbs: &[(V, V, f32, f32, f32)], i: u16, h: &Hit, d: V, known: Option<bool>| {
            let s = &self.all[i as usize];
            let at = mul(d, h.t);
            let bare = s.normal(h);
            // Dust lies on what is near the ground, and he carries this before his chest.
            let (c, n, gloss) = skin(s, h, if game.config.detailed { add(at, [0.0, 1.3, 0.0]) } else { at }, if game.config.detailed { h.t.max(NEAR_FOCUS) } else { h.t } / Lens::WORN.focal(), dot(bare, d).abs());
            let sun = self.style.sun;
            let faces = dot(bare, sun) > 0.0;
            let from = add(at, mul(bare, 0.006));
            let shaded = open > 0.0 && faces && if detailed { known.unwrap_or_else(|| in_shade(i, h, d)) } else { large.iter().any(|s| s.may_meet(from, sun) && !s.holds(from) && s.meets(from, sun).is_some()) };
            // What looks down before his chest gets little of the sky.
            let shut = 0.78 + 0.22 * bare[1];
            // His gun and his hands keep it from each other.
            let shut = match &self.held_at {
                Some((air, axes, grip)) if s.air.as_ref().is_none_or(|own| !Arc::ptr_eq(own, air)) => { let (p, n) = (sub(at, *grip), bare); let own = |v: V| [dot(axes[0], v), dot(axes[1], v), dot(axes[2], v)]; shut * (0.25 + 0.75 * air.at(own(p), own(n)).0) }
                Some(_) => shut * touched(limbs, at, bare),
                None => shut,
            };
            let soft = if grey && open > 0.0 && faces {
                let own = s.air.as_ref().map_or(1.0, |a| a.towards(s.within(at), s.within_way(sun)));
                let held = self.held_at.as_ref().filter(|(air, ..)| s.air.as_ref().is_none_or(|own| !Arc::ptr_eq(own, air))).map_or(1.0, |(air, axes, grip)| { let own = |v: V| [dot(axes[0], v), dot(axes[1], v), dot(axes[2], v)]; air.towards(own(sub(at, *grip)), own(sun)) });
                own * held
            } else {
                1.0
            };
            let c = lights(&self.style, s.paint.kind, c, n, gloss, if shaded { 0.0 } else { open * soft }, shut, mul(d, -1.0));
            // So near the glass what is dark is not as black as from afar.
            [0, 1, 2].map(|k| (c[k] * 1.35 + 9.0) * shine[k])
        };
        // One looks through the glass of a sight from behind: its coat lies over what is there. Gives how much of the point is filled.
        let sees = |some: &[u16], limbs: &[(V, V, f32, f32, f32)], first: (u16, Hit), d: V, known: Option<bool>| -> (V, f32) {
            let (mut c, mut left, mut next) = ([0.0; 3], 1.0f32, Some(first));
            for k in 0..6 {
                let Some((i, h)) = next else { break };
                let own = colour(limbs, i, &h, d, known.filter(|_| k == 0));
                let s = &self.all[i as usize];
                if s.paint.kind != Kind::Glassy {
                    (c, left) = (add(c, mul(own, left)), 0.0);
                    break;
                }
                let much = 0.13 + 0.5 * (1.0 - dot(s.normal(&h), d).abs()).powi(3);
                (c, left) = (add(c, mul(own, left * much)), left * (1.0 - much));
                let from = h.t + 1e-4;
                next = self.first_from(some, mul(d, from), d).map(|(i, h)| (i, h.after(from)));
            }
            (mul(c, 1.0 / (1.0 - left).max(1e-3)), 1.0 - left)
        };
        rgb.par_chunks_mut(W * 3 * TILE).enumerate().for_each(|(band, rows)| {
            let t = took::now();
            for across in 0..ACROSS {
                let some = &self.near[band * ACROSS + across];
                if some.is_empty() {
                    continue;
                }
                // Between the corners of a square the ways bend so little that they may be mixed.
                let (left, top) = ((across * TILE) as f32, (band * TILE) as f32);
                let t = TILE as f32;
                let corner = [(0.0, 0.0), (t, 0.0), (0.0, t), (t, t)].map(|(a, b)| self.pose.way(left + a, top + b));
                let way = |x: f32, y: f32| { let (u, v) = (x / t, y / t); unit(lerp(lerp(corner[0], corner[1], u), lerp(corner[2], corner[3], u), v)) };
                // One line of sight for every point and one row more; where neighbours meet something else four go through it.
                let mut met: Vec<Option<(u16, Hit)>> = Vec::with_capacity((TILE + 1) * (TILE + 1));
                const ROW: usize = TILE + 1;
                let limbs = if self.held_at.is_some() { self.limbs(some) } else { Vec::new() };
                let middle = |k: usize| way((k % ROW) as f32 + 0.5, (k / ROW) as f32 + 0.5);
                // In detail every second point is asked first. Where the four about one lie on the same even skin it does too, and has the mean of what they show.
                // Of cloth and leather, which are even, so has every second of those that lie aslant between four: 2 such a one, 1 one of the others.
                let mut between = [0u8; ROW * ROW];
                if detailed {
                    met.extend((0..ROW * ROW).map(|k| if k % ROW % 2 == 0 && k / ROW % 2 == 0 { self.first(some, middle(k)) } else { None }));
                    let looks_out = |m: &Option<(u16, Hit)>| m.as_ref().map_or([0.0; 3], |(i, h)| self.all[*i as usize].normal(h));
                    let place = |k: usize, m: &Option<(u16, Hit)>| m.as_ref().map_or([0.0; 3], |(_, h)| mul(middle(k), h.t));
                    let mut ways: Vec<V> = met.iter().map(looks_out).collect();
                    let mut at: Vec<V> = met.iter().enumerate().map(|(k, m)| place(k, m)).collect();
                    for (odd, kind) in [(1, 2u8), (0, 1)] {
                        for k in (1..ROW * ROW).filter(|k| if odd == 1 { k % ROW % 2 == 1 && k / ROW % 2 == 1 } else { k % 2 == 1 }) {
                            let (x, y) = (k % ROW, k / ROW);
                            if (1..TILE - 1).contains(&x) && (1..TILE - 1).contains(&y) {
                                let about = if odd == 1 { [k - ROW - 1, k - ROW + 1, k + ROW - 1, k + ROW + 1] } else { [k - 1, k + 1, k - ROW, k + ROW] };
                                if let [Some(a), Some(b), Some(c), Some(d)] = about.map(|j| met[j].as_ref()) {
                                    let soft = is_soft(self.all[a.0 as usize].paint.kind);
                                    let (turns, steps) = if soft { (0.91, 0.0015) } else { (0.97, 0.0004) };
                                    let first = about[0];
                                    let even = (soft || odd == 0) && a.0 == b.0 && a.0 == c.0 && a.0 == d.0 && about[1..].iter().all(|j| dot(ways[*j], ways[first]) > turns && dot(ways[first], sub(at[*j], at[first])).abs() < steps);
                                    if even && self.all[a.0 as usize].paint.kind != Kind::Glassy {
                                        (between[k], met[k], ways[k], at[k]) = (kind, met[first], ways[first], at[first]);
                                        continue;
                                    }
                                }
                            }
                            met[k] = self.first(some, middle(k));
                            (ways[k], at[k]) = (looks_out(&met[k]), place(k, &met[k]));
                        }
                    }
                } else {
                    met.extend((0..ROW * ROW).map(|k| self.first(some, middle(k))));
                }
                let who = |x: usize, y: usize| met[y * (TILE + 1) + x].as_ref().map(|m| m.0);
                // Where that was met which one between others has for its own.
                let near_to = |k: usize| { let mut k = k; while between[k] > 0 { k -= if between[k] == 2 { ROW + 1 } else { 1 }; } k };
                // On a gun one skin has edges of its own: where it turns or steps back between two points.
                let looks: Vec<(V, V)> = if detailed { met.iter().enumerate().map(|(k, m)| m.as_ref().map_or(([0.0; 3], [0.0; 3]), |(i, h)| { let s = &self.all[*i as usize]; if s.air.is_some() { (s.normal(h), mul(middle(near_to(k)), h.t)) } else { ([0.0; 3], [0.0; 3]) } })).collect() } else { Vec::new() };
                let mut shade: Vec<bool> = if casts.is_some() { met.iter().enumerate().map(|(k, m)| between[k] == 0 && m.as_ref().is_some_and(|(i, h)| in_shade(*i, h, middle(k)))).collect() } else { Vec::new() };
                if casts.is_some() {
                    (0..ROW * ROW).filter(|k| between[*k] > 0).for_each(|k| shade[k] = shade[near_to(k)]);
                }
                let mut shown = [None::<(V, f32)>; ROW * ROW];
                let turns = |x: usize, y: usize, u: usize, v: usize| { let (i, k) = (y * (TILE + 1) + x, v * (TILE + 1) + u); let (a, b) = (&looks[i], &looks[k]); !shade.is_empty() && shade[i] != shade[k] || a.1 != [0.0; 3] && b.1 != [0.0; 3] && { let (least, steps) = if met[i].as_ref().is_some_and(|m| is_soft(self.all[m.0 as usize].paint.kind)) { (0.70, 0.0025) } else { (0.91, 0.0004) }; dot(a.0, b.0) < least || dot(a.0, sub(b.1, a.1)).abs() > steps } };
                // Those between others come after them.
                for k in [0u8, 2, 1].into_iter().flat_map(|kind| (0..ROW * ROW).filter(move |k| between[*k] == kind)) {
                    let (x, y) = (k % ROW, k / ROW);
                    if x == TILE || y == TILE {
                        continue;
                    }
                    let own = who(x, y);
                    let edge = own != who(x + 1, y) || own != who(x, y + 1) || x > 0 && own != who(x - 1, y) || y > 0 && own != who(x, y - 1);
                    let outer = edge;
                    let edge = edge || detailed && own.is_some() && (turns(x, y, x + 1, y) || turns(x, y, x, y + 1) || x > 0 && turns(x, y, x - 1, y) || y > 0 && turns(x, y, x, y - 1));
                    if own.is_none() && !edge {
                        continue;
                    }
                    let i = (y * W + across * TILE + x) * 3;
                    let (mut sum, mut fills) = ([0.0f32; 3], 0.0f32);
                    if edge {
                        // Where the sun falls alike on all about it, it does so within it.
                        let here = (!shade.is_empty()).then(|| { let k = y * (TILE + 1) + x; [k, k + 1, k + TILE + 1].map(|k| met[k].as_ref().map(|_| shade[k])) }).and_then(|s| { let one = s.iter().flatten().next().copied()?; s.iter().flatten().all(|v| *v == one).then_some(one) });
                        let mut painted: [Option<(u16, V, V, f32)>; 8] = [None; 8];
                        // Within one skin two more beside that through its middle are enough.
                        const EIGHT: [(f32, f32, f32); 8] = [(0.0625, 0.4375, 0.125), (0.1875, 0.8125, 0.125), (0.3125, 0.1875, 0.125), (0.4375, 0.5625, 0.125), (0.5625, 0.9375, 0.125), (0.6875, 0.3125, 0.125), (0.8125, 0.6875, 0.125), (0.9375, 0.0625, 0.125)];
                        let places: &[(f32, f32, f32)] = if outer && detailed { &EIGHT } else if outer { &[(0.125, 0.375, 0.25), (0.625, 0.125, 0.25), (0.375, 0.875, 0.25), (0.875, 0.625, 0.25)] } else { &[(0.5, 0.5, 0.34), (0.17, 0.83, 0.33), (0.83, 0.17, 0.33)] };
                        let own_hit = met[y * ROW + x];
                        for (k, (a, b, much)) in places.iter().enumerate() {
                            let d = way(x as f32 + a, y as f32 + b);
                            let Some(m) = (if k == 0 && !outer { own_hit } else { self.first(some, d) }) else { continue };
                            // What looks the same way on the same skin is painted once.
                            let n = if detailed { self.all[m.0 as usize].normal(&m.1) } else { [0.0; 3] };
                            let (c, part) = match painted[..k].iter().flatten().find(|p| detailed && here.is_some() && p.0 == m.0 && dot(p.1, n) > 0.985) {
                                Some(p) => (p.2, p.3),
                                None => sees(some, &limbs, m, d, here),
                            };
                            painted[k] = Some((m.0, n, c, part));
                            (sum, fills) = (add(sum, mul(if detailed { c.map(|v| v.min(255.0)) } else { c }, part * 4.0 * much)), fills + much * part);
                        }
                    } else if let Some((i, h)) = &met[k] {
                        let about = match between[k] { 1 => [shown[k - 1], shown[k + 1], shown[k - ROW], shown[k + ROW]], 2 => [shown[k - ROW - 1], shown[k - ROW + 1], shown[k + ROW - 1], shown[k + ROW + 1]], _ => [None; 4] };
                        let (c, part) = if let [Some(a), Some(b), Some(c), Some(d)] = about {
                            (mul(add(add(a.0, b.0), add(c.0, d.0)), 0.25), 1.0)
                        } else {
                            let of_own = if between[k] > 0 { self.first(some, middle(k)) } else { None };
                            sees(some, &limbs, of_own.unwrap_or((*i, *h)), middle(k), shade.get(k).copied())
                        };
                        if part == 1.0 {
                            shown[k] = Some((c, part));
                        }
                        (sum, fills) = (mul(c, 4.0 * part), part);
                    }
                    if fills > 0.0 {
                        let c = tone.of(mul(sum, 0.25 / fills).map(|v| v.clamp(0.0, 255.0) as u8));
                        let c = if kept { c.map(|v| super::bodycam::kept(f32::from(v) * about) as u8) } else { c };
                        (0..3).for_each(|k| rows[i + k] = (f32::from(rows[i + k]) * (1.0 - fills) + f32::from(c[k]) * fills) as u8);
                    }
                }
            }
            took::add(15, t);
        });
        whose.par_iter_mut().enumerate().for_each(|(x, line)| line.iter_mut().enumerate().filter(|(_, who)| **who > 0).for_each(|(y, who)| {
            if self.covers(x as f32 + 0.5, y as f32 + 0.5) {
                *who = 0;
            }
        }));
        self.fires(rgb);
    }

    /// The fire before his own muzzle.
    fn fires(&self, rgb: &mut [u8]) {
        let Some((x, y)) = self.flash.and_then(|p| self.pose.falls_on(p)) else { return };
        let spin = self.game.step as f32 * 1.7;
        let size = 58.0f32;
        for row in (y - 2.0 * size).max(0.0) as usize..((y + 2.0 * size).max(0.0) as usize).min(H) {
            for column in (x - 2.0 * size).max(0.0) as usize..((x + 2.0 * size).max(0.0) as usize).min(W) {
                let (u, v) = ((column as f32 + 0.5 - x) / size, (row as f32 + 0.5 - y) / size);
                let r = u.hypot(v);
                let ray = (v.atan2(u) * 2.5 + spin).cos().abs().powi(5);
                let core = (1.0 - r / (0.30 + 0.62 * ray)).clamp(0.0, 1.0);
                let part = (core * 2.4).min(1.0).max((1.0 - r / 1.9).clamp(0.0, 1.0).powi(2) * 0.55);
                super::lamplight::over(&mut rgb[(row * W + column) * 3..][..3], lerp([255.0, 176.0, 84.0], [255.0, 248.0, 214.0], (core * 2.0).min(1.0)), part);
            }
        }
    }
}
