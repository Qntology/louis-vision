//! Several players in one match, each before a screen of his own. All that belongs to one screen, one pair of ears and one pair of hands (whether he aims,
//! what he holds, whether his map is open, what he has heard, what is counted of him) is a seat. The match has one of them at work, that of fighter
//! [`Battle::me`]; the others are parked and change places with it when it is their turn. With one player nothing is parked and nothing changes.

use super::like::{Air, Descent};
use super::sound::Mixer;
use super::world::{Battle, LootKind, Tally, UnderFire};
use super::{check_act_by, StepInput};

/// What is put aside while somebody else sits there.
#[derive(Clone, Default)]
pub struct Seat {
    pub aiming: bool,
    pub map_open: bool,
    pub map_near: bool,
    pub looks_aside: f32,
    pub tilts_aside: f32,
    pub(super) descent: Descent,
    pub third: bool,
    pub shouldered: bool,
    pub(super) sights: bool,
    pub(super) worn: super::bodycam::Worn,
    pub(super) right_for: u32,
    pub(super) picked: bool,
    pub(super) held: Vec<String>,
    pub(super) tally: Tally,
    pub(super) air: Option<Air>,
    pub drives: Option<usize>,
    pub(super) wheel: u32,
    pub(super) to_throw: Option<LootKind>,
    pub(super) pin_out: bool,
    pub(super) burnt: Option<u32>,
    pub(super) shot_held: bool,
    pub(super) aims_for: u32,
    pub hit_mark: u32,
    pub hurt_mark: u32,
    pub(super) under_fire: Vec<UnderFire>,
    pub mixer: Mixer,
    /// His bag and his rounds, where the whole game is played.
    pub(super) pack: super::raid::Pack,
}

macro_rules! change_places {
    ($battle:expr, $seat:expr, $($field:ident),+) => { $(std::mem::swap(&mut $battle.$field, &mut $seat.$field);)+ };
}

impl Battle {
    /// The first `players` of the fighters play for themselves, all on one side. They begin beside the first, or in the same plane.
    pub fn seats_for(&mut self, players: usize) {
        assert!(self.parked.is_empty() && self.me == 0 && (1..=super::squad::MOST).contains(&players), "once, and four at most");
        if players == 1 {
            return;
        }
        let (at, air) = ([self.fighters[0].x, self.fighters[0].y, self.fighters[0].z], self.air);
        let pack = self.raid.as_ref().map(|r| r.pack_of_the_first()).unwrap_or_default();
        for k in 1..players {
            if let Some(r) = self.raid.as_mut() {
                r.crew.now_plays(k);
            }
            let seat = Seat { pack: pack.clone(), third: self.third, descent: self.descent.clone(), air, hit_mark: 999, hurt_mark: 999, mixer: Mixer::new(self.seed.wrapping_add(k as u64), self.config.voices), ..Seat::default() };
            self.parked.push(Some(seat));
            let beside = (0..60).map(|n| (n as f32 * 1.9, 2.5 + n as f32 * 0.25)).map(|(a, far)| (at[0] + a.sin() * far, at[2] + a.cos() * far)).find(|p| self.free(p.0, p.1));
            let (x, z) = beside.filter(|_| air.is_none()).unwrap_or((at[0] + k as f32 * 1.5, at[2]));
            let (y, first) = (if air.is_some() { at[1] } else { self.land.surface(x, z) }, self.fighters[0].clone());
            let mut f = first;
            (f.x, f.y, f.z) = (x, y, z);
            f.stays_put();
            self.fighters[k] = f;
        }
        self.parked.insert(0, None);
        (0..players).for_each(|k| self.fighters[k].side = 1);
    }

    pub fn players(&self) -> usize {
        self.parked.len().max(1)
    }

    pub fn is_a_player(&self, i: usize) -> bool {
        i == self.me || i < self.parked.len()
    }

    /// Fighter `k` sits down before the screen; whoever sat there is put aside.
    pub fn sits(&mut self, k: usize) {
        if k == self.me {
            return;
        }
        let mut seat = self.parked[k].take().expect("one of the players, and not the one who sits there");
        change_places!(self, seat, aiming, map_open, map_near, looks_aside, tilts_aside, descent, third, shouldered, sights, worn, right_for, picked, held, tally, air, drives, wheel, to_throw, pin_out, burnt, shot_held, aims_for, hit_mark, hurt_mark, under_fire, mixer);
        if let Some(r) = self.raid.as_mut() {
            r.changes_hands(&mut seat.pack);
        }
        self.parked[self.me] = Some(seat);
        self.me = k;
    }

    /// What a player who does not sit there now has with him.
    pub(super) fn pack_of(&self, i: usize) -> Option<&super::raid::Pack> {
        self.parked.get(i)?.as_ref().map(|s| &s.pack)
    }

    /// Something that concerns the screen or the counts of `who`, if he is a player at all: done in his seat, and then everybody is where he was.
    pub(super) fn in_his_seat(&mut self, who: usize, does: impl FnOnce(&mut Self)) {
        if who == self.me {
            does(self);
        } else if who < self.parked.len() {
            let back = self.me;
            self.sits(who);
            does(self);
            self.sits(back);
        }
    }

    /// The same for every player in turn.
    pub(super) fn each_in_his_seat(&mut self, mut does: impl FnMut(&mut Self, usize)) {
        let back = self.me;
        for k in 0..self.players() {
            if !self.parked.is_empty() {
                self.sits(k);
            }
            does(self, k);
        }
        self.sits(back);
    }

    /// How a player comes down, and how far he is with it. None: he is none.
    pub(super) fn air_of(&self, i: usize) -> Option<(Option<Air>, &Descent)> {
        if i == self.me { Some((self.air, &self.descent)) } else { self.parked.get(i)?.as_ref().map(|s| (s.air, &s.descent)) }
    }

    pub(super) fn is_in_the_air(&self, i: usize) -> bool {
        self.air_of(i).is_some_and(|a| a.0.is_some())
    }

    /// The car he sits at the wheel of.
    pub(super) fn drives_of(&self, i: usize) -> Option<usize> {
        if i == self.me { self.drives } else { self.parked.get(i)?.as_ref()?.drives }
    }

    /// His rifle is at his shoulder: of a player his own hands say it.
    pub(super) fn holds_it_up(&self, i: usize) -> Option<bool> {
        if i == self.me { Some(self.shouldered || self.aiming) } else { self.parked.get(i).and_then(Option::as_ref).map(|s| s.shouldered || s.aiming) }
    }

    /// Two of one side do not stand in one another: whoever would come nearer than that to somebody close by does not get there. Away from him he may always go.
    pub(super) fn runs_into_a_mate(&self, i: usize, x: f32, z: f32) -> bool {
        const NO_NEARER: f32 = 0.7;
        self.is_a_player(i) && (0..self.players()).filter(|j| *j != i && self.fighters[*j].alive).any(|j| {
            let (me, he) = (&self.fighters[i], &self.fighters[j]);
            let then = (he.x - x).hypot(he.z - z);
            (me.y - he.y).abs() < 1.5 && then < NO_NEARER && then < (he.x - me.x).hypot(he.z - me.z)
        })
    }

    /// Whether the two are against each other: of one side nobody is, and who has no side is alone.
    pub fn are_foes(&self, i: usize, j: usize) -> bool {
        let of = |k: usize| self.fighters.get(k).map_or(0, |f| f.side);
        of(i) == 0 || of(i) != of(j)
    }

    /// One step for all players at once. What each of them hears in it goes into his own sound.
    pub fn step_together(&mut self, inputs: &[StepInput], heard: &mut [Vec<i16>]) -> Result<bool, String> {
        assert!(inputs.len() == self.players() && heard.len() == inputs.len());
        for input in inputs {
            check_act_by(std::slice::from_ref(input), self.config.drones || self.config.unmarked)?;
        }
        if !self.over() {
            self.advance_all(inputs);
            self.each_in_his_seat(|b, k| b.mix(&mut heard[k]));
        }
        Ok(self.over())
    }
}

#[cfg(test)]
mod tests {
    use super::super::gun_drills::ground;
    use super::super::{BattleConfig, Level};
    use super::*;

    fn two(seed: u64) -> Battle {
        let mut b = ground(seed, BattleConfig { bots_play: Level::High, bots: 6, ..BattleConfig::official_close() }, 400.0);
        while b.fighters.len() < 5 {
            let f = b.fighters[1].clone();
            b.fighters.push(f);
        }
        let at = (0..400).map(|k| (60.0 + (k * 37 % 280) as f32, 60.0 + (k * 91 % 280) as f32)).find(|p| b.free(p.0, p.1) && b.land.height(p.0, p.1) > 1.0 && b.free(p.0, p.1 + 12.0) && b.straight(*p, (p.0, p.1 + 12.0))).unwrap();
        b.set_down(at.0, at.1, 0.0);
        b.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
        b.seats_for(2);
        b
    }

    #[test]
    fn each_has_his_own_hands_eyes_and_ears() {
        let mut b = two(5);
        assert!(b.players() == 2 && b.fighters[1].alive && (b.fighters[1].x - b.fighters[0].x).hypot(b.fighters[1].z - b.fighters[0].z) < 9.0);
        let was: Vec<_> = b.fighters[..2].iter().map(|f| (f.x, f.z, f.yaw)).collect();
        let mut heard = vec![Vec::new(), Vec::new()];
        // One turns and opens his map, the other goes.
        for k in 0..20 {
            let one = StepInput { dx: 20, ..if k == 3 { StepInput::hold(&["m"], 1) } else { StepInput::wait(1) } };
            b.step_together(&[one, StepInput::hold(&["w"], 1)], &mut heard).unwrap();
        }
        let now: Vec<_> = b.fighters[..2].iter().map(|f| (f.x, f.z, f.yaw)).collect();
        assert!((now[0].0, now[0].1) == (was[0].0, was[0].1) && now[0].2 != was[0].2, "{was:?} {now:?}");
        assert!((now[1].0 - was[1].0).hypot(now[1].1 - was[1].1) > 1.5 && now[1].2 == was[1].2, "{was:?} {now:?}");
        assert!(b.map_open && b.me == 0);
        let first = b.frame();
        b.sits(1);
        assert!(!b.map_open && b.player().x == b.fighters[1].x && b.truth().walked_m > 1.5);
        let second = b.frame();
        b.sits(0);
        assert!(first.rgb != second.rgb && b.map_open && b.truth().walked_m == 0.0);
        assert!(heard[0].len() == heard[1].len() && heard[0].len() > 1000 && heard[0] != heard[1]);
        assert_eq!(b.frame().rgb, first.rgb, "whoever comes back finds all as it was");
    }

    #[test]
    fn a_shot_counts_for_whoever_fired_and_marks_whoever_was_hit() {
        let mut b = two(5);
        // The second one before the muzzle of the first: rounds do not ask whose they are.
        let at = (b.fighters[0].x, b.fighters[0].z + 12.0);
        b.stand(1, at, 0);
        (b.fighters[0].armed, b.fighters[0].mag, b.fighters[0].yaw) = (true, 30, 0.0);
        let fires = StepInput { buttons: vec!["0".into(), "1".into()], ..StepInput::wait(1) };
        let mut heard = vec![Vec::new(), Vec::new()];
        for k in 0..60 {
            let one = if k < 25 { StepInput { buttons: vec!["1".into()], ..StepInput::wait(1) } } else { fires.clone() };
            b.step_together(&[one, StepInput::wait(1)], &mut heard).unwrap();
        }
        assert!(b.fighters[1].health < 100.0, "nobody was hit");
        let (shots, hurt) = (b.truth(), b.hurt_mark);
        assert!(shots.shots > 0 && shots.hits > 0 && shots.under_fire.is_empty() && hurt > 60, "{shots:?}");
        b.sits(1);
        let other = b.truth();
        assert!(other.shots == 0 && other.hits == 0 && !other.under_fire.is_empty() && b.hurt_mark < 60, "{other:?}");
        assert!(!b.are_foes(0, 1) && b.are_foes(0, 2) && b.are_foes(2, 3));
    }

    #[test]
    fn two_of_a_side_do_not_walk_into_one_another_and_come_apart_again() {
        let mut b = two(5);
        let at = (b.fighters[0].x, b.fighters[0].z + 5.0);
        b.stand(1, at, 0);
        b.fighters[0].yaw = 0.0;
        let mut heard = vec![Vec::new(), Vec::new()];
        let apart = |b: &Battle| (b.fighters[0].x - b.fighters[1].x).hypot(b.fighters[0].z - b.fighters[1].z);
        (0..90).for_each(|_| { b.step_together(&[StepInput::hold(&["w"], 1), StepInput::wait(1)], &mut heard).unwrap(); });
        assert!((0.65..1.2).contains(&apart(&b)), "{} m", apart(&b));
        (0..30).for_each(|_| { b.step_together(&[StepInput::hold(&["s"], 1), StepInput::wait(1)], &mut heard).unwrap(); });
        assert!(apart(&b) > 1.5, "{} m", apart(&b));
    }

    #[test]
    fn what_goes_past_the_second_is_noted_for_him_and_a_side_that_is_left_has_won() {
        let mut b = two(5);
        // Two metres and a half off the line of the shot, so that it goes by.
        let at = (b.fighters[0].x + 1.2, b.fighters[0].z + 12.0);
        b.stand(1, at, 0);
        (b.fighters[0].armed, b.fighters[0].mag, b.fighters[0].yaw) = (true, 30, 0.0);
        let mut heard = vec![Vec::new(), Vec::new()];
        for k in 0..45 {
            let one = StepInput { buttons: if k < 25 { vec!["1".into()] } else { vec!["0".into(), "1".into()] }, ..StepInput::wait(1) };
            b.step_together(&[one, StepInput::wait(1)], &mut heard).unwrap();
        }
        assert!(b.truth().under_fire.is_empty());
        b.sits(1);
        assert!(b.truth().under_fire.iter().any(|u| u.who == 0 && u.what == "by"), "{:?}", b.truth().under_fire);
        assert!(b.truth().place == 1);
        b.fighters[3].alive = true;
        assert!(b.truth().place == 2, "one foe is left, and the mate counts for nothing");
    }

    #[test]
    fn nobody_gets_in_where_a_mate_sits_at_the_wheel_and_who_is_in_the_plane_is_not_seen() {
        let mut b = Battle::new(977_104, BattleConfig { bots_play: Level::High, ..BattleConfig::official_close() });
        b.seats_for(2);
        assert!(b.is_in_the_plane(0) && b.is_in_the_plane(1) && b.is_aloft(1).is_none());
        let mut heard = vec![Vec::new(), Vec::new()];
        while b.is_in_the_plane(1) && b.step < 3000 {
            b.step_together(&[StepInput::wait(1), StepInput::hold(&["f"], 1)], &mut heard).unwrap();
        }
        if b.is_in_the_plane(0) {
            assert!(b.is_aloft(1).is_some(), "he falls, and is drawn falling");
        }
        let mut b = two(5);
        b.cars.push(super::super::cars::Car { x: b.fighters[0].x, z: b.fighters[0].z, yaw: 0.0, speed: 0.0 });
        assert!(b.car_near().is_some());
        b.drives = b.car_near();
        b.sits(1);
        (b.fighters[1].x, b.fighters[1].z) = (b.fighters[0].x, b.fighters[0].z);
        assert!(b.car_near().is_none());
    }

    #[test]
    fn what_the_second_wears_is_before_his_eyes_and_in_his_ears_alone() {
        use super::super::wear::{Before, EARS, EYES, SHADES};
        let mut b = two(5);
        (b.config.eyewear, b.config.earwear, b.config.parts) = (true, true, true);
        (b.fighters[1].kit.gear.has[EYES], b.fighters[1].kit.gear.has[EARS]) = (SHADES, super::super::earwear::HEADSET);
        b.fighters[0].kit.gear.has[EYES] = SHADES;
        let mut heard = vec![Vec::new(), Vec::new()];
        for k in 0..40 {
            let two = if k == 2 { StepInput::hold(&["h"], 1) } else { StepInput::wait(1) };
            b.step_together(&[StepInput::wait(1), two], &mut heard).unwrap();
        }
        assert!(b.fighters[0].kit.gear.before == Before::Nothing && b.fighters[1].kit.gear.before == Before::Shades);
        let first = b.mixer.worn.worn;
        b.sits(1);
        assert_eq!((first, b.mixer.worn.worn), (0, super::super::earwear::HEADSET));
    }

    #[test]
    fn it_is_over_when_the_last_of_them_has_fallen_and_not_before() {
        let mut b = two(5);
        b.goes_on = false;
        b.fighters[3].alive = true;
        b.fighters[3].stays_put();
        let mut heard = vec![Vec::new(), Vec::new()];
        let none = [StepInput::wait(1), StepInput::wait(1)];
        b.fighters[0].alive = false;
        assert!(!b.step_together(&none, &mut heard).unwrap());
        b.fighters[1].alive = false;
        assert!(b.step_together(&none, &mut heard).unwrap());
        // And when nobody is left but they.
        let mut b = two(6);
        b.goes_on = false;
        assert!(b.step_together(&none, &mut heard).unwrap() && b.fighters[0].place == 1 && b.fighters[1].place == 1);
    }
}
