//! A squad before a room: every one has a part of his own, by his number and by who is nearest. The first opens the angle and goes to the corner he could not see
//! into, the second goes in right behind him to the other, the support holds the long view through the door and comes in after them, and the safety stays
//! outside and watches the way they came. Every one keeps to his side with his rifle, fires only where none of his own stands near the line, before or behind,
//! and turns past them the long way round. One word over the radio says which door, who has which part, and how far each is.
//!
//! Where the others are it knows by the marks over their heads, as with_others.rs does; all else by the radio, which is late and loses words.

use super::super::squad::{Doing, Mate, RoomState, RoomWord, Word, MOST};
use super::rooms_in::{away, way, Gap, Stage, Task, P};
use super::*;

/// The first waits so long at most until the next one is ready.
const WAITS: u64 = 4 * STEPS_PER_S as u64;
/// And so long for one whose drone is in there.
const LOOKS: u64 = 18 * STEPS_PER_S as u64;
/// Steps between two words about the same, and how old a plan may be.
const SAYS_EVERY: u64 = 24;
const OLD: u64 = 5 * STEPS_PER_S as u64;
/// Who has not said how far he is for so long has left, whether he said so or not. Assumed: he says it every 0.8 s, four words of a hundred are lost, and
/// loading, a throw or a bandage keeps him from it for some seconds.
const SILENT: u64 = 9 * STEPS_PER_S as u64;
/// So long it waits for the word of the last one in the room.
const LOOKS_ON: u64 = 4 * STEPS_PER_S as u64;
/// So near the muzzle does not go across one of them.
const SWEEP_M: f32 = 8.0;
const BODY: f32 = 0.42;
/// No lower than this it carries its rifle behind the back of another: in the picture stands still who is before it.
const LOW_READY: f32 = 0.9;
/// The safety man keeps his watch so long after they said that it is clear.
const STAYS_ON: u64 = 8 * STEPS_PER_S as u64;

/// One of the others: where he was at the last look, when, how he goes, metres a step, and since when it has looked at him.
#[derive(Clone, Copy, Debug)]
struct Track {
    at: P,
    when: u64,
    goes: P,
    first: u64,
}

/// What it has of the plan, and what it has said.
#[derive(Clone, Debug, Default)]
pub(super) struct Says {
    plan: Option<RoomWord>,
    said: Option<(RoomState, u64)>,
    /// Plans it has done with, by who made them and when.
    done: Vec<(usize, u64)>,
    ready_since: Option<u64>,
    open_since: Option<u64>,
    /// Somebody in the part of the room that another watches, and since when it sees him.
    his: Option<u64>,
    clear: Option<u64>,
    tracks: [Option<Track>; MOST],
    /// The drone of one of them has been in the room.
    looks: bool,
}

impl Survivor {
    /// Those of its side who stand, in its own reckoning. Their marks came with this look.
    pub(super) fn mates_about(&self) -> Vec<(usize, Mate, P)> {
        let Some(o) = &self.others else { return Vec::new() };
        let (me, at) = (self.own_place(), self.behind.stands_at());
        o.squad.known(self.now).filter(|(_, m)| m.when + 2 >= self.now && m.doing != Doing::Down).map(|(k, m)| (k, m, [m.at[0] - me[0] + at[0], m.at[1] - me[1] + at[1]])).collect()
    }

    pub(super) fn my_number(&self) -> usize {
        self.others.as_ref().map_or(0, |o| o.squad.me)
    }

    /// Those who have a part in this plan and still keep to it.
    fn at_it(&self, plan: &RoomWord) -> Vec<(usize, Mate, P)> {
        self.mates_about().into_iter().filter(|(k, _, _)| plan.parts[*k] > 0 && !self.has_left(plan, *k)).collect()
    }

    /// He said that he gives it up, or has said nothing of it for too long.
    fn has_left(&self, plan: &RoomWord, k: usize) -> bool {
        let said = self.others.as_ref().and_then(|o| o.squad.rooms[k]).filter(|(w, _)| (w.by, w.since) == (plan.by, plan.since));
        said.is_some_and(|(w, _)| w.state == RoomState::Leaves) || self.now > said.map_or(plan.since, |(_, when)| when) + SILENT
    }

    /// 1 the first, and so on: who falls or leaves gives his part to the next. Alone it is the first and the last.
    pub(super) fn my_rank(&self) -> usize {
        let Some(plan) = self.rooms.says.plan else { return 1 };
        let mine = self.part_of(&plan, self.my_number());
        1 + self.at_it(&plan).iter().filter(|(k, _, _)| self.part_of(&plan, *k) < mine).count()
    }

    /// He who has the drone is the safety, whoever is nearer: nobody flies and goes in.
    fn part_of(&self, plan: &RoomWord, k: usize) -> usize {
        plan.parts[k] as usize + if self.is_the_flier(k) { MOST } else { 0 }
    }

    fn is_the_flier(&self, k: usize) -> bool {
        if k == self.my_number() { self.has_a_drone() || self.flies_now() || self.rooms.scouted } else { self.others.as_ref().is_some_and(|o| o.squad.rooms[k].is_some_and(|(w, _)| w.drone)) }
    }

    /// Whether the first still has to wait for what the drone shows.
    fn waits_for_the_drone(&mut self, since: u64) -> bool {
        let Some(plan) = self.rooms.says.plan else { return false };
        let flier = self.at_it(&plan).iter().map(|m| m.0).find(|k| self.is_the_flier(*k));
        let Some(state) = flier.and_then(|k| self.others.as_ref().and_then(|o| o.squad.rooms[k])).map(|(w, _)| w.state) else { return false };
        self.rooms.says.looks |= state == RoomState::Looks;
        if self.rooms.says.looks { state == RoomState::Looks && self.now < since + LOOKS } else { self.now < since + WAITS + 60 }
    }

    /// Others of its side are at this door with it.
    pub(super) fn has_others_at_it(&self) -> bool {
        self.how_many() > 1
    }

    fn how_many(&self) -> usize {
        1 + self.rooms.says.plan.map_or(0, |plan| self.at_it(&plan).len())
    }

    /// Of two the second watches from outside until the room is clear, and goes in when the first is down. Of more the second goes in.
    fn goes_in(&self, rank: usize) -> bool {
        rank == 1 || rank < self.how_many().max(if self.others.is_some() { 3 } else { 2 }) || rank == 2 && on_trial("pair-goes-in")
    }

    /// It has found a door and nobody else has a plan: the parts, by who is nearest to the place beside the frame.
    pub(super) fn leads_the_others(&mut self, _yaw: f32) {
        let Some(task) = self.rooms.task.filter(|_| self.others.is_some()) else { return };
        let (me, at, spot) = (self.own_place(), self.behind.stands_at(), self.beside(&task));
        let mut all: Vec<(usize, f32)> = self.mates_about().iter().filter(|(_, _, p)| away(*p, at) < 35.0).map(|(k, _, p)| (*k, away(*p, spot))).chain([(self.my_number(), away(at, spot))]).collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        let mut parts = [0u8; MOST];
        all.iter().enumerate().for_each(|(n, (k, _))| parts[*k] = n as u8 + 1);
        let g = task.gap;
        let door = [g.at[0] - at[0] + me[0], g.at[1] - at[1] + me[1]];
        self.rooms.says = Says { plan: Some(RoomWord { by: self.my_number(), since: self.now, door, out: g.out, half: g.half, storey: 0, side: task.side, parts, state: RoomState::Gathers, drone: false }), done: std::mem::take(&mut self.rooms.says.done), tracks: self.rooms.says.tracks, ..Says::default() };
        self.stands_on_its_side();
        self.says_how_far(RoomState::Gathers);
    }

    /// Takes the plan of the one with the lowest number, and says how far it is itself.
    pub(super) fn minds_the_plan(&mut self, _yaw: f32) {
        let Some(o) = &self.others else { return };
        let (now, me) = (self.now, o.squad.me);
        let (mine, at) = (self.own_place(), self.behind.stands_at());
        for (p, when) in &o.squad.there {
            let place = [p[0] - mine[0] + at[0], p[1] - mine[1] + at[1]];
            if !self.rooms.him.iter().any(|h| away(h.0, place) < 1.5 && h.1 >= *when) {
                self.rooms.him.retain(|h| away(h.0, place) > 1.5);
                self.rooms.him.push((place, *when));
            }
        }
        let words: Vec<RoomWord> = o.squad.rooms.iter().enumerate().filter(|(k, _)| *k != me).filter_map(|(_, w)| w.filter(|w| now < w.1 + OLD).map(|w| w.0)).collect();
        if words.iter().any(|w| w.state == RoomState::Clear && self.rooms.says.plan.is_some_and(|p| (p.by, p.since) == (w.by, w.since))) {
            self.rooms.says.clear.get_or_insert(now);
        }
        let new = words.into_iter().filter(|w| w.parts[me] > 0 && !matches!(w.state, RoomState::Clear | RoomState::Leaves) && !self.rooms.says.done.contains(&(w.by, w.since))).min_by_key(|w| (w.by, u64::MAX - w.since));
        let mine = self.rooms.says.plan.filter(|_| self.rooms.task.is_some());
        if std::env::var_os("BATTLE_ROOMS").is_some() {
            eprintln!("[BATTLE PLAN] t{now} {me} island {:?} indoors {} rank {} of {} plan {:?} new {new:?}", self.on_the_island(), self.indoors, self.my_rank(), self.how_many(), self.rooms.says.plan.map(|p| (p.by, p.since, p.parts)));
        }
        if let Some(word) = new.filter(|w| !self.indoors && self.on_the_island().is_some() && mine.is_none_or(|m| (w.by, u64::MAX - w.since) < (m.by, u64::MAX - m.since))) {
            self.takes_part(word);
        }
        if self.rooms.task.is_some() {
            self.says_it_again();
        }
    }

    /// Every now and then, for who did not hear it.
    pub(super) fn says_it_again(&mut self) {
        let now = self.now;
        let state = self.rooms.says.said.map_or(RoomState::Gathers, |s| s.0);
        if self.rooms.says.said.is_none_or(|s| now >= s.1 + SAYS_EVERY) {
            self.says_how_far(state);
        }
    }

    fn takes_part(&mut self, word: RoomWord) {
        let (me, at) = (self.own_place(), self.behind.stands_at());
        let door = [word.door[0] - me[0] + at[0], word.door[1] - me[1] + at[1]];
        // The door as it sees it itself, if it does: the map of each is wrong by some metres.
        let seen = self.rooms.gaps.iter().filter(|g| !g.window && turn_between(g.out, word.out).abs() < 0.5 && away(g.at, door) < 5.0).min_by(|a, b| away(a.at, door).total_cmp(&away(b.at, door))).copied();
        let gap = seen.unwrap_or(Gap { at: door, out: word.out, half: word.half, window: false, shut: true, seen: 0 });
        self.sets_out_for(gap, false);
        self.rooms.says = Says { plan: Some(word), done: std::mem::take(&mut self.rooms.says.done), tracks: self.rooms.says.tracks, ..Says::default() };
        self.stands_on_its_side();
        self.says_how_far(RoomState::Gathers);
    }

    /// The support stands on the other side of the door, so that the first is not before his rifle.
    fn stands_on_its_side(&mut self) {
        let (Some(plan), rank) = (self.rooms.says.plan, self.my_rank()) else { return };
        let side = if self.is_support(rank) { -plan.side } else { plan.side };
        if let Some(t) = &mut self.rooms.task {
            (t.side, t.to) = (side, if rank == 2 { -plan.side } else { side });
        }
    }

    fn is_support(&self, rank: usize) -> bool {
        rank == 3 || rank == 2 && self.how_many() == 2 && !on_trial("pair-goes-in")
    }

    pub(super) fn says_how_far(&mut self, state: RoomState) {
        let now = self.now;
        let Some(mut plan) = self.rooms.says.plan else { return };
        // As he counts himself: his drone is in the air, on its way home or lost, and he is the safety still.
        (plan.state, plan.drone) = (state, self.is_the_flier(self.my_number()));
        if state == RoomState::Ready {
            self.rooms.says.ready_since.get_or_insert(now);
        }
        self.rooms.says.said = Some((state, now));
        if let Some(o) = &mut self.others {
            o.says_it(Word::Room(plan));
        }
    }

    pub(super) fn says_it_goes(&mut self) {
        if self.rooms.says.said.is_none_or(|s| s.0 != RoomState::Goes) {
            self.says_how_far(RoomState::Goes);
        }
    }

    /// It meant to go and fires from the edge again.
    pub(super) fn says_it_stays(&mut self) {
        if self.rooms.says.said.is_some_and(|s| s.0 == RoomState::Goes) {
            self.says_how_far(RoomState::Open);
        }
    }

    pub(super) fn says_it_is_clear(&mut self) {
        self.says_how_far(RoomState::Clear);
        self.is_done_with_the_plan();
    }

    /// It gives its part up, and tells the others so that they do not wait for it.
    pub(super) fn leaves_the_plan(&mut self) {
        self.says_how_far(RoomState::Leaves);
        self.rooms.task = None;
        self.is_done_with_the_plan();
    }

    /// Whoever repeats it does not draw it in again.
    pub(super) fn is_done_with_the_plan(&mut self) {
        if let Some(p) = self.rooms.says.plan.take() {
            self.rooms.says.done.push((p.by, p.since));
        }
    }

    /// Where its part has it wait.
    pub(super) fn place_of_mine(&self, task: &Task) -> P {
        let (g, rank) = (task.gap, self.my_rank());
        if self.is_support(rank) {
            return g.place(2.6, task.side * (g.half + 2.2));
        }
        match rank {
            1 => self.beside(task),
            2 => g.place(0.85, task.side * (g.half + 2.5)),
            _ => g.place(3.2, task.side * (g.half + 4.6)),
        }
    }

    /// The support who comes late stays on the side he is on: nobody goes across an open door.
    pub(super) fn does_not_cross(&mut self) {
        let at = self.behind.stands_at();
        if let Some(t) = self.rooms.task.as_mut().filter(|t| !t.gap.shut && matches!(t.stage, Stage::Comes)) {
            let along = t.gap.of(at).1;
            if along * t.side < -0.5 {
                t.side = -t.side;
            }
        }
    }

    pub(super) fn is_to_keep_out(&self) -> bool {
        self.my_rank() > 1
    }

    /// The first goes when the next one is where he is to be, or after four seconds. And not while somebody else has his hands full right behind him.
    pub(super) fn the_others_are_ready(&mut self) -> bool {
        let Some(plan) = self.rooms.says.plan.filter(|_| self.others.is_some()) else { return true };
        if self.rooms.says.ready_since.is_none() {
            self.says_how_far(RoomState::Ready);
        }
        let since = self.rooms.says.ready_since.unwrap_or(self.now);
        let Some(o) = &self.others else { return true };
        let ready = |k: usize| o.squad.rooms[k].is_some_and(|(w, _)| (w.by, w.since) == (plan.by, plan.since) && w.state != RoomState::Gathers);
        let next: Vec<usize> = self.at_it(&plan).iter().map(|m| m.0).filter(|k| (plan.parts[*k] as usize) < 4).collect();
        next.iter().all(|k| ready(*k)) || self.now >= since + WAITS
    }

    /// The door is open: who has a drone sends it in now, and the first waits for what it shows.
    pub(super) fn the_drone_has_looked(&mut self) -> bool {
        if self.rooms.says.plan.is_none() || self.others.is_none() {
            return true;
        }
        if self.rooms.says.open_since.is_none() {
            self.rooms.says.open_since = Some(self.now);
            self.says_how_far(RoomState::Open);
        }
        let since = self.rooms.says.open_since.unwrap_or(self.now);
        !self.waits_for_the_drone(since)
    }

    /// One of them who went in has not said yet that his part of the room is clear. He is not waited for for ever.
    pub(super) fn another_still_looks(&self, task: &Task) -> bool {
        let (Some(plan), Some(o)) = (self.rooms.says.plan, &self.others) else { return false };
        self.now < task.stage_since + LOOKS_ON && self.mates_about().iter().any(|(k, _, p)| task.gap.of(*p).0 < 0.0 && o.squad.rooms[*k].is_some_and(|(w, when)| (w.by, w.since) == (plan.by, plan.since) && w.state == RoomState::Goes && self.now < when + 60))
    }

    pub(super) fn says_mine_is_clear(&mut self) {
        if self.rooms.says.said.is_none_or(|s| s.0 != RoomState::Clear) {
            self.says_how_far(RoomState::Clear);
        }
    }

    /// One of them is in the doorway or right before it.
    pub(super) fn somebody_passes(&self, gap: &Gap) -> bool {
        self.mates_about().iter().any(|(_, _, p)| { let (out, along) = gap.of(*p); (-1.2..2.4).contains(&out) && along.abs() < gap.half + 1.0 })
    }

    pub(super) fn a_mate_is_inside(&self, gap: &Gap) -> bool {
        self.mates_about().iter().any(|(_, _, p)| { let (out, along) = gap.of(*p); (-14.0..0.3).contains(&out) && along.abs() < 11.0 })
    }

    /// The second, the support and the safety at their places.
    pub(super) fn keeps_his_place(&mut self, signs: &Signs, yaw: f32) -> Option<Vec<StepInput>> {
        let task = self.rooms.task?;
        let (at, gap, rank) = (self.behind.stands_at(), task.gap, self.my_rank());
        if rank == 1 {
            // Who was before it is down: now it is the first.
            self.now_does(Stage::Comes);
            return Some(vec![StepInput::wait(1)]);
        }
        if self.rooms.says.ready_since.is_none() {
            self.says_how_far(RoomState::Ready);
        }
        let plan = self.rooms.says.plan?;
        if self.rooms.says.clear.is_some_and(|c| rank < 4 || self.now > c + STAYS_ON) {
            self.rooms.clear_at = Some(self.now);
            self.rooms.says.done.push((plan.by, plan.since));
            (self.rooms.says.plan, self.rooms.task) = (None, None);
            return Some(vec![StepInput::wait(1)]);
        }
        let before = self.at_it(&plan).into_iter().filter(|(k, _, _)| self.part_of(&plan, *k) < self.part_of(&plan, self.my_number()));
        // The door stands open when one of them says so: that is who goes first just now, whatever number he was given.
        let says_open = |(k, w): (usize, &Option<(RoomWord, u64)>)| k != self.my_number() && w.is_some_and(|(w, _)| (w.by, w.since) == (plan.by, plan.since) && w.state == RoomState::Open);
        let open = !gap.shut || self.others.as_ref().is_some_and(|o| o.squad.rooms.iter().enumerate().any(says_open));
        if open && self.has_a_drone() && !self.rooms.scouted {
            self.now_does(Stage::Flies);
            return self.goes_back_to_fly(yaw);
        }
        // He says that he goes, or his mark is well behind the wall: its own reckoning of where the wall is may be off by a metre.
        let goes = |k: usize| self.others.as_ref().and_then(|o| o.squad.rooms[k]).is_some_and(|(w, _)| (w.by, w.since) == (plan.by, plan.since) && matches!(w.state, RoomState::Goes | RoomState::Clear));
        let goes_ahead = before.filter(|(k, _, p)| { let (out, along) = gap.of(*p); goes(*k) || out < -0.4 && along.abs() < 11.0 }).count() + 1 >= rank;
        if goes_ahead && gap.seen > 0 && self.goes_in(rank) && !(signs.mag.is_some_and(|m| m < 6)) {
            self.rooms.did.went_in += 1;
            self.now_does(Stage::GoesIn);
            self.says_it_goes();
            if let Some(t) = &mut self.rooms.task {
                // The first went to his side of the door, and the second goes to the other.
                t.to = if rank == 2 { -plan.side } else { plan.side * 0.35 };
            }
            return Some(vec![StepInput::wait(1)]);
        }
        if signs.mag.is_some_and(|m| m < 15) && signs.spare > 0 && !goes_ahead {
            return Some(press("r", if signs.mag == Some(0) { 95 } else { 74 }));
        }
        let to = self.place_of_mine(&task);
        // The support looks through the door, the second and the safety where nobody else looks.
        let look = if self.is_support(rank) {
            way(at, gap.place(-3.0, -task.side * 1.2))
        } else if rank == 2 {
            gap.out + task.side * 0.7
        } else {
            gap.out + task.side * [0.5, 1.7][(self.now / 75 % 2) as usize]
        };
        if away(at, to) > 0.5 {
            return Some(self.sidles(yaw, to, look, false, 10, &[]));
        }
        let look = self.off_the_others(look);
        let up = self.carries(look);
        let mut act = self.aim(turn_between(yaw, look), up);
        act.push(StepInput::wait(if rank == 2 { 6 } else { 10 }));
        Some(act)
    }

    /// In a room with others of its side every one has his half of it. Whoever fires at it is its business wherever he stands, and so is who stands in the half
    /// of one whose hands are full, or whom nobody has answered for half a second.
    pub(super) fn is_my_business(&mut self, towards: f32) -> bool {
        let Some(task) = self.rooms.task.filter(|t| matches!(t.stage, Stage::GoesIn | Stage::Sweeps(_)) && self.others.is_some()) else { return true };
        let in_ = task.gap.out + PI;
        let mine = turn_between(in_, towards) * -task.to.signum() > -0.35;
        let other = self.mates_about().iter().any(|(_, m, p)| task.gap.of(*p).0 < -0.3 && m.doing != Doing::Busy);
        if mine || !other || self.hurt_at.is_some_and(|at| self.now < at + 30) {
            return true;
        }
        let since = *self.rooms.says.his.get_or_insert(self.now);
        if self.now > since + 90 {
            self.rooms.says.his = Some(self.now);
            return false;
        }
        self.now >= since + 12
    }

    /// Nobody of its side near the line, neither before nor behind whom it is meant for.
    #[cfg(test)]
    fn may_fire_here(&mut self, towards: f32) -> bool {
        self.line_is_clear(self.behind.stands_at(), towards, 10.0)
    }

    /// The same from where its eye is, and for so many steps as the burst lasts: one of them may go into the line meanwhile.
    pub(super) fn line_is_clear(&mut self, eye: P, towards: f32, steps: f32) -> bool {
        let (me, at, now) = (self.own_place(), self.behind.stands_at(), self.now);
        let tracks = self.rooms.says.tracks;
        let Some(o) = &mut self.others else { return true };
        let from = [eye[0] - at[0] + me[0], eye[1] - at[1] + me[1]];
        // One of whom it does not know yet whether he stands or runs may be in the line with his next steps.
        let new = o.squad.known(now).any(|(k, m)| m.doing != Doing::Down && tracks[k].is_none_or(|t| t.first + 4 > now) && { let d = [m.at[0] - from[0], m.at[1] - from[1]]; d[0].hypot(d[1]) < 5.0 && turn_between(towards, d[0].atan2(d[1])).abs() < 1.3 });
        let may = !new && [0.0, steps / 2.0, steps].iter().all(|later| {
            let mut then = o.squad.clone();
            for (m, t) in then.mates.iter_mut().zip(tracks) {
                if let (Some(m), Some(t)) = (m.as_mut(), t) {
                    m.at = [m.at[0] + t.goes[0] * later, m.at[1] + t.goes[1] * later];
                }
            }
            // Nor from where its head comes to be right beside one of them: he is before the muzzle with the next step.
            let beside = then.known(now).any(|(_, m)| m.when + 30 >= now && m.doing != Doing::Down && away(m.at, from) < 0.9);
            !beside && then.may_fire_in_a_room(from, towards, now) && then.may_fire_in_a_room(me, towards, now)
        });
        o.did[2] += u32::from(!may);
        may
    }

    /// The side to step to out of the line of one of them, and not into the line of another: one stepped before the rifle of a third who was firing (980538).
    pub(super) fn free_side(&self, yaw: f32, first: &'static str) -> Option<&'static str> {
        let at = self.behind.stands_at();
        let free = |key: &&str| {
            let by = if *key == "d" { 1.0 } else { -1.0 };
            [0.8f32, 1.6].iter().all(|m| { let to = [at[0] + yaw.cos() * by * m, at[1] - yaw.sin() * by * m]; self.mates_about().iter().all(|(_, _, p)| away(to, *p) > 1.5 || away(to, *p) > away(at, *p) + 0.2) })
        };
        [first, if first == "a" { "d" } else { "a" }].into_iter().find(free)
    }

    /// With one of them near and not behind it a burst is a short one: he may turn into the line after it has begun (980538).
    pub(super) fn fires_short_near_the_others(&self, act: &mut Vec<StepInput>, towards: f32) {
        let at = self.behind.stands_at();
        let goes = |k: usize| self.rooms.says.tracks[k].is_some_and(|t| t.goes[0].hypot(t.goes[1]) > 0.04);
        if on_trial("no-short") || !self.mates_about().iter().any(|(k, _, p)| { let far = away(at, *p); far < if goes(*k) { 4.5 } else { 2.0 } && turn_between(towards, way(at, *p)).abs() < 1.6 }) {
            return;
        }
        // The button for the shoulder stays down as long as before: held for six steps and less it would be a tap, and that takes the sights.
        let (mut left, mut holds) = (4, 3);
        let mut short = Vec::new();
        for s in act.drain(..) {
            if !s.presses("0") {
                short.push(s);
                continue;
            }
            let n = s.repeat.0.min(left);
            left -= n;
            if n > 0 {
                short.push(StepInput { repeat: Repeat(n), ..s.clone() });
            }
            let more = (s.repeat.0 - n).min(holds);
            if more > 0 {
                holds -= more;
                let mut held = StepInput { repeat: Repeat(more), dy: 0, ..s };
                held.buttons.retain(|b| b != "0");
                short.push(held);
            }
        }
        *act = short;
    }

    /// How each of them goes, by where his mark was before.
    pub(super) fn minds_who_goes(&mut self) {
        let now = self.now;
        for (k, _, p) in self.mates_about() {
            let old = self.rooms.says.tracks[k].filter(|t| now < t.when + 45);
            let Some(old) = old else {
                self.rooms.says.tracks[k] = Some(Track { at: p, when: now, goes: [0.0; 2], first: now });
                continue;
            };
            let n = now.saturating_sub(old.when) as f32;
            if n > 2.0 {
                self.rooms.says.tracks[k] = Some(Track { at: p, when: now, goes: [(p[0] - old.at[0]) / n, (p[1] - old.at[1]) / n], ..old });
            }
        }
    }

    /// Those nearer than a muzzle may go across: the way to each and how wide he is.
    fn near_ones(&self) -> Vec<(f32, f32)> {
        let at = self.behind.stands_at();
        self.mates_about().iter().map(|(_, _, p)| (way(at, *p), away(at, *p))).filter(|m| m.1 < SWEEP_M).map(|(w, far)| (w, (BODY / far.max(0.4)).atan())).collect()
    }

    /// The ways as far as nobody of its own stands in them: two do not pass through each other, and one stood for half a minute behind another who was to go in
    /// after him (980503).
    pub(super) fn ways_round_the_others(&self, yaw: f32, ways: &[f32]) -> Vec<f32> {
        const SHOULDERS: f32 = 0.8;
        let at = self.behind.stands_at();
        let near: Vec<(f32, f32)> = self.mates_about().iter().map(|(_, _, p)| (way(at, *p), away(at, *p))).filter(|m| m.1 < 4.0).collect();
        ways.iter().enumerate().map(|(i, open)| {
            let to = yaw + self.way_at(i);
            near.iter().filter(|(w, far)| { let off = turn_between(to, *w); off.abs() < PI / 2.0 && (off.sin() * far).abs() < SHOULDERS }).map(|(_, far)| (far - SHOULDERS).max(0.0)).fold(*open, f32::min)
        }).collect()
    }

    /// How far to raise or lower the rifle for a look that way when nobody is there to fire at: level, and low where one of them is before it.
    pub(super) fn carries(&self, look: f32) -> f32 {
        let at = self.behind.stands_at();
        let before = self.mates_about().iter().map(|(_, _, p)| (way(at, *p), away(at, *p))).filter(|(w, far)| *far < SWEEP_M && turn_between(look, *w).abs() < (BODY / far.max(0.4)).atan() + 0.12).map(|m| m.1).min_by(f32::total_cmp);
        // At the ground before his feet.
        before.map_or(-self.pitch, |far| -(1.7 / (far - 0.5).max(1.0)).atan().clamp(0.35, LOW_READY) - self.pitch)
    }

    /// The way nearest to this one in which none of them stands.
    pub(super) fn off_the_others(&self, look: f32) -> f32 {
        let near = self.near_ones();
        (0..20).flat_map(|k| [look + 0.1 * k as f32, look - 0.1 * k as f32]).find(|l| near.iter().all(|(w, wide)| turn_between(*l, *w).abs() > wide + 0.1)).unwrap_or(look)
    }

    /// A turn that would carry the muzzle across one of them goes the other way round.
    pub(super) fn turns_past_the_others(&mut self, act: &mut Vec<StepInput>) {
        let Some(yaw) = self.faces.filter(|_| self.others.is_some()) else { return };
        let near: Vec<(f32, f32)> = self.near_ones().into_iter().map(|(w, wide)| (turn_between(yaw, w), wide)).collect();
        // The first steps of an act turn; what comes after them walks or fires.
        let n = act.iter().take_while(|s| s.dx != 0 && s.buttons.is_empty() && s.repeat.0 == 1).count();
        let by: f32 = act[..n].iter().map(|s| s.dx as f32 * RAD_PER_COUNT).sum();
        if n == 0 || near.is_empty() || by.abs() < 0.05 {
            return;
        }
        let crosses = |by: f32| near.iter().any(|(off, wide)| [0.0, TAU, -TAU].iter().any(|k| { let o = off + k; o > by.min(0.0) - wide && o < by.max(0.0) + wide && o.abs() > *wide }));
        let round = by - TAU * by.signum();
        if crosses(by) && crosses(round) && !act.iter().any(|s| s.presses("0")) && !on_trial("no-low") {
            // They stand on both sides: the rifle goes down first, and comes up again when the way is free ([`Survivor::carries`]).
            let down = -(LOW_READY + self.pitch + act.iter().map(|s| s.dy * s.repeat.0 as i32).sum::<i32>() as f32 * RAD_PER_COUNT);
            if down < -0.1 {
                let counts = (-down / RAD_PER_COUNT) as i32;
                let steps = counts / MAX_DY + 1;
                let feet: Vec<String> = act[0].keys.iter().filter(|k| ["e", "q"].contains(&k.as_str())).cloned().collect();
                act.iter_mut().for_each(|s| s.dy = 0);
                let low = (0..steps).map(|i| StepInput { keys: feet.clone(), dy: counts * (i + 1) / steps - counts * i / steps, ..Default::default() });
                self.pitch = -LOW_READY;
                act.splice(0..0, low);
            }
            return;
        }
        if crosses(by) && !crosses(round) {
            // Its feet wait for the longer turn: the keys of the shorter one would carry it elsewhere.
            let dy: i32 = act[..n].iter().map(|s| s.dy).sum();
            let keys: Vec<String> = act[0].keys.iter().filter(|k| ["e", "q"].contains(&k.as_str())).cloned().collect();
            let mut new = turn(round, &[]);
            let m = new.len() as i32;
            new.iter_mut().enumerate().for_each(|(i, s)| { s.keys = keys.clone(); s.dy = dy * (i as i32 + 1) / m - dy * i as i32 / m; });
            act.splice(..n, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::squad::Said;
    use super::super::super::BattleConfig;
    use super::*;

    /// Number 2 of a squad of four, with the others where they are said to be, before a door that looks along z.
    fn second(marks: &[(usize, [f32; 2])]) -> Survivor {
        let mut p = Survivor::of(&BattleConfig { size_m: 400.0, ..BattleConfig::field() });
        (p.now, p.third, p.began_at, p.faces) = (300, false, Some([0.0; 2]), Some(0.0));
        p.joins(2);
        p.sees_marks(marks, 300);
        p
    }

    fn word(by: usize, state: RoomState, drone: bool) -> RoomWord {
        RoomWord { by: 0, since: 200, door: [0.0, 0.0], out: 0.0, half: 0.55, storey: 0, side: 1.0, parts: [1, 2, 3, 4], state, drone: drone && by > 0 }
    }

    #[test]
    fn every_one_has_a_part_and_who_falls_leaves_his_to_the_next() {
        let all = [(0, [1.5, 0.6]), (1, [2.4, 0.8]), (3, [5.0, 3.0])];
        let mut p = second(&all);
        p.hears_words(&[Said { by: 0, when: 290, word: Word::Room(word(0, RoomState::Gathers, false)) }], 300);
        p.minds_the_plan(0.0);
        assert!(p.rooms.task.is_some() && p.my_rank() == 3, "{}", p.my_rank());
        // The first is gone: his mark is there no more.
        p.now = 330;
        p.sees_marks(&all[1..], 330);
        assert_eq!(p.my_rank(), 2);
        // And who has the drone is the last, though he was to go in.
        p.hears_words(&[Said { by: 1, when: 320, word: Word::Room(word(1, RoomState::Gathers, true)) }], 330);
        assert_eq!(p.my_rank(), 1);
    }

    #[test]
    fn the_first_waits_for_the_others_and_for_the_drone_and_not_for_ever() {
        let mut p = second(&[(0, [1.5, 0.6])]);
        p.rooms.says.plan = Some(RoomWord { by: 2, since: 250, parts: [2, 0, 1, 0], ..word(2, RoomState::Gathers, false) });
        let said = |state, drone| [Said { by: 0, when: 295, word: Word::Room(RoomWord { by: 2, since: 250, parts: [2, 0, 1, 0], ..word(1, state, drone) }) }];
        assert!(!p.the_others_are_ready());
        p.hears_words(&said(RoomState::Ready, false), 300);
        assert!(p.the_others_are_ready());
        assert!(p.the_drone_has_looked(), "nobody has one");
        p.hears_words(&said(RoomState::Looks, true), 300);
        assert!(!p.the_drone_has_looked(), "it is in there");
        p.hears_words(&said(RoomState::Ready, true), 300);
        assert!(p.the_drone_has_looked(), "it has looked");
        let mut q = second(&[(0, [1.5, 0.6])]);
        q.rooms.says.plan = p.rooms.says.plan;
        assert!(!q.the_others_are_ready());
        q.now += WAITS;
        q.sees_marks(&[(0, [1.5, 0.6])], q.now);
        assert!(q.the_others_are_ready(), "nobody waits longer than four seconds");
    }

    #[test]
    fn who_has_flown_stays_the_last_for_himself_and_for_the_others() {
        // Three, and number 1 has the drone and the second part. He has flown, and it is on its way home.
        let three = |by: usize, state, drone| RoomWord { parts: [1, 2, 3, 0], ..word(by, state, drone) };
        let marks = [(0, [1.5, 0.6]), (2, [3.5, 1.0])];
        let mut flier = second(&marks);
        flier.joins(1);
        flier.sees_marks(&marks, 300);
        flier.rooms.says.plan = Some(three(0, RoomState::Gathers, false));
        flier.rooms.scouted = true;
        assert!(!flier.has_a_drone() && flier.my_rank() == 3);
        flier.says_how_far(RoomState::Ready);
        let said = flier.has_said().into_iter().find_map(|w| if let Word::Room(w) = w { Some(w) } else { None }).expect("he says how far he is");
        let others = [(0, [1.5, 0.6]), (1, [2.4, 0.8])];
        let mut third = second(&others);
        third.rooms.says.plan = Some(three(0, RoomState::Gathers, false));
        third.hears_words(&[Said { by: 1, when: 295, word: Word::Room(said) }], 300);
        assert!(third.my_rank() == 2 && third.goes_in(2), "{}", third.my_rank());
    }

    #[test]
    fn who_gives_up_is_not_drawn_in_again_by_the_word_of_another() {
        let mut p = second(&[(0, [1.5, 0.6]), (1, [2.4, 0.8])]);
        let says = |when| [Said { by: 1, when, word: Word::Room(word(1, RoomState::Gathers, false)) }];
        p.hears_words(&says(290), 300);
        p.minds_the_plan(0.0);
        let task = p.rooms.task.expect("it takes part");
        p.gives_it_up(task);
        p.hears_words(&says(310), 312);
        p.now = 312;
        p.minds_the_plan(0.0);
        assert!(p.rooms.task.is_none() && p.rooms.says.plan.is_none() && p.my_rank() == 1);
    }

    #[test]
    fn who_gives_up_says_so_and_the_next_one_is_the_first() {
        let marks = [(1, [2.4, 0.8]), (2, [3.5, 1.0])];
        let plan = RoomWord { parts: [1, 2, 3, 0], ..word(0, RoomState::Gathers, false) };
        let mut first = second(&marks);
        first.joins(0);
        first.sees_marks(&marks, 300);
        first.sets_out_for(Gap { at: [0.0, 0.0], out: 0.0, half: 0.55, window: false, shut: true, seen: 0 }, false);
        first.rooms.says.plan = Some(plan);
        let task = first.rooms.task.unwrap();
        first.gives_it_up(task);
        let said = first.has_said().into_iter().filter_map(|w| if let Word::Room(w) = w { Some(w) } else { None }).next_back().expect("he says it");
        assert!(said.state == RoomState::Leaves && first.rooms.says.plan.is_none());
        let others = [(0, [1.5, 0.6]), (1, [2.4, 0.8])];
        let mut third = second(&others);
        third.rooms.says.plan = Some(plan);
        let says = |w: RoomWord, by| [Said { by, when: 299, word: Word::Room(w) }];
        third.hears_words(&says(plan, 0), 300);
        third.hears_words(&says(plan, 1), 300);
        assert!(third.my_rank() == 3 && third.how_many() == 3);
        third.hears_words(&says(said, 0), 300);
        assert!(third.my_rank() == 2 && third.how_many() == 2);
        // And nobody is drawn in by a word that says that it is over.
        let mut free = second(&others);
        free.hears_words(&says(said, 0), 300);
        free.minds_the_plan(0.0);
        assert!(free.rooms.task.is_none());
    }

    #[test]
    fn who_says_nothing_for_long_has_left() {
        let marks = [(0, [1.5, 0.6]), (1, [2.4, 0.8])];
        let mut p = second(&marks);
        let plan = RoomWord { parts: [1, 2, 3, 0], ..word(0, RoomState::Gathers, false) };
        p.rooms.says.plan = Some(plan);
        for by in 0..2 {
            p.hears_words(&[Said { by, when: 290, word: Word::Room(plan) }], 300);
        }
        // Number 1 goes on saying it, number 0 stands there and is silent.
        for now in (310..290 + SILENT + 60).step_by(24) {
            p.now = now;
            p.sees_marks(&marks, now);
            p.hears_words(&[Said { by: 1, when: now, word: Word::Room(plan) }], now);
            assert_eq!(p.my_rank(), if now > 290 + SILENT { 2 } else { 3 }, "{now}");
        }
    }

    #[test]
    fn the_flier_hears_that_the_door_is_open_from_whoever_opens_it() {
        // He stands nearest and has the drone, so that the second part opens the door; and he looks the other way.
        let mut p = second(&[(0, [1.5, 0.6]), (1, [2.4, 0.8]), (3, [5.0, 3.0])]);
        let plan = RoomWord { parts: [2, 3, 1, 4], ..word(0, RoomState::Gathers, false) };
        p.hands.pack.drone = 1;
        let says = |state| [Said { by: 0, when: 295, word: Word::Room(RoomWord { parts: plan.parts, ..word(0, state, false) }) }];
        p.hears_words(&says(RoomState::Ready), 300);
        p.minds_the_plan(0.0);
        assert!(p.my_rank() == 4);
        p.now_does(Stage::Keeps);
        let signs = Signs { mag: Some(30), spare: 90, health: 100.0, heading: Some(0.0), ..Signs::default() };
        p.keeps_his_place(&signs, 0.0);
        assert!(p.rooms.task.unwrap().gap.shut && p.rooms.task.unwrap().stage == Stage::Keeps);
        p.hears_words(&says(RoomState::Open), 300);
        p.keeps_his_place(&signs, 0.0);
        assert!(p.flies_now() || p.rooms.task.unwrap().stage == Stage::Flies, "{:?}", p.rooms.task.unwrap().stage);
    }

    #[test]
    fn a_turn_goes_the_long_way_round_rather_than_across_one_of_them() {
        // One of them three metres to the right; it looks along z and wants to look back to the right.
        let mut p = second(&[(0, [3.0, 0.0])]);
        let goes = |p: &mut Survivor, by: f32| { let mut act = turn(by, &[]); p.turns_past_the_others(&mut act); heads(&act).last().copied().unwrap() };
        assert!((goes(&mut p, 2.5) - (2.5 - TAU)).abs() < 0.01, "to the left, and round");
        assert!((goes(&mut p, -2.5) + 2.5).abs() < 0.01 && (goes(&mut p, 1.0) - 1.0).abs() < 0.01, "nobody there");
    }

    #[test]
    fn who_steps_over_one_who_fell_fires_at_him_who_did_it() {
        let mut p = second(&[(0, [0.2, 0.3])]);
        p.minds_who_goes();
        p.now += 6;
        p.sees_marks(&[(0, [0.2, 0.3])], p.now);
        p.minds_who_goes();
        assert!(!p.may_fire_here(0.0));
        p.now += 6;
        p.sees_marks(&[], p.now);
        assert!(p.may_fire_here(0.0));
    }

    #[test]
    fn with_one_of_them_in_the_line_it_keeps_its_eyes_on_the_other_in_the_room() {
        // He stands half to the left, and one of its own walks between them.
        let mut p = second(&[(0, [-1.2, 1.2])]);
        p.sets_out_for(Gap { at: [0.0, 0.5], out: PI, half: 0.55, window: false, shut: false, seen: 300 }, false);
        p.now_does(Stage::Sweeps(2));
        p.hurt_at = Some(300);
        let look = Look { sights: vec![Sight { kind: SightKind::Person, right: -0.8, up: 0.0 }], ..Look::default() };
        let signs = Signs { mag: Some(30), spare: 90, health: 76.0, heading: Some(0.0), ..Signs::default() };
        p.began_at = Some([0.0; 2]);
        let frame = GameFrame { width: 1024, height: 576, rgb: vec![90; 1024 * 576 * 3] };
        let act = p.goes_into_rooms(&frame, &signs, &look).unwrap();
        assert!((heads(&act).last().unwrap() + 0.8).abs() < 0.05 && !act.iter().any(|s| s.presses("0")) && p.rooms.task.unwrap().stage == Stage::Sweeps(2), "{act:?}");
    }

    #[test]
    fn nobody_fires_past_one_of_them_in_a_room() {
        let seen = |at: [f32; 2]| {
            // Looked at twice: of whom it sees first it does not know yet whether he runs.
            let mut p = second(&[(0, at)]);
            p.minds_who_goes();
            p.now += 6;
            p.sees_marks(&[(0, at)], p.now);
            p.minds_who_goes();
            p
        };
        let mut p = seen([0.5, 4.0]);
        assert!(!p.may_fire_here(0.0) && !p.may_fire_here(0.2) && p.may_fire_here(-0.6) && p.may_fire_here(2.0));
        // Behind whom it is meant for as well: the line is asked, not the distance.
        let mut q = seen([0.0, 14.0]);
        assert!(!q.may_fire_here(0.05));
    }
}
