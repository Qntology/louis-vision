//! Things of a house that are only drawn: what is round, thin or aslant and cannot be said with upright boxes. A railing, the bottle on a water dispenser, a
//! clock, paper on the floor. Each is a heap of true solids that never moves. It stops no look and no round and holds no foot: what does that is a box among
//! the blocks (furniture.rs), and what hides stays the same with and without `detailed`.

use super::figure::solid::{add, mul, sub, unit, Heap, Kind, Paint, V};
use super::figure::Model;

/// One thing, made once when the island is made.
#[derive(Clone, Debug)]
pub struct Prop {
    /// The house it is in and the storey it stands on, and whether it goes up to the next one, as a railing does.
    pub house: u32,
    pub storey: u32,
    pub climbs: bool,
    /// Where it stands, on its floor, and the box about it over the ground.
    pub at: V,
    pub lo: [f32; 2],
    pub hi: [f32; 2],
    /// Farther than this it is not drawn: it would be a few points.
    pub reach: f32,
    /// About its place, in the ways of the world.
    pub solids: Vec<super::figure::solid::Solid>,
    /// Where the ground is dark under it and a hand about it, from its place, so that it does not seem to float.
    pub dark: Vec<super::figure::Dark>,
}

impl Prop {
    /// Its shape as it is drawn where a point of the picture is `point` metres wide: what is much thinner than that is left out.
    pub fn model(&self, point: f32) -> Option<Model> {
        let least = point * 0.3;
        let all: Vec<_> = self.solids.iter().filter(|s| s.thick() >= least).cloned().collect();
        if all.is_empty() {
            return None;
        }
        let mut m = Model::new(self.at, 0.0, all);
        m.in_detail(Vec::new());
        // It stands in a room: no shadow of its own is thrown on the floor, which asks the most of a picture.
        m.from_y = -1.0e9;
        m.dark = self.dark.clone();
        Some(m)
    }

    /// The middle of its box over the ground, and half of its longer side.
    pub fn middle(&self) -> ([f32; 2], f32) {
        ([(self.lo[0] + self.hi[0]) / 2.0, (self.lo[1] + self.hi[1]) / 2.0], (self.hi[0] - self.lo[0]).max(self.hi[1] - self.lo[1]) / 2.0)
    }

    /// How far along a line over the ground, from `o` and one long in `d`, its box begins.
    pub fn begins(&self, o: [f32; 2], d: [f32; 2]) -> Option<f32> {
        let (mut near, mut far) = (0.0f32, f32::INFINITY);
        for k in 0..2 {
            if d[k].abs() < 1e-7 {
                if o[k] < self.lo[k] || o[k] > self.hi[k] {
                    return None;
                }
                continue;
            }
            let (a, b) = ((self.lo[k] - o[k]) / d[k], (self.hi[k] - o[k]) / d[k]);
            near = near.max(a.min(b));
            far = far.min(a.max(b));
        }
        (near <= far).then_some(near)
    }
}

/// One solid of a thing, in the measure of the thing: `x` from its left along the wall, `y` up from the floor, `z` from the wall into the room.
#[derive(Clone, Copy, Debug)]
enum Op {
    Cube(V, V),
    /// Its middle, half its size along its own right, up and fore, and those ways.
    Leaning(V, V, [V; 3]),
    Limb(V, V, f32, f32),
    Drum(V, V, f32),
    Ball(V, f32),
    /// A ball drawn out: half its size along x, up and along z.
    Egg(V, V),
}

/// A thing while it is made. Where it stands is said only when it is done: how long it is comes before the search for its place.
#[derive(Default)]
pub struct Build {
    ops: Vec<(Op, Paint)>,
}

const UPRIGHT: [V; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

impl Build {
    pub fn new() -> Self {
        Build::default()
    }

    /// A box from one corner to the other.
    pub fn cube(&mut self, lo: V, hi: V, paint: Paint) {
        self.ops.push((Op::Cube(lo, hi), paint));
    }

    /// A box that leans: its middle, half its size along its own right, up and fore, and those ways.
    pub fn leaning(&mut self, mid: V, half: V, ways: [V; 3], paint: Paint) {
        self.ops.push((Op::Leaning(mid, half, ways), paint));
    }

    /// Round from one place to another, so thick at each.
    pub fn limb(&mut self, a: V, b: V, ra: f32, rb: f32, paint: Paint) {
        self.ops.push((Op::Limb(a, b, ra, rb), paint));
    }

    /// A tube of one thickness.
    pub fn tube(&mut self, a: V, b: V, r: f32, paint: Paint) {
        self.limb(a, b, r, r, paint);
    }

    /// Round with flat ends.
    pub fn drum(&mut self, a: V, b: V, r: f32, paint: Paint) {
        self.ops.push((Op::Drum(a, b, r), paint));
    }

    pub fn ball(&mut self, at: V, r: f32, paint: Paint) {
        self.ops.push((Op::Ball(at, r), paint));
    }

    /// Soft and lumpy: a ball drawn out, half so large along x, up and along z.
    pub fn egg(&mut self, at: V, half: V, paint: Paint) {
        self.ops.push((Op::Egg(at, half), paint));
    }

    pub fn is_empty(&self) -> bool {
        self.ops.is_empty()
    }

    /// Takes over what another has made, moved: `x0` along the wall, and into the room from `z0`, or turned about so that it faces the wall, with its
    /// old z counted back from there.
    pub fn takes(&mut self, other: Build, [x0, y0, z0]: V, turned: bool) {
        let s = if turned { -1.0 } else { 1.0 };
        let at = |[x, y, z]: V| [x + x0, y + y0, z0 + s * z];
        self.ops.extend(other.ops.into_iter().map(|(op, paint)| {
            let op = match op {
                Op::Cube(a, b) => Op::Cube(at(a), at(b)),
                // A way of the box that lies along z looks the other way; the box itself is the same on both sides.
                Op::Leaning(m, half, ways) => Op::Leaning(at(m), half, ways.map(|[x, y, z]| [x, y, s * z])),
                Op::Limb(a, b, ra, rb) => Op::Limb(at(a), at(b), ra, rb),
                Op::Drum(a, b, r) => Op::Drum(at(a), at(b), r),
                Op::Ball(o, r) => Op::Ball(at(o), r),
                Op::Egg(o, half) => Op::Egg(at(o), half),
            };
            (op, paint)
        }));
    }

    /// The thing in the world itself: x is x, and z is z, from this place.
    pub fn done(self, origin: V, house: u32, storey: u32, reach: f32) -> Prop {
        self.stands(origin, [1.0, 0.0, 0.0], [0.0, 0.0, 1.0], None, house, storey, reach)
    }

    /// The thing as it stands in a house: the place of x = 0, y = 0, z = 0 and the ways of x and z there, each one long and level. With `mirrored` x is
    /// counted from the other end, which is so far.
    #[allow(clippy::too_many_arguments)]
    pub fn stands(self, origin: V, x: V, z: V, mirrored: Option<f32>, house: u32, storey: u32, reach: f32) -> Prop {
        let at = |[u, y, w]: V| add(add(mul(x, mirrored.map_or(u, |long| long - u)), mul(z, w)), [0.0, y, 0.0]);
        let mut heap = Heap::default();
        // The box of the ground under it. The balls about the ends of a solid say more than there is of it where it has flat ends.
        let (mut lo, mut hi) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
        let mut takes = |p: V, r: [f32; 2]| {
            for (k, i) in [(0usize, 0usize), (1, 2)] {
                lo[k] = lo[k].min(origin[i] + p[i] - r[k]);
                hi[k] = hi[k].max(origin[i] + p[i] + r[k]);
            }
        };
        for (op, paint) in self.ops {
            let had = heap.all.len();
            if let Op::Drum(a, b, r) = op {
                let (a, b) = (at(a), at(b));
                let way = unit(sub(b, a));
                let round = [0usize, 2].map(|i| r * (1.0 - way[i] * way[i]).max(0.0).sqrt());
                takes(a, round);
                takes(b, round);
            }
            match op {
                Op::Cube(lo, hi) => {
                    let (a, b) = (at(lo), at(hi));
                    let mid = std::array::from_fn(|k| (a[k] + b[k]) / 2.0);
                    let half = std::array::from_fn(|k| ((b[k] - a[k]) / 2.0).abs().max(0.0015));
                    heap.cube(mid, half, UPRIGHT, paint);
                }
                Op::Leaning(mid, half, ways) => {
                    let o = at([0.0; 3]);
                    heap.cube(at(mid), half, ways.map(|w| unit(sub(at(w), o))), paint);
                }
                Op::Limb(a, b, ra, rb) => heap.limb(at(a), at(b), ra, rb, paint),
                Op::Drum(a, b, r) => heap.drum(at(a), at(b), r, paint),
                Op::Ball(o, r) => heap.ball(at(o), [r; 3], UPRIGHT, paint),
                Op::Egg(o, half) => {
                    let zero = at([0.0; 3]);
                    let ways = UPRIGHT.map(|w| unit(sub(at(w), zero)));
                    heap.ball(at(o), half, ways, paint);
                }
            }
            if matches!(op, Op::Drum(..)) {
                continue;
            }
            for s in &heap.all[had..] {
                if s.is_boxy() {
                    s.tips().into_iter().for_each(|t| takes(t, [0.0; 2]));
                } else {
                    s.ends.iter().for_each(|(p, r)| takes(*p, [*r; 2]));
                }
            }
        }
        Prop { house, storey, climbs: false, at: origin, lo, hi, reach, solids: heap.all, dark: Vec::new() }
    }
}

/// Paint of one colour.
pub fn plain(c: V) -> Paint {
    super::figure::solid::paint(Kind::Plain, c)
}

/// Painted or bare metal.
pub fn metal(c: V) -> Paint {
    super::figure::solid::paint(Kind::Metal, c)
}

pub fn of(kind: Kind, c: V) -> Paint {
    super::figure::solid::paint(kind, c)
}

/// Paper with lines of print.
pub fn printed(c: V, ink: V, seed: u32) -> Paint {
    Paint { c2: ink, seed, ..super::figure::solid::paint(Kind::Print, c) }
}
