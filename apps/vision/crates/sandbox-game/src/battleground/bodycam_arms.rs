//! His arms and his rifle before the camera on his chest (bodycam.rs): two forearms out of the lower corners, gloves, and between them the rifle as others
//! see it in his hands (figure/), with everything that is fixed to it. It is not nailed to the picture. It points where his rounds go, to the last bit, and
//! the camera comes after it; so it wanders over the picture while he turns, and that is how one sees where he aims.
//!
//! Where hands and rifle are is assumed: low before the chest, a hand's breadth higher and nearer the middle at the shoulder, across the chest while he runs.
//! He could not hold it so and see his sights as the lens does; what is seen is what matters here.

use rayon::prelude::*;

use super::bodycam::{Lens, Pose, Worn, H, V, W};
use super::figure::fittings;
use super::figure::people::{self, bend};
use super::figure::{persons, rifles};
use super::figure::solid::{add, cross, dot, frame, len, lerp, lights, mul, paint, skin, sub, unit, Heap, Hit, Kind, Paint, Solid};
use super::look::Style;
use super::moves::soft;
use super::outdoors::Tone;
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
fn own_forearm(all: &mut Heap, shoulder: V, mut wrist: V, down: V, (sleeve, cuff, glove, _): (Paint, Paint, Paint, Paint)) {
    let elbow = bend(shoulder, &mut wrist, ARM, ARM, down);
    let out = cross(unit(sub(wrist, elbow)), down);
    all.sleeve(elbow, lerp(elbow, wrist, 0.55), 0.0580, 0.0500, out, 0.0, [1.0, 0.0], sleeve);
    all.sleeve(lerp(elbow, wrist, 0.53), lerp(elbow, wrist, 0.86), 0.0495, 0.0415, out, 0.33, [0.0, 1.0], sleeve);
    all.fine = true;
    all.sleeve(lerp(elbow, wrist, 0.82), lerp(elbow, wrist, 0.885), 0.0440, 0.0430, out, 0.50, [0.0; 2], cuff);
    all.sleeve(lerp(elbow, wrist, 0.875), lerp(elbow, wrist, 0.945), 0.0375, 0.0365, out, 0.0, [0.0; 2], Paint { c: mul(glove.c, 0.8), ..glove });
    all.fine = false;
    all.limb(lerp(elbow, wrist, 0.86), wrist, 0.0330, 0.0300, glove);
}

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
        let f = self.player();
        if self.signs_only || f.blind > 0 || f.is_kicking() {
            return None;
        }
        let w = self.worn_by(self.me);
        let mut all = Heap::default();
        let body = tilted(pose.axes(), pose.roll * 0.75);
        let shoulders = SHOULDERS.map(|p| place(&body, p));
        let down = [place(&body, [-0.55, -1.0, 0.1]), place(&body, [0.75, -1.0, -0.1])];
        let mut flash = None;
        let clothes = persons::own_sleeve(self.seed, self.me);
        if self.air.is_some() || self.drives.is_some() || f.swims {
            return None;
        }
        if f.armed && f.vault.is_none() {
            let h = held(f, &w, pose);
            let axes = frame(h.dir, h.up);
            let at = |x: f32, y: f32, z: f32| add(h.grip, place(&axes, [x, y, z]));
            let gun = f.gun as usize % 4;
            let odd = sandbox_world::rng::hash2(self.seed, self.me as i32, 5);
            let detailed = self.config.detailed;
            let away = if f.reload_left > 0 { soft(0.25, 1.0, (f.reload_left as f32 * 0.16).sin().abs()) } else { 0.0 };
            let since = f.fired_at.map(|at| self.step.saturating_sub(at) as u32).filter(|k| *k < rifles::THROWN_FOR);
            if detailed {
                rifles::rifle(&mut all, h.grip, h.dir, h.up, f.gun, f.kit.parts, f.scope, odd, AT_HAND, rifles::Cycle { since, empty: away > 0.0 }, false);
            } else {
                people::rifle(&mut all, h.grip, h.dir, h.up, f.gun, f.scope, odd);
            }
            let in_gun = |p: V| { let d = sub(p, h.grip); [0, 1, 2].map(|k| dot(axes[k], d)) };
            let middle = |s: &Solid| in_gun(lerp(s.ends[0].0, s.ends[1].0, 0.5));
            // So near the glass a whole stock would hide half of the world: a thin one, as it can be drawn out and in.
            all.all.retain(|s| middle(s)[2] > -0.085 || middle(s)[1] < -0.05 && middle(s)[2] > -0.1);
            all.drum(at(0.0, 0.0, -0.07), at(0.0, -0.004, -0.235), 0.0125, if detailed { rifles::steel([44.0, 45.0, 48.0], 3) } else { paint(Kind::Metal, [44.0, 45.0, 48.0]) });
            let busy = soft(0.0, 1.0, w.loads);
            let holds = (busy == 0.0).then_some(FORE_HAND[gun]);
            if detailed {
                rifles::fit(&mut all, h.grip, h.dir, h.up, f.gun, f.kit.parts, f.kit.lamp_on, AT_HAND);
                persons::hands(&mut rifles::Bench { all: &mut all, o: h.grip, axes, point: AT_HAND }, holds, clothes.2, clothes.3);
            } else {
                fittings::fit(&mut all, h.grip, h.dir, h.up, f.gun, f.kit.parts, f.kit.lamp_on);
                close_by(&mut all, &at, axes, gun, !f.scope && f.kit.parts.0[super::kit::SIGHT] == 0);
                hands(&mut all, &at, holds);
            }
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
                if detailed { persons::shut_hand(&mut all, left, to, clothes.2) } else { fist(&mut all, left, to) }
                if gone > 0.0 && detailed {
                    rifles::loose_magazine(&mut all, add(to, mul(axes[1], 0.135)), mul(axes[1], -1.0), axes[2], f.gun, odd, false, AT_HAND);
                } else if gone > 0.0 {
                    let black = paint(Kind::Metal, [52.0, 53.0, 56.0]);
                    all.flat_limb(add(to, mul(axes[1], 0.015)), add(to, mul(axes[1], 0.135)), 0.028, 0.028, axes[2], 0.4, black);
                }
            }
            let right = at(0.03, -0.095, -0.115);
            if detailed {
                own_forearm(&mut all, shoulders[0], left, down[0], clothes);
                own_forearm(&mut all, shoulders[1], right, down[1], clothes);
            } else {
                forearm(&mut all, shoulders[0], left, down[0], 3);
                forearm(&mut all, shoulders[1], right, down[1], 4);
            }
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
        let near = squares(&all.all, pose);
        Some(Arms { game: self, pose: *pose, all: all.all, near, flash, style: Style::of(self.seed, self.config.strange) })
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
    (0..ACROSS * (H / TILE)).into_par_iter().map(|k| {
        let (x, y) = ((k % ACROSS * TILE) as f32, (k / ACROSS * TILE) as f32);
        let t = TILE as f32;
        let mid = pose.way(x + t / 2.0, y + t / 2.0);
        (0..all.len() as u16).filter(|i| balls[*i as usize].iter().any(|(d, least)| dot(*d, mid) > *least)).collect()
    }).collect()
}

impl Arms<'_> {
    fn at_square(&self, x: f32, y: f32) -> &[u16] {
        &self.near[(y.clamp(0.0, H as f32 - 1.0) as usize / TILE) * ACROSS + x.clamp(0.0, W as f32 - 1.0) as usize / TILE]
    }

    /// Whether they stand before a place of the picture.
    pub fn covers(&self, x: f32, y: f32) -> bool {
        let some = self.at_square(x, y);
        !some.is_empty() && self.first(some, self.pose.way(x, y)).is_some()
    }

    fn first(&self, some: &[u16], d: V) -> Option<(u16, Hit)> {
        let mut best: Option<(u16, Hit)> = None;
        for &i in some {
            let s = &self.all[i as usize];
            if s.may_meet([0.0; 3], d) {
                if let Some(h) = s.meets([0.0; 3], d) {
                    if best.as_ref().is_none_or(|b| h.t < b.1.t) {
                        best = Some((i, h));
                    }
                }
            }
        }
        best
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
        let large: Vec<&Solid> = self.all.iter().filter(|s| !s.fine && s.thick() > least).collect();
        let colour = |i: u16, h: &Hit, d: V| {
            let s = &self.all[i as usize];
            let at = mul(d, h.t);
            let bare = s.normal(h);
            // Dust lies on what is near the ground, and he carries this before his chest.
            let (c, n, gloss) = skin(s, h, if game.config.detailed { add(at, [0.0, 1.3, 0.0]) } else { at }, h.t / Lens::WORN.focal(), dot(bare, d).abs());
            let sun = self.style.sun;
            let faces = dot(bare, sun) > 0.0;
            let from = add(at, mul(bare, 0.006));
            let shaded = open > 0.0 && faces && large.iter().any(|s| s.may_meet(from, sun) && !s.holds(from) && s.meets(from, sun).is_some());
            // What looks down before his chest gets little of the sky.
            let shut = 0.78 + 0.22 * bare[1];
            let c = lights(&self.style, s.paint.kind, c, n, gloss, if shaded { 0.0 } else { open }, shut, mul(d, -1.0));
            // So near the glass what is dark is not as black as from afar.
            [0, 1, 2].map(|k| (c[k] * 1.35 + 9.0) * shine[k])
        };
        rgb.par_chunks_mut(W * 3 * TILE).enumerate().for_each(|(band, rows)| {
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
                for k in 0..(TILE + 1) * (TILE + 1) {
                    met.push(self.first(some, way((k % (TILE + 1)) as f32 + 0.5, (k / (TILE + 1)) as f32 + 0.5)));
                }
                let who = |x: usize, y: usize| met[y * (TILE + 1) + x].as_ref().map(|m| m.0);
                for (y, x) in (0..TILE).flat_map(|y| (0..TILE).map(move |x| (y, x))) {
                    let own = who(x, y);
                    let edge = own != who(x + 1, y) || own != who(x, y + 1) || x > 0 && own != who(x - 1, y) || y > 0 && own != who(x, y - 1);
                    if own.is_none() && !edge {
                        continue;
                    }
                    let i = (y * W + across * TILE + x) * 3;
                    let (mut sum, mut fills) = ([0.0f32; 3], 0.0f32);
                    if edge {
                        for (a, b) in [(0.125, 0.375), (0.625, 0.125), (0.375, 0.875), (0.875, 0.625)] {
                            let d = way(x as f32 + a, y as f32 + b);
                            if let Some((i, h)) = self.first(some, d) {
                                (sum, fills) = (add(sum, colour(i, &h, d)), fills + 0.25);
                            }
                        }
                    } else if let Some((i, h)) = &met[y * (TILE + 1) + x] {
                        (sum, fills) = (mul(colour(*i, h, way(x as f32 + 0.5, y as f32 + 0.5)), 4.0), 1.0);
                    }
                    if fills > 0.0 {
                        let c = tone.of(mul(sum, 0.25 / fills).map(|v| v.clamp(0.0, 255.0) as u8));
                        let c = if kept { c.map(|v| super::bodycam::kept(f32::from(v) * about) as u8) } else { c };
                        (0..3).for_each(|k| rows[i + k] = (f32::from(rows[i + k]) * (1.0 - fills) + f32::from(c[k]) * fills) as u8);
                    }
                }
            }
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
