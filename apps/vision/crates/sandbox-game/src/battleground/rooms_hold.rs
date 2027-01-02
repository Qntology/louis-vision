//! It is in a room, somebody is about to come in, and it lets him: the other half of the work of rooms_in.rs. Whoever stands in his corner has the rifle where
//! the other has to come through, and does not have to stop, turn and bring it up. That costs strength: a rifle at the shoulder empties the arms in less than half
//! a minute, and then it wavers and comes up late (arms.rs). So there are ways to wait, and which is best depends on how long it takes until he comes.
//!
//! It knows what its picture shows of doors, what it hears, and what its own arms have done.

use super::super::real;
use super::rooms_in::{away, way, Gap, P};
use super::*;

/// How it waits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// With the rifle up as long as the arms carry it.
    Up,
    /// With the rifle low until it hears somebody near.
    Cued,
    /// Up, and low now and then to rest while nobody is to be heard.
    Rests,
}

impl Holds {
    pub(super) fn on_trial() -> Option<Holds> {
        [("holds-up", Holds::Up), ("holds-cued", Holds::Cued), ("holds-rests", Holds::Rests)].into_iter().find(|h| on_trial(h.0)).map(|h| h.1)
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Hold {
    /// The door he is expected at, and its corner beside that.
    door: Option<(Gap, P)>,
    /// How many looks about it has taken to know the doors; and when it last heard somebody near.
    about: u32,
    heard_at: Option<u64>,
    /// How near to its corner it has come, and for how many looks it has not come nearer.
    nearest: f32,
    stuck: u32,
    there: bool,
    pub up: bool,
    /// It runs from something that was thrown at it, until then.
    flees: u64,
}

/// Its corner: so far off the wall the door is in, and so far past the frame. Who comes round the edge with his rifle sees all of the room before he sees that.
const OFF_M: f32 = 0.7;
const PAST_M: f32 = 1.5;
/// Nearer than that steps are those of somebody who comes to it.
const NEAR_M: f32 = 20.0;
/// So near to another door than its own he leaves no time to walk over: then it turns where it stands.
const AT_IT_M: f32 = 4.5;
const LOOKS_ABOUT: u32 = 4;
/// So long after the last sound of him it goes on waiting.
const WAITS_ON: u64 = 10 * STEPS_PER_S as u64;

impl Survivor {
    /// Steps, a magazine or a shot a moment ago, near by: where.
    fn hears_him_come(&self, reach: f32) -> Option<P> {
        let at = self.behind.stands_at();
        [NoiseKind::Steps, NoiseKind::Reload, NoiseKind::Shot].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now)).filter(|b| b.age < 2.5 && b.sure > 0.5 && b.metres < reach).min_by(|a, b| a.age.total_cmp(&b.age)).map(|b| [at[0] + b.at.sin() * b.metres, at[1] + b.at.cos() * b.metres])
    }

    /// The corner beside a door that the other openings show least, and of those the nearer one; and where one of its own side stands or has told it goes it does not.
    /// From both sides of a doorway two rifles cross in it, and neither looks at the other.
    fn corner_beside(&self, door: &Gap, at: P) -> P {
        let mates: Vec<P> = self.mates_about().into_iter().map(|m| m.2).collect();
        let first = if self.my_number() % 2 == 0 { -1.0 } else { 1.0 };
        let taken = |p: P| mates.iter().filter(|m| away(**m, p) < 1.7).count() as f32 * 9.0 + if mates.is_empty() || door.of(p).1 * first > 0.0 { 0.0 } else { 2.5 };
        let shown = |p: P| self.rooms.gaps.iter().filter(|g| !g.is(door)).map(|g| { let (out, along) = g.of(p); if (-14.0..0.0).contains(&out) && along.abs() < g.half - out { if g.window { 1.0 } else { 2.0 } } else { 0.0 } }).sum::<f32>();
        let both = [-1.0f32, 1.0].map(|side| door.place(-OFF_M, side * (door.half + PAST_M)));
        both.into_iter().min_by(|a, b| (shown(*a) * 3.0 + taken(*a) + away(*a, at)).total_cmp(&(shown(*b) * 3.0 + taken(*b) + away(*b, at)))).expect("two sides")
    }

    /// It stays and waits. None: it does not, or somebody is before it, or it is busy with a door of its own.
    pub(super) fn holds_a_room(&mut self, signs: &Signs, look: &Look, foe: Option<Sight>, yaw: f32) -> Option<Vec<StepInput>> {
        let how = self.rooms.holds.filter(|_| self.indoors && !self.hurry && self.rooms.task.is_none() && !self.third)?;
        let mut h = self.rooms.hold.unwrap_or(Hold { door: None, about: 0, heard_at: None, nearest: f32::INFINITY, stuck: 0, there: false, up: false, flees: 0 });
        let at = self.behind.stands_at();
        let him = self.hears_him_come(NEAR_M);
        if him.is_some() || foe.is_some() && self.rooms.hold.is_some() {
            h.heard_at = Some(self.now);
        }
        // Nobody is to be heard any more: it goes on with what it was at. Nor does it wait with an empty hand.
        if !self.rooms.stays && (signs.mag.is_none_or(|m| m == 0 && signs.spare == 0) || h.heard_at.is_none_or(|t| self.now > t + WAITS_ON)) {
            self.rooms.hold = None;
            return None;
        }
        let heard = h.heard_at.is_some_and(|t| self.now < t + 75);
        let arms = self.own.arms;
        h.up = match how {
            Holds::Up => arms > if h.up { 0.02 } else { 0.25 },
            Holds::Cued => heard && arms > 0.05,
            Holds::Rests => heard && arms > 0.05 || arms > if h.up { 0.35 } else { 0.85 },
        };
        // A pin near by, and it knows that its corner is known: to the far end of the room, away from the door, with its back to it. Afterwards it waits somewhere else.
        let pin = self.sounds.beliefs(NoiseKind::Pin, self.now).into_iter().find(|b| b.age < 1.2 && b.metres < 16.0);
        if pin.is_some() && !on_trial("stays-for-the-pin") {
            self.sounds.forget(NoiseKind::Pin);
            (h.flees, h.nearest, h.stuck, h.there, h.up) = (self.now + 75, f32::INFINITY, 0, false, false);
            let side = h.door.map_or(0.0, |(d, c)| -d.of(c).1.signum() * 2.0);
            let to = h.door.map(|(d, _)| d.place(-7.5, side)).unwrap_or(at);
            // The other corner is the next one.
            h.door = h.door.map(|(d, c)| (d, d.place(d.of(c).0, -d.of(c).1)));
            self.rooms.hold = Some(h);
            let off = turn_between(yaw, way(at, to));
            let mut act = Vec::new();
            self.run(&mut act, off, yaw + off, away(at, to).min(6.5));
            return Some(act);
        }
        if self.now < h.flees && foe.is_none() {
            self.rooms.hold = Some(h);
            return Some(vec![StepInput::wait(4)]);
        }
        self.rooms.hold = Some(h);
        if let Some(foe) = foe.filter(|_| signs.mag.is_some_and(|m| m > 0)) {
            return self.fires_in_a_room(signs, foe, yaw, &[]);
        }
        if signs.mag.is_some_and(|m| m < if heard { 1 } else { 15 }) && signs.spare > 0 {
            return Some(press("r", if signs.mag == Some(0) { 95 } else { 74 }));
        }
        if signs.health < 60.0 && signs.health_read && signs.medkits > 0 && !signs.hurt && !heard {
            return Some(vec![StepInput::hold(&["7"], 1), StepInput::wait(real::HEAL_STEPS + 3)]);
        }
        // Hit by one it does not see: round to where the shot came from.
        if signs.hurt && foe.is_none() {
            let shot = self.sounds.beliefs(NoiseKind::Shot, self.now).into_iter().filter(|b| b.age < 1.5 && b.sure > 0.4).min_by(|a, b| a.age.total_cmp(&b.age)).map(|b| b.at);
            if let Some(off) = shot.map(|s| turn_between(yaw, s)).filter(|o| o.abs() > 0.25) {
                h.heard_at = Some(self.now);
                self.rooms.hold = Some(h);
                let mut act = self.aim(off, -self.pitch);
                act.push(StepInput::wait(1));
                self.meant = 0.0;
                return Some(act);
            }
        }
        // Somebody is heard outside beside the door, or below at the stairs, and does not come: then it is not the holder who waits for a grenade.
        if let (Some(p), true) = (him.filter(|_| foe.is_none() && h.there), signs.grenades > 0 && !on_trial("throws-nothing") && self.like && self.real) {
            if self.now > self.rooms.threw_out + 8 * u64::from(STEPS_PER_S) {
                if let Some(act) = self.throws_out(signs, yaw, p) {
                    self.rooms.threw_out = self.now;
                    h.up = false;
                    self.rooms.hold = Some(h);
                    return Some(act);
                }
            }
        }
        // Once round, to know the doors; unless he is at one of them already.
        let doors: Vec<Gap> = self.rooms.gaps.iter().filter(|g| !g.window && (-14.0..0.1).contains(&g.of(at).0) && g.of(at).1.abs() < 12.0).copied().collect();
        if h.about < LOOKS_ABOUT && !(heard && !doors.is_empty()) {
            h.about += 1;
            self.rooms.hold = Some(h);
            let mut act = self.aim(1.5, -self.pitch);
            act.push(StepInput::wait(2));
            self.meant = 0.0;
            return Some(act);
        }
        let comes = him.or_else(|| self.rooms.him.iter().max_by_key(|m| m.1).map(|m| m.0));
        // Of several each has a door of his own as long as there are doors, and leaves it only for one that none of them is at.
        let mates: Vec<P> = self.mates_about().into_iter().map(|m| m.2).collect();
        let mine = (!mates.is_empty() && doors.len() > 1).then(|| {
            let mut all: Vec<&Gap> = doors.iter().collect();
            all.sort_by(|a, b| (a.at[0] + 0.37 * a.at[1]).total_cmp(&(b.at[0] + 0.37 * b.at[1])));
            *all[self.my_number() % all.len()]
        });
        let covered = |w: &Gap| mates.iter().any(|m| away(w.at, *m) < 4.0 && w.of(*m).0 < 0.3);
        let wants = mine.filter(|_| h.door.is_none() && him.is_none()).or_else(|| comes.and_then(|p| doors.iter().min_by(|a, b| away(a.at, p).total_cmp(&away(b.at, p)))).copied()).or_else(|| doors.iter().min_by(|a, b| away(a.at, at).total_cmp(&away(b.at, at))).copied());
        // It keeps to a door it has chosen, unless he is clearly at another one.
        let other = |d: &(Gap, P)| wants.is_some_and(|w| !w.is(&d.0) && !covered(&w) && him.is_some_and(|p| away(w.at, p) + 2.5 < away(d.0.at, p)));
        if h.door.as_ref().is_none_or(other) {
            let late = h.door.is_some() && him.zip(wants).is_some_and(|(p, w)| away(w.at, p) < AT_IT_M);
            h.door = wants.map(|d| (d, if late { at } else { self.corner_beside(&d, at) }));
            (h.nearest, h.stuck, h.there) = (f32::INFINITY, 0, late);
        } else if let Some((d, now)) = h.door.as_mut().and_then(|d| doors.iter().find(|g| g.is(&d.0)).map(|now| (d, now))) {
            // Seen again it says anew where the corner is.
            let by = [now.at[0] - d.0.at[0], now.at[1] - d.0.at[1]];
            *d = (*now, [d.1[0] + by[0], d.1[1] + by[1]]);
        }
        let Some((door, corner)) = h.door else {
            // No door to be seen: it listens towards where he was.
            self.rooms.hold = Some(h);
            let to = comes.map_or(0.0, |p| turn_between(yaw, way(at, p)));
            let mut act = self.aim(to, -self.pitch);
            act.push(StepInput::wait(6));
            self.meant = 0.0;
            return Some(act);
        };
        let far = away(at, corner);
        if far < h.nearest - 0.1 {
            (h.nearest, h.stuck) = (far, 0);
        } else {
            h.stuck += 1;
        }
        h.there |= far < 0.35 || h.stuck > 9;
        self.rooms.hold = Some(h);
        // The line from the corner through the doorway, as high as his head will be.
        let sees = way(at, door.place(0.2, 0.0));
        if !h.there {
            let _ = look;
            return Some(self.sidles(yaw, corner, sees, heard, 10, &[]));
        }
        let mut act = self.aim(turn_between(yaw, sees), -self.pitch);
        act.push(StepInput::wait(if heard { 4 } else { 9 }));
        self.meant = 0.0;
        Some(act)
    }
}

#[cfg(test)]
mod tests {
    /// Steps in short acts one after the other are heard, and not only by who stands still for a third of a second.
    #[test]
    fn who_takes_short_acts_is_not_deaf() {
        use super::super::super::senses::Numb;
        use super::super::super::{Battle, StepInput};
        let mut b = Battle::new(985_412, BattleConfig { size_m: 400.0, bots: 1, like: false, ..BattleConfig::field() });
        b.set_down(200.0, 200.0, 0.0);
        (b.config.like, b.air, b.signs_only, b.fighters[0].health) = (true, None, true, 1e6);
        let mut p = Survivor::of(&b.config);
        let (x, z) = (b.fighters[0].x, b.fighters[0].z);
        for k in 0..12 {
            let (from, known) = (b.step, b.mixer.heard.len());
            let act = [StepInput::wait(5)];
            if k == 5 {
                (b.fighters[1].x, b.fighters[1].z, b.fighters[1].armed, b.fighters[1].mag) = (x + 9.0, z, true, 30);
                b.fire(1, 0.0);
            }
            let (_, audio, _) = b.act_unseen(&act).unwrap();
            p.went = super::super::heads(&act);
            p.hear(&b, &mut Numb, &audio, known, true, Some(0.0));
            assert!(b.step == from + 5);
        }
        assert!(p.sounds.belief(NoiseKind::Shot, p.now).is_some_and(|s| (s.at - std::f32::consts::FRAC_PI_2).abs() < 0.3), "{:?}", p.sounds.beliefs(NoiseKind::Shot, p.now));
    }

    use super::super::super::hearing::Noise;
    use super::super::super::BattleConfig;
    use super::*;

    fn waits(how: Holds) -> Survivor {
        let mut p = Survivor::of(&BattleConfig { size_m: 400.0, ..BattleConfig::field() });
        (p.now, p.third, p.indoors) = (300, false, true);
        (p.rooms.holds, p.rooms.stays) = (Some(how), true);
        // The door is four metres before it and it looks at that; out is towards the north.
        p.rooms.gaps = vec![Gap { at: [0.0, 4.0], out: 0.0, half: 0.55, window: false, shut: true, seen: 300 }];
        p.behind.is_back_at([0.0, 0.0]);
        p
    }

    fn signs() -> Signs {
        Signs { mag: Some(30), spare: 30, health: 100.0, heading: Some(0.0), ..Signs::default() }
    }

    #[test]
    fn it_goes_to_the_corner_beside_the_door_and_looks_through_it() {
        let mut p = waits(Holds::Up);
        for _ in 0..LOOKS_ABOUT {
            assert!(p.holds_a_room(&signs(), &Look::default(), None, 0.0).is_some());
        }
        assert!(p.holds_a_room(&signs(), &Look::default(), None, 0.0).unwrap().iter().any(|s| ["w", "a", "s", "d"].iter().any(|k| s.has(k))));
        let (door, corner) = p.rooms.hold.unwrap().door.unwrap();
        let (out, along) = door.of(corner);
        assert!(out < -0.5 && along.abs() > door.half + 1.0, "{out} {along}");
        // Who opens the angle at the door from outside has the frame before it until he is in.
        for side in [-1.0f32, 1.0] {
            let eye = door.place(1.0, side * (door.half + 0.6));
            let (o, a) = door.of(eye);
            let through = a + (along - a) * (o / (o - out));
            assert!(through.abs() > door.half || side * along < 0.0, "{side}");
        }
        p.behind.is_back_at(corner);
        let act = p.holds_a_room(&signs(), &Look::default(), None, 0.0).unwrap();
        assert!(!act.iter().any(|s| ["w", "a", "s", "d"].iter().any(|k| s.has(k))) && p.rooms.hold.unwrap().there);
    }

    #[test]
    fn the_rifle_is_up_as_it_was_told_and_as_long_as_the_arms_carry_it() {
        for (how, arms, hears, up) in [(Holds::Up, 1.0, false, true), (Holds::Up, 0.01, false, false), (Holds::Cued, 1.0, false, false), (Holds::Cued, 1.0, true, true), (Holds::Rests, 0.9, false, true), (Holds::Rests, 0.5, false, false), (Holds::Rests, 0.5, true, true), (Holds::Cued, 0.01, true, false)] {
            let mut p = waits(how);
            p.own.arms = arms;
            if hears {
                p.sounds.add(&Noise::known(NoiseKind::Steps, 0.0, 8.0), 0.0, 300);
            }
            p.holds_a_room(&signs(), &Look::default(), None, 0.0);
            assert_eq!(p.rooms.hold.unwrap().up, up, "{how:?} with {arms}, hears {hears}");
        }
    }

    #[test]
    fn in_a_match_it_stays_only_while_somebody_is_to_be_heard() {
        let mut p = waits(Holds::Cued);
        p.rooms.stays = false;
        assert!(p.holds_a_room(&signs(), &Look::default(), None, 0.0).is_none(), "all is quiet");
        p.sounds.add(&Noise::known(NoiseKind::Steps, 0.0, 9.0), 0.0, 300);
        assert!(p.holds_a_room(&signs(), &Look::default(), None, 0.0).is_some() && p.rooms.hold.is_some());
        p.now = 300 + WAITS_ON + 80;
        assert!(p.holds_a_room(&signs(), &Look::default(), None, 0.0).is_none() && p.rooms.hold.is_none(), "he has gone");
    }

    #[test]
    fn without_the_order_it_does_nothing_of_it() {
        let mut p = waits(Holds::Up);
        p.rooms.holds = None;
        assert!(p.holds_a_room(&signs(), &Look::default(), None, 0.0).is_none());
    }
}
