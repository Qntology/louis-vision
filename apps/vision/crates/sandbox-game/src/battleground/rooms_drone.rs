//! The drone looks into a room before anybody goes. He who has it stands along the wall, out of sight of the door, with the box in his hands; the drone goes
//! round the edge of the open door, hangs a little way in, turns once all round, goes deeper and turns again. Whoever it shows is remembered with his place
//! and said over the radio. Then the box goes away and the rifle comes up, and only then somebody goes in. Shot down, out of battery or torn, it goes on
//! without it.
//!
//! The player reckons where its drone is by what its own hand did, as it reckons its own steps: the keys carry the point that the camera looks at, the mouse
//! turns it about that point. Whom the camera sees it is told here ([`told_from_above`]); the learned eye that looks at the drone's own pictures is to answer
//! in the same place, [`super::rooms_in::Rooms::from_above`], when there is one. How long and how far everything is, is assumed.

use super::super::drone::{CARRIED, FAST, HANDS_FULL, KEY, SLOWEST_AS_FROM};
use super::super::drone_signs::read_box;
use super::super::squad::{RoomState, Word};
use super::rooms_in::{away, Stage, P};
use super::*;

/// So far along the wall from the door he stands who flies it.
pub(super) const STANDS_M: f32 = 3.4;
/// How far from the point the camera hangs in a room, and how far over the floor the point is.
const NEAR_M: f32 = 1.05;
/// Steps the drone is behind the hand.
const LATE: u32 = 20;
/// Once round in so many steps.
const ROUND: u32 = 66;
/// It looks no longer than this.
const LASTS: u64 = 14 * STEPS_PER_S as u64;

/// Where its drone is meant to be.
#[derive(Clone, Copy, Debug)]
pub(super) struct Flight {
    since: u64,
    about: P,
    round: f32,
    far: f32,
    steep: f32,
    /// Which of the places it goes to is next, and how far round it has turned there.
    place: usize,
    turned: f32,
    settles: u32,
    missed: u32,
    /// The box goes away.
    ends: bool,
}

/// Diagnosis only: whom the camera of his drone shows, from where he himself stands: nothing between, in its picture, and light enough for its kind.
pub fn told_from_above(game: &Battle) -> Option<Vec<P>> {
    let d = game.sees_from_above()?;
    let (me, (gaze, _)) = (game.player(), d.gaze());
    let shows = |f: &super::super::world::Fighter| {
        let to = [f.x - d.at[0], f.z - d.at[2]];
        let far = to[0].hypot(to[1]);
        far < 30.0 && (far < 0.6 || turn_between(gaze, to[0].atan2(to[1])).abs() < 0.75) && (d.camera > 0 || game.light_at(f.chest()) > 0.12) && (!game.blocked(d.at, f.chest()) || !game.blocked(d.at, f.eye()))
    };
    Some(game.fighters.iter().enumerate().filter(|(i, f)| f.alive && game.is_foe(game.me, *i) && shows(f)).map(|(_, f)| [f.x - me.x, f.z - me.z]).collect())
}

impl Survivor {
    /// It has one with battery enough by what the plate over its guns says.
    pub(super) fn has_a_drone(&self) -> bool {
        self.rooms.on && self.hands.pack.drone > 0 && !on_trial("no-drone")
    }

    /// The box is in its hands: nothing it presses moves its feet or its head.
    pub(super) fn flies_now(&self) -> bool {
        self.rooms.flight.is_some()
    }

    pub(super) fn sends_the_drone(&mut self, yaw: f32) -> Vec<StepInput> {
        self.rooms.did.flown += 1;
        self.rooms.scouted = true;
        self.says_how_far(RoomState::Looks);
        self.rooms.flight = Some(Flight { since: self.now, about: self.behind.stands_at(), round: yaw, far: 9.0, steep: 0.6, place: 0, turned: 0.0, settles: 0, missed: 0, ends: false });
        vec![StepInput::hold(&[KEY], 1), StepInput::wait(HANDS_FULL)]
    }

    /// While it flies: on to the next place, round there, and home.
    pub(super) fn flies_on(&mut self, frame: &GameFrame, signs: &Signs) -> Option<Vec<StepInput>> {
        let mut f = self.rooms.flight?;
        let from_above = self.rooms.from_above.take();
        if f.ends || self.rooms.task.is_none() {
            self.rooms.flight = None;
            return None;
        }
        // The plate of the box is there as long as there is a picture from it.
        f.missed = if read_box(frame).is_some() { 0 } else { f.missed + 1 };
        if f.missed > 2 {
            self.rooms.flight = None;
            self.says_how_far(RoomState::Ready);
            return Some(vec![StepInput::wait(HANDS_FULL)]);
        }
        self.sees_from_above(from_above);
        let gap = self.rooms.task?.gap;
        // Before the door, a little way in, and in the middle of the room.
        let places = [(1.5, 0.0), (-1.9, 0.0), (-4.6, 0.0)];
        let over = signs.hurt || self.now > f.since + LASTS || f.place >= places.len();
        if over {
            f.ends = true;
            self.rooms.flight = Some(f);
            self.says_how_far(RoomState::Ready);
            return Some(vec![StepInput::hold(&[KEY], 1), StepInput::wait(HANDS_FULL)]);
        }
        // Its eye comes in first and looks in: the point lies before it.
        let inward = gap.out + PI;
        let (out, along) = places[f.place];
        let to = gap.place(out - if f.place == 0 { NEAR_M } else { 0.0 }, along);
        // The point goes so far over the ground in a step, as the box flies it (drone.rs).
        let carries = (CARRIED * f.far.max(SLOWEST_AS_FROM)).min(FAST) / STEPS_PER_S as f32;
        let mut act: Vec<StepInput> = Vec::new();
        let off = turn_between(f.round, inward);
        if f.place == 0 && (off.abs() > 0.1 || f.far > NEAR_M * 1.1 || f.steep > 0.2) {
            // Near to the point, level, and with the way in before it.
            let n = 8u32;
            let (dx, dy) = ((off / n as f32 / RAD_PER_COUNT).round() as i32, ((0.16 - f.steep) / n as f32 / RAD_PER_COUNT).round() as i32);
            act.push(StepInput { dx, dy, scroll: i32::from(f.far > NEAR_M * 1.1), repeat: Repeat(n), ..Default::default() });
            f.round += dx as f32 * n as f32 * RAD_PER_COUNT;
            f.steep = (f.steep + dy as f32 * n as f32 * RAD_PER_COUNT).max(0.09);
            if f.far > NEAR_M * 1.1 {
                f.far = (f.far / 1.08f32.powi(n as i32)).max(1.0);
            }
        } else if away(f.about, to) > carries * 0.8 {
            // The keys carry the point by where the camera looks: one of eight ways each time.
            const WAYS8: [&[&str]; 8] = [&["w"], &["w", "d"], &["d"], &["s", "d"], &["s"], &["s", "a"], &["a"], &["w", "a"]];
            let way = super::rooms_in::way(f.about, to);
            let k = (turn_between(f.round, way) / (PI / 4.0)).round() as i32;
            let heading = f.round + k as f32 * PI / 4.0;
            let n = ((away(f.about, to) * turn_between(heading, way).cos() / carries).round() as u32).clamp(1, 10);
            act.push(StepInput::hold(WAYS8[k.rem_euclid(8) as usize], n));
            f.about = [f.about[0] + heading.sin() * carries * n as f32, f.about[1] + heading.cos() * carries * n as f32];
            f.settles = 0;
        } else if f.settles < LATE {
            act.push(StepInput::wait(5));
            f.settles += 5;
        } else if f.place > 0 && f.turned < TAU {
            let dx = (TAU / ROUND as f32 / RAD_PER_COUNT).round() as i32;
            act.push(StepInput { dx, repeat: Repeat(5), ..Default::default() });
            (f.round, f.turned) = (f.round + 5.0 * dx as f32 * RAD_PER_COUNT, f.turned + 5.0 * dx as f32 * RAD_PER_COUNT);
        } else {
            (f.place, f.turned, f.settles) = (f.place + 1, 0.0, 0);
            act.push(StepInput::wait(1));
        }
        self.rooms.flight = Some(f);
        self.meant = 0.0;
        Some(act)
    }

    fn sees_from_above(&mut self, seen: Option<Vec<P>>) {
        let (at, me, now) = (self.behind.stands_at(), self.own_place(), self.now);
        for p in seen.into_iter().flatten() {
            let place = [at[0] + p[0], at[1] + p[1]];
            let new = !self.rooms.him.iter().any(|h| away(h.0, place) < 1.0 && now < h.1 + 30);
            self.rooms.him.retain(|h| away(h.0, place) > 1.5);
            self.rooms.him.push((place, now));
            if let Some(o) = self.others.as_mut().filter(|_| new) {
                o.says_it(Word::There([p[0] + me[0], p[1] + me[1]]));
            }
        }
    }

    /// Alone with a drone it opens the door, goes back along the wall and looks in from there.
    pub(super) fn goes_back_to_fly(&mut self, yaw: f32) -> Option<Vec<StepInput>> {
        let task = self.rooms.task?;
        let (at, to) = (self.behind.stands_at(), task.gap.place(0.6, task.side * (task.gap.half + STANDS_M)));
        if away(at, to) > 0.5 && self.now < task.stage_since + 75 {
            return Some(self.sidles(yaw, to, task.gap.out + PI / 2.0 * -task.side, false, 10, &[]));
        }
        self.now_does(if self.is_to_keep_out() { Stage::Keeps } else { Stage::Beside });
        Some(self.sends_the_drone(yaw))
    }
}
