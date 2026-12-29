//! People, the fallen, cars and things as true solids, with `close`: the line of sight of every point meets them where they are, so that they are
//! right from every side, from above and from below. What hides and what a round meets is not decided here (world.rs, green.rs); a figure only
//! fills the boxes that a round meets.

pub mod goods;
pub mod people;
pub mod solid;

use super::look::Style;
use super::view::{FRAME_H, FRAME_W};
use solid::{add, dot, lights, mul, sub, unit, Hit, Kind, Solid, V};

const H: usize = FRAME_H as usize;
/// Nearer than this a figure throws a shadow on itself and on the ground; farther there is only the dark at its feet.
const SHADOW_M: f32 = 30.0;
/// So far from its foot the shadow of somebody is still drawn.
const SHADOW_LONG: f32 = 4.0;

/// From where and through what one looks.
#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub eye: V,
    pub yaw: f32,
    pub focal: f32,
    pub horizon: f32,
    pub style: &'a Style,
}

impl Look<'_> {
    /// How far a place is before the eye, to its right, and above it.
    fn before(&self, p: V) -> V {
        let (s, c) = self.yaw.sin_cos();
        let d = sub(p, self.eye);
        [d[0] * s + d[2] * c, d[0] * c - d[2] * s, d[1]]
    }
}

/// A heap of solids that stands somewhere and looks somewhere.
#[derive(Clone, Debug)]
pub struct Model {
    pub at: V,
    pub yaw: f32,
    /// How much the ground rises a metre to its right and before it, for what lies on it.
    pub lean: [f32; 2],
    /// How the ground about it rises, also where it stands upright.
    pub ground: [f32; 2],
    pub all: Vec<Solid>,
    /// Dark places on the ground: from, to, how wide, how dark.
    pub dark: Vec<([f32; 2], [f32; 2], f32, f32)>,
    /// Where a shot leaves the rifle just now.
    pub flash: Option<V>,
    /// A line from its foot up, or along it from behind to before, on which the sun was asked for.
    pub stands: bool,
    pub open: [f32; 3],
    /// Nothing of it is seen below this height: the water.
    pub from_y: f32,
    tall: f32,
    /// A ball about all of it: its middle and the square of its size.
    round: (V, f32),
    /// Towards the sun, as it is in the model, and from its foot to the end of its shadow.
    sun: V,
    shadow: V,
    /// How far from its foot anything of it is dark on the ground.
    reach: f32,
    /// How far and how much to the right and above the ends of every solid are for the eye, and their thickness.
    seen: Vec<[[f32; 4]; 2]>,
    /// The upright lines of the picture on which there may be something of it.
    pub columns: Option<(f32, f32)>,
}

/// What one point of the picture shows of a model.
pub struct Dot {
    pub c: V,
    /// How much of the point it fills.
    pub fills: f32,
    /// How far away, over the ground.
    pub far: f32,
}

impl Model {
    pub fn new(at: V, yaw: f32, all: Vec<Solid>) -> Self {
        let tall = all.iter().flat_map(|s| s.ends).map(|(p, r)| p[1] + r).fold(0.1, f32::max);
        let mid = [0.0, tall / 2.0, 0.0];
        let round = all.iter().flat_map(|s| s.ends).map(|(p, r)| solid::len(sub(p, mid)) + r).fold(0.0, f32::max);
        Model { round: (mid, round * round), sun: [0.0, 1.0, 0.0], shadow: [0.0; 3], reach: 0.0, at, yaw, lean: [0.0; 2], ground: [0.0; 2], all, dark: Vec::new(), flash: None, stands: true, open: [1.0; 3], from_y: f32::NEG_INFINITY, tall, seen: Vec::new(), columns: None }
    }

    pub fn world(&self, p: V) -> V {
        let (s, c) = self.yaw.sin_cos();
        add(self.at, [p[0] * c + p[2] * s, p[1] + p[0] * self.lean[0] + p[2] * self.lean[1], p[2] * c - p[0] * s])
    }

    /// A way in the world as it is in the model.
    fn turn(&self, d: V) -> V {
        let (s, c) = self.yaw.sin_cos();
        let (x, z) = (d[0] * c - d[2] * s, d[0] * s + d[2] * c);
        [x, d[1] - x * self.lean[0] - z * self.lean[1], z]
    }

    /// Makes it ready to be looked at from here.
    pub fn seen_from(&mut self, look: &Look, sunny: &dyn Fn(V) -> f32) {
        self.sun = self.turn(look.style.sun);
        self.shadow = self.shadow_way(look.style);
        let dark = self.dark.iter().flat_map(|(a, b, wide, _)| [a[0].hypot(a[1]) + wide, b[0].hypot(b[1]) + wide]).fold(0.0, f32::max);
        self.reach = dark.max(SHADOW_LONG.min(solid::len(self.shadow) + self.round.1.sqrt()));
        self.seen = self.all.iter().map(|s| s.ends.map(|(p, r)| { let b = look.before(self.world(p)); [b[0], b[1], b[2], r] })).collect();
        let mut range: Option<(f32, f32)> = None;
        let mut takes = |far: f32, right: f32, r: f32| {
            if far + r < 0.12 {
                return;
            }
            let of = |right: f32| look_column(look, right / (far - r).max(0.1)).min(look_column(look, right / (far + r).max(0.1)));
            let to = |right: f32| look_column(look, right / (far - r).max(0.1)).max(look_column(look, right / (far + r).max(0.1)));
            let (a, b) = (of(right - r) - 1.0, to(right + r) + 1.0);
            range = Some(range.map_or((a, b), |(c, d)| (c.min(a), d.max(b))));
        };
        for e in self.seen.iter().flatten() {
            takes(e[0], e[1], e[3]);
        }
        if let Some(f) = self.flash {
            let b = look.before(self.world(f));
            takes(b[0], b[1], 0.5f32.max(b[0] * 3.0 / look.focal));
        }
        let foot = look.before(self.at);
        for (a, b, wide, _) in &self.dark {
            for p in [a, b] {
                let p = look.before(self.world([p[0], 0.0, p[1]]));
                takes(p[0], p[1], *wide);
            }
        }
        if foot[0] < SHADOW_M {
            let tip = look.before(add(self.at, self.shadow));
            takes(tip[0], tip[1], 0.4);
        }
        let last = FRAME_W as f32 - 1.0;
        self.columns = range.filter(|(a, b)| *b >= 0.0 && *a <= last).map(|(a, b)| (a.max(0.0), b.min(last)));
        if self.columns.is_some() {
            let asked = |t: f32| sunny(self.world(if self.stands { [0.0, t * self.tall + 0.02, 0.0] } else { [0.0, self.tall * 0.7, (t - 0.5) * 2.0 * self.long()] }));
            // What is small lies in the sun or does not.
            self.open = if self.tall < 0.5 && self.long() < 0.6 { [asked(0.9); 3] } else { [0.05, 0.5, 0.95].map(asked) };
        }
    }

    fn long(&self) -> f32 {
        self.all.iter().flat_map(|s| s.ends).map(|(p, _)| p[2].abs()).fold(0.1, f32::max)
    }

    /// From its foot to the end of its shadow.
    fn shadow_way(&self, style: &Style) -> V {
        let flat = style.sun[0].hypot(style.sun[2]).max(1e-3);
        let far = (self.tall * flat / style.sun[1].max(0.05)).min(SHADOW_LONG);
        [-style.sun[0] / flat * far, 0.0, -style.sun[2] / flat * far]
    }

    fn meets(&self, o: V, d: V) -> bool {
        solid::near_line(self.round, o, d) && self.all.iter().any(|s| s.may_meet(o, d) && s.meets(o, d).is_some())
    }

    /// Where a line from the eye along `d` comes to the ground it stands on, as a part of `d`.
    pub fn on_ground(&self, eye: V, d: V) -> f32 {
        let (s, c) = self.yaw.sin_cos();
        let e = sub(eye, self.at);
        let rises = |v: V| (v[0] * c - v[2] * s) * self.ground[0] + (v[0] * s + v[2] * c) * self.ground[1];
        (rises(e) - e[1]) / (d[1] - rises(d)).min(-1e-4)
    }

    /// What the light of a place on the ground is multiplied by: it is dark at the feet and in the shadow of the figure.
    pub fn darkens(&self, style: &Style, p: V, far: f32) -> V {
        let d = sub(p, self.at);
        if d[0].abs() > self.reach || d[2].abs() > self.reach {
            return [1.0; 3];
        }
        let on = self.turn(d);
        let q = on;
        let q = [q[0], q[1] + q[0] * (self.lean[0] - self.ground[0]) + q[2] * (self.lean[1] - self.ground[1]), q[2]];
        if q[1].abs() > 0.45 {
            return [1.0; 3];
        }
        let mut left = 1.0;
        for (a, b, wide, dark) in &self.dark {
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[2] - a[1]]);
            let t = ((u[0] * v[0] + u[1] * v[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-6)).clamp(0.0, 1.0);
            let off = (v[0] - u[0] * t).hypot(v[1] - u[1] * t) / wide;
            if off < 1.0 {
                left *= 1.0 - dark * (1.0 - off * off).powi(2);
            }
        }
        // Weaker with the distance until it is gone, so that nothing springs up.
        let near = ((SHADOW_M - far) / 8.0).clamp(0.0, 1.0) * self.open[0];
        let along = d[0] * self.shadow[0] + d[2] * self.shadow[2];
        let mut light = [left; 3];
        if near > 0.0 && along > -0.8 && d[0].hypot(d[2]) < SHADOW_LONG && self.meets(add(on, [0.0, 0.01, 0.0]), self.sun) {
            let (sun, none) = (style.light([0.0, 1.0, 0.0], 1.0), style.light([0.0, 1.0, 0.0], 0.0));
            light = [0, 1, 2].map(|k| left * (1.0 - near * 0.9 * (1.0 - none[k] / sun[k].max(1e-3))));
        }
        light
    }

    /// One upright line of the picture. `hidden`: whether something lies before a point of this line at this distance.
    pub fn draw(&self, look: &Look, x: usize, hidden: &dyn Fn(usize, f32) -> bool, put: &mut dyn FnMut(usize, Dot)) {
        let slope = look_slope(look, x as f32 + 0.5);
        let wide = (1.0 + slope * slope).sqrt();
        let mut there: Vec<(u32, f32, f32)> = Vec::with_capacity(24);
        let (mut top, mut low, mut nearest) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY);
        for (i, ends) in self.seen.iter().enumerate() {
            let r = ends.map(|e| e[3] * wide + e[0].max(0.0) / look.focal);
            let off = ends.map(|e| e[1] - slope * e[0]);
            if (off[0] - r[0]).min(off[1] - r[1]) > 0.0 || (off[0] + r[0]).max(off[1] + r[1]) < 0.0 || (ends[0][0] + r[0]).max(ends[1][0] + r[1]) < 0.12 {
                continue;
            }
            let (mut a, mut b) = (f32::INFINITY, f32::NEG_INFINITY);
            for e in ends {
                let (far, r) = (e[0], e[3] * 1.05);
                nearest = nearest.min(far - r);
                if far - r < 0.15 {
                    (a, b) = (0.0, H as f32);
                    break;
                }
                let row = |h: f32, f: f32| look.horizon - look.focal * h / f;
                a = a.min(row(e[2] + r, far - r).min(row(e[2] + r, far + r)) - 1.0);
                b = b.max(row(e[2] - r, far - r).max(row(e[2] - r, far + r)) + 1.0);
            }
            there.push((i as u32, a, b));
            (top, low) = (top.min(a), low.max(b));
        }
        let (sy, cy) = look.yaw.sin_cos();
        // Lines begin close before it: the rounding of numbers grows with the way.
        let begin = (nearest - 0.5).max(0.1);
        let eye = self.turn(sub(look.eye, self.at));
        let samples: &[(f32, f32)] = match begin {
            m if m < 7.0 => &[(-0.25, -0.25), (0.25, 0.25), (0.25, -0.25), (-0.25, 0.25)],
            m if m < 25.0 => &[(-0.375, -0.125), (0.125, -0.375), (0.375, 0.125), (-0.125, 0.375)],
            _ => &[(-0.44, -0.19), (0.06, -0.44), (0.31, -0.31), (-0.19, -0.06), (0.44, 0.06), (0.19, 0.19), (-0.31, 0.31), (-0.06, 0.44)],
        };
        let mut now: Vec<u32> = Vec::with_capacity(24);
        for y in top.max(0.0) as usize..(low.max(0.0) as usize + 1).min(H) {
            now.clear();
            now.extend(there.iter().filter(|(_, a, b)| *a <= y as f32 + 0.5 && *b >= y as f32 + 0.5).map(|t| t.0));
            if now.is_empty() {
                continue;
            }
            let mut met: [Option<(u32, Hit, V, V)>; 8] = [None; 8];
            let mut asked = 0;
            for (k, (sx, sz)) in samples.iter().enumerate() {
                let slope = look_slope(look, x as f32 + 0.5 + sx);
                let d = [sy + cy * slope, (look.horizon - (y as f32 + 0.5 + sz)) / look.focal, cy - sy * slope];
                let way = self.turn(d);
                let o = add(eye, mul(way, begin));
                let mut best: Option<(u32, Hit)> = None;
                for &i in &now {
                    if let Some(h) = self.all[i as usize].meets(o, way) {
                        if best.is_none_or(|b| h.t < b.1.t) {
                            best = Some((i, h));
                        }
                    }
                }
                met[k] = best.map(|(i, h)| (i, h, add(o, mul(way, h.t)), d)).filter(|m| self.from_y == f32::NEG_INFINITY || self.world(m.2)[1] > self.from_y);
                asked = k + 1;
                // Near by, two that say the same are enough.
                if k == 1 && samples.len() == 4 && begin < 7.0 {
                    let same = match (&met[0], &met[1]) {
                        (None, None) => true,
                        (Some(a), Some(b)) => a.0 == b.0 && dot(self.all[a.0 as usize].normal(&a.1), self.all[b.0 as usize].normal(&b.1)) > 0.9,
                        _ => false,
                    };
                    if same {
                        break;
                    }
                }
            }
            let hits = met[..asked].iter().flatten().count();
            if hits == 0 {
                continue;
            }
            let far = met[..asked].iter().flatten().map(|m| begin + m.1.t).sum::<f32>() / hits as f32;
            if hidden(y, far * wide) {
                continue;
            }
            let looks = if asked == 2 { &met[..1] } else { &met[..asked] };
            let (mut c, mut n) = ([0.0; 3], 0.0);
            for (i, h, at, d) in looks.iter().flatten().copied().chain(if asked == 2 && met[0].is_none() { met[1] } else { None }) {
                c = add(c, self.colour(look, i, &h, at, d, far));
                n += 1.0;
            }
            put(y, Dot { c: mul(c, 1.0 / n), fills: hits as f32 / asked as f32, far: far * wide });
        }
        if let Some(f) = self.flash {
            self.star(look, x, look.before(self.world(f)), hidden, put);
        }
    }

    fn colour(&self, look: &Look, i: u32, h: &Hit, at: V, d: V, far: f32) -> V {
        let s = &self.all[i as usize];
        let (c, n, gloss) = solid::skin(s, h, at, far / look.focal);
        // How much of the sun reaches this part of it: read off a line of three places.
        let along = if self.stands { at[1] / self.tall } else { at[2] / self.long() * 0.5 + 0.5 }.clamp(0.0, 1.0) * 2.0;
        let k = (along as usize).min(1);
        let mut open = self.open[k] + (self.open[k + 1] - self.open[k]) * (along - k as f32);
        let sun = self.sun;
        let bare = s.normal(h);
        if open > 0.0 && far < SHADOW_M && dot(bare, sun) > 0.0 {
            let o = add(at, mul(bare, 0.012));
            if self.all.iter().enumerate().any(|(j, s)| j as u32 != i && s.may_meet(o, sun) && s.meets(o, sun).is_some()) {
                open *= 1.0 - ((SHADOW_M - far) / 8.0).clamp(0.0, 1.0) * 0.9;
            }
        } else if far >= SHADOW_M {
            open *= 0.85;
        }
        // What looks inwards or down near the ground gets less of the sky.
        let out = at[0].hypot(at[2]).max(1e-3);
        let inward = if self.stands { ((at[0] * bare[0] + at[2] * bare[2]) / out).min(0.0) } else { 0.0 };
        let shut = (1.0 + 0.4 * inward) * (0.72 + 0.28 * (at[1] / 0.35).clamp(0.0, 1.0).max(bare[1])) * (1.0 + 0.2 * bare[1].min(0.0));
        let (sy, cy) = self.yaw.sin_cos();
        // The ground leans, and what stands on it with it.
        let up = [n[0] - n[1] * self.lean[0], n[1], n[2] - n[1] * self.lean[1]];
        let n = unit([up[0] * cy + up[2] * sy, up[1], up[2] * cy - up[0] * sy]);
        lights(look.style, s.paint.kind, c, n, gloss, open, shut, unit(mul(d, -1.0)))
    }

    /// The fire before a muzzle: a small star, and a glow about it.
    fn star(&self, look: &Look, x: usize, at: V, hidden: &dyn Fn(usize, f32) -> bool, put: &mut dyn FnMut(usize, Dot)) {
        if at[0] < 0.2 {
            return;
        }
        let (cx, cy) = (look_column(look, at[1] / at[0]), look.horizon - look.focal * at[2] / at[0]);
        let size = (look.focal * 0.3 / at[0]).max(2.2);
        let off = (x as f32 + 0.5 - cx) / size;
        let spin = self.at[0] * 7.0 + self.at[2] * 5.0;
        for y in (cy - size * 1.6).max(0.0) as usize..((cy + size * 1.6).max(0.0) as usize).min(H) {
            let v = (y as f32 + 0.5 - cy) / size;
            let r = off.hypot(v);
            let ray = (v.atan2(off) * 2.5 + spin).cos().abs().powi(6);
            let core = (1.0 - r / (0.32 + 0.68 * ray)).clamp(0.0, 1.0);
            let glow = (1.0 - r / 1.6).clamp(0.0, 1.0).powi(2) * 0.45;
            let fills = (core * 2.2).min(1.0).max(glow);
            if fills > 0.02 && !hidden(y, at[0]) {
                put(y, Dot { c: solid::lerp([255.0, 170.0, 70.0], [255.0, 246.0, 206.0], (core * 2.0).min(1.0)), fills, far: f32::NAN });
            }
        }
    }

    /// Whether one of its solids is of this kind, for tests.
    pub fn has(&self, kind: Kind) -> bool {
        self.all.iter().any(|s| s.paint.kind == kind)
    }

    /// Whether a line in the world meets it, and how far from its beginning.
    pub fn first(&self, o: V, d: V) -> Option<f32> {
        let (o, d) = (self.turn(sub(o, self.at)), self.turn(d));
        self.all.iter().filter_map(|s| s.meets(o, d)).map(|h| h.t).min_by(f32::total_cmp)
    }
}

fn look_slope(look: &Look, column: f32) -> f32 {
    (column - FRAME_W as f32 / 2.0) / look.focal
}

fn look_column(look: &Look, slope: f32) -> f32 {
    FRAME_W as f32 / 2.0 + look.focal * slope
}

#[cfg(test)]
mod tests {
    use super::super::view::View;
    use super::super::{Battle, BattleConfig};
    use sandbox_world::rng::Rng;

    /// As the pictures of `green` show him, so many points of him have to be there with `close`: who is hidden stays hidden and who is seen is seen.
    #[test]
    fn who_is_hidden_or_seen_stays_so() {
        let mut dice = Rng::new(77);
        let (mut both, mut seen, mut hidden, mut sum) = (0, 0, 0, [0u32; 2]);
        for seed in 0..6 {
            let mut game = Battle::new(seed, BattleConfig { size_m: 400.0, bots: 1, green: true, ..BattleConfig::default() });
            for _ in 0..60 {
                let (x, z, way, far) = (dice.range_f32(40.0, 360.0), dice.range_f32(40.0, 360.0), dice.range_f32(-3.1, 3.1), dice.range_f32(4.0, 45.0));
                let (tx, tz) = (x + way.sin() * far, z + way.cos() * far);
                if !(10.0..390.0).contains(&tx) || !(10.0..390.0).contains(&tz) || !game.free(x, z) || !game.free(tx, tz) || game.land.height(x, z) < 0.7 || game.land.height(tx, tz) < 0.7 {
                    continue;
                }
                game.set_down(x, z, way);
                let y = game.land.height(tx, tz);
                let him = &mut game.fighters[1];
                (him.x, him.y, him.z, him.yaw, him.stance, him.armed) = (tx, y, tz, dice.range_f32(-3.1, 3.1), dice.below(3) as usize, true);
                let points = |game: &mut Battle, close: bool| {
                    game.config.close = close;
                    View::of(game).shown().iter().find(|s| s.0 == 1).map_or(0, |s| s.1)
                };
                let (flat, true_shape) = (points(&mut game, false), points(&mut game, true));
                let whole = (game.focal() / far).powi(2) * 0.36 * [1.7f32, 1.2, 0.5][game.fighters[1].stance];
                (sum[0], sum[1]) = (sum[0] + flat, sum[1] + true_shape);
                if flat == 0 && true_shape as f32 > whole * 0.12 {
                    seen += 1;
                }
                if true_shape == 0 && flat as f32 > whole * 0.12 {
                    hidden += 1;
                }
                both += 1;
            }
        }
        println!("{both} places: {seen} only seen as a true shape, {hidden} only flat, points flat {} and true {}", sum[0], sum[1]);
        assert!(both > 120 && seen <= both / 60 && hidden <= both / 60, "{both} places, {seen} only seen as a true shape, {hidden} only flat");
        let part = sum[1] as f32 / sum[0] as f32;
        assert!((0.75..1.35).contains(&part), "{part}");
    }

    #[test]
    fn a_picture_is_the_same_twice_and_differs_from_the_flat_one() {
        let mut game = Battle::new(4, BattleConfig { size_m: 300.0, bots: 20, close: true, green: true, ..BattleConfig::default() });
        let (x, z) = (game.fighters[0].x, game.fighters[0].z);
        for i in 1..12 {
            (game.fighters[i].x, game.fighters[i].z) = (x + (i as f32 * 2.0).sin() * (3.0 + i as f32), z + (i as f32 * 2.0).cos() * (3.0 + i as f32));
            game.fighters[i].y = game.land.surface(game.fighters[i].x, game.fighters[i].z);
            game.fighters[i].flash_left = (i % 3) as u32;
        }
        let a = game.frame();
        assert!(a.rgb == game.clone().frame().rgb);
        game.config.close = false;
        assert!(a.rgb != game.frame().rgb);
    }
}
