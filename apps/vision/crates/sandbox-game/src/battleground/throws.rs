//! Over his cover: somebody it saw a moment ago has gone behind something, and a grenade goes over it and bursts as it comes down.
//!
//! Thrown by the ear, and at once, it lost: the ear does not know how far, and he hears the pin and has three seconds to run. Told where he is, strong bots
//! behind a rock: alive .44 without, .47 thrown at once, .64 with the fuse burnt first (90 scenes); into a room .52, .48, .67 (54 scenes, our own island,
//! 2026-12-31). What was missing is known now: how far the thing stands behind which he went, by the player's own steps aside (cover_sense.rs).

use super::super::real::FUSE_STEPS;
use super::super::world::{REAL_THROW, THROWN_IN};
use super::behind::Place;
use super::*;

/// Seen so many seconds ago: before, he may look out again at once, and later he may be anywhere.
const GONE_S: (f32, f32) = (1.5, 6.0);
/// Heard so long ago at most; and so many times nearer or farther the ear may have him.
const HEARD_S: f32 = 2.5;
const EAR_FAR: f32 = 1.6;
/// Metres between which a throw is worth it. Nearer than ten it reaches the player too.
const REACH: (f32, f32) = (11.0, 38.0);
/// So far behind the thing he stands, and so far over it the grenade has to pass.
const BEHIND_IT: f32 = 0.7;
const OVER: f32 = 0.5;
/// Higher than this nothing goes over: past a trunk it goes beside it, and a house is none of this rule's business.
const HIGHEST: f32 = 3.2;
const TRUNK_R: f32 = 0.7;
/// So high over the ground it may burst.
const HEAD_M: f32 = 2.8;
const AGAIN: u64 = 7 * STEPS_PER_S as u64;
/// Smoke so far before it, against one who fires from so far off or farther; and nothing to stand behind nearer than this.
const SMOKE_M: f32 = 9.0;
const SMOKE_FROM: f32 = 28.0;
const NOTHING_NEARER: f32 = 14.0;

/// How high to look and how many steps it takes to a place so far off on level ground, over something so high that stands so far off. By the published throw:
/// how fast, and how far above the look it leaves the hand. The arm knows one strength only, so right behind a rock twenty metres off nothing comes down; but
/// it may pass over the rock and burst over his head, for the fuse is told to the step.
pub(super) fn arc(metres: f32, over: Option<(f32, f32)>) -> Option<(f32, u32)> {
    const EYE: f32 = 1.6;
    let flies = |up: f32| -> Option<(f32, u32)> {
        let a = (up + REAL_THROW.1).min(1.2);
        let (vx, mut vy) = (REAL_THROW.0 * a.cos(), REAL_THROW.0 * a.sin());
        let (mut x, mut y) = (0.0f32, EYE);
        for n in 1..FUSE_STEPS - THROWN_IN {
            vy -= 9.8 / STEPS_PER_S as f32;
            let was = x;
            x += vx / STEPS_PER_S as f32;
            y += vy / STEPS_PER_S as f32;
            if over.is_some_and(|(at, high)| (was <= at && x > at || (x - at).abs() < 0.5) && y < high + OVER) {
                return None;
            }
            if y <= 0.0 {
                return ((x - metres).abs() < 1.5).then_some((0.0, n));
            }
            if x >= metres {
                return (y < HEAD_M).then_some((y, n));
            }
        }
        None
    };
    // Low over the ground there rather than over his head, and soon.
    let worth = |f: &(f32, u32)| f.0 * 12.0 + f.1 as f32;
    (0..=70).map(|k| -0.6 + k as f32 * 0.025).filter_map(|up| flies(up).map(|f| (up, f))).min_by(|a, b| worth(&a.1).total_cmp(&worth(&b.1))).map(|(up, f)| (up, f.1))
}

/// What came of a throw is asked by the log: where to, and when it bursts.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Thrown {
    pub times: u32,
    pub smoked: u32,
    last: Option<u64>,
    /// Metres to the right of where it looked and before it.
    pub at: [f32; 2],
}

impl Survivor {
    /// The way to somebody who is not to be seen now: seen a moment ago, or heard just now and front told from back. Then how far off the ear has him, and by
    /// how much of a radian the way may be wrong. The ear is good to a degree or two by side and bad by distance, and the depth of the picture is good by
    /// distance: what stands there at about that distance is what he is behind.
    fn where_he_went(&self) -> Option<(f32, Option<f32>, f32)> {
        let all = [NoiseKind::Shot, NoiseKind::Steps, NoiseKind::Reload].into_iter().flat_map(|k| self.sounds.beliefs(k, self.now));
        if let Some((way, _, _)) = self.danger().filter(|d| self.behind.saw_him() && (GONE_S.0..GONE_S.1).contains(&d.2)) {
            // How far off he was the picture does not say; who fires is heard.
            let far = all.clone().filter(|b| b.age < 8.0 && turn_between(b.at, way).abs() < 0.12).min_by(|a, b| a.age.total_cmp(&b.age)).map(|b| b.metres)?;
            return Some((way, Some(far), 0.0));
        }
        all.filter(|b| b.age < HEARD_S && b.sure > 0.6 && b.metres < REACH.1 * 1.5).min_by(|a, b| a.metres.total_cmp(&b.metres)).map(|b| (b.at, Some(b.metres), 0.03))
    }

    /// Behind what he went, how far off, and how far aside the grenade is to go.
    fn his_cover(&self) -> Option<(Place, f32, f32, f32)> {
        let (way, heard, wide) = self.where_he_went()?;
        let me = self.behind.stands_at();
        let of = |p: &Place| {
            let v = [p.middle[0] - me[0], p.middle[1] - me[1]];
            let far = v[0].hypot(v[1]);
            let off = turn_between(way, v[0].atan2(v[1]));
            // He went out of sight there: the line to where he was seen ends at it, or he stepped a pace to its side.
            let fits = heard.is_none_or(|h| (far + p.r) / h < EAR_FAR && h / (far + p.r) < EAR_FAR);
            (fits && (off * far).abs() < p.r + 1.6 + wide * far && REACH.0 - 2.0 < far && far < REACH.1).then_some((far, v[0].atan2(v[1])))
        };
        let (place, (far, at)) = self.behind.covers.places.iter().filter_map(|p| of(p).map(|o| (*p, o))).min_by(|a, b| {
            // Of several on the line the one that is as far off as he sounds; one was thrown at the first of them, 28 m before him.
            let off = |o: &(Place, (f32, f32))| heard.map_or(0.0, |h| ((o.1.0 + o.0.r) / h).ln().abs());
            off(a).total_cmp(&off(b))
        })?;
        // Not what it stands behind itself.
        let deep = place.r.min(1.8);
        let trunk = place.r < TRUNK_R && place.high > HIGHEST;
        if place.high > HIGHEST && !trunk {
            return None;
        }
        // Beside a trunk, on the side he was last seen on.
        let aside = if trunk { (place.r + 0.9) * turn_between(at, way).signum() } else { 0.0 };
        Some((place, at, far + deep + BEHIND_IT, aside))
    }

    /// Shot at in the open by somebody far off, and nothing near to stand behind: smoke between him and itself, and aside under it. On trial by the word
    /// `smokes`: told everything, as many lived with it as without.
    pub(super) fn smokes_between(&mut self, signs: &Signs) -> Option<Vec<StepInput>> {
        let fit = signs.smokes > 0 && signs.hurt && self.like && self.real && !signs.map_open && !self.indoors && signs.aloft.is_none() && signs.speed.is_none();
        if !fit || !on_trial("smokes") || self.thrown.last.is_some_and(|at| self.now < at + AGAIN) || self.behind.is_hidden() {
            return None;
        }
        let yaw = signs.heading?;
        let (way, _, _) = self.danger().filter(|d| d.1 > SMOKE_FROM && d.2 < 3.0)?;
        if self.hiding_place(way, NOTHING_NEARER).is_some() {
            return None;
        }
        let up = throws_at(SMOKE_M, true)?;
        (self.thrown.smoked, self.thrown.last) = (self.thrown.smoked + 1, Some(self.now));
        self.holds = [signs.grenades > 0, signs.smokes > 0, signs.stuns > 0];
        let off = turn_between(yaw, way);
        let mut act = self.throw("6", off, up);
        // Along the smoke, to the side it was going to anyway.
        let side = if self.last_way.is_some_and(|last| turn_between(way, last) < 0.0) { -PI / 2.0 } else { PI / 2.0 };
        self.run(&mut act, side, way + side, 8.0);
        Some(act)
    }

    /// The whole of it in one act: into the hand, the pin, the fuse, and let go when only the flight is left.
    pub(super) fn throws_over(&mut self, signs: &Signs, look: &Look) -> Option<Vec<StepInput>> {
        if !self.throws || signs.grenades == 0 || signs.mag.is_none() || signs.map_open || signs.hurt || self.indoors || self.hurry || !self.like || !self.real || signs.aloft.is_some() || signs.speed.is_some() {
            return None;
        }
        if self.thrown.last.is_some_and(|at| self.now < at + AGAIN) || look.sights.iter().any(|s| s.kind == SightKind::Person) {
            return None;
        }
        // Four seconds with the hands full are for who stands hidden himself: in the open, or stepping aside for it first, it lost duels (.70 to .63 won, 120).
        if !self.behind.is_hidden() {
            return None;
        }
        let yaw = signs.heading?;
        let (place, at, metres, aside) = self.his_cover()?;
        let over = (aside == 0.0).then_some((metres - BEHIND_IT - 2.0 * place.r.min(1.8), place.high));
        let (up, flight) = arc(metres, over)?;
        let way = turn_between(yaw, at) + (aside / metres).atan();
        self.thrown = Thrown { times: self.thrown.times + 1, smoked: self.thrown.smoked, last: Some(self.now), at: [metres * (yaw + way).sin(), metres * (yaw + way).cos()] };
        self.holds = [signs.grenades > 0, signs.smokes > 0, signs.stuns > 0];
        Some(self.throws_so(way, up, flight))
    }

    /// So far to the right, looking so far up, and let go when only the flight is left of the fuse.
    pub(super) fn throws_so(&mut self, way: f32, up: f32, flight: u32) -> Vec<StepInput> {
        let holds = |keys: &[&str], steps: u32| StepInput { buttons: vec!["0".into()], ..StepInput::hold(keys, steps) };
        let mut act = Vec::new();
        self.stand(&mut act);
        act.extend(self.aim(way, up - self.pitch));
        for _ in 0..self.presses_for("5") {
            act.extend(press("5", 3));
        }
        act.push(StepInput::wait(8));
        act.extend([holds(&[], 2), holds(&["r"], 1)]);
        let mut burns = FUSE_STEPS.saturating_sub(flight + THROWN_IN + 1);
        while burns > 0 {
            act.push(holds(&[], burns.min(40)));
            burns -= burns.min(40);
        }
        act.push(StepInput::wait(THROWN_IN + 2));
        act.extend(press("1", 2));
        act.extend(self.aim(0.0, -self.pitch));
        act
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::gun_drills::ground;
    use super::super::super::BattleConfig;
    use super::*;

    #[test]
    fn it_reckons_the_way_of_a_throw_as_the_island_has_it_and_goes_over_what_is_told() {
        let mut b = ground(3, BattleConfig { throwables: true, real: true, ..BattleConfig::default() }, 300.0);
        let flat = |b: &Battle, p: (f32, f32)| (0..=20).all(|k| (b.land.height(p.0, p.1 + 2.0 * k as f32) - b.land.height(p.0, p.1)).abs() < 0.35) && b.free(p.0, p.1) && b.straight(p, (p.0, p.1 + 40.0));
        let at = (0..4000).map(|k| (30.0 + (k * 37 % 240) as f32, 20.0 + (k * 91 % 230) as f32)).find(|p| b.land.height(p.0, p.1) > 1.0 && flat(&b, *p)).expect("a level place");
        b.set_down(at.0, at.1, 0.0);
        b.act_unseen(&[StepInput::wait(20)]).unwrap();
        for metres in [14.0f32, 20.0, 26.0, 33.0] {
            let (up, flight) = arc(metres, None).unwrap();
            let way = b.way_of_a_throw(0, super::super::super::world::LootKind::Grenade, 0.0, up);
            let lands = way[flight as usize - 1];
            assert!((lands[2] - at.1 - metres).abs() < 2.0 && lands[1] - b.land.height(at.0, at.1) < 1.5, "{metres}: {} m", lands[2] - at.1);
            // Over a rock right before him it goes higher.
            let (higher, _) = arc(metres, Some((metres - 2.5, 1.7))).unwrap();
            assert!(higher > up, "{metres}: {up} and {higher}");
            let over = b.way_of_a_throw(0, super::super::super::world::LootKind::Grenade, 0.0, higher);
            let there = over.iter().min_by(|p, q| (p[2] - at.1 - metres + 2.5).abs().total_cmp(&(q[2] - at.1 - metres + 2.5).abs())).unwrap();
            assert!(there[1] - b.land.height(at.0, at.1) > 1.7, "{metres}: {:.1} m high there", there[1] - b.land.height(at.0, at.1));
        }
        assert!(arc(80.0, None).is_none());
    }

    #[test]
    fn who_is_heard_behind_what_stands_there_gets_it_and_who_is_heard_elsewhere_does_not() {
        use super::super::super::hearing::Noise;
        let signs = Signs { heading: Some(0.0), mag: Some(30), spare: 60, health: 100.0, grenades: 2, ..Signs::default() };
        let look = Look { ways: vec![9.0; WAYS], ..Look::default() };
        // A rock twenty metres before it; a shot from right behind it, from beside it, from far behind it.
        for (way, metres, throws) in [(0.0, 24.0, true), (0.3, 24.0, false), (0.0, 55.0, false)] {
            let mut p = Survivor { throws: true, ..Survivor::of(&BattleConfig::official_close()) };
            p.now = 600;
            // Another one on the line, much nearer than he sounds.
            p.behind.knows(Place::told([0.0, 12.0], 0.6, None, 1.6));
            p.behind.knows(Place::told([0.0, 20.0], 1.2, None, 1.9));
            p.sounds.add(&Noise::known(NoiseKind::Shot, way, metres), 0.0, 590);
            p.behind.hides_for_a_test();
            let _ = p.throws_over(&signs, &look);
            assert_eq!(p.thrown.times == 1, throws, "{way} {metres}");
            if throws {
                assert!((p.thrown.at[1] - 21.9).abs() < 0.3 && p.thrown.at[0].abs() < 0.3, "{:?}", p.thrown.at);
                assert!(p.throws_over(&signs, &look).is_none(), "not two at once");
            }
        }
        // Seen just now he is shot at.
        let mut p = Survivor { throws: true, ..Survivor::of(&BattleConfig::official_close()) };
        p.now = 600;
        p.behind.hides_for_a_test();
        p.behind.knows(Place::told([0.0, 20.0], 1.2, None, 1.9));
        p.sounds.add(&Noise::known(NoiseKind::Shot, 0.0, 24.0), 0.0, 590);
        let there = Look { sights: vec![Sight { kind: SightKind::Person, right: 0.0, up: 0.0 }], ways: vec![9.0; WAYS], ..Look::default() };
        assert!(p.throws_over(&signs, &there).is_none() && p.thrown.times == 0);
        // Nor does it stand in the open for four seconds with its hands full.
        let mut p = Survivor { throws: true, ..Survivor::of(&BattleConfig::official_close()) };
        p.now = 600;
        p.behind.knows(Place::told([0.0, 20.0], 1.2, None, 1.9));
        p.sounds.add(&Noise::known(NoiseKind::Shot, 0.0, 24.0), 0.0, 590);
        assert!(p.throws_over(&signs, &look).is_none());
    }
}
