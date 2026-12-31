//! The ways through the works, on every level, for those who are told the truth: the bots of a raid and the player that plays by rules. A net of places half a
//! metre apart that somebody can walk to from where he begins, over stairs and through doors, and the shortest way between two of them.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

use super::world::Battle;

pub const PART_M: f32 = 0.5;
/// One gets up on so much, and does not go down where it is deeper.
const DROP: f32 = 0.6;
/// A place beside a wall costs as much more, and one in a doorway so many metres.
const TIGHT: f32 = 1.6;

const EIGHT: [(i32, i32); 8] = [(1, 0), (0, 1), (-1, 0), (0, -1), (1, 1), (-1, 1), (-1, -1), (1, -1)];
const NONE: u32 = u32::MAX;

#[derive(Debug, Default)]
pub struct Ways {
    pub places: Vec<[f32; 3]>,
    links: Vec<[u32; 8]>,
    tight: Vec<bool>,
    /// The door in whose gap a place lies, by its number.
    pub(super) door: HashMap<u32, u32>,
    at: HashMap<(i32, i32), Vec<u32>>,
}

fn square(x: f32, z: f32) -> (i32, i32) {
    ((x / PART_M).floor() as i32, (z / PART_M).floor() as i32)
}

fn middle(c: (i32, i32)) -> (f32, f32) {
    ((c.0 as f32 + 0.5) * PART_M, (c.1 as f32 + 0.5) * PART_M)
}

/// Where the feet are after a step from one place to the next, if one can take it.
fn step(b: &Battle, from: [f32; 3], to: (f32, f32)) -> Option<f32> {
    let level = b.support(to.0, to.1, from[1]);
    if (level - from[1]).abs() < 0.02 {
        return b.is_free_at(to.0, to.1, level).then_some(level);
    }
    // Over stairs in short steps, as feet do.
    const PARTS: u32 = 5;
    (1..=PARTS).try_fold(from[1], |y, k| {
        let t = k as f32 / PARTS as f32;
        let (x, z) = (from[0] + (to.0 - from[0]) * t, from[2] + (to.1 - from[2]) * t);
        let next = b.support(x, z, y);
        (y - next < DROP && b.is_free_at(x, z, next)).then_some(next)
    })
}

impl Ways {
    /// Every place that can be come to from this one. Doors have to stand open for it.
    pub fn from(b: &Battle, start: [f32; 3]) -> Ways {
        let mut w = Ways::default();
        let c = square(start[0], start[2]);
        // The middle of its own square, or of one beside it.
        let Some((c, y)) = [(0, 0)].iter().chain(&EIGHT).map(|(a, d)| (c.0 + a, c.1 + d)).find_map(|c| step(b, start, middle(c)).map(|y| (c, y))) else { return w };
        w.adds(c, y);
        let mut n = 0;
        while n < w.places.len() {
            let from = w.places[n];
            let c = square(from[0], from[2]);
            for (k, (dx, dz)) in EIGHT[..4].iter().enumerate() {
                let to = (c.0 + dx, c.1 + dz);
                if let Some(y) = step(b, from, middle(to)) {
                    w.links[n][k] = w.known(to, y).unwrap_or_else(|| w.adds(to, y));
                }
            }
            n += 1;
        }
        // Across a corner where both ways round it are open.
        for n in 0..w.places.len() {
            for (k, (a, d)) in [(0usize, 1usize), (1, 2), (2, 3), (3, 0)].into_iter().enumerate() {
                let by = |first: usize, then: usize| Some(w.links[n][first]).filter(|m| *m != NONE).map(|m| w.links[m as usize][then]).filter(|m| *m != NONE);
                if let (Some(p), Some(q)) = (by(a, d), by(d, a)) {
                    if p == q {
                        w.links[n][4 + k] = p;
                    }
                }
            }
        }
        for d in 0..b.doors.len() {
            let at = b.door(d).at;
            let about = (0..w.places.len() as u32).filter(|n| { let p = w.places[*n as usize]; (p[1] - at[1]).abs() < 0.3 && b.door(d).sees(p[0], p[2]).0.abs() < 0.3 && (p[0] - at[0]).hypot(p[2] - at[2]) < 0.6 });
            let about: Vec<u32> = about.collect();
            w.door.extend(about.into_iter().map(|n| (n, d as u32)));
        }
        w.tight = w.links.iter().map(|l| l.contains(&NONE)).collect();
        w
    }

    fn known(&self, c: (i32, i32), y: f32) -> Option<u32> {
        self.at.get(&c)?.iter().copied().find(|n| (self.places[*n as usize][1] - y).abs() < 0.3)
    }

    fn adds(&mut self, c: (i32, i32), y: f32) -> u32 {
        let (n, (x, z)) = (self.places.len() as u32, middle(c));
        self.places.push([x, y, z]);
        self.links.push([NONE; 8]);
        self.at.entry(c).or_default().push(n);
        n
    }

    /// The place of the net nearest to this one, on the same floor and not farther than a metre and a half.
    pub fn near(&self, p: [f32; 3]) -> Option<u32> {
        let c = square(p[0], p[2]);
        let far = |n: &u32| { let q = self.places[*n as usize]; (q[0] - p[0]).hypot(q[2] - p[2]) };
        let about = (-3..=3).flat_map(|a| (-3..=3).map(move |d| (c.0 + a, c.1 + d))).filter_map(|c| self.at.get(&c)).flatten().copied();
        about.filter(|n| (self.places[*n as usize][1] - p[1]).abs() < 0.7).min_by(|a, b| far(a).total_cmp(&far(b))).filter(|n| far(n) < 1.5)
    }

    /// How many metres it is from a place to all others, a little more along walls; and from where one comes to each. `until`: it ends there.
    fn spread(&self, from: u32, until: Option<u32>, shut: &[u32]) -> (Vec<f32>, Vec<u32>) {
        let (mut far, mut came) = (vec![f32::INFINITY; self.places.len()], vec![NONE; self.places.len()]);
        let goal = until.map(|n| self.places[n as usize]);
        let left = |n: u32| goal.map_or(0.0, |g| { let p = self.places[n as usize]; (p[0] - g[0]).hypot(p[2] - g[2]) });
        let key = |m: f32| Reverse((m * 1000.0) as u32);
        let mut open = BinaryHeap::from([(key(left(from)), from)]);
        far[from as usize] = 0.0;
        while let Some((reached, n)) = open.pop() {
            if Some(n) == until {
                break;
            }
            // It was come to by a shorter way since.
            if reached.0 > key(far[n as usize] + left(n)).0 {
                continue;
            }
            for (k, m) in self.links[n as usize].iter().enumerate().filter(|l| *l.1 != NONE && (shut.is_empty() || !self.door.get(l.1).is_some_and(|d| shut.contains(d)))) {
                let long = if k < 4 { PART_M } else { PART_M * std::f32::consts::SQRT_2 } * if self.tight[*m as usize] { TIGHT } else { 1.0 };
                let to = far[n as usize] + long;
                if to < far[*m as usize] - 1e-4 {
                    (far[*m as usize], came[*m as usize]) = (to, n);
                    open.push((key(to + left(*m)), *m));
                }
            }
        }
        (far, came)
    }

    /// Metres from here to every place of the net. `shut`: doors he cannot go through.
    pub fn reach(&self, from: [f32; 3], shut: &[u32]) -> Option<Vec<f32>> {
        Some(self.spread(self.near(from)?, None, shut).0)
    }

    /// The way from one place to another, the next step last; empty when he stands there already.
    pub fn way(&self, from: [f32; 3], to: [f32; 3], shut: &[u32]) -> Option<Vec<[f32; 3]>> {
        let (a, b) = (self.near(from)?, self.near(to)?);
        let (far, came) = self.spread(a, Some(b), shut);
        if !far[b as usize].is_finite() {
            return None;
        }
        let mut all = Vec::new();
        let mut n = b;
        while n != a {
            all.push(self.places[n as usize]);
            n = came[n as usize];
        }
        Some(all)
    }

    /// Whether one can go straight from here to there over places with room on both sides.
    pub fn straight(&self, from: [f32; 3], to: [f32; 3]) -> bool {
        let long = (to[0] - from[0]).hypot(to[2] - from[2]);
        let n = (long / 0.25).ceil().max(1.0) as u32;
        (from[1] - to[1]).abs() < 0.05 && (0..=n).all(|k| {
            let t = k as f32 / n as f32;
            self.known(square(from[0] + (to[0] - from[0]) * t, from[2] + (to[2] - from[2]) * t), to[1]).is_some_and(|p| !self.tight[p as usize])
        })
    }

    /// Takes away what of a way is behind him, and says where to go next: as far along it as he can go straight.
    pub fn next(&self, way: &mut Vec<[f32; 3]>, here: [f32; 3]) -> Option<[f32; 3]> {
        let near = |p: &[f32; 3]| (p[0] - here[0]).hypot(p[2] - here[2]);
        while way.last().is_some_and(|p| near(p) < 0.3) {
            way.pop();
        }
        while way.len() > 1 && self.straight(here, way[way.len() - 2]) && near(&way[way.len() - 2]) < 8.0 {
            way.pop();
        }
        way.last().copied()
    }
}
