//! How to get something round the corner: over the doorstep, off a wall, through a window, up into the next storeys or down from them. What flies here flies as it
//! does on the island (world.rs), off walls and floors, but in the head of the player: among the walls and openings it knows of a house and nothing else.
//!
//! A throw is good when it bursts beside him whom it is meant for with nothing between, and when he cannot see the hand it comes from, and it does not
//! burst before the one who threw it.
//!
//! How much speed a grenade keeps off a wall and a floor is assumed after steel balls on plaster and boards.

use super::world::{REAL_THROW, THROWN_IN};
use super::{real::FUSE_STEPS, STEPS_PER_S, STEP_S};
use super::rooms::STOREY;
use std::f32::consts::PI;

/// Of what goes into a wall so much comes back, and so much stays of what goes along it.
pub(super) const BACK: f32 = 0.42;
pub(super) const ALONG: f32 = 0.78;
/// A throw from below with a bent arm.
pub(super) const SOFT: f32 = 0.5;
/// A stun grenade bursts so soon after it first touched something.
const AFTER_TOUCH: u32 = 21;
const EYE: f32 = 1.62;

/// What a floor leaves of it: it hops, and then it rolls out.
pub(super) fn off_the_floor(v: [f32; 3]) -> [f32; 3] {
    if v[1] < -1.6 { [v[0] * 0.72, -v[1] * 0.34, v[2] * 0.72] } else { [v[0] * 0.90, 0.0, v[2] * 0.90] }
}

/// An opening in an outer wall: its middle over the ground plan, the way out through it, half of its width, and from where to where it is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hole {
    pub at: [f32; 2],
    pub out: f32,
    pub half: f32,
    pub low: f32,
    pub top: f32,
    /// A pane is in it: that takes a part of the speed.
    pub glass: bool,
}

/// A house as far as it is known. Heights are over the feet of who throws.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Place {
    pub lo: [f32; 2],
    pub hi: [f32; 2],
    pub floor: f32,
    pub storeys: u32,
    pub holes: Vec<Hole>,
    /// Foot and head of every flight of stairs, from the lowest: over it the floor above is open.
    pub stairs: Vec<([f32; 2], [f32; 2])>,
    /// Where he who throws waits for the burst: that place it must not see, for a light blinds him as well.
    pub waits: Option<[f32; 2]>,
    /// Leaves of doors as they stand, from the hinge to the free edge: one that stands out from the wall throws everything back.
    pub leaves: Vec<([f32; 2], [f32; 2])>,
}

/// So much room a throw needs beside the frame: a hand is not so sure of itself.
const MARGIN: f32 = 0.22;

/// A flight is so wide, and so much of the way from before its foot to behind its head is level.
const WIDE: f32 = 1.2;
const LEVEL: f32 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Frag,
    Stun,
}

/// One throw: where from, where to look, how hard, and when it bursts after it left the hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Throw {
    pub from: [f32; 2],
    pub yaw: f32,
    pub pitch: f32,
    pub soft: bool,
    pub flight: u32,
    pub bursts: [f32; 3],
    /// Metres from there to him.
    pub misses: f32,
    /// Walls it came off.
    pub walls: u32,
    pub storey: u32,
    /// He could see the hand.
    pub shows: bool,
}

impl Place {
    fn inside(&self, x: f32, z: f32) -> bool {
        (self.lo[0]..self.hi[0]).contains(&x) && (self.lo[1]..self.hi[1]).contains(&z)
    }

    /// How far up the flight a place over the ground plan is, 0 to 1, if it is over the stairs from this storey to the next.
    fn on_stairs(&self, n: usize, x: f32, z: f32) -> Option<f32> {
        let (foot, head) = self.stairs.get(n)?;
        let (d, long) = ([head[0] - foot[0], head[1] - foot[1]], (head[0] - foot[0]).hypot(head[1] - foot[1]).max(0.1));
        let along = ((x - foot[0]) * d[0] + (z - foot[1]) * d[1]) / long;
        let aside = ((x - foot[0]) * d[1] - (z - foot[1]) * d[0]) / long;
        (aside.abs() < WIDE / 2.0 && (LEVEL..long - LEVEL).contains(&along)).then(|| (along - LEVEL) / (long - 2.0 * LEVEL))
    }

    /// The highest step under a place, if it is over stairs and above the floor they begin on.
    fn step_under(&self, p: [f32; 3]) -> Option<f32> {
        (0..self.stairs.len()).rev().find_map(|n| { let low = self.floor + n as f32 * STOREY; self.on_stairs(n, p[0], p[2]).filter(|_| p[1] > low - 0.3).map(|up| low + STOREY * up) })
    }

    fn top(&self) -> f32 {
        self.floor + self.storeys.max(1) as f32 * STOREY
    }

    fn through_a_hole(&self, p: [f32; 3], axis: usize, room: f32) -> Option<&Hole> {
        self.holes.iter().find(|h| {
            let (s, c) = h.out.sin_cos();
            // The wall it is in stands across its way out.
            if (axis == 0) != (s.abs() > 0.7) || (p[axis * 2] - h.at[axis]).abs() > 0.3 {
                return false;
            }
            let along = (p[0] - h.at[0]) * c - (p[2] - h.at[1]) * s;
            along.abs() < h.half - room && (h.low + room..h.top - room).contains(&p[1])
        })
    }

    /// Where a straight way first meets a wall or a floor of it: the part of the way, and the axis that it goes into.
    fn meets(&self, p: [f32; 3], q: [f32; 3], room: f32) -> Option<(f32, usize, bool)> {
        let at = |t: f32| [0, 1, 2].map(|k| p[k] + (q[k] - p[k]) * t);
        let mut first: Option<(f32, usize, bool)> = None;
        let mut takes = |t: f32, axis: usize, glass: bool| if first.is_none_or(|f| t < f.0) { first = Some((t, axis, glass)) };
        for (k, axis) in [(0usize, 0usize), (1, 2)] {
            for wall in [self.lo[k], self.hi[k]] {
                if (p[axis] - wall) * (q[axis] - wall) >= 0.0 {
                    continue;
                }
                let t = (wall - p[axis]) / (q[axis] - p[axis]);
                let m = at(t);
                let other = 1 - k;
                if !(self.lo[other]..self.hi[other]).contains(&m[other * 2]) || m[1] > self.top() || m[1] < self.floor - 1.0 {
                    continue;
                }
                match self.through_a_hole(m, k, room) {
                    Some(h) if h.glass => takes(t, axis, true),
                    Some(_) => {}
                    None => takes(t, axis, false),
                }
            }
        }
        for (a, b) in &self.leaves {
            let (d, l) = ([q[0] - p[0], q[2] - p[2]], [b[0] - a[0], b[1] - a[1]]);
            let cross = d[0] * l[1] - d[1] * l[0];
            if cross.abs() < 1e-9 {
                continue;
            }
            let w = [a[0] - p[0], a[1] - p[2]];
            let (t, s) = ((w[0] * l[1] - w[1] * l[0]) / cross, (w[0] * d[1] - w[1] * d[0]) / cross);
            if (0.0..1.0).contains(&t) && (0.0..1.0).contains(&s) && at(t)[1] < self.floor + 2.2 && at(t)[1] > self.floor - 0.3 {
                takes(t, if l[0].abs() > l[1].abs() { 2 } else { 0 }, false);
            }
        }
        for n in 0..=self.storeys.max(1) {
            let level = self.floor + n as f32 * STOREY;
            if (p[1] - level) * (q[1] - level) < 0.0 {
                let t = (level - p[1]) / (q[1] - p[1]);
                let m = at(t);
                let open = n > 0 && self.on_stairs(n as usize - 1, m[0], m[2]).is_some();
                if self.inside(m[0], m[2]) && !open {
                    takes(t, 1, false);
                }
            }
        }
        first
    }

    /// It bursts where it would meet him who threw it, as he waits for it.
    fn finds_him(&self, burst: [f32; 3]) -> bool {
        self.waits.is_some_and(|w| [1.0f32, EYE].iter().any(|y| self.clear(burst, [w[0], *y, w[1]])))
    }

    /// Nothing of the house stands between two places.
    pub fn clear(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        self.meets(a, b, 0.0).is_none_or(|m| m.2)
    }

    /// The way of a throw from a hand there, step by step, and when it first touched something and how many walls it met until each step.
    fn way(&self, from: [f32; 2], eye: f32, yaw: f32, pitch: f32, hard: f32) -> Vec<([f32; 3], u32, u32)> {
        let a = (pitch + REAL_THROW.1).min(1.2);
        let fast = REAL_THROW.0 * hard;
        let mut v = [fast * a.cos() * yaw.sin(), fast * a.sin(), fast * a.cos() * yaw.cos()];
        let (mut p, mut walls, mut touched) = ([from[0], eye, from[1]], 0, u32::MAX);
        let mut all = Vec::with_capacity(160);
        for n in 1..FUSE_STEPS - THROWN_IN {
            v[1] -= 9.8 * STEP_S;
            let q = [0, 1, 2].map(|k| p[k] + v[k] * STEP_S);
            match self.meets(p, q, MARGIN) {
                Some((t, _, true)) => {
                    let _ = t;
                    v = v.map(|s| s * 0.6);
                    p = q;
                }
                Some((_, 1, _)) if v[1] < 0.0 => {
                    v = off_the_floor(v);
                    touched = touched.min(n);
                }
                Some((_, axis, _)) => {
                    v = std::array::from_fn(|k| if k == axis { -v[k] * BACK } else { v[k] * ALONG });
                    (walls, touched) = (walls + 1, touched.min(n));
                }
                None => p = q,
            }
            // Down the stairs it goes from step to step.
            if let Some(step) = self.step_under(p).filter(|s| p[1] < *s + 0.05) {
                p[1] = step + 0.05;
                v = off_the_floor(v);
                touched = touched.min(n);
            }
            // The ground outside.
            if !self.inside(p[0], p[2]) && p[1] < 0.05 {
                p[1] = 0.05;
                v = off_the_floor(v);
                touched = touched.min(n);
            }
            all.push((p, touched, walls));
            if touched != u32::MAX && v[0].hypot(v[2]) < 0.25 && v[1].abs() < 0.5 && n > touched + AFTER_TOUCH {
                break;
            }
        }
        all
    }

    /// It comes to the same place when the hand is a hand's breadth beside where it was meant to be, or the look a little: past an edge by a hair is no plan.
    fn is_sure(&self, at: [f32; 2], yaw: f32, pitch: f32, hard: f32, n: usize) -> bool {
        let (s, c) = yaw.sin_cos();
        let to = |aside: f32, turned: f32| self.way([at[0] + c * aside, at[1] - s * aside], EYE, yaw + turned, pitch, hard).get(n).map(|w| w.0);
        let Some(meant) = to(0.0, 0.0) else { return false };
        [(0.17f32, 0.0f32), (-0.17, 0.0), (0.0, 0.03), (0.0, -0.03)].iter().all(|(a, t)| to(*a, *t).is_some_and(|p| (p[0] - meant[0]).hypot(p[2] - meant[2]) < 1.6))
    }

    /// Places on a floor of the house that nobody has looked at from any of these places outside: there is where he sits whom nobody has seen.
    pub fn unseen(&self, from: &[[f32; 2]], storey: u32) -> Vec<[f32; 3]> {
        let level = self.floor + storey as f32 * STOREY;
        let many = |k: usize| ((self.hi[k] - self.lo[k] - 1.2) / 1.1).ceil().max(1.0) as usize;
        let at = |k: usize, i: usize| self.lo[k] + 0.6 + (self.hi[k] - self.lo[k] - 1.2) * i as f32 / many(k) as f32;
        (0..=many(0)).flat_map(|a| (0..=many(1)).map(move |b| (a, b))).map(|(a, b)| [at(0, a), level, at(1, b)]).filter(|p| !from.iter().any(|f| self.clear([f[0], EYE, f[1]], [p[0], level + 1.2, p[2]]))).collect()
    }

    /// The throw that reaches most of these places, for one of whom only that is known that he is at one of them: a light that all of them see, or a blast in the
    /// middle of them. How much of them, 0 to 1, is said with it.
    pub fn throw_over(&self, from: &[[f32; 2]], places: &[[f32; 3]], what: What) -> Option<(Throw, f32)> {
        let mut best: Option<(f32, Throw, f32)> = None;
        for &at in from {
            for h in &self.holes {
                let (s, c) = h.out.sin_cos();
                if (at[0] - h.at[0]) * s + (at[1] - h.at[1]) * c < 0.2 || h.low > self.floor + 1.5 {
                    continue;
                }
                for a in [-0.7f32, -0.3, 0.1, 0.5, 0.8] {
                    let along = a * (h.half - 0.12);
                    let yaw = (h.at[0] + c * along - at[0]).atan2(h.at[1] - s * along - at[1]);
                    for k in 0..14 {
                        let pitch = -0.8 + 0.09 * k as f32;
                        for soft in [false, true] {
                            let way = self.way(at, EYE, yaw, pitch, if soft { SOFT } else { 1.0 });
                            let ends: Vec<usize> = match what {
                                What::Stun => way.iter().position(|w| w.1 != u32::MAX).map(|t| t + AFTER_TOUCH as usize).filter(|t| *t < way.len()).into_iter().collect(),
                                What::Frag => (12..way.len()).step_by(9).collect(),
                            };
                            for n in ends {
                                let (p, _, walls) = way[n];
                                if !self.inside(p[0], p[2]) {
                                    continue;
                                }
                                let burst = [p[0], p[1] + 0.3, p[2]];
                                let worth = |q: &[f32; 3]| {
                                    let chest = [q[0], q[1] + 1.1, q[2]];
                                    let far = (0..3).map(|k| (burst[k] - chest[k]).powi(2)).sum::<f32>().sqrt();
                                    let most = if what == What::Stun { 1.0 } else { (1.0 - (far - 1.5) / 4.0).clamp(0.0, 1.0) };
                                    if most > 0.0 && self.clear(burst, chest) { most } else { 0.0 }
                                };
                                let part = places.iter().map(worth).sum::<f32>() / places.len().max(1) as f32;
                                // Nor where it still stands as it bursts.
                                if self.finds_him(burst) || what == What::Stun && self.waits.is_some() && self.clear(burst, [at[0], EYE, at[1]]) {
                                    continue;
                                }
                                let own = if self.clear(burst, [at[0], EYE, at[1]]) { 0.15 } else { 0.0 };
                                let score = part - own - 0.0015 * n as f32;
                                if best.is_none_or(|b| score > b.0) && self.is_sure(at, yaw, pitch, if soft { SOFT } else { 1.0 }, n) {
                                    best = Some((score, Throw { from: at, yaw, pitch, soft, flight: n as u32 + 1, bursts: burst, misses: 0.0, walls, storey: 0, shows: false }, part));
                                }
                            }
                        }
                    }
                }
            }
        }
        best.map(|b| (b.1, b.2))
    }

    /// The best of the throws from these places at somebody whose feet are there. `eye`: how high the hand lets go.
    pub fn throw_at(&self, from: &[[f32; 2]], him: [f32; 3], what: What) -> Option<Throw> {
        let chest = [him[0], him[1] + 1.0, him[2]];
        let storey = ((him[1] - self.floor) / STOREY + 0.3).max(0.0) as u32;
        let mut best: Option<(f32, Throw)> = None;
        for &at in from {
            let inside = self.inside(at[0], at[1]);
            let hand = [at[0], EYE, at[1]];
            let shows = self.clear(chest, hand);
            // Towards every opening that looks this way, or in the room it stands in at him and at the walls.
            let mut ways: Vec<(f32, f32)> = Vec::new();
            if inside {
                ways.extend((0..36).map(|k| (k as f32 * PI / 18.0, 0.0)));
            } else {
                for h in &self.holes {
                    let (s, c) = h.out.sin_cos();
                    if (at[0] - h.at[0]) * s + (at[1] - h.at[1]) * c < 0.2 || (him[1] + 2.4 < h.low) || h.top < him[1] {
                        continue;
                    }
                    ways.extend([-0.7f32, -0.35, 0.0, 0.35, 0.7].map(|a| { let along = a * (h.half - 0.12); ((h.at[0] + c * along - at[0]).atan2(h.at[1] - s * along - at[1]), 0.0) }));
                }
            }
            for (yaw, _) in ways {
                for k in 0..30 {
                    let pitch = -0.75 + 0.065 * k as f32;
                    for soft in [false, true] {
                        let way = self.way(at, EYE, yaw, pitch, if soft { SOFT } else { 1.0 });
                        let ends = match what {
                            What::Stun => way.iter().position(|w| w.1 != u32::MAX).map(|t| t + AFTER_TOUCH as usize).filter(|t| *t < way.len()).map_or(0..0, |t| t..t + 1),
                            What::Frag => 8..way.len(),
                        };
                        for n in ends.step_by(2) {
                            let (p, _, walls) = way[n];
                            // Under a ceiling it does not burst over it.
                            let burst = [p[0], p[1] + 0.3, p[2]];
                            let burst = if self.clear(p, burst) { burst } else { p };
                            let far = (0..3).map(|k| (burst[k] - chest[k]).powi(2)).sum::<f32>().sqrt();
                            if far > 5.0 || !self.clear(burst, chest) || self.finds_him(burst) || what == What::Stun && self.waits.is_some() && self.clear(burst, hand) {
                                continue;
                            }
                            // Who stands in sight of it is hit as well, and he has as long to run as it flies and lies there.
                            let own = (burst[0] - at[0]).hypot(burst[2] - at[1]);
                            let harms = if self.clear(burst, hand) { (9.0 - own).max(0.0) * 0.8 } else { 0.0 };
                            let costs = far + harms + 1.2 * f32::from(u8::from(shows)) + 0.018 * n as f32 + 0.15 * walls as f32;
                            if best.is_none_or(|b| costs < b.0) && self.is_sure(at, yaw, pitch, if soft { SOFT } else { 1.0 }, n) {
                                best = Some((costs, Throw { from: at, yaw, pitch, soft, flight: n as u32 + 1, bursts: burst, misses: far, walls, storey, shows }));
                            }
                        }
                    }
                }
            }
        }
        best.map(|b| b.1)
    }
}

/// The house somebody stands in or before, as it is, from where he stands: for a bot, and for a player in a diagnosis.
pub fn told_place(game: &super::Battle, who: usize) -> Option<Place> {
    let me = &game.fighters[who];
    let off = |h: &super::rooms::House| (h.lo[0] - me.x).max(me.x - h.hi[0]).max(0.0).hypot((h.lo[1] - me.z).max(me.z - h.hi[1]).max(0.0));
    let h = game.houses.iter().filter(|h| off(h) < 30.0).min_by(|a, b| off(a).total_cmp(&off(b)))?;
    let holes = h.openings.iter().filter(|o| !o.is_well(h.floor)).filter_map(|o| {
        let shut = !o.window && game.door_shut(o);
        let level = h.floor + o.storey as f32 * STOREY - me.y;
        let half = if o.window { 0.6 } else { let leaves = game.leaves(o); if leaves.is_empty() { 0.9 } else { leaves.iter().map(|d| game.door_way(*d).1).sum() } };
        (!shut).then(|| Hole { at: [o.at[0] - me.x, o.at[2] - me.z], out: o.out, half, low: if o.window { o.at[1] - me.y - 0.55 } else { level }, top: if o.window { o.at[1] - me.y + 0.55 } else { level + 2.1 }, glass: o.window && o.pane.is_some_and(|p| game.blocks[p as usize].solid == super::world::Solid::Glass && !game.broken.contains(&p)) })
    }).collect();
    let flights = [h.stairs, h.upper].into_iter().flatten().map(|(a, b)| ([a[0] - me.x, a[2] - me.z], [b[0] - me.x, b[2] - me.z])).collect();
    // Of this house alone, and only those that stand off the wall: flat on it they are in nobody's way.
    let leaves = h.openings.iter().filter(|o| !o.window).flat_map(|o| game.leaves(o)).filter_map(|d| game.leaf_over_the_ground(d)).map(|(a, b)| ([a[0] - me.x, a[1] - me.z], [b[0] - me.x, b[1] - me.z])).collect();
    Some(Place { leaves, waits: None, stairs: flights, lo: [h.lo[0] - me.x, h.lo[1] - me.z], hi: [h.hi[0] - me.x, h.hi[1] - me.z], floor: h.floor - me.y, storeys: h.storeys, holes })
}

/// How long it takes until the fuse is to be let burn in the hand.
pub(super) fn burns(what: What, flight: u32) -> u32 {
    if what == What::Stun { 0 } else { FUSE_STEPS.saturating_sub(flight + THROWN_IN + 1) }
}

/// Seconds, for a log.
pub fn seconds(steps: u32) -> f32 {
    steps as f32 / STEPS_PER_S as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eight metres square, its door to the south in the middle of the wall, a window above it in every storey, and one window to the west.
    fn house(storeys: u32) -> Place {
        let mut holes = vec![Hole { at: [0.0, 0.0], out: PI, half: 0.57, low: 0.3, top: 2.4, glass: false }, Hole { at: [-4.0, 4.0], out: -PI / 2.0, half: 0.6, low: 1.3, top: 2.4, glass: true }];
        holes.extend((1..storeys).map(|n| Hole { at: [0.0, 0.0], out: PI, half: 0.6, low: 0.3 + n as f32 * STOREY + 0.9, top: 0.3 + n as f32 * STOREY + 2.0, glass: false }));
        // The first flight goes up along the east wall.
        let stairs = if storeys > 1 { vec![([3.3, 1.4], [3.3, 6.2])] } else { Vec::new() };
        Place { lo: [-4.0, 0.0], hi: [4.0, 8.0], floor: 0.3, storeys, holes, stairs, waits: None, leaves: Vec::new() }
    }

    #[test]
    fn who_sits_in_the_corner_beside_the_door_is_reached_off_a_wall_from_where_he_does_not_see_the_hand() {
        let h = house(1);
        for side in [-1.0f32, 1.0] {
            let him = [side * 2.2, 0.3, 0.8];
            let from: Vec<[f32; 2]> = [0.9f32, 1.4, 2.2].iter().flat_map(|out| [-1.0f32, 1.0].map(|s| [s * 0.9, -out])).collect();
            for what in [What::Frag, What::Stun] {
                let t = h.throw_at(&from, him, what).expect("a throw");
                println!("{what:?} {t:?}");
                assert!(t.misses < 3.2 && !t.shows, "{t:?}");
                // No straight way leads from that hand to him.
                assert!(!h.clear([t.from[0], EYE, t.from[1]], [him[0], him[1] + 1.0, him[2]]));
            }
        }
    }

    #[test]
    fn from_the_ground_it_reaches_the_second_and_the_third_storey_and_no_farther_than_an_arm_throws() {
        let h = house(3);
        for storey in 1..3u32 {
            let him = [1.0, 0.3 + storey as f32 * STOREY, 4.0];
            let from: Vec<[f32; 2]> = [4.0f32, 7.0, 11.0, 16.0].iter().map(|out| [0.4, -out]).collect();
            let t = h.throw_at(&from, him, What::Frag).expect("through the window up there");
            println!("{t:?}");
            assert!(t.storey == storey && t.misses < 3.0 && t.pitch > 0.0, "{t:?}");
        }
        assert!(h.throw_at(&[[0.0, -70.0]], [1.0, 0.3, 4.0], What::Frag).is_none(), "seventy metres are too far");
    }

    #[test]
    fn what_is_planned_comes_to_pass_on_the_island() {
        use super::super::room_drills::{set, Scene};
        use super::super::world::LootKind;
        let (mut off, mut walls, mut none) = (Vec::new(), 0, 0);
        for seed in 986_001..986_041 {
            let Some((mut b, house)) = set(seed, Scene::default()) else { continue };
            let h = b.houses[house].clone();
            let Some(o) = h.openings.iter().find(|o| !o.window && o.storey == 0 && !b.door_shut(o)).or_else(|| h.openings.iter().find(|o| !o.window && o.storey == 0)).copied() else { continue };
            b.leaves(&o).into_iter().for_each(|d| b.doors[d].part = 1.0);
            b.leaves(&o).into_iter().for_each(|d| b.doors[d].opens = true);
            let (s, c) = o.out.sin_cos();
            let at = |out: f32, along: f32| [o.at[0] + s * out + c * along, o.at[2] + c * out - s * along];
            let (me, him) = (at(1.4, 1.1), at(-0.9, 2.1));
            b.fighters[0].x = me[0];
            b.fighters[0].z = me[1];
            b.fighters[0].y = b.support(me[0], me[1], h.floor + 0.3);
            b.fighters[0].stays_put();
            if !b.free(me[0], me[1]) || h.storey_at([him[0], h.floor + 0.1, him[1]]).is_none() {
                continue;
            }
            let Some(t) = told_place(&b, 0).and_then(|p| p.throw_at(&[[0.0; 2]], [him[0] - me[0], p.floor, him[1] - me[1]], What::Frag)) else { none += 1; continue };
            let way = b.way_of_a_throw_so(0, LootKind::Grenade, t.yaw, t.pitch, if t.soft { SOFT } else { 1.0 });
            let p = way[(t.flight as usize - 1).min(way.len() - 1)];
            let far = (p[0] - me[0] - t.bursts[0]).hypot(p[2] - me[1] - t.bursts[2]);
            walls += u32::from(t.walls > 0);
            off.push(far);
            println!("{seed}: {far:.2} m beside, misses him by {:.1}, {} walls", t.misses, t.walls);
        }
        off.sort_by(f32::total_cmp);
        println!("{} throws, {walls} off a wall, none for {none}, median {:.2}", off.len(), off[off.len() / 2]);
        assert!(off.len() >= 8 && off[off.len() / 2] < 0.8);
    }

    #[test]
    fn what_a_look_round_one_side_of_the_door_does_not_show_is_lit_by_one_throw() {
        let h = house(1);
        // It has looked from its own side round to right before the door.
        let arc: Vec<[f32; 2]> = (0..8).map(|k| { let a = 0.3 + 0.2 * k as f32; [-0.57 - 1.2 * a.cos(), -0.1 - 1.2 * a.sin()] }).collect();
        let dark = h.unseen(&arc, 0);
        // The strip on its own side of the frame, all the way to the far wall: a third of the room, and not the corner beside the door alone.
        assert!(dark.len() >= 20 && dark.iter().all(|p| p[0] < -0.6) && dark.iter().any(|p| p[2] > 7.0), "{dark:?}");
        let (t, part) = h.throw_over(&[[-1.0, -0.9], [-1.2, -1.4]], &dark, What::Stun).unwrap();
        println!("{} dark places, lit {part:.2}: {t:?}", dark.len());
        assert!(part > 0.8);
        // Nor does it blind him who waits beside the frame for it.
        let waits = Place { waits: Some([-1.0, -0.75]), ..h.clone() };
        let (t, part) = waits.throw_over(&[[-1.0, -0.9], [-1.2, -1.4]], &dark, What::Stun).expect("one that he does not see");
        assert!(part > 0.5 && !waits.clear(t.bursts, [-1.0, EYE, -0.75]), "{part} {t:?}");
        let (t, part) = h.throw_over(&[[-1.0, -0.9], [-1.2, -1.4]], &dark, What::Frag).unwrap();
        println!("blast {part:.2}: {t:?}");
        assert!(part > 0.35);
    }

    #[test]
    fn up_the_stairs_and_down_them_it_finds_its_way_through_the_hole_over_them() {
        let h = Place { holes: Vec::new(), ..house(2) };
        // From beside the foot at him who waits at the head of the stairs.
        let t = h.throw_at(&[[2.2, 1.0], [3.3, 0.9], [3.2, 0.5]], [2.0, 0.3 + STOREY, 6.6], What::Frag).expect("up the stairs");
        println!("{t:?}");
        assert!(t.storey == 1 && t.misses < 3.0 && !t.shows, "{t:?}");
        // And from above at him at their foot, who cannot see the hand.
        let down = Place { floor: -STOREY, ..h.clone() };
        let t = down.throw_at(&[[3.3, 6.9], [2.4, 6.8]], [2.6, -STOREY, 0.8], What::Frag).expect("down the stairs");
        println!("{t:?}");
        assert!(t.storey == 0 && t.misses < 3.0, "{t:?}");
        // Without the hole there is a floor between them.
        let closed = Place { stairs: Vec::new(), ..h };
        assert!(closed.throw_at(&[[2.2, 1.0], [3.3, 0.9]], [2.0, 0.3 + STOREY, 6.6], What::Frag).is_none());
    }

    #[test]
    fn inside_it_goes_over_the_room_and_the_wall_stops_it_where_there_is_no_opening() {
        let h = house(1);
        let t = h.throw_at(&[[-3.0, 1.0]], [3.0, 0.3, 7.0], What::Stun).expect("across the room");
        assert!(t.misses < 3.0, "{t:?}");
        let shut = Place { holes: Vec::new(), ..house(1) };
        assert!(shut.throw_at(&[[0.9, -1.2]], [2.2, 0.3, 0.8], What::Frag).is_none());
    }
}
