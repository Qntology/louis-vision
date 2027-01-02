//! The player as one of a squad (squad.rs): it knows its mates by the marks over their heads, tells them over the radio what it saw and heard, does not take
//! them for foes, does not fire through them, and does not search the house that one of them is in.
//!
//! The marks are what the screen of every such game shows of one's own side, whatever stands between; here the match hands them over instead of drawing them.
//! All else comes by the radio, and with the radio turned off nobody knows anything of what the others see, hear or mean to do.

use std::collections::VecDeque;

use super::super::armband::{self, Read};
use super::super::cover_sense::BEHIND;
use super::super::hearing::{middle_of, Noise};
use super::super::{FRAME_H, FRAME_W};
use super::super::squad::{Doing, Radio, Said, Squad, Word, P};
use super::*;

/// Steps between two words about oneself, and between two about places.
const ME_EVERY: u64 = 45;
/// Without marks: often enough that the others never forget where one is ([`super::super::squad`] forgets after six seconds, in rooms after one).
const SELDOM: u64 = 5 * STEPS_PER_S as u64;
const SELDOM_IN: u64 = 25;
const AREAS_EVERY: u64 = 90;
const SHOTS_EVERY: u64 = 15;
/// Two who run nearer together than this fall under one burst and one grenade.
const TOO_NEAR_M: f32 = 5.0;
/// Farther than this the eye makes nobody out, and a mark there explains no one in the picture.
const SEEN_M: f32 = 120.0;
/// A house so near to one of them, or to where he goes, is his.
const HIS_HOUSE_M: f32 = 12.0;
const HIS_HOUSE_COSTS: f32 = 25.0;
/// Farther than this from the nearest of them somebody with a gun comes back; and to one who fights he comes from so far, until he is so near.
///
/// The first radio said where everybody was going and what he heard, and all that came of it was that they kept out of each other's houses: they drew apart,
/// one after the other fell alone, and with the radio a man lived 63 s less than without (+- 26, sixteen islands, told players, 2027-01-01).
const APART_M: f32 = 45.0;
const HELPS_FROM_M: f32 = 140.0;
const BESIDE_HIM_M: f32 = 14.0;
const HE_FIGHTS_S: f32 = 5.0;

/// What it keeps of the others, and what it is about to say.
#[derive(Clone, Debug, Default)]
pub struct Together {
    pub squad: Squad,
    says: Vec<Word>,
    /// The count of its waits when it last went on.
    waits: u32,
    said: [u64; 3],
    /// Nobody has a mark over his head: one says where he is now and then, as people do, and when he is asked.
    seldom: bool,
    /// It has told them that it flies.
    flew: bool,
    /// Sights that were mates, sounds that were theirs, bursts held back for one who stood in the way, and shots that two ears placed together.
    /// How often it let another go ahead, and how often it went to the side of one.
    pub did: [u32; 6],
    /// The colour of its own side (armband.rs), and whom of this look it knows by his band: where he is, and of which side.
    wears: u8,
    bands: Vec<(Sight, u8)>,
    /// Sights that were mates by their bands, and foes by theirs though a mark was near.
    pub by_bands: [u32; 2],
}

/// Somebody looks on at every step: a drill that counts.
pub type Each<'a> = &'a mut dyn FnMut(&mut Battle, &mut [Survivor]);

impl Together {
    pub(super) fn says_it(&mut self, word: Word) {
        self.says.push(word);
    }
}

impl Survivor {
    pub fn joins(&mut self, me: usize) {
        self.others = Some(Box::new(Together { squad: Squad::of(me), ..Together::default() }));
    }

    /// Its own place in the numbers it reckons with: those of the island once the map has told them.
    pub(super) fn own_place(&self) -> P {
        self.on_the_island().unwrap_or_else(|| self.behind.stands_at())
    }

    /// Where the marks of the others are, from itself.
    pub fn sees_marks(&mut self, marks: &[(usize, P)], now: u64) {
        let me = self.own_place();
        if self.rooms.places {
            self.rooms.marks = marks.to_vec();
        }
        if let Some(o) = &mut self.others {
            // Without marks over their heads who is not to be seen is not down: he has gone round a corner.
            if !o.seldom {
                o.squad.marked_alone(|k| marks.iter().any(|m| m.0 == k), now);
            }
            marks.iter().for_each(|(k, at)| o.squad.marked(*k, [me[0] + at[0], me[1] + at[1]], now));
        }
    }

    /// Its last act has been reckoned with: now it stands elsewhere than when it saw the marks, by as much as that act carried it. Without this it had the others
    /// up to two metres beside where they stood, and fired into them (980535, rooms).
    pub(super) fn sees_marks_from_where_it_is(&mut self) {
        let marks = std::mem::take(&mut self.rooms.marks);
        if !marks.is_empty() {
            self.sees_marks(&marks, self.now);
        }
    }

    pub fn hears_words(&mut self, all: &[Said], now: u64) {
        for said in all {
            match said.word {
                Word::Who { at } => self.is_asked(at),
                Word::Mine { at } => self.is_answered(at),
                _ => {}
            }
        }
        let Some(o) = &mut self.others else { return };
        for said in all {
            if let Some(reports) = o.squad.takes(said) {
                self.areas.learns(said.by as u8 + 1, &reports, now);
            }
        }
        o.squad.forgets(now);
        let spots = std::mem::take(&mut o.squad.spots);
        if !spots.is_empty() {
            self.is_told_from_above(&spots);
        }
    }

    /// One of them has the box in his hands near by and sees nothing of what comes: the others stay and look to their sides till he has put it away.
    pub(super) fn guards_who_flies(&mut self, yaw: f32) -> Option<Vec<StepInput>> {
        const NEAR_HIM_M: f32 = 40.0;
        let me = self.own_place();
        let o = self.others.as_ref()?;
        o.squad.known(self.now).find(|(_, m)| m.flies && (m.at[0] - me[0]).hypot(m.at[1] - me[1]) < NEAR_HIM_M)?;
        let mut act = self.aim(self.watches_its_side(yaw)?, -self.pitch);
        act.push(StepInput::wait(10));
        self.meant = 0.0;
        Some(act)
    }

    pub fn has_said(&mut self) -> Vec<Word> {
        self.others.as_mut().map_or(Vec::new(), |o| std::mem::take(&mut o.says))
    }

    /// Whether somebody in this direction is one of them. Near by he fills more of the picture, and its own place and his are each known by a metre.
    fn is_a_mate(&self, from: P, way: f32, metres: Option<f32>, wide: f32) -> bool {
        let Some(o) = &self.others else { return false };
        o.squad.known(self.now).filter(|(_, m)| m.doing != Doing::Down).any(|(_, m)| {
            let (dx, dz) = (m.at[0] - from[0], m.at[1] - from[1]);
            let far = dx.hypot(dz).max(0.5);
            turn_between(way, dx.atan2(dz)).abs() < (1.2 / far).atan() + wide && metres.is_none_or(|heard| heard < far * 2.5 + 6.0 && far < heard * 2.5 + 6.0)
        })
    }

    /// Reads the bands of all whom it sees. `frame`: the picture as its eye has it, a pinhole of this focal length that looks where it aims. Who is told what
    /// is to be seen gets no picture, and is told of bands by the law in words.
    pub(super) fn reads_bands(&mut self, game: &Battle, frame: &GameFrame, look: &Look) {
        let wears = game.band_of(game.me);
        let (told, pitch, focal) = (self.told_all, self.pitch, self.focal);
        let Some(o) = self.others.as_mut().filter(|_| wears > 0) else { return };
        o.wears = wears;
        let seen = look.sights.iter().filter(|s| s.kind == SightKind::Person);
        o.bands = if told {
            let there: Vec<(Sight, usize)> = super::super::senses::people_shown(game).into_iter().map(|p| { let (right, up) = super::super::senses::turn_to(game, p.x, p.y); (Sight { kind: SightKind::Person, right, up }, p.who) }).collect();
            seen.filter_map(|s| there.iter().find(|t| t.0 == *s).filter(|t| game.tells_the_side(game.me, t.1)).map(|t| (*s, game.band_of(t.1)))).collect()
        } else {
            seen.filter_map(|s| {
                let at = (FRAME_W as f32 / 2.0 + focal * s.right.tan(), FRAME_H as f32 / 2.0 + focal * pitch.tan() - focal * (s.up + pitch).tan() / s.right.cos());
                let Read { side, .. } = armband::worn_by_somebody(frame, at, focal, game.config.streamed);
                side.map(|side| (*s, side))
            }).collect()
        };
    }

    /// The look without those of its own side.
    pub(super) fn leaves_mates_out(&mut self, signs: &Signs, look: &Look) -> Option<Look> {
        self.others.as_ref()?;
        let yaw = signs.heading? + self.peeked.unwrap_or(0.0);
        let mut out = look.clone();
        // From behind the shoulder everything is seen from where the camera is, and a mate three metres off stands elsewhere there. A wall at its back
        // pushes the camera up to the eye.
        let (eye, (sin, cos)) = (self.own_place(), yaw.sin_cos());
        let camera = [eye[0] - BEHIND[0] * sin + BEHIND[1] * cos, eye[1] - BEHIND[0] * cos - BEHIND[1] * sin];
        // Whoever surely wears its colour is a mate wherever the marks are, and whoever surely wears another is none, though he stands in front of one.
        let (wears, bands) = self.others.as_mut().map(|o| (o.wears, std::mem::take(&mut o.bands)))?;
        let side_of = |s: &Sight| bands.iter().find(|b| b.0 == *s).map(|b| b.1);
        let mut known: Vec<Sight> = out.sights.iter().filter(|s| side_of(s) == Some(wears)).copied().collect();
        out.sights.retain(|s| side_of(s) != Some(wears));
        let (by_bands, mut foes) = (known.len() as u32, 0);
        // One of them is one person: of all who are seen on his side the nearest to where he is. The others are foes, though they stand close beside him.
        // Side by side before a door nobody knows to a foot where the picture is taken from, and one took the other for a foe (980501, rooms).
        let close = if self.rooms.places { 0.4 } else { 0.0 };
        for (_, m) in self.others.as_ref()?.squad.known(self.now).filter(|(_, m)| m.doing != Doing::Down) {
            let beside = |from: P, right: f32| {
                let (dx, dz) = (m.at[0] - from[0], m.at[1] - from[1]);
                let far = dx.hypot(dz).max(0.5);
                let off = turn_between(yaw + right, dx.atan2(dz)).abs();
                (far < SEEN_M && off < (1.2 / far).atan() + 0.03 + if far < 4.0 { close } else { 0.0 }).then_some(off)
            };
            let beside_him = |s: &Sight| if s.kind != SightKind::Person { None } else { [Some(eye), self.third.then_some(camera)].into_iter().flatten().filter_map(|from| beside(from, s.right)).min_by(f32::total_cmp) };
            if let Some(i) = known.iter().position(|s| beside_him(s).is_some()) {
                known.swap_remove(i);
                continue;
            }
            foes += out.sights.iter().filter(|s| side_of(s).is_some() && beside_him(s).is_some()).count() as u32;
            let him = |s: &Sight| if side_of(s).is_some() { None } else { beside_him(s) };
            let nearest = |all: &[Sight]| all.iter().enumerate().filter_map(|(i, s)| him(s).map(|off| (i, off))).min_by(|a, b| a.1.total_cmp(&b.1));
            match (nearest(&out.sights), nearest(&out.maybe)) {
                (Some(a), b) if b.is_none_or(|b| a.1 <= b.1) => { out.sights.remove(a.0); }
                (_, Some(b)) => { out.maybe.remove(b.0); }
                _ => {}
            }
        }
        let fewer = (look.sights.len() - out.sights.len()) as u32;
        let o = self.others.as_mut()?;
        o.did[0] += fewer;
        (o.by_bands[0], o.by_bands[1]) = (o.by_bands[0] + by_bands, o.by_bands[1] + foes);
        Some(out)
    }

    /// Whether the ear has one of them: the way it holds for likeliest, and about as far.
    pub(super) fn is_a_mates_noise(&mut self, noise: &Noise, yaw: f32) -> bool {
        if self.others.is_none() {
            return false;
        }
        let best = noise.chances.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).map_or(0.0, |(i, _)| middle_of(i));
        let his = self.is_a_mate(self.own_place(), yaw + best, Some(noise.metres), 0.2);
        if let Some(o) = self.others.as_mut().filter(|_| his) {
            o.did[1] += 1;
        }
        his
    }

    /// Where a shot was that two of them heard from two places: metres from itself, and by what part that may be wrong.
    pub(super) fn both_heard(&mut self, me: P, way: f32, metres: f32) -> Option<(f32, f32)> {
        let now = self.now;
        let o = self.others.as_mut()?;
        let (p, wrong) = o.squad.both_hear(me, way, metres, now)?;
        let far = (p[0] - me[0]).hypot(p[1] - me[1]);
        let part = wrong / far.max(1.0);
        (part < 0.3).then(|| {
            o.did[3] += 1;
            (far, part)
        })
    }

    /// Metres that a house is worse because it is that of another, or because nobody else is near it.
    pub(super) fn is_his_house(&self, house: P) -> f32 {
        let Some(o) = &self.others else { return 0.0 };
        let near = |p: P| (p[0] - house[0]).hypot(p[1] - house[1]) < HIS_HOUSE_M;
        let his = o.squad.known(self.now).any(|(_, m)| near(m.at) || m.to.is_some_and(near));
        if his { HIS_HOUSE_COSTS } else { 0.0 }.max(o.squad.crowds(house, true, self.now))
    }

    /// With others near by nobody turns all the way round: every one looks to and fro on a side of his own.
    pub(super) fn watches_its_side(&self, yaw: f32) -> Option<f32> {
        let o = self.others.as_ref()?;
        let mates = o.squad.known(self.now).filter(|(_, m)| m.doing != Doing::Down).count();
        if mates == 0 {
            return None;
        }
        let side = PI / (mates + 1) as f32;
        let to = o.squad.watches(self.middle_way.unwrap_or(0.0), self.now) + if self.now / 60 % 2 == 0 { side * 0.5 } else { -side * 0.5 };
        Some(turn_between(yaw, to))
    }

    /// One goes and another covers him (squad.rs): the next cover, if somebody of its side watches the same foe and nobody else goes. On trial by the word
    /// `goes-by-turns`.
    pub(super) fn goes_while_another_covers(&mut self) -> Option<(super::behind::Place, f32)> {
        if !on_trial("goes-by-turns") {
            return None;
        }
        let (now, me, at) = (self.now, self.own_place(), self.behind.stands_at());
        let (foe, _) = self.thinks_him_at().filter(|f| f.1 < 8.0)?;
        let o = self.others.as_ref()?;
        // Its own reckoning begins elsewhere than that of the island.
        let on_the_map = |p: P| [p[0] - at[0] + me[0], p[1] - at[1] + me[1]];
        if !o.squad.may_go(me, on_the_map(foe), now) {
            return None;
        }
        let covers = o.squad.known(now).filter(|(_, m)| m.doing == Doing::Covers).map(|(_, m)| [m.at[0] - me[0] + at[0], m.at[1] - me[1] + at[1]]);
        let other = covers.min_by(|a, b| { let d = |p: &P| (p[0] - at[0]).hypot(p[1] - at[1]); d(a).total_cmp(&d(b)) })?;
        self.place_ahead(foe, other)
    }

    /// Metres that a spot of its own reckoning is worse for who is there already.
    pub(super) fn crowds_there(&self, spot: P) -> f32 {
        let Some(o) = &self.others else { return 0.0 };
        let (me, at) = (self.own_place(), self.behind.stands_at());
        let spot = [spot[0] - at[0] + me[0], spot[1] - at[1] + me[1]];
        o.squad.known(self.now).map(|(_, m)| m.to.filter(|_| m.doing == Doing::Goes).unwrap_or(m.at)).map(|p| (4.0 - (p[0] - spot[0]).hypot(p[1] - spot[1])).max(0.0) * 3.0).sum()
    }

    /// The way to one of them who fights, as he says himself, or to the nearest when it has got too far from all.
    pub(super) fn wants_to_his_side(&mut self) -> Option<f32> {
        let (me, now) = (self.own_place(), self.now);
        let o = self.others.as_mut()?;
        let off = |m: &super::super::squad::Mate| [m.at[0] - me[0], m.at[1] - me[1]];
        let far = |m: &super::super::squad::Mate| off(m)[0].hypot(off(m)[1]);
        let fights = |m: &super::super::squad::Mate| m.told > 0 && now.saturating_sub(m.told) as f32 / (STEPS_PER_S as f32) < HE_FIGHTS_S && (m.doing == Doing::Covers || m.health < 60.0);
        let all: Vec<_> = o.squad.known(now).map(|(_, m)| m).filter(|m| m.doing != Doing::Down).collect();
        let nearest = |all: &mut dyn Iterator<Item = &super::super::squad::Mate>| all.copied().min_by(|a, b| far(a).total_cmp(&far(b)));
        let to = nearest(&mut all.iter().filter(|m| fights(m) && (BESIDE_HIM_M..HELPS_FROM_M).contains(&far(m)))).or_else(|| nearest(&mut all.iter()).filter(|m| far(m) > APART_M))?;
        o.did[5] += 1;
        Some(off(&to)[0].atan2(off(&to)[1]))
    }

    /// A burst that would go through one of them is not fired: a step aside instead, away from him.
    pub(super) fn holds_for_a_mate(&mut self, signs: &Signs, act: &mut Vec<StepInput>) {
        let (Some(yaw), Some(at)) = (signs.heading, act.iter().position(|s| s.presses("0"))) else { return };
        if self.rooms.places && act.iter().any(|s| s.has("5")) {
            // It throws: one stood before a door for five seconds and never let go, for a mate who was in no line of his (980506, rooms).
            return;
        }
        let way = yaw + heads(&act[..at]).last().copied().unwrap_or(0.0);
        let (me, now, far) = (self.own_place(), self.now, self.heard_at(way).unwrap_or(40.0));
        if std::env::var_os("SAY").is_some() {
            if let Some(o) = &self.others {
                let all: Vec<_> = o.squad.known(now).map(|(k, m)| { let v = [m.at[0] - me[0], m.at[1] - me[1]]; format!("{k} {:.1} m {:.0} deg", v[0].hypot(v[1]), turn_between(way, v[0].atan2(v[1])).to_degrees()) }).collect();
                eprintln!("[BATTLE AIMS] t{now} by {} mates {all:?} may {}", o.squad.me, o.squad.may_fire(me, way, far, now));
            }
        }
        let strict = self.rooms.on && !self.rooms.is_busy() && { self.minds_who_goes(); !self.line_is_clear(self.behind.stands_at(), way, 10.0) };
        if self.rooms.on && !strict {
            self.fires_short_near_the_others(act, way);
        }
        let Some(o) = self.others.as_mut().filter(|o| strict || !o.squad.may_fire(me, way, far, now)) else { return };
        o.did[2] += 1;
        let nearest = o.squad.known(now).map(|(_, m)| turn_between(way, (m.at[0] - me[0]).atan2(m.at[1] - me[1]))).min_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap_or(0.0);
        if self.rooms.places {
            // The turn that is not made does not count. It did, and from then on it looked over everybody's head (980501, rooms).
            self.pitch += act[..at].iter().map(|s| s.dy * s.repeat.0 as i32).sum::<i32>() as f32 * RAD_PER_COUNT;
        }
        let aside = if nearest > 0.0 { "a" } else { "d" };
        *act = match if self.rooms.on { self.free_side(yaw, aside) } else { Some(aside) } {
            Some(key) => vec![StepInput::hold(&[key], 10)],
            None => vec![StepInput::wait(5)],
        };
        self.meant = 0.0;
    }

    /// Two who want the same thing run in one another's steps. The one with the higher number lets the other get ahead, as long as nobody is about.
    pub(super) fn keeps_apart(&mut self, signs: &Signs, look: &Look, act: &mut Vec<StepInput>) {
        let calm = !signs.map_open && !signs.hurt && signs.aloft.is_none() && signs.speed.is_none() && !self.hurry && !self.indoors && foe_free(look) && self.risk != Risk::Fight;
        if !calm || !act.iter().any(|s| s.has("w") && s.repeat.0 >= 8) {
            return;
        }
        let (me, now) = (self.own_place(), self.now);
        let Some(o) = &mut self.others else { return };
        let mine = o.squad.me;
        // Who stands still is not waited for.
        if o.squad.known(now).any(|(k, m)| k < mine && m.doing != Doing::Down && (m.at[0] - me[0]).hypot(m.at[1] - me[1]) < TOO_NEAR_M) && o.did[4] < o.waits + 6 {
            o.did[4] += 1;
            act.insert(0, StepInput::wait(8));
        } else {
            o.waits = o.did[4];
        }
    }

    /// After every decision: himself, his chart and what he heard, each now and then.
    pub(super) fn tells_the_others(&mut self, signs: &Signs, act: &[StepInput]) {
        let Some(me) = self.on_the_island().filter(|_| self.others.is_some()) else { return };
        let now = self.now;
        let shot = self.sounds.belief(NoiseKind::Shot, now).filter(|b| b.age < 0.5 && b.sure > 0.5);
        let doing = if act.iter().any(|s| s.has("r")) || self.loads { Doing::Busy } else if act.iter().any(|s| s.presses("0")) || self.risk == Risk::Fight && !act.iter().any(|s| s.has("w")) { Doing::Covers } else if act.iter().any(|s| s.has("w")) { Doing::Goes } else { Doing::Holds };
        let cell = self.cell_m();
        let to = self.wants_house.map(|h| [h.0 * cell, h.1 * cell]);
        let (flies, cover, seen) = if self.above.is_some() { (self.holds_the_box(), self.nearest_cover_m(), self.says_from_above()) } else { (false, 40.0, Vec::new()) };
        let has = self.above.is_some();
        let Some(o) = &mut self.others else { return };
        if has && (now >= o.said[0] + ME_EVERY || !seen.is_empty() || flies != o.flew) {
            o.flew = flies;
            o.says.push(Word::Above { flies, cover, seen });
        }
        if now >= o.said[0] + if !o.seldom { ME_EVERY } else if self.indoors { SELDOM_IN } else { SELDOM } {
            o.said[0] = now;
            o.says.push(Word::Me { at: me, doing, to, health: signs.health, rounds: signs.mag.unwrap_or(0) });
        }
        if now >= o.said[1] + AREAS_EVERY {
            let reports = self.areas.reports(o.said[1]);
            o.said[1] = now;
            if !reports.is_empty() {
                o.says.push(Word::Areas(reports));
            }
        }
        if let Some(b) = shot.filter(|_| now >= o.said[2] + SHOTS_EVERY) {
            o.said[2] = now;
            o.says.push(Word::Hears { from: me, way: b.at, metres: b.metres });
        }
    }
}

/// One of them between two looks: what he still has to do of his last act, and what he has heard since.
struct Hand {
    left: VecDeque<StepInput>,
    known: usize,
    audio: Vec<i16>,
    before: P,
}

/// Without marks one knows his own by his eyes: those whom no wall hides, and who stands right beside him. Everybody else he has to ask (asks.rs).
fn sees_him(game: &Battle, who: usize, mate: usize) -> bool {
    const BESIDE_M: f32 = 3.0;
    let (a, b) = (&game.fighters[who], &game.fighters[mate]);
    let far = (a.x - b.x).hypot(a.z - b.z);
    far < BESIDE_M && (a.y - b.y).abs() < 2.0 || far < SEEN_M && !game.blocked(a.eye(), b.chest())
}

/// Several players on one side through one match, each deciding when his own act is done. `radio`: turned off they know each other's marks and nothing else.
pub fn play_together(game: &mut Battle, players: &mut [Survivor], senses: &mut dyn Senses, radio: &mut Radio, until: u64, told: Told, trace: bool) -> Result<u32, String> {
    play_together_and(game, players, senses, radio, until, told, trace, &mut |_, _| {})
}

#[allow(clippy::too_many_arguments)]
pub fn play_together_and(game: &mut Battle, players: &mut [Survivor], senses: &mut dyn Senses, radio: &mut Radio, until: u64, told: Told, trace: bool, each: Each) -> Result<u32, String> {
    let n = players.len();
    assert_eq!(n, game.players());
    senses.painted(game.config.drawn());
    for (k, player) in players.iter_mut().enumerate() {
        player.told_all = told.people && told.things && told.ways;
        if n > 1 && player.others.is_none() {
            player.joins(k);
        }
    }
    let mut hands: Vec<Hand> = (0..n).map(|_| Hand { left: VecDeque::new(), known: 0, audio: Vec::new(), before: [0.0; 2] }).collect();
    let mut acts = 0;
    while !game.over() && game.step < until {
        for k in 0..n {
            if !game.fighters[k].alive || !hands[k].left.is_empty() {
                continue;
            }
            game.sits(k);
            let (player, hand) = (&mut players[k], &mut hands[k]);
            if game.step > 0 {
                player.has_done(game, hand.before, trace);
            }
            let me = [game.fighters[k].x, game.fighters[k].z];
            let marks: Vec<(usize, P)> = (0..n).filter(|j| *j != k && game.fighters[*j].alive && (!game.config.unmarked || sees_him(game, k, *j))).map(|j| (j, [game.fighters[j].x - me[0], game.fighters[j].z - me[1]])).collect();
            if let Some(o) = &mut player.others {
                o.seldom = game.config.unmarked;
            }
            player.sees_marks(&marks, game.step);
            player.hears_words(&radio.hears(k, game.step), game.step);
            game.signs_only = player.told_all && !player.looks_for_openings() && !player.behind.needs_picture;
            let (frame, audio, now) = (game.frame(), std::mem::take(&mut hand.audio), game.mixer.heard.len());
            let act = player.meets(game, senses, &frame, &audio, hand.known, told, trace)?;
            player.has_said().into_iter().for_each(|w| radio.says(k, n, w, game.step));
            (hand.known, hand.before) = (now, me);
            hand.left = act.iter().flat_map(|s| std::iter::repeat_n(StepInput { repeat: Repeat(1), ..s.clone() }, s.repeat.0 as usize)).collect();
            acts += 1;
        }
        game.sits(0);
        let inputs: Vec<StepInput> = hands.iter_mut().map(|h| h.left.pop_front().unwrap_or_else(|| StepInput::wait(1))).collect();
        let mut heard: Vec<Vec<i16>> = hands.iter_mut().map(|h| std::mem::take(&mut h.audio)).collect();
        game.step_together(&inputs, &mut heard)?;
        hands.iter_mut().zip(heard).for_each(|(h, audio)| h.audio = audio);
        each(game, players);
    }
    game.signs_only = false;
    players.iter_mut().for_each(|p| p.told_all = false);
    Ok(acts)
}

#[cfg(test)]
mod tests {
    use super::super::super::senses::Numb;
    use super::super::super::{BattleConfig, Level};
    use super::*;

    const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };

    fn island(seed: u64) -> Battle {
        Battle::new(seed, BattleConfig { bots_play: Level::High, ..BattleConfig::official_close() })
    }

    #[test]
    fn it_comes_to_him_who_fights_and_to_him_who_is_far() {
        let way = |metres: f32, doing: Doing, says: bool| {
            let mut p = Survivor::of(&BattleConfig::official_close());
            p.now = 600;
            p.joins(0);
            let at = [metres, 0.0];
            if says {
                p.others.as_mut().unwrap().squad.takes(&Said { by: 1, when: 590, word: Word::Me { at, doing, to: None, health: 100.0, rounds: 20 } });
            }
            p.sees_marks(&[(1, at)], 600);
            p.wants_to_his_side()
        };
        assert!(way(30.0, Doing::Covers, true).is_some_and(|w| (w - PI / 2.0).abs() < 0.01), "he fights thirty metres off");
        assert!(way(30.0, Doing::Goes, true).is_none() && way(30.0, Doing::Covers, false).is_none(), "nothing calls it, or nobody has said so");
        assert!(way(8.0, Doing::Covers, true).is_none(), "it is there");
        assert!(way(70.0, Doing::Holds, false).is_some(), "too far from all");
    }

    #[test]
    fn one_goes_to_the_next_cover_only_while_another_watches_him() {
        use super::super::behind::Place;
        let ready = |doing: Doing| {
            let mut p = Survivor::of(&BattleConfig::official_close());
            p.now = 600;
            p.joins(0);
            // He is forty metres ahead; a rock lies fourteen metres on and to the left, and the other one stands to the right.
            p.sounds.add(&Noise::known(NoiseKind::Shot, 0.0, 40.0), 0.0, 599);
            p.behind.knows(Place::told([-8.0, 12.0], 1.2, None, 1.9));
            let o = p.others.as_mut().unwrap();
            o.squad.takes(&Said { by: 1, when: 590, word: Word::Me { at: [6.0, 0.0], doing, to: None, health: 100.0, rounds: 25 } });
            p
        };
        let p = ready(Doing::Covers);
        let found = p.place_ahead([0.0, 40.0], [6.0, 0.0]);
        assert!(found.is_some_and(|(place, way)| place.middle == [-8.0, 12.0] && way > 0.0), "{found:?}");
        // Straight behind the other one it gains nothing by it.
        assert!(p.place_ahead([0.0, 14.0], [6.0, 0.0]).is_none(), "too near to him");
        let may = |doing| ready(doing).others.unwrap().squad.may_go([0.0; 2], [0.0, 40.0], 600);
        assert!(may(Doing::Covers) && !may(Doing::Goes) && !may(Doing::Busy) && !may(Doing::Holds));
    }

    #[test]
    fn alone_it_plays_as_it_always_did() {
        let (mut a, mut b) = (island(977_104), island(977_104));
        let (mut one, mut other) = (Survivor::of(&a.config), [Survivor::of(&b.config)]);
        play_on(&mut a, &mut one, &mut Numb, 1500, ALL, false).unwrap();
        // Up to the end of its last act the first goes on.
        play_together(&mut b, &mut other, &mut Numb, &mut Radio::new(1, true), a.step, ALL, false).unwrap();
        assert_eq!((a.step, a.player().x, a.player().z, a.player().yaw, a.player().health), (b.step, b.player().x, b.player().z, b.player().yaw, b.player().health));
    }

    #[test]
    fn two_land_near_each_other_talk_and_do_not_take_each_other_for_foes() {
        let mut b = island(977_104);
        b.seats_for(2);
        let mut both = [Survivor::of(&b.config), Survivor::of(&b.config)];
        let mut radio = Radio::new(1, true);
        play_together(&mut b, &mut both, &mut Numb, &mut radio, 3600, ALL, false).unwrap();
        let apart = (b.fighters[0].x - b.fighters[1].x).hypot(b.fighters[0].z - b.fighters[1].z);
        assert!(apart < 250.0 && radio.said > 20, "{apart} m apart, {} words", radio.said);
        assert!(both.iter().any(|p| p.others.as_ref().unwrap().did[0] > 0), "they never saw each other");
        for k in 0..2 {
            b.sits(k);
            // Past one who stands beside him a round may go; into him it may not, nor from afar close by him.
            let bad: Vec<_> = b.truth().under_fire.into_iter().filter(|u| u.who < 2 && (u.what == "hit" || u.far > 6.0)).collect();
            assert!(bad.is_empty(), "one fired at the other: {bad:?}");
        }
    }
}
