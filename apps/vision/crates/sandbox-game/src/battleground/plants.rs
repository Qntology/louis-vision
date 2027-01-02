//! How all that grows is drawn with `close`: small pictures of twigs, fronds and tufts, painted once by rule from fixed dice, and set up in the
//! world as flat cards, the way modern games plant their woods. Where they stand comes from green.rs, which also says what hides, so a picture
//! and the truth agree. Trunks and branches are round limbs between two places.
//!
//! Every card has its smaller copies, each point the mean of four: far leaves melt into their mean colour and nothing sparkles.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use rayon::prelude::*;
use sandbox_world::rng::hash2;

use super::green::{crown_of, fronds, heart, lobes, parts_of, wood_of, Dice, Green, Plant, GRASS_FAR, HANGS};
use super::land::{Cover, Land};
use super::look::Style;
use super::world::{Battle, Block, Solid, CELL};

/// Tufts stand one by one until here; from the first distance on the grass closes to a soft skin over the ground.
const SKIN_M: [f32; 2] = [14.0, 27.0];
/// Cells of the ground with a tuft each.
const TUFT_M: f32 = 0.43;
/// A camera higher over the ground than this sees no single blades any more.
const GRASS_TO_M: f32 = 10.0;
/// Behind the tufts stand clumps, small ones and then wide ones: the side of a cell with a clump each, and where they come up and go again.
const CLUMPS: [(f32, [f32; 4]); 2] = [(1.2, [12.0, 24.0, 42.0, 54.0]), (2.4, [40.0, 54.0, 84.0, 99.0])];
/// Farther than this a tree has no branches and fewer, bigger clusters.
const PLAIN_M: f32 = 75.0;
/// As far as anything is drawn.
const TREES_M: f32 = 320.0;
/// From here on trees fade into the haze.
const TREES_FADE_M: f32 = 285.0;

#[inline]
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

#[inline]
fn times(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] * b[k])
}

#[inline]
pub(super) fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The next whole number below, without the call that `floor` is on an old processor.
#[inline]
fn below(v: f32) -> i32 {
    v as i32 - i32::from(v < 0.0)
}

/// Smooth hills between 0 and 1, one metre wide. The dice are thrown once and looked up, which is several times cheaper than throwing them.
#[inline]
pub(super) fn hills(seed: u64, x: f32, z: f32) -> f32 {
    static DICE: OnceLock<Box<[u8; 1 << 16]>> = OnceLock::new();
    let dice = DICE.get_or_init(|| Box::new(std::array::from_fn(|i| (hash2(77, i as i32 & 255, i as i32 >> 8) & 255) as u8)));
    let (nx, nz) = (below(x), below(z));
    // Every seed looks at another part of the same sheet.
    let (ix, iz) = (nx.wrapping_add(seed as i32 * 41), nz.wrapping_add(seed as i32 * 97));
    let at = |a: i32, b: i32| f32::from(dice[usize::from(((iz.wrapping_add(b) & 255) << 8 | ix.wrapping_add(a) & 255) as u16)]);
    let (u, v) = (x - nx as f32, z - nz as f32);
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    ((at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v) / 255.0
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The small pictures.

/// One size of a small picture, upright line after line. A point is how much it covers, and, each times that: how light it is, and two more numbers.
/// For leaves they say which way the leaf looks (right, up); for grass how dry it is and how much of a flower.
pub(super) struct Size {
    pub w: usize,
    pub h: usize,
    pub points: Vec<[u8; 4]>,
    /// With `detailed` what every point is beside green: 128 the green of its kind, above that yellow and brown, below it young and dark. Else empty.
    pub hues: Vec<u8>,
}

pub(super) struct Tile {
    pub sizes: Vec<Size>,
}

pub(super) struct Canvas {
    pub(super) w: usize,
    pub(super) h: usize,
    /// What goes out on one side comes in on the other.
    pub(super) endless: bool,
    pub(super) points: Vec<[f32; 4]>,
    /// With `detailed`: everything is asked for in the points of the plain picture and painted in twice as many, with ribs and shadows (fine_leaves.rs).
    pub(super) fine: Option<super::fine_leaves::Fine>,
}

impl Canvas {
    pub(super) fn new(w: usize, h: usize) -> Self {
        Canvas { w, h, endless: false, points: vec![[0.0; 4]; w * h], fine: None }
    }

    /// The same picture, and with `fine` in more points.
    fn sheet(fine: bool, w: usize, h: usize) -> Self {
        if fine { super::fine_leaves::sheet(w, h) } else { Canvas::new(w, h) }
    }

    pub(super) fn lay(&mut self, x: i32, y: i32, cover: f32, [l, p, q]: [f32; 3]) {
        let (x, y) = if self.endless { (x.rem_euclid(self.w as i32), y.rem_euclid(self.h as i32)) } else { (x, y) };
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || cover <= 0.0 {
            return;
        }
        let a = cover.min(1.0);
        let point = &mut self.points[x as usize * self.h + y as usize];
        for (v, new) in point.iter_mut().zip([1.0, l.clamp(0.0, 1.0), p.clamp(0.0, 1.0), q.clamp(0.0, 1.0)]) {
            *v = *v * (1.0 - a) + new * a;
        }
    }

    /// A leaf from its stalk at `x`, `y` along `way` (0 is to the right, down is positive), with a rib in its middle and one half a little darker.
    pub(super) fn leaf(&mut self, (x, y): (f32, f32), way: f32, long: f32, wide: f32, [l, p, q]: [f32; 3]) {
        if self.fine.is_some() {
            return self.fine_leaf((x, y), way, long, wide, [l, p, q]);
        }
        let (c, s) = (way.cos(), way.sin());
        let reach = wide + 1.0;
        let (x1, y1) = (x + c * long, y + s * long);
        for px in (x.min(x1) - reach) as i32..=(x.max(x1) + reach) as i32 {
            for py in (y.min(y1) - reach) as i32..=(y.max(y1) + reach) as i32 {
                let (dx, dy) = (px as f32 + 0.5 - x, py as f32 + 0.5 - y);
                let (t, side) = ((dx * c + dy * s) / long, dy * c - dx * s);
                if !(0.0..=1.0).contains(&t) {
                    continue;
                }
                let half = wide * (t.powf(0.75) * std::f32::consts::PI).sin().max(0.0);
                let rib = if wide > 2.5 && side.abs() < 0.6 { 0.12 } else { 0.0 };
                self.lay(px, py, half - side.abs() + 0.5, [l * (1.0 + 0.09 * side.signum()) + rib - 0.1 * (1.0 - t), p, q]);
            }
        }
    }

    /// A line that grows thinner.
    pub(super) fn stroke(&mut self, a: (f32, f32), b: (f32, f32), wide: [f32; 2], from: [f32; 3], to: [f32; 3]) {
        if self.fine.is_some() {
            return self.fine_stroke(a, b, wide, from, to);
        }
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = (dx * dx + dy * dy).max(1e-6);
        let reach = wide[0].max(wide[1]) + 1.0;
        for px in (a.0.min(b.0) - reach) as i32..=(a.0.max(b.0) + reach) as i32 {
            for py in (a.1.min(b.1) - reach) as i32..=(a.1.max(b.1) + reach) as i32 {
                let (x, y) = (px as f32 + 0.5 - a.0, py as f32 + 0.5 - a.1);
                let t = ((x * dx + y * dy) / long).clamp(0.0, 1.0);
                let off = (x - dx * t).hypot(y - dy * t);
                let half = wide[0] + (wide[1] - wide[0]) * t;
                // Thinner than a point it covers less of it.
                self.lay(px, py, (half - off + 0.5).min(2.0 * half), mix(from, to, t));
            }
        }
    }

    pub(super) fn done(self) -> Tile {
        if self.fine.is_some() {
            return self.fine_done();
        }
        let mut sizes = Vec::new();
        let (mut w, mut h, mut points) = (self.w, self.h, self.points);
        loop {
            sizes.push(Size { w, h, hues: Vec::new(), points: points.iter().map(|p| p.map(|v| (v * 255.0 + 0.5) as u8)).collect() });
            if w == 1 && h == 1 {
                return Tile { sizes };
            }
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let mut next = vec![[0.0; 4]; nw * nh];
            for x in 0..nw {
                for y in 0..nh {
                    let four = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| points[(x * 2 + a).min(w - 1) * h + (y * 2 + b).min(h - 1)]);
                    next[x * nh + y] = std::array::from_fn(|k| four.iter().map(|p| p[k]).sum::<f32>() / 4.0);
                }
            }
            (w, h, points) = (nw, nh, next);
        }
    }
}

/// A cluster of leaves on some twigs, dark behind and below, light before and above. `many` leaves on `twigs`, so long and so wide (parts of the picture).
fn cluster(seed: u64, twigs: usize, many: usize, long: f32, slim: f32, fine: bool) -> Tile {
    const N: usize = 160;
    let mut dice = Dice::at(seed, 1.0, 1.0);
    let mut c = Canvas::sheet(fine, N, N);
    let half = N as f32 / 2.0;
    let twigs: Vec<(f32, f32, f32)> = (0..twigs)
        .map(|k| {
            let (way, out) = (k as f32 * 2.4 + dice.within(-0.4, 0.4), ((k as f32 + 0.5) / twigs as f32).sqrt() * 0.66);
            (way.cos() * out, way.sin() * out, dice.within(0.0, 1.0))
        })
        .collect();
    for (x, y, _) in &twigs {
        c.stroke((half, half), (half + x * half, half + y * half), [1.6, 0.7], [0.3, 0.5, 0.5], [0.35, 0.5, 0.5]);
    }
    for k in 0..many {
        let near = k as f32 / many as f32;
        // Twig after twig in front of each other, and mixed.
        let t = twigs[(k * 7 + (dice.next() * 3.0) as usize) % twigs.len()];
        let (way, off) = (dice.within(0.0, TAU), dice.next().sqrt() * 0.22);
        let (x, y) = (t.0 + way.cos() * off, t.1 + way.sin() * off);
        // Leaves point outward and hang a little.
        let points = (y + 0.25).atan2(x) + dice.within(-1.1, 1.1);
        let l = 0.36 + 0.34 * near + 0.16 * (t.2 - 0.5) - 0.16 * y + dice.within(-0.1, 0.12);
        let l = l + if dice.next() < 0.1 { 0.16 } else { 0.0 };
        let (p, q) = (0.5 + 0.42 * x + dice.within(-0.22, 0.22), 0.5 - 0.42 * y + dice.within(-0.22, 0.22));
        let long = long * dice.within(0.7, 1.25) * N as f32;
        c.leaf((half + x * half - points.cos() * long * 0.3, half + y * half - points.sin() * long * 0.3), points, long, long * slim, [l, p, q]);
    }
    c.done()
}

/// A bough of needles, thick in the middle, hanging at its ends.
fn needles(seed: u64, fine: bool) -> Tile {
    const N: usize = 160;
    let mut dice = Dice::at(seed, 2.0, 1.0);
    let mut c = Canvas::sheet(fine, N, N);
    let half = N as f32 / 2.0;
    for k in 0..950 {
        let near = k as f32 / 950.0;
        let side = dice.within(-1.0, 1.0);
        let x = side * side.abs().sqrt() * 0.8;
        let spine = -0.3 + 0.75 * x * x;
        let y = spine + dice.within(-0.35, 0.5) * (1.0 - 0.75 * x.abs());
        let way = std::f32::consts::FRAC_PI_2 - x * 0.9 + dice.within(-0.7, 0.7);
        let l = 0.32 + 0.36 * near - 0.2 * (y - spine) + dice.within(-0.1, 0.12);
        let (p, q) = (0.5 + 0.35 * x + dice.within(-0.15, 0.15), 0.72 - 0.4 * (y - spine));
        c.leaf((half + x * half, half + y * half), way, dice.within(10.0, 25.0) * (1.0 - 0.5 * x.abs()), 1.25, [l, p, q]);
    }
    c.done()
}

/// Long broad leaves from one foot, as of a banana or a wild ginger.
fn broad_leaves(seed: u64, fine: bool) -> Tile {
    const N: usize = 160;
    let mut dice = Dice::at(seed, 3.0, 1.0);
    let mut c = Canvas::sheet(fine, N, N);
    let half = N as f32 / 2.0;
    for k in 0..26 {
        let near = k as f32 / 26.0;
        let way = -std::f32::consts::FRAC_PI_2 + dice.within(-2.3, 2.3) * (0.4 + 0.6 * near);
        let long = dice.within(0.5, 0.82) * half;
        let foot = (half + dice.within(-0.16, 0.16) * half, half + dice.within(0.0, 0.3) * half);
        let l = 0.42 + 0.3 * near - 0.12 * way.sin() + dice.within(-0.08, 0.1);
        c.leaf(foot, way, long, long * dice.within(0.16, 0.24), [l, 0.5 + 0.35 * way.cos(), 0.55 - 0.3 * way.sin()]);
    }
    c.done()
}

/// What of a frond its picture holds, in lengths of it: from before its foot to its end, and from over it to below.
const FROND_BOX: [f32; 4] = [-0.1, 1.15, 0.78, -1.02];

/// A feathered frond seen from its side.
fn feather(seed: u64, hangs: usize, fine: bool) -> Tile {
    const W: usize = 224;
    let px = W as f32 / (FROND_BOX[1] - FROND_BOX[0]);
    let mut c = Canvas::sheet(fine, W, ((FROND_BOX[2] - FROND_BOX[3]) * px) as usize);
    let mut dice = Dice::at(seed, 4.0, 1.0);
    let [out, lift, drop] = HANGS[hangs];
    let at = |s: f32| ((s * out - FROND_BOX[0]) * px, (FROND_BOX[2] - lift * s + drop * s * s) * px);
    for far_side in [true, false] {
        for k in 0..74 {
            let s = 0.1 + 0.9 * (k as f32 + dice.within(0.0, 0.7)) / 74.0;
            let (x, y) = at(s);
            let (bx, by) = at(s + 0.01);
            let along = (by - y).atan2(bx - x);
            // The far row stands up behind the rib, the near one hangs from it.
            let way = if far_side { along - dice.within(0.45, 0.8) } else { along + dice.within(0.7, 1.15) + 0.25 * s };
            let long = 0.36 * px * (std::f32::consts::PI * (0.08 + 0.86 * s)).sin().powf(0.7) * dice.within(0.8, 1.1) * if far_side { 0.7 } else { 1.0 };
            let l = if far_side { 0.68 } else { 0.56 } + dice.within(-0.12, 0.12);
            c.leaf((x, y), way, long, 2.1, [l, 0.5, if far_side { 0.85 } else { 0.55 }]);
        }
    }
    for k in 0..24 {
        c.stroke(at(k as f32 / 24.0), at((k + 1) as f32 / 24.0), [1.9 - 0.05 * k as f32, 1.85 - 0.05 * k as f32], [0.8, 0.5, 0.7], [0.8, 0.5, 0.7]);
    }
    c.done()
}

/// The same coming towards the eye: an arch from above with leaflets to both sides.
fn feather_end_on(seed: u64, fine: bool) -> Tile {
    const W: usize = 128;
    let px = 224.0 / (FROND_BOX[1] - FROND_BOX[0]);
    let mut c = Canvas::sheet(fine, W, ((FROND_BOX[2] - FROND_BOX[3]) * px) as usize);
    let mut dice = Dice::at(seed, 5.0, 1.0);
    let [_, lift, drop] = HANGS[1];
    for k in 0..56 {
        let s = 0.15 + 0.85 * k as f32 / 56.0;
        let y = (FROND_BOX[2] - lift * s + drop * s * s) * px;
        for side in [-1.0f32, 1.0] {
            let way = std::f32::consts::FRAC_PI_2 - side * dice.within(0.55, 1.0);
            let long = 0.33 * px * (std::f32::consts::PI * (0.08 + 0.86 * s)).sin().powf(0.7) * dice.within(0.8, 1.1);
            c.leaf((W as f32 / 2.0 + side * 2.0, y), way, long, 2.1, [0.6 + dice.within(-0.14, 0.14), 0.5 + 0.3 * side, 0.7]);
        }
    }
    c.done()
}

/// How a tuft is made.
#[derive(Clone, Copy)]
struct Tuft {
    blades: usize,
    /// Half the width of a blade, in points.
    wide: f32,
    /// How far a tip leans, in parts of its height.
    leans: f32,
    dry: f32,
    ears: usize,
    flowers: usize,
    /// How light it is at its root.
    root: f32,
}

/// Points across and down the picture of a tuft.
const TUFT_PX: usize = 224;

/// Bent blades from one foot, thin at the tip, dark at the root.
fn tuft(seed: u64, how: Tuft, fine: bool) -> Tile {
    let n = TUFT_PX as f32;
    let mut dice = Dice::at(seed, 6.0, 1.0);
    let mut c = Canvas::sheet(fine, TUFT_PX, TUFT_PX);
    for k in 0..how.blades + how.ears + how.flowers {
        let near = k as f32 / how.blades as f32;
        let eared = (how.blades..how.blades + how.ears).contains(&k);
        let flower = k >= how.blades + how.ears;
        let foot = (dice.next() + dice.next() - 1.0) * 0.36;
        let high = if eared { dice.within(0.85, 0.98) } else if flower { dice.within(0.5, 0.92) } else { 0.98 * (0.32 + 0.68 * dice.next().powf(0.8)) };
        let leans = (foot * 0.7 + dice.within(-0.5, 0.5)) * how.leans * high * if eared || flower { 0.5 } else { 1.0 };
        let dry = if eared { 0.85 } else if dice.next() < how.dry { dice.within(0.6, 1.0) } else { dice.within(0.0, 0.3) };
        let light = 0.62 + 0.2 * near.min(1.0) + dice.within(-0.12, 0.16);
        // Some tips hang over.
        let hangs = if eared || flower { 0.0 } else { dice.next().powi(2) * 0.4 };
        // Seen from above a little, the feet of a tuft stand in a round and not in a row.
        let stands = if fine { 0.10 * (0.13 - foot * foot).max(0.0).sqrt() * (1.0 - 2.0 * near.fract()) + 0.036 } else { 0.0 };
        let at = |t: f32| (n * (0.5 + foot + leans * t * t), n * (1.0 - stands * (1.0 - t) - high * (t - hangs * t * t * t)));
        let wide = how.wide * dice.within(0.7, 1.25) * if eared || flower { 0.55 } else { 1.0 };
        let shade = |t: f32| [light * (how.root + (1.0 - how.root) * t.sqrt()), dry, 0.0];
        const PARTS: usize = 11;
        for i in 0..PARTS {
            let (a, b) = (i as f32 / PARTS as f32, (i + 1) as f32 / PARTS as f32);
            let w = |t: f32| wide * (1.0 - t * t * 0.9) * if eared || flower { 1.0 } else { 0.6 + 0.8 * (t * 2.0).min(1.0) };
            c.stroke(at(a), at(b), [w(a), w(b)], shade(a), shade(b));
        }
        if eared {
            for i in 0..12 {
                let (x, y) = at(0.78 + 0.02 * i as f32);
                c.leaf((x, y), -std::f32::consts::FRAC_PI_2 + if i % 2 == 0 { 0.45 } else { -0.45 }, 7.0, 1.5, [0.8 + dice.within(-0.1, 0.15), 1.0, 0.0]);
            }
        }
        if flower {
            let (x, y) = at(1.0);
            for i in 0..6 {
                c.leaf((x, y), i as f32 * TAU / 6.0 + dice.next(), 5.2, 1.9, [0.95, 0.0, 1.0]);
            }
        }
    }
    c.done()
}

/// A low plant of broad leaves, or a fern with fronds to all sides.
fn herb(seed: u64, fern: bool, fine: bool) -> Tile {
    let n = TUFT_PX as f32;
    let mut dice = Dice::at(seed, 7.0, 1.0);
    let mut c = Canvas::sheet(fine, TUFT_PX, TUFT_PX);
    let many = if fern { 13 } else { 20 };
    for k in 0..many {
        let side = (k as f32 + 0.5) / many as f32 * 2.0 - 1.0;
        let side = if k % 2 == 0 { side } else { -side };
        let l = 0.5 + 0.25 * k as f32 / many as f32 + dice.within(-0.08, 0.1);
        let long = dice.within(0.6, 0.95);
        let at = |t: f32| (n * (0.5 + side * 0.46 * t), n * (0.99 - long * (1.45 * t - 0.75 * t * t) * (1.15 - 0.4 * side.abs())));
        if fern {
            for i in 2..26 {
                let t = i as f32 / 26.0;
                let ((x, y), (bx, by)) = (at(t), at(t + 0.02));
                let along = (by - y).atan2(bx - x);
                for s in [-1.0, 1.0] {
                    c.leaf((x, y), along + s * 1.15, 21.0 * (1.0 - t).powf(0.7) + 2.0, 1.9, [l * (0.6 + 0.4 * t) + 0.06 * s, 0.12, 0.0]);
                }
            }
        } else {
            let (foot, (x, y)) = (at(0.0), at(0.62));
            c.stroke(foot, (x, y), [1.4, 1.0], [0.35, 0.2, 0.0], [l, 0.2, 0.0]);
            let way = (y - foot.1).atan2(x - foot.0) + side * 0.5;
            let leaf = n * dice.within(0.2, 0.3);
            c.leaf((x, y), way, leaf, leaf * 0.24, [l + 0.06, 0.1, 0.0]);
        }
    }
    c.done()
}

/// Many tufts beside each other as one sees them from some way off: higher and lower ones, open at the foot, where it runs out into the ground.
fn clump(seed: u64, fine: bool) -> Tile {
    const W: usize = 256;
    const N: usize = 96;
    let n = N as f32;
    let mut dice = Dice::at(seed, 8.0, 1.0);
    let mut c = Canvas::sheet(fine, W, N);
    let heaps: Vec<(f32, f32, f32, f32)> = (0..6).map(|k| ((k as f32 + dice.within(0.2, 0.8)) / 6.0, dice.within(0.55, 1.0), dice.within(-0.1, 0.12), dice.next())).collect();
    for k in 0..330 {
        let near = k as f32 / 330.0;
        let heap = heaps[(dice.next() * 5.99) as usize];
        let off = dice.next() + dice.next() - 1.0;
        let x = (heap.0 + off * 0.13).clamp(0.06, 0.94) * W as f32;
        let foot = n * (0.8 + 0.2 * near);
        let high = foot * heap.1 * (1.0 - 0.55 * off * off) * (0.4 + 0.6 * dice.next().sqrt());
        let leans = (off * 0.6 + dice.within(-0.5, 0.5)) * high * 0.6;
        let dry = if dice.next() < 0.14 + 0.3 * heap.3 { dice.within(0.6, 1.0) } else { dice.within(0.0, 0.3) };
        let light = 0.56 + 0.2 * near + heap.2 + dice.within(-0.12, 0.16);
        let at = |t: f32| (x + leans * t * t, foot - high * t);
        for i in 0..5 {
            let (a, b) = (i as f32 / 5.0, (i + 1) as f32 / 5.0);
            let shade = |t: f32| [light * (0.5 + 0.5 * t.sqrt()), dry, 0.0];
            c.stroke(at(a), at(b), [0.95 - 0.7 * a * a, 0.95 - 0.7 * b * b], shade(a), shade(b));
        }
    }
    c.done()
}

/// Metres of ground on one side of the picture of what lies between the tufts.
pub(super) const LITTER_M: f32 = 1.7;

/// What lies between the tufts: grains of earth, straw, dead leaves and short green blades. A point tells how light it is, how much of it is dry and
/// how much is green.
fn litter() -> Tile {
    const N: usize = 256;
    let mut dice = Dice::at(140, 9.0, 1.0);
    let mut c = Canvas::new(N, N);
    c.endless = true;
    for x in 0..N {
        for y in 0..N {
            let grain = (hash2(141, x as i32, y as i32) & 255) as f32 / 255.0;
            let lump = (hash2(142, x as i32 / 4, y as i32 / 4) & 255) as f32 / 255.0;
            c.lay(x as i32, y as i32, 1.0, [0.42 + 0.14 * grain + 0.1 * lump, 0.12, 0.1]);
        }
    }
    for k in 0..1500 {
        let (x, y, way) = (dice.within(0.0, N as f32), dice.within(0.0, N as f32), dice.within(0.0, TAU));
        let (kind, l) = (dice.next(), 0.3 + 0.3 * k as f32 / 1500.0 + dice.within(-0.08, 0.12));
        if kind < 0.42 {
            let long = dice.within(7.0, 24.0);
            c.stroke((x, y), (x + way.cos() * long, y + way.sin() * long), [0.75, 0.4], [l + 0.12, 0.95, 0.0], [l + 0.16, 0.95, 0.0]);
        } else if kind < 0.5 {
            c.leaf((x, y), way, dice.within(7.0, 13.0), dice.within(2.0, 3.6), [l, 0.6, 0.0]);
        } else {
            let long = dice.within(8.0, 19.0);
            c.stroke((x, y), (x + way.cos() * long, y + way.sin() * long), [1.1, 0.4], [l - 0.06, 0.1, 0.9], [l + 0.12, 0.15, 0.95]);
        }
    }
    c.done()
}

/// Some thin shoots with leaves, that stand out of a bush.
fn shoots(seed: u64, fine: bool) -> Tile {
    const N: usize = 128;
    let n = N as f32;
    let mut dice = Dice::at(seed, 10.0, 1.0);
    let mut c = Canvas::sheet(fine, N, N);
    for k in 0..5 {
        let (foot, leans, high) = (dice.within(-0.08, 0.08), dice.within(-0.34, 0.34), dice.within(0.6, 0.97));
        let at = |t: f32| (n * (0.5 + foot + leans * t * t), n * (1.0 - high * t));
        for i in 0..6 {
            let (a, b) = (i as f32 / 6.0, (i + 1) as f32 / 6.0);
            c.stroke(at(a), at(b), [1.3 - a, 1.3 - b], [0.4, 0.5, 0.5], [0.45, 0.5, 0.6]);
        }
        for i in 0..22 {
            let t = 0.2 + 0.8 * i as f32 / 22.0;
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            let long = dice.within(9.0, 15.0) * (1.15 - 0.5 * t);
            let l = 0.5 + 0.2 * t + 0.03 * k as f32 + dice.within(-0.1, 0.12);
            c.leaf(at(t), -std::f32::consts::FRAC_PI_2 + side * dice.within(0.5, 1.2), long, long * 0.24, [l, 0.5 + 0.3 * side, 0.7]);
        }
    }
    c.done()
}

/// The skin of a stem, all around it and so high as it is around: 0 furrowed, 1 ringed as a palm's, 2 smooth and spotted. It closes in itself.
fn bark(kind: usize) -> Tile {
    const N: usize = 128;
    let mut c = Canvas::new(N, N);
    let round = |seed: u64, x: f32, y: f32, nx: i32, ny: i32| {
        let (x, y) = (x / N as f32 * nx as f32, y / N as f32 * ny as f32);
        let (ix, iy) = (x.floor() as i32, y.floor() as i32);
        let at = |a: i32, b: i32| (hash2(seed, (ix + a).rem_euclid(nx), (iy + b).rem_euclid(ny)) & 1023) as f32 / 1023.0;
        let (u, v) = (x - ix as f32, y - iy as f32);
        (at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v
    };
    for x in 0..N {
        for y in 0..N {
            let (fx, fy) = (x as f32, y as f32);
            let fine = round(71, fx, fy, 64, 48);
            let l = match kind {
                0 => {
                    let bent = fx + 10.0 * (round(72, fx, fy, 6, 6) - 0.5);
                    let ridge = (round(73, bent.rem_euclid(N as f32), fy, 26, 5) - 0.5).abs() * 2.0;
                    0.36 + 0.42 * ridge.powf(0.6) + 0.22 * fine
                }
                1 => {
                    // Scars of old leaves, at uneven steps and nowhere all the way around.
                    let ring = (fy / N as f32 * 9.0 + 0.9 * round(74, fx, fy, 3, 9) + 1.3 * round(78, fx, fy, 2, 4)).rem_euclid(1.0);
                    let scar = 0.17 * step(0.25, 0.7, round(79, fx, fy, 9, 9));
                    (if ring < 0.13 { 0.66 - scar } else { 0.7 - 0.08 * ring }) + 0.2 * round(75, fx, fy, 44, 6) - 0.1 + 0.1 * fine
                }
                _ => 0.62 + 0.2 * step(0.45, 0.6, round(76, fx, fy, 7, 5)) + 0.16 * (fine - 0.5) - if round(77, fx, fy, 10, 24) > 0.86 { 0.2 } else { 0.0 },
            };
            c.lay(x as i32, y as i32, 1.0, [l, 0.5, 0.5]);
        }
    }
    c.done()
}

/// Where each kind begins among the small pictures.
const LEAFY: usize = 0;
const FINE: usize = 4;
const NEEDLES: usize = 6;
const BIG: usize = 8;
const FEATHER: usize = 10;
const END_ON: usize = 13;
const TUFTS: usize = 14;
const LAWN: usize = 24;
const FERN: usize = 26;
const HERB: usize = 28;
const CLUMP: usize = 30;
const SHOOT: usize = 33;
pub(super) const LITTER: usize = 35;
const BARK: usize = 36;

pub(super) fn tiles() -> &'static [Tile] {
    static TILES: OnceLock<Vec<Tile>> = OnceLock::new();
    TILES.get_or_init(|| painted(BARK + 3, &|i| kind(i, false)))
}

/// From here on the same pictures again, as they are with `detailed`.
pub(super) const FINE_ONES: usize = 64;

/// One of the small pictures, plain or fine.
#[inline]
pub(super) fn tile(i: usize) -> &'static Tile {
    static ALL: OnceLock<Vec<Tile>> = OnceLock::new();
    if i < FINE_ONES { &tiles()[i] } else { &ALL.get_or_init(|| painted(super::fine_leaves::LAST, &|i| if i < BARK { super::fine_leaves::as_light_as(&tiles()[i], kind(i, true)) } else { super::fine_leaves::more(i) }))[i - FINE_ONES] }
}

/// On threads of their own: the ones that draw may all be waiting for these pictures, and work given to them would never be done.
fn painted(all: usize, make: &(dyn Fn(usize) -> Tile + Sync)) -> Vec<Tile> {
    let many = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    std::thread::scope(|s| {
        let hands: Vec<_> = (0..many).map(|k| s.spawn(move || (k..all).step_by(many).map(|i| (i, make(i))).collect::<Vec<_>>())).collect();
        let mut done: Vec<(usize, Tile)> = hands.into_iter().flat_map(|h| h.join().expect("a small picture is painted")).collect();
        done.sort_by_key(|d| d.0);
        done.into_iter().map(|d| d.1).collect()
    })
}

fn kind(i: usize, fine: bool) -> Tile {
    let plain = Tuft { blades: 46, wide: 1.5, leans: 0.55, dry: 0.16, ears: 0, flowers: 0, root: 0.42 };
    let how = [
        plain,
        Tuft { blades: 38, leans: 0.8, ..plain },
        Tuft { blades: 54, leans: 0.4, wide: 1.3, ..plain },
        Tuft { blades: 42, leans: 0.65, dry: 0.3, ..plain },
        Tuft { blades: 34, ears: 5, dry: 0.3, ..plain },
        Tuft { blades: 40, ears: 3, leans: 0.7, ..plain },
        Tuft { blades: 40, dry: 0.95, leans: 0.7, wide: 1.2, ..plain },
        Tuft { blades: 34, dry: 0.75, ears: 4, ..plain },
        Tuft { blades: 40, flowers: 5, ..plain },
        Tuft { blades: 36, flowers: 8, leans: 0.7, ..plain },
    ];
    match i {
        LEAFY..FINE => cluster(100 + i as u64, 17, 560, 0.095, [0.26, 0.3, 0.22, 0.28][i], fine),
        FINE..NEEDLES => cluster(100 + i as u64, 24, 640, 0.075, 0.2, fine),
        NEEDLES..BIG => needles(100 + i as u64, fine),
        BIG..FEATHER => broad_leaves(100 + i as u64, fine),
        FEATHER..END_ON => feather(100 + i as u64, i - FEATHER, fine),
        END_ON => feather_end_on(113, fine),
        TUFTS..LAWN => tuft(100 + i as u64, how[i - TUFTS], fine),
        LAWN..FERN => tuft(100 + i as u64, Tuft { blades: 74, wide: 1.2, leans: 0.7, dry: 0.3, root: 0.72, ..plain }, fine),
        FERN..HERB => herb(100 + i as u64, true, fine),
        HERB..CLUMP => herb(100 + i as u64, false, fine),
        CLUMP..SHOOT => clump(100 + i as u64, fine),
        SHOOT..LITTER => shoots(100 + i as u64, fine),
        LITTER => litter(),
        _ => bark(i - BARK),
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// What stands about an eye.

/// Where it is looked from.
pub struct Eye<'a> {
    pub at: [f32; 3],
    pub yaw: f32,
    pub focal: f32,
    pub horizon: f32,
    pub wide: usize,
    pub high: usize,
    pub style: Style,
    /// 1 where the sun reaches a place.
    pub sunny: &'a (dyn Fn([f32; 3]) -> f32 + Sync),
    /// A colour through the haze of so many metres.
    pub hazy: &'a (dyn Fn([f32; 3], f32) -> [f32; 3] + Sync),
    /// How many lines of the picture before each one are painted at all, and how far the farthest thing is that matters.
    pub lines: &'a [u32],
    pub reach: f32,
    /// The ways of a picture that does not stand upright (from_air.rs). None: it does, and `yaw` and `horizon` say all.
    pub(super) tilted: Option<Tilted>,
    /// With more detail (fine_leaves.rs): the same things in the same places. Who is seen is never asked with it: nobody is to gain or lose by how leaves
    /// are painted.
    pub detailed: bool,
    /// Seconds for the wind, which only moves what is painted with more detail.
    pub wind: f32,
}

/// To the right in a picture, up in it and into it, each one long; and how high above the ground its eye is.
#[derive(Clone, Copy, Debug)]
pub(super) struct Tilted {
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub ahead: [f32; 3],
    pub over: f32,
    /// How far the camera is rolled whose bent lens the picture comes through (bodycam.rs). None: a pinhole.
    pub bent: Option<f32>,
}

/// A card that faces the eye, in points of the picture, `z` metres deep.
#[derive(Clone)]
pub(super) struct Card {
    pub z: f32,
    pub x: [f32; 2],
    pub y: [f32; 2],
    tile: usize,
    /// The copy whose points are about as large as those of the picture.
    size: usize,
    /// Its picture the other way round.
    turned: bool,
    /// A point's colour is its lightness times the first, the second times its first number and the third times its second one, and the haze.
    paint: [[f32; 3]; 3],
    haze: [f32; 3],
    cover: f32,
    /// How much lighter its upper edge is than its middle, and its lower one darker.
    falls: f32,
}

/// A round piece of wood between two places of the picture.
#[derive(Clone)]
pub(super) struct Limb {
    pub z: f32,
    pub x: [f32; 2],
    pub y: [f32; 2],
    pub half: [f32; 2],
    /// Metres along it, and where around it its bark begins.
    along: [f32; 2],
    around: f32,
    /// Metres of bark once around it, the same for a whole tree so that nothing jumps where two pieces meet, and points of the picture in a metre.
    girth: f32,
    pub(super) per_m: f32,
    /// How deep its two ends lie.
    pub(super) ends: [f32; 2],
    /// Stem or great limb: it stops a round, so nobody shines through it.
    pub solid: bool,
    cover: f32,
    tile: usize,
    shade: [f32; 3],
    sun: [f32; 3],
    /// Towards the sun: right, up, to the eye.
    to_sun: [f32; 3],
    haze: [f32; 3],
    /// Where moss grows on it, as `to_sun`, and how much of it is left at its two ends.
    moss: [f32; 2],
    mossy: [f32; 2],
}

#[derive(Clone)]
pub(super) enum Grown {
    Card(Card),
    Limb(Limb),
}

impl Grown {
    pub(super) fn z(&self) -> f32 {
        match self {
            Grown::Card(c) => c.z,
            Grown::Limb(l) => l.z,
        }
    }

    pub(super) fn across(&self) -> [f32; 2] {
        match self {
            Grown::Card(c) => c.x,
            Grown::Limb(l) => [(l.x[0] - l.half[0]).min(l.x[1] - l.half[1]) - 1.0, (l.x[0] + l.half[0]).max(l.x[1] + l.half[1]) + 1.0],
        }
    }
}

/// So many lines share one list.
const PART: usize = 64;

/// All that grows in one picture, and for every upright line what stands in it, the farthest first.
pub struct Growth {
    all: Vec<Grown>,
    /// For every [`PART`] lines beside each other: where the list of each of them begins, and the lists.
    lines: Vec<(Vec<u32>, Vec<u32>)>,
    /// Who has just fired is seen through leaves and grass, not through wood.
    given: Vec<bool>,
    some_given: bool,
    shade: Shade,
    /// The ground of the picture. Without it every line asks for itself.
    pub fan: Option<Fan>,
}

/// How much less of the sky reaches the ground beside a trunk, in a bush and under a crown: small squares near the eye and wide ones farther off.
struct Shade {
    from: [f32; 2],
    kept: [Vec<f32>; 2],
}

/// Squares from side to side of a sheet of [`Shade`], and their width.
const SHADE_N: usize = 224;
const SHADE_M: [f32; 2] = [0.35, 1.4];

/// Something that darkens the ground about it: where, how wide all of it, how wide its full dark, and how dark.
struct Darkens {
    at: [f32; 2],
    wide: f32,
    full: f32,
    by: f32,
}

impl Shade {
    fn of(eye: &Eye, all: &[Darkens]) -> Self {
        let kept = SHADE_M.map(|m| {
            let half = SHADE_N as f32 / 2.0;
            let mut kept = vec![1.0f32; SHADE_N * SHADE_N];
            for d in all {
                // No thing is lost between two squares: it is as wide as one of them and paler for it.
                let wide = d.wide.max(m * 1.2);
                let (full, by) = (d.full * d.wide / wide, d.by * (d.wide / wide).powi(2));
                let (u, v) = ((d.at[0] - eye.at[0]) / m + half, (d.at[1] - eye.at[2]) / m + half);
                let r = wide / m;
                if u + r < 0.0 || v + r < 0.0 || u - r >= SHADE_N as f32 || v - r >= SHADE_N as f32 {
                    continue;
                }
                for j in (v - r).max(0.0) as usize..=((v + r) as usize).min(SHADE_N - 1) {
                    for i in (u - r).max(0.0) as usize..=((u + r) as usize).min(SHADE_N - 1) {
                        let off = (i as f32 - u).hypot(j as f32 - v) * m;
                        kept[j * SHADE_N + i] *= 1.0 - by * (1.0 - step(full, wide, off));
                    }
                }
            }
            kept
        });
        Shade { from: [eye.at[0], eye.at[2]], kept }
    }

    /// 1 in the open.
    #[inline]
    fn at(&self, x: f32, z: f32) -> f32 {
        let of = |k: usize| {
            let half = SHADE_N as f32 / 2.0;
            let by = [1.0 / SHADE_M[0], 1.0 / SHADE_M[1]][k];
            let (u, v) = ((x - self.from[0]) * by + half, (z - self.from[1]) * by + half);
            if !(0.0..(SHADE_N - 1) as f32).contains(&u) || !(0.0..(SHADE_N - 1) as f32).contains(&v) {
                return None;
            }
            let (i, j) = (u as usize, v as usize);
            let (fu, fv) = (u - i as f32, v - j as f32);
            let s = &self.kept[k][j * SHADE_N + i..];
            Some((s[0] * (1.0 - fu) + s[1] * fu) * (1.0 - fv) + (s[SHADE_N] * (1.0 - fu) + s[SHADE_N + 1] * fu) * fv)
        };
        let off = (x - self.from[0]).abs().max((z - self.from[1]).abs());
        let near = SHADE_M[0] * SHADE_N as f32 / 2.0;
        let t = step(near * 0.75, near * 0.98, off);
        if t <= 0.0 { of(0).unwrap_or(1.0) } else if t >= 1.0 { of(1).unwrap_or(1.0) } else { of(0).unwrap_or(1.0) * (1.0 - t) + of(1).unwrap_or(1.0) * t }
    }
}

/// How much light is left to the ground and to the grass on it where `shade` of the sky is left: the sun beside a thing is half taken as well.
#[inline]
pub fn kept(shade: f32) -> f32 {
    0.28 + 0.72 * shade
}

/// What one line of the picture has come to: how far it is painted, and how much of whom the leaves before him still let through.
pub struct Line<const H: usize> {
    next: usize,
    who: [u16; H],
    clear: [f32; H],
    /// What is painted before it comes over the picture: empty between two calls.
    over: [[f32; 4]; H],
    /// How far away what covers most of a point is, for the light of lamps (lamplight.rs); empty: nobody asks.
    pub far: Vec<f32>,
}

impl<const H: usize> Default for Line<H> {
    fn default() -> Self {
        Line { next: 0, who: [0; H], clear: [1.0; H], over: [[0.0; 4]; H], far: Vec::new() }
    }
}

/// How the light falls about one card, for the numbers a leaf carries.
pub(super) struct Sun {
    /// Right, up and towards the eye.
    pub to: [f32; 3],
}

impl Eye<'_> {
    pub(super) fn sun(&self) -> Sun {
        let s = self.style.sun;
        if let Some(t) = &self.tilted {
            let along = |w: [f32; 3]| s[0] * w[0] + s[1] * w[1] + s[2] * w[2];
            return Sun { to: [along(t.right), along(t.up), -along(t.ahead)] };
        }
        let (right, ahead) = ((self.yaw.cos(), -self.yaw.sin()), (self.yaw.sin(), self.yaw.cos()));
        Sun { to: [s[0] * right.0 + s[2] * right.1, s[1], -(s[0] * ahead.0 + s[2] * ahead.1)] }
    }

    /// Which side of a stem looks away from the noon, to the right and to the eye.
    fn north(&self) -> [f32; 2] {
        [-self.yaw.sin(), -self.yaw.cos()]
    }

    /// Right of the middle and deep into the picture, in metres.
    fn from_here(&self, x: f32, z: f32) -> (f32, f32) {
        let (dx, dz) = (x - self.at[0], z - self.at[2]);
        if let Some(t) = &self.tilted {
            // Only how far it is matters then: what may be seen was asked before.
            return (0.0, dx.hypot(dz).hypot(t.over));
        }
        (dx * self.yaw.cos() - dz * self.yaw.sin(), dx * self.yaw.sin() + dz * self.yaw.cos())
    }

    fn place(&self, right: f32, up: f32, deep: f32) -> (f32, f32) {
        (self.wide as f32 / 2.0 + self.focal * right / deep, self.horizon - self.focal * (up - self.at[1]) / deep)
    }

    /// The same in a tilted picture, and how deep.
    fn place_tilted(&self, t: &Tilted, p: [f32; 3]) -> ((f32, f32), f32) {
        let d = [p[0] - self.at[0], p[1] - self.at[1], p[2] - self.at[2]];
        let along = |w: [f32; 3]| d[0] * w[0] + d[1] * w[1] + d[2] * w[2];
        let z = along(t.ahead);
        if let Some(roll) = t.bent {
            return (super::bodycam::Lens::WORN.falls_beside([along(t.right), along(t.up), z], roll), z);
        }
        ((self.wide as f32 / 2.0 + self.focal * along(t.right) / z, self.high as f32 / 2.0 - self.focal * along(t.up) / z), z)
    }

    /// Points to a metre there, for what faces the eye.
    fn points_to_a_metre(&self, p: [f32; 3], z: f32) -> f32 {
        let Some(t) = self.tilted.as_ref().filter(|t| t.bent.is_some()) else { return self.focal / z };
        let d = [0, 1, 2].map(|k| p[k] - self.at[k]);
        let far = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.05);
        super::bodycam::Lens::WORN.grows(((0..3).map(|k| d[k] * t.ahead[k]).sum::<f32>() / far).clamp(-1.0, 1.0).acos()) / far
    }

    /// Where a card lies in a tilted picture, how deep and how far away. A heap of leaves is as deep as it is wide; what stands on one foot is short from above.
    fn card_tilted(&self, t: &Tilted, tile: usize, at: [f32; 3], half: [f32; 2]) -> Option<((f32, f32), (f32, f32), f32, f32)> {
        let ((x, y), z) = self.place_tilted(t, at);
        if z < 0.35 {
            return None;
        }
        let stands = (TUFTS..LITTER).contains(&(tile % FINE_ONES));
        let (wide, tall) = (half[0], (half[1] * t.up[1]).hypot(half[0] * t.ahead[1] * if stands { 0.45 } else { 1.0 }));
        let by = self.points_to_a_metre(at, z);
        let (a, b) = ((x - wide * by, y - tall * by), (x + wide * by, y + tall * by));
        let far = (0..3).map(|k| (at[k] - self.at[k]).powi(2)).sum::<f32>().sqrt();
        (a.0 < self.wide as f32 && b.0 > 0.0 && a.1 < self.high as f32 && b.1 > 0.0).then_some((a, b, z, far))
    }

    /// Whether something so wide at a place may be in the picture.
    fn may_see(&self, right: f32, deep: f32, r: f32) -> bool {
        let slope = self.wide as f32 / 2.0 / self.focal;
        deep > -r && right.abs() < slope * deep.max(0.0) + r * (1.0 + slope)
    }

    /// Whether any line between two places of the picture is painted.
    fn wanted(&self, a: f32, b: f32) -> bool {
        let at = |v: f32| (v.max(0.0) as usize).min(self.wide);
        b > 0.0 && a < self.wide as f32 && self.lines[at(b.ceil())] > self.lines[at(a.floor())]
    }

    /// The paint seen through the haze: what it is multiplied by, and what the haze adds.
    pub(super) fn haze(&self, far: f32) -> ([f32; 3], [f32; 3]) {
        let (none, some) = ((self.hazy)([0.0; 3], far), (self.hazy)([100.0; 3], far));
        ([0, 1, 2].map(|k| (some[k] - none[k]) / 100.0), none)
    }

    /// With more detail the green of a tree is less loud, and no two have the same.
    fn muted(&self, c: [f32; 3], dice: u64) -> [f32; 3] {
        if !self.detailed {
            return c;
        }
        let of = |shift: u32| (dice >> shift & 255) as f32 / 255.0 - 0.5;
        let grey = 0.3 * c[0] + 0.6 * c[1] + 0.1 * c[2];
        let c = mix(c, [grey * 1.02, grey, grey * 0.88], 0.24);
        times(c, [1.0 + 0.20 * of(0) + 0.14 * of(8), 1.0 + 0.16 * of(8), 1.0 + 0.3 * of(16)])
    }

    /// How far the wind has pushed something at a place just now, in metres: a slow wave that goes over the land and a quick one of each bough. So little
    /// that whoever watches for what moves is not fooled (survivor/doubts.rs).
    fn sways(&self, x: f32, z: f32) -> [f32; 2] {
        if !self.detailed {
            return [0.0; 2];
        }
        let (slow, quick) = ((self.wind * 1.3 + 0.31 * x + 0.17 * z).sin(), (self.wind * 3.7 + 1.9 * x - 2.3 * z).sin());
        [0.007 * slow + 0.003 * quick, 0.005 * slow - 0.003 * quick]
    }

    /// The number of a small picture, plain or fine, and how much lighter it is above.
    fn picture(&self, tile: usize, falls: f32) -> (usize, f32) {
        if self.detailed { (tile + FINE_ONES, falls) } else { (tile, 0.0) }
    }

    /// A cluster of leaves about a place. `open`: how much of the sun and of the sky reaches it.
    #[allow(clippy::too_many_arguments)]
    fn leaves(&self, sun: &Sun, tile: usize, turned: bool, at: [f32; 3], half: [f32; 2], base: [f32; 3], open: [f32; 2], cover: f32) -> Option<Grown> {
        let sways = self.sways(at[0], at[2]);
        let at = [at[0] + sways[0], at[1], at[2] + sways[1]];
        let ((x0, y0), (x1, y1), z, far) = if let Some(t) = &self.tilted {
            self.card_tilted(t, tile, at, half)?
        } else {
            let (right, z) = self.from_here(at[0], at[2]);
            if z < 0.35 || !self.may_see(right, z, half[0]) {
                return None;
            }
            let ((x0, y0), (x1, y1)) = (self.place(right - half[0], at[1] + half[1], z), self.place(right + half[0], at[1] - half[1], z));
            if y1 < 0.0 || y0 > self.high as f32 || !self.wanted(x0, x1) {
                return None;
            }
            ((x0, y0), (x1, y1), z, z.hypot(right))
        };
        let (k, haze) = self.haze(far);
        let (tile, falls) = self.picture(tile, 0.16);
        let base = times(times(base, self.style.leaf), k);
        let (sky, sunlight) = (self.style.skylight.map(|v| v * open[1]), self.style.sunlight.map(|v| v * open[0]));
        let flip = if turned { -1.0 } else { 1.0 };
        // Leaves let some light through: against the sun they are not black but yellower.
        let through = (-sun.to[2]).max(0.0) * 0.3;
        // With more detail every leaf has its own shade, and a crown is no longer parted into a black and a yellow half.
        let (face, by) = if self.detailed { (0.44 + 0.2 * sun.to[2].max(0.0) + 1.3 * through, 0.7) } else { (0.42 + 0.3 * sun.to[2].max(0.0) + through, 1.0) };
        let (px, py) = (sun.to[0] * 0.62 * flip * by, sun.to[1] * 0.75 * by);
        let paint = [
            [0, 1, 2].map(|c| base[c] * (sky[c] * 0.86 + sunlight[c] * (face - px - py + 0.3) * [1.0 + 0.25 * through, 1.0, 1.0 - 0.8 * through][c]) * 1.8),
            [0, 1, 2].map(|c| base[c] * sunlight[c] * px * 2.0 * 1.8),
            [0, 1, 2].map(|c| base[c] * (sunlight[c] * py * 2.0 + sky[c] * 0.5) * 1.8),
        ];
        Some(Grown::Card(Card { z, x: [x0, x1], y: [y0, y1], tile, size: size_of(tile, x1 - x0, y1 - y0), turned, paint, haze, cover: ((z - 0.35) / 0.8).clamp(0.0, 1.0) * cover, falls }))
    }

    #[allow(clippy::too_many_arguments)]
    fn limb(&self, sun: &Sun, a: [f32; 3], b: [f32; 3], r: [f32; 2], (tile, around, girth): (usize, f32, f32), base: [f32; 3], open: f32, (solid, cover, low): (bool, f32, f32)) -> Option<Grown> {
        let ((ra, (xa, ya), za), ((xb, yb), zb)) = if let Some(t) = &self.tilted {
            let ((from, za), (to, zb)) = (self.place_tilted(t, a), self.place_tilted(t, b));
            if za < 0.25 || zb < 0.25 {
                return None;
            }
            ((0.0, from, za), (to, zb))
        } else {
            let ((ra, za), (rb, zb)) = (self.from_here(a[0], a[2]), self.from_here(b[0], b[2]));
            if za < 0.25 || zb < 0.25 || !(self.may_see(ra, za, r[0]) || self.may_see(rb, zb, r[1])) {
                return None;
            }
            ((ra, self.place(ra, a[1], za), za), (self.place(rb, b[1], zb), zb))
        };
        if cover <= 0.0 || !self.wanted(xa.min(xb) - self.focal * r[0] / za - 1.0, xa.max(xb) + self.focal * r[0] / za + 1.0) {
            return None;
        }
        let z = (za + zb) / 2.0;
        let (by_a, by_b) = (self.points_to_a_metre(a, za), self.points_to_a_metre(b, zb));
        let (k, haze) = self.haze(z.hypot(ra));
        let base = times(base, k);
        let long = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let shade = [0, 1, 2].map(|c| base[c] * self.style.skylight[c] * 2.5);
        let light = [0, 1, 2].map(|c| base[c] * self.style.sunlight[c] * open * 1.75);
        // Moss climbs as high as a man, and only on what is thick.
        let mossy = [(a[1], r[0]), (b[1], r[1])].map(|(y, r)| (1.15 - (y - low) / 2.6).clamp(0.0, 1.0) * step(0.05, 0.12, r));
        Some(Grown::Limb(Limb { z, x: [xa, xb], y: [ya, yb], half: if self.tilted.is_some() { [by_a * r[0], by_b * r[1]] } else { [self.focal * r[0] / za, self.focal * r[1] / zb] }, along: [a[1], a[1] + long * (b[1] - a[1]).signum()], around, girth, per_m: if self.tilted.is_some() { (by_a + by_b) / 2.0 } else { self.focal / z }, ends: [za, zb], solid, cover, tile: self.picture(tile, 0.0).0, shade, sun: light, to_sun: sun.to, haze, moss: self.north(), mossy }))
    }

    pub(super) fn tree(&self, sun: &Sun, land: &Land, trunk: Option<&Block>, b: &Block, out: &mut Vec<Grown>) {
        let (cx, cz, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
        let (right, far) = self.from_here(cx, cz);
        if far > TREES_M.min(self.reach + r) || !self.may_see(right, far, r * 1.5) {
            return;
        }
        // It comes out of the haze, not at once.
        let there = 1.0 - step(TREES_FADE_M, TREES_M, far);
        let shape = crown_of(land, b, true);
        let mut dice = Dice::at(self.style.seed ^ 27, cx, cz);
        let tone = [dice.next(), dice.next()];
        let (base, first, tile_many) = match shape {
            1 => (mix([66.0, 88.0, 50.0], [86.0, 102.0, 56.0], tone[0]), NEEDLES, 2),
            5 => (mix([52.0, 66.0, 46.0], [72.0, 80.0, 52.0], tone[0]), NEEDLES, 2),
            6 => (mix(mix([150.0, 66.0, 34.0], [176.0, 104.0, 42.0], tone[0]), [122.0, 104.0, 48.0], step(0.55, 0.9, tone[1]) * 0.8), LEAFY, 4),
            2 => (mix([88.0, 110.0, 54.0], [106.0, 120.0, 62.0], tone[0]), FEATHER, 1),
            3 if self.style.autumn > 0.0 => (mix([146.0, 126.0, 52.0], [122.0, 116.0, 58.0], tone[0]), FINE, 2),
            3 => (mix([88.0, 106.0, 52.0], [116.0, 122.0, 62.0], tone[0]), FINE, 2),
            4 => (mix([78.0, 96.0, 44.0], [98.0, 108.0, 52.0], tone[0]), FINE, 2),
            _ => (mix([66.0, 88.0, 40.0], [96.0, 108.0, 50.0], tone[0]), LEAFY, 4),
        };
        // One tree in some is half dry.
        let base = if tone[1] > 0.93 { mix(base, [140.0, 112.0, 56.0], 0.45) } else { base };
        let base = self.muted(base, hash2(self.style.seed ^ 61, (cx * 8.0) as i32, (cz * 8.0) as i32));
        let (middle, half) = ((b.y[0] + b.y[1]) / 2.0, (b.y[1] - b.y[0]) / 2.0);
        let open = (self.sunny)([cx, middle, cz]);
        // The side towards the sun is light, the other and what lies below is dark.
        let light = |at: [f32; 3], some: f32| {
            let to = [(at[0] - cx) / r, (at[1] - middle) / half, (at[2] - cz) / r];
            let falls = (0..3).map(|k| to[k] * self.style.sun[k]).sum::<f32>();
            let up = (to[1] + 1.0) / 2.0;
            if self.detailed { [open * (0.60 + 0.52 * falls).clamp(0.26, 1.08) * some, (0.72 + 0.40 * up) * some] } else { [open * (0.52 + 0.72 * falls).clamp(0.12, 1.1), (0.64 + 0.42 * up) * some] }
        };
        let mut middles: [[f32; 3]; 8] = [[0.0; 3]; 8];
        let mut n = 0;
        if shape == 2 && self.tilted.is_some() {
            // Its fronds are laid by whoever looks from above: these pictures show them from the side.
        } else if shape == 2 {
            let h = heart(b);
            let (hr, _) = self.from_here(h[0], h[2]);
            for f in fronds(b) {
                let old = f.hangs == 2;
                let base = if old { mix(base, [146.0, 116.0, 66.0], dice.within(0.3, 0.95)) } else { times(base, [dice.within(0.88, 1.12); 3]) };
                let mid = [h[0] + f.way[0] * f.long * 0.45, h[1], h[2] + f.way[1] * f.long * 0.45];
                let (mr, mz) = self.from_here(mid[0], mid[2]);
                // How much of its length goes across the picture. Between the two pictures of a frond one fades into the other.
                let across = (mr - hr) / (0.45 * f.long);
                let aside = step(0.24, 0.46, across.abs());
                let falls = f.way[0] * self.style.sun[0] + f.way[1] * self.style.sun[2];
                let o = [open * (if old { 0.45 } else { 0.8 } + 0.3 * falls), if old { 0.75 } else { 1.0 }];
                let mut put = |tile: usize, wide: [f32; 2], low: f32, from: f32, cover: f32| {
                    let (y_mid, y_half) = (h[1] + (FROND_BOX[2] + FROND_BOX[3]) / 2.0 * f.long * low, (FROND_BOX[2] - FROND_BOX[3]) / 2.0 * f.long * low);
                    let middle_x = from + (wide[0] + wide[1]) / 2.0;
                    let at = [self.at[0] + middle_x * self.yaw.cos() + mz * self.yaw.sin(), y_mid, self.at[2] - middle_x * self.yaw.sin() + mz * self.yaw.cos()];
                    out.extend(self.leaves(sun, tile, wide[1] < 0.0, at, [(wide[1] - wide[0]).abs() / 2.0, y_half], base, o, cover * there));
                };
                if aside > 0.0 {
                    put(FEATHER + f.hangs, [FROND_BOX[0] * f.long * across, FROND_BOX[1] * f.long * across], 1.0, hr, aside);
                }
                if aside < 1.0 {
                    put(END_ON, [-0.36 * f.long, 0.36 * f.long], if old { 1.0 } else { 0.8 }, mr, 1.0 - aside);
                }
            }
        } else {
            // Far away every other cluster goes, and then one more of four, while the others grow.
            let fewer = [PLAIN_M * 1.3, PLAIN_M * 2.6].map(|m| step(m - 16.0, m, far));
            let more = 1.2 + 0.15 * fewer[0] + 0.19 * fewer[1];
            let mut k = 0usize;
            parts_of(shape, b, |p| {
                k += 1;
                if n < 8 && k % 2 == 1 {
                    middles[n] = p.at;
                    n += 1;
                }
                // The dice are thrown for every cluster, so that each keeps its look at any distance.
                let (which, turned, hue, some) = (dice.next(), dice.next() < 0.5, dice.within(-1.0, 1.0), dice.within(0.9, 1.1));
                let left = 1.0 - if k % 2 == 0 { fewer[0] } else if k % 4 == 1 { fewer[1] } else { 0.0 };
                if left <= 0.0 || shape == 7 {
                    return;
                }
                let base = times(base, [1.0 + 0.1 * hue, 1.0 + 0.05 * hue, 1.0 - 0.05 * hue]);
                out.extend(self.leaves(sun, first + (which * tile_many as f32) as usize, turned, p.at, [p.r * more, p.v * more], base, light(p.at, some), left * there));
            });
        }
        let Some(t) = trunk else { return };
        let (tr, foot) = ((t.hi[0] - t.lo[0]) / 2.0, t.y[0] + 0.6);
        let (skin, wood): (usize, [f32; 3]) = match shape {
            2 => (BARK + 1, mix([146.0, 124.0, 96.0], [116.0, 98.0, 76.0], tone[1])),
            1 | 5 => (BARK, [112.0, 84.0, 64.0]),
            7 => (BARK, mix([132.0, 122.0, 110.0], [104.0, 94.0, 84.0], tone[1])),
            3 => (BARK + 2, mix([176.0, 164.0, 144.0], [150.0, 132.0, 108.0], tone[1])),
            _ => (BARK, mix([128.0, 110.0, 90.0], [112.0, 92.0, 70.0], tone[1])),
        };
        let around = tone[0];
        let below = open * 0.85;
        let mut limb = |a: [f32; 3], b: [f32; 3], r: [f32; 2], open: f32, solid: bool, cover: f32| out.extend(self.limb(sun, a, b, r, (skin, around, (TAU * tr).max(0.6)), wood, open, (solid, cover * there, foot)));
        // Thick where it leaves the ground, down to the lowest ground about it.
        let low = [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)].iter().map(|(a, b)| land.height(cx + a * tr * 1.6, cz + b * tr * 1.6)).fold(foot, f32::min);
        let wide = if shape == 2 { [1.55, 1.3, 1.1] } else { [1.95, 1.42, 1.1] };
        let fine = self.detailed && far < 60.0;
        let near = 1.0 - step(40.0, 60.0, far);
        if fine && shape != 2 {
            // Roots that run out from its foot and into the ground. They only look like it: nobody stumbles.
            let many = 4 + (tone[0] * 3.0) as usize;
            for k in 0..many {
                let way = tone[1] * 9.0 + (k as f32 + 0.5 * hills(63, cx + k as f32 * 3.3, cz)) * TAU / many as f32;
                let (s, c) = way.sin_cos();
                let at = |out: f32, up: f32| { let (x, z) = (cx + s * tr * out, cz + c * tr * out); [x, land.height(x, z) + up * tr, z] };
                let long = 2.3 + 1.2 * hills(64, cx * 3.0 + k as f32 * 7.7, cz);
                limb(at(0.55, 1.5), at(1.45, 0.42), [tr * 0.42, tr * 0.34], below, false, near);
                limb(at(1.45, 0.42), at(long, -0.12), [tr * 0.34, tr * 0.14], below, false, near);
            }
        }
        limb([cx, low - 0.25, cz], [cx, foot + 0.12, cz], [tr * wide[0], tr * wide[1]], below, true, 1.0);
        limb([cx, foot + 0.12, cz], [cx, foot + 0.5, cz], [tr * wide[1], tr * wide[2]], below, true, 1.0);
        let mut limbs = 0;
        wood_of(shape, t, b, |w| {
            limbs += 1;
            // The great limbs behind the stem are not told apart from very far.
            if far < PLAIN_M * 2.0 || limbs < 4 {
                limb(w.a, w.b, w.r, below * if limbs < 3 { 1.0 } else { 0.7 }, true, 1.0);
            }
        });
        if fine {
            self.hangs_on_a_tree(sun, shape, [cx, foot, cz], tr, b, &middles[..n], open, near * there, out);
        }
        let mut limb = |a: [f32; 3], b: [f32; 3], r: [f32; 2], open: f32, solid: bool, cover: f32| out.extend(self.limb(sun, a, b, r, (skin, around, (TAU * tr).max(0.6)), wood, open, (solid, cover * there, foot)));
        let twigs = 1.0 - step(PLAIN_M - 14.0, PLAIN_M, far);
        if twigs > 0.0 && matches!(shape, 0 | 3 | 4 | 6 | 7) {
            let hubs = if matches!(shape, 0 | 6 | 7) { lobes(b).map(|l| l.0) } else { [[cx, middle, cz]; 5] };
            for (i, m) in middles[..n].iter().enumerate() {
                // Thin ones: from the middle of its part of the crown, or from the stem, some way below.
                let from = if matches!(shape, 0 | 6 | 7) {
                    hubs[(i * 2 / 5).min(4)]
                } else {
                    let up = (m[1] - (0.5 + 0.5 * dice.next()) * (m[0] - cx).hypot(m[2] - cz)).max(foot + 1.6);
                    [cx, up.min(b.y[1] - 0.4), cz]
                };
                let half_way = [from[0] + (m[0] - from[0]) * 0.55, from[1] + (m[1] - from[1]) * 0.4, from[2] + (m[2] - from[2]) * 0.55];
                let w = tr * if shape == 3 { 0.18 } else { 0.22 };
                limb(from, half_way, [w, w * 0.7], below * 0.6, false, twigs);
                limb(half_way, *m, [w * 0.7, w * 0.3], below * 0.5, false, twigs);
            }
        }
    }

    /// What a tree has besides its leaves, with more detail: dead twigs below the crown, creepers that hang from it, small sprigs at its rim.
    #[allow(clippy::too_many_arguments)]
    fn hangs_on_a_tree(&self, sun: &Sun, shape: u32, [cx, foot, cz]: [f32; 3], tr: f32, b: &Block, middles: &[[f32; 3]], open: f32, there: f32, out: &mut Vec<Grown>) {
        use super::fine_leaves::{CREEPER, TWIGS};
        let mut dice = Dice::at(self.style.seed ^ 65, cx, cz);
        if shape == 2 {
            return;
        }
        let low = b.y[0];
        for k in 0..if matches!(shape, 1 | 5) { 5 } else { 3 } {
            let (way, size, turned) = (dice.within(0.0, TAU), dice.within(0.28, 0.6), k % 2 == 0);
            let y = low - dice.within(0.0, 0.35) * (low - foot - 1.9).max(0.0);
            let at = [cx + way.sin() * (tr + size * 0.5), y, cz + way.cos() * (tr + size * 0.5)];
            out.extend(self.leaves(sun, TWIGS, turned, at, [size, size], [122.0, 104.0, 84.0], [open * 0.5, 0.8], there * 0.9));
        }
        if matches!(shape, 0 | 4) && dice.next() < 0.45 {
            for m in middles.iter().step_by(2) {
                let long = dice.within(0.5, 1.3).min((m[1] - foot - 2.0).max(0.1) * 0.5);
                out.extend(self.leaves(sun, CREEPER, dice.next() < 0.5, [m[0], m[1] - long * 0.9, m[2]], [long * 0.42, long], [78.0, 96.0, 50.0], [open * 0.45, 0.8], there * 0.85));
            }
        }
    }

    /// A bush of some heads of leaves with gaps between them, thin shoots and dark stems. Its mean is the egg it hides with.
    pub(super) fn bush(&self, sun: &Sun, land: &Land, p: &Plant, forest: bool, out: &mut Vec<Grown>) {
        let (right, far) = self.from_here(p.x, p.z);
        if far > TREES_M.min(self.reach + p.r) || !self.may_see(right, far, p.r * 1.4) || p.holds(self.at) {
            return;
        }
        let there = 1.0 - step(TREES_FADE_M, TREES_M, far);
        let mut dice = Dice::at(self.style.seed ^ 28, p.x, p.z);
        let (middle, half) = p.egg();
        let (what, tone) = (dice.next(), dice.next());
        let (first, many, base) = if what < if forest { 0.3 } else { 0.12 } {
            (BIG, 2, mix([74.0, 98.0, 44.0], [96.0, 116.0, 54.0], tone))
        } else if what < 0.6 {
            (LEAFY, 4, mix([70.0, 90.0, 42.0], [98.0, 108.0, 54.0], tone))
        } else {
            (FINE, 2, mix([86.0, 100.0, 50.0], [122.0, 120.0, 66.0], tone))
        };
        // In October some have turned.
        let turned = hash2(97, (p.x * 8.0) as i32, (p.z * 8.0) as i32) % 100;
        let base = if (turned as f32) < 100.0 * self.style.autumn { mix([142.0, 62.0, 36.0], [158.0, 112.0, 54.0], turned as f32 / 60.0) } else { base };
        let base = self.muted(base, hash2(self.style.seed ^ 62, (p.x * 8.0) as i32, (p.z * 8.0) as i32));
        let open = (self.sunny)([p.x, middle + half * 0.8, p.z]);
        let fewer = step(PLAIN_M - 18.0, PLAIN_M, far);
        let heads = 3 + (dice.next() * 2.99) as usize;
        let spin = dice.within(0.0, TAU);
        // On a slope what hangs lowest goes down with the ground.
        let sunk = |x: f32, z: f32, y: f32| y + (land.height(x, z) - p.y).min(0.0) * ((middle + 0.3 * half - y) / half).clamp(0.0, 1.0);
        let leaf = |at: [f32; 3], tile: usize, turned: bool, size: [f32; 2], hue: f32, cover: f32| {
            let to = [(at[0] - p.x) / p.r, (at[1] - middle) / half, (at[2] - p.z) / p.r];
            let falls = (0..3).map(|k| to[k] * self.style.sun[k]).sum::<f32>();
            let light = [open * (0.54 + 0.62 * falls).clamp(0.16, 1.05), 0.7 + 0.28 * (to[1] + 0.8)];
            self.leaves(sun, tile, turned, [at[0], sunk(at[0], at[2], at[1]), at[2]], size, times(base, [1.0 + 0.12 * hue, 1.0 + 0.07 * hue, 1.0]), light, cover * there)
        };
        for h in 0..heads {
            let way = spin + h as f32 * TAU / heads as f32 + dice.within(-0.5, 0.5);
            let (off, high, wide) = (dice.within(0.34, 0.5), dice.within(0.72, 1.12), dice.within(0.5, 0.68));
            let own = dice.within(-0.8, 0.8);
            let (hx, hz) = (p.x + way.sin() * off * p.r, p.z + way.cos() * off * p.r);
            // Its own egg from the ground to its own height.
            let (top, low) = (middle + half * high, middle - half * 0.85);
            for k in 0..8 {
                let up = -0.8 + 1.68 * (k as f32 + 0.5) / 8.0;
                let turn = way + k as f32 * 2.4 + dice.within(-0.4, 0.4);
                let (size, which, turned, hue) = (dice.within(0.2, 0.42), dice.next(), dice.next() < 0.5, own + dice.within(-0.6, 0.6));
                let left = if k % 2 == 1 { 1.0 - fewer } else { 1.0 };
                if left <= 0.0 {
                    continue;
                }
                let ring = (1.0 - up * up).max(0.0).sqrt() * wide * (1.0 - 0.8 * size);
                let y = low + (top - low) * (up + 1.0) / 2.0 * (1.06 - 0.3 * size);
                let size = size * (1.0 + 0.32 * fewer);
                out.extend(leaf([hx + turn.sin() * ring * p.r, y, hz + turn.cos() * ring * p.r], first + (which * many as f32) as usize, turned, [size * p.r * 1.2, size * half * 1.3], hue, left));
            }
        }
        if far > PLAIN_M {
            return;
        }
        let near = 1.0 - fewer;
        // Shoots that stand out of it.
        for k in 0..4 + (dice.next() * 3.0) as usize {
            let (way, off, tall, turned) = (spin + k as f32 * 2.1, dice.within(0.15, 0.75), dice.within(0.26, 0.42) * half, dice.next() < 0.5);
            let top = middle + half * (1.0 - off * off * 0.55) * dice.within(1.02, 1.2);
            out.extend(leaf([p.x + way.sin() * off * p.r, top - tall, p.z + way.cos() * off * p.r], SHOOT + k % 2, turned, [tall * 0.8, tall], 0.6, near));
        }
        // Stems from one foot, and ferns and herbs about it.
        for k in 0..4 {
            let way = spin + k as f32 * 1.57 + dice.within(-0.5, 0.5);
            let (x, z) = (p.x + way.sin() * 0.62 * p.r, p.z + way.cos() * 0.62 * p.r);
            let foot = [p.x + way.sin() * 0.14 * p.r, p.y - 0.15, p.z + way.cos() * 0.14 * p.r];
            out.extend(self.limb(sun, foot, [x, middle + 0.25 * half, z], [0.035, 0.014], (BARK, tone, 0.6), [104.0, 88.0, 68.0], open * 0.4, (false, near, p.y)));
            let (x, z, wide) = (p.x + way.cos() * 0.95 * p.r, p.z - way.sin() * 0.95 * p.r, dice.within(0.26, 0.42));
            let tile = if k < 2 { TUFTS + (dice.next() * 6.0) as usize } else if forest { FERN + k % 2 } else { HERB + k % 2 };
            let at = [x, land.height(x, z) + wide * 0.8, z];
            out.extend(self.leaves(sun, tile, k == 1, at, [wide, wide * 0.85], times(base, [1.06, 1.12, 1.0]), [open * 0.75, 0.95], near));
        }
    }

    /// The paint of grass at a place: green, straw and petals, each through the haze and in its light.
    #[allow(clippy::too_many_arguments)]
    fn grass_paint(&self, x: f32, bed: f32, z: f32, far: f32, forest: bool, shade: f32, tone: f32, green_by: [f32; 3]) -> ([[f32; 3]; 3], [f32; 3]) {
        let light = self.style.light([0.0, 1.0, 0.0], (self.sunny)([x, bed + 0.1, z])).map(|v| v * kept(shade));
        let (green, straw) = grasses(&self.style, x, z);
        let green = times(green, if forest { times(green_by, [0.9, 0.95, 0.9]) } else { green_by });
        let petal = [[232.0, 226.0, 212.0], [226.0, 188.0, 70.0], [176.0, 140.0, 190.0]][(hills(34, x / 14.0, z / 14.0) * 2.99) as usize];
        let (k, haze) = self.haze(far);
        let lit = |c: [f32; 3]| times(times(c, light), k).map(|v| v * tone * 1.42);
        let (a, b, c) = (lit(green), lit(straw), lit(petal));
        let less = |p: [f32; 3]| [0, 1, 2].map(|k| p[k] - a[k]);
        ([a, less(b), less(c)], haze)
    }

    /// Where a card that stands on one foot lies in the picture, how deep, and how much of it is there: from high up one looks down between the blades, and the
    /// ground alone is painted as a meadow (from_air.rs).
    fn stands_on(&self, tile: usize, foot: [f32; 3], half: f32, top: f32, right: f32, deep: f32) -> Option<((f32, f32), (f32, f32), f32, f32)> {
        if let Some(t) = &self.tilted {
            let high = top - foot[1];
            let (a, b, z, _) = self.card_tilted(t, tile, [foot[0], foot[1] + high / 2.0, foot[2]], [half, high / 2.0])?;
            return Some((a, b, z, 1.0 - step(GRASS_TO_M * 0.7, GRASS_TO_M, t.over)));
        }
        let (a, b) = (self.place(right - half, top, deep), self.place(right + half, foot[1], deep));
        (a.1 <= self.high as f32 && b.1 >= 0.0 && self.wanted(a.0, b.0)).then_some((a, b, deep, 1.0))
    }

    /// The grass about a camera in the air that flies low: every tuft and clump that stands there for him who walks, in the same place, as high and of the same
    /// kind, for they come from the same dice.
    pub(super) fn grass_from_the_air(&self, green: &Green, land: &Land) -> Vec<Grown> {
        if self.tilted.as_ref().is_none_or(|t| t.over >= GRASS_TO_M) {
            return Vec::new();
        }
        let shade = Shade::of(self, &[]);
        let net = |side: f32, reach: f32| {
            let near = (reach / side) as i32 + 1;
            let (tx, tz) = ((self.at[0] / side).floor() as i32, (self.at[2] / side).floor() as i32);
            (tz - near..=tz + near).into_par_iter().flat_map_iter(move |cz| (tx - near..=tx + near).map(move |cx| (cx, cz)))
        };
        let tufts = net(TUFT_M, SKIN_M[1]).filter_map(|(cx, cz)| self.tuft(green, land, &shade, cx, cz));
        let clumps = (0..2usize).into_par_iter().flat_map(|k| net(CLUMPS[k].0, CLUMPS[k].1[3]).filter_map({ let shade = &shade; move |(cx, cz)| self.clump(green, land, shade, k, cx, cz) }));
        tufts.chain(clumps).collect()
    }

    /// One tuft of a cell of the ground.
    fn tuft(&self, green: &Green, land: &Land, shade: &Shade, cx: i32, cz: i32) -> Option<Grown> {
        let mut dice = Dice::at(self.style.seed ^ 29, cx as f32, cz as f32);
        let (x, z) = ((cx as f32 + dice.next()) * TUFT_M, (cz as f32 + dice.next()) * TUFT_M);
        let (right, deep) = self.from_here(x, z);
        let far = right.hypot(deep);
        if deep < 0.5 || far > SKIN_M[1] || !self.may_see(right, deep, 0.6) {
            return None;
        }
        let g = green.grass(land, x, z);
        if g < 0.025 {
            return None;
        }
        // Farther away fewer stand, and wider. None comes or goes at once. A lawn stays closed.
        let short = g < 0.17;
        let part = 1.0 - if short { 0.4 } else { 0.62 } * step(6.0, SKIN_M[1], far);
        let up = ((part - dice.next()) / 0.08).clamp(0.0, 1.0);
        let bed = land.height(x, z);
        if up <= 0.0 || bed < 0.3 {
            return None;
        }
        let cover = land.cover(x, z);
        let (kind, tone) = (dice.next(), dice.next());
        let dry = dryness(x, z);
        let pick = |from: usize, many: usize, t: f32| from + ((t * many as f32) as usize).min(many - 1);
        let tile = if short {
            pick(LAWN, 2, tone)
        } else if cover == Cover::Forest && kind < 0.08 {
            pick(FERN, 2, tone)
        } else if kind < 0.11 {
            pick(HERB, 2, tone)
        } else if kind < 0.11 + 0.05 * step(0.45, 0.7, hills(33, x / 9.0, z / 9.0)) + 0.006 {
            pick(TUFTS + 8, 2, tone)
        } else if kind > 1.0 - 0.42 * dry {
            pick(TUFTS + 6, 2, tone)
        } else if kind > 0.9 - 0.45 * dry {
            pick(TUFTS + 4, 2, tone)
        } else {
            pick(TUFTS, 4, tone)
        };
        // With more detail some of the dry ones carry heavy heads, and close to water reeds stand among the grass, as high as that.
        let tile = if !self.detailed || short { tile } else if bed < 1.7 && g > 0.3 && tone < 0.4 && tile < FERN { super::fine_leaves::REED } else if (TUFTS + 4..TUFTS + 8).contains(&tile) && tone > 0.5 && g > 0.25 { super::fine_leaves::HEADS + usize::from(tone > 0.7) } else { tile };
        let high = if short { 0.05 + 0.6 * g } else { g } * dice.within(0.8, 1.12);
        let half = if short { (1.7 * high).min(0.29) } else { 0.24 + 0.4 * high } * dice.within(0.85, 1.2) / part.sqrt() * if (HERB..CLUMP).contains(&tile) { 0.85 } else { 1.0 };
        // These pictures are as high as they are wide.
        let half = if tile >= super::fine_leaves::REED { high * 0.62 } else { half };
        let high = if (HERB..CLUMP).contains(&tile) { high * 0.55 } else { high } * (1.0 + 2.0 * self.sways(x, z)[0]);
        let ((x0, y0), (x1, y1), deep, seen) = self.stands_on(tile, [x, bed - 0.02, z], half, bed + high, right, deep)?;
        let some = dice.within(0.86, 1.14);
        let (paint, haze) = self.grass_paint(x, bed, z, far, cover == Cover::Forest, shade.at(x, z), some, if (FERN..CLUMP).contains(&tile) { [0.92, 1.0, 0.84] } else { [1.0; 3] });
        let (tile, _) = self.picture(tile, 0.0);
        let cover = ((far - 0.7) / 0.9).clamp(0.0, 1.0) * (1.0 - step(SKIN_M[1] * 0.8, SKIN_M[1], far)) * up * seen;
        Some(Grown::Card(Card { z: deep, x: [x0, x1], y: [y0, y1], tile, size: size_of(tile, x1 - x0, y1 - y0), turned: dice.next() < 0.5, paint, haze, cover, falls: 0.0 }))
    }

    /// Some tufts together, from where single ones are not told apart: the ragged edge of every rise, and the grain of a far slope.
    fn clump(&self, green: &Green, land: &Land, shade: &Shade, k: usize, cx: i32, cz: i32) -> Option<Grown> {
        let (side, [a, b, c, d]) = CLUMPS[k];
        let mut dice = Dice::at(self.style.seed ^ 30 ^ (k as u64) << 8, cx as f32, cz as f32);
        let (x, z) = ((cx as f32 + dice.next()) * side, (cz as f32 + dice.next()) * side);
        let (right, deep) = self.from_here(x, z);
        let far = right.hypot(deep);
        let cover = step(a, b, far) * (1.0 - step(c, d, far));
        if deep < 0.5 || cover <= 0.0 || !self.may_see(right, deep, side) {
            return None;
        }
        let (g, bed) = (green.grass(land, x, z), land.height(x, z));
        if g < 0.1 || bed < 0.3 {
            return None;
        }
        let high = g * dice.within(0.85, 1.2);
        let half = (side * dice.within(0.6, 0.95)).min(high * 2.4);
        let ((x0, y0), (x1, y1), deep, seen) = self.stands_on(CLUMP, [x, bed + 0.05 * g, z], half, bed + high, right, deep)?;
        // Drier and greener ones, lighter and darker ones.
        let dry = dice.within(-1.0, 1.0) + dryness(x, z) - 0.4;
        let (mut paint, haze) = self.grass_paint(x, bed, z, far, land.cover(x, z) == Cover::Forest, shade.at(x, z), dice.within(0.74, 1.14), [1.0; 3]);
        paint[0] = [0, 1, 2].map(|c| paint[0][c] + paint[1][c] * (0.3 * dry).clamp(0.0, 0.5));
        let (tile, _) = self.picture(CLUMP + (dice.next() * 2.99) as usize, 0.0);
        Some(Grown::Card(Card { z: deep, x: [x0, x1], y: [y0, y1], tile, size: size_of(tile, x1 - x0, y1 - y0), turned: dice.next() < 0.5, paint, haze, cover: cover * 0.92 * seen, falls: 0.0 }))
    }
}

/// How far aside the ground is looked up, so that no border runs along the squares of the map.
pub fn torn(land: &Land, x: f32, z: f32) -> (f32, f32) {
    // Far from a border it is the same everywhere.
    let here = land.cover(x, z);
    if [(-2.2, -2.2), (2.2, -2.2), (-2.2, 2.2), (2.2, 2.2)].iter().all(|(a, b)| land.cover(x + a, z + b) == here) {
        return (0.0, 0.0);
    }
    let at = |seed: u64| 2.6 * (hills(seed, x / 2.3, z / 2.3) - 0.5) + 1.3 * (hills(seed + 1, x * 1.7, z * 1.7) - 0.5) + 0.5 * (hills(seed + 2, x * 7.0, z * 7.0) - 0.5);
    (at(43), at(46))
}

/// 0 to 1: how dry the grass is about a place.
fn dryness(x: f32, z: f32) -> f32 {
    step(0.3, 0.8, 0.65 * hills(31, x / 23.0, z / 23.0) + 0.35 * hills(32, x / 6.0, z / 6.0))
}

/// The green and the dry colour of grass about a place, in full light.
fn grasses(style: &Style, x: f32, z: f32) -> ([f32; 3], [f32; 3]) {
    let t = hills(35, x / 11.0, z / 11.0);
    (times(mix([104.0, 126.0, 56.0], [132.0, 142.0, 70.0], t), style.leaf), [186.0, 168.0, 108.0])
}

/// The grass at a place: how high it stands, and the mean colour of its blades in full light.
#[derive(Clone, Copy, Default)]
pub struct Turf {
    /// 1 on a meadow or the floor of a wood, 0 on sand, a road or a yard, and something between at a border.
    meadow: f32,
    pub(super) grown: f32,
    blades: [f32; 3],
    /// How steep the ground is.
    pub(super) slope: f32,
}

/// Ground with grass on it at a place. In turn: the colour of the blades, that of the ground between them, both in full light, what the haze leaves
/// and what it adds, how much of the ground is closed by blades, how much of it is covered with litter, and how light all of it is.
#[derive(Clone, Copy, Default)]
pub struct Sod {
    pub(super) is: [f32; 16],
    /// Earth and straw in full light, and how light level ground is where no sun reaches it, beside where it does.
    pub(super) earth: [[f32; 3]; 2],
    pub(super) dark: f32,
}

/// How large a point of the picture is on the ground, for some rows: hills not much wider than that are left out.
pub struct Grain {
    size: usize,
    tiny: f32,
    small: f32,
    /// Where tufts stand close, two rows of the ground between them may look alike.
    pub every: usize,
    /// With more detail no point of it is seen as a square.
    pub soft: bool,
}

#[inline]
pub(super) fn part_of(wide: f32, w: f32) -> f32 {
    (1.5 - 2.6 * wide / w).clamp(0.0, 1.0)
}

impl Turf {
    pub(super) fn between(&self, b: &Turf, t: f32) -> Turf {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Turf { meadow: m(self.meadow, b.meadow), grown: m(self.grown, b.grown), blades: mix(self.blades, b.blades, t), slope: m(self.slope, b.slope) }
    }
}

impl Sod {
    pub(super) fn between(&self, b: &Sod, t: f32) -> Sod {
        Sod { is: std::array::from_fn(|k| self.is[k] + (b.is[k] - self.is[k]) * t), ..*self }
    }
}

/// How far the places lie at which a line of sight asks what grows, one after the other.
fn ladder() -> &'static [f32] {
    static LADDER: OnceLock<Vec<f32>> = OnceLock::new();
    LADDER.get_or_init(|| std::iter::successors(Some(0.0f32), |far| Some(far * 1.085 + 0.12)).take_while(|far| *far < 500.0).collect())
}

/// Every so many lines of the picture one asks for all; the lines between two of them take what lies between.
const RAY: usize = 8;

/// The grass and its colours at every rung of every asking line. Neighbours see nearly the same, and to ask is dear.
pub struct Fan(Vec<(Turf, Sod)>);

impl Fan {
    /// `look`: what is seen in a line (0 is the left edge of the picture) so far away.
    pub fn of(wide: usize, look: impl Fn(f32, f32) -> (Turf, Sod) + Sync) -> Self {
        let rungs = ladder();
        Fan((0..=wide / RAY).into_par_iter().flat_map_iter(|k| rungs.iter().map(|far| look((k * RAY) as f32, far.max(0.1))).collect::<Vec<_>>()).collect())
    }

    fn at(&self, x: f32, rung: usize) -> (Turf, Sod) {
        let (n, k) = (ladder().len(), (x / RAY as f32) as usize);
        let (a, b, t) = (&self.0[k * n + rung], &self.0[((k + 1) * n + rung).min(self.0.len() - 1)], x / RAY as f32 - k as f32);
        (a.0.between(&b.0, t), a.1.between(&b.1, t))
    }
}

/// The two places of a line of sight between which it is now looked at. They lie equally far on every line, so that nothing jumps from line to line.
#[derive(Default)]
pub struct Rungs<'a> {
    fan: Option<(&'a Fan, f32)>,
    rung: usize,
    at: [f32; 2],
    turf: [Turf; 2],
    sod: [Option<Sod>; 2],
}

impl<'a> Rungs<'a> {
    /// For line `x`, with what is known of its neighbours.
    pub fn of(fan: Option<&'a Fan>, x: f32) -> Self {
        Rungs { fan: fan.map(|f| (f, x)), ..Rungs::default() }
    }

    /// Goes on until `far` metres lie between the two.
    #[inline]
    pub fn reach(&mut self, far: f32, look: impl Fn(f32) -> Turf) {
        if far <= self.at[1] {
            return;
        }
        let rungs = ladder();
        let last = self.rung;
        while self.rung + 2 < rungs.len() && rungs[self.rung + 1] < far {
            self.rung += 1;
        }
        let (from, to) = (rungs[self.rung], rungs[self.rung + 1]);
        let next = self.rung == last + 1 && self.at[1] > 0.0;
        if next {
            (self.turf[0], self.sod[0]) = (self.turf[1], self.sod[1]);
        }
        for k in usize::from(next)..2 {
            (self.turf[k], self.sod[k]) = match self.fan {
                Some((fan, x)) => {
                    let (turf, sod) = fan.at(x, self.rung + k);
                    (turf, Some(sod))
                }
                None => (look([from, to][k].max(0.1)), None),
            };
        }
        self.at = [from, to];
    }

    /// Whether nothing grows at either place.
    pub fn bare(&self) -> bool {
        self.turf[0].grown.max(self.turf[1].grown) <= 0.0
    }

    /// How much of the earth is hidden at a place between the two: nothing on a road, a slope of rock or at the edge of either.
    pub fn closed(&self, far: f32) -> f32 {
        let steep = self.turf[0].slope + (self.turf[1].slope - self.turf[0].slope) * self.between(far);
        step(0.08, 0.26, self.grown(far)) * (1.0 - step(0.34, 0.5, steep))
    }

    /// From how far on a meadow with more detail is painted as a whole: where the grass is high one hardly sees between its blades a few steps off.
    pub fn whole(&self, far: f32) -> f32 {
        let high = ((self.grown(far) - 0.08) / 0.24).clamp(0.0, 1.0);
        step(11.0 - 9.0 * high, 19.0 - 16.0 * high, far)
    }

    fn between(&self, far: f32) -> f32 {
        ((far - self.at[0]) / (self.at[1] - self.at[0])).clamp(0.0, 1.0)
    }

    fn grown(&self, far: f32) -> f32 {
        self.turf[0].grown + (self.turf[1].grown - self.turf[0].grown) * self.between(far)
    }

    /// How high the closed skin of the grass stands over the ground, from where tufts are not told apart.
    #[inline]
    pub fn skin(&self, x: f32, z: f32, far: f32) -> f32 {
        if !(SKIN_M[0]..GRASS_FAR).contains(&far) {
            return 0.0;
        }
        let grown = self.grown(far);
        if grown < 0.05 { 0.0 } else { grown * step(SKIN_M[0], SKIN_M[1], far) * rough(x, z, far) }
    }

    /// Makes the colours of both places ready, now that something between them is seen.
    pub fn paint(&mut self, make: impl Fn(f32, &Turf) -> Sod) {
        for k in 0..2 {
            if self.sod[k].is_none() {
                self.sod[k] = Some(make(self.at[k], &self.turf[k]));
            }
        }
    }

    /// `wide`: metres of ground in a point of the picture.
    #[inline]
    pub fn grain(&self, far: f32, wide: f32, soft: bool) -> Grain {
        let litter = &tiles()[LITTER].sizes;
        let points = (wide * litter[0].w as f32 / LITTER_M * 1.23).max(1.0) as u32;
        Grain { size: (points.ilog2() as usize).min(litter.len() - 1), tiny: 2.0 * part_of(wide, 0.24), small: 2.0 * part_of(wide, 0.8), soft, every: if soft || far > SKIN_M[0] || self.grown(far) < 0.16 { 1 } else if far > 5.0 { 2 } else { 3 } }
    }

    /// The colour of a place `far` away. `open`: how much of the sun reaches it, `shade`: how much of the sky.
    #[inline]
    pub fn at(&self, grain: &Grain, far: f32, x: f32, z: f32, open: f32, shade: f32) -> [f32; 3] {
        let [Some(a), Some(b)] = &self.sod else { return [0.0; 3] };
        let t = self.between(far);
        let [b0, b1, b2, r0, r1, r2, k0, k1, k2, h0, h1, h2, closed, litter, tone, _]: [f32; 16] = std::array::from_fn(|k| a.is[k] + (b.is[k] - a.is[k]) * t);
        let (blades, mut root) = ([b0, b1, b2], [r0, r1, r2]);
        let kept = (a.dark + (1.0 - a.dark) * open) * kept(shade);
        let tiny = if grain.tiny > 0.0 { (hills(38, x / 0.24, z / 0.24) - 0.5) * grain.tiny } else { 0.0 };
        let small = if grain.small > 0.0 { (hills(39, x / 0.8, z / 0.8) - 0.5) * grain.small } else { 0.0 };
        // Between clumps it is dark.
        let gaps = step(0.12, 0.75, -0.6 * tiny - 0.7 * small);
        let light = (tone + 0.2 * tiny + 0.24 * small - 0.24 * gaps).max(0.4);
        if litter > 0.0 {
            let size = &tiles()[LITTER].sizes[grain.size];
            // Its sides are powers of two.
            let at = |v: f32, n: usize| below(v * (n as f32 / LITTER_M)) as usize & (n - 1);
            let [_, l, dry, green] = if grain.soft && grain.size == 0 {
                // With more detail its points are not seen as squares from near.
                let by = size.w as f32 / LITTER_M;
                let (u, v) = (x * by - 0.5, z * by - 0.5);
                let (i, j) = (below(u), below(v));
                let (tu, tv) = (u - i as f32, v - j as f32);
                let of = |a: i32, b: i32| size.points[((i + a) as usize & (size.w - 1)) * size.h + ((j + b) as usize & (size.h - 1))];
                let (a, b, c, d) = (of(0, 0), of(1, 0), of(0, 1), of(1, 1));
                std::array::from_fn(|k| ((f32::from(a[k]) * (1.0 - tu) + f32::from(b[k]) * tu) * (1.0 - tv) + (f32::from(c[k]) * (1.0 - tu) + f32::from(d[k]) * tu) * tv) / 255.0)
            } else {
                size.points[at(x, size.w) * size.h + at(z, size.h)].map(|v| f32::from(v) / 255.0)
            };
            let l = l * litter * tone * 1.55;
            let rest = (1.0 - dry - green).max(0.0);
            root = [0, 1, 2].map(|k| root[k] * (1.0 - litter) + l * (a.earth[0][k] * rest + a.earth[1][k] * dry + blades[k] * 1.5 * green));
        }
        let c = [0, 1, 2].map(|k| (root[k] * (1.0 - closed) + blades[k] * light * closed) * kept);
        [c[0] * k0 + h0, c[1] * k1 + h1, c[2] * k2 + h2]
    }
}

impl Turf {
    pub fn at(green: &Green, land: &Land, style: &Style, x: f32, z: f32, far: f32) -> Self {
        let grown = green.grass(land, x, z);
        let meadow = f32::from(matches!(land.cover(x, z), Cover::Field | Cover::Forest));
        if grown <= 0.0 {
            return Turf { meadow, ..Turf::default() };
        }
        let (leaf, straw) = grasses(style, x, z);
        let blades = mix(leaf, straw, 0.12 + 0.42 * dryness(x, z)).map(|v| v * (1.0 + 0.26 * (hills(40, x / 4.5, z / 4.5) - 0.5)));
        let reach = (far * 0.05).clamp(0.5, 2.0);
        let slope = (land.height(x + reach, z) - land.height(x - reach, z)).hypot(land.height(x, z + reach) - land.height(x, z - reach)) / (2.0 * reach);
        Turf { meadow, grown, blades, slope }
    }

    /// The colours of ground with grass on it, seen from so far: near by what lies between the tufts, farther off the mean of the blades with the
    /// patches of a meadow. `root`: the ground under it in full light; `haze`: what it leaves and adds.
    pub fn sod(&self, style: &Style, root: [f32; 3], x: f32, z: f32, far: f32, haze: [[f32; 3]; 2]) -> Sod {
        let (light, dark) = (style.light([0.0, 1.0, 0.0], 1.0), style.light([0.0, 1.0, 0.0], 0.0));
        let earth = [[150.0, 128.0, 92.0], [214.0, 188.0, 128.0]].map(|c| times(c, light));
        let sod = |blades: [f32; 3], root: [f32; 3], closed: f32, litter: f32, tone: f32| {
            let [[k0, k1, k2], [h0, h1, h2]] = haze;
            Sod { is: [blades[0], blades[1], blades[2], root[0], root[1], root[2], k0, k1, k2, h0, h1, h2, closed, litter, tone, 0.0], earth, dark: dark[1] / light[1] }
        };
        if self.grown <= 0.0 {
            return sod(root, root, 0.0, 0.0, 1.0);
        }
        let wave = |seed: u64, w: f32| (hills(seed, x / w, z / w) - 0.5) * 2.0 * part_of(far * 0.018, w);
        let (small, some, broad) = (wave(39, 0.8), wave(41, 2.6), wave(42, 9.0));
        let near = 1.0 - step(SKIN_M[0] * 0.5, SKIN_M[1], far);
        let straw = (0.34 * some + 0.3 * broad + 0.16 * small).clamp(0.0, 0.5);
        let blades = times(mix(self.blades, [178.0, 160.0, 104.0], straw), light).map(|v| v * (0.92 - 0.22 * near));
        let worn = step(0.32, 0.6, self.slope + 0.22 * some + 0.16 * small) * 0.55;
        sod(
            blades,
            mix(root, times([146.0, 122.0, 86.0], light), worn),
            (self.grown / 0.16).clamp(0.0, 1.0) * (0.88 - 0.42 * near) * (1.0 - worn),
            0.85 * (1.0 - step(16.0, 34.0, far)) * (self.grown / 0.03).clamp(0.0, 1.0),
            1.0 + 0.2 * some + 0.16 * broad,
        )
    }
}

/// Which part of its height the skin has at a place: rough where one can still tell, level where the steps are longer than its hills.
#[inline]
fn rough(x: f32, z: f32, far: f32) -> f32 {
    0.62 + 0.7 * (1.0 - far / 160.0) * (hills(36, x * 5.0, z * 5.0) - 0.5)
}

impl Growth {
    /// What grows about an eye. `only_lines`: which lines of the picture will be painted.
    pub fn around(game: &Battle, green: &Green, eye: &Eye, only_lines: &(dyn Fn(usize) -> bool + Sync)) -> Self {
        let sun = eye.sun();
        let cells = game.cells_across() as i32;
        let (ex, ez) = (eye.at[0], eye.at[2]);
        let far = TREES_M.min(eye.reach + CELL);
        let reach = (far / CELL) as i32 + 1;
        let (mx, mz) = ((ex / CELL).floor() as i32, (ez / CELL).floor() as i32);
        let rows: Vec<(Vec<Grown>, Vec<Darkens>)> = (mz - reach..=mz + reach)
            .into_par_iter()
            .filter(|z| (0..cells).contains(z))
            .map(|cz| {
                let (mut out, mut dark) = (Vec::new(), Vec::new());
                for cx in (mx - reach).max(0)..=(mx + reach).min(cells - 1) {
                    let (right, deep) = eye.from_here((cx as f32 + 0.5) * CELL, (cz as f32 + 0.5) * CELL);
                    if deep > far + CELL || !eye.may_see(right, deep, CELL) {
                        continue;
                    }
                    let here = |x: f32, z: f32| (x / CELL) as i32 == cx && (z / CELL) as i32 == cz;
                    let shades = deep < SHADE_M[1] * SHADE_N as f32 / 2.0;
                    for &i in &game.grid_at(cx as usize, cz as usize)[..] {
                        let b = &game.blocks[i as usize];
                        let (x, z, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
                        // Every tree once, from the cell its foot is in.
                        if !here(x, z) {
                            continue;
                        }
                        if b.solid == Solid::Leaves {
                            let trunk = (i > 0).then(|| &game.blocks[i as usize - 1]).filter(|t| t.solid == Solid::Trunk);
                            eye.tree(&sun, &game.land, trunk, b, &mut out);
                        }
                        let (wide, full, by) = match b.solid {
                            Solid::Leaves => (r * 1.15, r * 0.3, 0.32),
                            Solid::Trunk => (r * 3.4, r * 0.9, 0.5),
                            Solid::Rock => (r * 1.1 + 0.45, r * 0.9, 0.42),
                            _ => continue,
                        };
                        if shades {
                            dark.push(Darkens { at: [x, z], wide, full, by });
                        }
                    }
                    for &i in &green.grid[(cz * cells + cx) as usize] {
                        let p = &green.plants[i as usize];
                        if here(p.x, p.z) {
                            eye.bush(&sun, &game.land, p, game.land.cover(p.x, p.z) == Cover::Forest, &mut out);
                            if shades {
                                dark.push(Darkens { at: [p.x, p.z], wide: p.r * 1.45, full: p.r * 0.75, by: 0.62 });
                            }
                        }
                    }
                }
                (out, dark)
            })
            .collect();
        let (trees, dark): (Vec<_>, Vec<_>) = rows.into_iter().unzip();
        let dark: Vec<Darkens> = dark.into_iter().flatten().collect();
        let shade = Shade::of(eye, &dark);
        // Every cell of a net over the ground that may be in the picture.
        let net = |side: f32, reach: f32| {
            let near = (reach / side) as i32 + 1;
            let (tx, tz) = ((ex / side).floor() as i32, (ez / side).floor() as i32);
            (tz - near..=tz + near).into_par_iter().flat_map_iter(move |cz| {
                (tx - near..=tx + near).filter_map(move |cx| {
                    let (right, deep) = eye.from_here((cx as f32 + 0.5) * side, (cz as f32 + 0.5) * side);
                    (deep > 0.0 && deep < reach + side && eye.may_see(right, deep, side + 0.6)).then_some((cx, cz))
                })
            })
        };
        let shade_of = &shade;
        let tufts = net(TUFT_M, SKIN_M[1].min(eye.reach)).filter_map(|(cx, cz)| eye.tuft(green, &game.land, shade_of, cx, cz));
        let clumps = (0..2usize).into_par_iter().flat_map(|k| net(CLUMPS[k].0, CLUMPS[k].1[3].min(eye.reach)).filter_map(move |(cx, cz)| eye.clump(green, &game.land, shade_of, k, cx, cz)));
        let all: Vec<Grown> = trees.into_par_iter().flatten_iter().chain(tufts).chain(clumps).collect();
        let mut order: Vec<(f32, u32)> = all.iter().enumerate().map(|(i, g)| (g.z(), i as u32)).collect();
        order.par_sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        // First to the parts of the picture it touches, then to the lines of each part.
        let mut parts: Vec<Vec<(u32, u32, u32)>> = vec![Vec::new(); eye.wide.div_ceil(PART)];
        for (_, i) in order {
            let [a, b] = all[i as usize].across();
            let (a, b) = (a.max(0.0) as usize, (b.max(0.0).ceil() as usize).min(eye.wide));
            if a < b {
                for part in &mut parts[a / PART..=(b - 1) / PART] {
                    part.push((i, a as u32, b as u32));
                }
            }
        }
        let lines: Vec<(Vec<u32>, Vec<u32>)> = parts
            .par_iter()
            .enumerate()
            .map(|(k, things)| {
                let first = k * PART;
                let wanted: [bool; PART] = std::array::from_fn(|x| first + x < eye.wide && only_lines(first + x));
                let across = |a: u32, b: u32| (a as usize).max(first) - first..(b as usize).min(first + PART) - first;
                let mut from = vec![0u32; PART + 1];
                for (_, a, b) in things {
                    for x in across(*a, *b) {
                        from[x + 1] += u32::from(wanted[x]);
                    }
                }
                for x in 0..PART {
                    from[x + 1] += from[x];
                }
                let (mut at, mut list) = (from.clone(), vec![0u32; from[PART] as usize]);
                for (i, a, b) in things {
                    for x in across(*a, *b).filter(|x| wanted[*x]) {
                        list[at[x] as usize] = *i;
                        at[x] += 1;
                    }
                }
                (from, list)
            })
            .collect();
        let given: Vec<bool> = game.fighters.iter().map(|f| game.given_away(f)).collect();
        Growth { all, lines, some_given: given.contains(&true), given, shade, fan: None }
    }

    /// How much of the sky reaches the ground at a place: 1 in the open, less beside a trunk, under a crown and in a bush.
    #[inline]
    pub fn shade(&self, x: f32, z: f32) -> f32 {
        self.shade.at(x, z)
    }

    /// What stands in line `x`, the farthest first.
    fn stands(&self, x: usize) -> &[u32] {
        let (from, list) = &self.lines[x / PART];
        &list[from[x % PART] as usize..from[x % PART + 1] as usize]
    }

    /// Line `x` before anything is painted. What stands behind a wall that shuts it off after `shut` metres is left out.
    pub fn line<const H: usize>(&self, x: usize, shut: f32, square: f32) -> Line<H> {
        Line { next: self.stands(x).partition_point(|i| self.all[*i as usize].z() > (shut + 1.0) * square), ..Line::default() }
    }

    /// Paints what grows in line `x` as far as `until` metres and farther, over what is there.
    #[allow(clippy::too_many_arguments)]
    pub fn paint<const H: usize>(&self, x: usize, until: f32, line: &mut Line<H>, out: &mut [[u8; 3]; H], whose: &mut [u16; H], depth: &[f32; H], square: f32, beyond: &dyn Fn(f32) -> Option<([f32; 3], f32)>) {
        let list = &self.stands(x)[line.next..];
        let many = list.partition_point(|i| self.all[*i as usize].z() >= until * square);
        if many == 0 {
            return;
        }
        line.next += many;
        let given = |who: u16| who > 1 && self.given[who as usize - 1];
        // Who is given away is seen through leaves, but wood before him stays before him. First, for nothing of it is left to see behind the leaves.
        if self.some_given && whose.iter().any(|who| given(*who)) {
            let wood = |g: &Grown| matches!(g, Grown::Limb(l) if l.solid);
            self.lay(x, &list[..many], line, out, whose, depth, square, beyond, &wood, &given);
        }
        self.lay(x, &list[..many], line, out, whose, depth, square, beyond, &|_| true, &|who| !given(who));
    }

    /// Lays those of a list that count over the points of those whom they hide.
    #[allow(clippy::too_many_arguments)]
    fn lay<const H: usize>(&self, x: usize, list: &[u32], line: &mut Line<H>, out: &mut [[u8; 3]; H], whose: &mut [u16; H], depth: &[f32; H], square: f32, beyond: &dyn Fn(f32) -> Option<([f32; 3], f32)>, counts: &dyn Fn(&Grown) -> bool, hides: &dyn Fn(u16) -> bool) {
        let at = x as f32 + 0.5;
        // From near to far, so that what is behind enough leaves is not looked up at all; then all of it over what is there.
        let over = &mut line.over;
        let (mut from, mut to) = (H, 0);
        // All rows from the first to the second are closed: grass near the eye shuts off the feet of what stands behind it.
        let mut shut = (H, H);
        let most = list.first().map_or(0.0, |i| self.all[*i as usize].z() / square) + 1e-3;
        for grown in list.iter().rev().map(|i| &self.all[*i as usize]).filter(|g| counts(g)) {
            let far = grown.z() / square;
            let blue = beyond(far);
            let (a, b) = match grown {
                Grown::Card(c) => paint_card(c, at, over, far, depth, blue, shut),
                Grown::Limb(l) => paint_limb(l, at, over, far - 0.3, depth, blue),
            };
            (from, to) = (from.min(a), to.max(b));
            for y in if line.far.is_empty() { 0..0 } else { a..b } {
                if over[y][3] > 0.4 && line.far[y] > most {
                    line.far[y] = far;
                }
            }
            if shut.0 == H && b > 0 {
                shut = (b, b);
            }
            while shut.0 > 0 && over[shut.0 - 1][3] > CLOSED {
                shut.0 -= 1;
            }
        }
        for y in from..to {
            let [r, g, b, a] = std::mem::take(&mut over[y]);
            let who = whose[y];
            if a <= 0.0 || !hides(who) {
                continue;
            }
            if who > 1 {
                if line.who[y] != who {
                    (line.who[y], line.clear[y]) = (who, 1.0);
                }
                line.clear[y] *= 1.0 - a;
                if line.clear[y] < 0.5 {
                    whose[y] = 0;
                }
            }
            for (v, c) in out[y].iter_mut().zip([r, g, b]) {
                *v = (f32::from(*v) * (1.0 - a) + c + 0.5).clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Lays a point behind what already covers it. The colour comes multiplied by how much it covers.
pub(super) fn behind(point: &mut [f32; 4], a: f32, c: [f32; 3], blue: Option<([f32; 3], f32)>) {
    let left = 1.0 - point[3];
    let c = blue.map_or(c, |(b, much)| [0, 1, 2].map(|k| c[k] * (1.0 - much) + b[k] * much * a));
    for k in 0..3 {
        point[k] += c[k] * left;
    }
    point[3] += a * left;
}

/// So much covered counts as closed.
const CLOSED: f32 = 0.91;

/// Which copy of a small picture fits a card so many points wide and high.
fn size_of(tile: usize, wide: f32, tall: f32) -> usize {
    let sizes = &self::tile(tile).sizes;
    let times = (sizes[0].w as f32 / wide.max(1e-3)).max(sizes[0].h as f32 / tall.max(1e-3));
    ((times.max(1.0).log2() + 0.35) as usize).min(sizes.len() - 1)
}

/// What a colour is multiplied by: from -1, young and dark, to 1, dead and brown.
#[inline]
fn beside_green(hue: f32) -> [f32; 3] {
    if hue > 0.0 { let h = hue * hue; [1.0 + 0.50 * h, 1.0 - 0.10 * h, 1.0 + 0.10 * h] } else { [1.0 + 0.62 * hue, 1.0 + 0.16 * hue, 1.0 + 0.30 * hue] }
}

/// Paints one card where the ground is not before it, and says which rows it may have touched.
pub(super) fn paint_card<const H: usize>(c: &Card, at: f32, over: &mut [[f32; 4]; H], far: f32, depth: &[f32; H], blue: Option<([f32; 3], f32)>, shut: (usize, usize)) -> (usize, usize) {
    let (wide, tall) = (c.x[1] - c.x[0], c.y[1] - c.y[0]);
    if c.y[0] >= shut.0 as f32 && c.y[1] <= shut.1 as f32 {
        return (H, 0);
    }
    let u = (at - c.x[0]) / wide;
    // Narrower than a point it covers only its part of the line.
    let thin = wide.min(1.0);
    if (!(0.0..1.0).contains(&u) && wide > 1.0) || tall <= 0.01 {
        return (H, 0);
    }
    let u = u.clamp(0.0, 0.999);
    let u = if c.turned { 1.0 - u } else { u };
    let size = &tile(c.tile).sizes[c.size];
    let (w, h) = (size.w as f32, size.h as f32);
    let fu = (u * w - 0.5).max(0.0);
    let (u0, tu) = (fu as usize, fu.fract());
    let (left, right) = (&size.points[u0 * size.h..][..size.h], &size.points[(u0 + 1).min(size.w - 1) * size.h..][..size.h]);
    let (from, to) = ((c.y[0].max(0.0)) as usize, (c.y[1].ceil().max(0.0) as usize).min(H));
    let to = if to <= shut.1 { to.min(shut.0) } else { to };
    let per = h / tall;
    let a = c.cover * thin;
    let hued = !size.hues.is_empty();
    // The blades of a tuft grow from a round of ground and not from one line: each goes down as far as its own foot.
    let far = if hued && (TUFTS + FINE_ONES..SHOOT + FINE_ONES).contains(&c.tile) || hued && c.tile >= super::fine_leaves::REED + FINE_ONES { far - 0.34 * (hash2(91, (u * 46.0) as i32, c.tile as i32) & 255) as f32 / 255.0 } else { far };
    for y in from..to {
        let v = (y as f32 + 0.5 - c.y[0]) * per;
        if v < 0.0 || v >= h || over[y][3] > CLOSED || depth[y] < far {
            continue;
        }
        let m: [f32; 4] = if per >= 1.0 {
            // Smaller than its picture: the nearest point up and down is enough.
            let (p, q) = (left[v as usize], right[v as usize]);
            if p[0] | q[0] < 3 {
                continue;
            }
            std::array::from_fn(|i| (f32::from(p[i]) * (1.0 - tu) + f32::from(q[i]) * tu) / 255.0)
        } else {
            let fv = (v - 0.5).max(0.0);
            let (v0, tv) = (fv as usize, fv.fract());
            let v1 = (v0 + 1).min(size.h - 1);
            let (p, q, r, s) = (left[v0], right[v0], left[v1], right[v1]);
            if p[0] | q[0] | r[0] | s[0] < 3 {
                continue;
            }
            let k = [(1.0 - tu) * (1.0 - tv), tu * (1.0 - tv), (1.0 - tu) * tv, tu * tv].map(|k| k / 255.0);
            std::array::from_fn(|i| f32::from(p[i]) * k[0] + f32::from(q[i]) * k[1] + f32::from(r[i]) * k[2] + f32::from(s[i]) * k[3])
        };
        if m[0] <= 0.0 {
            continue;
        }
        let by = 1.0 / m[0];
        let (first, second) = (m[2] * by, m[3] * by);
        if hued {
            // The nearer of the points it lies between: what it is beside green need not be smooth.
            let hue = f32::from(size.hues[(if tu < 0.5 { u0 } else { (u0 + 1).min(size.w - 1) }) * size.h + (v as usize).min(size.h - 1)]) / 127.5 - 1.0;
            let (hued, tall) = (beside_green(hue), 1.0 + c.falls * (1.0 - 2.0 * v / h));
            behind(&mut over[y], m[0] * a, std::array::from_fn(|i| a * (m[1] * tall * hued[i] * (c.paint[0][i] + c.paint[1][i] * first + c.paint[2][i] * second).max(0.0) + m[0] * c.haze[i])), blue);
            continue;
        }
        behind(&mut over[y], m[0] * a, std::array::from_fn(|i| a * (m[1] * (c.paint[0][i] + c.paint[1][i] * first + c.paint[2][i] * second).max(0.0) + m[0] * c.haze[i])), blue);
    }
    (from, to)
}

/// A point of a stem with more detail: its furrows take the light, and where it is always damp moss lies on it.
#[allow(clippy::too_many_arguments)]
fn bark_at(l: &Limb, size: &Size, u: f32, v: f32, across: f32, upright: bool, edge: f32, mossy: f32, point: &mut [f32; 4], blue: Option<([f32; 3], f32)>) {
    let (x, y) = (u.rem_euclid(1.0) * size.w as f32 - 0.5, v.rem_euclid(1.0) * size.h as f32 - 0.5);
    let (i, j) = (below(x), below(y));
    let (tx, ty) = (x - i as f32, y - j as f32);
    // Its sides are powers of two.
    let at = |a: i32, b: i32| ((i + a) as usize & (size.w - 1)) * size.h + ((j + b) as usize & (size.h - 1));
    let four = [(at(0, 0), (1.0 - tx) * (1.0 - ty)), (at(1, 0), tx * (1.0 - ty)), (at(0, 1), (1.0 - tx) * ty), (at(1, 1), tx * ty)];
    let of = |k: usize| four.iter().map(|(i, w)| f32::from(size.points[*i][k]) * w).sum::<f32>() / 255.0;
    let (light, lean, rise) = (of(1), (of(2) - 0.5) * 2.2, (of(3) - 0.5) * 2.2);
    let hue = four.iter().map(|(i, w)| f32::from(size.hues[*i]) * w).sum::<f32>() / 127.5 - 1.0;
    let front = (1.0 - across * across).max(0.0).sqrt();
    // The side of a furrow looks elsewhere than the stem.
    let (aside, ahead) = (across + lean * front, front - lean * across);
    let falls = (if upright { aside * l.to_sun[0] + rise * l.to_sun[1] } else { aside * l.to_sun[1] + rise * l.to_sun[0] } + ahead * l.to_sun[2] * 0.85 + 0.08).max(0.0);
    let round = (0.5 + 0.5 * front) * (1.0 - 0.35 * lean.abs().min(1.0));
    let moss = (mossy * (0.35 + 0.75 * (across * l.moss[0] + front * l.moss[1])) + 0.9 * (-hue) - 0.55).clamp(0.0, 1.0) * mossy;
    let pale = hue.max(0.0) * 0.8;
    let c: [f32; 3] = std::array::from_fn(|k| {
        let own = 1.0 + ([0.70, 0.92, 0.50][k] - 1.0) * (moss * 1.4).min(1.0);
        light * (own + ([1.18, 1.28, 1.12][k] - own) * pale)
    });
    behind(point, edge, std::array::from_fn(|k| edge * (c[k] * (l.shade[k] * round + l.sun[k] * falls) + l.haze[k])), blue);
}

pub(super) fn paint_limb<const H: usize>(l: &Limb, at: f32, over: &mut [[f32; 4]; H], far: f32, depth: &[f32; H], blue: Option<([f32; 3], f32)>) -> (usize, usize) {
    let (dx, dy) = (l.x[1] - l.x[0], l.y[1] - l.y[0]);
    let upright = dy.abs() >= dx.abs();
    let between = |v: [f32; 2], s: f32| v[0] + (v[1] - v[0]) * s;
    let (tile, fine) = (tile(l.tile), l.tile >= FINE_ONES);
    // All around is as long as once along.
    let around = l.girth;
    let points = tile.sizes[0].w as f32 / around / l.per_m;
    let size = &tile.sizes[((points.max(1.0).log2() + 0.5) as usize).min(tile.sizes.len() - 1)];
    let mut draw = |y: usize, s: f32, across: f32, edge: f32| {
        let edge = edge * l.cover;
        if edge <= 0.0 || over[y][3] > CLOSED || depth[y] < far {
            return;
        }
        let across = across.clamp(-1.0, 1.0);
        let (u, v) = (l.around + across.asin() / TAU, between(l.along, s) / around);
        if fine {
            return bark_at(l, size, u, v, across, upright, edge, between(l.mossy, s), &mut over[y], blue);
        }
        let (u, v) = ((u.rem_euclid(1.0) * size.w as f32) as usize % size.w, (v.rem_euclid(1.0) * size.h as f32) as usize % size.h);
        let light = f32::from(size.points[u * size.h + v][1]) / 255.0;
        let front = (1.0 - across * across).max(0.0).sqrt();
        let falls = (if upright { across * l.to_sun[0] } else { across * l.to_sun[1] } + front * l.to_sun[2] * 0.8 + 0.12).max(0.0);
        let round = 0.62 + 0.38 * front;
        behind(&mut over[y], edge, std::array::from_fn(|k| edge * (light * (l.shade[k] * round + l.sun[k] * falls) + l.haze[k])), blue);
    };
    if upright {
        if dy.abs() < 0.01 {
            return (H, 0);
        }
        let slant = (1.0 + (dx / dy).powi(2)).sqrt();
        let (from, to) = (l.y[0].min(l.y[1]), l.y[0].max(l.y[1]));
        let (from, to) = (from.max(0.0) as usize, (to.ceil().max(0.0) as usize).min(H));
        for y in from..to {
            let s = ((y as f32 + 0.5 - l.y[0]) / dy).clamp(0.0, 1.0);
            let (x, half) = (between(l.x, s), between(l.half, s) * slant);
            let w = half.max(0.5);
            draw(y, s, (at - x) / w, (w - (at - x).abs() + 0.5).min(1.0) * (half * 2.0).min(1.0));
        }
        (from, to)
    } else {
        let s = (at - l.x[0]) / dx;
        if !(0.0..=1.0).contains(&s) {
            return (H, 0);
        }
        let slant = (1.0 + (dy / dx).powi(2)).sqrt();
        let (mid, half) = (between(l.y, s), between(l.half, s) * slant);
        let w = half.max(0.5);
        let (from, to) = ((mid - w - 1.0).max(0.0) as usize, ((mid + w + 1.0).ceil().max(0.0) as usize).min(H));
        for y in from..to {
            let off = y as f32 + 0.5 - mid;
            draw(y, s, -off / w, (w - off.abs() + 0.5).min(1.0) * (half * 2.0).min(1.0));
        }
        (from, to)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BattleConfig, FRAME_H, FRAME_W};
    use super::*;

    fn island(seed: u64) -> Battle {
        Battle::new(seed, BattleConfig { size_m: 300.0, bots: 1, green: true, close: true, real: true, ..BattleConfig::default() })
    }

    /// Leaves are drawn where a look or a round is stopped, and sky where it goes through.
    #[test]
    fn a_crown_is_drawn_where_it_stops_a_look() {
        let mut kinds = [[0u32; 3]; 5];
        for seed in [11u64, 12, 13, 14] {
            let mut game = island(seed);
            game.fighters[1].x = 2.0;
            let crowns: Vec<Block> = game.blocks.iter().filter(|b| b.solid == Solid::Leaves).copied().collect();
            for b in &crowns {
                let kind = crown_of(&game.land, b, true) as usize;
                let (x, z) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0 - 13.0);
                if kinds[kind][2] >= 8 || !(20.0..280.0).contains(&z) || !game.free(x, z) || game.land.height(x, z) < 0.6 {
                    continue;
                }
                game.set_down(x, z, 0.0);
                game.fighters[0].pitch = 0.3;
                let (frame, eye) = (game.clear_frame(), game.camera());
                let focal = super::super::view::focal();
                let horizon = FRAME_H as f32 / 2.0 + focal * 0.3f32.tan();
                let (mut same, mut all) = (0, 0);
                for py in (4..FRAME_H).step_by(7) {
                    for px in (4..FRAME_W).step_by(7) {
                        let (right, up) = ((px as f32 + 0.5 - FRAME_W as f32 / 2.0) / focal, (horizon - py as f32 - 0.5) / focal);
                        let at = [eye[0] + right * 13.0, eye[1] + up * 13.0];
                        if at[0] < b.lo[0] || at[0] > b.hi[0] || at[1] < b.y[0] || at[1] > b.y[1] || up < 0.05 {
                            continue;
                        }
                        let long = (1.0 + right * right + up * up).sqrt();
                        let d = [right / long, up / long, 1.0 / long];
                        let stops = game.first_block(eye, d, 330.0) < 329.0;
                        let c = frame.pixel(px, py).map(i32::from);
                        // The sky is blue, and nothing that grows is.
                        let drawn = c[2] < c[1] - 4;
                        all += 1;
                        same += u32::from(stops == drawn);
                    }
                }
                if all > 100 {
                    kinds[kind] = [kinds[kind][0] + same, kinds[kind][1] + all, kinds[kind][2] + 1];
                }
            }
        }
        assert!(kinds.iter().filter(|k| k[2] > 1).count() >= 4, "{kinds:?}");
        for (kind, [same, all, _]) in kinds.iter().enumerate().filter(|(_, k)| k[2] > 0) {
            // Between the feathers of a palm one sees more than its clusters say.
            assert!(same * 100 >= all * if kind == 2 { 74 } else { 82 }, "kind {kind}: {same} of {all}; {kinds:?}");
        }
    }

    #[test]
    fn a_wider_crown_does_not_grow_into_a_house_and_everything_is_the_same_twice() {
        let game = island(11);
        for b in game.blocks.iter().filter(|b| b.solid == Solid::Leaves) {
            let (r, plain) = ((b.hi[0] - b.lo[0]) / 2.0, 2.11);
            let walls = game.blocks.iter().filter(|w| matches!(w.solid, Solid::Wall | Solid::Roof));
            let into = walls.filter(|w| w.lo[0] < b.hi[0] && w.hi[0] > b.lo[0] && w.lo[1] < b.hi[1] && w.hi[1] > b.lo[1]).count();
            assert!(into == 0 || r <= plain, "a crown of {r} m in a wall");
        }
        assert!(game.clear_frame().rgb == island(11).clear_frame().rgb);
    }

    /// Alone before a tree: how much of him is seen, given away or not, and how much of him would be in the open.
    fn behind_a_trunk(given: bool, aside: f32) -> (u32, u32) {
        let mut game = island(11);
        let trees: Vec<Block> = game.blocks.iter().filter(|b| b.solid == Solid::Trunk && b.hi[0] - b.lo[0] > 0.6).copied().collect();
        let points = |game: &Battle| super::super::view::View::of(game).shown().iter().find(|s| s.0 == 1).map_or(0, |s| s.1);
        for t in trees {
            let (x, z) = ((t.lo[0] + t.hi[0]) / 2.0, (t.lo[1] + t.hi[1]) / 2.0);
            if !(20.0..280.0).contains(&z) || !(20.0..280.0).contains(&x) || !game.free(x, z - 4.0) || !game.free(x, z + 3.0) || !game.free(x + 1.6, z + 3.0) || (game.land.height(x, z - 4.0) - game.land.height(x, z + 3.0)).abs() > 0.5 || game.land.height(x, z) < 1.0 {
                continue;
            }
            game.set_down(x, z - 4.0, 0.0);
            let y = game.land.height(x + aside, z + 3.0);
            // From the side, as narrow as he can be.
            let him = &mut game.fighters[1];
            (him.x, him.y, him.z, him.yaw, him.stance, him.armed) = (x + aside, y, z + 3.0, 1.57, 0, false);
            him.fired_at = given.then_some(0);
            let whole = (super::super::view::focal() / 7.0).powi(2) * 0.7;
            return (points(&game), whole as u32);
        }
        panic!("no tree stands free");
    }

    /// Who has just fired is seen through leaves and grass, and not through the trunk he took cover behind.
    #[test]
    fn a_trunk_hides_him_who_has_just_fired() {
        let (quiet, whole) = behind_a_trunk(false, 0.0);
        let (fired, _) = behind_a_trunk(true, 0.0);
        let (beside, _) = behind_a_trunk(true, 1.6);
        assert!(beside * 2 > whole, "beside it he is seen: {beside} of {whole}");
        assert!(fired * 3 < beside && fired <= quiet + beside / 6, "{quiet} seen, {fired} when he has fired, {beside} beside it");
    }

    /// A bush is full where it hides and ends about where it ends.
    #[test]
    fn a_bush_is_drawn_where_it_hides() {
        let (style, land) = (Style::of(5, false), Land::flat(160.0));
        let ground = land.height(80.0, 80.0);
        let (sunny, hazy, lines) = (|_: [f32; 3]| 1.0, |c: [f32; 3], _: f32| c, (0..=1024).collect::<Vec<u32>>());
        let eye = Eye { at: [80.0, ground + 1.2, 70.0], yaw: 0.0, focal: 900.0, horizon: 288.0, wide: 1024, high: 576, style, sunny: &sunny, hazy: &hazy, lines: &lines, reach: f32::INFINITY, tilted: None, detailed: false, wind: 0.0 };
        let (mut same, mut all, mut inside, mut full) = (0, 0, 0, 0);
        for k in 0..12 {
            let p = Plant { x: 80.0 + 0.11 * k as f32, z: 80.0, y: ground, r: 0.8 + 0.05 * k as f32, high: 1.0 + 0.07 * k as f32 };
            let mut out = Vec::new();
            eye.bush(&eye.sun(), &land, &p, k % 2 == 0, &mut out);
            out.sort_by(|a, b| a.z().total_cmp(&b.z()));
            let (middle, half) = p.egg();
            for px in (0..1024usize).step_by(5) {
                let mut over = [[0.0f32; 4]; 576];
                for g in &out {
                    match g {
                        Grown::Card(c) => paint_card(c, px as f32 + 0.5, &mut over, 0.0, &[f32::INFINITY; 576], None, (576, 576)),
                        Grown::Limb(l) => paint_limb(l, px as f32 + 0.5, &mut over, 0.0, &[f32::INFINITY; 576], None),
                    };
                }
                for py in (0..576usize).step_by(5) {
                    let (x, y) = (eye.at[0] + (px as f32 + 0.5 - 512.0) / 90.0, eye.at[1] + (288.0 - py as f32 - 0.5) / 90.0);
                    let egg = ((x - p.x) / p.r).hypot((y - middle) / half);
                    if y < ground + 0.05 || egg > 1.35 {
                        continue;
                    }
                    let (hides, drawn) = (egg < 0.97, over[py][3] > 0.5);
                    (same, all) = (same + u32::from(hides == drawn), all + 1);
                    if egg < 0.75 {
                        (inside, full) = (inside + 1, full + u32::from(drawn));
                    }
                }
            }
        }
        assert!(same * 100 > all * 83, "{same} of {all}");
        assert!(full * 100 > inside * 93, "{full} of {inside}");
    }

    /// One small step of the eye changes little, also where far trees lose clusters and tufts give way to clumps.
    #[test]
    fn nothing_jumps_when_the_eye_moves() {
        let mut game = island(12);
        game.fighters[1].x = 2.0;
        let mut worst: Vec<f32> = Vec::new();
        for (x, z) in [(150.0, 60.0), (90.0, 120.0), (200.0, 100.0)] {
            let mut last: Option<Vec<u8>> = None;
            let mut steps = Vec::new();
            for k in 0..14 {
                game.set_down(x, z + 0.12 * k as f32, 0.0);
                let now = game.clear_frame().rgb;
                if let Some(last) = last {
                    steps.push(last.iter().zip(&now).map(|(a, b)| f32::from(a.abs_diff(*b))).sum::<f32>() / now.len() as f32);
                }
                last = Some(now);
            }
            // Every step beside the usual one: a jump would be one that stands out.
            let most = steps.iter().copied().fold(0.0, f32::max);
            steps.sort_by(f32::total_cmp);
            worst.push(most / steps[steps.len() / 2].max(0.1));
        }
        assert!(worst.iter().all(|w| *w < 1.5), "{worst:?}");
    }

    /// Every cluster keeps its place, its picture and its colour as it goes away; it only fades.
    #[test]
    fn a_tree_keeps_its_look_when_one_goes_away() {
        let game = island(13);
        let style = Style::of(13, false);
        let (sunny, hazy, lines) = (|_: [f32; 3]| 1.0, |c: [f32; 3], _: f32| c, (0..=1024).collect::<Vec<u32>>());
        let mut kinds = 0;
        for (i, b) in game.blocks.iter().enumerate().filter(|(_, b)| b.solid == Solid::Leaves).take(40) {
            if crown_of(&game.land, b, true) == 2 {
                continue;
            }
            kinds += 1;
            let look = |far: f32| {
                let eye = Eye { at: [(b.lo[0] + b.hi[0]) / 2.0, b.y[0], (b.lo[1] + b.hi[1]) / 2.0 - far], yaw: 0.0, focal: 512.0, horizon: 288.0, wide: 1024, high: 576, style, sunny: &sunny, hazy: &hazy, lines: &lines, reach: f32::INFINITY, tilted: None, detailed: false, wind: 0.0 };
                let mut out = Vec::new();
                eye.tree(&eye.sun(), &game.land, Some(&game.blocks[i - 1]), b, &mut out);
                out.iter().filter_map(|g| if let Grown::Card(c) = g { Some((c.z - far, c.tile, c.turned, c.cover)) } else { None }).collect::<Vec<_>>()
            };
            for m in [PLAIN_M * 1.3, PLAIN_M * 2.6, TREES_FADE_M, TREES_M] {
                let (near, far) = (look(m - 17.0), look(m - 0.1));
                assert!(far.iter().all(|f| near.iter().any(|n| (n.0 - f.0).abs() < 0.01 && (n.1, n.2) == (f.1, f.2))), "at {m}");
                // What is gone a step farther was hardly there.
                let after = look(m + 0.1);
                let lost = far.iter().filter(|f| !after.iter().any(|a| (a.0 - f.0).abs() < 0.01));
                assert!(lost.clone().all(|f| f.3 < 0.02), "at {m}");
            }
        }
        assert!(kinds > 10);
    }

    /// A round meets the stem that is drawn: as wide as its box at the height of a man, thinner over it.
    #[test]
    fn a_stem_stops_a_round_where_it_is_drawn() {
        let game = island(11);
        let (mut below, mut above, mut all) = (0, 0, 0);
        for (i, t) in game.blocks.iter().enumerate().filter(|(_, b)| b.solid == Solid::Trunk).take(200) {
            let (x, z, r) = ((t.lo[0] + t.hi[0]) / 2.0, (t.lo[1] + t.hi[1]) / 2.0, (t.hi[0] - t.lo[0]) / 2.0);
            let crown = &game.blocks[i + 1];
            assert_eq!(crown.solid, Solid::Leaves, "a trunk has its crown beside it");
            let foot = t.y[0] + 0.6;
            let meets = |aside: f32, up: f32| super::super::green::meets_a_trunk(&game.land, [x + aside, foot + up, z - 20.0], [0.0, 0.0, 1.0], t, crown, 20.0 - r).is_some();
            assert!(meets(0.9 * r, 1.0) && meets(-0.9 * r, 1.9), "at the height of a man it is as wide as the box");
            all += 1;
            below += u32::from(meets(0.0, 2.3));
            above += u32::from(meets(0.95 * r, (t.y[1] - foot) * 0.95));
        }
        assert!(all > 100 && below * 10 > all * 9, "{below} of {all}");
        assert!(above * 4 < all, "{above} of {all} are as thick at the top as at the foot");
    }

    /// A far tree is as dark and as thick as the same tree near by: the small copies keep the mean.
    #[test]
    fn small_copies_keep_the_mean() {
        for (k, tile) in tiles().iter().enumerate() {
            let mean = |s: &Size| -> [f32; 4] { std::array::from_fn(|c| s.points.iter().map(|p| f32::from(p[c])).sum::<f32>() / s.points.len() as f32) };
            let (first, small) = (mean(&tile.sizes[0]), mean(&tile.sizes[3]));
            assert!((0..4).all(|c| (first[c] - small[c]).abs() < 2.5), "{k}: {first:?} {small:?}");
            assert!(first[0] > 12.0, "{k} is nearly empty");
        }
    }

    /// What he sees of a meadow and what a low camera in the air sees of it is one meadow: looking the same level way from one place, every tuft is there for both.
    #[test]
    fn a_camera_in_the_air_sees_the_same_tufts_as_he_who_stands_there() {
        let b = Battle::new(981_107, BattleConfig { size_m: 500.0, bots: 1, ..BattleConfig::field() });
        let green = b.green.as_ref().unwrap();
        let style = Style::of(b.seed, b.config.strange);
        let (x, z) = (0..4000).map(|k| ((k * 37 % 400 + 50) as f32, (k * 71 % 400 + 50) as f32)).find(|(x, z)| (0..9).all(|k| green.grass(&b.land, x + (k % 3) as f32 * 4.0 - 4.0, z + (k / 3) as f32 * 6.0) > 0.3)).expect("a meadow");
        let (sunny, hazy) = (|_: [f32; 3]| 1.0, |c: [f32; 3], _: f32| c);
        let lines: Vec<u32> = (0..=1024).collect();
        let over = 2.5;
        let on_foot = Eye { at: [x, b.land.height(x, z) + over, z], yaw: 0.0, focal: 512.0, horizon: 288.0, wide: 1024, high: 576, style, sunny: &sunny, hazy: &hazy, lines: &lines, reach: f32::INFINITY, tilted: None, detailed: true, wind: 0.0 };
        let level = Tilted { right: [1.0, 0.0, 0.0], up: [0.0, 1.0, 0.0], ahead: [0.0, 0.0, 1.0], over, bent: None };
        let in_the_air = Eye { tilted: Some(level), ..on_foot };
        let shade = Shade::of(&on_foot, &[]);
        let (mut both, mut one) = (0, 0);
        for (cx, cz) in (-30..30).flat_map(|a| (4..50).map(move |b| (a, b))) {
            let cell = ((x / TUFT_M) as i32 + cx, (z / TUFT_M) as i32 + cz);
            let Some(Grown::Card(a)) = on_foot.tuft(green, &b.land, &shade, cell.0, cell.1) else { continue };
            // How many stand there grows thinner with the distance, and that is a little longer for who is asked from higher up.
            match in_the_air.tuft(green, &b.land, &shade, cell.0, cell.1) {
                Some(Grown::Card(c)) => {
                    both += 1;
                    assert!((a.x[0] - c.x[0]).abs() < 1.5 && (a.y[0] - c.y[0]).abs() < 3.0 && (a.y[1] - c.y[1]).abs() < 3.0 && a.tile == c.tile && a.turned == c.turned, "{:?} {:?} {:?} {:?}", a.x, c.x, a.y, c.y);
                }
                _ => one += 1,
            }
        }
        assert!(both > 300 && one * 20 < both, "{both} for both, {one} only for him");
        let high = Eye { tilted: Some(Tilted { over: 20.0, ..level }), ..in_the_air };
        assert!(high.grass_from_the_air(green, &b.land).is_empty(), "from high up the ground itself is painted as a meadow");
    }

    #[test]
    fn grass_is_thinner_towards_a_road_and_never_higher_than_before() {
        let (game, plain) = (island(11), Battle::new(11, BattleConfig { size_m: 300.0, bots: 1, green: true, ..BattleConfig::default() }));
        let (close, green) = (game.green.clone().unwrap(), plain.green.clone().unwrap());
        let (mut a, mut b) = (0.0, 0.0);
        for k in 0..9000 {
            let (x, z) = (10.0 + (k % 95) as f32 * 2.9, 10.0 + (k / 95) as f32 * 2.9);
            let (p, q) = (close.grass(&game.land, x, z), green.grass(&plain.land, x, z));
            assert!((0.0..=0.86).contains(&p));
            (a, b) = (a + p, b + q);
        }
        assert!((0.75..=1.02).contains(&(a / b)), "{}", a / b);
    }
}
