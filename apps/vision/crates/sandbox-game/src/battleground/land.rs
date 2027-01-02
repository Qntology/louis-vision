//! The ground of the island: hills, a sea around it, rivers with bridges, villages on level ground, a big camp in the
//! middle, forests, and roads between the villages. Made anew from every seed; no real or published map is copied.

use sandbox_world::rng::{fbm, Rng};
use serde::Serialize;

/// The sea and the rivers stand at height 0.
pub const WATER: f32 = 0.0;
/// Deeper than this one swims.
pub const SWIM_DEPTH: f32 = 1.2;
const CELL: f32 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cover {
    Field,
    Forest,
    Sand,
    Road,
    Village,
}

/// A place with houses.
#[derive(Clone, Copy, Debug)]
pub struct Village {
    pub x: f32,
    pub z: f32,
    pub r: f32,
}

#[derive(Clone, Debug)]
pub struct Land {
    pub size: f32,
    n: usize,
    heights: Vec<f32>,
    cover: Vec<Cover>,
    pub villages: Vec<Village>,
    /// Side of the squares it is kept in.
    cell: f32,
    /// The kinds of the trees that were planted one by one, by the place of their stem: see [`Land::kind_of_tree`].
    kinds: std::collections::HashMap<(i32, i32), u8>,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Distance from a point to the way between two others, and how far along it.
fn beside(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> (f32, f32) {
    let (dx, dz) = (b.0 - a.0, b.1 - a.1);
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dz) / (dx * dx + dz * dz).max(1e-6)).clamp(0.0, 1.0);
    ((p.0 - a.0 - dx * t).hypot(p.1 - a.1 - dz * t), t)
}

impl Land {
    pub fn flat(size: f32) -> Self {
        let n = (size / CELL).ceil() as usize + 1;
        Land { size, n, heights: vec![1.0; n * n], cover: vec![Cover::Field; n * n], villages: Vec::new(), cell: CELL, kinds: Default::default() }
    }

    /// The same with nothing that grows: what a works stands on.
    pub(super) fn paved(size: f32) -> Self {
        let flat = Land::flat(size);
        Land { cover: vec![Cover::Road; flat.cover.len()], ..flat }
    }

    /// Land under the slabs of a raid: as low as what is paved, and where a meadow was asked for it rises through them. Its squares are as wide as a step, so that it
    /// ends where the slab beside it begins.
    pub(super) fn laid(size: f32, seed: u64, meadows: &[super::foundry::Meadow], trees: &[super::foundry::Tree]) -> Self {
        let cell = 1.0;
        let n = (size / cell).ceil() as usize + 1;
        let mut land = Land { size, n, heights: vec![1.0; n * n], cover: vec![Cover::Road; n * n], villages: Vec::new(), cell, kinds: Default::default() };
        for m in meadows {
            land.each_in((m.lo[0], m.lo[1], m.hi[0], m.hi[1]), |x, z, h, cover| {
                if x < m.lo[0] - 0.01 || z < m.lo[1] - 0.01 || x > m.hi[0] + 0.01 || z > m.hi[1] + 0.01 {
                    return;
                }
                // Level at its edges, where somebody steps onto it from a road; a bank rises from there as steeply as one can walk.
                let edge = (0..2).filter(|k| !m.open[*k]).map(|k| { let v = [x, z][k]; (v - m.lo[k]).min(m.hi[k] - v) }).fold(f32::INFINITY, f32::min);
                let broad = (m.rise.abs() * 2.2).max(4.0);
                let uneven = 0.45 * (fbm(seed ^ 0x6d65, x / 11.0, z / 11.0, 3) - 0.45) * smooth(edge / 3.0);
                let bank = m.rise * smooth(edge / broad) * if m.rise < 0.0 { 1.0 } else { (0.8 + 0.5 * (fbm(seed ^ 0x6e65, x / 23.0, z / 23.0, 2) - 0.3)).min(1.0) };
                *h = super::foundry::GROUND - 0.02 + bank + uneven;
                *cover = m.cover;
            });
        }
        land.kinds = trees.iter().map(|t| (Land::stem(t.at[0], t.at[1]), t.kind as u8)).collect();
        land
    }

    fn stem(x: f32, z: f32) -> (i32, i32) {
        ((x * 4.0).round() as i32, (z * 4.0).round() as i32)
    }

    /// Which tree was planted here, if they were planted one by one (green.rs: the number of its crown).
    pub fn kind_of_tree(&self, x: f32, z: f32) -> Option<u32> {
        if self.kinds.is_empty() { None } else { self.kinds.get(&Land::stem(x, z)).map(|k| u32::from(*k)) }
    }

    pub(super) fn is_planted(&self) -> bool {
        !self.kinds.is_empty()
    }

    pub(super) fn cell(&self) -> f32 {
        self.cell
    }

    pub fn new(seed: u64, size: f32, rng: &mut Rng) -> Self {
        let mut land = Land::flat(size);
        let n = land.n;
        let scale = size / 800.0;
        // Hills and rivers do not grow with the island beyond this; there are more of them.
        let broad = scale.clamp(0.4, 1.6);
        let river: Vec<(f32, f32)> = {
            // From one side to the other, with bends.
            let (across, bend, shift) = (rng.below(2) == 0, rng.range_f32(0.08, 0.16), rng.range_f32(0.0, 6.0));
            let middle = if rng.below(2) == 0 { rng.range_f32(0.27, 0.36) } else { rng.range_f32(0.64, 0.73) };
            (0..=40).map(|i| i as f32 / 40.0).map(|t| (t * size, (middle + bend * (t * 7.0 + shift).sin()) * size)).map(|(a, b)| if across { (a, b) } else { (b, a) }).collect()
        };
        let river_width = 11.0 * scale.clamp(0.5, 2.5);
        for j in 0..n {
            for i in 0..n {
                let (x, z) = (i as f32 * CELL, j as f32 * CELL);
                let hills = fbm(seed ^ 0x68, x / (150.0 * broad), z / (150.0 * broad), 4);
                let shore = x.min(z).min(size - x).min(size - z) / size;
                let mut h = 2.5 + ((hills - 0.42) * 95.0 * scale.min(1.0)).max(-1.0);
                h = -5.0 + (h + 5.0) * smooth(shore / 0.09 + (hills - 0.5) * 0.7) * smooth(shore / 0.035);
                let off = river.windows(2).map(|w| beside((x, z), w[0], w[1]).0).fold(f32::INFINITY, f32::min);
                h = -2.6 + (h + 2.6) * smooth((off - river_width * 0.5) / (river_width * 2.2));
                land.heights[j * n + i] = h;
            }
        }
        // The camp in the middle and villages apart from each other, on dry ground.
        let wanted = 1 + ((size * size / 42_000.0) as usize).min(75);
        for tries in 0..if size > 2000.0 { 6000 } else { 600 } {
            if land.villages.len() >= wanted {
                break;
            }
            let camp = land.villages.is_empty();
            let near = if camp { 0.5 - 0.0004 * tries as f32 } else { 0.1 };
            let (x, z) = (rng.range_f32(near * size, (1.0 - near) * size), rng.range_f32(near * size, (1.0 - near) * size));
            let r = if camp { 58.0 } else { rng.range_f32(22.0, 38.0) } * scale.clamp(0.4, 1.0);
            let dry = [(0.0, 0.0), (r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)].iter().all(|(a, b)| land.height(x + a * 0.8, z + b * 0.8) > 1.2);
            if dry && land.villages.iter().all(|v| (v.x - x).hypot(v.z - z) > v.r + r + 25.0 * scale) {
                land.villages.push(Village { x, z, r });
            }
        }
        for v in land.villages.clone() {
            let level = land.height(v.x, v.z).clamp(1.5, 14.0);
            let near = (v.x - v.r - 30.0, v.z - v.r - 30.0, v.x + v.r + 30.0, v.z + v.r + 30.0);
            land.each_in(near, |x, z, h, cover| {
                let far = (x - v.x).hypot(z - v.z) - v.r;
                *h = level + (*h - level) * smooth(far / 28.0);
                if far < 0.0 {
                    *cover = Cover::Village;
                }
            });
        }
        // Every village has a road to the nearest one named before it; where water is in the way it is a bridge.
        for (i, v) in land.villages.clone().iter().enumerate().skip(1) {
            let to = land.villages[..i].iter().min_by(|a, b| (a.x - v.x).hypot(a.z - v.z).total_cmp(&(b.x - v.x).hypot(b.z - v.z))).copied().expect("one came before");
            let (h0, h1) = (land.height(v.x, v.z), land.height(to.x, to.z));
            let near = (v.x.min(to.x) - 5.0, v.z.min(to.z) - 5.0, v.x.max(to.x) + 5.0, v.z.max(to.z) + 5.0);
            land.each_in(near, |x, z, h, cover| {
                let (off, t) = beside((x, z), (v.x, v.z), (to.x, to.z));
                let even = h0 + (h1 - h0) * t;
                if off < 4.5 {
                    *h = (*h * 0.5 + even * 0.5).max(1.0);
                    *cover = if *cover == Cover::Village { Cover::Village } else { Cover::Road };
                }
            });
        }
        land.each(|x, z, h, cover| {
            if *cover == Cover::Field {
                if *h < 1.1 {
                    *cover = Cover::Sand;
                } else if fbm(seed ^ 0x77, x / 70.0, z / 70.0, 2) > 0.53 {
                    *cover = Cover::Forest;
                }
            }
        });
        land
    }

    fn each(&mut self, change: impl FnMut(f32, f32, &mut f32, &mut Cover)) {
        self.each_in((0.0, 0.0, self.size + self.cell, self.size + self.cell), change);
    }

    /// The same between two corners: x and z of the one, x and z of the other.
    fn each_in(&mut self, (x0, z0, x1, z1): (f32, f32, f32, f32), mut change: impl FnMut(f32, f32, &mut f32, &mut Cover)) {
        let cell = self.cell;
        let part = |a: f32, b: f32| (a / cell).floor().max(0.0) as usize..((b / cell).ceil().max(0.0) as usize + 1).min(self.n);
        let (across, along) = (part(x0, x1), part(z0, z1));
        for j in along {
            for i in across.clone() {
                let k = j * self.n + i;
                change(i as f32 * cell, j as f32 * cell, &mut self.heights[k], &mut self.cover[k]);
            }
        }
    }

    /// Height of the ground, under water too. Outside the island the sea bed.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let last = (self.n - 1) as f32 - 1e-3;
        if x < -40.0 || z < -40.0 || x > self.size + 40.0 || z > self.size + 40.0 {
            return -5.0;
        }
        let (a, b) = ((x / self.cell).clamp(0.0, last), (z / self.cell).clamp(0.0, last));
        let (i, j) = (a as usize, b as usize);
        let (u, v) = (a - i as f32, b - j as f32);
        let k = j * self.n + i;
        let h = &self.heights;
        (h[k] * (1.0 - u) + h[k + 1] * u) * (1.0 - v) + (h[k + self.n] * (1.0 - u) + h[k + self.n + 1] * u) * v
    }

    /// What one sees from above: the ground or the water over it.
    pub fn surface(&self, x: f32, z: f32) -> f32 {
        self.height(x, z).max(WATER)
    }

    /// A rise as wide as said on both sides, for tests.
    #[cfg(test)]
    pub fn raise(&mut self, x: f32, z: f32, wide: f32, by: f32) {
        self.each_in((x - wide, z - wide, x + wide, z + wide), |_, _, h, _| *h += by);
    }

    pub fn cover(&self, x: f32, z: f32) -> Cover {
        let at = |v: f32| ((v / self.cell).round().max(0.0) as usize).min(self.n - 1);
        self.cover[at(z) * self.n + at(x)]
    }

    pub fn swims(&self, x: f32, z: f32) -> bool {
        self.height(x, z) < WATER - SWIM_DEPTH
    }

    /// Distance at which a ray goes into the ground or the water, at most `reach`.
    pub fn first_ground(&self, o: [f32; 3], d: [f32; 3], reach: f32) -> f32 {
        let (mut t, mut before) = (0.6f32, 0.0f32);
        loop {
            let at = t.min(reach);
            if o[1] + d[1] * at < self.surface(o[0] + d[0] * at, o[2] + d[2] * at) {
                return (before + at) / 2.0;
            }
            if t >= reach {
                return reach;
            }
            before = at;
            t += 1.0 + t * 0.01;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_island_has_hills_water_villages_and_dry_roads() {
        for seed in 0..12 {
            let land = Land::new(seed, 800.0, &mut Rng::new(seed));
            let heights: Vec<f32> = (0..200).flat_map(|i| (0..200).map(move |j| (i as f32 * 4.0, j as f32 * 4.0))).map(|(x, z)| land.height(x, z)).collect();
            let part = |f: &dyn Fn(&f32) -> bool| heights.iter().filter(|h| f(h)).count() as f32 / heights.len() as f32;
            assert!(part(&|h| *h < 0.0) > 0.08 && part(&|h| *h < 0.0) < 0.5, "seed {seed}: {} under water", part(&|h| *h < 0.0));
            assert!(part(&|h| *h > 10.0) > 0.05, "seed {seed}: no hills");
            assert!(land.villages.len() >= 6, "seed {seed}: {} villages", land.villages.len());
            assert!(land.villages.iter().all(|v| land.height(v.x, v.z) > 1.0));
            assert!([(2.0, 2.0), (798.0, 400.0)].iter().all(|(x, z)| land.height(*x, *z) < 0.0), "seed {seed}: no sea at the edge");
            // One can walk from every village to another without swimming.
            for (i, v) in land.villages.iter().enumerate().skip(1) {
                let to = land.villages[..i].iter().min_by(|a, b| (a.x - v.x).hypot(a.z - v.z).total_cmp(&(b.x - v.x).hypot(b.z - v.z))).unwrap();
                for k in 0..=100 {
                    let t = k as f32 / 100.0;
                    let (x, z) = (v.x + (to.x - v.x) * t, v.z + (to.z - v.z) * t);
                    assert!(!land.swims(x, z), "seed {seed}: the road from village {i} is under water");
                }
            }
        }
    }

    #[test]
    fn a_look_down_meets_the_ground_and_a_hill_hides_what_is_behind() {
        let mut land = Land::flat(200.0);
        let t = land.first_ground([50.0, 3.0, 50.0], [0.0, -0.6, 0.8], 100.0);
        assert!((t - 2.0 / 0.6).abs() < 1.0, "{t}");
        land.each(|_, z, h, _| *h = if (90.0..110.0).contains(&z) { 9.0 } else { 1.0 });
        assert!(land.first_ground([50.0, 2.6, 50.0], [0.0, 0.0, 1.0], 100.0) < 45.0);
    }
}

#[cfg(test)]
mod meadows {
    use super::super::foundry::{Kind, Meadow, Tree, GROUND, UNDER};
    use super::*;

    #[test]
    fn a_meadow_rises_through_the_slabs_and_ends_where_it_was_asked_to() {
        let m = |lo: [f32; 2], hi: [f32; 2], cover, rise| Meadow { lo, hi, cover, rise, open: [false, false] };
        let trees = [Tree { at: [12.25, 14.5], kind: Kind::Spruce, high: 9.0 }];
        let land = Land::laid(96.0, 3, &[m([10.0, 10.0], [40.0, 50.0], Cover::Field, 2.0), m([50.0, 10.0], [80.0, 50.0], Cover::Sand, -5.5)], &trees);
        assert!(land.height(5.0, 5.0) == UNDER && land.height(45.0, 30.0) == UNDER, "under a slab it is deep");
        assert!((land.height(10.0, 30.0) - GROUND).abs() < 0.1 && (land.height(40.0, 30.0) - GROUND).abs() < 0.1, "one steps onto it without a step");
        assert!(land.height(25.0, 30.0) > GROUND + 1.0 && land.height(65.0, 30.0) < WATER, "{} {}", land.height(25.0, 30.0), land.height(65.0, 30.0));
        assert!(land.cover(25.0, 30.0) == Cover::Field && land.cover(45.0, 30.0) == Cover::Road);
        // Never steeper than feet go.
        let steep = (10..40).map(|x| (land.height(x as f32 + 1.0, 30.0) - land.height(x as f32, 30.0)).abs()).fold(0.0, f32::max);
        assert!(steep < 0.9, "{steep}");
        let [stem, _] = trees[0].blocks(GROUND);
        assert!(land.kind_of_tree((stem.lo[0] + stem.hi[0]) / 2.0, (stem.lo[1] + stem.hi[1]) / 2.0) == Some(5) && land.kind_of_tree(20.0, 20.0).is_none());
    }
}
