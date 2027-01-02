//! Round and flat solids that a line of sight meets, and how what they are made of looks. A model is a heap of them about its own foot, in metres:
//! x to its right, y up, z the way it looks.

use super::super::look::Style;

pub type V = [f32; 3];

#[inline]
pub fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
pub fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub fn mul(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
#[inline]
pub fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
#[inline]
pub fn len(a: V) -> f32 {
    dot(a, a).sqrt()
}
#[inline]
pub fn unit(a: V) -> V {
    mul(a, 1.0 / len(a).max(1e-6))
}
#[inline]
pub fn lerp(a: V, b: V, t: f32) -> V {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}
#[inline]
pub(super) fn step(a: f32, b: f32, v: f32) -> f32 {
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
    /// Skin with eyes, brows, a mouth and the edge of the hair, all by their place on the head. The second colour is that of the hair, the third that
    /// of a beard or, if there is none, of the skin.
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
    // From here on with `detailed` only (stuff.rs).
    /// Cloth in folds that hang and are drawn, with seams, dirt, and patches of its three colours in several sizes where they differ.
    Drab,
    /// Strong woven stuff with a sewn edge: pouches, straps, packs.
    Nylon,
    /// The same with rows of bands sewn on.
    Molle,
    /// Blackened steel, bare at its edges (the second colour) and scratched.
    Steel,
    /// The rail over a gun: steel with teeth.
    Rail,
    /// Hard plastic, a little rough.
    Poly,
    /// The same with a cut pattern where the hand holds it.
    Grip,
    /// Oiled wood: its grain runs along the third way of the solid.
    Timber,
    /// Rubber in ridges.
    Tread,
    /// Leather, creased where it bends.
    Hide,
    /// The same thin and close about a hand: wrinkled at every joint, with a seam along each finger.
    Mitt,
    /// Hair in fine strands that run back over the head.
    Strands,
    Brass,
    /// A pane with a coat: the second colour is what it throws back.
    Lens,
    /// Paper or paint with lines of print in the second colour.
    Print,
    /// The band that tells a side, with a strip that throws light back.
    Band,
    /// Painted steel: a smooth enamel, chipped at its edges, dirty below and dusty on top.
    Enamel,
    /// Old paint that rust has taken, from the edges and from below: the second colour is the rust, the third bare metal.
    Weathered,
    // From here on what forms of a gun are finished with (finish.rs).
    /// Steel with a dull grey-black coat.
    Phosphate,
    /// Light metal with a hard coat.
    Anodised,
    /// Pressed steel, blued and oiled.
    Blued,
    /// The bolt and what it rubs: bare.
    Bright,
    /// Plastic as it comes out of the mould, and the same with points cut into it for the hand.
    Moulded,
    Stipple,
    /// Oiled wood.
    Oiled,
    /// Soft rubber.
    Pad,
    /// The dark inside of a hole.
    Hole,
    /// A coated lens. One sees through it where that is asked (bodycam_arms.rs).
    Glassy,
    /// Cloth of a sleeve that is made with its folds, and the leather of gloves.
    Woven,
    Glove,
}

#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub c: V,
    pub c2: V,
    pub c3: V,
    pub kind: Kind,
    pub seed: u32,
}

impl Paint {
    /// How much of a coat is gone where it rubs: the third colour says it for finishes, in parts of 255. None said: as it is for most.
    pub(super) fn rubbed(&self) -> f32 {
        if self.c3 == self.c { 1.0 } else { self.c3[0] / 255.0 }
    }
}

pub fn paint(kind: Kind, c: V) -> Paint {
    Paint { c, c2: c, c3: c, kind, seed: 0 }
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
    /// Made in a workshop (form.rs).
    Made(std::sync::Arc<super::form::Form>),
}

#[derive(Clone, Debug)]
pub struct Solid {
    /// From the space of the model into its own.
    m: [V; 3],
    /// The same ways, each one long, and how many metres one is along them.
    pub(super) axes: [V; 3],
    pub(super) long: V,
    o: V,
    pub(super) shape: Shape,
    pub paint: Paint,
    /// Two balls that hold all of it between them.
    pub ends: [(V, f32); 2],
    /// One ball about all of it: its middle and the square of its size.
    round: (V, f32),
    /// Too small or too close to the skin to throw a shadow that anybody would miss.
    pub fine: bool,
    /// Where it begins on what it is a part of, so that the weave runs on over a joint.
    pub along: f32,
    /// How much its cloth is creased at its one and its other end.
    pub crease: [f32; 2],
    /// How uneven the edge of a dome or the lower end of a drum is.
    pub rag: f32,
    /// A frame that several solids share, so that what is painted on them goes on from one to the next: a face.
    pub on: Option<([V; 3], V)>,
    /// What stands about it and keeps the sky from it, in its own space.
    pub air: Option<std::sync::Arc<super::form::Airs>>,
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub t: f32,
    /// Not one long yet, in the space of the solid.
    pub(super) n: V,
    pub(super) p: V,
    /// 1 on an edge that was taken off.
    pub(super) worn: f32,
}

impl Hit {
    /// The same, of a line that began so much nearer.
    pub fn after(self, by: f32) -> Self {
        Hit { t: self.t + by, ..self }
    }
}

#[inline]
pub(super) fn into(m: &[V; 3], v: V) -> V {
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
        let mut s = Solid { m: axes, axes: axes.map(unit), long: axes.map(|v| 1.0 / len(v).max(1e-9)), o, shape, paint, ends, round: ([0.0; 3], 0.0), fine: false, along: 0.0, crease: [0.0; 2], rag: 0.0, on: None, air: None };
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
        self.long = mul(self.long, by);
        self.o = mul(self.o, by);
        self.ends = self.ends.map(|(p, r)| (mul(p, by), r * by));
        self.on = self.on.map(|(m, o)| (m.map(|v| mul(v, 1.0 / by)), mul(o, by)));
        self.rounds();
    }

    /// Places of it that stand out farthest, in the model: what it rests on is among them.
    pub fn tips(&self) -> Vec<V> {
        let out = |p: V| add(self.o, add(add(mul(self.axes[0], p[0] * self.long[0]), mul(self.axes[1], p[1] * self.long[1])), mul(self.axes[2], p[2] * self.long[2])));
        match &self.shape {
            Shape::Made(form) => form.tips.iter().map(|p| out(*p)).collect(),
            Shape::Cube => (0..8).map(|k| out([0, 1, 2].map(|i| if k >> i & 1 == 1 { 1.0 } else { -1.0 }))).collect(),
            _ => self.ends.iter().flat_map(|(p, r)| (0..6).map(move |k| { let mut p = *p; p[k / 2] += if k % 2 == 0 { *r } else { -*r }; p })).collect(),
        }
    }

    /// A place and a way of the model as they are in its own space.
    pub fn within(&self, p: V) -> V {
        into(&self.m, sub(p, self.o))
    }

    pub fn within_way(&self, d: V) -> V {
        [dot(self.axes[0], d), dot(self.axes[1], d), dot(self.axes[2], d)]
    }

    /// How long a limb is between the middles of its ends.
    pub(super) fn long_of_limb(&self) -> f32 {
        if let Shape::Limb { high, .. } = self.shape { high } else { 0.0 }
    }

    /// It has flat sides.
    pub fn is_boxy(&self) -> bool {
        matches!(self.shape, Shape::Cube | Shape::Hull(_))
    }

    /// Moves it.
    pub fn shift(&mut self, by: V) {
        self.o = add(self.o, by);
        self.ends = self.ends.map(|(p, r)| (add(p, by), r));
        self.on = self.on.map(|(m, o)| (m, add(o, by)));
        self.rounds();
    }

    /// The least width of it that matters to the eye.
    pub fn thick(&self) -> f32 {
        self.ends[0].1.max(self.ends[1].1)
    }

    /// Whether a place is inside of it. A shadow is not asked for from there: one limb goes into the next.
    pub fn holds(&self, o: V) -> bool {
        let o = into(&self.m, sub(o, self.o));
        match &self.shape {
            Shape::Ball(_) => dot(o, o) < 1.0,
            Shape::Limb { high, ra, rb } => {
                let t = (o[1] / high).clamp(0.0, 1.0);
                let r = ra + (rb - ra) * t;
                o[0] * o[0] + (o[1] - high * t).powi(2) + o[2] * o[2] < r * r
            }
            Shape::Cube => o.iter().all(|v| v.abs() < 1.0),
            Shape::Drum => o[1].abs() < 1.0 && o[0] * o[0] + o[2] * o[2] < 1.0,
            Shape::Hull(planes) => planes.iter().all(|(n, high)| dot(*n, o) < *high),
            // Its skin is so exact that a line from it does not meet it again.
            Shape::Made(_) => false,
        }
    }

    /// As [`Solid::meets`], where only what is met before `least` counts.
    #[inline]
    pub fn meets_before(&self, o: V, d: V, least: f32) -> Option<Hit> {
        if let Shape::Made(form) = &self.shape {
            let (o, d) = (into(&self.m, sub(o, self.o)), into(&self.m, d));
            return form.meets(o, d, least).map(|(t, n, worn)| Hit { t, n, p: add(o, mul(d, t)), worn });
        }
        self.meets(o, d).filter(|h| h.t < least)
    }

    /// About how far along `d`, one long, it begins.
    pub fn begins(&self, o: V, d: V) -> f32 {
        let of_balls = || { let [(a, ra), (b, rb)] = self.ends; let u = sub(b, a); let t = (dot(sub(o, a), u) / dot(u, u).max(1e-9)).clamp(0.0, 1.0); len(sub(lerp(a, b, t), o)) - ra.max(rb) };
        if let Shape::Made(form) = &self.shape { form.begins(into(&self.m, sub(o, self.o)), into(&self.m, d)).unwrap_or_else(of_balls) } else { of_balls() }
    }

    /// Whether something of it may be met by lines that go apart from `d`, one long, by no more than `wide` a metre. True also where that is not known.
    pub fn is_near(&self, o: V, d: V, wide: f32) -> bool {
        let Shape::Made(form) = &self.shape else { return true };
        // A form keeps its measures, however large the solid is.
        let d = into(&self.m, d);
        form.is_near(into(&self.m, sub(o, self.o)), unit(d), wide)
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
                    let ragged = || if self.rag > 0.0 { self.rag * (noise(self.paint.seed ^ 41, mul(p, 5.0)).0 - 0.5) } else { 0.0 };
                    if t > 0.0 && cut.is_none_or(|(n, far)| dot(n, p) > far + ragged()) {
                        // From inside of the shell one sees its lining.
                        return Some(Hit { t, n: if dot(p, d) > 0.0 { mul(p, -1.0) } else { p }, p, worn: 0.0 });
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
                        return Some(Hit { t: t / long, n: [d2 * p[0], d2 * p[1] - high * y, d2 * p[2]], p, worn: 0.0 });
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
                best.map(|(t, n)| Hit { t: t / long, n, p: add(o, mul(rd, t)), worn: 0.0 })
            }
            Shape::Cube => slabs(o, d).map(|(t, n)| {
                // The light goes round its edges a little.
                let p = at(t);
                let soft = p.map(|v| (v * v * v * v).powi(3) * v.signum() * 0.7);
                Hit { t, n: add(n, soft), p, worn: 0.0 }
            }),
            Shape::Drum => {
                let (a, b, c) = (d[0] * d[0] + d[2] * d[2], o[0] * d[0] + o[2] * d[2], o[0] * o[0] + o[2] * o[2] - 1.0);
                let h = b * b - a * c;
                if h < 0.0 {
                    return None;
                }
                let t = (-b - h.sqrt()) / a.max(1e-12);
                let p = at(t);
                let ragged = if self.rag > 0.0 { self.rag * noise(self.paint.seed ^ 41, [p[0] * 1.6, 0.0, p[2] * 1.6]).0 } else { 0.0 };
                if t > 0.0 && p[1] <= 1.0 && p[1] >= -1.0 + ragged {
                    return Some(Hit { t, n: [p[0], 0.0, p[2]], p, worn: 0.0 });
                }
                let t = (-d[1].signum() - o[1]) / if d[1].abs() < 1e-9 { return None } else { d[1] };
                let p = at(t);
                (t > 0.0 && p[0] * p[0] + p[2] * p[2] <= 1.0).then_some(Hit { t, n: [0.0, -d[1].signum(), 0.0], p, worn: 0.0 })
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
                (near < far && near > 0.0).then(|| Hit { t: near, n, p: at(near), worn: 0.0 })
            }
            Shape::Made(form) => form.meets(o, d, f32::INFINITY).map(|(t, n, worn)| Hit { t, n, p: at(t), worn }),
        }
    }

    /// Whether a line comes so near that asking is worth it.
    #[inline]
    pub fn may_meet(&self, o: V, d: V) -> bool {
        near_line(self.round, o, d)
    }

    #[inline]
    pub fn normal(&self, h: &Hit) -> V {
        unit(add(add(mul(self.m[0], h.n[0]), mul(self.m[1], h.n[1])), mul(self.m[2], h.n[2])))
    }
}

/// Whether a line comes into a ball, given by its middle and the square of its size.
#[inline]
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
    /// What is added now throws no shadow.
    pub fine: bool,
    /// What is added now is painted by its place in this frame.
    pub on: Option<([V; 3], V)>,
}

impl Heap {
    pub fn push(&mut self, s: Solid) {
        if s.thick() >= self.least {
            self.all.push(Solid { fine: self.fine, on: self.on, ..s });
        }
    }

    /// Changes what was added last, if it was not too small to be added.
    pub fn with(&mut self, from: usize, change: impl Fn(&mut Solid)) {
        self.all[from..].iter_mut().for_each(change);
    }

    /// A sleeve or a leg of trousers: `along` metres after where its cloth begins, creased at its ends.
    #[allow(clippy::too_many_arguments)]
    pub fn sleeve(&mut self, a: V, b: V, ra: f32, rb: f32, side: V, along: f32, crease: [f32; 2], paint: Paint) {
        let from = self.all.len();
        self.flat_limb(a, b, ra, rb, side, 1.0, paint);
        self.with(from, |s| (s.along, s.crease) = (along, crease));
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
        // Asked for a side that is its own way, it takes another.
        let side = if dot(side, y).abs() > 0.95 { [y[1], y[2], y[0]] } else { side };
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

    /// A form in a frame of its own, as [`Heap::block`].
    pub fn made(&mut self, o: V, axes: [V; 3], form: &std::sync::Arc<super::form::Form>, air: &std::sync::Arc<super::form::Airs>, paint: Paint) {
        self.made_as(o, axes, [1.0; 3], form, air, paint);
    }

    /// The same drawn out or pressed together by so much along each of its ways.
    pub fn made_as(&mut self, o: V, axes: [V; 3], by: V, form: &std::sync::Arc<super::form::Form>, air: &std::sync::Arc<super::form::Airs>, paint: Paint) {
        let (lo, hi) = ([0, 1, 2].map(|k| form.lo[k] * by[k]), [0, 1, 2].map(|k| form.hi[k] * by[k]));
        let half = mul(sub(hi, lo), 0.5);
        let k = (0..3).max_by(|a, b| half[*a].total_cmp(&half[*b])).unwrap_or(0);
        let r = half[(k + 1) % 3].hypot(half[(k + 2) % 3]);
        let out = |p: V| add(o, add(add(mul(axes[0], p[0]), mul(axes[1], p[1])), mul(axes[2], p[2])));
        let (mid, end) = (out(lerp(lo, hi, 0.5)), mul(axes[k], half[k]));
        let mut s = Solid::new([0, 1, 2].map(|k| mul(axes[k], 1.0 / by[k])), o, Shape::Made(form.clone()), paint, [(sub(mid, end), r), (add(mid, end), r)]);
        s.air = Some(air.clone());
        self.push(s);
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

    /// The same said in a frame of its own: `o` its middle and `axes` its ways, one long each.
    pub fn block(&mut self, o: V, axes: [V; 3], planes: Vec<(V, f32)>, lo: V, hi: V, paint: Paint) {
        let half = mul(sub(hi, lo), 0.5);
        let k = (0..3).max_by(|a, b| half[*a].total_cmp(&half[*b])).unwrap_or(0);
        let r = half[(k + 1) % 3].hypot(half[(k + 2) % 3]);
        let out = |p: V| add(o, add(add(mul(axes[0], p[0]), mul(axes[1], p[1])), mul(axes[2], p[2])));
        let (mid, end) = (out(lerp(lo, hi, 0.5)), mul(axes[k], half[k]));
        self.push(Solid::new(axes, o, Shape::Hull(planes), paint, [(sub(mid, end), r), (add(mid, end), r)]));
    }
}

/// The three ways of a frame that looks along `fore`, with `up` as near above as it can be.
pub fn frame(fore: V, up: V) -> [V; 3] {
    let z = unit(fore);
    let x = unit(cross(up, z));
    [x, cross(z, x), z]
}

#[inline]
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
/// there, in metres: what is finer has given way to its middle. `flat`: 1 where the eye looks straight at it, 0 along its skin.
pub fn skin(s: &Solid, h: &Hit, at: V, point: f32, flat: f32) -> (V, V, f32) {
    if s.paint.kind as u8 >= Kind::Phosphate as u8 {
        return super::finish::skin(s, h, point);
    }
    if s.paint.kind as u8 >= Kind::Drab as u8 {
        return super::stuff::skin(s, h, at, point);
    }
    let (p, n) = (&s.paint, s.normal(h));
    // 1 near by, 0 when marks of this size are smaller than a point.
    let shows = |size: f32| 1.0 - step(size * 0.35, size * 1.1, point);
    // Metres along the solid in its own turn, so that marks go with a limb.
    let own = match (&s.on, &s.shape) {
        (Some((m, o)), _) => into(m, sub(at, *o)),
        (_, Shape::Limb { .. }) => [h.p[0], h.p[1] + s.along, h.p[2]],
        (_, Shape::Hull(_)) => at,
        _ => [h.p[0] * s.long[0], h.p[1] * s.long[1], h.p[2] * s.long[2]],
    };
    let fold = |amp: f32, by: V, fine: f32| -> (f32, V) {
        let amp = amp * shows(fine);
        if amp <= 0.01 {
            return (0.5, n);
        }
        let (v, g) = noise(p.seed, [own[0] * by[0], own[1] * by[1], own[2] * by[2]]);
        let g = add(add(mul(s.axes[0], g[0]), mul(s.axes[1], g[1])), mul(s.axes[2], g[2]));
        let g = sub(g, mul(n, dot(g, n)));
        (0.5 + (v - 0.5) * shows(fine), unit(sub(n, mul(g, amp))))
    };
    match p.kind {
        Kind::Cloth | Kind::Camo | Kind::Check | Kind::Striped => {
            let (v, bent) = fold(0.42, [8.0, 13.0, 8.0], 0.08);
            // Where a limb bends its cloth lies in rings.
            let (mut deep, mut bent) = (1.0, bent);
            if let Shape::Limb { high, .. } = s.shape {
                let k = (s.crease[0] * step(0.16, 0.02, h.p[1]) + s.crease[1] * step(0.16, 0.02, high - h.p[1])) * shows(0.035);
                if k > 0.02 {
                    let (v, g) = noise(p.seed ^ 191, [own[0] * 9.0 + own[1] * 6.0, own[1] * 36.0, own[2] * 9.0]);
                    let g = add(add(mul(s.axes[0], g[0] * 0.25), mul(s.axes[1], g[1])), mul(s.axes[2], g[2] * 0.25));
                    bent = unit(sub(bent, mul(sub(g, mul(n, dot(g, n))), 0.6 * k)));
                    deep = 1.0 - 0.45 * k * (0.62 - v).max(0.0);
                }
            }
            let (w, bent) = if shows(0.02) > 0.2 {
                let (w, g) = noise(p.seed ^ 77, [own[0] * 26.0 + own[1] * 13.0, own[1] * 27.0, own[2] * 26.0]);
                (w, unit(sub(bent, mul(sub(g, mul(n, dot(g, n))), 0.16 * shows(0.02)))))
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
                // Three centimetres wide on the outer side. Seen at a flat angle a point holds more of the cloth than it is wide.
                let wide = point / flat.max(0.08);
                let part = if h.p[0] > 0.0 { ((0.015 + wide / 2.0 - own[2].abs()) / wide.max(0.004)).clamp(0.0, 1.0) * (0.03 / wide).min(1.0) } else { 0.0 };
                c = lerp(c, p.c2, part * step(0.02, 0.2, flat));
            }
            (mul(c, (0.86 + 0.2 * v + 0.1 * w) * deep), bent, 0.0)
        }
        Kind::Canvas => {
            let (v, bent) = fold(0.3, [9.0, 9.0, 9.0], 0.08);
            let sewn = 1.0 + 0.07 * (own[1] * 150.0).sin() * shows(0.035);
            (mul(p.c, (0.84 + 0.26 * v) * sewn), bent, 0.02)
        }
        Kind::Skin => {
            let (v, bent) = fold(0.1, [30.0; 3], 0.03);
            (mul(p.c, 0.94 + 0.12 * v), bent, 0.05)
        }
        Kind::Face => (face(p, own, &shows), n, 0.06),
        Kind::Hair => {
            // Strands run back over the head, a few of them lighter.
            let (v, bent) = fold(0.45, [95.0, 38.0, 26.0], 0.02);
            let (w, _) = noise(p.seed ^ 8, mul(own, 24.0));
            (mul(p.c, 0.62 + 0.5 * v + 0.3 * w), bent, 0.1)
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
        _ => (p.c, n, 0.05),
    }
}

/// The paint of a head at a place on it: metres to its right, up, and to the front, from the middle between its ears.
fn face(p: &Paint, [x, y, z]: V, shows: &dyn Fn(f32) -> f32) -> V {
    let ax = x.abs();
    let front = step(0.02, 0.05, z);
    // 1 in the middle of a spot, 0 outside of it.
    let spot = |cx: f32, cy: f32, rx: f32, ry: f32| (1.0 - ((ax - cx) / rx).hypot((y - cy) / ry)).clamp(0.0, 1.0) * front;
    let (v, _) = noise(p.seed ^ 3, [x * 70.0, y * 70.0, z * 70.0]);
    let (w, _) = noise(p.seed ^ 6, [x * 230.0, y * 160.0, z * 230.0]);
    let (v, w) = (0.5 + (v - 0.5) * shows(0.03), 0.5 + (w - 0.5) * shows(0.008));
    let mut c = mul(p.c, 0.95 + 0.1 * v);
    // Blood in the cheeks, the nose and the ears; the holes of the eyes and the sides of the nose are darker.
    let red = [c[0] * 1.03, c[1] * 0.86, c[2] * 0.84];
    c = lerp(c, red, (spot(0.043, -0.022, 0.034, 0.03) + spot(0.0, -0.022, 0.02, 0.02) + step(0.074, 0.082, ax)).min(1.0) * 0.8);
    c = lerp(c, mul(p.c, 0.62), (spot(0.031, 0.007, 0.031, 0.021) * 1.5).min(1.0) * shows(0.04));
    c = lerp(c, mul(p.c, 0.74), (spot(0.021, -0.03, 0.011, 0.022) * 1.5).min(1.0) * shows(0.015));
    c = lerp(c, mul(p.c, 0.35), (spot(0.007, -0.036, 0.005, 0.004) * 2.0).min(1.0) * shows(0.006));
    // Lips, and the line between them.
    c = lerp(c, [p.c[0] * 0.82, p.c[1] * 0.58, p.c[2] * 0.56], (spot(0.0, -0.057, 0.027, 0.0105) * 2.5).min(1.0) * shows(0.02));
    c = lerp(c, mul(p.c, 0.32), (spot(0.0, -0.057, 0.025, 0.0028) * 3.0).min(1.0) * shows(0.006));
    // A beard grows thinner to its edge.
    let grown = (-0.05 - y + 0.55 * (ax - 0.026).max(0.0) + 0.02 * step(0.05, 0.0, z)).max(if ax < 0.03 { 0.009 - (y + 0.0435).abs() } else { -1.0 });
    let bare = (spot(0.0, -0.057, 0.027, 0.011) * 3.0).min(1.0);
    c = lerp(c, p.c3, step(-0.008, 0.012, grown + 0.016 * (v - 0.5)) * (0.55 + 0.45 * w) * step(-0.045, -0.015, z) * (1.0 - bare));
    c = lerp(c, [186.0, 180.0, 172.0], (spot(0.031, 0.005, 0.0135, 0.0062) * 5.0).min(1.0) * shows(0.007));
    c = lerp(c, [40.0, 30.0, 26.0], (spot(0.031, 0.0055, 0.0062, 0.0068) * 5.0).min(1.0) * shows(0.009));
    // The upper lid throws a line of shadow, the brows are hair.
    c = lerp(c, mul(p.c, 0.3), (spot(0.031, 0.0115, 0.0165, 0.0032) * 3.0).min(1.0) * shows(0.007));
    c = lerp(c, mul(p.c2, 0.75), (spot(0.033, 0.026 - 0.12 * (ax - 0.033), 0.021, 0.0058) * 2.2).min(1.0) * 0.8 * shows(0.012));
    // The edge of the hair: uneven over the forehead, down before the ear, and round behind it.
    let edge = (0.62 * y - 0.78 * z + 0.0115).max((0.006 - (z - 0.006).abs()).min(y + 0.034).min(ax - 0.05)) + 0.02 * (v - 0.5) + 0.006 * (w - 0.5);
    lerp(c, mul(p.c2, 0.8 + 0.3 * w), step(-0.004, 0.005, edge))
}

/// The colour that comes to the eye from a hit. `open`: how much of the sun gets there; `to_eye` and `n` in the world, one long.
pub fn lights(style: &Style, kind: Kind, c: V, n: V, gloss: f32, open: f32, shut: f32, to_eye: V) -> V {
    if kind as u8 >= Kind::Phosphate as u8 {
        return super::finish::lights(style, kind, c, n, gloss, open, shut, to_eye);
    }
    if kind as u8 >= Kind::Drab as u8 {
        return super::stuff::lights(style, kind, c, n, gloss, open, shut, to_eye);
    }
    let light = style.light(n, open).map(|v| v * 1.12);
    // Grass and sand throw a part of the day back at what does not look up: a side in the shadow is dark, not black.
    let thrown = 0.5 - 0.5 * n[1];
    let mut out = [0, 1, 2].map(|k| c[k] * (light[k] + [0.33, 0.31, 0.24][k] * thrown * (style.sunlight[k] + style.skylight[k])) * shut);
    if gloss > 0.0 {
        // The sun itself in what shines, and the sky at a flat angle.
        let half = unit(add(style.sun, to_eye));
        let glint = dot(n, half).max(0.0).powi(if gloss > 0.4 { 60 } else { 18 }) * open * gloss;
        let flat = (1.0 - dot(n, to_eye).clamp(0.0, 1.0)).powi(4);
        let back = sub(mul(n, 2.0 * dot(n, to_eye)), to_eye);
        let sky = lerp([74.0, 78.0, 62.0], lerp(style.sky[1], style.sky[0], back[1].clamp(0.0, 1.0)), step(-0.08, 0.12, back[1]));
        let mirrors = if kind == Kind::Glass { 0.28 + 0.6 * flat } else { gloss * (0.1 + if kind == Kind::Metal { 1.3 } else { 0.55 } * flat) } * shut;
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
            assert!(s.holds([0.0, 1.0, 0.05]) && !s.holds([0.0, 1.0, 0.12]) && !s.holds([0.5, 1.0, 0.0]));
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
