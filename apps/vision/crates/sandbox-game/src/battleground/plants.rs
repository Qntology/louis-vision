//! How all that grows is drawn with `close`: small pictures of twigs, fronds and tufts, painted once by rule from fixed dice, and set up in the
//! world as flat cards, the way modern games plant their woods. Where they stand comes from green.rs, which also says what hides, so a picture
//! and the truth agree. Trunks and branches are round limbs between two places.
//!
//! Every card has its smaller copies, each point the mean of four: far leaves melt into their mean colour and nothing sparkles.

use std::f32::consts::TAU;
use std::sync::OnceLock;

use rayon::prelude::*;
use sandbox_world::rng::hash2;

use super::green::{crown_of, fronds, heart, parts_of, Dice, Green, Plant, GRASS_FAR, HANGS};
use super::land::{Cover, Land};
use super::look::Style;
use super::world::{Battle, Block, Solid, CELL};

/// Tufts stand one by one until here; from the first distance on the grass closes to a soft skin over the ground.
const SKIN_M: [f32; 2] = [14.0, 27.0];
/// Cells of the ground with a tuft each.
const TUFT_M: f32 = 0.37;
/// Farther than this a tree has no branches and fewer, bigger clusters.
const PLAIN_M: f32 = 75.0;
/// As far as anything is drawn.
const TREES_M: f32 = 320.0;

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

fn times(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] * b[k])
}

fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Smooth hills between 0 and 1, one metre wide.
fn hills(seed: u64, x: f32, z: f32) -> f32 {
    let (ix, iz) = (x.floor(), z.floor());
    let at = |a: i32, b: i32| (hash2(seed, ix as i32 + a, iz as i32 + b) & 1023) as f32 / 1023.0;
    let (u, v) = (x - ix, z - iz);
    let (u, v) = (u * u * (3.0 - 2.0 * u), v * v * (3.0 - 2.0 * v));
    (at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// The small pictures.

/// One size of a small picture, upright line after line. A point is how much it covers, and, each times that: how light it is, and two more numbers.
/// For leaves they say which way the leaf looks (right, up); for grass how dry it is and how much of a flower.
struct Size {
    w: usize,
    h: usize,
    points: Vec<[u8; 4]>,
}

struct Tile {
    sizes: Vec<Size>,
}

struct Canvas {
    w: usize,
    h: usize,
    points: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(w: usize, h: usize) -> Self {
        Canvas { w, h, points: vec![[0.0; 4]; w * h] }
    }

    fn lay(&mut self, x: i32, y: i32, cover: f32, [l, p, q]: [f32; 3]) {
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
    fn leaf(&mut self, (x, y): (f32, f32), way: f32, long: f32, wide: f32, [l, p, q]: [f32; 3]) {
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
    fn stroke(&mut self, a: (f32, f32), b: (f32, f32), wide: [f32; 2], from: [f32; 3], to: [f32; 3]) {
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

    fn done(self) -> Tile {
        let mut sizes = Vec::new();
        let (mut w, mut h, mut points) = (self.w, self.h, self.points);
        loop {
            sizes.push(Size { w, h, points: points.iter().map(|p| p.map(|v| (v * 255.0 + 0.5) as u8)).collect() });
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
fn cluster(seed: u64, twigs: usize, many: usize, long: f32, slim: f32) -> Tile {
    const N: usize = 160;
    let mut dice = Dice::at(seed, 1.0, 1.0);
    let mut c = Canvas::new(N, N);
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
fn needles(seed: u64) -> Tile {
    const N: usize = 160;
    let mut dice = Dice::at(seed, 2.0, 1.0);
    let mut c = Canvas::new(N, N);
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
fn broad_leaves(seed: u64) -> Tile {
    const N: usize = 160;
    let mut dice = Dice::at(seed, 3.0, 1.0);
    let mut c = Canvas::new(N, N);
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
fn feather(seed: u64, hangs: usize) -> Tile {
    const W: usize = 224;
    let px = W as f32 / (FROND_BOX[1] - FROND_BOX[0]);
    let mut c = Canvas::new(W, ((FROND_BOX[2] - FROND_BOX[3]) * px) as usize);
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
fn feather_end_on(seed: u64) -> Tile {
    const W: usize = 128;
    let px = 224.0 / (FROND_BOX[1] - FROND_BOX[0]);
    let mut c = Canvas::new(W, ((FROND_BOX[2] - FROND_BOX[3]) * px) as usize);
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
}

/// Points across and down the picture of a tuft.
const TUFT_PX: usize = 224;

/// Bent blades from one foot, thin at the tip, dark at the root.
fn tuft(seed: u64, how: Tuft) -> Tile {
    let n = TUFT_PX as f32;
    let mut dice = Dice::at(seed, 6.0, 1.0);
    let mut c = Canvas::new(TUFT_PX, TUFT_PX);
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
        let at = |t: f32| (n * (0.5 + foot + leans * t * t), n * (1.0 - high * (t - hangs * t * t * t)));
        let wide = how.wide * dice.within(0.7, 1.25) * if eared || flower { 0.55 } else { 1.0 };
        let shade = |t: f32| [light * (0.42 + 0.58 * t.sqrt()), dry, 0.0];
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
fn herb(seed: u64, fern: bool) -> Tile {
    let n = TUFT_PX as f32;
    let mut dice = Dice::at(seed, 7.0, 1.0);
    let mut c = Canvas::new(TUFT_PX, TUFT_PX);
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
                    let ring = (fy / N as f32 * 11.0 + 0.5 * round(74, fx, fy, 4, 11)).rem_euclid(1.0);
                    (if ring < 0.16 { 0.42 } else { 0.72 - 0.16 * ring }) + 0.2 * round(75, fx, fy, 44, 6) - 0.1 + 0.1 * fine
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
const BARK: usize = 30;

fn tiles() -> &'static [Tile] {
    static TILES: OnceLock<Vec<Tile>> = OnceLock::new();
    TILES.get_or_init(|| {
        let plain = Tuft { blades: 46, wide: 1.5, leans: 0.55, dry: 0.16, ears: 0, flowers: 0 };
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
        (0..BARK + 3)
            .into_par_iter()
            .map(|i| match i {
                LEAFY..FINE => cluster(100 + i as u64, 17, 560, 0.095, [0.26, 0.3, 0.22, 0.28][i]),
                FINE..NEEDLES => cluster(100 + i as u64, 24, 640, 0.075, 0.2),
                NEEDLES..BIG => needles(100 + i as u64),
                BIG..FEATHER => broad_leaves(100 + i as u64),
                FEATHER..END_ON => feather(100 + i as u64, i - FEATHER),
                END_ON => feather_end_on(113),
                TUFTS..LAWN => tuft(100 + i as u64, how[i - TUFTS]),
                LAWN..FERN => tuft(100 + i as u64, Tuft { blades: 60, wide: 1.2, leans: 0.5, dry: 0.25, ears: 0, flowers: 0 }),
                FERN..HERB => herb(100 + i as u64, true),
                HERB..BARK => herb(100 + i as u64, false),
                _ => bark(i - BARK),
            })
            .collect()
    })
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
}

/// A card that faces the eye, in points of the picture, `z` metres deep.
struct Card {
    z: f32,
    x: [f32; 2],
    y: [f32; 2],
    tile: usize,
    /// Its picture the other way round.
    turned: bool,
    /// A point's colour is its lightness times the first, the second times its first number and the third times its second one, and the haze.
    paint: [[f32; 3]; 3],
    haze: [f32; 3],
    cover: f32,
}

/// A round piece of wood between two places of the picture.
struct Limb {
    z: f32,
    x: [f32; 2],
    y: [f32; 2],
    half: [f32; 2],
    /// Metres along it, and where around it its bark begins.
    along: [f32; 2],
    around: f32,
    /// Metres of bark once around it, the same for a whole tree so that nothing jumps where two pieces meet, and points of the picture in a metre.
    girth: f32,
    per_m: f32,
    tile: usize,
    shade: [f32; 3],
    sun: [f32; 3],
    /// Towards the sun: right, up, to the eye.
    to_sun: [f32; 3],
    haze: [f32; 3],
}

enum Grown {
    Card(Card),
    Limb(Limb),
}

impl Grown {
    fn z(&self) -> f32 {
        match self {
            Grown::Card(c) => c.z,
            Grown::Limb(l) => l.z,
        }
    }

    fn across(&self) -> [f32; 2] {
        match self {
            Grown::Card(c) => c.x,
            Grown::Limb(l) => [(l.x[0] - l.half[0]).min(l.x[1] - l.half[1]) - 1.0, (l.x[0] + l.half[0]).max(l.x[1] + l.half[1]) + 1.0],
        }
    }
}

/// All that grows in one picture, and for every upright line what stands in it, the farthest first.
pub struct Growth {
    all: Vec<Grown>,
    lines: Vec<Vec<u32>>,
    /// Who has just fired is seen through leaves and grass.
    given: Vec<bool>,
}

/// What one line of the picture has come to: how far it is painted, and how much of whom the leaves before him still let through.
pub struct Line<const H: usize> {
    next: usize,
    who: [u16; H],
    clear: [f32; H],
    /// What is painted before it comes over the picture: empty between two calls.
    over: [[f32; 4]; H],
}

impl<const H: usize> Default for Line<H> {
    fn default() -> Self {
        Line { next: 0, who: [0; H], clear: [1.0; H], over: [[0.0; 4]; H] }
    }
}

/// How the light falls about one card, for the numbers a leaf carries.
struct Sun {
    /// Right, up and towards the eye.
    to: [f32; 3],
}

impl Eye<'_> {
    fn sun(&self) -> Sun {
        let s = self.style.sun;
        let (right, ahead) = ((self.yaw.cos(), -self.yaw.sin()), (self.yaw.sin(), self.yaw.cos()));
        Sun { to: [s[0] * right.0 + s[2] * right.1, s[1], -(s[0] * ahead.0 + s[2] * ahead.1)] }
    }

    /// Right of the middle and deep into the picture, in metres.
    fn from_here(&self, x: f32, z: f32) -> (f32, f32) {
        let (dx, dz) = (x - self.at[0], z - self.at[2]);
        (dx * self.yaw.cos() - dz * self.yaw.sin(), dx * self.yaw.sin() + dz * self.yaw.cos())
    }

    fn place(&self, right: f32, up: f32, deep: f32) -> (f32, f32) {
        (self.wide as f32 / 2.0 + self.focal * right / deep, self.horizon - self.focal * (up - self.at[1]) / deep)
    }

    /// Whether something so wide at a place may be in the picture.
    fn may_see(&self, right: f32, deep: f32, r: f32) -> bool {
        let slope = self.wide as f32 / 2.0 / self.focal;
        deep > -r && right.abs() < slope * deep.max(0.0) + r * (1.0 + slope)
    }

    /// The paint seen through the haze: what it is multiplied by, and what the haze adds.
    fn haze(&self, far: f32) -> ([f32; 3], [f32; 3]) {
        let (none, some) = ((self.hazy)([0.0; 3], far), (self.hazy)([100.0; 3], far));
        ([0, 1, 2].map(|k| (some[k] - none[k]) / 100.0), none)
    }

    /// A cluster of leaves about a place. `open`: how much of the sun and of the sky reaches it.
    #[allow(clippy::too_many_arguments)]
    fn leaves(&self, sun: &Sun, tile: usize, turned: bool, at: [f32; 3], half: [f32; 2], base: [f32; 3], open: [f32; 2]) -> Option<Grown> {
        let (right, z) = self.from_here(at[0], at[2]);
        if z < 0.35 || !self.may_see(right, z, half[0]) {
            return None;
        }
        let ((x0, y0), (x1, y1)) = (self.place(right - half[0], at[1] + half[1], z), self.place(right + half[0], at[1] - half[1], z));
        if y1 < 0.0 || y0 > self.high as f32 {
            return None;
        }
        let (k, haze) = self.haze(z.hypot(right));
        let base = times(times(base, self.style.leaf), k);
        let (sky, sunlight) = (self.style.skylight.map(|v| v * open[1]), self.style.sunlight.map(|v| v * open[0]));
        let flip = if turned { -1.0 } else { 1.0 };
        // Leaves let some light through: against the sun they are not black but yellower.
        let through = (-sun.to[2]).max(0.0) * 0.3;
        let face = 0.42 + 0.3 * sun.to[2].max(0.0) + through;
        let (px, py) = (sun.to[0] * 0.62 * flip, sun.to[1] * 0.75);
        let paint = [
            [0, 1, 2].map(|c| base[c] * (sky[c] * 0.86 + sunlight[c] * (face - px - py + 0.3) * [1.0 + 0.25 * through, 1.0, 1.0 - 0.8 * through][c]) * 1.8),
            [0, 1, 2].map(|c| base[c] * sunlight[c] * px * 2.0 * 1.8),
            [0, 1, 2].map(|c| base[c] * (sunlight[c] * py * 2.0 + sky[c] * 0.5) * 1.8),
        ];
        Some(Grown::Card(Card { z, x: [x0, x1], y: [y0, y1], tile, turned, paint, haze, cover: ((z - 0.35) / 0.8).clamp(0.0, 1.0) }))
    }

    #[allow(clippy::too_many_arguments)]
    fn limb(&self, sun: &Sun, a: [f32; 3], b: [f32; 3], r: [f32; 2], (tile, around, girth): (usize, f32, f32), base: [f32; 3], open: f32) -> Option<Grown> {
        let ((ra, za), (rb, zb)) = (self.from_here(a[0], a[2]), self.from_here(b[0], b[2]));
        if za < 0.25 || zb < 0.25 || !(self.may_see(ra, za, r[0]) || self.may_see(rb, zb, r[1])) {
            return None;
        }
        let ((xa, ya), (xb, yb)) = (self.place(ra, a[1], za), self.place(rb, b[1], zb));
        let z = (za + zb) / 2.0;
        let (k, haze) = self.haze(z.hypot(ra));
        let base = times(base, k);
        let long = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        let shade = [0, 1, 2].map(|c| base[c] * self.style.skylight[c] * 2.5);
        let light = [0, 1, 2].map(|c| base[c] * self.style.sunlight[c] * open * 1.75);
        Some(Grown::Limb(Limb { z, x: [xa, xb], y: [ya, yb], half: [self.focal * r[0] / za, self.focal * r[1] / zb], along: [a[1], a[1] + long * (b[1] - a[1]).signum()], around, girth, per_m: self.focal / z, tile, shade, sun: light, to_sun: sun.to, haze }))
    }

    fn tree(&self, sun: &Sun, land: &Land, trunk: Option<&Block>, b: &Block, out: &mut Vec<Grown>) {
        let (cx, cz, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
        let (right, far) = self.from_here(cx, cz);
        if far > TREES_M || !self.may_see(right, far, r * 1.5) {
            return;
        }
        let shape = crown_of(land, b, true);
        let mut dice = Dice::at(self.style.seed ^ 27, cx, cz);
        let tone = [dice.next(), dice.next()];
        let (base, first, tile_many) = match shape {
            1 => (mix([66.0, 88.0, 50.0], [86.0, 102.0, 56.0], tone[0]), NEEDLES, 2),
            2 => (mix([88.0, 114.0, 54.0], [108.0, 124.0, 62.0], tone[0]), FEATHER, 1),
            3 => (mix([88.0, 106.0, 52.0], [116.0, 122.0, 62.0], tone[0]), FINE, 2),
            4 => (mix([78.0, 96.0, 44.0], [98.0, 108.0, 52.0], tone[0]), FINE, 2),
            _ => (mix([66.0, 88.0, 40.0], [96.0, 108.0, 50.0], tone[0]), LEAFY, 4),
        };
        // One tree in some is half dry.
        let base = if tone[1] > 0.93 { mix(base, [140.0, 112.0, 56.0], 0.45) } else { base };
        let (middle, half) = ((b.y[0] + b.y[1]) / 2.0, (b.y[1] - b.y[0]) / 2.0);
        let open = (self.sunny)([cx, middle, cz]);
        // The side towards the sun is light, the other and what lies below is dark.
        let light = |at: [f32; 3], dice: &mut Dice| {
            let to = [(at[0] - cx) / r, (at[1] - middle) / half, (at[2] - cz) / r];
            let falls = (0..3).map(|k| to[k] * self.style.sun[k]).sum::<f32>();
            let up = (to[1] + 1.0) / 2.0;
            [open * (0.52 + 0.72 * falls).clamp(0.12, 1.1), (0.64 + 0.42 * up) * dice.within(0.9, 1.1)]
        };
        let mut middles: [[f32; 3]; 8] = [[0.0; 3]; 8];
        let mut n = 0;
        if shape == 2 {
            let h = heart(b);
            for f in fronds(b) {
                let old = f.hangs == 2;
                let base = if old { mix(base, [146.0, 116.0, 66.0], dice.within(0.3, 0.95)) } else { times(base, [dice.within(0.88, 1.12); 3]) };
                let mid = [h[0] + f.way[0] * f.long * 0.45, h[1], h[2] + f.way[1] * f.long * 0.45];
                let (hr, _) = self.from_here(h[0], h[2]);
                let (mr, mz) = self.from_here(mid[0], mid[2]);
                // How much of its length goes across the picture.
                let across = (mr - hr) / (0.45 * f.long);
                let end_on = across.abs() < 0.34;
                let (tile, wide) = if end_on { (END_ON, [-0.36 * f.long, 0.36 * f.long]) } else { (FEATHER + f.hangs, [FROND_BOX[0] * f.long * across, FROND_BOX[1] * f.long * across]) };
                let low = if end_on && !old { 0.8 } else { 1.0 };
                let (y_mid, y_half) = (h[1] + (FROND_BOX[2] + FROND_BOX[3]) / 2.0 * f.long * low, (FROND_BOX[2] - FROND_BOX[3]) / 2.0 * f.long * low);
                let middle_x = if end_on { mr } else { hr } + (wide[0] + wide[1]) / 2.0;
                let at = [self.at[0] + middle_x * self.yaw.cos() + mz * self.yaw.sin(), y_mid, self.at[2] - middle_x * self.yaw.sin() + mz * self.yaw.cos()];
                let falls = f.way[0] * self.style.sun[0] + f.way[1] * self.style.sun[2];
                let o = [open * (if old { 0.45 } else { 0.8 } + 0.3 * falls), if old { 0.75 } else { 1.0 }];
                out.extend(self.leaves(sun, tile, wide[1] < 0.0, at, [(wide[1] - wide[0]).abs() / 2.0, y_half], base, o));
            }
        } else {
            let plain = far > PLAIN_M * 1.3;
            let mut k = 0usize;
            parts_of(shape, b, |p| {
                k += 1;
                if n < 8 && k % 2 == 1 {
                    middles[n] = p.at;
                    n += 1;
                }
                // Far away every other cluster, larger.
                if plain && k % 2 == 0 || far > PLAIN_M * 2.6 && k % 4 == 1 {
                    return;
                }
                let more = if far > PLAIN_M * 2.6 { 1.55 } else if plain { 1.36 } else { 1.22 };
                let tile = first + (dice.next() * tile_many as f32) as usize;
                let hue = dice.within(-1.0, 1.0);
                let base = times(base, [1.0 + 0.1 * hue, 1.0 + 0.05 * hue, 1.0 - 0.05 * hue]);
                let o = light(p.at, &mut dice);
                out.extend(self.leaves(sun, tile, dice.next() < 0.5, p.at, [p.r * more, p.v * more], base, o));
            });
        }
        let Some(t) = trunk else { return };
        let (tr, foot, top) = ((t.hi[0] - t.lo[0]) / 2.0, t.y[0] + 0.6, t.y[1]);
        let (skin, wood): (usize, [f32; 3]) = match shape {
            2 => (BARK + 1, mix([150.0, 134.0, 110.0], [126.0, 112.0, 92.0], tone[1])),
            1 => (BARK, [112.0, 84.0, 64.0]),
            3 => (BARK + 2, mix([176.0, 164.0, 144.0], [150.0, 132.0, 108.0], tone[1])),
            _ => (BARK, mix([128.0, 110.0, 90.0], [112.0, 92.0, 70.0], tone[1])),
        };
        let around = tone[0];
        let below = open * 0.85;
        let mut limb = |a: [f32; 3], b: [f32; 3], r: [f32; 2], open: f32| out.extend(self.limb(sun, a, b, r, (skin, around, (TAU * tr).max(0.6)), wood, open));
        if shape == 2 {
            // Straight at the height of a man, then bent to its heart; thick at its foot.
            let h = heart(b);
            let bend = |s: f32| {
                let off = s * s * (1.6 - 0.6 * s);
                [cx + (h[0] - cx) * off, foot + (h[1] - foot) * s, cz + (h[2] - cz) * off]
            };
            limb([cx, foot - 0.3, cz], bend(0.05), [tr * 1.5, tr * 1.08], below);
            for (s, e, a, z) in [(0.05, 0.25, 1.08, 0.86), (0.25, 0.5, 0.86, 0.74), (0.5, 0.75, 0.74, 0.66), (0.75, 1.0, 0.66, 0.7)] {
                limb(bend(s), bend(e), [tr * a, tr * z], below);
            }
            return;
        }
        limb([cx, foot - 0.3, cz], [cx, foot + 0.12, cz], [tr * 1.95, tr * 1.42], below);
        limb([cx, foot + 0.12, cz], [cx, foot + 0.55, cz], [tr * 1.42, tr * 1.1], below);
        let up = foot + 0.55;
        let ends = if shape == 1 { b.y[1] - 0.25 } else if shape == 3 { middle + half * 0.75 } else { top };
        let thin = if shape == 1 || shape == 3 { 0.14 } else { 0.5 };
        let (kx, kz) = (cx + dice.within(-0.1, 0.1) * r, cz + dice.within(-0.1, 0.1) * r);
        let knee = up + (ends - up) * 0.55;
        limb([cx, up, cz], [kx, knee, kz], [tr * 1.1, tr * (1.1 + thin) * 0.5 + tr * 0.08], below);
        limb([kx, knee, kz], [cx, ends, cz], [tr * (1.1 + thin) * 0.5 + tr * 0.08, tr * thin], below * 0.7);
        if far < PLAIN_M && shape != 1 {
            for (i, m) in middles[..n].iter().enumerate() {
                let s = 0.3 + 0.65 * i as f32 / 8.0;
                let from = if s < 0.55 { [cx + (kx - cx) * s / 0.55, up + (ends - up) * s, cz + (kz - cz) * s / 0.55] } else { [kx + (cx - kx) * (s - 0.55) / 0.45, up + (ends - up) * s, kz + (cz - kz) * (s - 0.55) / 0.45] };
                if m[1] < from[1] + 0.2 {
                    continue;
                }
                // Up first and then out.
                let half_way = [from[0] + (m[0] - from[0]) * 0.55, from[1] + (m[1] - from[1]) * 0.4, from[2] + (m[2] - from[2]) * 0.55];
                let w = tr * if shape == 3 { 0.2 } else { 0.42 };
                limb(from, half_way, [w, w * 0.66], below * 0.6);
                limb(half_way, *m, [w * 0.66, w * 0.25], below * 0.5);
            }
        }
    }

    /// A bush fills the egg it hides with.
    fn bush(&self, sun: &Sun, p: &Plant, forest: bool, out: &mut Vec<Grown>) {
        let (right, far) = self.from_here(p.x, p.z);
        if far > TREES_M || !self.may_see(right, far, p.r * 1.3) || p.holds(self.at) {
            return;
        }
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
        let open = (self.sunny)([p.x, middle + half * 0.8, p.z]);
        let plain = far > PLAIN_M;
        let n = if plain { 9 } else { 26 };
        let spin = dice.within(0.0, TAU);
        for k in 0..n {
            // From the foot to the top around it, and some in its middle that close it.
            let inner = k % 4 == 3;
            let up = -0.7 + 1.5 * (k as f32 + 0.5) / n as f32;
            let size = if plain { 0.52 } else { dice.within(0.32, 0.46) };
            let ring = (1.0 - up * up).max(0.0).sqrt() * if inner { 0.2 } else { 0.98 - size * 0.8 };
            let way = spin + k as f32 * 2.4;
            let at = [p.x + way.sin() * ring * p.r, middle + up * (1.02 - size * 0.8) * half, p.z + way.cos() * ring * p.r];
            let falls = way.sin() * ring * self.style.sun[0] + up * self.style.sun[1] + way.cos() * ring * self.style.sun[2];
            let light = [open * (0.55 + 0.65 * falls).clamp(0.08, 1.05), 0.62 + 0.34 * (up + 0.7)];
            let hue = dice.within(-1.0, 1.0);
            let base = times(base, [1.0 + 0.1 * hue, 1.0 + 0.06 * hue, 1.0]);
            out.extend(self.leaves(sun, first + (dice.next() * many as f32) as usize, dice.next() < 0.5, at, [size * p.r * 1.25, size * half * 1.3], base, light));
        }
    }

    /// One tuft of a cell of the ground.
    fn tuft(&self, green: &Green, land: &Land, cx: i32, cz: i32) -> Option<Grown> {
        let mut dice = Dice::at(self.style.seed ^ 29, cx as f32, cz as f32);
        let (x, z) = ((cx as f32 + dice.next()) * TUFT_M, (cz as f32 + dice.next()) * TUFT_M);
        let (right, deep) = self.from_here(x, z);
        let far = right.hypot(deep);
        // Farther away fewer stand, and wider.
        let part = 1.0 - 0.62 * step(6.0, SKIN_M[1], far);
        if deep < 0.5 || far > SKIN_M[1] || dice.next() > part || !self.may_see(right, deep, 0.6) {
            return None;
        }
        let bed = land.height(x, z);
        let g = green.grass(land, x, z);
        if bed < 0.3 || g < 0.025 {
            return None;
        }
        let cover = land.cover(x, z);
        let (kind, tone) = (dice.next(), dice.next());
        let dry = dryness(x, z);
        let pick = |from: usize, many: usize, t: f32| from + ((t * many as f32) as usize).min(many - 1);
        let (tile, flower) = if g < 0.17 {
            (pick(LAWN, 2, tone), 0.0)
        } else if cover == Cover::Forest && kind < 0.08 {
            (pick(FERN, 2, tone), 0.0)
        } else if kind < 0.11 {
            (pick(HERB, 2, tone), 0.0)
        } else if kind < 0.11 + 0.05 * step(0.45, 0.7, hills(33, x / 9.0, z / 9.0)) + 0.006 {
            (pick(TUFTS + 8, 2, tone), 1.0)
        } else if kind > 1.0 - 0.42 * dry {
            (pick(TUFTS + 6, 2, tone), 0.0)
        } else if kind > 0.9 - 0.45 * dry {
            (pick(TUFTS + 4, 2, tone), 0.0)
        } else {
            (pick(TUFTS, 4, tone), 0.0)
        };
        let lawn = (LAWN..FERN).contains(&tile);
        let high = if lawn { 0.09 + 0.5 * g } else { g } * dice.within(0.8, 1.12);
        let half = if lawn { 0.2 } else { 0.22 + 0.38 * high } * dice.within(0.85, 1.2) / part.sqrt() * if tile >= HERB { 0.85 } else { 1.0 };
        let high = if tile >= HERB { high * 0.55 } else { high };
        let ((x0, y0), (x1, y1)) = (self.place(right - half, bed + high, deep), self.place(right + half, bed - 0.02, deep));
        if y0 > self.high as f32 || y1 < 0.0 {
            return None;
        }
        let light = self.style.light([0.0, 1.0, 0.0], (self.sunny)([x, bed + 0.1, z]));
        let (green, straw) = grasses(&self.style, x, z);
        let green = if cover == Cover::Forest { times(green, [0.9, 0.95, 0.9]) } else { green };
        let tone = dice.within(0.86, 1.14);
        let green = if tile >= FERN { times(green, [1.02, 1.14, 0.95]) } else { green };
        let petal = [[232.0, 226.0, 212.0], [226.0, 188.0, 70.0], [176.0, 140.0, 190.0]][(hills(34, x / 14.0, z / 14.0) * 2.99) as usize];
        let (k, haze) = self.haze(far);
        let lit = |c: [f32; 3]| times(times(c, light), k).map(|v| v * tone * 1.42);
        let (a, b, c) = (lit(green), lit(straw), lit(petal));
        let less = |p: [f32; 3]| [0, 1, 2].map(|k| p[k] - a[k]);
        let cover = ((far - 0.7) / 0.9).clamp(0.0, 1.0) * (1.0 - step(SKIN_M[1] * 0.8, SKIN_M[1], far));
        Some(Grown::Card(Card { z: deep, x: [x0, x1], y: [y0, y1], tile, turned: dice.next() < 0.5, paint: [a, less(b), if flower > 0.0 { less(c) } else { [0.0; 3] }], haze, cover }))
    }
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

/// What changes only over some steps of the ground, so that one line of sight asks for it now and then: how high the grass stands, and the mean
/// colour of its blades in full light.
#[derive(Clone, Copy, Default)]
pub struct Turf {
    /// Until so many metres it is good enough.
    pub until: f32,
    pub grown: f32,
    blades: [f32; 3],
    /// The colour changes slower still.
    same_until: f32,
}

impl Turf {
    pub fn next(&self, green: &Green, land: &Land, style: &Style, x: f32, z: f32, far: f32) -> Self {
        let grown = green.grass(land, x, z);
        let next = Turf { until: far * 1.045 + 0.06, grown, ..*self };
        if far < self.same_until {
            return next;
        }
        let (leaf, straw) = grasses(style, x, z);
        let blades = mix(leaf, straw, 0.12 + 0.42 * dryness(x, z)).map(|v| v * (1.0 + 0.26 * (hills(40, x / 4.5, z / 4.5) - 0.5)));
        Turf { blades, same_until: if far > 12.0 { next.until } else { far * 1.1 + 0.2 }, ..next }
    }

    /// How high the closed skin of the grass stands over the ground, from where tufts are not told apart.
    pub fn skin(&self, x: f32, z: f32, far: f32) -> f32 {
        if self.grown < 0.05 || !(SKIN_M[0]..GRASS_FAR).contains(&far) {
            return 0.0;
        }
        self.grown * step(SKIN_M[0], SKIN_M[1], far) * rough(x, z, far)
    }

    /// The colour of ground with grass on it, seen from so far: near by the dark between the tufts, farther off the mean of the blades.
    pub fn over(&self, root: [f32; 3], light: [f32; 3], x: f32, z: f32, far: f32) -> [f32; 3] {
        let fine = if far < 60.0 { (hills(38, x * 4.0, z * 4.0) - 0.5) * 0.36 * (1.0 - far / 60.0) } else { 0.0 };
        let near = 1.0 - step(SKIN_M[0] * 0.6, SKIN_M[1], far);
        let c = times(self.blades, light).map(|v| v * (0.9 - 0.3 * near) * (1.0 + fine));
        // Where it is worn there is still turf, not bare paint.
        let root = mix(root, times([128.0, 120.0, 78.0], light), 0.6 * (self.grown / 0.03).clamp(0.0, 1.0));
        mix(root, c, (self.grown / 0.16).clamp(0.0, 1.0) * (0.86 - 0.16 * near))
    }
}

/// Which part of its height the skin has at a place: rough where one can still tell, level where the steps are longer than its hills.
fn rough(x: f32, z: f32, far: f32) -> f32 {
    0.62 + 0.7 * (1.0 - far / 160.0) * (hills(36, x * 5.0, z * 5.0) - 0.5)
}

impl Growth {
    /// What grows about an eye. `only_lines`: which lines of the picture will be painted.
    pub fn around(game: &Battle, green: &Green, eye: &Eye, only_lines: &(dyn Fn(usize) -> bool + Sync)) -> Self {
        let sun = eye.sun();
        let cells = game.cells_across() as i32;
        let (ex, ez) = (eye.at[0], eye.at[2]);
        let reach = (TREES_M / CELL) as i32 + 1;
        let (mx, mz) = ((ex / CELL).floor() as i32, (ez / CELL).floor() as i32);
        let trees = (mz - reach..=mz + reach).into_par_iter().filter(|z| (0..cells).contains(z)).flat_map_iter(|cz| {
            let mut out = Vec::new();
            for cx in (mx - reach).max(0)..=(mx + reach).min(cells - 1) {
                let (right, deep) = eye.from_here((cx as f32 + 0.5) * CELL, (cz as f32 + 0.5) * CELL);
                if deep > TREES_M + CELL || !eye.may_see(right, deep, CELL) {
                    continue;
                }
                let here = |x: f32, z: f32| (x / CELL) as i32 == cx && (z / CELL) as i32 == cz;
                for &i in &game.grid_at(cx as usize, cz as usize)[..] {
                    let b = &game.blocks[i as usize];
                    // Every tree once, from the cell its foot is in.
                    if b.solid == Solid::Leaves && here((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0) {
                        let trunk = (i > 0).then(|| &game.blocks[i as usize - 1]).filter(|t| t.solid == Solid::Trunk);
                        eye.tree(&sun, &game.land, trunk, b, &mut out);
                    }
                }
                for &i in &green.grid[(cz * cells + cx) as usize] {
                    let p = &green.plants[i as usize];
                    if here(p.x, p.z) {
                        eye.bush(&sun, p, game.land.cover(p.x, p.z) == Cover::Forest, &mut out);
                    }
                }
            }
            out
        });
        let near = (SKIN_M[1] / TUFT_M) as i32 + 1;
        let (tx, tz) = ((ex / TUFT_M).floor() as i32, (ez / TUFT_M).floor() as i32);
        let tufts = (tz - near..=tz + near).into_par_iter().flat_map_iter(|cz| {
            (tx - near..=tx + near).filter_map(move |cx| {
                let (right, deep) = eye.from_here((cx as f32 + 0.5) * TUFT_M, (cz as f32 + 0.5) * TUFT_M);
                (deep > 0.0 && deep < SKIN_M[1] + 1.0 && eye.may_see(right, deep, 1.0)).then(|| eye.tuft(green, &game.land, cx, cz)).flatten()
            })
        });
        let mut all: Vec<Grown> = trees.chain(tufts).collect();
        all.par_sort_by(|a, b| b.z().total_cmp(&a.z()));
        let reach: Vec<(u32, u32)> = all.par_iter().map(Grown::across).map(|[a, b]| (a.max(0.0) as u32, (b.max(0.0).ceil() as u32).min(eye.wide as u32))).collect();
        const PART: usize = 64;
        let mut lines = vec![Vec::new(); eye.wide];
        lines.par_chunks_mut(PART).enumerate().for_each(|(k, part)| {
            let first = k * PART;
            let wanted: Vec<bool> = (0..part.len()).map(|x| only_lines(first + x)).collect();
            for (i, (a, b)) in reach.iter().enumerate() {
                for x in (*a as usize).max(first)..(*b as usize).min(first + part.len()) {
                    if wanted[x - first] {
                        part[x - first].push(i as u32);
                    }
                }
            }
        });
        Growth { all, lines, given: game.fighters.iter().map(|f| game.given_away(f)).collect() }
    }

    /// Line `x` before anything is painted. What stands behind a wall that shuts it off after `shut` metres is left out.
    pub fn line<const H: usize>(&self, x: usize, shut: f32, square: f32) -> Line<H> {
        Line { next: self.lines[x].partition_point(|i| self.all[*i as usize].z() > (shut + 1.0) * square), ..Line::default() }
    }

    /// Paints what grows in line `x` as far as `until` metres and farther, over what is there.
    #[allow(clippy::too_many_arguments)]
    pub fn paint<const H: usize>(&self, x: usize, until: f32, line: &mut Line<H>, out: &mut [[u8; 3]; H], whose: &mut [u16; H], depth: &[f32; H], square: f32, beyond: &dyn Fn(f32) -> Option<[f32; 3]>) {
        let list = &self.lines[x][line.next..];
        let many = list.partition_point(|i| self.all[*i as usize].z() >= until * square);
        if many == 0 {
            return;
        }
        line.next += many;
        let at = x as f32 + 0.5;
        // From near to far, so that what is behind enough leaves is not looked up at all; then all of it over what is there.
        let over = &mut line.over;
        let (mut from, mut to) = (H, 0);
        // All rows from the first to the second are closed: grass near the eye shuts off the feet of what stands behind it.
        let mut shut = (H, H);
        for &i in list[..many].iter().rev() {
            let grown = &self.all[i as usize];
            let far = grown.z() / square;
            let blue = beyond(far);
            let (a, b) = match grown {
                Grown::Card(c) => paint_card(c, at, over, far, depth, blue, shut),
                Grown::Limb(l) => paint_limb(l, at, over, far - 0.3, depth, blue),
            };
            (from, to) = (from.min(a), to.max(b));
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
            if a <= 0.0 || who > 1 && self.given[who as usize - 1] {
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
fn behind(point: &mut [f32; 4], a: f32, c: [f32; 3], blue: Option<[f32; 3]>) {
    let left = 1.0 - point[3];
    let c = blue.map_or(c, |b| [0, 1, 2].map(|k| c[k] * 0.6 + b[k] * 0.4 * a));
    for k in 0..3 {
        point[k] += c[k] * left;
    }
    point[3] += a * left;
}

/// So much covered counts as closed.
const CLOSED: f32 = 0.96;

/// Paints one card where the ground is not before it, and says which rows it may have touched.
fn paint_card<const H: usize>(c: &Card, at: f32, over: &mut [[f32; 4]; H], far: f32, depth: &[f32; H], blue: Option<[f32; 3]>, shut: (usize, usize)) -> (usize, usize) {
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
    let tile = &tiles()[c.tile];
    let whole = &tile.sizes[0];
    // The size whose points are about as large as those of the picture.
    let times = (whole.w as f32 / wide).max(whole.h as f32 / tall);
    let size = &tile.sizes[((times.max(1.0).log2() + 0.35) as usize).min(tile.sizes.len() - 1)];
    let (w, h) = (size.w as f32, size.h as f32);
    let fu = (u * w - 0.5).max(0.0);
    let (u0, tu) = (fu as usize, fu.fract());
    let (left, right) = (&size.points[u0 * size.h..][..size.h], &size.points[(u0 + 1).min(size.w - 1) * size.h..][..size.h]);
    let (from, to) = ((c.y[0].max(0.0)) as usize, (c.y[1].ceil().max(0.0) as usize).min(H));
    let to = if to <= shut.1 { to.min(shut.0) } else { to };
    let per = h / tall;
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
        let (first, second) = (m[2] / m[0], m[3] / m[0]);
        let a = c.cover * thin;
        behind(&mut over[y], m[0] * a, std::array::from_fn(|i| a * (m[1] * (c.paint[0][i] + c.paint[1][i] * first + c.paint[2][i] * second).max(0.0) + m[0] * c.haze[i])), blue);
    }
    (from, to)
}

fn paint_limb<const H: usize>(l: &Limb, at: f32, over: &mut [[f32; 4]; H], far: f32, depth: &[f32; H], blue: Option<[f32; 3]>) -> (usize, usize) {
    let (dx, dy) = (l.x[1] - l.x[0], l.y[1] - l.y[0]);
    let upright = dy.abs() >= dx.abs();
    let between = |v: [f32; 2], s: f32| v[0] + (v[1] - v[0]) * s;
    let tile = &tiles()[l.tile];
    // All around is as long as once along.
    let around = l.girth;
    let points = tile.sizes[0].w as f32 / around / l.per_m;
    let size = &tile.sizes[((points.max(1.0).log2() + 0.5) as usize).min(tile.sizes.len() - 1)];
    let mut draw = |y: usize, s: f32, across: f32, edge: f32| {
        if edge <= 0.0 || over[y][3] > CLOSED || depth[y] < far {
            return;
        }
        let across = across.clamp(-1.0, 1.0);
        let (u, v) = (l.around + across.asin() / TAU, between(l.along, s) / around);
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
