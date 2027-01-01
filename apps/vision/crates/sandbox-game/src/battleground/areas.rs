//! Where it is dangerous and where it has been seen to be empty: a chart of the island in squares, which the player fills by its own eyes and ears and asks
//! before it goes somewhere. (The user's wish, 2026-12-31: a sense of place, alone first, then shared by a squad.)
//!
//! A shot says a side well and a distance badly, so it lies over a stretch of squares and not on one. What is known grows old: whoever was there walks on.
//! So danger fades and spreads, and an empty square is unknown again after a while. Every square says who told it, how and when: a report of somebody else
//! goes in by the same door as one's own ([`Areas::learns`]).

use std::collections::HashMap;

/// Metres on a side.
pub const SQUARE: f32 = 8.0;
const STEPS: f32 = 30.0;
/// After so many seconds a danger is worth half as much, and so many metres a second whoever was there may have gone since.
const HALF_S: f32 = 20.0;
const WALKS: f32 = 2.0;
/// Older than this it says nothing any more, and so long a square counts as empty.
const OLD_S: f32 = 90.0;
const EMPTY_S: f32 = 25.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum How {
    Seen,
    Heard,
    Hurt,
}

/// What is known of one square: the danger when it was last told, and when it was last seen to be empty.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Square {
    pub threat: f32,
    pub when: u64,
    pub how: How,
    /// Which of a squad told it; 0: the player himself.
    pub by: u8,
    pub empty: Option<u64>,
}

/// One square as it is told to others.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Report {
    pub at: (i32, i32),
    pub square: Square,
}

#[derive(Clone, Debug, Default)]
pub struct Areas {
    squares: HashMap<(i32, i32), Square>,
}

fn square_of(p: [f32; 2]) -> (i32, i32) {
    ((p[0] / SQUARE).floor() as i32, (p[1] / SQUARE).floor() as i32)
}

fn middle_of(s: (i32, i32)) -> [f32; 2] {
    [(s.0 as f32 + 0.5) * SQUARE, (s.1 as f32 + 0.5) * SQUARE]
}

fn seconds(from: u64, now: u64) -> f32 {
    now.saturating_sub(from) as f32 / STEPS
}

impl Square {
    /// What is left of the danger.
    fn now(&self, now: u64) -> f32 {
        if self.empty.is_some_and(|e| e > self.when) { 0.0 } else { self.threat * 0.5f32.powf(seconds(self.when, now) / HALF_S) }
    }
}

impl Areas {
    fn tells(&mut self, at: (i32, i32), threat: f32, how: How, by: u8, now: u64) {
        let s = self.squares.entry(at).or_insert(Square { threat: 0.0, when: now, how, by, empty: None });
        // Told again it is not worse than before, only newer.
        if threat >= s.now(now) {
            *s = Square { threat, when: now, how, by, empty: s.empty.filter(|e| *e < now) };
        }
    }

    /// Somebody that way, so many metres off. `rough`: by what part of the distance it may be wrong; `sure`: from 0 to 1.
    pub fn somebody(&mut self, me: [f32; 2], way: f32, metres: f32, rough: f32, sure: f32, how: How, now: u64) {
        let (along, aside) = ([way.sin(), way.cos()], [way.cos(), -way.sin()]);
        let (long, wide) = ((metres * rough).max(3.0), (metres * 0.06).max(3.0));
        let mut told: HashMap<(i32, i32), f32> = HashMap::new();
        // Every few metres, or squares between would know nothing.
        let (n, m) = ((long / 2.0).ceil() as i32, (wide / 2.0).ceil() as i32);
        for a in -2 * n..=2 * n {
            for b in -m..=m {
                let (a, b) = (a as f32 / n as f32, b as f32 / m as f32);
                let (far, off) = ((metres + a * long).max(1.0), b * wide);
                let p = [me[0] + along[0] * far + aside[0] * off, me[1] + along[1] * far + aside[1] * off];
                let much = sure * (-(a * a + b * b) / 2.0).exp();
                let s = told.entry(square_of(p)).or_insert(0.0);
                *s = s.max(much);
            }
        }
        told.into_iter().filter(|(_, much)| *much > 0.1).for_each(|(at, much)| self.tells(at, much, how, 0, now));
    }

    /// Nobody was seen on the way to so many metres off.
    pub fn nobody(&mut self, me: [f32; 2], way: f32, metres: f32, now: u64) {
        let mut far = 0.0;
        while far < metres {
            let at = square_of([me[0] + way.sin() * far, me[1] + way.cos() * far]);
            // Only a square whose middle lies on this side of what was seen.
            let m = middle_of(at);
            if (m[0] - me[0]).hypot(m[1] - me[1]) < metres {
                let s = self.squares.entry(at).or_insert(Square { threat: 0.0, when: 0, how: How::Seen, by: 0, empty: None });
                s.empty = Some(now);
            }
            far += SQUARE / 2.0;
        }
    }

    /// How dangerous it is there: 0 to 1. Whoever was heard has gone on since, so what is about it counts as well, the older the farther.
    pub fn threat(&self, p: [f32; 2], now: u64) -> f32 {
        let at = square_of(p);
        (-3i32..=3).flat_map(|a| (-3i32..=3).map(move |b| (a, b))).filter_map(|(a, b)| {
            let s = self.squares.get(&(at.0 + a, at.1 + b))?;
            let off = (a as f32).hypot(b as f32) * SQUARE;
            let reach = 5.0 + WALKS * seconds(s.when, now);
            (seconds(s.when, now) < OLD_S).then(|| s.now(now) * (-(off / reach).powi(2) / 2.0).exp())
        }).fold(0.0, f32::max)
    }

    pub fn is_empty(&self, p: [f32; 2], now: u64) -> bool {
        self.squares.get(&square_of(p)).is_some_and(|s| s.empty.is_some_and(|e| e >= s.when && seconds(e, now) < EMPTY_S))
    }

    /// Metres one would rather go round than walk this way: the danger on it, square by square.
    pub fn costs(&self, from: [f32; 2], to: [f32; 2], now: u64) -> f32 {
        let far = (to[0] - from[0]).hypot(to[1] - from[1]);
        let n = (far / SQUARE).ceil().max(1.0) as usize;
        (1..=n).map(|k| k as f32 / n as f32).map(|t| self.threat([from[0] + (to[0] - from[0]) * t, from[1] + (to[1] - from[1]) * t], now)).sum::<f32>() * SQUARE
    }

    /// The danger laid over a map of `wide` cells of so many metres whose corner lies there: 0 to 6 for every cell, or nothing when there is none.
    pub fn over(&self, corner: [f32; 2], cell: f32, wide: usize, now: u64) -> Vec<u8> {
        let mut out = Vec::new();
        for (at, s) in self.squares.iter().filter(|(_, s)| seconds(s.when, now) < OLD_S) {
            let (much, m) = (s.now(now), middle_of(*at));
            if much < 0.15 {
                continue;
            }
            let (x, z, reach) = ((m[0] - corner[0]) / cell, (m[1] - corner[1]) / cell, (8.0 + WALKS * seconds(s.when, now)) / cell);
            let n = (reach * 2.0).ceil();
            for j in (z - n).max(0.0) as usize..=((z + n).max(0.0) as usize).min(wide - 1) {
                for i in (x - n).max(0.0) as usize..=((x + n).max(0.0) as usize).min(wide - 1) {
                    let off = (i as f32 + 0.5 - x).hypot(j as f32 + 0.5 - z);
                    let here = (much * (-(off / reach).powi(2) / 2.0).exp() * 6.0).round() as u8;
                    if here > 0 {
                        if out.is_empty() {
                            out = vec![0; wide * wide];
                        }
                        out[j * wide + i] = here.max(out[j * wide + i]);
                    }
                }
            }
        }
        out
    }

    /// The most dangerous places it knows, the worst first.
    pub fn worst(&self, now: u64) -> Vec<([f32; 2], f32)> {
        let mut all: Vec<_> = self.squares.iter().filter(|(_, s)| seconds(s.when, now) < OLD_S).map(|(at, s)| (middle_of(*at), s.now(now))).filter(|s| s.1 > 0.2).collect();
        all.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0[0].total_cmp(&b.0[0])).then(a.0[1].total_cmp(&b.0[1])));
        all
    }

    /// The squares that are thought to be empty.
    pub fn empty(&self, now: u64) -> Vec<[f32; 2]> {
        self.squares.iter().filter(|(_, s)| s.empty.is_some_and(|e| e >= s.when && seconds(e, now) < EMPTY_S)).map(|(at, _)| middle_of(*at)).collect()
    }

    /// What it would tell the others: all it has learned by itself since then.
    pub fn reports(&self, since: u64) -> Vec<Report> {
        let mut all: Vec<_> = self.squares.iter().filter(|(_, s)| s.by == 0 && (s.when >= since && s.threat > 0.0 || s.empty.is_some_and(|e| e >= since))).map(|(at, square)| Report { at: *at, square: *square }).collect();
        all.sort_by_key(|r| r.at);
        all
    }

    /// Somebody of the squad says so. What is newer counts; what one knows oneself is not made less by it.
    pub fn learns(&mut self, by: u8, reports: &[Report], now: u64) {
        for r in reports {
            let old = self.squares.get(&r.at).copied();
            let told = Square { by, ..r.square };
            let s = self.squares.entry(r.at).or_insert(told);
            if let Some(old) = old {
                if told.now(now) > old.now(now) {
                    (s.threat, s.when, s.how, s.by) = (told.threat, told.when, told.how, by);
                }
                s.empty = old.empty.max(told.empty);
            }
        }
    }

    /// What is too old to say anything is forgotten.
    pub fn grows_old(&mut self, now: u64) {
        self.squares.retain(|_, s| seconds(s.when, now) < OLD_S && s.threat > 0.0 || s.empty.is_some_and(|e| seconds(e, now) < EMPTY_S));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shot_lies_over_a_stretch_and_fades_and_an_empty_place_is_unknown_again() {
        let mut a = Areas::default();
        a.somebody([0.0, 0.0], 0.0, 60.0, 0.35, 0.9, How::Heard, 300);
        let at = |x: f32, z: f32, now: u64| a.threat([x, z], now);
        assert!(at(4.0, 60.0, 300) > 0.8 && at(4.0, 40.0, 300) > 0.4 && at(4.0, 80.0, 300) > 0.4, "badly known by distance");
        assert!(at(30.0, 60.0, 300) < 0.15 && at(4.0, -60.0, 300) == 0.0, "and well by side");
        assert!(at(4.0, 60.0, 300 + 1200) < 0.3 && at(4.0, 60.0, 300 + 1200) > 0.1 && at(4.0, 60.0, 300 + 3000) == 0.0);
        // He may have walked on: later the squares beside it are worse than they were beside a fresh one, in parts of what is left.
        assert!(at(30.0, 60.0, 900) / at(4.0, 60.0, 900) > at(30.0, 60.0, 300) / at(4.0, 60.0, 300) + 0.2);
        let mut b = a.clone();
        b.nobody([0.0, 0.0], 0.0, 70.0, 330);
        assert!(b.is_empty([1.0, 40.0], 340) && !b.is_empty([1.0, 40.0], 330 + 900) && !b.is_empty([1.0, 90.0], 340));
        assert!(b.threat([1.0, 40.0], 340) < a.threat([1.0, 40.0], 340));
    }

    #[test]
    fn laid_over_a_map_the_danger_is_where_it_was_told() {
        let mut a = Areas::default();
        assert!(a.over([0.0, 0.0], 4.25, 240, 300).is_empty());
        a.somebody([400.0, 400.0], 0.0, 60.0, 0.1, 1.0, How::Seen, 300);
        let map = a.over([100.0, 100.0], 4.25, 240, 300);
        let at = |x: f32, z: f32| map[((z - 100.0) / 4.25) as usize * 240 + ((x - 100.0) / 4.25) as usize];
        assert!(at(400.0, 460.0) >= 4 && at(400.0, 420.0) == 0 && at(440.0, 460.0) == 0, "{} {} {}", at(400.0, 460.0), at(400.0, 420.0), at(440.0, 460.0));
        // Off the map nothing is written and nothing breaks.
        assert!(a.over([5000.0, 5000.0], 4.25, 240, 300).is_empty());
    }

    #[test]
    fn round_it_is_cheaper_than_through_it_and_a_squad_knows_what_one_of_them_knows() {
        let mut a = Areas::default();
        a.somebody([0.0, 0.0], 0.0, 50.0, 0.1, 1.0, How::Seen, 300);
        let through = a.costs([0.0, 0.0], [0.0, 100.0], 300);
        let round = a.costs([0.0, 0.0], [70.0, 50.0], 300) + a.costs([70.0, 50.0], [0.0, 100.0], 300);
        assert!(through > 12.0 && round < 3.0, "{through} {round}");
        let mut other = Areas::default();
        other.nobody([0.0, 0.0], 0.0, 30.0, 200);
        other.learns(2, &a.reports(0), 310);
        assert!((other.threat([1.0, 50.0], 310) - a.threat([1.0, 50.0], 310)).abs() < 1e-3);
        // What he was told he does not tell as his own.
        assert!(other.reports(0).iter().all(|r| r.square.threat == 0.0) && !other.reports(0).is_empty());
        // An old report does not wipe out a new sight.
        other.somebody([0.0, 0.0], 0.0, 50.0, 0.1, 1.0, How::Seen, 600);
        other.learns(2, &a.reports(0), 610);
        assert!(other.threat([1.0, 50.0], 610) > 0.9);
        other.grows_old(600 + 3600);
        assert!(other.squares.is_empty());
    }
}
