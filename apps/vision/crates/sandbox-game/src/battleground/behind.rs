//! What the player does with the things it knows to stand about (cover_sense.rs): it remembers them as places, goes behind the one that stands between it
//! and the danger, stays close behind its edge with the view over the shoulder, and fights from there: it aims with the body hidden, leans or steps out,
//! fires a short burst and is back at once. How professionals do it was read frame by frame (docs/battleground_cover.md of the harness).
//!
//! It knows all of this from its own pictures and from the keys it pressed. It counts in the closer look of the official rules only, and every rule has a
//! word of `BATTLE_TRY`. On, for it won its drill: to fight from behind something near, leaning (`steps-out`: with a step and upright, `no-leans-out`:
//! not at all). On trial, for they won nothing: `behind`, to wait for the zone behind something and not in the open; `to-cover`, to go there when hit;
//! `mends-behind`, to load and heal there.

use super::super::cover_sense::{two_looks, Moved, Refused, Seen, Stood, Upright, BEHIND, DEPTH_H, DEPTH_W};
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
}

impl Place {
    /// What truly stands there, for a drill that tells.
    pub fn told(middle: P, r: f32, wall: Option<[P; 2]>, high: f32) -> Self {
        Place { middle, r, wall, high, seen: 0, from: 0.0, times: 9, missed: 0, cut: false }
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
        let end = if dot(sub(ends[1], ends[0]), side) > 0.0 { ends[1] } else { ends[0] };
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
}

impl Covers {
    /// What an act did to where it stands. The keys and the published paces say it; what held it up is not known.
    fn goes(&mut self, act: &[StepInput], heading: f32, stance: usize, steps: u32) {
        let (mut yaw, mut stance, mut left) = (heading, stance, steps);
        let mut held: &[String] = &[];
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
            if ahead == 0.0 && aside == 0.0 {
                continue;
            }
            let pace = if s.has("LeftControl") { real::WALK } else if s.has("LeftShift") && ahead > 0.0 && stance == 0 && !steadies { real::SPRINT_ARMED } else { real::SPEED[stance] };
            self.at = on(self.at, along(yaw + aside.atan2(ahead)), pace * n as f32 / STEPS_PER_S as f32);
        }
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
        Place { middle, r, wall: wall.then_some(ends), high: u.high, seen: now, from: away, times: 1, missed: 0, cut: u.looks.shown[2] > DEPTH_W - 14 }
    }

    /// After a look: what is there is written down or put right, and what should have been there and was not is forgotten.
    fn looked(&mut self, seen: &Seen, yaw: f32, s: &Stood, now: u64) {
        // Of what stands close by at the rim of the picture one end is not known: where that goes on it would lean out into the wall.
        let whole = |u: &Upright| u.way().1 > 8.0 || u.looks.shown[0] > 14 && u.looks.shown[2] < DEPTH_W - 14;
        let all = |c: &Covers| -> Vec<Place> { seen.uprights.iter().filter(|u| u.stops && u.high > 0.95 && u.way().1 < 28.0 && whole(u)).map(|u| c.place_of(u, yaw, now)).collect() };
        let mut news = all(self);
        // Things do not walk. If what it knows close by stands all to one side of where it should, it is not where it took itself to be: something held it up.
        if let Some(off) = self.is_beside(&news) {
            self.at = sub(self.at, off);
            news = all(self);
        }
        for p in &mut self.places {
            let v = sub(p.middle, self.at);
            let (aside, ahead) = (dot(v, right_of(yaw)), dot(v, along(yaw)));
            let z = ahead + if s.third { BEHIND[0] } else { 0.0 };
            let x = (aside - if s.third { BEHIND[1] } else { 0.0 }) / z.max(0.1) * s.focal / 2.0 + DEPTH_W as f32 / 2.0;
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
        self.places.retain(|p| p.missed == 0 || p.times > 2 && p.missed < 2);
        for n in news {
            match self.places.iter_mut().filter(|p| same(&n, p)).min_by(|a, b| far(sub(a.middle, n.middle)).total_cmp(&far(sub(b.middle, n.middle)))) {
                // From nearer it is known better.
                Some(p) => {
                    let times = p.times + 1;
                    *p = if n.from < p.from * 1.3 { n } else { Place { seen: now, ..*p } };
                    (p.times, p.missed) = (times, 0);
                }
                None => self.places.push(n),
            }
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
    /// By how much what was seen just now stands beside what it knows, if several say the same or the one right before it does.
    fn is_beside(&self, news: &[Place]) -> Option<P> {
        const MOST: f32 = 2.4;
        let alike = |a: &Place, b: &Place| a.wall.is_some() == b.wall.is_some() && (a.r / b.r).max(b.r / a.r) < 2.2 && (a.high.min(2.0) - b.high.min(2.0)).abs() < 0.6;
        let mut said: Vec<(P, f32)> = news.iter().filter(|n| n.from < 12.0).filter_map(|n| {
            // Of a wall one never sees the whole: its right end is what tells.
            let mark = |p: &Place| p.wall.map_or(p.middle, |e| e[1]);
            let was = self.places.iter().filter(|p| alike(n, p) && (n.wall.is_none() || !n.cut && !p.cut)).min_by(|a, b| far(sub(mark(a), mark(n))).total_cmp(&far(sub(mark(b), mark(n)))))?;
            let off = sub(mark(n), mark(was));
            (far(off) < MOST).then_some((off, n.from))
        }).collect();
        said.sort_by(|a, b| a.1.total_cmp(&b.1));
        let (first, from) = *said.first()?;
        let agree: Vec<P> = said.iter().map(|s| s.0).filter(|o| far(sub(*o, first)) < 0.5).collect();
        let mean = [agree.iter().map(|o| o[0]).sum::<f32>() / agree.len() as f32, agree.iter().map(|o| o[1]).sum::<f32>() / agree.len() as f32];
        (far(mean) > 0.3 && (agree.len() * 2 > said.len().max(2) || from < 2.6)).then_some(mean)
    }
}

/// The same thing seen again: as far apart as the depth may be wrong by.
fn same(a: &Place, b: &Place) -> bool {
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
enum Why {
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

/// It stands behind this one.
#[derive(Clone, Copy, Debug)]
struct Kept {
    place: Place,
    spot: P,
    way: f32,
    low: bool,
    /// Looked at again from close by.
    felt: bool,
    why: Why,
    since: u64,
    outs: u32,
    /// Looks in a row at which nobody was to be seen, and whether the last picture was taken leaning out.
    waited: u32,
    leaned: bool,
    /// Where it stood when it last looked at it from close by, and how often it came out since then without anybody falling.
    felt_at: P,
    missed_outs: u32,
    /// How much farther than it was thought to be the edge seems to stand, by rounds that went nowhere; and how much farther it goes to look past it.
    wider: f32,
    peered: f32,
}

/// The first picture of a pair, what was done after it, and how it stands then.
#[derive(Clone, Debug)]
struct Glimpse {
    frame: GameFrame,
    yaw: f32,
    stood: Stood,
    moved: Moved,
}

/// For the log and the counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Did {
    pub pairs: u32,
    pub refused: u32,
    pub ms: f32,
    /// Went behind something; for a rest, hit, to mend, in a fight.
    pub went: [u32; 4],
    pub came: u32,
    pub outs: u32,
    /// Looks spent behind something.
    pub kept: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Behind {
    pub settles: bool,
    pub flees: bool,
    pub mends: bool,
    pub out: Out,
    /// It goes behind something near when a fight begins, not only when it is hit.
    pub seeks: bool,
    pub covers: Covers,
    pub did: Did,
    /// The drill tells it where the cover is: it takes no pair.
    pub told: bool,
    task: Option<Task>,
    kept: Option<Kept>,
    glimpse: Option<Glimpse>,
    /// The next picture is needed whole, also by who is told all else; and whether the one it has is.
    pub needs_picture: bool,
    whole: bool,
    /// The last act, where it looked when it began, how it stood and when that was.
    acted: Option<(Vec<StepInput>, f32, usize, u64)>,
    /// Where the last one it saw or heard was: a place of its own reckoning, how far that was, when, and whether it saw him.
    foe: Option<(P, f32, u64, bool)>,
    /// Where and when it last looked all about for cover, and why the last pair said nothing.
    looked_at: Option<(P, u64)>,
    refused: Option<Refused>,
    /// Where it looked when it last stepped aside: if that said nothing, it tries once without a step.
    no_room: Option<f32>,
}

impl Behind {
    pub fn of(config: &super::super::BattleConfig) -> Self {
        if !(config.close && config.official_screen && config.real) {
            return Behind::default();
        }
        let fights = !on_trial("no-leans-out");
        let out = if !fights { Out::Not } else if on_trial("steps-out") || !config.leans { Out::Steps } else { Out::Leans };
        Behind { settles: on_trial("behind"), flees: on_trial("to-cover"), mends: on_trial("mends-behind"), seeks: fights, out, ..Behind::default() }
    }

    pub fn any(&self) -> bool {
        self.settles || self.flees || self.mends || self.out != Out::Not
    }

    /// For a drill that tells it where it is, and what stands there.
    pub fn is_told(&mut self, at: P, place: Place) {
        (self.covers.at, self.covers.places, self.acted, self.told) = (at, vec![place], None, true);
    }

    /// Another rule has its feet now.
    pub fn leaves(&mut self) {
        (self.task, self.kept) = (None, None);
    }

    /// For the pictures of a drill: where it believes to be hidden, and from what.
    pub fn says(&self) -> String {
        let kept = self.kept.map(|k| (k.place.across(self.covers.at, k.way), k.place.r, k.place.high, k.low, k.felt, k.outs, k.waited, k.wider));
        let task = self.task.as_ref().map(|t| match t { Task::Looks { left, .. } => format!("looks {}", left.len()), Task::Goes { place, tries, why, .. } => format!("goes r {:.2} high {:.1} {:?} tries {tries} {why:?}", place.r, place.high, place.wall) });
        format!("at {:.1?} task {task:?} kept (left right ahead) r high low felt outs waited wider {kept:.2?} foe {:.1?} places {} refused {:?}", self.covers.at, self.foe, self.covers.places.len(), self.refused)
    }
}

/// Steps aside for a pair: 0.63 m.
const ASIDE: u32 = 4;
/// Steps it takes to lean so far that the eye is past the edge.
const LEANS: u32 = 5;
/// So far it goes for cover in a fight.
const NEAR_FIGHT_M: f32 = 9.0;

impl Survivor {
    /// For a drill: it has just heard a shot from there.
    pub fn has_heard_a_shot(&mut self, way: f32, metres: f32) {
        self.sounds.add(&super::super::hearing::Noise::known(NoiseKind::Shot, 0.0, metres), way, 0);
    }

    fn how_it_stood(&self) -> Stood {
        Stood { third: self.third, stance: if self.lies { 2 } else { usize::from(self.low) }, pitch: self.pitch, focal: self.focal }
    }

    /// Before it decides: where the last act brought it, and what the two pictures say if that act was a step aside to look.
    pub(super) fn learns_of_cover(&mut self, frame: &GameFrame, signs: &Signs) {
        if !self.behind.any() {
            return;
        }
        if let Some((act, heading, stance, at)) = self.behind.acted.take() {
            self.behind.covers.goes(&act, heading, stance, self.now.saturating_sub(at) as u32);
        }
        let Some(g) = self.behind.glimpse.take() else { return };
        let stood = self.how_it_stood();
        if signs.map_open || stood.third != g.stood.third || stood.stance != g.stood.stance {
            return;
        }
        let begun = Instant::now();
        self.behind.did.pairs += 1;
        match two_looks(&g.frame, frame, g.moved, &stood) {
            Ok(seen) => {
                self.behind.covers.looked(&seen, g.yaw, &stood, self.now);
                self.behind.refused = None;
            }
            Err(why) => {
                self.behind.did.refused += 1;
                self.behind.refused = Some(why);
                // Most often it did not come from the spot: something it does not see stands beside it.
                if let Moved::Aside(by) = g.moved {
                    self.behind.covers.at = on(self.behind.covers.at, right_of(g.yaw), -by);
                }
            }
        }
        self.behind.did.ms += begun.elapsed().as_secs_f32() * 1000.0;
    }

    /// After it has decided.
    pub(super) fn remembers_its_steps(&mut self, act: &[StepInput], signs: &Signs, stance: usize) {
        if self.behind.any() {
            self.behind.acted = Some((act.to_vec(), self.faces.or(signs.heading).unwrap_or(0.0), stance, self.now));
        }
    }

    /// The way to whom it knows of, how far he is, and how many seconds ago it knew.
    fn danger(&self) -> Option<(f32, f32, f32)> {
        let (at, _, when, _) = self.behind.foe?;
        let v = sub(at, self.behind.covers.at);
        Some((v[0].atan2(v[1]), far(v), (self.now - when) as f32 / STEPS_PER_S as f32))
    }

    fn minds_the_danger(&mut self, foe: Option<Sight>, yaw: f32) {
        if let Some(foe) = foe {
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
            // Whom it saw a moment ago it knows better than by the ear.
            if self.behind.foe.is_none_or(|f| when > f.2 + if f.3 { 45 } else { 0 }) {
                self.behind.foe = Some((on(self.behind.covers.at, along(b.at), b.metres), b.metres, when, false));
            }
        }
    }

    /// The nearest place to be hidden from what is that way.
    fn hiding_place(&self, way: f32, reach: f32) -> Option<Place> {
        let at = self.behind.covers.at;
        let costs = |p: &Place| {
            let (spot, low) = spot_behind(p, way, at)?;
            let v = sub(spot, at);
            let metres = far(v);
            // Towards the danger is dearer than away from it, and to crouch than to stand.
            (metres < reach).then_some(metres + if low { 1.5 } else { 0.0 } + 0.4 * dot(v, along(way)).max(0.0) + (0.28 - p.r).max(0.0) * 15.0 + if p.times < 2 && p.from > 14.0 { 2.0 } else { 0.0 })
        };
        self.behind.covers.places.iter().filter_map(|p| costs(p).map(|c| (c, *p))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
    }

    /// One step aside, with the picture before it kept: the next look will know how far everything is.
    fn steps_to_look(&mut self, frame: &GameFrame, yaw: f32, right: bool, steps: u32) -> Vec<StepInput> {
        let pace = real::SPEED[usize::from(self.low)] / STEPS_PER_S as f32;
        self.behind.glimpse = Some(Glimpse { frame: frame.clone(), yaw, stood: self.how_it_stood(), moved: Moved::Aside(pace * steps as f32 * if right { 1.0 } else { -1.0 }) });
        self.behind.needs_picture = true;
        vec![StepInput::hold(&[if right { "d" } else { "a" }], steps)]
    }

    /// The same without a step, where there is no room for one: down on its knees, or up again, and the eye is more than half a metre lower or higher.
    fn ducks_to_look(&mut self, frame: &GameFrame, yaw: f32) -> Vec<StepInput> {
        self.low = !self.low;
        let by = super::super::world::EYE[0] - super::super::world::EYE[1];
        self.behind.glimpse = Some(Glimpse { frame: frame.clone(), yaw, stood: self.how_it_stood(), moved: Moved::Up(if self.low { -by } else { by }) });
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
        self.minds_the_danger(foe, yaw);
        if signs.mag.is_none() || self.indoors || self.hurry || !self.third {
            (self.behind.task, self.behind.kept) = (None, None);
            return None;
        }
        let at = self.behind.covers.at;
        if self.behind.kept.is_some_and(|k| far(sub(k.spot, at)) > 1.6) {
            self.behind.kept = None;
        }
        let danger = self.danger().filter(|d| d.2 < 12.0);
        if let Some(mut kept) = self.behind.kept {
            if kept.felt && !self.behind.told && self.behind.refused.is_none() {
                // Seen again it stands a little beside where it was thought to be.
                if let Some(p) = self.behind.covers.places.iter().filter(|p| same(p, &kept.place)).min_by(|a, b| far(sub(a.middle, kept.place.middle)).total_cmp(&far(sub(b.middle, kept.place.middle)))) {
                    kept.place = *p;
                }
            }
            if !self.behind.told && kept.felt && (far(sub(at, kept.felt_at)) > 1.0 || kept.missed_outs >= 3) {
                // From another side it looks otherwise, and rounds that go nowhere say that its edge is not where it is believed to be.
                (kept.felt, kept.missed_outs, kept.wider) = (false, 0, 0.0);
            }
            self.behind.kept = Some(kept);
            if self.lies && (foe.is_some() || danger.is_some()) {
                // It lay there and waited. Whom it sees it fires at from where it lies: to rise takes half a second. For whom it hears it gets up behind its cover.
                if foe.is_some() {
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
            if kept.felt && foe.is_some() && self.behind.out != Out::Not && signs.mag.is_some_and(|m| m > 0) {
                if let Some(act) = self.comes_out(signs, yaw, kept) {
                    return Some(act);
                }
                // As in the open, for it believes to stand beyond the edge. If that goes on it looks again where the edge is.
                kept.missed_outs += 1;
                self.behind.kept = Some(kept);
                return None;
            }
            if danger.is_none_or(|d| d.2 > 3.0) && self.now > self.map_at + 600 {
                // The zone does not wait for who hides well.
                self.map_at = self.now;
                return Some(self.ask_map());
            }
            if danger.is_none() && kept.why == Why::Settles && kept.felt {
                if self.hold == 0 {
                    return None;
                }
                self.hold -= 1;
            }
            return self.stays_behind(frame, signs, danger, yaw, kept);
        }
        // A fight that has begun, or a wound: behind the nearest thing that hides from there.
        // Shots are heard all over the island: only whom it has seen, or who is near, is worth it.
        let fights = self.behind.seeks && danger.is_some_and(|d| d.2 < 6.0 && (d.1 < 70.0 || self.behind.foe.is_some_and(|f| f.3)));
        let flees = self.behind.flees && signs.hurt && foe.is_none();
        let mends = self.behind.mends && danger.is_some_and(|d| d.2 < 10.0) && (signs.mag.is_some_and(|m| m < 12) && signs.spare > 0 || signs.health < 75.0 && signs.medkits > 0);
        if self.behind.task.is_none() && (fights || flees || mends) {
            let why = if flees { Why::Hurt } else if fights { Why::Fights } else { Why::Mends };
            let way = danger.map_or(yaw, |d| d.0);
            if let Some(place) = self.hiding_place(way, NEAR_FIGHT_M) {
                self.behind.did.went[why as usize] += 1;
                self.behind.task = Some(Task::Goes { place, way, tries: 0, why });
            } else if fights && !self.behind.told && foe.is_none() && self.behind.looked_at.is_none_or(|(p, when)| far(sub(p, at)) > 5.0 || self.now > when + 600) {
                self.behind.task = Some(Task::Looks { left: vec![way + 1.4, way - 1.4, way], way, why });
            }
        }
        // Two bursts and he still stands there: does something it has not seen stand before its own rifle?
        if self.behind.task.is_none() && self.behind.seeks && !self.behind.told && foe.is_some() && self.bursts.0 >= 2 && self.now < self.bursts.2 + 60 && self.behind.looked_at.is_none_or(|(p, when)| far(sub(p, at)) > 1.5 || self.now > when + 600) {
            self.bursts.0 = 0;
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
        match self.behind.task.take()? {
            Task::Looks { mut left, way, why } => {
                if let Some(at) = self.behind.no_room.take().filter(|_| self.behind.refused.is_some()) {
                    if turn_between(yaw, at).abs() < 0.05 && self.behind.whole {
                        let act = self.ducks_to_look(frame, yaw);
                        self.behind.task = Some(Task::Looks { left, way, why });
                        return Some(act);
                    }
                }
                let Some(to) = left.last().copied() else {
                    self.behind.looked_at = Some((self.behind.covers.at, self.now));
                    let reach = if why == Why::Settles { 25.0 } else { NEAR_FIGHT_M + 3.0 };
                    let place = self.hiding_place(way, reach)?;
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
            Task::Goes { place, way, tries, why } => self.goes_behind(place, way, tries, why, yaw),
        }
    }

    /// On to the spot behind a place, round it if it stands in the way.
    fn goes_behind(&mut self, place: Place, way: f32, tries: u32, why: Why, yaw: f32) -> Option<Vec<StepInput>> {
        let at = self.behind.covers.at;
        // What was seen of it since then is better.
        let place = self.behind.covers.places.iter().filter(|p| same(p, &place)).min_by(|a, b| far(sub(a.middle, place.middle)).total_cmp(&far(sub(b.middle, place.middle)))).copied().unwrap_or(place);
        let way = self.danger().filter(|d| d.2 < 6.0).map_or(way, |d| d.0);
        let (spot, low) = spot_behind(&place, way, at)?;
        if tries > 9 {
            // It cannot be reached: something it does not see stands there.
            self.behind.covers.places.retain(|p| !same(p, &place));
            return None;
        }
        let v = sub(spot, at);
        let mut to = spot;
        let round = place.r.min(2.5) + 0.42;
        let (m, l) = (sub(place.middle, at), far(v).max(0.01));
        let t = dot(m, v) / l;
        let beside = (m[0] * v[1] - m[1] * v[0]) / l;
        if place.wall.is_none() && l > 0.35 && t > 0.0 && t < l && beside.abs() < round - 0.1 && far(m) > 0.4 {
            // Past it on the side where it stands less in the way.
            let side = if beside > 0.0 { [-v[1] / l, v[0] / l] } else { [v[1] / l, -v[0] / l] };
            to = on(place.middle, side, round + 0.25);
        }
        let v = sub(to, at);
        let (metres, goes) = (far(v), v[0].atan2(v[1]));
        let last = to == spot;
        let mut act = Vec::new();
        if last && metres < 0.35 {
            self.behind.kept = Some(Kept { place, spot, way, low, felt: self.behind.told, why, since: self.now, outs: 0, waited: 0, leaned: false, felt_at: at, missed_outs: 0, wider: 0.0, peered: 0.0 });
            self.behind.did.came += 1;
            act.extend(self.aim(turn_between(yaw, way - BESIDE_ITS_BACK), -self.pitch));
            let ducks = low != self.low;
            self.ducks_if(low, &mut act);
            self.behind.needs_picture = true;
            // The next picture is one of a pair: not while the eye still sinks.
            act.push(StepInput::wait(if ducks { 10 } else { 1 }));
            return Some(act);
        }
        self.stand(&mut act);
        let level = self.aim(turn_between(yaw, goes), -self.pitch);
        act.extend(level);
        let runs = metres > 2.2;
        let steps = ((metres / if runs { real::SPRINT_ARMED } else { real::SPEED[0] } * STEPS_PER_S as f32).round() as u32).clamp(1, if runs { 24 } else { 40 });
        act.push(StepInput::hold(if runs { &["w", "LeftShift"] } else { &["w"] }, steps));
        self.meant = steps as f32 / STEPS_PER_S as f32 * if runs { real::SPRINT_ARMED } else { real::SPEED[0] };
        self.runs = Some(goes);
        if last && !runs {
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
    fn stays_behind(&mut self, frame: &GameFrame, signs: &Signs, danger: Option<(f32, f32, f32)>, yaw: f32, mut kept: Kept) -> Option<Vec<StepInput>> {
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
            return None;
        };
        (kept.way, kept.low) = (way, low);
        let mut act = Vec::new();
        let v = sub(spot, at);
        if far(v) > 2.2 {
            self.behind.kept = None;
            self.behind.task = Some(Task::Goes { place: kept.place, way, tries: 0, why: kept.why });
            return self.goes_on_with_it(frame, signs, yaw);
        }
        kept.spot = spot;
        kept.leaned = false;
        kept.waited += 1;
        let faces = way - BESIDE_ITS_BACK;
        let off = turn_between(yaw, faces);
        if off.abs() > 0.06 || self.pitch.abs() > 0.03 {
            act.extend(self.aim(off, -self.pitch));
        }
        if !kept.felt && act.is_empty() && !self.behind.whole {
            self.behind.needs_picture = true;
            self.behind.kept = Some(kept);
            return Some(vec![StepInput::wait(1)]);
        }
        if !kept.felt && act.is_empty() {
            // One small step aside tells where its edge is: inwards, where it is hidden best and its own back does not stand before the edge.
            (kept.felt, kept.felt_at) = (true, at);
            self.behind.kept = Some(kept);
            return Some(self.steps_to_look(frame, yaw, false, 3));
        }
        // To the spot with small steps, without turning from the danger.
        let (aside, ahead) = (dot(v, right_of(faces)), dot(v, along(faces)));
        for (by, keys) in [(aside, ["a", "d"]), (ahead, ["s", "w"])] {
            let pace = real::SPEED[usize::from(self.low)] / STEPS_PER_S as f32;
            if by.abs() > 0.13 {
                act.push(StepInput::hold(&[keys[usize::from(by > 0.0)]], ((by.abs() / pace).round() as u32).clamp(1, 14)));
            }
        }
        self.ducks_if(low, &mut act);
        self.behind.needs_picture = !kept.felt;
        self.behind.kept = Some(kept);
        if signs.mag.is_some_and(|m| m < 22) && signs.spare > 0 && kept.felt {
            act.push(StepInput::hold(&["r"], 1));
            act.push(StepInput::wait(if signs.mag == Some(0) { 95 } else { 74 }));
        } else if signs.health < 75.0 && signs.medkits > 0 && kept.felt && danger.is_none_or(|d| d.1 > 15.0) {
            act.push(StepInput::hold(&["7"], 1));
            act.push(StepInput::wait(real::HEAL_STEPS + 5));
        } else if act.is_empty() && kept.felt && self.behind.out != Out::Not && kept.waited % 5 == 4 && danger.is_some_and(|d| d.2 > 0.7) {
            // Nobody over its shoulder: a look past the edge, and at the next act it is back.
            let steps = ((kept.wider + kept.peered) / (real::SPEED[usize::from(self.low)] / STEPS_PER_S as f32)).round() as u32;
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
            act.extend(turn(1.0, &[]));
            act.push(StepInput::wait(16));
        } else {
            act.push(StepInput::wait(if danger.is_some() { 5 } else { 12 }));
        }
        Some(act)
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
        let pace = real::SPEED[usize::from(low)] / STEPS_PER_S as f32;
        let steps = |to_edge: f32| (((to_edge + clear - reach) / pace).ceil().max(0.0)) as u32;
        // The other side of a narrow thing now and then; the camera stands on the right.
        let (by_right, by_left) = (steps(edge), steps(-left));
        let to_right = !(by_left <= by_right && by_left <= 1 && kept.outs % 3 == 2);
        let n = if to_right { by_right } else { by_left };
        if n > 9 {
            return None;
        }
        // The camera goes along: with the steps, and with the head as it leans.
        let shift = if to_right { n as f32 * pace + if leans { 0.3 } else { 0.0 } } else { -(n as f32 * pace) - if leans { 0.9 } else { 0.0 } } - if kept.leaned { 0.3 } else { 0.0 };
        (kept.waited, kept.leaned) = (0, false);
        let mut act = self.aim(right - (shift / away).atan(), up);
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
        let n = ((n as f32 * pace + was_out) / pace).round().clamp(0.0, 12.0) as u32;
        if n > 0 {
            act.push(StepInput::hold(&[back_key], n));
        }
        act.push(StepInput::wait(if leans { 6u32.saturating_sub(n).max(1) } else { 1 }));
        kept.outs += 1;
        kept.missed_outs += 1;
        if kept.missed_outs > 1 {
            kept.wider = (kept.wider + 0.12).min(1.4);
        }
        self.behind.did.outs += 1;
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
        if !self.behind.settles || self.indoors || !self.third || self.behind.kept.is_some() || self.behind.task.is_some() {
            return None;
        }
        let at = self.behind.covers.at;
        let way = self.danger().filter(|d| d.2 < 60.0).map(|d| d.0).or(self.middle_way).unwrap_or(yaw);
        if let Some(place) = self.hiding_place(way, 25.0) {
            self.behind.did.went[Why::Settles as usize] += 1;
            self.behind.task = Some(Task::Goes { place, way, tries: 0, why: Why::Settles });
        } else if self.behind.looked_at.is_none_or(|(p, when)| far(sub(p, at)) > 8.0 || self.now > when + 1800) {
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

    #[test]
    fn it_knows_where_its_steps_brought_it() {
        let mut c = Covers::default();
        // A turn to the right, a run, a step to the left, crouched back.
        let quarter = (PI / 2.0 / RAD_PER_COUNT / 4.0).round() as i32;
        let act = [StepInput { dx: quarter, repeat: Repeat(4), ..Default::default() }, StepInput::hold(&["w", "LeftShift"], 30), StepInput::hold(&["a"], 30), StepInput::hold(&["c"], 1), StepInput::hold(&["s"], 30)];
        c.goes(&act, 0.0, 0, 1000);
        assert!((c.at[0] - (real::SPRINT_ARMED - real::SPEED[1])).abs() < 0.05 && (c.at[1] - real::SPEED[0]).abs() < 0.05, "{:?}", c.at);
        // What was cut short did not happen.
        c.at = [0.0; 2];
        c.goes(&act, 0.0, 0, 19);
        assert!((c.at[0] - real::SPRINT_ARMED / 2.0).abs() < 0.05, "{:?}", c.at);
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
