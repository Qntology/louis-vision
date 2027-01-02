//! People, the fallen, cars and things as true solids, with `close`: the line of sight of every point meets them where they are, so that they are
//! right from every side, from above and from below. What hides and what a round meets is not decided here (world.rs, green.rs); a figure only
//! fills the boxes that a round meets.

pub mod armour;
pub mod finish;
pub mod fittings;
pub mod flight;
pub mod form;
pub mod gloves;
pub mod goods;
pub mod gun_bodies;
#[cfg(test)]
mod hands_look;
pub mod gun_parts;
pub mod people;
pub mod reloads;
pub mod rig;
pub mod persons;
pub mod rifles;
pub mod stuff;
pub mod things;
pub mod solid;
pub mod wares;

use super::look::Style;
use super::view::{FRAME_H, FRAME_W};
use solid::{add, dot, len, lights, mul, sub, unit, Hit, Kind, Solid, V};

const H: usize = FRAME_H as usize;
/// Nearer than this a figure throws a shadow on itself and on the ground; farther there is only the dark at its feet.
const SHADOW_M: f32 = 30.0;
/// So far from its foot the shadow of somebody is still drawn; over its last part it fades.
const SHADOW_LONG: f32 = 6.0;
const FADES: f32 = 1.8;
/// Grass about its foot stands up to so high, and its shadow falls on it.
const ON_GRASS: f32 = 0.45;

/// A dark place on the ground where something touches it or stands over it.
#[derive(Clone, Copy, Debug)]
pub struct Dark {
    pub from: [f32; 2],
    pub to: [f32; 2],
    /// How far it reaches from the line between the two, and over how much of that it fades.
    pub wide: f32,
    pub soft: f32,
    pub deep: f32,
}

pub fn dark(from: [f32; 2], to: [f32; 2], wide: f32, soft: f32, deep: f32) -> Dark {
    Dark { from, to, wide, soft, deep }
}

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

/// How it looks from the sun, once a picture: a net on the ground that lies along its shadow, and how far up the line from every knot to the sun its
/// skin is. What lies further down that line is in its shadow, be it the ground or a part of itself. Between the knots the edge is soft.
#[derive(Clone, Debug, Default)]
struct Cast {
    /// The way of the shadow over the ground, in the model, and where the net begins along it and aside.
    way: [f32; 2],
    from: [f32; 2],
    step: f32,
    n: [usize; 2],
    skin: Vec<f32>,
}

impl Cast {
    /// How dark it is `up` metres along the line of the sun from this place on the ground.
    fn at(&self, x: f32, z: f32, up: f32) -> f32 {
        let (a, b) = ((x * self.way[0] + z * self.way[1] - self.from[0]) / self.step, (z * self.way[0] - x * self.way[1] - self.from[1]) / self.step);
        if a < 0.0 || b < 0.0 || a >= self.n[0] as f32 - 1.0 || b >= self.n[1] as f32 - 1.0 {
            return 0.0;
        }
        let (i, j) = (a as usize, b as usize);
        let (u, v) = (a - i as f32, b - j as f32);
        let k = j * self.n[0] + i;
        let dark = |k: usize| f32::from(u8::from(self.skin[k] > up));
        (dark(k) * (1.0 - u) + dark(k + 1) * u) * (1.0 - v) + (dark(k + self.n[0]) * (1.0 - u) + dark(k + self.n[0] + 1) * u) * v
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
    pub dark: Vec<Dark>,
    /// Where a shot leaves the rifle just now.
    pub flash: Option<V>,
    /// A line from its foot up, or along it from behind to before, on which the sun was asked for.
    pub stands: bool,
    pub open: [f32; 3],
    /// Nothing of it is seen below this height: the water.
    pub from_y: f32,
    /// How much of it is there: less than all where it is about to be too far to be drawn, so that it does not vanish at once.
    pub fade: f32,
    pub(super) tall: f32,
    /// A ball about all of it: its middle and the square of its size.
    round: (V, f32),
    /// Towards the sun, as it is in the model, and from its foot to the end of its shadow.
    sun: V,
    shadow: V,
    /// How far from its foot the ground is dark because it touches it.
    reach: f32,
    /// The way of its shadow in the world, one long, and how long it is.
    strip: V,
    /// How far and how much to the right and above the ends of every solid are for the eye, and their thickness.
    seen: Vec<[[f32; 4]; 2]>,
    /// The solids from near to far, each with how far before the eye it begins: what begins behind a hit is not asked.
    order: Vec<(u32, f32)>,
    /// The upright lines of the picture on which there may be something of it.
    pub columns: Option<(f32, f32)>,
    /// The rows between which the ground may be dark because of it.
    pub rows: (usize, usize),
    /// The larger solids, which throw its shadow: a ball about a few that lie together, and their numbers.
    casts: Vec<((V, f32), Vec<u32>)>,
    /// Made when a point that is seen first asks for it: who is hidden costs nothing.
    cast: std::sync::OnceLock<Cast>,
    /// Its reach over the ground, and the size of a point of the picture there. 0: it is too far to throw a shadow.
    net: (f32, f32),
    /// What the light on level ground is multiplied by where the sun does not come.
    shade: V,
    /// The sine and cosine of its yaw.
    turned: (f32, f32),
    /// It is drawn in detail (stuff.rs), and these balls of it keep the light of the sky from what is near them.
    detailed: bool,
    shades: Vec<(V, f32)>,
    /// The middle of his head and its right, up and fore, if it has a face.
    pub(super) face: Option<(V, [V; 3])>,
}

/// What one point of the picture shows of a model.
pub struct Dot {
    pub c: V,
    /// How much of the point it fills.
    pub fills: f32,
    /// How far away, over the ground.
    pub far: f32,
    /// All of it is somebody's face.
    pub face: bool,
}

impl Model {
    pub fn new(at: V, yaw: f32, all: Vec<Solid>) -> Self {
        let tall = all.iter().flat_map(|s| s.ends).map(|(p, r)| p[1] + r).fold(0.1, f32::max);
        let mid = [0.0, tall / 2.0, 0.0];
        let round = all.iter().flat_map(|s| s.ends).map(|(p, r)| solid::len(sub(p, mid)) + r).fold(0.0, f32::max);
        // Those that follow each other in the heap lie together: four to a ball.
        let large: Vec<u32> = (0..all.len() as u32).filter(|i| !all[*i as usize].fine).collect();
        let casts = large.chunks(4).map(|some| {
            let ends = || some.iter().flat_map(|i| all[*i as usize].ends);
            let mid = mul(ends().fold([0.0; 3], |sum, (p, _)| add(sum, p)), 0.5 / some.len() as f32);
            let r = ends().map(|(p, r)| solid::len(sub(p, mid)) + r).fold(0.0, f32::max);
            ((mid, r * r), some.to_vec())
        }).collect();
        Model { rows: (0, 0), casts, cast: std::sync::OnceLock::new(), net: (0.0, 0.0), shade: [1.0; 3], turned: yaw.sin_cos(), detailed: false, shades: Vec::new(), face: None, round: (mid, round * round), sun: [0.0, 1.0, 0.0], shadow: [0.0; 3], reach: 0.0, strip: [0.0; 3], at, yaw, lean: [0.0; 2], ground: [0.0; 2], all, dark: Vec::new(), flash: None, stands: true, open: [1.0; 3], from_y: f32::NEG_INFINITY, fade: 1.0, tall, seen: Vec::new(), order: Vec::new(), columns: None }
    }

    /// From now on its light is that of stuff.rs.
    pub(super) fn in_detail(&mut self, shades: Vec<(V, f32)>) {
        (self.detailed, self.shades) = (true, shades);
    }

    pub(super) fn is_detailed(&self) -> bool {
        self.detailed
    }

    /// Whether a place on this solid is skin of a face: what is bare between helmet and collar, and before the ears.
    pub(super) fn is_face(&self, i: u32, at: V) -> bool {
        let Some((o, axes)) = &self.face else { return false };
        let v = sub(at, *o);
        match self.all[i as usize].paint.kind {
            Kind::Face => dot(v, axes[2]) > -0.045,
            Kind::Skin => dot(v, v) < 0.17 * 0.17 && dot(v, axes[2]) > -0.05,
            _ => false,
        }
    }

    pub fn world(&self, p: V) -> V {
        let (s, c) = self.turned;
        add(self.at, [p[0] * c + p[2] * s, p[1] + p[0] * self.lean[0] + p[2] * self.lean[1], p[2] * c - p[0] * s])
    }

    /// The middle of his head in the world, if his face can be seen from there: before him, or from a side as far as the ear.
    pub(crate) fn shows_face_to(&self, from: V) -> Option<V> {
        let (head, axes) = self.face.as_ref()?;
        let (at, before) = (self.world(*head), self.world(add(*head, axes[2])));
        let (to, looks) = (sub(from, at), sub(before, at));
        (dot(to, looks) > -0.34 * len(to)).then_some(at)
    }

    /// A way in the world as it is in the model.
    pub(super) fn turn(&self, d: V) -> V {
        let (s, c) = self.turned;
        let (x, z) = (d[0] * c - d[2] * s, d[0] * s + d[2] * c);
        [x, d[1] - x * self.lean[0] - z * self.lean[1], z]
    }

    /// Makes it ready to be looked at from here.
    pub fn seen_from(&mut self, look: &Look, sunny: &dyn Fn(V) -> f32) {
        self.sun = self.turn(look.style.sun);
        self.shadow = self.shadow_way(look.style);
        let dark = self.dark.iter().flat_map(|d| [d.from[0].hypot(d.from[1]) + d.wide, d.to[0].hypot(d.to[1]) + d.wide]).fold(0.0, f32::max);
        // How far it reaches from its foot over the ground.
        let girth = self.all.iter().flat_map(|s| s.ends).map(|(p, r)| p[0].hypot(p[2]) + r).fold(0.0, f32::max);
        let foot = look.before(self.at);
        let throws = foot[0].hypot(foot[1]) < SHADOW_M && self.from_y == f32::NEG_INFINITY;
        self.reach = if throws { dark.max(girth) } else { dark };
        let long = solid::len(self.shadow);
        self.strip = [self.shadow[0] / long.max(1e-3), self.shadow[2] / long.max(1e-3), long + ON_GRASS * long / self.tall];
        self.seen = self.all.iter().map(|s| s.ends.map(|(p, r)| { let b = look.before(self.world(p)); [b[0], b[1], b[2], r] })).collect();
        self.order = self.seen.iter().enumerate().map(|(i, [a, b])| (i as u32, (a[0] - a[3]).min(b[0] - b[3]))).collect();
        self.order.sort_by(|a, b| a.1.total_cmp(&b.1));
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
        let mut ground: Vec<(V, f32)> = Vec::with_capacity(2 * self.dark.len() + 2);
        for d in &self.dark {
            ground.extend([d.from, d.to].map(|p| (look.before(self.world([p[0], 0.0, p[1]])), d.wide)));
        }
        if throws {
            ground.extend([(foot, girth), (look.before(add(self.at, self.shadow)), girth)]);
        }
        let (mut top, mut low) = (H as f32, 0.0f32);
        for (p, r) in &ground {
            takes(p[0], p[1], *r);
            if p[0] + r < 0.12 {
                continue;
            }
            for far in [(p[0] - r).max(0.12), p[0] + r] {
                let row = |h: f32| look.horizon - look.focal * h / far;
                let slack = 0.1 + 0.6 * r;
                (top, low) = (top.min(row(p[2] + ON_GRASS + slack)), low.max(row(p[2] - slack)));
            }
        }
        self.rows = (top.max(0.0) as usize, (low.max(0.0) as usize + 1).min(H));
        let last = FRAME_W as f32 - 1.0;
        self.columns = range.filter(|(a, b)| *b >= 0.0 && *a <= last).map(|(a, b)| (a.max(0.0), b.min(last)));
        if self.columns.is_some() {
            let asked = |t: f32| sunny(self.world(if self.stands { [0.0, t * self.tall + 0.02, 0.0] } else { [0.0, self.tall * 0.7, (t - 0.5) * 2.0 * self.long()] }));
            // What is small lies in the sun or does not.
            self.open = if self.tall < 0.5 && self.long() < 0.6 { [asked(0.9); 3] } else { [0.05, 0.5, 0.95].map(asked) };
            if throws && self.open[0] > 0.0 {
                let (sun, none) = (look.style.light([0.0, 1.0, 0.0], 1.0), look.style.light([0.0, 1.0, 0.0], 0.0));
                self.shade = [0, 1, 2].map(|k| none[k] / sun[k].max(1e-3));
                self.net = (girth, foot[0].hypot(foot[1]) / look.focal);
            }
        }
    }

    /// Looks at it from the sun.
    fn throw(&self) -> Cast {
        let (girth, point) = self.net;
        let sun = self.sun;
        let flat = sun[0].hypot(sun[2]).max(1e-3);
        let way = [-sun[0] / flat, -sun[2] / flat];
        // All of it, also where the shadow on the ground has faded.
        let long = (self.tall * flat / sun[1].max(0.05)).min(12.0) + 2.0 * girth;
        let step = (1.3 * point).clamp(0.012, 0.09).max((long * 2.0 * girth / 9000.0).sqrt());
        let n = [(long / step) as usize + 2, (2.0 * girth / step) as usize + 2];
        let from = [-girth, -girth];
        let rises = [self.ground[0] - self.lean[0], self.ground[1] - self.lean[1]];
        let mut skin = vec![f32::NEG_INFINITY; n[0] * n[1]];
        // Looked down from above the highest part of it.
        let high = (self.tall + 0.1 + girth * (rises[0].abs() + rises[1].abs())) / self.falls();
        let back = mul(sun, -1.0);
        for (k, skin) in skin.iter_mut().enumerate() {
            let (a, b) = (from[0] + (k % n[0]) as f32 * step, from[1] + (k / n[0]) as f32 * step);
            let (x, z) = (a * way[0] - b * way[1], a * way[1] + b * way[0]);
            if let Some(t) = self.nearest(add([x, x * rises[0] + z * rises[1], z], mul(sun, high)), back) {
                *skin = high - t;
            }
        }
        Cast { way, from, step, n, skin }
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

    /// Where a line first meets one of the larger solids.
    fn nearest(&self, o: V, d: V) -> Option<f32> {
        if !solid::near_line(self.round, o, d) {
            return None;
        }
        let near = self.casts.iter().filter(|(ball, _)| solid::near_line(*ball, o, d)).flat_map(|(_, some)| some.iter().map(|i| &self.all[*i as usize]));
        near.filter(|s| s.may_meet(o, d)).filter_map(|s| s.meets(o, d)).map(|h| h.t).min_by(f32::total_cmp)
    }

    /// How fast a line to the sun leaves the ground on which it stands.
    fn falls(&self) -> f32 {
        (self.sun[1] - self.sun[0] * (self.ground[0] - self.lean[0]) - self.sun[2] * (self.ground[1] - self.lean[1])).max(0.05)
    }

    /// How dark its own shadow makes a place in the model that lies so high above the ground. `slack`: what is nearer than this on the line of the sun
    /// does not count.
    fn shaded(&self, q: V, high: f32, slack: f32) -> f32 {
        if self.net.0 == 0.0 {
            return 0.0;
        }
        let up = high / self.falls();
        self.cast.get_or_init(|| self.throw()).at(q[0] - self.sun[0] * up, q[2] - self.sun[2] * up, up + slack)
    }

    /// Where a line from the eye along `d` comes to the ground it stands on, as a part of `d`.
    pub fn on_ground(&self, eye: V, d: V) -> f32 {
        let (s, c) = self.turned;
        let e = sub(eye, self.at);
        let rises = |v: V| (v[0] * c - v[2] * s) * self.ground[0] + (v[0] * s + v[2] * c) * self.ground[1];
        (rises(e) - e[1]) / (d[1] - rises(d)).min(-1e-4)
    }

    /// Whether a place, known to `about` metres, is so near that the ground there may be dark because of it.
    pub fn may_darken(&self, x: f32, z: f32, about: f32) -> bool {
        let (x, z) = (x - self.at[0], z - self.at[2]);
        let near = self.reach + about;
        if x * x + z * z < near * near {
            return true;
        }
        // Only the strip in which its shadow lies.
        let (along, aside) = (x * self.strip[0] + z * self.strip[1], x * self.strip[1] - z * self.strip[0]);
        let wide = self.net.0 + about;
        self.net.0 > 0.0 && aside.abs() < wide && along > 0.0 && along < self.strip[2] + wide
    }

    /// What the light of a place on the ground is multiplied by: it is dark at the feet and in the shadow of the figure.
    pub fn darkens(&self, p: V, far: f32) -> V {
        let d = sub(p, self.at);
        let q = self.turn(d);
        let q = [q[0], q[1] + q[0] * (self.lean[0] - self.ground[0]) + q[2] * (self.lean[1] - self.ground[1]), q[2]];
        if q[1].abs() > ON_GRASS {
            return [1.0; 3];
        }
        let mut left = 1.0;
        for k in &self.dark {
            let (a, b) = (k.from, k.to);
            let (u, v) = ([b[0] - a[0], b[1] - a[1]], [q[0] - a[0], q[2] - a[1]]);
            let t = ((u[0] * v[0] + u[1] * v[1]) / (u[0] * u[0] + u[1] * u[1]).max(1e-6)).clamp(0.0, 1.0);
            let off = (v[0] - u[0] * t).powi(2) + (v[1] - u[1] * t).powi(2);
            if off > k.wide * k.wide {
                continue;
            }
            let inside = ((k.wide - off.sqrt()) / k.soft).clamp(0.0, 1.0);
            left *= 1.0 - k.deep * inside * inside * (3.0 - 2.0 * inside);
        }
        if far > SHADOW_M {
            return [left; 3];
        }
        // What stands above the ground, a blade of grass, has the shadow of its own height.
        let falls = self.shaded(q, q[1], 0.02);
        if falls == 0.0 {
            return [left; 3];
        }
        // Weaker with the distance until it is gone, so that nothing springs up.
        let dark = falls * 0.9 * ((SHADOW_M - far) / 8.0).clamp(0.0, 1.0) * self.open[0] * ((SHADOW_LONG - d[0].hypot(d[2])) / FADES).clamp(0.0, 1.0);
        self.shade.map(|k| left * (1.0 - dark * (1.0 - k)))
    }

    /// One upright line of the picture. `hidden`: whether something lies before a point of this line at this distance.
    pub fn draw(&self, look: &Look, x: usize, hidden: &dyn Fn(usize, f32) -> bool, put: &mut dyn FnMut(usize, Dot)) {
        let slope = look_slope(look, x as f32 + 0.5);
        let wide = (1.0 + slope * slope).sqrt();
        let mut there: Vec<(u32, f32, f32, f32)> = Vec::with_capacity(24);
        let (mut top, mut low, mut nearest) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY);
        for &(i, from) in &self.order {
            let ends = &self.seen[i as usize];
            let r = ends.map(|e| e[3] * wide + e[0].max(0.0) / look.focal);
            let off = ends.map(|e| e[1] - slope * e[0]);
            if (off[0] - r[0]).min(off[1] - r[1]) > 0.0 || (off[0] + r[0]).max(off[1] + r[1]) < 0.0 || (ends[0][0] + r[0]).max(ends[1][0] + r[1]) < 0.12 {
                continue;
            }
            // Of a limb that lies across, this line sees only a piece: that whose balls it goes through.
            let (mut one, mut two) = (0.0f32, 1.0f32);
            for (v, w) in [(off[0] - r[0], off[1] - r[1]), (-off[0] - r[0], -off[1] - r[1])] {
                if v > 0.0 {
                    one = one.max(v / (v - w));
                } else if w > 0.0 {
                    two = two.min(v / (v - w));
                }
            }
            if one > two {
                continue;
            }
            let part = |t: f32| std::array::from_fn(|k| ends[0][k] + (ends[1][k] - ends[0][k]) * t);
            let ends: [[f32; 4]; 2] = [part(one), part(two)];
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
            there.push((i, a, b, from));
            (top, low) = (top.min(a), low.max(b));
        }
        let (sy, cy) = look.yaw.sin_cos();
        // Lines begin close before it: the rounding of numbers grows with the way.
        let begin = (nearest - 0.5).max(0.1);
        let eye = self.turn(sub(look.eye, self.at));
        let samples: &[(f32, f32)] = match begin {
            m if m < 25.0 => &[(-0.375, -0.125), (0.125, -0.375), (0.375, 0.125), (-0.125, 0.375)],
            _ => &[(-0.44, -0.19), (0.06, -0.44), (0.31, -0.31), (-0.19, -0.06), (0.44, 0.06), (0.19, 0.19), (-0.31, 0.31), (-0.06, 0.44)],
        };
        let mut edges: [Option<(usize, Option<(u32, Hit, V, V)>)>; 2] = [None; 2];
        let mut now: Vec<(u32, f32)> = Vec::with_capacity(24);
        for y in top.max(0.0) as usize..(low.max(0.0) as usize + 1).min(H) {
            now.clear();
            // Also what begins in the next row: near by one looks two rows ahead.
            now.extend(there.iter().filter(|(_, a, b, _)| *a <= y as f32 + 1.5 && *b >= y as f32 + 0.5).map(|t| (t.0, t.3 - begin)));
            if now.is_empty() {
                continue;
            }
            let mut met: [Option<(u32, Hit, V, V)>; 8] = [None; 8];
            // `sx` and `row`: where in the picture, in points. `only`: a solid that alone is asked.
            let ask = |sx: f32, row: f32, only: Option<u32>| {
                let slope = look_slope(look, x as f32 + 0.5 + sx);
                let d = [sy + cy * slope, (look.horizon - row) / look.focal, cy - sy * slope];
                let way = self.turn(d);
                let o = add(eye, mul(way, begin));
                let mut best: Option<(u32, Hit)> = None;
                if let Some(i) = only {
                    best = self.all[i as usize].meets(o, way).map(|h| (i, h));
                }
                for &(i, from) in now.iter().filter(|_| only.is_none()) {
                    if best.is_some_and(|b| b.1.t < from - 0.001) {
                        break;
                    }
                    if let Some(h) = self.all[i as usize].meets(o, way) {
                        // Where two skins lie in one another the rounding of numbers must not choose: the first of the heap is seen.
                        if best.is_none_or(|b| if (h.t - b.1.t).abs() < 0.001 { i < b.0 } else { h.t < b.1.t }) {
                            best = Some((i, h));
                        }
                    }
                }
                best.map(|(i, h)| (i, h, add(o, mul(way, h.t)), d)).filter(|m| self.from_y == f32::NEG_INFINITY || self.world(m.2)[1] > self.from_y)
            };
            let mut asked = samples.len();
            if begin < 7.0 {
                // Near by, one line of sight goes between every two rows, now to the left, now to the right. Where two that follow each other say the
                // same they are enough.
                let side = if y % 2 == 0 { -0.25 } else { 0.25 };
                let alike = |a: &(u32, Hit, V, V), b: &(u32, Hit, V, V), least: f32| a.0 == b.0 && dot(self.all[a.0 as usize].normal(&a.1), self.all[b.0 as usize].normal(&b.1)) > least;
                let known = |row: usize| edges.iter().flatten().find(|e| e.0 == row).map(|e| e.1);
                met[0] = known(y).unwrap_or_else(|| ask(side, y as f32, None));
                let two = known(y + 1);
                met[1] = two.unwrap_or_else(|| {
                    // Where the next line but one meets the same skin, nothing lies before the one between them: only that skin is asked.
                    let Some(a) = met[0].filter(|_| begin < 5.0) else { return ask(-side, y as f32 + 1.0, None) };
                    let after = ask(side, y as f32 + 2.0, None);
                    edges[1] = Some((y + 2, after));
                    let between = after.filter(|b| alike(&a, b, 0.9)).and_then(|_| ask(-side, y as f32 + 1.0, Some(a.0)));
                    between.or_else(|| ask(-side, y as f32 + 1.0, None))
                });
                edges[0] = Some((y + 1, met[1]));
                let same = match (&met[0], &met[1]) {
                    (None, None) => true,
                    (Some(a), Some(b)) => alike(a, b, 0.9),
                    _ => false,
                };
                asked = if same { 2 } else { 4 };
                if !same {
                    (met[2], met[3]) = (ask(-side, y as f32 + 0.33, None), ask(side, y as f32 + 0.67, None));
                }
            } else {
                for (met, (sx, sz)) in met.iter_mut().zip(samples) {
                    *met = ask(*sx, y as f32 + 0.5 + sz, None);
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
            let (mut c, mut n, mut faces) = ([0.0; 3], 0.0, self.face.is_some() && hits == asked);
            // Samples that say the same are painted once.
            let mut painted: [Option<(u32, V, V)>; 8] = [None; 8];
            for (k, (i, h, at, d)) in met[..asked].iter().flatten().enumerate() {
                let bare = self.all[*i as usize].normal(h);
                let own = match painted[..k].iter().flatten().find(|p| p.0 == *i && dot(p.1, bare) > 0.9) {
                    Some(p) => p.2,
                    None => self.colour(look, *i, h, *at, *d, far, bare),
                };
                faces = faces && self.is_face(*i, *at);
                painted[k] = Some((*i, bare, own));
                c = add(c, own);
                n += 1.0;
            }
            put(y, Dot { c: mul(c, 1.0 / n), fills: hits as f32 / asked as f32, far: far * wide, face: faces });
        }
        if let Some(f) = self.flash {
            self.star(look, x, look.before(self.world(f)), hidden, put);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn colour(&self, look: &Look, i: u32, h: &Hit, at: V, d: V, far: f32, bare: V) -> V {
        let s = &self.all[i as usize];
        let (c, n, gloss) = solid::skin(s, h, at, far / look.focal, dot(bare, unit(self.turn(d))).abs());
        // How much of the sun reaches this part of it: read off a line of three places.
        let along = if self.stands { at[1] / self.tall } else { at[2] / self.long() * 0.5 + 0.5 }.clamp(0.0, 1.0) * 2.0;
        let k = (along as usize).min(1);
        let mut open = self.open[k] + (self.open[k + 1] - self.open[k]) * (along - k as f32);
        let sun = self.sun;
        let faces = dot(bare, sun);
        if open > 0.0 && far < SHADOW_M && faces > 0.0 {
            // From a little out of its skin, and more where the light only brushes it.
            let step = if self.net.0 == 0.0 { 0.0 } else { self.cast.get_or_init(|| self.throw()).step };
            let o = add(at, mul(bare, 0.012 + 0.5 * step));
            let high = o[1] - o[0] * (self.ground[0] - self.lean[0]) - o[2] * (self.ground[1] - self.lean[1]);
            let slack = 0.015 + step * (1.0 / faces.max(0.15) - 1.0).min(3.0);
            open *= 1.0 - ((SHADOW_M - far) / 8.0).clamp(0.0, 1.0) * 0.9 * self.shaded(o, high, slack);
        } else if far >= SHADOW_M {
            open *= 0.85;
        }
        // What looks inwards or down near the ground gets less of the sky.
        let out = at[0].hypot(at[2]).max(1e-3);
        let inward = if self.stands { ((at[0] * bare[0] + at[2] * bare[2]) / out).min(0.0) } else { 0.0 };
        let shut = (1.0 + 0.4 * inward) * (0.72 + 0.28 * (at[1] / 0.35).clamp(0.0, 1.0).max(bare[1])) * (1.0 + 0.2 * bare[1].min(0.0));
        let (sy, cy) = self.turned;
        // The ground leans, and what stands on it with it.
        let up = [n[0] - n[1] * self.lean[0], n[1], n[2] - n[1] * self.lean[1]];
        let n = unit([up[0] * cy + up[2] * sy, up[1], up[2] * cy - up[0] * sy]);
        if self.detailed {
            // What is near him takes some of the sky from each place: under the chin, between arm and trunk, between the legs.
            let mut sky = 1.0;
            for (o, r) in &self.shades {
                let v = sub(*o, at);
                let (d2, r2) = (dot(v, v), r * r);
                if d2 > r2 * 1.08 {
                    sky *= 1.0 - 0.85 * (r2 / d2) * (dot(v, bare) / d2.sqrt()).max(0.0);
                }
            }
            let near_ground = if self.stands { 0.80 + 0.20 * (at[1] / 0.30).clamp(0.0, 1.0).max(bare[1]) } else { 0.86 + 0.14 * bare[1].max(0.0) };
            return stuff::lights(look.style, s.paint.kind, c, n, gloss, open, sky.max(0.25) * near_ground, unit(mul(d, -1.0)));
        }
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
                put(y, Dot { c: solid::lerp([255.0, 170.0, 70.0], [255.0, 246.0, 206.0], (core * 2.0).min(1.0)), fills, far: f32::NAN, face: false });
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

    /// As the flat pictures show him, so many points of him have to be there with `close`: who is hidden stays hidden and who is seen is seen. On an
    /// island without grass and bushes, for those are drawn anew as well, and what they hide has tests of its own.
    #[test]
    fn who_is_hidden_or_seen_stays_so() {
        let mut dice = Rng::new(77);
        let (mut both, mut seen, mut hidden, mut sum) = (0, 0, 0, [0u32; 2]);
        for seed in 0..6 {
            let mut game = Battle::new(seed, BattleConfig { size_m: 400.0, bots: 1, ..BattleConfig::default() });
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
