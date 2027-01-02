//! What grows between the trees: bushes one can stand behind or crouch in, and grass that hides who lies in it. It hides and does not
//! protect: rounds and feet go through it.
//!
//! What is drawn and what hides come from the same shapes, so nobody is seen by a bot who is not in its picture, and the other way
//! round. Who has just fired is shown through leaves and grass to both. How thick and how high things grow is ours; no number of another game is in it.

use sandbox_world::rng::{hash2, Rng};

use super::land::{Cover, Land};
use super::world::{walk_cells, Block, Solid, CELL};

/// Farther than this no blade of grass is drawn, and none hides: who lies there lies in the open for a scope. In the game this island
/// is like nobody official says how far it is; players name 50 to 300 m and the two who measured about 100. Assumed.
pub const GRASS_FAR: f32 = 100.0;
/// The outer tenth of a bush is ragged: one sees through it.
const DENSE: f32 = 0.9;
/// So many metres of leaves, or of grass, and nothing is seen behind them.
const LEAVES_M: f32 = 0.35;
const BLADES_M: f32 = 1.2;

#[derive(Clone, Copy, Debug)]
pub struct Plant {
    pub x: f32,
    pub z: f32,
    /// The ground at its foot.
    pub y: f32,
    pub r: f32,
    pub high: f32,
}

impl Plant {
    /// The middle of the shape and half its height: an egg that stands a little in the ground.
    pub fn egg(&self) -> (f32, f32) {
        (self.y + self.high * 0.45, self.high * 0.55)
    }

    pub fn holds(&self, p: [f32; 3]) -> bool {
        let (y, half) = self.egg();
        ((p[0] - self.x).powi(2) + (p[2] - self.z).powi(2)) / (self.r * self.r) + ((p[1] - y) / half).powi(2) < 1.0
    }

    /// Metres of the way from `a` to `b` inside of its dense part.
    fn on_the_way(&self, a: [f32; 3], b: [f32; 3]) -> f32 {
        let (y, half) = self.egg();
        let (r, half) = (self.r * DENSE, half * DENSE);
        let from = [(a[0] - self.x) / r, (a[1] - y) / half, (a[2] - self.z) / r];
        let d = [(b[0] - a[0]) / r, (b[1] - a[1]) / half, (b[2] - a[2]) / r];
        let dot = |p: [f32; 3], q: [f32; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
        let (dd, fd, ff) = (dot(d, d).max(1e-9), dot(from, d), dot(from, from) - 1.0);
        let under = fd * fd - dd * ff;
        if under <= 0.0 {
            return 0.0;
        }
        let (s, e) = (((-fd - under.sqrt()) / dd).clamp(0.0, 1.0), ((-fd + under.sqrt()) / dd).clamp(0.0, 1.0));
        (e - s) * ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt()
    }
}

/// Which crown a tree has: 0 round, 1 pointed in tiers, 2 fronds; with `close` also 3 slender and 4 a flat roof of leaves on bare branches.
pub fn crown_of(land: &Land, b: &Block, close: bool) -> u32 {
    let (x, z) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0);
    if let Some(kind) = land.kind_of_tree(x, z) {
        return kind;
    }
    if close {
        let (dice, high) = (hash2(17, (x * 8.0) as i32, (z * 8.0) as i32) % 100, land.height(x, z));
        return match land.cover(x, z) {
            Cover::Sand => 2,
            _ if high < 4.0 && dice < 24 => 2,
            _ if high > 13.0 && dice < 34 => 1,
            Cover::Forest => [0, 3, 4, 2][usize::from(dice >= 56) + usize::from(dice >= 86) + usize::from(dice >= 96)],
            _ => [0, 4, 2, 3][usize::from(dice >= 50) + usize::from(dice >= 74) + usize::from(dice >= 86)],
        };
    }
    if land.cover(x, z) == Cover::Sand { 2 } else { u32::from(hash2(17, b.lo[0] as i32, b.lo[1] as i32) & 3 == 0) }
}

/// Whether there are leaves in a crown so far from its middle line (0 to 1 of its half width) and so high (-1 to 1 of its half height).
/// `clump`: 0 to 1, how full they are just there.
pub fn leaves_at(shape: u32, u: f32, up: f32, clump: f32) -> bool {
    match shape {
        // Wide below and pointed above, in tiers.
        1 | 5 => {
            let t = (1.0 - up) / 2.0;
            up.abs() < 1.0 && u.abs() < t * (0.72 + 0.28 * (t * 4.0).fract()) + 0.05
        }
        // Fronds that hang down from the top.
        2 => {
            let hangs = 0.75 - 1.3 * u * u;
            up < hangs + 0.22 && up > hangs - 0.25 - 0.5 * clump * u.abs()
        }
        7 => false,
        _ => u * u + up * up < 0.8 + 0.2 * clump,
    }
}

/// Small dice for what grows: always the same for the same place.
pub struct Dice(u64);

impl Dice {
    pub fn at(seed: u64, x: f32, z: f32) -> Self {
        Dice(hash2(seed, (x * 16.0).floor() as i32, (z * 16.0).floor() as i32) | 1)
    }

    /// 0 to 1.
    pub fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(0x1405_7b7e_f767_814f);
        ((self.0 ^ self.0 >> 29) >> 32 & 0xff_ffff) as f32 / 16_777_216.0
    }

    pub fn within(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next()
    }
}

/// A cluster of leaves of a crown, with `close`: its middle, half its width and half its height.
#[derive(Clone, Copy, Debug)]
pub struct Part {
    pub at: [f32; 3],
    pub r: f32,
    pub v: f32,
}

/// A frond of a palm: where to it points (one long over the ground), how it hangs, and its length in metres.
#[derive(Clone, Copy, Debug)]
pub struct Frond {
    pub way: [f32; 2],
    pub hangs: usize,
    pub long: f32,
}

/// How far out, how much up and how much down again the three ages of a frond go, in lengths: young, grown and old.
pub const HANGS: [[f32; 3]; 3] = [[0.72, 1.15, 0.62], [0.98, 0.62, 0.92], [0.66, 0.12, 0.98]];
pub const FRONDS: usize = 17;

/// The heart of a palm, from which its fronds go: a little beside the foot, for its trunk is bent.
pub fn heart(b: &Block) -> [f32; 3] {
    let (x, z) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0);
    let mut dice = Dice::at(23, x, z);
    let (way, off) = (dice.within(0.0, std::f32::consts::TAU), dice.within(0.35, 1.2));
    [x + way.sin() * off, b.y[0] + (b.y[1] - b.y[0]) * 0.6, z + way.cos() * off]
}

pub fn fronds(b: &Block) -> [Frond; FRONDS] {
    let (x, z) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0);
    let mut dice = Dice::at(24, x, z);
    let (first, r) = (dice.within(0.0, 6.0), (b.hi[0] - b.lo[0]) / 2.0 - 0.4);
    std::array::from_fn(|i| {
        let way = first + i as f32 * 2.4 + dice.within(-0.25, 0.25);
        Frond { way: [way.sin(), way.cos()], hangs: if i < 5 { 0 } else if i < 13 { 1 } else { 2 }, long: r * dice.within(0.85, 1.05) }
    })
}

/// The parts a broad crown falls into, each about its own bough: the middle of each and its radius. The first is the top.
pub fn lobes(b: &Block) -> [([f32; 3], f32); 5] {
    let (cx, cz, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
    let (middle, half) = ((b.y[0] + b.y[1]) / 2.0, (b.y[1] - b.y[0]) / 2.0);
    let mut dice = Dice::at(26, cx, cz);
    let first = dice.within(0.0, 6.0);
    std::array::from_fn(|i| {
        let way = first + i as f32 * 1.57 + dice.within(-0.4, 0.4);
        let (out, up, wide) = if i == 0 { (dice.within(0.05, 0.2), dice.within(0.3, 0.45), dice.within(0.5, 0.6)) } else { (dice.within(0.42, 0.58), dice.within(-0.42, 0.22), dice.within(0.38, 0.52)) };
        ([cx + way.sin() * out * r, middle + up * half, cz + way.cos() * out * r], wide * r)
    })
}

/// A round piece of wood: from where to where, and how thick at both ends.
#[derive(Clone, Copy, Debug)]
pub struct Wood {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub r: [f32; 2],
}

/// As high as this above the ground a trunk is as thick as the box one takes cover behind; over it, it tapers.
pub const COVER_M: f32 = 2.0;

/// The stem of a tree and its great limbs, from below, for the picture and for the rounds alike.
pub fn wood_of(shape: u32, trunk: &Block, crown: &Block, mut each: impl FnMut(Wood)) {
    let (x, z, r) = ((trunk.lo[0] + trunk.hi[0]) / 2.0, (trunk.lo[1] + trunk.hi[1]) / 2.0, (trunk.hi[0] - trunk.lo[0]) / 2.0);
    let (foot, top) = (trunk.y[0] + 0.6, crown.y[1]);
    let mut dice = Dice::at(28, x, z);
    let mut before = ([x, foot + 0.5, z], 1.1 * r);
    let mut to = |at: [f32; 3], by: f32| {
        each(Wood { a: before.0, b: at, r: [before.1, by * r] });
        before = (at, by * r);
    };
    to([x, foot + COVER_M, z], if matches!(shape, 1 | 5) { 0.96 } else { 1.0 });
    let from = foot + COVER_M;
    if shape == 2 {
        // Straight at the height of a man, then bent to its heart.
        let h = heart(crown);
        for (s, by) in [(0.3f32, 0.72), (0.65, 0.5), (1.0, 0.44)] {
            to([x + (h[0] - x) * s * s, from + (h[1] - from) * s, z + (h[2] - z) * s * s], by);
        }
        return;
    }
    let (kx, kz) = (x + dice.within(-0.12, 0.12), z + dice.within(-0.12, 0.12));
    if matches!(shape, 1 | 3 | 5) {
        let up = if shape != 3 { top - 0.25 } else { top - 0.12 * (top - from) };
        to([kx, from + (up - from) * 0.45, kz], 0.62);
        to([x, up, z], 0.14);
        return;
    }
    // Two or three great limbs leave it at different heights, and what is left goes on, thinner.
    let low = crown.y[0].max(from + 0.1);
    let fork = [low, low + (top - low) * dice.within(0.12, 0.24)];
    let ends: [[f32; 3]; 4] = if shape == 4 {
        let (r, way) = ((crown.hi[0] - crown.lo[0]) / 2.0, dice.within(0.0, 6.0));
        std::array::from_fn(|i| {
            let (way, out) = (way + i as f32 * 2.2, if i == 0 { 0.1 } else { 0.42 + 0.05 * i as f32 });
            [x + way.sin() * out * r, crown.y[0] + (top - crown.y[0]) * (0.84 - 0.05 * i as f32), z + way.cos() * out * r]
        })
    } else {
        let l = lobes(crown);
        std::array::from_fn(|i| l[i].0)
    };
    to([kx, fork[0], kz], 0.74);
    to([x, fork[1], z], 0.56);
    to(ends[0], 0.2);
    for (i, (from, by)) in [([kx, fork[0], kz], 0.55), ([x, fork[1], z], 0.46), ([kx, fork[0] - 0.12, kz], 0.4)].into_iter().enumerate() {
        let e = ends[i + 1];
        // Out first a little, then up.
        let half = [from[0] + (e[0] - from[0]) * 0.55, from[1] + (e[1] - from[1]) * 0.42, from[2] + (e[2] - from[2]) * 0.55];
        each(Wood { a: from, b: half, r: [by * r, by * 0.75 * r] });
        each(Wood { a: half, b: e, r: [by * 0.75 * r, by * 0.3 * r] });
    }
}

/// Where a way from `o` along `d` meets a round piece of wood.
fn meets_wood(o: [f32; 3], d: [f32; 3], w: &Wood) -> Option<f32> {
    let dot = |p: [f32; 3], q: [f32; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let less = |p: [f32; 3], q: [f32; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
    let (along, from) = (less(w.b, w.a), less(o, w.a));
    let (dd, aa, da, fd, fa) = (dot(d, d), dot(along, along).max(1e-9), dot(d, along), dot(from, d), dot(from, along));
    let even = dd * aa - da * da;
    let s = if even > 1e-6 { ((dd * fa - da * fd) / even).clamp(0.0, 1.0) } else { 0.5 };
    // The place on the way nearest to that one of the wood.
    let t = (s * da - fd) / dd;
    let off = [0, 1, 2].map(|k| from[k] + d[k] * t - along[k] * s);
    let (r, far) = (w.r[0] + (w.r[1] - w.r[0]) * s, dot(off, off));
    // A slanting way is longer inside of it.
    (far < r * r).then(|| t - ((r * r - far) / (even / (dd * aa)).max(0.05) / dd).sqrt()).filter(|t| *t > 0.0)
}

/// Where a round meets a trunk, whose box it enters after `near` metres: with `close` it is thinner over the head of a man.
pub fn meets_a_trunk(land: &Land, o: [f32; 3], d: [f32; 3], trunk: &Block, crown: &Block, near: f32) -> Option<f32> {
    let high = trunk.y[0] + 0.6 + COVER_M;
    if o[1] + d[1] * near <= high {
        return Some(near);
    }
    let mut first = f32::INFINITY;
    wood_of(crown_of(land, crown, true), trunk, crown, |w| first = first.min(meets_wood(o, d, &w).unwrap_or(first)));
    // Or it comes from above into the part that is as wide as the box.
    let down = (high - o[1]) / d[1];
    let there = |k: usize, c: usize| (trunk.lo[k]..=trunk.hi[k]).contains(&(o[c] + d[c] * down));
    if d[1] < 0.0 && there(0, 0) && there(1, 2) {
        first = first.min(down);
    }
    first.is_finite().then_some(first)
}

/// The clusters of leaves a crown is made of. What is drawn and what hides both come from here.
pub fn parts_of(shape: u32, b: &Block, mut each: impl FnMut(Part)) {
    let (cx, cz, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
    let (middle, half) = ((b.y[0] + b.y[1]) / 2.0, (b.y[1] - b.y[0]) / 2.0);
    let mut dice = Dice::at(25, cx, cz);
    let first = dice.within(0.0, 6.0);
    let part = |way: f32, out: f32, up: f32, wide: f32, high: f32| Part { at: [cx + way.sin() * out * r, middle + up * half, cz + way.cos() * out * r], r: wide * r, v: high * r };
    match shape {
        // Boughs in tiers, short ones above.
        1 => {
            for tier in 0..7 {
                let t = (tier as f32 + 0.35) / 7.0;
                for k in 0..if tier < 5 { 5 } else { 3 } {
                    let way = first + tier as f32 * 0.9 + k as f32 * std::f32::consts::TAU / if tier < 5 { 5.0 } else { 3.0 } + dice.within(-0.3, 0.3);
                    let wide = (1.0 - t) * 0.92 + 0.08;
                    each(part(way, wide * dice.within(0.42, 0.58), -0.92 + 1.86 * t + dice.within(-0.07, 0.07), wide * dice.within(0.4, 0.54), 0.13 + 0.1 * (1.0 - t)));
                }
            }
        }
        2 => {
            let (h, all) = (heart(b), fronds(b));
            each(Part { at: h, r: r * 0.2, v: r * 0.2 });
            for f in all {
                let [out, lift, drop] = HANGS[f.hangs];
                for s in [0.35f32, 0.62, 0.88] {
                    let along = s * out * f.long;
                    each(Part { at: [h[0] + f.way[0] * along, h[1] + (lift * s - drop * s * s) * f.long, h[2] + f.way[1] * along], r: f.long * 0.15, v: f.long * 0.15 });
                }
            }
        }
        // A spruce: many thin tiers that hang at their ends, wide apart below, and a top like a spear.
        5 => {
            for tier in 0..15 {
                let t = (tier as f32 + dice.within(0.0, 0.7)) / 15.0;
                let many = [6, 6, 6, 6, 5, 5, 5, 5, 4, 4, 4, 3, 3, 3, 2][tier];
                let wide = ((1.0 - t).powf(0.86) * dice.within(0.82, 1.08)).max(0.1);
                for k in 0..many {
                    let way = first + tier as f32 * 1.13 + k as f32 * std::f32::consts::TAU / many as f32 + dice.within(-0.28, 0.28);
                    let long = wide * dice.within(0.62, 1.12);
                    each(part(way, long * 0.52, -0.95 + 1.9 * t + dice.within(-0.05, 0.05), long * 0.54, 0.10 + 0.22 * (1.0 - t)));
                }
            }
        }
        // Clusters one over the other about a thin stem, with gaps.
        3 => {
            for k in 0..15 {
                let up = -0.88 + 1.74 * (k as f32 + dice.within(0.2, 0.8)) / 15.0;
                let slim = (1.0 - up * up * 0.72).max(0.1).sqrt();
                each(part(first + k as f32 * 2.4, 0.5 * slim, up, dice.within(0.38, 0.52) * (0.55 + 0.45 * slim), dice.within(0.38, 0.5) * (0.55 + 0.45 * slim)));
            }
        }
        // A flat roof.
        4 => {
            for k in 0..17 {
                let out = ((k as f32 + 0.5) / 17.0).sqrt() * 0.74;
                let wide = dice.within(0.24, 0.34);
                each(part(first + k as f32 * 2.4, out, 0.72 - 0.55 * out * out + dice.within(-0.14, 0.12), wide, wide * 0.62));
            }
        }
        // Clusters over every part of it, with sky between the parts.
        _ => {
            for (at, wide) in lobes(b) {
                let spin = dice.within(0.0, 6.0);
                for k in 0..5 {
                    let up = -0.35 + 0.33 * k as f32;
                    let (way, ring) = (spin + k as f32 * 2.4, (1.0 - up * up).max(0.0).sqrt() * 0.6);
                    let r = wide * dice.within(0.48, 0.68);
                    each(Part { at: [at[0] + way.sin() * ring * wide, (at[1] + up * 0.62 * wide).min(b.y[1] - r * 0.8), at[2] + way.cos() * ring * wide], r, v: r * 0.86 });
                }
            }
        }
    }
}

/// The box about all that is drawn of a crown: old fronds hang below its own box, boughs of a palm that leans stick out beside it. Looks and
/// rounds are asked about this one, so that what is drawn there also hides. Anything else stays as it is.
pub fn as_far_as_it_hangs(b: &Block) -> Block {
    if b.solid != Solid::Leaves {
        return *b;
    }
    Block { lo: b.lo.map(|v| v - HANGS_OUT), hi: b.hi.map(|v| v + HANGS_OUT), y: [b.y[0] - HANGS_DOWN, b.y[1] + HANGS_UP], solid: b.solid }
}

const HANGS_OUT: f32 = 1.0;
const HANGS_DOWN: f32 = 2.6;
const HANGS_UP: f32 = 1.5;

/// How wide a crown of a shape is beside the one of a bare island.
const WIDER: [f32; 5] = [1.65, 1.2, 2.1, 0.95, 1.9];

/// Gives every tree the width its kind has, unless a house is in the way. Before the grid is made: the box is what a round is asked about first.
pub fn fuller(land: &Land, blocks: &mut [Block]) {
    let square = |v: f32| (v / 16.0).floor() as i32;
    let mut walls: std::collections::HashMap<(i32, i32), Vec<Block>> = Default::default();
    for b in blocks.iter().filter(|b| !matches!(b.solid, Solid::Leaves | Solid::Trunk | Solid::Rock)) {
        for z in square(b.lo[1] - 5.0)..=square(b.hi[1] + 5.0) {
            for x in square(b.lo[0] - 5.0)..=square(b.hi[0] + 5.0) {
                walls.entry((x, z)).or_default().push(*b);
            }
        }
    }
    for b in blocks.iter_mut().filter(|b| b.solid == Solid::Leaves) {
        let (x, z, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
        let by = WIDER[crown_of(land, b, true) as usize];
        let near = walls.get(&(square(x), square(z)));
        let free = |r: f32| near.is_none_or(|w| w.iter().all(|w| w.lo[0] > x + r || w.hi[0] < x - r || w.lo[1] > z + r || w.hi[1] < z - r));
        let r = if by < 1.0 { r * by } else { [by, 1.0 + (by - 1.0) * 0.5, 1.0, 0.7].into_iter().map(|k| r * k).find(|r| free(*r)).unwrap_or(r * 0.5) };
        (b.lo, b.hi) = ([x - r, z - r], [x + r, z + r]);
    }
}

/// The first cluster on the way that is thick enough where it is passed.
fn meets_a_part(shape: u32, o: [f32; 3], d: [f32; 3], b: &Block, near: f32, reach: f32) -> Option<f32> {
    let mut first = reach;
    parts_of(shape, b, |p| {
        let (r, v) = (p.r * DENSE, p.v * DENSE);
        let from = [(o[0] - p.at[0]) / r, (o[1] - p.at[1]) / v, (o[2] - p.at[2]) / r];
        let way = [d[0] / r, d[1] / v, d[2] / r];
        let dot = |p: [f32; 3], q: [f32; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
        // Leaves stop no feet, so an eye can stand among them. It sees out between those about it, as out of a bush.
        if dot(from, from) < 1.0 {
            return;
        }
        let (dd, fd) = (dot(way, way).max(1e-9), dot(from, way));
        let under = fd * fd - dd * (dot(from, from) - 1.0);
        if under > 0.0 {
            let (s, e) = (((-fd - under.sqrt()) / dd).max(near), (-fd + under.sqrt()) / dd);
            if e - s > 0.35 * p.r && s < first {
                first = s;
            }
        }
    });
    (first < reach).then_some(first)
}

/// Where a look or a round from `o` along `d` meets the leaves of a crown, whose box it enters after `near` metres, or with `close` its great limbs.
pub fn meets_a_crown(land: &Land, o: [f32; 3], d: [f32; 3], b: &Block, near: f32, reach: f32, close: bool, trunk: Option<&Block>) -> Option<f32> {
    let shape = crown_of(land, b, close);
    if close {
        let mut first = meets_a_part(shape, o, d, b, near, reach).unwrap_or(reach);
        if let Some(trunk) = trunk {
            wood_of(shape, trunk, b, |w| first = first.min(meets_wood(o, d, &w).unwrap_or(first)));
        }
        return (first < reach).then_some(first);
    }
    let (cx, cz, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
    let (middle, half) = ((b.y[0] + b.y[1]) / 2.0, (b.y[1] - b.y[0]) / 2.0);
    // Through the box from side to side it is never farther than this.
    let through = 2.0 * (2.0 * r * r + half * half).sqrt();
    (0..=(through / 0.12) as u32).map(|k| near + k as f32 * 0.12).take_while(|t| *t < reach).find(|t| {
        let p = [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t];
        let u = (p[0] - cx).hypot(p[2] - cz) / r;
        u < 1.0 && leaves_at(shape, u, (p[1] - middle) / half, 0.5)
    })
}

#[derive(Debug)]
pub struct Green {
    seed: u64,
    pub plants: Vec<Plant>,
    pub grid: Vec<Vec<u32>>,
    cells: usize,
    /// Square metres under a roof, a bit each: nothing grows there.
    roofed: Vec<u64>,
    across: usize,
    /// Whether the grass is that of a closer look: thinner here and there, and lower towards sand and roads.
    close: bool,
}

impl Green {
    pub fn closer(self, close: bool) -> Self {
        Green { close, ..self }
    }

    /// With dice of its own: the island itself stays as it was.
    pub fn grow(seed: u64, land: &Land, blocks: &[Block], block_grid: &[Vec<u32>], cells: usize) -> Self {
        let mut dice = Rng::new(seed ^ 0x6772_6565_6e);
        let (mut plants, mut grid) = (Vec::new(), vec![Vec::new(); cells * cells]);
        let size = land.size;
        for _ in 0..(size * size / 70.0) as usize {
            let (x, z, what) = (dice.range_f32(3.0, size - 3.0), dice.range_f32(3.0, size - 3.0), dice.next_f32());
            let (r, high) = (dice.range_f32(0.6, 1.5), dice.range_f32(0.8, 1.9));
            let y = land.height(x, z);
            let chance = match land.cover(x, z) {
                _ if y < 0.5 => 0.0,
                Cover::Forest => 0.45,
                Cover::Field => 0.16,
                Cover::Village => 0.08,
                Cover::Sand => 0.03,
                Cover::Road => 0.0,
            };
            let cell = |v: f32| ((v / CELL).max(0.0) as usize).min(cells - 1);
            // Not into a house or a rock.
            let stands = |b: &Block| b.solid != Solid::Leaves && x > b.lo[0] - r && x < b.hi[0] + r && z > b.lo[1] - r && z < b.hi[1] + r;
            let free = || (cell(z - r)..=cell(z + r)).all(|cz| (cell(x - r)..=cell(x + r)).all(|cx| block_grid[cz * cells + cx].iter().all(|i| !stands(&blocks[*i as usize]))));
            if what >= chance || !free() {
                continue;
            }
            for cz in cell(z - r)..=cell(z + r) {
                for cx in cell(x - r)..=cell(x + r) {
                    grid[cz * cells + cx].push(plants.len() as u32);
                }
            }
            plants.push(Plant { x, z, y, r, high });
        }
        let across = size.ceil() as usize;
        let mut roofed = vec![0u64; across * across / 64 + 1];
        for b in blocks.iter().filter(|b| b.solid == Solid::Roof) {
            for z in b.lo[1].max(0.0) as usize..=(b.hi[1] as usize).min(across - 1) {
                for x in b.lo[0].max(0.0) as usize..=(b.hi[0] as usize).min(across - 1) {
                    roofed[(z * across + x) / 64] |= 1 << ((z * across + x) % 64);
                }
            }
        }
        Green { seed, plants, grid, cells, roofed, across, close: false }
    }

    /// For a drill: everything mown. Trees keep their crowns.
    pub(super) fn mown(&self) -> Self {
        Green { seed: self.seed, plants: Vec::new(), grid: vec![Vec::new(); self.grid.len()], cells: self.cells, roofed: vec![u64::MAX; self.roofed.len()], across: self.across, close: self.close }
    }

    fn under_a_roof(&self, x: f32, z: f32) -> bool {
        let (x, z) = (x.max(0.0) as usize, z.max(0.0) as usize);
        x < self.across && z < self.across && self.roofed[(z * self.across + x) / 64] >> ((z * self.across + x) % 64) & 1 == 1
    }

    /// How high the grass stands about a place, in patches. In public pictures from an eye near the ground the blades stand over it, and
    /// elsewhere they reach the knee; nobody has published a height, so these are assumed.
    pub fn grass(&self, land: &Land, x: f32, z: f32) -> f32 {
        let of = |cover: Cover| match cover {
            Cover::Field => (0.22, 0.85),
            Cover::Forest => (0.2, 0.8),
            Cover::Village => (0.0, 0.12),
            Cover::Sand | Cover::Road => (0.0, 0.0),
        };
        let (low, high) = if self.close {
            // It grows lower towards a road, not in steps of the squares the ground is kept in.
            let side = land.cell();
            let (u, v) = (x / side, z / side);
            let (iu, iv) = (u.floor(), v.floor());
            let c = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(a, b)| of(land.cover((iu + a) * side, (iv + b) * side)));
            if c.iter().all(|k| *k == c[0]) {
                c[0]
            } else {
                let (fu, fv) = (u - iu, v - iv);
                let w = [(1.0 - fu) * (1.0 - fv), fu * (1.0 - fv), (1.0 - fu) * fv, fu * fv];
                (0..4).fold((0.0, 0.0), |a, k| (a.0 + c[k].0 * w[k], a.1 + c[k].1 * w[k]))
            }
        } else {
            of(land.cover(x, z))
        };
        if high <= 0.0 {
            return 0.0;
        }
        if self.under_a_roof(x, z) {
            return 0.0;
        }
        let patch = |seed: u64, wide: f32| {
            let (u, v) = (x / wide, z / wide);
            let (iu, iv) = (u.floor(), v.floor());
            let at = |a: i32, b: i32| (hash2(self.seed ^ seed, iu as i32 + a, iv as i32 + b) & 255) as f32 / 255.0;
            let (fu, fv) = (u - iu, v - iv);
            let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
            mix(mix(at(0, 0), at(1, 0), fu), mix(at(0, 1), at(1, 1), fu), fv)
        };
        let grown = low + (high - low) * patch(21, 7.0);
        // Worn and bare in places of a step or two.
        if self.close { grown * (patch(22, 1.9) * 4.0 - 0.45).clamp(0.08, 1.0) } else { grown }
    }

    /// Whether leaves or grass hide `b` from an eye at `a`. Out of the bush one crouches in, one sees.
    pub fn hides(&self, land: &Land, a: [f32; 3], b: [f32; 3]) -> bool {
        let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
        let far = dx.hypot(dz);
        if far < 0.5 {
            return false;
        }
        let mut leaves = 0.0;
        let mut met: [u32; 8] = [u32::MAX; 8];
        let mut n = 0;
        walk_cells(&self.grid, self.cells, a[0], a[2], dx, dz, far, |ids, _| {
            for i in ids {
                if met.contains(i) {
                    continue;
                }
                let p = &self.plants[*i as usize];
                let long = if p.holds(a) { 0.0 } else { p.on_the_way(a, b) };
                if long > 0.0 {
                    met[n % 8] = *i;
                    n += 1;
                    leaves += long;
                }
            }
            leaves > LEAVES_M
        });
        if leaves > LEAVES_M {
            return true;
        }
        if far > GRASS_FAR {
            return false;
        }
        // Grass hides only where the look comes close to the ground: near him who stands low, or over a rise.
        let steps = (far / 0.4) as usize;
        let mut blades = 0.0;
        for k in 3..=steps {
            let t = k as f32 / steps.max(1) as f32;
            let (x, y, z) = (a[0] + dx * t, a[1] + (b[1] - a[1]) * t, a[2] + dz * t);
            if y - land.height(x, z) < 0.85 && y < land.height(x, z) + 0.95 * self.grass(land, x, z) {
                blades += 0.4;
                if blades > BLADES_M {
                    return true;
                }
            }
        }
        blades > BLADES_M
    }

    /// Bushes within `reach` of a place that hide somebody who crouches in them, the nearest first.
    pub fn near(&self, x: f32, z: f32, reach: f32) -> Vec<Plant> {
        let cell = |v: f32| ((v / CELL).max(0.0) as usize).min(self.cells - 1);
        let mut found: Vec<u32> = (cell(z - reach)..=cell(z + reach)).flat_map(|cz| (cell(x - reach)..=cell(x + reach)).flat_map(move |cx| self.grid[cz * self.cells + cx].iter().copied())).collect();
        found.sort_unstable();
        found.dedup();
        let far = |p: &Plant| (p.x - x).hypot(p.z - z);
        let mut found: Vec<Plant> = found.into_iter().map(|i| self.plants[i as usize]).filter(|p| p.high > 1.25 && p.r > 0.75 && far(p) < reach).collect();
        found.sort_by(|p, q| far(p).total_cmp(&far(q)));
        found
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn bare(plants: Vec<Plant>, close: bool) -> (Green, Land) {
        let cells = 20;
        let mut grid = vec![Vec::new(); cells * cells];
        for (i, p) in plants.iter().enumerate() {
            for cz in ((p.z - p.r) / CELL) as usize..=((p.z + p.r) / CELL) as usize {
                for cx in ((p.x - p.r) / CELL) as usize..=((p.x + p.r) / CELL) as usize {
                    grid[cz * cells + cx].push(i as u32);
                }
            }
        }
        (Green { seed: 3, plants, grid, cells, roofed: vec![0; 401], across: 160, close }, Land::flat(160.0))
    }

    #[test]
    fn a_bush_hides_who_crouches_in_it_and_he_sees_out() {
        for close in [false, true] {
            let ground = Land::flat(160.0).height(80.0, 80.0);
            let (g, land) = bare(vec![Plant { x: 80.0, z: 80.0, y: ground, r: 1.2, high: 1.5 }], close);
            let eye = [80.0, ground + 1.62, 50.0];
            let (crouched, head) = ([80.0, ground + 0.8, 80.0], [80.0, ground + 1.7, 80.0]);
            assert!(g.hides(&land, eye, crouched));
            assert!(!g.hides(&land, crouched, eye), "out of it he sees");
            assert!(!g.hides(&land, eye, head), "over it a head is seen");
            assert!(g.hides(&land, eye, [80.0, ground + 0.8, 90.0]), "and behind it");
            assert!(!g.hides(&land, eye, [84.0, ground + 1.3, 80.0]), "beside it nobody is hidden");
        }
    }

    #[test]
    fn grass_hides_who_lies_in_it_from_far_and_not_from_near() {
        for close in [false, true] {
            let (g, land) = bare(Vec::new(), close);
            // A place where it is high.
            let (x, z) = (0..4000).map(|k| (40.0 + (k % 60) as f32, 70.0 + (k / 60) as f32)).max_by(|p, q| g.grass(&land, p.0, p.1).total_cmp(&g.grass(&land, q.0, q.1))).unwrap();
            let y = land.height(x, z);
            assert!(g.grass(&land, x, z) > 0.35, "{}", g.grass(&land, x, z));
            assert!(g.hides(&land, [x, y + 1.62, z - 45.0], [x, y + 0.15, z]));
            // Where it stands highest one finds him two steps away.
            assert!(!g.hides(&land, [x, y + 1.62, z - 2.0], [x, y + 0.15, z]));
            assert!(!g.hides(&land, [x, y + 1.62, z - 45.0], [x, y + 1.3, z]), "who stands is seen");
        }
    }

    #[test]
    fn grass_on_a_rise_between_two_hides_as_well() {
        for close in [false, true] {
            let (g, mut land) = bare(Vec::new(), close);
            let (x, z) = (0..4000).map(|k| (40.0 + (k % 60) as f32, 70.0 + (k / 60) as f32)).max_by(|p, q| g.grass(&land, p.0, p.1).total_cmp(&g.grass(&land, q.0, q.1))).unwrap();
            let y = land.height(x, z);
            // Two who stand sixty metres apart, and halfway a rise as high as their chests.
            let (a, b) = ([x, y + 1.62, z - 30.0], [x, y + 1.62, z + 30.0]);
            assert!(!g.hides(&land, a, b));
            land.raise(x, z, 6.0, 1.3);
            assert!(g.hides(&land, a, b), "grass {}", g.grass(&land, x, z));
        }
    }

    #[test]
    fn a_look_goes_through_where_no_leaves_are_drawn() {
        let land = Land::flat(160.0);
        for (close, r) in [(false, 1.0), (true, 3.0)] {
            let b = Block { lo: [80.0 - r, 80.0 - r], hi: [80.0 + r, 80.0 + r], y: [4.0, 8.0], solid: Solid::Leaves };
            let through = |x: f32, y: f32| meets_a_crown(&land, [x, y, 60.0], [0.0, 0.0, 1.0], &b, 20.0 - r, 100.0, close, None).is_some();
            if close {
                // Its clusters have gaps, but not all the way up.
                assert!((0..12).filter(|k| through(80.0, 4.7 + 0.27 * *k as f32)).count() > 2);
            } else {
                assert!(through(80.0, 6.0 - if crown_of(&land, &b, false) == 2 { -1.5 } else { 0.5 }));
            }
            assert!(!through(80.0 + 0.95 * r, 7.8), "beside its top there is sky");
        }
    }

    #[test]
    fn who_stands_among_leaves_sees_and_shoots_out() {
        // Feet go through leaves with the closer look. In the middle of a cluster every round and every look ended at its muzzle (2026-12-30).
        let land = Land::flat(160.0);
        let b = Block { lo: [77.0, 77.0], hi: [83.0, 83.0], y: [4.0, 8.0], solid: Solid::Leaves };
        let (mut inside, mut stopped) = (Vec::new(), 0);
        parts_of(crown_of(&land, &b, true), &b, |p| inside.push(p.at));
        assert!(inside.len() > 3);
        for at in &inside {
            for d in [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 0.0, 0.0], [0.0, 0.0, -1.0]] {
                let met = meets_a_crown(&land, *at, d, &b, 0.0, 60.0, true, None);
                assert!(met.is_none_or(|t| t > 0.01), "{met:?}");
                // From outside the same cluster still stops it.
                let from = [at[0] - d[0] * 30.0, at[1], at[2] - d[2] * 30.0];
                stopped += u32::from(meets_a_crown(&land, from, d, &b, 0.0, 60.0, true, None).is_some());
            }
        }
        assert_eq!(stopped as usize, inside.len() * 4);
    }

    #[test]
    fn a_crown_hangs_nowhere_farther_than_a_look_is_asked_about() {
        let game = Battle::new(11, BattleConfig { size_m: 600.0, bots: 1, close: true, ..BattleConfig::default() });
        let (mut kinds, mut out) = ([0; 5], [0.0f32; 3]);
        for b in game.blocks.iter().filter(|b| b.solid == Solid::Leaves) {
            let shape = crown_of(&game.land, b, true);
            kinds[shape as usize] += 1;
            let all = as_far_as_it_hangs(b);
            parts_of(shape, b, |p| {
                let over = |at: f32, r: f32, lo: f32, hi: f32| (lo - at + r * DENSE).max(at + r * DENSE - hi);
                out[0] = out[0].max(over(p.at[0], p.r, all.lo[0], all.hi[0])).max(over(p.at[2], p.r, all.lo[1], all.hi[1]));
                out[1] = out[1].max(all.y[0] - p.at[1] + p.v * DENSE);
                out[2] = out[2].max(p.at[1] + p.v * DENSE - all.y[1]);
            });
        }
        assert!(kinds[2] > 5, "{kinds:?}");
        assert!(out.iter().all(|o| *o <= 0.0), "beyond it by {out:?} m to the side, below and above");
    }

    #[test]
    fn nothing_grows_in_a_house() {
        for close in [false, true] {
            let game = Battle::new(11, BattleConfig { size_m: 300.0, bots: 1, green: true, close, ..BattleConfig::default() });
            let green = game.green.clone().unwrap();
            for h in game.houses.iter() {
                let middle = ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
                assert_eq!(green.grass(&game.land, middle.0, middle.1), 0.0);
                assert!(green.near(middle.0, middle.1, 3.0).is_empty());
            }
        }
    }

    #[test]
    fn who_is_hidden_from_a_bot_is_not_in_a_picture_from_there_either() {
        for close in [false, true] {
            let mut game = Battle::new(11, BattleConfig { size_m: 300.0, bots: 1, green: true, close, real: true, ..BattleConfig::default() });
            let (mut agree, mut all, mut hidden) = (0, 0, 0);
            for k in 0..400u32 {
                let at = |s: u32| 40.0 + (hash2(9, k as i32, s as i32) % 2200) as f32 / 10.0;
                let (x, z) = (at(1), at(2));
                let way = at(3);
                let far = 8.0 + (k % 40) as f32;
                let (tx, tz) = (x + way.sin() * far, z + way.cos() * far);
                if game.land.height(x, z) < 0.6 || game.land.height(tx, tz) < 0.6 || !game.free(x, z) || !game.free(tx, tz) {
                    continue;
                }
                game.set_down(x, z, way);
                let y = game.land.surface(tx, tz);
                let him = &mut game.fighters[1];
                (him.x, him.y, him.z, him.stance) = (tx, y, tz, (k % 3) as usize);
                let (eye, head, chest) = (game.player().eye(), game.fighters[1].eye(), game.fighters[1].chest());
                if game.blocked(eye, chest) || game.blocked(eye, head) {
                    continue;
                }
                let green = game.green.clone().unwrap();
                let away = green.hides(&game.land, eye, chest) && green.hides(&game.land, eye, head);
                let points = super::super::view::View::of(&game).shown().iter().find(|s| s.0 == 1).map_or(0, |s| s.1);
                // Of the size he would have in the open.
                let whole = (super::super::view::focal() / far).powi(2) * [0.7, 0.45, 0.3][(k % 3) as usize];
                let seen = points as f32 / whole;
                all += 1;
                hidden += u32::from(away);
                agree += u32::from(if away { seen < 0.35 } else { seen > 0.08 });
            }
            assert!(all > 120 && hidden > 10, "{all} places, {hidden} hidden");
            assert!(agree * 100 >= all * 88, "{agree} of {all}, {hidden} hidden");
        }
    }
}
