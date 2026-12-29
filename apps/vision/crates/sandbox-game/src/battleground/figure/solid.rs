//! Round and flat solids that a line of sight meets, and how what they are made of looks. A model is a heap of them about its own foot, in metres:
//! x to its right, y up, z the way it looks.

use super::super::look::Style;

pub type V = [f32; 3];

pub fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn mul(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V) -> f32 {
    dot(a, a).sqrt()
}
pub fn unit(a: V) -> V {
    mul(a, 1.0 / len(a).max(1e-6))
}
pub fn lerp(a: V, b: V, t: f32) -> V {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What a solid is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Woven, with soft folds.
    Cloth,
    /// The same in patches of two colours.
    Camo,
    /// Lines of the second colour across, and up and down.
    Check,
    /// The second colour in a stripe down the outer side of a sleeve or a leg.
    Striped,
    /// Coarse and dull: vests, packs, with bands sewn on.
    Canvas,
    Skin,
    /// The lower part of a face, with a mouth; the second colour is that of the lips.
    Jaw,
    /// Skin with eyes, brows and a mouth; the second colour is that of a beard or, if there is none, of the skin.
    Face,
    Hair,
    /// Dark metal and hard plastic.
    Metal,
    Wood,
    /// Dull and even: soles, tyres, straps.
    Rubber,
    Glass,
    /// The body of a car, dirty below: the second colour is the dirt.
    Lacquer,
    /// The upper part of a car: panes, and lacquer between them.
    Cabin,
    Lamp,
    /// Something with one plain colour.
    Plain,
}

#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub c: V,
    pub c2: V,
    pub kind: Kind,
    pub seed: u32,
}

pub fn paint(kind: Kind, c: V) -> Paint {
    Paint { c, c2: c, kind, seed: 0 }
}

/// A shape in a space of its own.
#[derive(Clone, Debug)]
pub enum Shape {
    /// One long from the middle to its skin. Only what lies beyond the plane is there: a helmet, a hood.
    Ball(Option<(V, f32)>),
    /// Round, from the origin up to a height, with two thicknesses.
    Limb { high: f32, ra: f32, rb: f32 },
    /// From -1 to 1 in every way.
    Cube,
    /// One long from its axis, from -1 to 1 along it.
    Drum,
    /// All that lies behind every one of its planes.
    Hull(Vec<(V, f32)>),
}

#[derive(Clone, Debug)]
pub struct Solid {
    /// From the space of the model into its own.
    m: [V; 3],
    o: V,
    shape: Shape,
    pub paint: Paint,
    /// Two balls that hold all of it between them.
    pub ends: [(V, f32); 2],
    /// One ball about all of it: its middle and the square of its size.
    round: (V, f32),
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f32,
    /// Not one long yet, in the space of the solid.
    n: V,
    p: V,
}

fn into(m: &[V; 3], v: V) -> V {
    [dot(m[0], v), dot(m[1], v), dot(m[2], v)]
}

fn slabs(o: V, d: V) -> Option<(f32, V)> {
    let (mut near, mut far, mut n) = (f32::NEG_INFINITY, f32::INFINITY, [0.0; 3]);
    for k in 0..3 {
        let by = 1.0 / if d[k].abs() < 1e-9 { 1e-9f32.copysign(d[k]) } else { d[k] };
        let (a, b) = ((-1.0 - o[k]) * by, (1.0 - o[k]) * by);
        if a.min(b) > near {
            near = a.min(b);
            n = [0.0; 3];
            n[k] = -d[k].signum();
        }
        far = far.min(a.max(b));
    }
    (near <= far && near > 0.0).then_some((near, n))
}

impl Solid {
    fn new(axes: [V; 3], o: V, shape: Shape, paint: Paint, ends: [(V, f32); 2]) -> Self {
        let mut s = Solid { m: axes, o, shape, paint, ends, round: ([0.0; 3], 0.0) };
        s.rounds();
        s
    }

    fn rounds(&mut self) {
        let [(a, b), (c, e)] = self.ends;
        self.round = (lerp(a, c, 0.5), (len(sub(a, c)) / 2.0 + b.max(e)).powi(2));
    }

    /// Makes it smaller about the foot of the model.
    pub fn scale(&mut self, by: f32) {
        self.m = self.m.map(|v| mul(v, 1.0 / by));
        self.o = mul(self.o, by);
        self.ends = self.ends.map(|(p, r)| (mul(p, by), r * by));
        self.rounds();
    }

    /// The least width of it that matters to the eye.
    pub fn thick(&self) -> f32 {
        self.ends[0].1.max(self.ends[1].1)
    }

    /// Where a line from `o` along `d` first meets it, as a part of `d`.
    pub fn meets(&self, o: V, d: V) -> Option<Hit> {
        let (o, d) = (into(&self.m, sub(o, self.o)), into(&self.m, d));
        let at = |t: f32| add(o, mul(d, t));
        match &self.shape {
            Shape::Ball(cut) => {
                let (a, b, c) = (dot(d, d), dot(o, d), dot(o, o) - 1.0);
                let h = b * b - a * c;
                if h < 0.0 {
                    return None;
                }
                let h = h.sqrt();
                for t in [(-b - h) / a, (-b + h) / a] {
                    let p = at(t);
                    if t > 0.0 && cut.is_none_or(|(n, far)| dot(n, p) > far) {
                        // From inside of the shell one sees its lining.
                        return Some(Hit { t, n: if dot(p, d) > 0.0 { mul(p, -1.0) } else { p }, p });
                    }
                    cut.as_ref()?;
                }
                None
            }
            Shape::Limb { high, ra, rb } => {
                let long = len(d);
                let rd = mul(d, 1.0 / long);
                let (m0, m1, m2, m3) = (high * high, high * o[1], high * rd[1], dot(rd, o));
                let ob = [o[0], o[1] - high, o[2]];
                let (m5, m6, m7, rr) = (dot(o, o), dot(ob, rd), dot(ob, ob), ra - rb);
                let d2 = m0 - rr * rr;
                let (k2, k1, k0) = (d2 - m2 * m2, d2 * m3 - m1 * m2 + m2 * rr * ra, d2 * m5 - m1 * m1 + 2.0 * m1 * rr * ra - m0 * ra * ra);
                let h = k1 * k1 - k0 * k2;
                if h >= 0.0 && k2.abs() > 1e-9 {
                    let t = (-h.sqrt() - k1) / k2;
                    let y = m1 - ra * rr + t * m2;
                    if y > 0.0 && y < d2 && t > 0.0 {
                        let p = add(o, mul(rd, t));
                        return Some(Hit { t: t / long, n: [d2 * p[0], d2 * p[1] - high * y, d2 * p[2]], p });
                    }
                }
                let (h1, h2) = (m3 * m3 - m5 + ra * ra, m6 * m6 - m7 + rb * rb);
                let mut best: Option<(f32, V)> = None;
                for (h, m, foot) in [(h1, m3, 0.0), (h2, m6, *high)] {
                    if h > 0.0 {
                        let t = -m - h.sqrt();
                        if t > 0.0 && best.is_none_or(|b| t < b.0) {
                            let p = add(o, mul(rd, t));
                            best = Some((t, [p[0], p[1] - foot, p[2]]));
                        }
                    }
                }
                best.map(|(t, n)| Hit { t: t / long, n, p: add(o, mul(rd, t)) })
            }
            Shape::Cube => slabs(o, d).map(|(t, n)| {
                // The light goes round its edges a little.
                let p = at(t);
                let soft = p.map(|v| (v * v * v * v).powi(3) * v.signum() * 0.7);
                Hit { t, n: add(n, soft), p }
            }),
            Shape::Drum => {
                let (a, b, c) = (d[0] * d[0] + d[2] * d[2], o[0] * d[0] + o[2] * d[2], o[0] * o[0] + o[2] * o[2] - 1.0);
                let h = b * b - a * c;
                if h < 0.0 {
                    return None;
                }
                let t = (-b - h.sqrt()) / a.max(1e-12);
                let p = at(t);
                if t > 0.0 && p[1].abs() <= 1.0 {
                    return Some(Hit { t, n: [p[0], 0.0, p[2]], p });
                }
                let t = (-d[1].signum() - o[1]) / if d[1].abs() < 1e-9 { return None } else { d[1] };
                let p = at(t);
                (t > 0.0 && p[0] * p[0] + p[2] * p[2] <= 1.0).then_some(Hit { t, n: [0.0, -d[1].signum(), 0.0], p })
            }
            Shape::Hull(planes) => {
                let (mut near, mut far, mut n) = (0.0f32, f32::INFINITY, [0.0; 3]);
                for (out, high) in planes {
                    let (over, falls) = (dot(*out, o) - high, dot(*out, d));
                    if falls.abs() < 1e-9 {
                        if over > 0.0 {
                            return None;
                        }
                    } else if falls < 0.0 {
                        if over / -falls > near {
                            (near, n) = (over / -falls, *out);
                        }
                    } else {
                        far = far.min(-over / falls);
                    }
                }
                (near < far && near > 0.0).then(|| Hit { t: near, n, p: at(near) })
            }
        }
    }

    /// Whether a line comes so near that asking is worth it.
    pub fn may_meet(&self, o: V, d: V) -> bool {
        near_line(self.round, o, d)
    }

    pub fn normal(&self, h: &Hit) -> V {
        unit(add(add(mul(self.m[0], h.n[0]), mul(self.m[1], h.n[1])), mul(self.m[2], h.n[2])))
    }
}

/// Whether a line comes into a ball, given by its middle and the square of its size.
pub fn near_line((mid, square): (V, f32), o: V, d: V) -> bool {
    let to = sub(mid, o);
    let off = sub(to, mul(d, (dot(to, d) / dot(d, d)).max(0.0)));
    dot(off, off) < square
}

/// A heap of solids while it grows.
#[derive(Clone, Debug, Default)]
pub struct Heap {
    pub all: Vec<Solid>,
    /// What is thinner than this is left out: nobody could see it from so far.
    pub least: f32,
}

impl Heap {
    pub fn push(&mut self, s: Solid) {
        if s.thick() >= self.least {
            self.all.push(s);
        }
    }

    pub fn limb(&mut self, a: V, b: V, ra: f32, rb: f32, paint: Paint) {
        self.flat_limb(a, b, ra, rb, if (b[1] - a[1]).abs() > 0.9 * len(sub(b, a)) { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }, 1.0, paint);
    }

    /// A limb as wide as it says along `side`, and across it `deep` of that.
    #[allow(clippy::too_many_arguments)]
    pub fn flat_limb(&mut self, a: V, b: V, ra: f32, rb: f32, side: V, deep: f32, paint: Paint) {
        // A limb no longer than one end is thicker than the other has no waist to find.
        let high = len(sub(b, a)).max((ra - rb).abs() * 1.05 + 1e-3);
        let y = unit(sub(b, a));
        let x = unit(sub(side, mul(y, dot(side, y))));
        let z = cross(x, y);
        self.push(Solid::new([x, y, mul(z, 1.0 / deep)], a, Shape::Limb { high, ra, rb }, paint, [(a, ra), (add(a, mul(y, high)), rb)]));
    }

    /// `axes`: its own right, up and fore, each one long; `half` its size along them.
    pub fn ball(&mut self, o: V, half: V, axes: [V; 3], paint: Paint) {
        self.dome(o, half, axes, None, paint);
    }

    /// The part of a ball beyond a plane, which is said in parts of its size.
    pub fn dome(&mut self, o: V, half: V, axes: [V; 3], cut: Option<(V, f32)>, paint: Paint) {
        let r = half[0].max(half[1]).max(half[2]);
        self.push(Solid::new([0, 1, 2].map(|k| mul(axes[k], 1.0 / half[k])), o, Shape::Ball(cut), paint, [(o, r); 2]));
    }

    pub fn cube(&mut self, o: V, half: V, axes: [V; 3], paint: Paint) {
        let k = (0..3).max_by(|a, b| half[*a].total_cmp(&half[*b])).unwrap_or(0);
        let r = half[(k + 1) % 3].hypot(half[(k + 2) % 3]);
        let end = mul(axes[k], half[k]);
        self.push(Solid::new([0, 1, 2].map(|k| mul(axes[k], 1.0 / half[k])), o, Shape::Cube, paint, [(sub(o, end), r), (add(o, end), r)]));
    }

    pub fn drum(&mut self, a: V, b: V, r: f32, paint: Paint) {
        let y = unit(sub(b, a));
        self.flat_drum(a, b, r, cross(y, if y[1].abs() > 0.9 { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }), 1.0, paint);
    }

    /// A drum that is as thick as it says along `side`, and across it `deep` of that.
    pub fn flat_drum(&mut self, a: V, b: V, r: f32, side: V, deep: f32, paint: Paint) {
        let y = unit(sub(b, a));
        let x = unit(sub(side, mul(y, dot(side, y))));
        let z = cross(x, y);
        self.push(Solid::new([mul(x, 1.0 / r), mul(y, 2.0 / len(sub(b, a))), mul(z, 1.0 / (r * deep))], lerp(a, b, 0.5), Shape::Drum, paint, [(a, r), (b, r)]));
    }

    /// Everything behind the planes; `lo` and `hi` are the corners of a box about it.
    pub fn hull(&mut self, planes: Vec<(V, f32)>, lo: V, hi: V, paint: Paint) {
        let half = mul(sub(hi, lo), 0.5);
        let k = (0..3).max_by(|a, b| half[*a].total_cmp(&half[*b])).unwrap_or(0);
        let (mid, r) = (lerp(lo, hi, 0.5), half[(k + 1) % 3].hypot(half[(k + 2) % 3]));
        let mut end = [0.0; 3];
        end[k] = half[k];
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        self.push(Solid::new(axes, [0.0; 3], Shape::Hull(planes), paint, [(sub(mid, end), r), (add(mid, end), r)]));
    }
}

/// The three ways of a frame that looks along `fore`, with `up` as near above as it can be.
pub fn frame(fore: V, up: V) -> [V; 3] {
    let z = unit(fore);
    let x = unit(cross(up, z));
    [x, cross(z, x), z]
}

fn mess(seed: u32, x: i32, y: i32, z: i32) -> f32 {
    let mut h = seed ^ (x as u32).wrapping_mul(0x8da6_b343) ^ (y as u32).wrapping_mul(0xd816_3841) ^ (z as u32).wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Soft noise from 0 to 1 and which way it rises.
pub fn noise(seed: u32, p: V) -> (f32, V) {
    let f = p.map(f32::floor);
    let [x, y, z] = f.map(|v| v as i32);
    let u = [0, 1, 2].map(|k| p[k] - f[k]);
    let w = u.map(|t| t * t * (3.0 - 2.0 * t));
    let dw = u.map(|t| 6.0 * t * (1.0 - t));
    let c = |a, b, c| mess(seed, x + a, y + b, z + c);
    let (a, b, e, g) = (c(0, 0, 0), c(1, 0, 0), c(0, 1, 0), c(1, 1, 0));
    let (h, i, j, k) = (c(0, 0, 1), c(1, 0, 1), c(0, 1, 1), c(1, 1, 1));
    let mixes = |p: f32, q: f32, t: f32| p + (q - p) * t;
    let (x0, x1, x2, x3) = (mixes(a, b, w[0]), mixes(e, g, w[0]), mixes(h, i, w[0]), mixes(j, k, w[0]));
    let (y0, y1) = (mixes(x0, x1, w[1]), mixes(x2, x3, w[1]));
    let dx = mixes(mixes(b - a, g - e, w[1]), mixes(i - h, k - j, w[1]), w[2]) * dw[0];
    let dy = mixes(x1 - x0, x3 - x2, w[2]) * dw[1];
    (mixes(y0, y1, w[2]), [dx, dy, (y1 - y0) * dw[2]])
}

/// How the skin of a solid looks at a hit: its colour, its normal in the model, and how much it shines. `point` is the size of a point of the picture
/// there, in metres: what is finer has given way to its middle.
pub fn skin(s: &Solid, h: &Hit, at: V, point: f32) -> (V, V, f32) {
    let (p, n) = (&s.paint, s.normal(h));
    // 1 near by, 0 when marks of this size are smaller than a point.
    let shows = |size: f32| 1.0 - step(size * 0.35, size * 1.1, point);
    // Metres along the solid in its own turn, so that marks go with a limb.
    let own = match s.shape {
        Shape::Limb { .. } => h.p,
        Shape::Hull(_) => at,
        _ => [h.p[0] / len(s.m[0]), h.p[1] / len(s.m[1]), h.p[2] / len(s.m[2])],
    };
    let fold = |amp: f32, by: V, fine: f32| -> (f32, V) {
        let amp = amp * shows(fine);
        if amp <= 0.01 {
            return (0.5, n);
        }
        let (v, g) = noise(p.seed, [own[0] * by[0], own[1] * by[1], own[2] * by[2]]);
        let g = add(add(mul(unit(s.m[0]), g[0]), mul(unit(s.m[1]), g[1])), mul(unit(s.m[2]), g[2]));
        let g = sub(g, mul(n, dot(g, n)));
        (0.5 + (v - 0.5) * shows(fine), unit(sub(n, mul(g, amp))))
    };
    match p.kind {
        Kind::Cloth | Kind::Camo | Kind::Check | Kind::Striped => {
            let (v, bent) = fold(0.42, [9.0, 12.0, 9.0], 0.08);
            let (w, bent) = if shows(0.025) > 0.05 {
                let (w, g) = noise(p.seed ^ 77, [own[0] * 26.0 + own[1] * 13.0, own[1] * 27.0, own[2] * 26.0]);
                (w, unit(sub(bent, mul(sub(g, mul(n, dot(g, n))), 0.16 * shows(0.025)))))
            } else {
                (0.5, bent)
            };
            let mut c = p.c;
            if p.kind == Kind::Camo {
                let (a, _) = noise(p.seed ^ 5, mul(own, 13.0));
                let (b, _) = noise(p.seed ^ 9, mul(own, 27.0));
                let k = step(0.42, 0.58, 0.65 * a + 0.35 * b);
                c = lerp(c, p.c2, 0.5 + (k - 0.5) * shows(0.08));
                let (a, _) = noise(p.seed ^ 21, mul(own, 19.0));
                c = mul(c, 1.0 - 0.38 * step(0.6, 0.72, a) * shows(0.05));
            } else if p.kind == Kind::Check {
                let across = own[0].atan2(own[2]) * 0.12;
                let line = |v: f32| ((v * 16.0).rem_euclid(1.0) < 0.35) as u32 as f32;
                let k = (line(own[1]) + line(across)) / 2.0;
                c = lerp(c, p.c2, 0.35 + (k - 0.35) * shows(0.035));
            } else if p.kind == Kind::Striped {
                let off = h.p[2].abs() / h.p[0].abs().max(1e-3);
                c = lerp(c, p.c2, (1.0 - step(0.2, 0.34, off)) * shows(0.05));
            }
            (mul(c, 0.86 + 0.2 * v + 0.1 * w), bent, 0.0)
        }
        Kind::Canvas => {
            let (v, bent) = fold(0.3, [9.0, 9.0, 9.0], 0.08);
            let sewn = 1.0 + 0.07 * (own[1] * 150.0).sin() * shows(0.035);
            (mul(p.c, (0.84 + 0.26 * v) * sewn), bent, 0.02)
        }
        Kind::Skin => (p.c, n, 0.05),
        Kind::Jaw => {
            let lips = (1.0 - (h.p[0] / 0.5).hypot((h.p[1] - 0.12) / 0.14)).clamp(0.0, 1.0) * f32::from(u8::from(h.p[2] > 0.0));
            (lerp(p.c, p.c2, (lips * 2.0).min(1.0) * shows(0.02)), n, 0.05)
        }
        Kind::Face => {
            let k = shows(0.03);
            let [x, y, z] = h.p;
            let mut c = p.c;
            // Redder cheeks, darker eye holes, brows and mouth.
            let hole = |cx: f32, cy: f32, rx: f32, ry: f32| if z > 0.0 { (1.0 - ((x.abs() - cx) / rx).hypot((y - cy) / ry)).clamp(0.0, 1.0) } else { 0.0 };
            c = lerp(c, mul(p.c, 0.72), (hole(0.42, 0.0, 0.34, 0.26) * 1.3).min(1.0) * k);
            c = lerp(c, [226.0, 222.0, 214.0], ((hole(0.42, -0.02, 0.2, 0.09) * 6.0).min(1.0)) * k * shows(0.006));
            c = lerp(c, [34.0, 26.0, 22.0], (hole(0.42, -0.02, 0.09, 0.1) * 6.0).min(1.0) * k * shows(0.008));
            c = lerp(c, [52.0, 38.0, 30.0], (hole(0.42, 0.2, 0.26, 0.07) * 3.0).min(1.0) * k * 0.85);
            c = lerp(c, p.c2, 0.85 * step(-0.42, -0.62, y) * step(-0.1, 0.2, z));
            (c, n, 0.06)
        }
        Kind::Hair => {
            let (v, bent) = fold(0.5, [40.0, 14.0, 40.0], 0.03);
            (mul(p.c, 0.75 + 0.5 * v), bent, 0.08)
        }
        Kind::Metal => {
            let (v, bent) = fold(0.08, [30.0; 3], 0.04);
            (mul(p.c, 0.85 + 0.3 * v), bent, 0.3)
        }
        Kind::Wood => {
            let (v, bent) = fold(0.12, [60.0, 60.0, 9.0], 0.02);
            (mul(p.c, 0.72 + 0.5 * v), bent, 0.12)
        }
        Kind::Rubber => {
            let (v, bent) = fold(0.2, [22.0; 3], 0.05);
            (mul(p.c, 0.8 + 0.4 * v), bent, 0.03)
        }
        Kind::Plain => (p.c, n, 0.08),
        Kind::Lamp => (p.c, n, 0.6),
        Kind::Glass => (p.c, n, 1.0),
        Kind::Lacquer | Kind::Cabin => {
            let (v, _) = fold(0.0, [2.5, 4.0, 2.5], 0.3);
            let (w, _) = noise(p.seed ^ 3, mul(at, 5.0));
            let mut c = p.c;
            // Doors: thin dark lines on the sides, and a handle.
            if n[0].abs() > 0.7 && shows(0.02) > 0.0 && at[1] > 0.42 {
                let seam = [-0.92f32, 0.0, 0.86].iter().map(|z| (at[2] - z).abs()).fold(1.0, f32::min);
                c = mul(c, 1.0 - 0.6 * (1.0 - step(0.004, 0.014, seam)) * shows(0.02));
                let grip = [-0.72f32, 0.18].iter().map(|z| (at[2] - z - 0.08).abs()).fold(1.0, f32::min);
                if grip < 0.07 && (at[1] - 0.8).abs() < 0.014 {
                    c = mul(c, 1.0 - 0.6 * shows(0.03));
                }
            }
            // Dust and mud thrown up from below.
            let dirt = (step(0.95, 0.3, at[1]) * (0.35 + 0.6 * w) + 0.12 * v).clamp(0.0, 0.85);
            (lerp(c, p.c2, dirt), n, 0.45 * (1.0 - dirt))
        }
    }
}

/// The colour that comes to the eye from a hit. `open`: how much of the sun gets there; `to_eye` and `n` in the world, one long.
pub fn lights(style: &Style, kind: Kind, c: V, n: V, gloss: f32, open: f32, shut: f32, to_eye: V) -> V {
    let light = style.light(n, open).map(|v| v * 1.12);
    // Grass and sand throw a part of the day back at what does not look up: a side in the shadow is dark, not black.
    let thrown = 0.5 - 0.5 * n[1];
    let mut out = [0, 1, 2].map(|k| c[k] * (light[k] + [0.2, 0.19, 0.14][k] * thrown * (style.sunlight[k] + style.skylight[k])) * shut);
    if gloss > 0.0 {
        // The sun itself in what shines, and the sky at a flat angle.
        let half = unit(add(style.sun, to_eye));
        let glint = dot(n, half).max(0.0).powi(if gloss > 0.4 { 60 } else { 18 }) * open * gloss;
        let flat = (1.0 - dot(n, to_eye).clamp(0.0, 1.0)).powi(4);
        let back = sub(mul(n, 2.0 * dot(n, to_eye)), to_eye);
        let sky = lerp([74.0, 78.0, 62.0], lerp(style.sky[1], style.sky[0], back[1].clamp(0.0, 1.0)), step(-0.08, 0.12, back[1]));
        let mirrors = if kind == Kind::Glass { 0.28 + 0.6 * flat } else { gloss * (0.1 + 0.55 * flat) } * shut;
        out = [0, 1, 2].map(|k| out[k] * (1.0 - mirrors) + sky[k] * mirrors + 255.0 * glint * style.sunlight[k]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const UPRIGHT: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

    #[test]
    fn a_line_meets_every_shape_where_its_skin_is_and_the_normal_looks_back() {
        let p = paint(Kind::Plain, [200.0; 3]);
        let mut all = Heap::default();
        all.ball([0.0, 1.0, 0.0], [0.2, 0.3, 0.1], UPRIGHT, p);
        all.cube([0.0, 1.0, 0.0], [0.2, 0.3, 0.1], UPRIGHT, p);
        all.limb([0.0, 0.7, 0.0], [0.0, 1.3, 0.0], 0.1, 0.1, p);
        all.drum([0.0, 0.7, 0.0], [0.0, 1.3, 0.0], 0.1, p);
        all.hull(vec![([0.0, 0.0, 1.0], 0.1), ([0.0, 0.0, -1.0], 0.1), ([1.0, 0.0, 0.0], 0.2), ([-1.0, 0.0, 0.0], 0.2)], [-0.2, 0.0, -0.1], [0.2, 2.0, 0.1], p);
        for s in &all.all {
            // Twice as long a way is met after half as much of it.
            for d in [1.0f32, 2.0] {
                let h = s.meets([0.0, 1.0, -5.0], [0.0, 0.0, d]).expect("straight through its middle");
                assert!((h.t * d - 4.9).abs() < 2e-3, "{s:?} {h:?}");
                assert!(s.normal(&h)[2] < -0.99);
            }
            assert!(s.meets([0.6, 1.0, -5.0], [0.0, 0.0, 1.0]).is_none());
            assert!(s.meets([0.0, 1.0, 5.0], [0.0, 0.0, 1.0]).is_none(), "nothing behind the eye is met");
            assert!(s.may_meet([0.0, 1.0, -5.0], [0.0, 0.0, 1.0]));
        }
    }

    #[test]
    fn no_solid_reaches_out_of_the_balls_about_its_ends() {
        let p = paint(Kind::Plain, [200.0; 3]);
        let mut all = Heap::default();
        all.flat_limb([0.1, 0.2, 0.3], [0.5, 1.1, -0.2], 0.16, 0.05, [1.0, 0.0, 0.0], 0.6, p);
        all.cube([0.0, 1.0, 0.0], [0.05, 0.03, 0.4], frame([1.0, 0.4, 0.2], [0.0, 1.0, 0.0]), p);
        all.drum([0.0, 0.7, 0.0], [0.3, 1.3, 0.4], 0.1, p);
        all.dome([0.0, 1.0, 0.0], [0.2, 0.3, 0.1], UPRIGHT, Some(([0.0, 1.0, 0.0], 0.0)), p);
        for s in &all.all {
            let mut met = 0;
            for i in 0..4000 {
                let at = |k: u32| mess(9, i, k as i32, 0) * 2.4 - 1.0;
                let (o, d) = ([at(1), at(2), -6.0], unit([at(3) * 0.1, at(4) * 0.1, 1.0]));
                if let Some(h) = s.meets(o, d) {
                    met += 1;
                    let q = add(o, mul(d, h.t));
                    let (a, b) = (s.ends[0], s.ends[1]);
                    let inside = (0..=20).any(|k| { let t = k as f32 / 20.0; len(sub(q, lerp(a.0, b.0, t))) < a.1 + (b.1 - a.1) * t + 0.02 });
                    assert!(inside, "{q:?} of {s:?}");
                    assert!(s.may_meet(o, d));
                }
            }
            assert!(met > 10, "{met}");
        }
    }

    #[test]
    fn noise_rises_the_way_it_says() {
        for i in 0..50 {
            let p = [i as f32 * 0.37, i as f32 * 0.61, i as f32 * 0.23];
            let (v, g) = noise(4, p);
            assert!((0.0..=1.0).contains(&v));
            for k in 0..3 {
                let mut q = p;
                q[k] += 1e-2;
                assert!(((noise(4, q).0 - v) / 1e-2 - g[k]).abs() < 0.08);
            }
        }
    }
}
