//! A roll of thin wire. With a grenade it makes a trap: stretched over a way at the height of a shin, it draws the pin of whoever walks into it. With a grenade
//! and a drone it holds the one under the other, and draws the pin as it lets go. Our own, and every number is assumed.

use super::drone::Pack;
use super::sound::SoundKind;
use super::world::{turn_between, Battle, Flying, LootKind};
use super::{StepInput, STEPS_PER_S};

/// How often one lies in a house; two are asked for in each.
pub const OFTEN: f32 = 0.17;
/// The keys: to stretch one over the way before him, and to hang something under the drone he has with him.
pub const LAYS: &str = "3";
pub const HANGS: &str = "9";
/// So many steps he kneels at it.
const LAYING: u32 = 3 * STEPS_PER_S;
const HANGING: u32 = 5 * STEPS_PER_S / 2;
/// Before him so far, and at most so wide to each side: to the walls or trunks there, else to two pegs.
const BEFORE_M: f32 = 1.3;
const WIDE_M: f32 = 2.2;
const PEGS_M: f32 = 1.1;
/// How high it runs over the ground.
pub const HIGH: f32 = 0.22;
/// From the wire that is drawn to the burst.
const TRIPPED: u32 = 24;
/// A blast so near sets it off as well.
const SHAKEN_M: f32 = 4.0;
/// Who knows how looks where he steps: so often he sees it by day at a walk, and of these so many when he runs. At night by the light there is.
const NOTICED: f32 = 0.6;
const NOTICED_RUNNING: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    Lays,
    Hangs,
}

/// One that is stretched.
#[derive(Clone, Debug)]
pub struct Trip {
    pub by: usize,
    pub kind: LootKind,
    /// Its two ends; the grenade is at the first.
    pub ends: [[f32; 3]; 2],
    /// Who saw it and steps over it, and who did not.
    minded: Vec<(usize, bool)>,
}

/// How long something burns whose pin the wire has drawn as it fell.
pub(super) fn burns(kind: LootKind) -> u32 {
    if kind == LootKind::Smoke { 45 } else { 100 }
}

/// Whether the way from `a` to `b` crosses the wire, seen from above.
fn crosses(t: &Trip, a: (f32, f32), b: (f32, f32)) -> bool {
    let side = |p: (f32, f32), q: (f32, f32), r: (f32, f32)| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    let (c, d) = ((t.ends[0][0], t.ends[0][2]), (t.ends[1][0], t.ends[1][2]));
    side(a, b, c) * side(a, b, d) <= 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

impl super::world::Fighter {
    /// What he has to hang or to stretch: the one he has in his hand, else a grenade, else whatever there is.
    fn has_for_a_wire(&self, first: Option<LootKind>) -> Option<LootKind> {
        let has = |k: LootKind| match k { LootKind::Grenade => self.grenades > 0, LootKind::Stun => self.stuns > 0, LootKind::Smoke => self.smokes > 0, _ => false };
        first.into_iter().chain([LootKind::Grenade, LootKind::Stun, LootKind::Smoke]).find(|k| has(*k))
    }

    fn gives(&mut self, kind: LootKind) {
        match kind { LootKind::Stun => self.stuns -= 1, LootKind::Smoke => self.smokes -= 1, _ => self.grenades -= 1 }
    }

    pub(super) fn gets(&mut self, kind: LootKind) {
        match kind { LootKind::Stun => self.stuns += 1, LootKind::Smoke => self.smokes += 1, _ => self.grenades += 1 }
    }
}

impl Battle {
    pub(super) fn takes_wire(&mut self, i: usize) -> bool {
        if !self.config.drones || self.fighters[i].kit.pack.wires >= 5 {
            return false;
        }
        self.fighters[i].kit.pack.wires += 1;
        true
    }

    /// Begins one of the two. It wants a wire, something with a pin, and for the drone that he has it with him and nothing hangs there yet.
    pub(super) fn begins_with_a_wire(&mut self, i: usize, work: Work) -> bool {
        let first = if i == self.me { self.to_throw } else { None };
        let f = &self.fighters[i];
        let Pack { drone, wires, load, flies, work: at_it, .. } = f.kit.pack;
        let may = self.config.drones && f.alive && !f.swims && !flies && at_it.is_none() && f.kit.change == 0 && f.reload_left == 0 && f.heal_left == 0 && wires > 0 && f.has_for_a_wire(first).is_some();
        if !may || work == Work::Hangs && (drone == 0 || load.is_some()) || work == Work::Lays && self.where_it_would_run(i).is_none() {
            return false;
        }
        let steps = if work == Work::Lays { LAYING } else { HANGING };
        let f = &mut self.fighters[i];
        (f.kit.pack.work, f.kit.change, f.moving) = (Some((work, steps)), steps, false);
        true
    }

    /// The keys of the player for it.
    pub(super) fn wire_keys(&mut self, input: &StepInput) {
        if !self.config.drones {
            return;
        }
        for (key, work) in [(LAYS, Work::Lays), (HANGS, Work::Hangs)] {
            if self.pressed(input, key) {
                self.begins_with_a_wire(self.me, work);
            }
        }
    }

    /// Between the two things nearest to each side of the way before him.
    fn where_it_would_run(&self, i: usize) -> Option<[[f32; 3]; 2]> {
        let f = &self.fighters[i];
        let (s, c) = f.yaw.sin_cos();
        let foot = [f.x, f.y + HIGH, f.z];
        // In a doorway it runs from jamb to jamb: the narrowest place of the way before him.
        let at = |far: f32| [foot[0] + s * far, foot[1], foot[2] + c * far];
        let open = (self.first_solid(foot, [s, 0.0, c], BEFORE_M + 0.3) - 0.15).min(BEFORE_M);
        let side = |from: [f32; 3], to: f32| self.first_solid(from, [c * to, 0.0, -s * to], WIDE_M);
        let far = [0.7f32, 0.9, 1.1, 1.3].into_iter().filter(|far| *far <= open).min_by(|a, b| (side(at(*a), 1.0) + side(at(*a), -1.0)).total_cmp(&(side(at(*b), 1.0) + side(at(*b), -1.0))))?;
        let middle = at(far);
        let end = |to: f32| {
            let long = side(middle, to);
            let long = if long < WIDE_M - 0.01 { long } else { PEGS_M };
            let (x, z) = (middle[0] + c * to * long, middle[2] - s * to * long);
            [x, self.lies_at(x, z, f.y + 0.5) + HIGH, z]
        };
        let ends = [end(1.0), end(-1.0)];
        ((ends[0][1] - ends[1][1]).abs() < 0.6).then_some(ends)
    }

    /// One step of whoever is at it, and of every wire: who walks into one draws its pin.
    pub(super) fn wires_go_on(&mut self) {
        if !self.config.drones {
            return;
        }
        for i in 0..self.fighters.len() {
            let Some((work, left)) = self.fighters[i].kit.pack.work else { continue };
            // A hit, a step or a fall breaks it off.
            let f = &mut self.fighters[i];
            if !f.alive || f.moving || f.swims || f.kit.change == 0 && left > 1 || f.mind.hit_at.is_some_and(|at| at + 1 >= self.step) {
                (f.kit.pack.work, f.kit.change) = (None, f.kit.change.min(6));
                continue;
            }
            if left > 1 {
                f.kit.pack.work = Some((work, left - 1));
                continue;
            }
            f.kit.pack.work = None;
            self.has_done_it(i, work);
        }
        if !self.trips.is_empty() {
            self.who_walks_into_one();
        }
    }

    fn has_done_it(&mut self, i: usize, work: Work) {
        let first = if i == self.me { self.to_throw } else { None };
        let Some(kind) = self.fighters[i].has_for_a_wire(first) else { return };
        if work == Work::Lays {
            let Some(ends) = self.where_it_would_run(i) else { return };
            self.trips.push(Trip { by: i, kind, ends, minded: vec![(i, true)] });
        } else {
            self.fighters[i].kit.pack.load = Some(kind);
        }
        let f = &mut self.fighters[i];
        f.gives(kind);
        f.kit.pack.wires -= 1;
        if i == self.me {
            self.to_throw = None;
        }
    }

    fn who_walks_into_one(&mut self) {
        let mut trips = std::mem::take(&mut self.trips);
        trips.retain_mut(|t| {
            for i in 0..self.fighters.len() {
                let f = &self.fighters[i];
                let feet = t.ends[0][1].min(t.ends[1][1]) - HIGH;
                if !f.alive || (f.x - t.ends[0][0]).hypot(f.z - t.ends[0][2]) > 6.0 || f.y < feet - 0.5 || f.y > feet + 0.35 {
                    continue;
                }
                let (here, was) = ((f.x, f.z), self.stood_before(i));
                if !self.minds_the_wire(t, i) && crosses(t, was, here) {
                    self.draws(t);
                    return false;
                }
            }
            true
        });
        self.trips = trips;
    }

    /// Where he was a step ago.
    fn stood_before(&self, i: usize) -> (f32, f32) {
        let f = &self.fighters[i];
        let was = f.trail[((self.step - 1) % super::world::TRAIL as u64) as usize];
        // Set down somewhere he crossed nothing.
        if (was.0 - f.x).hypot(was.1 - f.z) < 1.0 { was } else { (f.x, f.z) }
    }

    /// Whether he steps over it: the player only if he laid it; a bot that knows how by a throw of the dice as it comes near.
    fn minds_the_wire(&mut self, t: &mut Trip, i: usize) -> bool {
        if let Some((_, sees)) = t.minded.iter().find(|m| m.0 == i) {
            return *sees;
        }
        let f = &self.fighters[i];
        let middle = [0, 1, 2].map(|k| (t.ends[0][k] + t.ends[1][k]) / 2.0);
        let (far, way) = ((middle[0] - f.x).hypot(middle[2] - f.z), (middle[0] - f.x).atan2(middle[2] - f.z));
        if self.is_a_player(i) || far > 3.0 || turn_between(f.yaw, way).abs() > 0.8 {
            return false;
        }
        let light = super::lamp::soft(0.08, 0.6, self.light_at(middle) + self.lamp_of(i).map_or(0.0, |l| l.on(middle)));
        let runs = self.goes(i).is_some_and(|g| g.1 > 4.0);
        let much = if f.mind.level.knows_how() { NOTICED * light * if runs { NOTICED_RUNNING } else { 1.0 } } else { 0.0 };
        let sees = self.rng.next_f32() < much;
        t.minded.push((i, sees));
        sees
    }

    /// The pin is out; it bursts where it is, a moment later.
    fn draws(&mut self, t: &Trip) {
        let at = t.ends[0];
        self.sound(SoundKind::Pin, usize::MAX, at);
        self.flying.push(Flying { kind: t.kind, at, speed: [0.0; 3], left: TRIPPED, by: t.by, touched: true, flown: 0 });
    }

    /// Something burst near by.
    pub(super) fn blast_shakes_wires(&mut self, at: [f32; 3]) {
        let shaken = |t: &Trip| (0..3).map(|k| (t.ends[0][k] - at[k]).powi(2)).sum::<f32>().sqrt() < SHAKEN_M;
        let (drawn, kept) = std::mem::take(&mut self.trips).into_iter().partition(shaken);
        self.trips = kept;
        let drawn: Vec<Trip> = drawn;
        drawn.iter().for_each(|t| self.draws(t));
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BattleConfig, Level};
    use super::super::drone::{KEY, LASTS};
    use super::*;

    fn plain() -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 600.0, bots: 1, bots_play: Level::Low, like: false, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green, b.air) = (true, true, None, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        b.stand(0, (300.0, 300.0), 0);
        b.stand(1, (300.0, 340.0), 0);
        let f = &mut b.fighters[0];
        (f.armed, f.mag, f.spare, f.yaw, f.grenades, f.kit.pack.wires) = (true, 30, 90, 0.0, 2, 1);
        b.fighters.iter_mut().for_each(|f| f.stays_put());
        b
    }

    fn laid() -> Battle {
        let mut b = plain();
        b.act_unseen(&[StepInput::hold(&[LAYS], 1), StepInput::wait(LAYING + 2)]).unwrap();
        assert!(b.trips.len() == 1 && b.player().grenades == 1 && b.player().kit.pack.wires == 0, "{:?}", b.trips);
        b
    }

    /// The other one goes straight on over the place, so fast.
    fn walks_over(b: &mut Battle, steps: u32) {
        b.fighters[1].armed = false;
        // He is at his speed already.
        b.fighters[1].momentum.v = [0.0, -5.0];
        for _ in 0..steps {
            b.fighters[1].yaw = std::f32::consts::PI;
            b.walk(1, std::f32::consts::PI, 5.0);
            b.wires_go_on();
            b.step += 1;
            let slot = (b.step % super::super::world::TRAIL as u64) as usize;
            b.fighters[1].trail[slot] = (b.fighters[1].x, b.fighters[1].z);
        }
    }

    #[test]
    fn who_walks_into_it_is_hurt_and_he_who_laid_it_steps_over() {
        let mut b = laid();
        // He who laid it goes on and back.
        b.act_unseen(&[StepInput::hold(&["w"], 30), StepInput::hold(&["s"], 45)]).unwrap();
        assert_eq!(b.trips.len(), 1);
        b.stand(0, (300.0, 270.0), 0);
        b.stand(1, (300.0, 304.0), 0);
        b.fighters[1].stays_put();
        walks_over(&mut b, 20);
        assert!(b.trips.is_empty() && b.flying.len() == 1, "{:?}", b.fighters[1].z);
        let (x, z) = (b.fighters[1].x, b.fighters[1].z);
        for _ in 0..TRIPPED + 2 {
            (b.fighters[1].x, b.fighters[1].z) = (x, z);
            b.advance(&StepInput::wait(1));
        }
        assert!(b.fighters[1].health < 60.0 || !b.fighters[1].alive, "{}", b.fighters[1].health);
    }

    #[test]
    fn in_a_doorway_it_runs_from_side_to_side() {
        let mut b = plain();
        use super::super::world::{Block, Solid};
        let wall = |lo: f32, hi: f32| Block { lo: [lo, 300.8], hi: [hi, 301.1], y: [-1.0, 3.0], solid: Solid::Wall };
        b.sets_up(vec![wall(290.0, 299.5), wall(300.5, 310.0)]);
        b.act_unseen(&[StepInput::hold(&[LAYS], 1), StepInput::wait(LAYING + 2)]).unwrap();
        let [a, c] = b.trips[0].ends;
        assert!((a[0] - 300.5).abs() < 0.1 && (c[0] - 299.5).abs() < 0.1 && (300.6..301.3).contains(&a[2]), "{a:?} {c:?}");
    }

    #[test]
    fn a_step_breaks_it_off_and_costs_nothing() {
        let mut b = plain();
        b.act_unseen(&[StepInput::hold(&[LAYS], 1), StepInput::wait(20), StepInput::hold(&["w"], 10), StepInput::wait(LAYING)]).unwrap();
        assert!(b.trips.is_empty() && b.player().grenades == 2 && b.player().kit.pack.wires == 1);
    }

    #[test]
    fn under_the_drone_it_falls_on_whom_the_camera_looks_down_on() {
        let mut b = plain();
        (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (1, LASTS);
        b.act_unseen(&[StepInput::hold(&[HANGS], 1), StepInput::wait(HANGING + 2)]).unwrap();
        assert!(b.player().kit.pack.load == Some(LootKind::Grenade) && b.player().grenades == 1 && b.player().kit.pack.wires == 0);
        b.act_unseen(&[StepInput::hold(&[KEY], 1), StepInput::wait(60)]).unwrap();
        // The point goes on to the other one, and the camera up over it.
        b.drones[0].about = [300.0, b.fighters[1].y, 340.0];
        (b.drones[0].steep, b.drones[0].far) = (std::f32::consts::FRAC_PI_2, 18.0);
        b.fighters[1].armed = false;
        for _ in 0..330 {
            b.stand(1, (300.0, 340.0), 0);
            b.advance(&StepInput::wait(1));
        }
        let d = b.drones[0];
        assert!((d.at[0] - 300.0).hypot(d.at[2] - 340.0) < 0.5 && b.box_says().unwrap().load, "{:?}", d.at);
        let falls = StepInput { buttons: vec!["0".into()], ..StepInput::wait(1) };
        b.advance(&falls);
        assert!(b.flying.len() == 1 && !b.box_says().unwrap().load);
        let mut least = 100.0f32;
        for _ in 0..130 {
            if b.fighters[1].alive {
                (b.fighters[1].x, b.fighters[1].z) = (300.0, 340.0);
            }
            b.advance(&StepInput::wait(1));
            least = least.min(if b.fighters[1].alive { b.fighters[1].health } else { 0.0 });
        }
        assert!(least < 40.0 && b.player().mag == 30, "{least}");
    }

    #[test]
    fn those_who_know_how_see_some_of_them_by_day_and_none_in_the_dark() {
        let stepped = |dark: f32| {
            (0..60u64).filter(|seed| {
                let mut b = laid();
                (b.config.dark, b.fighters[1].mind.level) = (dark, Level::High);
                b.other_dice(*seed);
                b.stand(0, (300.0, 270.0), 0);
                b.stand(1, (300.0, 304.0), 0);
                b.fighters[1].stays_put();
                b.fighters[1].momentum.v = [0.0, -1.7];
                for _ in 0..60 {
                    b.fighters[1].yaw = std::f32::consts::PI;
                    b.walk(1, std::f32::consts::PI, 1.7);
                    b.wires_go_on();
                    b.step += 1;
                    let slot = (b.step % super::super::world::TRAIL as u64) as usize;
                    b.fighters[1].trail[slot] = (b.fighters[1].x, b.fighters[1].z);
                }
                !b.trips.is_empty()
            }).count()
        };
        let (day, night) = (stepped(0.0), stepped(1.0));
        assert!((24..50).contains(&day) && night < 14, "of 60 {day} saw it by day and {night} at night");
    }
}
