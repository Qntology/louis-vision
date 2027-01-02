//! What a squad says to each other and what its members keep to: short words over the radio, nobody in the line of fire, not two under one grenade,
//! one covers while the other goes. (The user's wish, 2026-12-31: up to four who share what they know.)
//!
//! Everybody says only what he himself saw or heard, never what the island knows. A word takes its time and may be lost, and it may be wrong as his eye is.
//! What one is told goes into his chart of places ([`Areas::learns`]) with the name of who said it. Two who hear the same shot from two places know
//! together what neither knows: how far off it was ([`where_two_lines_meet`]).

use sandbox_world::rng::Rng;

use super::areas::Report;
use super::world::turn_between;

pub type P = [f32; 2];
/// So many at most.
pub const MOST: usize = 4;
/// Steps from the mouth to the ear, and how many of a hundred words are lost.
pub const TAKES: u64 = 15;
const LOST: u32 = 4;
/// Under the sky nobody stands nearer to another than one grenade reaches with force; in a room there is less room. And farther than this he helps nobody.
const APART: (f32, f32) = (7.0, 2.0);
const TOGETHER: f32 = 45.0;
/// Half as wide as a man and what a round strays, for every metre.
const BODY: f32 = 0.5;
const STRAYS: f32 = 0.02;
const BESIDE: f32 = 2.5;
/// He who is near may step aside while a burst lasts, and so far that brings him.
const A_STEP: f32 = 0.85;
const STRETCHED: f32 = 1.9;
/// A round that has missed is dangerous so much farther on.
const GOES_ON: f32 = 110.0;
/// What was said of oneself so many seconds ago is not known any more.
const OLD_S: f32 = 6.0;

/// What somebody does just now, as he says it himself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Doing {
    Holds,
    /// He watches and fires that others may go.
    Covers,
    Goes,
    /// His hands are full: he loads or heals.
    Busy,
    Down,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub enum Word {
    /// Squares of the chart he knows by himself.
    Areas(Vec<Report>),
    /// A sound: from where he heard it, and the way.
    Hears { from: P, way: f32, metres: f32 },
    /// Whether he has the box of a drone in his hands, how far he is from cover, and whom the drone has shown.
    Above { flies: bool, cover: f32, seen: Vec<Spot> },
    /// Himself: where, what he does, where he wants to go, how well he is and how many rounds he has.
    Me { at: P, doing: Doing, to: Option<P>, health: f32, rounds: u32 },
    /// A door they go in by, who has which part, and how far he is with his.
    Room(RoomWord),
    /// Somebody he has before his eyes, or before those of his drone.
    There(P),
    /// Who is at that place? And: it is I, here.
    Who { at: P },
    Mine { at: P },
}

/// How far one of them is with his part at a door.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum RoomState {
    Gathers,
    Ready,
    /// The door stands open.
    Open,
    Goes,
    Clear,
    /// His drone is in there: nobody goes yet.
    Looks,
    /// He gives his part up: the others go on without him.
    Leaves,
}

/// What they do about one room, made by one and said by all: where the door is, which way is out, on which side of it the first stands (1: to the right of who
/// comes out), and the part of each by his number, 1 the first; 0: none.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct RoomWord {
    pub by: usize,
    pub since: u64,
    pub door: P,
    pub out: f32,
    pub half: f32,
    pub storey: u32,
    pub side: f32,
    pub parts: [u8; MOST],
    pub state: RoomState,
    /// He who says it has a drone with him, or in the air.
    pub drone: bool,
}

/// Somebody seen from above: where on the island, by how many metres that may be wrong, how he goes, and when that was.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Spot {
    pub at: P,
    pub wrong: f32,
    pub goes: P,
    pub when: u64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Said {
    pub by: usize,
    pub when: u64,
    pub word: Word,
}

/// The channel of one squad.
#[derive(Clone, Debug)]
pub struct Radio {
    /// Who is still to hear it, by bits.
    on_the_way: Vec<(Said, u8)>,
    dice: Rng,
    /// Turned off everybody fights beside the others and knows nothing of them: that is what the radio is measured against.
    pub on: bool,
    pub said: u32,
    pub lost: u32,
}

impl Radio {
    pub fn new(seed: u64, on: bool) -> Self {
        Radio { on_the_way: Vec::new(), dice: Rng::new(seed ^ 0x7261_6469), on, said: 0, lost: 0 }
    }

    pub fn says(&mut self, by: usize, members: usize, word: Word, now: u64) {
        if !self.on {
            return;
        }
        self.said += 1;
        // Each ear loses it by itself.
        let all = (0..members.min(MOST)).filter(|k| *k != by).fold(0u8, |all, k| if self.dice.below(100) < LOST { self.lost += 1; all } else { all | 1 << k });
        if all > 0 {
            self.on_the_way.push((Said { by, when: now, word }, all));
        }
    }

    /// What has come to him by now, in the order it was said.
    pub fn hears(&mut self, who: usize, now: u64) -> Vec<Said> {
        let mut out = Vec::new();
        for (said, left) in &mut self.on_the_way {
            if *left & 1 << who != 0 && said.when + TAKES <= now {
                *left &= !(1 << who);
                out.push(said.clone());
            }
        }
        self.on_the_way.retain(|s| s.1 != 0);
        out
    }
}

/// What one knows of another by his own words.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mate {
    pub at: P,
    pub doing: Doing,
    pub to: Option<P>,
    pub health: f32,
    pub rounds: u32,
    pub when: u64,
    /// When he last said something of himself.
    pub told: u64,
    /// He flies, and how many metres he has to cover.
    pub flies: bool,
    pub cover: f32,
}

/// What a member keeps in mind of the others.
#[derive(Clone, Debug, Default)]
pub struct Squad {
    pub me: usize,
    pub mates: [Option<Mate>; MOST],
    /// Sounds the others heard, for a moment.
    heard: Vec<(P, f32, f32, u64)>,
    /// Whom the drone of another has shown, till it is asked for.
    pub spots: Vec<Spot>,
    /// What each last said of a room, and when; and whom they said they see.
    pub rooms: [Option<(RoomWord, u64)>; MOST],
    pub there: Vec<(P, u64)>,
    /// Who had his mark over his head at the last look; and when somebody's was gone.
    marks: [bool; MOST],
    fell: [Option<u64>; MOST],
}

fn far(a: P, b: P) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Squad {
    pub fn of(me: usize) -> Self {
        Squad { me, ..Squad::default() }
    }

    /// Takes a word in. The squares of the chart are handed back: they go into the chart of whoever keeps one.
    pub fn takes(&mut self, said: &Said) -> Option<Vec<Report>> {
        match &said.word {
            Word::Areas(all) => return Some(all.clone()),
            Word::Room(word) => self.rooms[said.by] = Some((*word, said.when)),
            Word::Who { .. } => {}
            Word::Mine { at } => if let Some(m) = self.mates[said.by].as_mut().filter(|m| m.when <= said.when) { (m.at, m.when) = (*at, said.when) },
            Word::There(at) => self.there.push((*at, said.when)),
            Word::Hears { from, way, metres } => self.heard.push((*from, *way, *metres, said.when)),
            Word::Above { flies, cover, seen } => {
                if let Some(m) = self.mates[said.by].as_mut() {
                    (m.flies, m.cover) = (*flies, *cover);
                }
                self.spots.extend(seen);
            }
            Word::Me { at, doing, to, health, rounds } => {
                let old = self.mates[said.by];
                if self.fell[said.by].is_some_and(|f| said.when <= f) {
                    return None;
                }
                if old.is_none_or(|m| m.told <= said.when) {
                    // The mark over him is newer than his word.
                    let (at, when) = old.filter(|m| m.when > said.when).map_or((*at, said.when), |m| (m.at, m.when));
                    self.mates[said.by] = Some(Mate { at, doing: *doing, to: *to, health: *health, rounds: *rounds, when, told: said.when, flies: old.is_some_and(|m| m.flies), cover: old.map_or(40.0, |m| m.cover) });
                }
            }
        }
        None
    }

    /// His mark is there. What he said of himself counts as long as it is not old.
    pub fn marked(&mut self, who: usize, at: P, now: u64) {
        let old = self.mates[who].filter(|m| m.told > 0 && now.saturating_sub(m.told) as f32 / 30.0 < OLD_S);
        (self.marks[who], self.fell[who]) = (true, None);
        self.mates[who] = Some(match old {
            Some(m) => Mate { at, when: now, doing: if m.doing == Doing::Down { Doing::Holds } else { m.doing }, ..m },
            None => Mate { at, doing: Doing::Holds, to: None, health: 100.0, rounds: 0, when: now, told: 0, flies: false, cover: 40.0 },
        });
    }

    /// These marks are to be seen and no others: whoever had one at the look before is down. He stands in nobody's line any more.
    pub fn marked_alone(&mut self, those: impl Fn(usize) -> bool, now: u64) {
        for k in (0..MOST).filter(|k| !those(*k)) {
            if std::mem::take(&mut self.marks[k]) {
                self.fell[k] = Some(now);
                if let Some(m) = &mut self.mates[k] {
                    m.doing = Doing::Down;
                }
            }
        }
    }

    /// Those of whom one knows where they are.
    pub fn known(&self, now: u64) -> impl Iterator<Item = (usize, Mate)> + '_ {
        self.mates.iter().enumerate().filter_map(move |(k, m)| m.filter(|m| k != self.me && now.saturating_sub(m.when) as f32 / 30.0 < OLD_S).map(|m| (k, m)))
    }

    /// Whether a round that way strikes none of them: not before whom it is meant for, and not right behind him either. Who goes may be farther by now.
    pub fn may_fire(&self, from: P, way: f32, metres: f32, now: u64) -> bool {
        self.known(now).filter(|(_, m)| m.doing != Doing::Down).all(|(_, m)| {
            let (dx, dz) = (m.at[0] - from[0], m.at[1] - from[1]);
            let off = turn_between(way, dx.atan2(dz));
            let away = dx.hypot(dz);
            let goes = if m.doing == Doing::Goes { now.saturating_sub(m.when) as f32 / 30.0 * 5.0 } else { 0.5 };
            // Right beside him he may lie stretched out, two metres long, with his legs before the muzzle though he himself lies behind: whichever way, not
            // before they are apart. And how far off the other is the ear says badly: a round goes on behind him.
            if away < STRETCHED {
                return false;
            }
            let near = away < BESIDE;
            off.abs() > if near { 2.0 } else { 1.2 } || away > metres.max(GOES_ON) + 15.0 || (off.sin() * away).abs() > if near { 1.2 } else { BODY + STRAYS * away + goes }
        })
    }

    /// The same in a room, where a mate is near, walls send nothing back and a round that misses goes on to the next wall: nobody within a body's width and the
    /// stray of the rifle of the line, before or behind whom it is meant for.
    pub fn may_fire_in_a_room(&self, from: P, way: f32, now: u64) -> bool {
        self.known(now).filter(|(_, m)| m.doing != Doing::Down && m.when + 30 >= now).all(|(_, m)| {
            let (dx, dz) = (m.at[0] - from[0], m.at[1] - from[1]);
            let (off, away) = (turn_between(way, dx.atan2(dz)), dx.hypot(dz));
            let goes = if m.doing == Doing::Goes { 0.35 } else { 0.1 };
            // Shoulder to shoulder one of the two has only to lean (980544).
            away > 45.0 || off.abs() > if away < 1.3 { 2.0 } else { 1.35 } || away > 1.3 && (off.sin() * away).abs() > BODY + 0.15 + goes + 2.0 * STRAYS * away + if away < 4.0 { A_STEP } else { 0.0 }
        })
    }

    /// Metres that a place is worse for standing too near to one of them or too far from all.
    pub fn crowds(&self, p: P, indoors: bool, now: u64) -> f32 {
        let least = if indoors { APART.1 } else { APART.0 };
        let mut nearest = f32::INFINITY;
        let near: f32 = self.known(now).map(|(_, m)| m.to.filter(|_| m.doing == Doing::Goes).unwrap_or(m.at)).map(|at| { let d = far(at, p); nearest = nearest.min(d); (least - d).max(0.0) * 3.0 }).sum();
        near + if nearest.is_finite() { (nearest - TOGETHER).max(0.0) } else { 0.0 }
    }

    /// Where they fight somebody one goes, and somebody covers him. Whose turn is it? Nobody goes while another goes, nor without one who covers; of two who
    /// could, the one who is farther from where they all want to be, and of two as far the first.
    pub fn may_go(&self, me: P, to: P, now: u64) -> bool {
        let others: Vec<_> = self.known(now).filter(|(_, m)| m.doing != Doing::Down).collect();
        if others.is_empty() {
            return true;
        }
        if others.iter().any(|(_, m)| m.doing == Doing::Goes) || !others.iter().any(|(_, m)| m.doing == Doing::Covers && m.rounds > 5) {
            return false;
        }
        let mine = far(me, to);
        others.iter().filter(|(_, m)| m.doing != Doing::Busy && m.doing != Doing::Covers).all(|(k, m)| { let his = far(m.at, to); mine > his + 1.0 || (mine - his).abs() <= 1.0 && self.me < *k })
    }

    /// The way to watch when nothing is known: every one a side of his own, spread evenly round from the way they go.
    pub fn watches(&self, ahead: f32, now: u64) -> f32 {
        let mut all: Vec<usize> = self.known(now).filter(|(_, m)| m.doing != Doing::Down).map(|(k, _)| k).chain([self.me]).collect();
        all.sort_unstable();
        let mine = all.iter().position(|k| *k == self.me).unwrap_or(0);
        ahead + mine as f32 * std::f32::consts::TAU / all.len() as f32
    }

    /// A shot that one hears himself and another heard from elsewhere: where it was. The best of those of the last second.
    pub fn both_hear(&self, me: P, way: f32, metres: f32, now: u64) -> Option<(P, f32)> {
        self.heard.iter().filter(|h| now.saturating_sub(h.3) < 45).filter_map(|h| where_two_lines_meet(me, way, h.0, h.1)).filter(|(p, _)| {
            // The ear knows the distance badly, but not so badly.
            let d = far(*p, me);
            d / metres < 2.5 && metres / d < 2.5
        }).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    pub fn forgets(&mut self, now: u64) {
        self.heard.retain(|h| now.saturating_sub(h.3) < 90);
        self.there.retain(|t| now.saturating_sub(t.1) < 150);
    }
}

/// Where the way of one crosses that of another, and by how many metres it may be wrong: each ear is off by two degrees, and two who stand nearly on one line
/// with it know little together. None when the ways part.
pub fn where_two_lines_meet(a: P, way_a: f32, b: P, way_b: f32) -> Option<(P, f32)> {
    let (da, db) = ([way_a.sin(), way_a.cos()], [way_b.sin(), way_b.cos()]);
    let cross = da[0] * db[1] - da[1] * db[0];
    if cross.abs() < 0.05 {
        return None;
    }
    let v = [b[0] - a[0], b[1] - a[1]];
    let (t, u) = ((v[0] * db[1] - v[1] * db[0]) / cross, (v[0] * da[1] - v[1] * da[0]) / cross);
    (t > 1.0 && u > 1.0).then(|| ([a[0] + da[0] * t, a[1] + da[1] * t], 0.035 * t.max(u) / cross.abs()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me_word(at: P, doing: Doing) -> Word {
        Word::Me { at, doing, to: None, health: 100.0, rounds: 30 }
    }

    fn told(me: usize, all: &[(usize, P, Doing)]) -> Squad {
        let mut s = Squad::of(me);
        for (by, at, doing) in all {
            s.takes(&Said { by: *by, when: 100, word: me_word(*at, *doing) });
        }
        s
    }

    #[test]
    fn a_word_comes_later_to_everybody_else_once_and_not_at_all_with_the_radio_off() {
        let mut r = Radio::new(1, true);
        r.says(0, 3, me_word([1.0, 2.0], Doing::Holds), 100);
        assert!(r.hears(1, 100 + TAKES - 1).is_empty() && r.hears(0, 200).is_empty());
        assert_eq!((r.hears(1, 100 + TAKES).len(), r.hears(1, 200).len(), r.hears(2, 200).len()), (1, 0, 1));
        // Some are lost, and few.
        (0..1000).for_each(|k| r.says(0, 2, me_word([k as f32, 0.0], Doing::Holds), 300));
        assert!((10..90).contains(&r.lost), "{} of 1000 lost", r.lost);
        assert_eq!(r.hears(1, 400).len() as u32, 1000 - r.lost);
        let mut off = Radio::new(1, false);
        off.says(0, 2, me_word([0.0; 2], Doing::Holds), 100);
        assert!(off.hears(1, 200).is_empty());
    }

    #[test]
    fn who_flies_is_known_to_fly_and_whom_his_drone_shows_is_told_with_its_error() {
        let mut s = told(0, &[(1, [0.5, 20.0], Doing::Holds)]);
        let spot = Spot { at: [40.0, 50.0], wrong: 0.8, goes: [1.0, 0.0], when: 98 };
        s.takes(&Said { by: 1, when: 100, word: Word::Above { flies: true, cover: 0.0, seen: vec![spot] } });
        assert!(s.known(110).any(|(k, m)| k == 1 && m.flies && m.cover == 0.0));
        assert_eq!(s.spots, vec![spot]);
        // What he says of himself after that does not make him put it away.
        s.takes(&Said { by: 1, when: 105, word: me_word([0.5, 20.0], Doing::Holds) });
        assert!(s.known(110).any(|(k, m)| k == 1 && m.flies));
    }

    #[test]
    fn nobody_fires_through_another_nor_close_past_him() {
        let s = told(0, &[(1, [0.5, 20.0], Doing::Holds)]);
        assert!(!s.may_fire([0.0, 0.0], 0.0, 40.0, 110), "right through him");
        // Two lay behind one rock, and one shot the other through the legs (991105).
        let lies = told(0, &[(1, [0.85, 0.75], Doing::Holds)]);
        assert!(!lies.may_fire([0.0, 0.0], 0.0, 40.0, 110) && !lies.may_fire([0.0, 0.0], 0.0, 9.0, 110) && !lies.may_fire([0.0, 0.0], -2.0, 40.0, 110));
        let beside = told(0, &[(1, [1.8, 1.1], Doing::Holds)]);
        assert!(!beside.may_fire([0.0, 0.0], 0.8, 40.0, 110) && beside.may_fire([0.0, 0.0], -1.6, 40.0, 110));
        let far_on = told(0, &[(1, [0.5, 70.0], Doing::Holds)]);
        assert!(!far_on.may_fire([0.0, 0.0], 0.0, 40.0, 110), "whoever misses the one hits the other");
        assert!(!s.may_fire([0.0, 0.0], 0.0, 12.0, 110), "he stands close behind whom it is meant for");
        assert!(s.may_fire([0.0, 0.0], 0.2, 40.0, 110) && s.may_fire([0.0, 0.0], 3.0, 40.0, 110));
        // Who runs may be elsewhere by now, and of whom nothing was heard for long nothing is known.
        let runs = told(0, &[(1, [4.0, 20.0], Doing::Goes)]);
        assert!(runs.may_fire([0.0, 0.0], 0.0, 40.0, 101) && !runs.may_fire([0.0, 0.0], 0.0, 40.0, 130));
        assert!(s.may_fire([0.0, 0.0], 0.0, 40.0, 100 + 400));
    }

    #[test]
    fn who_fell_stands_in_nobodys_line_and_a_late_word_of_his_does_not_raise_him() {
        let mut s = Squad::of(0);
        s.marked(1, [0.0, 3.0], 300);
        assert!(!s.may_fire_in_a_room([0.0; 2], 0.0, 300) && !s.may_fire([0.0; 2], 0.0, 30.0, 300));
        s.marked_alone(|_| false, 305);
        assert!(s.may_fire_in_a_room([0.0; 2], 0.0, 305) && s.may_fire([0.0; 2], 0.0, 30.0, 305));
        s.takes(&Said { by: 1, when: 304, word: me_word([0.0, 3.0], Doing::Goes) });
        assert!(s.may_fire_in_a_room([0.0; 2], 0.0, 306));
        // His mark is there again: he lives. And of whom there never was a mark nothing is concluded.
        s.marked(1, [0.0, 3.0], 310);
        s.takes(&Said { by: 2, when: 310, word: me_word([0.0, 4.0], Doing::Holds) });
        s.marked_alone(|k| k == 1, 310);
        assert!(!s.may_fire_in_a_room([0.0; 2], 0.0, 311) && s.mates[2].unwrap().doing == Doing::Holds);
    }

    #[test]
    fn in_a_room_more_room_is_left_beside_a_mate_and_behind_the_target_too() {
        let s = told(0, &[(1, [1.2, 5.0], Doing::Holds)]);
        assert!(s.may_fire([0.0, 0.0], 0.0, 40.0, 110) && s.may_fire_in_a_room([0.0, 0.0], 0.0, 110), "a good metre beside him");
        let near = told(0, &[(1, [0.8, 5.0], Doing::Holds)]);
        assert!(near.may_fire([0.0, 0.0], 0.0, 40.0, 110) || !near.may_fire_in_a_room([0.0, 0.0], 0.0, 110));
        assert!(!near.may_fire_in_a_room([0.0, 0.0], 0.0, 110) && near.may_fire_in_a_room([0.0, 0.0], 2.0, 110));
        // Shoulder to shoulder with one who may lean out the next moment: only away from him.
        let beside = told(0, &[(1, [0.8, 0.0], Doing::Holds)]);
        assert!(beside.may_fire_in_a_room([0.0, 0.0], -1.0, 110) && !beside.may_fire_in_a_room([0.0, 0.0], 0.0, 110));
    }

    #[test]
    fn not_two_under_one_grenade_and_not_out_of_reach_of_each_other() {
        let s = told(0, &[(1, [0.0, 0.0], Doing::Holds)]);
        let at = |x: f32, indoors: bool| s.crowds([x, 0.0], indoors, 110);
        assert!(at(2.0, false) > 10.0 && at(8.0, false) == 0.0 && at(30.0, false) == 0.0 && at(70.0, false) > 20.0);
        assert!(at(2.5, true) == 0.0 && at(1.0, true) > 0.0);
    }

    #[test]
    fn one_goes_while_another_covers_and_never_two_at_once() {
        let to = [0.0, 50.0];
        assert!(told(0, &[]).may_go([0.0, 0.0], to, 110), "alone he goes when he likes");
        assert!(!told(0, &[(1, [5.0, 0.0], Doing::Holds)]).may_go([0.0, 0.0], to, 110), "nobody covers");
        assert!(told(0, &[(1, [5.0, 0.0], Doing::Covers)]).may_go([0.0, 0.0], to, 110));
        assert!(!told(0, &[(1, [5.0, 0.0], Doing::Covers), (2, [9.0, 0.0], Doing::Goes)]).may_go([0.0, 0.0], to, 110));
        // Two could go: exactly one of them does, whoever asks.
        let (a, b) = ([0.0, 0.0], [3.0, 0.2]);
        let first = told(0, &[(1, b, Doing::Holds), (2, [9.0, 5.0], Doing::Covers)]).may_go(a, to, 110);
        let second = told(1, &[(0, a, Doing::Holds), (2, [9.0, 5.0], Doing::Covers)]).may_go(b, to, 110);
        assert!(first != second, "{first} {second}");
    }

    #[test]
    fn everybody_watches_a_side_of_his_own() {
        let all: Vec<f32> = (0..4).map(|me| told(me, &(0..4).filter(|k| *k != me).map(|k| (k, [k as f32, 0.0], Doing::Holds)).collect::<Vec<_>>()).watches(0.3, 110)).collect();
        assert!(all.iter().enumerate().all(|(i, a)| all[i + 1..].iter().all(|b| turn_between(*a, *b).abs() > 1.5)), "{all:?}");
    }

    #[test]
    fn two_ears_in_two_places_know_how_far_off_it_was() {
        let shot = [30.0f32, 60.0];
        let (a, b) = ([0.0, 0.0], [25.0, 0.0]);
        let way = |p: P| (shot[0] - p[0]).atan2(shot[1] - p[1]);
        let mut s = Squad::of(0);
        s.takes(&Said { by: 1, when: 100, word: Word::Hears { from: b, way: way(b) + 0.02, metres: 90.0 } });
        let (at, off) = s.both_hear(a, way(a) - 0.02, 40.0, 110).unwrap();
        assert!(far(at, shot) < 8.0 && (1.0..12.0).contains(&off), "{at:?} by {off}");
        // Both on one line with it they know no more than one of them.
        assert!(where_two_lines_meet([0.0, 0.0], 0.0, [0.1, 10.0], 0.001).is_none());
        // Ways that part meet nowhere.
        assert!(where_two_lines_meet([0.0, 0.0], -0.5, [10.0, 0.0], 0.5).is_none());
        s.forgets(400);
        assert!(s.both_hear(a, way(a), 40.0, 110).is_none());
    }
}
