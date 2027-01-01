//! What the ground is made of when one looks down at it, with `close`: rippled sand, grit, pebbles, fallen leaves, turf and broken rock. Each is a
//! square cloth of points half a centimetre wide that is made once and can be laid side by side without a seam, with smaller ones for farther
//! away, whose mean is the same: so near ground is sharp and far ground is smooth.

use std::sync::OnceLock;

use rayon::prelude::*;
use sandbox_world::rng::hash2;

/// Points from side to side, and how many metres that is.
const N: usize = 512;
const SIDE_M: f32 = 2.56;
const LEVELS: usize = 8;
/// A lean of 1 is this many steps of a byte.
const LEANS: f32 = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Soil {
    Sand,
    Grit,
    Gravel,
    Litter,
    Turf,
    Rock,
}
pub const SOILS: [Soil; 6] = [Soil::Sand, Soil::Grit, Soil::Gravel, Soil::Litter, Soil::Turf, Soil::Rock];

/// What a cloth says about a place.
#[derive(Clone, Copy, Debug)]
pub struct Feel {
    /// How light it is, 1 in the mean.
    pub tone: f32,
    /// Which of the colours of its kind this stone or leaf has, 0 to 1.
    pub kind: f32,
    /// How it rises along the two sides of the cloth.
    pub lean: [f32; 2],
}

/// How wide a point of the picture is on the ground: across the look, along it, and the way of the look on the cloth.
#[derive(Clone, Copy)]
pub struct Point {
    pub across: f32,
    pub along: f32,
    pub way: [f32; 2],
}

pub struct Cloth {
    /// Tone, kind and the two leans, from the finest to one of 4 points.
    levels: Vec<Vec<[u8; 4]>>,
    pub mean: Feel,
}

/// The cloth of a kind of ground, made when it is first asked for. It is the same in every match.
pub fn cloth(soil: Soil) -> &'static Cloth {
    static ALL: [OnceLock<Cloth>; 6] = [const { OnceLock::new() }; 6];
    ALL[soil as usize].get_or_init(|| Cloth::of(soil))
}

/// Makes all of them, side by side: the first picture would else wait for one after the other.
pub fn weave() {
    static DONE: OnceLock<()> = OnceLock::new();
    DONE.get_or_init(|| SOILS.par_iter().for_each(|soil| { cloth(*soil); }));
}

impl Cloth {
    /// The ground at a place of the cloth in metres, softened to the size of a point.
    pub fn feel(&self, u: f32, v: f32, point: Point) -> Feel {
        // A look along the ground is long and narrow: some places along it keep it sharp across.
        let long = point.along / point.across;
        let n = if point.across > 0.03 { 1 } else if long > 3.0 { 3 } else if long > 1.5 { 2 } else { 1 };
        let wide = point.across.max(point.along / n as f32 * 0.8) * (N as f32 / SIDE_M);
        let level = wide.max(1.0).log2();
        if level >= (LEVELS - 1) as f32 {
            return self.mean;
        }
        // Between two of them only where neither would do.
        let (low, part) = (level as usize, ((level.fract() - 0.25) * 2.0).clamp(0.0, 1.0));
        let mut sum = [0.0f32; 4];
        for k in 0..n {
            let off = ((k as f32 + 0.5) / n as f32 - 0.5) * point.along;
            let (u, v) = (u + point.way[0] * off, v + point.way[1] * off);
            let a = self.at(low, u, v);
            let c = if part >= 1.0 { self.at(low + 1, u, v) } else if part > 0.0 { let b = self.at(low + 1, u, v); [0, 1, 2, 3].map(|k| a[k] + (b[k] - a[k]) * part) } else { a };
            (0..4).for_each(|k| sum[k] += c[k]);
        }
        Self::said(sum.map(|v| v / n as f32))
    }

    fn said(c: [f32; 4]) -> Feel {
        Feel { tone: c[0] / 100.0, kind: c[1] / 255.0, lean: [(c[2] - 128.0) / LEANS, (c[3] - 128.0) / LEANS] }
    }

    #[inline]
    fn at(&self, level: usize, u: f32, v: f32) -> [f32; 4] {
        let n = N >> level;
        let (u, v) = (u * (n as f32 / SIDE_M) - 0.5, v * (n as f32 / SIDE_M) - 0.5);
        let (fu, fv) = (super::outdoors::below(u), super::outdoors::below(v));
        let (iu, iv) = (fu as i32 as usize, fv as i32 as usize);
        let (fu, fv) = (u - fu, v - fv);
        let kept = &self.levels[level];
        let of = |a: usize, b: usize| kept[(iv.wrapping_add(b) & (n - 1)) * n + (iu.wrapping_add(a) & (n - 1))];
        let (a, b, c, d) = (of(0, 0), of(1, 0), of(0, 1), of(1, 1));
        let w = [(1.0 - fu) * (1.0 - fv), fu * (1.0 - fv), (1.0 - fu) * fv, fu * fv];
        [0, 1, 2, 3].map(|k| f32::from(a[k]) * w[0] + f32::from(b[k]) * w[1] + f32::from(c[k]) * w[2] + f32::from(d[k]) * w[3])
    }

    fn of(soil: Soil) -> Self {
        let mut loom = Loom { high: vec![0.0; N * N], tone: vec![1.0; N * N], kind: vec![0.5; N * N], dice: 0, seed: 400 + soil as u64 };
        match soil {
            Soil::Sand => loom.sand(),
            Soil::Grit => loom.grit(),
            Soil::Gravel => loom.gravel(),
            Soil::Litter => loom.litter(),
            Soil::Turf => loom.turf(),
            Soil::Rock => loom.rock(),
        }
        loom.done()
    }
}

/// A cloth in the making: heights in points, tones and kinds.
struct Loom {
    high: Vec<f32>,
    tone: Vec<f32>,
    kind: Vec<f32>,
    dice: i32,
    seed: u64,
}

fn soft(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Loom {
    fn roll(&mut self) -> f32 {
        self.dice += 1;
        (hash2(self.seed, self.dice, 1) >> 40) as f32 / 16_777_216.0
    }

    /// Noise with `waves` hills from side to side that closes on itself, 0 to 1.
    fn noise(&self, lies: u64, waves: i32, x: f32, y: f32) -> f32 {
        let (u, v) = (x * waves as f32 / N as f32, y * waves as f32 / N as f32);
        let (iu, iv) = (u.floor() as i32, v.floor() as i32);
        let of = |a: i32, b: i32| (hash2(self.seed * 31 + lies, (iu + a).rem_euclid(waves), (iv + b).rem_euclid(waves)) >> 40) as f32 / 16_777_216.0;
        let (fu, fv) = (soft(u - iu as f32), soft(v - iv as f32));
        (of(0, 0) * (1.0 - fu) + of(1, 0) * fu) * (1.0 - fv) + (of(0, 1) * (1.0 - fu) + of(1, 1) * fu) * fv
    }

    fn each(&mut self, mut paint: impl FnMut(&Self, f32, f32) -> (f32, f32, f32)) {
        for i in 0..N * N {
            let (h, t, k) = paint(self, (i % N) as f32, (i / N) as f32);
            (self.high[i], self.tone[i], self.kind[i]) = (h, t, k);
        }
    }

    /// Something oval that lies on what is there already: half its length and width in points, how it is turned, how high its middle is.
    /// `paint`: from the place on it (-1 to 1 along and across) and how far from its middle, its height from 0 to 1, tone and kind.
    fn lay(&mut self, half: [f32; 2], thick: f32, on_top: bool, paint: impl Fn(f32, f32, f32) -> Option<(f32, f32, f32)>) {
        let (cx, cy, turn) = (self.roll() * N as f32, self.roll() * N as f32, self.roll() * std::f32::consts::TAU);
        let (c, s) = (turn.cos(), turn.sin());
        let [wide, high] = [(half[0] * c).hypot(half[1] * s), (half[0] * s).hypot(half[1] * c)].map(|v| v.ceil() as i32 + 1);
        let under = if on_top { self.high[(cy as usize & (N - 1)) * N + (cx as usize & (N - 1))] } else { 0.0 };
        for y in -high..=high {
            for x in -wide..=wide {
                let (px, py) = (cx.floor() + x as f32 + 0.5 - cx, cy.floor() + y as f32 + 0.5 - cy);
                let (u, v) = ((px * c + py * s) / half[0], (py * c - px * s) / half[1]);
                let off = u.hypot(v);
                if off >= 1.0 {
                    continue;
                }
                let i = ((cy as i32 + y) as usize & (N - 1)) * N + ((cx as i32 + x) as usize & (N - 1));
                if let Some((h, t, k)) = paint(u, v, off) {
                    let h = under + h * thick;
                    if on_top || h > self.high[i] {
                        (self.high[i], self.tone[i], self.kind[i]) = (h, t, k);
                    }
                }
            }
        }
    }

    fn stones(&mut self, many: usize, r: [f32; 2], thick: f32) {
        for _ in 0..many {
            let a = r[0] + (r[1] - r[0]) * self.roll().powi(2);
            let (slim, light, kind, turn) = (0.6 + 0.4 * self.roll(), 0.72 + 0.56 * self.roll(), self.roll(), self.roll() * 6.0);
            // Broken stones have flat sides, rounder ones do not.
            let flat = 0.55 + 0.4 * self.roll();
            self.lay([a, a * slim], a * thick, false, |u, v, off| {
                let off = off * (1.0 + 0.12 * (u.atan2(v) * 3.0 + turn).sin());
                (off < 1.0).then(|| (((1.0 - off * off).max(0.0).sqrt() / flat).min(1.0) + 0.08 * u, light, kind))
            });
        }
    }

    fn sand(&mut self) {
        self.each(|l, x, y| {
            let lies = l.noise(1, 4, x, y) * 9.0 + l.noise(2, 9, x, y) * 3.0;
            let turn = (y * 25.0 / N as f32 + x * 6.0 / N as f32) * std::f32::consts::TAU + lies;
            let strong = 0.35 + 0.65 * soft((l.noise(3, 3, x, y) - 0.25) * 2.2);
            let crest = 0.5 + 0.5 * (turn + 0.7 * turn.sin()).sin();
            let grain = (hash2(9, x as i32, y as i32) & 255) as f32 / 255.0;
            (crest * strong * 1.35 + 0.6 * l.noise(4, 40, x, y) + 0.16 * grain, 0.93 + 0.05 * crest * strong + 0.14 * (grain - 0.5) + 0.06 * l.noise(5, 90, x, y), 0.5 + 0.3 * (grain - 0.5))
        });
        // Bits of shell and dark grains.
        for i in 0..900 {
            let i_light = i % 3 == 0;
            let r = 0.7 + self.roll();
            let at = (self.roll() * (N * N) as f32) as usize % (N * N);
            self.tone[at] *= if i_light { 1.25 } else { 0.72 };
            if r > 1.5 {
                self.high[at] += 0.5;
            }
        }
    }

    fn grit(&mut self) {
        self.each(|l, x, y| {
            let h = l.noise(1, 20, x, y) * 2.2 + l.noise(2, 47, x, y) * 1.4 + l.noise(3, 110, x, y) * 0.9 + l.noise(4, 230, x, y) * 0.6;
            (h, 0.80 + 0.055 * h + 0.12 * ((hash2(8, x as i32, y as i32) & 255) as f32 / 255.0 - 0.5), 0.3 + 0.2 * l.noise(5, 60, x, y))
        });
        for (many, r, thick) in [(4200, [0.8, 2.2], 0.8), (420, [2.0, 5.0], 0.7), (26, [5.0, 9.0], 0.6)] {
            for _ in 0..many {
                let a = r[0] + (r[1] - r[0]) * self.roll().powi(2);
                let (slim, light, kind, turn) = (0.6 + 0.4 * self.roll(), 0.75 + 0.55 * self.roll(), self.roll(), self.roll() * 6.0);
                self.lay([a, a * slim], a * thick, true, |u, v, off| (off * (1.0 + 0.12 * (u.atan2(v) * 3.0 + turn).sin()) < 0.95).then(|| ((1.0 - off * off).sqrt(), light, kind)));
            }
        }
    }

    fn gravel(&mut self) {
        self.each(|l, x, y| (l.noise(1, 90, x, y) * 0.8, 0.5, 0.3));
        self.stones(7000, [1.6, 5.0], 0.8);
        self.stones(420, [4.0, 9.0], 0.75);
    }

    fn litter(&mut self) {
        self.each(|l, x, y| (l.noise(1, 24, x, y) * 1.5 + l.noise(2, 90, x, y) * 0.7, 0.42 + 0.2 * l.noise(3, 120, x, y), 0.1));
        for i in 0..6200 {
            let half = 4.5 + 5.0 * self.roll();
            let (slim, kind, light, curl) = (0.36 + 0.2 * self.roll(), self.roll(), 0.7 + 0.6 * self.roll(), self.roll() - 0.5);
            // The last ones lie on top and are not yet grey.
            let fresh = 0.75 + 0.25 * i as f32 / 6200.0;
            self.lay([half, half * slim], 1.0, true, |u, v, _| {
                // Pointed at both ends, with a rib.
                (v.abs() < 1.0 - u * u).then(|| (0.5 + 0.5 * curl * u + 0.45 * v * v, light * fresh * if v.abs() < 0.16 { 1.12 } else { 1.0 - 0.12 * v }, kind))
            });
        }
        for _ in 0..70 {
            let (half, light) = (14.0 + 34.0 * self.roll(), 0.6 + 0.5 * self.roll());
            self.lay([half, 1.3], 1.8, true, |_, v, _| Some((1.0 - 0.6 * v * v, light, 0.2)));
        }
    }

    fn turf(&mut self) {
        self.each(|l, x, y| (0.0, 0.6 + 0.2 * l.noise(3, 100, x, y), 0.5 * l.noise(1, 30, x, y)));
        for i in 0..15_000 {
            let half = 5.0 + 9.0 * self.roll();
            const SLIM: f32 = 0.35;
            let (kind, light, bent) = (self.roll(), 0.82 + 0.36 * self.roll(), 1.2 * (self.roll() - 0.5));
            let later = i as f32 / 15_000.0;
            self.lay([half, half * SLIM], 1.0, true, |u, v, _| {
                // A blade: narrow, a little bent, darker at the root.
                let (v, wide) = ((v - bent * u * u) * half * SLIM, 0.8 * (1.0 - 0.6 * u.max(0.0)));
                (v.abs() < wide).then(|| (0.6 * later + 0.4 * (u + 1.0), light * (0.80 + 0.2 * (u + 1.0) * (0.6 + 0.4 * later)), kind))
            });
        }
        // Blades lie over each other without a height that adds up.
        self.high.iter_mut().for_each(|h| *h = h.fract() * 0.8);
    }

    fn rock(&mut self) {
        // Broken into flat pieces, wider than high, each turned its own way.
        const ROUND: i32 = 15;
        const UP: i32 = 26;
        self.each(|l, x, y| {
            let (wx, wy) = (x + 16.0 * (l.noise(1, 14, x, y) - 0.5) + 5.0 * (l.noise(6, 50, x, y) - 0.5), y + 12.0 * (l.noise(2, 14, x, y) - 0.5) + 5.0 * (l.noise(7, 50, x, y) - 0.5));
            let (u, v) = (wx * ROUND as f32 / N as f32, wy * UP as f32 / N as f32);
            let (iu, iv) = (u.floor() as i32, v.floor() as i32);
            let (mut one, mut two, mut id, mut at) = (9.0f32, 9.0f32, 0u64, (0.0, 0.0));
            for b in -1..=1 {
                for a in -1..=1 {
                    let dice = hash2(l.seed, (iu + a).rem_euclid(ROUND), (iv + b).rem_euclid(UP));
                    let of = |shift: u32| (dice >> shift & 255) as f32 / 255.0;
                    let d = (u - (iu + a) as f32 - 0.1 - 0.8 * of(0), v - (iv + b) as f32 - 0.1 - 0.8 * of(8));
                    let off = d.0.hypot(d.1);
                    if off < one {
                        (two, one, id, at) = (one, off, dice, d);
                    } else if off < two {
                        two = off;
                    }
                }
            }
            let of = |shift: u32| (id >> shift & 255) as f32 / 255.0;
            let crack = soft((two - one) / 0.09);
            let fine = l.noise(3, 60, x, y) * 1.4 + l.noise(4, 140, x, y) * 0.9;
            // In places the pieces show and in others earth has run over them.
            let shows = soft((l.noise(8, 7, x, y) + 0.4 * l.noise(9, 24, x, y) - 0.55) * 3.2);
            let crack = 1.0 - (1.0 - crack) * shows * (0.1 + 0.8 * of(56));
            // Layers of the stone run nearly level and stand out as ledges.
            let lies = y + 26.0 * (l.noise(10, 5, x, y) - 0.5) + 5.0 * (l.noise(11, 30, x, y) - 0.5);
            let layer = l.noise(5, 13, 0.0, lies);
            let ledge = l.noise(12, 34, 0.0, lies) * (0.4 + 0.9 * l.noise(13, 9, x, y));
            let h = ((of(16) - 0.5) * 3.0 + (of(24) - 0.5) * at.0 * 26.0 + (of(32) - 0.5) * at.1 * 22.0) * 0.8 * shows + fine * (1.5 - 0.5 * shows) - 1.2 * (1.0 - crack) + 9.0 * ledge + 5.0 * layer;
            let grain = 0.10 * ((hash2(7, x as i32, y as i32) & 255) as f32 / 255.0 - 0.5);
            (h, (0.88 + 0.12 * crack) * (0.95 + 0.12 * of(40) * shows) * (0.93 + 0.06 * fine + grain + 0.22 * ledge), 0.3 * layer + 0.3 * of(48) * shows)
        });
        // Broken stones stick out of it, with flat sides and corners.
        for (many, r) in [(900, [2.0, 5.0]), (300, [4.0, 12.0]), (40, [10.0, 24.0])] {
            for _ in 0..many {
                let a = r[0] + (r[1] - r[0]) * self.roll().powi(2);
                let (slim, light, kind, tip) = (0.5 + 0.45 * self.roll(), 0.95 + 0.3 * self.roll(), 0.55 + 0.45 * self.roll(), 0.8 * (self.roll() - 0.5));
                let sides: [[f32; 3]; 5] = std::array::from_fn(|k| {
                    let round = (k as f32 + 0.7 * self.roll()) * std::f32::consts::TAU / 5.0;
                    [round.cos(), round.sin(), 0.62 + 0.25 * self.roll()]
                });
                self.lay([a, a * slim], a * 0.45, true, |u, v, _| {
                    let off = sides.iter().map(|s| (u * s[0] + v * s[1]) / s[2]).fold(0.0, f32::max);
                    (off < 1.0).then(|| (((1.0 - off) * 3.0).min(1.0) + tip * u, light * if off > 0.9 { 0.85 } else { 1.0 }, kind))
                });
            }
        }
    }

    fn done(mut self) -> Cloth {
        let mean = self.tone.iter().sum::<f32>() / self.tone.len() as f32;
        self.tone.iter_mut().for_each(|t| *t /= mean);
        let h = &self.high;
        let high = |x: usize, y: usize| h[(y & (N - 1)) * N + (x & (N - 1))];
        let mut now: Vec<[f32; 4]> = (0..N * N)
            .map(|i| {
                let (x, y) = (i % N, i / N);
                let lean = |a: f32, b: f32| ((a - b) / 2.0).clamp(-1.6, 1.6) * LEANS + 128.0;
                [self.tone[i] * 100.0, self.kind[i].clamp(0.0, 1.0) * 255.0, lean(high(x + 1, y), high(x + N - 1, y)), lean(high(x, y + 1), high(x, y + N - 1))]
            })
            .collect();
        let mut levels = Vec::new();
        for level in 0..LEVELS {
            levels.push(now.iter().map(|c| c.map(|v| (v + 0.5).clamp(0.0, 255.0) as u8)).collect());
            let n = N >> level;
            now = (0..n * n / 4).map(|i| (i % (n / 2) * 2, i / (n / 2) * 2)).map(|(x, y)| std::array::from_fn(|k| (now[y * n + x][k] + now[y * n + x + 1][k] + now[(y + 1) * n + x][k] + now[(y + 1) * n + x + 1][k]) / 4.0)).collect();
        }
        let all = now.iter().fold([0.0f32; 4], |a, c| std::array::from_fn(|k| a[k] + c[k] / now.len() as f32));
        Cloth { levels, mean: Cloth::said(all) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn far_ground_is_the_mean_of_near_ground_and_has_no_seam() {
        for soil in SOILS {
            let c = cloth(soil);
            assert!((c.mean.tone - 1.0).abs() < 0.03, "{soil:?} {:?}", c.mean);
            assert!(c.mean.lean.iter().all(|l| l.abs() < 0.03), "{soil:?} {:?}", c.mean);
            let point = |wide: f32| Point { across: wide, along: wide * 2.0, way: [0.6, 0.8] };
            let spread = |wide: f32| (0..4000).map(|i| (c.feel(i as f32 * 0.377, i as f32 * 0.911, point(wide)).tone - 1.0).abs()).sum::<f32>() / 4000.0;
            let (near, middle, far) = (spread(0.004), spread(0.05), spread(0.6));
            assert!(near > 0.02 && middle < near && far < 0.02, "{soil:?}: {near} {middle} {far}");
            // One cloth farther the ground is the same.
            for i in 0..50 {
                let (u, v) = (i as f32 * 0.13, i as f32 * 0.07);
                let (a, b) = (c.feel(u, v, point(0.01)), c.feel(u + SIDE_M, v - SIDE_M, point(0.01)));
                assert!((a.tone - b.tone).abs() < 0.02, "{soil:?}: {a:?} {b:?}");
            }
        }
    }
}
