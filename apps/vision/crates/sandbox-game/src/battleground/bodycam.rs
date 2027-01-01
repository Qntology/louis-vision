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

use super::moves::soft;
use super::night_sights::Coarse;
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

const HALF: f32 = W as f32 / 2.0;
const MIDDLE: (f32, f32) = (W as f32 / 2.0, H as f32 / 2.0);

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
        if angle > 1.35 {
            return None;
        }
        let by = if aside > 1e-6 { self.from_middle(angle) / aside } else { 1.0 / self.a };
        Some((MIDDLE.0 + x * by * HALF, MIDDLE.1 - y * by * HALF))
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
fn between(rgb: &[u8], x: f32, y: f32) -> V {
    let (x, y) = ((x - 0.5).clamp(0.0, W as f32 - 1.001), (y - 0.5).clamp(0.0, H as f32 - 1.001));
    let (i, j) = (x as usize, y as usize);
    let (u, v) = (x - i as f32, y - j as f32);
    let at = |i: usize, j: usize, k: usize| f32::from(rgb[(j * W + i) * 3 + k]);
    [0, 1, 2].map(|k| (at(i, j, k) * (1.0 - u) + at(i + 1, j, k) * u) * (1.0 - v) + (at(i, j + 1, k) * (1.0 - u) + at(i + 1, j + 1, k) * u) * v)
}

/// The ray of every point of the picture with the camera held level: they never change.
fn rays() -> &'static [V] {
    static ALL: OnceLock<Vec<V>> = OnceLock::new();
    ALL.get_or_init(|| (0..W * H).into_par_iter().map(|i| Lens::WORN.pixel_to_ray((i % W) as f32 + 0.5, (i / W) as f32 + 0.5, 0.0)).collect())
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
const HIGH: V = [1.35, 0.86, 0.30];
/// So far before the middle of him.
const BEFORE: f32 = 0.13;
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
    /// The camera on his chest, if that is where the picture comes from just now.
    pub fn worn_camera(&self) -> Option<Pose> {
        let me = self.player();
        let afoot = me.alive && self.air.is_none() && self.drives.is_none() && !me.swims;
        if !self.config.body_camera || self.third || !afoot || self.aiming && me.scope || self.camera_aloft(|b| b.player().eye()).is_some() {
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
        goes_to(&mut w.lifted, f.vault.is_some(), 0.2);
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
const NARROW: f32 = 372.0;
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
    /// Which upright lines of the wide one are asked for at all.
    asked: Vec<bool>,
}

/// Where a line of sight goes through a pinhole that looks along the yaw of the camera: aside and up, as tangents.
fn tangents(d: V) -> Option<(f32, f32)> {
    (d[2] > 0.06).then(|| (d[0] / d[2], d[1] / d[2]))
}

impl<'a> Gathers<'a> {
    fn new(game: &'a Battle, pose: Pose) -> Self {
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
        let mut all = Gathers {
            narrow: View::from_the_chest(game, pose, true, NARROW, up + NARROW * pose.pitch.tan()),
            wide: View::from_the_chest(game, pose, true, focal, up + focal * (top + low) / 2.0),
            asked: vec![false; W],
        };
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

/// Which lines of the wide painting are painted at all. It lies close at the sides, where the lens draws it together and is out of focus, and over and under the
/// narrow one only a strip of it is seen: every second and every fourth line do there. Who stands there is counted by all of them.
fn sparse(asked: &[bool], focal: f32, people: bool) -> Vec<bool> {
    let each = |x: usize| if people { 1 } else if (x as f32 - MIDDLE.0).abs() > 0.85 * focal { 2 } else { 4 };
    (0..W).map(|x| asked[x] && (x % each(x) == 0 || x == 0 || x + 1 == W || !asked[x - 1] || !asked[x + 1])).collect()
}

/// Puts between the lines that were painted what lies between them.
fn fills(lines: &mut Lines, painted: &[bool], asked: &[bool]) {
    let have: Vec<usize> = (0..W).filter(|x| painted[*x]).collect();
    let gaps: Vec<(usize, usize)> = have.windows(2).map(|p| (p[0], p[1])).filter(|(a, b)| b - a > 1 && asked[a + 1]).collect();
    let new: Vec<(usize, [[u8; 3]; H], [u16; H])> = gaps.par_iter().flat_map_iter(|&(a, b)| (a + 1..b).map(move |x| (a, b, x))).map(|(a, b, x)| {
        let t = ((x - a) * 256 / (b - a)) as u32;
        let (one, two) = (&lines.0[a], &lines.0[b]);
        let c = std::array::from_fn(|y| std::array::from_fn(|k| ((u32::from(one[y][k]) * (256 - t) + u32::from(two[y][k]) * t) >> 8) as u8));
        (x, c, lines.1[if t < 128 { a } else { b }])
    }).collect();
    for (x, c, who) in new {
        (lines.0[x], lines.1[x]) = (c, who);
    }
}

fn found_in(lines: &[[[u8; 3]; H]], x: f32, y: f32) -> V {
    let (x, y) = ((x - 0.5).clamp(0.0, W as f32 - 1.001), (y - 0.5).clamp(0.0, H as f32 - 1.001));
    let (i, j) = (x as usize, y as usize);
    let (u, v) = (x - i as f32, y - j as f32);
    let (a, b) = (&lines[i], &lines[i + 1]);
    [0, 1, 2].map(|k| (f32::from(a[j][k]) * (1.0 - v) + f32::from(a[j + 1][k]) * v) * (1.0 - u) + (f32::from(b[j][k]) * (1.0 - v) + f32::from(b[j + 1][k]) * v) * u)
}

/// What the lens gathers: the picture, and whose every point is, line by line from the left, where somebody asks for that.
fn gathered(game: &Battle, pose: Pose, people: bool) -> (Vec<u8>, Vec<[u16; H]>) {
    let g = Gathers::new(game, pose);
    let painted = sparse(&g.asked, g.wide.focal, people);
    let (narrow, mut wide): (Lines, Lines) = rayon::join(|| g.narrow.columns(people, &|x| (x as f32 + 0.5 - MIDDLE.0).abs() < SHARP * NARROW + 2.0), || g.wide.columns(people, &|x| painted[x]));
    fills(&mut wide, &painted, &g.asked);
    let turned = Turned::of(&pose);
    let tone = game.config.close.then(Tone::new);
    let mut rgb = vec![0u8; if people { 0 } else { W * H * 3 }];
    rgb.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| {
        for (x, out) in row.chunks_exact_mut(3).enumerate() {
            let Some((u, v)) = tangents(turned.way(x, y)) else { continue };
            let part = g.of_the_narrow(u, v);
            let near = (part > 0.0).then(|| found_in(&narrow.0, MIDDLE.0 + NARROW * u, g.narrow.horizon - NARROW * v));
            let far = (part < 1.0).then(|| found_in(&wide.0, MIDDLE.0 + g.wide.focal * u, g.wide.horizon - g.wide.focal * v));
            let c = match (near, far) { (Some(a), Some(b)) => [0, 1, 2].map(|k| b[k] + (a[k] - b[k]) * part), (a, b) => a.or(b).unwrap_or([0.0; 3]) };
            let c = c.map(|v| (v + 0.5) as u8);
            out.copy_from_slice(&tone.as_ref().map_or(c, |t| t.of(c)));
        }
    });
    if !people && game.player().looks_through().is_none() {
        return (rgb, Vec::new());
    }
    let whose = (0..W).into_par_iter().map(|x| std::array::from_fn(|y| {
        let Some((u, v)) = tangents(turned.way(x, y)) else { return 0 };
        let (from, view) = if g.of_the_narrow(u, v) > 0.5 { (&narrow.1, &g.narrow) } else { (&wide.1, &g.wide) };
        let (i, j) = (MIDDLE.0 + view.focal * u, view.horizon - view.focal * v);
        if i < 0.0 || j < 0.0 || i >= W as f32 || j >= H as f32 { 0 } else { from[i as usize][j as usize] }
    })).collect();
    (rgb, whose)
}

/// As [`View::shown`] says it, in the bent picture and behind his own arms: who, how many points, the middle of them across, the highest and the lowest row.
pub(super) fn shown(game: &Battle, pose: Pose) -> Vec<(usize, u32, f32, usize, usize)> {
    let (_, whose) = gathered(game, pose, true);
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

/// How light every point is for the film, 0 to 255. It sees more of the blue than an eye does, so that the sky stands out from the ground.
fn light(p: &[u8]) -> f32 {
    (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 3.0 + f32::from(p[2]) * 3.0) / 8.0
}

/// The world before the camera, as its film has it, without the signs.
fn filmed(game: &Battle, pose: Pose, over: &mut View) -> Vec<u8> {
    let me = game.player();
    let blind = me.blind > 0;
    let smoke = || game.clouds.iter().any(|c| (0..3).map(|k| (c.at[k] - pose.at[k]).powi(2)).sum::<f32>().sqrt() < c.radius() * 0.85 * game.smoke_part(game.me));
    let (mut whose, mut foggy) = (Vec::new(), false);
    let mut rgb = if blind {
        vec![250; W * H * 3]
    } else if smoke() {
        foggy = true;
        vec![(196.0 * over.gloom.as_ref().map_or(1.0, |g| g.in_smoke())) as u8; W * H * 3]
    } else {
        let (rgb, who) = gathered(game, pose, false);
        whose = who;
        rgb
    };
    if blind {
        super::dazed::veils(&mut rgb, me.kit.dazed.veil());
        return rgb;
    }
    if over.style.is_some() && !foggy {
        if game.homes.is_some() {
            over.house_lamps(&mut rgb);
        }
        over.glares(&mut rgb);
    }
    let w = game.worn_by(game.me);
    let mut rgb = smeared(rgb, &w);
    if let Some(arms) = game.arms_before(&pose) {
        arms.paint(&mut rgb, &mut whose);
    }
    game.through_glasses(&mut rgb);
    let film = me.looks_through().map(|t| t.on_film());
    if film.is_some() {
        if whose.is_empty() {
            whose = vec![[0; H]; W];
        }
        over.through_the_tube(&mut rgb, &whose);
    }
    let here = game.light_about(pose.at).ln();
    let mut rgb = match film {
        // One of warmth has its picture already.
        Some(None) => rgb,
        Some(Some(ink)) => Film::through_a_tube(&rgb, ink).on(&rgb, game.step),
        None => Film::by_light(&rgb, if w.set { here - w.used_to } else { 0.0 }, game.room_of(pose.at).is_some(), game.light_at(pose.at) < 0.5 && game.lamp_of(game.me).is_some()).on(&rgb, game.step),
    };
    super::dazed::veils(&mut rgb, me.kit.dazed.veil());
    shades_the_signs(&mut rgb);
    recording(&mut rgb, game);
    rgb
}

/// Seconds the film is open: what goes by meanwhile is drawn out along its way.
const OPEN_S: f32 = 1.0 / 70.0;

/// What a turn of the camera smears.
fn smeared(rgb: Vec<u8>, w: &Worn) -> Vec<u8> {
    let focal = Lens::WORN.focal();
    let (dx, dy) = (w.turns[0] * OPEN_S * focal, w.turns[1] * OPEN_S * focal);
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
    /// where the camera has got used to. `roofed`: he is in a room, which is painted as light as the yard and filmed much darker. `lamp`: by his own lamp.
    fn by_light(rgb: &[u8], lighter: f32, roofed: bool, lamp: bool) -> Self {
        let part = parts(rgb);
        let usual = part(0.5).max(1.5);
        let to = 72.0 * (usual / 130.0).powf(1.05) * if roofed { 0.45 } else { 1.0 } * if lamp { 1.6 } else { 1.0 } * (0.8 * lighter).clamp(-1.6, 1.7).exp();
        // What a lamp shines on would burn out altogether.
        let steep = if lamp { 1.6 } else if roofed { 2.2 } else { 1.7 };
        // Set for the ground, it burns out the lightest part of a sky.
        let (high, top) = (part(0.72).max(1.08 * usual), part(0.99));
        let burnt = if lamp { 0.35 * soft(60.0, 130.0, top) } else { soft(150.0, 195.0, top) * if roofed { soft(1.28, 1.55, top / usual) } else { soft(1.10, 1.40, top / usual) } };
        let curve = std::array::from_fn(|v| {
            let v = v as f32;
            let x = to / 255.0 * (v / usual).powf(steep) + burnt * 1.6 * soft(high, top.max(high + 12.0), v);
            255.0 * (1.0 - (-x * (1.0 + 0.6 * x)).exp())
        });
        let light = if lamp { [1.05, 1.0, 0.90] } else { [0.935, 1.0, 1.065] };
        Film { curve, full: 0.32, tint: [[0.93, 1.0, 1.08], light], falls: 0.5, rim: true, grain: 3.0, burns: 200.0, one: false }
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
        let lit: Vec<f32> = rgb.par_chunks_exact(3).map(|p| curve[light(p) as usize]).collect();
        let glow = (self.burns < 255.0).then(|| Coarse::of(&lit, |v| (v - self.burns).max(0.0)));
        let mut out = vec![0u8; W * H * 3];
        out.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| {
            let mut dice = (step as u32).wrapping_mul(0x9e37_79b9) ^ (y as u32 + 1).wrapping_mul(0x85eb_ca6b) | 1;
            for (x, p) in row.chunks_exact_mut(3).enumerate() {
                let (dx, dy) = (x as f32 + 0.5 - MIDDLE.0, y as f32 + 0.5 - MIDDLE.1);
                let r = dx.hypot(dy);
                if self.rim && r > BLACK[0] + 4.0 {
                    p.copy_from_slice(&[2, 2, 3]);
                    continue;
                }
                let c = if r > SOFT_FROM { out_of_focus(rgb, x, y, (dx / r, dy / r), (r - SOFT_FROM) / (BLACK[0] - SOFT_FROM)) } else { let i = (y * W + x) * 3; [0, 1, 2].map(|k| f32::from(rgb[i + k])) };
                let was = ((c[0] * 2.0 + (c[1] + c[2]) * 3.0) / 8.0).max(0.5);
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
                let more = glow.as_ref().map_or(0.0, |g| g.at(x, y) * 0.9);
                for k in 0..3 {
                    let v = much + (c[k] / was - 1.0) * much * pale;
                    let tint = self.tint[0][k] + (self.tint[1][k] - self.tint[0][k]) * t;
                    p[k] = ((v * tint + more + noise) * open).clamp(0.0, 255.0) as u8;
                }
            }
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
    for (left, top, wide, high) in [(right - 16 * px - 4, top - 5, 16 * px + 6, 5 * px + 10), (RECORDS_AT.0 - 140, RECORDS_AT.1 - 3, 144, 15)] {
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
    let text = format!("REC {:02}-{:02} {:02}:{:02}:{:02}", game.seed % 28 + 1, game.seed / 28 % 12 + 1, s / 3600 % 24, s / 60 % 60, s % 60);
    let left = right - 18 - text.len() * 6;
    for (n, sign) in text.chars().enumerate() {
        let dots = match sign { '0'..='9' => super::view::DIGITS[sign as usize - 48], 'R' => 0x6bad, 'E' => 0x79a7, 'C' => 0x7927, ':' => 0x0410, '-' => 0x01c0, _ => 0 };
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
    let full = (11.0 * (1.0 - (game.step as f32 / (3600.0 * STEPS_PER_S as f32)).min(0.95))) as usize;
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
    let mut rgb = smeared(gathered(game, pose, false).0, &game.worn_by(game.me));
    if let Some(arms) = game.arms_before(&pose) {
        arms.paint(&mut rgb, &mut Vec::new());
    }
    Some(GameFrame { width: FRAME_W, height: FRAME_H, rgb })
}

#[cfg(test)]
mod tests {
    use super::super::kit::Parts;
    use super::super::player::read_signs;
    use super::super::senses::{in_picture, people_shown, pixel_of, turn_to, SightKind};
    use super::super::wear::{tests::field, Before, EYES, NIGHT};
    use super::super::world::{heading, Cloud};
    use super::super::{BattleConfig, Level, StepInput};
    use super::*;

    /// The player on a plain with his camera on, and one other out of his sight.
    fn plain(dark: f32) -> Battle {
        let mut b = field(dark);
        (b.config.body_camera, b.config.graded, b.third, b.goes_on) = (true, true, false, true);
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare, me.kit.parts) = (true, 30, 90, Parts([1, 1, 1, 0, 1]));
        b
    }

    fn does(b: &mut Battle, keys: &[&str], buttons: &[&str], dx: i32, steps: u32) {
        b.act_unseen(&[StepInput { buttons: buttons.iter().map(|k| k.to_string()).collect(), dx, ..StepInput::hold(keys, steps) }]).unwrap();
    }

    /// The other one so far off and so much to the right of where he looks.
    fn shows(b: &mut Battle, far: f32, aside: f32) {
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
    fn behind_the_shoulder_all_is_as_without_it() {
        let mut b = plain(0.0);
        (b.third, b.config.graded) = (true, false);
        let mut other = b.clone();
        other.config.body_camera = false;
        assert!(b.frame().rgb == other.frame().rgb);
        b.third = false;
        other.third = false;
        assert!(b.frame().rgb != other.frame().rgb);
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
        assert!(b.worn_camera().is_none());
        works(&mut b, "swims");
        let mut b = plain(0.0);
        let (x, z) = (b.player().x, b.player().z);
        b.cars.push(super::super::cars::Car { x, z, yaw: 0.0, speed: 0.0 });
        b.drives = Some(0);
        assert!(b.worn_camera().is_none());
        works(&mut b, "drives");
        let mut b = Battle::new(3, BattleConfig { bots: 1, body_camera: true, ..BattleConfig::official_close() });
        assert!(b.worn_camera().is_none());
        works(&mut b, "is in the air");
    }
}
