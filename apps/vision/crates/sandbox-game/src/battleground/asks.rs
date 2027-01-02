//! Who is there? Without marks over the heads of one's own nobody knows whose steps those are behind the wall. Who could be a mate is asked: first over the radio, which only
//! his own side hears and which says where he is; and when nothing comes back with the voice, which comes from where he stands, and which a foe hears as well. Whoever answers
//! from there is let be. Whoever does not within a moment is a foe, and is fired at where he was heard. (The user's wish, 2027-01-02.)
//!
//! Where no mate can be, by what each last said of himself and how fast one runs, nobody is asked. Hitting one's own costs standing ([`Standing`]): it is counted and the
//! player's match is judged by it, and nothing else comes of it.

use super::super::hearing::NoiseKind;
use super::super::sound::{Heard, SoundKind};
use super::super::squad::{Doing, Word, P};
use super::*;

/// By these keys one calls "who is there", and answers.
pub const CALLS: &str = "n";
pub const ANSWERS: &str = "j";
/// Who is heard nearer than this matters, and only so long after his last sound.
const NEAR_M: f32 = 28.0;
const JUST_S: f32 = 1.2;
const SURE: f32 = 0.55;
/// Steps after which the voice follows the radio, and after which silence is an answer: near by and in rooms, and farther off.
const THEN_ALOUD: u64 = 42;
const WAITS: [u64; 2] = [84, 114];
/// Who has answered is let be for so long, as long as the sounds come from about there; and who has not is taken for a foe for so long.
const BELIEVED: u64 = 6 * STEPS_PER_S as u64;
/// A mate runs so fast, and is known to so many metres.
const RUNS: f32 = 6.0;
const ABOUT_M: f32 = 8.0;
const ABOUT: f32 = 0.4;

#[derive(Clone, Copy, Debug)]
struct Open {
    way: f32,
    metres: f32,
    since: u64,
    aloud: bool,
    /// When it was last about this question: one that was left lying is begun anew.
    seen: u64,
}

#[derive(Clone, Debug, Default)]
pub struct Asks {
    open: Option<Open>,
    friends: Vec<(f32, f32, u64)>,
    foe: Option<(f32, f32, u64)>,
    /// Ways that silence has already spoken for: nobody there is asked again for a while.
    judged: Vec<(f32, u64)>,
    /// Somebody called then, and it is his turn.
    answers: Option<u64>,
    /// Asked over the radio, called aloud, mates that answered, silences that were taken for foes, bursts at them, answers given.
    pub did: [u32; 6],
}

fn place(from: P, way: f32, metres: f32) -> P {
    [from[0] + way.sin() * metres, from[1] + way.cos() * metres]
}

impl Survivor {
    /// Whether one of them can be there, by what he said last and how long ago.
    fn could_be_a_mate(&self, at: P, metres: f32) -> bool {
        let Some(o) = &self.others else { return false };
        o.squad.mates.iter().enumerate().filter(|(k, _)| *k != o.squad.me).filter_map(|(_, m)| *m).filter(|m| m.doing != Doing::Down).any(|m| {
            let since = self.now.saturating_sub(m.when) as f32 / STEPS_PER_S as f32;
            (m.at[0] - at[0]).hypot(m.at[1] - at[1]) < ABOUT_M + metres * 0.5 + since * RUNS
        })
    }

    /// Somebody asks over the radio who is at a place. If it is he, he says so.
    pub(super) fn is_asked(&mut self, at: P) {
        let me = self.own_place();
        if (me[0] - at[0]).hypot(me[1] - at[1]) < ABOUT_M * 1.6 {
            self.asks.did[5] += 1;
            if let Some(o) = &mut self.others {
                o.says_it(Word::Mine { at: me });
            }
        }
    }

    /// One of them says where he is because he was asked.
    pub(super) fn is_answered(&mut self, at: P) {
        let me = self.own_place();
        let Some(o) = self.asks.open else { return };
        let (dx, dz) = (at[0] - me[0], at[1] - me[1]);
        let far = dx.hypot(dz);
        if turn_between(o.way, dx.atan2(dz)).abs() < ABOUT + (2.0 / far.max(2.0)).atan() && (far - o.metres).abs() < ABOUT_M.max(o.metres * 0.6) {
            self.is_a_friend(o);
        }
    }

    fn is_a_friend(&mut self, o: Open) {
        self.asks.did[2] += 1;
        self.asks.friends.push((o.way, o.metres, self.now + BELIEVED));
        self.asks.open = None;
        for kind in [NoiseKind::Steps, NoiseKind::Reload] {
            self.sounds.forget_at(kind, o.way);
        }
    }

    /// Voices that came to its ears since it last decided.
    pub(super) fn hears_voices(&mut self, all: &[Heard]) {
        for h in all.iter().filter(|h| !h.own) {
            let way = h.world;
            match h.kind {
                SoundKind::Answer => if let Some(o) = self.asks.open.filter(|o| turn_between(o.way, way).abs() < ABOUT) { self.is_a_friend(o) },
                // Who calls may be a foe: only where one of them can be it is answered.
                SoundKind::Call if h.distance_m < NEAR_M && self.could_be_a_mate(place(self.own_place(), way, h.distance_m), h.distance_m) => self.asks.answers = Some(self.now),
                _ => {}
            }
        }
    }

    /// A sound from where a mate has just answered is his.
    pub(super) fn has_answered_from(&self, way: f32) -> bool {
        self.asks.friends.iter().any(|f| f.2 > self.now && turn_between(f.0, way).abs() < ABOUT)
    }

    /// What it does about somebody near whom it hears and does not see. None: nothing.
    pub(super) fn asks_who_is_there(&mut self, signs: &Signs, look: &Look, yaw: f32) -> Option<Vec<StepInput>> {
        // Who cannot hear an answer takes no silence for one.
        if !self.asks_first || !self.hears_answers || self.others.is_none() {
            return None;
        }
        let now = self.now;
        self.asks.friends.retain(|f| f.2 > now);
        self.asks.judged.retain(|f| f.1 > now);
        // An answer to a call of long ago would only give it away.
        if self.asks.answers.take().is_some_and(|t| now <= t + WAITS[0] - THEN_ALOUD) {
            self.asks.did[5] += 1;
            return Some(vec![StepInput::hold(&[ANSWERS], 1), StepInput::wait(3)]);
        }
        if !foe_free(look) || signs.hurt || self.hurry || signs.mag.is_none_or(|m| m == 0) {
            self.asks.open = None;
            return None;
        }
        if let Some((way, metres, until)) = self.asks.foe {
            if now >= until || self.has_answered_from(way) {
                self.asks.foe = None;
            } else if metres < NEAR_M {
                // Two short bursts at where he was heard, and then it goes on as with every foe it knows of.
                self.asks.foe = (until > now + 30).then_some((way, metres, now + 30));
                self.asks.did[4] += 1;
                let mut act = self.aim(turn_between(yaw, way), -self.pitch - (0.35 / metres.max(2.0)).atan());
                act.push(StepInput { buttons: vec!["0".into()], repeat: Repeat(8), ..StepInput::default() });
                act.push(StepInput::wait(4));
                self.meant = 0.0;
                return Some(act);
            }
        }
        let heard = [NoiseKind::Steps, NoiseKind::Reload].into_iter().filter_map(|k| self.sounds.belief(k, now)).filter(|b| b.age < JUST_S && b.sure > SURE && b.metres < NEAR_M).min_by(|a, b| a.metres.total_cmp(&b.metres));
        let me = self.own_place();
        if self.asks.open.is_some_and(|o| now > o.seen + 30) {
            self.asks.open = None;
        }
        let Some(o) = self.asks.open else {
            let b = heard.filter(|b| !self.has_answered_from(b.at) && !self.asks.judged.iter().any(|j| turn_between(j.0, b.at).abs() < ABOUT) && self.could_be_a_mate(place(me, b.at, b.metres), b.metres))?;
            self.asks.open = Some(Open { way: b.at, metres: b.metres, since: now, aloud: false, seen: now });
            self.asks.did[0] += 1;
            self.others.as_mut()?.says_it(Word::Who { at: place(me, b.at, b.metres) });
            let mut act = self.aim(turn_between(yaw, b.at), -self.pitch);
            act.push(StepInput::wait(4));
            self.meant = 0.0;
            return Some(act);
        };
        // He goes on walking while it waits.
        let o = heard.filter(|b| turn_between(b.at, o.way).abs() < 0.8).map_or(o, |b| Open { way: b.at, metres: b.metres, ..o });
        self.asks.open = Some(Open { seen: now, ..o });
        let mut act = self.aim(turn_between(yaw, o.way), -self.pitch);
        self.meant = 0.0;
        if now >= o.since + WAITS[usize::from(o.metres > 12.0 && !self.indoors)] {
            (self.asks.open, self.asks.foe) = (None, Some((o.way, o.metres, now + 75)));
            self.asks.judged.push((o.way, now + BELIEVED));
            self.asks.did[3] += 1;
        } else if now >= o.since + THEN_ALOUD && !o.aloud {
            self.asks.open = Some(Open { aloud: true, seen: now, ..o });
            self.asks.did[1] += 1;
            act.push(StepInput::hold(&[CALLS], 1));
        }
        act.push(StepInput::wait(6));
        Some(act)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::squad::Radio;
    use super::super::super::world::{Block, Solid};
    use super::super::super::senses::Numb;
    use super::super::super::{BattleConfig, Level};
    use super::super::with_others::play_together_and;
    use super::*;

    /// Somebody runs to and fro behind a wall twelve metres off: one of them, or a foe. Who is asked is the first of two; the other plays too if it is he.
    /// What the first did, whether he fired, and the standing he has after it.
    fn behind_the_wall(mate: bool, asks: bool, seed: u64) -> ([u32; 6], u32, f32) {
        let mut b = Battle::new(seed, BattleConfig { size_m: 400.0, bots: 2, bots_play: Level::Low, unmarked: true, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green, b.air, b.descent, b.third) = (true, true, None, None, Default::default(), false);
        b.clear_field();
        b.seats_for(2);
        b.stand(0, (200.0, 100.0), 0);
        let (there, away) = (if mate { 1 } else { 2 }, if mate { 2 } else { 1 });
        b.stand(there, (200.0, 112.0), 0);
        b.stand(away, (20.0, 380.0), 0);
        let y = b.fighters[0].y;
        b.adds_block(Block { lo: [185.0, 108.0], hi: [215.0, 108.3], y: [y - 1.0, y + 3.5], solid: Solid::Wall });
        for k in 0..3 {
            let f = &mut b.fighters[k];
            (f.armed, f.mag, f.spare, f.yaw) = (true, 30, 90, 0.0);
        }
        b.fighters[there].stays_put();
        let mut both = vec![Survivor::of(&b.config), Survivor::of(&b.config)];
        for (k, p) in both.iter_mut().enumerate() {
            p.joins(k);
            p.asks_first = asks;
        }
        // Each said where he was a while ago.
        let was = b.step;
        for (k, p) in both.iter_mut().enumerate() {
            let other = 1 - k;
            let at = if other == 0 { [200.0, 100.0] } else if mate { [190.0, 125.0] } else { [205.0, 130.0] };
            p.others.as_mut().unwrap().squad.takes(&super::super::super::squad::Said { by: other, when: was, word: Word::Me { at, doing: Doing::Goes, to: None, health: 100.0, rounds: 30 } });
        }
        let (mut radio, end) = (Radio::new(seed, true), was + 240);
        let told = Told { people: true, things: true, ways: true, sounds: true };
        play_together_and(&mut b, &mut both, &mut Numb, &mut radio, end, told, false, &mut |b, all| {
            if b.step % 20 == 0 && std::env::var_os("SAY").is_some() {
                let p = &all[0];
                println!("[t{}] belief {:?} did {:?} mate {:?} at {:.1?} yaw {:.2} says {}", b.step, p.sounds.belief(NoiseKind::Steps, p.now), p.asks.did, p.others.as_ref().unwrap().squad.mates[1].map(|m| (m.at, m.when)), [b.fighters[0].x, b.fighters[0].z], b.fighters[0].yaw, p.says());
            }
            let f = &mut b.fighters[there];
            if f.alive {
                f.x = 200.0 + (b.step as f32 * 0.03).sin() * 1.5;
                if b.step % 12 == 0 {
                    let at = [b.fighters[there].x, b.fighters[there].y + 0.05, b.fighters[there].z];
                    b.sound(SoundKind::Run, there, at);
                }
            }
        }).unwrap();
        (both[0].asks.did, 30 + 90 - b.fighters[0].mag - b.fighters[0].spare, b.fighters[0].standing.score())
    }

    #[test]
    fn a_mate_answers_and_is_let_be_and_silence_is_fired_at() {
        let mut fired = [0; 2];
        for seed in 1..2 {
            let (did, rounds, standing) = behind_the_wall(true, true, seed);
            assert!(did[0] >= 1 && did[2] >= 1 && did[3] == 0 && rounds == 0 && standing == 100.0, "a mate: {did:?}, fired {rounds}, {standing}");
            let (did, rounds, _) = behind_the_wall(false, true, seed);
            assert!(did[0] >= 1 && did[1] >= 1 && did[2] == 0 && did[3] >= 1, "a foe: {did:?}");
            fired[0] += u32::from(rounds > 0);
            let (did, rounds, _) = behind_the_wall(false, false, seed);
            assert_eq!(did, [0; 6]);
            fired[1] += u32::from(rounds > 0);
        }
        assert!(fired[0] == 1, "{fired:?}");
    }

    #[test]
    fn who_strikes_his_own_loses_standing() {
        let mut b = Battle::new(3, BattleConfig { size_m: 400.0, bots: 2, ..BattleConfig::field() });
        b.seats_for(2);
        b.hurt(2, 0, 10.0);
        assert_eq!(b.fighters[0].standing.score(), 100.0);
        b.hurt(1, 0, 10.0);
        let once = b.fighters[0].standing.score();
        b.hurt(1, 0, 500.0);
        let fell = b.fighters[0].standing.score();
        assert!(once < 100.0 && fell < once - 20.0 && b.fighters[1].standing.score() == 100.0, "{once} {fell}");
    }
}
