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
/// So near the muzzle does not go across one of them.
const SWEEP_M: f32 = 8.0;
const BODY: f32 = 0.42;
/// The safety man keeps his watch so long after they said that it is clear.
const STAYS_ON: u64 = 8 * STEPS_PER_S as u64;

/// What it has of the plan, and what it has said.
#[derive(Clone, Debug, Default)]
pub(super) struct Says {
    plan: Option<RoomWord>,
    said: Option<(RoomState, u64)>,
    /// Plans it has done with, by who made them and when.
    done: Vec<(usize, u64)>,
    ready_since: Option<u64>,
    /// Somebody in the part of the room that another watches, and since when it sees him.
    his: Option<u64>,
    clear: Option<u64>,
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

    fn my_number(&self) -> usize {
        self.others.as_ref().map_or(0, |o| o.squad.me)
    }

    /// 1 the first, and so on: who falls leaves his part to the next. Alone it is the first and the last.
    pub(super) fn my_rank(&self) -> usize {
        let Some(plan) = self.rooms.says.plan else { return 1 };
        let mine = self.part_of(&plan, self.my_number());
        1 + self.mates_about().iter().filter(|(k, _, _)| plan.parts[*k] > 0 && self.part_of(&plan, *k) < mine).count()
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
        let flier = self.mates_about().iter().map(|m| m.0).find(|k| self.is_the_flier(*k));
        let Some(state) = flier.and_then(|k| self.others.as_ref().and_then(|o| o.squad.rooms[k])).map(|(w, _)| w.state) else { return false };
        self.rooms.says.looks |= state == RoomState::Looks;
        if self.rooms.says.looks { state == RoomState::Looks && self.now < since + LOOKS } else { self.now < since + WAITS + 60 }
    }

    /// Others of its side are at this door with it.
    pub(super) fn has_others_at_it(&self) -> bool {
        self.how_many() > 1
    }

    fn how_many(&self) -> usize {
        1 + self.rooms.says.plan.map_or(0, |plan| self.mates_about().iter().filter(|(k, _, _)| plan.parts[*k] > 0).count())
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
        self.rooms.says = Says { plan: Some(RoomWord { by: self.my_number(), since: self.now, door, out: g.out, half: g.half, storey: 0, side: task.side, parts, state: RoomState::Gathers, drone: false }), done: std::mem::take(&mut self.rooms.says.done), ..Says::default() };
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
        let new = words.into_iter().filter(|w| w.parts[me] > 0 && w.state != RoomState::Clear && !self.rooms.says.done.contains(&(w.by, w.since))).min_by_key(|w| (w.by, u64::MAX - w.since));
        let mine = self.rooms.says.plan.filter(|_| self.rooms.task.is_some());
        if std::env::var_os("BATTLE_ROOMS").is_some() {
            eprintln!("[BATTLE PLAN] t{now} {me} island {:?} indoors {} rank {} of {} plan {:?} new {new:?}", self.on_the_island(), self.indoors, self.my_rank(), self.how_many(), self.rooms.says.plan.map(|p| (p.by, p.since, p.parts)));
        }
        if let Some(word) = new.filter(|w| !self.indoors && self.on_the_island().is_some() && mine.is_none_or(|m| (w.by, u64::MAX - w.since) < (m.by, u64::MAX - m.since))) {
            self.takes_part(word);
        }
        if self.rooms.task.is_none() {
            return;
        }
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
        self.rooms.says = Says { plan: Some(word), done: std::mem::take(&mut self.rooms.says.done), ..Says::default() };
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
        (plan.state, plan.drone) = (state, self.has_a_drone() || self.flies_now());
        if state == RoomState::Ready {
            self.rooms.says.ready_since.get_or_insert(now);
        }
        self.rooms.says.said = Some((state, now));
        if let Some(o) = &mut self.others {
            o.says_it(Word::Room(plan));
        }
    }

    pub(super) fn says_it_goes(&mut self) {
        self.says_how_far(RoomState::Goes);
    }

    pub(super) fn says_it_is_clear(&mut self) {
        self.says_how_far(RoomState::Clear);
        if let Some(p) = self.rooms.says.plan.take() {
            self.rooms.says.done.push((p.by, p.since));
        }
    }

    /// Where its part has it wait.
    pub(super) fn place_of_mine(&self, task: &Task) -> P {
        let (g, rank) = (task.gap, self.my_rank());
        if self.is_support(rank) {
            return g.place(2.6, task.side * (g.half + 2.0));
        }
        match rank {
            1 => self.beside(task),
            2 => g.place(0.85, task.side * (g.half + 1.9)),
            _ => g.place(3.2, task.side * (g.half + 4.6)),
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
        if self.waits_for_the_drone(since) {
            return false;
        }
        let Some(o) = &self.others else { return true };
        let ready = |k: usize| o.squad.rooms[k].is_some_and(|(w, _)| (w.by, w.since) == (plan.by, plan.since) && w.state != RoomState::Gathers);
        let next: Vec<usize> = self.mates_about().iter().map(|m| m.0).filter(|k| plan.parts[*k] > 0 && (plan.parts[*k] as usize) < 4).collect();
        next.iter().all(|k| ready(*k)) || self.now >= since + WAITS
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
        let before = self.mates_about().into_iter().filter(|(k, _, _)| plan.parts[*k] > 0 && self.part_of(&plan, *k) < self.part_of(&plan, self.my_number()));
        // The door stands open when the first says that he is ready.
        let first = (0..MOST).find(|k| *k != self.my_number() && self.part_of(&plan, *k) == 1);
        let open = !gap.shut || first.and_then(|k| self.others.as_ref().and_then(|o| o.squad.rooms[k])).is_some_and(|(w, _)| (w.by, w.since) == (plan.by, plan.since) && matches!(w.state, RoomState::Ready));
        if open && self.has_a_drone() && !self.rooms.scouted {
            self.now_does(Stage::Flies);
            return self.goes_back_to_fly(yaw);
        }
        let goes_ahead = before.map(|(_, _, p)| gap.of(p)).filter(|(out, along)| *out < 0.0 || *out < 0.75 && along.abs() < gap.half + 0.1).count() + 1 >= rank;
        if goes_ahead && self.goes_in(rank) && !(signs.mag.is_some_and(|m| m < 6)) {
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
        let mut act = self.aim(turn_between(yaw, look), -self.pitch);
        act.push(StepInput::wait(if rank == 2 { 3 } else { 5 }));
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
    pub(super) fn may_fire_here(&mut self, towards: f32) -> bool {
        let (me, now) = (self.own_place(), self.now);
        let Some(o) = &mut self.others else { return true };
        let may = o.squad.may_fire_in_a_room(me, towards, now);
        o.did[2] += u32::from(!may);
        may
    }

    /// A turn that would carry the muzzle across one of them goes the other way round.
    pub(super) fn turns_past_the_others(&mut self, act: &mut Vec<StepInput>) {
        let Some(yaw) = self.faces.filter(|_| self.others.is_some()) else { return };
        let at = self.behind.stands_at();
        let near: Vec<(f32, f32)> = self.mates_about().iter().map(|(_, _, p)| (way(at, *p), away(at, *p))).filter(|m| m.1 < SWEEP_M).map(|(w, far)| (turn_between(yaw, w), (BODY / far.max(0.4)).atan())).collect();
        // The first steps of an act turn; what comes after them walks or fires.
        let n = act.iter().take_while(|s| s.dx != 0 && s.buttons.is_empty() && s.repeat.0 == 1).count();
        let by: f32 = act[..n].iter().map(|s| s.dx as f32 * RAD_PER_COUNT).sum();
        if n == 0 || near.is_empty() || by.abs() < 0.05 {
            return;
        }
        let crosses = |by: f32| near.iter().any(|(off, wide)| [0.0, TAU, -TAU].iter().any(|k| { let o = off + k; o > by.min(0.0) - wide && o < by.max(0.0) + wide && o.abs() > *wide }));
        let round = by - TAU * by.signum();
        if crosses(by) && !crosses(round) {
            let (dy, keys): (i32, Vec<String>) = (act[..n].iter().map(|s| s.dy).sum(), act[0].keys.clone());
            let mut new = turn(round, &[]);
            let m = new.len() as i32;
            new.iter_mut().enumerate().for_each(|(i, s)| { s.keys = keys.clone(); s.dy = dy * (i as i32 + 1) / m - dy * i as i32 / m; });
            act.splice(..n, new);
        }
    }
}
