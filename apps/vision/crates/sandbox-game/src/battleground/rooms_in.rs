//! How the player goes into a room that somebody may be in, alone. What public drill books teach, in our own words: nobody stands before a door he may be
//! seen through; he comes along the wall, stops beside the frame, opens the angle a piece at a time from there, leaning out first, and fires at whom he sees from
//! where only his head shows. What is left then are the two corners beside the door: he goes in at once, out of the doorway, along the wall to the corner he
//! could not see into, and turns to the other. Leaving is the same the other way round.
//!
//! It knows a door by its picture (way_in.rs, and the ways between two pieces of wall) or, in a diagnosis, by being told ([`told_gaps`]). All places are in
//! metres of its own reckoning (behind.rs) and are put right each time it sees the door again. All metres and seconds here are assumed.

use super::super::real;
use super::*;

pub(super) type P = [f32; 2];

/// Beside the frame: so far past its edge and so far out of the wall. Any nearer the shoulder rubs on the wall.
const PAST_IT: f32 = 0.75;
const OFF_IT: f32 = 0.8;
/// The arc about the edge of the frame on which it opens the angle: how wide, where it begins and ends (0 along the wall, a quarter turn straight out).
const ARC_M: f32 = 1.15;
const BEGINS: f32 = 0.5;
const ENDS: f32 = 1.75;
/// One piece of it, and steps it stands still after each.
const PIECE: f32 = 0.16;
const STILL: u32 = 2;
/// From here on to the door it goes softly; farther off running feet are heard as far as walking ones matter.
const SOFTLY_M: f32 = 5.0;
/// Who was seen there is met again from the same edge for so long: out, a burst at where he was, and back before he has found it.
const KNOWN: u64 = 7 * STEPS_PER_S as u64;
const SHOOTS: u32 = 8;
/// So far past the edge the eye has to be to see him, and so far behind it the shoulder to be hidden.
const SEES_M: f32 = 0.14;
const HIDDEN_M: f32 = 0.42;
/// Where it stands inside: so far off the wall, and so far past the frame.
const IN_M: f32 = 0.85;
const ALONG_M: f32 = 1.5;
/// It is given up after so long, and not tried again at the same door for so long.
const LASTS: u64 = 40 * STEPS_PER_S as u64;
const AGAIN: u64 = 25 * STEPS_PER_S as u64;
/// Doors farther off than this are none of its business yet.
const DOORS_M: f32 = 20.0;

/// An opening in a wall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    /// Its middle, and the way out through it.
    pub at: P,
    pub out: f32,
    /// Half of how wide it is, of what stands open.
    pub half: f32,
    pub window: bool,
    pub shut: bool,
    pub seen: u64,
}

impl Gap {
    /// How far out of it a place is, and how far along the wall to the right of who comes out.
    pub(super) fn of(&self, p: P) -> (f32, f32) {
        let (d, (s, c)) = ([p[0] - self.at[0], p[1] - self.at[1]], self.out.sin_cos());
        (d[0] * s + d[1] * c, d[0] * c - d[1] * s)
    }

    pub(super) fn place(&self, out: f32, along: f32) -> P {
        let (s, c) = self.out.sin_cos();
        [self.at[0] + s * out + c * along, self.at[1] + c * out - s * along]
    }

    /// The same seen from the other side of the wall: the way out of a room is the way into the open.
    fn other_way(self) -> Gap {
        Gap { out: turn_between(0.0, self.out + PI), ..self }
    }

    fn is(&self, o: &Gap) -> bool {
        self.window == o.window && away(self.at, o.at) < 1.6 && turn_between(self.out, o.out).abs() < 0.5
    }
}

pub(super) fn away(a: P, b: P) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub(super) fn way(from: P, to: P) -> f32 {
    (to[0] - from[0]).atan2(to[1] - from[1])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    /// To its place beside the frame.
    Comes,
    /// There: it listens, opens the door, waits for the others.
    Beside,
    Opens,
    GoesIn,
    /// Inside, by the wall: how many looks are left.
    Sweeps(u32),
    /// It keeps its place and its side (rooms_together.rs).
    Keeps,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Task {
    pub gap: Gap,
    /// On which side of the door it stands, and to which side it goes inside: 1 to the right of who comes out.
    pub side: f32,
    pub to: f32,
    pub stage: Stage,
    pub since: u64,
    pub stage_since: u64,
    /// How far round it has come.
    angle: f32,
    held: u32,
    from: P,
    /// Times it came out at him whom it knows there.
    peeks: u32,
    /// It goes out into the open and not in.
    pub leaves: bool,
}

/// What it did, for the count.
#[derive(Clone, Copy, Debug, Default)]
pub struct Did {
    pub begun: u32,
    pub opened: u32,
    pub went_in: u32,
    pub cleared: u32,
    pub given_up: u32,
    pub bursts: u32,
    pub peeks: u32,
    pub stuns: u32,
    pub flown: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Rooms {
    pub on: bool,
    /// On an island that fits on one map its place is remembered as it is on the big ones.
    pub places: bool,
    pub gaps: Vec<Gap>,
    /// Diagnosis: what it is told of openings, from where it stands.
    pub told: Option<Vec<Gap>>,
    was_told: Option<Vec<Gap>>,
    pub(super) task: Option<Task>,
    left: Vec<(P, u64)>,
    /// Where somebody was last seen, by itself, by a drone or by another of its side.
    pub(super) him: Vec<(P, u64)>,
    pub did: Did,
    /// The room was seen from corner to corner and nobody was there.
    pub clear_at: Option<u64>,
    pub(super) says: super::rooms_together::Says,
}

impl Rooms {
    pub fn of(config: &super::super::BattleConfig) -> Self {
        Rooms { on: config.rooms && !on_trial("no-rooms"), places: config.rooms, ..Rooms::default() }
    }

    /// Diagnosis: the shut doors and the windows as a picture would show them (way_in.rs), for whoever is told all else and has no picture drawn.
    pub(super) fn told_holes(&mut self, near: bool, yaw: f32) -> Option<Vec<WayIn>> {
        let told = self.told.as_ref().or(self.was_told.as_ref()).filter(|_| near && self.places)?;
        let of = |g: &Gap| {
            let face = if g.of([0.0; 2]).0 > 0.0 { g.out + PI } else { g.out };
            WayIn { window: g.window, right: turn_between(yaw, g.at[0].atan2(g.at[1])), metres: g.at[0].hypot(g.at[1]), square: turn_between(yaw, face), wide: 2.0 * g.half }
        };
        Some(told.iter().filter(|g| g.shut || g.window).map(of).collect())
    }

    pub fn is_busy(&self) -> bool {
        self.task.is_some()
    }

    /// For a log.
    pub fn says(&self) -> String {
        self.task.map_or("no room".into(), |t| format!("{:?} side {} to {} angle {:.2} gap {:.1?} out {:.2} half {:.2} shut {}", t.stage, t.side, t.to, t.angle, t.gap.at, t.gap.out, t.gap.half, t.gap.shut))
    }

    /// What the last look showed, from where it stands. A door it knows says where it stands itself: its steps alone go wrong along a wall.
    fn learns(&mut self, seen: Vec<Gap>, at: P, now: u64) -> P {
        let world = |g: &Gap| Gap { at: [g.at[0] + at[0], g.at[1] + at[1]], seen: now, ..*g };
        let new: Vec<Gap> = seen.iter().map(world).collect();
        // A second leaf that opens moves the middle and not the wall: along the way out it is always right.
        let off = new.iter().filter_map(|n| self.gaps.iter().find(|g| g.is(n)).map(|g| [n.at[0] - g.at[0], n.at[1] - g.at[1]])).min_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1])));
        if let Some(off) = off.filter(|o| o[0].hypot(o[1]) < 1.6) {
            self.gaps.iter_mut().for_each(|g| g.at = [g.at[0] + off[0], g.at[1] + off[1]]);
            self.him.iter_mut().for_each(|h| h.0 = [h.0[0] + off[0], h.0[1] + off[1]]);
        }
        for n in &new {
            self.gaps.retain(|g| !g.is(n));
        }
        self.gaps.extend(&new);
        self.gaps.retain(|g| now < g.seen + 90 * STEPS_PER_S as u64 && away(g.at, at) < 60.0);
        self.him.retain(|h| now < h.1 + 10 * STEPS_PER_S as u64);
        self.left.retain(|l| now < l.1 + AGAIN);
        if let Some(t) = &mut self.task {
            let flat = if t.leaves { t.gap.other_way() } else { t.gap };
            if let Some(g) = self.gaps.iter().filter(|g| g.seen == now).find(|g| g.is(&flat)) {
                t.gap = if t.leaves { g.other_way() } else { *g };
            } else if let Some(off) = off {
                t.gap.at = [t.gap.at[0] + off[0], t.gap.at[1] + off[1]];
            }
        }
        at
    }
}

/// Diagnosis only: the doors and windows of his storey that are in his picture with nothing before them, from where he stands.
pub fn told_gaps(game: &Battle) -> Vec<Gap> {
    let (me, eye) = (game.player(), game.player().eye());
    let mut all = Vec::new();
    for h in game.houses.iter().filter(|h| h.lo[0] - 25.0 < me.x && h.hi[0] + 25.0 > me.x && h.lo[1] - 25.0 < me.z && h.hi[1] + 25.0 > me.z) {
        for o in h.openings.iter().filter(|o| !o.is_well(h.floor) && (o.at[1] - if o.window { 1.6 } else { 1.2 } - me.y).abs() < 1.4) {
            let to = [o.at[0] - me.x, o.at[2] - me.z];
            let side = if to[0] * o.out.sin() + to[1] * o.out.cos() < 0.0 { 0.35 } else { -0.35 };
            let before = [o.at[0] + o.out.sin() * side, o.at[1] + 0.3, o.at[2] + o.out.cos() * side];
            if turn_between(game.looks(), to[0].atan2(to[1])).abs() > 0.85 || game.blocked(eye, before) {
                continue;
            }
            let shut = game.door_shut(o);
            let leaves: Vec<_> = game.leaves(o).into_iter().filter(|d| shut || !game.is_shut(*d)).map(|d| (game.door_at(d), game.door_way(d).1)).collect();
            let n = leaves.len().max(1) as f32;
            let half = if leaves.is_empty() { if o.window { 0.6 } else { 0.9 } } else { leaves.iter().map(|l| l.1).sum() };
            let at = if leaves.is_empty() { to } else { [leaves.iter().map(|l| l.0[0]).sum::<f32>() / n - me.x, leaves.iter().map(|l| l.0[2]).sum::<f32>() / n - me.z] };
            all.push(Gap { at, out: o.out, half, window: o.window, shut, seen: 0 });
        }
    }
    all
}

/// What a picture by the eye and the ways in it say of openings. Houses stand square to the map, so the wall looks one of four ways.
fn seen_gaps(holes: &[WayIn], open: &[(f32, f32)], yaw: f32, inside: bool) -> Vec<Gap> {
    let square = |way: f32| (way / (PI / 2.0)).round() * PI / 2.0;
    let to = |right: f32, metres: f32| [(yaw + right).sin() * metres, (yaw + right).cos() * metres];
    let out = |in_: f32| turn_between(0.0, if inside { in_ } else { in_ + PI });
    let shut = holes.iter().map(|w| Gap { at: to(w.right, w.metres), out: out(square(yaw + w.square)), half: w.wide / 2.0, window: w.window, shut: !w.window, seen: 0 });
    shut.chain(open.iter().map(|(right, wall)| Gap { at: to(*right, *wall), out: out(square(yaw + right)), half: 0.575, window: false, shut: false, seen: 0 })).collect()
}

impl Survivor {
    /// The rules for rooms, before all others. None: nothing of it applies.
    pub(super) fn goes_into_rooms(&mut self, frame: &GameFrame, signs: &Signs, look: &Look) -> Option<Vec<StepInput>> {
        if !self.rooms.on {
            return None;
        }
        let fit = !signs.map_open && signs.aloft.is_none() && signs.speed.is_none() && signs.mag.is_some();
        let yaw = signs.heading.filter(|_| fit)?;
        let told = self.rooms.told.take();
        self.rooms.was_told.clone_from(&told);
        let seen = told.unwrap_or_else(|| {
            if self.third || self.pitch.abs() > 0.03 || look.ways.is_empty() { return Vec::new() }
            let holes = ways_in(&super::super::lifts::lifted(frame), &look.ways, self.focal);
            seen_gaps(&holes, &doorways(&look.ways, |i| self.way_at(i)), yaw, self.indoors)
        });
        self.rooms.learns(seen, self.behind.stands_at(), self.now);
        let foe = self.whom_to_fire_at(look, yaw);
        if let Some(act) = self.looks_with_the_drone(signs, yaw) {
            return Some(self.keeps_rooms(act));
        }
        self.minds_the_plan(yaw);
        if self.rooms.task.is_none() {
            self.begins_a_room(signs, yaw, foe);
        }
        let Some(task) = self.rooms.task else {
            // In a room whoever is seen is fired at at once, and not through magnifying sights.
            return foe.filter(|_| self.indoors && !signs.mag.is_some_and(|m| m == 0)).and_then(|f| self.fires_in_a_room(signs, f, yaw, &[])).map(|a| self.keeps_rooms(a));
        };
        if self.now > task.since + LASTS || task.held > 5 || self.hurry && task.stage == Stage::Comes {
            self.gives_it_up(task);
            return None;
        }
        let act = match foe {
            Some(f) if task.stage != Stage::Comes || f.up > -0.3 => self.answers(signs, task, f, yaw),
            _ => None,
        };
        let act = act.or_else(|| self.goes_on_with_the_room(signs, look, yaw))?;
        Some(self.keeps_rooms(act))
    }

    /// Whatever it does here it does by the eye, on its feet, and no other rule's business goes on with it.
    fn keeps_rooms(&mut self, mut act: Vec<StepInput>) -> Vec<StepInput> {
        self.behind.leaves();
        (self.by_eye, self.want, self.scan, self.last_way, self.hold) = (self.now + 45, None, None, None, 0);
        if self.lies || self.low {
            let mut up = Vec::new();
            let low = self.low;
            self.stand(&mut up);
            if low && self.low {
                self.low = false;
                up.push(StepInput::hold(&["c"], 1));
            }
            up.extend(act);
            act = up;
        }
        self.turns_past_the_others(&mut act);
        act
    }

    fn gives_it_up(&mut self, task: Task) {
        self.rooms.did.given_up += 1;
        self.rooms.left.push((task.gap.at, self.now));
        self.rooms.task = None;
    }

    /// Somebody heard on the other side of this wall a moment ago: where.
    pub(super) fn heard_behind(&self, gap: &Gap) -> Option<P> {
        let at = self.behind.stands_at();
        [NoiseKind::Steps, NoiseKind::Reload, NoiseKind::Shot].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 6.0 && b.sure > 0.5 && b.metres < 25.0).map(|b| [at[0] + b.at.sin() * b.metres, at[1] + b.at.cos() * b.metres]).find(|p| { let (out, along) = gap.of(*p); (-13.0..0.4).contains(&out) && along.abs() < 11.0 })
    }

    /// Where it believes somebody behind this wall: seen, or said, or heard.
    fn him_behind(&self, gap: &Gap) -> Option<P> {
        self.rooms.him.iter().filter(|h| { let (out, along) = gap.of(h.0); (-13.0..0.2).contains(&out) && along.abs() < 11.0 }).max_by_key(|h| h.1).map(|h| h.0)
    }

    /// Whether this is a door of the house it wants into by the map, or somebody was heard behind it.
    fn is_wanted(&self, gap: &Gap) -> bool {
        let at = self.behind.stands_at();
        let (cell, mine) = (self.cell_m(), self.here());
        let of_it = || self.house_m.zip(self.wants_into).zip(mine).is_some_and(|((_, house), me)| apart((me.0 + (gap.at[0] - at[0]) / cell, me.1 + (gap.at[1] - at[1]) / cell), house) * cell < 11.5);
        of_it() || self.heard_behind(gap).is_some() || self.him_behind(gap).is_some()
    }

    fn begins_a_room(&mut self, signs: &Signs, yaw: f32, foe: Option<Sight>) {
        if std::env::var_os("BATTLE_ROOMS").is_some() {
            let at = self.behind.stands_at();
            eprintln!("[BATTLE ROOMS] t{} at {at:.1?} indoors {} hurry {} house {:?} wants {:?} yaw {:.0} gaps {:?}", self.now, self.indoors, self.hurry, self.house_m, self.wants_into, yaw.to_degrees(), self.rooms.gaps.iter().map(|g| (away(g.at, at), g.of(at), g.window, g.shut, self.is_wanted(g), self.now - g.seen)).collect::<Vec<_>>());
        }
        if self.indoors || self.hurry || signs.health < 35.0 || foe.is_some_and(|f| f.up > -0.05) {
            return;
        }
        let at = self.behind.stands_at();
        let new = |g: &&Gap| !g.window && g.of(at).0 > 0.2 && away(g.at, at) < DOORS_M && self.rooms.left.iter().all(|l| away(l.0, g.at) > 2.0);
        let found = self.rooms.gaps.iter().filter(new).filter(|g| self.is_wanted(g)).min_by(|a, b| away(a.at, at).total_cmp(&away(b.at, at))).copied();
        if let Some(gap) = found {
            self.sets_out_for(gap, false);
            self.leads_the_others(yaw);
        }
    }

    pub(super) fn sets_out_for(&mut self, gap: Gap, leaves: bool) {
        let at = self.behind.stands_at();
        let along = gap.of(at).1;
        let side = if along < 0.0 { -1.0 } else { 1.0 };
        self.rooms.did.begun += 1;
        self.rooms.clear_at = None;
        self.rooms.task = Some(Task { gap, side, to: side, stage: Stage::Comes, since: self.now, stage_since: self.now, angle: BEGINS, held: 0, from: at, peeks: 0, leaves });
    }

    /// Out of a room when it is not sure that nobody is out there: as into one.
    pub(super) fn leaves_by_the_rules(&mut self) -> bool {
        let at = self.behind.stands_at();
        if !self.rooms.on || self.rooms.task.is_some() || self.hurry || self.risk == Risk::Calm {
            return false;
        }
        let found = self.rooms.gaps.iter().filter(|g| !g.window && !g.shut && g.of(at).0 < -0.2 && away(g.at, at) < 14.0 && self.rooms.left.iter().all(|l| away(l.0, g.at) > 2.0)).min_by(|a, b| away(a.at, at).total_cmp(&away(b.at, at))).copied();
        let Some(gap) = found else { return false };
        self.sets_out_for(gap.other_way(), true);
        true
    }

    pub(super) fn now_does(&mut self, stage: Stage) {
        if let Some(t) = &mut self.rooms.task {
            (t.stage, t.stage_since) = (stage, self.now);
        }
    }

    /// Of all it sees in the room the one nearest to the middle of its picture, if he is its business (rooms_together.rs).
    fn whom_to_fire_at(&mut self, look: &Look, yaw: f32) -> Option<Sight> {
        let all = look.sights.iter().filter(|s| s.kind == SightKind::Person).copied();
        let foe = all.filter(|s| self.is_my_business(yaw + s.right)).min_by(|a, b| a.right.abs().total_cmp(&b.right.abs()))?;
        // How far off he is says where he stands in the picture.
        let (far, at) = (self.own.away().clamp(1.0, 40.0), self.behind.stands_at());
        let place = [at[0] + (yaw + foe.right).sin() * far, at[1] + (yaw + foe.right).cos() * far];
        self.rooms.him.retain(|h| away(h.0, place) > 2.5);
        self.rooms.him.push((place, self.now));
        Some(foe)
    }

    /// From the shoulder and at once, until he falls. `keys`: what it holds meanwhile, as to lean out.
    fn fires_in_a_room(&mut self, signs: &Signs, foe: Sight, yaw: f32, keys: &[&str]) -> Option<Vec<StepInput>> {
        if self.third {
            return Some(vec![StepInput::wait(1)]);
        }
        if !self.may_fire_here(yaw + foe.right) {
            return None;
        }
        self.rooms.did.bursts += 1;
        let mut act = self.aim(foe.right, foe.up);
        if self.own.knows() {
            act.extend(self.own.burst(signs.single, false, 1.0));
        } else {
            act.push(StepInput { buttons: vec!["0".into(), "1".into()], dy: 4, repeat: Repeat(9), ..Default::default() });
        }
        act.iter_mut().for_each(|s| s.keys.extend(keys.iter().map(|k| k.to_string())));
        self.meant = 0.0;
        Some(act)
    }

    /// Somebody is in the picture.
    fn answers(&mut self, signs: &Signs, task: Task, foe: Sight, yaw: f32) -> Option<Vec<StepInput>> {
        if signs.mag == Some(0) {
            if let Some(key) = self.hands.changes(Some(5.0), self.now) {
                return Some(press(key, 23));
            }
            return None;
        }
        let edge = matches!(task.stage, Stage::Opens | Stage::Beside);
        // It has had its burst and been found: back behind the edge, and out again.
        if edge && (signs.hurt || task.peeks > 0) && signs.mag.is_some() && !on_trial("no-peeks") {
            if let Some(act) = self.comes_out_at(signs, yaw) {
                return Some(act);
            }
        }
        let lean = if edge { self.leans_over(&task) } else { None };
        // Without an edge it does not stand still before his rifle.
        let (aside, drift) = if edge || on_trial("stands") { (None, 0.0) } else { self.steps_out_of_his_line(foe) };
        let keys: Vec<&str> = lean.into_iter().chain(aside).collect();
        let mut act = self.fires_in_a_room(signs, foe, yaw, &keys)?;
        if aside.is_some() {
            // Its feet carry the rifle aside, and the hand brings it back to him.
            let counts = drift / (RAD_PER_COUNT * 0.5);
            let mut owed = 0.0;
            for s in act.iter_mut().filter(|s| s.presses("1")) {
                owed += counts * s.repeat.0 as f32;
                let now = (owed / s.repeat.0 as f32).round();
                s.dx += now as i32;
                owed -= now * s.repeat.0 as f32;
            }
        }
        Some(act)
    }

    /// To one side for two bursts and then to the other, and how far he wanders out of its sights by that in a step.
    fn steps_out_of_his_line(&mut self, foe: Sight) -> (Option<&'static str>, f32) {
        let far = self.own.away().clamp(1.5, 30.0);
        let right = self.rooms.did.bursts / 2 % 2 == 0;
        let _ = foe;
        let each = real::SPEED[0] * 0.5 / STEPS_PER_S as f32 / far;
        (Some(if right { "d" } else { "a" }), if right { -each } else { each })
    }

    /// Where the line from a place to him goes through the wall, in metres past the edge: less than nothing is in the open.
    fn past_the_edge(gap: &Gap, side: f32, from: P, him: P) -> f32 {
        let ((o, a), (i, b)) = (gap.of(from), gap.of(him));
        let (o, i) = (o.max(0.05), i.min(-0.3));
        // The face of the wall that is nearer to him counts for who looks in flat along it.
        let cross = |d: f32| (a + (b - a) * (o - d) / (o - i)) * side - gap.half;
        cross(0.1).max(cross(-0.1))
    }

    /// He whom it saw in there stands where he stood, or near by: it goes back where the wall hides it from there, and from there out by a step and a lean
    /// with the rifle on the place already, fires a burst and is back before he has found it. None: there is no such place.
    fn comes_out_at(&mut self, signs: &Signs, yaw: f32) -> Option<Vec<StepInput>> {
        let task = self.rooms.task?;
        let (him, when) = self.rooms.him.iter().filter(|h| task.gap.of(h.0).0 < -0.2).max_by_key(|h| h.1).copied()?;
        if self.now > when + KNOWN || signs.mag.is_none_or(|m| m < 4) || task.peeks > 7 {
            return None;
        }
        let (at, side, gap) = (self.behind.stands_at(), task.side, task.gap);
        let shown = Self::past_the_edge(&gap, side, at, him);
        let look = way(at, him);
        // Towards the open: to the right of who looks in from the right of who comes out.
        let open = [look.cos() * side, -look.sin() * side];
        let on = |by: f32| [at[0] + open[0] * by, at[1] + open[1] * by];
        if shown < HIDDEN_M {
            let back = (1..30).map(|k| -0.05 * k as f32).find(|by| Self::past_the_edge(&gap, side, on(*by), him) >= HIDDEN_M)?;
            if gap.of(on(back)).0 < 0.4 {
                return None;
            }
            self.rooms.task.as_mut()?.peeks += 1;
            return Some(self.sidles(yaw, on(back - 0.05), look, false, 10, &[]));
        }
        let lean = if self.behind.out == behind::Out::Leans { super::super::lean::eye_goes(false)[0] } else { 0.0 };
        let step = (0..36).map(|k| 0.05 * k as f32).find(|by| Self::past_the_edge(&gap, side, on(by + lean), him) < -SEES_M)?;
        self.rooms.task.as_mut()?.peeks += 1;
        self.rooms.did.peeks += 1;
        let keys: Vec<&str> = self.leans_over(&task).into_iter().collect();
        let eye = on(step + lean);
        let far = away(eye, him);
        if !self.may_fire_here(way(eye, him)) {
            return Some(vec![StepInput::wait(4)]);
        }
        // His chest lies under the eye.
        let mut act = self.aim(turn_between(yaw, way(eye, him)), -(0.42f32 / far.max(1.0)).atan() - self.pitch);
        let pace = real::SPEED[0] / STEPS_PER_S as f32;
        let steps = (step / pace).round() as u32;
        let go = |dir: &str, n: u32, lean: bool, buttons: &[&str]| StepInput { keys: lean.then(|| keys.iter().map(|k| k.to_string())).into_iter().flatten().chain((!dir.is_empty()).then(|| dir.to_string())).collect(), buttons: buttons.iter().map(|b| b.to_string()).collect(), repeat: Repeat(n), ..Default::default() };
        let (there, back) = if side > 0.0 { ("d", "a") } else { ("a", "d") };
        if steps < 5 {
            act.push(go("", 5 - steps, true, &["1"]));
        }
        if steps > 0 {
            act.push(go(there, steps, true, &["1"]));
        }
        act.push(go("", SHOOTS, true, &["0", "1"]));
        act.push(go(back, steps.max(1), false, &[]));
        self.rooms.did.bursts += 1;
        self.meant = 0.0;
        Some(act)
    }

    /// The key that leans it past the edge: it looks in, so what is open lies to its right when it stands to the right of who comes out.
    fn leans_over(&self, task: &Task) -> Option<&'static str> {
        (self.behind.out == behind::Out::Leans).then_some(if task.side > 0.0 { "e" } else { "q" })
    }

    fn goes_on_with_the_room(&mut self, signs: &Signs, look: &Look, yaw: f32) -> Option<Vec<StepInput>> {
        let task = self.rooms.task?;
        let (at, gap) = (self.behind.stands_at(), task.gap);
        match task.stage {
            Stage::Comes => {
                let to = self.place_of_mine(&task);
                let (out, along) = gap.of(at);
                let (along, edge) = (along * task.side, gap.half);
                if away(at, to) < 0.35 {
                    self.now_does(Stage::Beside);
                    return self.stands_beside(signs, yaw);
                }
                // Never across what can be seen from inside: first to the wall some metres beside the door, and then along it.
                let wide = gap.place(1.2, task.side * (edge + 2.8));
                let straight = along > edge + 0.4 && (out < 2.2 || along - edge > out);
                let to = if straight { to } else { wide };
                Some(self.goes_to(yaw, to, &look.ways, away(at, gap.at) < SOFTLY_M + 1.0))
            }
            Stage::Beside => self.stands_beside(signs, yaw),
            Stage::Opens => self.opens_the_angle(signs, yaw),
            Stage::GoesIn => self.goes_through(yaw, look),
            Stage::Sweeps(left) => Some(self.sweeps(signs, yaw, left)),
            Stage::Keeps => self.keeps_his_place(signs, yaw),
        }
    }

    /// Beside the frame, a step off the wall; the others of a squad behind it (rooms_together.rs).
    pub(super) fn beside(&self, task: &Task) -> P {
        task.gap.place(OFF_IT, task.side * (task.gap.half + PAST_IT))
    }

    /// It stands beside the frame: loads if it must, opens the door, listens.
    fn stands_beside(&mut self, signs: &Signs, yaw: f32) -> Option<Vec<StepInput>> {
        let task = self.rooms.task?;
        let at = self.behind.stands_at();
        if self.is_to_keep_out() {
            self.now_does(Stage::Keeps);
            return self.keeps_his_place(signs, yaw);
        }
        if signs.mag.is_some_and(|m| m < 15) && signs.spare > 0 {
            return Some(press("r", if signs.mag == Some(0) { 95 } else { 74 }));
        }
        let leaf = task.gap.place(0.0, if task.gap.half > 0.8 { task.side * task.gap.half / 2.0 } else { 0.0 });
        let off = turn_between(yaw, way(at, leaf));
        if task.gap.shut {
            self.rooms.did.opened += 1;
            self.opened += 1;
            let mut act = self.aim(off, -self.pitch);
            act.extend([StepInput::hold(&["f"], 1), StepInput::wait(15)]);
            if self.rooms.did.opened % 4 == 0 {
                // The key did not move it: not near enough, or something else took it.
                self.rooms.task.as_mut()?.held += 2;
            }
            return Some(act);
        }
        if let Some(act) = self.throws_it_in(signs, yaw, &task) {
            return Some(act);
        }
        if !self.the_others_are_ready() {
            let mut act = self.aim(off, -self.pitch);
            act.push(StepInput::wait(9));
            return Some(act);
        }
        // One still moment for the ears.
        if self.now < task.stage_since + 10 {
            let mut act = self.aim(off, -self.pitch);
            act.push(StepInput::wait(10));
            return Some(act);
        }
        self.now_does(Stage::Opens);
        self.opens_the_angle(signs, yaw)
    }

    /// A piece farther round the edge of the frame, leaning out before its feet, and a still moment.
    fn opens_the_angle(&mut self, signs: &Signs, yaw: f32) -> Option<Vec<StepInput>> {
        let mut task = self.rooms.task?;
        if signs.mag.is_some_and(|m| m < 6) && signs.spare > 0 || signs.hurt && self.hurt_at == Some(self.now) && task.angle > BEGINS + 0.3 {
            // Hit by one it does not see, or with few rounds: back behind the wall.
            task.angle = BEGINS;
            self.rooms.task = Some(task);
            let (to, in_) = (self.beside(&task), turn_between(0.0, task.gap.out + PI));
            self.now_does(Stage::Beside);
            return Some(self.sidles(yaw, to, in_, false, 10, &[]));
        }
        if task.peeks > 0 && !on_trial("no-peeks") {
            if let Some(act) = self.comes_out_at(signs, yaw) {
                return Some(act);
            }
            // He is not there any more, or cannot be met from here: on with the angle.
            self.rooms.task.as_mut()?.peeks = 0;
            task.peeks = 0;
        }
        if task.angle > ENDS {
            self.now_does(Stage::GoesIn);
            self.rooms.did.went_in += 1;
            self.says_it_goes();
            self.rooms.task.as_mut()?.to = self.which_corner(&task);
            return self.goes_through(yaw, &Look::default());
        }
        let edge = task.gap.half;
        let to = task.gap.place(0.1 + ARC_M * task.angle.sin(), task.side * (edge + ARC_M * task.angle.cos()));
        task.angle += PIECE;
        let frame = task.gap.place(0.0, task.side * edge);
        // At the piece that comes into view beside the frame; or at him, if it knows where he is.
        let him = self.him_behind(&task.gap).map(|h| way(to, h)).filter(|w| turn_between(way(to, frame), *w).abs() < 1.2);
        let look = him.unwrap_or(way(to, frame) + task.side * 0.25);
        self.rooms.task = Some(task);
        let lean = self.leans_over(&task);
        let keys: Vec<&str> = lean.into_iter().collect();
        let mut act = self.sidles(yaw, to, look, true, 12, &keys);
        act.push(StepInput::hold(&keys, STILL));
        Some(act)
    }

    /// The corner beside the door that it has not seen into, unless somebody is known to be in the other.
    fn which_corner(&self, task: &Task) -> f32 {
        match self.him_behind(&task.gap).or_else(|| self.heard_behind(&task.gap)).map(|p| task.gap.of(p)) {
            Some((out, along)) if out > -3.0 && along * task.side < -1.0 => -task.side,
            _ => task.side,
        }
    }

    /// Through the door and out of it at once, along the wall.
    fn goes_through(&mut self, yaw: f32, look: &Look) -> Option<Vec<StepInput>> {
        let mut task = self.rooms.task?;
        let (at, gap) = (self.behind.stands_at(), task.gap);
        let (out, along) = gap.of(at);
        if !look.ways.is_empty() && away(at, task.from) < 0.05 {
            task.held += 1;
        }
        task.from = at;
        self.rooms.task = Some(task);
        let corner = gap.place(-IN_M, task.to * (gap.half + 4.0));
        if out > -0.45 {
            // To the middle of it first, or the frame holds the shoulder.
            let free = (gap.half - 0.38).max(0.0);
            let to = if along.abs() > free && out > 0.35 { gap.place(0.45, along.clamp(-free, free)) } else { gap.place(-IN_M, along.clamp(-free, free)) };
            return Some(self.sidles(yaw, to, if out > 0.3 { gap.out + PI } else { way(at, corner) }, false, 9, &[]));
        }
        let to = gap.place(-IN_M, task.to * (gap.half + ALONG_M));
        if (along * task.to) < gap.half + ALONG_M - 0.3 && self.now < task.stage_since + 75 {
            return Some(self.sidles(yaw, to, way(at, corner), false, 8, &[]));
        }
        self.is_through(task.leaves);
        self.now_does(Stage::Sweeps(4));
        Some(self.aim(turn_between(yaw, way(at, corner)), -self.pitch))
    }

    /// It stands on the other side of the wall, and every other rule is to know.
    fn is_through(&mut self, out: bool) {
        (self.indoors, self.entered, self.got_out, self.boxed, self.shut_for, self.claims) = (!out, !out, false, 0, 0, 0);
        (self.leapt, self.tried_way, self.house_m, self.door) = (None, None, None, None);
    }

    /// From the corner it went to along the whole room to the other.
    fn sweeps(&mut self, signs: &Signs, yaw: f32, left: u32) -> Vec<StepInput> {
        let Some(task) = self.rooms.task else { return vec![StepInput::wait(1)] };
        let (gap, in_) = (task.gap, task.gap.out + PI);
        // Looking in, what lies on the side it went to is on its left when that is the right of who comes out.
        let corner = -task.to;
        let ways = [-corner * 1.15, 0.0, corner * 0.6, corner * 1.2];
        if left == 0 || signs.mag == Some(0) {
            self.rooms.did.cleared += 1;
            self.rooms.clear_at = Some(self.now);
            self.rooms.left.push((gap.at, self.now));
            self.rooms.task = None;
            self.says_it_is_clear();
            return vec![StepInput::wait(1)];
        }
        self.now_does(Stage::Sweeps(left - 1));
        let mut act = self.aim(turn_between(yaw, in_ + ways[left as usize - 1]), -self.pitch);
        act.push(StepInput::wait(3));
        act
    }

    /// Something that blinds, over the doorstep, when somebody is known to be in there.
    fn throws_it_in(&mut self, signs: &Signs, yaw: f32, task: &Task) -> Option<Vec<StepInput>> {
        let him = self.him_behind(&task.gap).or_else(|| self.heard_behind(&task.gap))?;
        if signs.stuns == 0 || !self.like || !self.real || task.leaves || self.a_mate_is_inside(&task.gap) {
            return None;
        }
        // From beside the frame across the doorway into the room: at a place on the floor two to four metres behind the door.
        let (at, gap) = (self.behind.stands_at(), task.gap);
        let to = gap.place(gap.of(him).0.clamp(-4.5, -2.0), -task.side * (gap.half * 0.3));
        let aside = way(at, to);
        let edge = way(at, gap.place(0.1, task.side * (gap.half - 0.2)));
        // The frame stands between: a step out first.
        let wide = turn_between(edge, aside) * task.side;
        if wide < 0.0 && task.angle <= BEGINS {
            let spot = gap.place(1.25, task.side * (gap.half + 0.15));
            if away(spot, at) > 0.3 && self.now < task.stage_since + 120 {
                return Some(self.sidles(yaw, spot, way(spot, to), false, 10, &[]));
            }
        }
        self.holds = [signs.grenades > 0, signs.smokes > 0, true];
        self.rooms.did.stuns += 1;
        let mut act = self.throw("8", turn_between(yaw, aside), -0.55);
        // Back behind the wall before it bursts, with the eyes away from it.
        let back = way(at, self.beside(task));
        act.extend(turn(turn_between(aside, back), &["w"]));
        act.push(StepInput::hold(&["w"], 5));
        Some(act)
    }

    /// Sideways, forwards or back to a place with the rifle on another: by the one of the eight ways of the keys that fits best.
    pub(super) fn sidles(&mut self, yaw: f32, to: P, look: f32, softly: bool, most: u32, keys: &[&str]) -> Vec<StepInput> {
        const WAYS8: [&[&str]; 8] = [&["w"], &["w", "d"], &["d"], &["s", "d"], &["s"], &["s", "a"], &["a"], &["w", "a"]];
        let at = self.behind.stands_at();
        let far = away(at, to);
        let mut act = self.aim(turn_between(yaw, look), -self.pitch);
        act.iter_mut().for_each(|s| s.keys.extend(keys.iter().map(|k| k.to_string())));
        if far < 0.1 {
            return act;
        }
        let k = (turn_between(look, way(at, to)) / (PI / 4.0)).round() as i32;
        let pace = if softly { real::WALK } else { real::SPEED[0] };
        let steps = ((far / pace * STEPS_PER_S as f32).round() as u32).clamp(1, most);
        let mut go = StepInput::hold(WAYS8[k.rem_euclid(8) as usize], steps);
        go.keys.extend(keys.iter().map(|k| k.to_string()));
        if softly {
            go.keys.push("LeftControl".into());
        }
        act.push(go);
        self.goes_by_its_own_steps(way(at, to), steps as f32 / STEPS_PER_S as f32 * pace);
        act
    }

    fn goes_by_its_own_steps(&mut self, way: f32, metres: f32) {
        (self.meant, self.runs) = (metres, Some(way));
    }

    /// On its feet to a place, looking where it goes, round what stands in the way.
    pub(super) fn goes_to(&mut self, yaw: f32, to: P, ways: &[f32], softly: bool) -> Vec<StepInput> {
        let at = self.behind.stands_at();
        let (off, far) = (turn_between(yaw, way(at, to)), away(at, to));
        if off.abs() > 0.6 && !ways.is_empty() {
            return self.aim(off, -self.pitch);
        }
        let reach = far.min(5.0);
        let costs = |i: usize| (self.way_at(i) - off).abs() * 2.5 + (reach - ways[i]).max(0.0) * 2.0;
        let (right, open) = (0..ways.len()).min_by(|a, b| costs(*a).total_cmp(&costs(*b))).filter(|i| ways[*i] < reach + 0.2 || ways[(0..ways.len()).min_by(|a, b| (self.way_at(*a) - off).abs().total_cmp(&(self.way_at(*b) - off).abs())).unwrap_or(0)] < reach).map_or((off, reach + 0.3), |i| (self.way_at(i), ways[i]));
        let metres = far.min(open - 0.2).min(if softly { 1.5 } else { 4.0 });
        if let Some(t) = self.rooms.task.as_mut() {
            // It has not come on since the last look.
            t.held = if away(at, t.from) < 0.08 && !ways.is_empty() { t.held + 1 } else { t.held.min(4) };
            t.from = at;
        }
        let mut act = self.aim(right, -self.pitch);
        if metres < 0.15 {
            act.extend([StepInput::hold(&[if right > 0.0 { "a" } else { "d" }, "s"], 6)]);
            return act;
        }
        let (keys, pace): (&[&str], f32) = if softly { (&["w"], real::SPEED[0]) } else { (&["w", "LeftShift"], real::SPRINT_ARMED) };
        let steps = ((metres / pace * STEPS_PER_S as f32).round() as u32).clamp(1, 24);
        act.push(StepInput::hold(keys, steps));
        self.goes_by_its_own_steps(yaw + right, steps as f32 / STEPS_PER_S as f32 * pace);
        act
    }
}
