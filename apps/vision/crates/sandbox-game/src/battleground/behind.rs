//! What the player does with the things it knows to stand about (cover_sense.rs): it remembers them as places, goes behind the one that stands between it
//! and the danger, stays close behind its edge with the view over the shoulder, and fights from there: it aims with the body hidden, leans or steps out,
//! fires a short burst and is back at once. How professionals do it was read frame by frame (docs/battleground_cover.md of the harness).
//!
//! It knows all of this from its own pictures and from the keys it pressed. It counts in the closer look of the official rules only, and every rule has a
//! word of `BATTLE_TRY`. On, for it won its drill: to fight from behind something near, leaning (`steps-out`: with a step and upright, `no-leans-out`:
//! not at all). On trial, for they won nothing: `behind`, to wait for the zone behind something and not in the open; `to-cover`, to go there when hit;
//! `mends-behind`, to go there to load and to heal; `rises`, to get up for that from where it lies in wait as soon as it hears somebody: it
//! is hit half a round more often for it; with grass about it lived a little less, and where nothing hides who lies a little more. Whoever is there for a fight loads and heals there without that word.

use super::super::cover_sense::{still_there, two_looks, End, Moved, Refused, Seen, Stood, Upright, Wall, BEHIND, DEPTH_H, DEPTH_W};
use super::super::{lean, real};
use super::*;

type P = [f32; 2];

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
fn far(a: P) -> f32 {
    a[0].hypot(a[1])
}
fn along(way: f32) -> P {
    [way.sin(), way.cos()]
}
/// To the right of somebody who looks that way.
fn right_of(way: f32) -> P {
    [way.cos(), -way.sin()]
}
fn on(a: P, way: P, by: f32) -> P {
    [a[0] + way[0] * by, a[1] + way[1] * by]
}

/// Something that stops rounds, where the player believes it to stand: in metres of its own reckoning.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub middle: P,
    /// Half as wide as it looks; of what is as thick as it is wide also half its depth.
    pub r: f32,
    /// The two ends of a wall, seen from where one can stand behind it. None: a trunk or a rock, the same from all sides.
    pub wall: Option<[P; 2]>,
    pub high: f32,
    pub seen: u64,
    /// From how near it was seen best.
    pub from: f32,
    pub times: u32,
    missed: u32,
    /// Its right end was not in the picture: it goes on.
    cut: bool,
    /// It is known from above only.
    above: bool,
    /// Taken for a wall because it is flat, and of each of its ends whether it is known to be one: only there it can be left to fire.
    flat: bool,
    open: [bool; 2],
}

impl Place {
    /// What truly stands there, for a drill that tells.
    pub fn told(middle: P, r: f32, wall: Option<[P; 2]>, high: f32) -> Self {
        Place { middle, r, wall, high, seen: 0, from: 0.0, times: 9, missed: 0, cut: false, above: false, flat: false, open: [true; 2] }
    }

    /// What a drone saw there, its middle known by so many metres: nobody has looked at it from the ground yet, and its edge is for him to find who goes there.
    pub fn from_above(middle: P, r: f32, wall: Option<[P; 2]>, high: f32, wrong: f32, now: u64) -> Self {
        Place { middle, r, wall, high, seen: now, from: (wrong / 0.06).clamp(4.0, 20.0), times: 1, missed: 0, cut: false, above: true, flat: wall.is_some(), open: [true; 2] }
    }

    /// Which of the ends of a wall is the right one for somebody who looks that way.
    fn right_end(ends: &[P; 2], way: f32) -> usize {
        usize::from(dot(sub(ends[1], ends[0]), right_of(way)) > 0.0)
    }

    /// Whether it stands before somebody at `at` who looks that way, not farther off than [`SIDE_M`].
    fn is_before(&self, at: P, way: f32) -> bool {
        let t = along(way);
        let Some(e) = self.wall else {
            let m = sub(self.middle, at);
            return dot(m, right_of(way)).abs() < self.r && (0.0..SIDE_M).contains(&dot(m, t));
        };
        let (a, b) = (dot(sub(e[0], at), right_of(way)), dot(sub(e[1], at), right_of(way)));
        a * b < 0.0 && (0.0..SIDE_M).contains(&dot(sub(on(e[0], sub(e[1], e[0]), a / (a - b)), at), t))
    }

    /// How far a wall stands from there.
    fn metres(&self, at: P) -> f32 {
        let Some(e) = self.wall else { return (far(sub(self.middle, at)) - self.r).max(0.0) };
        let run = sub(e[1], e[0]);
        far(sub(on(e[0], run, (dot(sub(at, e[0]), run) / dot(run, run).max(1e-3)).clamp(0.0, 1.0)), at))
    }

    /// The same flat thing seen twice, as one: an end where one saw past it is where it was seen last, else it goes on as far as anybody saw it go.
    fn with(self, was: &Place) -> Place {
        let nearer = self.from < was.from * 1.3;
        let (a, b) = if nearer { (self, *was) } else { (*was, self) };
        let (Some(p), Some(mut q)) = (a.wall, b.wall) else { return a };
        let run = sub(p[1], p[0]);
        let l = far(run).max(0.1);
        let (run, mut open) = ([run[0] / l, run[1] / l], b.open);
        if dot(sub(q[1], q[0]), run) < 0.0 {
            (q, open) = ([q[1], q[0]], [open[1], open[0]]);
        }
        let mut out = a;
        let mut ends = p;
        for (k, way) in [(0, -1.0), (1, 1.0)] {
            // So much farther out the other look saw it end, or go on.
            let more = dot(sub(q[k], p[k]), run) * way;
            let goes_on = more > 0.5 + 0.05 * b.from;
            if a.open[k] && !goes_on {
                continue;
            }
            if open[k] && more > -0.5 || more > 0.0 {
                (ends[k], out.open[k]) = (on(p[k], run, more * way), open[k]);
            }
        }
        (out.wall, out.middle, out.r) = (Some(ends), [(ends[0][0] + ends[1][0]) / 2.0, (ends[0][1] + ends[1][1]) / 2.0], far(sub(ends[1], ends[0])) / 2.0);
        (out.high, out.seen, out.cut) = (a.high.max(b.high.min(a.high + 0.3)), a.seen.max(b.seen), !out.open[1]);
        out
    }

    /// Its left and its right end across a line of sight from `at` that way, and how far before `at` it stands.
    fn across(&self, at: P, way: f32) -> (f32, f32, f32) {
        let (t, side) = (along(way), right_of(way));
        match self.wall {
            Some(ends) => {
                let e = ends.map(|e| dot(sub(e, at), side));
                // As far as the line of sight goes to it, or its nearer end where that passes it.
                let part = (-e[0] / if (e[1] - e[0]).abs() > 1e-3 { e[1] - e[0] } else { 1e-3 }).clamp(0.0, 1.0);
                (e[0].min(e[1]), e[0].max(e[1]), dot(sub(on(ends[0], sub(ends[1], ends[0]), part), at), t))
            }
            None => {
                let m = dot(sub(self.middle, at), side);
                (m - self.r, m + self.r, dot(sub(self.middle, at), t))
            }
        }
    }

    /// Whether it stands between somebody at `at` and what is that way.
    #[cfg(test)]
    fn hides(&self, at: P, way: f32) -> bool {
        let (left, right, ahead) = self.across(at, way);
        left < 0.0 && right > 0.0 && ahead > 0.0 && ahead < 4.5
    }
}

/// What a hiding place is worth beside that it hides from the danger, in metres it goes farther for it. All of these are assumed and not measured: that
/// a side counts as much as an open way of a quarter of a second at a run, the back a little more, for there it does not look; that what stands farther
/// off than this hides nothing worth it, for whoever comes there comes before it; and that the edge of the zone at its back is worth half a wall there:
/// hardly anybody lives out there for long, but for a while he can fire from there.
const SIDE_WORTH_M: f32 = 1.5;
const BACK_WORTH_M: f32 = 2.0;
const SIDE_M: f32 = 8.0;
const ZONE_OF_A_WALL: f32 = 0.5;
/// The edge is at its back if it is as near as the first of these, and is not if it is as far as the second; and so far inside it has to be.
const ZONE_BACK_M: [f32; 2] = [15.0, 45.0];
const ZONE_IN_M: f32 = 5.0;

/// How much the edge of a zone round `middle` is at the back of somebody at `at` whose danger is that way: 0 not at all, 1 right there.
pub fn zone_at_its_back(middle: P, r: f32, at: P, way: f32) -> f32 {
    let (m, back) = (sub(middle, at), along(way + PI));
    if far(m) > r - ZONE_IN_M {
        return 0.0;
    }
    let ahead = dot(m, back);
    let metres = ahead + (r * r - dot(m, m) + ahead * ahead).max(0.0).sqrt();
    ((ZONE_BACK_M[1] - metres) / (ZONE_BACK_M[1] - ZONE_BACK_M[0])).clamp(0.0, 1.0)
}

/// The ways of a quarter of all that is about, by which it is asked how much of it is hidden.
pub fn quarter(way: f32) -> impl Iterator<Item = f32> {
    (-4..=4).map(move |k| way + k as f32 * PI / 18.0)
}

/// So far to the left of the danger it looks: straight on it would stand behind its own head and shoulder.
const BESIDE_ITS_BACK: f32 = 0.14;
/// So far from the edge of a wide thing it stands: the camera behind the right shoulder just looks past, and the chest is hidden.
const EDGE_M: f32 = 0.24;
/// The same at a rock, which gets narrower upwards: over its shoulder one looks past it all the same.
const EDGE_OF_A_ROCK_M: f32 = 0.33;
/// From its own middle to the thing before it.
const CLOSE_M: f32 = 0.55;

/// Where to stand behind a place so that it is between the player and what is that way, close to its right end; and whether one has to crouch there.
pub fn spot_behind(p: &Place, way: f32, here: P) -> Option<(P, bool)> {
    // What is low and narrow at once hides nobody, and is mostly a piece of something it did not see whole.
    if p.high < 1.0 || p.r < 0.13 || p.high < 1.6 && p.r < 0.4 {
        return None;
    }
    let (t, side) = (along(way), right_of(way));
    let rock = p.wall.is_none() && p.r > 0.42;
    let low = p.high < if rock { 2.0 } else { 1.65 };
    if let Some(ends) = p.wall {
        // Only behind it: the danger has to be on the other side than where it was seen from.
        let run = sub(ends[1], ends[0]);
        let mut out = [run[1], -run[0]];
        let l = far(out).max(0.1);
        out = [out[0] / l, out[1] / l];
        if dot(out, sub(here, p.middle)) < 0.0 {
            out = [-out[0], -out[1]];
        }
        if dot(out, t) > -0.35 {
            return None;
        }
        // Where it may go on nobody leans out: that would be into it.
        let k = Place::right_end(&ends, way);
        if !p.open[k] {
            return None;
        }
        let end = ends[k];
        let inward = { let v = sub(p.middle, end); let l = far(v).max(0.1); [v[0] / l, v[1] / l] };
        // So far along the wall that its end stands [`EDGE_M`] to the right of the line to the danger, however aslant that is.
        let off = CLOSE_M + 0.1;
        let q = ((EDGE_M + off * dot(out, side)) / -dot(inward, side).min(-0.35)).clamp(0.1, p.r * 1.6);
        return Some((on(on(end, inward, q), out, off), low));
    }
    let aside = (p.r - if rock { EDGE_OF_A_ROCK_M } else { EDGE_M }).max(0.0);
    let deep = (p.r * p.r - aside * aside).sqrt().max(p.r * 0.75);
    Some((on(on(p.middle, side, aside), t, -(deep + CLOSE_M)), low))
}

/// All it remembers, and where it is among it by its own steps.
#[derive(Clone, Debug, Default)]
pub struct Covers {
    pub places: Vec<Place>,
    pub at: P,
    /// Metres it meant to go since what it saw last told it where it is.
    gone: f32,
    /// How its legs take it there, and how fast they have it now.
    pub legs: super::super::momentum::Legs,
    v: P,
    /// Whether a wall is told by its shape, and not by its width alone.
    pub flat: bool,
}

impl Covers {
    /// What an act did to where it stands. The keys and the published paces say it; what held it up is not known.
    /// `runs`: for so many steps its legs carry it at a run; after that the key for it does nothing.
    fn goes(&mut self, act: &[StepInput], heading: f32, stance: usize, steps: u32, runs: u32) {
        let (mut yaw, mut stance, mut left, mut runs) = (heading, stance, steps, runs);
        let mut held: &[String] = &[];
        let legs = self.legs;
        for s in act {
            let n = s.repeat.0.min(left);
            if n == 0 {
                break;
            }
            left -= n;
            let steadies = s.presses("1");
            if !s.has("LeftAlt") {
                yaw += s.dx as f32 * RAD_PER_COUNT * if steadies { 0.5 } else { 1.0 } * n as f32;
            }
            for (key, to) in [("c", 1), ("z", 2)] {
                if s.has(key) && !held.iter().any(|k| k == key) {
                    stance = if stance == to { 0 } else { to };
                }
            }
            held = &s.keys;
            let (ahead, aside) = (f32::from(s.has("w")) - f32::from(s.has("s")), f32::from(s.has("d")) - f32::from(s.has("a")));
            if legs.gathers {
                for _ in 0..n {
                    let pace = if ahead == 0.0 && aside == 0.0 {
                        0.0
                    } else if s.has("LeftControl") {
                        real::WALK
                    } else if s.has("LeftShift") && ahead > 0.0 && stance == 0 && !steadies && runs > 0 {
                        runs -= 1;
                        real::SPRINT_ARMED
                    } else {
                        real::SPEED[stance]
                    };
                    self.v = legs.next(self.v, along(yaw + aside.atan2(ahead)).map(|d| d * pace));
                    self.at = on(self.at, self.v, 1.0 / STEPS_PER_S as f32);
                    self.gone += far(self.v) / STEPS_PER_S as f32;
                }
                continue;
            }
            if ahead == 0.0 && aside == 0.0 {
                continue;
            }
            let metres = if s.has("LeftControl") {
                real::WALK * n as f32
            } else if s.has("LeftShift") && ahead > 0.0 && stance == 0 && !steadies {
                let ran = n.min(runs);
                runs -= ran;
                real::SPRINT_ARMED * ran as f32 + real::SPEED[0] * (n - ran) as f32
            } else {
                real::SPEED[stance] * n as f32
            };
            self.at = on(self.at, along(yaw + aside.atan2(ahead)), metres / STEPS_PER_S as f32);
            self.gone += metres / STEPS_PER_S as f32;
        }
    }

    /// With legs that gather speed and run out: which of the eight ways to go, as an angle from `first`, and for how many steps, to stand nearest to a place.
    pub(super) fn best_way_to(&self, to: P, first: f32, pace: f32, most: u32) -> (f32, u32, P) {
        let ends = |way: f32, steps: u32| {
            let (mut v, mut at) = (self.v, self.at);
            for k in 0..steps + 40 {
                v = self.legs.next(v, if k < steps { along(way).map(|d| d * pace) } else { [0.0; 2] });
                at = on(at, v, 1.0 / STEPS_PER_S as f32);
            }
            at
        };
        let all = (0..8).flat_map(|k| (0..=most).map(move |n| (first + k as f32 * PI / 4.0, n)));
        let costs = |(way, n): (f32, u32)| { let at = ends(way, n); (far(sub(at, to)) + 0.004 * n as f32, way, n, at) };
        all.map(costs).min_by(|a, b| a.0.total_cmp(&b.0)).map_or((first, 0, self.at), |b| (b.1, b.2, b.3))
    }

    /// Where its legs still take it from here, step by step, with no key held.
    pub(super) fn runs_out(&self) -> impl Iterator<Item = P> {
        let (legs, mut v, mut at) = (self.legs, if self.legs.gathers { self.v } else { [0.0; 2] }, [0.0; 2]);
        std::iter::repeat_with(move || {
            v = legs.next(v, [0.0; 2]);
            at = on(at, v, 1.0 / STEPS_PER_S as f32);
            at
        })
    }

    /// How fast its legs have it on a way already.
    pub(super) fn fast_along(&self, way: f32) -> f32 {
        if self.legs.gathers { dot(self.v, along(way)).max(0.0) } else { 0.0 }
    }

    /// Tests only: an act of somebody who stands.
    #[cfg(test)]
    pub(super) fn goes_for_a_test(&mut self, act: &[StepInput], heading: f32) {
        self.goes(act, heading, 0, 300, 300);
    }

    fn place_of(&self, u: &Upright, yaw: f32, now: u64) -> Place {
        let world = |p: P| on(on(self.at, right_of(yaw), p[0]), along(yaw), p[1]);
        let (ends, m, wide) = (u.ends.map(world), world(u.middle()), u.wide());
        let v = sub(m, self.at);
        let away = far(v).max(0.1);
        // Wider than any rock: a wall, seen from its face. Else it goes on behind what was seen of it by half its width.
        let wall = wide > 3.8;
        let r = (wide / 2.0).max(0.13);
        let middle = if wall { m } else { on(m, [v[0] / away, v[1] / away], r.min(1.8) * 0.9) };
        Place { middle, r, wall: wall.then_some(ends), high: u.high, seen: now, from: away, times: 1, missed: 0, cut: u.looks.shown[2] > DEPTH_W - 14, above: false, flat: false, open: [true; 2] }
    }

    fn place_of_wall(&self, w: &Wall, yaw: f32, now: u64) -> Place {
        let ends = w.thing.ends.map(|p| on(on(self.at, right_of(yaw), p[0]), along(yaw), p[1]));
        let open = w.ends_are.map(|e| e == End::Open);
        let mut p = Place { middle: [(ends[0][0] + ends[1][0]) / 2.0, (ends[0][1] + ends[1][1]) / 2.0], r: w.thing.wide() / 2.0, wall: Some(ends), high: w.thing.high, seen: now, from: 0.0, times: 1, missed: 0, cut: !open[1], above: false, flat: true, open };
        p.from = p.metres(self.at).max(0.1);
        p
    }

    /// After a look: what is there is written down or put right, and what should have been there and was not is forgotten.
    /// `people`: columns of the later picture where somebody stood in either of the two; `foe`: where one it saw a moment ago is.
    pub(super) fn looked(&mut self, seen: &Seen, yaw: f32, s: &Stood, now: u64, people: &[f32], foe: Option<P>) {
        // Somebody stands up from the ground as a trunk does, and what stops rounds does not run. As wide as he is and where he was, it is he.
        let nobody = |u: &Upright| u.wide() > 1.4 || people.iter().all(|x| *x < u.looks.shown[0] as f32 - 7.0 || *x > u.looks.shown[2] as f32 + 7.0);
        let is_he = |p: &Place| p.r < 0.7 && foe.is_some_and(|f| far(sub(f, p.middle)) < 2.0);
        // Of what stands close by at the rim of the picture one end is not known: where that goes on it would lean out into the wall.
        let whole = |u: &Upright| u.way().1 > 8.0 || u.looks.shown[0] > 14 && u.looks.shown[2] < DEPTH_W - 14;
        let all = |c: &Covers| -> Vec<Place> { seen.uprights.iter().filter(|u| u.stops && u.high > 0.95 && u.way().1 < 28.0 && whole(u) && nobody(u)).filter(|u| !c.flat || !is_part_of_a_wall(u, seen)).map(|u| c.place_of(u, yaw, now)).filter(|p| !is_he(p))
            .chain(seen.walls.iter().filter(|w| c.flat && w.thing.stops).map(|w| c.place_of_wall(w, yaw, now))).collect() };
        let mut news = all(self);
        // Things do not walk. If what it knows close by stands all to one side of where it should, it is not where it took itself to be: something held it up.
        if let Some(off) = self.is_beside(&news) {
            self.at = sub(self.at, off);
            news = all(self);
        }
        self.gone = 0.0;
        for p in &mut self.places {
            let v = sub(p.middle, self.at);
            let (aside, ahead) = (dot(v, right_of(yaw)), dot(v, along(yaw)));
            let back = s.back();
            let z = ahead + back[0];
            let x = (aside - back[1]) / z.max(0.1) * s.focal / 2.0 + DEPTH_W as f32 / 2.0;
            if ahead < 1.5 || z > 22.0 || !(30.0..DEPTH_W as f32 - 30.0).contains(&x) || news.iter().any(|n| same(n, p)) {
                continue;
            }
            // How far it is seen where it should stand, from the knees to the head.
            let horizon = DEPTH_H as f32 / 2.0 + s.focal / 2.0 * s.pitch.tan();
            let rows = ((horizon - 0.5 * s.focal / 2.0 / z * 2.0) as usize).max(4)..((horizon + 1.4 * s.focal / 2.0 / z) as usize).min(DEPTH_H - 4);
            let all: Vec<f32> = rows.flat_map(|y| (-1i32..=1).map(move |k| seen.depth[y * DEPTH_W + (x as i32 + k) as usize])).filter(|z| z.is_finite()).collect();
            if all.len() >= 10 && all.iter().filter(|d| **d > z + 1.5 + 0.12 * z).count() * 10 > all.len() * 7 {
                p.missed += 1;
            }
        }
        self.places.retain(|p| (p.missed == 0 || p.times > 2 && p.missed < 2) && !(p.times < 3 && is_he(p)));
        for n in news {
            match self.places.iter_mut().filter(|p| same(&n, p)).min_by(|a, b| far(sub(a.middle, n.middle)).total_cmp(&far(sub(b.middle, n.middle)))) {
                // From nearer it is known better.
                Some(p) if p.flat && n.flat => *p = Place { times: p.times + 1, missed: 0, ..n.with(p) },
                // A piece of a wall it knows says nothing new.
                Some(p) if p.flat => (p.seen, p.times, p.missed) = (now, p.times + 1, 0),
                Some(p) => {
                    let times = p.times + 1;
                    *p = if n.from < p.from * 1.3 { n } else { Place { seen: now, ..*p } };
                    (p.times, p.missed) = (times, 0);
                }
                None => self.places.push(n),
            }
        }
        if self.flat {
            // What was taken for something round before it was seen to be a piece of a wall.
            let walls: Vec<Place> = self.places.iter().filter(|p| p.flat).copied().collect();
            self.places.retain(|p| p.flat || !walls.iter().any(|w| same(p, w)));
        }
        let at = self.at;
        self.places.retain(|p| far(sub(p.middle, at)) < 70.0);
        if self.places.len() > 80 {
            self.places.sort_by(|a, b| b.seen.cmp(&a.seen));
            self.places.truncate(80);
        }
    }
}

impl Covers {
    /// The faces of what it has seen itself from the ground, half a metre apart, and whether each is a narrow thing.
    pub(super) fn has_seen(&self) -> Vec<(P, bool)> {
        let mut out = Vec::new();
        for p in self.places.iter().filter(|p| !p.above && p.metres(self.at) < 28.0) {
            if let Some([a, b]) = p.wall {
                let n = (far(sub(b, a)) / 0.5).ceil().max(1.0) as usize;
                out.extend((0..=n).map(|k| ([a[0] + (b[0] - a[0]) * k as f32 / n as f32, a[1] + (b[1] - a[1]) * k as f32 / n as f32], false)));
            } else {
                let v = sub(self.at, p.middle);
                out.push((on(p.middle, [v[0] / far(v).max(0.1), v[1] / far(v).max(0.1)], p.r), p.r < 0.6));
            }
        }
        out
    }

    /// What a drone saw to stand about, within reach of his feet: but for what he has seen himself, for that he knows better.
    pub(super) fn learns_from_above(&mut self, news: Vec<Place>, at: P) {
        self.places.retain(|p| !p.above);
        let mut news: Vec<Place> = news.into_iter().filter(|n| n.metres(at) < 45.0 && !self.places.iter().any(|p| same(n, p))).collect();
        news.sort_by(|a, b| a.metres(at).total_cmp(&b.metres(at)));
        news.truncate(60);
        self.places.extend(news);
    }

    /// By how much what was seen just now stands beside what it knows, if several say the same or the one right before it does.
    fn is_beside(&self, news: &[Place]) -> Option<P> {
        // It cannot be farther off than it went since it last knew: else that is another trunk like the one it knows.
        let most = (0.3 + 0.7 * self.gone).min(2.4);
        let along_one_line = |a: &Place, b: &Place| a.wall.zip(b.wall).is_some_and(|(p, q)| { let (u, v) = (sub(p[1], p[0]), sub(q[1], q[0])); dot(u, v) > 0.95 * far(u) * far(v) });
        let alike = |a: &Place, b: &Place| if a.flat || b.flat { a.flat && b.flat && along_one_line(a, b) } else { a.wall.is_some() == b.wall.is_some() && (a.r / b.r).max(b.r / a.r) < 2.2 && (a.high.min(2.0) - b.high.min(2.0)).abs() < 0.6 };
        let mut said: Vec<(P, f32)> = news.iter().filter(|n| n.from < 12.0).filter_map(|n| {
            // Of a wall one never sees the whole: its right end is what tells.
            let mark = |p: &Place| p.wall.map_or(p.middle, |e| e[1]);
            let was = self.places.iter().filter(|p| alike(n, p) && (n.wall.is_none() || !n.cut && !p.cut)).min_by(|a, b| far(sub(mark(a), mark(n))).total_cmp(&far(sub(mark(b), mark(n)))))?;
            let off = sub(mark(n), mark(was));
            (far(off) < most).then_some((off, n.from))
        }).collect();
        said.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (first, from) = *said.first()?;
        let agree: Vec<P> = said.iter().map(|s| s.0).filter(|o| far(sub(*o, first)) < 0.5).collect();
        let mean = [agree.iter().map(|o| o[0]).sum::<f32>() / agree.len() as f32, agree.iter().map(|o| o[1]).sum::<f32>() / agree.len() as f32];
        (far(mean) > 0.3 && (agree.len() * 2 > said.len().max(2) || from < 2.6)).then_some(mean)
    }
}

/// Most of its columns are those of something flat, and it stands there: a piece of a wall, or two of them round a corner.
fn is_part_of_a_wall(u: &Upright, seen: &Seen) -> bool {
    let columns = &seen.flat[u.looks.shown[0].min(seen.flat.len())..(u.looks.shown[2] + 1).min(seen.flat.len())];
    let near = |w: &Wall| {
        let (a, run) = (w.thing.ends[0], sub(w.thing.ends[1], w.thing.ends[0]));
        let part = (dot(sub(u.middle(), a), run) / dot(run, run).max(1e-3)).clamp(0.0, 1.0);
        far(sub(on(a, run, part), u.middle())) < 0.5 + 0.05 * u.way().1 + 0.3 * u.wide()
    };
    columns.iter().filter(|c| **c).count() * 10 > columns.len() * 6 && seen.walls.iter().any(|w| w.thing.stops && near(w))
}

/// The same thing seen again: as far apart as the depth may be wrong by.
fn same(a: &Place, b: &Place) -> bool {
    if a.flat && b.flat {
        // On one line, and one of them goes on where the other is.
        let (Some(p), Some(q)) = (a.wall, b.wall) else { return false };
        let (u, v) = (sub(p[1], p[0]), sub(q[1], q[0]));
        let (l, m) = (far(u).max(0.1), far(v).max(0.1));
        let t = [u[0] / l, u[1] / l];
        let off = |e: P| (dot(sub(e, p[0]), [t[1], -t[0]])).abs();
        let s = q.map(|e| dot(sub(e, p[0]), t));
        return dot(u, v).abs() > 0.95 * l * m && off(b.middle) < 0.5 + 0.05 * a.from.max(b.from) && s[0].min(s[1]) < l + 1.0 && s[0].max(s[1]) > -1.0;
    }
    if a.flat != b.flat {
        let (wall, other) = if a.flat { (a, b) } else { (b, a) };
        return other.r < 1.9 && wall.metres(other.middle) < 0.4 + 0.05 * other.from + 0.6 * other.r;
    }
    if let (Some(p), Some(q)) = (a.wall, b.wall) {
        return !a.cut && !b.cut && far(sub(p[1], q[1])) < 0.8 + 0.06 * a.from.max(b.from) || far(sub(a.middle, b.middle)) < 0.4 * (a.r + b.r) && dot(sub(p[1], p[0]), sub(q[1], q[0])).abs() > 0.9 * 4.0 * a.r * b.r;
    }
    far(sub(a.middle, b.middle)) < 0.7 + 0.06 * a.from.max(b.from) + 0.3 * a.r.min(b.r)
}

/// How it comes out from behind its cover to fire.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Out {
    /// It does not: it fights as it does in the open.
    #[default]
    Not,
    Steps,
    Leans,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Why {
    Settles,
    Hurt,
    Mends,
    Fights,
}

/// What it is about to do with its feet.
#[derive(Clone, Debug)]
enum Task {
    /// Looks about for cover, one heading after the other.
    Looks { left: Vec<f32>, way: f32, why: Why },
    /// On its way behind one.
    Goes { place: Place, way: f32, tries: u32, why: Why },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
    Loads,
    Heals,
}

/// It stands behind this one.
#[derive(Clone, Copy, Debug)]
struct Kept {
    place: Place,
    spot: P,
    way: f32,
    low: bool,
    /// Looked at again from close by; and how often it tried to.
    felt: bool,
    tried: u32,
    /// It has been told so once.
    known: bool,
    /// Until then it stays in, whoever is to be seen: it was hit.
    stays: u64,
    /// It loads or heals: which, until when at most, and the rounds it had when it began.
    busy: Option<(Busy, u64, u32)>,
    why: Why,
    since: u64,
    outs: u32,
    /// Those since nobody was about for a while: so often it fired at somebody and he still stands there.
    vain: u32,
    /// The way to whom it saw last, and when.
    at_whom: (f32, u64),
    /// Looks in a row at which nobody was to be seen, and whether the last picture was taken leaning out.
    waited: u32,
    leaned: bool,
    /// Where it stood when it last looked at it from close by, and how often it came out since then without anybody falling.
    felt_at: P,
    missed_outs: u32,
    /// How much farther than it was thought to be the edge seems to stand, by rounds that went nowhere; and how much farther it goes to look past it.
    wider: f32,
    peered: f32,
    /// By the camera on its chest it sees nobody from behind: so many steps aside it stands out there now, leaning, to the right or not; and since when not.
    stands_out: Option<(u32, bool)>,
    back_at: u64,
    /// How often in a row nobody was there.
    empty: u32,
    /// Where he stood when it last saw him from out there: the way, how far over level, when, and on which side of the edge that was.
    him: Option<(f32, f32, u64, bool)>,
}

/// The first picture of a pair, what was done after it, and how it stands then.
#[derive(Clone, Debug)]
struct Glimpse {
    frame: GameFrame,
    yaw: f32,
    stood: Stood,
    moved: Moved,
    /// Who was in that picture, by its columns at half size.
    people: Vec<f32>,
    /// It is the look from close behind its cover.
    feels: bool,
}

/// How it came out from behind its cover: what it took that for, at which side, and how far aside it believed the edge to be from where it stood.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CameOut {
    pub wall: bool,
    pub right: bool,
    pub edge: f32,
}

/// For the log and the counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Did {
    pub pairs: u32,
    pub refused: u32,
    pub ms: f32,
    /// Went behind something; for a rest, hit, to mend, in a fight.
    pub went: [u32; 4],
    pub came: u32,
    pub outs: u32,
    /// Those of them to the left.
    pub outs_left: u32,
    /// Looks spent behind something; and how often it stayed in because it was hit, loaded, healed and looked at the map there.
    pub kept: u32,
    pub stayed: u32,
    pub loads: u32,
    pub heals: u32,
    pub maps: u32,
    /// Went on to the next cover while another of its side fired.
    pub by_turns: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Behind {
    pub settles: bool,
    pub flees: bool,
    pub mends: bool,
    /// Whoever comes by gets it up from where it lies in wait, and behind something.
    pub rises: bool,
    /// What the last pair of pictures showed, for the log.
    pub fresh: Vec<Upright>,
    /// Its last act was one of these rules, for the log.
    pub moved: bool,
    pub out: Out,
    /// A place is worth more the more of its other sides are hidden too; and the next zone by the last map, in its own reckoning.
    pub sides: bool,
    zone: Option<(P, f32)>,
    /// It goes behind something near when a fight begins, not only when it is hit.
    pub seeks: bool,
    pub covers: Covers,
    pub did: Did,
    /// The last time it came out, for a drill that knows where the edge truly is.
    pub came_out: Option<CameOut>,
    /// The drill tells it where the cover is: it takes no pair.
    pub told: bool,
    task: Option<Task>,
    kept: Option<Kept>,
    glimpse: Option<Glimpse>,
    /// The next picture is needed whole, also by who is told all else; and whether the one it has is.
    pub needs_picture: bool,
    whole: bool,
    /// The last act, where it looked when it began, how it stood, when that was and for how many steps it could run.
    acted: Option<(Vec<StepInput>, f32, usize, u64, u32)>,
    /// Where the last one it saw or heard was: a place of its own reckoning, how far that was, when, and whether it saw him.
    foe: Option<(P, f32, u64, bool)>,
    /// Where and when it last looked all about for cover, and why the last pair said nothing.
    looked_at: Option<(P, u64)>,
    refused: Option<Refused>,
    /// So many looks for the end of a wall since it last looked all about.
    ends_tried: u32,
    /// Where it looked when it last stepped aside: if that said nothing, it tries once without a step.
    no_room: Option<f32>,
    /// The picture before a run that looks the same way at its end, and where it stood; and how often it ran against something on this way.
    ran: Option<(GameFrame, P)>,
    held: u32,
    stepped: u32,
    /// What was left of its health at the last look, and whether that act showed it to anybody.
    health: f32,
    showed: bool,
    /// Rounds at which loading changed nothing: the magazine is full.
    full: Option<u32>,
    /// Where it stood when the screen said that a car is near.
    cars: Vec<P>,
    /// Until then the danger is where it was hit from, whoever else is in the picture.
    flank: u64,
    /// How far it is before its feet, straight on, as its eye has it.
    pub(super) free: Option<f32>,
    /// How far it could walk in every way of its last look, each said from the way it looked.
    pub(super) ways: Vec<(f32, f32)>,
    /// Something stood right before it towards the danger, so far off, and where that ends on the right it did not see: the way, how far off, where it stood.
    before_it: Option<(f32, f32, P)>,
}

impl Behind {
    pub fn of(config: &super::super::BattleConfig) -> Self {
        Self::by_words(config, &on_trial)
    }

    /// The rules by the words of `BATTLE_TRY`, for a match and for a drill alike. `has`: whether a word is among them.
    pub fn by_words(config: &super::super::BattleConfig, has: &dyn Fn(&str) -> bool) -> Self {
        if !(config.close && config.official_screen && config.real) {
            return Behind::default();
        }
        let fights = !has("no-leans-out");
        let out = if !fights { Out::Not } else if has("steps-out") || !config.leans { Out::Steps } else { Out::Leans };
        Behind { settles: has("behind"), flees: has("to-cover"), mends: has("mends-behind"), rises: has("rises"), seeks: fights, out, covers: Covers { flat: !has("round-walls"), legs: super::super::momentum::Legs { gathers: config.inertia && !has("knows-no-legs") }, ..Covers::default() }, sides: !has("one-side"), ..Behind::default() }
    }

    pub fn any(&self) -> bool {
        self.settles || self.flees || self.mends || self.out != Out::Not
    }

    /// The next look says what two pictures tell of cover: that takes [`PAIR_MS`].
    pub fn compares(&self) -> bool {
        self.glimpse.is_some()
    }

    /// For a drill that tells it where it is, and what stands there.
    pub fn is_told(&mut self, at: P, place: Place) {
        (self.covers.at, self.covers.places, self.acted, self.told) = (at, vec![place], None, true);
    }

    /// Where it stands, by its own steps.
    /// Tests only: something stands there.
    #[cfg(test)]
    pub(super) fn knows(&mut self, place: Place) {
        self.covers.places.push(place);
    }

    /// It stands behind something and has looked at that from close by.
    pub fn is_hidden(&self) -> bool {
        self.kept.is_some_and(|k| k.felt)
    }

    /// Tests only: hidden behind something of its own.
    #[cfg(test)]
    pub(super) fn hides_for_a_test(&mut self) {
        let place = Place::told([0.0, 1.0], 0.5, None, 2.0);
        self.kept = Some(Kept { place, spot: [0.0; 2], way: 0.0, low: false, felt: true, tried: 0, known: true, stays: 0, busy: None, why: Why::Fights, since: 0, outs: 0, vain: 0, at_whom: (0.0, 0), waited: 0, leaned: false, felt_at: [0.0; 2], missed_outs: 0, wider: 0.0, peered: 0.0, stands_out: None, back_at: 0, empty: 0, him: None });
    }

    /// The danger it minds is somebody it has seen, not only heard.
    pub fn saw_him(&self) -> bool {
        self.foe.is_some_and(|f| f.3)
    }

    pub fn stands_at(&self) -> P {
        self.covers.at
    }

    /// It ran and sees what it saw.
    pub fn is_back_at(&mut self, at: P) {
        self.covers.at = at;
    }

    /// It goes behind something, looks for it, or is there.
    pub fn is_busy(&self) -> bool {
        self.task.is_some() || self.kept.is_some()
    }

    #[cfg(test)]
    pub fn has_a_task_for_a_test(&mut self) {
        self.task = Some(Task::Looks { left: vec![0.0], way: 0.0, why: Why::Fights });
    }

    /// Another way than the one on which it ran against something.
    pub(super) fn sets_out(&mut self, place: Place, way: f32, why: Why) {
        (self.held, self.stepped) = (0, 0);
        self.task = Some(Task::Goes { place, way, tries: 0, why });
    }

    /// It stands behind this already.
    fn keeps(&mut self, place: Place, way: f32, at: P, now: u64) {
        self.kept = Some(Kept { place, spot: at, way, low: false, felt: true, tried: 0, known: true, stays: 0, busy: None, why: Why::Fights, since: 0, outs: 0, vain: 0, at_whom: (0.0, 0), waited: 0, leaned: false, felt_at: [0.0; 2], missed_outs: 0, wider: 0.0, peered: 0.0, stands_out: None, back_at: 0, empty: 0, him: None });
        if let Some(k) = &mut self.kept {
            (k.since, k.why, k.felt_at) = (now, Why::Fights, at);
        }
    }

    /// Another rule has its feet now.
    pub fn leaves(&mut self) {
        (self.task, self.kept) = (None, None);
    }

    /// The map lies open: so far from where it stands is the middle of the next zone.
    pub fn knows_the_zone(&mut self, off: P, r: f32) {
        self.zone = Some((on(self.covers.at, off, 1.0), r));
    }

    /// Where he is whom it saw a moment ago.
    pub(super) fn seen_foe(&self, now: u64) -> Option<P> {
        self.foe.filter(|f| f.3 && now < f.2 + 120).map(|f| f.0)
    }

    /// Somebody was seen there from above.
    pub(super) fn foe_is_at(&mut self, at: P, when: u64) {
        if self.foe.is_none_or(|f| f.2 <= when) {
            self.foe = Some((at, far(sub(at, self.covers.at)), when, true));
        }
    }

    /// Somebody may be that way, far off: it looks about for something that stops rounds, goes behind the nearest and stays there. Whether it has set out.
    pub(super) fn gets_cover_from(&mut self, way: f32, now: u64) -> bool {
        if !self.any() || self.task.is_some() || self.looked_at.is_some_and(|(p, when)| far(sub(p, self.covers.at)) < 5.0 && now < when + 600) {
            return false;
        }
        self.task = Some(Task::Looks { left: vec![way + 1.4, way - 1.4, way], way, why: Why::Fights });
        self.ends_tried = 0;
        true
    }

    /// It has found nothing by itself, and its drone is up now: once more, by that.
    pub(super) fn seeks_again(&mut self, way: f32) {
        self.task = Some(Task::Looks { left: vec![way], way, why: Why::Fights });
        self.ends_tried = 0;
    }

    /// By the map it has come elsewhere than its keys said, somewhere since then: what it saw before stays where it is, what it saw since goes with it.
    pub(super) fn has_slid(&mut self, by: P, since: u64) {
        let stays: Vec<Place> = self.covers.places.iter().filter(|p| !p.above && p.seen <= since).copied().collect();
        self.covers.places.retain(|p| p.above || p.seen > since);
        self.is_moved_by(by);
        self.covers.places.extend(stays);
    }

    /// It stands elsewhere than it took itself to, and everything it has measured from there by itself is elsewhere as much.
    pub(super) fn is_moved_by(&mut self, by: P) {
        self.covers.at = on(self.covers.at, by, 1.0);
        for p in self.covers.places.iter_mut().filter(|p| !p.above) {
            p.middle = on(p.middle, by, 1.0);
            p.wall = p.wall.map(|e| e.map(|e| on(e, by, 1.0)));
        }
        if let Some(f) = self.foe.as_mut() {
            f.0 = on(f.0, by, 1.0);
        }
    }

    /// What it saw then is too old to fire at unseen.
    fn told_nothing_new(&self, when: u64, now: u64) -> bool {
        now.saturating_sub(when) > 75
    }

    /// From which way it hides behind something.
    /// How far off the nearest thing stands in this direction, of those it measured by its own steps not long ago.
    pub(super) fn stands_that_way(&self, way: f32, now: u64) -> Option<f32> {
        let at = self.covers.at;
        self.covers.places.iter().filter(|p| now.saturating_sub(p.seen) < 60 * STEPS_PER_S as u64).filter_map(|p| {
            let v = sub(p.middle, at);
            let far = far(v);
            let off = turn_between(way, v[0].atan2(v[1]));
            (off.abs() < 1.2 && (off.sin() * far).abs() < p.r + 0.3).then_some(if p.wall.is_some() { far } else { (far - p.r).max(1.0) })
        }).min_by(f32::total_cmp)
    }

    pub fn hides_from(&self) -> Option<f32> {
        self.kept.map(|k| k.way)
    }

    /// What it believes to stand behind: a wall, or something round.
    pub fn is_behind_a_wall(&self) -> Option<bool> {
        self.kept.map(|k| k.place.wall.is_some())
    }

    /// For the pictures of a drill: where it believes to be hidden, and from what.
    pub fn says(&self) -> String {
        let kept = self.kept.map(|k| (k.place.across(self.covers.at, k.way), k.place.r, k.place.high, k.low, k.felt, k.outs, k.waited, k.wider));
        let task = self.task.as_ref().map(|t| match t { Task::Looks { left, .. } => format!("looks {}", left.len()), Task::Goes { place, tries, why, .. } => format!("goes r {:.2} high {:.1} {:?} tries {tries} {why:?}", place.r, place.high, place.wall) });
        format!("at {:.1?} task {task:?} kept (left right ahead) r high low felt outs waited wider {kept:.2?} foe {:.1?} places {} refused {:?}", self.covers.at, self.foe, self.covers.places.len(), self.refused)
    }
}

/// Milliseconds a pair takes on the machine it plays on, for the game that does not wait: the middle of 240 looks was 50 to 74 with the machine at
/// other work as well.
pub const PAIR_MS: u32 = 65;
/// Shots farther off than this are none of its business unless it sees who fires: they do not bring it behind something and do not keep it there.
const NEAR_SHOT_M: f32 = 70.0;
/// Steps aside for a pair: 0.63 m.
const ASIDE: u32 = 4;
/// Steps it takes to lean so far that the eye is past the edge.
const LEANS: u32 = 5;
/// From so near the screen says that one could get into a car.
const CAR_M: f32 = 3.2;
/// So often it comes out at somebody from one place before it tries another. Who fell to it in a drill fell at the second time in the middle.
const MOST_VAIN: u32 = 6;
/// Steps it waits at most without a look while it loads or heals.
const PIECE: u32 = 10;
/// So far it goes for cover in a fight.
const NEAR_FIGHT_M: f32 = 9.0;

impl Survivor {
    /// For a drill: it has just heard a shot from there.
    pub fn has_heard_a_shot(&mut self, way: f32, metres: f32) {
        self.sounds.add(&super::super::hearing::Noise::known(NoiseKind::Shot, 0.0, metres), way, 0);
    }

    pub(super) fn how_it_stood(&self) -> Stood {
        Stood { third: self.third, chest: self.chest, stance: if self.lies { 2 } else { usize::from(self.low) }, pitch: self.pitch, focal: self.focal }
    }

    /// Before it decides: where the last act brought it, and what the two pictures say if that act was a step aside to look.
    pub(super) fn learns_of_cover(&mut self, frame: &GameFrame, signs: &Signs) {
        if !self.behind.any() {
            return;
        }
        if let Some((act, heading, stance, at, runs)) = self.behind.acted.take() {
            self.behind.covers.goes(&act, heading, stance, self.now.saturating_sub(at) as u32, runs);
        }
        if self.looks_from_above(frame) {
            // Nothing in this picture can be set beside one of its own.
            (self.behind.ran, self.behind.glimpse) = (None, None);
            return;
        }
        if let Some((before, at)) = self.behind.ran.take().filter(|_| !signs.map_open) {
            if still_there(&before, frame, &self.how_it_stood()) {
                // It ran and sees what it saw.
                (self.behind.covers.at, self.behind.held) = (at, self.behind.held + 1);
            }
        }
        let Some(g) = self.behind.glimpse.take() else { return };
        let stood = self.how_it_stood();
        if signs.map_open || stood.third != g.stood.third || stood.stance != g.stood.stance {
            return;
        }
        let begun = Instant::now();
        self.behind.did.pairs += 1;
        let seen = two_looks(&g.frame, frame, g.moved, &stood).and_then(|seen| match self.too_far_by(&seen, &g) {
            // It stands right behind this one, and sees it that much farther off: so much shorter was the step.
            Some(times) => Err(Refused::Short((100.0 / times) as u32)),
            None => Ok(seen),
        });
        match seen {
            Ok(seen) => {
                let mut people = self.people_shown();
                if let Moved::Aside(by) = g.moved {
                    // Whom the eye had at the first picture only: by so much he has moved in the picture since then, as far off as he is thought to be.
                    let far = self.danger().map_or(20.0, |d| d.1).max(4.0) + stood.back()[0];
                    people.extend(g.people.iter().map(|x| x - by * stood.focal / 2.0 / far));
                } else {
                    people.extend(&g.people);
                }
                let foe = self.behind.foe.filter(|f| f.3 && self.now < f.2 + 120).map(|f| f.0);
                self.behind.covers.looked(&seen, g.yaw, &stood, self.now, &people, foe);
                self.finds_itself_on_the_map(&seen, g.yaw);
                self.behind.fresh.clone_from(&seen.uprights);
                self.behind.refused = None;
                if let Some(mut kept) = self.behind.kept.filter(|_| g.feels) {
                    let before_it = seen.uprights.iter().any(|u| u.way().1 < 2.6 && u.ends[0][0] < 0.6 && u.ends[1][0] > -1.2);
                    if self.stands_before_it(&seen) || kept.tried > 1 && (kept.known || kept.place.times > 1 && before_it) {
                        // Told, or it was before; or something is there: from so near a low rock is easily taken for a bush, and from farther off it was
                        // solid more than once.
                        (kept.felt, kept.known, kept.felt_at) = (true, true, self.behind.covers.at);
                        self.behind.kept = Some(kept);
                    } else if kept.tried > 1 {
                        // Twice nothing solid right before it: it is not where it believes to be, or that was a bush. What it sees now is all it knows.
                        self.behind.leaves();
                        let now = self.now;
                        self.behind.covers.places.retain(|p| p.seen == now && !same(p, &kept.place));
                    }
                }
            }
            Err(why) => {
                self.behind.did.refused += 1;
                self.behind.refused = Some(why);
                // What it knows by its keys stays as it is, unless the pictures say that something stood in its way.
                let came = match why { Refused::Blocked => 0.0, Refused::Short(part) => part as f32 / 100.0, _ => 1.0 };
                if let Moved::Aside(by) = g.moved {
                    self.behind.covers.at = on(self.behind.covers.at, right_of(g.yaw), -by * (1.0 - came));
                }
                if let Some(kept) = self.behind.kept.as_mut().filter(|k| g.feels && k.tried > 1 && k.known) {
                    (kept.felt, kept.felt_at) = (true, self.behind.covers.at);
                } else if let Some(kept) = self.behind.kept.filter(|k| g.feels && k.tried > 1) {
                    // It cannot be told what stands before it here: to wait in the open for cover to work is worse than none.
                    self.behind.leaves();
                    self.behind.covers.places.retain(|p| !same(p, &kept.place));
                }
            }
        }
        self.behind.did.ms += begun.elapsed().as_secs_f32() * 1000.0;
    }

    /// In the look from close behind its cover: how many times as far from the camera as it stands that seems to be, if nothing is where it should be. A step
    /// that was cut short makes everything farther and wider by the same part.
    fn too_far_by(&self, seen: &Seen, g: &Glimpse) -> Option<f32> {
        let kept = self.behind.kept.filter(|_| g.feels && (self.third || self.chest))?;
        let back = g.stood.back()[0];
        let (left, right, ahead) = kept.place.across(self.behind.covers.at, g.yaw);
        let times = |u: &Upright| (u.middle()[1] + back) / (ahead + back).max(0.3);
        let before_it = seen.uprights.iter().filter(|u| u.stops && u.ends[0][0] < right + 0.4 && u.ends[1][0] > left - 0.4).map(times).min_by(f32::total_cmp)?;
        (1.25..3.5).contains(&before_it).then_some(before_it)
    }

    /// Something that stops rounds is right before it. Of sixty places where that was so the pair said it at five of six.
    fn stands_before_it(&self, seen: &Seen) -> bool {
        // Of a wall the middle may be far off to its left.
        let wall = |w: &Wall| w.thing.stops && Place::told(w.thing.middle(), 0.0, Some(w.thing.ends), 0.0).metres([0.0; 2]) < 1.6 && w.thing.ends[0][0] < 0.6 && w.thing.ends[1][0] > -1.2;
        self.behind.covers.flat && seen.walls.iter().any(wall) || seen.uprights.iter().any(|u| u.stops && u.way().1 < 2.6 && u.ends[0][0] < 0.6 && u.ends[1][0] > -1.2)
    }

    /// The columns of the picture at half its size where the eye has somebody.
    fn people_shown(&self) -> Vec<f32> {
        self.shown.iter().filter(|s| s.kind == SightKind::Person).map(|s| (DEPTH_W as f32 + self.focal * s.right.tan()) / 2.0).collect()
    }

    /// After it has decided.
    pub(super) fn remembers_its_steps(&mut self, act: &[StepInput], signs: &Signs, stance: usize) {
        if self.behind.any() && !self.flies_now() {
            self.behind.acted = Some((act.to_vec(), self.faces.or(signs.heading).unwrap_or(0.0), stance, self.now, self.own.can_run()));
        }
    }

    /// The way to whom it knows of, how far he is, and how many seconds ago it knew.
    pub(super) fn danger(&self) -> Option<(f32, f32, f32)> {
        let (at, _, when, _) = self.behind.foe?;
        let v = sub(at, self.behind.covers.at);
        Some((v[0].atan2(v[1]), far(v), (self.now - when) as f32 / STEPS_PER_S as f32))
    }

    /// That danger, if it is worth to be behind something for: whom it has seen, and who is near.
    fn near_danger(&self) -> Option<(f32, f32, f32)> {
        self.danger().filter(|d| d.2 < 12.0 && (d.1 < NEAR_SHOT_M || self.behind.foe.is_some_and(|f| f.3)))
    }

    /// `hit`: a round or something else has just taken of its health.
    fn minds_the_danger(&mut self, foe: Option<Sight>, yaw: f32, hit: bool) {
        // Hit behind its cover: not from where it looks. Whoever was heard just now on another side is the danger, whoever stands in the picture.
        // And in the open whoever was heard to fire is near enough, however far off he is, if it has just been hit.
        if hit && (foe.is_none() || self.behind.kept.is_some() && !self.behind.showed) {
            let hidden_from = self.behind.kept.map(|k| k.way);
            let elsewhere = self.sounds.beliefs(NoiseKind::Shot, self.now).into_iter().filter(|b| b.age < 1.5 && b.sure > 0.55 && hidden_from.is_none_or(|w| turn_between(b.at, w).abs() > 0.6)).min_by(|a, b| a.age.total_cmp(&b.age));
            if let Some(b) = elsewhere {
                self.behind.foe = Some((on(self.behind.covers.at, along(b.at), b.metres), b.metres, self.now, true));
                self.behind.flank = self.now + 75;
                return;
            }
        }
        let flanked = |player: &Self, at: f32| player.now < player.behind.flank && player.danger().is_some_and(|d| turn_between(d.0, at).abs() > 0.5);
        if let Some(foe) = foe.filter(|f| !flanked(self, yaw + f.right)) {
            let at = yaw + foe.right;
            let known = self.behind.foe.filter(|f| f.3 && self.now < f.2 + 240).map(|f| f.1);
            let away = self.heard_at(at).or(known).unwrap_or(Some(self.own.away()).filter(|m| *m < 80.0).unwrap_or(40.0).max(10.0));
            self.behind.foe = Some((on(self.behind.covers.at, along(at), away), away, self.now, true));
            return;
        }
        let near = |kind: NoiseKind, metres: f32| self.sounds.beliefs(kind, self.now).into_iter().filter(move |b| b.metres < metres && b.age < 4.0 && b.sure > 0.55);
        let all = near(NoiseKind::Shot, SHOTS_M).chain(near(NoiseKind::Steps, 45.0)).chain(near(NoiseKind::Reload, 40.0));
        if let Some(b) = all.min_by(|a, b| a.age.total_cmp(&b.age)) {
            let when = self.now - ((b.age * STEPS_PER_S as f32) as u64).min(self.now);
            // Whom it saw a moment ago it knows better than by the ear; and who shoots far off is no reason to forget who is near.
            let less = b.metres > NEAR_SHOT_M && self.near_danger().is_some();
            if !less && self.behind.foe.is_none_or(|f| when > f.2 + if f.3 { 45 } else { 0 }) {
                self.behind.foe = Some((on(self.behind.covers.at, along(b.at), b.metres), b.metres, when, false));
            }
        }
    }

    /// How many metres worse a spot is for what lies open of its left, its right and its back.
    fn open_sides(&self, spot: P, way: f32, low: bool) -> f32 {
        let tall = if low { 1.0 } else { 1.5 };
        let open = |way: f32| quarter(way).filter(|w| !self.behind.covers.places.iter().any(|p| p.high >= tall && p.is_before(spot, *w))).count() as f32 / 9.0;
        let zone = self.behind.zone.map_or(0.0, |(middle, r)| zone_at_its_back(middle, r, spot, way));
        SIDE_WORTH_M * (open(way - PI / 2.0) + open(way + PI / 2.0)) + BACK_WORTH_M * open(way + PI) * (1.0 - ZONE_OF_A_WALL * zone)
    }

    /// By the camera on its chest no pair says anything of what it stands right before, for that fills the picture. But how far it could walk in every way
    /// says it: in the middle nothing, and where that springs open there is the edge. None: nothing stands there. Of the right edge nothing may be known.
    fn stands_right_before_it(&self, yaw: f32, way: f32, known: Option<f32>) -> Option<(Place, f32, bool)> {
        /// Half as wide as the body that is asked to go there.
        const HALF: f32 = 0.34;
        let at = self.behind.covers.at;
        let ways: Vec<(f32, f32)> = self.behind.ways.iter().map(|(a, m)| (turn_between(way, yaw + a), *m)).collect();
        let deep = match known {
            Some(d) => d,
            None => ways.iter().filter(|w| w.0.abs() < 0.13).map(|w| w.1 * w.0.cos()).min_by(f32::total_cmp).filter(|d| (0.15..1.8).contains(d))?,
        };
        let open = |w: &(f32, f32)| w.1 * w.0.cos().max(0.05) > deep + 1.1 || w.1 > deep / w.0.cos().max(0.08) + 1.5;
        let edge = |a: f32| deep * a.tan() - HALF / a.cos();
        // The first open way beside one that is not, on either side.
        let side = |sign: f32| {
            let mut some: Vec<(f32, f32)> = ways.iter().filter(|w| w.0 * sign > -0.02 && w.0.abs() < 1.45).map(|w| (w.0 * sign, w.1)).collect();
            some.sort_by(|a, b| a.0.total_cmp(&b.0));
            let k = some.iter().position(open)?;
            (k > 0 && some[k].0 - some[k - 1].0 < 0.2).then(|| edge((some[k].0 + some[k - 1].0) / 2.0))
        };
        let (right, left) = (side(1.0), side(-1.0));
        let (t, aside) = (along(way), right_of(way));
        let (xr, xl) = (right.unwrap_or(4.0), -left.unwrap_or(4.0));
        if xr - xl < 0.26 {
            return None;
        }
        let point = |x: f32| on(on(at, t, deep), aside, x);
        let narrow = right.is_some() && left.is_some() && xr - xl < 1.1;
        let mut place = Place::told(on(point((xl + xr) / 2.0), t, if narrow { (xr - xl) / 2.0 } else { 0.0 }), (xr - xl) / 2.0, (!narrow).then(|| [point(xl), point(xr)]), 2.4);
        (place.open, place.flat, place.seen, place.from, place.times) = ([left.is_some(), right.is_some()], !narrow, self.now, deep, 2);
        Some((place, deep, right.is_some()))
    }

    /// Whom it fears is that way and something stands right before it there: that is its cover. It measures where it ends by a look past its right side.
    fn takes_what_stands_before_it(&mut self, yaw: f32, way: f32) -> Option<Vec<StepInput>> {
        let at = self.behind.covers.at;
        let asked = self.behind.before_it.take().filter(|(was, _, from)| turn_between(*was, way).abs() < 0.3 && far(sub(*from, at)) < 0.4);
        if asked.is_none() && turn_between(yaw, way).abs() > 0.25 {
            return None;
        }
        let (place, deep, ends) = self.stands_right_before_it(yaw, way, asked.map(|a| a.1))?;
        if !ends {
            if asked.is_some() {
                return None;
            }
            self.behind.before_it = Some((way, deep, at));
            let mut act = self.aim(turn_between(yaw, way + 0.72), -self.pitch);
            act.push(StepInput::wait(1));
            return Some(act);
        }
        self.behind.covers.places.retain(|p| !same(p, &place));
        self.behind.covers.places.push(place);
        self.behind.keeps(place, way, at, self.now);
        self.behind.did.came += 1;
        Some(Vec::new())
    }

    /// The nearest place to be hidden from what is that way.
    pub(super) fn hiding_place(&self, way: f32, reach: f32) -> Option<Place> {
        let at = self.behind.covers.at;
        let costs = |p: &Place| {
            let (spot, low) = spot_behind(p, way, at)?;
            let v = sub(spot, at);
            let metres = far(v);
            // Towards the danger is dearer than away from it, and to crouch than to stand; and where one of its own side is there is no room for two.
            (metres < reach).then_some(metres + self.crowds_there(spot) + if low { 1.5 } else { 0.0 } + 0.4 * dot(v, along(way)).max(0.0) + (0.28 - p.r).max(0.0) * 15.0 + if p.times < 2 && p.from > 14.0 { 2.0 } else { 0.0 } + if self.behind.sides { self.open_sides(spot, way, low) } else { 0.0 })
        };
        let car = |p: &Place| p.high < 1.75 && self.behind.cars.iter().any(|c| far(sub(p.middle, *c)) < CAR_M + p.r.min(2.0));
        self.behind.covers.places.iter().filter(|p| !car(p)).filter_map(|p| costs(p).map(|c| (c, *p))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
    }

    /// The next cover nearer to him, and more to the side of him than the one who covers: from two sides nothing hides him. Not nearer than a room's length.
    pub(super) fn place_ahead(&self, foe: P, other: P) -> Option<(Place, f32)> {
        const LEAST: f32 = 10.0;
        let at = self.behind.covers.at;
        let (him, me) = (sub(other, foe), sub(at, foe));
        let side = |p: P| turn_between(him[0].atan2(him[1]), p[0].atan2(p[1])).abs();
        let worth = |p: &Place| {
            let v = sub(foe, p.middle);
            let way = v[0].atan2(v[1]);
            let (spot, _) = spot_behind(p, way, at)?;
            let (goes, left) = (far(sub(spot, at)), far(sub(spot, foe)));
            let gains = far(me) - left + (side(sub(spot, foe)) - side(me)) * 8.0;
            (left > LEAST && (3.0..18.0).contains(&goes) && gains > 4.0 && p.times > 1).then_some((gains - goes * 0.4, way))
        };
        self.behind.covers.places.iter().filter_map(|p| worth(p).map(|(w, way)| (w, *p, way))).max_by(|a, b| a.0.total_cmp(&b.0)).map(|b| (b.1, b.2))
    }

    /// Where he is thought to be, in its own reckoning, and for how long he has not been seen or heard.
    pub(super) fn thinks_him_at(&self) -> Option<(P, f32)> {
        self.behind.foe.map(|f| (f.0, (self.now - f.2) as f32 / STEPS_PER_S as f32))
    }

    /// The way to the right end of a wall that would hide it from there, if it only knew where that ends; and how far that is.
    fn end_to_look_for(&self, way: f32, reach: f32) -> Option<(f32, f32)> {
        let at = self.behind.covers.at;
        let hides = |p: &&Place| p.flat && spot_behind(p, way, at).is_none() && spot_behind(&Place { open: [true; 2], ..**p }, way, at).is_some_and(|s| far(sub(s.0, at)) < reach);
        let p = self.behind.covers.places.iter().filter(hides).min_by(|a, b| a.metres(at).total_cmp(&b.metres(at)))?;
        let ends = p.wall?;
        let v = sub(ends[Place::right_end(&ends, way)], at);
        Some((v[0].atan2(v[1]), far(v)))
    }

    /// One step aside, with the picture before it kept: the next look will know how far everything is.
    pub(super) fn steps_to_look(&mut self, frame: &GameFrame, yaw: f32, right: bool, steps: u32) -> Vec<StepInput> {
        // It looks again when it stands: a picture taken as it runs out is one of another place.
        let (legs, fast) = (self.behind.covers.legs, real::SPEED[usize::from(self.low)]);
        let steps = if legs.gathers { legs.steps_for(steps as f32 * fast / STEPS_PER_S as f32, fast, 0.0) } else { steps };
        let came = legs.come(steps, fast, 0.0);
        self.behind.glimpse = Some(Glimpse { frame: frame.clone(), yaw, stood: self.how_it_stood(), moved: Moved::Aside(came * if right { 1.0 } else { -1.0 }), people: self.people_shown(), feels: false });
        self.behind.needs_picture = true;
        let mut act = vec![StepInput::hold(&[if right { "d" } else { "a" }], steps)];
        if legs.gathers {
            act.push(StepInput::wait(legs.runs_out(fast.min(steps as f32 * 0.2)) + 1));
        }
        act
    }

    /// The same without a step, where there is no room for one: down on its knees, or up again, and the eye is more than half a metre lower or higher.
    fn ducks_to_look(&mut self, frame: &GameFrame, yaw: f32) -> Vec<StepInput> {
        self.low = !self.low;
        let by = super::super::world::EYE[0] - super::super::world::EYE[1];
        self.behind.glimpse = Some(Glimpse { frame: frame.clone(), yaw, stood: self.how_it_stood(), moved: Moved::Up(if self.low { -by } else { by }), people: self.people_shown(), feels: false });
        self.behind.needs_picture = true;
        vec![StepInput::hold(&["c"], 1), StepInput::wait(9)]
    }

    /// The rules of cover, before all others that move the feet. None: nothing of it applies, and the rest goes on.
    pub(super) fn from_behind(&mut self, frame: &GameFrame, signs: &Signs, foe: Option<Sight>, yaw: f32) -> Option<Vec<StepInput>> {
        // Who is told all else gets a whole picture only where it asked for one.
        self.behind.whole = std::mem::take(&mut self.behind.needs_picture) || !self.told_all;
        if !self.behind.any() {
            return None;
        }
        let hit = signs.health_read && signs.health + 1.0 < self.behind.health;
        if signs.health_read {
            self.behind.health = signs.health;
        }
        self.minds_the_danger(foe, yaw, hit);
        self.behind.showed = false;
        if signs.mag.is_none() || self.indoors || self.hurry || !(self.third || self.chest) {
            (self.behind.task, self.behind.kept) = (None, None);
            return None;
        }
        let at = self.behind.covers.at;
        if signs.can_drive {
            // The screen says that a car stands here. Rounds go through it on this island: what is as low as a car and right here is no cover.
            let is_it = |p: &Place| p.high < 1.75 && far(sub(p.middle, at)) < CAR_M + p.r.min(2.0);
            if self.behind.cars.iter().all(|c| far(sub(*c, at)) > 1.0) {
                self.behind.cars.push(at);
            }
            self.behind.covers.places.retain(|p| !is_it(p));
            if self.behind.kept.is_some_and(|k| is_it(&k.place)) || matches!(&self.behind.task, Some(Task::Goes { place, .. }) if is_it(place)) {
                self.behind.leaves();
            }
        }
        if self.behind.kept.is_some_and(|k| far(sub(k.spot, at)) > 1.6) {
            self.behind.kept = None;
        }
        let danger = self.danger().filter(|d| d.2 < 12.0);
        if let Some(mut kept) = self.behind.kept {
            if kept.felt && !self.behind.told && self.behind.refused.is_none() {
                // Seen again it stands a little beside where it was thought to be.
                if let Some(p) = self.behind.covers.places.iter().filter(|p| same(p, &kept.place)).min_by(|a, b| far(sub(a.middle, kept.place.middle)).total_cmp(&far(sub(b.middle, kept.place.middle)))) {
                    // By a hand's breadth lower or narrower than it seemed before it is no reason to run from what has hidden it so far.
                    kept.place = Place { high: p.high.max(kept.place.high.min(p.high + 0.3)), r: if p.flat { p.r } else { p.r.max(kept.place.r.min(p.r + 0.12)) }, ..*p };
                }
            }
            if !self.behind.told && kept.felt && (far(sub(at, kept.felt_at)) > 1.0 || kept.missed_outs >= 3) {
                // From another side it looks otherwise, and rounds that go nowhere say that its edge is not where it is believed to be.
                (kept.felt, kept.tried, kept.missed_outs, kept.wider) = (false, 0, 0, 0.0);
            }
            // What is far off and was only heard keeps nobody there. For a rest every sound is a reason to stay where it is.
            let danger = if kept.why == Why::Settles { danger } else { self.near_danger() };
            let covered = |way: f32| { let (left, right, ahead) = kept.place.across(at, way); left < 0.0 && right > 0.0 && (0.0..4.5).contains(&ahead) };
            // He is round the corner, or his steps are close by.
            let comes = foe.is_some_and(|f| !covered(yaw + f.right)) || self.sounds.beliefs(NoiseKind::Steps, self.now).iter().any(|b| b.age < 1.0 && b.metres < 10.0 && b.sure > 0.55);
            if hit && !comes && self.behind.out != Out::Not {
                // Who comes out again at once at the same place is waited for. Not each time as long.
                let varied = (self.now.wrapping_mul(2_654_435_761) >> 9) % 20;
                kept.stays = self.now + 14 + varied + if signs.health < 45.0 { 15 } else { 0 };
                self.behind.did.stayed += 1;
            }
            if let Some((n, to_right)) = kept.stands_out.take() {
                return Some(self.stands_out_there(signs, yaw, foe, hit, kept, n, to_right));
            }
            if let Some((what, until, had)) = kept.busy {
                let done = match what { Busy::Loads => signs.mag.is_some_and(|m| m > had), Busy::Heals => signs.health >= 75.0 };
                if done || self.now >= until || comes && what == Busy::Heals {
                    if what == Busy::Loads && !done {
                        self.behind.full = signs.mag;
                    }
                    kept.busy = None;
                }
            }
            self.behind.kept = Some(kept);
            // The zone does not wait for who hides well, whoever fires far off; and what takes its health with nobody near may be the zone.
            let due = self.now.saturating_sub(self.map_at);
            // Hit where it is hidden from whom it sees: that may be the zone too.
            let hidden = kept.felt && !comes && hit && due > 300;
            let alone = hidden || foe.is_none() && (danger.is_none_or(|d| d.2 > 3.0) && due > 600 || due > 900 || hit && danger.is_none_or(|d| d.2 > 3.0) && due > 150);
            if kept.busy.is_none() && !comes && (alone || due > 1350) {
                self.map_at = self.now;
                self.behind.did.maps += 1;
                return Some(self.ask_map());
            }
            if signs.mag == Some(0) && kept.busy.is_none() {
                // The other gun is faster than a new magazine; and with no round in either there is nothing to stay for.
                if signs.spare == 0 || foe.is_some() || danger.is_some_and(|d| d.2 < 4.0) {
                    let heard = foe.and_then(|f| self.heard_at(yaw + f.right));
                    if let Some(key) = self.hands.changes(heard, self.now) {
                        return Some(press(key, 23));
                    }
                }
                if signs.spare == 0 {
                    self.behind.leaves();
                    return None;
                }
            }
            if let Some(f) = foe {
                // Another one, or one who was gone: not the one whom its rounds do not reach.
                let way = yaw + f.right;
                if self.now > kept.at_whom.1 + 45 || turn_between(way, kept.at_whom.0).abs() > 0.35 {
                    kept.vain = 0;
                }
                kept.at_whom = (way, self.now);
            }
            if danger.is_none_or(|d| d.2 > 6.0) {
                kept.vain = 0;
            }
            if kept.vain > MOST_VAIN {
                // Over its shoulder it sees him, but from here no round gets there: something stands between that it does not know.
                self.behind.leaves();
                self.behind.covers.places.retain(|p| !same(p, &kept.place));
                return None;
            }
            if self.lies && (foe.is_some() || danger.is_some()) {
                // It lay there and waited. Whom it sees it fires at from where it lies: to rise takes half a second. For whom it hears it gets up behind its cover.
                // Not through its own cover.
                let before_him = kept.felt && foe.is_some_and(|f| covered(yaw + f.right));
                if foe.is_some() && !before_him {
                    return None;
                }
                if !hit && !self.behind.rises && !before_him {
                    if !kept.felt {
                        self.behind.leaves();
                    }
                    return None;
                }
                let mut act = Vec::new();
                self.stand(&mut act);
                act.push(StepInput::wait(1));
                self.ducks_if(kept.low, &mut act);
                act.push(StepInput::wait(8));
                self.behind.needs_picture = true;
                return Some(act);
            }
            // Not while it pauses, loads or heals, unless he comes; and not to one side while it is fired at from another.
            let loads = kept.busy.is_some_and(|b| b.0 == Busy::Loads);
            let stays = loads || !comes && (self.now < kept.stays || kept.busy.is_some()) || self.now < self.behind.flank && foe.is_none_or(|f| danger.is_none_or(|d| turn_between(yaw + f.right, d.0).abs() > 0.5));
            let past = foe.is_some_and(|f| !covered(yaw + f.right));
            if past && !kept.felt && !stays && self.behind.out != Out::Not && signs.mag.is_some_and(|m| m > 0) {
                // He stands beside its cover, in plain sight: as in the open. The edge is measured when he is gone.
                self.behind.kept = Some(kept);
                return None;
            }
            // A wall that was seen to go on where it was to end is no place to come out at.
            let ends = kept.place.wall.is_none_or(|e| kept.place.open[Place::right_end(&e, kept.way)]);
            if ends && kept.felt && foe.is_some() && !stays && self.behind.out != Out::Not && signs.mag.is_some_and(|m| m > 0) {
                // He is there already without a lean: whoever sees by his chest fires as in the open.
                if let Some(act) = if self.chest { None } else { self.comes_out(signs, yaw, kept) } {
                    return Some(act);
                }
                // As in the open, for it believes to stand beyond the edge. If that goes on it looks again where the edge is.
                kept.missed_outs += u32::from(!past);
                self.behind.kept = Some(kept);
                return None;
            }
            if danger.is_none() && kept.why == Why::Settles && kept.felt {
                if self.hold == 0 {
                    return None;
                }
                self.hold -= 1;
            }
            if !hit && !comes && foe.is_none() && kept.busy.is_none() && signs.health > 60.0 && signs.mag.is_some_and(|m| m > 14) {
                if let Some((place, way)) = self.goes_while_another_covers() {
                    self.behind.did.by_turns += 1;
                    self.behind.kept = None;
                    self.behind.sets_out(place, way, Why::Fights);
                    return self.goes_on_with_it(frame, signs, yaw);
                }
            }
            return self.stays_behind(frame, signs, danger, yaw, kept, comes);
        }
        if self.chest && foe.is_none() && !self.lies && self.behind.out != Out::Not && !self.behind.told && (signs.mag.is_some_and(|m| m > 0) || signs.spare > 0) {
            if let Some(d) = self.near_danger().filter(|d| d.2 < 6.0) {
                match self.takes_what_stands_before_it(yaw, d.0) {
                    Some(act) if !act.is_empty() => return Some(act),
                    Some(_) => {
                        self.behind.task = None;
                        let kept = self.behind.kept?;
                        return self.stays_behind(frame, signs, danger, yaw, kept, false);
                    }
                    None => {}
                }
            }
        }
        // A fight that has begun, or a wound: behind the nearest thing that hides from there.
        // Shots are heard all over the island: only whom it has seen, or who is near, is worth it.
        let has_rounds = signs.mag.is_some_and(|m| m > 0) || signs.spare > 0;
        let fights = self.behind.seeks && has_rounds && self.near_danger().is_some_and(|d| d.2 < 6.0);
        // Who lies in wait and has not been hit is mostly not known to be there: to rise and to look about shows it to whoever only walks by.
        let fights = fights && (!self.lies || hit || self.behind.rises);
        let fights = fights && !self.has_him_first(foe, signs);
        let flees = self.behind.flees && signs.hurt && foe.is_none();
        let mends = self.behind.mends && danger.is_some_and(|d| d.2 < 10.0) && (signs.mag.is_some_and(|m| m < 12) && signs.spare > 0 || signs.health < 75.0 && signs.medkits > 0);
        if self.behind.task.is_none() && (fights || flees || mends) {
            let why = if flees { Why::Hurt } else if fights { Why::Fights } else { Why::Mends };
            let way = danger.map_or(yaw, |d| d.0);
            if let Some(place) = self.hiding_place(way, NEAR_FIGHT_M) {
                self.behind.did.went[why as usize] += 1;
                self.behind.sets_out(place, way, why);
            } else if fights && !self.behind.told && foe.is_none() && (!self.lies || self.behind.rises) && self.behind.looked_at.is_none_or(|(p, when)| far(sub(p, at)) > 5.0 || self.now > when + 600) {
                // Under fire there is time for one look, and none to get up from the ground for it: then it answers from there.
                self.behind.task = Some(Task::Looks { left: if hit { vec![way] } else { vec![way + 1.4, way - 1.4, way] }, way, why });
                self.behind.ends_tried = 0;
            }
        }
        // Two bursts and he still stands there: does something it has not seen stand before its own rifle?
        if self.behind.task.is_none() && self.behind.seeks && !self.lies && !self.behind.told && foe.is_some() && self.bursts.0 >= 2 && self.now < self.bursts.2 + 60 && self.behind.looked_at.is_none_or(|(p, when)| far(sub(p, at)) > 1.5 || self.now > when + 600) {
            (self.bursts.0, self.behind.ends_tried) = (0, 0);
            self.behind.task = Some(Task::Looks { left: vec![yaw], way: danger.map_or(yaw, |d| d.0), why: Why::Fights });
        }
        // Somebody in the picture and no cover yet: it answers, unless it is as good as there.
        let looks_once = matches!(&self.behind.task, Some(Task::Looks { left, why: Why::Fights, .. }) if left.len() < 2);
        if foe.is_some() && !looks_once && !matches!(&self.behind.task, Some(Task::Goes { why: Why::Fights, .. })) {
            self.behind.task = None;
            return None;
        }
        self.goes_on_with_it(frame, signs, yaw)
    }

    fn goes_on_with_it(&mut self, frame: &GameFrame, signs: &Signs, yaw: f32) -> Option<Vec<StepInput>> {
        if !matches!(&self.behind.task, Some(Task::Goes { .. })) {
            self.behind.held = 0;
        }
        match self.behind.task.take()? {
            Task::Looks { mut left, way, why } => {
                if self.has_glanced() {
                    // His drone has shown him what stands about: no steps aside, no turns.
                    left.clear();
                } else if !left.is_empty() && self.may_glance() {
                    self.behind.task = Some(Task::Looks { left, way, why });
                    return Some(self.begins_a_glance(yaw, way));
                }
                // Not where something behind it pushes the camera: up or down does not help there.
                if let Some(at) = self.behind.no_room.take().filter(|_| self.behind.refused.is_some_and(|r| r != Refused::Pushed)) {
                    if turn_between(yaw, at).abs() < 0.05 && self.behind.whole {
                        let act = self.ducks_to_look(frame, yaw);
                        self.behind.task = Some(Task::Looks { left, way, why });
                        return Some(act);
                    }
                }
                let Some(to) = left.last().copied() else {
                    self.behind.looked_at = Some((self.behind.covers.at, self.now));
                    let reach = if why == Why::Settles { 25.0 } else { NEAR_FIGHT_M + 3.0 };
                    let Some(place) = self.hiding_place(way, reach) else {
                        // A wall whose end it does not know: a look at that, and then one from a step or two nearer to it. Not with somebody before it.
                        let (to, metres) = self.end_to_look_for(way, reach).filter(|_| self.behind.ends_tried < 2 && self.shown.iter().all(|s| s.kind != SightKind::Person))?;
                        self.behind.ends_tried += 1;
                        self.behind.task = Some(Task::Looks { left: vec![to], way, why });
                        if self.behind.ends_tried < 2 || metres < 1.8 {
                            return self.goes_on_with_it(frame, signs, yaw);
                        }
                        let mut act = Vec::new();
                        self.stand(&mut act);
                        act.extend(self.aim(turn_between(yaw, to), -self.pitch));
                        act.push(StepInput::hold(&["w"], if metres > 2.4 { 8 } else { 4 }));
                        self.behind.needs_picture = true;
                        return Some(act);
                    };
                    self.behind.did.went[why as usize] += 1;
                    self.behind.task = Some(Task::Goes { place, way, tries: 0, why });
                    return self.goes_on_with_it(frame, signs, yaw);
                };
                let off = turn_between(yaw, to);
                let mut act = Vec::new();
                if off.abs() > 0.05 || self.pitch.abs() > 0.03 || self.lies {
                    self.stand(&mut act);
                    act.extend(self.aim(off, -self.pitch));
                    if self.lies || act.iter().any(|s| s.has("z")) {
                        act.push(StepInput::wait(14));
                    }
                    self.behind.needs_picture = true;
                } else if !self.behind.whole {
                    self.behind.needs_picture = true;
                    act.push(StepInput::wait(1));
                } else {
                    left.pop();
                    // To the left first: the camera stands to the right, and what is close before it is hidden by its own back least from there.
                    // Looking aside it steps away from the danger, not into what may stand between.
                    let off = turn_between(yaw, way);
                    let right = if off.abs() < 0.5 || why == Why::Settles { left.len() % 2 == 1 } else { off < 0.0 };
                    act = self.steps_to_look(frame, yaw, right, ASIDE);
                    self.behind.no_room = Some(yaw);
                }
                self.behind.task = Some(Task::Looks { left, way, why });
                Some(act)
            }
            Task::Goes { place, way, tries, why } => self.goes_behind(frame, place, way, tries, why, yaw),
        }
    }

    /// On to the spot behind a place, round it if it stands in the way.
    fn goes_behind(&mut self, frame: &GameFrame, place: Place, way: f32, tries: u32, why: Why, yaw: f32) -> Option<Vec<StepInput>> {
        let at = self.behind.covers.at;
        // What was seen of it since then is better.
        let place = self.behind.covers.places.iter().filter(|p| same(p, &place)).min_by(|a, b| far(sub(a.middle, place.middle)).total_cmp(&far(sub(b.middle, place.middle)))).copied().unwrap_or(place);
        let way = self.danger().filter(|d| d.2 < 6.0).map_or(way, |d| d.0);
        let (spot, low) = spot_behind(&place, way, at)?;
        if tries > 9 || self.behind.held > 2 {
            // It cannot be reached: something it does not see stands there.
            self.behind.covers.places.retain(|p| !same(p, &place));
            return None;
        }
        let v = sub(spot, at);
        let mut to = spot;
        let l = far(v).max(0.01);
        // The first of all it knows that stands in the way, this one too: past it on the side where it stands less in the way.
        let before = |p: &Place| {
            let (m, round) = (sub(p.middle, at), p.r.min(2.5) + 0.42);
            let (t, beside) = (dot(m, v) / l, (m[0] * v[1] - m[1] * v[0]) / l);
            let side = if beside > 0.0 { [-v[1] / l, v[0] / l] } else { [v[1] / l, -v[0] / l] };
            (p.wall.is_none() && l > 0.35 && t > 0.0 && t < l && beside.abs() < round - 0.1 && far(m) > 0.4).then(|| (t, on(p.middle, side, round + 0.25)))
        };
        if let Some(past) = self.behind.covers.places.iter().chain([&place]).filter(|p| same(p, &place) || far(sub(p.middle, spot)) > p.r + 0.4).filter_map(before).min_by(|a, b| a.0.total_cmp(&b.0)) {
            to = past.1;
        }
        let v = sub(to, at);
        let (metres, goes) = (far(v), v[0].atan2(v[1]));
        let last = to == spot;
        let mut act = Vec::new();
        if last && metres < 0.35 {
            self.behind.kept = Some(Kept { place, spot, way, low, felt: self.behind.told, tried: 0, known: self.behind.told, stays: 0, busy: None, why, since: self.now, outs: 0, vain: 0, at_whom: (0.0, 0), waited: 0, leaned: false, felt_at: at, missed_outs: 0, wider: 0.0, peered: 0.0, stands_out: None, back_at: 0, empty: 0, him: None });
            self.behind.did.came += 1;
            act.extend(self.aim(turn_between(yaw, if self.chest { way } else { way - BESIDE_ITS_BACK }), -self.pitch));
            let ducks = low != self.low;
            self.ducks_if(low, &mut act);
            self.behind.needs_picture = true;
            // The next picture is one of a pair: not while the eye still sinks.
            act.push(StepInput::wait(if ducks { 10 } else { 1 }));
            return Some(act);
        }
        self.stand(&mut act);
        // Held up by something it does not know: a little aside, and on.
        let held = std::mem::take(&mut self.behind.stepped);
        if self.behind.held > held {
            self.behind.stepped = self.behind.held;
            self.behind.task = Some(Task::Goes { place, way, tries: tries + 1, why });
            act.push(StepInput::hold(&[if held % 2 == 0 { "a" } else { "d" }], 8 + 8 * held));
            return Some(act);
        }
        self.behind.stepped = held;
        let off = turn_between(yaw, goes);
        let level = self.aim(off, -self.pitch);
        act.extend(level);
        if !self.behind.told && (off.abs() > 0.05 || self.low) {
            // First it looks where it goes: at the end of the run the picture says whether it ran at all.
            self.behind.needs_picture = true;
            self.behind.task = Some(Task::Goes { place, way, tries, why });
            act.push(StepInput::wait(1));
            return Some(act);
        }
        let runs = metres > 2.2;
        // With tired legs the way takes longer.
        let can = self.own.can_run().min(24) as f32;
        let fast = real::SPRINT_ARMED / STEPS_PER_S as f32;
        let steady = real::SPEED[0] / STEPS_PER_S as f32;
        let steps = if runs { (metres / fast).min(can) + ((metres - can * fast) / steady).max(0.0) } else { metres / steady };
        let steps = (steps.round() as u32).clamp(1, if runs { 24 } else { 40 });
        act.push(StepInput::hold(if runs { &["w", "LeftShift"] } else { &["w"] }, steps));
        self.meant = steps as f32 / STEPS_PER_S as f32 * if runs { real::SPRINT_ARMED } else { real::SPEED[0] };
        self.runs = Some(goes);
        if !self.behind.told {
            (self.behind.ran, self.behind.needs_picture) = (Some((frame.clone(), at)), true);
        } else if last && !runs {
            act.extend(turn(turn_between(goes, way - BESIDE_ITS_BACK), &[]));
        }
        (self.last_way, self.want) = (None, None);
        self.behind.task = Some(Task::Goes { place, way, tries: tries + 1, why });
        Some(act)
    }

    fn ducks_if(&mut self, low: bool, act: &mut Vec<StepInput>) {
        if self.low != low && !self.lies {
            act.push(StepInput::hold(&["c"], 1));
            self.low = low;
        }
    }

    /// Behind its cover with nobody in the picture: loads, heals, looks where the danger is, and keeps close to the edge.
    fn stays_behind(&mut self, frame: &GameFrame, signs: &Signs, danger: Option<(f32, f32, f32)>, yaw: f32, mut kept: Kept, comes: bool) -> Option<Vec<StepInput>> {
        let at = self.behind.covers.at;
        self.behind.did.kept += 1;
        let way = danger.filter(|d| d.2 < 10.0).map_or(kept.way, |d| d.0);
        if danger.is_none() && kept.why != Why::Settles && self.now > kept.since + 300 {
            // It is over.
            self.behind.kept = None;
            return None;
        }
        let Some((spot, low)) = spot_behind(&kept.place, way, at) else {
            // Not from there: another one, or away.
            self.behind.kept = None;
            if kept.place.flat {
                self.behind.looked_at = None;
            }
            return None;
        };
        (kept.way, kept.low) = (way, low);
        if let Some((Busy::Heals, ..)) = kept.busy {
            // A step would break it off. A look every third of a second says whether he comes.
            self.behind.kept = Some(kept);
            return Some(vec![StepInput::wait(PIECE)]);
        }
        let mut act = Vec::new();
        let v = sub(spot, at);
        if far(v) > 2.2 {
            self.behind.kept = None;
            self.behind.sets_out(kept.place, way, kept.why);
            return self.goes_on_with_it(frame, signs, yaw);
        }
        kept.spot = spot;
        kept.leaned = false;
        kept.waited += 1;
        if !comes && kept.waited < 3 && self.may_glance() {
            // Just come behind it: where its edges are and how high it is it says better than his own chest right before it.
            self.behind.kept = Some(kept);
            return Some(self.begins_a_glance(yaw, way));
        }
        // By the camera on its chest nothing of its own stands before the edge.
        let faces = if self.chest { way } else { way - BESIDE_ITS_BACK };
        let off = turn_between(yaw, faces);
        if off.abs() > 0.06 || self.pitch.abs() > 0.03 {
            act.extend(self.aim(off, -self.pitch));
        }
        if !kept.felt && act.is_empty() && !self.behind.whole {
            self.behind.needs_picture = true;
            self.behind.kept = Some(kept);
            return Some(vec![StepInput::wait(1)]);
        }
        if self.chest && !kept.felt && act.is_empty() {
            // So near before its chest no pair says anything. But its eye has how far it could walk: something stands right there, or nothing does.
            kept.tried += 1;
            let there = self.behind.free.is_some_and(|m| m < 2.0);
            if there || kept.known || kept.place.times > 1 && self.behind.free.is_none() {
                (kept.felt, kept.known, kept.felt_at) = (true, true, at);
            } else {
                self.behind.leaves();
                self.behind.covers.places.retain(|p| !same(p, &kept.place));
                return None;
            }
        }
        if !kept.felt && act.is_empty() {
            // One small step aside tells where its edge is: inwards, where it is hidden best and its own back does not stand before the edge.
            kept.tried += 1;
            self.behind.kept = Some(kept);
            // Where that said nothing it tries once more, without a step if it need not stay low.
            let act = if kept.tried > 1 && !kept.low && self.behind.refused != Some(Refused::Pushed) { self.ducks_to_look(frame, yaw) } else { self.steps_to_look(frame, yaw, false, 3) };
            if let Some(g) = &mut self.behind.glimpse {
                g.feels = true;
            }
            return Some(act);
        }
        // To the spot with small steps, without turning from the danger.
        let (aside, ahead) = (dot(v, right_of(faces)), dot(v, along(faces)));
        for (by, keys) in [(aside, ["a", "d"]), (ahead, ["s", "w"])] {
            if by.abs() > 0.13 {
                let steps = self.behind.covers.legs.steps_for(by.abs(), real::SPEED[usize::from(self.low)], 0.0);
                act.push(StepInput::hold(&[keys[usize::from(by > 0.0)]], steps.clamp(1, 14)));
            }
        }
        self.ducks_if(low, &mut act);
        self.behind.needs_picture = !kept.felt;
        self.behind.kept = Some(kept);
        let (mag, full) = (signs.mag.unwrap_or(0), if signs.single { 10 } else { 30 });
        // A magazine half full can wait until he has been gone for a moment, a wound until he has been gone for longer.
        let gone = |s: f32| danger.is_none_or(|d| d.2 > s);
        let pauses = self.now < kept.stays;
        // It does not see who comes: the longer nobody was there the longer until it looks again, and never quite as long.
        let varied = (self.now.wrapping_mul(2_654_435_761) >> 11) % 9;
        let looks_out = self.chest && self.behind.out != Out::Not && kept.felt && act.is_empty() && kept.busy.is_none() && !pauses && mag > 0 && danger.is_some() && (kept.back_at == 0 || self.now >= kept.back_at + [3, 8, 16, 30][kept.empty.min(3) as usize] + varied);
        let loads = mag * 3 < full * 2 && signs.spare > 0 && (mag == 0 || self.behind.full != Some(mag)) && (mag * 5 < full || gone(1.0) || pauses && mag * 2 < full);
        let heals = signs.health < 75.0 && signs.medkits > 0 && !comes && danger.is_none_or(|d| d.1 > 15.0) && (gone(3.0) || signs.health < 50.0);
        if kept.busy.is_some() {
            act.push(StepInput::wait(PIECE));
        } else if loads && kept.felt && !(heals && signs.health < 35.0 && mag > 0) {
            act.push(StepInput::hold(&["r"], 1));
            act.push(StepInput::wait(PIECE));
            // As long as the slowest of the guns takes; when it is done the number says so.
            kept.busy = Some((Busy::Loads, self.now + 125, mag));
            self.behind.did.loads += 1;
            self.behind.kept = Some(kept);
        } else if heals && kept.felt && act.is_empty() {
            act.push(StepInput::hold(&["7"], 1));
            act.push(StepInput::wait(PIECE));
            kept.busy = Some((Busy::Heals, self.now + u64::from(real::HEAL_STEPS) + 20, mag));
            self.behind.did.heals += 1;
            self.behind.kept = Some(kept);
        } else if let Some(out) = looks_out.then(|| self.looks_out_from(yaw, way, &mut kept)).flatten() {
            act = out;
            self.behind.kept = Some(kept);
        } else if !self.chest && act.is_empty() && kept.felt && self.behind.out != Out::Not && kept.waited % 5 == 4 && danger.is_some_and(|d| d.2 > 0.7) {
            // Nobody over its shoulder: a look past the edge, and at the next act it is back.
            self.behind.showed = true;
            let steps = self.behind.covers.legs.steps_for(kept.wider + kept.peered, real::SPEED[usize::from(self.low)], 0.0);
            // Farther the next time, but not without end: he may be behind a hill.
            kept.peered = if kept.peered > 0.6 { 0.0 } else { kept.peered + 0.25 };
            if self.behind.out == Out::Leans {
                kept.leaned = true;
                if steps > 0 {
                    act.push(StepInput { buttons: vec!["1".into()], ..StepInput::hold(&["d", "e"], steps) });
                }
                act.push(StepInput { buttons: vec!["1".into()], ..StepInput::hold(&["e"], 7) });
            } else {
                act.push(StepInput::hold(&["d"], 3 + steps));
            }
            self.behind.kept = Some(kept);
        } else if danger.is_none() && kept.felt {
            // Nobody known: it stays where it is and looks all about, a turn after the other.
            act.clear();
            // Flat on the ground: whoever comes from where nothing stands before it finds less of it.
            if !self.lies {
                (self.lies, self.low) = (true, false);
                act.push(StepInput::hold(&["z"], 1));
            }
            act.extend(turn(self.watches_its_side(yaw).unwrap_or(1.0), &[]));
            act.push(StepInput::wait(16));
        } else {
            act.push(StepInput::wait(if danger.is_some() { 5 } else { 12 }));
        }
        Some(act)
    }

    /// Out past the edge with the rifle at its shoulder, and it stays there till it has looked: behind its cover the camera on its chest sees nothing but that.
    fn looks_out_from(&mut self, yaw: f32, way: f32, kept: &mut Kept) -> Option<Vec<StepInput>> {
        let at = self.behind.covers.at;
        let (left, edge, ahead) = kept.place.across(at, way);
        if left > 0.35 || edge < -0.6 || !(0.0..4.5).contains(&ahead) {
            return None;
        }
        let clear = if self.behind.told { 0.16 } else { 0.24 } + kept.wider + kept.peered;
        let leans = self.behind.out == Out::Leans;
        let reach = if leans { lean::eye_goes(self.low)[0] } else { 0.0 };
        let (legs, fast) = (self.behind.covers.legs, real::SPEED[usize::from(self.low)]);
        let steps = |to_edge: f32| legs.steps_past(to_edge + clear - reach, fast, 0.0);
        let (by_right, by_left) = (steps(edge), steps(-left));
        let to_right = !(by_left <= by_right && by_left <= 1 && kept.outs % 3 == 2);
        let n = if to_right { by_right } else { by_left };
        if n > legs.steps_for(9.0 * fast / STEPS_PER_S as f32, fast, 0.0) {
            return None;
        }
        let ready = if leans { LEANS.max(n) } else { n.max(1) };
        let (out_key, lean_key) = if to_right { ("d", "e") } else { ("a", "q") };
        // Who stood there two seconds ago does so mostly still: then it comes out with its rifle on him and its finger bent.
        let him = kept.him.filter(|h| !self.behind.told_nothing_new(h.2, self.now) && h.3 == to_right && kept.empty == 0 && kept.outs > 0);
        let mut act = match him { Some((w, u, ..)) => self.aim(turn_between(yaw, w), u - self.pitch), None => self.aim(turn_between(yaw, way), -self.pitch) };
        for k in 0..ready {
            let keys = [if leans { lean_key } else { "" }, if k >= ready - n { out_key } else { "" }];
            act.push(StepInput { keys: keys.iter().filter(|k| !k.is_empty()).map(|k| k.to_string()).collect(), buttons: vec!["1".into()], ..Default::default() });
        }
        if him.is_some() && leans {
            let small = self.own.is_small(Some(self.danger().map_or(30.0, |d| d.1)));
            let mut burst = self.own.burst(false, small, if self.low { 0.8 } else { 1.0 });
            burst.pop();
            burst.iter_mut().for_each(|s| s.keys.push(lean_key.into()));
            act.extend(burst);
            kept.him = None;
        }
        kept.stands_out = Some((n, to_right));
        self.behind.showed = true;
        self.behind.came_out = Some(CameOut { wall: kept.place.wall.is_some(), right: to_right, edge: if to_right { edge } else { -left } });
        Some(act)
    }

    /// What its hands hold while it thinks: who stands out past an edge and leans goes on leaning.
    pub(super) fn leans_meanwhile(&self) -> StepInput {
        match self.behind.kept.and_then(|k| k.stands_out).filter(|_| self.behind.out == Out::Leans) {
            Some((_, to_right)) => StepInput { buttons: vec!["1".into()], ..StepInput::hold(&[if to_right { "e" } else { "q" }], 1) },
            None => StepInput::wait(1),
        }
    }

    /// It stands out past the edge and has looked: at whom it sees it fires, and then or if nobody is there it goes back.
    #[allow(clippy::too_many_arguments)]
    fn stands_out_there(&mut self, signs: &Signs, yaw: f32, foe: Option<Sight>, hit: bool, mut kept: Kept, n: u32, to_right: bool) -> Vec<StepInput> {
        let leans = self.behind.out == Out::Leans;
        let (back_key, lean_key) = if to_right { ("a", "e") } else { ("d", "q") };
        let (legs, fast) = (self.behind.covers.legs, real::SPEED[usize::from(self.low)]);
        let mut act = Vec::new();
        let has_rounds = signs.mag.is_some_and(|m| m > 0);
        if let Some(foe) = foe.filter(|_| has_rounds) {
            let over = self.hands.holds_over(self.danger().map_or(30.0, |d| d.1).clamp(5.0, 120.0)) + self.up_to_his_head(foe.up, self.danger().map(|d| d.1));
            kept.him = Some((yaw + foe.right, self.pitch + foe.up + over, self.now, to_right));
            act = self.aim(foe.right, foe.up + over);
            // With the rifle at its shoulder the hand is half as fast.
            act.iter_mut().for_each(|s| (s.dx, s.dy) = ((s.dx * 2).clamp(-super::super::MAX_DX, super::super::MAX_DX), (s.dy * 2).clamp(-super::super::MAX_DY, super::super::MAX_DY)));
            let away = self.danger().map_or(30.0, |d| d.1).clamp(5.0, 120.0);
            let small = self.own.is_small(Some(away));
            let mut burst = self.own.burst(signs.single, small && away > 45.0, if self.low { 0.8 } else { 1.0 });
            burst.pop();
            act.extend(burst);
            act.iter_mut().for_each(|s| {
                if leans {
                    s.keys.push(lean_key.into());
                }
                if !s.presses("1") {
                    s.buttons.push("1".into());
                }
            });
            self.behind.showed = true;
            (kept.vain, kept.outs, kept.empty) = (kept.vain + 1, kept.outs + 1, 0);
            self.behind.did.outs += 1;
            self.behind.did.outs_left += u32::from(!to_right);
            // Not hit, and with rounds left, it does not give him the time to come round.
            let goes_on = !hit && signs.mag.is_some_and(|m| m > 14) && signs.health > 45.0 && kept.outs % 3 != 0;
            if goes_on {
                kept.stands_out = Some((n, to_right));
                self.behind.kept = Some(kept);
                return act;
            }
        } else {
            kept.empty += 1;
            // Farther the next time, but not without end: he may be behind a hill, or its edge stands elsewhere.
            kept.peered = if kept.peered > 0.6 { 0.0 } else { kept.peered + 0.2 };
        }
        kept.leaned = false;
        kept.waited = 0;
        let was_out = dot(sub(self.behind.covers.at, kept.spot), right_of(kept.way)) * if to_right { 1.0 } else { -1.0 };
        let steps = legs.steps_for(was_out, fast, 0.0).clamp(u32::from(n > 0), if legs.gathers { 20 } else { 14 });
        if steps > 0 {
            act.push(StepInput::hold(&[back_key], steps));
        }
        if leans && steps < LEANS {
            act.push(StepInput::wait(LEANS + 1 - steps));
        }
        let all: u32 = act.iter().map(|s| s.repeat.0).sum();
        kept.back_at = self.now + u64::from(all);
        if hit {
            kept.stays = kept.back_at + 12;
        }
        if act.is_empty() {
            act.push(StepInput::wait(1));
        }
        self.behind.kept = Some(kept);
        act
    }

    /// He is in the picture over its shoulder. With the body hidden it aims so that the cross will lie on him once it is out, comes out, fires and is back.
    fn comes_out(&mut self, signs: &Signs, yaw: f32, mut kept: Kept) -> Option<Vec<StepInput>> {
        let shown = self.shown.iter().filter(|s| s.kind == SightKind::Person).min_by(|a, b| a.right.abs().total_cmp(&b.right.abs())).copied()?;
        let away = self.danger().map_or(30.0, |d| d.1).clamp(5.0, 120.0);
        let (right, up) = super::super::tactics::round_the_shoulder(shown.right, shown.up, self.pitch, away + BEHIND[0]);
        let way = yaw + right;
        let at = self.behind.covers.at;
        let (left, edge, ahead) = kept.place.across(at, way);
        if left > 0.35 || edge < -0.6 || !(0.0..4.5).contains(&ahead) {
            // He is well past the edge already: then as ever, and at the next look it is back where it is hidden.
            return None;
        }
        // If the rounds before went nowhere they went into the edge; and what it has only measured may stand a hand's breadth beside.
        let clear = if self.behind.told { 0.13 } else { 0.22 } + kept.wider;
        let low = self.low;
        let goes = lean::eye_goes(low)[0];
        let leans = self.behind.out == Out::Leans;
        let reach = if leans { goes } else { 0.0 };
        let (legs, fast) = (self.behind.covers.legs, real::SPEED[usize::from(low)]);
        let steps = |to_edge: f32| legs.steps_past(to_edge + clear - reach, fast, 0.0);
        // The other side of a narrow thing now and then; the camera stands on the right.
        let (by_right, by_left) = (steps(edge), steps(-left));
        let to_right = !(by_left <= by_right && by_left <= 1 && kept.outs % 3 == 2);
        let n = if to_right { by_right } else { by_left };
        if n > legs.steps_for(9.0 * fast / STEPS_PER_S as f32, fast, 0.0) {
            return None;
        }
        // The camera goes along: with the steps, and with the head as it leans.
        let shift = if to_right { legs.come(n, fast, 0.0) + if leans { 0.3 } else { 0.0 } } else { -legs.come(n, fast, 0.0) - if leans { 0.9 } else { 0.0 } } - if kept.leaned { 0.3 } else { 0.0 };
        (kept.waited, kept.leaned) = (0, false);
        self.behind.showed = true;
        let mut act = self.aim(right - (shift / away).atan(), up + self.hands.holds_over(away));
        let (out_key, back_key, lean_key) = if to_right { ("d", "a", "e") } else { ("a", "d", "q") };
        let held = |more: &[&str]| -> Vec<String> { more.iter().filter(|k| !k.is_empty()).map(|k| k.to_string()).collect() };
        let lean_key = if leans { lean_key } else { "" };
        let ready = if leans { LEANS.max(n) } else { n };
        // First the lean, and the steps with its end.
        for k in 0..ready {
            let goes = k >= ready - n;
            act.push(StepInput { keys: held(&[lean_key, if goes { out_key } else { "" }]), buttons: vec!["1".into()], ..Default::default() });
        }
        let small = self.own.is_small(Some(away));
        let mut burst = self.own.burst(signs.single, small && away > 45.0, if low { 0.8 } else { 1.0 });
        // The step without the rifle at its end is the way back.
        burst.pop();
        for s in &mut burst {
            s.keys.extend(held(&[lean_key]));
        }
        act.extend(burst);
        // Back to where it is hidden, also if it had gone out farther before to look.
        let was_out = dot(sub(at, kept.spot), right_of(way)) * if to_right { 1.0 } else { -1.0 };
        let n = legs.steps_for(legs.come(n, fast, 0.0) + was_out, fast, 0.0).min(if legs.gathers { 18 } else { 12 });
        if n > 0 {
            act.push(StepInput::hold(&[back_key], n));
        }
        act.push(StepInput::wait(if leans { 6u32.saturating_sub(n).max(1) } else { 1 }));
        (kept.outs, kept.vain) = (kept.outs + 1, kept.vain + 1);
        kept.missed_outs += 1;
        if kept.missed_outs > 1 {
            kept.wider = (kept.wider + 0.12).min(1.4);
        }
        self.behind.did.outs += 1;
        self.behind.did.outs_left += u32::from(!to_right);
        self.behind.came_out = Some(CameOut { wall: kept.place.wall.is_some(), right: to_right, edge: if to_right { edge } else { -left } });
        // Not twice at the same height, where the cover is high enough for both.
        if !kept.low && kept.outs % 2 == 0 {
            act.push(StepInput::hold(&["c"], 1));
            self.low = !self.low;
            act.push(StepInput::wait(3));
        }
        self.behind.kept = Some(kept);
        Some(act)
    }

    /// Inside the next zone it is to wait: behind something and not on its belly in the open.
    pub(super) fn waits_behind(&mut self, frame: &GameFrame, signs: &Signs, yaw: f32) -> Option<Vec<StepInput>> {
        if !self.behind.settles || self.indoors || !(self.third || self.chest) || self.behind.kept.is_some() || self.behind.task.is_some() {
            return None;
        }
        let at = self.behind.covers.at;
        let way = self.danger().filter(|d| d.2 < 60.0).map(|d| d.0).or_else(|| self.worst_way()).or(self.middle_way).unwrap_or(yaw);
        if let Some(place) = self.hiding_place(way, 25.0) {
            self.behind.did.went[Why::Settles as usize] += 1;
            self.behind.task = Some(Task::Goes { place, way, tries: 0, why: Why::Settles });
        } else if self.behind.looked_at.is_none_or(|(p, when)| far(sub(p, at)) > 8.0 || self.now > when + 1800) {
            self.behind.ends_tried = 0;
            self.behind.task = Some(Task::Looks { left: vec![yaw - PI / 2.0, yaw + PI, yaw + PI / 2.0, yaw], way, why: Why::Settles });
        }
        self.goes_on_with_it(frame, signs, yaw)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::cover_drills::{at_cover, Begins, How};
    use super::super::super::{BattleConfig, Level};
    use super::*;

    /// How far somebody as wide as he is could walk towards `a` before whom a thing stands from `left` to `right`, so deep before his feet.
    fn walks(a: f32, deep: f32, [left, right]: [f32; 2]) -> f32 {
        let hits = |beside: f32| { let (x, z) = (beside * a.cos(), -beside * a.sin()); let t = (deep - z) / a.cos(); (t > 0.0 && (left..right).contains(&(x + t * a.sin()))).then_some(t) };
        [-0.34f32, 0.0, 0.34].into_iter().filter_map(hits).fold(10.0, f32::min)
    }

    #[test]
    fn by_the_camera_on_its_chest_it_knows_what_it_stands_right_before_and_where_that_ends() {
        // So near that its left edge is in no look past the right one, and so far that both are in the first.
        for (deep, sides, both) in [(0.6, [-0.25, 0.22], false), (1.5, [-0.25, 0.22], true), (0.9, [-5.0, 0.3], false), (0.7, [-0.4, 1.8], false)] {
            let mut p = Survivor::of(&BattleConfig { ..BattleConfig::field() });
            p.now = 100;
            let looks = |p: &mut Survivor, yaw: f32| p.behind.ways = (0..super::super::super::senses::WAYS).map(|i| super::super::super::senses::way_by(i, 512.0)).map(|a| (a, walks(a + yaw, deep, sides))).collect();
            looks(&mut p, 0.0);
            let mut act = p.takes_what_stands_before_it(0.0, 0.0).expect("something stands there");
            if !act.is_empty() {
                // Its end is not in the picture: it turns there.
                let turned = act.iter().map(|s| s.dx).sum::<i32>() as f32 * RAD_PER_COUNT;
                assert!(turned > 0.5);
                looks(&mut p, turned);
                act = p.takes_what_stands_before_it(turned, 0.0).expect("and there it ends");
            }
            assert!(act.is_empty());
            let kept = p.behind.kept.expect("it keeps behind it");
            let (left, right, ahead) = kept.place.across([0.0; 2], 0.0);
            assert!((right - sides[1]).abs() < 0.12 + 0.1 * sides[1].abs() && ahead < 1.9, "{sides:?}: {right} {ahead}");
            // The left one it has right, or it says that it does not know it.
            assert_eq!(kept.place.open[0], both, "{deep} {sides:?}");
            assert!(!both || (left - sides[0]).abs() < 0.15 && kept.place.wall.is_none(), "{left}");
        }
        // Nothing stands there.
        let mut p = Survivor::of(&BattleConfig::field());
        p.behind.ways = (0..32).map(|i| (super::super::super::senses::way_by(i, 512.0), 10.0)).collect();
        assert!(p.takes_what_stands_before_it(0.0, 0.0).is_none());
    }

    #[test]
    fn by_the_camera_on_its_chest_it_comes_out_looks_fires_and_goes_back() {
        let (mut won, mut outs, mut n) = (0, 0, 0);
        for seed in 986_101..986_107 {
            let Ok(f) = at_cover(seed, BattleConfig::field(), Level::High, How::Leans, Begins { beside: 0.0, told: true, after_s: 0.0 }, |_, _| {}) else { continue };
            (won, outs, n) = (won + u32::from(f.won), outs + f.outs, n + 1);
        }
        assert!(n >= 5 && outs >= n && won * 2 >= n, "{won} of {n}, {outs} times out");
    }

    #[test]
    fn a_spot_behind_a_thing_is_hidden_and_close_to_its_right_edge() {
        let wall = |way: f32| Place::told([0.0, 0.0], 5.0, Some([on([0.0; 2], right_of(way), -5.0), on([0.0; 2], right_of(way), 5.0)]), 2.6);
        for k in 0..24 {
            let way = k as f32 * TAU / 24.0;
            for (name, p) in [("trunk", Place::told([3.0, 4.0], 0.25, None, 2.4)), ("rock", Place::told([-2.0, 7.0], 1.5, None, 1.3)), ("wall", wall(way)), ("wall aslant", wall(way + 0.6)), ("wall aslant", wall(way - 0.6))] {
                let here = on(p.middle, along(way), -6.0);
                let (spot, low) = spot_behind(&p, way, here).unwrap_or_else(|| panic!("{name} {k}"));
                assert!(p.hides(spot, way), "{name} {k}: {:?}", p.across(spot, way));
                let (_, right, ahead) = p.across(spot, way);
                assert!((0.15..0.45).contains(&right) && ahead > 0.4 && low == (name == "rock"), "{name} {k}: {right} {ahead}");
            }
            // On the side of the danger a wall hides nobody.
            assert!(spot_behind(&wall(way), way, on([0.0; 2], along(way), 6.0)).is_none());
        }
        assert!(spot_behind(&Place::told([0.0; 2], 0.5, None, 0.8), 0.0, [0.0, -3.0]).is_none(), "too low for anybody");
    }

    /// A wall as two pictures show it to somebody at the origin who looks north: its ends as he sees them.
    fn shown(ends: [P; 2], ends_are: [End; 2]) -> Seen {
        let thing = Upright { ends, high: 2.6, tall: 2.4, stops: true, looks: super::super::super::cover_sense::Texture { shown: [40, 0, 200, 200], columns: 160, ..Default::default() } };
        let mut flat = vec![false; DEPTH_W];
        flat[40..=200].fill(true);
        Seen { uprights: vec![thing], walls: vec![Wall { thing, ends_are }], flat, depth: vec![f32::NAN; DEPTH_W * DEPTH_H], ground: 1.0, ..Seen::default() }
    }

    const STANDS: Stood = Stood { third: true, chest: false, stance: 0, pitch: 0.0, focal: 512.0 };

    #[test]
    fn behind_a_part_of_a_wall_it_stands_at_its_true_end() {
        // The last so many metres of it, seen from three metres beside the end, at a slant to the danger.
        for wide in [1.2f32, 2.2, 3.4] {
            // More the other way, and it would stand on the danger's side of it.
            for slant in -4..=2 {
                let (end, run) = ([-3.0, 1.9], along(-PI / 2.0 + slant as f32 * 0.17));
                let mut edges = [true, false].map(|flat| {
                    let mut c = Covers { flat, ..Covers::default() };
                    c.looked(&shown([on(end, run, wide), end], [End::Cut, End::Open]), 0.0, &STANDS, 1, &[], None);
                    let [p] = c.places[..] else { panic!("{:?}", c.places) };
                    let (spot, _) = spot_behind(&p, 0.0, [0.0; 2]).unwrap();
                    sub(end, spot)[0]
                });
                assert!((0.15..0.45).contains(&edges[0]), "{wide} m at {slant}: {edges:?}");
                // Taken for something round it stood too far in for a lean.
                edges[1] = edges[1].abs();
                assert!(edges[1] > 0.6, "{wide} m at {slant}: {edges:?}");
            }
        }
    }

    #[test]
    fn it_goes_out_only_where_a_wall_is_known_to_end() {
        let ends = [[-6.0, 2.0], [-0.5, 2.0]];
        let of = |ends_are: [End; 2]| { let (mut p, ..) = behind_a_trunk(); p.behind.covers = Covers { flat: true, ..Covers::default() }; p.behind.covers.looked(&shown(ends, ends_are), 0.0, &STANDS, 1, &[], None); p };
        let p = of([End::Cut, End::Open]);
        assert!(p.hiding_place(0.0, 9.0).is_some_and(|w| w.wall.is_some()) && p.end_to_look_for(0.0, 9.0).is_none());
        for unknown in [End::Unknown, End::Cut] {
            let p = of([End::Open, unknown]);
            assert!(p.hiding_place(0.0, 9.0).is_none());
            // It looks there again.
            assert!(p.end_to_look_for(0.0, 9.0).is_some_and(|(way, m)| turn_between(way, (-0.5f32).atan2(2.0)).abs() < 0.01 && (m - 2.06).abs() < 0.01));
        }
        // Seen from the other side its left end is the right one.
        assert!(of([End::Open, End::Unknown]).behind.covers.places.iter().all(|w| spot_behind(w, PI, [-3.0, 6.0]).is_some()));
    }

    #[test]
    fn two_looks_at_one_wall_are_one_wall() {
        let mut c = Covers { flat: true, ..Covers::default() };
        // A round thing that was a piece of it, then its middle, then its right end, then all of it but that.
        c.places.push(Place { from: 5.0, ..Place::told([-3.0, 3.3], 0.3, None, 2.4) });
        for (ends, ends_are) in [([[-5.0, 3.0], [-3.0, 3.0]], [End::Unknown; 2]), ([[-3.4, 3.05], [-1.0, 3.0]], [End::Cut, End::Open]), ([[-7.0, 3.0], [-1.6, 3.0]], [End::Open, End::Unknown])] {
            c.looked(&shown(ends, ends_are), 0.0, &STANDS, 1, &[], None);
        }
        let [p] = c.places[..] else { panic!("{:?}", c.places) };
        let e = p.wall.unwrap();
        assert!((e[0][0] + 7.0).abs() < 0.1 && (e[1][0] + 1.0).abs() < 0.1 && p.open == [true; 2], "{p:?}");
        // It is seen to go on where it was to end.
        c.looked(&shown([[-4.0, 3.0], [2.0, 3.0]], [End::Unknown; 2]), 0.0, &STANDS, 2, &[], None);
        assert!(c.places.len() == 1 && !c.places[0].open[1] && (c.places[0].wall.unwrap()[1][0] - 2.0).abs() < 0.1, "{:?}", c.places);
    }

    #[test]
    fn of_two_places_it_takes_the_one_that_is_hidden_on_more_sides() {
        let trunk = |x: f32| Place::told([x, 2.0], 0.3, None, 2.4);
        let wall = |a: P, b: P| Place::told([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], far(sub(a, b)) / 2.0, Some([a, b]), 2.6);
        let takes = |sides: bool, off: f32, more: Vec<Place>, zone: Option<(P, f32)>| {
            let (mut p, ..) = behind_a_trunk();
            (p.behind.covers.at, p.behind.covers.places, p.behind.sides, p.behind.zone) = ([0.0; 2], [vec![trunk(-3.0), trunk(3.0 + off)], more].concat(), sides, zone);
            p.hiding_place(0.0, 12.0).unwrap().middle[0] > 0.0
        };
        // Along the danger's way: it hides the right side of the right trunk, and nobody from him.
        let beside = |off: f32| wall([5.0 + off, -4.0], [5.0 + off, 4.0]);
        assert!(!takes(false, 0.8, vec![beside(0.8)], None) && takes(true, 0.8, vec![beside(0.8)], None));
        assert!(!takes(true, 3.5, vec![beside(3.5)], None), "not at any price");
        // A wall at the back of one, the edge of the zone at the back of the other: the wall counts more, the zone more than nothing.
        let back = |x: f32| wall([x - 6.0, -4.0], [x + 6.0, -4.0]);
        assert!(takes(true, 0.8, vec![back(3.8 + 3.0)], None));
        // The left one has the edge twenty metres behind it; the right one stands so near to the edge that the zone will soon be over it.
        let zone = Some(([-30.0, 0.0], 34.0));
        assert!(takes(true, -0.3, vec![], None) && !takes(true, -0.3, vec![], zone));
        assert!(takes(true, -0.3, vec![back(2.7 + 3.0)], zone));
    }

    #[test]
    fn where_the_zone_will_be_over_it_its_edge_is_no_cover() {
        for (inside, at_its_back) in [(-20.0, 0.0), (3.0, 0.0), (10.0, 1.0), (30.0, 0.5), (60.0, 0.0)] {
            assert!((zone_at_its_back([0.0, 100.0 - inside], 100.0, [0.0; 2], 0.0) - at_its_back).abs() < 0.01, "{inside} m inside");
        }
        // The edge before it is not the edge at its back.
        assert_eq!(zone_at_its_back([0.0, 90.0], 100.0, [0.0; 2], PI), 0.0);
        // What the map says is where it stands by its own steps.
        let (mut p, ..) = behind_a_trunk();
        p.behind.covers.at = [7.0, -3.0];
        p.behind.knows_the_zone([10.0, 20.0], 50.0);
        assert_eq!(p.behind.zone, Some(([17.0, 17.0], 50.0)));
    }

    #[test]
    fn it_knows_where_its_steps_brought_it() {
        let mut c = Covers::default();
        // A turn to the right, a run, a step to the left, crouched back.
        let quarter = (PI / 2.0 / RAD_PER_COUNT / 4.0).round() as i32;
        let act = [StepInput { dx: quarter, repeat: Repeat(4), ..Default::default() }, StepInput::hold(&["w", "LeftShift"], 30), StepInput::hold(&["a"], 30), StepInput::hold(&["c"], 1), StepInput::hold(&["s"], 30)];
        c.goes(&act, 0.0, 0, 1000, 999);
        assert!((c.at[0] - (real::SPRINT_ARMED - real::SPEED[1])).abs() < 0.05 && (c.at[1] - real::SPEED[0]).abs() < 0.05, "{:?}", c.at);
        // What was cut short did not happen.
        c.at = [0.0; 2];
        c.goes(&act, 0.0, 0, 19, 999);
        assert!((c.at[0] - real::SPRINT_ARMED / 2.0).abs() < 0.05, "{:?}", c.at);
        // Its legs carry it for ten steps of the thirty at a run.
        c.at = [0.0; 2];
        c.goes(&act[..2], 0.0, 0, 1000, 10);
        assert!((c.at[0] - (real::SPRINT_ARMED + 2.0 * real::SPEED[0]) / 3.0).abs() < 0.05, "{:?}", c.at);
    }

    /// It stands behind a trunk with the danger straight before it, and has just looked at the map.
    fn behind_a_trunk() -> (Survivor, GameFrame, Signs) {
        let mut p = Survivor::of(&BattleConfig::official_close());
        (p.now, p.map_at) = (9000, 9000);
        let place = Place::told([0.0, 0.0], 0.45, None, 2.4);
        let (spot, low) = spot_behind(&place, 0.0, [0.0, -3.0]).unwrap();
        p.behind.is_told(spot, place);
        p.behind.kept = Some(Kept { place, spot, way: 0.0, low, felt: true, tried: 1, known: true, stays: 0, busy: None, why: Why::Fights, since: p.now, outs: 0, vain: 0, at_whom: (0.0, 0), waited: 0, leaned: false, felt_at: spot, missed_outs: 0, wider: 0.0, peered: 0.0, stands_out: None, back_at: 0, empty: 0, him: None });
        p.behind.foe = Some((on(spot, [0.0, 1.0], 30.0), 30.0, p.now, true));
        p.behind.health = 100.0;
        (p, GameFrame { width: 1024, height: 576, rgb: vec![90; 1024 * 576 * 3] }, Signs { health: 100.0, health_read: true, mag: Some(30), spare: 90, heading: Some(0.0), ..Signs::default() })
    }

    /// Looks one after the other, each as long after the last as the act before it takes; until `each` has seen enough.
    fn looks(p: &mut Survivor, frame: &GameFrame, signs: &mut Signs, mut each: impl FnMut(&mut Survivor, &mut Signs, Option<&[StepInput]>) -> (Option<Sight>, bool)) {
        let mut act: Option<Vec<StepInput>> = None;
        for _ in 0..2000 {
            let (foe, goes_on) = each(p, signs, act.as_deref());
            if !goes_on {
                return;
            }
            p.shown = foe.into_iter().collect();
            act = p.from_behind(frame, signs, foe, 0.0);
            p.now += 2 + act.as_ref().map_or(10, |a| a.iter().map(|s| u64::from(s.repeat.0)).sum());
        }
    }

    fn has(act: Option<&[StepInput]>, key: &str) -> bool {
        act.is_some_and(|a| a.iter().any(|s| s.has(key)))
    }

    const BEFORE_IT: Sight = Sight { kind: SightKind::Person, right: 0.12, up: 0.0 };

    #[test]
    fn who_fires_far_off_keeps_it_neither_from_the_map_nor_behind_its_cover() {
        let (mut p, frame, mut signs) = behind_a_trunk();
        let begun = p.now;
        let mut left = None;
        looks(&mut p, &frame, &mut signs, |p, _, _| {
            // The fight is over. Every other second a shot a hundred metres and more away.
            p.sounds.add(&super::super::super::hearing::Noise::known(NoiseKind::Shot, 0.0, 120.0), 0.8, p.now);
            if p.behind.kept.is_none() && left.is_none() {
                left = Some(p.now - begun);
            }
            (None, left.is_none() && p.now < begun + 3000)
        });
        assert!(left.is_some_and(|t| t < 30 * 25), "it stays: {left:?}");
        // And with somebody in the picture all the time, or heard near, the map is looked at all the same.
        for seen in [true, false] {
            let (mut p, frame, mut signs) = behind_a_trunk();
            let mut map = None;
            looks(&mut p, &frame, &mut signs, |p, _, act| {
                if !seen {
                    p.sounds.add(&super::super::super::hearing::Noise::known(NoiseKind::Shot, 0.0, 50.0), 0.0, p.now);
                }
                if has(act, "m") {
                    map = Some(p.now - begun);
                }
                // As if he fell each time and another came.
                p.behind.kept.iter_mut().for_each(|k| k.vain = 0);
                (seen.then_some(BEFORE_IT), map.is_none() && p.now < begun + 3000)
            });
            assert!(map.is_some_and(|t| t < 30 * 50), "seen {seen}: {map:?}");
        }
        // Something takes its health and nobody is near: the zone may be over it.
        let (mut p, frame, mut signs) = behind_a_trunk();
        (p.behind.foe, p.map_at) = (None, p.now - 200);
        signs.health = 95.0;
        assert!(has(p.from_behind(&frame, &signs, None, 0.0).as_deref(), "m"));
    }

    #[test]
    fn hit_it_stays_in_for_a_while_and_nobody_can_count_on_how_long() {
        let mut all = Vec::new();
        for k in 0..12u64 {
            let (mut p, frame, mut signs) = behind_a_trunk();
            (p.now, p.behind.foe) = (9000 + 7 * k, p.behind.foe.map(|f| (f.0, f.1, 9000 + 7 * k, true)));
            p.shown = vec![BEFORE_IT];
            assert!(has(p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0).as_deref(), "e"), "unhurt it comes out");
            signs.health = 60.0;
            let hit = p.now;
            let mut out = None;
            looks(&mut p, &frame, &mut signs, |p, _, act| {
                if has(act, "e") {
                    out = Some(p.now - hit);
                }
                (Some(BEFORE_IT), out.is_none() && p.now < hit + 300)
            });
            all.push(out.expect("it comes out again"));
        }
        let (least, most) = (all.iter().min().unwrap(), all.iter().max().unwrap());
        assert!(*least >= 14 && *most < 100 && most - least > 9, "{all:?}");
    }

    #[test]
    fn low_it_heals_behind_its_cover_a_piece_at_a_time_and_stops_when_he_comes() {
        for he_comes in [false, true] {
            let (mut p, frame, mut signs) = behind_a_trunk();
            (signs.health, signs.medkits) = (25.0, 2);
            let begun = p.now;
            let (mut presses, mut longest, mut out) = (0, 0, None);
            looks(&mut p, &frame, &mut signs, |p, signs, act| {
                presses += u32::from(has(act, "7"));
                longest = longest.max(act.filter(|_| !has(act, "e")).map_or(0, |a| a.iter().map(|s| s.repeat.0).sum()));
                if p.now > begun + 40 + u64::from(real::HEAL_STEPS) && !he_comes {
                    signs.health = 100.0;
                }
                if has(act, "e") || act.is_none() && p.now > begun && he_comes {
                    out = Some(p.now - begun);
                }
                // At his side, where the trunk hides nothing.
                (Some(if he_comes && p.now > begun + 80 { Sight { right: 1.2, ..BEFORE_IT } } else { BEFORE_IT }), out.is_none() && p.now < begun + 400)
            });
            assert!(presses == 1 && longest < 20, "{presses} times, {longest} steps without a look");
            let out = out.expect("it fights again");
            assert!(if he_comes { (80..130).contains(&out) } else { out > u64::from(real::HEAL_STEPS) }, "{he_comes}: {out}");
        }
    }

    #[test]
    fn it_loads_by_the_magazine_of_its_gun_and_only_when_that_changes_something() {
        let count = |single: bool, mag: u32, holds: u32| {
            let (mut p, frame, mut signs) = behind_a_trunk();
            (signs.single, signs.mag) = (single, Some(mag));
            (p.behind.foe.as_mut().unwrap().2, p.map_at) = (p.now - 60, p.now + 10_000);
            let (begun, mut loads, mut since) = (p.now, 0, 0);
            let mut longest = 0;
            looks(&mut p, &frame, &mut signs, |p, signs, act| {
                if has(act, "r") {
                    (loads, since) = (loads + 1, p.now);
                }
                longest = longest.max(act.map_or(0, |a| a.iter().map(|s| s.repeat.0).sum()));
                if since > 0 && p.now > since + 80 {
                    signs.mag = Some(holds);
                }
                (None, p.now < begun + 400 && p.behind.kept.is_some())
            });
            assert!(longest < 26, "{longest} steps without a look");
            loads
        };
        assert_eq!([count(true, 10, 10), count(true, 4, 10), count(false, 9, 30), count(false, 25, 25)], [0, 1, 1, 0]);
        // Of a magazine that never gets fuller it learns that once.
        assert_eq!(count(false, 16, 16), 1);
    }

    #[test]
    fn who_lies_in_wait_unhurt_stays_there() {
        for (hurt, foe, rises) in [(false, Some(BEFORE_IT), false), (false, None, false), (true, None, false), (false, None, true)] {
            let goes = hurt || rises;
            // Hit it goes to what it knows. For cover it does not know yet nobody gets up under fire.
            for known in [true, false] {
            let (mut p, frame, mut signs) = behind_a_trunk();
            p.behind.told = false;
            if !known {
                p.behind.covers.places.clear();
            }
            (p.behind.kept, p.lies, p.map_at) = (None, true, p.now);
            p.behind.covers.at = [0.0, -4.0];
            p.shown = foe.into_iter().collect();
            if foe.is_none() {
                p.sounds.add(&super::super::super::hearing::Noise::known(NoiseKind::Shot, 0.0, 40.0), 0.0, p.now);
            }
            (p.behind.foe, p.behind.rises) = (None, rises);
            signs.health = if hurt { 60.0 } else { 100.0 };
            let act = p.from_behind(&frame, &signs, foe, 0.0);
            let goes = goes && (known || rises);
            assert_eq!((act.is_some(), p.behind.task.is_some()), (goes, goes), "hurt {hurt} foe {} rises {rises} known {known}", foe.is_some());
            }
        }
    }

    #[test]
    fn it_goes_round_what_stands_in_its_way_and_knows_when_it_runs_against_something() {
        let (mut p, _, signs) = behind_a_trunk();
        (p.behind.told, p.behind.kept) = (false, None);
        let to = p.behind.covers.places[0];
        // Another trunk halfway, right on the line.
        p.behind.covers.at = [0.0, -8.0];
        p.behind.covers.places.push(Place::told([0.0, -4.5], 0.5, None, 2.4));
        let mut frame = GameFrame { width: 1024, height: 576, rgb: vec![90; 1024 * 576 * 3] };
        frame.rgb.chunks_mut(3).enumerate().for_each(|(i, p)| p.fill(40 + ((i % 1024 / 5 * 7919 + i / 1024 / 5 * 104_729) % 97) as u8));
        let turns = p.goes_behind(&frame, to, 0.0, 0, Why::Fights, 0.0).unwrap();
        let goes = turns.iter().map(|s| s.dx * s.repeat.0 as i32).sum::<i32>() as f32 * RAD_PER_COUNT;
        assert!((0.15..0.6).contains(&goes.abs()), "{goes}");
        let Some(Task::Goes { place, way, tries, why }) = p.behind.task.take() else { panic!() };
        let act = p.goes_behind(&frame, place, way, tries, why, goes).unwrap();
        assert!(act.iter().any(|s| s.has("LeftShift")));
        p.faces = Some(goes);
        p.remembers_its_steps(&act, &signs, 0);
        p.now += 30;
        p.learns_of_cover(&frame, &signs);
        assert_eq!((p.behind.covers.at, p.behind.held), ([0.0, -8.0], 1));
    }

    #[test]
    fn whoever_shot_it_from_the_side_is_answered_when_it_sees_him() {
        let (mut p, frame, signs) = behind_a_trunk();
        // Hit from there a moment ago, and there he stands before it.
        (p.behind.flank, p.shown) = (p.now + 75, vec![BEFORE_IT]);
        assert!(has(p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0).as_deref(), "e"));
        // Somebody else, and the one who fired stands at its side: not out past the edge to him.
        let (mut p, frame, signs) = behind_a_trunk();
        p.behind.foe = Some((on(p.behind.covers.at, [30.0, 0.0], 1.0), 30.0, p.now, true));
        (p.behind.flank, p.shown) = (p.now + 75, vec![BEFORE_IT]);
        assert!(!has(p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0).as_deref(), "e"));
    }

    #[test]
    fn rounds_at_one_who_fell_are_not_counted_against_the_next() {
        let (mut p, frame, signs) = behind_a_trunk();
        let begin = p.behind.kept.unwrap();
        // It has fired often at somebody who is gone now; two seconds later another one stands there.
        p.behind.kept = Some(Kept { vain: MOST_VAIN, at_whom: (0.1, p.now - 60), ..begin });
        p.shown = vec![BEFORE_IT];
        p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0);
        assert_eq!(p.behind.kept.map(|k| k.vain), Some(1));
        // The same one a moment later counts on.
        p.behind.kept = Some(Kept { vain: MOST_VAIN + 1, at_whom: (0.1, p.now - 10), ..begin });
        assert!(p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0).is_none() && p.behind.kept.is_none());
    }

    #[test]
    fn it_does_not_fire_into_its_own_cover_from_the_ground() {
        let (mut p, frame, signs) = behind_a_trunk();
        (p.lies, p.shown) = (true, vec![BEFORE_IT]);
        assert!(p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0).is_some() && !p.lies, "it gets up");
        let (mut p, frame, signs) = behind_a_trunk();
        let beside = Sight { right: 0.9, ..BEFORE_IT };
        (p.lies, p.shown) = (true, vec![beside]);
        assert!(p.from_behind(&frame, &signs, Some(beside), 0.0).is_none(), "whom nothing hides it fires at from where it lies");
    }

    #[test]
    fn who_stands_beside_its_cover_says_nothing_of_the_edge() {
        let beside = Sight { right: 0.9, ..BEFORE_IT };
        for felt in [true, false] {
            let (mut p, frame, signs) = behind_a_trunk();
            p.behind.kept.iter_mut().for_each(|k| k.felt = felt);
            // A little beside the spot, on his side.
            p.behind.covers.at[0] += 0.8;
            for _ in 0..5 {
                p.shown = vec![beside];
                assert!(p.from_behind(&frame, &signs, Some(beside), 0.0).is_none(), "felt {felt}: as in the open");
                p.now += 10;
            }
            assert_eq!(p.behind.kept.map(|k| (k.felt, k.missed_outs)), Some((felt, 0)));
        }
    }

    #[test]
    fn what_held_it_on_one_way_is_not_counted_on_the_next() {
        let (mut p, frame, signs) = behind_a_trunk();
        p.behind.leaves();
        (p.behind.held, p.behind.covers.at) = (3, [1.5, -3.0]);
        assert!(p.from_behind(&frame, &signs, None, 0.0).is_some());
        assert!(p.behind.held == 0 && p.behind.covers.places.len() == 1, "the place is still there");
    }

    #[test]
    fn hit_behind_its_cover_by_nobody_it_knows_it_looks_at_the_map() {
        let (mut p, frame, mut signs) = behind_a_trunk();
        (p.map_at, p.shown, signs.health) = (p.now - 400, vec![BEFORE_IT], 92.0);
        assert!(has(p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0).as_deref(), "m"));
    }

    #[test]
    fn where_no_round_gets_through_it_does_not_stay_for_ever() {
        let (mut p, frame, mut signs) = behind_a_trunk();
        let mut outs = 0;
        looks(&mut p, &frame, &mut signs, |p, _, act| {
            outs += u32::from(has(act, "e"));
            p.map_at = p.now;
            (Some(BEFORE_IT), p.behind.kept.is_some() && outs < 40)
        });
        assert!((5..12).contains(&outs) && p.behind.covers.places.is_empty(), "{outs}");
    }

    #[test]
    fn hit_from_the_side_it_minds_who_fired_from_there() {
        let (mut p, frame, mut signs) = behind_a_trunk();
        p.shown = vec![BEFORE_IT];
        p.sounds.add(&super::super::super::hearing::Noise::known(NoiseKind::Shot, 0.0, 40.0), 1.6, p.now);
        signs.health = 60.0;
        let act = p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0);
        assert!(!has(act.as_deref(), "e") && p.danger().is_some_and(|d| (d.0 - 1.6).abs() < 0.2), "{:?}", p.danger());
        let way = p.behind.kept.map(|k| k.way).or(match &p.behind.task { Some(Task::Goes { way, .. }) => Some(*way), _ => None });
        assert!(way.is_some_and(|w| (w - 1.6).abs() < 0.2), "{way:?}");
    }

    #[test]
    fn what_can_be_driven_away_is_no_cover() {
        let (mut p, frame, mut signs) = behind_a_trunk();
        let at = p.behind.covers.at;
        let low = Place::told([at[0], at[1] + 1.4], 0.9, None, 1.4);
        p.behind.covers.places.push(low);
        p.behind.kept.as_mut().unwrap().place = low;
        signs.can_drive = true;
        p.from_behind(&frame, &signs, None, 0.0);
        assert!(!p.behind.covers.places.contains(&low) && p.behind.covers.places.len() == 1 && p.behind.kept.is_none_or(|k| k.place != low));
        // Seen again from farther off it is still the car.
        p.behind.covers.places = vec![low];
        p.behind.covers.at = [at[0], at[1] - 5.0];
        assert!(p.hiding_place(0.0, 12.0).is_none());
    }

    #[test]
    fn who_stands_there_is_no_cover() {
        // Somebody nine metres before it, and a post beside him: what the sense takes for solid is written down, but not he.
        use super::super::super::cover_drills::{place, stood};
        let mut taken = 0;
        for seed in 3000..3030 {
            let mut b = place(seed, BattleConfig::official_close());
            let me = b.player().clone();
            let (x, z) = (me.x + 9.0 * me.yaw.sin(), me.z + 9.0 * me.yaw.cos());
            if !b.free(x, z) || !b.straight((me.x, me.z), (x, z)) {
                continue;
            }
            b.stand(1, (x, z), 0);
            (b.fighters[1].alive, b.fighters[1].armed, b.fighters[1].yaw) = (true, false, me.yaw + PI);
            b.fighters[1].stays_put();
            b.act_unseen(&[StepInput::wait(4)]).unwrap();
            let before = b.frame();
            b.act_unseen(&[StepInput::hold(&["d"], 4)]).unwrap();
            let (after, me) = (b.frame(), b.player().clone());
            let Ok(seen) = two_looks(&before, &after, Moved::Aside(0.627), &stood(&b)) else { continue };
            let he = &b.fighters[1];
            let at = { let (dx, dz) = (he.x - me.x, he.z - me.z); [dx.hypot(dz) * (dx.atan2(dz) - me.yaw).sin(), dx.hypot(dz) * (dx.atan2(dz) - me.yaw).cos()] };
            let column = (DEPTH_W as f32 + stood(&b).focal * (at[0] - 0.3) / (at[1] + 2.7)) / 2.0;
            let written = |people: &[f32], foe: Option<P>| { let mut c = Covers::default(); c.looked(&seen, 0.0, &stood(&b), 1, people, foe); c.places.iter().filter(|p| p.r < 0.7 && far(sub(p.middle, at)) < 1.0).count() };
            taken += written(&[], None);
            assert_eq!([written(&[column], None), written(&[], Some(at))], [0, 0], "seed {seed}");
        }
        println!("without his place he was written down {taken} times");
        assert!(taken > 0, "nothing was asked");
    }

    #[test]
    fn without_a_round_in_either_gun_it_leaves() {
        let (mut p, frame, mut signs) = behind_a_trunk();
        (signs.mag, signs.spare) = (Some(0), 0);
        p.shown = vec![BEFORE_IT];
        assert!(p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0).is_none() && p.behind.kept.is_none() && p.behind.task.is_none());
        p.now += 5;
        assert!(p.from_behind(&frame, &signs, Some(BEFORE_IT), 0.0).is_none() && p.behind.task.is_none(), "and does not come back");
    }

    #[test]
    fn the_other_gun_comes_before_a_new_magazine() {
        use super::super::super::cover_drills::set_at_cover;
        use super::super::super::kit::Piece;
        use super::super::super::senses::Numb;
        let mut seen = 0;
        for seed in 3000..3006 {
            let Ok((mut b, cover)) = set_at_cover(seed, BattleConfig::official_close(), Level::Low, Begins { beside: 0.0, told: true, after_s: 0.0 }) else { continue };
            b.fighters[0].mag = 0;
            b.fighters[0].kit.other = Some(Piece { gun: 0, mag: 30, parts: Default::default() });
            b.fighters[1].armed = false;
            let mut p = Survivor::of(&b.config);
            p.has_heard_a_shot(b.player().yaw, 40.0);
            while b.step < 40 && !b.fighters[0].kit.second {
                p.behind.is_told([b.player().x, b.player().z], cover.place);
                let until = b.step + 1;
                play_on(&mut b, &mut p, &mut Numb, until, Told { people: true, things: true, ways: true, sounds: true }, false).unwrap();
            }
            assert!(b.fighters[0].kit.second && b.player().reload_left == 0, "seed {seed}: {}", p.behind.says());
            seen += 1;
        }
        assert!(seen > 3);
    }

    #[test]
    fn the_step_is_taken_back_only_if_the_pictures_say_so() {
        let plain = |v: u8| GameFrame { width: 1024, height: 576, rgb: vec![v; 1024 * 576 * 3] };
        // Lines and dots: something to tell a step by, or that there was none.
        let mut marks = plain(90);
        for (i, p) in marks.rgb.chunks_mut(3).enumerate() {
            let (x, y) = (i % 1024 / 5, i / 1024 / 5);
            p.fill(40 + ((x * 7919 + y * 104_729) % 97) as u8);
        }
        for (before, after, came) in [(&marks, &marks, false), (&plain(90), &plain(90), true)] {
            let (mut p, _, signs) = behind_a_trunk();
            (p.behind.told, p.behind.whole) = (false, true);
            p.behind.kept.as_mut().unwrap().felt = false;
            let spot = p.behind.covers.at;
            let act = p.steps_to_look(before, 0.0, false, 3);
            p.behind.glimpse.as_mut().unwrap().feels = true;
            p.remembers_its_steps(&act, &signs, 0);
            p.now += 3;
            p.learns_of_cover(after, &signs);
            let stepped = far(sub(p.behind.covers.at, spot));
            assert!(if came { (stepped - 0.47).abs() < 0.02 } else { stepped < 0.02 }, "{stepped} {:?}", p.behind.refused);
            assert!(!p.behind.kept.unwrap().felt, "a pair that said nothing has felt no edge");
        }
    }

    #[test]
    fn a_step_stopped_close_behind_its_cover_puts_no_edge_farther_out_and_a_bush_is_left() {
        // The trunk before it is seen half as far off again as it stands: the step was as much shorter.
        for (times, taken) in [(1.0f32, true), (1.5, false)] {
            let (mut p, frame, _) = behind_a_trunk();
            (p.behind.told, p.behind.kept.as_mut().unwrap().felt) = (false, false);
            let at = p.behind.covers.at;
            let (left, right, ahead) = p.behind.kept.unwrap().place.across(at, 0.0);
            let z = (ahead + BEHIND[0]) * times - BEHIND[0];
            let u = Upright { ends: [[left * times, z], [right * times, z]], high: 2.4, tall: 2.0, stops: true, looks: Default::default() };
            let seen = Seen { uprights: vec![u], ground: 1.0, ..Seen::default() };
            let g = Glimpse { frame, yaw: 0.0, stood: p.how_it_stood(), moved: Moved::Aside(-0.47), people: Vec::new(), feels: true };
            assert_eq!(p.too_far_by(&seen, &g).is_none(), taken, "{times}");
            assert!(!taken || p.stands_before_it(&seen) && !p.stands_before_it(&Seen { uprights: vec![Upright { stops: false, ..u }], ..seen.clone() }));
        }
    }

    #[test]
    fn a_trunk_like_the_one_it_knows_does_not_carry_it_off() {
        for (gone, most) in [(0.6f32, 0.75), (5.0, 2.4)] {
            let c = Covers { places: vec![Place { from: 4.0, ..Place::told([0.0, 6.0], 0.3, None, 2.4) }], at: [0.0; 2], gone, ..Covers::default() };
            for off in [0.5f32, 1.5, 2.3] {
                let seen = Place { from: 2.0, ..Place::told([off, 6.0], 0.3, None, 2.4) };
                assert_eq!(c.is_beside(&[seen]).is_some(), off < most, "{gone} m gone, {off} m beside");
            }
        }
    }

    #[test]
    fn a_pair_costs_it_time_where_the_game_does_not_wait() {
        let pace = Pace { always: 33, eyes: 40, ear: 9 };
        assert_eq!((pace.steps(true, 0), pace.steps_and(true, 0, 0), pace.steps_and(true, 0, PAIR_MS)), (3, 3, 5));
        let (mut p, frame, _) = behind_a_trunk();
        assert!(!p.behind.compares());
        p.steps_to_look(&frame, 0.0, false, 3);
        assert!(p.behind.compares());
    }

    #[test]
    fn older_rules_know_nothing_of_it() {
        assert!(!Behind::of(&BattleConfig::default()).any() && !Behind::of(&BattleConfig::official_like()).any());
    }

    #[test]
    fn from_behind_a_thing_it_wins_what_it_lost_and_goes_the_same_way_again() {
        use rayon::prelude::*;
        let all = |how: How| -> Vec<_> {
            (3000..3014u64).into_par_iter().filter_map(|seed| at_cover(seed, BattleConfig::official_close(), Level::High, how, Begins { beside: 0.0, told: true, after_s: 0.0 }, |_, _| {}).ok()).collect()
        };
        let won = |v: &[super::super::super::cover_drills::Fought]| v.iter().filter(|f| f.won).count();
        let taken = |v: &[super::super::super::cover_drills::Fought]| v.iter().map(|f| f.taken).sum::<u32>();
        let (now, leans) = (all(How::Now), all(How::Leans));
        println!("now {} of {} with {} rounds taken, leaning {} with {}", won(&now), now.len(), taken(&now), won(&leans), taken(&leans));
        assert!(won(&leans) >= won(&now) + 4 && taken(&leans) < taken(&now));
        let again = all(How::Leans);
        assert!(leans.iter().zip(&again).all(|(a, b)| (a.won, a.shots, a.taken, a.seconds) == (b.won, b.shots, b.taken, b.seconds)));
    }
}
