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
const PAST_IT: f32 = 1.0;
const OFF_IT: f32 = 0.55;
/// The arc about the edge of the frame on which it opens the angle: how wide, where it begins and ends (0 along the wall, a quarter turn straight out).
const ARC_M: f32 = 1.15;
const BEGINS: f32 = 0.5;
const ENDS: f32 = 1.75;
/// One piece of it, and steps it stands still after each.
const PIECE: f32 = 0.16;
const STILL: u32 = 1;
/// From here on to the door it goes softly; farther off running feet are heard as far as walking ones matter.
const SOFTLY_M: f32 = 5.0;
/// Who was seen there is met again from the same edge for so long: out, a burst at where he was, and back before he has found it.
const KNOWN: u64 = 7 * STEPS_PER_S as u64;
const SHOOTS: u32 = 8;
/// So far past the edge the eye has to be to see him, and so far behind it the shoulder to be hidden.
const SEES_M: f32 = 0.14;
const HIDDEN_M: f32 = 0.6;
/// So far behind the line past the edge nothing of it is in the open.
const SHOULDER_M: f32 = 0.25;
/// How far down it looks to throw something over the doorstep.
const LOW: f32 = -0.55;
/// Where it stands inside: so far off the wall, and so far past the frame.
const IN_M: f32 = 0.85;
const ALONG_M: f32 = 1.5;
/// So far aside of straight in it looks to have a corner beside the door at the edge of its picture: from the one to the other is less of a turn then.
const CORNER: f32 = 0.9;
/// It is given up after so long, and not tried again at the same door for so long.
const LASTS: u64 = 40 * STEPS_PER_S as u64;
/// From beside the frame to the doorway it takes so long.
const DASH: u64 = 9;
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

    pub(super) fn is(&self, o: &Gap) -> bool {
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
    /// Back along the wall, and the drone goes in first (rooms_drone.rs).
    Flies,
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
    /// Times in a row it went back behind the edge and was not hidden yet.
    backs: u32,
    /// When it last pressed the key for the door.
    pressed: Option<u64>,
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
    pub climbed: u32,
    /// Throws by a plan, those that went off a wall, and those out of a window or into another storey.
    pub planned: u32,
    pub off_walls: u32,
    pub storeys: u32,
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
    /// Its drone is out and the box in its hands; whom that shows, from where the player stands: told in a diagnosis, and the place for the answer of the eye
    /// that looks at its pictures; and it has looked into this room.
    pub(super) flight: Option<super::rooms_drone::Flight>,
    pub from_above: Option<Vec<P>>,
    /// And what its eye made of that picture, as it makes a [`Look`] of what its chest sees. Where that is, its own reckoning of the flight says.
    pub(super) eye_above: Option<Look>,
    pub(super) scouted: bool,
    /// Stairs: as told from where it stands, as it remembers them with the side the room is on, and its way up.
    pub(super) told_stairs: Option<(P, P, f32)>,
    pub(super) stairs: Option<((P, P), f32, u64)>,
    pub(super) climb: Option<super::rooms_stairs::Climb>,
    /// The marks of the others, from where it stood before its last act was reckoned with.
    pub(super) marks: Vec<(usize, P)>,
    /// Where somebody was last seen, by itself, by a drone or by another of its side.
    pub(super) him: Vec<(P, u64)>,
    pub did: Did,
    /// How it leaned at the end of its last act, to the right; and how high it looked at him whom it saw last.
    leaned: f32,
    his_up: f32,
    /// Its walk round a house to find a door: the middle of it, which sides it has looked at, and since when.
    round: Option<(P, [bool; 4], u64)>,
    /// The room was seen from corner to corner and nobody was there.
    pub clear_at: Option<u64>,
    pub(super) says: super::rooms_together::Says,
    /// The house as far as it is known, from where it stands, and the throw it has made up its mind to: where its feet have to be for it in its own reckoning, and
    /// since when (rooms_throws.rs).
    pub place: Option<super::super::throw_plans::Place>,
    /// Something of its own is in there and bursts then: whoever holds the room is blind, hurt or on his feet for a moment, and that is when it goes in, to the
    /// side he was on. Going in to one who has the door before his rifle it lost nearly always.
    pub(super) goes_at: Option<(u64, f32)>,
    /// It goes in on the heels of that, since then: in one go, and not piece by piece.
    dashes: Option<u64>,
    /// The same of something that it threw up the stairs.
    pub(super) climbs_at: Option<u64>,
    /// When it last threw something out of a room it holds.
    pub(super) threw_out: u64,
    /// How often it went for somebody upstairs of whom it only knew.
    pub(super) climbed_for: u32,
    /// It was told that somebody is in there.
    pub knows_of_him: bool,
    /// When somebody was last heard or seen in the room it is at.
    pub(super) heard_in: Option<u64>,
    pub(super) throws: Option<(super::super::throw_plans::Throw, super::super::throw_plans::What, u64)>,
    /// It stays in a room and lets him come (rooms_hold.rs): how, and where it is with that.
    pub holds: Option<super::rooms_hold::Holds>,
    /// It has nothing to do but that, as in a drill. Else it stays only for as long as it hears him come.
    pub stays: bool,
    pub(super) hold: Option<super::rooms_hold::Hold>,
}

impl Rooms {
    pub fn of(config: &super::super::BattleConfig) -> Self {
        Rooms { on: config.rooms && !on_trial("no-rooms"), places: config.rooms, holds: if !config.rooms || !config.inertia || on_trial("lets-nobody-come") { None } else { super::rooms_hold::Holds::on_trial().or(Some(super::rooms_hold::Holds::Cued)) }, stays: super::rooms_hold::Holds::on_trial().is_some(), ..Rooms::default() }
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

    /// Before the door a lamp only says where it stands; inside it shows the corners and blinds who sits there.
    pub(super) fn wants_light(&self) -> Option<bool> {
        self.task.map(|t| matches!(t.stage, Stage::GoesIn | Stage::Sweeps(_)) && !t.leaves)
    }

    /// For a log.
    pub fn says(&self) -> String {
        self.task.map_or("no room".into(), |t| format!("{:?} side {} to {} angle {:.2} gap {:.1?} out {:.2} half {:.2} shut {}", t.stage, t.side, t.to, t.angle, t.gap.at, t.gap.out, t.gap.half, t.gap.shut))
    }

    /// What the last look showed, from where it stands. A door it knows says where it stands itself: its steps alone go wrong along a wall.
    fn learns(&mut self, seen: Vec<Gap>, at: P, now: u64) -> P {
        let world = |g: &Gap| Gap { at: [g.at[0] + at[0], g.at[1] + at[1]], seen: now.max(1), ..*g };
        let new: Vec<Gap> = seen.iter().map(world).collect();
        // A second leaf that opens moves the middle and not the wall: along the way out it is always right.
        let off = new.iter().filter_map(|n| self.gaps.iter().find(|g| g.is(n)).map(|g| [n.at[0] - g.at[0], n.at[1] - g.at[1]])).min_by(|a, b| a[0].hypot(a[1]).total_cmp(&b[0].hypot(b[1])));
        if let Some(off) = off.filter(|o| o[0].hypot(o[1]) < 1.6) {
            self.gaps.iter_mut().for_each(|g| g.at = [g.at[0] + off[0], g.at[1] + off[1]]);
            self.him.iter_mut().for_each(|h| h.0 = [h.0[0] + off[0], h.0[1] + off[1]]);
            if let Some(r) = &mut self.round { r.0 = [r.0[0] + off[0], r.0[1] + off[1]]; }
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
            // Of a door it only heard of it knows the place by two maps, each wrong by a metre or two: the first it sees in a wall that looks the same way is it.
            let only_heard = |g: &&Gap| t.gap.seen == 0 && !g.window && turn_between(g.out, flat.out).abs() < 0.5 && away(g.at, flat.at) < 5.0;
            if let Some(g) = self.gaps.iter().filter(|g| g.seen == now.max(1)).find(|g| g.is(&flat) || only_heard(g)) {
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
        if self.rooms.flight.is_some() {
            if let Some(act) = self.flies_on(frame, signs) {
                return Some(act);
            }
        }
        let fit = !signs.map_open && signs.aloft.is_none() && signs.speed.is_none() && signs.mag.is_some();
        let yaw = signs.heading.filter(|_| fit)?;
        self.minds_who_goes();
        let told = self.rooms.told.take();
        self.rooms.was_told.clone_from(&told);
        let seen = told.unwrap_or_else(|| {
            if self.third || self.pitch.abs() > 0.03 || look.ways.is_empty() { return Vec::new() }
            let holes = ways_in(&super::super::lifts::lifted(frame), &look.ways, self.focal);
            seen_gaps(&holes, &doorways(&look.ways, |i| self.way_at(i)), yaw, self.indoors)
        });
        self.rooms.learns(seen, self.behind.stands_at(), self.now);
        let foe = self.whom_to_fire_at(look, yaw);
        if self.others.is_some() && self.on_the_island().is_none() && foe.is_none() && !signs.hurt && self.asked < 6 {
            // Words about places are of no use to who has not looked at the map.
            return Some(self.ask_map());
        }
        self.minds_the_plan(yaw);
        if let Some(act) = self.holds_a_room(signs, look, foe, yaw) {
            return Some(self.keeps_rooms(act));
        }
        if self.rooms.task.is_none() {
            self.begins_a_room(signs, yaw, foe);
        }
        if self.rooms.task.is_none() && foe.is_none() {
            if let Some(act) = self.looks_for_a_door(signs, yaw, look) {
                return Some(self.keeps_rooms(act));
            }
        }
        if self.rooms.task.is_none() {
            if let Some(act) = self.goes_up(signs, foe, yaw) {
                return Some(self.keeps_rooms(act));
            }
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
            Some(f) if task.stage != Stage::Comes || f.up > -0.3 => self.answers(signs, task, f, yaw).or_else(|| self.keeps_him_before_it(signs, f, yaw)),
            _ => None,
        };
        let act = act.or_else(|| self.answers_one_it_does_not_see(signs, foe, yaw)).or_else(|| self.goes_on_with_the_room(signs, look, yaw))?;
        Some(self.keeps_rooms(act))
    }

    /// Whatever it does here it does by the eye, on its feet, and no other rule's business goes on with it.
    fn keeps_rooms(&mut self, mut act: Vec<StepInput>) -> Vec<StepInput> {
        // Where somebody may stand behind the next edge the rifle is up before he is seen, as long as the arms carry it.
        let near = self.rooms.task.is_some_and(|t| matches!(t.stage, Stage::Opens | Stage::GoesIn | Stage::Sweeps(_)) || t.stage == Stage::Beside && !t.gap.shut);
        self.ready = near && !on_trial("carries-it-low") && self.own.arms > if self.ready_before { 0.1 } else { 0.35 } || self.rooms.hold.is_some_and(|h| h.up);
        self.ready_before = self.ready;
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
        // It takes some steps to lean: the end of the act says how it stands at the next look.
        let held = |key: &str| act.iter().rev().take_while(|s| s.has(key)).map(|s| s.repeat.0).sum::<u32>() as f32 / super::super::lean::STEPS as f32;
        self.rooms.leaned = if held("e") > 0.0 { (self.rooms.leaned.max(0.0) + held("e")).min(1.0) } else if held("q") > 0.0 { (self.rooms.leaned.min(0.0) - held("q")).max(-1.0) } else { 0.0 };
        act
    }

    pub(super) fn gives_it_up(&mut self, task: Task) {
        self.rooms.did.given_up += 1;
        if std::env::var_os("BATTLE_MATES").is_some() {
            eprintln!("[BATTLE GIVES UP] t{} {:?} held {} since {} hurry {} rank {}", self.now, task.stage, task.held, self.now - task.since, self.hurry, self.my_rank());
        }
        self.rooms.left.push((task.gap.at, self.now));
        self.leaves_the_plan();
    }

    /// Somebody heard on the other side of this wall a moment ago: where.
    pub(super) fn heard_behind(&self, gap: &Gap) -> Option<P> {
        let at = self.behind.stands_at();
        [NoiseKind::Steps, NoiseKind::Reload, NoiseKind::Shot].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 6.0 && b.sure > 0.5 && b.metres < 25.0).map(|b| [at[0] + b.at.sin() * b.metres, at[1] + b.at.cos() * b.metres]).find(|p| { let (out, along) = gap.of(*p); (-13.0..0.4).contains(&out) && along.abs() < 11.0 })
    }

    /// Where it believes somebody behind this wall: seen, or said, or heard.
    pub(super) fn him_behind(&self, gap: &Gap) -> Option<P> {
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
            eprintln!("[BATTLE ROOMS] t{} at {at:.1?} indoors {} hurry {} house {:?} wants {:?} yaw {:.0} gaps {:?}", self.now, self.indoors, self.hurry, self.house_m, self.wants_into, yaw.to_degrees(), self.rooms.gaps.iter().map(|g| (away(g.at, at), g.of(at), g.window, g.shut, self.is_wanted(g), self.now.saturating_sub(g.seen))).collect::<Vec<_>>());
        }
        // Who does not know yet where on the map he is can tell the others of no door.
        let lost = self.others.is_some() && self.on_the_island().is_none();
        if lost || self.indoors || self.hurry || signs.health < 35.0 || foe.is_some_and(|f| f.up > -0.05) {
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

    /// Only windows on this side of the house it wants into: on to the next side, some metres off the wall, and it looks at that.
    fn looks_for_a_door(&mut self, signs: &Signs, yaw: f32, look: &Look) -> Option<Vec<StepInput>> {
        const ROUND_M: f32 = 11.5;
        if self.indoors || self.hurry || signs.hurt || signs.health < 35.0 || look.ways.is_empty() {
            return None;
        }
        let (at, cell) = (self.behind.stands_at(), self.cell_m());
        let (house, me) = (self.wants_into.filter(|_| self.house_m.is_some())?, self.here()?);
        let middle = [at[0] + (house.0 - me.0) * cell, at[1] + (house.1 - me.1) * cell];
        if away(middle, at) > 19.0 {
            return None;
        }
        if self.rooms.round.is_none_or(|r| away(r.0, middle) > 5.0) {
            self.rooms.round = Some((middle, [false; 4], self.now));
        }
        let (_, seen, since) = self.rooms.round.as_mut()?;
        if self.now > *since + 30 * STEPS_PER_S as u64 || seen.iter().all(|s| *s) {
            return None;
        }
        let side = |p: P| (way(middle, p) / (PI / 2.0)).round().rem_euclid(4.0) as usize;
        let square = turn_between(way(middle, at), side(at) as f32 * PI / 2.0);
        let off = turn_between(yaw, way(at, middle));
        if !seen[side(at)] && square.abs() < 0.6 {
            if off.abs() > 0.3 {
                return Some(self.aim(off, -self.pitch));
            }
            seen[side(at)] = true;
        }
        let (next, over) = (1..4).flat_map(|k| [(side(at) + k) % 4, (side(at) + 4 - k) % 4]).filter(|k| !seen[*k]).map(|k| (k, turn_between(way(middle, at), k as f32 * PI / 2.0))).min_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))?;
        let _ = next;
        // Round the corner and not through it.
        let to = way(middle, at) + over.clamp(-0.7, 0.7);
        let goal = [middle[0] + to.sin() * ROUND_M, middle[1] + to.cos() * ROUND_M];
        Some(self.goes_to(yaw, goal, &look.ways, false))
    }

    pub(super) fn sets_out_for(&mut self, gap: Gap, leaves: bool) {
        let at = self.behind.stands_at();
        let along = gap.of(at).1;
        let side = if along < 0.0 { -1.0 } else { 1.0 };
        self.rooms.did.begun += 1;
        (self.rooms.clear_at, self.rooms.scouted) = (None, false);
        self.rooms.task = Some(Task { gap, side, to: side, stage: Stage::Comes, since: self.now, stage_since: self.now, angle: BEGINS, held: 0, from: at, peeks: 0, backs: 0, pressed: None, leaves });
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
        // And it saw him from where its head was: leaning that is beside its feet.
        let (far, feet, lean) = (self.own.away().clamp(1.0, 40.0), self.behind.stands_at(), self.rooms.leaned * super::super::lean::eye_goes(false)[0]);
        let at = [feet[0] + yaw.cos() * lean, feet[1] - yaw.sin() * lean];
        self.rooms.his_up = self.pitch + foe.up + self.up_to_his_head(foe.up, self.heard_at(yaw + foe.right));
        let place = [at[0] + (yaw + foe.right).sin() * far, at[1] + (yaw + foe.right).cos() * far];
        self.rooms.him.retain(|h| away(h.0, place) > 2.5);
        self.rooms.him.push((place, self.now));
        Some(foe)
    }

    /// From the shoulder and at once, until he falls. `keys`: what it holds meanwhile, as to lean out.
    pub(super) fn fires_in_a_room(&mut self, signs: &Signs, foe: Sight, yaw: f32, keys: &[&str]) -> Option<Vec<StepInput>> {
        if self.third {
            return Some(vec![StepInput::wait(1)]);
        }
        let (feet, lean) = (self.behind.stands_at(), self.rooms.leaned * super::super::lean::eye_goes(false)[0]);
        if !self.line_is_clear([feet[0] + yaw.cos() * lean, feet[1] - yaw.sin() * lean], yaw + foe.right, 10.0) {
            return None;
        }
        self.rooms.did.bursts += 1;
        let more = self.up_to_his_head(foe.up, self.heard_at(yaw + foe.right));
        let mut act = self.aim(foe.right, foe.up + more);
        if self.own.knows() {
            act.extend(self.own.burst(signs.single, false, 1.0));
        } else {
            act.push(StepInput { buttons: vec!["0".into(), "1".into()], dy: 4, repeat: Repeat(9), ..Default::default() });
        }
        if !on_trial("slides-blindly") {
            let far = self.heard_at(yaw + foe.right).unwrap_or(self.own.away()).clamp(1.5, 40.0);
            self.keeps_on_him_as_it_runs_out(&mut act, keys, [(yaw + foe.right).sin() * far, (yaw + foe.right).cos() * far]);
        }
        self.fires_short_near_the_others(&mut act, yaw + foe.right);
        act.iter_mut().for_each(|s| s.keys.extend(keys.iter().map(|k| k.to_string())));
        self.meant = 0.0;
        Some(act)
    }

    /// Who lets go of the keys in a run slides on for more than a metre, and who stands five metres before it is then a good way beside where it looked. The
    /// rifle goes round by as much, from the moment it thinks to the last round; and so it does while the head goes aside to lean. `him`: from where it is now.
    fn keeps_on_him_as_it_runs_out(&self, act: &mut [StepInput], keys: &[&str], him: P) {
        let leans_to = if keys.contains(&"e") { 1.0 } else if keys.contains(&"q") { -1.0 } else { 0.0 };
        let (reach, step) = (super::super::lean::eye_goes(false)[0], 1.0 / super::super::lean::STEPS as f32);
        let (off, from) = (way([0.0; 2], him), self.rooms.leaned);
        let mut lean = from;
        let mut slides = self.behind.covers.runs_out().skip(self.thinks as usize);
        let (mut before, mut owed) = (way([0.0; 2], him), 0.0f32);
        for s in act {
            lean += (leans_to - lean).clamp(-step * s.repeat.0.max(1) as f32, step * s.repeat.0.max(1) as f32);
            let (feet, aside) = (slides.nth(s.repeat.0.max(1) as usize - 1).unwrap_or_default(), (lean - from) * reach);
            let now = way([feet[0] + off.cos() * aside, feet[1] - off.sin() * aside], him);
            // At the shoulder the hand is half as fast.
            owed += turn_between(before, now) / (RAD_PER_COUNT * if s.presses("1") { 0.5 } else { 1.0 });
            before = now;
            // No more than a hand can do in one step: what is left over comes with the next.
            let most = super::super::MAX_DX;
            let each = ((owed / s.repeat.0.max(1) as f32).round() as i32).clamp((-most - s.dx).min(0), (most - s.dx).max(0));
            s.dx += each;
            owed -= each as f32 * s.repeat.0.max(1) as f32;
        }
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
        // Before it is through the door it does not stand and fire in it: back to the edge, and from there. But on the heels of what it threw it does not let him
        // find his feet again: it fires where it stands.
        let dashes = self.rooms.dashes.is_some_and(|t| self.now < t + 90);
        if !dashes && task.stage == Stage::GoesIn && task.peeks < 3 && self.my_rank() == 1 && self.may_go_back(&task) && !on_trial("fires-in-the-door") {
            self.now_does(Stage::Opens);
            let t = self.rooms.task.as_mut()?;
            (t.peeks, t.backs, t.angle) = (t.peeks + 1, 0, 1.0);
        }
        if edge {
            // Nobody follows one who has not gone.
            self.says_it_stays();
        }
        let edge = edge || self.rooms.task?.stage == Stage::Opens;
        // It has had its burst and been found: back behind the edge, and out again.
        if edge && !dashes && (signs.hurt || task.peeks > 0) && signs.mag.is_some() && !on_trial("no-peeks") {
            if let Some(act) = self.comes_out_at(signs, yaw) {
                return Some(act);
            }
        }
        let lean = if edge { self.leans_over(&task) } else { None };
        // Without an edge it does not stand still before his rifle.
        let (aside, drift) = if edge || !on_trial("strafes") { (None, 0.0) } else { self.steps_out_of_his_line(foe) };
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

    /// Hit out of a dark room by somebody it does not see: his shot says where he is. On his way back behind the wall, which takes a second with the legs it has,
    /// it fires there, as high as its own eyes, and does not turn its side to him without a word.
    fn answers_one_it_does_not_see(&mut self, signs: &Signs, foe: Option<Sight>, yaw: f32) -> Option<Vec<StepInput>> {
        let task = self.rooms.task?;
        if foe.is_some() || !signs.hurt || self.third || signs.mag.is_none_or(|m| m < 4) || matches!(task.stage, Stage::Sweeps(_) | Stage::Flies) || on_trial("waits-for-eyes") {
            return None;
        }
        let at = self.behind.stands_at();
        let shots = self.sounds.beliefs(NoiseKind::Shot, self.now).into_iter().filter(|b| b.age < 0.6 && b.sure > 0.5 && b.metres < 20.0);
        let him = shots.map(|b| ([at[0] + b.at.sin() * b.metres, at[1] + b.at.cos() * b.metres], b.age)).filter(|(p, _)| { let (out, along) = task.gap.of(*p); (-13.0..0.0).contains(&out) && along.abs() < 11.0 }).min_by(|a, b| a.1.total_cmp(&b.1))?.0;
        // Through the doorway, or there is a wall between them and somebody else has hit it.
        let (o, a) = (task.gap.of(at), task.gap.of(him));
        let through = o.1 + (a.1 - o.1) * (o.0 / (o.0 - a.0).max(0.1));
        if o.0 < 0.0 || through.abs() > task.gap.half + 0.5 || !self.line_is_clear(at, way(at, him), 10.0) {
            return None;
        }
        self.says_it_stays();
        if let Some(t) = &mut self.rooms.task {
            (t.angle, t.peeks) = (BEGINS, 0);
        }
        self.now_does(Stage::Beside);
        self.rooms.did.bursts += 1;
        let to = self.beside(&task);
        let goes = self.sidles(yaw, to, way(at, him), false, 10, &[]);
        let mut act: Vec<StepInput> = goes.into_iter().flat_map(|s| (0..s.repeat.0).map(move |_| StepInput { repeat: Repeat(1), ..s.clone() })).collect();
        let turns = act.iter().take_while(|s| s.dx != 0).count();
        let burst: Vec<StepInput> = if self.own.knows() { self.own.burst(signs.single, false, 1.0) } else { vec![StepInput { buttons: vec!["0".into(), "1".into()], dy: 4, repeat: Repeat(9), ..Default::default() }] };
        for (k, s) in burst.into_iter().flat_map(|s| (0..s.repeat.0).map(move |_| StepInput { repeat: Repeat(1), ..s.clone() })).enumerate() {
            if turns + k == act.len() {
                act.push(StepInput::wait(1));
            }
            let step = &mut act[turns + k];
            // The turn and the hold against the climb of one step together are still one step of the mouse: no hand moves it farther.
            (step.buttons, step.dy) = (s.buttons, (step.dy + s.dy).clamp(-super::super::MAX_DY, super::super::MAX_DY));
        }
        self.fires_short_near_the_others(&mut act, way(at, him));
        Some(act)
    }

    /// In the room with somebody before it, and one of its own in the line: it does not look on round the room as if nobody were there, but keeps the rifle on him
    /// and takes a step to where the line is free.
    fn keeps_him_before_it(&mut self, signs: &Signs, foe: Sight, yaw: f32) -> Option<Vec<StepInput>> {
        if signs.mag == Some(0) || !self.rooms.task.is_some_and(|t| matches!(t.stage, Stage::Sweeps(_))) {
            return None;
        }
        let way = yaw + foe.right;
        let mut act = self.aim(foe.right, foe.up);
        match self.free_side(way, if self.rooms.did.bursts / 2 % 2 == 0 { "d" } else { "a" }) {
            Some(key) => act.push(StepInput::hold(&[key], 4)),
            None => act.push(StepInput::wait(3)),
        }
        self.meant = 0.0;
        Some(act)
    }

    /// It is outside still, and nobody of its own stands at the edge behind it.
    fn may_go_back(&self, task: &Task) -> bool {
        let edge = self.beside(task);
        task.gap.of(self.behind.stands_at()).0 > 0.25 && self.mates_about().iter().all(|(_, _, p)| away(*p, edge) > 1.2)
    }

    /// To one side for two bursts and then to the other, and how far he wanders out of its sights by that in a step.
    fn steps_out_of_his_line(&mut self, foe: Sight) -> (Option<&'static str>, f32) {
        let far = self.own.away().clamp(1.5, 30.0);
        let right = self.rooms.did.bursts / 2 % 2 == 0;
        let _ = foe;
        let each = real::SPEED[0] / STEPS_PER_S as f32 / far;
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
        // Farther behind the edge than it need be: along the arc to where one step shows him, with the rifle on him all the way.
        if shown > HIDDEN_M + 0.25 && task.backs < 3 && !on_trial("no-arc") {
            let on_the_arc = |a: f32| gap.place(0.1 + ARC_M * a.sin(), side * (gap.half + ARC_M * a.cos()));
            let (angle, spot) = (0..24).map(|k| BEGINS + 0.06 * k as f32).map(|a| (a, on_the_arc(a))).find(|(_, p)| Self::past_the_edge(&gap, side, *p, him) < HIDDEN_M + 0.15)?;
            if away(spot, at) > 0.15 {
                let t = self.rooms.task.as_mut()?;
                (t.peeks, t.backs, t.angle) = (t.peeks.max(1), t.backs + 1, angle);
                return Some(self.sidles(yaw, spot, way(spot, him), false, 12, &[]));
            }
        }
        // Somebody of its own or a leaf of the door may stand where it wants to go back to.
        if shown < HIDDEN_M && task.backs < 3 {
            let back = (1..30).map(|k| -0.05 * k as f32).find(|by| Self::past_the_edge(&gap, side, on(*by), him) >= HIDDEN_M)?;
            if gap.of(on(back)).0 < 0.4 {
                return None;
            }
            let t = self.rooms.task.as_mut()?;
            (t.peeks, t.backs) = (t.peeks.max(1), t.backs + 1);
            return Some(self.sidles(yaw, on(back - 0.05), look, false, 10, &[]));
        }
        if signs.health < 50.0 && signs.health_read && signs.medkits > 0 && !signs.hurt {
            self.now_does(Stage::Beside);
            return Some(self.sidles(yaw, self.beside(&task), look, false, 10, &[]));
        }
        let lean = if self.behind.out == behind::Out::Leans { super::super::lean::eye_goes(false)[0] } else { 0.0 };
        // A longer step shows it to the whole room for one of them: then the angle is opened on.
        let step = (0..15).map(|k| 0.05 * k as f32).find(|by| Self::past_the_edge(&gap, side, on(by + lean), him) < -SEES_M)?;
        let t = self.rooms.task.as_mut()?;
        (t.peeks, t.backs) = (t.peeks + 1, 0);
        self.rooms.did.peeks += 1;
        let keys: Vec<&str> = self.leans_over(&task).into_iter().collect();
        let eye = on(step + lean);
        if self.somebody_passes(&gap) {
            // This act is a long one and fires where he is not seen yet: not while another goes through the door.
            self.rooms.task.as_mut()?.backs += 1;
            return (task.backs < 12).then(|| vec![StepInput::wait(5)]);
        }
        if !self.line_is_clear(eye, way(eye, him), 16.0) {
            return Some(vec![StepInput::wait(4)]);
        }
        // His chest lies under the eye.
        let mut act = self.aim(turn_between(yaw, way(eye, him)), self.rooms.his_up - self.pitch);
        let steps = self.behind.covers.legs.steps_for(step, real::SPEED[0], 0.0);
        let go = |dir: &str, n: u32, lean: bool, buttons: &[&str]| StepInput { keys: lean.then(|| keys.iter().map(|k| k.to_string())).into_iter().flatten().chain((!dir.is_empty()).then(|| dir.to_string())).collect(), buttons: buttons.iter().map(|b| b.to_string()).collect(), repeat: Repeat(n), ..Default::default() };
        let (there, back) = if side > 0.0 { ("d", "a") } else { ("a", "d") };
        // It leans while the wall still hides it, and then it takes the step.
        act.push(go("", 5, true, &["1"]));
        if steps > 0 {
            act.push(go(there, steps, true, &["1"]));
        }
        act.push(go("", SHOOTS, true, &["0", "1"]));
        act.push(go(back, steps.max(1), false, &[]));
        self.fires_short_near_the_others(&mut act, way(eye, him));
        self.rooms.did.bursts += 1;
        self.meant = 0.0;
        Some(act)
    }

    /// A drill begins with it in a house.
    pub fn stands_inside(&mut self) {
        self.is_through(false);
    }

    /// The key that leans it past the edge: it looks in, so what is open lies to its right when it stands to the right of who comes out.
    fn leans_over(&self, task: &Task) -> Option<&'static str> {
        (self.behind.out == behind::Out::Leans).then_some(if task.side > 0.0 { "e" } else { "q" })
    }

    fn goes_on_with_the_room(&mut self, signs: &Signs, look: &Look, yaw: f32) -> Option<Vec<StepInput>> {
        let task = self.rooms.task?;
        let (at, gap) = (self.behind.stands_at(), task.gap);
        if let Some((then, side)) = self.rooms.goes_at.filter(|_| matches!(task.stage, Stage::Beside | Stage::Opens)) {
            if self.now + DASH < then {
                // Beside the frame with the rifle up, and not before the doorway: what it threw looks out of it too.
                // Near to the frame: from there it is two paces to the middle of the doorway.
                let mut act = self.sidles(yaw, self.near_the_frame(&task), gap.out + PI, false, (then - self.now).min(6) as u32, &[]);
                let long: u32 = act.iter().map(|s| s.repeat.0).sum();
                let left = ((then - self.now) as u32).saturating_sub(long + DASH as u32).min(6);
                if left > 0 {
                    act.push(StepInput::wait(left));
                }
                return Some(act);
            }
            self.rooms.goes_at = None;
            self.rooms.dashes = Some(self.now);
            self.now_does(Stage::GoesIn);
            self.rooms.did.went_in += 1;
            self.says_it_goes();
            self.rooms.task.as_mut()?.to = side;
            return self.goes_through(yaw, &Look::default());
        }
        match task.stage {
            Stage::Comes => {
                self.does_not_cross();
                let task = self.rooms.task?;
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
            Stage::Sweeps(left) => self.sweeps(signs, look, yaw, left),
            Stage::Flies => self.goes_back_to_fly(yaw),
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
        if signs.health < 50.0 && signs.health_read && signs.medkits > 0 && !signs.hurt && self.now > task.stage_since + 8 {
            return Some(vec![StepInput::hold(&["7"], 1), StepInput::wait(real::HEAL_STEPS + 3)]);
        }
        let leaf = task.gap.place(0.0, if task.gap.half > 0.8 { task.side * task.gap.half / 2.0 } else { 0.0 });
        let off = turn_between(yaw, way(at, leaf));
        if task.gap.shut && task.pressed.is_some_and(|at| self.now < at + 40) && signs.door != Some(true) {
            // No sign says any more that a shut door is here: the leaf it moved stands open, though from beside the frame it may hide the doorway.
            let t = self.rooms.task.as_mut()?;
            let g = t.gap;
            t.gap = if g.half > 0.8 { Gap { at: leaf, half: g.half / 2.0, shut: false, ..g } } else { Gap { shut: false, ..g } };
            return Some(vec![StepInput::wait(1)]);
        }
        if task.gap.shut && !self.the_others_are_ready() {
            // While it is shut the others go past it unseen.
            let up = self.carries(yaw + off);
            let mut act = self.aim(off, up);
            act.push(StepInput::wait(8));
            return Some(act);
        }
        if task.gap.shut {
            self.rooms.task.as_mut()?.pressed = Some(self.now);
            self.rooms.did.opened += 1;
            self.opened += 1;
            let mut act = self.aim(off, -self.pitch);
            // And a pace back along the wall while it swings: whoever aims at it from inside sees what stands close beside it.
            let back = if task.side > 0.0 { "a" } else { "d" };
            act.extend([StepInput::hold(&["f"], 1), StepInput::hold(&[back], 2), StepInput::wait(8)]);
            if self.rooms.did.opened % 4 == 0 {
                // The key did not move it: not near enough, or something else took it.
                self.rooms.task.as_mut()?.held += 2;
            }
            return Some(act);
        }
        if self.has_a_drone() && !self.rooms.scouted && !task.leaves && !self.has_others_at_it() {
            self.now_does(Stage::Flies);
            return self.goes_back_to_fly(yaw);
        }
        // Back along the wall from where it flew. Nearer to the door than the frame it stands to throw, and does not go back and forth between the two places.
        let past_the_frame = task.gap.of(at).1 * task.side - task.gap.half - PAST_IT;
        if self.rooms.scouted && past_the_frame > 0.5 && self.now < task.stage_since + 60 {
            return Some(self.sidles(yaw, self.beside(&task), way(self.beside(&task), leaf), false, 10, &[]));
        }
        if let Some(act) = self.throws_it_in(signs, yaw, &task) {
            return Some(act);
        }
        if !self.the_drone_has_looked() {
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
        if self.rooms.scouted && self.him_behind(&task.gap).is_some() {
            // It knows where he is: with the rifle on him from the first.
            self.rooms.task.as_mut()?.peeks = 1;
        }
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
            // All of the room has been looked into but the corners beside the door: whoever was heard in there is in one of them.
            if let Some(act) = self.throws_by_a_plan(signs, yaw, &task, true) {
                return Some(act);
            }
            self.now_does(Stage::GoesIn);
            self.rooms.did.went_in += 1;
            self.says_it_goes();
            self.rooms.task.as_mut()?.to = self.which_corner(&task);
            return self.goes_through(yaw, &Look::default());
        }
        if task.angle > ENDS - 0.35 && task.peeks == 0 {
            // The word takes half a second to the next one's ear, and his feet take as long.
            self.says_it_goes();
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
        // Looking in, what lies to the right of who comes out is on the left.
        let (in_, left) = (gap.out + PI, -task.to);
        let free = (gap.half - 0.38).max(0.0);
        if self.rooms.dashes.is_some_and(|t| self.now < t + 60) && out > -0.5 {
            // Into the doorway and through it, with the rifle on the side of the room that it has not seen: while he who holds it is blind or on his feet.
            let to = if along.abs() > free { gap.place(out.clamp(0.25, 0.45), along.signum() * free * 0.4) } else { gap.place(-1.2, along * 0.5) };
            let look = way(gap.place(-0.2, 0.0), gap.place(-3.0, task.to * 3.2));
            let mut act = self.sidles(yaw, to, look, false, 16, &[]);
            if along.abs() > free {
                // One foot is in the doorway: and on.
                let keys = self.keys_towards(look, way(gap.place(0.35, 0.0), gap.place(-1.2, 0.0)));
                act.push(StepInput { keys, repeat: Repeat(9), ..Default::default() });
                self.meant = away(at, gap.place(-0.6, 0.0));
            }
            return Some(act);
        }
        if out > 0.15 && along.abs() > free + 0.07 {
            // Square before it first, or the frame holds the shoulder: one stood so at the post of a door and was shot there (980503).
            return Some(self.sidles(yaw, gap.place(out.clamp(0.45, 0.6), along.clamp(-free * 0.6, free * 0.6)), in_ + left * 0.5, false, 8, &[]));
        }
        if out > -0.35 {
            // Sideways in, with the rifle on the first corner as the wall goes by.
            return Some(self.sidles(yaw, gap.place(-IN_M, along.clamp(-free, free)), in_ + left * CORNER, false, if out > 0.2 { 4 } else { 3 }, &[]));
        }
        // Nobody there: round to the other at once, and out of the doorway backwards along the wall.
        self.is_through(task.leaves);
        self.now_does(Stage::Sweeps(3));
        let side = if self.others.is_some() { task.to.signum() * task.to.abs().max(0.3) } else { task.to };
        let to = gap.place(-IN_M, side * (gap.half + ALONG_M));
        let act = self.sidles(in_ + left * CORNER, to, in_ - left * CORNER, false, if self.behind.covers.legs.gathers { 11 } else { 5 }, &[]);
        let first = turn_between(yaw, in_ + left * CORNER);
        Some(if first.abs() > 0.1 { self.aim(first, -self.pitch).into_iter().chain(act).collect() } else { act })
    }

    /// It stands on the other side of the wall, and every other rule is to know.
    fn is_through(&mut self, out: bool) {
        (self.indoors, self.entered, self.got_out, self.boxed, self.shut_for, self.claims) = (!out, !out, false, 0, 0, 0);
        (self.leapt, self.tried_way, self.house_m, self.door) = (None, None, None, None);
    }

    /// From the corner it went to along the whole room to the other. None: that is no business for an empty magazine.
    fn sweeps(&mut self, signs: &Signs, look: &Look, yaw: f32, left: u32) -> Option<Vec<StepInput>> {
        let task = self.rooms.task?;
        if left > 0 && signs.mag == Some(0) {
            // A room that it has not looked through is not clear, and nobody is to hear that it is.
            if foe_free(look) && signs.spare > 0 && !signs.hurt {
                return Some(press("r", 95));
            }
            self.leaves_the_plan();
            return None;
        }
        let (gap, in_) = (task.gap, task.gap.out + PI);
        // Looking in, what lies on the side it went to is on its left when that is the right of who comes out.
        let corner = -task.to;
        let ways = [corner * 1.1, corner * 0.2, -corner * 0.6];
        // Its own part is clear: it says so, and looks on until the others have said it of theirs. Before that nobody searches for things.
        let waits = left == 0 && self.another_still_looks(&task);
        if waits {
            self.says_mine_is_clear();
        } else if left == 0 {
            self.rooms.did.cleared += 1;
            self.rooms.clear_at = Some(self.now);
            self.rooms.left.push((gap.at, self.now));
            self.rooms.task = None;
            self.says_it_is_clear();
            return Some(vec![StepInput::wait(1)]);
        }
        if !waits {
            self.now_does(Stage::Sweeps(left - 1));
        }
        let look = self.off_the_others(in_ + ways[if waits { (self.now / 12 % 2) as usize } else { left as usize - 1 }]);
        let mut act = self.aim(turn_between(yaw, look), -self.pitch);
        act.push(StepInput::wait(if waits { 8 } else { 3 }));
        Some(act)
    }

    /// Something that blinds, over the doorstep, when somebody is known to be in there.
    fn throws_it_in(&mut self, signs: &Signs, yaw: f32, task: &Task) -> Option<Vec<StepInput>> {
        if self.rooms.place.is_some() && !on_trial("throws-straight") {
            return self.throws_by_a_plan(signs, yaw, task, false);
        }
        let him = self.him_behind(&task.gap).or_else(|| self.heard_behind(&task.gap))?;
        if signs.stuns + signs.grenades == 0 || !self.like || !self.real || task.leaves || self.a_mate_is_inside(&task.gap) {
            return None;
        }
        // From beside the frame across the doorway into the room: at a place on the floor two to four metres behind the door.
        let (at, gap) = (self.behind.stands_at(), task.gap);
        let to = gap.place(gap.of(him).0.clamp(-4.5, -2.0), -task.side * (gap.half * 0.3));
        let aside = way(at, to);
        let edge = way(at, gap.place(0.1, task.side * (gap.half - 0.2)));
        // The frame stands between: a step out first.
        let wide = turn_between(edge, aside) * task.side;
        let spot = gap.place(1.25, task.side * (gap.half + 0.15));
        let steps_out = wide < 0.0 && task.angle <= BEGINS;
        // Both its hands are full for two seconds: not where he whom it knows of has it before his rifle. Then it comes out at him round the edge instead.
        if self.him_behind(&gap).is_some_and(|him| Self::past_the_edge(&gap, task.side, if steps_out { spot } else { at }, him) < SHOULDER_M) {
            return None;
        }
        if steps_out {
            if away(spot, at) > 0.3 && self.now < task.stage_since + 120 {
                return Some(self.sidles(yaw, spot, way(spot, to), false, 10, &[]));
            }
        }
        self.holds = [signs.grenades > 0, signs.smokes > 0, true];
        self.rooms.did.stuns += 1;
        if std::env::var_os("BATTLE_MATES").is_some() {
            eprintln!("[BATTLE ROOM THROWS] t{} stuns {} frags {} at {:?} to {:?} aside {:.2}", self.now, signs.stuns, signs.grenades, gap.of(at), gap.of(to), turn_between(yaw, aside));
        }
        let mut act = if signs.stuns > 0 {
            self.throw("8", turn_between(yaw, aside), LOW)
        } else {
            // What breaks bones burns in the hand till only the flight is left: on the floor for three seconds he would run from it.
            let holds = |keys: &[&str], steps: u32| StepInput { buttons: vec!["0".into()], ..StepInput::hold(keys, steps) };
            let mut act = self.aim(turn_between(yaw, aside), LOW - self.pitch);
            (0..self.presses_for("5")).for_each(|_| act.extend(press("5", 3)));
            act.extend([StepInput::wait(8), holds(&[], 2), holds(&["r"], 1)]);
            act.extend([holds(&[], 40), holds(&[], 40), holds(&[], 30), StepInput::wait(super::super::world::THROWN_IN + 2)]);
            act.extend(press("1", 2));
            act.extend(self.aim(0.0, -self.pitch));
            act
        };
        // Back behind the wall before it bursts, with the eyes away from it.
        let back = way(at, self.beside(task));
        act.extend(turn(turn_between(aside, back), &["w"]));
        act.push(StepInput::hold(&["w"], 5));
        Some(act)
    }

    /// Where it waits for its own throw to burst.
    pub(super) fn near_the_frame(&self, task: &Task) -> P {
        task.gap.place(0.75, task.side * (task.gap.half + 0.42))
    }

    /// The keys that take it one way while it looks another.
    fn keys_towards(&self, look: f32, goes: f32) -> Vec<String> {
        const WAYS8: [&[&str]; 8] = [&["w"], &["w", "d"], &["d"], &["s", "d"], &["s"], &["s", "a"], &["a"], &["w", "a"]];
        WAYS8[((turn_between(look, goes) / (PI / 4.0)).round() as i32).rem_euclid(8) as usize].iter().map(|k| k.to_string()).collect()
    }

    /// Sideways, forwards or back to a place with the rifle on another: by the one of the eight ways of the keys that fits best.
    pub(super) fn sidles(&mut self, yaw: f32, to: P, look: f32, softly: bool, most: u32, keys: &[&str]) -> Vec<StepInput> {
        const WAYS8: [&[&str]; 8] = [&["w"], &["w", "d"], &["d"], &["s", "d"], &["s"], &["s", "a"], &["a"], &["w", "a"]];
        let at = self.behind.stands_at();
        let far = away(at, to);
        let up = if keys.is_empty() { self.carries(look) } else { -self.pitch };
        let mut act = self.aim(turn_between(yaw, look), up);
        let (pace, towards) = (if softly { real::WALK } else { real::SPEED[0] }, way(at, to));
        let legs = self.behind.covers.legs;
        // What it still runs with counts: it goes the way from which it comes to stand there.
        let (towards, steps, comes) = if legs.gathers {
            let (way_, n, rests) = self.behind.covers.best_way_to(to, look, pace, most);
            (way_, n, Some(rests))
        } else {
            (towards, if far < 0.1 { 0 } else { ((far / pace * STEPS_PER_S as f32).round() as u32).clamp(1, most) }, None)
        };
        let go = |heading: f32| {
            let k = (turn_between(heading, towards) / (PI / 4.0)).round() as i32;
            WAYS8[k.rem_euclid(8) as usize].iter().map(|k| k.to_string()).chain(softly.then(|| "LeftControl".to_string())).collect::<Vec<_>>()
        };
        // The feet do not wait for the head: while it turns they go the same way with other keys.
        let (mut heading, mut left) = (yaw, steps);
        for s in act.iter_mut() {
            heading += s.dx as f32 * RAD_PER_COUNT;
            if left > 0 {
                (s.keys, left) = (go(heading), left - 1);
            }
        }
        if left > 0 {
            act.push(StepInput { keys: go(look), repeat: Repeat(left), ..Default::default() });
        }
        act.iter_mut().for_each(|s| s.keys.extend(keys.iter().map(|k| k.to_string())));
        match comes {
            Some(rests) => self.goes_by_its_own_steps(way(at, rests), away(at, rests)),
            None => self.goes_by_its_own_steps(towards, steps as f32 / STEPS_PER_S as f32 * pace),
        }
        act
    }

    fn goes_by_its_own_steps(&mut self, way: f32, metres: f32) {
        (self.meant, self.runs) = (metres, Some(way));
    }

    /// On its feet to a place, looking where it goes, round what stands in the way.
    pub(super) fn goes_to(&mut self, yaw: f32, to: P, ways: &[f32], softly: bool) -> Vec<StepInput> {
        let at = self.behind.stands_at();
        let round = self.ways_round_the_others(yaw, ways);
        let ways = round.as_slice();
        let (off, far) = (turn_between(yaw, way(at, to)), away(at, to));
        if off.abs() > 0.6 && !ways.is_empty() {
            let up = self.carries(yaw + off);
            return self.aim(off, up);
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
        let up = self.carries(yaw + right);
        let mut act = self.aim(right, up);
        if metres < 0.15 {
            act.extend([StepInput::hold(&[if right > 0.0 { "a" } else { "d" }, "s"], 6)]);
            return act;
        }
        let (keys, pace): (&[&str], f32) = if softly { (&["w"], real::SPEED[0]) } else { (&["w", "LeftShift"], real::SPRINT_ARMED) };
        let (legs, fast) = (self.behind.covers.legs, self.behind.covers.fast_along(yaw + right));
        let steps = legs.steps_for(metres, pace, fast).clamp(1, 24);
        // It lowers and raises the rifle as it goes.
        act.iter_mut().filter(|s| s.dx == 0).for_each(|s| s.keys.extend(keys.iter().map(|k| k.to_string())));
        let gone = act.iter().filter(|s| s.dx == 0).count() as u32;
        act.push(StepInput::hold(keys, steps.saturating_sub(gone).max(1)));
        self.goes_by_its_own_steps(yaw + right, legs.come(steps, pace, fast));
        act
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::senses::Numb;
    use super::super::super::BattleConfig;
    use super::*;

    const DOOR: Gap = Gap { at: [0.0, 0.0], out: 0.0, half: 0.55, window: false, shut: false, seen: 0 };

    #[test]
    fn a_place_is_found_again_by_how_far_out_and_how_far_along_it_lies() {
        for out in [0.0, PI / 2.0, -PI / 2.0, PI] {
            let g = Gap { at: [5.0, -3.0], out, ..DOOR };
            let (o, a) = g.of(g.place(1.3, -2.1));
            assert!((o - 1.3).abs() < 1e-4 && (a + 2.1).abs() < 1e-4, "{o} {a}");
            let (o, a) = g.other_way().of(g.place(1.3, -2.1));
            assert!((o + 1.3).abs() < 1e-4 && (a - 2.1).abs() < 1e-4, "from the other side: {o} {a}");
        }
    }

    #[test]
    fn the_edge_hides_who_stands_beside_it_and_shows_who_stands_before_the_door() {
        // He stands five metres in, straight behind the door.
        let him = [0.0, -5.0];
        for side in [-1.0, 1.0] {
            assert!(Survivor::past_the_edge(&DOOR, side, [side * 1.5, 0.6], him) > 0.5, "along the wall");
            assert!(Survivor::past_the_edge(&DOOR, side, [0.0, 2.0], him) < -0.3, "right before it");
        }
        // Who is in the corner beside the door is hidden from nearly everywhere outside.
        assert!(Survivor::past_the_edge(&DOOR, 1.0, [0.0, 1.0], [4.0, -0.8]) > 0.5);
    }

    #[test]
    fn who_slides_keeps_his_rifle_on_the_man() {
        // To the right at a run, with somebody six metres before it: it slides past him and turns left by as much.
        let mut p = Survivor::of(&BattleConfig::field());
        let acts = |p: &Survivor| { let mut act = vec![StepInput { buttons: vec!["0".into(), "1".into()], ..Default::default() }; 12]; p.keeps_on_him_as_it_runs_out(&mut act, &[], [0.0, 6.0]); act.iter().map(|s| s.dx as f32 * RAD_PER_COUNT * 0.5).sum::<f32>() };
        assert_eq!(acts(&p), 0.0, "who stands");
        p.behind.covers.goes_for_a_test(&[StepInput::hold(&["d"], 30)], 0.0);
        let slid = p.behind.covers.runs_out().nth(11).unwrap();
        assert!(slid[0] > 0.6 && slid[1].abs() < 0.1, "{slid:?}");
        assert!((acts(&p) + (slid[0] / 6.0).atan()).abs() < 0.01, "{}", acts(&p));
        // Also out of a turn that is as fast as a hand goes.
        p.behind.covers.goes_for_a_test(&[StepInput::hold(&["a"], 30)], 0.0);
        let mut act = vec![StepInput { dx: super::super::super::MAX_DX, ..Default::default() }, StepInput { buttons: vec!["1".into()], repeat: Repeat(9), ..Default::default() }];
        p.keeps_on_him_as_it_runs_out(&mut act, &[], [0.0, 3.0]);
        assert!(act[0].dx == super::super::super::MAX_DX && act[1].dx > 0, "{act:?}");
        // And standing it leans to the left: its head goes there, and the rifle turns right.
        p.behind.covers = Default::default();
        let mut act = vec![StepInput { buttons: vec!["1".into()], ..Default::default() }; 12];
        p.keeps_on_him_as_it_runs_out(&mut act, &["q"], [0.0, 6.0]);
        let (turns, goes) = (act.iter().map(|s| s.dx as f32 * RAD_PER_COUNT * 0.5).sum::<f32>(), super::super::super::lean::eye_goes(false)[0]);
        assert!((turns - (goes / 6.0).atan()).abs() < 0.01 && goes > 0.2, "{turns} of {goes}");
    }

    #[test]
    fn who_is_hit_out_of_the_dark_fires_at_the_shot_on_his_way_back() {
        use super::super::super::hearing::Noise;
        let heard = |p: &mut Survivor, at: f32| p.sounds.add(&Noise::known(NoiseKind::Shot, at, 7.0), 0.0, p.now);
        let signs = Signs { hurt: true, mag: Some(30), spare: 30, health: 80.0, ..Signs::default() };
        let stands = || {
            let mut p = Survivor::of(&BattleConfig { size_m: 400.0, ..BattleConfig::field() });
            (p.now, p.third) = (300, false);
            there(&mut p, DOOR, 1.0);
            p.now_does(Stage::Opens);
            p.behind.is_back_at([0.3, 1.2]);
            p
        };
        let mut p = stands();
        assert!(p.answers_one_it_does_not_see(&signs, None, PI).is_none(), "nothing was heard");
        heard(&mut p, PI);
        let act = p.answers_one_it_does_not_see(&signs, None, PI).expect("an answer");
        assert!(act.iter().filter(|s| s.presses("0")).count() >= 4 && act.iter().any(|s| s.has("a") || s.has("d")), "{act:?}");
        assert!(p.rooms.task.unwrap().stage == Stage::Beside);
        // A shot from behind it is none of the room's.
        let mut p = stands();
        heard(&mut p, 0.0);
        assert!(p.answers_one_it_does_not_see(&signs, None, PI).is_none());
    }

    fn there(p: &mut Survivor, gap: Gap, side: f32) -> Task {
        p.sets_out_for(gap, false);
        let t = p.rooms.task.as_mut().unwrap();
        (t.side, t.to) = (side, side);
        *t
    }

    #[test]
    fn the_angle_is_opened_from_beside_the_frame_to_before_the_door_with_the_rifle_on_the_edge() {
        for side in [-1.0f32, 1.0] {
            let mut p = Survivor::of(&BattleConfig { size_m: 400.0, ..BattleConfig::field() });
            (p.now, p.third) = (300, false);
            let task = there(&mut p, DOOR, side);
            let spot = p.beside(&task);
            p.behind.is_back_at(spot);
            p.now_does(Stage::Opens);
            let signs = Signs { mag: Some(30), spare: 90, health: 100.0, ..Signs::default() };
            let (mut yaw, mut alongs) = (PI, Vec::new());
            while p.rooms.task.unwrap().stage == Stage::Opens {
                let at = p.behind.stands_at();
                let act = p.opens_the_angle(&signs, yaw).unwrap();
                p.behind.covers.goes_for_a_test(&act, yaw);
                yaw += heads(&act).last().copied().unwrap_or(0.0);
                if p.rooms.task.unwrap().stage != Stage::Opens {
                    break;
                }
                let (out, along) = DOOR.of(p.behind.stands_at());
                assert!(out > 0.35 && away(at, p.behind.stands_at()) < 0.6, "{out} {along}");
                alongs.push(along * side);
                let frame = way(p.behind.stands_at(), DOOR.place(0.0, side * 0.55));
                assert!(turn_between(yaw, frame).abs() < 0.45, "it looks past the edge: {yaw} {frame}");
                p.now += 6;
            }
            assert!(alongs[0] > 1.0 && *alongs.last().unwrap() < 0.65 && alongs.len() > 5, "{alongs:?}");
        }
    }

    #[test]
    fn it_goes_in_out_of_the_doorway_and_to_the_corner() {
        let mut p = Survivor::of(&BattleConfig { size_m: 400.0, ..BattleConfig::field() });
        (p.now, p.third) = (300, false);
        there(&mut p, DOOR, 1.0);
        p.behind.is_back_at([0.1, 1.2]);
        p.now_does(Stage::GoesIn);
        let (mut yaw, mut steps) = (PI, 0);
        while p.rooms.task.unwrap().stage == Stage::GoesIn {
            let act = p.goes_through(yaw, &Look::default()).unwrap();
            p.behind.covers.goes_for_a_test(&act, yaw);
            yaw += heads(&act).last().copied().unwrap_or(0.0);
            steps += act.iter().map(|s| s.repeat.0).sum::<u32>();
            p.now += 4;
            assert!(steps < 60, "it is still in the doorway");
        }
        // He runs out.
        p.behind.covers.goes_for_a_test(&[StepInput::wait(15)], yaw);
        let (out, along) = DOOR.of(p.behind.stands_at());
        assert!(out < -0.5 && along > 0.55 && p.indoors, "{out} {along}");
    }

    #[test]
    fn an_empty_magazine_makes_no_room_clear() {
        let person = Sight { kind: SightKind::Person, right: 0.1, up: 0.0 };
        for (spare, sees) in [(90, false), (90, true), (0, false), (0, true)] {
            let mut p = Survivor::of(&BattleConfig { size_m: 400.0, ..BattleConfig::field() });
            (p.now, p.third) = (300, false);
            there(&mut p, DOOR, 1.0);
            p.now_does(Stage::Sweeps(2));
            let signs = Signs { mag: Some(0), spare, health: 100.0, ..Signs::default() };
            let look = Look { sights: if sees { vec![person] } else { Vec::new() }, ..Look::default() };
            let act = p.sweeps(&signs, &look, 0.0, 2);
            assert!(p.rooms.clear_at.is_none() && p.rooms.did.cleared == 0);
            // Nobody there: it loads and looks on. Else the older rules have it.
            let loads = spare > 0 && !sees;
            assert!(act.is_some_and(|a| a[0].has("r")) == loads && p.rooms.task.is_some() == loads, "{spare} {sees}");
        }
    }

    #[test]
    fn where_the_rules_have_no_rooms_it_does_nothing_of_it() {
        let mut p = Survivor::of(&BattleConfig { size_m: 400.0, rooms: false, ..BattleConfig::field() });
        assert!(!p.rooms.on && !p.leaves_by_the_rules());
        let mut b = Battle::new(3, BattleConfig { size_m: 400.0, bots: 1, rooms: false, ..BattleConfig::field() });
        play_on(&mut b, &mut p, &mut Numb, 30, Told::default(), false).unwrap();
        assert!(p.rooms.gaps.is_empty() && p.rooms.task.is_none());
    }
}
