//! The small pictures of leaves, blades and bark as they are with `detailed`. The same leaves lie where they lie in the plain pictures (plants.rs), for a
//! crown has to hide with both what it hides with one: they are painted in twice as many points, each with its ribs, a fold, an edge, and a shadow on what
//! is behind it, and no two are of one green. Besides them some that the plain island does not have: bark with furrows that take light, dead twigs, creepers,
//! reeds, ivy, and grass with heavy heads.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use sandbox_world::rng::hash2;

use super::green::Dice;
use super::plants::{step, Canvas, Size, Tile};

/// So many points of a fine picture to one of the plain, along each side.
const TIMES: f32 = 2.0;
/// Where the additional pictures begin, in the order of plants.rs: bark furrowed, ringed and smooth come first, as there.
pub(super) const BARKS: usize = 36;
pub(super) const TWIGS: usize = 40;
pub(super) const CREEPER: usize = 41;
pub(super) const REED: usize = 42;
pub(super) const IVY: usize = 43;
pub(super) const HEADS: usize = 44;
pub(super) const LAST: usize = 46;

/// What a fine picture knows besides a plain one.
pub(super) struct Fine {
    /// 0 to 1 and times how much is covered: see [`Size::hues`].
    hue: Vec<f32>,
    /// Dice of its own, so that the leaves fall as they do in the plain picture.
    dice: Dice,
}

pub(super) fn sheet(w: usize, h: usize) -> Canvas {
    let (w, h) = (w * TIMES as usize, h * TIMES as usize);
    Canvas { fine: Some(Fine { hue: vec![0.0; w * h], dice: Dice::at(w as u64 ^ 0x66_696e_65, h as f32, 3.0) }), ..Canvas::new(w, h) }
}

impl Canvas {
    fn roll(&mut self, lo: f32, hi: f32) -> f32 {
        self.fine.as_mut().map_or(lo, |f| f.dice.within(lo, hi))
    }

    fn lay_hued(&mut self, x: i32, y: i32, cover: f32, lpq: [f32; 3], hue: f32) {
        self.lay(x, y, cover, lpq);
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || cover <= 0.0 {
            return;
        }
        let (i, a) = (x as usize * self.h + y as usize, cover.min(1.0));
        if let Some(f) = &mut self.fine {
            f.hue[i] = f.hue[i] * (1.0 - a) + hue.clamp(0.0, 1.0) * a;
        }
    }

    /// What lies there gets darker and covers no more than before.
    fn darken(&mut self, x: i32, y: i32, by: f32) {
        if x >= 0 && y >= 0 && x < self.w as i32 && y < self.h as i32 {
            self.points[x as usize * self.h + y as usize][1] *= 1.0 - by.clamp(0.0, 1.0);
        }
    }

    /// As [`Canvas::leaf`], in the points of the plain picture.
    pub(super) fn fine_leaf(&mut self, (x, y): (f32, f32), way: f32, long: f32, wide: f32, [l, p, q]: [f32; 3]) {
        let (x, y, long, wide) = (x * TIMES, y * TIMES, long * TIMES, wide * TIMES);
        let (c, s) = (way.cos(), way.sin());
        let kind = self.roll(0.0, 1.0);
        // Most are of the green of their kind, some young and pale, a few yellow or dead.
        let hue = if kind > 0.975 { self.roll(0.9, 1.0) } else if kind > 0.92 { self.roll(0.66, 0.84) } else { self.roll(0.34, 0.62) };
        let l = l * self.roll(0.8, 1.2) + if kind < 0.08 { 0.1 } else { 0.0 };
        let (fold, shine, bend) = (self.roll(0.05, 0.16), if self.roll(0.0, 1.0) < 0.3 { self.roll(0.08, 0.22) } else { 0.0 }, self.roll(-0.1, 0.1) * long);
        let reach = wide + 3.0 + bend.abs();
        let (x1, y1) = (x + c * long, y + s * long);
        let (xs, ys) = ((x.min(x1) - reach) as i32..=(x.max(x1) + reach) as i32, (y.min(y1) - reach) as i32..=(y.max(y1) + reach) as i32);
        let on = |px: f32, py: f32| {
            let (dx, dy) = (px - x, py - y);
            let t = (dx * c + dy * s) / long;
            // It is bent a little, and back at its tip where the plain one ends.
            let side = dy * c - dx * s - bend * t * (1.0 - t) * 2.0;
            let half = if (0.0..=1.0).contains(&t) { wide * (t.powf(0.75) * PI).sin().max(0.0) } else { -1.0 };
            (t, side, half)
        };
        // Its shadow falls down and a little aside on what is behind it.
        for px in xs.clone() {
            for py in ys.clone() {
                let (t, side, half) = on(px as f32 + 0.5 - 1.0, py as f32 + 0.5 - 2.6);
                if half > 0.0 {
                    self.darken(px, py, 0.34 * ((half - side.abs() + 1.2) * 0.6).clamp(0.0, 1.0) * (0.4 + 0.6 * t));
                }
            }
        }
        for px in xs {
            for py in ys.clone() {
                let (t, side, half) = on(px as f32 + 0.5, py as f32 + 0.5);
                if half <= 0.0 && side.abs() > 0.5 || !(0.0..=1.0).contains(&t) {
                    continue;
                }
                let v = side / half.max(0.5);
                let mut light = l * (1.0 + fold * 1.3 * side.signum() * (0.5 + 0.5 * v.abs()) + 0.10 * (t - 0.5));
                if wide > 4.0 {
                    let rib = (1.0 - side.abs() / 1.3).max(0.0) * (1.0 - t);
                    let vein = ((t * 9.0 - v.abs() * 1.5).rem_euclid(1.0) - 0.5).abs() * 2.0;
                    light += 0.17 * rib + 0.05 * step(0.72, 1.0, vein) - 0.035 * step(0.5, 0.1, vein);
                }
                light += shine * step(0.1, 0.5, v) * step(1.0, 0.7, v) * (1.0 - (2.0 * t - 1.0).abs());
                let edge = step(0.72, 1.0, v.abs());
                self.lay_hued(px, py, half - side.abs() + 0.5, [light * (1.0 - 0.10 * edge) - 0.08 * (1.0 - t), p + 0.10 * v * c, q - 0.10 * v * s], hue + 0.05 * edge * step(0.5, 1.0, t));
            }
        }
    }

    /// As [`Canvas::stroke`], in the points of the plain picture: one side of a blade is turned to the light.
    pub(super) fn fine_stroke(&mut self, a: (f32, f32), b: (f32, f32), wide: [f32; 2], from: [f32; 3], to: [f32; 3]) {
        let (a, b, wide) = ((a.0 * TIMES, a.1 * TIMES), (b.0 * TIMES, b.1 * TIMES), wide.map(|w| w * TIMES));
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let long = (dx * dx + dy * dy).max(1e-6);
        let reach = wide[0].max(wide[1]) + 2.0;
        // The parts of one blade get the same green: they begin and end alike.
        let hue = 0.36 + 0.26 * ((from[0] * 91.7).fract() * 0.5 + (to[1] * 53.1).fract() * 0.5);
        for px in (a.0.min(b.0) - reach) as i32..=(a.0.max(b.0) + reach) as i32 {
            for py in (a.1.min(b.1) - reach) as i32..=(a.1.max(b.1) + reach) as i32 {
                let (x, y) = (px as f32 + 0.5 - a.0, py as f32 + 0.5 - a.1);
                let t = ((x * dx + y * dy) / long).clamp(0.0, 1.0);
                let (ox, oy) = (x - dx * t, y - dy * t);
                let (off, half) = (ox.hypot(oy), wide[0] + (wide[1] - wide[0]) * t);
                let cover = (half - off + 0.5).min(2.0 * half);
                if cover <= 0.0 {
                    // Dark close beside it, where it stands before the next.
                    self.darken(px, py, 0.13 * (1.0 - (off - half - 0.5) / 1.6).clamp(0.0, 1.0));
                    continue;
                }
                let side = (ox / half.max(0.7)).clamp(-1.0, 1.0);
                let c: [f32; 3] = std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t);
                self.lay_hued(px, py, cover, [c[0] * (1.0 + 0.17 * side - 0.1 * (1.0 - side.abs())), c[1], c[2]], hue);
            }
        }
    }

    pub(super) fn fine_done(mut self) -> Tile {
        let mut hues = self.fine.take().map(|f| f.hue).unwrap_or_default();
        let mut sizes = Vec::new();
        let (mut w, mut h, mut points) = (self.w, self.h, self.points);
        loop {
            let said = points.iter().zip(&hues).map(|(p, v)| if p[0] > 0.002 { (v / p[0] * 255.0).clamp(0.0, 255.0) as u8 } else { 128 }).collect();
            sizes.push(Size { w, h, points: points.iter().map(|p| p.map(|v| (v * 255.0 + 0.5) as u8)).collect(), hues: said });
            if w == 1 && h == 1 {
                return Tile { sizes };
            }
            let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
            let (mut next, mut hue) = (vec![[0.0; 4]; nw * nh], vec![0.0; nw * nh]);
            for x in 0..nw {
                for y in 0..nh {
                    for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let i = (x * 2 + a).min(w - 1) * h + (y * 2 + b).min(h - 1);
                        (0..4).for_each(|k| next[x * nh + y][k] += points[i][k] / 4.0);
                        hue[x * nh + y] += hues[i] / 4.0;
                    }
                }
            }
            (w, h, points, hues) = (nw, nh, next, hue);
        }
    }
}

/// Ribs and shadows must not make a whole wood darker: in the mean a fine picture is as light as the plain one.
pub(super) fn as_light_as(plain: &Tile, mut t: Tile) -> Tile {
    let of = |s: &Size| { let sum = |k: usize| s.points.iter().map(|p| f64::from(p[k])).sum::<f64>(); sum(1) / sum(0).max(1e-9) };
    let by = (of(&plain.sizes[0]) / of(&t.sizes[1]).max(1e-9)) as f32;
    for p in t.sizes.iter_mut().flat_map(|s| s.points.iter_mut()) {
        p[1] = (f32::from(p[1]) * by + 0.5).min(f32::from(p[0])) as u8;
    }
    t
}

/// The pictures the plain island has in another way or not at all.
pub(super) fn more(i: usize) -> Tile {
    match i {
        TWIGS => twigs(),
        CREEPER => creeper(),
        REED => reeds(),
        IVY => ivy(),
        HEADS.. => heads(i as u64),
        _ => bark(i - BARKS),
    }
}

/// A dead branch that forks and forks again.
fn twigs() -> Tile {
    let (mut c, mut dice) = (sheet(128, 128), Dice::at(160, 1.0, 1.0));
    let mut open = vec![((64.0f32, 127.0f32), -FRAC_PI_2, 34.0f32, 1.7f32)];
    while let Some((at, way, long, wide)) = open.pop() {
        let to = (at.0 + way.cos() * long, at.1 + way.sin() * long);
        c.stroke(at, to, [wide, wide * 0.7], [0.5, 0.5, 0.5], [0.58, 0.5, 0.5]);
        if wide > 0.34 {
            for side in [-1.0f32, 1.0] {
                open.push((to, way + side * dice.within(0.2, 0.75), long * dice.within(0.6, 0.85), wide * 0.64));
            }
            if dice.next() < 0.5 {
                let t = dice.within(0.3, 0.8);
                open.push(((at.0 + (to.0 - at.0) * t, at.1 + (to.1 - at.1) * t), way + dice.within(-1.3, 1.3), long * 0.5, wide * 0.4));
            }
        }
    }
    c.done()
}

/// Strings of small leaves that hang down.
fn creeper() -> Tile {
    let (mut c, mut dice) = (sheet(96, 192), Dice::at(161, 1.0, 1.0));
    for k in 0..7 {
        let (x, long) = (14.0 + 11.5 * k as f32 + dice.within(-4.0, 4.0), dice.within(70.0, 186.0));
        let (sway, lies) = (dice.within(2.0, 6.0), dice.within(0.0, 6.0));
        let at = |t: f32| (x + sway * (t * 4.0 + lies).sin() * t, long * t);
        for i in 0..14 {
            c.stroke(at(i as f32 / 14.0), at((i + 1) as f32 / 14.0), [0.8, 0.7], [0.36, 0.5, 0.5], [0.38, 0.5, 0.5]);
        }
        for i in 0..(long / 4.2) as usize {
            let side = if i % 2 == 0 { 0.0 } else { PI };
            let (leaf, l) = (dice.within(6.0, 11.0), 0.5 + dice.within(-0.12, 0.2));
            c.leaf(at(i as f32 * 4.2 / long), side + dice.within(-0.5, 0.9) * if side > 0.0 { -1.0 } else { 1.0 }, leaf, leaf * 0.32, [l, 0.5, 0.6]);
        }
    }
    c.done()
}

/// Upright stalks with brown heads and long leaves, as they stand in shallow water.
fn reeds() -> Tile {
    let (mut c, mut dice) = (sheet(192, 192), Dice::at(162, 1.0, 1.0));
    for k in 0..38 {
        let (foot, high, leans) = (96.0 + (dice.next() + dice.next() - 1.0) * 52.0, dice.within(80.0, 180.0), dice.within(-40.0, 40.0));
        let low = 191.0 - 14.0 * dice.next();
        let at = |t: f32| (foot + leans * t * t, low - high * t);
        let (l, dry) = (0.62 + 0.2 * k as f32 / 38.0 + dice.within(-0.1, 0.1), if dice.next() < 0.3 { 0.8 } else { 0.15 });
        for i in 0..8 {
            let (a, b) = (i as f32 / 8.0, (i + 1) as f32 / 8.0);
            c.stroke(at(a), at(b), [1.7 - 1.2 * a, 1.7 - 1.2 * b], [l * (0.6 + 0.4 * a), dry, 0.0], [l * (0.6 + 0.4 * b), dry, 0.0]);
        }
        if k % 5 == 0 {
            c.stroke(at(0.86), at(0.98), [2.7, 2.5], [0.34, 1.0, 0.0], [0.38, 1.0, 0.0]);
        }
    }
    c.done()
}

/// Leaves with three points that lie over each other like tiles on a wall.
fn ivy() -> Tile {
    let (mut c, mut dice) = (sheet(160, 160), Dice::at(163, 1.0, 1.0));
    for _ in 0..26 {
        let (way, long) = (dice.within(0.0, TAU), dice.within(30.0, 74.0));
        c.stroke((80.0, 80.0), (80.0 + way.cos() * long, 80.0 + way.sin() * long), [1.0, 0.5], [0.3, 0.5, 0.5], [0.3, 0.5, 0.5]);
    }
    for k in 0..430 {
        let (way, off) = (dice.within(0.0, TAU), dice.next().sqrt() * 68.0);
        let (x, y, size) = (80.0 + way.cos() * off, 80.0 + way.sin() * off, dice.within(4.5, 8.5));
        let (l, hangs) = (0.34 + 0.34 * k as f32 / 430.0 + dice.within(-0.08, 0.12), FRAC_PI_2 + dice.within(-0.6, 0.6));
        for (turn, by) in [(-0.95f32, 0.8f32), (0.95, 0.8), (0.0, 1.0)] {
            c.leaf((x, y), hangs + turn, size * by, size * 0.3, [l, 0.5 + 0.12 * turn, 0.6]);
        }
    }
    c.done()
}

/// Tall thin grass whose full heads hang over.
fn heads(seed: u64) -> Tile {
    let (mut c, mut dice) = (sheet(224, 224), Dice::at(164 + seed, 1.0, 1.0));
    for k in 0..52 {
        let stalk = k >= 30;
        let (foot, high) = (112.0 + (dice.next() + dice.next() - 1.0) * 62.0, if stalk { dice.within(150.0, 205.0) } else { dice.within(70.0, 150.0) });
        let leans = (foot - 112.0) * 0.6 + dice.within(-46.0, 46.0);
        let at = |t: f32| (foot + leans * t * t * t, 223.0 - high * (t - if stalk { 0.16 } else { 0.3 } * t.powi(6)));
        let (l, dry) = (dice.within(0.55, 0.85), if stalk { 0.8 } else { dice.within(0.1, 0.6) });
        for i in 0..12 {
            let (a, b) = (i as f32 / 12.0, (i + 1) as f32 / 12.0);
            let w = |t: f32| if stalk { 0.65 } else { 1.35 * (1.0 - t * t * 0.85) };
            c.stroke(at(a), at(b), [w(a), w(b)], [l * (0.45 + 0.55 * a), dry, 0.0], [l * (0.45 + 0.55 * b), dry, 0.0]);
        }
        if stalk {
            for i in 0..26 {
                let (x, y) = at(0.76 + 0.24 * i as f32 / 26.0);
                let way = (at(1.0).1 - at(0.9).1).atan2(at(1.0).0 - at(0.9).0) + if i % 2 == 0 { 0.55 } else { -0.55 };
                c.leaf((x, y), way, 7.5 * (1.15 - i as f32 / 40.0), 1.15, [l + dice.within(-0.02, 0.2), 1.0, 0.0]);
            }
        }
    }
    c.done()
}

/// The skin of a stem, all around it and so high as it is around: furrowed, ringed, smooth, or pale with dark scars. Here the second and third number of a
/// point are how it leans along the two sides, and its hue is what grows on it: moss below 128 and lichen above.
fn bark(kind: usize) -> Tile {
    const N: usize = 256;
    let round = |seed: u64, x: f32, y: f32, nx: i32, ny: i32| {
        let (x, y) = (x / N as f32 * nx as f32, y / N as f32 * ny as f32);
        let (ix, iy) = (x.floor() as i32, y.floor() as i32);
        let at = |a: i32, b: i32| (hash2(seed, (ix + a).rem_euclid(nx), (iy + b).rem_euclid(ny)) & 1023) as f32 / 1023.0;
        let (u, v) = (step(0.0, 1.0, x - ix as f32), step(0.0, 1.0, y - iy as f32));
        (at(0, 0) * (1.0 - u) + at(1, 0) * u) * (1.0 - v) + (at(0, 1) * (1.0 - u) + at(1, 1) * u) * v
    };
    // How high it stands out, and how light its stuff is there.
    let skin = |x: f32, y: f32| -> (f32, f32) {
        let (fine, grain) = (round(81, x, y, 110, 70), round(82, x, y, 24, 12));
        let knot = {
            // One knot or two, with rings about it.
            let off = |cx: f32, cy: f32, r: f32| { let d = |v: f32| (v + 128.0).rem_euclid(256.0) - 128.0; (d(x - cx).hypot(d(y - cy) * 0.7) + 5.0 * (grain - 0.5)) / r };
            off(60.0, 90.0, 17.0).min(off(190.0, 205.0, 12.0))
        };
        match kind {
            0 => {
                // Long plates with deep cracks between them, that run into each other.
                let bent = x + 26.0 * (round(83, x, y, 7, 5) - 0.5) + 9.0 * (round(84, x, y, 22, 14) - 0.5);
                let ridge = |seed: u64, n: i32, m: i32| (round(seed, bent.rem_euclid(N as f32), y, n, m) - 0.5).abs() * 2.0;
                let (a, b) = (ridge(85, 20, 4), ridge(86, 34, 9));
                let plate = (a * 1.9).min(1.0).min(0.35 + b * 1.6);
                let cross = step(0.06, 0.16, (round(87, x, y, 12, 26) - 0.5).abs());
                let high = plate.powf(0.7) * (0.75 + 0.25 * cross) + 0.18 * fine;
                let (high, tone) = (high, 0.30 + 0.62 * plate.powf(0.8) * (0.8 + 0.2 * cross) + 0.16 * (fine - 0.5) + 0.12 * (grain - 0.5));
                if knot < 1.0 { (high * 0.4 + 0.5 * (knot * 9.0).sin().abs() * knot, tone * (0.5 + 0.4 * knot)) } else if knot < 1.5 { (high + 0.5 * (1.5 - knot), tone) } else { (high, tone) }
            }
            1 => {
                let up = y / N as f32 * 11.0 + 0.55 * round(88, x, y, 4, 11) + 0.9 * round(89, x, y, 2, 3);
                let ring = up.rem_euclid(1.0);
                let scar = step(0.0, 0.1, ring) * step(0.3, 0.16, ring);
                let strings = round(90, x, y, 90, 7);
                (0.5 * step(0.0, 0.08, ring) * (1.0 - 0.6 * ring) + 0.16 * strings, 0.70 - 0.20 * (1.0 - step(0.0, 0.06, ring)) - 0.1 * scar + 0.24 * (strings - 0.5) + 0.12 * (grain - 0.5) - 0.14 * step(0.7, 0.85, round(91, x, y, 30, 5)))
            }
            2 => {
                let spot = step(0.44, 0.56, round(92, x, y, 9, 6));
                let wrinkle = step(0.8, 0.95, round(93, x, y, 8, 60));
                let t = 0.56 + 0.22 * spot + 0.12 * (fine - 0.5) - 0.14 * wrinkle;
                if knot < 1.0 { (0.3 * knot, t * (0.6 + 0.3 * knot)) } else { (0.1 * fine + 0.06 * spot - 0.14 * wrinkle, t) }
            }
            _ => {
                let scar = step(0.74, 0.8, round(94, x, y, 11, 44));
                (0.1 * fine - 0.25 * scar, 0.84 + 0.1 * (fine - 0.5) - 0.5 * scar - 0.2 * step(0.68, 0.78, round(95, x, y, 5, 7)))
            }
        }
    };
    let deep = [5.0, 4.0, 3.0, 3.0][kind.min(3)];
    let mut c = Canvas::new(N, N);
    let mut hue = vec![0.5f32; N * N];
    for x in 0..N {
        for y in 0..N {
            let (fx, fy) = (x as f32, y as f32);
            let ((h, l), (hx, _), (hy, _)) = (skin(fx, fy), skin(fx + 1.0, fy), skin(fx, fy + 1.0));
            c.lay(x as i32, y as i32, 1.0, [l, 0.5 - (hx - h) * deep * 0.5, 0.5 - (hy - h) * deep * 0.5]);
            let (moss, lichen) = (step(0.42, 0.75, round(96, fx, fy, 6, 6) * 0.7 + 0.3 * round(97, fx, fy, 40, 40)), step(0.70, 0.80, round(98, fx, fy, 15, 15) * 0.8 + 0.2 * round(99, fx, fy, 70, 70)));
            hue[x * N + y] = (0.5 - 0.5 * moss + 0.4 * lichen * (1.0 - moss)).clamp(0.0, 1.0);
        }
    }
    c.fine = Some(Fine { hue, dice: Dice::at(1, 1.0, 1.0) });
    c.fine_done()
}

#[cfg(test)]
mod tests {
    use super::super::plants::{tile, FINE_ONES};
    use super::*;

    /// What covers in the one covers in the other, but for the edges of leaves, and in the mean both are as light.
    #[test]
    fn a_fine_picture_covers_what_the_plain_one_covers() {
        for i in 0..35 {
            let (a, b) = (&tile(i).sizes[0], &tile(i + FINE_ONES).sizes[1]);
            assert_eq!((a.w, a.h), (b.w, b.h));
            let n = a.points.len() as f32;
            let mean = |s: &Size, k: usize| s.points.iter().map(|p| f32::from(p[k])).sum::<f32>() / n;
            let other = a.points.iter().zip(&b.points).filter(|(p, q)| p[0].abs_diff(q[0]) > 128).count() as f32 / n;
            // The feet of a tuft stand in a round and not on one line.
            assert!(other < if i < 14 { 0.03 } else { 0.10 } && (mean(a, 0) / mean(b, 0) - 1.0).abs() < 0.10, "{i}: {other} of it, covers {} and {}", mean(a, 0), mean(b, 0));
            assert!((mean(a, 1) / mean(a, 0) / (mean(b, 1) / mean(b, 0)) - 1.0).abs() < 0.04, "{i} is not as light: {} {}", mean(a, 1), mean(b, 1));
        }
    }
}
