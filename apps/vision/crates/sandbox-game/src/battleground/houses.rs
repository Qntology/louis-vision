//! Houses and rocks as they are drawn with `close`: every house has one design from its place and the seed, and every rock a shape of its own.
//! What stands where comes from rooms.rs and world.rs and stays. Only one thing is added to it: a pitched roof is made of low slabs too, so
//! that it also stops looks and rounds where it is seen. All paint, sizes and shapes are ours.

use std::sync::OnceLock;

use sandbox_world::rng::{hash2, value_noise, Rng};

use super::doors::{Door, Leaf, HALF_GAP, HALF_SINGLE};
use super::look::Style;
use super::rooms::{House, Works, HIGH, SLAB, STOREY};
use super::view::{Line, View, H};
use super::world::{Block, Solid, CELL};

#[path = "fine_walls.rs"]
mod fine_walls;
pub(super) use fine_walls::{Beam, Lately};

type C = [f32; 3];

/// How thick a slab of a pitched roof is: what is drawn as one slope is that much finer than what blocks.
pub(super) const LAYER: f32 = 0.25;
/// Half a wall, and how far a roof stands out over the middle of it.
pub(super) const HALF_WALL: f32 = 0.1;
/// Farther than this a wall is only its colour, its openings and its light.
const PLAIN_M: f32 = 130.0;
/// The sun is asked for once for so many rows: shadows are soft at their edge anyway.
const SUN_ROWS: usize = 2;

fn mix(a: C, b: C, t: f32) -> C {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn times(a: C, by: f32) -> C {
    [a[0] * by, a[1] * by, a[2] * by]
}

fn floor(v: f32) -> i32 {
    let i = v as i32;
    i - i32::from((i as f32) > v)
}

/// 0 below `a`, 1 above `b`, smooth between.
fn rise(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn dice01(seed: u64, a: i32, b: i32) -> f32 {
    (hash2(seed, a, b) & 0xffff) as f32 / 65535.0
}

/// The part of a point `px` wide at `x` that lies between `a` and `b`.
fn band(x: f32, a: f32, b: f32, px: f32) -> f32 {
    (((x + px / 2.0).min(b) - (x - px / 2.0).max(a)) / px).clamp(0.0, 1.0)
}

/// The part of a point that is covered by lines `wide` broad, one every `period`: far away it is what they cover together, without a sparkle.
fn lines(x: f32, period: f32, wide: f32, px: f32) -> f32 {
    let upto = |v: f32| { let n = floor(v / period) as f32; n * wide + (v - n * period).min(wide) };
    (upto(x + px / 2.0) - upto(x - px / 2.0)) / px
}

/// 1 where something so broad is several points wide, 0 where it is smaller than two.
fn seen(broad: f32, px: f32) -> f32 {
    ((broad / px - 1.0) * 0.5).clamp(0.0, 1.0)
}

const SIDE: usize = 256;

/// Clouds that repeat without a seam, and the same ever coarser. Reading them is much cheaper than making them for every point, and from the
/// coarser ones what is smaller than a point has gone already.
fn paper() -> &'static [Vec<f32>] {
    static PAPER: OnceLock<Vec<Vec<f32>>> = OnceLock::new();
    PAPER.get_or_init(|| {
        // Two copies laid over each other at the border make it go on without a seam.
        let one = |x: f32, y: f32| (0..6).map(|o| value_noise(77 + o, x * (4 << o) as f32, y * (4 << o) as f32) * 0.62f32.powi(o as i32)).sum::<f32>();
        let mut first = vec![0.0f32; SIDE * SIDE];
        for (i, v) in first.iter_mut().enumerate() {
            let (x, y) = ((i % SIDE) as f32 / SIDE as f32, (i / SIDE) as f32 / SIDE as f32);
            let (a, b) = (rise(0.7, 1.0, x), rise(0.7, 1.0, y));
            let wrapped = |x: f32, y: f32| one(x + 4.0, y + 4.0);
            *v = (wrapped(x, y) * (1.0 - a) + wrapped(x - 1.0, y) * a) * (1.0 - b) + (wrapped(x, y - 1.0) * (1.0 - a) + wrapped(x - 1.0, y - 1.0) * a) * b;
        }
        let mean = first.iter().sum::<f32>() / first.len() as f32;
        let spread = (first.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / first.len() as f32).sqrt();
        first.iter_mut().for_each(|v| *v = (0.5 + (*v - mean) / spread * 0.19).clamp(0.0, 1.0));
        let mut all = vec![first];
        while all[all.len() - 1].len() > 1 {
            let last = &all[all.len() - 1];
            let side = SIDE >> (all.len() - 1);
            let half = side / 2;
            all.push((0..half * half).map(|i| (i % half * 2, i / half * 2)).map(|(x, y)| (last[y * side + x] + last[y * side + x + 1] + last[(y + 1) * side + x] + last[(y + 1) * side + x + 1]) / 4.0).collect());
        }
        all
    })
}

/// Clouds, 0 to 1 and 0.5 in the middle; `u` and `v` in whole sheets of paper, `px` how much of a sheet a point is wide.
pub(super) fn cloud(u: f32, v: f32, px: f32) -> f32 {
    let paper = paper();
    let mut level = 0;
    let mut wide = px * SIDE as f32 * 0.8;
    while wide > 1.0 && level + 1 < paper.len() {
        wide *= 0.5;
        level += 1;
    }
    let side = SIDE >> level;
    let (x, y) = (u * side as f32, v * side as f32);
    let (i, j) = (floor(x), floor(y));
    let (fx, fy) = (x - i as f32, y - j as f32);
    let mask = side as i32 - 1;
    let (i0, i1, j0, j1) = ((i & mask) as usize, ((i + 1) & mask) as usize, (j & mask) as usize * side, ((j + 1) & mask) as usize * side);
    let sheet = &paper[level];
    let (a, b) = (sheet[j0 + i0] + (sheet[j0 + i1] - sheet[j0 + i0]) * fx, sheet[j1 + i0] + (sheet[j1 + i1] - sheet[j1 + i0]) * fx);
    a + (b - a) * fy
}

/// Two sheets of cloud over each other, `a` and `b` metres wide and the second one turned: a single one comes back after some metres, and on a
/// long wall one sees that.
fn two(u: f32, v: f32, px: f32, a: f32, b: f32) -> f32 {
    let other = cloud((0.87 * u + 0.49 * v) / b + 0.37, (0.87 * v - 0.49 * u) / b, px / b);
    0.5 + (cloud(u / a, v / a, px / a) + other - 1.0) * 0.72
}

/// The part of the way from `p` to `q` that lies in a field from `r[0]` to `r[1]` and from `r[2]` to `r[3]`, and the side it comes in by: one of
/// [`Drawn::face`], or 0 if it begins inside.
fn crosses(p: [f32; 2], q: [f32; 2], r: [f32; 4]) -> (f32, f32, usize) {
    let (mut from, mut to, mut by) = (0.0f32, 1.0f32, 0);
    for k in 0..2 {
        let (o, way, lo, hi) = (p[k], q[k] - p[k], r[k * 2], r[k * 2 + 1]);
        if way.abs() < 1e-6 {
            if o < lo || o > hi {
                return (0.0, 0.0, 0);
            }
            continue;
        }
        let (a, b) = ((lo - o) / way, (hi - o) / way);
        let first = [[LEFT, RIGHT], [DOWN, UP]][k][usize::from(way < 0.0)];
        if a.min(b) > from {
            (from, by) = (a.min(b), first);
        }
        to = to.min(a.max(b));
    }
    if from < to { (from, to, by) } else { (0.0, 0.0, 0) }
}

/// The sides of what stands out of a wall: against the way the wall is measured, along it, up and down.
const LEFT: usize = 1;
const RIGHT: usize = 2;
const UP: usize = 3;
const DOWN: usize = 4;
/// Farther than this what stands out of a wall is flat: it would stand out by less than a point.
const DEEP_M: f32 = 45.0;

/// What a point of an outer wall shows.
struct Drawn {
    c: C,
    /// How much of the sky reaches it, and how much of the sun that comes to this wall.
    sky: f32,
    open: f32,
    /// 0: it looks where the wall looks, else where one of the four sides of a fitting does.
    face: usize,
}

/// Something that stands out of a wall, at one point of the wall: how much of the point its front and its side cover, where on the front the
/// look meets it, which side that is, and how much of the point lies in its shadow.
struct Stands {
    front: f32,
    side: f32,
    s: f32,
    v: f32,
    face: usize,
    shade: f32,
}

/// What is under the paint of a wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Within {
    Bricks,
    Blocks,
    Boards,
    Sheets,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Made {
    Plaster,
    /// Bare blocks between beams of concrete.
    Blocks,
    /// Boards, upright or lying.
    Timber(bool),
    /// Corrugated sheets.
    Metal,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cover {
    Tiles,
    Sheets,
    Straw,
    Slab,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Floor {
    Tiles,
    Planks,
    Screed,
}

/// A door or a window as its wall sees it: from where to where along the wall and above its floor.
#[derive(Clone, Copy, Debug)]
struct Gap {
    a: f32,
    b: f32,
    low: f32,
    high: f32,
    door: bool,
}

/// One side of a pitched roof: what lies behind it is roof. `slope`: it is covered, else it is a wall.
#[derive(Clone, Copy, Debug)]
pub(super) struct Plane {
    pub(super) n: [f32; 3],
    pub(super) c: f32,
    pub(super) slope: bool,
}

/// Everything about how one house looks.
#[derive(Clone, Debug)]
pub(super) struct Design {
    seed: u64,
    /// Its number among the houses.
    number: u32,
    lo: [f32; 2],
    hi: [f32; 2],
    floor: f32,
    made: Made,
    wall: C,
    trim: C,
    door: C,
    shutter: Option<C>,
    /// Colours of a foot and of corners that are set off, if they are.
    foot: Option<C>,
    corners: bool,
    worn: f32,
    cover: Cover,
    roof: C,
    /// How much of the roof is rust or moss.
    rust: f32,
    pub(super) planes: Vec<Plane>,
    /// The top of the walls, and of the roof.
    pub(super) eaves: f32,
    pub(super) top: f32,
    rooms: [C; 3],
    below: Option<C>,
    ceiling: C,
    boards_above: bool,
    floors: [Floor; 3],
    floor_paint: C,
    pipe: bool,
    cable: bool,
    /// By storey and side: 0 to z, 1 to x, 2 and 3 the other way.
    gaps: [[Option<Gap>; 4]; 3],
    /// Where a side of a storey has more than one, as on the maps of the raids: the others, by storey and side.
    more: Vec<(u8, u8, Gap)>,
    /// Where its clouds begin: no two houses are stained alike.
    shift: [f32; 2],
    /// Whether the plaster has come off in places.
    bricks: bool,
    /// A shed, a store or a hut: only its doors are open to the outside.
    blind: bool,
    /// It stands under the roof of a works: neither sun nor sky comes to its walls.
    within: bool,
    /// Half of how wide its doorways are: one leaf or two hang in them.
    doorway: f32,
    /// The middles of the openings of each storey, how large they are, and the way out through them.
    lights: [Vec<([f32; 3], f32, [f32; 3])>; 3],
    storeys: usize,
    /// Along which axis the stairs run, where they begin, how far they go and which way.
    stairs: [Option<(usize, f32, f32, f32)>; 2],
}

/// How much light a window lets in.
const WINDOW_LIGHT: f32 = 2.2;

const PAINTS: [C; 9] = [
    [214.0, 209.0, 196.0], [196.0, 158.0, 96.0], [134.0, 180.0, 172.0], [198.0, 148.0, 134.0], [164.0, 161.0, 153.0], [162.0, 184.0, 196.0], [206.0, 188.0, 150.0], [156.0, 170.0, 138.0], [188.0, 124.0, 92.0],
];

/// Seen from inside or outside, a side of a house and what is above its floor.
struct Spot<'a> {
    /// Along the wall, above the floor of the ground storey, above the floor of this one, and above the earth outside.
    s: f32,
    up: f32,
    v: f32,
    g: f32,
    /// How much of the wall a point covers, along and up.
    ps: f32,
    pv: f32,
    /// How far the look slides along the wall, and up, for every metre something stands out of it.
    lean: [f32; 2],
    /// The same for the way to the sun, if that shines on this side.
    sun: Option<[f32; 2]>,
    /// 1 where one sees how far things stand out, 0 far away.
    deep: f32,
    /// With more detail (fine_walls.rs).
    fine: bool,
    /// What changes slowly over a wall, at the two heights about the last row: which of them, and what.
    slow: Option<&'a std::cell::Cell<(i32, [f32; 6], [f32; 6])>>,
}

impl Spot<'_> {
    /// Clouds as wide as a man are not asked for at every row but every three centimetres up the wall, and between two of them it is something between.
    fn slowly(&self, make: impl Fn(f32) -> [f32; 6]) -> [f32; 6] {
        const APART: f32 = 0.03;
        let Some(kept) = self.slow.filter(|_| self.pv < APART / 2.0) else { return make(self.up) };
        let key = floor(self.up / APART);
        let (was, mut low, mut high) = kept.get();
        if was != key {
            let at = |k: i32| make(k as f32 * APART);
            (low, high) = (if was == key - 1 { high } else { at(key) }, if was == key + 1 { low } else { at(key + 1) });
            kept.set((key, low, high));
        }
        let t = self.up / APART - key as f32;
        std::array::from_fn(|k| low[k] + (high[k] - low[k]) * t)
    }

    /// Looks at something that stands `out` metres out of the wall, from `r[0]` to `r[1]` along it and `r[2]` to `r[3]` above the floor.
    fn stands(&self, r: [f32; 4], out: f32) -> Stands {
        let out = out * self.deep;
        let (s, v) = (self.s - self.lean[0] * out, self.v - self.lean[1] * out);
        let front = band(s, r[0], r[1], self.ps) * band(v, r[2], r[3], self.pv);
        let mut it = Stands { front, side: 0.0, s, v, face: 0, shade: 0.0 };
        if out > 0.0 {
            let (from, to, face) = crosses([s, v], [self.s, self.v], r);
            if face > 0 {
                it.side = ((to - from) * ((self.s - s).abs() / self.ps + (self.v - v).abs() / self.pv)).min(1.0) * (1.0 - front);
                it.face = face;
            }
            if let Some(sun) = self.sun {
                let way = [sun[0] * out, sun[1] * out];
                let (from, to, _) = crosses([self.s, self.v], [self.s + way[0], self.v + way[1]], r);
                it.shade = ((to - from) * way[0].hypot(way[1]) / (0.015 + self.ps.max(self.pv))).min(1.0);
            }
        }
        it
    }
}

impl Drawn {
    /// Puts something on the wall: its shadow first, then its side, then its front.
    fn put(&mut self, it: &Stands, front: C, side: C) {
        self.open *= 1.0 - it.shade;
        if it.side > 0.0 {
            self.c = mix(self.c, side, it.side);
            if it.side > 0.5 {
                (self.face, self.open, self.sky) = (it.face, 1.0, 0.9);
            }
        }
        if it.front > 0.0 {
            self.c = mix(self.c, front, it.front);
            if it.front > 0.5 {
                (self.face, self.open, self.sky) = (0, 1.0, 1.0);
            }
        }
    }
}

impl Design {
    fn of(home: &House, number: u32, seed: u64) -> Self {
        let place = hash2(seed ^ 0x686f_7573_65, (home.lo[0] * 16.0) as i32, (home.lo[1] * 16.0) as i32);
        let mut dice = Rng::new(place);
        let tint = |dice: &mut Rng, c: C, by: f32| { let all = dice.range_f32(1.0 - by, 1.0 + by * 0.6); c.map(|v| v * all * dice.range_f32(1.0 - by * 0.3, 1.0 + by * 0.3)) };
        let made = match dice.next_f32() {
            v if v < 0.5 => Made::Plaster,
            v if v < 0.68 => Made::Blocks,
            v if v < 0.86 => Made::Timber(dice.below(2) == 0),
            _ if home.storeys == 1 => Made::Metal,
            _ => Made::Plaster,
        };
        let paint = PAINTS[dice.below(9) as usize];
        let wall = match made {
            // Years of sun take the strength out of every paint.
            Made::Plaster => { let c = tint(&mut dice, paint, 0.12); mix(c, [0.36 * c[0] + 0.5 * c[1] + 0.14 * c[2]; 3], dice.range_f32(0.05, 0.4)) }
            Made::Blocks => tint(&mut dice, [174.0, 168.0, 156.0], 0.12),
            // Some wood was painted once.
            Made::Timber(_) => { let old = [164.0, 142.0, 116.0]; let c = if dice.next_f32() < 0.5 { mix(old, paint, 0.75) } else { old }; tint(&mut dice, c, 0.2) }
            Made::Metal => { let c = [[150.0, 156.0, 158.0], [122.0, 146.0, 158.0], [128.0, 144.0, 122.0], [164.0, 118.0, 94.0]][dice.below(4) as usize]; tint(&mut dice, c, 0.12) }
        };
        let trims = [[218.0, 214.0, 202.0], [116.0, 92.0, 68.0], [84.0, 104.0, 112.0], [150.0, 144.0, 132.0], [88.0, 108.0, 84.0]];
        let trim = trims[dice.below(5) as usize];
        let trim = tint(&mut dice, trim, 0.1);
        let doors = [[130.0, 96.0, 68.0], [78.0, 108.0, 122.0], [92.0, 116.0, 88.0], [138.0, 128.0, 112.0], [120.0, 58.0, 46.0]];
        let door = doors[dice.below(5) as usize];
        let door = tint(&mut dice, door, 0.15);
        let worn = (0.25 + 0.75 * dice.next_f32()).min(1.0);
        let (w, d) = (home.hi[0] - home.lo[0], home.hi[1] - home.lo[1]);
        let eaves = home.floor + home.storeys as f32 * STOREY;
        let (cover, roof) = match (made, dice.next_f32()) {
            (Made::Plaster, v) if v < 0.55 => (Cover::Tiles, tint(&mut dice, [168.0, 96.0, 66.0], 0.16)),
            (Made::Plaster, v) if v < 0.8 => (Cover::Sheets, tint(&mut dice, [146.0, 148.0, 146.0], 0.12)),
            (Made::Blocks, v) if v < 0.35 => (Cover::Sheets, tint(&mut dice, [146.0, 146.0, 142.0], 0.14)),
            (Made::Timber(_), v) if v < 0.3 && home.storeys == 1 => (Cover::Straw, tint(&mut dice, [154.0, 132.0, 92.0], 0.14)),
            (Made::Timber(_), v) if v < 0.5 => (Cover::Tiles, tint(&mut dice, [138.0, 90.0, 68.0], 0.16)),
            (Made::Timber(_) | Made::Metal, _) => { let c = [[148.0, 150.0, 150.0], [152.0, 92.0, 70.0], [104.0, 128.0, 134.0]][dice.below(3) as usize]; (Cover::Sheets, tint(&mut dice, c, 0.12)) }
            _ => (Cover::Slab, tint(&mut dice, [150.0, 146.0, 138.0], 0.1)),
        };
        // The outline of the flat slab that lies on the walls: the pitched roof stands on it and never leaves it.
        let (lo, hi) = ([home.lo[0] - 0.3, home.lo[1] - 0.3], [home.hi[0] + 0.3, home.hi[1] + 0.3]);
        let mut planes = Vec::new();
        let mut top = eaves;
        if cover != Cover::Slab {
            let steep = match cover { Cover::Straw => dice.range_f32(0.62, 0.8), Cover::Tiles => dice.range_f32(0.4, 0.58), _ => dice.range_f32(0.26, 0.46) };
            // The ridge along the longer side; 0: x, 1: z.
            let ridge = usize::from(d > w);
            let shape = if made == Made::Metal && dice.next_f32() < 0.6 { 2 } else { u32::from(cover == Cover::Straw || dice.next_f32() < 0.35) };
            let slope = |axis: usize, sign: f32, steep: f32| {
                let long = (1.0 + steep * steep).sqrt();
                let mut n = [0.0, 1.0 / long, 0.0];
                n[axis * 2] = sign * steep / long;
                let edge = if sign > 0.0 { hi[axis] } else { lo[axis] };
                Plane { n, c: n[1] * eaves + n[axis * 2] * edge, slope: true }
            };
            let wall = |axis: usize, sign: f32| { let mut n = [0.0; 3]; n[axis * 2] = sign; Plane { n, c: sign * if sign > 0.0 { hi[axis] } else { lo[axis] }, slope: false } };
            let across = 1 - ridge;
            match shape {
                // Two slopes and two gables, four slopes, or one from side to side.
                0 => { planes.extend([slope(across, 1.0, steep), slope(across, -1.0, steep), wall(ridge, 1.0), wall(ridge, -1.0)]); top += steep * (hi[across] - lo[across]) / 2.0; }
                1 => { planes.extend([slope(across, 1.0, steep), slope(across, -1.0, steep), slope(ridge, 1.0, steep), slope(ridge, -1.0, steep)]); top += steep * (hi[across] - lo[across]) / 2.0; }
                _ => { let steep = steep * 0.45; planes.extend([slope(across, 1.0, steep), wall(across, -1.0), wall(ridge, 1.0), wall(ridge, -1.0)]); top += steep * (hi[across] - lo[across]); }
            }
        }
        let rooms = [[204.0, 199.0, 184.0], [186.0, 196.0, 180.0], [202.0, 182.0, 150.0], [176.0, 190.0, 196.0], [208.0, 190.0, 178.0], [178.0, 172.0, 160.0]];
        let rough = matches!(made, Made::Metal) || matches!(made, Made::Timber(_)) && dice.next_f32() < 0.6;
        let mut room = || { let c = rooms[dice.below(6) as usize]; if rough { mix(wall, [150.0, 126.0, 98.0], 0.6) } else { tint(&mut dice, c, 0.08) } };
        let rooms = [room(), room()];
        let below = (!rough && dice.next_f32() < 0.45).then(|| { let c = [[122.0, 142.0, 132.0], [146.0, 112.0, 88.0], [112.0, 128.0, 142.0], [152.0, 146.0, 132.0]][dice.below(4) as usize]; tint(&mut dice, c, 0.1) });
        let lies = |dice: &mut Rng| match dice.below(5) { 0 | 1 => Floor::Tiles, 2 | 3 => Floor::Planks, _ => Floor::Screed };
        let floors = [if made == Made::Metal { Floor::Screed } else { lies(&mut dice) }, if dice.next_f32() < 0.7 { Floor::Planks } else { Floor::Tiles }];
        let mut gaps = [[None::<Gap>; 4]; 3];
        let mut more = Vec::new();
        let doors: Vec<usize> = home.openings.iter().filter(|o| !o.window).map(|o| side_of(o.out)).collect();
        // People live in houses of plaster and in those with two storeys; of what is built of sheets, bare blocks or boards most only keeps things.
        let stores = match made { Made::Metal => 1.0, Made::Blocks => 0.9, Made::Timber(_) => 0.8, Made::Plaster => 0.0 };
        let works = home.works != Works::No;
        let blind = if works { home.works == Works::Dim } else { home.storeys == 1 && dice01(place, 5, 90) < stores };
        // Where people live a door has one leaf; a shed, a store and a larger house have two.
        let one_leaf = if blind { if matches!(made, Made::Timber(_)) { 0.55 } else { 0.0 } } else if w * d > 130.0 { 0.75 } else { 1.0 };
        let doorway = if works || dice01(place, 6, 90) < one_leaf { HALF_SINGLE } else { HALF_GAP };
        let open = || home.openings.iter().filter(|o| !(blind && o.window) || o.is_well(home.floor));
        for o in open().filter(|o| !o.is_well(home.floor)) {
            let k = side_of(o.out);
            let half = if !o.window { doorway } else if !works && doors.contains(&k) { 1.1 } else { 0.9 };
            let s = if k % 2 == 0 { o.at[0] - home.lo[0] } else { o.at[2] - home.lo[1] };
            let own = &mut gaps[(o.storey as usize).min(2)][k];
            if let (true, Some(was)) = (works, *own) {
                more.push((o.storey.min(2) as u8, k as u8, was));
            }
            *own = Some(Gap { a: s - half, b: s + half, low: if o.window { 1.0 } else { 0.0 }, high: 2.2, door: !o.window });
        }
        let mut lights = [Vec::new(), Vec::new(), Vec::new()];
        for o in open() {
            lights[(o.storey as usize).min(2)].push((o.at, if o.window { WINDOW_LIGHT } else { 2.18 * 2.0 * doorway }, [o.out.sin(), 0.0, o.out.cos()]));
        }
        let stairs = [home.stairs, home.upper].map(|flight| flight.map(|(foot, head)| {
            let axis = usize::from((head[2] - foot[2]).abs() > (head[0] - foot[0]).abs());
            let run = head[axis * 2] - foot[axis * 2];
            // Foot and head lie a step before and behind them.
            (axis, foot[axis * 2] + 0.6 * run.signum(), run.abs() - 1.2, run.signum())
        }));
        let look = Design {
            shift: [dice01(place, 1, 90) * 47.0, dice01(place, 2, 90) * 31.0],
            bricks: dice01(place, 3, 90) < 0.5,
            blind,
            within: works,
            doorway,
            lights,
            storeys: home.storeys as usize,
            stairs,
            seed: place,
            number,
            lo: home.lo,
            hi: home.hi,
            floor: home.floor,
            made,
            wall,
            trim,
            door,
            shutter: (matches!(made, Made::Plaster | Made::Timber(_)) && dice.next_f32() < 0.45).then_some(door),
            foot: (made == Made::Plaster && dice.next_f32() < 0.65).then(|| { let c = [[128.0, 122.0, 112.0], [146.0, 104.0, 82.0], [106.0, 118.0, 122.0]][dice.below(3) as usize]; tint(&mut dice, c, 0.1) }),
            corners: made == Made::Blocks || dice.next_f32() < 0.4,
            worn,
            cover,
            roof,
            rust: dice.next_f32(),
            planes,
            eaves,
            top,
            // The third storey, where there is one, has dice of its own: nobody else's room is of another colour for it.
            rooms: [rooms[0], rooms[1], mix(rooms[1], [[196.0, 186.0, 164.0], [168.0, 184.0, 188.0], [190.0, 170.0, 150.0]][(dice01(place, 9, 90) * 2.99) as usize], 0.6)],
            below,
            ceiling: if rough { [138.0, 114.0, 86.0] } else { [196.0, 192.0, 182.0] },
            boards_above: rough || dice.next_f32() < 0.4,
            floors: [floors[0], floors[1], if dice01(place, 10, 90) < 0.8 { Floor::Planks } else { Floor::Tiles }],
            floor_paint: { let c = [[176.0, 150.0, 122.0], [150.0, 158.0, 156.0], [170.0, 112.0, 86.0], [190.0, 184.0, 170.0]][dice.below(4) as usize]; tint(&mut dice, c, 0.1) },
            pipe: made != Made::Metal && dice.next_f32() < 0.6,
            cable: dice.next_f32() < 0.6,
            gaps,
            more,
        };
        if works { look.of_a_works(home) } else { look }
    }

    /// What is built for machines and not to live in: flat roofs, concrete, painted plaster and sheets, floors of screed.
    fn of_a_works(self, home: &House) -> Self {
        let made = if home.works == Works::Hall { Made::Metal } else { [Made::Plaster, Made::Blocks, Made::Plaster, Made::Metal][(self.seed >> 17) as usize % 4] };
        // Nobody sleeps or writes between sheets of iron: small rooms and houses of more than one storey have plaster.
        let small = (home.hi[0] - home.lo[0]) * (home.hi[1] - home.lo[1]) < 90.0;
        let made = if home.works != Works::Hall && made == Made::Metal && (small || home.storeys > 1) { Made::Plaster } else { made };
        let wall = match made { Made::Metal => [138.0, 146.0, 150.0], Made::Blocks => [170.0, 164.0, 152.0], _ => [[178.0, 184.0, 172.0], [190.0, 178.0, 152.0], [160.0, 174.0, 184.0]][(self.seed >> 21) as usize % 3] };
        Design { made, wall, cover: Cover::Slab, planes: Vec::new(), top: self.eaves, shutter: None, pipe: false, boards_above: false, ceiling: [148.0, 150.0, 150.0], floors: [Floor::Screed; 3], ..self }
    }

    /// The slabs that stop looks and rounds under the slopes: each as broad as the roof is at half its height.
    fn slabs(&self) -> Vec<Block> {
        let (lo, hi) = ([self.lo[0] - 0.3, self.lo[1] - 0.3], [self.hi[0] + 0.3, self.hi[1] + 0.3]);
        (0..)
            .map(|k| self.eaves + k as f32 * LAYER)
            .take_while(|y| y + LAYER * 0.5 < self.top)
            .map(|y| {
                let mut b = Block { lo, hi, y: [y, (y + LAYER).min(self.top)], solid: Solid::Slope };
                for p in &self.planes {
                    let axis = usize::from(p.n[2] != 0.0);
                    let edge = (p.c - p.n[1] * (y + LAYER / 2.0)) / p.n[axis * 2];
                    if p.n[axis * 2] > 0.0 { b.hi[axis] = b.hi[axis].min(edge) } else { b.lo[axis] = b.lo[axis].max(edge) }
                }
                b
            })
            .filter(|b| (0..2).all(|k| b.hi[k] - b.lo[k] > 0.05))
            .collect()
    }

    /// The gap of a side that is nearest to a place along it.
    fn gap_near(&self, storey: usize, side: usize, s: f32) -> Option<Gap> {
        let far = |g: &Gap| ((g.a + g.b) / 2.0 - s).abs();
        let first = self.gaps[storey][side];
        if self.more.is_empty() { first } else { first.into_iter().chain(self.more.iter().filter(|m| (m.0 as usize, m.1 as usize) == (storey, side)).map(|m| m.2)).min_by(|a, b| far(a).total_cmp(&far(b))) }
    }

    /// Whether no gap of a side comes nearer than `off` to what is `half` broad on both sides of a place.
    fn clear_of_gaps(&self, storey: usize, side: usize, s: f32, half: f32, off: f32) -> bool {
        let clear = |g: &Gap| s + half < g.a - off || s - half > g.b + off;
        self.gaps[storey][side].as_ref().is_none_or(clear) && self.more.iter().filter(|m| (m.0 as usize, m.1 as usize) == (storey, side)).all(|m| clear(&m.2))
    }

    /// Up to where a place is in it. On the roof of a part of a works stands the next.
    fn ends_at(&self) -> f32 {
        if self.within { self.eaves - 0.1 } else { self.eaves }
    }

    fn storey(&self, y: f32) -> usize {
        usize::from(y - self.floor > HIGH + 0.1) + usize::from(self.storeys > 2 && y - self.floor > HIGH + STOREY + 0.1)
    }

    /// How light it is at a place inside that looks along `n`: 1 on the whole, more near a door or a window that it faces, less at the back.
    /// `shut`: the halves of its doorways, side by side, through which nothing comes in.
    fn daylight(&self, storey: usize, p: [f32; 3], n: [f32; 3], shut: [[bool; 2]; 4]) -> f32 {
        let glow: f32 = self.lights[storey].iter().map(|(at, large, out)| {
            let large = if storey > 0 || *large == WINDOW_LIGHT { *large } else { large * shut[side_of(out[0].atan2(out[2]))].iter().map(|s| if *s { 0.0 } else { 0.5 }).sum::<f32>() };
            let way: [f32; 3] = std::array::from_fn(|k| at[k] - p[k]);
            let square = way.iter().map(|v| v * v).sum::<f32>();
            let faces = (way[0] * n[0] + way[1] * n[1] + way[2] * n[2]) / square.max(0.01).sqrt();
            large * (0.4 + 0.6 * faces.max(0.0)) / (1.6 + square)
        }).sum();
        (0.76 + 0.62 * glow).min(1.5)
    }

    /// What comes in through its openings to a place, whichever way that looks: more than 1 close to a door.
    fn glow(&self, p: [f32; 3], shut: [[bool; 2]; 4]) -> f32 {
        let storey = self.storey(p[1]);
        self.lights[storey].iter().map(|(at, large, out)| {
            let large = if storey > 0 || *large == WINDOW_LIGHT { *large } else { large * shut[side_of(out[0].atan2(out[2]))].iter().map(|s| if *s { 0.0 } else { 0.5 }).sum::<f32>() };
            let square: f32 = (0..3).map(|k| (at[k] - p[k]).powi(2)).sum();
            1.6 * large / (1.6 + square)
        }).sum()
    }

    /// How much of the sun comes through a door or a window onto a place inside, with more detail: softer at its edge the farther it has come, and with the
    /// shadow of the bars that hold the panes.
    fn let_in_softly(&self, p: [f32; 3], sun: [f32; 3], shut: [[bool; 2]; 4]) -> f32 {
        let storey = self.storey(p[1]);
        let base = self.floor + storey as f32 * STOREY;
        let way = |k: usize| { let (o, d) = (p[k * 2], sun[k * 2]); if d.abs() < 1e-4 { f32::INFINITY } else { (if d > 0.0 { self.hi[k] } else { self.lo[k] } - o) / d } };
        let (tx, tz) = (way(0), way(1));
        let (t, side) = if tx < tz { (tx, if sun[0] > 0.0 { 1 } else { 3 }) } else { (tz, if sun[2] > 0.0 { 0 } else { 2 }) };
        let (v, s) = (p[1] + sun[1] * t - base, if side % 2 == 0 { p[0] + sun[0] * t - self.lo[0] } else { p[2] + sun[2] * t - self.lo[1] });
        let Some(g) = self.gap_near(storey, side, s).filter(|g| !(g.door && shut[side][usize::from(s > (g.a + g.b) / 2.0)])) else { return 0.0 };
        let soft = 0.006 + 0.0093 * t;
        let past = |off: f32| (off / (2.0 * soft) + 0.5).clamp(0.0, 1.0);
        let whole = past((s - g.a).min(g.b - s)) * past((v - g.low).min(g.high - v));
        if g.door || whole <= 0.0 {
            return whole;
        }
        let bar = |x: f32, at: f32, half: f32| past(half - (x - at).abs());
        let tall = g.high - g.low;
        let bars = bar(s, (g.a + g.b) / 2.0, 0.03).max(bar(v, g.low + tall * 0.62 + 0.02, 0.02)).max(1.0 - past((s - g.a).min(g.b - s).min(v - g.low).min(g.high - v) - 0.05));
        // The glass is not clean.
        whole * (1.0 - bars) * (0.80 + 0.2 * cloud(s / 0.9, v / 0.9, soft))
    }

    /// Whether the sun falls through a door or a window onto a place inside.
    fn let_in(&self, p: [f32; 3], sun: [f32; 3], shut: [[bool; 2]; 4]) -> bool {
        let storey = self.storey(p[1]);
        let base = self.floor + storey as f32 * STOREY;
        let way = |k: usize| { let (o, d) = (p[k * 2], sun[k * 2]); if d.abs() < 1e-4 { f32::INFINITY } else { (if d > 0.0 { self.hi[k] } else { self.lo[k] } - o) / d } };
        let (tx, tz) = (way(0), way(1));
        let (t, side) = if tx < tz { (tx, if sun[0] > 0.0 { 1 } else { 3 }) } else { (tz, if sun[2] > 0.0 { 0 } else { 2 }) };
        let (v, s) = (p[1] + sun[1] * t - base, if side % 2 == 0 { p[0] + sun[0] * t - self.lo[0] } else { p[2] + sun[2] * t - self.lo[1] });
        self.gap_near(storey, side, s).is_some_and(|g| !(g.door && shut[side][usize::from(s > (g.a + g.b) / 2.0)]) && s > g.a && s < g.b && v > g.low && v < g.high)
    }
}

/// How all houses of an island look, and which block belongs to which of them.
#[derive(Debug)]
pub struct Homes {
    designs: Vec<Design>,
    of: Vec<u32>,
    /// The number of the first block that closes the wall between two storeys, and whose they are; and of the first slab of a pitched roof.
    first_rim: u32,
    rims: Vec<u32>,
    first_slab: u32,
    /// The doors, house by house, where those of each begin, and the number of the first leaf among the blocks.
    pub(super) doors: Vec<Door>,
    pub(super) doors_from: Vec<u32>,
    pub(super) first_leaf: u32,
    /// The shape of every rock, by the number of its block.
    rocks: Vec<Boulder>,
    rock_of: std::collections::HashMap<u32, u32>,
    /// The colour of what stands loose in a works, by the number of its block.
    pub(super) paint: std::collections::HashMap<u32, C>,
    /// What people live with, box by box (furniture.rs).
    pub(super) pieces: std::collections::HashMap<u32, super::furniture::Piece>,
    /// What a round finds in things whose looks do not say it (through_walls.rs).
    pub(super) matter: std::collections::HashMap<u32, super::through_walls::Matter>,
    /// Where furniture keeps the light from the floor, by house and storey.
    pub(super) shades: std::collections::HashMap<(u32, u32), Vec<super::furniture::Shade>>,
    /// What of the houses is only drawn (props.rs).
    pub(super) props: Vec<super::props::Prop>,
    /// Which houses stand on a square of the grid.
    near: Vec<Vec<u32>>,
    cells: usize,
}

/// Which side of its house an opening is on, from the way out through it: 0 to z, 1 to x, 2 and 3 the other way.
pub(super) fn side_of(out: f32) -> usize {
    ((out / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize
}

impl Homes {
    /// Lays the slabs of pitched roofs behind all other blocks, so that those keep their numbers, and before them what closes the wall at the
    /// height of the upper floor: over the stairs one saw, and shot, through a slit from side to side of a house.
    /// Every window that is left gets a pane, and in houses that have none the wall is whole.
    pub fn build(seed: u64, houses: &mut [House], blocks: &mut Vec<Block>, cells: usize) -> Self {
        let designs: Vec<Design> = houses.iter().enumerate().map(|(i, h)| Design::of(h, i as u32, seed)).collect();
        // The blocks of a house lie one after the other and end with its roof.
        let mut of = Vec::new();
        let mut home = 0;
        for b in blocks.iter() {
            if home == houses.len() {
                break;
            }
            of.push(home as u32);
            home += usize::from(b.solid == Solid::Roof);
        }
        let mut first = 0;
        for (i, h) in houses.iter_mut().enumerate() {
            let last = first + of[first..].iter().take_while(|k| **k == i as u32).count();
            if designs[i].blind && h.works == Works::No {
                for o in h.openings.iter().filter(|o| o.window) {
                    // The sill goes up to the lintel. A pane that was there becomes a part of the wall about it.
                    let sill = blocks[first..last].iter_mut().find(|b| b.solid == Solid::Wall && b.y[1] < o.at[1] && [(0, 0), (1, 2)].iter().all(|(k, a)| o.at[*a] > b.lo[*k] && o.at[*a] < b.hi[*k]));
                    sill.expect("every window has a sill").y[1] = o.at[1] - 1.6 + 2.2;
                    if let Some(pane) = o.pane {
                        blocks[pane as usize].solid = Solid::Wall;
                    }
                }
                h.openings.retain(|o| !o.window);
            }
            first = last;
        }
        // The wall comes nearer from both sides to where a single leaf hangs.
        let mut first = 0;
        for (i, h) in houses.iter().enumerate() {
            let last = first + of[first..].iter().take_while(|k| **k == i as u32).count();
            // Those of a works are built as wide as they are.
            let less = if h.works == Works::No { HALF_GAP - designs[i].doorway } else { 0.0 };
            for o in h.openings.iter().filter(|o| !o.window && less > 0.0) {
                let (k, floor) = (side_of(o.out) % 2, o.at[1] - 1.2);
                for b in blocks[first..last].iter_mut().filter(|b| b.solid == Solid::Wall && b.y[0] < floor && b.y[1] > floor + 2.5 && (b.lo[1 - k] + b.hi[1 - k] - 2.0 * o.at[(1 - k) * 2]).abs() < 0.02) {
                    if (b.hi[k] - o.at[k * 2] + HALF_GAP).abs() < 0.01 { b.hi[k] += less }
                    if (b.lo[k] - o.at[k * 2] - HALF_GAP).abs() < 0.01 { b.lo[k] -= less }
                }
            }
            first = last;
        }
        let (mut rocks, mut rock_of) = (Vec::new(), std::collections::HashMap::new());
        for (i, b) in blocks.iter().enumerate().filter(|(_, b)| b.solid == Solid::Rock) {
            rock_of.insert(i as u32, rocks.len() as u32);
            rocks.push(Boulder::of(b, seed));
        }
        let first_rim = blocks.len() as u32;
        let mut rims = Vec::new();
        // The walls end in the middle of each other, so outside a corner was missing at every edge of a house: a post fills it.
        for (i, h) in houses.iter().enumerate() {
            for (storey, corner) in (0..h.storeys).flat_map(|s| (0..4).map(move |c| (s, c))) {
                let base = h.floor + storey as f32 * STOREY;
                let k = [corner & 1, corner >> 1];
                let edge: [[f32; 2]; 2] = std::array::from_fn(|a| if k[a] == 0 { [h.lo[a] - HALF_WALL, h.lo[a]] } else { [h.hi[a], h.hi[a] + HALF_WALL] });
                let y = [if storey == 0 { base - 1.0 } else { base }, base + if storey + 1 < h.storeys { STOREY } else { HIGH }];
                blocks.push(Block { lo: [edge[0][0], edge[1][0]], hi: [edge[0][1], edge[1][1]], y, solid: Solid::Wall });
                rims.push(i as u32);
            }
        }
        for (i, h) in houses.iter().enumerate().filter(|(_, h)| h.storeys > 1) {
            for (level, k, at) in (1..h.storeys).flat_map(|l| [(0, h.lo[0]), (0, h.hi[0]), (1, h.lo[1]), (1, h.hi[1])].map(|(k, at)| (l as f32, k, at))) {
                let y = [h.floor + (level * STOREY - SLAB), h.floor + level * STOREY];
                let mut b = Block { lo: h.lo, hi: h.hi, y, solid: Solid::Wall };
                (b.lo[k], b.hi[k]) = (at - HALF_WALL, at + HALF_WALL);
                blocks.push(b);
                rims.push(i as u32);
            }
        }
        for (i, h) in houses.iter_mut().enumerate() {
            let floor = h.floor;
            for o in h.openings.iter_mut().filter(|o| o.window && o.pane.is_none() && !o.is_well(floor)) {
                let k = side_of(o.out);
                let (base, along) = (o.at[1] - 1.6, k % 2);
                let Some(g) = designs[i].gap_near((o.storey as usize).min(2), k, o.at[along * 2] - h.lo[along]).filter(|g| !g.door) else { continue };
                let mut b = Block { lo: [o.at[0] - 0.02, o.at[2] - 0.02], hi: [o.at[0] + 0.02, o.at[2] + 0.02], y: [base + g.low, base + g.high], solid: Solid::Glass };
                (b.lo[along], b.hi[along]) = (h.lo[along] + g.a, h.lo[along] + g.b);
                o.pane = Some(blocks.len() as u32);
                blocks.push(b);
                rims.push(i as u32);
            }
        }
        let first_leaf = blocks.len() as u32;
        let doors = super::doors::hang(houses, |i| designs[i].doorway, first_leaf, |i, side| dice01(designs[i].seed, side as i32, 8) < 0.5);
        let doors_from = (0..houses.len() as u32).map(|i| doors.partition_point(|d| d.house < i) as u32).collect();
        for d in &doors {
            blocks.push(d.block());
            rims.push(d.house);
            // What keeps a sound in is shut with it.
            houses[d.house as usize].openings.iter_mut().filter(|o| !o.window && side_of(o.out) == d.side).for_each(|o| o.pane = Some(d.leaf));
        }
        let first_slab = blocks.len() as u32;
        designs.iter().for_each(|d| blocks.extend(d.slabs()));
        let mut near = vec![Vec::new(); cells * cells];
        let cell = |v: f32| ((v / CELL).max(0.0) as usize).min(cells - 1);
        for (i, h) in houses.iter().enumerate() {
            for z in cell(h.lo[1])..=cell(h.hi[1]) {
                for x in cell(h.lo[0])..=cell(h.hi[0]) {
                    near[z * cells + x].push(i as u32);
                }
            }
        }
        Homes { designs, of, first_rim, rims, first_slab, doors, doors_from, first_leaf, rocks, rock_of, paint: Default::default(), pieces: Default::default(), matter: Default::default(), shades: Default::default(), props: Vec::new(), near, cells }
    }

    /// Slabs are not drawn themselves: the roof on them is.
    pub fn is_slab(&self, i: u32) -> bool {
        i >= self.first_slab
    }

    pub(super) fn rock(&self, i: u32) -> Option<&Boulder> {
        self.rock_of.get(&i).map(|k| &self.rocks[*k as usize])
    }

    /// Where a ray meets the rock with this number, in lengths of `d`: what one sees beside a stone one can also hit. Feet stay out of its box.
    pub fn meets_a_rock(&self, i: u32, o: [f32; 3], d: [f32; 3]) -> Option<f32> {
        self.rock(i)?.meets(o, d).map(|m| m.t)
    }

    /// What one steps on in a room, and on the flights between: as they are drawn.
    pub(super) fn underfoot(&self, house: usize, storey: u32, stairs: bool, at: [f32; 2]) -> super::sound::Floor {
        use super::sound::Floor as Under;
        let d = &self.designs[house];
        if stairs {
            return if d.seed >> 5 & 1 == 0 { Under::Wood } else { Under::Concrete };
        }
        if d.pool((storey as usize).min(2), at[0] - d.lo[0], at[1] - d.lo[1], 0.01) > 0.5 {
            return Under::Puddle;
        }
        match d.floors[(storey as usize).min(2)] { Floor::Tiles => Under::Tile, Floor::Planks => Under::Wood, Floor::Screed => Under::Concrete }
    }

    /// Whether water stands on the ground floor of a works there.
    pub(super) fn is_wet(&self, at: [f32; 3]) -> bool {
        self.all_over(at[0], at[2]).any(|d| d.within && (at[1] - d.floor).abs() < 0.4 && d.pool(0, at[0] - d.lo[0], at[2] - d.lo[1], 0.01) > 0.5)
    }

    /// The house a place is in, between its walls and under its roof.
    pub(super) fn house_at(&self, p: [f32; 3]) -> Option<u32> {
        self.over(p[0], p[2]).filter(|d| (0..2).all(|k| p[k * 2] > d.lo[k] && p[k * 2] < d.hi[k]) && p[1] > d.floor - 0.3 && p[1] < d.eaves).map(|d| d.number)
    }

    /// Of a place in a room: whether that has no windows, and what its openings give there (lamp.rs).
    pub(super) fn lets_in(&self, p: [f32; 3], shut: &dyn Fn(u32) -> [[bool; 2]; 4]) -> Option<(bool, f32)> {
        // In a works one stands over another: the first that holds this height.
        let d = self.all_over(p[0], p[2]).find(|d| (0..2).all(|k| p[k * 2] > d.lo[k] && p[k * 2] < d.hi[k]) && p[1] > d.floor - 0.3 && p[1] < d.ends_at())?;
        Some((d.blind, d.glow(p, shut(d.number))))
    }

    pub(super) fn light_in(&self, house: u32, p: [f32; 3], shut: [[bool; 2]; 4]) -> (bool, f32) {
        let d = &self.designs[house as usize];
        (d.blind, d.glow(p, shut))
    }

    /// Houses before somebody who looks along `yaw` whose rooms are dim by day, or at night all.
    pub(super) fn dim_near(&self, eye: [f32; 3], yaw: f32, reach: f32, all: bool) -> Vec<u32> {
        let near = |d: &&Design| {
            let (dx, dz) = ((d.lo[0] + d.hi[0]) / 2.0 - eye[0], (d.lo[1] + d.hi[1]) / 2.0 - eye[2]);
            let half = (d.hi[0] - d.lo[0]).hypot(d.hi[1] - d.lo[1]) / 2.0;
            dx.hypot(dz) < reach + half && dx * yaw.sin() + dz * yaw.cos() > -half
        };
        self.designs.iter().filter(|d| all || d.blind).filter(near).map(|d| d.number).collect()
    }

    /// Between which distances a line over the ground goes through a house, wall to wall.
    pub(super) fn crossed(&self, house: u32, o: [f32; 2], w: [f32; 2]) -> Option<[f32; 2]> {
        let d = &self.designs[house as usize];
        let (mut near, mut far) = (0.0f32, f32::INFINITY);
        for k in 0..2 {
            let by = if w[k].abs() < 1e-6 { 1e-6 } else { w[k] };
            let (a, b) = ((d.lo[k] - o[k]) / by, (d.hi[k] - o[k]) / by);
            (near, far) = (near.max(a.min(b)), far.min(a.max(b)));
        }
        (near < far).then_some([near, far])
    }

    pub(super) fn holds(&self, house: u32, y: f32) -> bool {
        let d = &self.designs[house as usize];
        y > d.floor - 0.3 && y < d.ends_at()
    }

    /// What the wall is made of that a block belongs to.
    pub(super) fn made_of(&self, i: u32) -> Option<Within> {
        self.design(i).map(|d| match d.made {
            Made::Plaster => Within::Bricks,
            Made::Blocks => Within::Blocks,
            Made::Timber(_) => Within::Boards,
            Made::Metal => Within::Sheets,
        })
    }

    pub(super) fn design(&self, i: u32) -> Option<&Design> {
        self.of.get(i as usize).or_else(|| self.rims.get(i.checked_sub(self.first_rim)? as usize)).map(|h| &self.designs[*h as usize])
    }

    fn over(&self, x: f32, z: f32) -> Option<&Design> {
        self.all_over(x, z).next()
    }

    fn all_over(&self, x: f32, z: f32) -> impl Iterator<Item = &Design> + '_ {
        let (a, b) = ((x.max(0.0) / CELL) as usize, (z.max(0.0) / CELL) as usize);
        let near = if a >= self.cells || b >= self.cells { None } else { self.near.get(b * self.cells + a) };
        near.into_iter().flatten().map(|h| &self.designs[*h as usize]).filter(move |d| x > d.lo[0] - HALF_WALL && x < d.hi[0] + HALF_WALL && z > d.lo[1] - HALF_WALL && z < d.hi[1] + HALF_WALL)
    }

    /// Whether a place of a works lies in one of its houses, and not under the sky.
    fn is_roofed(&self, p: [f32; 3]) -> bool {
        self.all_over(p[0], p[2]).any(|d| (0..2).all(|k| p[k * 2] > d.lo[k] && p[k * 2] < d.hi[k]) && p[1] > d.floor - 0.3 && p[1] < d.ends_at())
    }

    /// By how much the paint of a thing in a room of a house has to change, so that it is as light as the boxes beside it.
    pub(super) fn indoors(&self, style: &Style, game: &super::world::Battle, house: usize, at: [f32; 3]) -> Option<C> {
        let n = [0.6, 0.55, 0.58];
        let p = [at[0], at[1] + 0.9, at[2]];
        // What belongs to no house may stand in one all the same: in a hall, or under the roof of a garage.
        let h = self.designs.get(house).or_else(|| self.all_over(p[0], p[2]).find(|d| (0..2).all(|k| p[k * 2] > d.lo[k] && p[k * 2] < d.hi[k]) && p[1] > d.floor - 0.3 && p[1] < d.ends_at()))?;
        let room = in_a_room(style, n, 0.0, h.daylight(h.storey(at[1] + 0.3), p, n, game.shut_sides(h.number)));
        let open = super::figure::solid::lights(style, super::figure::solid::Kind::Plain, [100.0; 3], n, 0.0, 0.0, 1.0, n);
        Some([0, 1, 2].map(|k| (room[k] * 100.0 / open[k].max(1.0)).clamp(0.35, 2.2)))
    }

    /// The colour of something loose in a works, a little uneven.
    fn painted(&self, i: u32, u: f32, v: f32, p: f32) -> Option<C> {
        self.paint.get(&i).map(|c| times(*c, 0.92 + 0.16 * cloud(u / 1.7 + i as f32 * 0.37, v / 1.7, p / 1.7)))
    }
}

/// Farther off nobody tells what stands in a room through its window.
const PIECES_M: f32 = 45.0;
/// The grey of unpainted concrete.
const CONCRETE: C = [156.0, 151.0, 142.0];
const RUST: C = [122.0, 70.0, 44.0];
const DIRT: C = [112.0, 94.0, 70.0];

fn bricks(seed: u64, s: f32, v: f32, ps: f32, pv: f32) -> C {
    let row = floor(v / 0.08);
    let s = s + 0.12 * (row & 1) as f32;
    let tone = 0.5 + (dice01(seed, floor(s / 0.24), row) - 0.5) * seen(0.08, ps.max(pv));
    let joint = 1.0 - (1.0 - lines(s, 0.24, 0.014, ps)) * (1.0 - lines(v, 0.08, 0.014, pv));
    mix(mix([126.0, 76.0, 58.0], [168.0, 112.0, 86.0], tone), [158.0, 148.0, 132.0], joint)
}

fn stones(seed: u64, c: C, s: f32, v: f32, ps: f32, pv: f32) -> C {
    let row = floor(v / 0.2);
    let s = s + 0.2 * (row & 1) as f32;
    let tone = 0.5 + (dice01(seed, floor(s / 0.4), row) - 0.5) * seen(0.2, ps.max(pv));
    // Mortar stands back: dark above, light on what it lies on.
    let joint = 1.0 - (1.0 - lines(s, 0.4, 0.016, ps)) * (1.0 - lines(v, 0.2, 0.016, pv));
    times(c, (0.88 + 0.24 * tone) * (1.0 - 0.3 * joint) * (1.0 + 0.08 * lines(v - 0.18, 0.2, 0.02, pv)))
}

/// Boards: `x` across them, `y` along them. `laps`: each covers the upper edge of the one below.
fn boards(seed: u64, c: C, x: f32, y: f32, px: f32, py: f32, broad: f32, laps: bool) -> C {
    let k = floor(x / broad);
    let near = seen(broad, px);
    let one = dice01(seed, k, 7);
    let tone = 0.5 + (one - 0.5) * near;
    let part = x / broad - k as f32;
    let lap = if laps { 1.0 + 0.14 * (0.5 - part) * near } else { 1.0 };
    let gap = lines(x, broad, 0.014, px);
    // The grain runs along the board, and every board ends somewhere.
    let grain = cloud(x / 0.5, y / 7.0 + one * 5.0, (px / 0.5).max(py / 7.0));
    let ends = lines(y + one * 3.0, 3.1, 0.012, py) * near;
    times(c, (0.8 + 0.4 * tone) * lap * (0.82 + 0.36 * grain) * (1.0 - 0.6 * gap.max(ends)))
}

/// Corrugated sheets, `x` across the waves and `y` along them. The light on the waves is part of it.
fn sheets(seed: u64, c: C, x: f32, y: f32, px: f32, py: f32, rust: f32) -> C {
    let p = px.max(py);
    let wave = (x / 0.11 * std::f32::consts::TAU).sin() * seen(0.11, px);
    let (col, row) = (floor(x / 0.88), floor(y / 2.4));
    let one = 0.5 + (dice01(seed, col, row) - 0.5) * seen(0.88, p);
    // Rust eats from the ends of a sheet and along its seams.
    let end = (y / 2.4 - row as f32 - 0.5).abs() * 2.0;
    let cloudy = cloud(x / 3.1 + one, y / 5.3, p / 4.0) * 0.6 + 0.4 * cloud(x / 0.9, y / 3.7 + one, (px / 0.9).max(py / 3.7));
    let eaten = rise(0.86 - 0.55 * rust, 1.12 - 0.5 * rust, cloudy + 0.22 * end * end + 0.2 * (one - 0.5));
    let seam = (lines(y, 2.4, 0.03, py) * 0.4).max(lines(x, 0.88, 0.02, px) * 0.3);
    let c = mix(times(c, 0.9 + 0.2 * one), times(RUST, 0.85 + 0.5 * cloudy), eaten);
    times(c, (1.0 + 0.2 * wave) * (1.0 - seam))
}

/// The same under the roof of a works, where no rain falls: paint that holds, and rust in a few large patches that rise from the foot and creep from seams.
pub(super) fn sheets_within(seed: u64, c: C, x: f32, y: f32, px: f32, py: f32) -> C {
    let p = px.max(py);
    let wave = (x / 0.11 * std::f32::consts::TAU).sin() * seen(0.11, px);
    let (col, row) = (floor(x / 0.88), floor(y / 2.4));
    let one = 0.5 + (dice01(seed, col, row) - 0.5) * seen(0.88, p);
    let cloudy = cloud(x / 4.6 + (seed % 97) as f32, y / 2.2, p / 3.0) * 0.8 + 0.2 * cloud(x / 0.7, y / 0.9, p / 0.8);
    let low = (1.0 - y / 1.1).clamp(0.0, 1.0);
    let joint = lines(x, 0.88, 0.07, px).max(lines(y, 2.4, 0.09, py));
    let eaten = rise(0.76, 0.86, cloudy + 0.26 * low + 0.1 * joint * low.max(0.3));
    let seam = (lines(y, 2.4, 0.03, py) * 0.4).max(lines(x, 0.88, 0.02, px) * 0.3);
    let c = mix(times(c, 0.94 + 0.12 * one), times(RUST, 0.9 + 0.35 * cloudy), eaten * 0.85);
    times(c, (1.0 + 0.2 * wave) * (1.0 - seam))
}

impl Design {
    /// The wall as it is made, without what hangs on it.
    fn bare(&self, side: usize, at: &Spot) -> C {
        if at.fine {
            return self.fine_bare(side, at);
        }
        let p = at.ps.max(at.pv);
        // Clouds begin elsewhere on every house and on every side of it. Rows of blocks and of boards are counted from the floor.
        let (s, u, v) = (at.s + side as f32 * 17.3, at.s + side as f32 * 17.3 + self.shift[0], at.up + self.shift[1]);
        let broad = two(u, v, p, 6.1, 13.7);
        let fine = cloud(u / 1.3, v / 1.3, p / 1.3);
        match self.made {
            Made::Plaster => {
                let c = times(self.wall, (0.93 + 0.14 * broad) * (0.96 + 0.08 * fine));
                // Where the plaster has come off there are bricks: in few places, low on the wall and under the roof rather than in the middle.
                let off = two(u, v, p, 4.3, 11.7) + 0.05 * (cloud(u / 0.47, v / 0.47, p / 0.47) - 0.5) + 0.12 * (1.0 - at.g / 1.2).clamp(0.0, 1.0) + 0.07 * (at.v / HIGH - 0.75).max(0.0) * 4.0;
                let from = 0.98 - 0.13 * self.worn;
                if !self.bricks {
                    // Elsewhere somebody has mended it, in another grey.
                    return mix(c, times([170.0, 166.0, 156.0], 0.9 + 0.2 * fine), 0.45 * rise(from - 0.05, from - 0.02 + p * 0.3, off));
                }
                let hole = rise(from, from + 0.025 + p * 0.3, off);
                if hole > 0.0 {
                    let rim = 1.0 - 0.28 * (4.0 * hole * (1.0 - hole));
                    times(mix(c, bricks(self.seed, s, at.up, at.ps, at.pv), hole), rim)
                } else {
                    // A paler rim, where it is about to.
                    times(c, 1.0 + 0.08 * rise(from - 0.05, from, off))
                }
            }
            Made::Blocks => times(stones(self.seed, self.wall, s, at.up, at.ps, at.pv), (0.88 + 0.24 * broad) * (0.94 + 0.12 * fine)),
            Made::Timber(upright) => {
                let old = [172.0, 156.0, 134.0];
                let c = mix(self.wall, old, rise(0.55, 0.7, fine * 0.5 + broad * 0.5 + 0.12 * self.worn));
                let c = if upright { boards(self.seed, c, s, at.up, at.ps, at.pv, 0.19, false) } else { boards(self.seed, c, at.up, s, at.pv, at.ps, 0.17, true) };
                times(c, 0.9 + 0.2 * broad)
            }
            Made::Metal if self.within => times(sheets_within(self.seed, self.wall, s, at.up, at.ps, at.pv), 0.9 + 0.2 * broad),
            Made::Metal => times(sheets(self.seed, self.wall, s, at.up, at.ps, at.pv, 0.2 + 0.6 * self.worn), 0.9 + 0.2 * broad),
        }
    }

    /// The outer side of a wall with all that is on it.
    /// `flat`: which leaves of its door lie open on the wall.
    #[allow(clippy::too_many_arguments)]
    fn outside(&self, side: usize, storey: usize, long: f32, at: &Spot, worn: f32, flat: [bool; 2]) -> Drawn {
        let mut c = self.bare(side, at);
        let (ps, pv) = (at.ps, at.pv);
        let p = ps.max(pv);
        let two_storeys = self.eaves - self.floor > STOREY + 0.1;
        let to_eaves = self.eaves - 0.25 - self.floor - at.up;
        let (u, w) = (at.s + self.shift[0] + side as f32 * 9.7, at.up + self.shift[1]);
        // Corner posts, and the foot.
        if self.corners {
            let post = band(at.s, -0.2, 0.32, ps).max(band(at.s, long - 0.32, long + 0.2, ps));
            if post > 0.0 {
                let stuff = if self.made == Made::Blocks { times(CONCRETE, 0.94) } else { self.trim };
                let edge = band(at.s, 0.32, 0.36, ps).max(band(at.s, long - 0.36, long - 0.32, ps));
                c = times(mix(c, times(stuff, 0.92 + 0.16 * cloud(u / 2.0, w / 3.0, p / 2.0)), post), 1.0 - 0.3 * edge);
            }
        }
        if self.made == Made::Blocks {
            // A beam of concrete over the openings.
            let beam = band(at.v, 2.34, 2.62, pv);
            c = mix(c, times(CONCRETE, 0.9 + 0.2 * cloud(u / 5.0, w, p)), beam);
            c = times(c, 1.0 - 0.3 * band(at.v, 2.31, 2.34, pv));
        }
        if let (Some(foot), 0) = (self.foot, storey) {
            let high = 0.55;
            c = mix(c, times(foot, 0.88 + 0.24 * two(u, w, p, 2.7, 6.9)), band(at.g, -2.0, high, pv));
            c = times(c, 1.0 + 0.16 * band(at.g, high - 0.03, high, pv) - 0.22 * band(at.g, high - 0.07, high - 0.03, pv));
        }
        if two_storeys {
            // The rings of all storeys but the last.
            let above = ((at.up + SLAB) / STOREY - 1.0).round().clamp(0.0, self.storeys.max(2) as f32 - 2.0) * STOREY;
            let (high, next) = (HIGH + above, STOREY + above);
            let ring = band(at.up, high, next, pv);
            c = mix(c, times(mix(self.trim, CONCRETE, 0.6), 0.88 + 0.24 * cloud(u / 3.0, w / 1.2, p / 1.2)), ring);
            c = times(c, (1.0 + 0.1 * band(at.up, next - 0.03, next, pv)) * (1.0 - 0.3 * band(at.up, high - 0.05, high, pv)));
        }
        // Rain draws dirt down from the roof and from under every sill.
        let dirty = 0.35 + 0.65 * (0.5 * self.worn + 0.5 * worn);
        let gap = self.gap_near(storey, side, at.s);
        let under = |g: Gap, below: f32| { let down = g.low + below - at.v; !g.door && down > 0.0 && down < 1.5 && at.s > g.a - 0.3 && at.s < g.b + 0.3 };
        let above = if storey + 1 < self.storeys.max(if two_storeys { 2 } else { 1 }) { self.gap_near(storey + 1, side, at.s) } else { None };
        let runs = to_eaves < 1.9 || gap.is_some_and(|g| under(g, 0.0)) || above.is_some_and(|g| under(g, STOREY));
        let streak = if !runs { 0.0 } else { 0.5 + 0.72 * (cloud(u / 1.7, w / 19.0, (ps / 1.7).max(pv / 19.0)) + cloud(u / 4.9 + 0.3, w / 27.0, (ps / 4.9).max(pv / 27.0)) - 1.0) };
        let mut stain = rise(0.42, 0.85, streak) * (1.0 - to_eaves / 1.9).clamp(0.0, 1.0);
        for (g, below) in [(gap, 0.0), (above, STOREY)] {
            if let Some(g) = g.filter(|g| under(*g, below)) {
                let down = g.low + below - at.v;
                // Most runs off at the ends of a sill, and beside them the stain fades out.
                let ends = rise(g.a - 0.3, g.a - 0.05, at.s) * rise(g.a + 0.3, g.a, at.s) + rise(g.b + 0.3, g.b + 0.05, at.s) * rise(g.b - 0.3, g.b, at.s);
                let fades = rise(g.a - 0.3, g.a, at.s) * rise(g.b + 0.3, g.b, at.s);
                stain = stain.max((0.35 + 0.65 * ends) * fades * rise(0.3, 0.7, streak + 0.12 * ends) * (1.0 - down / 1.5).max(0.0));
            }
        }
        c = mix(c, times(mix(c, [88.0, 84.0, 72.0], 0.6), 0.92), stain * 0.62 * dirty);
        // Splashes of earth and the green of what is always damp.
        let mut sky = 1.0 - 0.26 * (1.0 - to_eaves / 0.7).clamp(0.0, 1.0).powi(2);
        if storey == 0 && at.g < 1.5 {
            let damp = two(u, w + 0.8, p, 3.3, 7.9);
            let foot = (1.0 - at.g / (0.35 + 1.1 * damp)).clamp(0.0, 1.0);
            c = mix(c, mix(DIRT, [96.0, 100.0, 70.0], rise(0.5, 0.7, damp)), foot * 0.65 * dirty);
            sky *= 1.0 - 0.3 * (1.0 - at.g / 0.3).clamp(0.0, 1.0).powi(2);
        }
        let mut it = Drawn { c, sky, open: 1.0, face: 0 };
        if let Some(g) = gap {
            self.around_a_gap(&mut it, storey, long, at, g, flat);
        }
        // A pipe from the roof to the ground, a cable from house to house, a box and a cooler or a vent.
        if self.pipe && side == (self.seed >> 9) as usize % 4 && at.s < 1.6 {
            let pipe = at.stands([0.45, 0.55, -2.0, 4.0], 0.09);
            let d = ((pipe.s - 0.5) / 0.05).clamp(-1.0, 1.0);
            let paint = times([158.0, 155.0, 148.0], 1.0 - 0.3 * lines(at.up, 1.5, 0.05, pv));
            it.put(&pipe, times(paint, 1.04 - 0.22 * d.abs()), times(paint, 0.8));
        }
        if self.cable && side != (self.seed >> 13) as usize % 4 && storey == 0 {
            let hangs = 2.74 + 0.03 * (at.s * 2.4 + side as f32 * 2.1).sin();
            let down = long - 0.75;
            let line = band(at.v, hangs, hangs + 0.022, pv).max(band(at.s, down - 0.011, down + 0.011, ps) * band(at.v, 1.7, 2.76, pv));
            it.c = mix(it.c, [44.0, 42.0, 40.0], line * 0.9);
            if (at.s - down).abs() < 1.0 {
                let meter = at.stands([down - 0.14, down + 0.14, 1.3, 1.72], 0.12);
                let glass = band(meter.s, down - 0.06, down + 0.06, ps) * band(meter.v, 1.52, 1.64, pv);
                it.put(&meter, times([176.0, 176.0, 168.0], 1.0 - 0.5 * glass), [160.0, 160.0, 152.0]);
            }
        }
        let kind = dice01(self.seed, side as i32, 40 + storey as i32);
        if kind < 0.3 && self.made != Made::Metal {
            // The cooler of a room, with its fan behind a grid; elsewhere a vent of slats.
            let aside = if gap.is_some_and(|g| g.door) { 1.75 } else { 1.3 };
            let free = gap.map_or(long * 0.5, |g| if g.a > long - g.b { g.a - aside } else { g.b + aside });
            if (0.9..long - 0.9).contains(&free) && self.shutter.is_none() && (at.s - free).abs() < 2.2 {
                let cooler = kind < 0.16;
                let (wide, low, high, out) = if cooler { (0.42, 2.0, 2.58, 0.3) } else { (0.2, 2.2, 2.5, 0.03) };
                let box_ = at.stands([free - wide, free + wide, low, high], out);
                let fan = (box_.s - free + 0.1).hypot(box_.v - (low + high) / 2.0);
                let front = if cooler { times([196.0, 194.0, 184.0], if fan < 0.23 { 0.45 + 0.2 * lines(fan, 0.05, 0.02, pv) } else { 1.0 }) } else { times([164.0, 160.0, 148.0], 1.0 - 0.55 * lines(box_.v, 0.06, 0.03, pv)) };
                it.put(&box_, front, [178.0, 176.0, 166.0]);
            }
        }
        it
    }

    /// The frame about a door or a window with its sill, the shutters or the open leaves beside it. All of them stand out of the wall.
    fn around_a_gap(&self, it: &mut Drawn, storey: usize, long: f32, at: &Spot, g: Gap, flat: [bool; 2]) {
        let (ps, pv) = (at.ps, at.pv);
        let broad = 0.11;
        if at.s < g.a - 1.8 || at.s > g.b + 1.8 || at.v > g.high + 0.5 {
            return;
        }
        let old = cloud(at.s / 0.8, at.up / 1.9, ps.max(pv) / 0.8);
        // Dirt and little sky in the corner between the frame and the wall.
        let rim = band(at.s, g.a - broad - 0.04, g.b + broad + 0.04, ps) * band(at.v, g.low - 0.15, g.high + broad + 0.04, pv);
        it.sky *= 1.0 - 0.22 * rim;
        if let (Some(paint), false) = (self.shutter, g.door) {
            for (a, b) in [(g.a - broad - 0.88, g.a - broad - 0.04), (g.b + broad + 0.04, g.b + broad + 0.88)] {
                if a > 0.15 && b < long - 0.15 {
                    // With more detail now and then one has come off a hinge and hangs aslant.
                    let aslant = if at.fine && dice01(self.seed, (a * 8.0) as i32, 640 + storey as i32) < 0.3 { 0.09 * if a < g.a { 1.0 } else { -1.0 } } else { 0.0 };
                    let hangs = Spot { v: at.v + aslant * (if a < g.a { b } else { a } - at.s).abs() * if aslant == 0.0 { 0.0 } else { aslant.signum() }, ..*at };
                    let leaf = if aslant == 0.0 { at.stands([a, b, g.low - 0.02, g.high + 0.02], 0.05) } else { hangs.stands([a, b, g.low - 0.02, g.high + 0.02], 0.05) };
                    if leaf.front + leaf.side + leaf.shade > 0.0 {
                        let inner = band(leaf.s, a + 0.08, b - 0.08, ps) * band(leaf.v, g.low + 0.08, g.high - 0.08, pv) * (1.0 - band(leaf.v, 1.56, 1.64, pv));
                        let slats = 1.0 - inner * (0.1 + 0.4 * lines(leaf.v, 0.07, 0.03, pv));
                        let paint = times(mix(paint, [160.0, 148.0, 130.0], 0.4 * rise(0.6, 0.85, old)), 0.9 + 0.2 * old);
                        it.put(&leaf, times(paint, slats), paint);
                    }
                }
            }
        }
        if g.door && storey == 0 {
            // Open they lie flat on the wall. A single leaf is a little broader than one of two.
            let wide = if self.doorway < 0.8 { 2.0 * self.doorway } else { self.doorway };
            for (a, b, left) in [(g.a - broad - 0.02 - wide, g.a - broad - 0.02, true), (g.b + broad + 0.02, g.b + broad + 0.02 + wide, false)] {
                if flat[usize::from(!left)] {
                    let leaf = at.stands([a, b, 0.03, 2.16], 0.06);
                    if leaf.front + leaf.side + leaf.shade > 0.0 {
                        // Its hinges are beside the door, whichever side that is.
                        let s = if left { b - leaf.s } else { leaf.s - a };
                        it.put(&leaf, if at.fine { self.fine_leaf(s, leaf.v, b - a, ps, pv) } else { self.leaf(s, leaf.v, b - a, ps, pv, old) }, times(self.door, 0.95));
                    }
                }
            }
        }
        let low = if g.door { -1.0 } else { g.low };
        let mut frame = at.stands([g.a - broad, g.b + broad, low, g.high + broad], 0.045);
        // Through the hole in the middle of it one sees its inner sides.
        let hole = band(frame.s, g.a, g.b, ps) * band(frame.v, low, g.high, pv) * frame.front;
        if hole > frame.side {
            frame.side = hole;
            frame.face = if at.s >= g.b { LEFT } else if at.s <= g.a { RIGHT } else if at.v >= g.high { DOWN } else { UP };
        }
        frame.front -= hole;
        let paint = times(self.trim, 0.86 + 0.28 * old);
        let edge = band(frame.s, g.a - 0.03, g.b + 0.03, ps) * band(frame.v, -1.0, g.high + 0.03, pv);
        it.put(&frame, times(paint, 1.0 - 0.15 * edge), times(paint, 0.96));
        if !g.door {
            let sill = at.stands([g.a - broad - 0.07, g.b + broad + 0.07, g.low - 0.1, g.low], 0.1);
            let stone = times(mix(self.trim, CONCRETE, 0.5), 1.05);
            it.put(&sill, stone, stone);
        }
    }

    fn leaf(&self, s: f32, v: f32, wide: f32, ps: f32, pv: f32, old: f32) -> C {
        let paint = times(self.door, 0.82 + 0.36 * old);
        let shade = match self.seed >> 17 & 1 {
            0 => {
                // Two panels set back: dark along their upper and left edge.
                let panel = |lo: f32, hi: f32| {
                    let on = band(s, 0.16, wide - 0.16, ps) * band(v, lo, hi, pv);
                    let rim = on * (1.0 - band(s, 0.2, wide - 0.16, ps) * band(v, lo, hi - 0.04, pv));
                    0.1 * on + 0.4 * rim
                };
                1.0 - panel(0.2, 0.95) - panel(1.12, 1.95)
            }
            _ => 1.0 - 0.45 * lines(s, 0.18, 0.016, ps) - 0.25 * (band(v, 0.3, 0.42, pv) + band(v, 1.7, 1.82, pv)) * (1.0 - band(v, 0.33, 0.42, pv) - band(v, 1.73, 1.82, pv)),
        };
        let handle = band(s, wide - 0.13, wide - 0.05, ps) * band(v, 1.02, 1.07, pv);
        mix(times(paint, shade), [176.0, 170.0, 150.0], handle)
    }

    /// The inner side of a wall.
    fn inside(&self, side: usize, storey: usize, long: f32, at: &Spot) -> (C, f32) {
        if at.fine {
            return self.fine_inside(side, storey, long, at);
        }
        let (ps, pv, p) = (at.ps, at.pv, at.ps.max(at.pv));
        let far = (at.s + side as f32 * 13.7 + 5.0 + self.shift[1], at.up + storey as f32 * 7.7 + self.shift[0]);
        let (broad, fine) = (cloud(far.0 / 5.0, far.1 / 5.0, p / 5.0), cloud(far.0 / 1.1, far.1 / 1.1, p / 1.1));
        let paint = self.rooms[storey];
        let mut c = match self.made {
            // Sheds and huts show inside what they are made of, and the posts that hold it.
            Made::Metal => sheets(self.seed ^ 5, times(self.wall, 0.8), far.0, far.1, ps, pv, 0.5 * self.worn),
            Made::Timber(_) if self.boards_above => boards(self.seed ^ 5, paint, far.0, far.1, ps, pv, 0.2, false),
            _ => {
                let c = match self.below.filter(|_| at.v < 1.25) {
                    Some(low) => mix(paint, low, band(at.v, -2.0, 1.2, pv)),
                    None => paint,
                };
                let c = times(c, (0.94 + 0.12 * broad) * (0.97 + 0.06 * fine));
                // Damp corners and plaster that has come off.
                let off = two(far.0, far.1, p, 3.7, 9.1) + 0.12 * (at.v / HIGH - 0.6).max(0.0);
                let from = 1.04 - 0.19 * self.worn;
                let hole = rise(from, from + 0.03 + p * 0.3, off);
                mix(times(c, 1.0 - 0.07 * rise(from - 0.12, from, off)), times([164.0, 154.0, 138.0], 0.8 + 0.4 * fine), hole)
            }
        };
        if matches!(self.made, Made::Metal) || matches!(self.made, Made::Timber(_)) && self.boards_above {
            let post = lines(at.s + 0.05, 1.45, 0.1, ps).max(band(at.v, 1.5, 1.6, pv));
            c = mix(c, times([128.0, 102.0, 74.0], 0.85 + 0.3 * cloud(at.s / 0.7, at.v / 3.0, p / 0.7)), post);
            c = times(c, 1.0 - 0.3 * lines(at.s - 0.05, 1.45, 0.04, ps));
        } else {
            if self.below.is_some() {
                c = mix(c, times(self.trim, 0.9), band(at.v, 1.2, 1.24, pv));
            }
            // A skirting board, a light switch, the paler place where a picture hung, a cable to the lamp.
            // The board goes with what one stands on: the floor of the ground storey lies on the land.
            let foot = band(at.g, -1.0, 0.13, pv);
            c = mix(c, times(self.trim, 0.9), foot);
            c = times(c, 1.0 - 0.3 * band(at.g, 0.12, 0.14, pv));
            let hung = 1.2 + dice01(self.seed, side as i32, 60 + storey as i32) * (long - 2.4);
            let free = self.clear_of_gaps(storey, side, hung, 0.0, 0.8);
            if free && at.v > 1.2 && (at.s - hung).abs() < 0.7 {
                let kind = dice01(self.seed, side as i32, 70 + storey as i32);
                let (w, h) = (0.24 + 0.24 * kind, 0.3 + 0.12 * kind);
                let on = band(at.s, hung - w, hung + w, ps) * band(at.v, 1.75 - h, 1.75 + h, pv);
                let inner = band(at.s, hung - w + 0.05, hung + w - 0.05, ps) * band(at.v, 1.8 - h, 1.7 + h, pv);
                let look = if kind < 0.35 { times(paint, 1.1) } else {
                    let sheet = PAINTS[(self.seed >> (side * 4 + 20)) as usize % 9];
                    let picture = times(mix(sheet, PAINTS[4], rise(1.6, 1.75, at.v + 0.3 * cloud(at.s / 2.5, 0.2, p) - 0.15)), 0.6 + 0.4 * cloud(at.s / 2.5, at.v / 2.1, p / 2.1));
                    mix(if kind < 0.7 { [74.0, 58.0, 44.0] } else { sheet }, picture, inner)
                };
                c = mix(c, look, on * 0.95);
            }
        }
        let mut sky = 1.0;
        if let Some(g) = self.gap_near(storey, side, at.s) {
            let frame = band(at.s, g.a - 0.09, g.b + 0.09, ps) * band(at.v, if g.door { -1.0 } else { g.low - 0.05 }, g.high + 0.09, pv);
            c = mix(c, times(self.trim, 0.85 + 0.25 * fine), frame);
            let turn = band(at.s, g.b + 0.22, g.b + 0.31, ps) * band(at.v, 1.15, 1.25, pv);
            c = mix(c, [214.0, 210.0, 198.0], if g.door { turn } else { 0.0 });
            // Hands leave marks beside a door.
            if g.door && at.v < 1.6 && at.v > 0.6 {
                c = times(c, 1.0 - 0.1 * rise(0.45, 0.75, fine) * (1.0 - ((at.s - g.b - 0.35).abs().min((at.s - g.a + 0.35).abs()) / 0.5).min(1.0)));
            }
        }
        let corner = |d: f32, wide: f32| (1.0 - d / wide).clamp(0.0, 1.0).powi(2);
        sky *= (1.0 - 0.3 * corner(at.s.min(long - at.s), 0.9)) * (1.0 - 0.28 * corner(HIGH - at.v, 0.8)) * (1.0 - 0.26 * corner(at.g.max(0.0), 0.6));
        (c, sky)
    }

    /// What one walks on, `x` and `z` from the corner of the house.
    fn ground(&self, storey: usize, x: f32, z: f32, px: f32, pz: f32) -> C {
        let p = px.max(pz);
        let (broad, fine) = (cloud(x / 6.0, z / 6.0 + 0.2, p / 6.0), cloud(x / 1.4, z / 1.4, p / 1.4));
        let c = match self.floors[storey] {
            Floor::Tiles => {
                let (i, j) = (floor(x / 0.34), floor(z / 0.34));
                let tone = 0.5 + (dice01(self.seed, i, j) - 0.5) * seen(0.34, p);
                let two = if self.seed >> 25 & 1 == 0 { ((i + j) & 1) as f32 - 0.5 } else { 0.0 } * seen(0.34, p);
                let joint = 1.0 - (1.0 - lines(x, 0.34, 0.012, px)) * (1.0 - lines(z, 0.34, 0.012, pz));
                mix(times(self.floor_paint, (0.93 + 0.14 * tone) * (1.0 + 0.3 * two)), [104.0, 98.0, 88.0], joint * 0.8)
            }
            Floor::Planks => {
                let (a, b, pa, pb) = if self.hi[0] - self.lo[0] > self.hi[1] - self.lo[1] { (z, x, pz, px) } else { (x, z, px, pz) };
                boards(self.seed ^ 9, [140.0, 106.0, 74.0], a, b, pa, pb, 0.15, false)
            }
            Floor::Screed => {
                let crack = (cloud(x / 5.1, z / 5.1 + 0.6, p / 5.1) - 0.5).abs();
                times([146.0, 140.0, 130.0], (0.88 + 0.24 * fine) * (1.0 - 0.3 * (1.0 - crack / 0.012).max(0.0)))
            }
        };
        // Sand that was carried in.
        let c = mix(c, [150.0, 134.0, 106.0], rise(0.5, 0.8, broad * 0.7 + fine * 0.3) * 0.55);
        times(c, 0.9 + 0.2 * broad)
    }

    /// What is over one's head: boards on beams, or paint. Outside of the walls the rafters.
    fn overhead(&self, x: f32, z: f32, px: f32, pz: f32, out: bool) -> C {
        let p = px.max(pz);
        let fine = cloud(x / 2.3, z / 2.3, p / 2.3);
        let ridge_x = self.hi[0] - self.lo[0] > self.hi[1] - self.lo[1];
        if out {
            if self.cover == Cover::Slab {
                return times(CONCRETE, 0.8 + 0.3 * fine);
            }
            // Which way they run out: from the wall.
            let along = if x < 0.0 || x > self.hi[0] - self.lo[0] { (z, pz) } else { (x, px) };
            let beam = lines(along.0, 0.62, 0.11, along.1);
            return times(mix([110.0, 88.0, 66.0], [150.0, 124.0, 94.0], beam), (0.62 + 0.6 * beam) * (0.85 + 0.3 * fine));
        }
        if self.boards_above {
            let (a, b, pa, pb) = if ridge_x { (z, x, pz, px) } else { (x, z, px, pz) };
            let c = boards(self.seed ^ 11, [134.0, 106.0, 78.0], a, b, pa, pb, 0.16, false);
            let beam = lines(b, 1.15, 0.16, pb);
            let shade = lines(b - 0.16, 1.15, 0.12, pb);
            return times(mix(times(c, 0.86), times([112.0, 84.0, 58.0], 0.85 + 0.3 * fine), beam), 1.0 - 0.25 * shade);
        }
        let damp = rise(0.74, 0.88, two(x + self.shift[0], z + self.shift[1], p, 4.1, 9.7) + 0.08 * self.worn);
        mix(times(self.ceiling, 0.92 + 0.16 * fine), [150.0, 132.0, 100.0], damp * 0.5)
    }

    /// A slope of the roof: `u` along the eaves, `w` down from the ridge.
    fn covered(&self, u: f32, w: f32, pu: f32, pw: f32, to_eaves: f32) -> C {
        let p = pu.max(pw);
        let broad = two(u + self.shift[1], w + self.shift[0], p, 6.7, 15.1);
        let c = match self.cover {
            Cover::Tiles => {
                let row = floor(w / 0.34);
                let col = floor(u / 0.23 + 0.5 * (row & 1) as f32);
                let tone = 0.5 + (dice01(self.seed, col, row) - 0.5) * seen(0.23, p);
                let round = ((u / 0.23 + 0.5 * (row & 1) as f32) * std::f32::consts::TAU).cos() * seen(0.23, pu);
                let step = lines(w, 0.34, 0.05, pw);
                let c = times(self.roof, (0.74 + 0.52 * tone) * (1.0 - 0.17 * round) * (1.0 - 0.45 * step));
                let moss = rise(0.72 - 0.2 * self.rust, 0.95 - 0.2 * self.rust, two(u + self.shift[0], w + self.shift[1], p, 3.1, 8.3) + 0.12 * step);
                mix(c, [92.0, 96.0, 66.0], moss * 0.7)
            }
            Cover::Sheets => sheets(self.seed ^ 3, self.roof, u, w, pu, pw, self.rust),
            Cover::Straw => {
                let straw = cloud(u / 0.5, w / 4.0, (pu / 0.5).max(pw / 4.0));
                let layer = w / 0.55 + 0.35 * cloud(u / 2.1, w / 2.1, p / 2.1);
                let low = (layer - floor(layer) as f32) * seen(0.55, pw) + 0.5 * (1.0 - seen(0.55, pw));
                times(self.roof, (0.66 + 0.6 * straw) * (1.12 - 0.34 * low))
            }
            Cover::Slab => CONCRETE,
        };
        // Leaves and dirt gather above the eaves.
        let c = mix(c, [96.0, 86.0, 66.0], 0.35 * (1.0 - to_eaves / 0.8).clamp(0.0, 1.0));
        times(c, 0.82 + 0.36 * broad)
    }
}

/// A rock as a body with flat faces, a little worn at the edges: planes about a middle, in halves of its box.
#[derive(Debug)]
pub(super) struct Boulder {
    middle: [f32; 3],
    half: [f32; 3],
    planes: [([f32; 3], f32); 22],
    /// Planes it is cracked along, and dice for its paint.
    cracks: [([f32; 3], f32); 3],
    key: u64,
}

/// Where a look meets a rock: how far, which way the stone looks there, which of its faces it is, and how far off the next one begins, in halves
/// of its box.
pub(super) struct Met {
    pub t: f32,
    pub n: [f32; 3],
    pub face: usize,
    pub edge: f32,
}

/// What is rough on a stone, about 0: the small half of a large cloud. A small cloud would come back every hand and look like dots.
fn grain_of_stone(u: f32, v: f32, px: f32) -> f32 {
    cloud(u / 1.9, v / 1.9, px / 1.9) - cloud(u / 1.9, v / 1.9, 0.08f32.max(px / 1.9))
}

/// How far a rock swells over the round of its box: 1 would be an egg, 1.7 the box itself.
const SWELLS: f32 = 1.37;

impl Boulder {
    fn of(b: &Block, seed: u64) -> Self {
        let key = hash2(seed ^ 0x726f_636b, (b.lo[0] * 16.0) as i32, (b.lo[1] * 16.0) as i32);
        let half_up = (b.y[1] - b.y[0]) * 0.62;
        let mut k = 0;
        let mut die = |by: f32| { k += 1; (dice01(key, k, 1) - 0.5) * 2.0 * by };
        let r = std::f32::consts::FRAC_1_SQRT_2;
        const S: f32 = 0.577;
        let ways = [
            [1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [r, 0.0, r], [-r, 0.0, r], [r, 0.0, -r], [-r, 0.0, -r],
            [S, S, S], [-S, S, S], [S, S, -S], [-S, S, -S], [0.3, 0.9, 0.3], [-0.3, 0.9, -0.3],
        ];
        let one = |n: [f32; 3]| { let long = n.iter().map(|v| v * v).sum::<f32>().sqrt(); n.map(|v| v / long) };
        // One upper corner has broken off deep, and often a second: the peak is seldom in the middle.
        let (first, second) = ((key >> 40) as usize % 4, (key >> 44) as usize % 6);
        let planes = std::array::from_fn(|i| {
            if i >= ways.len() {
                // Smaller pieces are off anywhere.
                let round = die(std::f32::consts::PI);
                let up = 0.35 + die(0.45);
                return (one([round.sin(), up, round.cos()]), 1.2 + die(0.1));
            }
            let mut n: [f32; 3] = ways[i];
            n.iter_mut().for_each(|v| *v += die(0.22));
            if i < 4 {
                // Its sides rise inwards.
                n[1] += 0.12 + die(0.12);
            }
            if i == 4 {
                // The top leans to one side, so that the rock is highest there and low across from it.
                let (round, steep) = (die(std::f32::consts::PI), 0.3 + die(0.14));
                let n = one([round.sin() * steep, 1.0, round.cos() * steep]);
                return (n, n[1] * (1.0 - 0.5 * steep));
            }
            // The corners of the box lie farther out than its sides, and are cut off more.
            let c = match i { 0..=3 => 0.97 + die(0.05), 5..=8 => 1.2 + die(0.1), _ if i == 9 + first => 1.02 + die(0.08), _ if i == 9 + second => 1.12 + die(0.08), 9..=12 => 1.26 + die(0.12), _ => 0.98 + die(0.1) };
            (one(n), c)
        });
        let cracks = std::array::from_fn(|_| (one([die(1.0), die(0.7), die(1.0)]), die(0.45)));
        Boulder { middle: [(b.lo[0] + b.hi[0]) / 2.0, b.y[1] - half_up, (b.lo[1] + b.hi[1]) / 2.0], half: [(b.hi[0] - b.lo[0]) / 2.0, half_up, (b.hi[1] - b.lo[1]) / 2.0], planes, cracks, key }
    }

    /// Where a look from `o` along `d` meets it, in lengths of `d`.
    pub(super) fn meets(&self, o: [f32; 3], d: [f32; 3]) -> Option<Met> {
        let (o, d): ([f32; 3], [f32; 3]) = (std::array::from_fn(|k| (o[k] - self.middle[k]) / self.half[k]), std::array::from_fn(|k| d[k] / self.half[k]));
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        // The round first: most looks that miss, miss this.
        let (dd, od, oo) = (dot(d, d), dot(o, d), dot(o, o) - SWELLS * SWELLS);
        let under = od * od - dd * oo;
        if under <= 0.0 {
            return None;
        }
        let root = under.sqrt();
        let (mut t, mut out) = ((-od - root) / dd, (-od + root) / dd);
        let at: [f32; 3] = std::array::from_fn(|k| o[k] + d[k] * t);
        let (mut n, mut next, mut other, mut face) = (at.map(|v| v / SWELLS), f32::NEG_INFINITY, [0.0f32; 3], 99);
        let mut side = |i: usize, way: [f32; 3], c: f32| {
            let (down, room) = (dot(way, d), c - dot(way, o));
            if down.abs() < 1e-9 {
                return room >= 0.0;
            }
            let at = room / down;
            if down > 0.0 {
                out = out.min(at);
            } else if at > t {
                (next, other) = (t, n);
                (t, n, face) = (at, way, i);
            } else if at > next {
                (next, other) = (at, way);
            }
            true
        };
        // Never out of its box, whatever the dice say.
        for k in 0..3 {
            let mut way = [0.0; 3];
            way[k] = 1.0;
            if !side(50 + k, way, 1.0) || k != 1 && !side(60 + k, way.map(|v: f32| -v), 1.0) {
                return None;
            }
        }
        if !self.planes.iter().enumerate().all(|(i, (way, c))| side(i, *way, *c)) || t >= out || t <= 0.0 {
            return None;
        }
        // Edges are worn round: near one the side looks half the way of the next.
        let edge = (t - next) * dd.sqrt();
        let blend = 0.5 * (1.0 - edge / 0.12).clamp(0.0, 1.0);
        let round: [f32; 3] = std::array::from_fn(|k| (o[k] + d[k] * t) * 0.16);
        let n: [f32; 3] = std::array::from_fn(|k| (n[k] + (other[k] - n[k]) * blend + round[k]) / self.half[k]);
        let len = dot(n, n).sqrt().max(1e-6);
        Some(Met { t, n: n.map(|v| v / len), face, edge })
    }
}

/// What a point of a house, a floor or a rock is drawn with.
pub(super) struct Canvas<'c> {
    pub out: &'c mut [[u8; 3]; H],
    pub whose: &'c mut [u16; H],
    pub depth: &'c mut [f32; H],
    /// How far the nearest wall is that will be drawn over a row: what lies behind it need not be painted first.
    pub front: &'c [f32; H],
    /// Which rows anybody looks at; none: all.
    pub wants: Option<&'c [u64; H.div_ceil(64)]>,
}

/// The haze at a distance as one factor and one addition: rows that are about as far share it.
struct Air {
    at: f32,
    adds: C,
    keeps: C,
}

impl Air {
    fn new() -> Self {
        Air { at: f32::NEG_INFINITY, adds: [0.0; 3], keeps: [1.0; 3] }
    }

    fn through(&mut self, view: &View, c: C, at: f32, curtain: f32) -> C {
        // The wall of the zone has a sharp edge.
        if (at - self.at).abs() > 0.01 * at || (at > curtain) != (self.at > curtain) {
            let (none, full) = (view.lit([0.0; 3], at, curtain), view.lit([1.0; 3], at, curtain));
            *self = Air { at, adds: none, keeps: [0, 1, 2].map(|k| full[k] - none[k]) };
        }
        [0, 1, 2].map(|k| c[k] * self.keeps[k] + self.adds[k])
    }
}

fn point(c: C) -> [u8; 3] {
    c.map(|v| v.clamp(0.0, 255.0) as u8)
}

fn over(under: [u8; 3], c: C, part: f32) -> [u8; 3] {
    std::array::from_fn(|k| (f32::from(under[k]) * (1.0 - part) + c[k] * part).clamp(0.0, 255.0) as u8)
}

/// The light on a house or a rock outside: the sun and the sky, and what warm ground and other walls throw back. Without that a side in the
/// shadow would be as dark and blue as at night, which no camera shows: in the tropics a white wall in the shade is still half as light as in
/// the sun.
pub(super) fn outdoors(style: &Style, n: [f32; 3], sun: f32) -> C {
    // What looks straight down sees ground that lies in its own shadow.
    let (light, back) = (style.light(n, sun), 0.5 - 0.5 * n[1].max(0.0) - 0.12 * n[1].min(0.0));
    let level = 1.0 - n[1].abs();
    [0, 1, 2].map(|k| light[k] + back * (1.48 * style.sunlight[k] * style.sun[1] + 0.34 * style.skylight[k]) * [0.94, 0.84, 0.68][k] + 0.1 * level * style.skylight[k])
}

/// The light in a room: less of the sky, more thrown back from its walls, and the sun only where it comes in. `day`: [`Design::daylight`].
fn in_a_room(style: &Style, n: [f32; 3], sun: f32, day: f32) -> C {
    let (sky, all) = (style.light(n, 0.0), style.light(n, 1.0));
    // One wall of a room is always nearer to its window than the next.
    let turned = (1.0 + 0.08 * n[0] - 0.05 * n[2]) * day;
    [0, 1, 2].map(|k| ([0.6, 0.565, 0.51][k] + 0.66 * sky[k]) * turned * style.indoors + (all[k] - sky[k]) * sun)
}

impl View<'_> {
    /// The nearest wall on every row of a line of sight, for [`Canvas::front`]. In a village three or four stand behind each other.
    pub(super) fn nearest_walls(&self, hits: &[(f32, f32, u32)], line: Line) -> [f32; H] {
        let mut front = [f32::INFINITY; H];
        if self.style.is_none() {
            return front;
        }
        for &(near, _, i) in hits {
            let Some(b) = self.game.blocks.get(i as usize).filter(|b| b.solid == Solid::Wall) else { continue };
            let row = |h: f32| self.horizon - self.focal * (h - self.eye[1]) / (near * line.square);
            front[super::view::rows(row(b.y[1]), row(b.y[0]))].iter_mut().for_each(|f| *f = f.min(near));
        }
        front
    }

    pub(super) fn sun_on(&self, style: &Style, home: Option<&Design>, inside: bool, p: [f32; 3], n: [f32; 3]) -> f32 {
        if n[0] * style.sun[0] + n[1] * style.sun[1] + n[2] * style.sun[2] <= 0.0 || inside && !(self.game.config.detailed && home.is_some()) && !home.is_some_and(|h| h.let_in(p, style.sun, self.game.shut_sides(h.number))) {
            return 0.0;
        }
        if let (true, true, Some(h)) = (inside, self.game.config.detailed, home) {
            let comes = h.let_in_softly(p, style.sun, self.game.shut_sides(h.number));
            return if comes > 0.0 { comes * self.sunny([p[0] + n[0] * 0.03, p[1] + n[1] * 0.03, p[2] + n[2] * 0.03]) } else { 0.0 };
        }
        self.sunny([p[0] + n[0] * 0.03, p[1] + n[1] * 0.03, p[2] + n[2] * 0.03])
    }

    /// The floor of a house over the earth, on those of the rows from `from` to `to` that lie in it. Every row looks at a place of its own, not
    /// all at that of the step, so that the edge at a door is straight.
    pub(super) fn floor_on_earth(&self, out: &mut [[u8; 3]; H], over: &mut [f32; H], line: Line, bed: f32, far: f32, rows: std::ops::Range<usize>, front: &[f32; H], curtain: f32, lately: &Lately) {
        let (Some(style), Some(homes)) = (&self.style, &self.game.homes) else { return };
        let place = |at: f32| [self.eye[0] + line.dx * at, bed, self.eye[2] + line.dz * at];
        // The step before this one may still have been inside.
        let near = (far * 0.989 - 0.04).max(0.0);
        let (p, q) = (place(far), place(near));
        let Some(home) = homes.over(p[0], p[2]).or_else(|| homes.over(q[0], q[2])) else { return };
        let up = self.eye[1] - bed;
        let mut air = Air::new();
        for y in rows {
            let at = (self.focal * up / ((y as f32 + 0.5 - self.horizon).max(0.5) * line.square)).clamp(near, far * 1.01 + 0.02);
            if front[y] < at - 0.01 {
                continue;
            }
            let p = place(at);
            // A sill of stone lies in the door, as deep as the wall.
            if p[0] > home.lo[0] - HALF_WALL && p[0] < home.hi[0] + HALF_WALL && p[2] > home.lo[1] - HALF_WALL && p[2] < home.hi[1] + HALF_WALL {
                over[y] = 1.0;
            }
            let deep = (p[0] - home.lo[0]).min(home.hi[0] - p[0]).min(p[2] - home.lo[1]).min(home.hi[1] - p[2]);
            if deep > HALF_WALL {
                out[y] = point(air.through(self, self.on_the_floor(style, home, 0, p, at, up, line, lately), at, curtain));
            } else if deep > -HALF_WALL {
                let n = [0.0, 1.0, 0.0];
                let light = in_a_room(style, n, 0.4 * self.sun_on(style, None, false, p, n), 1.2);
                out[y] = point(air.through(self, [0, 1, 2].map(|k| CONCRETE[k] * light[k] * 0.86), at, curtain));
            }
        }
    }

    /// How broad a point is on something that lies flat, along x and along z.
    fn spreads(&self, at: f32, up: f32, line: Line) -> (f32, f32) {
        let wide = at / self.focal;
        let deep = (wide * at / up.abs().max(0.05)).min(at * 0.5);
        (wide * line.dz.abs() + deep * line.dx.abs(), wide * line.dx.abs() + deep * line.dz.abs())
    }

    #[allow(clippy::too_many_arguments)]
    fn on_the_floor(&self, style: &Style, home: &Design, storey: usize, p: [f32; 3], at: f32, up: f32, line: Line, lately: &Lately) -> C {
        let (px, pz) = self.spreads(at, up, line);
        let (x, z) = (p[0] - home.lo[0], p[2] - home.lo[1]);
        let c = if self.game.config.detailed { home.fine_floor(storey, x, z, px, pz, lately) } else { home.ground(storey, x, z, px, pz) };
        let wall = x.min(z).min(home.hi[0] - p[0]).min(home.hi[1] - p[2]) - HALF_WALL;
        let sky = 1.0 - 0.34 * (1.0 - wall / 0.7).clamp(0.0, 1.0).powi(2);
        let sky = sky * self.game.homes.as_ref().and_then(|h| h.shades.get(&(home.number, storey as u32))).map_or(1.0, |s| super::furniture::shaded(s, [p[0], p[2]]));
        let n = [0.0, 1.0, 0.0];
        let light = in_a_room(style, n, self.sun_on(style, Some(home), true, p, n), home.daylight(storey, p, n, self.game.shut_sides(home.number)));
        [0, 1, 2].map(|k| c[k] * light[k] * sky)
    }

    /// Tops and undersides of what is built, each row by how far it is.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn built_flat(&self, to: &mut Canvas, line: Line, near: f32, far: f32, i: u32, curtain: f32) {
        let (Some(style), b) = (&self.style, &self.game.blocks[i as usize]) else { return };
        let home = self.game.homes.as_ref().and_then(|h| h.design(i));
        if matches!(b.solid, Solid::Glass | Solid::Rock | Solid::Slope | Solid::Door) {
            return;
        }
        let ey = self.eye[1];
        let above = ey > b.y[1];
        let high = if above { b.y[1] } else { b.y[0] };
        // Under a pitched roof nobody sees the slab from above.
        if !above && ey >= b.y[0] || above && b.solid == Solid::Roof && home.is_some_and(|h| !h.planes.is_empty()) {
            return;
        }
        let row = |d: f32| self.horizon - self.focal * (high - ey) / (d * line.square);
        let n = [0.0, if above { 1.0 } else { -1.0 }, 0.0];
        let loose = self.game.homes.as_ref().filter(|h| h.paint.contains_key(&i));
        let mut air = Air::new();
        let piece = self.game.homes.as_ref().and_then(|h| h.pieces.get(&i).map(|p| (p, &h.designs[p.house as usize])));
        if piece.is_some() && near > PIECES_M {
            return;
        }
        let lately = Lately::new();
        for y in super::view::rows(row(far).min(row(near)), row(far).max(row(near))) {
            let at = (self.focal * (ey - high) / ((y as f32 + 0.5 - self.horizon) * line.square)).clamp(near, far);
            if to.depth[y] < at || to.front[y] < at {
                continue;
            }
            let p = [self.eye[0] + line.dx * at, high, self.eye[2] + line.dz * at];
            let (px, pz) = self.spreads(at, ey - high, line);
            let c = match (home, b.solid) {
                (Some(h), Solid::Floor) if above => {
                    let step = b.y[1] - b.y[0] > 0.3;
                    if step {
                        let c = times(mix([150.0, 120.0, 86.0], CONCRETE, (h.seed >> 5 & 1) as f32), 0.8 + 0.4 * cloud(p[0] / 1.1, p[2] / 1.1, px.max(pz)));
                        let light = in_a_room(style, n, self.sun_on(style, home, true, p, n), h.daylight(0, p, n, self.game.shut_sides(h.number)));
                        [0, 1, 2].map(|k| c[k] * light[k] * 0.92)
                    } else {
                        self.on_the_floor(style, h, h.storey(high + 0.2).max(1), p, at, ey - high, line, &lately)
                    }
                }
                (Some(h), Solid::Floor | Solid::Roof) if !above => {
                    let (x, z) = (p[0] - h.lo[0], p[2] - h.lo[1]);
                    let wall = x.min(z).min(h.hi[0] - p[0]).min(h.hi[1] - p[2]);
                    let c = if self.game.config.detailed && wall >= 0.0 { h.fine_ceiling(x, z, px, pz, &lately) } else { h.overhead(x, z, px, pz, wall < 0.0) };
                    let light = if wall < 0.0 { outdoors(style, n, 0.0) } else { in_a_room(style, n, 0.0, h.daylight(h.storey(high - 0.1), p, n, self.game.shut_sides(h.number))) };
                    // Light comes in from the windows: it is darkest in the corners.
                    let sky = if wall < 0.0 { 1.0 } else { 1.0 - 0.32 * (1.0 - (wall - HALF_WALL) / 0.9).clamp(0.0, 1.0).powi(2) };
                    [0, 1, 2].map(|k| c[k] * light[k] * sky)
                }
                _ if piece.is_some() => {
                    let (p_, h) = piece.unwrap();
                    let ([s, long], [v, wide]) = ([p[0] - b.lo[0], b.hi[0] - b.lo[0]], [p[2] - b.lo[1], b.hi[1] - b.lo[1]]);
                    let c = super::furniture::colour(p_, false, true, [s, long], [v, wide], [px, pz], i);
                    let storey = h.storey(b.y[0]);
                    let light = in_a_room(style, n, if above { self.sun_on(style, Some(h), true, p, n) } else { 0.0 }, h.daylight(storey, p, n, self.game.shut_sides(h.number)) * if above { 1.0 } else { 0.5 });
                    [0, 1, 2].map(|k| c[k] * light[k])
                }
                _ if loose.is_some() => {
                    let free = self.game.is_open() && !loose.is_some_and(|h| h.is_roofed([p[0], high + n[1] * 0.1, p[2]]));
                    let across = at * line.square / self.focal;
                    let point = super::soils::Point { across, along: across * (1.0 + (at / (ey - high).abs().max(0.02)).powi(2)).sqrt(), way: [line.dx, line.dz] };
                    let ground = if self.game.in_works() { loose.and_then(|h| h.paint.get(&i)).and_then(|c| super::maps::laid(c, p[0], p[2], point)) } else { None };
                    let (c, n) = match ground {
                        Some((c, lean)) if above => { let long = (1.0 + lean[0] * lean[0] + lean[1] * lean[1]).sqrt(); (c, [-lean[0] / long, 1.0 / long, -lean[1] / long]) }
                        Some((c, _)) => (c, n),
                        None => (loose.and_then(|h| h.painted(i, p[0], p[2], px.max(pz))).unwrap_or(CONCRETE), n),
                    };
                    let light = if free { outdoors(style, n, self.sun_on(style, None, false, p, n)) } else { in_a_room(style, n, 0.0, 1.0) };
                    [0, 1, 2].map(|k| c[k] * light[k])
                }
                _ => {
                    // A sill, a lintel, or a flat roof with the dirt that rain leaves in its hollows.
                    let c = match (home, b.solid) {
                        (_, Solid::Roof) => {
                            let wet = cloud(p[0] / 5.0, p[2] / 5.0, px.max(pz) / 5.0);
                            let rim = home.map_or(1.0, |h| (p[0] - h.lo[0]).min(p[2] - h.lo[1]).min(h.hi[0] - p[0]).min(h.hi[1] - p[2]) + 0.3);
                            if self.game.config.detailed { fine_walls::fine_slab(u64::from(i), p[0], p[2], px, pz, rim) } else { times(mix(CONCRETE, [104.0, 100.0, 90.0], rise(0.4, 0.75, wet)), if rim < 0.25 { 1.1 } else { 0.9 }) }
                        }
                        (Some(h), _) => mix(h.trim, CONCRETE, 0.5),
                        _ => CONCRETE,
                    };
                    let light = if home.is_some_and(|h| h.within) { in_a_room(style, n, 0.0, 1.0) } else { outdoors(style, n, self.sun_on(style, home, false, p, n)) };
                    [0, 1, 2].map(|k| c[k] * light[k])
                }
            };
            to.out[y] = point(air.through(self, c, at, curtain));
            to.depth[y] = at + 0.02;
        }
    }

    /// The sides of what is built, panes, pitched roofs and rocks.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn built(&self, to: &mut Canvas, line: Line, near: f32, far: f32, i: u32, curtain: f32) {
        let (Some(style), b) = (&self.style, &self.game.blocks[i as usize]) else { return };
        let home = self.game.homes.as_ref().and_then(|h| h.design(i));
        match b.solid {
            Solid::Rock => return self.boulder(to, style, line, near, far, i, curtain),
            Solid::Door => return self.leaf_of_a_door(to, style, line, i, curtain),
            Solid::Roof => if let Some(h) = home.filter(|h| !h.planes.is_empty()) { self.pitched(to, style, line, near, far, h, curtain) },
            _ => {}
        }
        let (ex, ey, ez) = (self.eye[0], self.eye[1], self.eye[2]);
        let (hx, hz) = (ex + line.dx * near, ez + line.dz * near);
        // Which side it is: the one the look came to last.
        let into = |o: f32, d: f32, lo: f32, hi: f32| if d.abs() < 1e-7 { f32::NEG_INFINITY } else { ((lo - o) / d).min((hi - o) / d) };
        let facing_x = into(ex, line.dx, b.lo[0], b.hi[0]) > into(ez, line.dz, b.lo[1], b.hi[1]);
        let n = if facing_x { [-line.dx.signum(), 0.0, 0.0] } else { [0.0, 0.0, -line.dz.signum()] };
        let meets = (n[0] * line.dx + n[2] * line.dz).abs().max(0.04);
        let pv = near * line.square / self.focal;
        let ps = near / self.focal / meets;
        let row = |h: f32| self.horizon - self.focal * (h - ey) / (near * line.square);
        let rows = super::view::rows(row(b.y[1]), row(b.y[0]));
        if rows.is_empty() {
            return;
        }
        let up_at = |y: usize| ey + (self.horizon - y as f32 - 0.5) * pv;
        if b.solid == Solid::Glass {
            if self.game.broken.contains(&i) {
                return self.splinters(to, style, b, rows, &up_at, if facing_x { hz - b.lo[1] } else { hx - b.lo[0] }, facing_x, (near, ps, pv), home, curtain);
            }
            return self.pane(to, style, b, rows, &up_at, if facing_x { hz - b.lo[1] } else { hx - b.lo[0] }, facing_x, meets, (near, ps, pv), home, curtain);
        }
        let mut air = Air::new();
        let detailed = self.game.config.detailed;
        let Some(h) = home else {
            if let Some((piece, h)) = self.game.homes.as_ref().and_then(|h| h.pieces.get(&i).map(|p| (p, &h.designs[p.house as usize]))) {
                if near > PIECES_M {
                    return;
                }
                let (s, long) = if facing_x { (hz - b.lo[1], b.hi[1] - b.lo[1]) } else { (hx - b.lo[0], b.hi[0] - b.lo[0]) };
                let looks = if facing_x { u8::from(n[0] > 0.0) } else { 2 + u8::from(n[2] > 0.0) };
                let (storey, shut) = (h.storey(b.y[0]), self.game.shut_sides(h.number));
                let floor = h.floor + storey as f32 * STOREY;
                let mut lit = (usize::MAX, [0.0f32; 3]);
                for y in rows.filter(|y| to.depth[*y] >= near) {
                    let up = up_at(y);
                    if lit.0 != y / SUN_ROWS {
                        let p = [hx, up, hz];
                        lit = (y / SUN_ROWS, in_a_room(style, n, self.sun_on(style, Some(h), true, p, n), h.daylight(storey, p, n, shut)));
                    }
                    // Less light comes to what is near the floor.
                    let low = 0.72 + 0.28 * rise(0.0, 0.45, up - floor);
                    let c = super::furniture::colour(piece, looks == piece.front, false, [s, long], [up - b.y[0], b.y[1] - b.y[0]], [ps, pv], i);
                    to.out[y] = point(air.through(self, [0, 1, 2].map(|k| c[k] * lit.1[k] * low), near, curtain));
                    to.whose[y] = 0;
                }
                return;
            }
            if let Some(homes) = self.game.homes.as_ref().filter(|h| h.paint.contains_key(&i)) {
                let free = self.game.is_open() && !homes.is_roofed([hx + n[0] * 0.1, b.y[0].max(ey.min(b.y[1])) - 0.05, hz + n[2] * 0.1]);
                let bare = free && homes.paint.get(&i) == Some(&super::maps::CONCRETE);
                let (mut light, s, long) = (in_a_room(style, n, 0.0, 1.0), if facing_x { hz - b.lo[1] } else { hx - b.lo[0] }, if facing_x { b.hi[1] - b.lo[1] } else { b.hi[0] - b.lo[0] });
                let chest = self.game.chest_drawn(i, facing_x);
                let first = rows.clone().find(|y| to.depth[*y] >= near).unwrap_or(0);
                for y in rows.filter(|y| to.depth[*y] >= near) {
                    let up = up_at(y);
                    if free && (y % SUN_ROWS == 0 || y == first) {
                        light = outdoors(style, n, self.sun_on(style, None, false, [hx, up, hz], n));
                    }
                    let c = homes.painted(i, s, up, ps.max(pv)).unwrap_or(CONCRETE);
                    let c = if bare { times(c, super::maps::stood(if facing_x { hz } else { hx }, up - b.y[0], b.y[1] - b.y[0], ps.max(pv))) } else if !free && long > 1.4 && b.y[1] - b.y[0] > 0.9 { times(c, super::maps::plastered(if facing_x { hz } else { hx }, up - b.y[0], b.y[1] - b.y[0], ps.max(pv))) } else { c };
                    if let Some((kind, front)) = chest {
                        let c = super::home_chests::side_of_a_chest(kind, front, c, [s, long], [up - b.y[0], b.y[1] - b.y[0]], [ps, pv], i);
                        to.out[y] = point(air.through(self, [0, 1, 2].map(|k| c[k] * light[k]), near, curtain));
                        to.whose[y] = 0;
                        continue;
                    }
                    // A darker rim, so that one box is told from the next, and dirt at its foot.
                    let rim = band(s, 0.03, long - 0.03, ps) * band(up, b.y[0] + 0.03, b.y[1] - 0.03, pv);
                    let c = times(c, (0.72 + 0.28 * rim) * (0.84 + 0.16 * rise(0.0, 0.35, up - b.y[0])));
                    to.out[y] = point(air.through(self, [0, 1, 2].map(|k| c[k] * light[k]), near, curtain));
                    to.whose[y] = 0;
                }
                return;
            }
            for y in rows {
                if to.depth[y] >= near {
                    let light = outdoors(style, n, self.sun_on(style, None, false, [hx, up_at(y), hz], n));
                    to.out[y] = point(air.through(self, [0, 1, 2].map(|k| CONCRETE[k] * light[k]), near, curtain));
                    to.whose[y] = 0;
                }
            }
            return;
        };
        let k = usize::from(!facing_x);
        let (at, lo, hi) = (if facing_x { hx } else { hz }, h.lo[k], h.hi[k]);
        let close_to = |v: f32| (at - v).abs() < 0.03;
        let outer = close_to(hi + HALF_WALL) || close_to(lo - HALF_WALL) || close_to(hi) || close_to(lo) || b.solid == Solid::Roof;
        let inner = close_to(hi - HALF_WALL) || close_to(lo + HALF_WALL);
        let to_hi = (at - lo) * 2.0 > hi - lo;
        let side = match (facing_x, to_hi) { (false, true) => 0, (true, true) => 1, (false, false) => 2, _ => 3 };
        let (s, long) = if facing_x { (hz - h.lo[1], h.hi[1] - h.lo[1]) } else { (hx - h.lo[0], h.hi[0] - h.lo[0]) };
        let storey = h.storey((b.y[1] - 0.2).max(b.y[0]));
        let base = h.floor + storey as f32 * STOREY;
        let land = if storey == 0 { self.game.land.height(hx, hz) } else { h.floor };
        let falls = n[0] * style.sun[0] + n[2] * style.sun[2];
        // How far down the eaves throw their shadow on this wall.
        let eaves = if falls > 0.0 { 0.2 * style.sun[1] / falls } else { 0.0 };
        // The light of a whole side: only how much of the sun comes to it differs. Then that of the sides of what stands out of it.
        let of_side = |n: C, open: bool| if open && !h.within { (outdoors(style, n, 0.0), outdoors(style, n, 1.0)) } else { (in_a_room(style, n, 0.0, 1.0), in_a_room(style, n, 1.0, 1.0)) };
        let mut lights = [of_side(n, outer); 5];
        let deep = if outer && b.solid == Solid::Wall { 1.0 - rise(DEEP_M * 0.7, DEEP_M, near) } else { 0.0 };
        if deep > 0.0 {
            let along = if facing_x { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
            for (face, n) in [(LEFT, along.map(|v: f32| -v)), (RIGHT, along), (UP, [0.0, 1.0, 0.0]), (DOWN, [0.0, -1.0, 0.0])] {
                lights[face] = of_side(n, true);
            }
        }
        let slides = if facing_x { line.dz } else { line.dx } / meets;
        let sun_way = (falls > 0.02).then(|| [if facing_x { style.sun[2] } else { style.sun[0] } / falls, style.sun[1] / falls].map(|v| v.clamp(-6.0, 6.0)));
        let mut day = 1.0;
        let (shut, flat) = (self.game.shut_sides(h.number), self.game.open_sides(h.number, side));
        let (mut sun, mut asked) = (0.0, usize::MAX);
        let slow = std::cell::Cell::new((i32::MIN / 2, [0.0f32; 6], [0.0f32; 6]));
        let mut plain: Option<C> = None;
        let mut hung = None;
        // Slabs lie edge to edge: what is hidden by the next one's underside must not shine through the joint.
        let joint = if b.solid == Solid::Wall { 0.0 } else { 0.03 };
        for y in rows {
            if to.depth[y] < near + joint || to.front[y] < near {
                continue;
            }
            if !super::view::wanted(to.wants, y) {
                (to.out[y], to.whose[y]) = ([91, 90, 88], 0);
                continue;
            }
            let up = up_at(y);
            let p = [hx, up, hz];
            if asked != y / SUN_ROWS {
                asked = y / SUN_ROWS;
                sun = if h.within { 0.0 } else { self.sun_on(style, home, !outer, p, n) };
                if !outer {
                    day = h.daylight(storey, p, n, shut);
                }
            }
            let spot = Spot { s, up: up - h.floor, v: up - base, g: up - land, ps, pv, lean: [slides, (up - ey) / near / meets], sun: sun_way, deep, fine: detailed, slow: Some(&slow) };
            let mut face = 0;
            let (c, sky, open) = match b.solid {
                Solid::Wall if outer => {
                    let under = ((h.eaves - 0.25 - up - eaves) / 0.06).clamp(0.0, 1.0);
                    if near > PLAIN_M {
                        (times(*plain.get_or_insert_with(|| h.bare(side, &spot)), 0.96), if h.eaves - up < 0.6 { 0.85 } else { 1.0 }, sun * under)
                    } else {
                        let mut it = h.outside(side, storey, long, &spot, style.worn, flat);
                        if detailed && it.face == 0 {
                            h.fine_outside(&mut it, side, storey, long, &spot, near, hung.get_or_insert_with(|| h.hung(side, storey, long, s)));
                        }
                        face = it.face;
                        (it.c, it.sky, sun * under * it.open)
                    }
                }
                Solid::Wall if inner => {
                    let (c, sky) = h.inside(side, storey, long, &Spot { g: if storey == 0 { spot.g } else { spot.v }, ..spot });
                    (c, sky, sun)
                }
                // The depth of a door or a window in its wall.
                Solid::Wall => (times(h.trim, if detailed { h.worn_plaster(at, up, ps, pv) } else { 0.8 + 0.3 * cloud(up / 1.3, at / 1.3, pv) }), 0.86, sun),
                Solid::Floor if b.y[1] - b.y[0] > 0.3 => {
                    let down = b.y[1] - up;
                    let wood = h.seed >> 5 & 1 == 0;
                    let c = if wood { boards(h.seed ^ 13, [146.0, 114.0, 80.0], up, s, pv, ps, 0.3, false) } else { times(CONCRETE, 0.8 + 0.3 * cloud(s / 1.7, up / 1.7, pv)) };
                    // Every step has a lip with a shadow under it.
                    let c = times(c, 1.0 + 0.16 * band(down, 0.0, 0.035, pv) - 0.35 * band(down, 0.035, 0.07, pv));
                    match h.stairs[storey.min(1)] {
                        // From the side: a slanting board that carries the steps, and what closes the room under them.
                        Some((axis, begin, run, way)) if usize::from(!facing_x) != axis => {
                            let line = (if axis == 0 { hx } else { hz } - begin) * way / run * STOREY;
                            let v = up - h.floor - storey.min(1) as f32 * STOREY;
                            let below = if wood { boards(h.seed ^ 21, times(h.trim, 0.9), s, up, ps, pv, 0.16, false) } else if detailed { times(h.rooms[0], h.worn_plaster(s, up, ps, pv)) } else { times(h.rooms[0], 0.92 + 0.12 * cloud(s / 2.7, up / 2.7, pv)) };
                            let below = times(mix(below, times(h.trim, 0.85), band(v, -2.0, 0.13, pv)), 1.0 - 0.3 * (1.0 - (line - 0.3 - v) / 0.35).clamp(0.0, 1.0));
                            let carries = times(if wood { h.trim } else { CONCRETE }, 0.95 + 0.15 * cloud(s / 1.9, up / 1.9, pv));
                            let c = mix(c, below, band(v, -2.0, line - 0.28, pv));
                            (mix(c, carries, band(v, line - 0.28, line + 0.02, pv)), 0.95, sun)
                        }
                        _ => (c, 0.95, sun),
                    }
                }
                Solid::Floor => (times(if h.made == Made::Blocks || h.made == Made::Plaster { CONCRETE } else { [120.0, 94.0, 68.0] }, 0.85 + 0.3 * cloud(s / 2.0, up, ps.max(pv))), 0.72, if outer { sun } else { 0.0 }),
                _ => {
                    // The edge of the roof: a board, or concrete that has been dripped on.
                    let down = b.y[1] - up;
                    let c = match h.cover {
                        Cover::Slab => { let wet = cloud(s / 1.3, up / 7.0, (ps / 1.3).max(pv / 7.0)); mix(times(CONCRETE, 1.02), [84.0, 80.0, 70.0], rise(0.4, 0.8, wet) * 0.6 * band(down, 0.05, 1.0, pv)) }
                        Cover::Straw => times(h.roof, (0.5 + 0.6 * cloud(s / 0.4, up / 1.5, ps / 0.4)) * (1.0 - 0.5 * down)),
                        cover => {
                            let lip = if cover == Cover::Tiles { 0.09 } else { 0.05 } * (1.0 + (0.15 * (s / 0.23 * std::f32::consts::TAU).cos() + 0.2 * (dice01(h.seed, floor(s / 0.23 + 0.5), 77) - 0.5)) * seen(0.23, ps));
                            let board = times(mix(h.trim, [118.0, 94.0, 70.0], 0.35), 0.8 + 0.4 * cloud(s / 2.2, up / 0.9, ps / 2.2));
                            mix(times(board, 1.0 - 0.28 * band(down, lip, lip + 0.05, pv)), times(h.roof, 0.86), band(down, -1.0, lip, pv))
                        }
                    };
                    (c, 0.95, sun)
                }
            };
            let (dark, full) = lights[face];
            to.out[y] = point(air.through(self, [0, 1, 2].map(|k| c[k] * (dark[k] * day + (full[k] - dark[k]) * open) * sky), near, curtain));
            to.whose[y] = 0;
        }
    }

    /// Glass: what is behind it, and over that the sky it throws back, the more the flatter one looks at it. Its bars hide what is behind them.
    #[allow(clippy::too_many_arguments)]
    fn pane(&self, to: &mut Canvas, style: &Style, b: &Block, rows: std::ops::Range<usize>, up_at: &dyn Fn(usize) -> f32, s: f32, facing_x: bool, meets: f32, (near, ps, pv): (f32, f32, f32), home: Option<&Design>, curtain: f32) {
        let long = if facing_x { b.hi[1] - b.lo[1] } else { b.hi[0] - b.lo[0] };
        let trim = home.map_or(CONCRETE, |h| h.trim);
        let upright = band(s, -0.1, 0.05, ps).max(band(s, long - 0.05, long + 0.1, ps)).max(band(s, long / 2.0 - 0.03, long / 2.0 + 0.03, ps));
        let light = in_a_room(style, [0.0, 0.0, 0.0], 0.0, 1.0);
        for y in rows.filter(|y| to.depth[*y] >= near && to.front[*y] >= near) {
            let up = up_at(y);
            let v = up - b.y[0];
            let tall = b.y[1] - b.y[0];
            let bar = upright.max(band(v, -0.1, 0.05, pv)).max(band(v, tall - 0.05, tall + 0.1, pv)).max(band(v, tall * 0.62, tall * 0.62 + 0.04, pv));
            // What it mirrors lies as high as one looks up through it: above the horizon sky, below it the dark of trees and ground.
            let rises = (up - self.eye[1]) / near;
            let sky = mix(style.sky[1], style.sky[0], (rises * 1.4).clamp(0.0, 1.0));
            let mirrored = mix([86.0, 92.0, 78.0], sky, rise(-0.03, 0.09, rises + 0.05 * (cloud(s / 1.9, 0.3, ps) - 0.5)));
            let dust = cloud(s / 1.2, v / 1.2, pv) * 0.5 + 0.5 * (1.0 - (s.min(long - s).min(v).min(tall - v) / 0.25).min(1.0));
            let part = 0.2 + 0.7 * (1.0 - meets).powi(3);
            let through = over(to.out[y], [0.0; 3], 0.12);
            let c = over(through, self.lit(mirrored, near, curtain), part);
            let c = over(c, self.lit([0, 1, 2].map(|k| [176.0, 168.0, 150.0][k] * light[k]), near, curtain), 0.22 * dust);
            to.out[y] = over(c, self.lit([0, 1, 2].map(|k| trim[k] * light[k] * 1.25), near, curtain), bar);
            if bar > 0.5 {
                to.whose[y] = 0;
            }
        }
    }

    /// One leaf of a door that is shut, or on its way, or stands out from the wall because that has no room for it.
    fn leaf_of_a_door(&self, to: &mut Canvas, style: &Style, line: Line, i: u32, curtain: f32) {
        let (Some(h), Some(leaf)) = (self.game.homes.as_ref().and_then(|h| h.design(i)), self.game.leaf_as_it_stands(i)) else { return };
        let Leaf { floor: bed, face, along, wide, .. } = leaf;
        let Some(met) = leaf.crossed([self.eye[0], self.eye[2]], [line.dx, line.dz]) else { return };
        let near = met.near.max(0.02);
        let row = |y: f32| self.horizon - self.focal * (y - self.eye[1]) / (near * line.square);
        let (x, z) = (self.eye[0] + line.dx * near, self.eye[2] + line.dz * near);
        let n = [met.n[0], 0.0, met.n[1]];
        let meets = (n[0] * line.dx + n[2] * line.dz).abs().max(0.04);
        let (ps, pv) = (near / self.focal / meets, near * line.square / self.focal);
        // Its upper end stands in the frame. Which of its two faces it is, and whether that looks into the room.
        let outer = met.n[0] * face[0] + met.n[1] * face[1];
        let edge = (met.n[0] * along[0] + met.n[1] * along[1]).abs() > 0.5;
        let inside = !edge && outer < 0.0 && self.game.leaf_is_shut(i);
        let old = cloud(met.s / 0.8 + h.shift[0], bed / 3.0, ps / 0.8);
        let (mut sun, mut asked) = (0.0, usize::MAX);
        let shut = self.game.shut_sides(h.number);
        let mut day = 1.0;
        let mut air = Air::new();
        for y in super::view::rows(row(bed + super::doors::TALL), row(bed + leaf.below)) {
            if to.depth[y] < near || to.front[y] < near {
                continue;
            }
            let up = self.eye[1] + (self.horizon - y as f32 - 0.5) * pv;
            let (p, v) = ([x, up, z], up - bed);
            if asked != y / SUN_ROWS {
                asked = y / SUN_ROWS;
                sun = if inside || h.within { 0.0 } else { self.sun_on(style, None, false, p, n) };
                day = if inside { h.daylight(0, p, n, shut) } else { 1.0 };
            }
            let c = if edge { times(h.door, 0.8) } else if self.game.config.detailed { h.fine_leaf(met.s, v, wide, ps, pv) } else { h.leaf(met.s, v, wide, ps, pv, old) };
            // Dirt at its foot, and a dark joint where the two leaves meet and at the hinges.
            let joint = if edge { 0.0 } else { band(met.s, -1.0, 0.012, ps).max(band(met.s, wide - 0.012, wide + 1.0, ps)) };
            let c = times(mix(c, DIRT, 0.35 * (1.0 - v / 0.3).clamp(0.0, 1.0)), 1.0 - 0.45 * joint);
            let light = if inside || h.within { in_a_room(style, n, 0.0, day) } else { outdoors(style, n, sun) };
            // It stands back in its frame: there is a little less sky for it.
            to.out[y] = point(air.through(self, [0, 1, 2].map(|k| c[k] * light[k] * 0.93), near, curtain));
            to.whose[y] = 0;
        }
    }

    /// What is left of a pane in its frame: teeth of glass along all four sides, long in one place and gone in the next.
    #[allow(clippy::too_many_arguments)]
    fn splinters(&self, to: &mut Canvas, style: &Style, b: &Block, rows: std::ops::Range<usize>, up_at: &dyn Fn(usize) -> f32, s: f32, facing_x: bool, (near, ps, pv): (f32, f32, f32), home: Option<&Design>, curtain: f32) {
        let long = if facing_x { b.hi[1] - b.lo[1] } else { b.hi[0] - b.lo[0] };
        let (trim, tall) = (home.map_or(CONCRETE, |h| h.trim), b.y[1] - b.y[0]);
        let key = hash2(77, (b.lo[0] * 16.0) as i32, (b.lo[1] * 16.0 + b.y[0]) as i32);
        // How far the glass still stands into the opening at a place along one of its sides.
        let tooth = |x: f32, side: i32| {
            // A few large ones and small ones between them, no two alike.
            let one = |wide: f32, most: f32, there: f32, n: i32| {
                let k = floor(x / wide);
                let (peak, high) = (0.12 + 0.76 * dice01(key, k, side + n), dice01(key, k, side + n + 4));
                let part = x / wide - k as f32;
                if high > there { 0.0 } else { most * (0.25 + 0.75 * high / there) * (part / peak).min((1.0 - part) / (1.0 - peak)) }
            };
            0.05 + one(0.29, 0.3, 0.42, 0).max(one(0.17, 0.11, 0.6, 10)).max(one(0.07, 0.03, 0.8, 20))
        };
        let upright = band(s, -0.1, 0.05, ps).max(band(s, long - 0.05, long + 0.1, ps));
        let (light, below, above) = (in_a_room(style, [0.0, 0.0, 0.0], 0.0, 1.0), tooth(s, 0), tooth(s, 1));
        for y in rows.filter(|y| to.depth[*y] >= near && to.front[*y] >= near) {
            let v = up_at(y) - b.y[0];
            let bar = upright.max(band(v, -0.1, 0.05, pv)).max(band(v, tall - 0.05, tall + 0.1, pv));
            let deep = (below - v).max(above - (tall - v)).max(tooth(v, 2) - s).max(tooth(v, 3) - (long - s));
            let glass = (deep / ps.max(pv) + 0.5).clamp(0.0, 1.0);
            if glass > 0.0 {
                // Its edge catches the light.
                let edge = 1.0 - (deep / 0.008f32.max(pv)).clamp(0.0, 1.0);
                let c = over(to.out[y], self.lit(mix(style.sky[1], [214.0, 226.0, 222.0], 0.5), near, curtain), glass * (0.34 + 0.4 * edge));
                to.out[y] = c;
            }
            to.out[y] = over(to.out[y], self.lit([0, 1, 2].map(|k| trim[k] * light[k] * 1.25), near, curtain), bar);
            if bar > 0.5 {
                to.whose[y] = 0;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// Goes down the rows a body may be on and asks for each what is there. The upper and lower edge are as soft as they cut through a point.
    fn body(&self, to: &mut Canvas, line: Line, nearest: f32, top: f32, bottom: f32, meets: &dyn Fn(f32) -> Option<f32>, colour: &mut dyn FnMut(f32, f32) -> C, curtain: f32) {
        let rises = |y: f32| (self.horizon - y) * line.square / self.focal;
        let mut before = false;
        let mut air = Air::new();
        let rows = super::view::rows(top - 1.0, bottom + 1.0);
        for y in rows {
            // No nearer than the box it stands in, which is all that is asked here.
            if to.front[y] < nearest {
                before = false;
                continue;
            }
            let middle = y as f32 + 0.5;
            let hit = meets(rises(middle));
            let there = hit.is_some();
            let below = there != before || !there && meets(rises(middle + 0.45)).is_some();
            before = there;
            let (at, part) = if below {
                let all: Vec<f32> = [-0.375, -0.125, 0.125, 0.375].iter().filter_map(|k| meets(rises(middle + k))).collect();
                match (hit, all.first()) {
                    (_, None) => continue,
                    (Some(t), _) => (t, (all.len() as f32 / 4.0).max(0.5)),
                    (None, Some(t)) => (*t, all.len() as f32 / 4.0),
                }
            } else {
                match hit { Some(t) => (t, 1.0), None => continue }
            };
            if to.depth[y] < at {
                continue;
            }
            let c = air.through(self, colour(at, rises(middle)), at, curtain);
            to.out[y] = over(to.out[y], c, part);
            if part > 0.5 {
                to.whose[y] = 0;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn pitched(&self, to: &mut Canvas, style: &Style, line: Line, near: f32, far: f32, h: &Design, curtain: f32) {
        let e = self.eye;
        let row = |up: f32, d: f32| self.horizon - self.focal * (up - e[1]) / (d * line.square);
        let (top, bottom) = (row(h.top, near).min(row(h.top, far)), row(h.eaves, near).max(row(h.eaves, far)));
        if super::view::rows(top - 1.0, bottom + 1.0).is_empty() {
            return;
        }
        // Along this line every side is only a rise against the way.
        let sides: Vec<(f32, f32, f32)> = h.planes.iter().map(|p| (p.n[0] * line.dx + p.n[2] * line.dz, p.n[1], p.c - p.n[0] * e[0] - p.n[1] * e[1] - p.n[2] * e[2])).collect();
        let enters = |rises: f32| -> Option<(f32, usize)> {
            let (mut t, mut out, mut which) = (near, far, usize::MAX);
            for (k, (way, up, room)) in sides.iter().enumerate() {
                let down = way + up * rises;
                if down.abs() < 1e-7 {
                    if *room < 0.0 { return None }
                } else if down > 0.0 {
                    out = out.min(room / down);
                } else if room / down >= t - 1e-3 {
                    (t, which) = (room / down, k);
                }
            }
            // From below one sees the slab, not into the roof.
            let floor = (h.eaves - e[1]) / rises;
            if rises > 0.0 && floor > t || rises <= 0.0 && e[1] < h.eaves { return None }
            if rises < 0.0 { out = out.min(floor) }
            (t < out && which != usize::MAX).then_some((t, which))
        };
        let (mut sun, mut asked) = (0.0, (usize::MAX, 0));
        let mut rows = 0usize;
        self.body(to, line, near, top, bottom, &|r| enters(r).map(|v| v.0), &mut |at, rises| {
            let k = enters(rises).map_or(0, |v| v.1);
            let plane = &h.planes[k];
            let p = [e[0] + line.dx * at, e[1] + rises * at, e[2] + line.dz * at];
            rows += 1;
            if asked != (k, rows / SUN_ROWS) {
                asked = (k, rows / SUN_ROWS);
                // The slabs under it are steps: asked a step higher, they throw no stripes on it.
                sun = self.sun_on(style, None, false, [p[0], p[1] + if plane.slope { LAYER } else { 0.0 }, p[2]], plane.n);
            }
            self.roof_at(style, line, h, k, p, (at, rises), sun)
        }, curtain);
    }

    /// One place `at` metres off on side `k` of a pitched roof, met by a look that rises so much a metre, in its light and without the haze.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn roof_at(&self, style: &Style, line: Line, h: &Design, k: usize, p: [f32; 3], (at, rises): (f32, f32), sun: f32) -> C {
        let plane = &h.planes[k];
        let light = outdoors(style, plane.n, sun);
        let wide = at / self.focal;
        let axis = usize::from(plane.n[2] != 0.0);
        let u = p[2 - axis * 2] - if axis == 0 { h.lo[1] } else { h.lo[0] };
        let level = 1.0 / (line.dx * line.dx + line.dz * line.dz + rises * rises).sqrt();
        let meets = ((plane.n[0] * line.dx + plane.n[1] * rises + plane.n[2] * line.dz) * level).abs().max(0.05);
        // How a point is stretched on the slope: along the look, not across it.
        let away = [line.dx, line.dz][1 - axis].abs();
        let (pu, pw) = (wide * (1.0 + away * (1.0 / meets - 1.0)), wide * (1.0 + (1.0 - away) * (1.0 / meets - 1.0)));
        let c = if plane.slope {
            let up = p[1] - h.eaves;
            let steep = plane.n[axis * 2].abs();
            let w = (h.top - p[1]) / steep;
            let mut c = if self.game.config.detailed && at < PLAIN_M { h.fine_roof(u, w, pu, pw, up / steep) } else if at > PLAIN_M * 1.5 { h.covered(u, w, pu.max(0.5), pw.max(0.5), up / steep) } else { h.covered(u, w, pu, pw, up / steep) };
            // The cap on the ridge, and along the edges where two slopes meet or one ends.
            let edge = h.planes.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, q)| q.c - q.n[0] * p[0] - q.n[1] * p[1] - q.n[2] * p[2]).fold(f32::INFINITY, f32::min);
            let cap = band(edge, -1.0, 0.09, pu.min(pw));
            c = times(mix(c, times(h.roof, 1.08), cap * 0.8), 1.0 - 0.3 * band(edge, 0.09, 0.13, pu.min(pw)));
            c
        } else {
            // A gable: the wall goes on behind the boards that end the roof.
            let to_slope = h.planes.iter().filter(|q| q.slope).map(|q| q.c - q.n[0] * p[0] - q.n[1] * p[1] - q.n[2] * p[2]).fold(f32::INFINITY, f32::min);
            // The numbers of the sides: 0 to z, 1 to x, 2 and 3 the other way.
            let side = 1 - axis + if plane.n[axis * 2] > 0.0 { 0 } else { 2 };
            let spot = Spot { s: u, up: p[1] - h.floor, v: 1.5, g: 9.0, ps: pu, pv: wide, lean: [0.0; 2], sun: None, deep: 0.0, fine: self.game.config.detailed, slow: None };
            let c = h.bare(side, &spot);
            let rake = band(to_slope, -1.0, 0.17, wide);
            let shade = 1.0 - 0.45 * (1.0 - (to_slope - 0.17).max(0.0) / 0.35).clamp(0.0, 1.0);
            let middle = u - (if axis == 0 { h.hi[1] - h.lo[1] } else { h.hi[0] - h.lo[0] }) / 2.0;
            let vent = if h.top - h.eaves > 1.5 { band(middle, -0.3, 0.3, pu) * band(p[1] - h.eaves, 0.45, 0.95, wide) } else { 0.0 };
            let c = mix(times(c, shade), times(h.trim, 0.8 - 0.55 * lines(p[1], 0.1, 0.05, wide)), vent);
            mix(c, times(mix(h.trim, [118.0, 94.0, 70.0], 0.35), 0.95), rake)
        };
        [0, 1, 2].map(|k| c[k] * light[k])
    }

    #[allow(clippy::too_many_arguments)]
    fn boulder(&self, to: &mut Canvas, style: &Style, line: Line, near: f32, far: f32, i: u32, curtain: f32) {
        let (e, b) = (self.eye, &self.game.blocks[i as usize]);
        let row = |up: f32, d: f32| self.horizon - self.focal * (up - e[1]) / (d * line.square);
        let (top, bottom) = (row(b.y[1], near).min(row(b.y[1], far)), row(b.y[0], near).max(row(b.y[0], far)));
        if super::view::rows(top, bottom).is_empty() {
            return;
        }
        let Some(rock) = self.game.homes.as_ref().and_then(|h| h.rock(i)) else { return };
        let (mut sun, mut rows) = (0.0, 0usize);
        self.body(to, line, near, top, bottom, &|r| rock.meets(e, [line.dx, r, line.dz]).map(|v| v.t), &mut |at, rises| {
            // On the rim the middle of the point may miss it: it looks towards the eye there.
            let met = rock.meets(e, [line.dx, rises, line.dz]).unwrap_or(Met { t: at, n: [-line.dx, 0.0, -line.dz], face: 99, edge: 1.0 });
            let n = met.n;
            let p = [e[0] + line.dx * at, e[1] + rises * at, e[2] + line.dz * at];
            if rows % SUN_ROWS == 0 {
                sun = self.sun_on(style, None, false, p, n);
            }
            rows += 1;
            self.stone_at(style, rock, met.face, met.edge, n, p, at, sun)
        }, curtain);
    }

    /// One place on a rock, whose skin looks along `n` there, in its light and without the haze. `face` and `edge` as in [`Met`].
    #[allow(clippy::too_many_arguments)]
    pub(super) fn stone_at(&self, style: &Style, rock: &Boulder, face: usize, edge: f32, n: [f32; 3], p: [f32; 3], at: f32, sun: f32) -> C {
        let one = |k: i32| dice01(rock.key, k, 9);
        let base = times(mix(mix([176.0, 171.0, 161.0], [186.0, 168.0, 142.0], one(1)), [160.0, 160.0, 158.0], one(2) * 0.7), 0.96 + 0.18 * one(3));
        let shift = one(4) * 47.0;
        let land = self.game.land.height(rock.middle[0], rock.middle[2]);
        let px = at / self.focal * 1.4;
        if self.game.config.detailed {
            let (c, n, sky) = fine_walls::fine_stone(rock, edge, face, n, p, px, p[1] - land);
            let light = outdoors(style, n, sun);
            return [0, 1, 2].map(|k| c[k] * light[k] * sky);
        }
        let (u, v) = if n[1] > 0.7 { (p[0] + shift, p[2]) } else if n[0].abs() > n[2].abs() { (p[2] + shift, p[1] + 0.3 * p[0]) } else { (p[0] + shift + 3.0, p[1] + 0.3 * p[2]) };
        let (broad, fine, grit) = (two(u, v, px, 2.9, 7.1), cloud(u / 0.83, v / 0.83, px / 0.83), 0.5 + 1.6 * grain_of_stone(u + 7.0, v, px));
        // Small steps in the stone, and what is rough on it: the light falls on both.
        let bed = (v + 0.25 * u + 0.5 * (broad - 0.5) + 0.2 * (fine - 0.5)) / 0.31;
        let (layer, part) = (floor(bed), bed - floor(bed) as f32);
        let steps = seen(0.31, px) * (1.0 - n[1].abs()).max(0.0) * rise(0.4, 0.6, broad);
        let rough = |a: f32, b: f32| (grain_of_stone(u + a, v + b, px) - grain_of_stone(u, v, px)) * 4.2 * seen(0.1, px);
        let (lean, aside) = ((dice01(rock.key, layer, floor(u / 0.9 + 0.7 * dice01(rock.key, layer, 3))) - 0.5) * 0.4 * steps + rough(0.0, 0.035), rough(0.035, 0.0));
        let n = { let n = [n[0] - aside * n[2].abs(), n[1] - lean * (1.0 - n[1].abs()), n[2] - aside * n[0].abs() - lean * n[1].abs()]; let long = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(); n.map(|v| v / long) };
        // Every face weathers in a tone of its own, and its edge is pale where it was knocked.
        let tone = 0.9 + 0.2 * dice01(rock.key, face as i32, 21);
        let half = rock.half[0];
        let pale = (1.0 - edge * half / 0.05).clamp(0.0, 1.0) * seen(0.05, px) * rise(0.35, 0.65, fine);
        let mut c = times(base, tone * (0.92 + 0.16 * broad) * (0.88 + 0.24 * fine) * (0.82 + 0.36 * grit) * (1.0 + 0.16 * pale) * (1.0 - 0.16 * band(part, 0.0, 0.1, px / 0.31) * steps));
        // Cracks go straight through it, wide here and closed there: dark, with a light lip above.
        for (k, (way, off)) in rock.cracks.iter().enumerate() {
            let q: [f32; 3] = std::array::from_fn(|k| p[k] - rock.middle[k]);
            let lies = way[0] * q[0] + way[1] * q[1] + way[2] * q[2] - off * half + 0.16 * (fine - 0.5) + 0.05 * (grit - 0.5);
            let wide = 0.045 * rise(0.4, 0.62, cloud(u / 2.3 + 0.31 * k as f32, v / 2.3, px / 2.3));
            if wide > 0.0 && lies.abs() < 0.12 + px {
                c = times(c, (1.0 - 0.62 * band(lies, -wide / 2.0, wide / 2.0, px)) * (1.0 + 0.14 * band(lies, wide / 2.0, wide / 2.0 + 0.03, px)));
            }
        }
        // Lichen in pale and in yellow specks, moss on what looks up.
        let grows = two(u + 5.0, v, px, 1.9, 4.3) * 0.7 + 0.3 * (0.5 + 1.8 * grain_of_stone(u, v + 5.0, px));
        c = mix(c, [198.0, 197.0, 184.0], rise(0.62, 0.7, grows) * 0.5);
        c = mix(c, [176.0, 158.0, 106.0], rise(0.68, 0.76, two(u, v + 9.0, px, 0.7, 2.9)) * 0.4);
        c = mix(c, [104.0, 112.0, 70.0], rise(0.55, 0.75, broad * 0.5 + fine * 0.5) * rise(0.45, 0.8, n[1]) * 0.55);
        let g = p[1] - land;
        c = mix(c, DIRT, 0.5 * (1.0 - g / 0.35).clamp(0.0, 1.0));
        let sky = 1.0 - 0.35 * (1.0 - g / 0.5).clamp(0.0, 1.0).powi(2);
        let light = outdoors(style, n, sun);
        [0, 1, 2].map(|k| c[k] * light[k] * sky)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn island(seed: u64, close: bool) -> Battle {
        Battle::new(seed, BattleConfig { bots: 1, green: true, close, ..BattleConfig::default() })
    }

    #[test]
    fn what_stands_on_the_island_stays_and_only_roofs_and_the_ring_between_storeys_come_to_it() {
        let (plain, close) = (island(5, false), island(5, true));
        let same = |a: &Block, b: &Block| (a.lo, a.hi, a.y, a.solid) == (b.lo, b.hi, b.y, b.solid);
        // In a house without windows the sill is as high as the lintel, and what was a pane is a part of the wall.
        let walled_up = |a: &Block, b: &Block| (a.lo, a.hi, a.y[0], b.solid) == (b.lo, b.hi, b.y[0], Solid::Wall) && (a.solid == Solid::Wall && (b.y[1] - a.y[1] - 1.2).abs() < 1e-3 || a.solid == Solid::Glass);
        // Beside a single leaf the wall goes on for half a metre more.
        let narrower = |a: &Block, b: &Block| a.solid == Solid::Wall && b.solid == Solid::Wall && a.y == b.y && (0..2).all(|k| (0.0..0.53).contains(&(a.lo[k] - b.lo[k])) && (0.0..0.53).contains(&(b.hi[k] - a.hi[k])));
        assert!(plain.homes.is_none() && plain.blocks.iter().zip(close.blocks.iter()).all(|(a, b)| same(a, b) || walled_up(a, b) || narrower(a, b) || a.solid == Solid::Leaves && b.solid == Solid::Leaves && a.y == b.y));
        assert!(plain.loot.iter().zip(&close.loot).all(|(a, b)| (a.x, a.y, a.z, a.kind) == (b.x, b.y, b.z, b.kind)));
        assert_eq!((plain.loot.len(), plain.fighters[1].x), (close.loot.len(), close.fighters[1].x));
        let (a, b) = (plain.green.as_ref().unwrap(), close.green.as_ref().unwrap());
        assert!(a.plants.len() == b.plants.len() && a.plants.iter().zip(&b.plants).all(|(a, b)| (a.x, a.z, a.r) == (b.x, b.z, b.r)));
        let homes = close.homes.as_ref().unwrap();
        for (i, b) in close.blocks.iter().enumerate().skip(plain.blocks.len()) {
            if b.solid == Solid::Door {
                continue;
            }
            if b.solid == Solid::Glass {
                assert!(close.houses.iter().flat_map(|h| &h.openings).any(|o| o.pane == Some(i as u32)));
                continue;
            }
            assert_eq!(b.solid, if homes.is_slab(i as u32) { Solid::Slope } else { Solid::Wall });
            // Nothing of it stands in anybody's way, and no house grows on the map.
            // But for the posts that fill the corners of the walls, a hand wide.
            let post = b.hi[0] - b.lo[0] < 0.11 && b.hi[1] - b.lo[1] < 0.11;
            assert!(close.houses.iter().any(|h| (post || b.y[0] >= h.floor + HIGH - 0.01) && (0..2).all(|k| b.lo[k] >= h.lo[k] - 0.31 && b.hi[k] <= h.hi[k] + 0.31)));
        }
    }

    #[test]
    fn a_pitched_roof_is_drawn_where_it_stops_a_round() {
        let game = island(3, true);
        let homes = game.homes.as_ref().unwrap();
        let (mut asked, mut pitched) = (0, 0);
        for d in homes.designs.iter() {
            if d.planes.is_empty() {
                assert_eq!(d.top, d.eaves);
                continue;
            }
            pitched += 1;
            for k in 0..60 {
                let p = [0, 1].map(|a| d.lo[a] + (d.hi[a] - d.lo[a]) * dice01(k, a as i32, 4));
                let drawn = d.planes.iter().filter(|q| q.slope).map(|q| (q.c - q.n[0] * p[0] - q.n[2] * p[1]) / q.n[1]).fold(f32::INFINITY, f32::min);
                let from = d.top + 5.0;
                let slabs = d.slabs().iter().filter(|b| p[0] > b.lo[0] && p[0] < b.hi[0] && p[1] > b.lo[1] && p[1] < b.hi[1]).map(|b| b.y[1]).fold(d.eaves, f32::max);
                assert!((slabs - drawn).abs() < LAYER, "{slabs} against {drawn}");
                let meets = from - game.first_solid([p[0], from, p[1]], [0.0, -1.0, 0.0], 60.0);
                // A crown may hang over it.
                asked += u32::from((meets - slabs).abs() < 0.01);
            }
        }
        assert!(pitched * 2 > homes.designs.len() && asked * 10 > pitched as u32 * 60 * 9, "{asked} of {pitched} roofs");
    }

    #[test]
    fn frames_stand_about_the_real_doors_and_windows() {
        let game = island(4, true);
        for d in &game.homes.as_ref().unwrap().designs {
            let walls: Vec<&Block> = game.blocks.iter().filter(|b| b.solid == Solid::Wall && b.lo[0] > d.lo[0] - 0.2 && b.hi[0] < d.hi[0] + 0.2 && b.lo[1] > d.lo[1] - 0.2 && b.hi[1] < d.hi[1] + 0.2).collect();
            for storey in 0..if d.eaves - d.floor > STOREY + 0.1 { 2 } else { 1 } {
                for side in 0..4 {
                    let base = d.floor + storey as f32 * STOREY;
                    // From the middle of the room outwards at a height: through the opening, and against the wall beside it.
                    let at = |s: f32, v: f32| {
                        let k = side % 2;
                        let to = if side < 2 { d.hi[1 - k] } else { d.lo[1 - k] };
                        let out = if side < 2 { 1.0 } else { -1.0 };
                        let (o, w) = if k == 0 { ([d.lo[0] + s, base + v, to - out * 0.5], [0.0, 0.0, out]) } else { ([to - out * 0.5, base + v, d.lo[1] + s], [out, 0.0, 0.0]) };
                        walls.iter().filter_map(|b| super::super::world::ray_box(o, w, b)).fold(0.7, f32::min)
                    };
                    let Some(g) = d.gaps[storey][side] else {
                        let long = d.hi[side % 2] - d.lo[side % 2];
                        assert!(d.blind && (0.15..long - 0.1).step(0.3).all(|s| [0.4, 1.3, 1.9, 2.4].iter().all(|v| at(s, *v) < 0.7)), "a hole in the wall of {d:?}");
                        continue;
                    };
                    assert!((g.a + 0.05..g.b).step(0.2).all(|s| at(s, 2.1) >= 0.7), "{g:?}");
                    assert!(at(g.a - 0.05, 2.1) < 0.7 && at(g.b + 0.05, 2.1) < 0.7 && at((g.a + g.b) / 2.0, 2.3) < 0.7);
                    assert_eq!(g.door, storey == 0 && at((g.a + g.b) / 2.0, 0.6) >= 0.7);
                }
            }
        }
    }

    trait Steps {
        fn step(self, by: f32) -> Box<dyn Iterator<Item = f32>>;
    }

    impl Steps for std::ops::Range<f32> {
        fn step(self, by: f32) -> Box<dyn Iterator<Item = f32>> {
            Box::new((0..).map(move |k| self.start + k as f32 * by).take_while(move |v| *v < self.end))
        }
    }

    #[test]
    fn a_far_wall_has_the_colour_of_a_near_one_and_does_not_sparkle() {
        let game = island(6, true);
        for d in game.homes.as_ref().unwrap().designs.iter().take(60) {
            let look = |px: f32, k: usize| { let (s, up) = ((k % 60) as f32 * 0.117, 0.6 + (k / 60) as f32 * 0.041); d.bare(0, &Spot { s, up, v: up, g: 5.0, ps: px, pv: px, lean: [0.0; 2], sun: None, deep: 0.0, fine: false, slow: None }) };
            let mean = |px: f32| { let all: Vec<f32> = (0..3600).map(|k| look(px, k)).map(|c| (c[0] + c[1] + c[2]) / 3.0).collect(); let m = all.iter().sum::<f32>() / 3600.0; (m, (all.iter().map(|v| (v - m).powi(2)).sum::<f32>() / 3600.0).sqrt()) };
            let ((near, rough), (far, smooth)) = (mean(0.01), mean(1.0));
            assert!((near / far - 1.0).abs() < 0.12, "{:?}: {near} near, {far} far", d.made);
            assert!(smooth < rough * 0.7 && smooth < far * 0.08, "{:?}: {rough} near, {smooth} of {far} far", d.made);
        }
    }

    #[test]
    fn every_window_is_glazed_and_a_quarter_to_a_third_of_the_houses_have_none() {
        // A crown may hang before one of them.
        let (mut clear, mut all) = (0, 0);
        for seed in 0..4 {
            let game = island(seed, true);
            let designs = &game.homes.as_ref().unwrap().designs;
            let blind = designs.iter().filter(|d| d.blind).count() as f32 / designs.len() as f32;
            assert!((0.2..0.36).contains(&blind), "{blind} of the houses of island {seed} have no window");
            for (h, d) in game.houses.iter().zip(designs) {
                assert!(!d.blind || h.storeys == 1 && d.made != Made::Plaster);
                assert_eq!(h.openings.iter().filter(|o| o.window).count(), if d.blind { 0 } else { h.storeys as usize * 4 - 2 });
                assert_eq!(h.openings.iter().filter(|o| !o.window).count(), 2);
                for o in h.openings.iter().filter(|o| o.window) {
                    let b = &game.blocks[o.pane.expect("a pane in every window") as usize];
                    assert!(b.solid == Solid::Glass && (b.y[0] - o.at[1] + 0.6).abs() < 1e-3 && (0..2).all(|k| ((b.lo[k] + b.hi[k]) / 2.0 - o.at[k * 2]).abs() < 1e-3), "{b:?} for {o:?}");
                    // It lets a look through and no feet.
                    let step = |by: f32| [o.at[0] + o.out.sin() * by, o.at[1], o.at[2] + o.out.cos() * by];
                    (clear, all) = (clear + u32::from(!game.blocked(step(-0.09), step(0.09))), all + 1);
                    assert!(!game.is_free_at(o.at[0], o.at[2], o.at[1] - 0.6), "feet pass {o:?}");
                }
            }
        }
        assert!(clear * 100 > all * 95, "{clear} of {all} panes let a look through");
        // By every other rule the windows are as they were: most without glass.
        let plain = island(1, false);
        let windows = || plain.houses.iter().flat_map(|h| &h.openings).filter(|o| o.window);
        assert!(windows().filter(|o| o.pane.is_none()).count() * 2 > windows().count());
    }

    #[test]
    fn a_pane_that_breaks_throws_shards_and_leaves_splinters_in_its_frame() {
        let mut game = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::official_close() });
        // Somebody a few metres before a window, looking at it.
        let place = |game: &Battle, o: &super::super::rooms::Opening| { let (x, z) = (o.at[0] + o.out.sin() * 4.0, o.at[2] + o.out.cos() * 4.0); (game.free(x, z) && !game.blocked([x, o.at[1], z], [o.at[0] + o.out.sin() * 0.2, o.at[1], o.at[2] + o.out.cos() * 0.2])).then_some((x, z)) };
        let (o, at) = game.houses.iter().flat_map(|h| &h.openings).filter(|o| o.window && o.storey == 0).find_map(|o| place(&game, o).map(|at| (*o, at))).unwrap();
        game.set_down(at.0, at.1, o.out + std::f32::consts::PI);
        game.third = false;
        let whole = game.clear_frame();
        let eye = game.player().eye();
        game.breaks_panes(eye, [-o.out.sin(), 0.0, -o.out.cos()], 5.0, 0);
        assert!(game.broken.contains(&o.pane.unwrap()) && game.truth().panes_broken == 1);
        let mut looks = vec![whole];
        for steps in [6, 60, 60] {
            looks.push(game.clear_frame());
            game.act(&[super::super::StepInput::wait(steps)]).unwrap();
        }
        looks.push(game.clear_frame());
        // The part of the picture below the horizon and the frame of the window: they fall for a while and lie then.
        let apart = |a: usize, b: usize| looks[a].rgb.chunks(3).zip(looks[b].rgb.chunks(3)).skip(1024 * 290).filter(|(p, q)| p.iter().zip(q.iter()).any(|(a, b)| a.abs_diff(*b) > 12)).count();
        assert!(apart(0, 1) > 300 && apart(1, 2) > 300, "{} {}", apart(0, 1), apart(1, 2));
        assert!(apart(3, 4) < apart(1, 2) / 8, "{} still move", apart(3, 4));
        assert!(apart(0, 4) > 100, "nothing is left of it");
    }

    #[test]
    fn a_rock_is_drawn_inside_of_its_box_and_fills_most_of_it() {
        let game = island(2, true);
        let rocks: Vec<&Block> = game.blocks.iter().filter(|b| b.solid == Solid::Rock).take(200).collect();
        assert!(rocks.len() > 50);
        let mut parts = Vec::new();
        for b in rocks {
            let rock = Boulder::of(b, 2);
            let (r, mid) = ((b.hi[0] - b.lo[0]) / 2.0, rock.middle);
            let (mut both, mut boxed) = (0, 0);
            for turn in [0.3f32, 1.9, 4.0] {
                for k in 0..900 {
                    let (aside, up) = (((k % 30) as f32 / 14.5 - 1.0) * r * 1.5, b.y[0] + 1.0 + (b.y[1] - b.y[0] - 1.0) * ((k / 30) as f32 + 0.5) / 30.0);
                    let d = [turn.sin(), 0.0, turn.cos()];
                    let o = [mid[0] - d[0] * 20.0 + d[2] * aside, up, mid[2] - d[2] * 20.0 - d[0] * aside];
                    let by_box = super::super::world::ray_box(o, d, b);
                    boxed += u32::from(by_box.is_some());
                    if let Some(Met { t, n, .. }) = rock.meets(o, d) {
                        assert!(by_box.is_some_and(|near| t >= near - 1e-2), "out of its box");
                        assert!((n.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-3);
                        both += 1;
                    }
                }
            }
            // Seen over its corners a box is broader than any stone.
            parts.push(both as f32 / boxed as f32);
        }
        let (least, mean) = (parts.iter().copied().fold(1.0, f32::min), parts.iter().sum::<f32>() / parts.len() as f32);
        println!("rocks fill {mean:.3} of their boxes, the slimmest {least:.3}");
        // The rest of the box stops nobody's look any more: rays meet the stone itself.
        assert!(least > 0.45 && mean > 0.65, "{least} at least, {mean} in the middle");
    }

    #[test]
    fn a_look_past_a_rock_is_stopped_where_the_rock_is_drawn() {
        let game = island(2, true);
        let rocks: Vec<(u32, &Block)> = game.blocks.iter().enumerate().filter(|(_, b)| b.solid == Solid::Rock).map(|(i, b)| (i as u32, b)).collect();
        let homes = game.homes.as_ref().unwrap();
        let (mut met, mut past) = (0, 0);
        for k in 0..1000i32 {
            let (i, b) = rocks[k as usize * 7 % rocks.len()];
            let round = dice01(5, k, 1) * 6.28;
            let o = [(b.lo[0] + b.hi[0]) / 2.0 + round.sin() * 4.0, b.y[1] + 0.5 * dice01(5, k, 2), (b.lo[1] + b.hi[1]) / 2.0 + round.cos() * 4.0];
            let to: [f32; 3] = [b.lo[0] + (b.hi[0] - b.lo[0]) * dice01(5, k, 3), b.y[1] - 0.8 * dice01(5, k, 4), b.lo[1] + (b.hi[1] - b.lo[1]) * dice01(5, k, 5)];
            let d: [f32; 3] = std::array::from_fn(|a| to[a] - o[a]);
            let long = d.iter().map(|v| v * v).sum::<f32>().sqrt();
            let d = d.map(|v| v / long);
            let first = game.first_solid(o, d, 9.0);
            match homes.meets_a_rock(i, o, d) {
                // Something else may stand before it, but never the empty part of its box.
                Some(t) => { met += 1; assert!(first <= t + 1e-3, "{first} for {t}"); }
                None => {
                    past += 1;
                    let other = game.blocks.iter().enumerate().filter(|(j, q)| *j as u32 != i && !matches!(q.solid, Solid::Glass | Solid::Door) && super::super::world::ray_box(o, d, q).is_some_and(|t| t < 9.0)).count();
                    assert!(first >= 9.0 || other > 0, "stopped by the air beside a rock at {first}");
                }
            }
        }
        assert!(met > 400 && past > 60, "{met} met, {past} went past");
    }

    #[test]
    fn no_wall_repeats_itself_and_no_two_houses_are_stained_alike() {
        let game = island(6, true);
        let plastered: Vec<&Design> = game.homes.as_ref().unwrap().designs.iter().filter(|d| d.made == Made::Plaster).collect();
        let look = |d: &Design, s: f32, up: f32| { let c = d.bare(0, &Spot { s, up, v: up, g: 5.0, ps: 0.05, pv: 0.05, lean: [0.0; 2], sun: None, deep: 0.0, fine: false, slow: None }); (c[0] + c[1] + c[2]) / (d.wall[0] + d.wall[1] + d.wall[2]) };
        // How alike two walls are: 1 the same, 0 nothing to do with each other.
        let alike = |a: &dyn Fn(f32, f32) -> f32, b: &dyn Fn(f32, f32) -> f32| {
            let pairs: Vec<(f32, f32)> = (0..900).map(|k| ((k % 30) as f32 * 0.21, 0.3 + (k / 30) as f32 * 0.09)).map(|(s, up)| (a(s, up), b(s, up))).collect();
            let n = pairs.len() as f32;
            let (ma, mb) = (pairs.iter().map(|p| p.0).sum::<f32>() / n, pairs.iter().map(|p| p.1).sum::<f32>() / n);
            let (mut ab, mut aa, mut bb) = (0.0, 0.0, 0.0);
            for (p, q) in pairs { let (p, q) = (p - ma, q - mb); (ab, aa, bb) = (ab + p * q, aa + p * p, bb + q * q); }
            ab / (aa * bb).sqrt()
        };
        for d in plastered.iter().take(20) {
            for period in [1.3f32, 4.3, 6.1, 11.7, 13.7] {
                let one = alike(&|s, up| look(d, s, up), &|s, up| look(d, s + period, up));
                assert!(one < 0.93, "the wall comes back after {period} m: {one}");
            }
        }
        let mean = plastered.windows(2).map(|w| alike(&|s, up| look(w[0], s, up), &|s, up| look(w[1], s, up)).abs()).sum::<f32>() / (plastered.len() - 1) as f32;
        assert!(mean < 0.35, "two houses are {mean} alike");
        let bare = plastered.iter().filter(|d| d.bricks).count();
        assert!((plastered.len() / 4..plastered.len() * 3 / 4).contains(&bare));
    }

    #[test]
    fn what_stands_out_of_a_wall_shows_its_side_and_throws_a_shadow() {
        let spot = |s: f32, lean: f32, sun: Option<[f32; 2]>| Spot { s, up: 1.0, v: 1.0, g: 1.0, ps: 0.01, pv: 0.01, lean: [lean, 0.0], sun, deep: 1.0, fine: false, slow: None };
        let field = [1.0, 2.0, 0.5, 1.5];
        // Straight on there is only its front.
        let it = spot(1.5, 0.0, None).stands(field, 0.3);
        assert!(it.front > 0.999 && it.side == 0.0 && (it.s - 1.5).abs() < 1e-6);
        assert_eq!(spot(0.9, 0.0, None).stands(field, 0.3).front, 0.0);
        // A look that goes along the wall slides over 0.3 m of it: it meets the front beside where the thing is fixed, and behind that its side.
        let before = spot(2.2, 1.0, None).stands(field, 0.3);
        assert!(before.front > 0.999 && (before.s - 1.9).abs() < 1e-5);
        let side = spot(1.1, 1.0, None).stands(field, 0.3);
        assert!(side.front == 0.0 && side.side > 0.999 && side.face == LEFT);
        assert_eq!(spot(2.4, 1.0, None).stands(field, 0.3).side, 0.0);
        // The sun from the right throws the shadow to the left.
        let sun = Some([1.0, 0.2]);
        assert!(spot(0.85, 0.0, sun).stands(field, 0.3).shade > 0.9 && spot(2.1, 0.0, sun).stands(field, 0.3).shade == 0.0 && spot(0.6, 0.0, sun).stands(field, 0.3).shade == 0.0);
    }

    #[test]
    fn a_house_has_no_gap_at_its_corners_and_is_lighter_by_its_windows() {
        let game = island(4, true);
        for (d, h) in game.homes.as_ref().unwrap().designs.iter().zip(game.houses.iter()) {
            for k in 0..4 {
                let sign = [if k & 1 == 0 { -1.0f32 } else { 1.0 }, if k & 2 == 0 { -1.0 } else { 1.0 }];
                let at = [0, 1].map(|a| if sign[a] < 0.0 { d.lo[a] - 0.05 } else { d.hi[a] + 0.05 });
                for up in (0..h.storeys).flat_map(|s| [0.5, 1.6, 2.9].map(|v| s as f32 * STOREY + v)) {
                    assert!(game.blocks.iter().any(|b| b.solid == Solid::Wall && (0..2).all(|a| at[a] > b.lo[a] && at[a] < b.hi[a]) && b.y[0] < h.floor + up && b.y[1] > h.floor + up), "corner {k} at {up}");
                }
            }
            let (at, _, out) = d.lights[0][0];
            let step = |by: f32| [at[0] - out[0] * by, at[1], at[2] - out[2] * by];
            assert!(d.daylight(0, step(0.8), out, [[false; 2]; 4]) > d.daylight(0, step(4.0), out, [[false; 2]; 4]));
        }
    }

    #[test]
    fn houses_differ_and_the_same_seed_draws_the_same_picture() {
        let game = island(9, true);
        let all = &game.homes.as_ref().unwrap().designs;
        for made in [Made::Plaster, Made::Blocks, Made::Metal, Made::Timber(true), Made::Timber(false)] {
            assert!(all.iter().any(|d| d.made == made), "{made:?}");
        }
        for cover in [Cover::Tiles, Cover::Sheets, Cover::Slab] {
            assert!(all.iter().any(|d| d.cover == cover), "{cover:?}");
        }
        assert_eq!(island(9, true).clear_frame().rgb, game.clear_frame().rgb);
        // The sun falls in only where there is an opening towards it.
        let d = all.iter().find(|d| !d.blind && !d.gaps[0][0].unwrap().door).unwrap();
        let below = [(d.lo[0] + d.hi[0]) / 2.0, d.floor + 1.0, (d.lo[1] + d.hi[1]) / 2.0];
        assert!(!d.let_in(below, [0.0, 1.0, 0.0], [[false; 2]; 4]));
        let g = d.gaps[0][0].unwrap();
        let sill = [d.lo[0] + (g.a + g.b) / 2.0, d.floor + 1.0, d.hi[1] - 1.0];
        assert!(d.let_in(sill, [0.0, 0.6, 0.8], [[false; 2]; 4]) && !d.let_in(sill, [0.0, 0.97, 0.24], [[false; 2]; 4]));
    }
}
