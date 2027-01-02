//! Where one can walk in a room of a map of the raids, on the same squares as the ways of the bots (ways.rs), so that furniture can be asked before it is put down
//! whether it cuts something off: a door, a stair, something to search, or a part of the room. A plan has stairs and partitions that its houses do not know of; here
//! only what stands there counts.

use std::collections::HashMap;

use super::rooms::House;
use super::world::{Block, Solid, BODY_R};

const PART_M: f32 = super::ways::PART_M;
/// One steps up so much, and down as the bots do.
const LOW: f32 = 0.35;
const DROP: f32 = 0.62;
/// So few squares behind a table nobody misses.
const CORNER: usize = 4;

type Square = (i32, i32);
type Rect = ([f32; 2], [f32; 2]);

pub(super) struct Net {
    /// Every square one can stand on, and whether it must not be lost: in a doorway, on a stair, before something to search. And with which others it hangs together.
    squares: Vec<(Square, bool)>,
    links: Vec<Vec<u32>>,
    /// Places a body has to have room at.
    before: Vec<[f32; 2]>,
    /// What carries it: over the well of a stair nothing stands.
    ground: Vec<Rect>,
}

fn middle(s: Square) -> [f32; 2] {
    [(s.0 as f32 + 0.5) * PART_M, (s.1 as f32 + 0.5) * PART_M]
}

fn free_of(p: [f32; 2], (lo, hi): &Rect, r: f32) -> bool {
    let gap = [0, 1].map(|k| (lo[k] - p[k]).max(p[k] - hi[k]).max(0.0));
    gap[0].hypot(gap[1]) >= r
}

impl Net {
    pub(super) fn of(h: &House, floor: f32, near: &[Block], lies: &[[f32; 3]]) -> Self {
        let rect = |b: &Block| (b.lo, b.hi);
        let (tall, over) = (|b: &&Block| b.y[1] > floor + LOW && b.y[0] < floor + 1.7, |b: &&Block, up: f32| b.solid == Solid::Floor && b.y[1] > floor + up && b.y[0] < floor + 1.7);
        // Of a stair the first steps are ground: on them one begins to climb. The higher ones stand in the way, and the sides of those that reach over a knee.
        let stands: Vec<Rect> = near.iter().filter(|b| !matches!(b.solid, Solid::Door | Solid::Leaves | Solid::Floor)).filter(tall).chain(near.iter().filter(|b| over(b, 0.95))).map(rect).collect();
        let steps: Vec<Rect> = near.iter().filter(|b| over(b, DROP)).map(rect).collect();
        let floors: Vec<(Rect, f32)> = near.iter().filter(|b| b.y[1] <= floor + DROP && b.y[1] > floor - DROP).map(|b| (rect(b), b.y[1])).collect();
        let part = |v: f32| (v / PART_M).floor() as i32;
        let mut squares = HashMap::new();
        for x in part(h.lo[0] - 0.3)..=part(h.hi[0] + 0.3) {
            for z in part(h.lo[1] - 0.3)..=part(h.hi[1] + 0.3) {
                let p = middle((x, z));
                let on = floors.iter().filter(|f| !free_of(p, &f.0, 1e-4)).map(|f| f.1).fold(f32::NEG_INFINITY, f32::max);
                if on.is_finite() && stands.iter().all(|s| free_of(p, s, BODY_R)) && steps.iter().all(|s| free_of(p, s, 1e-4)) {
                    let outside = (0..2).any(|k| p[k] < h.lo[k] || p[k] > h.hi[k]);
                    squares.insert((x, z), outside || (on - floor).abs() > 0.08);
                }
            }
        }
        let before: Vec<[f32; 2]> = lies.iter().filter(|p| (p[1] - floor).abs() < 1.0 && (0..2).all(|k| p[k * 2] > h.lo[k] && p[k * 2] < h.hi[k])).map(|p| [p[0], p[2]]).filter(|p| stands.iter().all(|s| free_of(*p, s, BODY_R))).collect();
        for p in &before {
            if let Some(s) = squares.keys().copied().filter(|s| { let m = middle(*s); (m[0] - p[0]).hypot(m[1] - p[1]) < 1.0 }).min_by(|a, b| { let far = |s: &Square| { let m = middle(*s); (m[0] - p[0]).hypot(m[1] - p[1]) }; far(a).total_cmp(&far(b)).then(a.cmp(b)) }) {
                squares.insert(s, true);
            }
        }
        let mut squares: Vec<(Square, bool)> = squares.into_iter().collect();
        squares.sort_unstable();
        let number: HashMap<Square, u32> = squares.iter().enumerate().map(|(n, s)| (s.0, n as u32)).collect();
        let out = |m: [f32; 2]| (0..2).any(|k| m[k] < h.lo[k] || m[k] > h.hi[k]);
        let links = squares.iter().map(|(s, _)| {
            let p = middle(*s);
            let near: Vec<&Rect> = stands.iter().filter(|r| !free_of(p, r, BODY_R + PART_M)).collect();
            [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().filter_map(|(a, b)| number.get(&(s.0 + a, s.1 + b)).copied()).filter(|n| {
                let q = middle(squares[*n as usize].0);
                // Round the house by the outside is no way through the room.
                !(out(p) && out(q)) && between(p, q).all(|m| near.iter().all(|r| free_of(m, r, BODY_R)))
            }).collect()
        }).collect();
        let ground = floors.iter().filter(|f| (f.1 - floor).abs() < 0.12).map(|f| f.0).collect();
        Net { squares, links, before, ground }
    }

    /// Which squares hang together, when this stands there as well: for each the number of its part, none for those it covers.
    fn parts(&self, more: Option<&Rect>) -> (Vec<u32>, u32) {
        let at = |n: usize| middle(self.squares[n].0);
        let bars = |n: usize, far: f32| more.is_some_and(|r| !free_of(at(n), r, far));
        let (mut part, mut parts) = (vec![NONE; self.squares.len()], 0);
        for first in 0..self.squares.len() {
            if part[first] != NONE || bars(first, BODY_R) {
                continue;
            }
            part[first] = parts;
            let mut left = vec![first];
            while let Some(n) = left.pop() {
                let close = bars(n, BODY_R + PART_M);
                for next in self.links[n].iter().map(|n| *n as usize) {
                    if part[next] == NONE && (!close || !bars(next, BODY_R) && between(at(n), at(next)).all(|m| free_of(m, more.expect("something close"), BODY_R))) {
                        part[next] = parts;
                        left.push(next);
                    }
                }
            }
            parts += 1;
        }
        (part, parts)
    }

    /// Whether something may stand here. If so it stands there from now on.
    pub(super) fn leaves_the_ways(&mut self, lo: [f32; 2], hi: [f32; 2]) -> bool {
        let new = (lo, hi);
        let carried = |p: [f32; 2]| self.ground.iter().any(|g| !free_of(p, g, 1e-3));
        if !(0..=6).flat_map(|i| (0..=6).map(move |j| (i as f32 / 6.0, j as f32 / 6.0))).all(|(u, v)| carried([lo[0] + (hi[0] - lo[0]) * u, lo[1] + (hi[1] - lo[1]) * v])) {
            return false;
        }
        let covered = |s: Square| !free_of(middle(s), &new, BODY_R);
        if self.before.iter().any(|p| !free_of(*p, &new, BODY_R + 0.05)) || self.squares.iter().any(|(s, must)| *must && covered(*s)) {
            return false;
        }
        let ((was, _), (now, parts)) = (self.parts(None), self.parts(Some(&new)));
        // Of every part that hung together the largest piece that is left stays; the others have to be corners in which nothing is.
        let (mut size, mut kept, mut from) = (vec![0usize; parts as usize], vec![false; parts as usize], vec![NONE; parts as usize]);
        for (n, p) in now.iter().enumerate().filter(|(_, p)| **p != NONE) {
            size[*p as usize] += 1;
            kept[*p as usize] |= self.squares[n].1;
            from[*p as usize] = was[n];
        }
        let mut largest: HashMap<u32, usize> = HashMap::new();
        for p in 0..parts as usize {
            let best = largest.entry(from[p]).or_insert(p);
            if size[p] > size[*best] {
                *best = p;
            }
        }
        let whole = (0..parts as usize).all(|p| largest[&from[p]] == p || size[p] < CORNER && !kept[p]);
        if whole {
            for n in 0..self.squares.len() {
                let p = middle(self.squares[n].0);
                if free_of(p, &new, BODY_R + PART_M) {
                    continue;
                }
                let gone = covered(self.squares[n].0);
                let squares = &self.squares;
                self.links[n].retain(|m| { let q = squares[*m as usize].0; !gone && !covered(q) && between(p, middle(q)).all(|m| free_of(m, &new, BODY_R)) });
            }
            let left: Vec<bool> = self.squares.iter().map(|s| !covered(s.0)).collect();
            if left.iter().any(|l| !l) {
                let mut number = vec![NONE; left.len()];
                left.iter().enumerate().filter(|l| *l.1).enumerate().for_each(|(new, (old, _))| number[old] = new as u32);
                let mut keep = left.iter();
                self.squares.retain(|_| *keep.next().expect("one for each"));
                let mut keep = left.iter();
                self.links.retain(|_| *keep.next().expect("one for each"));
                self.links.iter_mut().flatten().for_each(|m| *m = number[*m as usize]);
            }
        }
        whole
    }
}

const NONE: u32 = u32::MAX;

/// The short steps from one place to the next.
fn between(p: [f32; 2], q: [f32; 2]) -> impl Iterator<Item = [f32; 2]> {
    (1..5).map(move |n| [0, 1].map(|k| p[k] + (q[k] - p[k]) * n as f32 / 5.0))
}

#[cfg(test)]
mod tests {
    use super::super::rooms::Works;
    use super::*;

    #[test]
    fn nothing_is_put_where_it_bars_a_way_and_a_corner_may_be_filled() {
        let h = House { lo: [10.0, 10.0], hi: [20.0, 14.0], floor: 1.0, storeys: 1, openings: Vec::new(), stairs: None, upper: None, works: Works::Lit };
        let floor = Block { lo: [0.0, 0.0], hi: [30.0, 30.0], y: [0.8, 1.0], solid: Solid::Floor };
        let wall = |lo: [f32; 2], hi: [f32; 2]| Block { lo, hi, y: [1.0, 4.0], solid: Solid::Wall };
        // A door at each end.
        let near = [wall([9.9, 9.9], [20.1, 10.1]), wall([9.9, 13.9], [20.1, 14.1]), wall([9.9, 9.9], [10.1, 11.2]), wall([9.9, 12.3], [10.1, 14.1]), wall([19.9, 9.9], [20.1, 11.2]), wall([19.9, 12.3], [20.1, 14.1])];
        // And a well in its north-west corner, with a stair that goes down in it.
        let ground = [Block { lo: [0.0, 0.0], hi: [30.0, 13.0], ..floor }, Block { lo: [13.0, 13.0], hi: [30.0, 30.0], ..floor }, Block { lo: [0.0, 13.0], hi: [10.0, 30.0], ..floor }];
        let near: Vec<Block> = ground.into_iter().chain(near).collect();
        let mut n = Net::of(&h, 1.0, &near, &[[18.0, 1.0, 13.2]]);
        assert!(!n.leaves_the_ways([14.0, 10.1], [14.6, 13.9]), "from wall to wall");
        assert!(!n.leaves_the_ways([17.8, 12.9], [18.2, 13.3]), "where somebody has to stand");
        assert!(!n.leaves_the_ways([10.3, 11.3], [10.9, 12.2]), "before the door");
        assert!(!n.leaves_the_ways([11.0, 12.9], [12.0, 13.8]), "over the well");
        assert!(n.leaves_the_ways([14.0, 10.1], [14.6, 12.4]), "one goes round it");
        assert!(!n.leaves_the_ways([14.0, 12.6], [14.6, 13.9]), "and not where the first has left the only way");
    }
}
