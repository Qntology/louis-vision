//! The first person as a camera worn on the chest films it: from lower than the eye and late after every turn, rolling with the steps, through a wide lens
//! that bends whatever is straight, pale and dark, with the rifle free before it. There is no cross: he aims where his rifle points.
//!
//! Measured, on public footage of such cameras by eye and by numbers (nothing of it is kept here): how wide the lens is (124 degrees across, 76 high, 141
//! from corner to corner), how pale the colours are, how the light is spread in a yard, a street, a house and a dark house, and how far it rolls. Everything
//! else is assumed: where on the chest it sits, how late it follows, how it swings, how far a shot throws it.
//!
//! **What the rules see of it: nothing.** Yaw and pitch of the player stay the way his rounds go; the camera comes after them. So whoever is played by
//! rules made for the other picture shoots no better and no worse, and with `body_camera` off not one point of a picture is another.
//!
//! The island is painted in upright lines, as a pinhole sees it (view.rs), and a pinhole cannot be this wide. So it is painted twice, once wide and once
//! narrow for the sharp middle, and the lens gathers its points from both. The arms and the rifle are met by the very lines of sight of the lens
//! (bodycam_arms.rs).

use std::sync::OnceLock;

use rayon::prelude::*;

use super::took;
use super::moves::soft;
use super::falling_light::Falling;
use super::look::Style;
use super::outdoors::Tone;
use super::view::{View, FRAME_H, FRAME_W};
use super::world::{turn_between, Battle, Fighter, EYE};
use super::{STEPS_PER_S, STEP_S};
use crate::render::GameFrame;

pub(super) const W: usize = FRAME_W as usize;
pub(super) const H: usize = FRAME_H as usize;
pub(super) type V = [f32; 3];

fn unit(v: V) -> V {
    let l = v.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
    v.map(|v| v / l)
}

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn rounded(t: f32) -> f32 {
    soft(0.0, 1.0, t)
}

// ---- The lens. ----

/// The glass of the camera: how far from the middle of the view a ray lies that falls so far from the middle of the picture. With `s` that distance in halves
/// of the picture's width the angle is `a s + b s^3`. A ray is said as how far to the right, up and ahead of a camera that is held level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lens {
    a: f32,
    b: f32,
}

/// Farther round than this nothing falls through the glass; the corners of the picture see 1.19.
pub(super) const FARTHEST: f32 = 1.35;
const HALF: f32 = W as f32 / 2.0;
pub(super) const MIDDLE: (f32, f32) = (W as f32 / 2.0, H as f32 / 2.0);

impl Lens {
    /// 124 degrees across and 76 high, as measured; from corner to corner that makes 136 and not the 141 of the real ones, and there it is black.
    pub const WORN: Lens = Lens { a: 1.22334, b: -0.14125 };

    /// Points to a radian in the middle of the picture.
    pub fn focal(&self) -> f32 {
        HALF / self.a
    }

    fn angle(&self, s: f32) -> f32 {
        s * (self.a + self.b * s * s)
    }

    fn from_middle(&self, angle: f32) -> f32 {
        let mut s = angle / self.a;
        for _ in 0..4 {
            s -= (self.angle(s) - angle) / (self.a + 3.0 * self.b * s * s).max(0.1);
        }
        s
    }

    /// The ray that falls on a place of the picture, one long. `roll`: how far the camera is tilted to its right.
    pub fn pixel_to_ray(&self, x: f32, y: f32, roll: f32) -> V {
        let (dx, dy) = ((x - MIDDLE.0) / HALF, (MIDDLE.1 - y) / HALF);
        let s = dx.hypot(dy);
        let (sin, cos) = self.angle(s).sin_cos();
        let by = if s > 1e-6 { sin / s } else { self.a };
        let (rs, rc) = roll.sin_cos();
        [(dx * rc + dy * rs) * by, (dy * rc - dx * rs) * by, cos]
    }

    /// Where such a ray falls. None: not on the picture.
    pub fn ray_to_pixel(&self, ray: V, roll: f32) -> Option<(f32, f32)> {
        let (x, y) = self.falls_on(ray, roll)?;
        ((0.0..W as f32).contains(&x) && (0.0..H as f32).contains(&y)).then_some((x, y))
    }

    /// The same, also when that is beside the picture.
    pub(super) fn falls_on(&self, ray: V, roll: f32) -> Option<(f32, f32)> {
        let [x, y, z] = unit(ray);
        let (rs, rc) = roll.sin_cos();
        let (x, y) = (x * rc - y * rs, y * rc + x * rs);
        let aside = x.hypot(y);
        let angle = aside.atan2(z);
        if angle > FARTHEST {
            return None;
        }
        let by = if aside > 1e-6 { self.from_middle(angle) / aside } else { 1.0 / self.a };
        Some((MIDDLE.0 + x * by * HALF, MIDDLE.1 - y * by * HALF))
    }

    /// The same of any ray: what lies farther round than the glass can see falls far beside the picture, to the side where it is.
    pub(super) fn falls_beside(&self, ray: V, roll: f32) -> (f32, f32) {
        let (rs, rc) = roll.sin_cos();
        let (x, y) = (ray[0] * rc - ray[1] * rs, ray[1] * rc + ray[0] * rs);
        let aside = x.hypot(y);
        let s = self.from_middle(aside.atan2(ray[2]).min(FARTHEST));
        let by = if aside > 1e-9 { s / aside } else { 0.0 };
        (MIDDLE.0 + x * by * HALF, MIDDLE.1 - y * by * HALF)
    }

    /// Points to a radian so far from the middle of the view, of outwards and round the middle.
    pub(super) fn grows(&self, angle: f32) -> f32 {
        let angle = angle.clamp(1e-3, FARTHEST);
        let s = self.from_middle(angle);
        HALF * (s / angle.sin() / (self.a + 3.0 * self.b * s * s)).sqrt()
    }

    /// The picture as a plain pinhole 90 degrees wide (focal length 512) that is held level would have it: what is straight is straight again. Only for
    /// what the camera saw. The signs are written over its picture afterwards and have to be read before this.
    pub fn straightened(&self, frame: &GameFrame, roll: f32) -> GameFrame {
        self.straightened_at(frame, roll, 0.0)
    }

    /// The same with uprights upright although the camera looks up by `pitch`: as the other pictures of the island are painted, so that
    /// [`super::senses::turn_by`] with a focal length of 512 says how far to turn from where the camera looks.
    pub fn straightened_at(&self, frame: &GameFrame, roll: f32, pitch: f32) -> GameFrame {
        let (s, c) = pitch.sin_cos();
        let mut rgb = vec![0u8; W * H * 3];
        rgb.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| {
            let up = (MIDDLE.1 - y as f32 - 0.5) / HALF + pitch.tan();
            for (x, out) in row.chunks_exact_mut(3).enumerate() {
                let right = (x as f32 + 0.5 - MIDDLE.0) / HALF;
                if let Some((x, y)) = self.ray_to_pixel([right, up * c - s, c + up * s], roll) {
                    out.copy_from_slice(&between(&frame.rgb, x, y).map(|v| (v + 0.5) as u8));
                }
            }
        });
        GameFrame { width: FRAME_W, height: FRAME_H, rgb }
    }
}

/// The colour at a place between the middles of four points.
pub(super) fn between(rgb: &[u8], x: f32, y: f32) -> V {
    let (x, y) = ((x - 0.5).clamp(0.0, W as f32 - 1.001), (y - 0.5).clamp(0.0, H as f32 - 1.001));
    let (i, j) = (x as usize, y as usize);
    let (u, v) = (x - i as f32, y - j as f32);
    let at = |i: usize, j: usize, k: usize| f32::from(rgb[(j * W + i) * 3 + k]);
    [0, 1, 2].map(|k| (at(i, j, k) * (1.0 - u) + at(i + 1, j, k) * u) * (1.0 - v) + (at(i, j + 1, k) * (1.0 - u) + at(i + 1, j + 1, k) * u) * v)
}

/// The ray of every point of the picture with the camera held level: they never change. Made by one alone: see soils.rs for why not by those that paint.
fn rays() -> &'static [V] {
    static ALL: OnceLock<Vec<V>> = OnceLock::new();
    ALL.get_or_init(|| (0..W * H).map(|i| Lens::WORN.pixel_to_ray((i % W) as f32 + 0.5, (i / W) as f32 + 0.5, 0.0)).collect())
}

// ---- Where the camera is and how it swings. ----

/// Where the camera is and how it is held.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub at: V,
    pub yaw: f32,
    pub pitch: f32,
    /// Tilted to its right.
    pub roll: f32,
    /// Its lines are read one after the other: so much farther round it has come from the first of them to the last.
    pub skew: f32,
}

impl Pose {
    /// Its right, up and fore in the world, without its roll.
    pub(super) fn axes(&self) -> [V; 3] {
        let ((sy, cy), (sp, cp)) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        [[cy, 0.0, -sy], [-sy * sp, cp, -cy * sp], [sy * cp, sp, cy * cp]]
    }

    /// The way in the world that falls on a place of the picture, one long.
    pub fn way(&self, x: f32, y: f32) -> V {
        let ray = Lens::WORN.pixel_to_ray(x, y, self.roll);
        let [r, u, f] = self.axes();
        let d = [0, 1, 2].map(|k| r[k] * ray[0] + u[k] * ray[1] + f[k] * ray[2]);
        round(d, self.late(y))
    }

    /// How far round it is when it reads this line.
    fn late(&self, y: f32) -> f32 {
        self.skew * (y / H as f32 - 0.5)
    }

    /// Where a way in the world falls, also when that is beside the picture.
    pub(super) fn falls_on(&self, d: V) -> Option<(f32, f32)> {
        let axes = self.axes();
        let mut at = Lens::WORN.falls_on(axes.map(|a| dot(a, d)), self.roll)?;
        // The line it falls on says when that was read, and so where it falls.
        for _ in 0..if self.skew == 0.0 { 0 } else { 4 } {
            let d = round(d, -self.late(at.1.clamp(0.0, H as f32)));
            at = Lens::WORN.falls_on(axes.map(|a| dot(a, d)), self.roll)?;
        }
        Some(at)
    }

    /// Where in the picture a place is, and how far over the ground; none when it is outside or in a black corner.
    pub fn pixel_of(&self, at: V) -> Option<(f32, f32, f32)> {
        let d = [0, 1, 2].map(|k| at[k] - self.at[k]);
        let (x, y) = self.falls_on(d)?;
        ((0.0..W as f32).contains(&x) && (0.0..H as f32).contains(&y) && (x - MIDDLE.0).hypot(y - MIDDLE.1) < BLACK[0]).then(|| (x, y, d[0].hypot(d[2])))
    }

    /// Points to a metre at a place, for what faces the camera: by how far off it is, and by how far from the middle of the view the glass shows it.
    pub(super) fn points_to_a_metre(&self, at: V) -> f32 {
        let d = [0, 1, 2].map(|k| at[k] - self.at[k]);
        let far = dot(d, d).sqrt().max(0.05);
        Lens::WORN.grows((dot(d, self.axes()[2]) / far).clamp(-1.0, 1.0).acos()) / far
    }

    /// How far to the right and up of a way that is said by its yaw and pitch a place of the picture lies.
    pub fn turn_to(&self, x: f32, y: f32, yaw: f32, pitch: f32) -> (f32, f32) {
        let d = self.way(x, y);
        (turn_between(yaw, d[0].atan2(d[2])), d[1].atan2(d[0].hypot(d[2])) - pitch)
    }
}

/// A way turned to the right about what is upright.
fn round(d: V, by: f32) -> V {
    let (s, c) = by.sin_cos();
    [d[0] * c + d[2] * s, d[1], d[2] * c - d[0] * s]
}

/// How high it sits, by how high the eye is of who stands, crouches and lies. Standing 1.35 m, on the breastbone; all assumed.
pub const STANDS_HIGH: f32 = 1.35;
pub(super) const HIGH: V = [STANDS_HIGH, 0.86, 0.30];
/// So far before the middle of him.
pub(super) const BEFORE: f32 = 0.13;
/// Seconds after which a third of a turn is still to come, with the rifle low and at the shoulder; and the most it stays behind.
const LATE_S: [f32; 2] = [0.13, 0.09];
const MOST_LATE: [f32; 2] = [0.21, 0.10];
/// The most it rolls; how far for a radian a second of a turn; and by the steps, walking and running. Measured are the 2 to 5 degrees of who walks and the 15
/// to 20 of who turns hard and runs.
const MOST_ROLL: f32 = 0.34;
const ROLLS_IN_TURNS: f32 = 0.062;
const ROLLS_BY_STEPS: [f32; 2] = [0.055, 0.125];
/// What throws it swings back so fast (radians a second) and is stilled by so much.
const SWINGS: f32 = 21.0;
const STILLS: f32 = 0.42;
/// Seconds in which it reads a picture from the first line to the last.
const READS_S: f32 = 0.012;
/// Seconds until its light has followed a change by two thirds.
const ADAPTS_S: f32 = 0.42;

/// How the camera of one player and what he holds before it swing just now. All of it is told against his own yaw and pitch, so that somebody who is put down
/// elsewhere finds it at rest.
#[derive(Clone, Copy, Debug, Default)]
pub struct Worn {
    set: bool,
    /// He saw by a drone in the last step.
    flew: bool,
    was: [f32; 2],
    stood: [f32; 2],
    /// It looks so far beside where he aims.
    late: [f32; 2],
    /// How fast it turns (radians a second), to the right and up.
    pub(super) turns: [f32; 2],
    rolls: f32,
    /// Thrown by shots, landings and hits: pitch, roll, and metres back; and how fast each of them goes.
    thrown: V,
    fast: V,
    /// 0 to 1: it is up at his eye because he goes over a sill.
    lifted: f32,
    /// 0 to 1: the rifle is at his shoulder, hangs low, is being loaded, has something right before it.
    pub(super) up: f32,
    pub(super) low: f32,
    pub(super) loads: f32,
    pub(super) near: f32,
    was_landing: bool,
    /// How light it is where the camera has got used to.
    used_to: f32,
}

impl Worn {
    /// How far back a shot holds it just now.
    pub(super) fn back(&self) -> f32 {
        self.thrown[2]
    }

    /// One step of what throws it.
    fn swings(&mut self) {
        for k in 0..3 {
            self.fast[k] += (-SWINGS * SWINGS * self.thrown[k] - 2.0 * STILLS * SWINGS * self.fast[k]) * STEP_S;
            self.thrown[k] += self.fast[k] * STEP_S;
        }
    }
}

/// The eye bends farther down and up than a chest does.
fn bends(pitch: f32) -> f32 {
    const FREE: f32 = 0.35;
    const MORE: f32 = 0.40;
    let over = pitch.abs() - FREE;
    if over <= 0.0 { pitch } else { (FREE + MORE * (over / MORE).tanh()).copysign(pitch) }
}

/// How high the camera sits on somebody whose eye is so high.
fn chest_high(eye: f32) -> f32 {
    let k = usize::from(eye < EYE[1]);
    let t = ((EYE[k] - eye) / (EYE[k] - EYE[k + 1])).clamp(0.0, 1.0);
    HIGH[k] + (HIGH[k + 1] - HIGH[k]) * t
}

/// What his steps do to it: up, to the right, roll, pitch and yaw. Lowest when both feet are down, over the foot that stands.
fn steps(f: &Fighter) -> [f32; 5] {
    if f.stance == 2 && f.moving {
        let s = (f.gone / 0.9 * std::f32::consts::TAU).sin();
        return [0.012 * s.abs(), 0.03 * s, 0.085 * s, 0.01 * s, 0.03 * s];
    }
    let goes = rounded(f.legs.goes);
    if goes == 0.0 {
        return [0.0; 5];
    }
    let (turn, run) = (f.legs.turn * std::f32::consts::TAU, f.legs.run * (1.0 - f.level().min(1.0)));
    let by = |walks: f32, runs: f32| goes * (walks + (runs - walks) * run);
    [
        by(0.018, 0.045) * -(2.0 * turn).cos(), by(0.016, 0.03) * turn.sin(), by(ROLLS_BY_STEPS[0], ROLLS_BY_STEPS[1]) * turn.sin(),
        by(0.008, 0.03) * (2.0 * turn + 0.6).sin(), by(0.008, 0.024) * turn.cos(),
    ]
}

impl Battle {
    /// The camera on his chest, if that is where the picture comes from just now: always, but for a scope before his eye and for a drone he flies.
    pub fn worn_camera(&self) -> Option<Pose> {
        let me = self.player();
        if !self.config.body_camera || !me.alive || self.aiming && me.scope || self.sees_from_above().is_some() {
            return None;
        }
        Some(self.body_camera(self.me))
    }

    /// How the camera on the chest of somebody swings. Of who is no player nobody keeps count, and it is at rest.
    pub(super) fn worn_by(&self, i: usize) -> Worn {
        if i == self.me { self.worn } else { self.parked.get(i).and_then(Option::as_ref).map_or_else(Worn::default, |s| s.worn) }
    }

    /// Where the camera on the chest of somebody is and how it is held, whether or not anybody looks through it.
    pub fn body_camera(&self, i: usize) -> Pose {
        let (f, w) = (&self.fighters[i], self.worn_by(i));
        let [bobs, sways, rolls, nods, wags] = steps(f);
        let t = (self.step % 100_000) as f32 * STEP_S;
        // Who stands still breathes, about sixteen times a minute.
        let breath = (t * 1.7 + i as f32).sin() * (1.0 - rounded(f.legs.goes));
        let aside = if i == self.me { (self.looks_aside, self.tilts_aside) } else { (0.0, 0.0) };
        let yaw = f.yaw + aside.0 + w.late[0] + wags;
        let pitch = bends(f.pitch + aside.1) + w.late[1] + nods + w.thrown[0] + 0.004 * breath;
        // He leans with all of his trunk, and it goes with him.
        let roll = f.leaning() * super::lean::ROLL * 0.8 + (w.rolls + rolls + w.thrown[1]).clamp(-MOST_ROLL, MOST_ROLL) + 0.004 * (t * 0.9).sin();
        let eye = f.eye_high();
        let lies = f.level() > 1.0;
        let high = chest_high(eye) + (eye - chest_high(eye)) * w.lifted + bobs + 0.004 * breath;
        let high = (high - f.dips()).max(if lies { 0.2 } else { 0.25 });
        let from = f.on_him(high);
        let (s, c) = (f.yaw + w.late[0]).sin_cos();
        // Not into the wall he stands at.
        let before = BEFORE * (1.0 - w.lifted) - w.thrown[2];
        let room = |d: V, far: f32| (self.first_solid(from, d, far.abs() + 0.14) - 0.14).clamp(0.0, far.abs()).copysign(far);
        let (before, sways) = (room([s * before.signum(), 0.0, c * before.signum()], before), room([c * sways.signum(), 0.0, -s * sways.signum()], sways));
        let at = [from[0] + s * before + c * sways, from[1], from[2] + c * before - s * sways];
        Pose { at: [at[0], at[1].max(self.land.surface(at[0], at[2]) + 0.12), at[2]], yaw, pitch, roll, skew: w.turns[0] * READS_S }
    }

    /// How light it is about a place, as a camera has to set itself for it. Under a roof there is less even by day.
    fn light_about(&self, at: V) -> f32 {
        (self.light_at(at) * if self.room_of(at).is_some() { 0.35 } else { 1.0 }).max(0.01)
    }

    /// One step of the camera of the player whose seat this is. It asks no dice of the match, so that the match goes as it would without it.
    pub(super) fn camera_swings(&mut self) {
        let i = self.me;
        let f = &self.fighters[i];
        if !f.alive {
            return;
        }
        let mut w = self.worn;
        if let Some((_, yaw, tilt, _)) = self.eye_in_the_air() {
            // Its gimbal turns as he tells it to; that is all there is to keep of it. Where the pictures leap from him to it nothing has turned.
            let gone = if w.flew { [turn_between(w.was[0], yaw), tilt - w.was[1]] } else { [0.0; 2] };
            (w.turns, w.was, w.flew, w.set) = ([0, 1].map(|k| w.turns[k] + (gone[k] / STEP_S - w.turns[k]) * 0.7), [yaw, tilt], true, false);
            (w.low, w.up) = (1.0, 0.0);
            self.worn = w;
            return;
        }
        if std::mem::take(&mut w.flew) {
            w.turns = [0.0; 2];
        }
        let now = [f.yaw + self.looks_aside, f.pitch];
        let gone = if w.set { [turn_between(w.was[0], now[0]), now[1] - w.was[1]] } else { [0.0; 2] };
        let fast = if w.set { (f.x - w.stood[0]).hypot(f.z - w.stood[1]) / STEP_S } else { 0.0 };
        (w.set, w.was, w.stood) = (true, now, [f.x, f.z]);
        // The rifle.
        let sprints = f.moving && (super::real::SPEED[0] + 0.3..12.0).contains(&fast);
        let fires = f.fired_at.is_some_and(|at| self.step.saturating_sub(at) < u64::from(STEPS_PER_S) * 2 / 3);
        let wants_up = f.armed && (self.shouldered || self.aiming || fires);
        let busy = f.has_no_hand() || f.kit.change > 0 || self.to_throw.is_some() || f.throw_left > 0;
        let goes_to = |v: &mut f32, on: bool, takes_s: f32| *v = (*v + if on { STEP_S } else { -STEP_S } / takes_s).clamp(0.0, 1.0);
        goes_to(&mut w.up, wants_up && !busy, 0.22);
        goes_to(&mut w.low, busy || sprints && !wants_up, 0.25);
        goes_to(&mut w.loads, f.reload_left > 0, 0.2);
        // In the water, at a wheel and in the air it is as high as his eye: nothing of him and of his seat shall fill it.
        goes_to(&mut w.lifted, f.vault.is_some() || f.swims || self.drives.is_some() || self.air.is_some(), 0.2);
        let ahead = super::world::heading(f.yaw, f.pitch);
        let near = 1.0 - ((self.first_solid(f.eye(), ahead, 1.1) - 0.45) / 0.6).clamp(0.0, 1.0);
        w.near += (near - w.near) * 0.35;
        // It comes after him, and never more than so much.
        let before = w.late;
        let (late_s, most) = (LATE_S[0] + (LATE_S[1] - LATE_S[0]) * w.up, MOST_LATE[0] + (MOST_LATE[1] - MOST_LATE[0]) * w.up);
        for k in 0..2 {
            let most = if k == 0 { most } else { most * 0.6 };
            w.late[k] = ((w.late[k] - gone[k]) * (-STEP_S / late_s).exp()).clamp(-most, most);
            let turned = (gone[k] + w.late[k] - before[k]) / STEP_S;
            w.turns[k] += (turned - w.turns[k]) * 0.7;
        }
        let into = (w.turns[0] * ROLLS_IN_TURNS * (1.0 + 0.4 * f.legs.run * f.legs.goes)).clamp(-0.26, 0.26);
        w.rolls += (into - w.rolls) * 0.28;
        // What throws it. Which way is told by the step and not by the dice of the match.
        let odd = |k: u32| (sandbox_world::rng::hash2(self.seed ^ 0x776f_726e, self.step as i32, k as i32) & 1023) as f32 / 511.5 - 1.0;
        if f.fired_at == Some(self.step) {
            w.fast = [w.fast[0] + 0.42 + 0.12 * odd(0), w.fast[1] + 0.75 * odd(1), w.fast[2] + 0.22];
        }
        let lands = f.lands.is_some();
        if lands && !w.was_landing {
            w.fast = [w.fast[0] - 2.2, w.fast[1] + 1.6 * odd(2), w.fast[2]];
        }
        w.was_landing = lands;
        if self.hurt_mark == 0 {
            w.fast = [w.fast[0] + 1.2 * odd(3), w.fast[1] + 1.8 * odd(4), w.fast[2] + 0.3];
        }
        w.swings();
        let light = self.light_about(self.body_camera(i).at).ln();
        w.used_to = if w.used_to == 0.0 { light } else { w.used_to + (light - w.used_to) * (STEP_S / ADAPTS_S) };
        self.worn = w;
    }
}

// ---- The picture. ----

/// From here on it is black in the corners, and from where on it begins to be, in points from the middle.
const BLACK: [f32; 2] = [574.0, 538.0];
/// Focal length of the narrow one of the two paintings, and the widest of the other.
const NARROW: f32 = 354.0;
const WIDE: f32 = 278.0;
/// To the side the wide one reaches this far (as a tangent): what lies beyond is in the black, or in what is smeared.
const REACH: f32 = 2.0;
/// So far to the side the narrow one is painted: beyond it the glass is out of focus.
const SHARP: f32 = 1.15;
/// Over so many points the one goes over into the other.
const SEAM: f32 = 10.0;

/// The two paintings the picture is gathered from, and how a line of sight finds its place in them.
struct Gathers<'a> {
    narrow: View<'a>,
    wide: View<'a>,
    /// How much lighter or darker than its paint every place is.
    light: Falling<'a>,
    /// Which upright lines of the wide one are asked for at all.
    asked: Vec<bool>,
}

/// Squares of the finished picture by which it is said what of it the arms hide.
const CELL: usize = 8;
/// One point in so many is asked how light it is, to set the film by.
const SETS_BY: usize = 91;

/// Where a line of sight goes through a pinhole that looks along the yaw of the camera: aside and up, as tangents.
fn tangents(d: V) -> Option<(f32, f32)> {
    (d[2] > 0.06).then(|| (d[0] / d[2], d[1] / d[2]))
}

impl<'a> Gathers<'a> {
    fn new(game: &'a Battle, pose: Pose, people: bool) -> Self {
        let (mut top, mut low) = (f32::NEG_INFINITY, f32::INFINITY);
        let turned = Turned::of(&pose);
        let edge = |x: usize, y: usize| (x as f32 + 0.5 - MIDDLE.0).hypot(y as f32 + 0.5 - MIDDLE.1) < BLACK[0];
        let net: Vec<(f32, f32)> = (0..=H / 8).flat_map(|j| (0..=W / 8).map(move |i| ((i * 8).min(W - 1), (j * 8).min(H - 1)))).filter(|(x, y)| edge(*x, *y)).filter_map(|(x, y)| tangents(turned.way(x, y))).collect();
        for (_, v) in net.iter().filter(|(u, _)| u.abs() < REACH) {
            (top, low) = (top.max(*v), low.min(*v));
        }
        // Looking far down or up it would have to be higher than a picture is: then it is painted coarser.
        let (top, low) = (top.min(7.0), low.max(-7.0));
        let focal = ((H as f32 - 6.0) / (top - low).max(0.1)).clamp(60.0, WIDE);
        let up = MIDDLE.1;
        let narrow = View::from_the_chest(game, pose, true, NARROW, up + NARROW * pose.pitch.tan());
        let mut wide = View::from_the_chest(game, pose, false, focal, up + focal * (top + low) / 2.0);
        // It is as dark for the one as for the other.
        wide.gloom = narrow.gloom.clone();
        let mut all = Gathers {
            narrow,
            wide,
            asked: vec![false; W],
            light: Falling::about(game, pose.at, Style::in_match(game).sun, is_overcast(game)),
        };
        if !people && game.config.close {
            let lines = || Some(std::sync::Arc::new((0..W).map(|_| OnceLock::new()).collect::<Vec<_>>()));
            (all.narrow.fars, all.wide.fars) = (lines(), lines());
        }
        for (u, v) in net {
            if all.of_the_narrow(u, v) < 1.0 {
                let x = (MIDDLE.0 + focal * u).clamp(0.0, W as f32 - 1.0) as usize;
                // The points of the net lie up to so many lines apart.
                let by = (9.0 * (1.0 + u * u) * focal / Lens::WORN.focal()) as usize + 2;
                all.asked[x.saturating_sub(by)..(x + by).min(W)].fill(true);
            }
        }
        all
    }

    /// Tells both paintings which of their points the lens will ask for: none for the black corners, none for what the arms hide, and of each only where the
    /// other has nothing better. Gives which squares of the picture the arms hide.
    fn wants_only_what_is_seen(&mut self, pose: &Pose, arms: Option<&super::bodycam_arms::Arms>, turns: [f32; 2]) -> Vec<bool> {
        let (wide, high) = (W / CELL, H / CELL);
        let mut hidden = arms.map_or_else(|| vec![false; wide * high], |a| a.hides(CELL));
        // What a turn smears is taken from beside each point.
        let focal = Lens::WORN.focal();
        let long = (turns[0] * OPEN_S * focal).hypot(turns[1] * OPEN_S * focal).min(46.0);
        for _ in 0..if long < 1.6 { 0 } else { (long / 2.0 / CELL as f32).ceil() as usize } {
            let was = hidden.clone();
            hidden.iter_mut().enumerate().filter(|(_, h)| **h).for_each(|(k, h)| {
                let (x, y) = ((k % wide) as i32, (k / wide) as i32);
                *h = (-1..=1).all(|b| (-1..=1).all(|a| { let (x, y) = ((x + a).clamp(0, wide as i32 - 1), (y + b).clamp(0, high as i32 - 1)); was[y as usize * wide + x as usize] }));
            });
        }
        let turned = Turned::of(pose);
        let mut wants = [vec![[0u64; H.div_ceil(64)]; W], vec![[0u64; H.div_ceil(64)]; W]];
        let (near, far) = ((NARROW, self.narrow.horizon), (self.wide.focal, self.wide.horizon));
        // All points of a painting between these tangents, and some about them: lines and rows are mixed with their neighbours.
        let mut marks = |which: usize, u: [f32; 2], v: [f32; 2], alone: bool| {
            let (focal, horizon) = [near, far][which];
            // How light a place is is known for every third row, and the wide one has not all its lines.
            let (by, over) = if alone { ([1.0, 4.0][which], 1.0) } else { ([3.0, 6.0][which], 5.0) };
            let (x0, x1) = (MIDDLE.0 + focal * u[0] - by, MIDDLE.0 + focal * u[1] + by);
            let (y0, y1) = (horizon - focal * v[1] - over, horizon - focal * v[0] + over);
            if x1 < 0.0 || y1 < 0.0 || x0 >= W as f32 || y0 >= H as f32 {
                return;
            }
            let (x0, x1, y0, y1) = (x0.max(0.0) as usize, (x1 as usize).min(W - 1), y0.max(0.0) as usize, (y1 as usize).min(H - 1));
            let mut bits = [0u64; H.div_ceil(64)];
            (y0..=y1).for_each(|y| bits[y / 64] |= 1 << (y % 64));
            wants[which][x0..=x1].iter_mut().for_each(|line| line.iter_mut().zip(bits).for_each(|(a, b)| *a |= b));
        };
        let asks = |x: [usize; 2], y: [usize; 2], marks: &mut dyn FnMut(usize, [f32; 2], [f32; 2], bool)| {
            let alone = x[0] == x[1];
            let ends: Vec<Option<(f32, f32)>> = y.iter().flat_map(|y| x.iter().map(|x| tangents(turned.way((*x).min(W - 1), (*y).min(H - 1))))).collect();
            let some: Vec<(f32, f32)> = ends.iter().flatten().copied().collect();
            if some.is_empty() {
                return;
            }
            let range = |of: &dyn Fn(&(f32, f32)) -> f32| some.iter().map(of).fold([f32::INFINITY, f32::NEG_INFINITY], |r, v| [r[0].min(v), r[1].max(v)]);
            // Where a corner has no place at all, the square goes on to the side without an end.
            let (mut u, mut v) = (range(&|p| p.0), range(&|p| p.1));
            if some.len() < 4 {
                (u, v) = ([u[0] - 9.0, u[1] + 9.0], [v[0] - 9.0, v[1] + 9.0]);
            }
            let parts = [(u[0], v[0]), (u[0], v[1]), (u[1], v[0]), (u[1], v[1])].map(|(u, v)| self.of_the_narrow(u, v));
            if parts.iter().any(|p| *p > 0.0) || some.len() < 4 || u[0] < 0.0 && u[1] > 0.0 {
                marks(0, u, v, alone);
            }
            if parts.iter().any(|p| *p < 1.0) || some.len() < 4 {
                marks(1, u, v, alone);
            }
        };
        let from_middle = |x: usize, y: usize| (x as f32 + 0.5 - MIDDLE.0).hypot(y as f32 + 0.5 - MIDDLE.1);
        for (k, hidden) in hidden.iter().enumerate() {
            let (x, y) = (k % wide * CELL, k / wide * CELL);
            let nearest = [(x, y), (x + CELL, y), (x, y + CELL), (x + CELL, y + CELL)].map(|(x, y)| from_middle(x, y)).into_iter().fold(f32::INFINITY, f32::min);
            if !hidden && nearest < BLACK[0] + 32.0 {
                asks([x, x + CELL], [y, y + CELL], &mut marks);
            }
        }
        // By these the film is set, whoever stands before them.
        for i in (0..W * H / SETS_BY).map(|i| i * SETS_BY) {
            let (x, y) = (i % W, i / W);
            if hidden[y / CELL * wide + x / CELL] && from_middle(x, y) < 470.0 {
                asks([x, x], [y, y], &mut marks);
            }
        }
        let [a, b] = wants;
        (self.narrow.wants, self.wide.wants) = (Some(a), Some(b));
        hidden
    }

    /// 1 where the narrow painting has a place, 0 where the wide one is needed.
    fn of_the_narrow(&self, u: f32, v: f32) -> f32 {
        let y = self.narrow.horizon - NARROW * v;
        let room = y.min(H as f32 - y).min((SHARP - u.abs()) * NARROW);
        (room / SEAM).clamp(0.0, 1.0)
    }
}

/// The rays of the lens turned as the camera is held, in a frame that looks along its yaw and is level.
struct Turned {
    m: [V; 3],
    late: Vec<(f32, f32)>,
}

impl Turned {
    fn of(pose: &Pose) -> Self {
        let ((rs, rc), (sp, cp)) = (pose.roll.sin_cos(), pose.pitch.sin_cos());
        // Unrolled first, then raised.
        let m = [[rc, rs, 0.0], [-rs * cp, rc * cp, sp], [rs * sp, -rc * sp, cp]];
        Turned { m, late: (0..H).map(|y| pose.late(y as f32 + 0.5).sin_cos()).collect() }
    }

    #[inline]
    fn way(&self, x: usize, y: usize) -> V {
        let ray = rays()[y * W + x];
        let d = self.m.map(|row| dot(row, ray));
        let (s, c) = self.late[y];
        [d[0] * c + d[2] * s, d[1], d[2] * c - d[0] * s]
    }
}

type Lines = (Vec<[[u8; 3]; H]>, Vec<[u16; H]>);
/// Of every point how much lighter or darker than its paint it is, and how much of it is sky, each in steps of 255.
type Lit = Vec<[[u8; 2]; H]>;

/// Which lines of the wide painting are painted at all. It lies close at the sides, where the lens draws it together and is out of focus, and over and under the
/// narrow one only a strip of it is seen: every second and every fourth line do there. Who stands there is counted by all of them.
fn sparse(asked: &[bool], focal: f32, people: bool) -> Vec<bool> {
    let each = |x: usize| { let off = (x as f32 - MIDDLE.0).abs() / focal; if people { 1 } else if off > 1.25 { 3 } else if off > SHARP - 0.06 { 2 } else { 4 } };
    (0..W).map(|x| asked[x] && (x % each(x) == 0 || x == 0 || x + 1 == W || !asked[x - 1] || !asked[x + 1])).collect()
}

/// Puts between the lines that were painted what lies between them.
fn fills(lines: &mut Lines, lit: &mut Lit, painted: &[bool], asked: &[bool]) {
    let have: Vec<usize> = (0..W).filter(|x| painted[*x]).collect();
    let gaps: Vec<(usize, usize)> = have.windows(2).map(|p| (p[0], p[1])).filter(|(a, b)| b - a > 1 && asked[a + 1]).collect();
    fn mixed<const N: usize>(one: &[[u8; N]; H], two: &[[u8; N]; H], t: u32) -> [[u8; N]; H] {
        std::array::from_fn(|y| std::array::from_fn(|k| ((u32::from(one[y][k]) * (256 - t) + u32::from(two[y][k]) * t) >> 8) as u8))
    }
    let new: Vec<_> = gaps.par_iter().flat_map_iter(|&(a, b)| (a + 1..b).map(move |x| (a, b, x))).map(|(a, b, x)| {
        let t = ((x - a) * 256 / (b - a)) as u32;
        (x, mixed(&lines.0[a], &lines.0[b], t), lines.1[if t < 128 { a } else { b }], (!lit.is_empty()).then(|| mixed(&lit[a], &lit[b], t)))
    }).collect();
    for (x, c, who, light) in new {
        (lines.0[x], lines.1[x]) = (c, who);
        if let Some(light) = light {
            lit[x] = light;
        }
    }
}

fn found_in<const N: usize>(lines: &[[[u8; N]; H]], x: f32, y: f32) -> [f32; N] {
    let (x, y) = ((x - 0.5).clamp(0.0, W as f32 - 1.001), (y - 0.5).clamp(0.0, H as f32 - 1.001));
    let (i, j) = (x as usize, y as usize);
    let (u, v) = (x - i as f32, y - j as f32);
    let (a, b) = (&lines[i], &lines[i + 1]);
    std::array::from_fn(|k| (f32::from(a[j][k]) * (1.0 - v) + f32::from(a[j + 1][k]) * v) * (1.0 - u) + (f32::from(b[j][k]) * (1.0 - v) + f32::from(b[j + 1][k]) * v) * u)
}

/// The steps in which it is told how light a place is: from a tenth of its paint to eight times.
const DARKEST: f32 = 0.1;
const STEPS: f32 = 4.382;

fn in_steps(much: f32) -> u8 {
    ((much.max(DARKEST) / DARKEST).ln() / STEPS * 255.0).min(255.0) as u8
}

/// Asks of every line that was painted how light its places are: by how far away they are, one in a few rows where they lie on one surface.
fn lights(view: &View, light: &Falling) -> Lit {
    let Some(fars) = &view.fars else { return Vec::new() };
    let (asks, one) = (light.asks(), in_steps(1.0));
    fars.par_iter().enumerate().map(|(x, far)| {
        let t = took::now();
        let mut out = [[one, 0u8]; H];
        let Some(far) = far.get() else { return out };
        let u = (x as f32 + 0.5 - MIDDLE.0) / view.focal;
        let (s, c) = (view.yaw + u.atan()).sin_cos();
        let square = 1.0 / (1.0 + u * u).sqrt();
        let place = |y: usize| [view.eye[0] + s * far[y], view.eye[1] + (view.horizon - y as f32 - 0.5) * far[y] * square / view.focal, view.eye[2] + c * far[y]];
        let sky = light.at([view.eye[0] + s * 900.0, view.eye[1] + 300.0, view.eye[2] + c * 900.0]);
        let (mut y, mut known) = (0, None);
        while y < H {
            if !far[y].is_finite() {
                out[y] = [if asks { in_steps(sky) } else { one }, 255];
                y += 1;
            } else if asks {
                let next = (y + 3).min(H - 1);
                let a = known.take().unwrap_or_else(|| light.at(place(y)));
                let b = if far[next].is_finite() { light.at(place(next)) } else { f32::NAN };
                // Between two rows that are as light and as far nothing else is.
                let alike = next > y && (a - b).abs() < 0.12 * a && (far[next] - far[y]).abs() < 0.08 * far[y];
                let n = if alike { next - y } else { 1 };
                out[y..y + n].fill([in_steps(a), 0]);
                known = (alike && b.is_finite()).then_some(b);
                y += n;
            } else {
                y += 1;
            }
        }
        took::add(12, t);
        out
    }).collect()
}

/// A day of its own for every match: under three skies of ten there are no shadows to speak of, and it is pale grey and not white.
pub(super) fn is_overcast(game: &Battle) -> bool {
    game.config.misty || Style::in_match(game).skylight[0] > 0.388
}

/// What the lens gathers.
struct Gathered {
    rgb: Vec<u8>,
    /// Whose every point is, line by line from the left, where somebody asks for that.
    whose: Vec<[u16; H]>,
    /// How the film has to be set, if the picture holds the light that comes onto it and not paint.
    scene: Option<Scene>,
}

/// `film`: it is for the film, by how light every place is; else the paint as it is.
/// `arms`: what stands before all of it and is painted over it.
fn gathered(game: &Battle, pose: Pose, people: bool, film: bool, arms: Option<&super::bodycam_arms::Arms>) -> Gathered {
    let mut g = Gathers::new(game, pose, people);
    let hidden = if people || !game.config.detailed { Vec::new() } else { g.wants_only_what_is_seen(&pose, arms, game.worn_by(game.me).turns) };
    let g = g;
    let painted = sparse(&g.asked, g.wide.focal, people);
    let ((narrow, near_lit), (wide, far_lit)) = rayon::join(
        || {
            let lines: Lines = g.narrow.columns(people, &|x| (x as f32 + 0.5 - MIDDLE.0).abs() < SHARP * NARROW + 2.0);
            (lines, lights(&g.narrow, &g.light))
        },
        || {
            let mut lines: Lines = g.wide.columns(people, &|x| painted[x]);
            let mut lit = lights(&g.wide, &g.light);
            fills(&mut lines, &mut lit, &painted, &g.asked);
            (lines, lit)
        },
    );
    let turned = Turned::of(&pose);
    let tone = game.config.close.then(Tone::new);
    // What falls on a point: its paint, how light its place is, and how much of it is sky.
    let falls = |x: usize, y: usize| -> Option<([u8; 3], [u8; 2])> {
        let (u, v) = tangents(turned.way(x, y))?;
        let part = g.of_the_narrow(u, v);
        let (a, b) = ((MIDDLE.0 + NARROW * u, g.narrow.horizon - NARROW * v), (MIDDLE.0 + g.wide.focal * u, g.wide.horizon - g.wide.focal * v));
        let near = (part > 0.0).then(|| found_in(&narrow.0, a.0, a.1));
        let far = (part < 1.0).then(|| found_in(&wide.0, b.0, b.1));
        let c = match (near, far) { (Some(a), Some(b)) => [0, 1, 2].map(|k| b[k] + (a[k] - b[k]) * part), (a, b) => a.or(b)? };
        let c = c.map(|v| (v + 0.5) as u8);
        let c = tone.as_ref().map_or(c, |t| t.of(c));
        if near_lit.is_empty() || !film {
            return Some((c, [in_steps(1.0), 0]));
        }
        let (from, (i, j)) = if part > 0.5 { (&near_lit, a) } else { (&far_lit, b) };
        // Nearly everywhere the four about it say the same.
        let (p, q) = ((i - 0.5).clamp(0.0, W as f32 - 2.0) as usize, (j - 0.5).clamp(0.0, H as f32 - 2.0) as usize);
        let one = from[p][q];
        let same = one == from[p][q + 1] && one == from[p + 1][q] && one == from[p + 1][q + 1];
        Some((c, if same { one } else { found_in(from, i, j).map(|v| (v + 0.5) as u8) }))
    };
    let t = took::now();
    let sets = (film && !people).then(|| Exposes::new(game, &pose, &falls));
    took::add(17, t);
    let mut rgb = vec![0u8; if people { 0 } else { W * H * 3 }];
    // The paintings lie line by line from the left: some rows at a time and down in each, what follows lies near at hand.
    const BAND: usize = 16;
    rgb.par_chunks_mut(W * 3 * BAND).enumerate().for_each(|(band, rows)| {
        let t = took::now();
        let high = rows.len() / (W * 3);
        // Squares that the arms hide have one colour.
        let mut flat = [[0u8; 3]; W / CELL];
        for (x, y) in (0..W).flat_map(|x| (0..high).map(move |y| (x, y))) {
            let (i, row) = (x / CELL, band * BAND + y);
            if hidden.get(row / CELL * (W / CELL) + i) == Some(&true) && (x % CELL, y % CELL) != (0, 0) {
                rows[(y * W + x) * 3..][..3].copy_from_slice(&flat[i]);
                continue;
            }
            if let Some((c, lit)) = falls(x, band * BAND + y) {
                let c = sets.as_ref().map_or(c, |s| s.on(c, lit));
                if (x % CELL, y % CELL) == (0, 0) {
                    flat[i] = c;
                }
                rows[(y * W + x) * 3..][..3].copy_from_slice(&c);
            }
        }
        took::add(13, t);
    });
    let scene = sets.map(|s| s.scene);
    if !people && game.player().looks_through().is_none() {
        return Gathered { rgb, whose: Vec::new(), scene };
    }
    let whose = (0..W).into_par_iter().map(|x| std::array::from_fn(|y| {
        let Some((u, v)) = tangents(turned.way(x, y)) else { return 0 };
        let (from, view) = if g.of_the_narrow(u, v) > 0.5 { (&narrow.1, &g.narrow) } else { (&wide.1, &g.wide) };
        let (i, j) = (MIDDLE.0 + view.focal * u, view.horizon - view.focal * v);
        if i < 0.0 || j < 0.0 || i >= W as f32 || j >= H as f32 { 0 } else { from[i as usize][j as usize] }
    })).collect();
    Gathered { rgb, whose, scene }
}

/// As [`View::shown`] says it, in the bent picture and behind his own arms: who, how many points, the middle of them across, the highest and the lowest row.
pub(super) fn shown(game: &Battle, pose: Pose) -> Vec<(usize, u32, f32, usize, usize)> {
    let whose = gathered(game, pose, true, false, None).whose;
    let arms = game.arms_before(&pose);
    let mut found: std::collections::BTreeMap<u16, (u32, f32, usize, usize)> = Default::default();
    for (x, line) in whose.iter().enumerate() {
        for (y, who) in line.iter().enumerate().filter(|(_, who)| **who > 1) {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            if (px - MIDDLE.0).hypot(py - MIDDLE.1) > BLACK[0] || arms.as_ref().is_some_and(|a| a.covers(px, py)) {
                continue;
            }
            let f = found.entry(*who).or_insert((0, 0.0, H, 0));
            *f = (f.0 + 1, f.1 + x as f32, f.2.min(y), f.3.max(y));
        }
    }
    found.into_iter().map(|(who, (n, x, top, low))| (who as usize - 1, n, x / n as f32 + 0.5, top, low)).collect()
}

/// The whole picture.
pub(super) fn draw(game: &Battle, pose: Pose) -> GameFrame {
    let focal = Lens::WORN.focal();
    // What darkness there is matters to what is laid over the picture only behind a tube and in smoke.
    let asks = game.player().looks_through().is_some() || !game.clouds.is_empty();
    let mut over = View::from_the_chest(game, pose, asks, focal, MIDDLE.1 + focal * pose.pitch.tan());
    let rgb = if game.signs_only { vec![0; W * H * 3] } else { filmed(game, pose, &mut over) };
    let rgb = over.signs_over(rgb);
    GameFrame { width: FRAME_W, height: FRAME_H, rgb }
}

/// How light every point is, 0 to 255.
fn light(p: &[u8]) -> f32 {
    (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / 8.0
}

/// The light that comes onto the film is kept as its root, so that a window and a dark corner have room in one picture: 255 is ten times white paint.
const BRIGHTEST: f32 = 2550.0;

pub(super) fn kept(light: f32) -> f32 {
    255.0 * (light.max(0.0) / BRIGHTEST).sqrt()
}

fn taken_out(kept: f32) -> f32 {
    (kept / 255.0).powi(2) * BRIGHTEST
}

/// For what the film sets itself: what is usual on the ground, or in the room; and how he stands to the light.
#[derive(Clone, Copy, Debug)]
pub(super) struct Scene {
    usual: f32,
    roofed: bool,
    lamp: bool,
    overcast: bool,
    /// Under a pale mist the film is set for the sky, and the ground stays dark.
    misty: bool,
}

/// Turns paint and how light its place is into the light that comes onto the film. By day the sky is not as it is painted: the sun makes all of it far lighter
/// than the ground, and behind clouds it is an even grey.
struct Exposes {
    scene: Scene,
    day: bool,
    /// How much lighter the sky is, seen out of a room.
    out: f32,
    /// How light each step is; what is left of it for a point that is as light as this already; and paint by light.
    much: Vec<f32>,
    less: Vec<u8>,
    plain: Vec<u8>,
}

impl Exposes {
    fn new(game: &Battle, pose: &Pose, falls: &(dyn Fn(usize, usize) -> Option<([u8; 3], [u8; 2])> + Sync)) -> Self {
        let lamp = game.light_without_lamps(pose.at) < 0.5 && game.lamp_of(game.me).is_some();
        Self::by(game, (game.room_of(pose.at).is_some(), lamp), falls)
    }

    fn by(game: &Battle, (roofed, lamp): (bool, bool), falls: &(dyn Fn(usize, usize) -> Option<([u8; 3], [u8; 2])> + Sync)) -> Self {
        let much: Vec<f32> = (0..256).map(|k| DARKEST * (k as f32 / 255.0 * STEPS).exp()).collect();
        let day = game.config.dark < 0.25;
        // Set by what is not sky, off some points and not near the corners.
        let some = (0..W * H / SETS_BY).into_par_iter().map(|i| i * SETS_BY).map(|i| (i % W, i / W)).filter(|(x, y)| (*x as f32 - MIDDLE.0).hypot(*y as f32 - MIDDLE.1) < 470.0).filter_map(|(x, y)| falls(x, y));
        let mut some: Vec<f32> = some.filter(|(_, lit)| !day || lit[1] < 128).map(|(c, lit)| light(&c) * much[lit[0] as usize]).collect();
        some.sort_by(f32::total_cmp);
        let usual = some.get(some.len() / 2).copied().unwrap_or(100.0).max(1.5);
        // What is light already gets less of what a lamp gives back.
        let less = |k: usize| { let (was, e) = ((k & 255) as f32, much[k >> 8]); if lamp && e > 1.0 { in_steps(1.0 + (e - 1.0) * (1.0 - was / 210.0).max(0.0) + 1e-3) } else { (k >> 8) as u8 } };
        let less = if lamp { (0..65536).map(less).collect() } else { Vec::new() };
        let plain = (0..65536).map(|k| (kept((k & 255) as f32 * much[k >> 8]) + 0.5).min(255.0) as u8).collect();
        Exposes { scene: Scene { usual, roofed, lamp, overcast: is_overcast(game), misty: game.config.misty }, day, out: if roofed && day { 5.0 } else { 1.0 }, much, less, plain }
    }

    #[inline]
    fn on(&self, c: [u8; 3], lit: [u8; 2]) -> [u8; 3] {
        let code = if self.scene.lamp { self.less[usize::from(lit[0]) << 8 | light(&c) as usize] } else { lit[0] };
        if !self.day || lit[1] == 0 {
            let row = &self.plain[usize::from(code) << 8..][..256];
            return c.map(|v| row[v as usize]);
        }
        let (was, e, sky, usual) = (light(&c).max(1.0), self.much[code as usize], f32::from(lit[1]) / 255.0, self.scene.usual);
        c.map(|v| {
            let (ground, aside) = (f32::from(v) * e, f32::from(v) / was - 1.0);
            let above = self.out * usual * if self.scene.misty { (3.9 + 0.012 * (was - 180.0)) * (1.0 + 0.6 * aside) } else if self.scene.overcast { (1.62 + 0.0035 * (was - 190.0)) * (1.0 + 0.10 * aside) } else { (2.60 + 0.011 * (was - 150.0)) * (1.0 + 0.45 * aside) };
            (kept(ground + (above.max(0.0) - ground) * sky) + 0.5).min(255.0) as u8
        })
    }
}

/// For another camera with the same film (from_air.rs): its paint as the light that comes onto it. What it is set by comes back.
pub(super) fn exposes(game: &Battle, rgb: &mut [u8], sky: &(dyn Fn(usize) -> bool + Sync)) -> Scene {
    let one = in_steps(1.0);
    let lit = |i: usize| [one, if sky(i) { 255 } else { 0 }];
    let sets = Exposes::by(game, (false, false), &|x, y| { let i = y * W + x; Some(([rgb[i * 3], rgb[i * 3 + 1], rgb[i * 3 + 2]], lit(i))) });
    rgb.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| for (x, p) in row.chunks_exact_mut(3).enumerate() {
        let c = sets.on([p[0], p[1], p[2]], lit(y * W + x));
        p.copy_from_slice(&c);
    });
    sets.scene
}

/// And that light as the film has it, with what a turn smears. `pitch`: how far up the camera looks.
pub(super) fn developed(game: &Battle, rgb: Vec<u8>, scene: &Scene, turns: [f32; 2], pitch: f32) -> Vec<u8> {
    Film::by_light(scene, 0.0).on(&smeared(rgb, turns, pitch), game.step)
}

/// Whether the glass shows something there: its corners are black.
pub(super) fn is_glass(x: f32, y: f32) -> bool {
    (x - MIDDLE.0).hypot(y - MIDDLE.1) < BLACK[0]
}

/// The dark rim of the glass alone, over a picture that is finished.
pub(super) fn rims(rgb: &mut [u8]) {
    rgb.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| for (x, p) in row.chunks_exact_mut(3).enumerate() {
        let r = (x as f32 + 0.5 - MIDDLE.0).hypot(y as f32 + 0.5 - MIDDLE.1);
        if r > BLACK[1] {
            let open = soft(BLACK[0], BLACK[1], r);
            p.iter_mut().for_each(|v| *v = (f32::from(*v) * open) as u8);
        }
    });
}

/// How fast the picture of the drone that the player flies turns.
pub(super) fn air_turns(game: &Battle) -> [f32; 2] {
    game.worn_by(game.me).turns
}

/// What a drone writes on its picture: as the camera on his chest, with its own battery and how it hangs.
pub(super) fn air_signs(rgb: &mut [u8], game: &Battle, hung: &super::from_air::Hung) {
    shades_the_signs(rgb);
    recording(rgb, game);
    super::bodycam_eyes::Level { roll: hung.roll, aside: 0.0, over: 0.0 }.write(rgb);
}

/// The world before the camera, as its film has it, without the signs.
fn filmed(game: &Battle, pose: Pose, over: &mut View) -> Vec<u8> {
    let me = game.player();
    if me.blind > 0 {
        let mut rgb = vec![250; W * H * 3];
        super::shaken::doubles(&mut rgb, me.shaken.hold(), game.step);
        super::dazed::veils(&mut rgb, me.kit.dazed.veil());
        return rgb;
    }
    let smoke = game.clouds.iter().any(|c| (0..3).map(|k| (c.at[k] - pose.at[k]).powi(2)).sum::<f32>().sqrt() < c.radius() * 0.85 * game.smoke_part(game.me));
    let film = me.looks_through().map(|t| t.on_film());
    let t = took::now();
    let arms = game.arms_before(&pose);
    took::add(14, t);
    // A tube has made its own light of it.
    let Gathered { mut rgb, mut whose, scene } = if smoke {
        let shade = 196.0 * over.gloom.as_ref().map_or(1.0, |g| g.in_smoke());
        let scene = film.is_none().then(|| Scene { usual: shade.max(1.5), roofed: false, lamp: false, overcast: true, misty: false });
        Gathered { rgb: vec![if scene.is_some() { kept(shade) } else { shade } as u8; W * H * 3], whose: Vec::new(), scene }
    } else {
        gathered(game, pose, false, film.is_none(), arms.as_ref())
    };
    if over.style.is_some() && !smoke {
        if game.homes.is_some() {
            over.house_lamps(&mut rgb);
        }
        over.glares(&mut rgb);
    }
    let w = game.worn_by(game.me);
    let mut rgb = smeared(rgb, w.turns, pose.pitch);
    if let Some(arms) = arms {
        arms.paint(&mut rgb, &mut whose, scene.is_some());
    }
    if film.is_some() {
        if whose.is_empty() {
            whose = vec![[0; H]; W];
        }
        over.through_the_tube(&mut rgb, &whose);
    }
    let here = game.light_about(pose.at).ln();
    let mut rgb = match (film, scene) {
        (None, Some(scene)) => Film::by_light(&scene, if w.set { here - w.used_to } else { 0.0 }).on(&rgb, game.step),
        (Some(Some(ink)), _) => Film::through_a_tube(&rgb, ink).on(&rgb, game.step),
        // One of warmth has its picture already.
        _ => rgb,
    };
    game.through_glasses(&mut rgb);
    if over.style.is_some() {
        over.dazzles(&mut rgb);
    }
    super::shaken::doubles(&mut rgb, me.shaken.hold(), game.step);
    super::dazed::veils(&mut rgb, me.kit.dazed.veil());
    shades_the_signs(&mut rgb);
    recording(&mut rgb, game);
    super::bodycam_eyes::Level::of(&pose, game.looks(), game.looks_up()).write(&mut rgb);
    rgb
}

/// Seconds the film is open: what goes by meanwhile is drawn out along its way.
const OPEN_S: f32 = 1.0 / 70.0;

/// What a turn of the camera smears, which looks so far up. A turn about what is upright shifts the picture by less the steeper the camera looks; straight down
/// it only turns the picture about its middle, and that is left out: near the middle it is nothing.
fn smeared(rgb: Vec<u8>, turns: [f32; 2], pitch: f32) -> Vec<u8> {
    let focal = Lens::WORN.focal();
    let (dx, dy) = (turns[0] * pitch.cos() * OPEN_S * focal, turns[1] * OPEN_S * focal);
    let long = dx.hypot(dy).min(46.0);
    if long < 1.6 {
        return rgb;
    }
    let n = ((long / 2.2) as i32).clamp(2, 13);
    let by = long / dx.hypot(dy) / n as f32;
    let ways: Vec<(i32, i32)> = (0..=n).map(|k| k as f32 - n as f32 / 2.0).map(|k| ((k * dx * by).round() as i32, (k * dy * by).round() as i32)).collect();
    let mut out = vec![0u8; W * H * 3];
    out.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| {
        for (x, p) in row.chunks_exact_mut(3).enumerate() {
            let mut sum = [0u32; 3];
            for (a, b) in &ways {
                let i = ((y as i32 + b).clamp(0, H as i32 - 1) as usize * W + (x as i32 + a).clamp(0, W as i32 - 1) as usize) * 3;
                (0..3).for_each(|k| sum[k] += u32::from(rgb[i + k]));
            }
            (0..3).for_each(|k| p[k] = (sum[k] / ways.len() as u32) as u8);
        }
    });
    out
}

/// The light of what burns out, run over into what is about it: near by much, and a little of it far.
struct Halo(Vec<f32>);

impl Halo {
    const EACH: usize = 8;
    const WIDE: usize = W / Self::EACH;
    const HIGH: usize = H / Self::EACH;

    fn of(lit: &(dyn Fn(usize) -> f32 + Sync), burns: f32) -> Halo {
        let all: Vec<f32> = (0..Self::WIDE * Self::HIGH).into_par_iter().map(|i| {
            let (x, y) = (i % Self::WIDE * Self::EACH, i / Self::WIDE * Self::EACH);
            (0..16).map(|k| (lit((y + k / 4 * 2) * W + x + k % 4 * 2) - burns).max(0.0)).sum::<f32>() / 16.0
        }).collect();
        let (near, far) = (Self::run_over(Self::run_over(all.clone(), 1), 1), Self::run_over(Self::run_over(all, 6), 5));
        Halo(near.iter().zip(far).map(|(a, b)| 0.55 * a + 0.75 * b).collect())
    }

    /// The mean of so many on every side, first along and then across.
    fn run_over(all: Vec<f32>, by: usize) -> Vec<f32> {
        let mean = |all: &[f32], n: usize, at: &dyn Fn(usize) -> usize, i: usize| { let (a, b) = (i.saturating_sub(by), (i + by + 1).min(n)); (a..b).map(|k| all[at(k)]).sum::<f32>() / (2 * by + 1) as f32 };
        let along: Vec<f32> = (0..all.len()).map(|i| mean(&all, Self::WIDE, &|k| i / Self::WIDE * Self::WIDE + k, i % Self::WIDE)).collect();
        (0..all.len()).map(|i| mean(&along, Self::HIGH, &|k| k * Self::WIDE + i % Self::WIDE, i / Self::WIDE)).collect()
    }

    fn at(&self, x: usize, y: usize) -> f32 {
        let (fx, fy) = (((x as f32 + 0.5) / 8.0 - 0.5).clamp(0.0, Self::WIDE as f32 - 1.001), ((y as f32 + 0.5) / 8.0 - 0.5).clamp(0.0, Self::HIGH as f32 - 1.001));
        let (a, b) = (fx as usize, fy as usize);
        let (u, v) = (fx - a as f32, fy - b as f32);
        let get = |x: usize, y: usize| self.0[y * Self::WIDE + x];
        (get(a, b) * (1.0 - u) + get(a + 1, b) * u) * (1.0 - v) + (get(a, b + 1) * (1.0 - u) + get(a + 1, b + 1) * u) * v
    }
}

/// From here outwards it is out of focus, in points from the middle.
const SOFT_FROM: f32 = 395.0;

/// How the light of a scene comes onto the film.
struct Film {
    /// What a point as light as this (0 to 255) becomes, before the corners take their part.
    curve: [f32; 256],
    /// What is left of the colours, and the tint of what is dark and of what is light.
    full: f32,
    tint: [V; 2],
    /// How much of the light the corners lose, and whether the rim of the glass is seen.
    falls: f32,
    rim: bool,
    grain: f32,
    /// As light as this it runs over into what is about it.
    burns: f32,
    /// A screen of one colour: the tint is that, and says all.
    one: bool,
}

/// What so much of a picture is darker than, asked for at every few points.
fn parts(rgb: &[u8]) -> impl Fn(f32) -> f32 {
    let mut some: Vec<f32> = (0..W * H).step_by(41).filter(|i| ((i % W) as f32 - MIDDLE.0).hypot((i / W) as f32 - MIDDLE.1) < 470.0).map(|i| light(&rgb[i * 3..])).collect();
    some.sort_by(f32::total_cmp);
    move |part: f32| some[((some.len() - 1) as f32 * part) as usize]
}

impl Film {
    /// It sets itself for the place he is in, but not all the way: a dark house stays dark. `lighter`: by how much (as a logarithm) it is lighter here than
    /// where the camera has got used to.
    fn by_light(scene: &Scene, lighter: f32) -> Self {
        let Scene { usual, roofed, lamp, overcast, misty } = *scene;
        let to = if misty && !roofed && !lamp { 46.0 } else if overcast && !roofed { 90.0 } else { 78.0 } * (usual / 130.0).powf(1.05) * if roofed { 0.6 } else { 1.0 } * if lamp { 1.25 } else { 1.0 } * (0.8 * lighter).clamp(-1.6, 1.7).exp();
        // In a room beside a white window the walls are dark, and one still sees what stands there.
        let to = if misty && roofed && !lamp {
            // Not so far that in a cellar without a lamp the own gun would stand out white.
            to.max(24.0 * (usual / 40.0).clamp(0.1, 1.0))
        } else { to };
        let steep = if lamp { 1.45 } else if overcast && !roofed { 1.45 } else { 1.65 };
        let curve = std::array::from_fn(|v| {
            let x = to / 255.0 * (taken_out(v as f32) / usual).powf(steep);
            255.0 * (1.0 - (-x * (1.0 + 0.6 * x)).exp())
        });
        let light = if lamp { [1.05, 1.0, 0.90] } else { [0.95, 1.0, 1.05] };
        // The pale light of a misty day is warm, also in what is dark.
        let (dark, light) = if misty && !roofed && !lamp { ([1.03, 0.985, 0.97], [1.045, 0.99, 0.935]) } else { ([0.94, 1.0, 1.07], light) };
        Film { curve, full: 0.85, tint: [dark, light], falls: 0.5, rim: true, grain: 3.0, burns: 190.0, one: false }
    }

    /// Through a green or white tube: even, light and grainy.
    fn through_a_tube(rgb: &[u8], ink: V) -> Self {
        let part = parts(rgb);
        let (low, mid, high) = (part(0.05), part(0.5).max(2.0), part(0.95).max(4.0));
        let curve = std::array::from_fn(|v| {
            let v = v as f32;
            if v < mid { 134.0 - 52.0 * ((mid - v) / (mid - low).max(8.0)).min(2.3) } else { 134.0 + 64.0 * ((v - mid) / (high - mid).max(10.0)).min(1.9) }
        });
        let much = (ink[0] * 2.0 + ink[1] * 5.0 + ink[2]) / 8.0;
        Film { curve, full: 1.0, tint: [ink.map(|v| v / much); 2], falls: 0.60, rim: false, grain: 9.0, burns: 1e9, one: true }
    }

    fn on(&self, rgb: &[u8], step: u64) -> Vec<u8> {
        let curve = &self.curve;
        let glow = (self.burns < 255.0).then(|| Halo::of(&|i| curve[light(&rgb[i * 3..i * 3 + 3]) as usize], self.burns));
        let mut out = vec![0u8; W * H * 3];
        out.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| {
            let t = took::now();
            let mut dice = (step as u32).wrapping_mul(0x9e37_79b9) ^ (y as u32 + 1).wrapping_mul(0x85eb_ca6b) | 1;
            for (x, p) in row.chunks_exact_mut(3).enumerate() {
                let (dx, dy) = (x as f32 + 0.5 - MIDDLE.0, y as f32 + 0.5 - MIDDLE.1);
                let r = dx.hypot(dy);
                if self.rim && r > BLACK[0] + 4.0 {
                    p.copy_from_slice(&[2, 2, 3]);
                    continue;
                }
                let c = if r > SOFT_FROM { out_of_focus(rgb, x, y, (dx / r, dy / r), (r - SOFT_FROM) / (BLACK[0] - SOFT_FROM)) } else { let i = (y * W + x) * 3; [0, 1, 2].map(|k| f32::from(rgb[i + k])) };
                let was = ((c[0] * 2.0 + c[1] * 5.0 + c[2]) / 8.0).max(0.5);
                let much = { let k = was.min(254.0); let i = k as usize; curve[i] + (curve[i + 1] - curve[i]) * (k - i as f32) };
                // The lighter, the paler: what burns out is white.
                // On a screen of one colour only the outline of what is warm has another.
                let pale = if self.one { if r < SOFT_FROM && c[0] > c[1] * 1.15 { 0.8 } else { 0.0 } } else { self.full * (1.0 - (much / 255.0).powi(3)) };
                let t = (much / 160.0).min(1.0);
                dice ^= dice << 13;
                dice ^= dice >> 17;
                dice ^= dice << 5;
                let noise = ((dice & 255) as f32 + (dice >> 8 & 255) as f32 - 255.0) / 255.0 * self.grain * (0.35 + (much / 70.0).min(0.65));
                let s = r / 587.0;
                let open = (1.0 - self.falls * s * s * s) * if self.rim { soft(BLACK[0], BLACK[1], r) } else { 1.0 };
                let more = glow.as_ref().map_or(0.0, |g| g.at(x, y));
                for k in 0..3 {
                    let v = much + (c[k] / was - 1.0) * much * pale * if self.one { 1.0 } else { 2.0 };
                    let tint = self.tint[0][k] + (self.tint[1][k] - self.tint[0][k]) * t;
                    let v = v * tint;
                    p[k] = ((v + more * (1.0 - v / 262.0).max(0.0) + noise) * open).clamp(0.0, 255.0) as u8;
                }
            }
            took::add(16, t);
        });
        out
    }
}

/// The outer part of the glass: drawn out from the middle and wide, and red and blue come to lie beside one another. `far`: 0 where it begins, 1 at the rim.
fn out_of_focus(rgb: &[u8], x: usize, y: usize, (ox, oy): (f32, f32), far: f32) -> V {
    let far = far.clamp(0.0, 1.0);
    let (long, wide, fringe) = (2.0 + 24.0 * far * far, 3.2 * far, 1.0 + 4.5 * far);
    let mut sum = [0.0f32; 3];
    const N: usize = 7;
    for n in 0..N {
        let t = (n as f32 / (N - 1) as f32 - 0.5) * long;
        let aside = if n % 2 == 0 { wide } else { -wide } * if n % 4 < 2 { 1.0 } else { 0.4 };
        for (k, by) in [fringe, 0.0, -fringe].into_iter().enumerate() {
            let (px, py) = (x as f32 + ox * (t + by) - oy * aside, y as f32 + oy * (t + by) + ox * aside);
            sum[k] += f32::from(rgb[((py.clamp(0.0, H as f32 - 1.0)) as usize * W + px.clamp(0.0, W as f32 - 1.0) as usize) * 3 + k]);
        }
    }
    sum.map(|v| v / N as f32)
}

/// Where the camera writes that it records: under the number of those who are left, where no sign is read. Right end and top.
pub const RECORDS_AT: (usize, usize) = (W - 22, 50);

/// Before a sky that is burnt out nobody could read the white numbers over it: where he looks, and the line of the recording, stand on a darker strip.
fn shades_the_signs(rgb: &mut [u8]) {
    let (right, top, px) = super::view::HEADING_AT;
    for (left, top, wide, high) in [(right - 16 * px - 4, top - 5, 16 * px + 6, 5 * px + 10), (super::bodycam_eyes::RECORD[0], super::bodycam_eyes::RECORD[1], super::bodycam_eyes::RECORD[2], super::bodycam_eyes::RECORD[3])] {
        for y in top..top + high {
            rgb[(y * W + left) * 3..(y * W + left + wide) * 3].iter_mut().for_each(|v| *v = (f32::from(*v) * 0.42) as u8);
        }
    }
}

/// The small line of the recording: a red dot, the number of the camera, the time, and how full its battery is.
fn recording(rgb: &mut [u8], game: &Battle) {
    let mut dot_at = |x: usize, y: usize, c: V| if x < W && y < H { rgb[(y * W + x) * 3..][..3].copy_from_slice(&c.map(|v| v as u8)) };
    let pale = [198.0, 202.0, 204.0];
    let (right, top) = RECORDS_AT;
    // By night the clock says so. A day of its own for every match.
    let s = game.step / u64::from(STEPS_PER_S) + game.seed * 37 % 3000 + if game.config.dark > 0.3 { 23 * 3600 } else { 13 * 3600 };
    let drone = game.sees_from_above();
    let text = format!("{} {:02}-{:02} {:02}:{:02}:{:02}", if drone.is_some() { "AIR" } else { "REC" }, game.seed % 28 + 1, game.seed / 28 % 12 + 1, s / 3600 % 24, s / 60 % 60, s % 60);
    let left = right - 18 - text.len() * 6;
    for (n, sign) in text.chars().enumerate() {
        let dots = match sign { '0'..='9' => super::view::DIGITS[sign as usize - 48], 'R' => 0x6bad, 'E' => 0x79a7, 'C' => 0x7927, 'A' => 0x7bed, 'I' => 0x7497, ':' => 0x0410, '-' => 0x01c0, _ => 0 };
        for bit in (0..15).filter(|b| dots >> (14 - b) & 1 == 1) {
            let (x, y) = (left + n * 6 + bit % 3 * 2 - bit % 3 / 2, top + bit / 3 * 2);
            for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                dot_at(x + a, y + b, pale);
            }
        }
    }
    if game.step / 15 % 2 == 0 {
        (0..64).map(|i| (i % 8, i / 8)).filter(|(a, b)| (*a as f32 - 3.5).hypot(*b as f32 - 3.5) < 3.8).for_each(|(a, b)| dot_at(left - 13 + a, top + 1 + b, [206.0, 44.0, 38.0]));
    }
    // It lasts an hour.
    let full = (11.0 * drone.map_or(1.0 - (game.step as f32 / (3600.0 * STEPS_PER_S as f32)).min(0.95), |d| d.left as f32 / super::drone::LASTS as f32)) as usize;
    for (x, y) in (0..9).flat_map(|y| (0..15).map(move |x| (x, y))) {
        let frame = x < 14 && (y == 0 || y == 8 || x == 0 || x == 13) || x == 14 && (3..6).contains(&y);
        if frame || (1..=full).contains(&x) && x < 13 && (2..7).contains(&y) && x > 1 {
            dot_at(right - 14 + x, top + y, pale);
        }
    }
}

/// For setting the film beside footage: what comes through the lens before the film has it.
pub fn before_the_film(game: &Battle) -> Option<GameFrame> {
    let pose = game.worn_camera()?;
    let mut rgb = smeared(gathered(game, pose, false, false, None).rgb, game.worn_by(game.me).turns, pose.pitch);
    if let Some(arms) = game.arms_before(&pose) {
        arms.paint(&mut rgb, &mut Vec::new(), false);
    }
    Some(GameFrame { width: FRAME_W, height: FRAME_H, rgb })
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::kit::Parts;
    use super::super::player::read_signs;
    use super::super::senses::{in_picture, people_shown, pixel_of, turn_to, SightKind};
    use super::super::wear::{tests::field, Before, EYES, NIGHT};
    use super::super::world::{heading, Cloud};
    use super::super::{BattleConfig, Level, StepInput};
    use super::*;

    /// The player on a plain with his camera on, and one other out of his sight.
    pub fn plain(dark: f32) -> Battle {
        let mut b = field(dark);
        (b.config.body_camera, b.config.graded, b.third, b.goes_on) = (true, true, false, true);
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare, me.kit.parts) = (true, 30, 90, Parts([1, 1, 1, 0, 1]));
        b
    }

    pub fn does(b: &mut Battle, keys: &[&str], buttons: &[&str], dx: i32, steps: u32) {
        b.act_unseen(&[StepInput { buttons: buttons.iter().map(|k| k.to_string()).collect(), dx, ..StepInput::hold(keys, steps) }]).unwrap();
    }

    /// The other one so far off and so much to the right of where he looks.
    pub fn shows(b: &mut Battle, far: f32, aside: f32) {
        let (x, z, yaw) = (b.player().x, b.player().z, b.player().yaw + aside);
        b.fighters[1].alive = true;
        b.stand(1, (x + yaw.sin() * far, z + yaw.cos() * far), 0);
        b.fighters[1].yaw = yaw + 2.0;
        b.fighters[1].stays_put();
    }

    #[test]
    fn a_ray_falls_where_it_came_from_however_the_camera_is_rolled() {
        for roll in [-0.34, 0.0, 0.1, 0.34] {
            for (x, y) in (0..=32).flat_map(|i| (0..=18).map(move |j| (i as f32 * 31.9 + 0.5, j as f32 * 31.9 + 0.5))) {
                let ray = Lens::WORN.pixel_to_ray(x, y, roll);
                let (a, b) = Lens::WORN.ray_to_pixel(ray, roll).unwrap();
                assert!((dot(ray, ray) - 1.0).abs() < 1e-4 && (a - x).abs() < 0.05 && (b - y).abs() < 0.05, "{x} {y} came back at {a} {b}");
            }
        }
        let wide = |x: f32, y: f32| Lens::WORN.pixel_to_ray(x, y, 0.0)[2].acos().to_degrees() * 2.0;
        assert!((wide(1024.0, 288.0) - 124.0).abs() < 1.0 && (wide(512.0, 0.0) - 76.0).abs() < 1.0 && (130.0..142.0).contains(&wide(0.0, 0.0)));
        // Rolled to its right what is upright leans to the left.
        assert!(Lens::WORN.ray_to_pixel([0.0, 0.4, 1.0], 0.2).unwrap().0 < 500.0);
    }

    #[test]
    fn a_place_of_the_world_falls_where_its_line_of_sight_does_also_in_a_turn() {
        let pose = Pose { at: [3.0, 2.0, 1.0], yaw: 2.9, pitch: -0.2, roll: 0.25, skew: 0.04 };
        for (x, y) in [(512.0, 288.0), (80.0, 200.0), (900.0, 60.0), (700.0, 500.0)] {
            let d = pose.way(x, y);
            let at = [0, 1, 2].map(|k| pose.at[k] + d[k] * 9.0);
            let (a, b, _) = pose.pixel_of(at).unwrap();
            assert!((a - x).abs() < 0.1 && (b - y).abs() < 0.1, "{x} {y} came back at {a} {b}");
        }
    }

    #[test]
    fn a_straight_wall_is_bent_by_the_lens_and_straight_again_afterwards() {
        for roll in [0.0f32, -0.2] {
            // A dark wall that ends aside at two fifths and is as high as a quarter of how far it is.
            let rgb: Vec<u8> = (0..W * H).flat_map(|i| {
                let [x, y, z] = Lens::WORN.pixel_to_ray((i % W) as f32 + 0.5, (i / W) as f32 + 0.5, roll);
                [if x / z < 0.4 && y / z < 0.25 { 20 } else { 220 }; 3]
            }).collect();
            let bent = GameFrame { width: FRAME_W, height: FRAME_H, rgb };
            let flat = Lens::WORN.straightened(&bent, roll);
            let edge = |f: &GameFrame, y: u32| (400..1023).find(|x| f.pixel(*x, y)[0] > 120).unwrap() as f32;
            let sides: Vec<f32> = [200, 260, 330, 400, 460].iter().map(|y| edge(&flat, *y)).collect();
            assert!(sides.iter().all(|x| (x - (512.0 + 0.4 * 512.0)).abs() < 2.0), "{sides:?}");
            let top = |x: u32| (1..500).find(|y| flat.pixel(x, *y)[0] < 120).unwrap() as f32;
            assert!([150, 400, 600, 700].iter().all(|x| (top(*x) - (288.0 - 0.25 * 512.0)).abs() < 2.0));
            let was = [200, 288, 460].map(|y| edge(&bent, y));
            assert!((was[1] - (was[0] + was[2]) / 2.0).abs() > 2.0, "it was not bent: {was:?}");
        }
    }

    #[test]
    fn somebody_is_where_the_senses_say_and_is_drawn_there() {
        for (aside, turns) in [(0.0f32, 0), (-0.45, 0), (0.62, 0), (-0.9, 0), (-0.3, 60), (-0.55, -60)] {
            let mut b = plain(0.0);
            does(&mut b, &[], &[], 0, 5);
            if turns != 0 {
                does(&mut b, &["w"], &[], turns, 6);
            }
            let without = before_the_film(&b).unwrap();
            shows(&mut b, 9.0, aside);
            let with = before_the_film(&b).unwrap();
            let all = people_shown(&b);
            let seen = all.first().unwrap_or_else(|| panic!("nobody at {aside}"));
            let (x, y, _) = pixel_of(&b, b.fighters[1].chest()).unwrap();
            assert!((seen.x - x).abs() < 9.0 && (seen.y - y).abs() < 22.0, "{aside}: painted at {} {}, said to be at {x} {y}", seen.x, seen.y);
            let (px, py) = (seen.x as u32, seen.y as u32);
            assert!((0..5).any(|k| with.pixel(px + k - 2, py) != without.pixel(px + k - 2, py)), "{aside}: nobody is drawn at {px} {py}");
            assert!(in_picture(&b).iter().any(|s| s.0 == SightKind::Person && s.1 == seen.x));
            // How far to turn is told from where he aims and not from where the camera is by now.
            let (right, _) = turn_to(&b, x, y);
            assert!((right - aside).abs() < 0.03, "{aside}: told to turn by {right}");
        }
    }

    #[test]
    fn his_own_arms_hide_what_is_behind_them() {
        let mut b = plain(0.0);
        does(&mut b, &[], &["1"], 0, 20);
        shows(&mut b, 30.0, 0.0);
        let arms = b.arms_before(&b.worn_camera().unwrap()).unwrap();
        let hidden = (0..40).map(|k| 0.02 * k as f32).filter(|a| { let p = b.worn_camera().unwrap().falls_on(heading(b.player().yaw + a, -0.05)).unwrap(); arms.covers(p.0, p.1) }).count();
        assert!(hidden > 5 && !arms.covers(300.0, 200.0), "{hidden}");
        let free = people_shown(&b).len();
        let at = (0..40).map(|k| 0.02 * k as f32).find(|a| { let p = b.worn_camera().unwrap().falls_on(heading(b.player().yaw + a, -0.035)).unwrap(); [-12.0, 0.0, 12.0].iter().all(|d| arms.covers(p.0 + d, p.1 - 6.0) && arms.covers(p.0 + d, p.1 + 14.0)) });
        drop(arms);
        shows(&mut b, 30.0, at.expect("somewhere they are wide"));
        assert!(free == 1 && people_shown(&b).is_empty());
        // Nor is he told of whom where no picture is painted for him, by either way of counting: he saw through his own gun there.
        b.signs_only = true;
        let was = b.config.rooms;
        for quick in [false, true] {
            b.config.rooms = quick;
            assert!(people_shown(&b).is_empty(), "quick {quick}");
        }
        shows(&mut b, 30.0, 0.0);
        assert_eq!(people_shown(&b).len(), 1, "who stands free is told of");
        b.config.rooms = was;
    }

    #[test]
    fn the_rifle_that_is_drawn_points_where_the_rounds_go_and_the_camera_comes_after() {
        for (buttons, dx) in [(vec!["1"], 0), (vec![], 0), (vec![], 70), (vec!["1"], -70)] {
            let mut b = plain(0.0);
            b.fighters[0].pitch = 0.1;
            does(&mut b, &[], &buttons, 0, 20);
            does(&mut b, &[], &buttons, dx, 5);
            let (muzzle, dir) = b.muzzle_drawn().unwrap();
            let (yaw, pitch) = b.to_the_cross();
            assert!((0..3).all(|k| (dir[k] - heading(yaw, pitch)[k]).abs() < 1e-5), "{dir:?}");
            let pose = b.worn_camera().unwrap();
            let late = turn_between(pose.yaw, b.player().yaw);
            assert!(late * dx as f32 >= 0.0 && (dx == 0 || late.abs() > 0.04) && late.abs() < 0.25, "{late} behind a turn by {dx}");
            // And it is seen: the muzzle in the picture, to the right of the way it points and not far from it.
            let (x, y, _) = pose.pixel_of(muzzle).unwrap();
            assert!((250.0..800.0).contains(&x) && (200.0..520.0).contains(&y), "the muzzle at {x} {y}");
        }
    }

    #[test]
    fn a_match_goes_on_as_without_it_and_signs_are_read_as_before() {
        let play = |camera: bool| {
            let mut b = Battle::new(7, BattleConfig { bots: 12, size_m: 300.0, body_camera: camera, like: false, bots_play: Level::High, ..BattleConfig::official_close() });
            (b.third, b.fighters[0].armed, b.fighters[0].mag) = (false, true, 30);
            for k in 0..12 {
                does(&mut b, if k % 3 == 0 { &["w", "LeftShift"] } else { &["d"] }, if k % 4 == 1 { &["0", "1"] } else { &[] }, 30, 8);
            }
            b
        };
        let (with, without) = (play(true), play(false));
        let all = |b: &Battle| b.fighters.iter().flat_map(|f| [f.x, f.y, f.z, f.yaw, f.pitch, f.health]).map(f32::to_bits).collect::<Vec<_>>();
        assert!(all(&with) == all(&without) && with.worn_camera().is_some() && without.worn_camera().is_none());
        let (a, b) = (read_signs(&with.frame()), read_signs(&without.frame()));
        assert!(a.heading.is_some() && (a.heading, a.mag, a.spare, a.clock) == (b.heading, b.mag, b.spare, b.clock), "{a:?} {b:?}");
    }

    #[test]
    fn nobody_sees_himself_from_outside_but_by_a_drone() {
        let mut b = Battle::new(977_104, BattleConfig { bots: 3, ..BattleConfig::field() });
        b.seats_for(2);
        let mut heard = vec![Vec::new(), Vec::new()];
        for k in 0..6000 {
            if b.air.is_none() && k > 400 {
                break;
            }
            let keys: &[&str] = if k % 7 == 3 { &["v"] } else if k > 120 && k % 50 == 9 { &["f"] } else { &["w"] };
            b.step_together(&[StepInput::hold(keys, 1), StepInput::hold(keys, 1)], &mut heard).unwrap();
            for i in 0..2 {
                b.sits(i);
                assert!(!b.third && (b.worn_camera().is_some() || !b.player().alive) && b.camera() == b.player().eye(), "step {k}, seat {i}");
            }
            b.sits(0);
        }
        assert!(b.aloft().is_none(), "he is down by now");
        // The one exception.
        let mut b = plain(0.0);
        b.config.drones = true;
        (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (1, super::super::drone::LASTS);
        does(&mut b, &[super::super::drone::KEY], &[], 0, 1);
        does(&mut b, &[], &[], 0, 60);
        assert!(b.sees_from_above().is_some() && b.worn_camera().is_none() && b.camera() != b.player().eye());
        // By the other rules nothing has changed.
        let close = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_close() });
        assert!(close.third && !close.config.body_camera && BattleConfig::field().body_camera);
    }

    #[test]
    fn a_lamp_in_the_eyes_stands_where_the_bent_picture_shows_it_and_is_found_there() {
        use super::super::bodycam_eyes::{for_the_eye, level_on, turn_in_it};
        use super::super::glare_sense::shines;
        let (mut found, mut all) = (0, Vec::new());
        for (far, aside) in [9.0f32, 14.0, 22.0].into_iter().flat_map(|far| [-0.5f32, -0.3, 0.0, 0.2, 0.35].map(|aside| (far, aside))) {
            let mut b = plain(1.0);
            b.config.lamps_draw_fire = true;
            shows(&mut b, far, aside);
            let me = (b.player().x, b.player().z);
            let f = &mut b.fighters[1];
            (f.yaw, f.raised, f.kit.parts, f.kit.lamp_on) = ((me.0 - f.x).atan2(me.1 - f.z), 1.0, Parts([0, 0, 0, 0, 1]), true);
            b.blinds_for(12);
            let (x, y, _) = pixel_of(&b, b.lamp_of(1).unwrap().at).unwrap();
            let frame = b.frame();
            let light = |x: f32, y: f32| { let p = frame.pixel(x as u32, y as u32); u32::from(p[0]) + u32::from(p[1]) + u32::from(p[2]) };
            assert!(light(x, y) > 560 && light(x, y) >= light(x + 60.0, y) && light(x, y) >= light(x - 60.0, y) && light(x, y) >= light(x, y - 40.0), "{far} {aside}: {} at {x} {y}", light(x, y));
            // As a player asks for it: in the straight picture, and as a turn.
            let (right, up) = turn_to(&b, x, y);
            let said = shines(&for_the_eye(&frame, &level_on(&frame).unwrap(), 0.0), false).map(|(x, y)| turn_in_it(x, y, 0.0));
            found += usize::from(said.is_some_and(|(r, u)| (r - right).hypot(u - up) < 0.07));
            all.push((far, aside, right, up, said));
        }
        assert!(found * 10 >= all.len() * 8, "{found} of {}: {all:.2?}", all.len());
    }

    #[test]
    fn a_turn_smears_by_how_level_the_camera_looks() {
        // One light line, upright in the middle of a dark picture: how wide is it drawn out?
        let wide = |pitch: f32| {
            let mut rgb = vec![0u8; W * H * 3];
            (0..H).for_each(|y| rgb[(y * W + 512) * 3..][..3].fill(250));
            let out = smeared(rgb, [2.9, 0.0], pitch);
            (0..W).filter(|x| out[(288 * W + x) * 3] > 0).count() as f32
        };
        let (level, chest, down) = (wide(0.0), wide(-0.74), wide(-std::f32::consts::FRAC_PI_2));
        assert!(level > 6.0 && down == 1.0 && chest < level, "{level} {chest} {down}");
    }

    #[test]
    fn a_thing_is_as_large_in_points_as_the_glass_shows_it() {
        // A bulb a metre and more over the camera and half a metre before it, one beside the middle, one far off.
        let pose = Pose { at: [0.0, 1.35, 0.0], yaw: 0.0, pitch: 0.7, roll: 0.0, skew: 0.0 };
        for at in [[0.0, 2.7, 0.5], [0.0, 2.7, 0.25], [1.5, 2.2, 1.2], [0.4, 3.0, 9.0]] {
            let d = [0, 1, 2].map(|k| at[k] - pose.at[k]);
            let far = dot(d, d).sqrt();
            // Two ways across the line to it, and how far apart a hundredth of a metre falls by each.
            let a = unit([d[2], 0.0, -d[0]]);
            let u = [d[1] * a[2] - d[2] * a[1], d[2] * a[0] - d[0] * a[2], d[0] * a[1] - d[1] * a[0]].map(|v| v / far);
            let goes = |w: V| { let p = [-0.005f32, 0.005].map(|by| pose.falls_on([0, 1, 2].map(|k| d[k] + w[k] * by)).unwrap()); (p[0].0 - p[1].0).hypot(p[0].1 - p[1].1) * 100.0 };
            let truly = (goes(a) * goes(u)).sqrt();
            let said = pose.points_to_a_metre(at);
            assert!((said / truly - 1.0).abs() < 0.03, "{at:?}: {said} and truly {truly}");
        }
    }

    /// A drone over the plain, and one on the ground under it.
    fn flown(keys: &[&str], dx: i32, dy: i32) -> Battle {
        let mut b = plain(0.0);
        b.config.drones = true;
        (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (1, super::super::drone::LASTS);
        does(&mut b, &[super::super::drone::KEY], &[], 0, 1);
        does(&mut b, &[], &[], 0, 90);
        b.act_unseen(&[StepInput { dx, dy, ..StepInput::hold(keys, 6) }, StepInput { dx, ..StepInput::hold(keys, 3) }]).unwrap();
        b
    }

    #[test]
    fn a_drone_films_through_the_same_glass_and_the_senses_know_where() {
        use super::super::bodycam_eyes::{for_the_eye_in_the_air, level_on, turn_in_the_air};
        use super::super::from_air::{AirCam, Hung};
        for (keys, dx, dy) in [(&[][..], 0, 0), (&["d", "LeftShift"], 40, -30), (&["w"], -60, 60)] {
            let mut b = flown(keys, dx, dy);
            let hung = Hung::of(&b).expect("it flies");
            assert!(hung.roll.abs() < 0.08 && hung.cam.at == AirCam::of(&b).unwrap().at);
            let (frame, me) = (b.frame(), b.player().clone());
            let all = people_shown(&b);
            let seen = all.iter().find(|s| s.who == 0).unwrap_or_else(|| panic!("he sees himself: {all:?}"));
            let (x, y, _) = pixel_of(&b, [me.x, me.y + 0.95, me.z]).unwrap();
            assert!((seen.x - x).hypot(seen.y - y) < 30.0, "{} {} and {x} {y}", seen.x, seen.y);
            // He is dark before pale ground there.
            b.fighters[0].x += 40.0;
            let without = b.frame();
            let at = (seen.x as u32, seen.y as u32);
            assert!((0..7).any(|k| frame.pixel(at.0 + k - 3, at.1) != without.pixel(at.0 + k - 3, at.1)));
            // Straight again, its turn says the way to him.
            let level = level_on(&frame).expect("it says how it hangs");
            assert!((level.roll - hung.roll).abs() < 0.003);
            let _ = for_the_eye_in_the_air(&frame, &level);
            let d = [0, 1, 2].map(|k| [me.x, me.y + 0.95, me.z][k] - hung.cam.at[k]);
            let pin = AirCam { focal: 512.0, ..hung.cam };
            let (px, py, _) = super::super::from_air::point_of(&pin, [me.x, me.y + 0.95, me.z]).unwrap();
            let (right, up) = turn_in_the_air(px, py, hung.cam.tilt);
            let way = turn_between(hung.cam.yaw, d[0].atan2(d[2]));
            assert!((d[0].hypot(d[2]) < 0.6 || turn_between(right, way).abs() < 0.01) && (up - d[1].atan2(d[0].hypot(d[2]))).abs() < 0.01, "{right} {up}");
        }
    }

    #[test]
    fn the_straight_picture_of_a_drone_is_that_of_a_pinhole() {
        use super::super::bodycam_eyes::{for_the_eye_in_the_air, level_on};
        use super::super::from_air::{picture, AirCam, Hung};
        let b = flown(&["d"], 30, 20);
        let hung = Hung::of(&b).unwrap();
        let frame = b.frame();
        let (bent, pin) = (for_the_eye_in_the_air(&frame, &level_on(&frame).unwrap()), picture(&b, &AirCam { focal: 512.0, ..hung.cam }));
        // Himself is the darkest thing about the middle of both: how far apart are the two.
        let dark = |f: &GameFrame| {
            let all: Vec<(f32, f32, f32)> = (200..420u32).flat_map(|y| (360..664u32).map(move |x| (x, y))).filter(|(x, y)| !((500..525).contains(x) && (275..302).contains(y))).map(|(x, y)| (light(&f.pixel(x, y)), x as f32, y as f32)).collect();
            let mut lights: Vec<f32> = all.iter().map(|a| a.0).collect();
            lights.sort_by(f32::total_cmp);
            let least = lights[lights.len() / 200];
            let some: Vec<_> = all.iter().filter(|a| a.0 <= least).collect();
            (some.iter().map(|a| a.1).sum::<f32>() / some.len() as f32, some.iter().map(|a| a.2).sum::<f32>() / some.len() as f32)
        };
        let (a, c) = (dark(&bent), dark(&pin));
        assert!((a.0 - c.0).hypot(a.1 - c.1) < 14.0, "{a:?} {c:?}");
    }

    /// `PLAYS=24`: how the told player fares among furniture and without: how long until it has a gun, how far it went, and how long it stood still in rooms.
    #[test]
    fn furniture_does_not_hold_up_who_looks_for_a_gun() {
        use super::super::senses::Numb;
        use super::super::survivor::{play_on, Survivor, Told};
        let Some(n) = std::env::var("PLAYS").ok().and_then(|n| n.parse::<u64>().ok()) else { return };
        let from = std::env::var("FROM").ok().and_then(|n| n.parse::<u64>().ok()).unwrap_or(977_200);
        let all: Vec<[[f32; 5]; 2]> = (from..from + n).into_par_iter().map(|seed| [false, true].map(|furnished| {
            // With OF=magazines the same is asked of these.
            let of = std::env::var("OF").is_ok_and(|v| v == "magazines");
            let mut b = Battle::new(seed, BattleConfig { bots_play: Level::High, furnished: furnished || of, magazines: furnished && of, ..BattleConfig::field() });
            let mut p = Survivor::of(&b.config);
            let (mut still, mut armed, mut before, mut since) = (0.0f32, 180.0f32, [0.0f32; 3], 0.0f32);
            // How long it lived and how long of that it was within.
            let (mut lived, mut within) = (0.0f32, 0.0f32);
            for step in (0..5400).step_by(15) {
                play_on(&mut b, &mut p, &mut Numb, step, Told { people: true, things: true, ways: true, sounds: true }, false).unwrap();
                let f = b.player();
                let at = [f.x, f.y, f.z];
                if f.armed { armed = armed.min(step as f32 / 30.0); }
                since = if b.room_of(at).is_some() && f.alive && !f.armed && (at[0] - before[0]).hypot(at[2] - before[2]) < 0.15 { since + 0.5 } else { 0.0 };
                if since > 2.0 { still += 0.5; }
                if since > 2.0 && std::env::var("TRACE").is_ok() {
                    let about: Vec<String> = b.blocks.iter().filter(|k| k.lo[0] < at[0] + 0.7 && k.hi[0] > at[0] - 0.7 && k.lo[1] < at[2] + 0.7 && k.hi[1] > at[2] - 0.7 && k.y[1] > at[1] + 0.1 && k.y[0] < at[1] + 2.0).map(|k| format!("{:?} {:.1?}-{:.1?} {:.1?}", k.solid, k.lo, k.hi, k.y)).collect();
                    println!("t{step} furnished {furnished} at {at:.1?} yaw {:.1} stance {} {}; about {about:?}", f.yaw, f.stance, p.says());
                }
                before = at;
                if f.alive { lived = step as f32 / 30.0; within += if b.room_of(at).is_some() { 0.5 } else { 0.0 }; }
            }
            if of { println!("{seed} {furnished}: did {:?} kills {}", b.player().mags.did, b.truth().kills); }
            [armed, b.truth().walked_m, still, lived, within]
        })).collect();
        for (k, [a, c]) in all.iter().enumerate() { println!("{}: gun {:.0} {:.0} went {:.0} {:.0} still {:.1} {:.1} lived {:.0} {:.0} within {:.0} {:.0}", from + k as u64, a[0], c[0], a[1], c[1], a[2], c[2], a[3], c[3], a[4], c[4]); }
    }

    #[test]
    fn a_player_comes_down_and_plays_by_it() {
        use super::super::senses::Numb;
        use super::super::survivor::{play_on, Survivor, Told};
        // Four of them: one alone was a matter of luck, and fell a few seconds after it was down as soon as the rooms were furnished otherwise.
        let went: Vec<f32> = (977_102..977_106u64).into_par_iter().map(|seed| {
            let mut b = Battle::new(seed, BattleConfig { bots_play: Level::High, ..BattleConfig::field() });
            let mut p = Survivor::of(&b.config);
            play_on(&mut b, &mut p, &mut Numb, 5400, Told { people: true, things: true, ways: true, sounds: true }, false).unwrap();
            let t = b.truth();
            println!("{seed}: down after {:?} s, went {:.0} m, armed {}, kills {}", t.landed_s, t.walked_m, t.armed, t.kills);
            assert!(t.landed_s.is_some() && !b.third, "{seed}: down after {:?} s", t.landed_s);
            t.walked_m
        }).collect();
        assert!(went.iter().sum::<f32>() / 4.0 > 60.0, "{went:?}");
    }

    #[test]
    fn who_plays_by_that_picture_aims_where_somebody_stands() {
        use super::super::senses::Numb;
        use super::super::survivor::{Survivor, Told};
        let all = Told { people: true, things: true, ways: true, sounds: true };
        for (far, aside) in [(4.0f32, 0.3f32), (9.0, -0.5), (18.0, 0.1), (35.0, 0.45), (35.0, -0.2)] {
            let mut b = plain(0.0);
            does(&mut b, &[], &[], 0, 3);
            let mut p = Survivor::of(&b.config);
            shows(&mut b, far, aside);
            b.fighters[1].armed = false;
            let (known, frame) = (b.mixer.heard.len(), b.frame());
            let (yaw, health) = (b.player().yaw, b.fighters[1].health);
            let mut hit = false;
            let (mut frame, mut known) = (frame, known);
            // He may step aside, and not every burst tells so far off.
            for _ in 0..if far > 20.0 { 9 } else { 4 } {
                let now = b.mixer.heard.len();
                let shown = p.turn_of(&mut b, &mut Numb, &frame, &[], known, all, false).unwrap();
                (frame, known) = (shown.frame, now);
                hit |= b.fighters[1].health < health || !b.fighters[1].alive;
            }
            assert!(hit, "{far} m off, {aside} to the right: turned by {}", turn_between(yaw, b.player().yaw));
        }
    }

    #[test]
    fn it_looks_as_pale_and_as_dark_as_footage() {
        let seen = |b: &Battle| {
            let rgb = b.frame().rgb;
            let mut all: Vec<f32> = rgb.chunks_exact(3).map(|p| f32::from(p[0]) * 0.299 + f32::from(p[1]) * 0.587 + f32::from(p[2]) * 0.114).collect();
            all.sort_by(f32::total_cmp);
            let full = rgb.chunks_exact(3).map(|p| { let (a, b) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2])); f32::from(a - b) / f32::from(a.max(1)) }).sum::<f32>() / all.len() as f32;
            ([0.05, 0.5, 0.95].map(|p| all[(all.len() as f32 * p) as usize]), full)
        };
        let mut b = plain(0.0);
        does(&mut b, &[], &[], 0, 5);
        let ([dark, usual, light], full) = seen(&b);
        assert!(dark < 45.0 && (40.0..120.0).contains(&usual) && light > 150.0 && (0.04..0.22).contains(&full), "by day {dark} {usual} {light}, {full}");
        let mut b = plain(1.0);
        does(&mut b, &[], &[], 0, 5);
        let ([_, usual, _], _) = seen(&b);
        assert!((3.0..40.0).contains(&usual), "by night {usual}");
        let gear = &mut b.fighters[0].kit.gear;
        (gear.has[EYES], gear.has[NIGHT], gear.charge, gear.before) = (0, super::super::night_sights::GREEN, 900, Before::Night);
        let ([_, usual, _], full) = seen(&b);
        assert!((90.0..140.0).contains(&usual) && full > 0.3, "through a green tube {usual}, {full}");
    }

    #[test]
    fn whatever_he_does_there_is_a_picture() {
        let works = |b: &mut Battle, what: &str| {
            let f = b.frame();
            assert!(f.rgb.len() == W * H * 3, "{what}");
            let _ = (people_shown(b), in_picture(b), pixel_of(b, [0.0; 3]));
        };
        for (what, keys, steps) in [("lies", vec!["z"], 1), ("crawls", vec!["w"], 20), ("crouches", vec!["c"], 1), ("leans", vec!["e"], 9), ("runs", vec!["w", "LeftShift"], 20), ("loads", vec!["r"], 1), ("looks about", vec!["LeftAlt"], 4), ("throws", vec!["5"], 3)] {
            let mut b = plain(0.0);
            b.fighters[0].mag = 4;
            b.fighters[0].grenades = 2;
            if what == "crawls" {
                does(&mut b, &["z"], &[], 0, 1);
            }
            does(&mut b, &keys, &[], 90, steps);
            does(&mut b, &[], &[], 0, 8);
            assert!(b.worn_camera().is_some(), "{what}");
            works(&mut b, what);
        }
        for pitch in [-1.3, 1.3] {
            let mut b = plain(0.0);
            b.fighters[0].pitch = pitch;
            works(&mut b, "looks up and down");
        }
        let mut b = plain(0.0);
        b.fighters[0].armed = false;
        works(&mut b, "has empty hands");
        b.fighters[0].blind = 30;
        works(&mut b, "is blind");
        b.fighters[0].blind = 0;
        let at = b.player().eye();
        b.clouds.push(Cloud { at, age: 300 });
        works(&mut b, "stands in smoke");
        let mut b = plain(0.0);
        b.fighters[0].swims = true;
        works(&mut b, "swims");
        let mut b = plain(0.0);
        let (x, z) = (b.player().x, b.player().z);
        b.cars.push(super::super::cars::Car { x, z, yaw: 0.0, speed: 0.0 });
        b.drives = Some(0);
        works(&mut b, "drives");
        let mut b = Battle::new(3, BattleConfig { bots: 1, body_camera: true, ..BattleConfig::official_close() });
        works(&mut b, "is in the plane");
        for _ in 0..40 {
            does(&mut b, &["f", "w"], &[], 20, 60);
            does(&mut b, &["w"], &[], 0, 60);
            assert!(b.worn_camera().is_some() && !b.third);
            works(&mut b, "falls, hangs and lands");
        }
        assert!(b.aloft().is_none());
    }
}
