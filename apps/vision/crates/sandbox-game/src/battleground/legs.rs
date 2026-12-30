//! How the legs of somebody go, with `close`: where each foot stands in the world, which one is on its way and where to, and how far he is from one stance
//! to the next. A foot that carries him stays where it was set down, whatever the body does over it: he goes on, turns, ducks or stops. How he looks
//! with that is in figure/people.rs. The lengths of the steps are those of a grown man; the times from one stance to another are assumed.

use super::moves::soft;
use super::world::{turn_between, Fighter, EYE, TALL};
use super::STEP_S;

/// Seconds from standing to crouched, and from there to lying.
const DUCKS_S: f32 = 0.25;
const LIES_DOWN_S: f32 = 0.45;
/// Seconds in which he is under way or stands still again.
const SETS_OUT_S: f32 = 0.22;
/// So far a foot may stand from where he would have it at rest before he sets it anew, and how many steps that takes.
const STANDS_WRONG_M: f32 = 0.13;
const SETS_ANEW: f32 = 7.0;

/// A way of going: metres of a double step, how far the body goes over a foot that stands, how high the other is lifted, and where the feet go beside the
/// middle of him: for the right one to the right and before, for the left one the other way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gait {
    pub double: f32,
    pub long: f32,
    pub lift: f32,
    pub beside: [f32; 2],
}

impl Gait {
    /// `low`: 0 upright, 1 crouched; `run`: 0 to 1; `way`: where he goes, against where he looks. From one way to the next it changes without a leap.
    pub fn of(low: f32, run: f32, way: f32) -> Self {
        let (side, fore) = way.sin_cos();
        let parts = [fore.max(0.0).powi(2), (-fore).max(0.0).powi(2), side * side];
        // Before, back and to a side: a double step, what it takes on the ground, the lift.
        let of = |table: [[f32; 3]; 3], k: usize| (0..3).map(|n| table[n][k] * parts[n]).sum::<f32>();
        let mix = |k: usize| {
            let (walk, runs, crouch) = (of([[1.42, 0.74, 0.11], [1.05, 0.54, 0.08], [0.9, 0.44, 0.07]], k), of([[2.7, 0.7, 0.34], [1.9, 0.6, 0.14], [2.0, 0.62, 0.18]], k), of([[1.95, 0.88, 0.1], [1.45, 0.64, 0.08], [1.25, 0.57, 0.07]], k));
            let up = walk + (runs - walk) * run;
            up + (crouch - up) * low
        };
        let (double, long, lift) = (mix(0), mix(1), mix(2));
        // To the side one foot is drawn up to the other and does not pass it. Who stands and is fast lets it pass, with room between them.
        let apart = |least: f32| ((0.17 + long * side.abs()) / 2.0).max(least);
        let passes = run * (1.0 - low);
        let drawn = [apart(0.1), 0.0];
        let crossed = [0.09 + 0.06 * side * side - 0.09 * side * side, -0.14 * side];
        Gait { double, long, lift, beside: [0, 1].map(|k| drawn[k] + (crossed[k] - drawn[k]) * passes) }
    }

    /// The part of a double step for which a foot stands.
    pub fn stands(&self) -> f32 {
        (self.long / self.double).min(0.62)
    }

    /// A foot that goes, on an even way: how far before the middle of its turn, and how much it is lifted.
    pub fn foot(&self, turn: f32) -> (f32, f32) {
        let (t, stands) = (turn.rem_euclid(1.0), self.stands());
        // On the ground it goes back as fast as he goes forward, then it is swung before him.
        if t < stands { (self.long * 0.5 - self.double * t, 0.0) } else { let s = (t - stands) / (1.0 - stands); (self.long * 0.5 - self.double * stands * (1.0 - soft(0.0, 1.0, s)), self.lift * (s * std::f32::consts::PI).sin()) }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Legs {
    /// Whether what follows is known: not of somebody who has just been put down somewhere, who flies, swims or lies.
    pub set: bool,
    /// Where the left and the right foot are over the ground, where the one on its way came from, and how much of its way is done; 0: it stands.
    pub at: [[f32; 2]; 2],
    from: [[f32; 2]; 2],
    pub swing: [f32; 2],
    /// The part of a double step gone.
    pub turn: f32,
    /// 0 to 1: how far he is under way, and running.
    pub goes: f32,
    pub run: f32,
    /// The way he goes in the world.
    pub way: f32,
    /// 0 standing, 1 crouched, 2 lying, and all between.
    pub down: f32,
    was: [f32; 2],
    began: bool,
}

impl Legs {
    /// He stands still with his feet there, whatever they did before.
    pub(super) fn stand_at(at: [[f32; 2]; 2], body: [f32; 2], was: Legs) -> Self {
        Legs { set: true, at, from: at, swing: [0.0; 2], goes: 0.0, was: body, ..was }
    }
}

impl Fighter {
    /// 0 standing, 1 crouched, 2 lying. With `close` it takes its time from one to the next.
    pub fn level(&self) -> f32 {
        if self.legs.began { self.legs.down } else { self.stance as f32 }
    }

    fn between_stances(&self, of: [f32; 3]) -> f32 {
        if !self.legs.began {
            return of[self.stance];
        }
        let down = self.legs.down.clamp(0.0, 2.0);
        let k = (down as usize).min(1);
        of[k] + (of[k + 1] - of[k]) * soft(0.0, 1.0, down - k as f32)
    }

    /// How high his eye and the top of his head are over his feet, but for what he ducks in a landing or over a sill.
    pub(super) fn eye_high(&self) -> f32 {
        self.between_stances(EYE)
    }

    pub(super) fn tall(&self) -> f32 {
        self.between_stances(TALL)
    }

    /// Where his feet are at rest, as he sees them: to the right and before him.
    fn rests(&self) -> [[f32; 2]; 2] {
        super::figure::people::feet_at_rest(self.level().min(1.0), self.raised)
    }

    /// One step of his legs. `carried`: he is on his feet, not in the air, in water or over a sill. `at_once`: he is in another stance from one step to the next.
    pub(super) fn legs_go(&mut self, carried: bool, at_once: bool) {
        let (x, z) = (self.x, self.z);
        let rest = self.rests();
        let (sin, cos) = self.yaw.sin_cos();
        let world = |p: [f32; 2]| [x + p[0] * cos + p[1] * sin, z + p[1] * cos - p[0] * sin];
        let l = &mut self.legs;
        if !l.began {
            (l.began, l.down) = (true, self.stance as f32);
        }
        let rate = STEP_S / if l.down < 1.0 || l.down == 1.0 && self.stance == 0 { DUCKS_S } else { LIES_DOWN_S };
        l.down = if at_once { self.stance as f32 } else { l.down + (self.stance as f32 - l.down).clamp(-rate, rate) };
        let gone = [x - l.was[0], z - l.was[1]];
        l.was = [x, z];
        let far = gone[0].hypot(gone[1]);
        if !carried || self.stance == 2 && l.down > 1.4 || far > 0.6 {
            (l.set, l.goes) = (false, 0.0);
            return;
        }
        let goes = far > 0.02;
        if !l.set {
            (l.set, l.swing, l.at) = (true, [0.0; 2], rest.map(world));
        }
        if goes {
            let way = gone[0].atan2(gone[1]);
            // Standing still he may set out to any side at once; on his way he comes round.
            l.way = if l.goes < 0.15 { way } else { l.way + turn_between(l.way, way) * 0.3 };
            let run = f32::from(u8::from(far / STEP_S > 3.2 && self.stance == 0));
            l.run = if l.goes < 0.15 { run } else { l.run + (run - l.run).clamp(-0.12, 0.12) };
        }
        l.goes = (l.goes + if goes { STEP_S } else { -STEP_S } / SETS_OUT_S).clamp(0.0, 1.0);
        let gait = Gait::of(l.down.min(1.0), l.run, turn_between(self.yaw, l.way));
        let (wx, wz) = l.way.sin_cos();
        if goes {
            let stands = gait.stands();
            if l.goes <= STEP_S / SETS_OUT_S + 1e-4 {
                // The foot that is farther behind goes first.
                let before = |k: usize| (l.at[k][0] - x) * wx + (l.at[k][1] - z) * wz;
                l.turn = if before(0) < before(1) { stands } else { stands + 0.5 };
                l.swing = [0.0; 2];
            }
            l.turn = (l.turn + far / gait.double).rem_euclid(1.0);
            let stood = l.at;
            for k in 0..2 {
                let t = (l.turn + 0.5 * k as f32).rem_euclid(1.0);
                if t < stands {
                    // It has come down, and stays.
                    l.swing[k] = 0.0;
                    continue;
                }
                if l.swing[k] == 0.0 {
                    l.from[k] = l.at[k];
                }
                // To where he will be when it comes down, and half of a stride before that.
                let ahead = gait.double * (1.0 - t) + gait.long * 0.5;
                let side = if k == 0 { -1.0 } else { 1.0 };
                let beside = world([side * gait.beside[0], side * gait.beside[1]]);
                let to = [beside[0] + wx * ahead, beside[1] + wz * ahead];
                let s = ((t - stands) / (1.0 - stands)).clamp(0.02, 1.0);
                let part = soft(0.0, 1.0, s);
                l.swing[k] = s;
                l.at[k] = [0, 1].map(|n| l.from[k][n] + (to[n] - l.from[k][n]) * part);
            }
            // The last step before it stands brings it all the way.
            for k in 0..2 {
                let t = (l.turn + 0.5 * k as f32).rem_euclid(1.0);
                let next = t + far / gait.double;
                if t >= stands && next >= 1.0 {
                    let side = if k == 0 { -1.0 } else { 1.0 };
                    let beside = world([side * gait.beside[0], side * gait.beside[1]]);
                    let ahead = gait.double * (1.0 - t) + gait.long * 0.5;
                    l.at[k] = [beside[0] + wx * ahead, beside[1] + wz * ahead];
                }
                // Where he turns to another side a foot comes down short of its place rather than leap to it.
                let by = (l.at[k][0] - stood[k][0]).hypot(l.at[k][1] - stood[k][1]);
                let most = 0.26 + 1.5 * far;
                if by > most {
                    l.at[k] = [0, 1].map(|n| stood[k][n] + (l.at[k][n] - stood[k][n]) * most / by);
                }
            }
            return;
        }
        // He stands: one foot after the other is set to where he would have it.
        let off = |l: &Legs, k: usize| { let to = world(rest[k]); (l.at[k][0] - to[0]).hypot(l.at[k][1] - to[1]) };
        for k in 0..2 {
            if l.swing[k] > 0.0 {
                let to = world(rest[k]);
                l.swing[k] = (l.swing[k] + 1.0 / SETS_ANEW).min(1.0);
                let part = soft(0.0, 1.0, l.swing[k]);
                l.at[k] = [0, 1].map(|n| l.from[k][n] + (to[n] - l.from[k][n]) * part);
                if l.swing[k] >= 1.0 {
                    l.swing[k] = 0.0;
                }
            }
        }
        if l.swing == [0.0; 2] {
            let k = usize::from(off(l, 1) > off(l, 0));
            if off(l, k) > STANDS_WRONG_M {
                (l.from[k], l.swing[k]) = (l.at[k], 1.0 / SETS_ANEW);
            }
        }
    }

    /// Where his feet are, as he sees them, how much each is lifted, and how it goes; if that is known.
    pub(super) fn feet(&self) -> Option<[[f32; 3]; 2]> {
        let l = &self.legs;
        if !l.set {
            return None;
        }
        let (sin, cos) = self.yaw.sin_cos();
        let gait = Gait::of(l.down.min(1.0), l.run, turn_between(self.yaw, l.way));
        let lift = 0.06 + (gait.lift - 0.06) * l.goes;
        Some([0, 1].map(|k| {
            let (dx, dz) = (l.at[k][0] - self.x, l.at[k][1] - self.z);
            [dx * cos - dz * sin, lift * (l.swing[k] * std::f32::consts::PI).sin().max(0.0), dx * sin + dz * cos]
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::figure::people::{bend, somebody};
    use super::super::{Battle, BattleConfig, StepInput};
    use super::*;

    const WAYS: [&str; 8] = ["w", "wd", "d", "sd", "s", "sa", "a", "wa"];

    fn gym() -> Battle {
        let mut b = Battle::new(3, BattleConfig { bots: 1, size_m: 800.0, ..BattleConfig::official_close() });
        b.sets_up(Vec::new());
        b.set_down(400.0, 400.0, 0.4);
        (b.fighters[0].armed, b.fighters[0].mag) = (true, 30);
        b.act_unseen(&[StepInput::wait(4)]).unwrap();
        b
    }

    fn keys(way: &str, shoulders: bool) -> StepInput {
        StepInput { keys: way.chars().map(|c| c.to_string()).collect(), buttons: if shoulders { vec!["1".into()] } else { vec![] }, ..Default::default() }
    }

    /// His ankles in the world as they are drawn: thigh and shin reach them or do not.
    fn ankles(b: &Battle) -> [[f32; 3]; 2] {
        let f = b.player();
        let p = super::super::figure::people::pose_of(b.seed, f, 0, b.doing(0), [0.0; 2]);
        let (sin, cos) = f.yaw.sin_cos();
        [0, 1].map(|k| {
            let side = if k == 0 { -1.0 } else { 1.0 };
            let hip = [0, 1, 2].map(|n| p.hips[n] + p.across[0][n] * side * 0.095);
            let mut foot = p.foot[k];
            bend(hip, &mut foot, 0.43, 0.42, p.knee_to[k]);
            [f.x + foot[0] * cos + foot[2] * sin, foot[1], f.z + foot[2] * cos - foot[0] * sin]
        })
    }

    #[test]
    fn the_foot_that_carries_him_stays_where_it_is_whichever_way_he_goes() {
        for (low, way, shoulders) in [false, true].into_iter().flat_map(|low| WAYS.into_iter().flat_map(move |w| [(low, w, true), (low, w, false)])) {
            let mut b = gym();
            if low {
                b.act_unseen(&[StepInput::hold(&["c"], 1)]).unwrap();
            }
            b.act_unseen(&[StepInput { repeat: super::super::Repeat(24), ..keys(way, shoulders) }]).unwrap();
            let name = format!("{} {way}, shouldered {shoulders}", if low { "crouched" } else { "standing" });
            // Over more than a double step: where each foot was when it came down.
            let (mut down, mut stands, mut up) = ([None::<[f32; 3]>; 2], 0, 0);
            for _ in 0..26 {
                b.act_unseen(&[keys(way, shoulders)]).unwrap();
                let now = ankles(&b);
                let l = &b.player().legs;
                for k in 0..2 {
                    if l.swing[k] > 0.0 {
                        down[k] = None;
                        continue;
                    }
                    stands += 1;
                    let was = *down[k].get_or_insert(now[k]);
                    let off = (0..3).map(|n| (now[k][n] - was[n]).powi(2)).sum::<f32>().sqrt();
                    assert!(off < 0.03, "{name}: foot {k} slides {off} m");
                }
                up += u32::from(l.swing[0] > 0.0 && l.swing[1] > 0.0);
                if low {
                    // One foot is drawn up to the other and does not go past it.
                    let f = b.player();
                    let (sin, cos) = f.yaw.sin_cos();
                    let right = |p: [f32; 3]| (p[0] - f.x) * cos - (p[2] - f.z) * sin;
                    assert!(right(now[1]) - right(now[0]) > 0.095, "{name}: the feet come within {} m", right(now[1]) - right(now[0]));
                }
            }
            assert!(stands > 12, "{name}: his feet carry him in {stands} of 52 steps");
            assert!(!low || up <= 6, "{name}: he is off the ground for {up} of 26 steps");
        }
    }

    #[test]
    fn he_ducks_lies_down_sets_out_and_stops_without_a_leap() {
        for shoulders in [true, false] {
            let mut b = gym();
            let joints = |b: &Battle| {
                let m = somebody(b.seed, b.player(), 0, b.doing(0), [0.0; 2], 0.0);
                m.all.iter().flat_map(|s| s.ends).map(|e| m.world(e.0)).collect::<Vec<_>>()
            };
            let mut before = joints(&b);
            let mut high = b.player().eye()[1];
            for (what, key, way, steps) in [("crouches", "c", "", 12), ("goes", "", "wd", 14), ("comes round", "", "a", 14), ("goes back", "", "s", 14), ("kneels", "", "", 14), ("rises", "c", "", 12), ("lies down", "z", "", 26), ("rises", "z", "", 26), ("runs", "", "w", 14), ("stands", "", "", 14)] {
                for k in 0..steps {
                    let mut input = keys(way, shoulders);
                    if k == 0 && !key.is_empty() {
                        input.keys.push(key.into());
                    }
                    let was = (b.player().x, b.player().z);
                    b.act_unseen(&[input]).unwrap();
                    let now = joints(&b);
                    let gone = (b.player().x - was.0).hypot(b.player().z - was.1);
                    // Apart from what all of him goes: a foot on its way goes faster than he does.
                    let most = before.iter().zip(&now).map(|(a, c)| (0..3).map(|n| (a[n] - c[n]).powi(2)).sum::<f32>().sqrt()).fold(0.0, f32::max);
                    assert!(now.len() == before.len() && most < 0.3 + 1.6 * gone, "{what}, step {k}: {most} m at once while he goes {gone}");
                    let eye = b.player().eye()[1];
                    assert!((eye - high).abs() < 0.17, "{what}: his eye leaps by {}", eye - high);
                    (before, high) = (now, eye);
                }
            }
        }
    }

    #[test]
    fn ducking_takes_a_quarter_of_a_second_and_a_round_meets_him_where_he_is_drawn() {
        let mut b = gym();
        let floor = b.player().y;
        let steps = |b: &mut Battle, key: &str, until: f32| {
            b.act_unseen(&[StepInput::hold(&[key], 1)]).unwrap();
            let mut n = 1;
            while (b.player().eye()[1] - floor - until).abs() > 0.01 {
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
                n += 1;
                assert!(n < 60);
            }
            n
        };
        assert!((6..=9).contains(&steps(&mut b, "c", EYE[1])));
        assert!((6..=9).contains(&steps(&mut b, "c", EYE[0])));
        assert!((18..=24).contains(&steps(&mut b, "z", EYE[2])));
        steps(&mut b, "z", EYE[0]);
        // Half way down a round over his head passes, and one lower meets it.
        b.act_unseen(&[StepInput::hold(&["c"], 1), StepInput::wait(3)]).unwrap();
        let me = b.player().clone();
        let tall = me.tall();
        assert!((1.3..1.7).contains(&tall), "{tall}");
        let shot = |up: f32| super::super::world::hits([me.x, me.y + up, me.z - 5.0], [0.0, 0.0, 1.0], &me);
        assert!(shot(tall + 0.02).is_none() && shot(tall - 0.05).is_some_and(|h| h.1));
        // By the other rules it is done at once.
        let mut old = Battle::new(3, BattleConfig { bots: 1, size_m: 800.0, official_screen: true, ..BattleConfig::official_like() });
        old.set_down(400.0, 400.0, 0.0);
        old.act_unseen(&[StepInput::hold(&["c"], 1)]).unwrap();
        assert!((old.player().eye()[1] - old.player().y - EYE[1]).abs() < 1e-4);
    }

    #[test]
    fn the_muzzle_keeps_still_while_he_goes_with_the_rifle_at_his_shoulder() {
        for (low, way) in [(false, "w"), (true, "w"), (true, "d"), (false, "a"), (true, "s")] {
            let mut b = gym();
            if low {
                b.act_unseen(&[StepInput::hold(&["c"], 1)]).unwrap();
            }
            b.act_unseen(&[StepInput { repeat: super::super::Repeat(24), ..keys(way, true) }]).unwrap();
            let grip = |b: &Battle| super::super::figure::people::pose_of(b.seed, b.player(), 0, b.doing(0), [0.0; 2]).gun.expect("a rifle").0;
            let first = grip(&b);
            for _ in 0..20 {
                b.act_unseen(&[keys(way, true)]).unwrap();
                let now = grip(&b);
                assert!((0..3).all(|k| (now[k] - first[k]).abs() < 0.01), "{way}: from {first:?} to {now:?}");
            }
        }
    }
}
