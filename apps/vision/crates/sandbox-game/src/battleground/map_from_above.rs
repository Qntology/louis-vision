//! What a drone's own depth is made into: a map of heights in squares of half a metre, kept as it flies, the newer look over the older, and from that what
//! stands there. On it one who stays on the ground looks up what he has never seen: what stops a round and what only hides, where the ground dips, which
//! roof is flat, whether somebody can be seen from here, what stands between, how far beside its edge he is, and a way on which that stays between.
//!
//! Nothing here knows the island. Everything is said in the numbers in which the drone was told where it is, which is where its owner believes to be
//! ([`super::crossed_views`] puts the two together again when he has strayed). Of a wood one sees the crowns and not the stems: a tree is a guess at a stem in
//! the middle of its crown. A house is taken for a box, a little smaller than its roof. All sizes and limits are our own.

use std::collections::BinaryHeap;

use super::drone_depth::{Depth, ASKED_M};
use super::from_air::{self, AirCam};
use super::survivor::behind::Place;
use super::world::Battle;
use crate::render::GameFrame;

pub type P = [f32; 2];

pub const CELL_M: f32 = 0.5;
/// Cells from side to side: 160 m.
const N: usize = 320;
/// A height worse known than this is none.
const WORST_M: f32 = 1.3;
/// After so many steps a look less sharp than the one before it counts all the same.
const OLD: u64 = 20 * 30;
/// What rises so far over the ground is something, and not its grass.
const STANDS: f32 = 0.75;
/// From one cell to the next the ground rises no more than this.
const STEEP: f32 = 0.38;
/// How far a roof stands out over its walls: what every own look from the ground shows.
const EAVES: f32 = 0.35;
/// Under a crown one sees and walks through, up to here.
const UNDER_LEAVES: f32 = 2.4;
pub const CHEST: f32 = 1.15;
pub const EYE: f32 = 1.6;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub enum What {
    #[default]
    Unknown,
    Ground,
    /// Walls, roofs, rocks: no round goes through and no look.
    Hard,
    /// A crown: no look through it, but under it.
    Crown,
    /// It hides and stops nothing.
    Bush,
}

#[derive(Clone, Copy, Debug, Default)]
struct Cell {
    top: f32,
    low: f32,
    wrong: f32,
    green: f32,
    /// The step of the look and one; 0: never.
    when: u64,
    /// Looks that found it as high as the ones before.
    agree: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Kind {
    House,
    Rock,
    Tree,
    Bush,
    Other,
}

/// Something that stands there, as a box that may stand aslant.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Thing {
    pub kind: Kind,
    pub middle: P,
    /// The way of its longer side, and half of how long and how wide it is.
    pub along: P,
    pub half: P,
    /// Over the ground, and the ground there.
    pub high: f32,
    pub ground: f32,
    /// One could stand on it.
    pub flat: bool,
    pub wrong: f32,
}

#[derive(Clone, Debug)]
pub struct Above {
    from: P,
    cells: Vec<Cell>,
    ground: Vec<f32>,
    what: Vec<What>,
    pub things: Vec<Thing>,
    pub looks: u32,
}

/// Somebody in the picture of the drone: the middle of him across, his highest and his lowest row, in points of the whole picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spotted {
    pub x: f32,
    pub y: f32,
    pub top: f32,
    pub low: f32,
}

/// Who is to be seen from there. For now the painter itself says so; the learned eye is to take this place, and nothing else has to change then.
pub fn whom_it_sees(game: &Battle, cam: &AirCam) -> Vec<Spotted> {
    from_air::shown(game, cam).into_iter().filter(|s| s.0 != game.me && game.are_foes(game.me, s.0) && s.1 >= 4).map(|s| Spotted { x: s.2, y: s.3, top: s.4 as f32, low: s.5 as f32 + 1.0 }).collect()
}

/// Where somebody stands, and by how many metres that may be wrong.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Fix {
    pub at: P,
    pub y: f32,
    pub wrong: f32,
}

/// What lies on a line of sight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// What comes into its way first, where, and how far its top is over the line there.
    pub by: Option<(What, P, f32)>,
    /// The part of it over ground that nobody has looked at.
    pub unknown: f32,
}

fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: P, b: P) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
pub fn far(a: P, b: P) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Above {
    /// An empty one about a place.
    pub fn about(at: P) -> Self {
        let half = N as f32 * CELL_M / 2.0;
        Above { from: [((at[0] - half) / CELL_M).floor() * CELL_M, ((at[1] - half) / CELL_M).floor() * CELL_M], cells: vec![Cell::default(); N * N], ground: vec![f32::NAN; N * N], what: vec![What::Unknown; N * N], things: Vec::new(), looks: 0 }
    }

    fn cell(&self, p: P) -> Option<usize> {
        let (i, j) = ((p[0] - self.from[0]) / CELL_M, (p[1] - self.from[1]) / CELL_M);
        (i >= 0.0 && j >= 0.0 && i < N as f32 && j < N as f32).then(|| j as usize * N + i as usize)
    }

    fn middle(&self, k: usize) -> P {
        [self.from[0] + ((k % N) as f32 + 0.5) * CELL_M, self.from[1] + ((k / N) as f32 + 0.5) * CELL_M]
    }

    /// Takes a look in. `frame`: the picture it is of, for what is green; `people`: who stands in it, for nobody is a part of the land. `off`: what has to be
    /// added to where the drone is to have it in the numbers of its owner.
    pub fn learns(&mut self, d: &Depth, frame: Option<&GameFrame>, people: &[Spotted], off: P, now: u64) {
        use super::cover_sense::{DEPTH_H as H, DEPTH_W as W};
        let mut points: Vec<(u32, f32, f32, f32)> = Vec::with_capacity(W * H);
        for y in 0..H {
            for x in 0..W {
                let z = d.ahead[y * W + x];
                if !z.is_finite() || z > ASKED_M || d.wrong_at(z) > WORST_M {
                    continue;
                }
                let (px, py) = (2.0 * x as f32 + 1.0, 2.0 * y as f32 + 1.0);
                if people.iter().any(|s| (px - s.x).abs() < 0.5 * (s.low - s.top) + 6.0 && py > s.top - 5.0 && py < s.low + 5.0) {
                    continue;
                }
                let Some(p) = d.place(x, y) else { continue };
                let Some(k) = self.cell([p[0] + off[0], p[2] + off[1]]) else { continue };
                let green = frame.map_or(0.0, |f| { let c = f.pixel(px as u32, py as u32).map(f32::from); (2.0 * c[1] - c[0] - c[2]) / (c[0] + c[1] + c[2] + 30.0) });
                points.push((k as u32, p[1], green, d.wrong_at(z)));
            }
        }
        points.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        for some in points.chunk_by(|a, b| a.0 == b.0).filter(|s| s.len() >= 3) {
            let n = some.len();
            let wrong = some[n / 2].3;
            let c = &mut self.cells[some[0].0 as usize];
            let top = some[n * 17 / 20].1;
            c.agree = if c.when > 0 && (c.top - top).abs() < 0.35 + c.wrong + wrong { c.agree.saturating_add(1) } else { 0 };
            if c.when == 0 || wrong < c.wrong * 1.4 || now + 1 > c.when + OLD {
                *c = Cell { agree: c.agree, top, low: some[n * 3 / 20].1, wrong, green: some.iter().map(|p| p.2).sum::<f32>() / n as f32, when: now + 1 };
            }
        }
        self.looks += 1;
        self.sorts(frame.is_some());
    }

    /// Tells the ground from what stands on it, and that apart. `colours`: whether green was to be seen.
    fn sorts(&mut self, colours: bool) {
        let patch = self.patches();
        self.lays_the_ground(&patch);
        // By day leaves are green; in the dark they are what is uneven from cell to cell.
        let over = |s: &Self, k: usize| if s.cells[k].when > 0 && s.ground[k].is_finite() { s.cells[k].top - s.ground[k] } else { 0.0 };
        let leafy = |s: &Self, k: usize| {
            if colours {
                return s.cells[k].green > 0.14;
            }
            let (x, y) = (k % N, k / N);
            let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
            for (a, b) in [(1, 0), (N - 1, 0), (0, 1), (0, N - 1)] {
                let c = &s.cells[(y + b) % N * N + (x + a) % N];
                if c.when > 0 {
                    (lo, hi) = (lo.min(c.top), hi.max(c.top));
                }
            }
            hi - lo > 1.1 && s.cells[k].top - s.cells[k].low > 0.5
        };
        let stands: Vec<u8> = (0..N * N).map(|k| if over(self, k) < STANDS { 0 } else if leafy(self, k) { 2 } else { 1 }).collect();
        self.what = (0..N * N).map(|k| if self.cells[k].when == 0 { What::Unknown } else { What::Ground }).collect();
        self.things.clear();
        let mut taken = vec![false; N * N];
        for k in 0..N * N {
            if stands[k] == 0 || taken[k] {
                continue;
            }
            let (mut all, mut next) = (vec![k], 0);
            taken[k] = true;
            while next < all.len() {
                for m in around(all[next]) {
                    if !taken[m] && stands[m] == stands[k] {
                        taken[m] = true;
                        all.push(m);
                    }
                }
                next += 1;
            }
            self.names(&all, stands[k] == 2);
        }
    }

    /// Cells that hang together without a leap in height.
    fn patches(&self) -> Vec<u32> {
        let mut patch = vec![0u32; N * N];
        let mut n = 0;
        for k in 0..N * N {
            if self.cells[k].when == 0 || patch[k] > 0 {
                continue;
            }
            n += 1;
            let mut all = vec![k];
            patch[k] = n;
            while let Some(k) = all.pop() {
                let (x, y) = ((k % N) as i32, (k / N) as i32);
                for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1), (2, 0), (-2, 0), (0, 2), (0, -2)] {
                    let (x, y) = (x + a, y + b);
                    if x < 0 || y < 0 || x >= N as i32 || y >= N as i32 {
                        continue;
                    }
                    let m = y as usize * N + x as usize;
                    let (c, e) = (&self.cells[k], &self.cells[m]);
                    let steps = a.abs().max(b.abs()) as f32;
                    // Over a cell nobody has seen it goes on, over one that stands higher it does not.
                    let leaps = steps > 1.0 && self.cells[((k as i32 + m as i32) / 2) as usize].when > 0;
                    if e.when > 0 && patch[m] == 0 && !leaps && (c.low - e.low).abs() < STEEP * steps + 0.5 * (c.wrong + e.wrong).min(0.8) {
                        patch[m] = n;
                        all.push(m);
                    }
                }
            }
        }
        patch
    }

    /// The ground is what is wide and does not stand higher than what is about it; under everything else it goes on evenly.
    fn lays_the_ground(&mut self, patch: &[u32]) {
        let n = patch.iter().copied().max().unwrap_or(0) as usize + 1;
        let (mut size, mut higher, mut pairs) = (vec![0u32; n], vec![0.0f32; n], vec![0.0f32; n]);
        for k in 0..N * N {
            if patch[k] == 0 {
                continue;
            }
            size[patch[k] as usize] += 1;
            for off in [1, 2, 3, N, 2 * N, 3 * N] {
                let m = k + off;
                if m < N * N && patch[m] > 0 && patch[m] != patch[k] && (off >= N || m / N == k / N) {
                    let by = (self.cells[k].low - self.cells[m].low).clamp(-4.0, 4.0);
                    (higher[patch[k] as usize], higher[patch[m] as usize]) = (higher[patch[k] as usize] + by, higher[patch[m] as usize] - by);
                    (pairs[patch[k] as usize], pairs[patch[m] as usize]) = (pairs[patch[k] as usize] + 1.0, pairs[patch[m] as usize] + 1.0);
                }
            }
        }
        let is_ground: Vec<bool> = (0..n).map(|p| { let up = higher[p] / pairs[p].max(1.0); p > 0 && (size[p] > 1400 || size[p] > 60 && up < 0.6 || size[p] > 8 && up < -0.3) }).collect();
        self.ground = (0..N * N).map(|k| if is_ground[patch[k] as usize] { self.cells[k].low } else { f32::NAN }).collect();
        // Ring by ring from where it is known.
        let mut edge: Vec<usize> = (0..N * N).filter(|k| self.ground[*k].is_nan() && around(*k).any(|m| self.ground[m].is_finite())).collect();
        for _ in 0..60 {
            let news: Vec<(usize, f32)> = edge.iter().filter_map(|k| { let (sum, n) = around(*k).filter(|m| self.ground[*m].is_finite()).fold((0.0, 0.0f32), |s, m| (s.0 + self.ground[m], s.1 + 1.0)); (n > 0.0).then(|| (*k, sum / n)) }).collect();
            if news.is_empty() {
                break;
            }
            news.iter().for_each(|(k, v)| self.ground[*k] = *v);
            let mut next: Vec<usize> = news.iter().flat_map(|(k, _)| around(*k)).filter(|m| self.ground[*m].is_nan()).collect();
            next.sort_unstable();
            next.dedup();
            edge = next;
        }
    }

    /// Says what some cells that stand together are.
    fn names(&mut self, all: &[usize], leafy: bool) {
        // A cell or two at the rim of a picture or of a roof are an error of the match and nothing that stands there.
        if all.len() < 3 {
            return;
        }
        let mut over: Vec<f32> = all.iter().map(|k| self.cells[*k].top - self.ground[*k]).collect();
        over.sort_by(f32::total_cmp);
        let (usual, most) = (over[over.len() / 2], over[over.len() * 9 / 10]);
        let wrong = all.iter().map(|k| self.cells[*k].wrong).sum::<f32>() / all.len() as f32;
        let what = if !leafy { What::Hard } else if usual > 2.6 { What::Crown } else { What::Bush };
        all.iter().for_each(|k| self.what[*k] = what);
        let ground = all.iter().map(|k| self.ground[*k]).sum::<f32>() / all.len() as f32;
        if what == What::Crown {
            // One stem to a crown, and where crowns touch the highest of them first.
            let mut left: Vec<usize> = all.to_vec();
            for _ in 0..40 {
                if left.len() < 5 {
                    break;
                }
                let top = *left.iter().max_by(|a, b| self.cells[**a].top.total_cmp(&self.cells[**b].top)).expect("some are left");
                let at = self.middle(top);
                let own: Vec<usize> = left.iter().copied().filter(|k| far(self.middle(*k), at) < 2.8).collect();
                let n = own.len() as f32;
                let middle = own.iter().fold([0.0; 2], |s, k| { let m = self.middle(*k); [s[0] + m[0] / n, s[1] + m[1] / n] });
                if own.len() > 7 {
                    self.things.push(Thing { kind: Kind::Tree, middle, along: [1.0, 0.0], half: [0.3; 2], high: self.cells[top].top - ground, ground, flat: false, wrong: wrong + 0.6 });
                }
                left.retain(|k| !own.contains(k));
            }
            return;
        }
        let (middle, along, half) = self.box_about(all);
        let filled = all.len() as f32 * CELL_M * CELL_M / (4.0 * half[0] * half[1]).max(0.2);
        let kind = if leafy { Kind::Bush } else if half[1] > 1.9 && usual > 2.0 && filled > 0.55 { Kind::House } else if half[0] < 3.4 && most < 4.5 && all.len() > 5 && filled > 0.5 && self.is_sure(all, middle, most, half[0]) { Kind::Rock } else { Kind::Other };
        if kind == Kind::Other && !leafy {
            return self.heaps(all, wrong);
        }
        let tops: Vec<f32> = all.iter().filter(|k| { let m = sub(self.middle(**k), middle); dot(m, along).abs() < half[0] * 0.7 && dot(m, [along[1], -along[0]]).abs() < half[1] * 0.7 }).map(|k| self.cells[*k].top).collect();
        let (lo, hi) = tops.iter().fold((f32::INFINITY, f32::NEG_INFINITY), |r, v| (r.0.min(*v), r.1.max(*v)));
        self.things.push(Thing { kind, middle, along, half, high: if kind == Kind::House { usual } else { most }, ground, flat: kind == Kind::House && hi - lo < 0.45 + 2.0 * wrong, wrong });
    }

    /// Whether something stands there by itself and for certain: more than one look found it so, and nearly all the ground about it was seen and lies low. Of
    /// what was found without this two in every village stood where nothing does, and nobody hides behind that.
    fn is_sure(&self, own: &[usize], at: P, high: f32, r: f32) -> bool {
        let about: Vec<f32> = (0..12).map(|k| k as f32 * std::f32::consts::TAU / 12.0).map(|w| [at[0] + (r + 1.4) * w.sin(), at[1] + (r + 1.4) * w.cos()]).filter(|p| self.cell(*p).is_some_and(|k| self.cells[k].when > 0)).map(|p| self.over_at(p)).collect();
        let low = about.iter().filter(|o| **o < 0.5 * high).count();
        own.iter().filter(|k| self.cells[**k].agree >= 2).count() * 3 > own.len() * 2 && about.len() >= 8 && low * 5 >= about.len() * 4
    }

    /// Where what stands hangs together over a slope or by errors of the match, the single heaps in it: the highest first, and only what stands out over all
    /// that is round about it.
    fn heaps(&mut self, all: &[usize], wrong: f32) {
        let mut left: Vec<usize> = all.to_vec();
        for _ in 0..30 {
            let Some(top) = left.iter().copied().max_by(|a, b| (self.cells[*a].top - self.ground[*a]).total_cmp(&(self.cells[*b].top - self.ground[*b]))) else { break };
            let (at, high) = (self.middle(top), self.cells[top].top - self.ground[top]);
            if high < 1.0 {
                break;
            }
            let own: Vec<usize> = left.iter().copied().filter(|k| far(self.middle(*k), at) < 2.2 && self.cells[*k].top - self.ground[*k] > 0.5 * high).collect();
            if own.len() > 5 && own.len() < 50 && high < 4.5 && self.is_sure(&own, at, high, 1.8) {
                let (middle, along, half) = self.box_about(&own);
                self.things.push(Thing { kind: Kind::Rock, middle, along, half, high, ground: self.ground[top], flat: false, wrong });
            }
            left.retain(|k| far(self.middle(*k), at) >= 2.2);
        }
    }

    /// The smallest box that holds them but for the odd one at its rim.
    fn box_about(&self, all: &[usize]) -> (P, P, P) {
        let points: Vec<P> = all.iter().map(|k| self.middle(*k)).collect();
        let odd = points.len() / 50;
        let of = |turn: f32| {
            let (u, v) = ([turn.sin(), turn.cos()], [turn.cos(), -turn.sin()]);
            let span = |w: P| { let mut s: Vec<f32> = points.iter().map(|p| dot(*p, w)).collect(); s.sort_by(f32::total_cmp); (s[odd], s[s.len() - 1 - odd]) };
            (span(u), span(v), u, v)
        };
        // Of a roof often only a part is seen, cut off aslant by what was not in the picture or stood behind it. Its true edges are where it falls off to
        // ground that was seen as well: along those the box lies.
        let edges: Vec<P> = all.iter().filter(|k| { let top = self.cells[**k].top; around(**k).any(|m| self.cells[m].when > 0 && self.cells[m].low < top - 1.5 && self.cells[m].top < top - 1.0) }).map(|k| self.middle(*k)).collect();
        let turns: Vec<_> = (0..30).map(|k| of(k as f32 * 3f32.to_radians())).collect();
        let size = |r: &((f32, f32), (f32, f32), P, P)| (r.0.1 - r.0.0 + CELL_M) * (r.1.1 - r.1.0 + CELL_M);
        let least = turns.iter().map(size).fold(f32::INFINITY, f32::min);
        let worth = |r: &((f32, f32), (f32, f32), P, P)| {
            let on = edges.iter().filter(|p| { let (a, b) = (dot(**p, r.2), dot(**p, r.3)); (a - r.0.0).abs().min((a - r.0.1).abs()).min((b - r.1.0).abs()).min((b - r.1.1).abs()) < 0.4 }).count() as f32 / edges.len().max(8) as f32;
            on - 0.5 * size(r) / least
        };
        let best = turns.iter().copied().max_by(|a, b| worth(a).total_cmp(&worth(b))).expect("some turns");
        let (a, b, u, v) = best;
        let (p, q) = ((a.0 + a.1) / 2.0, (b.0 + b.1) / 2.0);
        let middle = [u[0] * p + v[0] * q, u[1] * p + v[1] * q];
        let half = [(a.1 - a.0 + CELL_M) / 2.0, (b.1 - b.0 + CELL_M) / 2.0];
        if half[0] >= half[1] { (middle, u, half) } else { (middle, v, [half[1], half[0]]) }
    }

    /// The ground at a place, where it is known or lies between what is known.
    pub fn ground_at(&self, p: P) -> Option<f32> {
        self.cell(p).map(|k| self.ground[k]).filter(|g| g.is_finite())
    }

    /// Somebody has looked at the ground there, or right beside it.
    fn is_seen(&self, p: P) -> bool {
        self.cell(p).is_some_and(|k| self.what[k] == What::Ground || around(k).filter(|m| self.what[*m] == What::Ground).count() > 2)
    }

    pub fn what_at(&self, p: P) -> What {
        self.cell(p).map_or(What::Unknown, |k| self.what[k])
    }

    /// How far what stands there rises over the ground.
    pub fn over_at(&self, p: P) -> f32 {
        self.cell(p).filter(|k| self.cells[*k].when > 0 && self.ground[*k].is_finite()).map_or(0.0, |k| self.cells[k].top - self.ground[k])
    }

    /// The part of the squares within so many metres that somebody has looked at.
    pub fn known_about(&self, at: P, reach: f32) -> f32 {
        let (mut n, mut known) = (0, 0);
        let r = (reach / CELL_M) as i32;
        for (a, b) in (-r..=r).step_by(2).flat_map(|a| (-r..=r).step_by(2).map(move |b| (a, b))).filter(|(a, b)| a * a + b * b <= r * r) {
            n += 1;
            known += i32::from(self.what_at([at[0] + a as f32 * CELL_M, at[1] + b as f32 * CELL_M]) != What::Unknown);
        }
        known as f32 / n.max(1) as f32
    }

    /// How deep a place lies under the ground four metres about it: in a dip one lies hidden.
    pub fn dip(&self, at: P) -> Option<f32> {
        let about: Vec<f32> = (0..8).filter_map(|k| { let w = k as f32 * std::f32::consts::FRAC_PI_4; self.ground_at([at[0] + 4.0 * w.sin(), at[1] + 4.0 * w.cos()]) }).collect();
        // Out of a dip nothing leads down on two sides across from each other; the lowest of its rims is what hides.
        let here = self.ground_at(at)?;
        (about.len() == 8).then(|| (0..4).map(|k| about[k].min(about[k + 4])).fold(f32::INFINITY, f32::min).min(about.iter().sum::<f32>() / 8.0) - here)
    }

    /// What stands there as the player keeps such things: what he can get behind. Bushes are none.
    pub fn places(&self, now: u64) -> Vec<Place> {
        let mut out = Vec::new();
        for t in &self.things {
            let across = [t.along[1], -t.along[0]];
            match t.kind {
                Kind::House => {
                    let half = t.half.map(|h| (h - EAVES).max(1.0));
                    let corner = |a: f32, b: f32| [t.middle[0] + t.along[0] * a * half[0] + across[0] * b * half[1], t.middle[1] + t.along[1] * a * half[0] + across[1] * b * half[1]];
                    for ends in [[corner(-1.0, 1.0), corner(1.0, 1.0)], [corner(-1.0, -1.0), corner(1.0, -1.0)], [corner(1.0, -1.0), corner(1.0, 1.0)], [corner(-1.0, -1.0), corner(-1.0, 1.0)]] {
                        out.push(Place::from_above([(ends[0][0] + ends[1][0]) / 2.0, (ends[0][1] + ends[1][1]) / 2.0], far(ends[0], ends[1]) / 2.0, Some(ends), 2.6, t.wrong, now));
                    }
                }
                Kind::Rock if t.high > 1.0 => out.push(Place::from_above(t.middle, (t.half[0] + t.half[1]) / 2.0, None, t.high, t.wrong, now)),
                Kind::Tree => out.push(Place::from_above(t.middle, 0.3, None, 2.4, t.wrong, now)),
                _ => {}
            }
        }
        out
    }

    /// What lies between two places, by the map alone.
    pub fn line(&self, a: [f32; 3], b: [f32; 3]) -> Line {
        let long = (b[0] - a[0]).hypot(b[2] - a[2]);
        let n = (long / (CELL_M * 0.5)).ceil().max(1.0) as usize;
        let (mut unknown, mut by) = (0, None);
        for k in 1..n {
            let t = k as f32 / n as f32;
            let p = [a[0] + (b[0] - a[0]) * t, a[2] + (b[2] - a[2]) * t];
            let y = a[1] + (b[1] - a[1]) * t;
            let Some(c) = self.cell(p).filter(|c| self.ground[*c].is_finite()) else { unknown += 1; continue };
            let (ground, top) = (self.ground[c], self.cells[c].top);
            if y < ground - 0.1 {
                by = Some((What::Ground, p, ground - y));
                break;
            }
            let stops = match self.what[c] {
                What::Hard | What::Bush => y < top,
                What::Crown => y < top && y > ground + UNDER_LEAVES,
                _ => false,
            };
            // Nobody is hidden by what he stands in himself, nor by what he looks out of.
            if stops && t * long > 0.6 && (1.0 - t) * long > 0.6 {
                by = Some((self.what[c], p, top - y));
                break;
            }
            unknown += usize::from(self.what[c] == What::Unknown);
        }
        Line { by, unknown: unknown as f32 / n as f32 }
    }

    fn eye_at(&self, p: P, high: f32) -> [f32; 3] {
        [p[0], self.ground_at(p).unwrap_or(0.0) + high, p[1]]
    }

    /// Whether one who stands at `a` sees the chest of one who stands at `b`, and what hides him if not.
    pub fn sees(&self, a: P, b: P) -> Line {
        self.line(self.eye_at(a, EYE), self.eye_at(b, CHEST))
    }

    /// Seen from `me`: by how many metres he would have to step aside to be seen, to the right more than nothing. None: not within `reach`.
    pub fn beside_its_edge(&self, me: P, him: P, reach: f32) -> Option<f32> {
        let d = far(me, him).max(0.1);
        let right = [(him[1] - me[1]) / d, -(him[0] - me[0]) / d];
        (0..=(reach / 0.25) as i32).flat_map(|k| [k as f32 * 0.25, k as f32 * -0.25]).find(|s| self.sees(me, [him[0] + right[0] * s, him[1] + right[1] * s]).by.is_none())
    }

    /// Whether feet pass there.
    fn passes(&self, p: P) -> bool {
        match self.what_at(p) { What::Hard => false, What::Crown => !self.things.iter().any(|t| t.kind == Kind::Tree && far(t.middle, p) < 0.6), _ => true }
    }

    /// The nearest place within `reach` from which he can be seen.
    pub fn from_where(&self, me: P, him: P, reach: f32) -> Option<P> {
        let r = reach as i32;
        let mut all: Vec<P> = (-r..=r).flat_map(|a| (-r..=r).map(move |b| (a, b))).filter(|(a, b)| a * a + b * b <= r * r).map(|(a, b)| [me[0] + a as f32, me[1] + b as f32]).collect();
        all.sort_by(|a, b| far(*a, me).total_cmp(&far(*b, me)));
        all.into_iter().find(|p| self.passes(*p) && self.what_at(*p) != What::Unknown && self.sees(*p, him).by.is_none())
    }

    /// A way from `me` to where he comes into sight at between `near.0` and `near.1` metres, on which what stands between stays between as long as it can. Its
    /// last piece ends where he is seen; the place before it is still hidden. None: there is no such way within eighty metres.
    pub fn way_round(&self, me: P, him: P, near: (f32, f32)) -> Option<Vec<P>> {
        // Squares of a metre are enough for feet.
        const M: usize = N / 2;
        let node = |p: P| { let (i, j) = ((p[0] - self.from[0]), (p[1] - self.from[1])); (i >= 0.0 && j >= 0.0 && i < M as f32 && j < M as f32).then(|| j as usize * M + i as usize) };
        let at = |k: usize| [self.from[0] + (k % M) as f32 + 0.5, self.from[1] + (k / M) as f32 + 0.5];
        let (begin, _) = (node(me)?, node(him)?);
        let his_eye = self.eye_at(him, EYE);
        // 0 not asked, 1 he sees it, 2 he does not, 3 no feet pass.
        let mut is = vec![0u8; M * M];
        let mut cost = vec![f32::INFINITY; M * M];
        let mut came = vec![u32::MAX; M * M];
        let mut heap = BinaryHeap::new();
        cost[begin] = 0.0;
        heap.push((std::cmp::Reverse((0.0f32).to_bits()), begin));
        let ask = |is: &mut Vec<u8>, k: usize| {
            if is[k] == 0 {
                let p = at(k);
                let free = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)].iter().all(|(a, b)| self.passes([p[0] + a, p[1] + b]));
                is[k] = if !free { 3 } else if self.line(his_eye, self.eye_at(p, CHEST)).by.is_none() { 1 } else { 2 };
            }
            is[k]
        };
        let mut best = None;
        while let Some((std::cmp::Reverse(bits), k)) = heap.pop() {
            let here = f32::from_bits(bits);
            if here > cost[k] {
                continue;
            }
            let p = at(k);
            let his = far(p, him);
            if ask(&mut is, k) == 1 && his > near.0 && his < near.1 && self.what_at(p) != What::Unknown {
                best = Some(k);
                break;
            }
            let (x, y) = ((k % M) as i32, (k / M) as i32);
            for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))).filter(|m| *m != (0, 0)) {
                let (x, y) = (x + a, y + b);
                if x < 0 || y < 0 || x >= M as i32 || y >= M as i32 {
                    continue;
                }
                let m = y as usize * M + x as usize;
                let q = at(m);
                if far(q, me) > 80.0 || ask(&mut is, m) == 3 {
                    continue;
                }
                let long = (a as f32).hypot(b as f32);
                // In his sight every metre is dear, the nearer to him the dearer; where nobody has looked there may be anything.
                let dear = if is[m] == 1 { 5.0 + 60.0 / far(q, him).max(6.0) } else { 1.0 } + if self.what_at(q) == What::Unknown { 0.8 } else { 0.0 } + if far(q, him) < near.0 { 6.0 } else { 0.0 };
                let all = here + long * dear;
                if all < cost[m] {
                    (cost[m], came[m]) = (all, k as u32);
                    heap.push((std::cmp::Reverse(all.to_bits()), m));
                }
            }
        }
        let mut k = best?;
        let mut way = vec![at(k)];
        while came[k] != u32::MAX {
            k = came[k] as usize;
            way.push(at(k));
        }
        way.reverse();
        Some(self.straightened(&way, his_eye))
    }

    /// The same with its turns only, as long as a straight piece is free and no more in his sight than the turns were.
    fn straightened(&self, way: &[P], his_eye: [f32; 3]) -> Vec<P> {
        let hidden = |p: P| self.line(his_eye, self.eye_at(p, CHEST)).by.is_some();
        let free = |a: P, b: P| { let n = (far(a, b) / 0.5).ceil().max(1.0) as usize; (1..=n).all(|k| { let t = k as f32 / n as f32; let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]; self.passes(p) && (hidden(p) || !hidden(a) || k == n) }) };
        let (mut out, mut from) = (vec![way[0]], 0);
        while from + 1 < way.len() {
            let to = (from + 1..way.len().min(from + 15)).rev().find(|k| free(way[from], way[*k])).unwrap_or(from + 1);
            out.push(way[to]);
            from = to;
        }
        out
    }

    /// Where somebody in the picture stands: where the line of sight through his feet meets the ground of this map, and how far off he himself is by the twin
    /// cameras, which see him at one moment; and how far off the ground beside his feet is by a pair of the flight, for that does not walk, and from far off it is
    /// known many times better so than he is by the twins. Where the map knows nothing the ground is taken to lie as high as `level`.
    pub fn stands(&self, cam: &AirCam, s: &Spotted, twins: Option<&Depth>, flight: Option<&Depth>, off: P, level: f32) -> Option<Fix> {
        let way = from_air::ray(cam, s.x, s.low);
        let eye = [cam.at[0] + off[0], cam.at[1], cam.at[2] + off[1]];
        let at = |t: f32| [eye[0] + way[0] * t, eye[1] + way[1] * t, eye[2] + way[2] * t];
        let (mut t, mut known) = (1.5f32, true);
        while t < 130.0 {
            let p = at(t);
            let ground = self.ground_at([p[0], p[2]]);
            if p[1] <= ground.unwrap_or(level) + 0.05 {
                known = self.is_seen([p[0], p[2]]);
                break;
            }
            t += 0.15;
        }
        let falls = (-way[1]).max(0.03);
        // A point of the picture more or less, and how well the ground is known. Where nobody has looked it is a guess, and on a slope one that is many metres
        // beside: he was taken to stand 17 to 24 m too near so.
        let by_ray = (t < 130.0).then(|| (t, (t / cam.focal + if known { 0.35 } else { 0.5 + 0.12 * t }) / falls));
        let by_twins = twins.and_then(|d| {
            let (x, rows) = ((s.x / 2.0) as usize, (s.top / 2.0) as usize..=(s.low / 2.0) as usize);
            let mut all: Vec<f32> = rows.flat_map(|y| [x, x + 1].map(|x| (x, y))).filter(|(x, y)| *x < 512 && *y < 288).filter_map(|(x, y)| d.metres(x, y)).collect();
            all.sort_by(f32::total_cmp);
            // His points are nearer than the ground behind him.
            (all.len() >= 4).then(|| all[all.len() * 2 / 5]).map(|m| (m, d.wrong_at(m) * 1.2 + 0.3))
        });
        let by_feet = flight.and_then(|d| {
            let (x, y) = ((s.x / 2.0) as i32, (s.low / 2.0) as i32);
            let him = ((s.low - s.top) / 4.0) as i32 + 2;
            let mut all: Vec<f32> = (0..3).flat_map(|n| (0..12).flat_map(move |k| [(x + him + k, y + n), (x - him - k, y + n)])).filter(|(x, y)| *x >= 0 && *y >= 0 && *x < 512 && *y < 288).filter_map(|(x, y)| d.metres(x as usize, y as usize)).collect();
            all.sort_by(f32::total_cmp);
            // Nearly all of it at one distance: else something stands beside him, or a ledge.
            let (n, m) = (all.len(), *all.get(all.len() / 2)?);
            let spread = all[n * 3 / 4] - all[n / 4];
            (n >= 12).then(|| (m, d.wrong_at(m) * 1.2 + 0.3 + spread + 1.5 * m / cam.focal / falls))
        });
        // What is known better goes first; a worse one that says something quite different from it is not heard, but for the twins: those see himself.
        let by_ray = match (by_ray, by_feet) {
            (Some(a), Some(b)) => Some(if a.1 < b.1 { a } else { b }),
            (a, b) => b.or(a),
        };
        let (t, wrong) = match (by_ray, by_twins) {
            (Some(a), Some(b)) if (a.0 - b.0).abs() < 2.0 * (a.1 + b.1) => { let (u, v) = (1.0 / (a.1 * a.1), 1.0 / (b.1 * b.1)); ((a.0 * u + b.0 * v) / (u + v), (1.0 / (u + v)).sqrt()) }
            // They disagree: his feet are hidden and the ray goes on behind him, or the ground is not where the map has it. The two cameras see himself.
            (Some(_), Some(b)) => (b.0, b.1 * 1.5),
            (Some(a), None) | (None, Some(a)) => a,
            (None, None) => return None,
        };
        let p = at(t);
        Some(Fix { at: [p[0], p[2]], y: p[1], wrong: wrong * way[0].hypot(way[2]) + t / cam.focal })
    }
}

fn around(k: usize) -> impl Iterator<Item = usize> {
    let (x, y) = ((k % N) as i32, (k / N) as i32);
    (-1..=1).flat_map(move |b| (-1..=1).map(move |a| (x + a, y + b))).filter(move |(a, b)| (*a, *b) != (x, y) && *a >= 0 && *b >= 0 && *a < N as i32 && *b < N as i32).map(|(a, b)| b as usize * N + a as usize)
}

/// Somebody the camera saw more than once.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Somebody {
    pub at: P,
    pub y: f32,
    pub wrong: f32,
    /// When he was seen last, in how many looks, and how he goes, metres a second.
    pub seen: u64,
    pub looks: u32,
    pub goes: P,
    /// He was watched long enough to say how he goes: two looks close together say nothing of it.
    pub paced: bool,
    /// By how much that pace may be wrong: a place known to half a metre walks by itself from look to look.
    pub pace_wrong: f32,
    first: (P, u64, f32),
}

/// Nobody runs faster.
const FASTEST: f32 = 7.0;

impl Somebody {
    /// Where he is by now if he goes on, for eight seconds at most; and how well that is known.
    pub fn by_now(&self, now: u64) -> (P, f32) {
        let s = now.saturating_sub(self.seen) as f32 / 30.0;
        let on = s.min(8.0);
        ([self.at[0] + self.goes[0] * on, self.at[1] + self.goes[1] * on], self.wrong + s * if self.stands_still() { 0.5 } else { 1.8 })
    }

    pub fn stands_still(&self) -> bool {
        self.paced && self.goes[0].hypot(self.goes[1]) < 0.7 + self.pace_wrong.min(1.5)
    }
}

/// Puts a look to what was known of those the camera saw: who is where somebody could have got to is he.
pub fn follows(known: &mut Vec<Somebody>, news: &[Fix], now: u64) {
    // Who has not been seen for half a minute is somewhere else.
    known.retain(|k| now < k.seen + 900);
    let mut taken = vec![false; known.len()];
    for f in news {
        let s = |k: &Somebody| now.saturating_sub(k.seen) as f32 / 30.0;
        let near = known.iter().enumerate().filter(|(i, k)| !taken[*i] && far(k.by_now(now).0, f.at) < FASTEST * s(k).min(4.0) + k.wrong + f.wrong + 0.5).min_by(|a, b| far(a.1.by_now(now).0, f.at).total_cmp(&far(b.1.by_now(now).0, f.at))).map(|(i, _)| i);
        match near {
            Some(i) => {
                taken[i] = true;
                let k = &mut known[i];
                // From where he was first seen, or two and a half seconds ago: two looks close together say nothing of how he goes.
                // The first looks, before the ground under him was known, may be metres beside him: a pace from there would be theirs and not his.
                if f.wrong < 0.5 * k.first.2 {
                    k.first = (f.at, now, f.wrong);
                }
                let long = now.saturating_sub(k.first.1) as f32 / 30.0;
                if long > 0.7 {
                    k.paced = true;
                    // A good part of the error is the same in both looks.
                    k.pace_wrong = 0.6 * k.first.2.hypot(f.wrong) / long;
                    k.goes = [(f.at[0] - k.first.0[0]) / long, (f.at[1] - k.first.0[1]) / long];
                    if long > 2.5 {
                        k.first = (f.at, now, f.wrong);
                    }
                }
                // What is known better weighs more, and the older less.
                let (old, new) = (1.0 / (k.by_now(now).1.powi(2) + 0.01), 1.0 / (f.wrong.powi(2) + 0.01));
                let was = k.by_now(now).0;
                k.at = [(was[0] * old + f.at[0] * new) / (old + new), (was[1] * old + f.at[1] * new) / (old + new)];
                (k.y, k.wrong, k.seen, k.looks) = (f.y, (1.0 / (old + new)).sqrt().max(0.3), now, k.looks + 1);
            }
            None => {
                known.push(Somebody { at: f.at, y: f.y, wrong: f.wrong, seen: now, looks: 1, goes: [0.0; 2], paced: false, pace_wrong: 9.0, first: (f.at, now, f.wrong) });
                taken.push(true);
            }
        }
    }
}

#[cfg(test)]
pub(super) fn tests_house() -> Above {
    tests::a_house()
}

#[cfg(test)]
pub(super) fn tests_low_wall() -> Above {
    tests::something_as_high(1.9)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flat ground all seen, and a house of eight by six metres north of the middle.
    pub(super) fn a_house() -> Above {
        something_as_high(4.0)
    }

    pub(super) fn something_as_high(high: f32) -> Above {
        let mut m = Above::about([0.0; 2]);
        for k in 0..N * N {
            let p = m.middle(k);
            let top = if (p[0]).abs() < 4.0 && (p[1] - 20.0).abs() < 3.0 { high } else { 0.0 };
            m.cells[k] = Cell { top, low: top, wrong: 0.1, green: 0.0, when: 1, agree: 5 };
        }
        m.sorts(true);
        m
    }

    #[test]
    fn a_house_is_a_box_with_four_walls_and_a_flat_roof() {
        let m = a_house();
        let h = m.things.iter().find(|t| t.kind == Kind::House).expect("it stands there");
        assert!(far(h.middle, [0.0, 20.0]) < 0.3 && h.flat && (h.high - 4.0).abs() < 0.3, "{h:?}");
        assert!((h.half[0] - 4.0).abs() < 0.4 && (h.half[1] - 3.0).abs() < 0.4, "{h:?}");
        let walls = m.places(1);
        assert_eq!(walls.iter().filter(|p| p.wall.is_some()).count(), 4);
    }

    #[test]
    fn who_stands_behind_the_house_is_hidden_by_something_hard_and_comes_out_at_its_edge() {
        let m = a_house();
        let (me, him) = ([0.0, 0.0], [0.0, 30.0]);
        assert!(matches!(m.sees(me, him).by, Some((What::Hard, _, _))));
        assert!(m.sees(me, [0.0, 10.0]).by.is_none());
        let edge = m.beside_its_edge(me, him, 10.0).unwrap();
        // The corner at 4 m aside and 17 m away stands before 7 m aside at 30.
        assert!((6.0..8.0).contains(&edge.abs()), "{edge}");
        let from = m.from_where(me, him, 15.0).unwrap();
        assert!(m.sees(from, him).by.is_none() && far(from, me) < 15.0, "{from:?}");
    }

    #[test]
    fn the_way_round_stays_hidden_until_its_last_piece() {
        let m = a_house();
        let (me, him) = ([0.0, 8.0], [0.0, 32.0]);
        let way = m.way_round(me, him, (8.0, 48.0)).expect("there is one");
        assert!(m.sees(*way.last().unwrap(), him).by.is_none(), "{way:?}");
        assert!(way[..way.len() - 1].iter().all(|p| m.sees(him, *p).by.is_some()), "{way:?}");
    }

    /// The land falls away where nobody has looked yet: the line of sight alone would have him far too near, and says so.
    #[test]
    fn over_ground_nobody_has_seen_his_place_is_said_to_be_unsure() {
        let mut m = Above::about([0.0; 2]);
        for k in 0..N * N {
            if m.middle(k)[1] < 10.0 {
                m.cells[k] = Cell { top: 0.0, low: 0.0, wrong: 0.1, green: 0.0, when: 1, agree: 5 };
            }
        }
        m.sorts(true);
        let cam = AirCam { at: [0.0, 15.0, -10.0], yaw: 0.0, tilt: -0.6, focal: 512.0, tube: 0 };
        // He stands at 40 m and eight metres lower.
        let him = [0.0, -8.0, 40.0];
        let (x, y, _) = from_air::point_of(&cam, him).unwrap();
        let fix = m.stands(&cam, &Spotted { x, y: y - 8.0, top: y - 16.0, low: y }, None, None, [0.0; 2], 0.0).unwrap();
        assert!(far(fix.at, [0.0, 40.0]) < 2.0 * fix.wrong && fix.wrong > 5.0, "{fix:?}");
        // And by the ground he has seen it is right.
        let (x, y, _) = from_air::point_of(&cam, [2.0, 0.0, 6.0]).unwrap();
        let fix = m.stands(&cam, &Spotted { x, y: y - 20.0, top: y - 40.0, low: y }, None, None, [0.0; 2], 0.0).unwrap();
        assert!(far(fix.at, [2.0, 6.0]) < 0.5 && fix.wrong < 1.5, "{fix:?}");
    }

    #[test]
    fn nobody_has_looked_means_nothing_is_said() {
        let m = Above::about([0.0; 2]);
        assert_eq!((m.ground_at([3.0, 3.0]), m.what_at([3.0, 3.0]), m.dip([3.0, 3.0])), (None, What::Unknown, None));
        let line = m.sees([0.0; 2], [0.0, 30.0]);
        assert!(line.by.is_none() && line.unknown > 0.95, "{line:?}");
    }

    #[test]
    fn a_hollow_is_as_deep_as_it_is() {
        let mut m = Above::about([0.0; 2]);
        for k in 0..N * N {
            let d = far(m.middle(k), [0.0; 2]);
            let y = -(1.0 - (d / 3.5).min(1.0));
            m.cells[k] = Cell { top: y, low: y, wrong: 0.1, green: 0.0, when: 1, agree: 5 };
        }
        m.sorts(true);
        assert!(m.dip([0.0; 2]).is_some_and(|d| (0.7..1.1).contains(&d)), "{:?}", m.dip([0.0; 2]));
        assert!(m.dip([20.0, 0.0]).is_some_and(|d| d.abs() < 0.1));
    }

    #[test]
    fn two_looks_close_together_do_not_say_that_he_stands_still() {
        let fix = |x: f32| Fix { at: [x, 0.0], y: 0.0, wrong: 0.5 };
        let mut known = Vec::new();
        follows(&mut known, &[fix(0.0)], 0);
        follows(&mut known, &[fix(1.6)], 12);
        assert!(known.len() == 1 && !known[0].paced && !known[0].stands_still());
        follows(&mut known, &[fix(4.0)], 30);
        assert!(!known[0].stands_still(), "{known:?}");
        assert!(known.len() == 1 && known[0].paced && (known[0].goes[0] - 4.0).abs() < 0.5, "{known:?}");
        follows(&mut known, &[fix(60.0)], 42);
        assert_eq!(known.len(), 2, "nobody runs that fast: another one");
    }
}
