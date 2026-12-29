//! Houses and rocks as they are drawn with `close`: every house has one design from its place and the seed, and every rock a shape of its own.
//! What stands where comes from rooms.rs and world.rs and stays. Only one thing is added to it: a pitched roof is made of low slabs too, so
//! that it also stops looks and rounds where it is seen. All paint, sizes and shapes are ours.

use std::sync::OnceLock;

use sandbox_world::rng::{hash2, value_noise, Rng};

use super::look::Style;
use super::rooms::{House, HIGH, STOREY};
use super::view::{Line, View, H};
use super::world::{Block, Solid, CELL};

type C = [f32; 3];

/// How thick a slab of a pitched roof is: what is drawn as one slope is that much finer than what blocks.
const LAYER: f32 = 0.25;
/// Half a wall, and how far a roof stands out over the middle of it.
const HALF_WALL: f32 = 0.1;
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
fn cloud(u: f32, v: f32, px: f32) -> f32 {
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
struct Plane {
    n: [f32; 3],
    c: f32,
    slope: bool,
}

/// Everything about how one house looks.
#[derive(Clone, Debug)]
struct Design {
    seed: u64,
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
    planes: Vec<Plane>,
    /// The top of the walls, and of the roof.
    eaves: f32,
    top: f32,
    rooms: [C; 2],
    below: Option<C>,
    ceiling: C,
    boards_above: bool,
    floors: [Floor; 2],
    floor_paint: C,
    pipe: bool,
    cable: bool,
    /// By storey and side: 0 to z, 1 to x, 2 and 3 the other way.
    gaps: [[Option<Gap>; 4]; 2],
}

const PAINTS: [C; 9] = [
    [214.0, 209.0, 196.0], [196.0, 158.0, 96.0], [122.0, 168.0, 162.0], [198.0, 148.0, 134.0], [164.0, 161.0, 153.0], [146.0, 168.0, 182.0], [206.0, 188.0, 150.0], [156.0, 170.0, 138.0], [188.0, 124.0, 92.0],
];

/// Seen from inside or outside, a side of a house and what is above its floor.
struct Spot {
    /// Along the wall, above the floor of the ground storey, above the floor of this one, and above the earth outside.
    s: f32,
    up: f32,
    v: f32,
    g: f32,
    /// How much of the wall a point covers, along and up.
    ps: f32,
    pv: f32,
}

impl Design {
    fn of(home: &House, seed: u64) -> Self {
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
            Made::Timber(_) => { let old = [138.0, 118.0, 96.0]; let c = if dice.next_f32() < 0.5 { mix(old, paint, 0.75) } else { old }; tint(&mut dice, c, 0.2) }
            Made::Metal => { let c = [[150.0, 156.0, 158.0], [122.0, 146.0, 158.0], [128.0, 144.0, 122.0], [164.0, 118.0, 94.0]][dice.below(4) as usize]; tint(&mut dice, c, 0.12) }
        };
        let trims = [[218.0, 214.0, 202.0], [116.0, 92.0, 68.0], [84.0, 104.0, 112.0], [150.0, 144.0, 132.0], [88.0, 108.0, 84.0]];
        let trim = trims[dice.below(5) as usize];
        let trim = tint(&mut dice, trim, 0.1);
        let doors = [[104.0, 74.0, 50.0], [70.0, 96.0, 108.0], [82.0, 104.0, 78.0], [138.0, 128.0, 112.0], [120.0, 58.0, 46.0]];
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
        let mut gaps = [[None; 4]; 2];
        // Which side an opening is on, from the way out through it.
        let side = |out: f32| ((out / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
        let doors: Vec<usize> = home.openings.iter().filter(|o| !o.window).map(|o| side(o.out)).collect();
        for o in &home.openings {
            let k = side(o.out);
            let half = if doors.contains(&k) { 1.1 } else { 0.9 };
            let s = if k % 2 == 0 { o.at[0] - home.lo[0] } else { o.at[2] - home.lo[1] };
            gaps[(o.storey as usize).min(1)][k] = Some(Gap { a: s - half, b: s + half, low: if o.window { 1.0 } else { 0.0 }, high: 2.2, door: !o.window });
        }
        Design {
            seed: place,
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
            rooms,
            below,
            ceiling: if rough { [138.0, 114.0, 86.0] } else { [196.0, 192.0, 182.0] },
            boards_above: rough || dice.next_f32() < 0.4,
            floors,
            floor_paint: { let c = [[176.0, 150.0, 122.0], [150.0, 158.0, 156.0], [170.0, 112.0, 86.0], [190.0, 184.0, 170.0]][dice.below(4) as usize]; tint(&mut dice, c, 0.1) },
            pipe: made != Made::Metal && dice.next_f32() < 0.6,
            cable: dice.next_f32() < 0.6,
            gaps,
        }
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

    fn storey(&self, y: f32) -> usize {
        usize::from(y - self.floor > HIGH + 0.1)
    }

    /// Whether the sun falls through a door or a window onto a place inside.
    fn let_in(&self, p: [f32; 3], sun: [f32; 3]) -> bool {
        let storey = self.storey(p[1]);
        let base = self.floor + storey as f32 * STOREY;
        let way = |k: usize| { let (o, d) = (p[k * 2], sun[k * 2]); if d.abs() < 1e-4 { f32::INFINITY } else { (if d > 0.0 { self.hi[k] } else { self.lo[k] } - o) / d } };
        let (tx, tz) = (way(0), way(1));
        let (t, side) = if tx < tz { (tx, if sun[0] > 0.0 { 1 } else { 3 }) } else { (tz, if sun[2] > 0.0 { 0 } else { 2 }) };
        let (v, s) = (p[1] + sun[1] * t - base, if side % 2 == 0 { p[0] + sun[0] * t - self.lo[0] } else { p[2] + sun[2] * t - self.lo[1] });
        self.gaps[storey][side].is_some_and(|g| s > g.a && s < g.b && v > g.low && v < g.high)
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
    /// Which houses stand on a square of the grid.
    near: Vec<Vec<u32>>,
    cells: usize,
}

impl Homes {
    /// Lays the slabs of pitched roofs behind all other blocks, so that those keep their numbers, and before them what closes the wall at the
    /// height of the upper floor: over the stairs one saw, and shot, through a slit from side to side of a house.
    pub fn build(seed: u64, houses: &[House], blocks: &mut Vec<Block>, cells: usize) -> Self {
        let designs: Vec<Design> = houses.iter().map(|h| Design::of(h, seed)).collect();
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
        let first_rim = blocks.len() as u32;
        let mut rims = Vec::new();
        for (i, h) in houses.iter().enumerate().filter(|(_, h)| h.storeys > 1) {
            let y = [h.floor + HIGH, h.floor + STOREY];
            for (k, at) in [(0, h.lo[0]), (0, h.hi[0]), (1, h.lo[1]), (1, h.hi[1])] {
                let mut b = Block { lo: h.lo, hi: h.hi, y, solid: Solid::Wall };
                (b.lo[k], b.hi[k]) = (at - HALF_WALL, at + HALF_WALL);
                blocks.push(b);
                rims.push(i as u32);
            }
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
        Homes { designs, of, first_rim, rims, first_slab, near, cells }
    }

    /// Slabs are not drawn themselves: the roof on them is.
    pub fn is_slab(&self, i: u32) -> bool {
        i >= self.first_slab
    }

    fn design(&self, i: u32) -> Option<&Design> {
        self.of.get(i as usize).or_else(|| self.rims.get(i.checked_sub(self.first_rim)? as usize)).map(|h| &self.designs[*h as usize])
    }

    fn over(&self, x: f32, z: f32) -> Option<&Design> {
        let (a, b) = ((x.max(0.0) / CELL) as usize, (z.max(0.0) / CELL) as usize);
        if a >= self.cells || b >= self.cells {
            return None;
        }
        self.near[b * self.cells + a].iter().map(|h| &self.designs[*h as usize]).find(|d| x > d.lo[0] - HALF_WALL && x < d.hi[0] + HALF_WALL && z > d.lo[1] - HALF_WALL && z < d.hi[1] + HALF_WALL)
    }
}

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

impl Design {
    /// The wall as it is made, without what hangs on it.
    fn bare(&self, side: usize, at: &Spot) -> C {
        let p = at.ps.max(at.pv);
        let far = (at.s + side as f32 * 17.3, at.up);
        let broad = cloud(far.0 / 7.0, far.1 / 7.0 + 0.3, p / 7.0);
        let fine = cloud(far.0 / 1.3, far.1 / 1.3, p / 1.3);
        match self.made {
            Made::Plaster => {
                let c = times(self.wall, (0.88 + 0.24 * broad) * (0.95 + 0.1 * fine));
                // Where the plaster has come off there are bricks.
                let off = cloud(far.0 / 4.3 + 0.5, far.1 / 4.3, p / 4.3) + 0.14 * (1.0 - at.g / 1.4).max(0.0) + 0.1 * (at.v / HIGH - 0.75).max(0.0);
                let from = 1.0 - 0.27 * self.worn;
                let hole = rise(from, from + 0.025 + p * 0.3, off);
                if hole > 0.0 {
                    let rim = 1.0 - 0.28 * (4.0 * hole * (1.0 - hole));
                    times(mix(c, bricks(self.seed, far.0, far.1, at.ps, at.pv), hole), rim)
                } else {
                    // A paler rim, where it is about to.
                    times(c, 1.0 + 0.1 * rise(from - 0.06, from, off))
                }
            }
            Made::Blocks => times(stones(self.seed, self.wall, far.0, far.1, at.ps, at.pv), (0.84 + 0.32 * broad) * (0.92 + 0.16 * fine)),
            Made::Timber(upright) => {
                let old = [132.0, 116.0, 98.0];
                let c = mix(self.wall, old, rise(0.55, 0.7, fine * 0.5 + broad * 0.5 + 0.12 * self.worn));
                let c = if upright { boards(self.seed, c, far.0, far.1, at.ps, at.pv, 0.19, false) } else { boards(self.seed, c, far.1, far.0, at.pv, at.ps, 0.17, true) };
                times(c, 0.84 + 0.32 * broad)
            }
            Made::Metal => times(sheets(self.seed, self.wall, far.0, far.1, at.ps, at.pv, 0.2 + 0.6 * self.worn), 0.88 + 0.24 * broad),
        }
    }

    /// The outer side of a wall with all that is on it, and how much of the sky reaches it.
    fn outside(&self, side: usize, storey: usize, long: f32, at: &Spot, worn: f32) -> (C, f32) {
        let mut c = self.bare(side, at);
        let (ps, pv) = (at.ps, at.pv);
        let two = self.eaves - self.floor > STOREY + 0.1;
        let to_eaves = self.eaves - 0.25 - self.floor - at.up;
        let wave = |v: f32, by: f32| (v * by + side as f32 * 2.1).sin();
        // Corner posts, and the foot.
        if self.corners {
            let post = band(at.s, -0.2, 0.32, ps).max(band(at.s, long - 0.32, long + 0.2, ps));
            if post > 0.0 {
                let stuff = if self.made == Made::Blocks { times(CONCRETE, 0.94) } else { self.trim };
                let edge = band(at.s, 0.32, 0.36, ps).max(band(at.s, long - 0.36, long - 0.32, ps));
                c = times(mix(c, times(stuff, 0.9 + 0.2 * cloud(at.s / 2.0, at.up / 3.0, ps.max(pv) / 2.0)), post), 1.0 - 0.3 * edge);
            }
        }
        if self.made == Made::Blocks {
            // A beam of concrete over the openings.
            let beam = band(at.v, 2.34, 2.62, pv);
            c = mix(c, times(CONCRETE, 0.86 + 0.24 * cloud(at.s / 5.0, at.up / 1.0, ps.max(pv))), beam);
            c = times(c, 1.0 - 0.3 * band(at.v, 2.31, 2.34, pv));
        }
        if let (Some(foot), 0) = (self.foot, storey) {
            let high = 0.55;
            c = mix(c, times(foot, 0.84 + 0.3 * cloud(at.s / 2.7, at.up / 2.7, ps.max(pv) / 2.7)), band(at.g, -2.0, high, pv));
            c = times(c, 1.0 + 0.16 * band(at.g, high - 0.03, high, pv) - 0.22 * band(at.g, high - 0.07, high - 0.03, pv));
        }
        if two {
            let ring = band(at.up, HIGH, STOREY, pv);
            c = mix(c, times(mix(self.trim, CONCRETE, 0.6), 0.84 + 0.3 * cloud(at.s / 3.0, at.up / 1.2, ps.max(pv) / 1.2)), ring);
            c = times(c, (1.0 + 0.1 * band(at.up, STOREY - 0.03, STOREY, pv)) * (1.0 - 0.3 * band(at.up, HIGH - 0.05, HIGH, pv)));
        }
        // Rain draws dirt down from the roof and from under every sill.
        let dirty = 0.35 + 0.65 * (0.5 * self.worn + 0.5 * worn);
        let gap = self.gaps[storey][side];
        let under = |g: Gap, below: f32| { let down = g.low + below - at.v; !g.door && down > 0.0 && down < 1.5 && at.s > g.a - 0.3 && at.s < g.b + 0.3 };
        let runs = to_eaves < 1.9 || gap.is_some_and(|g| under(g, 0.0)) || two && storey == 0 && self.gaps[1][side].is_some_and(|g| under(g, STOREY));
        let streak = if !runs { 0.0 } else { cloud(at.s / 1.7 + 0.13 * side as f32, at.up / 19.0, (ps / 1.7).max(pv / 19.0)) };
        let mut stain = rise(0.42, 0.85, streak) * (1.0 - to_eaves / 1.9).clamp(0.0, 1.0);
        for (g, below) in [(gap, 0.0), (if storey == 0 && two { self.gaps[1][side] } else { None }, STOREY)] {
            if let Some(g) = g {
                let down = g.low + below - at.v;
                if under(g, below) {
                    let ends = band(at.s, g.a - 0.22, g.a + 0.12, ps.max(0.1)).max(band(at.s, g.b - 0.12, g.b + 0.22, ps.max(0.1)));
                    stain = stain.max((0.35 + 0.65 * ends) * rise(0.3, 0.7, streak + 0.12 * ends) * (1.0 - down / 1.5).max(0.0));
                }
            }
        }
        c = mix(c, times(mix(c, [70.0, 68.0, 58.0], 0.7), 0.9), stain * 0.62 * dirty);
        let mut sky = 1.0 - 0.34 * (1.0 - to_eaves / 0.7).clamp(0.0, 1.0).powi(2);
        if let Some(g) = gap {
            c = self.around_a_gap(c, side, storey, long, at, g, &mut sky);
        }
        // A pipe from the roof to the ground, a cable from house to house, a box and a vent.
        if self.pipe && side == (self.seed >> 9) as usize % 4 {
            let d = (at.s - 0.5) / 0.05;
            let on = band(at.s, 0.45, 0.55, ps);
            c = times(c, 1.0 - 0.25 * band(at.s, 0.55, 0.62, ps));
            c = mix(c, times([150.0, 148.0, 142.0], 1.02 - 0.3 * d.clamp(-1.0, 1.0)), on);
            c = times(c, 1.0 - 0.3 * on * lines(at.up, 1.5, 0.05, pv));
        }
        if self.cable && side != (self.seed >> 13) as usize % 4 && storey == 0 {
            let hangs = 2.74 + 0.03 * wave(at.s, 2.4);
            let on = band(at.v, hangs, hangs + 0.022, pv);
            c = mix(c, [44.0, 42.0, 40.0], on * 0.9);
            let down = long - 0.75;
            let meter = band(at.s, down - 0.14, down + 0.14, ps) * band(at.v, 1.3, 1.72, pv);
            c = mix(c, [44.0, 42.0, 40.0], band(at.s, down - 0.011, down + 0.011, ps) * band(at.v, 1.7, 2.76, pv) * 0.9);
            c = mix(c, times([168.0, 168.0, 160.0], 1.0 - 0.4 * band(at.v, 1.3, 1.34, pv) - 0.5 * band(at.s, down - 0.06, down + 0.06, ps) * band(at.v, 1.52, 1.64, pv)), meter);
        }
        let kind = dice01(self.seed, side as i32, 40 + storey as i32);
        if kind < 0.3 && self.made != Made::Metal {
            // The cooler of a room, with its fan behind a grid; elsewhere a vent of slats.
            let free = gap.map_or(long * 0.5, |g| if g.a > long - g.b { g.a - 1.3 } else { g.b + 1.3 });
            if (0.9..long - 0.9).contains(&free) && self.shutter.is_none() {
                let (wide, low, high) = if kind < 0.16 { (0.42, 2.0, 2.58) } else { (0.2, 2.2, 2.5) };
                let on = band(at.s, free - wide, free + wide, ps) * band(at.v, low, high, pv);
                c = times(c, 1.0 - 0.35 * band(at.s, free - wide, free + wide + 0.08, ps) * band(at.v, low - 0.09, low, pv));
                if on > 0.0 {
                    let fan = (at.s - free + 0.1).hypot(at.v - (low + high) / 2.0);
                    let body = if wide > 0.3 { times([186.0, 184.0, 174.0], if fan < 0.23 { 0.45 + 0.2 * lines(fan, 0.05, 0.02, pv) } else { 1.0 }) } else { times([150.0, 146.0, 136.0], 1.0 - 0.55 * lines(at.v, 0.06, 0.03, pv)) };
                    c = mix(c, body, on);
                }
            }
        }
        // Splashes of earth and the green of what is always damp.
        if storey == 0 && at.g < 1.5 {
            let damp = cloud(at.s / 3.3, at.up / 1.9 + 0.4, ps.max(pv) / 1.9);
            let foot = (1.0 - at.g / (0.35 + 1.1 * damp)).clamp(0.0, 1.0);
            c = mix(c, mix(DIRT, [88.0, 92.0, 62.0], rise(0.5, 0.7, damp)), foot * 0.75 * dirty);
            sky *= 1.0 - 0.3 * (1.0 - at.g / 0.3).clamp(0.0, 1.0).powi(2);
        }
        (c, sky)
    }

    /// The frame about a door or a window with its sill, the shutters or the open leaf beside it.
    #[allow(clippy::too_many_arguments)]
    fn around_a_gap(&self, mut c: C, side: usize, storey: usize, long: f32, at: &Spot, g: Gap, sky: &mut f32) -> C {
        let (ps, pv) = (at.ps, at.pv);
        let broad = 0.11;
        if at.s < g.a - 1.4 || at.s > g.b + 1.4 || at.v > g.high + 0.3 {
            return c;
        }
        // Dark below and beside it, as it stands out a little.
        let rim = band(at.s, g.a - broad - 0.03, g.b + broad + 0.05, ps) * band(at.v, g.low - 0.17, g.high + broad + 0.02, pv);
        *sky *= 1.0 - 0.3 * rim;
        let c0 = c;
        let frame = band(at.s, g.a - broad, g.b + broad, ps) * band(at.v, if g.door { -1.0 } else { g.low }, g.high + broad, pv);
        let old = cloud(at.s / 0.8, at.up / 1.9, ps.max(pv) / 0.8);
        let edge = band(at.s, g.a - 0.03, g.b + 0.03, ps) * band(at.v, -1.0, g.high + 0.03, pv);
        c = mix(c, times(self.trim, (0.8 + 0.36 * old) * (1.0 - 0.22 * edge)), frame);
        if !g.door {
            let sill = band(at.s, g.a - broad - 0.07, g.b + broad + 0.07, ps) * band(at.v, g.low - 0.1, g.low, pv);
            c = mix(c, times(mix(self.trim, CONCRETE, 0.5), 1.14 - 0.3 * band(at.v, g.low - 0.1, g.low - 0.07, pv)), sill);
        }
        *sky = 1.0 - (1.0 - *sky) * (1.0 - frame);
        if let (Some(paint), false) = (self.shutter, g.door) {
            for (a, b) in [(g.a - broad - 0.86, g.a - broad - 0.02), (g.b + broad + 0.02, g.b + broad + 0.86)] {
                if a > 0.15 && b < long - 0.15 {
                    let on = band(at.s, a, b, ps) * band(at.v, g.low - 0.02, g.high + 0.02, pv);
                    let shade = band(at.s, a, b + 0.05, ps) * band(at.v, g.low - 0.08, g.high, pv);
                    c = times(c, 1.0 - 0.35 * shade * (1.0 - on));
                    if on > 0.0 {
                        let inner = band(at.s, a + 0.08, b - 0.08, ps) * band(at.v, g.low + 0.08, g.high - 0.08, pv) * (1.0 - band(at.v, 1.56, 1.64, pv));
                        let slats = 1.0 - inner * (0.12 + 0.42 * lines(at.v, 0.07, 0.03, pv));
                        c = mix(c, times(mix(paint, [150.0, 138.0, 120.0], rise(0.62, 0.8, old)), slats * (0.85 + 0.3 * old)), on);
                    }
                }
            }
        }
        if g.door && storey == 0 && dice01(self.seed, side as i32, 3) < 0.8 {
            // The leaf stands open, flat on the wall, on the side with more room.
            let (a, b) = if g.a > long - g.b { (g.a - broad - 1.12, g.a - broad - 0.02) } else { (g.b + broad + 0.02, g.b + broad + 1.12) };
            if a > 0.1 && b < long - 0.1 {
                let on = band(at.s, a, b, ps) * band(at.v, 0.03, 2.16, pv);
                c = times(c, 1.0 - 0.42 * band(at.s, a, b + 0.07, ps) * band(at.v, -0.05, 2.12, pv) * (1.0 - on));
                if on > 0.0 {
                    c = mix(c, self.leaf(at.s - a, at.v, b - a, ps, pv, old), on);
                }
            }
        }
        // What was no part of all this keeps its own colour.
        if frame == 0.0 && rim == 0.0 && c == c0 { c0 } else { c }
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
        let (ps, pv, p) = (at.ps, at.pv, at.ps.max(at.pv));
        let far = (at.s + side as f32 * 13.7 + 5.0, at.up);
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
                let c = times(c, (0.91 + 0.18 * broad) * (0.96 + 0.08 * fine));
                // Damp corners and plaster that has come off.
                let off = cloud(far.0 / 3.7 + 0.2, far.1 / 3.7, p / 3.7) + 0.12 * (at.v / HIGH - 0.6).max(0.0);
                let from = 1.04 - 0.24 * self.worn;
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
            let foot = band(at.v, -1.0, 0.13, pv);
            c = mix(c, times(self.trim, 0.82), foot);
            c = times(c, 1.0 - 0.3 * band(at.v, 0.12, 0.14, pv));
            let hung = 1.2 + dice01(self.seed, side as i32, 60 + storey as i32) * (long - 2.4);
            let free = self.gaps[storey][side].is_none_or(|g| hung < g.a - 0.8 || hung > g.b + 0.8);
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
        if let Some(g) = self.gaps[storey][side] {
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
        sky *= (1.0 - 0.3 * corner(at.s.min(long - at.s), 0.9)) * (1.0 - 0.28 * corner(HIGH - at.v, 0.8)) * (1.0 - 0.26 * corner(at.v.max(0.0), 0.6));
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
        let damp = rise(0.7, 0.85, cloud(x / 4.1 + 0.7, z / 4.1, p / 4.1) + 0.05 * self.worn);
        mix(times(self.ceiling, 0.92 + 0.16 * fine), [150.0, 132.0, 100.0], damp * 0.5)
    }

    /// A slope of the roof: `u` along the eaves, `w` down from the ridge.
    fn covered(&self, u: f32, w: f32, pu: f32, pw: f32, to_eaves: f32) -> C {
        let p = pu.max(pw);
        let broad = cloud(u / 6.7, w / 6.7, p / 6.7);
        let c = match self.cover {
            Cover::Tiles => {
                let row = floor(w / 0.34);
                let col = floor(u / 0.23 + 0.5 * (row & 1) as f32);
                let tone = 0.5 + (dice01(self.seed, col, row) - 0.5) * seen(0.23, p);
                let round = ((u / 0.23 + 0.5 * (row & 1) as f32) * std::f32::consts::TAU).cos() * seen(0.23, pu);
                let step = lines(w, 0.34, 0.05, pw);
                let c = times(self.roof, (0.74 + 0.52 * tone) * (1.0 - 0.17 * round) * (1.0 - 0.45 * step));
                let moss = rise(0.72 - 0.2 * self.rust, 0.95 - 0.2 * self.rust, cloud(u / 3.1, w / 3.1, p / 3.1) + 0.12 * step);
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

/// A rock as a body with flat faces, rounded off: planes about a middle, in halves of its box.
struct Boulder {
    middle: [f32; 3],
    half: [f32; 3],
    planes: [([f32; 3], f32); 15],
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
        let planes = std::array::from_fn(|i| {
            let mut n: [f32; 3] = ways[i];
            n.iter_mut().for_each(|v| *v += die(0.2));
            let long = n.iter().map(|v| v * v).sum::<f32>().sqrt();
            // The corners of the box lie farther out than its sides, and are cut off more.
            let c = match i { 0..=4 => 0.97 + die(0.06), 5..=8 => 1.24 + die(0.07), 9..=12 => 1.3 + die(0.12), _ => 1.04 + die(0.08) };
            (n.map(|v| v / long), c)
        });
        Boulder { middle: [(b.lo[0] + b.hi[0]) / 2.0, b.y[1] - half_up, (b.lo[1] + b.hi[1]) / 2.0], half: [(b.hi[0] - b.lo[0]) / 2.0, half_up, (b.hi[1] - b.lo[1]) / 2.0], planes }
    }

    /// Where a look from `o` along `d` meets it, as long as `d` is, and which way its side looks there.
    fn meets(&self, o: [f32; 3], d: [f32; 3]) -> Option<(f32, [f32; 3])> {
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
        let (mut n, mut next, mut other) = (at.map(|v| v / SWELLS), f32::NEG_INFINITY, [0.0f32; 3]);
        let mut side = |way: [f32; 3], c: f32| {
            let (down, room) = (dot(way, d), c - dot(way, o));
            if down.abs() < 1e-9 {
                return room >= 0.0;
            }
            let at = room / down;
            if down > 0.0 {
                out = out.min(at);
            } else if at > t {
                (next, other) = (t, n);
                (t, n) = (at, way);
            } else if at > next {
                (next, other) = (at, way);
            }
            true
        };
        // Never out of its box, whatever the dice say.
        for k in 0..3 {
            let mut way = [0.0; 3];
            way[k] = 1.0;
            if !side(way, 1.0) || k != 1 && !side(way.map(|v: f32| -v), 1.0) {
                return None;
            }
        }
        if !self.planes.iter().all(|(way, c)| side(*way, *c)) || t >= out || t <= 0.0 {
            return None;
        }
        // Edges are worn round: near one the side looks half the way of the next.
        let long = dd.sqrt();
        let blend = 0.5 * (1.0 - (t - next) * long / 0.22).clamp(0.0, 1.0);
        let round: [f32; 3] = std::array::from_fn(|k| (o[k] + d[k] * t) * 0.35);
        let n: [f32; 3] = std::array::from_fn(|k| (n[k] + (other[k] - n[k]) * blend + round[k]) / self.half[k]);
        let len = dot(n, n).sqrt().max(1e-6);
        Some((t, n.map(|v| v / len)))
    }
}

/// What a point of a house, a floor or a rock is drawn with.
pub(super) struct Canvas<'c> {
    pub out: &'c mut [[u8; 3]; H],
    pub whose: &'c mut [u16; H],
    pub depth: &'c mut [f32; H],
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

/// The light on a house or a rock outside: the sun and the sky, and what warm ground throws back from below. Without that a side in the
/// shadow would be as dark and blue as at night, which no camera shows.
fn outdoors(style: &Style, n: [f32; 3], sun: f32) -> C {
    let (light, back) = (style.light(n, sun), 0.5 - 0.5 * n[1]);
    let given = [0, 1, 2].map(|k| 0.8 * style.sunlight[k] * style.sun[1] + 0.25 * style.skylight[k]);
    [0, 1, 2].map(|k| light[k] + back * given[k] * [0.94, 0.8, 0.6][k])
}

/// The light in a room: less of the sky, more thrown back from its walls, and the sun only where it comes in.
fn in_a_room(style: &Style, n: [f32; 3], sun: f32) -> C {
    let (sky, all) = (style.light(n, 0.0), style.light(n, 1.0));
    // One wall of a room is always nearer to its window than the next.
    let turned = 1.0 + 0.08 * n[0] - 0.05 * n[2];
    [0, 1, 2].map(|k| ([0.31, 0.28, 0.24][k] + 0.7 * sky[k]) * turned + (all[k] - sky[k]) * sun)
}

impl View<'_> {
    fn sun_on(&self, style: &Style, home: Option<&Design>, inside: bool, p: [f32; 3], n: [f32; 3]) -> f32 {
        if n[0] * style.sun[0] + n[1] * style.sun[1] + n[2] * style.sun[2] <= 0.0 || inside && !home.is_some_and(|h| h.let_in(p, style.sun)) {
            return 0.0;
        }
        self.sunny([p[0] + n[0] * 0.03, p[1] + n[1] * 0.03, p[2] + n[2] * 0.03])
    }

    /// The floor of a house over the earth, on those of the rows from `from` to `to` that lie in it. Every row looks at a place of its own, not
    /// all at that of the step, so that the edge at a door is straight.
    pub(super) fn floor_on_earth(&self, out: &mut [[u8; 3]; H], line: Line, bed: f32, far: f32, rows: std::ops::Range<usize>, curtain: f32) {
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
            let p = place(at);
            // A sill of stone lies in the door, as deep as the wall.
            let deep = (p[0] - home.lo[0]).min(home.hi[0] - p[0]).min(p[2] - home.lo[1]).min(home.hi[1] - p[2]);
            if deep > HALF_WALL {
                out[y] = point(air.through(self, self.on_the_floor(style, home, 0, p, at, up, line), at, curtain));
            } else if deep > -HALF_WALL {
                let n = [0.0, 1.0, 0.0];
                let light = in_a_room(style, n, 0.4 * self.sun_on(style, None, false, p, n));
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
    fn on_the_floor(&self, style: &Style, home: &Design, storey: usize, p: [f32; 3], at: f32, up: f32, line: Line) -> C {
        let (px, pz) = self.spreads(at, up, line);
        let (x, z) = (p[0] - home.lo[0], p[2] - home.lo[1]);
        let c = home.ground(storey, x, z, px, pz);
        let wall = x.min(z).min(home.hi[0] - p[0]).min(home.hi[1] - p[2]) - HALF_WALL;
        let sky = 1.0 - 0.34 * (1.0 - wall / 0.7).clamp(0.0, 1.0).powi(2);
        let n = [0.0, 1.0, 0.0];
        let light = in_a_room(style, n, self.sun_on(style, Some(home), true, p, n));
        [0, 1, 2].map(|k| c[k] * light[k] * sky)
    }

    /// Tops and undersides of what is built, each row by how far it is.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn built_flat(&self, to: &mut Canvas, line: Line, near: f32, far: f32, i: u32, curtain: f32) {
        let (Some(style), b) = (&self.style, &self.game.blocks[i as usize]) else { return };
        let home = self.game.homes.as_ref().and_then(|h| h.design(i));
        if matches!(b.solid, Solid::Glass | Solid::Rock | Solid::Slope) {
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
        let mut air = Air::new();
        for y in super::view::rows(row(far).min(row(near)), row(far).max(row(near))) {
            let at = (self.focal * (ey - high) / ((y as f32 + 0.5 - self.horizon) * line.square)).clamp(near, far);
            if to.depth[y] < at {
                continue;
            }
            let p = [self.eye[0] + line.dx * at, high, self.eye[2] + line.dz * at];
            let (px, pz) = self.spreads(at, ey - high, line);
            let c = match (home, b.solid) {
                (Some(h), Solid::Floor) if above => {
                    let step = b.y[1] - b.y[0] > 0.3;
                    if step {
                        let c = times(mix([150.0, 120.0, 86.0], CONCRETE, (h.seed >> 5 & 1) as f32), 0.8 + 0.4 * cloud(p[0] / 1.1, p[2] / 1.1, px.max(pz)));
                        let light = in_a_room(style, n, self.sun_on(style, home, true, p, n));
                        [0, 1, 2].map(|k| c[k] * light[k] * 0.92)
                    } else {
                        self.on_the_floor(style, h, 1, p, at, ey - high, line)
                    }
                }
                (Some(h), Solid::Floor | Solid::Roof) if !above => {
                    let (x, z) = (p[0] - h.lo[0], p[2] - h.lo[1]);
                    let wall = x.min(z).min(h.hi[0] - p[0]).min(h.hi[1] - p[2]);
                    let c = h.overhead(x, z, px, pz, wall < 0.0);
                    let light = in_a_room(style, n, 0.0);
                    // Light comes in from the windows: it is darkest in the corners.
                    let sky = if wall < 0.0 { 1.0 } else { 1.0 - 0.32 * (1.0 - (wall - HALF_WALL) / 0.9).clamp(0.0, 1.0).powi(2) };
                    [0, 1, 2].map(|k| c[k] * light[k] * sky)
                }
                _ => {
                    // A sill, a lintel, or a flat roof with the dirt that rain leaves in its hollows.
                    let c = match (home, b.solid) {
                        (_, Solid::Roof) => {
                            let wet = cloud(p[0] / 5.0, p[2] / 5.0, px.max(pz) / 5.0);
                            let rim = home.map_or(1.0, |h| (p[0] - h.lo[0]).min(p[2] - h.lo[1]).min(h.hi[0] - p[0]).min(h.hi[1] - p[2]) + 0.3);
                            times(mix(CONCRETE, [104.0, 100.0, 90.0], rise(0.4, 0.75, wet)), if rim < 0.25 { 1.1 } else { 0.9 })
                        }
                        (Some(h), _) => mix(h.trim, CONCRETE, 0.5),
                        _ => CONCRETE,
                    };
                    let light = outdoors(style, n, self.sun_on(style, home, false, p, n));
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
            Solid::Rock => return self.boulder(to, style, line, near, far, b, curtain),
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
            return self.pane(to, style, b, rows, &up_at, if facing_x { hz - b.lo[1] } else { hx - b.lo[0] }, facing_x, meets, (near, ps, pv), home, curtain);
        }
        let mut air = Air::new();
        let Some(h) = home else {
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
        // The light of a whole side: only how much of the sun comes to it differs.
        let (dark, full) = if outer { (outdoors(style, n, 0.0), outdoors(style, n, 1.0)) } else { (in_a_room(style, n, 0.0), in_a_room(style, n, 1.0)) };
        let (mut sun, mut asked) = (0.0, usize::MAX);
        let mut plain: Option<C> = None;
        // Slabs lie edge to edge: what is hidden by the next one's underside must not shine through the joint.
        let joint = if b.solid == Solid::Wall { 0.0 } else { 0.03 };
        for y in rows {
            if to.depth[y] < near + joint {
                continue;
            }
            let up = up_at(y);
            let p = [hx, up, hz];
            if asked != y / SUN_ROWS {
                asked = y / SUN_ROWS;
                sun = self.sun_on(style, home, !outer, p, n);
            }
            let spot = Spot { s, up: up - h.floor, v: up - base, g: up - land, ps, pv };
            let (c, sky, open) = match b.solid {
                Solid::Wall if outer => {
                    let (c, sky) = if near > PLAIN_M {
                        (times(*plain.get_or_insert_with(|| h.bare(side, &spot)), 0.96), if h.eaves - up < 0.6 { 0.8 } else { 1.0 })
                    } else {
                        h.outside(side, storey, long, &spot, style.worn)
                    };
                    let under = (h.eaves - 0.25 - up - eaves) / 0.06;
                    (c, sky, sun * under.clamp(0.0, 1.0))
                }
                Solid::Wall if inner => {
                    let (c, sky) = h.inside(side, storey, long, &Spot { v: if storey == 0 { spot.v.min(spot.g) } else { spot.v }, ..spot });
                    (c, sky, sun)
                }
                // The depth of a door or a window in its wall.
                Solid::Wall => (times(h.trim, 0.8 + 0.3 * cloud(up / 1.3, at / 1.3, pv)), 0.86, sun),
                Solid::Floor if b.y[1] - b.y[0] > 0.3 => {
                    let down = b.y[1] - up;
                    let wood = h.seed >> 5 & 1 == 0;
                    let c = if wood { boards(h.seed ^ 13, [146.0, 114.0, 80.0], up, s, pv, ps, 0.3, false) } else { times(CONCRETE, 0.8 + 0.3 * cloud(s / 1.7, up / 1.7, pv)) };
                    // Every step has a lip with a shadow under it.
                    (times(c, 1.0 + 0.16 * band(down, 0.0, 0.035, pv) - 0.35 * band(down, 0.035, 0.07, pv)), 0.92, sun)
                }
                Solid::Floor => (times(if h.made == Made::Blocks || h.made == Made::Plaster { CONCRETE } else { [120.0, 94.0, 68.0] }, 0.85 + 0.3 * cloud(s / 2.0, up, ps.max(pv))), 0.72, if outer { sun } else { 0.0 }),
                _ => {
                    // The edge of the roof: a board, or concrete that has been dripped on.
                    let down = b.y[1] - up;
                    let c = match h.cover {
                        Cover::Slab => { let wet = cloud(s / 1.3, up / 7.0, (ps / 1.3).max(pv / 7.0)); mix(times(CONCRETE, 1.02), [84.0, 80.0, 70.0], rise(0.4, 0.8, wet) * 0.6 * band(down, 0.05, 1.0, pv)) }
                        Cover::Straw => times(h.roof, (0.5 + 0.6 * cloud(s / 0.4, up / 1.5, ps / 0.4)) * (1.0 - 0.5 * down)),
                        cover => {
                            let lip = if cover == Cover::Tiles { 0.09 } else { 0.05 } * (1.0 + 0.4 * (s / 0.23 * std::f32::consts::TAU).cos() * seen(0.23, ps));
                            let board = times(mix(h.trim, [118.0, 94.0, 70.0], 0.35), 0.8 + 0.4 * cloud(s / 2.2, up / 0.9, ps / 2.2));
                            mix(times(board, 1.0 - 0.45 * band(down, lip, lip + 0.05, pv)), times(h.roof, 0.86), band(down, -1.0, lip, pv))
                        }
                    };
                    (c, 0.95, sun)
                }
            };
            to.out[y] = point(air.through(self, [0, 1, 2].map(|k| c[k] * (dark[k] + (full[k] - dark[k]) * open) * sky), near, curtain));
            to.whose[y] = 0;
        }
    }

    /// Glass: what is behind it, and over that the sky it throws back, the more the flatter one looks at it. Its bars hide what is behind them.
    #[allow(clippy::too_many_arguments)]
    fn pane(&self, to: &mut Canvas, style: &Style, b: &Block, rows: std::ops::Range<usize>, up_at: &dyn Fn(usize) -> f32, s: f32, facing_x: bool, meets: f32, (near, ps, pv): (f32, f32, f32), home: Option<&Design>, curtain: f32) {
        let long = if facing_x { b.hi[1] - b.lo[1] } else { b.hi[0] - b.lo[0] };
        let trim = home.map_or(CONCRETE, |h| h.trim);
        let upright = band(s, -0.1, 0.05, ps).max(band(s, long - 0.05, long + 0.1, ps)).max(band(s, long / 2.0 - 0.03, long / 2.0 + 0.03, ps));
        let light = in_a_room(style, [0.0, 0.0, 0.0], 0.0);
        for y in rows.filter(|y| to.depth[*y] >= near) {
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

    /// Goes down the rows a body may be on and asks for each what is there. The upper and lower edge are as soft as they cut through a point.
    fn body(&self, to: &mut Canvas, line: Line, top: f32, bottom: f32, meets: &dyn Fn(f32) -> Option<f32>, colour: &mut dyn FnMut(f32, f32) -> C, curtain: f32) {
        let rises = |y: f32| (self.horizon - y) * line.square / self.focal;
        let mut before = false;
        let mut air = Air::new();
        let rows = super::view::rows(top - 1.0, bottom + 1.0);
        for y in rows {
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
        self.body(to, line, top, bottom, &|r| enters(r).map(|v| v.0), &mut |at, rises| {
            let k = enters(rises).map_or(0, |v| v.1);
            let plane = &h.planes[k];
            let p = [e[0] + line.dx * at, e[1] + rises * at, e[2] + line.dz * at];
            rows += 1;
            if asked != (k, rows / SUN_ROWS) {
                asked = (k, rows / SUN_ROWS);
                // The slabs under it are steps: asked a step higher, they throw no stripes on it.
                sun = self.sun_on(style, None, false, [p[0], p[1] + if plane.slope { LAYER } else { 0.0 }, p[2]], plane.n);
            }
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
                let mut c = if at > PLAIN_M * 1.5 { h.covered(u, w, pu.max(0.5), pw.max(0.5), up / steep) } else { h.covered(u, w, pu, pw, up / steep) };
                // The cap on the ridge, and along the edges where two slopes meet or one ends.
                let edge = h.planes.iter().enumerate().filter(|(i, _)| *i != k).map(|(_, q)| q.c - q.n[0] * p[0] - q.n[1] * p[1] - q.n[2] * p[2]).fold(f32::INFINITY, f32::min);
                let cap = band(edge, -1.0, 0.09, pu.min(pw));
                c = times(mix(c, times(h.roof, 1.08), cap * 0.8), 1.0 - 0.3 * band(edge, 0.09, 0.13, pu.min(pw)));
                c
            } else {
                // A gable: the wall goes on behind the boards that end the roof.
                let to_slope = h.planes.iter().filter(|q| q.slope).map(|q| q.c - q.n[0] * p[0] - q.n[1] * p[1] - q.n[2] * p[2]).fold(f32::INFINITY, f32::min);
                let side = axis * 2 + 1;
                let spot = Spot { s: u, up: p[1] - h.floor, v: 1.5, g: 9.0, ps: pu, pv: wide };
                let c = h.bare(side % 4, &spot);
                let rake = band(to_slope, -1.0, 0.17, wide);
                let shade = 1.0 - 0.45 * (1.0 - (to_slope - 0.17).max(0.0) / 0.35).clamp(0.0, 1.0);
                let middle = u - (if axis == 0 { h.hi[1] - h.lo[1] } else { h.hi[0] - h.lo[0] }) / 2.0;
                let vent = if h.top - h.eaves > 1.5 { band(middle, -0.3, 0.3, pu) * band(p[1] - h.eaves, 0.45, 0.95, wide) } else { 0.0 };
                let c = mix(times(c, shade), times(h.trim, 0.8 - 0.55 * lines(p[1], 0.1, 0.05, wide)), vent);
                mix(c, times(mix(h.trim, [118.0, 94.0, 70.0], 0.35), 0.95), rake)
            };
            [0, 1, 2].map(|k| c[k] * light[k])
        }, curtain);
    }

    #[allow(clippy::too_many_arguments)]
    fn boulder(&self, to: &mut Canvas, style: &Style, line: Line, near: f32, far: f32, b: &Block, curtain: f32) {
        let e = self.eye;
        let row = |up: f32, d: f32| self.horizon - self.focal * (up - e[1]) / (d * line.square);
        let (top, bottom) = (row(b.y[1], near).min(row(b.y[1], far)), row(b.y[0], near).max(row(b.y[0], far)));
        if super::view::rows(top, bottom).is_empty() {
            return;
        }
        let rock = Boulder::of(b, style.seed);
        let key = hash2(style.seed ^ 0x7374_6f6e, (b.lo[0] * 16.0) as i32, (b.lo[1] * 16.0) as i32);
        let one = |k: i32| dice01(key, k, 9);
        let base = times(mix(mix([160.0, 155.0, 146.0], [172.0, 154.0, 128.0], one(1)), [148.0, 147.0, 145.0], one(2) * 0.7), 0.9 + 0.25 * one(3));
        let shift = one(4) * 7.0;
        let land = self.game.land.height(rock.middle[0], rock.middle[2]);
        let (mut sun, mut rows) = (0.0, 0usize);
        self.body(to, line, top, bottom, &|r| rock.meets(e, [line.dx, r, line.dz]).map(|v| v.0), &mut |at, rises| {
            // On the rim the middle of the point may miss it: it looks towards the eye there.
            let n = rock.meets(e, [line.dx, rises, line.dz]).map_or([-line.dx, 0.0, -line.dz], |v| v.1);
            let p = [e[0] + line.dx * at, e[1] + rises * at, e[2] + line.dz * at];
            if rows % SUN_ROWS == 0 {
                sun = self.sun_on(style, None, false, p, n);
            }
            rows += 1;
            let px = at / self.focal * 1.4;
            let (u, v) = if n[1] > 0.7 { (p[0] + shift, p[2]) } else if n[0].abs() > n[2].abs() { (p[2] + shift, p[1] + 0.3 * p[0]) } else { (p[0] + shift + 3.0, p[1] + 0.3 * p[2]) };
            let (broad, fine) = (cloud(u / 3.9, v / 3.9, px / 3.9), cloud(u / 0.7, v / 0.7, px / 0.7));
            // Where pieces have broken off the face is made of small flat ones, each leaning its own way.
            let (a, b) = ((u + 0.45 * v) / 0.62 + 2.2 * broad, (v - 0.3 * u) / 0.42 + 1.6 * cloud(v / 2.9 + 0.5, u / 2.9, px / 2.9));
            let (ia, ib) = (floor(a), floor(b));
            let chips = seen(0.4, px);
            let (fa, fb) = (a - ia as f32, b - ib as f32);
            // Flat in the middle, and gone at the edge, where the next one begins.
            let flat = (fa.min(1.0 - fa) * 7.0).min(1.0) * (fb.min(1.0 - fb) * 5.0).min(1.0) * chips;
            let lean = (dice01(key, ia, ib) - 0.5) * 0.75 * flat + (cloud(u / 1.7, (v + 0.05) / 1.7, px / 1.7) - cloud(u / 1.7, (v - 0.05) / 1.7, px / 1.7)) * 2.5 * seen(0.12, px);
            let aside = (dice01(key, ib, ia + 500) - 0.5) * 0.6 * flat;
            let n = { let n = [n[0] + aside * n[2], n[1] - lean, n[2] - aside * n[0]]; let long = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt(); n.map(|v| v / long) };
            let mut c = times(base, (0.86 + 0.28 * broad) * (0.76 + 0.48 * fine));
            // The joints between them are dark, but not everywhere.
            let joint = lines(b + 0.02, 1.0, 0.05, px / 0.42).max(lines(a + 0.02, 1.0, 0.03, px / 0.62)) * chips * rise(0.45, 0.65, fine * 0.4 + 0.6 * cloud(u / 3.3 + 0.4, v / 3.3, px / 3.3));
            c = times(c, 1.0 - 0.5 * joint);
            // Lichen in pale and in yellow specks, moss on what looks up.
            let grows = cloud(u / 2.3 + 0.7, v / 2.3, px / 2.3) * 0.6 + 0.4 * cloud(u / 0.4 + 0.3, v / 0.4, px / 0.4);
            c = mix(c, [188.0, 186.0, 172.0], rise(0.56, 0.72, grows) * 0.55);
            c = mix(c, [166.0, 150.0, 104.0], rise(0.68, 0.78, cloud(u / 0.9 + 0.2, v / 0.9 + 0.5, px / 0.9)) * 0.4);
            c = mix(c, [92.0, 100.0, 62.0], rise(0.55, 0.75, broad * 0.5 + fine * 0.5) * rise(0.45, 0.8, n[1]) * 0.6);
            let g = p[1] - land;
            c = mix(c, DIRT, 0.55 * (1.0 - g / 0.35).clamp(0.0, 1.0));
            let sky = 1.0 - 0.4 * (1.0 - g / 0.5).clamp(0.0, 1.0).powi(2);
            let light = outdoors(style, n, sun);
            [0, 1, 2].map(|k| c[k] * light[k] * sky)
        }, curtain);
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
        assert!(plain.homes.is_none() && plain.blocks.iter().zip(close.blocks.iter()).all(|(a, b)| same(a, b)));
        assert!(plain.loot.iter().zip(&close.loot).all(|(a, b)| (a.x, a.y, a.z, a.kind) == (b.x, b.y, b.z, b.kind)));
        assert_eq!((plain.loot.len(), plain.fighters[1].x), (close.loot.len(), close.fighters[1].x));
        let (a, b) = (plain.green.as_ref().unwrap(), close.green.as_ref().unwrap());
        assert!(a.plants.len() == b.plants.len() && a.plants.iter().zip(&b.plants).all(|(a, b)| (a.x, a.z, a.r) == (b.x, b.z, b.r)));
        let homes = close.homes.as_ref().unwrap();
        for (i, b) in close.blocks.iter().enumerate().skip(plain.blocks.len()) {
            assert_eq!(b.solid, if homes.is_slab(i as u32) { Solid::Slope } else { Solid::Wall });
            // Nothing of it stands in anybody's way, and no house grows on the map.
            assert!(close.houses.iter().any(|h| b.y[0] >= h.floor + HIGH - 0.01 && (0..2).all(|k| b.lo[k] >= h.lo[k] - 0.31 && b.hi[k] <= h.hi[k] + 0.31)));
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
                    let g = d.gaps[storey][side].expect("every side has an opening");
                    let base = d.floor + storey as f32 * STOREY;
                    // From the middle of the room outwards at a height: through the opening, and against the wall beside it.
                    let at = |s: f32, v: f32| {
                        let k = side % 2;
                        let to = if side < 2 { d.hi[1 - k] } else { d.lo[1 - k] };
                        let out = if side < 2 { 1.0 } else { -1.0 };
                        let (o, w) = if k == 0 { ([d.lo[0] + s, base + v, to - out * 0.5], [0.0, 0.0, out]) } else { ([to - out * 0.5, base + v, d.lo[1] + s], [out, 0.0, 0.0]) };
                        walls.iter().filter_map(|b| super::super::world::ray_box(o, w, b)).fold(0.7, f32::min)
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
            let look = |px: f32, k: usize| { let (s, up) = ((k % 60) as f32 * 0.117, 0.6 + (k / 60) as f32 * 0.041); d.bare(0, &Spot { s, up, v: up, g: 5.0, ps: px, pv: px }) };
            let mean = |px: f32| { let all: Vec<f32> = (0..3600).map(|k| look(px, k)).map(|c| (c[0] + c[1] + c[2]) / 3.0).collect(); let m = all.iter().sum::<f32>() / 3600.0; (m, (all.iter().map(|v| (v - m).powi(2)).sum::<f32>() / 3600.0).sqrt()) };
            let ((near, rough), (far, smooth)) = (mean(0.01), mean(1.0));
            assert!((near / far - 1.0).abs() < 0.12, "{:?}: {near} near, {far} far", d.made);
            assert!(smooth < rough * 0.7 && smooth < far * 0.08, "{:?}: {rough} near, {smooth} of {far} far", d.made);
        }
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
                    if let Some((t, n)) = rock.meets(o, d) {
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
        assert!(least > 0.68 && mean > 0.76, "{least} at least, {mean} in the middle");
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
        let d = &all[0];
        let below = [(d.lo[0] + d.hi[0]) / 2.0, d.floor + 1.0, (d.lo[1] + d.hi[1]) / 2.0];
        assert!(!d.let_in(below, [0.0, 1.0, 0.0]));
        let g = d.gaps[0][0].unwrap();
        let sill = [d.lo[0] + (g.a + g.b) / 2.0, d.floor + 1.0, d.hi[1] - 1.0];
        assert!(d.let_in(sill, [0.0, 0.6, 0.8]) && !d.let_in(sill, [0.0, 0.97, 0.24]));
    }
}
