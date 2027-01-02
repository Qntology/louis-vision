//! Garrison: an abandoned post in the woods, under a grey sky, laid out by ourselves. A parade ground with flag poles and a platform in the middle, four barracks of
//! three storeys about it, a hill with a radar dome in the north-west, and bunkers under the parade ground that come up into the barracks. South of them the
//! vehicle park and the gate, east the railway siding, north-east the ranges, south-east the boiler house with its chimney.
//!
//! What is open ground is decided once, on a grid of metres: where a road or a yard is asked for it is a slab, where a house stands the house has its own floor,
//! and all the rest is real land with grass and spruces. So nothing can be left without a floor, and nothing has two.
//!
//! Barracks are laid out in their own measure: `u` along the house and `v` across it, from the side that looks at the yard.

use sandbox_world::rng::Rng;

use super::foundry::{amid, Area, Exit, Gap, Hangs, Kind, Meadow, Plan, Room, Tree, ABOVE, BARRED, GATE, GROUND, PRESS, RACK, RUN, STEEL, TABLE, TREAD, UNDER};
use super::land::Cover;
use super::maps::{self, About};
use super::heavy_things::Wagon;
use super::vehicles::{car_colour, Bed, Body, State};
use super::wall_things::{Sandbags, Stance};
use super::works_things::wires_between;
use super::yard_things::Spoil;
use super::outdoor_things::Out;
use super::rooms::{House, Works, HIGH, SLAB, STOREY};
use super::wares::{Chest, Use, EAST_KEY, STRONG_KEY, WEST_KEY};
use super::world::Solid;

const SIZE: f32 = 264.0;
/// The platform of the siding: level with the floors of the wagons.
const DECK: f32 = 1.25;
/// The fence stands so far in from the edge of the land; behind it are the woods.
const EDGE: f32 = 22.0;
/// The floor of the top storey of the barracks, and the platform on which the radar stands.
const THIRD: f32 = GROUND + 2.0 * STOREY;
/// The floor of the houses of the bunkers: a little under the land one stands on there. A house of one storey ends 3.25 m over its floor, which from [`UNDER`]
/// is the ground itself, and a camera would take the whole yard above for a room and show it as dark as one.
const CELLAR: f32 = UNDER - 0.08;
const CROWN: f32 = GROUND + 2.0 * STOREY;

pub const ABOUT: About = About { id: "garrison", built: true, size_m: SIZE, open: true, bots: 8, build };

type C = [f32; 3];
const DADO: C = [84.0, 100.0, 88.0];
const WHITEWASH: C = [168.0, 164.0, 150.0];
const FRAME: C = [92.0, 78.0, 62.0];
const SILL: C = [150.0, 146.0, 136.0];
const OLIVE: C = [82.0, 90.0, 62.0];
const OLIVE_DARK: C = [58.0, 64.0, 46.0];
const RUST: C = [128.0, 78.0, 52.0];
const TYRE: C = [34.0, 34.0, 36.0];
const BRICK: C = [128.0, 78.0, 62.0];
const DIRTY_WHITE: C = [176.0, 172.0, 160.0];
const RED: C = [150.0, 62.0, 52.0];
const BLANKETS: [C; 3] = [[96.0, 96.0, 74.0], [74.0, 86.0, 104.0], [118.0, 92.0, 78.0]];

// ---------------------------------------------------------------- the ground

#[derive(Clone, Copy, PartialEq)]
enum Lies {
    /// Real land, with so much grass or needles.
    Land(Cover),
    /// A slab of this paint.
    Slab(usize),
    /// A house, or anything that brings its own floor.
    Own,
}

const PAINTS: [C; 7] = [maps::ASPHALT, maps::CONCRETE, maps::PAVING, maps::GRAVEL, maps::SOIL, [196.0, 192.0, 178.0], maps::PLANKS];
const ASPHALT: usize = 0;
const CONCRETE: usize = 1;
const PAVING: usize = 2;
const GRAVEL: usize = 3;
const SOIL: usize = 4;

/// What lies on every square metre within the fence.
struct Ground {
    cells: Vec<Lies>,
}

const WIDE: usize = (SIZE - 2.0 * EDGE) as usize;

impl Ground {
    fn new() -> Self {
        Ground { cells: vec![Lies::Land(Cover::Field); WIDE * WIDE] }
    }

    fn cell(v: f32) -> usize {
        (v - EDGE).round().clamp(0.0, WIDE as f32) as usize
    }

    fn fill(&mut self, x: [f32; 2], z: [f32; 2], what: Lies) {
        for j in Self::cell(z[0])..Self::cell(z[1]) {
            for i in Self::cell(x[0])..Self::cell(x[1]) {
                self.cells[j * WIDE + i] = what;
            }
        }
    }

    fn slab(&mut self, x: [f32; 2], z: [f32; 2], paint: usize) {
        self.fill(x, z, Lies::Slab(paint));
    }

    fn own(&mut self, lo: [f32; 2], hi: [f32; 2]) {
        self.fill([lo[0], hi[0]], [lo[1], hi[1]], Lies::Own);
    }

    /// Only over what is still land: so much other grass.
    fn cover(&mut self, x: [f32; 2], z: [f32; 2], cover: Cover) {
        for j in Self::cell(z[0])..Self::cell(z[1]) {
            for i in Self::cell(x[0])..Self::cell(x[1]) {
                if matches!(self.cells[j * WIDE + i], Lies::Land(_)) {
                    self.cells[j * WIDE + i] = Lies::Land(cover);
                }
            }
        }
    }

    /// Whether the land is free so far about a place.
    fn open(&self, at: [f32; 2], about: f32) -> bool {
        (Self::cell(at[1] - about)..Self::cell(at[1] + about)).all(|j| (Self::cell(at[0] - about)..Self::cell(at[0] + about)).all(|i| matches!(self.cells[j * WIDE + i], Lies::Land(_))))
    }

    /// All alike squares together, as few rectangles as a greedy sweep finds.
    fn rects(&self) -> Vec<(Lies, [f32; 2], [f32; 2])> {
        let mut done = vec![false; WIDE * WIDE];
        let mut out = Vec::new();
        for j in 0..WIDE {
            for i in 0..WIDE {
                if done[j * WIDE + i] {
                    continue;
                }
                let what = self.cells[j * WIDE + i];
                let alike = |k: usize, done: &[bool]| !done[k] && self.cells[k] == what;
                let mut w = 1;
                while i + w < WIDE && alike(j * WIDE + i + w, &done) {
                    w += 1;
                }
                let mut h = 1;
                while j + h < WIDE && (i..i + w).all(|x| alike((j + h) * WIDE + x, &done)) {
                    h += 1;
                }
                (j..j + h).for_each(|z| (i..i + w).for_each(|x| done[z * WIDE + x] = true));
                let lo = [EDGE + i as f32, EDGE + j as f32];
                out.push((what, lo, [lo[0] + w as f32, lo[1] + h as f32]));
            }
        }
        out
    }

    fn lay(&self, p: &mut Plan) {
        for (what, lo, hi) in self.rects() {
            match what {
                Lies::Land(cover) => p.meadows.push(Meadow { lo, hi, cover, rise: 0.3, open: [false, false] }),
                Lies::Slab(n) => p.stands(lo, hi, [GROUND - SLAB, GROUND], Solid::Floor, PAINTS[n]),
                Lies::Own => {}
            }
        }
    }
}

// ---------------------------------------------------------------- small things

/// A box by its two corners on the ground, from and to a height above it.
fn bx(p: &mut Plan, x: [f32; 2], z: [f32; 2], y: [f32; 2], c: C) {
    p.stands([x[0], z[0]], [x[1], z[1]], [GROUND + y[0], GROUND + y[1]], Solid::Wall, c);
}

fn shade(dice: &mut Rng, c: C, by: f32) -> C {
    let k = dice.range_f32(1.0 - by, 1.0 + by * 0.7);
    c.map(|v| v * k)
}

/// A thing of out of doors on a floor of its own height.
fn thing_on(p: &mut Plan, what: Out, at: [f32; 2], y: f32, quarter: u32) {
    p.things.push(what.stands(at, Some(y), quarter));
}

/// A thing of out of doors on the paved ground.
fn thing(p: &mut Plan, what: Out, at: [f32; 2], quarter: u32) {
    p.things.push(what.stands(at, Some(GROUND), quarter));
}

fn lot(dice: &mut Rng) -> u32 {
    dice.below(100_000)
}

fn state(dice: &mut Rng) -> State {
    [State::Whole, State::Whole, State::Wrecked][dice.below(3) as usize]
}

fn olive(dice: &mut Rng) -> C {
    shade(dice, OLIVE, 0.12)
}

/// A lorry of the army, its nose the way of the quarter.
fn lorry(p: &mut Plan, dice: &mut Rng, at: [f32; 2], quarter: u32) {
    let bed = [Bed::Flat, Bed::Box, Bed::Box, Bed::Tank][dice.below(4) as usize];
    let (c, state, seed) = (olive(dice), state(dice), lot(dice));
    thing(p, Out::Lorry { bed, c, state, seed }, at, quarter);
}

/// A wall of sandbags along an axis, as many lengths as go into `long`; one of them may have a slot.
fn sandbags(p: &mut Plan, dice: &mut Rng, from: [f32; 2], axis: usize, long: f32) {
    for k in 0..(long / 2.28).round().max(1.0) as u32 {
        let mut at = from;
        at[axis] += 1.14 + 2.28 * k as f32;
        let line = if dice.below(3) == 0 { Sandbags::Slot } else { Sandbags::Straight };
        let seed = lot(dice);
        thing(p, Out::SandbagWall { line, seed }, at, axis as u32);
    }
}

/// A block of concrete as stands before gates.
fn block(p: &mut Plan, dice: &mut Rng, at: [f32; 2], axis: usize) {
    let (cube, seed) = (dice.below(4) == 0, lot(dice));
    thing(p, Out::ConcreteBlock { cube, seed }, at, axis as u32);
}

/// What is left about: drums, crates, pallets, tyres, cans, sacks.
fn clutter(p: &mut Plan, dice: &mut Rng, at: [f32; 2]) {
    let s = lot(dice);
    match dice.below(7) {
        0 => {
            for k in 0..3 {
                let c = [[60.0, 84.0, 110.0], [128.0, 62.0, 40.0], [88.0, 96.0, 70.0]][dice.below(3) as usize];
                let dz = dice.range_f32(-0.2, 0.2);
                thing(p, Out::Barrel { c }, [at[0] + 0.65 * k as f32, at[1] + dz], 0);
            }
        }
        1 => thing(p, Out::Pallets { n: 2 + s % 5, seed: s }, at, s % 4),
        2 => thing(p, Out::Crates { seed: s }, at, s % 4),
        3 => thing(p, Out::Tyres { seed: s }, at, s % 4),
        4 => thing(p, Out::CableDrum { seed: s }, at, s % 4),
        5 => {
            thing(p, Out::Jerrycans { seed: s }, at, s % 4);
            thing(p, Out::RubbishBags { seed: s + 1 }, [at[0] + 1.2, at[1] + 0.4], s % 4);
        }
        _ => thing(p, Out::Crates { seed: s + 7 }, at, s % 4),
    }
}

/// Lagged heating pipes along an axis from a place on, on their supports; where they cross a road they go up and over it. `roads`: from and to along the run.
fn pipes(p: &mut Plan, dice: &mut Rng, from: [f32; 2], axis: usize, long: f32, roads: &[[f32; 2]]) {
    let at = |a: f32| {
        let mut q = from;
        q[axis] += a;
        q
    };
    let mut a = 0.0;
    for road in roads.iter().copied().chain([[long + 0.9, long]]) {
        let end = (road[0] - 0.9).min(long);
        let mut from_here = a;
        while end - from_here > 1.0 {
            let piece = (end - from_here).min(16.0);
            let seed = lot(dice);
            thing(p, Out::HeatPipes { long: piece, high: 2.2, seed }, at(from_here + piece / 2.0), axis as u32);
            from_here += piece;
        }
        if road[1] < long {
            let seed = lot(dice);
            thing(p, Out::PipePortal { wide: road[1] - road[0], low: 2.2, high: 4.4, seed }, at((road[0] + road[1]) / 2.0), axis as u32);
        }
        a = road[1] + 0.9;
    }
}

/// A window of a house: its glass as a pane of its own, frame, bars, a sill outside and a lintel. `side`: as the walls count them.
fn dresses_window(p: &mut Plan, home: &mut House, n: usize) {
    let o = home.openings[n];
    let side = ((o.out / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
    let (k, out) = (side % 2, if side < 2 { 1.0 } else { -1.0 });
    let (along, off, base) = (o.at[k * 2], o.at[(1 - k) * 2], o.at[1] - 1.6);
    let piece = |p: &mut Plan, a: [f32; 2], d: [f32; 2], y: [f32; 2], c: C| {
        let (mut lo, mut hi) = ([0.0; 2], [0.0; 2]);
        (lo[k], hi[k]) = (along + a[0], along + a[1]);
        (lo[1 - k], hi[1 - k]) = (off + (out * d[0]).min(out * d[1]), off + (out * d[0]).max(out * d[1]));
        p.stands(lo, hi, [base + y[0], base + y[1]], Solid::Wall, c);
    };
    // The sill and the lintel stand out of the wall, the frame sits in it.
    piece(p, [-1.0, 1.0], [0.1, 0.24], [0.9, 1.0], SILL);
    piece(p, [-1.0, 1.0], [0.1, 0.16], [2.2, 2.34], SILL);
    piece(p, [-0.04, 0.04], [-0.03, 0.06], [1.0, 2.2], FRAME);
    piece(p, [-0.9, 0.9], [-0.03, 0.05], [1.74, 1.82], FRAME);
    let (mut lo, mut hi) = ([off - 0.01; 2], [off + 0.01; 2]);
    (lo[k], hi[k]) = (along - 0.9, along + 0.9);
    home.openings[n].pane = Some(p.blocks.len() as u32);
    // One window in five has lost its glass but for a strip at the foot.
    let top = if (along * 7.0 + o.at[1] * 13.0 + off) as i32 % 5 == 0 { 1.08 } else { 2.2 };
    p.solid(lo, hi, [base + 1.0, base + top], Solid::Glass);
}

/// A lamp a hand under a ceiling over a floor.
fn hang(p: &mut Plan, at: [f32; 2], floor: f32, tube: bool, along_x: bool, burns: bool) {
    p.lamps.push(Hangs { at: [at[0], floor + HIGH - 0.1, at[1]], tube, along_x, burns });
}

// ---------------------------------------------------------------- barracks

const LONG: f32 = 44.0;
const DEEP: f32 = 13.0;
/// The corridor runs between these.
const HALL_V: [f32; 2] = [5.3, 7.7];
/// The rooms on both sides of it: from and to along the house.
const BAYS: [[f32; 2]; 4] = [[5.0, 13.5], [13.5, 22.0], [22.0, 30.5], [30.5, 39.0]];

/// Where a barrack stands: `long` the axis along which it runs, `from` its low end on that axis, `front` the wall towards the yard and `dir` from it to the back.
#[derive(Clone, Copy)]
struct Frame {
    long: usize,
    from: f32,
    front: f32,
    dir: f32,
}

impl Frame {
    fn at(&self, u: f32, v: f32) -> [f32; 2] {
        let mut p = [0.0; 2];
        p[self.long] = self.from + u;
        p[1 - self.long] = self.front + self.dir * v;
        p
    }

    fn rect(&self, u: [f32; 2], v: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let (a, b) = (self.at(u[0], v[0]), self.at(u[1], v[1]));
        ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])])
    }

    /// The side of the house that is the front, the back, the end at u = 0 and the one at u = LONG, as walls count them.
    fn sides(&self) -> [usize; 4] {
        let front = match (self.long, self.dir > 0.0) { (0, true) => 2, (0, false) => 0, (_, true) => 3, (_, false) => 1 };
        let (low, high) = if self.long == 0 { (3, 1) } else { (2, 0) };
        [front, (front + 2) % 4, low, high]
    }

    fn put(&self, p: &mut Plan, u: [f32; 2], v: [f32; 2], y: [f32; 2], c: C) {
        let (lo, hi) = self.rect(u, v);
        p.stands(lo, hi, y, Solid::Wall, c);
    }

    /// A wall inside, along `u` (or across), at `at`, from one end to the other with gaps of 1.3 m at the given places: dark to the shoulder, limewashed above.
    fn partition(&self, p: &mut Plan, floor: f32, across: bool, at: f32, span: [f32; 2], gaps: &[f32]) {
        let mut cuts = vec![span[0]];
        let mut holes: Vec<f32> = gaps.to_vec();
        holes.sort_by(f32::total_cmp);
        for g in &holes {
            cuts.extend([g - 0.65, g + 0.65]);
        }
        cuts.push(span[1]);
        let wall = |p: &mut Plan, a: f32, b: f32, y: [f32; 2], c: C| {
            if b - a < 0.05 {
                return;
            }
            let (u, v) = if across { ([at - 0.08, at + 0.08], [a, b]) } else { ([a, b], [at - 0.08, at + 0.08]) };
            self.put(p, u, v, [floor + y[0], floor + y[1]], c);
        };
        for s in cuts.chunks(2) {
            wall(p, s[0], s[1], [0.0, 1.2], DADO);
            wall(p, s[0], s[1], [1.2, HIGH], WHITEWASH);
        }
        for g in &holes {
            wall(p, g - 0.65, g + 0.65, [2.2, HIGH], WHITEWASH);
        }
    }

    /// An iron bed against a wall: head at `u`, its length along v towards `way`.
    fn bed(&self, p: &mut Plan, floor: f32, u: f32, v: f32, way: f32, cover: C) {
        let span = |a: f32, b: f32| [v + way * a.min(b), v + way * a.max(b)];
        let ordered = |s: [f32; 2]| [s[0].min(s[1]), s[0].max(s[1])];
        let lay = |p: &mut Plan, du: f32, a: f32, b: f32, y: [f32; 2], c: C| self.put(p, [u - du, u + du], ordered(span(a, b)), [floor + y[0], floor + y[1]], c);
        lay(p, 0.46, 0.0, 0.08, [0.0, 0.95], [54.0, 56.0, 58.0]);
        lay(p, 0.46, 1.95, 2.02, [0.0, 0.62], [54.0, 56.0, 58.0]);
        lay(p, 0.44, 0.08, 1.95, [0.28, 0.46], [120.0, 116.0, 104.0]);
        lay(p, 0.45, 0.62, 1.96, [0.4, 0.5], cover);
        lay(p, 0.3, 0.12, 0.5, [0.46, 0.56], [190.0, 188.0, 180.0]);
    }
}

/// What a barrack's rooms are for, by storey: the ground floor has the offices and the washrooms, above them sleep the companies.
fn room_of(storey: u32, n: usize) -> Use {
    match (storey, n) {
        (0, 0) => Use::Office,
        (0, 1) => Use::Canteen,
        (0, 6) => Use::Stores,
        (0, 7) => Use::Workshop,
        (0, _) => Use::Office,
        (_, 3) => Use::FirstAid,
        (2, 6) => Use::Stores,
        (_, _) => Use::Lockers,
    }
}

/// Where the stairs from the bunkers come up in every barrack, in its own measure: along the house, and where they end, towards the back wall.
const CELLAR_U: f32 = 24.25;
const CELLAR_HEAD: f32 = 11.5;

/// A barrack of three storeys: a corridor from end to end, a stairwell at each end, four rooms on each side, and in one of the back rooms the head of the
/// stairs that come up from the bunkers.
fn barrack(p: &mut Plan, dice: &mut Rng, f: Frame) {
    let (lo, hi) = f.rect([0.0, LONG], [0.0, DEEP]);
    let [front, back, low, high] = f.sides();
    // Absolute places along a side: along the house, or across it.
    let along = |u: f32| f.from + u;
    let across = |v: f32| f.front + f.dir * v;
    let mut gaps: Vec<(u32, usize, Gap)> = Vec::new();
    for s in 0..3u32 {
        for (n, bay) in BAYS.into_iter().enumerate() {
            let mid = (bay[0] + bay[1]) / 2.0;
            for d in [-2.2, 2.2] {
                if !(s == 0 && n == 2) {
                    gaps.push((s, front, Gap::Window(along(mid + d))));
                }
                gaps.push((s, back, Gap::Window(along(mid + d))));
            }
        }
        for u in [2.5, LONG - 2.5] {
            gaps.push((s, front, Gap::Window(along(u))));
            if s > 0 {
                gaps.push((s, back, Gap::Window(along(u))));
            }
        }
        if s > 0 {
            gaps.push((s, low, Gap::Window(across(6.5))));
            gaps.push((s, high, Gap::Window(across(6.5))));
        }
    }
    // The way in from the yard, into the entrance hall; one at each end, and one at the back.
    gaps.push((0, front, Gap::Door(along((BAYS[2][0] + BAYS[2][1]) / 2.0))));
    gaps.push((0, low, Gap::Door(across(10.5))));
    gaps.push((0, high, Gap::Door(across(10.5))));
    gaps.push((0, back, Gap::Door(along(2.5))));
    gaps.push((0, back, Gap::Door(along(LONG - 2.5))));
    let mut home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 3, works: Works::Lit, gaps: &gaps });
    // The floors: holes over the flights, and on the ground floor where the cellar stairs come up.
    let stair = |u: [f32; 2]| f.rect(u, [4.0, 4.0 + RUN]);
    let (west, east) = (|lane: usize| [[0.25, 1.55], [1.75, 3.05]][lane], |lane: usize| [[LONG - 1.55, LONG - 0.25], [LONG - 3.05, LONG - 1.75]][lane]);
    let cellar = f.rect([CELLAR_U - 1.0, CELLAR_U + 1.0], [CELLAR_HEAD - RUN, CELLAR_HEAD]);
    p.slab(lo, hi, [GROUND - SLAB, GROUND], &[cellar]);
    p.slab(lo, hi, [ABOVE - SLAB, ABOVE], &[stair(west(0)), stair(east(0))]);
    p.slab(lo, hi, [THIRD - SLAB, THIRD], &[stair(west(1)), stair(east(1))]);
    for lanes in [west, east] {
        // Up in one lane, turn on the landing, on up in the other.
        let u0 = (lanes(0)[0] + lanes(0)[1]) / 2.0;
        let u1 = (lanes(1)[0] + lanes(1)[1]) / 2.0;
        p.flight(f.at(u0, 4.0), 1 - f.long, f.dir, 0.65, GROUND, None);
        p.flight(f.at(u1, 4.0 + RUN), 1 - f.long, -f.dir, 0.65, ABOVE, None);
    }
    let on = |u: f32, v: f32, y: f32| { let q = f.at(u, v); [q[0], y, q[1]] };
    home.stairs = Some((on(0.9, 3.4, GROUND), on(0.9, 4.0 + RUN + 0.6, ABOVE)));
    home.upper = Some((on(2.4, 4.0 + RUN + 0.6, ABOVE), on(2.4, 3.4, THIRD)));
    for n in 0..home.openings.len() {
        if home.openings[n].window {
            dresses_window(p, &mut home, n);
        }
    }
    // Lamps in the corridor, which is dim, as holes over one's head that let light down.
    p.roof(home);

    // Rooms of the whole storey first: by it the furniture is chosen.
    for (s, floor) in [GROUND, ABOVE, THIRD].into_iter().enumerate() {
        p.rooms.push((if s == 0 { Use::Office } else { Use::Lockers }, Area { lo, hi, y: floor }));
    }
    // Rails about the wells, on the sides one does not come from.
    let rail = |p: &mut Plan, a: [f32; 2], b: [f32; 2], y: f32| p.rail(f.at(a[0], a[1]), f.at(b[0], b[1]), y);
    for end in [false, true] {
        let m = |u: f32| if end { LONG - u } else { u };
        rail(p, [m(1.65), 4.0], [m(1.65), 4.0 + RUN], ABOVE);
        rail(p, [m(0.2), 4.0], [m(1.5), 4.0], ABOVE);
        rail(p, [m(3.15), 4.0], [m(3.15), 4.0 + RUN], THIRD);
        rail(p, [m(1.75), 4.0 + RUN], [m(3.05), 4.0 + RUN], THIRD);
        rail(p, [m(1.65), 4.0], [m(1.65), 4.0 + RUN], THIRD);
        // Mats on the landings, so that nothing is set down where one turns.
        for (v, y) in [([2.6, 4.0], GROUND), ([4.0 + RUN, 9.0], ABOVE), ([2.6, 4.0], THIRD)] {
            let u = [m(0.2), m(3.1)];
            let (lo, hi) = f.rect([u[0].min(u[1]), u[0].max(u[1])], v);
            p.stands(lo, hi, [y, y + 0.07], Solid::Floor, [62.0, 58.0, 54.0]);
        }
    }

    for (s, floor) in [GROUND, ABOVE, THIRD].into_iter().enumerate() {
        let s = s as u32;
        // The walls of the corridor, with a door to every room; the entrance hall is open to it in front.
        let doors: Vec<f32> = BAYS.iter().map(|b| (b[0] + b[1]) / 2.0 + if dice.below(2) == 0 { -1.8 } else { 1.8 }).collect();
        let mut doors = doors;
        let mut rear = doors.clone();
        if s == 0 {
            // Away from the well of the cellar stairs.
            rear[2] = (BAYS[2][0] + BAYS[2][1]) / 2.0 + 2.4;
        }
        if s == 0 {
            f.partition(p, floor, false, HALL_V[0], [5.0, BAYS[2][0]], &doors[..2]);
            f.partition(p, floor, false, HALL_V[0], [BAYS[2][1], 39.0], &doors[3..]);
        } else {
            f.partition(p, floor, false, HALL_V[0], [5.0, 39.0], &doors);
        }
        f.partition(p, floor, false, HALL_V[1], [5.0, 39.0], &rear);
        doors.truncate(4);
        // Frames about the doorways of the corridor, and the leaves that were left open, flat against the wall within.
        for (side, v) in [HALL_V[0], HALL_V[1]].into_iter().enumerate() {
            let within = if side == 0 { -1.0 } else { 1.0 };
            for (n, d) in (if side == 0 { &doors } else { &rear }).iter().enumerate() {
                if s == 0 && side == 0 && n == 2 {
                    continue;
                }
                for e in [d - 0.68, d + 0.6] {
                    f.put(p, [e, e + 0.08], [v - 0.11, v + 0.11], [floor, floor + 2.2], FRAME);
                }
                if (n + s as usize + side) % 3 != 0 {
                    let a = v + within * 0.1;
                    let b = v + within * 0.15;
                    f.put(p, [d + 0.7, d + 1.75], [a.min(b), a.max(b)], [floor + 0.02, floor + 2.1], [104.0, 98.0, 82.0]);
                }
            }
        }
        // Between the rooms, and towards the stairwells, each with a way through into the next.
        for u in [BAYS[0][0], BAYS[0][1], BAYS[1][1], BAYS[2][1], BAYS[3][1]] {
            let ways: &[f32] = if u == 5.0 || u == 39.0 { &[] } else { &[1.6] };
            f.partition(p, floor, true, u, [0.1, HALL_V[0]], ways);
            let ways: &[f32] = if u == 5.0 || u == 39.0 { &[] } else { &[11.4] };
            f.partition(p, floor, true, u, [HALL_V[1], DEEP - 0.1], ways);
        }
        // What stands in the rooms.
        for (n, bay) in BAYS.into_iter().chain(BAYS).enumerate() {
            let rear = n >= 4;
            if s == 0 && n == 2 {
                // The entrance hall: a board of keys, a desk of the guard and benches.
                f.put(p, [bay[0] + 0.5, bay[0] + 2.4], [0.5, 1.2], [floor, floor + 0.46], TABLE.map(|v| v * 0.8));
                continue;
            }
            if s == 0 && n == 6 {
                continue;
            }
            let what = room_of(s, n);
            let (from, way) = if rear { (DEEP - 0.14, -1.0) } else { (0.14, 1.0) };
            let cover = shade(dice, BLANKETS[(s as usize + n) % 3], 0.08);
            match what {
                Use::Lockers => {
                    // Iron beds, head to the outer wall, between the windows.
                    for u in [bay[0] + 0.75, bay[0] + 4.25, bay[1] - 0.75] {
                        f.bed(p, floor, u, from + way * 0.02, way, cover);
                        f.put(p, [u - 0.35, u + 0.35], if rear { [DEEP - 2.65, DEEP - 2.25] } else { [2.25, 2.65] }, [floor, floor + 0.36], OLIVE_DARK);
                    }
                    // A table with two stools between the rows.
                    let v = if rear { [9.2, 9.9] } else { [3.1, 3.8] };
                    f.put(p, [bay[0] + 5.2, bay[0] + 6.6], v, [floor, floor + 0.74], TABLE);
                    for u in [bay[0] + 4.7, bay[0] + 6.8] {
                        f.put(p, [u, u + 0.36], [v[0] + 0.15, v[0] + 0.51], [floor, floor + 0.45], [110.0, 90.0, 68.0]);
                    }
                    f.put(p, [bay[0] + 2.2, bay[0] + 2.9], if rear { [DEEP - 0.65, DEEP - 0.14] } else { [0.14, 0.65] }, [floor, floor + 0.8], OLIVE_DARK);
                }
                Use::Office => {
                    let u = bay[0] + 2.0 + dice.range_f32(0.0, 2.0);
                    f.put(p, [u, u + 1.6], if rear { [10.2, 11.0] } else { [1.9, 2.7] }, [floor, floor + 0.76], TABLE);
                    f.put(p, [u + 3.0, u + 4.4], if rear { [9.6, 10.3] } else { [2.6, 3.3] }, [floor, floor + 0.76], TABLE);
                    f.put(p, [u + 0.5, u + 1.0], if rear { [9.5, 10.0] } else { [3.0, 3.5] }, [floor, floor + 0.46], [70.0, 74.0, 76.0]);
                }
                Use::Canteen => {
                    for v in [2.3, 4.0] {
                        let v = if rear { DEEP - v - 0.8 } else { v };
                        f.put(p, [bay[0] + 1.2, bay[0] + 5.0], [v, v + 0.8], [floor, floor + 0.76], TABLE);
                        f.put(p, [bay[0] + 1.2, bay[0] + 5.0], [v - 0.35, v - 0.1], [floor, floor + 0.44], [112.0, 92.0, 70.0]);
                    }
                }
                Use::FirstAid => {
                    // A washroom: a row of basins under mirrors, stalls, tiles.
                    let wall = if rear { DEEP - 0.62 } else { 0.14 };
                    for k in 0..5 {
                        let u = bay[0] + 0.8 + 1.1 * k as f32;
                        f.put(p, [u, u + 0.7], [wall, wall + 0.48], [floor + 0.72, floor + 0.88], DIRTY_WHITE);
                        f.put(p, [u + 0.28, u + 0.42], [wall + 0.2, wall + 0.28], [floor, floor + 0.72], [150.0, 150.0, 146.0]);
                    }
                    for k in 0..3 {
                        let u = bay[0] + 1.6 + 1.3 * k as f32;
                        let v = if rear { [8.6, 10.2] } else { [2.6, 4.2] };
                        f.put(p, [u, u + 0.06], v, [floor + 0.15, floor + 2.0], [140.0, 156.0, 150.0]);
                    }
                }
                _ => {
                    let v = if rear { [9.9, 10.5] } else { [2.5, 3.1] };
                    f.put(p, [bay[0] + 1.4, bay[0] + 4.4], v, [floor, floor + 2.0], RACK);
                }
            }
            if dice.below(20) == 0 {
                let q = f.at(bay[0] + 7.0, if rear { 9.0 } else { 4.2 });
                p.floors.push(([q[0], floor, q[1]], what));
            }
        }
        // The corridor: lockers along it, a fire stand, and what somebody dropped.
        let mut u = 6.0 + dice.range_f32(0.0, 3.0);
        while u < 37.0 {
            if !doors.iter().any(|d| (d - u - 0.6).abs() < 1.6) && !(s == 0 && u > 21.0 && u < 31.0) {
                f.put(p, [u, u + 1.2], [HALL_V[0] + 0.08, HALL_V[0] + 0.52], [floor, floor + 1.8], OLIVE.map(|v| v * 1.15));
                for k in 1..3 {
                    f.put(p, [u + 0.4 * k as f32 - 0.01, u + 0.4 * k as f32 + 0.01], [HALL_V[0] + 0.52, HALL_V[0] + 0.53], [floor + 0.1, floor + 1.75], TYRE);
                }
            }
            u += 5.5;
        }
        let q = f.at(dice.range_f32(10.0, 34.0), 6.5);
        if s == 1 {
            p.floors.push(([q[0], floor, q[1]], Use::Passage));
        }
        // What is to be searched stands against the outer walls between windows.
        for (n, bay) in BAYS.into_iter().chain(BAYS).enumerate() {
            let rear = n >= 4;
            if (n + s as usize * 3 + f.long) % 4 == 1 && !(s == 0 && (n == 2 || n == 6)) {
                let what = room_of(s, n);
                let q = f.at(bay[0] + 2.6, if rear { DEEP - 0.1 } else { 0.1 });
                let side = if rear { front } else { back };
                p.chest(what.furniture(), q, side, floor, what);
            }
        }
    }
    // The roof: a parapet, vents, a tank on legs and the head of a ladder.
    let top = GROUND + 3.0 * STOREY;
    for (u, v) in [([-0.1, LONG + 0.1], [-0.1, 0.2]), ([-0.1, LONG + 0.1], [DEEP - 0.2, DEEP + 0.1]), ([-0.1, 0.2], [0.2, DEEP - 0.2]), ([LONG - 0.2, LONG + 0.1], [0.2, DEEP - 0.2])] {
        let (lo, hi) = f.rect(u, v);
        p.stands(lo, hi, [top - 0.02, top + 0.55], Solid::Wall, [110.0, 100.0, 90.0]);
        p.stands([lo[0] - 0.05, lo[1] - 0.05], [hi[0] + 0.05, hi[1] + 0.05], [top + 0.55, top + 0.64], Solid::Wall, SILL);
    }
    for k in 0..4 {
        let u = 7.0 + 9.0 * k as f32 + dice.range_f32(-1.0, 1.0);
        f.put(p, [u, u + 0.9], [5.5, 6.4], [top, top + 0.9], BRICK);
        f.put(p, [u - 0.05, u + 0.95], [5.45, 6.45], [top + 0.9, top + 1.0], [70.0, 66.0, 60.0]);
    }
    let u = 18.0 + dice.range_f32(0.0, 14.0);
    for (du, dv) in [(0.0, 0.0), (2.4, 0.0), (0.0, 2.4), (2.4, 2.4)] {
        f.put(p, [u + du, u + du + 0.15], [2.0 + dv, 2.15 + dv], [top, top + 1.2], RUST);
    }
    f.put(p, [u - 0.1, u + 2.65], [1.9, 4.65], [top + 1.2, top + 2.6], [118.0, 104.0, 88.0]);
    // A dark plinth, and a band of concrete at each floor: they give the long front its measure.
    for (v, out) in [([-0.17, -0.1], true), ([DEEP + 0.1, DEEP + 0.17], false)] {
        let door = (BAYS[2][0] + BAYS[2][1]) / 2.0;
        let spans: &[[f32; 2]] = if out { &[[-0.1, door - 0.8], [door + 0.8, LONG + 0.1]] } else { &[[-0.1, 1.7], [3.3, LONG - 3.3], [LONG - 1.7, LONG + 0.1]] };
        for u in spans {
            f.put(p, *u, v, [GROUND, GROUND + 0.55], [96.0, 88.0, 80.0]);
        }
        for y in [ABOVE, THIRD] {
            f.put(p, [-0.15, LONG + 0.15], v, [y - 0.14, y + 0.02], SILL);
        }
    }
    // Lamps: along the corridor, one in every room and in both stairwells. One in three is dead.
    for (s, floor) in [GROUND, ABOVE, THIRD].into_iter().enumerate() {
        for (k, u) in [9.5, 17.5, 26.5, 34.5].into_iter().enumerate() {
            hang(p, f.at(u, 6.5), floor, true, f.long == 0, (k + s) % 3 != 1);
        }
        for (n, bay) in BAYS.into_iter().enumerate() {
            let mid = (bay[0] + bay[1]) / 2.0;
            for (rear, v) in [2.7, 10.3].into_iter().enumerate() {
                hang(p, f.at(mid, v), floor, (n + s) % 2 == 0, f.long == 0, dice.below(3) > 0 || (rear == 1 && s == 0 && n == 2));
            }
        }
        for u in [2.5, LONG - 2.5] {
            hang(p, f.at(u, 10.0), floor, false, false, dice.below(3) > 0);
        }
    }
    // A canopy over the way in, on two posts, with a step.
    let mid = (BAYS[2][0] + BAYS[2][1]) / 2.0;
    f.put(p, [mid - 2.0, mid + 2.0], [-1.8, 0.0], [GROUND + 2.75, GROUND + 2.92], [92.0, 88.0, 80.0]);
    for u in [mid - 1.9, mid + 1.75] {
        f.put(p, [u, u + 0.15], [-1.7, -1.55], [GROUND, GROUND + 2.75], STEEL);
    }
    let (lo, hi) = f.rect([mid - 1.9, mid + 1.9], [-1.5, -0.1]);
    p.stands(lo, hi, [GROUND, GROUND + 0.12], Solid::Floor, maps::CONCRETE);
    // Drain pipes at the corners and between.
    for u in [0.4, 13.5, 30.5, LONG - 0.5] {
        f.put(p, [u, u + 0.12], [-0.24, -0.1], [GROUND, top], [92.0, 98.0, 100.0]);
        f.put(p, [u, u + 0.12], [DEEP + 0.1, DEEP + 0.24], [GROUND, top], [92.0, 98.0, 100.0]);
    }
}

// ---------------------------------------------------------------- the bunkers

/// A wall of a bunker inside it: concrete, with gaps of 1.4 m, and a stripe.
fn thick(p: &mut Plan, across: usize, at: f32, span: [f32; 2], gaps: &[f32]) {
    let mut from = span[0];
    let mut holes = gaps.to_vec();
    holes.sort_by(f32::total_cmp);
    let wall = |p: &mut Plan, a: f32, b: f32, y: [f32; 2], c: C| {
        if b - a < 0.05 {
            return;
        }
        let (mut lo, mut hi) = ([at - 0.15; 2], [at + 0.15; 2]);
        (lo[1 - across], hi[1 - across]) = (a, b);
        p.stands(lo, hi, [UNDER + y[0], UNDER + y[1]], Solid::Wall, c);
    };
    for g in holes.iter().copied().chain([f32::INFINITY]) {
        let end = (g - 0.7).min(span[1]);
        wall(p, from, end, [0.0, 1.0], [96.0, 98.0, 92.0]);
        wall(p, from, end, [1.0, 1.15], [150.0, 120.0, 60.0]);
        wall(p, from, end, [1.15, HIGH], [128.0, 126.0, 118.0]);
        if g.is_finite() {
            wall(p, g - 0.7, g + 0.7, [2.3, HIGH], [128.0, 126.0, 118.0]);
        }
        from = g + 0.7;
    }
}

/// A house of the bunkers, with a dim ceiling: its floor is the land.
/// `stair`: a flight up to the ground in it: its foot, the axis along which it climbs, and which way.
fn cave(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], gaps: &[(u32, usize, Gap)], lamps: &[[f32; 2]], stair: Option<([f32; 2], usize, f32)>) {
    let home = p.walls(&Room { lo, hi, floor: CELLAR, storeys: 1, works: Works::Dim, gaps });
    // No slab for its floor: the land is as low. A slab there is drawn over the ground above where that ground is laid in pieces.
    if let Some((foot, axis, way)) = stair {
        p.flight(foot, axis, way, 1.0, UNDER, None);
    }
    // The walls of a house end a little under the slab of the ground: a beam closes what is left.
    for (a, b) in [(lo, [hi[0], lo[1] + 0.12]), ([lo[0], hi[1] - 0.12], hi), (lo, [lo[0] + 0.12, hi[1]]), ([hi[0] - 0.12, lo[1]], hi)] {
        p.stands(a, b, [CELLAR + HIGH - 0.04, GROUND - SLAB + 0.02], Solid::Wall, [70.0, 70.0, 66.0]);
    }
    // A few lamps, some of them dead.
    for (n, l) in lamps.iter().enumerate() {
        hang(p, *l, UNDER, n % 2 == 0, hi[0] - lo[0] > hi[1] - lo[1], n % 3 != 2);
    }
    p.solid([lo[0], lo[1]], [lo[0] + 0.3, hi[1]], [UNDER + HIGH - 0.15, UNDER + HIGH], Solid::Roof);
    p.houses.push(home);
}

const MAIN: [[f32; 2]; 2] = [[94.0, 114.0], [170.0, 150.0]];
/// The corridors from the bunker under the four barracks, and what comes of them: house by house.
const ARM_X: [f32; 2] = [130.0, 134.4];
const ARM_Z: [f32; 2] = [130.0, 134.0];

fn bunkers(p: &mut Plan, dice: &mut Rng, barracks: [Frame; 4]) {
    let [lo, hi] = MAIN;
    let (az, ax) = (amid((ARM_Z[0] + ARM_Z[1]) / 2.0), amid((ARM_X[0] + ARM_X[1]) / 2.0));
    let hole = |c: f32| Gap::Hole(c - 1.3, c + 1.3, 0.0, 2.6);
    // The arms first: south, north, west and east to the barracks, in each the stairs that come up in one of them.
    let arms = [
        ([ARM_X[0], 80.4], [ARM_X[1], lo[1] - 0.2], 0usize, hole(ax), [[ax, 98.0], [ax, 110.0]]),
        ([ARM_X[0], hi[1] + 0.2], [ARM_X[1], 184.6], 2, hole(ax), [[ax, 158.0], [ax, 170.0]]),
        ([74.4, ARM_Z[0]], [lo[0] - 0.2, ARM_Z[1]], 1, hole(az), [[80.0, az], [88.0, az]]),
        ([hi[0] + 0.2, ARM_Z[0]], [189.6, ARM_Z[1]], 3, hole(az), [[176.0, az], [184.0, az]]),
    ];
    for (f, (a, b, side, gap, lamps)) in barracks.into_iter().zip(arms) {
        cave(p, a, b, &[(0, side, gap)], &lamps, Some((f.at(CELLAR_U, CELLAR_HEAD - RUN), 1 - f.long, f.dir)));
    }
    // The strongroom, behind a locked door off the north wall.
    let door = 108.0;
    cave(p, [102.0, hi[1] + 0.2], [114.0, hi[1] + 8.2], &[(0, 2, Gap::Door(door))], &[[108.0, hi[1] + 4.0]], None);
    p.locks.push(([amid(door), UNDER, hi[1] + 0.2], STRONG_KEY));
    // The sally port: a tunnel to the south from the south-west corner, and its steel door.
    cave(p, [96.0, 100.0], [100.0, lo[1] - 0.2], &[(0, 0, hole(amid(98.0)))], &[[98.0, 106.0]], None);
    let gaps = [(0, 3, hole(az)), (0, 1, hole(az)), (0, 2, hole(ax)), (0, 0, hole(ax)), (0, 0, Gap::Hole(door - 0.9, door + 0.9, 0.0, 2.4)), (0, 2, hole(amid(98.0)))];
    // Over the corridor every dozen metres, and one or two in each room.
    let mut lamps = vec![[100.0, az], [112.0, az], [ax, az], [146.0, az], [160.0, az]];
    lamps.extend([[100.0, 121.0], [112.0, 121.0], [125.0, 121.0], [140.0, 121.0], [158.0, 121.0], [104.0, 142.0], [123.0, 142.0], [140.0, 142.0], [152.0, 142.0], [164.0, 142.0]]);
    cave(p, lo, hi, &gaps, &lamps, None);
    p.rooms.push((Use::Passage, Area { lo: [lo[0], ARM_Z[0]], hi: [hi[0], ARM_Z[1]], y: UNDER }));
    for (what, a, b) in [
        (Use::Pumps, [94.0, 134.0], [116.0, 150.0]), (Use::Stores, [146.0, 134.0], [170.0, 150.0]), (Use::Office, [94.0, 114.0], [120.0, 130.0]), (Use::Lockers, [134.0, 114.0], [170.0, 130.0]),
        (Use::Strongroom, [102.0, 150.2], [114.0, 158.2]), (Use::Workshop, [116.0, 134.0], [130.0, 150.0]), (Use::Hall, [134.0, 134.0], [146.0, 150.0]), (Use::Stores, [120.0, 114.0], [130.0, 130.0]),
    ] {
        p.rooms.push((what, Area { lo: a, hi: b, y: UNDER }));
    }
    p.rooms.push((Use::Passage, Area { lo: [ARM_X[0], 80.4], hi: [ARM_X[1], MAIN[0][1]], y: UNDER }));

    // The walls of the rooms along the corridor, and between them.
    thick(p, 1, ARM_Z[0] - 0.15, [lo[0], ARM_X[0] - 0.15], &[102.0, 124.0]);
    thick(p, 1, ARM_Z[0] - 0.15, [ARM_X[1] + 0.15, hi[0]], &[140.0, 160.0]);
    thick(p, 1, ARM_Z[1] + 0.15, [lo[0], ARM_X[0] - 0.15], &[108.0, 122.0]);
    thick(p, 1, ARM_Z[1] + 0.15, [ARM_X[1] + 0.15, hi[0]], &[140.0, 156.0]);
    thick(p, 0, ARM_X[0] - 0.15, [lo[1], ARM_Z[0]], &[120.0]);
    thick(p, 0, ARM_X[1] + 0.15, [lo[1], ARM_Z[0]], &[124.0]);
    thick(p, 0, ARM_X[0] - 0.15, [ARM_Z[1], hi[1]], &[144.0]);
    thick(p, 0, ARM_X[1] + 0.15, [ARM_Z[1], hi[1]], &[138.0]);
    thick(p, 0, 116.0, [ARM_Z[1] + 0.3, hi[1]], &[146.0]);
    thick(p, 0, 120.0, [lo[1], ARM_Z[0] - 0.3], &[118.0]);
    thick(p, 0, 146.0, [ARM_Z[1] + 0.3, hi[1]], &[146.0]);

    // Pump room: tanks, pumps on bases, pipes under the ceiling.
    let g = |p: &mut Plan, x: [f32; 2], z: [f32; 2], y: [f32; 2], c: C| p.stands([x[0], z[0]], [x[1], z[1]], [UNDER + y[0], UNDER + y[1]], Solid::Wall, c);
    for k in 0..3 {
        // Clear of the door to the strongroom, which is east of them.
        let x = 95.5 + 4.0 * k as f32;
        g(p, [x, x + 2.4], [145.0, 148.6], [0.0, 2.2], PRESS[1]);
        g(p, [x + 0.2, x + 2.2], [145.2, 148.4], [2.2, 2.35], PRESS[1].map(|v| v * 0.8));
        g(p, [x + 0.3, x + 1.7], [138.6, 139.8], [0.0, 0.35], maps::CONCRETE);
        g(p, [x + 0.5, x + 1.5], [138.8, 139.6], [0.35, 0.95], PRESS[k]);
        g(p, [x + 1.0, x + 1.16], [139.6, 145.0], [0.9, 1.06], RUST);
        g(p, [x + 1.0, x + 1.16], [139.2, 145.0], [2.5, 2.66], [132.0, 132.0, 126.0]);
    }
    g(p, [94.3, 116.0], [141.9, 142.15], [2.6, 2.85], RUST);
    // The ammunition store: racks of boxes in rows.
    for z in [138.0, 141.4, 144.8] {
        for x in [148.5, 154.5, 161.0] {
            let w = 4.2;
            for y in [0.0, 0.7, 1.4] {
                g(p, [x, x + w], [z, z + 0.7], [y + 0.5, y + 0.56], RACK);
                for k in 0..5 {
                    if dice.below(6) > 0 {
                        let a = x + 0.15 + 0.8 * k as f32;
                        g(p, [a, a + 0.65], [z + 0.06, z + 0.62], [y + if y == 0.0 { 0.0 } else { -0.14 }, y + 0.38], shade(dice, OLIVE, 0.2));
                    }
                }
            }
            for a in [x, x + w - 0.08] {
                g(p, [a, a + 0.08], [z, z + 0.7], [0.0, 2.1], RACK.map(|v| v * 0.8));
            }
        }
    }
    // Command room: a map table, desks with sets, a board on the wall.
    g(p, [102.0, 106.0], [120.0, 122.6], [0.0, 0.82], [86.0, 70.0, 52.0]);
    g(p, [102.15, 105.85], [120.15, 122.45], [0.82, 0.84], [150.0, 158.0, 120.0]);
    for x in [96.0, 110.0, 114.0] {
        p.stands([x, 114.3], [x + 1.8, 115.1], [UNDER, UNDER + 0.76], Solid::Wall, TABLE);
        g(p, [x + 0.4, x + 1.2], [114.35, 114.75], [0.76, 1.15], [70.0, 76.0, 62.0]);
    }
    g(p, [94.15, 94.3], [117.0, 125.0], [0.9, 2.3], [62.0, 74.0, 66.0]);
    for z in [118.0, 120.4, 122.8] {
        g(p, [94.3, 94.34], [z, z + 1.6], [1.15 + 0.2 * (z % 2.0), 1.9], [150.0, 150.0, 128.0]);
    }
    // Sleeping shelter: bunks of two.
    for x in [143.0, 148.0, 153.0, 158.0, 163.0] {
        for (y, c) in [(0.3, BLANKETS[0]), (1.4, BLANKETS[1])] {
            g(p, [x, x + 0.9], [114.3, 116.3], [y, y + 0.14], c);
        }
        for a in [x - 0.04, x + 0.9] {
            g(p, [a, a + 0.05], [116.3, 116.36], [0.0, 1.9], [54.0, 56.0, 58.0]);
            g(p, [a, a + 0.05], [114.3, 114.36], [0.0, 1.9], [54.0, 56.0, 58.0]);
        }
    }
    // The hall of stores in the middle: pallets with their loads, drums, a hand cart.
    for (x, z) in [(136.0, 137.0), (139.5, 137.0), (143.0, 137.5), (136.5, 147.5), (143.5, 147.0)] {
        g(p, [x, x + 1.2], [z, z + 1.0], [0.0, 0.14], [128.0, 104.0, 74.0]);
        let high = dice.range_f32(0.5, 1.3);
        let c = if dice.below(2) == 0 { OLIVE } else { [140.0, 116.0, 82.0] };
        let c = shade(dice, c, 0.1);
        g(p, [x + 0.05, x + 1.15], [z + 0.05, z + 0.95], [0.14, 0.14 + high], c);
        g(p, [x + 0.03, x + 1.17], [z + 0.45, z + 0.55], [0.14, 0.16 + high], [60.0, 52.0, 40.0]);
    }
    for (k, (x, z)) in [(137.0, 142.5), (137.7, 142.6), (137.3, 143.2), (144.2, 141.5), (144.3, 142.2)].into_iter().enumerate() {
        let s = lot(dice);
        thing_on(p, Out::Barrel { c: [[60.0, 84.0, 110.0], [128.0, 62.0, 40.0]][k % 2] }, [x, z], UNDER, s % 4);
    }
    // Lockers of the shelter along its far wall, benches, and crates of masks.
    for k in 0..14 {
        let x = 137.0 + 0.62 * k as f32 + if k > 6 { 12.0 } else { 0.0 };
        let c = shade(dice, [84.0, 100.0, 108.0], 0.1);
        g(p, [x, x + 0.58], [129.2, 129.7], [0.0, 1.85], c);
        g(p, [x + 0.22, x + 0.36], [129.17, 129.2], [1.45, 1.6], TYRE);
    }
    for x in [139.0, 152.0, 160.0] {
        p.stands([x, 121.5], [x + 2.6, 122.3], [UNDER, UNDER + 0.76], Solid::Wall, TABLE);
        for z in [120.9, 122.6] {
            g(p, [x + 0.1, x + 2.5], [z, z + 0.3], [0.0, 0.45], [110.0, 90.0, 68.0]);
        }
    }
    // The store by the command room: stacks of sacks and of cases.
    for (x, z) in [(122.0, 119.0), (125.5, 119.0), (122.0, 124.5), (126.0, 125.0)] {
        for k in 0..3 {
            let inset = 0.12 * k as f32;
            g(p, [x + inset, x + 1.9 - inset], [z + inset, z + 1.1 - inset], [0.3 * k as f32, 0.3 * k as f32 + 0.28], shade(dice, [138.0, 122.0, 90.0], 0.14));
        }
    }
    // The shop: a lathe, a drill on its column, steel in a rack.
    g(p, [123.0, 126.2], [139.0, 139.9], [0.0, 0.85], PRESS[0]);
    g(p, [123.1, 123.9], [139.05, 139.85], [0.85, 1.35], PRESS[0].map(|v| v * 0.85));
    g(p, [124.1, 125.9], [139.35, 139.55], [1.05, 1.17], STEEL);
    g(p, [127.5, 127.7], [143.0, 143.2], [0.0, 1.8], STEEL);
    g(p, [127.2, 128.0], [142.8, 143.5], [1.55, 2.0], PRESS[2]);
    for k in 0..4 {
        g(p, [117.0, 117.6], [139.0, 142.5], [0.35 + 0.4 * k as f32, 0.41 + 0.4 * k as f32], RUST);
    }
    // The shop below and the generator.
    g(p, [118.0, 121.0], [147.4, 148.8], [0.0, 1.6], [110.0, 104.0, 60.0]);
    g(p, [118.3, 120.6], [147.2, 147.4], [0.4, 1.4], TYRE);
    g(p, [124.5, 128.5], [148.7, 149.6], [0.0, 0.9], TABLE.map(|v| v * 0.9));
    // Pipes and cables along the corridor ceiling, and a pilaster now and then.
    g(p, [74.6, 189.4], [ARM_Z[0] + 0.15, ARM_Z[0] + 0.35], [2.5, 2.7], [132.0, 132.0, 126.0]);
    g(p, [74.6, 189.4], [ARM_Z[0] + 0.45, ARM_Z[0] + 0.55], [2.75, 2.85], TYRE);
    for x in [98.0, 112.0, 142.0, 154.0, 166.0] {
        g(p, [x, x + 0.5], [ARM_Z[0], ARM_Z[0] + 0.14], [0.0, HIGH], maps::CONCRETE);
        g(p, [x, x + 0.5], [ARM_Z[1] - 0.14, ARM_Z[1]], [0.0, HIGH], maps::CONCRETE);
        g(p, [x + 0.1, x + 0.4], [ARM_Z[1] - 0.22, ARM_Z[1] - 0.14], [2.0, 2.16], [236.0, 200.0, 120.0]);
    }
    for (x, z, what, side) in [(94.1, 137.0, Use::Pumps, 1usize), (169.9, 147.0, Use::Stores, 3), (150.0, 149.9, Use::Stores, 2), (165.0, 149.9, Use::Stores, 2), (99.0, 114.1, Use::Office, 0), (94.1, 127.0, Use::Office, 1), (169.9, 120.0, Use::Lockers, 3), (137.0, 114.1, Use::Lockers, 0), (122.0, 114.1, Use::Stores, 0), (112.0, 158.1, Use::Strongroom, 2), (104.0, 158.1, Use::Strongroom, 2), (102.1, 154.0, Use::Strongroom, 1), (113.9, 154.0, Use::Strongroom, 3), (127.0, 134.5, Use::Workshop, 0), (136.0, 149.9, Use::Hall, 2)] {
        p.chest(what.furniture(), [x, z], side, UNDER, what);
    }
    // The furniture knows doors, but not the plain holes by which the houses of the bunkers open into one another: a mat of rubber before each keeps it off.
    let holes = [(door, hi[1] - 0.8, 0), (door, hi[1] + 1.0, 0), (amid(98.0), lo[1] + 0.8, 0), (ax, lo[1] + 0.8, 0), (ax, hi[1] - 0.8, 0), (lo[0] + 0.8, az, 1), (hi[0] - 0.8, az, 1)];
    for (x, z, turned) in holes {
        let (w, d) = if turned == 0 { (0.9, 0.75) } else { (0.75, 0.9) };
        p.stands([x - w, z - d], [x + w, z + d], [UNDER - 0.01, UNDER + 0.07], Solid::Floor, [52.0, 50.0, 46.0]);
    }
    for (x, z, what) in [(100.0, 137.0, Use::Pumps), (158.0, 147.6, Use::Stores), (110.0, 126.0, Use::Office), (152.0, 122.0, Use::Lockers), (108.0, 154.0, Use::Strongroom), (ax, 104.0, Use::Passage), (ax, 166.0, Use::Passage)] {
        p.floors.push(([x, UNDER, z], what));
    }
}

// ---------------------------------------------------------------- the hill

const RADAR_X: [f32; 2] = [48.0, 72.0];
const RADAR_Z: [f32; 2] = [206.0, 230.0];

/// The radar on the hill: a platform of concrete that the slopes bury to the waist, stairs up to it out of the grass, a low house and a dome.
fn radar(p: &mut Plan, dice: &mut Rng) {
    let (x, z) = (RADAR_X, RADAR_Z);
    p.stands([x[0], z[0]], [x[1], z[1]], [GROUND - 1.0, CROWN], Solid::Floor, maps::CONCRETE);
    // Stairs from the foot of the hill: those low down lie in it.
    let steps = 22;
    for n in 0..steps {
        let y = CROWN - (steps - n) as f32 * (CROWN - GROUND) / steps as f32 + (CROWN - GROUND) / steps as f32;
        let a = z[0] - (steps - n) as f32 * TREAD;
        p.stands([55.0, a], [59.0, a + TREAD], [GROUND - 0.5, y], Solid::Floor, [140.0, 136.0, 126.0]);
        let b = x[1] + (steps - n - 1) as f32 * TREAD;
        p.stands([b, 214.0], [b + TREAD, 217.0], [GROUND - 0.5, y], Solid::Floor, [140.0, 136.0, 126.0]);
        if n % 3 == 0 {
            for sx in [54.9, 59.05] {
                p.stands([sx, a + 0.1], [sx + 0.05, a + 0.16], [y, y + 1.0], Solid::Wall, STEEL);
                p.stands([sx, a], [sx + 0.05, a + TREAD * 3.0], [y + 0.95, y + 1.0], Solid::Wall, [196.0, 160.0, 60.0]);
            }
        }
    }
    p.rail([x[0] + 0.1, z[0] + 0.1], [54.6, z[0] + 0.1], CROWN);
    p.rail([59.4, z[0] + 0.1], [x[1] - 0.1, z[0] + 0.1], CROWN);
    p.rail([x[0] + 0.1, z[1] - 0.1], [x[1] - 0.1, z[1] - 0.1], CROWN);
    p.rail([x[0] + 0.1, z[0] + 0.1], [x[0] + 0.1, z[1] - 0.1], CROWN);
    p.rail([x[1] - 0.1, z[0] + 0.1], [x[1] - 0.1, 213.6], CROWN);
    p.rail([x[1] - 0.1, 217.4], [x[1] - 0.1, z[1] - 0.1], CROWN);
    // Two domes on their drums, and floodlights at the head of the stairs.
    for at in [[54.0, 224.0], [54.0, 213.0]] {
        let seed = lot(dice);
        p.things.push(Out::RadarDome { seed }.stands(at, Some(CROWN), 0));
    }
    p.things.push(Out::FloodLight { lit: false }.stands([53.0, 207.0], Some(CROWN), 2));
    p.things.push(Out::Cabinet { seed: lot(dice) }.stands([60.5, 228.0], Some(CROWN), 0));
    p.things.push(Out::FloodLight { lit: true }.stands([70.5, 207.0], Some(CROWN), 2));
    // The low house beside it: the room of the sets.
    let (lo, hi) = ([62.0, 209.0], [70.0, 225.0]);
    let gaps = [(0, 3, Gap::Door(213.0)), (0, 2, Gap::Window(66.0)), (0, 1, Gap::Window(212.0)), (0, 1, Gap::Window(222.0)), (0, 3, Gap::Window(220.0))];
    let mut home = p.walls(&Room { lo, hi, floor: CROWN, storeys: 1, works: Works::Lit, gaps: &gaps });
    for n in 0..home.openings.len() {
        if home.openings[n].window {
            dresses_window(p, &mut home, n);
        }
    }
    p.roof(home);
    p.rooms.push((Use::Office, Area { lo, hi, y: CROWN }));
    for z in [213.0, 221.0] {
        hang(p, [66.0, z], CROWN, true, false, z < 215.0);
    }
    let top = CROWN + STOREY;
    p.stands([lo[0] - 0.4, lo[1] - 0.4], [hi[0] + 0.4, lo[1] + 0.1], [top, top + 0.25], Solid::Wall, SILL);
    p.stands([64.0, 216.0], [66.0, 219.0], [top, top + 0.8], Solid::Wall, [110.0, 112.0, 108.0]);
    // A mast with its arms, and a dish on a post.
    p.stands([68.4, 222.4], [68.6, 222.6], [top, top + 9.0], Solid::Wall, STEEL);
    for (y, w) in [(4.0, 1.4), (6.0, 1.1), (8.0, 0.8)] {
        p.stands([68.5 - w, 222.45], [68.5 + w, 222.55], [top + y, top + y + 0.1], Solid::Wall, STEEL);
    }
    thing_on(p, Out::Crates { seed: lot(dice) }, [50.0, 207.6], CROWN, 0);
    for (q, what, side) in [([63.0, 224.9], Use::Office, 2usize), ([69.9, 217.0], Use::Office, 3), ([69.9, 209.9], Use::Stores, 3)] {
        p.chest(what.furniture(), q, side, CROWN, what);
    }
    p.floors.push(([52.0, CROWN, 214.0], Use::Office));
}

// ---------------------------------------------------------------- the rest

/// A house of one storey with its floor, windows dressed, and a roof with a lip.
fn hut(p: &mut Plan, dice: &mut Rng, lo: [f32; 2], hi: [f32; 2], works: Works, gaps: &[(u32, usize, Gap)], what: Use) {
    let mut home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 1, works, gaps });
    p.solid(lo, hi, [GROUND - SLAB, GROUND], Solid::Floor);
    for n in 0..home.openings.len() {
        if home.openings[n].window {
            dresses_window(p, &mut home, n);
        }
    }
    p.roof(home);
    p.rooms.push((what, Area { lo, hi, y: GROUND }));
    let many = ((hi[0] - lo[0]) / 9.0).ceil() as u32;
    for k in 0..many {
        let x = lo[0] + (hi[0] - lo[0]) * (k as f32 + 0.5) / many as f32;
        hang(p, [x, (lo[1] + hi[1]) / 2.0], GROUND, works == Works::Lit, true, k % 3 != 1 || works == Works::Dim);
    }
    let top = GROUND + STOREY;
    let c = shade(dice, [96.0, 88.0, 78.0], 0.1);
    for (a, b) in [([lo[0] - 0.35, lo[1] - 0.35], [hi[0] + 0.35, lo[1] + 0.05]), ([lo[0] - 0.35, hi[1] - 0.05], [hi[0] + 0.35, hi[1] + 0.35]), ([lo[0] - 0.35, lo[1]], [lo[0] + 0.05, hi[1]]), ([hi[0] - 0.05, lo[1]], [hi[0] + 0.35, hi[1]])] {
        p.stands(a, b, [top - 0.02, top + 0.22], Solid::Wall, c);
    }
    for k in 0..1 + ((hi[0] - lo[0]) / 9.0) as u32 {
        let x = lo[0] + 2.0 + 8.0 * k as f32;
        p.stands([x, lo[1] + 1.5], [x + 0.6, lo[1] + 2.1], [top, top + 0.9], Solid::Wall, [110.0, 110.0, 106.0]);
    }
}

/// The garages: five bays open to the park, a lorry or a car in some, benches along the back.
fn garages(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = ([32.0, 30.0], [72.0, 42.0]);
    let mut gaps: Vec<(u32, usize, Gap)> = (0..5).map(|k| (0, 0, Gap::Hole(33.0 + 8.0 * k as f32, 39.0 + 8.0 * k as f32, 0.0, 2.85))).collect();
    gaps.push((0, 1, Gap::Door(36.0)));
    gaps.push((0, 3, Gap::Door(36.0)));
    for k in 0..5 {
        gaps.push((0, 2, Gap::Window(36.0 + 8.0 * k as f32)));
    }
    hut(p, dice, lo, hi, Works::Lit, &gaps, Use::Workshop);
    let full = dice.below(5);
    for k in 0..5 {
        let x = 36.0 + 8.0 * k as f32;
        if (k + full) % 5 < 2 {
            lorry(p, dice, [x, 36.8], 1);
        } else {
            bx(p, [x - 2.6, x - 0.6], [30.3, 31.2], [0.0, 0.86], TABLE);
            bx(p, [x - 2.4, x - 2.1], [30.35, 30.8], [0.86, 1.12], RUST);
            bx(p, [x + 0.6, x + 2.6], [30.3, 30.9], [0.0, 1.9], RACK);
            let z = 33.0 + dice.range_f32(0.0, 3.0);
            clutter(p, dice, [x - 1.6, z]);
            let s = lot(dice);
            thing(p, if s % 2 == 0 { Out::Jerrycans { seed: s } } else { Out::Tyres { seed: s } }, [x + 1.6, 36.4], s % 4);
        }
        // Number boards and doors hung back beside the bays.
        bx(p, [x - 3.6, x - 3.0], [42.12, 42.2], [0.0, 2.85], [92.0, 104.0, 88.0]);
        bx(p, [x - 0.4, x + 0.4], [42.1, 42.16], [2.9, 3.1], DIRTY_WHITE);
    }
    for (x, what) in [(39.0, Use::Workshop), (55.0, Use::Workshop), (68.0, Use::Stores)] {
        p.chest(what.furniture(), [x, 30.1], 0, GROUND, what);
        p.floors.push(([x + 1.5, GROUND, 38.0], what));
    }
}

/// Vehicles, fences and things of the park, each at its place: kept in one table so that they can be changed for better ones.
fn park(p: &mut Plan, dice: &mut Rng) {
    for (x, z, q) in [(40.0, 56.0, 1u32), (46.0, 56.5, 1), (52.0, 55.5, 1), (84.0, 58.0, 3)] {
        lorry(p, dice, [x, z], q);
    }
    for (x, z) in [(66.0, 58.0), (72.5, 59.0)] {
        let (c, state, s) = (olive(dice), state(dice), lot(dice));
        thing(p, Out::Tank { c, state, seed: s }, [x, z], 1);
    }
    let (c, s) = (olive(dice), lot(dice));
    thing(p, Out::Carrier { c, state: State::Whole, seed: s }, [78.0, 70.0], 0);
    // Two cars that never left.
    for (x, z, body) in [(56.0, 71.0, Body::Saloon), (48.0, 72.0, Body::Van)] {
        let s = lot(dice);
        thing(p, Out::Car { body, c: car_colour(s), state: State::Wrecked, seed: s }, [x, z], 0);
    }
    let s = lot(dice);
    thing(p, Out::CamoNet { seed: s }, [84.0, 70.0], 1);
    thing(p, Out::Skip { c: [128.0, 96.0, 50.0], seed: s + 1 }, [88.5, 50.0], 1);
    thing(p, Out::Container { long: false, c: [96.0, 104.0, 80.0], open: true, seed: s + 2 }, [76.0, 47.0], 0);
    thing(p, Out::Beams { seed: s + 3 }, [40.0, 70.0], 0);
    thing(p, Out::PipeStack { seed: s + 4 }, [62.0, 75.0], 0);
    thing(p, Out::FloodLight { lit: false }, [90.0, 76.0], 2);
    // The petrol pumps under their roof.
    for x in [30.0, 36.0] {
        bx(p, [x, x + 0.25], [68.0, 68.25], [0.0, 3.4], STEEL);
        bx(p, [x, x + 0.25], [73.75, 74.0], [0.0, 3.4], STEEL);
    }
    bx(p, [29.0, 37.5], [67.0, 75.0], [3.4, 3.65], [150.0, 140.0, 120.0]);
    bx(p, [29.0, 37.5], [66.9, 67.0], [3.3, 3.75], RED);
    bx(p, [31.0, 35.0], [70.0, 72.0], [0.0, 0.16], maps::CONCRETE);
    for x in [31.6, 33.8] {
        bx(p, [x, x + 0.5], [70.75, 71.25], [0.16, 1.45], RED);
        bx(p, [x + 0.04, x + 0.46], [70.72, 70.76], [1.0, 1.35], DIRTY_WHITE);
        bx(p, [x - 0.03, x + 0.53], [70.72, 71.28], [1.45, 1.55], TYRE);
    }
    // Tanks of fuel on their saddles.
    for x in [78.0, 86.0] {
        let s = lot(dice);
        thing(p, Out::GasTank { c: [126.0, 128.0, 118.0], seed: s }, [x, 31.0], 0);
    }
    // Painted bays.
    for k in 0..8 {
        let x = 37.0 + 5.0 * k as f32 + if k > 3 { 2.0 } else { 0.0 };
        p.stands([x, 51.0], [x + 0.12, 61.0], [GROUND, GROUND + 0.012], Solid::Floor, [196.0, 192.0, 178.0]);
    }
    for k in 0..26 {
        let at = [[30.0, 47.0], [74.5, 31.0], [89.0, 47.0], [30.0, 62.0], [56.0, 70.0], [88.0, 72.0], [44.0, 70.0], [73.0, 46.0]][k % 8];
        let at = [at[0] + dice.range_f32(-1.0, 1.0) + (k / 8) as f32 * 1.6, at[1] + dice.range_f32(-1.0, 1.0)];
        clutter(p, dice, at);
    }
}

/// The railway: track with sleepers, a platform with steps at both ends and a ramp for loading, wagons, and a crane of steel.
fn siding(p: &mut Plan, dice: &mut Rng) {
    // Two lines of rails with their buffer stops.
    for x in [218.0, 227.0] {
        for k in 0..17 {
            let s = lot(dice);
            thing(p, Out::Rails { long: 12.0, seed: s }, [x, 34.0 + 12.0 * k as f32], 1);
        }
        thing(p, Out::BufferStop { c: RED }, [x, 30.0], 3);
        thing(p, Out::BufferStop { c: RED }, [x, 232.0], 1);
    }
    // The platform, level with the floors of the wagons.
    p.stands([208.0, 96.0], [216.4, 170.0], [GROUND, GROUND + DECK], Solid::Floor, maps::CONCRETE);
    bx(p, [216.4, 216.46], [96.0, 170.0], [DECK - 0.15, DECK], [188.0, 160.0, 60.0]);
    for k in 0..4 {
        let h = DECK - DECK / 5.0 * (k + 1) as f32;
        let a = 0.4 * k as f32;
        p.stands([209.0, 170.0 + a], [212.0, 170.4 + a], [GROUND, GROUND + h], Solid::Floor, maps::CONCRETE);
    }
    // The loading ramp: shallow steps up from the south.
    for k in 0..9 {
        let h = DECK * (k + 1) as f32 / 10.0;
        let z = 87.0 + k as f32;
        p.stands([208.0, z], [216.4, z + 1.0], [GROUND, GROUND + h], Solid::Floor, [132.0, 128.0, 118.0]);
    }
    for (x, zs) in [(218.0, [105.0, 118.5, 136.0, 153.0]), (227.0, [60.0, 74.0, 190.0, 204.0])] {
        for z in zs {
            let kind = [Wagon::Closed, Wagon::Open, Wagon::Closed, Wagon::Tank][dice.below(if x < 220.0 { 3 } else { 4 }) as usize];
            let c = [[118.0, 72.0, 52.0], [84.0, 92.0, 100.0], [96.0, 84.0, 64.0]][dice.below(3) as usize];
            let s = lot(dice);
            thing(p, Out::Wagon { kind, c, seed: s }, [x, z], 1);
        }
    }
    let s = lot(dice);
    thing(p, Out::Locomotive { c: [92.0, 104.0, 80.0], seed: s }, [227.0, 100.0], 1);
    // On the platform: crates, pallets and drums, and the lift truck that was left among them.
    for z in [100.0, 112.5, 126.0, 141.0, 160.0] {
        for k in 0..3 {
            let s = lot(dice);
            let what = match (s + k) % 4 {
                0 => Out::Pallets { n: 3 + s % 4, seed: s },
                1 => Out::Tyres { seed: s },
                _ => Out::Crates { seed: s },
            };
            thing_on(p, what, [209.4 + 1.9 * k as f32, z], GROUND + DECK, s % 4);
        }
    }
    let s = lot(dice);
    thing_on(p, Out::ForkLift { c: [196.0, 150.0, 40.0], seed: s }, [212.0, 147.0], GROUND + DECK, 1);
    for (x, z) in [(213.0, 106.0), (214.0, 135.0), (209.5, 152.0), (214.0, 166.0)] {
        p.floors.push(([x, GROUND + DECK, z], Use::Stores));
    }
    for (x, z, q) in [(205.5, 108.0, 1u32), (205.5, 122.0, 1), (232.5, 172.0, 1)] {
        let s = lot(dice);
        thing(p, Out::Container { long: false, c: [[110.0, 70.0, 50.0], [60.0, 84.0, 110.0], [96.0, 104.0, 80.0]][s as usize % 3], open: false, seed: s }, [x, z], q);
    }
    // Lamps along the platform and a gantry crane over both tracks.
    for z in [100.0, 128.0, 156.0] {
        p.things.push(Out::Lamp { high: 7.0 }.stands([207.4, z], Some(GROUND), 0));
    }
    for x in [206.6, 231.4] {
        bx(p, [x, x + 0.4], [178.0, 178.4], [0.0, 7.0], [196.0, 160.0, 60.0]);
        bx(p, [x, x + 0.4], [182.0, 182.4], [0.0, 7.0], [196.0, 160.0, 60.0]);
        bx(p, [x - 0.1, x + 0.5], [178.0, 182.4], [0.0, 0.5], TYRE);
    }
    bx(p, [206.6, 231.8], [179.6, 180.8], [7.0, 7.7], [196.0, 160.0, 60.0]);
    bx(p, [220.0, 221.4], [179.4, 181.0], [6.4, 7.0], STEEL);
    bx(p, [220.65, 220.75], [180.15, 180.25], [2.6, 6.4], TYRE);
    bx(p, [219.9, 221.5], [179.6, 180.8], [1.6, 2.6], RUST);
    // Beams and rails in stacks, and the signal.
    for (x, z) in [(212.0, 44.0), (212.0, 200.0 - 12.0), (232.2, 120.0), (232.2, 150.0)] {
        let s = lot(dice);
        thing(p, if s % 2 == 0 { Out::Beams { seed: s } } else { Out::Planks { seed: s } }, [x, z], 1);
    }
    bx(p, [222.4, 222.55], [84.0, 84.15], [0.0, 5.0], STEEL);
    bx(p, [222.2, 222.75], [83.9, 84.1], [5.0, 5.9], TYRE);
    bx(p, [222.4, 222.55], [83.86, 83.9], [5.5, 5.7], RED);
}

/// The gate: a house for the guard, the barrier, blocks set so that a car has to weave, sandbags.
fn gate(p: &mut Plan, dice: &mut Rng) {
    let gaps = [(0, 1, Gap::Door(31.0)), (0, 0, Gap::Window(122.0)), (0, 1, Gap::Window(28.0)), (0, 2, Gap::Window(122.0)), (0, 3, Gap::Door(29.0))];
    hut(p, dice, [118.0, 26.0], [126.0, 34.0], Works::Lit, &gaps, Use::Office);
    p.chest(Chest::Cabinet, [119.0, 33.9], 2, GROUND, Use::Office);
    p.chest(Chest::Locker, [125.0, 26.1], 0, GROUND, Use::Office);
    // The barrier, the booth beside it, blocks set so that a car has to weave, hedgehogs and sandbags.
    let s = lot(dice);
    thing(p, Out::LiftBarrier { up: false, seed: s }, [130.2, 36.0], 0);
    thing(p, Out::Booth { c: [96.0, 104.0, 84.0], seed: s + 1 }, [139.0, 33.0], 0);
    for (x, z, a) in [(129.5, 44.0, 0), (134.0, 50.0, 0), (126.6, 41.0, 1), (137.4, 41.0, 1), (130.0, 56.0, 0)] {
        block(p, dice, [x, z], a);
    }
    for (x, z) in [(124.0, 42.0), (122.6, 44.0), (140.0, 43.0), (141.6, 45.4), (139.8, 47.6)] {
        let s = lot(dice);
        p.things.push(Out::Hedgehog { seed: s }.leans([x, z], Some(GROUND), dice.range_f32(0.0, 3.0)));
    }
    sandbags(p, dice, [137.6, 24.0], 1, 4.6);
    sandbags(p, dice, [119.0, 38.0], 0, 6.8);
    let s = lot(dice);
    thing(p, Out::SandbagWall { line: Sandbags::Curved, seed: s }, [141.0, 55.0], 0);
    // The gate itself, green as every way out.
    thing(p, Out::Gate { open: 0.0, c: GATE, seed: s + 2 }, [132.0, 22.5], 0);
    for x in [127.8, 136.2] {
        bx(p, [x - 0.3, x + 0.3], [22.3, 22.9], [0.0, 3.4], maps::CONCRETE);
        bx(p, [x - 0.4, x + 0.4], [22.2, 23.0], [3.4, 3.6], SILL);
    }
    bx(p, [128.1, 129.9], [22.3, 22.4], [0.0, 2.7], GATE);
    bx(p, [134.1, 135.9], [22.3, 22.4], [0.0, 2.7], GATE);
    p.exits.push(Exit { area: Area { lo: [129.0, 23.0], hi: [135.0, 28.0], y: GROUND }, asks: None });
    for (a, b) in [([129.0, 27.9], [135.0, 28.1]), ([129.0, 23.0], [129.15, 28.0]), ([134.85, 23.0], [135.0, 28.0])] {
        p.stands(a, b, [GROUND, GROUND + 0.012], Solid::Floor, GATE);
    }
    for x in [117.0, 139.0] {
        p.things.push(Out::Lamp { high: 7.0 }.stands([x, 40.0], Some(GROUND), 0));
    }
}

/// The parade ground: lines, flag poles, the platform for the reviewers with steps, and benches under the spruces.
fn parade(p: &mut Plan, dice: &mut Rng) {
    let white = [188.0, 184.0, 170.0];
    let line = |p: &mut Plan, x: [f32; 2], z: [f32; 2]| p.stands([x[0], z[0]], [x[1], z[1]], [GROUND, GROUND + 0.012], Solid::Floor, white);
    for (x, z) in [([100.0, 164.0], [104.0, 104.15]), ([100.0, 164.0], [157.0, 157.15]), ([100.0, 100.15], [104.15, 157.0]), ([163.85, 164.0], [104.15, 157.0])] {
        line(p, x, z);
    }
    for k in 0..12 {
        let x = 104.0 + 5.0 * k as f32;
        line(p, [x, x + 1.6], [118.0, 118.12]);
        line(p, [x, x + 1.6], [140.0, 140.12]);
    }
    // The platform with its steps, rail and desk.
    p.stands([124.0, 159.0], [140.0, 163.0], [GROUND, GROUND + 1.0], Solid::Floor, maps::CONCRETE);
    for k in 0..3 {
        let h = 0.75 - 0.25 * k as f32;
        let a = 0.4 * k as f32;
        p.stands([140.0 + a, 159.5], [140.4 + a, 162.5], [GROUND, GROUND + h], Solid::Floor, maps::CONCRETE);
        p.stands([123.6 - a, 159.5], [124.0 - a, 162.5], [GROUND, GROUND + h], Solid::Floor, maps::CONCRETE);
    }
    p.rail([124.1, 162.9], [139.9, 162.9], GROUND + 1.0);
    bx(p, [131.4, 132.6], [159.4, 160.0], [1.0, 2.1], [112.0, 58.0, 46.0]);
    bx(p, [124.2, 139.8], [158.95, 159.0], [0.5, 0.9], RED.map(|v| v * 0.85));
    // Three flag poles before the platform.
    for (k, x) in [126.0, 132.0, 138.0].into_iter().enumerate() {
        bx(p, [x - 0.5, x + 0.5], [154.0, 155.0], [0.0, 0.18], maps::CONCRETE);
        let s = lot(dice);
        thing(p, Out::FlagPole { high: if k == 1 { 12.0 } else { 10.0 }, c: [RED, [74.0, 92.0, 70.0], [84.0, 92.0, 108.0]][k], seed: s }, [x, 154.5], 0);
    }
    // A memorial, benches about the edge, and a gun of the last war left as a monument.
    let s = lot(dice);
    thing(p, Out::Monument { seed: s }, [110.0, 160.0], 0);
    for (x, z, q) in [(100.0, 112.0, 3u32), (100.0, 122.0, 3), (164.0, 132.0, 1), (164.0, 142.0, 1), (118.0, 102.0, 0), (146.0, 102.0, 0)] {
        let s = lot(dice);
        thing(p, Out::Bench { c: [92.0, 74.0, 50.0], seed: s }, [x, z], q);
    }
    thing(p, Out::Tank { c: [84.0, 92.0, 66.0], state: State::Wrecked, seed: s + 3 }, [154.0, 160.5], 0);
    for (x, z) in [(161.0, 99.0), (164.0, 104.0), (158.5, 104.5), (159.0, 167.0), (163.5, 165.5), (93.0, 164.0), (97.0, 167.0), (92.5, 168.0)] {
        p.trees.push(Tree { at: [x, z], kind: if dice.below(4) == 0 { Kind::Birch } else { Kind::Spruce }, high: dice.range_f32(6.0, 11.0) });
    }
    // Cover on the open ground: what was left when they went.
    lorry(p, dice, [112.0, 112.0], 0);
    let c = olive(dice);
    thing(p, Out::Carrier { c, state: State::Wrecked, seed: s + 4 }, [150.0, 147.0], 2);
    for (x, z) in [(106.0, 128.0), (120.0, 146.0), (143.0, 110.0), (156.0, 126.0), (126.0, 122.0), (140.0, 136.0)] {
        match dice.below(3) {
            0 => {
                sandbags(p, dice, [x, z], 0, 4.6);
                sandbags(p, dice, [x - 0.2, z + 0.4], 1, 2.3);
            }
            1 => {
                block(p, dice, [x, z], 0);
                block(p, dice, [x + 2.3, z + 0.5], 0);
                clutter(p, dice, [x + 0.3, z + 1.4]);
            }
            _ => {
                let s = lot(dice);
                thing(p, Out::SandbagWall { line: Sandbags::Curved, seed: s }, [x, z], s % 4);
                clutter(p, dice, [x, z - 0.2]);
            }
        }
    }
    // Nowhere on the yard is it more than a few strides to something: what was being loaded when they left.
    for (n, (x, z)) in [(112.0, 123.0), (132.0, 112.0), (134.0, 129.0), (122.0, 114.0), (143.0, 122.0), (158.0, 137.0), (108.0, 148.0), (133.0, 147.0), (145.0, 155.0), (112.0, 156.0), (160.0, 112.0), (124.0, 134.0)].into_iter().enumerate() {
        let s = lot(dice);
        match n % 6 {
            0 => thing(p, Out::Container { long: false, c: [[96.0, 104.0, 80.0], [110.0, 70.0, 50.0]][n / 6], open: true, seed: s }, [x, z], s % 2),
            1 => {
                thing(p, Out::Pallets { n: 4 + s % 3, seed: s }, [x, z], s % 4);
                clutter(p, dice, [x + 1.8, z + 0.6]);
            }
            2 => thing(p, Out::Skip { c: [120.0, 92.0, 52.0], seed: s }, [x, z], s % 2),
            3 => {
                block(p, dice, [x, z], 0);
                block(p, dice, [x + 2.4, z - 0.3], 0);
                let s = lot(dice);
                p.things.push(Out::Hedgehog { seed: s }.leans([x - 2.0, z + 0.6], Some(GROUND), dice.range_f32(0.0, 3.0)));
            }
            4 => thing(p, Out::Car { body: Body::Pickup, c: car_colour(s), state: state(dice), seed: s }, [x, z], s % 4),
            _ => {
                clutter(p, dice, [x, z]);
                clutter(p, dice, [x + 1.6, z + 1.5]);
            }
        }
    }
    // Tents of the last days, a field kitchen and the ashes of a fire, and a net over the stores.
    for (x, z, q) in [(116.0, 134.0, 0u32), (148.0, 118.0, 1), (115.0, 142.0, 0)] {
        let s = lot(dice) / 2 * 2;
        thing(p, Out::Tent { c: [92.0, 98.0, 70.0], seed: s }, [x, z], q);
    }
    thing(p, Out::FieldKitchen { seed: s + 5 }, [122.0, 140.0], 1);
    thing(p, Out::CampFire { burns: false, seed: s + 6 }, [122.0, 136.0], 0);
    thing(p, Out::CamoNet { seed: s + 7 }, [150.0, 136.0], 0);
    clutter(p, dice, [149.0, 135.0]);
    clutter(p, dice, [151.0, 137.0]);
    for (x, z) in [(119.5, 132.0), (152.0, 116.0)] {
        p.chest(Chest::Crate, [x, z], 0, GROUND, Use::Stores);
        p.floors.push(([x + 1.4, GROUND, z], Use::Stores));
    }
}

/// The ranges in the north-east: firing points behind sandbags, targets before a bank of earth, and a course of obstacles.
fn range(p: &mut Plan, dice: &mut Rng) {
    for k in 0..7 {
        let x = 160.0 + 6.0 * k as f32;
        let s = lot(dice);
        thing(p, Out::SandbagWall { line: Sandbags::Slot, seed: s }, [x, 204.0], 0);
        bx(p, [x + 1.8, x + 1.9], [202.0, 206.0], [0.0, 1.5], [110.0, 92.0, 70.0]);
        // A target on its two posts.
        let z = 226.0 + dice.range_f32(-0.6, 0.6);
        for a in [-0.4, 0.34] {
            bx(p, [x + a, x + a + 0.06], [z, z + 0.06], [0.0, 1.2], [110.0, 92.0, 70.0]);
        }
        bx(p, [x - 0.5, x + 0.5], [z - 0.03, z], [0.9, 1.9], DIRTY_WHITE);
        bx(p, [x - 0.2, x + 0.2], [z - 0.05, z - 0.03], [1.2, 1.6], TYRE);
    }
    // A wall to climb, posts to weave, a crawl of pipe and a beam.
    for (x, z) in [(164.0, 214.0), (176.0, 217.0), (190.0, 213.0)] {
        bx(p, [x, x + 3.5], [z, z + 0.3], [0.0, 1.3], [116.0, 96.0, 72.0]);
        bx(p, [x, x + 3.5], [z - 0.05, z + 0.35], [1.3, 1.42], [94.0, 78.0, 58.0]);
    }
    for k in 0..8 {
        let x = 160.0 + 1.5 * k as f32;
        bx(p, [x, x + 0.2], [212.0 + (k % 2) as f32 * 1.2, 212.2 + (k % 2) as f32 * 1.2], [0.0, 1.1], RUST);
    }
    for x in [182.0, 186.0] {
        bx(p, [x, x + 1.4], [219.0, 221.6], [0.9, 1.15], maps::CONCRETE);
        bx(p, [x, x + 0.25], [219.0, 221.6], [0.0, 0.9], maps::CONCRETE);
        bx(p, [x + 1.15, x + 1.4], [219.0, 221.6], [0.0, 0.9], maps::CONCRETE);
    }
    bx(p, [194.0, 202.0], [218.0, 218.25], [0.7, 0.92], [110.0, 90.0, 68.0]);
    for x in [194.0, 197.8, 201.7] {
        bx(p, [x, x + 0.25], [218.0, 218.25], [0.0, 0.7], [90.0, 74.0, 56.0]);
    }
    p.floors.push(([170.0, GROUND, 209.0], Use::Hall));
    for (x, z) in [(159.0, 200.0), (200.0, 200.0)] {
        thing(p, Out::FloodLight { lit: false }, [x, z], 0);
    }
    let s = lot(dice);
    thing(p, Out::Tyres { seed: s }, [200.0, 214.0], 0);
    thing(p, Out::Excavator { c: [196.0, 150.0, 40.0], seed: s + 1 }, [197.0, 226.0], 2);
    thing(p, Out::Heap { what: Spoil::Sand, seed: s + 2 }, [190.0, 225.0], 0);
}

/// The boiler house with its chimney, the coal beside it, and the pipes that go from it to the houses.
fn boilers(p: &mut Plan, dice: &mut Rng) {
    let gaps = [(0, 0, Gap::Door(176.0)), (0, 3, Gap::Door(48.0)), (0, 2, Gap::Window(174.0)), (0, 2, Gap::Window(184.0)), (0, 1, Gap::Window(52.0)), (0, 0, Gap::Window(186.0)), (0, 1, Gap::Door(44.0))];
    hut(p, dice, [170.0, 38.0], [192.0, 58.0], Works::Dim, &gaps, Use::Pumps);
    for k in 0..2 {
        let z = 41.0 + 7.5 * k as f32;
        bx(p, [180.0, 188.0], [z, z + 3.2], [0.3, 2.4], RUST.map(|v| v * 0.8));
        bx(p, [180.5, 187.5], [z + 0.5, z + 2.7], [2.4, 2.75], RUST.map(|v| v * 0.7));
        bx(p, [179.4, 180.0], [z + 0.7, z + 2.5], [0.4, 1.8], [54.0, 48.0, 44.0]);
        bx(p, [179.35, 179.4], [z + 1.2, z + 2.0], [0.6, 1.2], [220.0, 120.0, 50.0]);
        bx(p, [184.0, 184.5], [z + 1.4, z + 1.9], [2.75, HIGH], STEEL);
        for x in [181.0, 186.5] {
            bx(p, [x, x + 0.6], [z + 0.2, z + 3.0], [0.0, 0.3], maps::CONCRETE);
        }
    }
    for (q, side) in [([171.0, 57.9], 2usize), ([191.9, 55.0], 3), ([172.0, 38.1], 0)] {
        p.chest(Chest::Tools, q, side, GROUND, Use::Pumps);
    }
    p.floors.push(([175.0, GROUND, 48.0], Use::Pumps));
    // The chimney, the coal beside it, the transformer and the drums of the yard.
    let s = lot(dice);
    thing(p, Out::Chimney { high: 24.0, seed: s }, [197.0, 45.0], 0);
    for (x, z) in [(198.0, 55.0), (202.0, 57.0)] {
        thing(p, Out::Heap { what: Spoil::Rubble, seed: s + x as u32 }, [x, z], 0);
    }
    thing(p, Out::Transformer { seed: s + 1 }, [166.0, 36.5], 0);
    thing(p, Out::Cabinet { seed: s + 2 }, [192.6, 50.0], 3);
    thing(p, Out::Valve { seed: s + 3 }, [193.4, 41.0], 1);
    // North from the boiler house to the barracks, and west along the south of the yard.
    pipes(p, dice, [174.0, 60.0], 1, 44.0, &[[5.0, 13.0]]);
    pipes(p, dice, [92.0, 75.5], 0, 82.0, &[[35.0, 45.0]]);
    pipes(p, dice, [70.5, 104.0], 1, 52.0, &[]);
    pipes(p, dice, [192.0, 104.0], 1, 82.0, &[[22.0, 30.0]]);
}

/// The beds of the sick bay with screens between them, cupboards of glass and a table for the doctor; and in the staff house shelves and a map.
fn sick_bay(p: &mut Plan, dice: &mut Rng) {
    let white = [176.0, 176.0, 168.0];
    for k in 0..4 {
        let x = 167.2 + 2.2 * k as f32;
        let f = Frame { long: 0, from: 0.0, front: 0.0, dir: 1.0 };
        f.bed(p, GROUND, x, 183.86, -1.0, white);
        // A screen of cloth on two feet.
        if k < 3 {
            bx(p, [x + 1.08, x + 1.12], [181.8, 183.6], [0.25, 1.75], [150.0, 164.0, 150.0]);
            for z in [181.8, 183.56] {
                bx(p, [x + 1.07, x + 1.13], [z, z + 0.04], [0.0, 1.8], STEEL);
            }
        }
        bx(p, [x + 0.55, x + 0.95], [183.4, 183.84], [0.0, 0.62], white);
    }
    for z in [173.5, 176.5] {
        bx(p, [175.3, 175.84], [z, z + 1.4], [0.0, 1.9], white);
        bx(p, [175.28, 175.3], [z + 0.1, z + 1.3], [0.9, 1.7], [90.0, 110.0, 118.0]);
    }
    bx(p, [167.0, 168.8], [176.4, 177.3], [0.0, 0.76], TABLE);
    // Shelves of files along the walls of the staff house, and the map of the ground on the middle wall.
    for (x, z) in [(146.2, 45.5), (146.2, 55.0), (156.4, 53.0), (162.0, 60.9)] {
        let (w, d) = if z > 60.0 { (2.4, 0.45) } else { (0.45, 2.4) };
        bx(p, [x, x + w], [z, z + d], [0.0, 2.0], RACK.map(|v| v * 0.85));
        for y in [0.5, 1.0, 1.5] {
            bx(p, [x - 0.01, x + w + 0.01], [z - 0.01, z + d + 0.01], [y, y + 0.28], shade(dice, [142.0, 122.0, 92.0], 0.2));
        }
    }
    bx(p, [157.09, 157.12], [52.0, 56.5], [1.0, 2.2], [112.0, 128.0, 96.0]);
}

/// The other houses: the mess, the staff house, stores, a sick bay, and sheds at the edges.
fn others(p: &mut Plan, dice: &mut Rng) {
    sick_bay(p, dice);
    // The mess: long, with rows of tables.
    let gaps: Vec<(u32, usize, Gap)> = [Gap::Window(100.0), Gap::Window(105.0), Gap::Window(111.0), Gap::Window(116.0)].into_iter().flat_map(|w| [(0, 0, w), (0, 2, w)]).chain([(0, 0, Gap::Door(108.0)), (0, 1, Gap::Door(50.0)), (0, 3, Gap::Door(56.0))]).collect();
    hut(p, dice, [96.0, 44.0], [120.0, 62.0], Works::Lit, &gaps, Use::Canteen);
    for z in [47.0, 51.0, 55.0] {
        for x in [99.0, 110.5] {
            bx(p, [x, x + 6.0], [z, z + 0.9], [0.0, 0.76], TABLE);
            bx(p, [x, x + 6.0], [z - 0.45, z - 0.15], [0.0, 0.45], [112.0, 92.0, 70.0]);
            bx(p, [x, x + 6.0], [z + 1.05, z + 1.35], [0.0, 0.45], [112.0, 92.0, 70.0]);
        }
    }
    for (x, side) in [(98.0, 2usize), (118.0, 2), (99.0, 0), (117.0, 0)] {
        p.chest(Chest::Cabinet, [x, if side == 2 { 61.9 } else { 44.1 }], side, GROUND, Use::Canteen);
    }
    p.floors.push(([107.0, GROUND, 59.0], Use::Canteen));
    // The staff house.
    let gaps = [(0, 0, Gap::Door(156.0)), (0, 3, Gap::Door(52.0)), (0, 0, Gap::Window(150.0)), (0, 0, Gap::Window(163.0)), (0, 2, Gap::Window(151.0)), (0, 2, Gap::Window(161.0)), (0, 1, Gap::Door(50.0)), (0, 3, Gap::Window(58.0))];
    hut(p, dice, [146.0, 44.0], [168.0, 62.0], Works::Lit, &gaps, Use::Office);
    thick_ground(p, 157.0, [44.1, 61.9], &[50.0, 58.0]);
    for (x, z) in [(149.0, 48.0), (149.0, 56.0), (161.0, 47.0), (163.0, 55.0)] {
        bx(p, [x, x + 1.8], [z, z + 0.85], [0.0, 0.76], TABLE);
    }
    for (q, side) in [([147.0, 61.9], 2usize), ([167.9, 60.0], 3), ([153.0, 44.1], 0), ([167.9, 47.0], 3)] {
        p.chest(Chest::Cabinet, q, side, GROUND, Use::Office);
    }
    p.floors.push(([152.0, GROUND, 53.0], Use::Office));
    // A sick bay north of the parade, and two stores at the west and the north.
    for (lo, hi, what) in [([164.0, 172.0], [176.0, 184.0], Use::FirstAid), ([30.0, 98.0], [44.0, 112.0], Use::Stores), ([30.0, 130.0], [44.0, 150.0], Use::Stores), ([112.0, 206.0], [134.0, 216.0], Use::Workshop), ([178.0, 72.0], [188.0, 82.0], Use::Stores)] {
        let (cx, cz) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
        let gaps = [(0, 2, Gap::Door(cx)), (0, 1, Gap::Door(cz)), (0, 0, Gap::Window(cx - 3.0)), (0, 0, Gap::Window(cx + 3.0)), (0, 3, Gap::Window(cz))];
        hut(p, dice, lo, hi, if what == Use::Stores { Works::Dim } else { Works::Lit }, &gaps, what);
        for z in [lo[1] + 3.0, hi[1] - 4.0] {
            if what == Use::Stores {
                bx(p, [lo[0] + 1.8, lo[0] + 5.0], [z, z + 0.6], [0.0, 2.1], RACK);
                bx(p, [hi[0] - 5.0, hi[0] - 1.8], [z, z + 0.6], [0.0, 2.1], RACK);
            }
        }
        p.chest(what.furniture(), [lo[0] + 1.2, hi[1] - 0.1], 2, GROUND, what);
        p.chest(what.furniture(), [hi[0] - 1.2, hi[1] - 0.1], 2, GROUND, what);
        p.floors.push(([cx, GROUND, cz], what));
        clutter(p, dice, [hi[0] + 0.9, lo[1] + 1.0]);
        clutter(p, dice, [lo[0] - 1.9, hi[1] - 2.0]);
    }
}

/// A wall inside a hut, across it along z.
fn thick_ground(p: &mut Plan, x: f32, z: [f32; 2], gaps: &[f32]) {
    let mut from = z[0];
    for g in gaps.iter().copied().chain([f32::INFINITY]) {
        let end = (g - 0.65).min(z[1]);
        if end > from {
            bx(p, [x - 0.08, x + 0.08], [from, end], [0.0, 1.2], DADO);
            bx(p, [x - 0.08, x + 0.08], [from, end], [1.2, HIGH], WHITEWASH);
        }
        if g.is_finite() {
            bx(p, [x - 0.08, x + 0.08], [g - 0.65, g + 0.65], [2.2, HIGH], WHITEWASH);
        }
        from = g + 0.65;
    }
}

/// Along the roads: lamps with their wires; along the fence: panels of concrete; behind it: pylons and their lines.
fn lines(p: &mut Plan, dice: &mut Rng) {
    for x in [66.0, 196.0] {
        let mut z = 42.0;
        while z < 200.0 {
            p.things.push(Out::Lamp { high: 7.0 }.stands([x, z], Some(GROUND), if x < 100.0 { 0 } else { 2 }));
            p.things.push(Out::Wire { from: [0.0, 6.6, 0.0], to: [0.0, 6.6, if x < 100.0 { 30.0 } else { -30.0 }], sags: 0.7 }.stands([x, z], Some(GROUND), 0));
            z += 30.0;
        }
    }
    // Two high lines behind the fence, in the woods.
    for x in [10.0, 254.0] {
        let pylons: Vec<_> = [40.0, 118.0, 196.0].into_iter().map(|z| Out::Pylon { high: 24.0, seed: lot(dice) }.stands([x, z], None, 1)).collect();
        for w in pylons.windows(2) {
            p.things.extend(wires_between(&w[0], &w[1], 2.4));
        }
        p.things.extend(pylons);
    }
    // Panels of a concrete fence with wire, before the south and the east wall; one here and there is out of plumb.
    for k in 0..86 {
        let along = EDGE + 2.2 + 2.5 * k as f32;
        for (at, quarter) in [([along, EDGE + 0.42], 0u32), ([SIZE - EDGE - 0.42, along], 1)] {
            if quarter == 0 && (126.0..138.5).contains(&along) {
                continue;
            }
            let s = lot(dice);
            thing(p, Out::Panel { stance: if s % 17 == 0 { Stance::Leaning } else { Stance::Upright }, wire: true, seed: s }, at, quarter);
        }
    }
    // Coils of wire where somebody meant to hold.
    for (x, z, q) in [(122.0, 60.0, 0u32), (144.0, 66.0, 0), (203.0, 90.0, 1), (156.0, 196.5, 0)] {
        let s = lot(dice);
        thing(p, Out::RazorCoil { long: 6.0, seed: s }, [x, z], q);
    }
}

/// Kerbs at the sides of the roads, a broken line down their middle, drains, and water that stands.
fn roads(p: &mut Plan, dice: &mut Rng) {
    let flat = |p: &mut Plan, x: [f32; 2], z: [f32; 2], high: f32, c: C| p.stands([x[0], z[0]], [x[1], z[1]], [GROUND, GROUND + high], Solid::Floor, c);
    // The long sides of the ring and of the road from the gate, left open where another way crosses.
    for (x, z) in [([59.85, 60.0], [74.0, 126.0]), ([59.85, 60.0], [135.0, 186.0]), ([68.0, 68.15], [74.0, 102.0]), ([68.0, 68.15], [143.0, 186.0]), ([201.0, 201.15], [74.0, 82.0]), ([201.0, 201.15], [97.0, 126.0]), ([201.0, 201.15], [135.0, 186.0]), ([193.85, 194.0], [74.0, 95.0]), ([193.85, 194.0], [136.0, 186.0]), ([127.85, 128.0], [40.0, 62.0]), ([136.0, 136.15], [40.0, 62.0])] {
        flat(p, x, z, 0.12, [150.0, 146.0, 136.0]);
    }
    let white = [176.0, 172.0, 158.0];
    for k in 0..24 {
        let a = 76.0 + 4.6 * k as f32;
        flat(p, [63.9, 64.1], [a, a + 2.0], 0.012, white);
        flat(p, [197.4, 197.6], [a, a + 2.0], 0.012, white);
    }
    for k in 0..27 {
        let a = 70.0 + 4.6 * k as f32;
        flat(p, [a, a + 2.0], [67.9, 68.1], 0.012, white);
        flat(p, [a, a + 2.0], [190.9, 191.1], 0.012, white);
    }
    for k in 0..10 {
        let a = 38.0 + 4.6 * k as f32;
        flat(p, [131.9, 132.1], [a, a + 2.0], 0.012, white);
    }
    // Iron gratings, and puddles of two pieces so that their edge is not a square.
    for (x, z) in [(61.0, 90.0), (67.0, 160.0), (195.0, 110.0), (200.0, 172.0), (100.0, 65.0), (160.0, 193.0), (129.0, 50.0)] {
        flat(p, [x, x + 0.6], [z, z + 0.45], 0.008, [46.0, 44.0, 42.0]);
    }
    for (x, z) in [(62.0, 118.0), (198.0, 146.0), (145.0, 69.0), (110.0, 192.0), (133.0, 46.0), (101.0, 118.0), (150.0, 158.0), (118.0, 106.0), (56.0, 64.0), (210.0, 88.0)] {
        let (w, d) = (dice.range_f32(1.2, 2.6), dice.range_f32(0.8, 1.6));
        flat(p, [x, x + w], [z, z + d], 0.006, maps::WATER);
        flat(p, [x + w * 0.3, x + w * 1.3], [z + d, z + d + 0.6], 0.006, maps::WATER);
    }
}

/// What lies where: roads, yards and paths. The rest stays land.
fn ground(g: &mut Ground) {
    // The parade ground, with paving about it up to the doors of the barracks.
    g.slab([87.0, 177.0], [93.0, 172.0], PAVING);
    g.slab([96.0, 168.0], [100.0, 166.0], CONCRETE);
    // Over the bunkers no land.
    g.slab([MAIN[0][0] - 1.0, MAIN[1][0] + 1.0], [MAIN[0][1] - 1.0, MAIN[1][1] + 10.0], CONCRETE);
    g.slab([100.0, 164.0], [102.0, 160.0], CONCRETE);
    for (x, z) in [([78.0, 94.0], [128.0, 136.0]), ([170.0, 186.0], [128.0, 136.0]), ([128.0, 136.0], [82.0, 114.0]), ([128.0, 136.0], [150.0, 182.0]), ([94.0, 102.0], [99.0, 114.0])] {
        g.slab(x, z, PAVING);
    }
    // The ring road and the road from the gate.
    g.slab([60.0, 68.0], [66.0, 194.0], ASPHALT);
    g.slab([194.0, 201.0], [66.0, 194.0], ASPHALT);
    g.slab([60.0, 201.0], [64.0, 72.0], ASPHALT);
    g.slab([60.0, 201.0], [188.0, 194.0], ASPHALT);
    g.slab([128.0, 136.0], [22.0, 80.0], ASPHALT);
    g.slab([68.0, 74.0], [127.0, 133.0], ASPHALT);
    g.slab([190.0, 194.0], [127.0, 133.0], ASPHALT);
    // Gravel at the edges of the roads.
    for (x, z) in [([58.0, 60.0], [64.0, 194.0]), ([201.0, 203.0], [64.0, 194.0]), ([60.0, 128.0], [62.0, 64.0]), ([136.0, 201.0], [62.0, 64.0]), ([60.0, 201.0], [194.0, 196.0]), ([126.0, 128.0], [34.0, 62.0]), ([136.0, 138.0], [36.0, 62.0])] {
        g.slab(x, z, GRAVEL);
    }
    // The vehicle park, the boiler yard, the houses of the south and their fronts.
    g.slab([28.0, 92.0], [28.0, 78.0], CONCRETE);
    g.slab([92.0, 128.0], [40.0, 48.0], GRAVEL);
    g.slab([94.0, 128.0], [62.0, 64.0], PAVING);
    g.slab([136.0, 206.0], [34.0, 64.0], GRAVEL);
    g.slab([114.0, 128.0], [24.0, 38.0], CONCRETE);
    g.slab([136.0, 142.0], [26.0, 36.0], GRAVEL);
    // The siding with its ballast, and the way to it.
    g.slab([204.0, 234.0], [28.0, 234.0], GRAVEL);
    g.slab([201.0, 208.0], [84.0, 96.0], CONCRETE);
    g.slab([201.0, 204.0], [127.0, 133.0], CONCRETE);
    // The ranges.
    g.slab([156.0, 202.0], [198.0, 210.0], GRAVEL);
    g.slab([158.0, 202.0], [210.0, 224.0], SOIL);
    g.slab([176.0, 180.0], [194.0, 198.0], SOIL);
    // Trodden paths through the meadows.
    for (x, z) in [
        ([44.0, 60.0], [104.0, 106.0]), ([36.0, 38.0], [112.0, 130.0]), ([44.0, 60.0], [140.0, 142.0]), ([56.0, 58.0], [142.0, 188.0]), ([122.0, 124.0], [196.0, 206.0]),
        ([68.0, 104.0], [180.0, 182.0]), ([152.0, 164.0], [177.0, 179.0]), ([87.0, 90.0], [94.0, 128.0]), ([87.0, 128.0], [96.0, 98.0]), ([178.0, 194.0], [96.0, 98.0]),
        ([30.0, 60.0], [162.0, 164.0]), ([54.0, 60.0], [174.0, 176.0]), ([55.0, 59.0], [172.0, 190.0]), ([55.0, 59.0], [194.0, 196.0]), ([100.0, 112.0], [210.0, 212.0]),
    ] {
        g.slab(x, z, SOIL);
    }
    // Grass has come back at the foot of the barracks and in the corners of the yard; nothing of the bunkers lies under it.
    for (x, z) in [
        ([108.0, 128.0], [93.0, 95.0]), ([136.0, 152.0], [93.0, 95.0]), ([108.0, 128.0], [170.0, 172.0]), ([136.0, 152.0], [170.0, 172.0]),
        ([87.0, 89.0], [108.0, 128.0]), ([87.0, 89.0], [137.0, 152.0]), ([175.0, 177.0], [108.0, 128.0]), ([175.0, 177.0], [137.0, 152.0]),
        ([156.0, 166.0], [96.0, 108.0]), ([155.0, 166.0], [163.0, 170.0]), ([90.0, 100.0], [160.0, 170.0]),
    ] {
        g.fill(x, z, Lies::Land(Cover::Field));
    }
    // Under the spruces needles and leaves, between the barracks and the fence of the park trodden earth.
    for (x, z) in [([22.0, 60.0], [80.0, 196.0]), ([100.0, 160.0], [196.0, 242.0]), ([206.0, 242.0], [22.0, 28.0]), ([22.0, 60.0], [22.0, 28.0]), ([68.0, 200.0], [196.0, 198.0]), ([138.0, 160.0], [72.0, 80.0])] {
        g.cover(x, z, Cover::Forest);
    }
    for (x, z) in [([68.0, 86.0], [80.0, 104.0]), ([180.0, 194.0], [160.0, 188.0]), ([96.0, 128.0], [64.0, 80.0])] {
        g.cover(x, z, Cover::Village);
    }
}

pub fn build(seed: u64) -> Plan {
    let mut dice = Rng::new(seed ^ 0x6761_7272_6973_6f6e);
    let mut p = Plan { size: SIZE, furnished: true, ..Plan::default() };
    let mut g = Ground::new();
    ground(&mut g);

    // The barracks: south, north, west, east; each with its front to the yard.
    let barracks = [
        Frame { long: 0, from: 108.0, front: 93.0, dir: -1.0 },
        Frame { long: 0, from: 108.0, front: 172.0, dir: 1.0 },
        Frame { long: 1, from: 108.0, front: 87.0, dir: -1.0 },
        Frame { long: 1, from: 108.0, front: 177.0, dir: 1.0 },
    ];
    // What lies lowest first.
    bunkers(&mut p, &mut dice, barracks);
    for f in barracks {
        let (lo, hi) = f.rect([0.0, LONG], [0.0, DEEP]);
        g.own(lo, hi);
        barrack(&mut p, &mut dice, f);
        // Rails about the well in the ground floor, but where one comes up.
        let rail = |p: &mut Plan, a: [f32; 2], b: [f32; 2]| p.rail(f.at(a[0], a[1]), f.at(b[0], b[1]), GROUND);
        for u in [CELLAR_U - 1.06, CELLAR_U + 1.06] {
            rail(&mut p, [u, CELLAR_HEAD - RUN], [u, CELLAR_HEAD]);
        }
        rail(&mut p, [CELLAR_U - 1.06, CELLAR_HEAD - RUN - 0.05], [CELLAR_U + 1.06, CELLAR_HEAD - RUN - 0.05]);
    }
    radar(&mut p, &mut dice);
    g.own([RADAR_X[0], RADAR_Z[0]], [RADAR_X[1], RADAR_Z[1]]);
    garages(&mut p, &mut dice);
    gate(&mut p, &mut dice);
    boilers(&mut p, &mut dice);
    others(&mut p, &mut dice);
    for (lo, hi) in [([32.0, 30.0], [72.0, 42.0]), ([118.0, 26.0], [126.0, 34.0]), ([170.0, 38.0], [192.0, 58.0]), ([96.0, 44.0], [120.0, 62.0]), ([146.0, 44.0], [168.0, 62.0]), ([164.0, 172.0], [176.0, 184.0]), ([30.0, 98.0], [44.0, 112.0]), ([30.0, 130.0], [44.0, 150.0]), ([112.0, 206.0], [134.0, 216.0]), ([178.0, 72.0], [188.0, 82.0])] {
        g.own(lo, hi);
    }

    // From here on all is loose.
    g.lay(&mut p);
    parade(&mut p, &mut dice);
    park(&mut p, &mut dice);
    siding(&mut p, &mut dice);
    range(&mut p, &mut dice);
    for (x, z, way) in [(30.0, 86.0, 1.0), (30.0, 186.0, -1.0), (108.0, 233.0, -1.0), (150.0, 234.0, -1.0), (238.0, 160.0, -1.0), (238.0, 40.0, 1.0), (142.0, 26.0, 1.0)] {
        let number = lot(&mut dice);
        thing(&mut p, Out::GuardTower { seed: number }, [x, z], if way > 0.0 { 2 } else { 0 });
    }
    lines(&mut p, &mut dice);
    roads(&mut p, &mut dice);
    // Along the walls of the meadows between the houses: what is thrown out, and blocks and sandbags for cover.
    for (x, z) in [(52.0, 90.0), (50.0, 120.0), (52.0, 154.0), (76.0, 172.0), (96.0, 178.0), (160.0, 196.0), (112.0, 198.0), (88.0, 86.0), (180.0, 90.0), (188.0, 172.0), (152.0, 72.0), (100.0, 72.0), (46.0, 84.0), (140.0, 196.0), (92.0, 166.0), (180.0, 166.0), (66.0, 220.0), (186.0, 106.0), (90.0, 110.0), (192.0, 150.0)] {
        match dice.below(4) {
            0 => {
                block(&mut p, &mut dice, [x, z], 0);
                block(&mut p, &mut dice, [x + 2.2, z], 0);
            }
            1 => {
                let axis = dice.below(2) as usize;
                sandbags(&mut p, &mut dice, [x, z], axis, 4.6);
            }
            _ => {
                clutter(&mut p, &mut dice, [x, z]);
                clutter(&mut p, &mut dice, [x + 2.0, z + 1.2]);
            }
        }
    }

    // The bunker's own way out, and the siding's.
    p.exits.push(Exit { area: Area { lo: [96.4, 100.4], hi: [99.6, 104.0], y: UNDER }, asks: Some(EAST_KEY) });
    p.stands([96.6, 100.12], [99.4, 100.24], [UNDER, UNDER + 2.6], Solid::Wall, BARRED);
    for x in [97.0, 98.4] {
        p.stands([x, 100.24], [x + 0.2, 100.3], [UNDER, UNDER + 2.6], Solid::Wall, BARRED.map(|v| v * 0.6));
    }
    p.exits.push(Exit { area: Area { lo: [208.0, 196.0], hi: [214.0, 203.0], y: GROUND }, asks: Some(WEST_KEY) });
    for (a, b) in [([208.0, 195.9], [214.0, 196.1]), ([208.0, 202.9], [214.0, 203.1]), ([207.9, 196.0], [208.1, 203.0])] {
        p.stands(a, b, [GROUND, GROUND + 0.012], Solid::Floor, BARRED);
    }
    p.stands([213.6, 196.0], [213.8, 196.2], [GROUND, GROUND + 3.0], Solid::Wall, BARRED);
    p.stands([213.5, 195.9], [213.9, 196.3], [GROUND + 3.0, GROUND + 3.5], Solid::Wall, BARRED);

    // Rooms out of doors.
    for (what, lo, hi) in [(Use::Hall, [96.0, 100.0], [168.0, 166.0]), (Use::Gate, [118.0, 22.0], [142.0, 40.0]), (Use::Workshop, [28.0, 44.0], [92.0, 78.0]), (Use::Stores, [204.0, 80.0], [234.0, 180.0])] {
        p.rooms.push((what, Area { lo, hi, y: GROUND }));
    }
    p.starts = vec![[50.0, GROUND, 190.0], [120.0, GROUND, 191.0], [197.0, GROUND, 186.0], [210.0, GROUND, 220.0], [210.0, GROUND, 50.0], [63.0, GROUND, 130.0], [180.0, GROUND, 204.0]];
    let part = |lo: [f32; 2], hi: [f32; 2], y: f32| Area { lo, hi, y };
    p.parts = vec![
        part([96.0, 100.0], [168.0, 166.0], GROUND), part([28.0, 30.0], [94.0, 80.0], GROUND), part([204.0, 60.0], [234.0, 190.0], GROUND),
        part([60.0, 186.0], [140.0, 196.0], GROUND), part([108.0, 80.0], [152.0, 93.0], ABOVE), part([156.0, 198.0], [202.0, 224.0], GROUND), part([94.0, 114.0], [170.0, 150.0], UNDER),
    ];

    // The fence and the woods behind it.
    p.fences([EDGE, EDGE], [SIZE - EDGE, SIZE - EDGE], [GROUND, GROUND + 3.0], maps::CONCRETE);
    woods(&mut p, &mut dice);
    // The hill under the radar, banks behind the targets and beside the fence.
    let hill = |lo: [f32; 2], hi: [f32; 2], cover, rise| Meadow { lo, hi, cover, rise, open: [false, false] };
    p.meadows.push(hill([28.0, 196.0], [100.0, 240.0], Cover::Field, 5.0));
    p.meadows.push(hill([156.0, 228.0], [204.0, 240.0], Cover::Sand, 2.8));
    p.meadows.push(hill([24.0, 112.0], [29.0, 180.0], Cover::Field, 1.2));
    p.meadows.push(hill([96.0, 226.0], [150.0, 240.0], Cover::Forest, 1.8));
    plant(&mut p, &mut g, &mut dice);
    if dice.below(2) == 0 {
        p.mirrors(0);
    }
    if dice.below(2) == 0 {
        p.mirrors(1);
    }
    loose_last(&mut p);
    p
}

/// The renderer counts the blocks of a house from one roof to the next, and they have to stand before all that is loose. The places above were laid out one by
/// one, each with its loose things, so at the end all painted blocks are put behind the unpainted ones, in the same order, and the panes are found again.
fn loose_last(p: &mut Plan) {
    let mut order: Vec<u32> = (0..p.blocks.len() as u32).collect();
    order.sort_by_key(|i| p.paint.contains_key(i));
    let mut now = vec![0u32; order.len()];
    for (new, old) in order.iter().enumerate() {
        now[*old as usize] = new as u32;
    }
    p.blocks = order.iter().map(|i| p.blocks[*i as usize]).collect();
    p.paint = p.paint.iter().map(|(i, c)| (now[*i as usize], *c)).collect();
    for o in p.houses.iter_mut().flat_map(|h| &mut h.openings) {
        o.pane = o.pane.map(|i| now[i as usize]);
    }
}

/// The woods behind the fence: as `Plan::woods_about`, but farther apart, for this land is wide and every tree is counted.
fn woods(p: &mut Plan, dice: &mut Rng) {
    use Kind::*;
    let (lo, hi) = (EDGE, SIZE - EDGE);
    for (a, b) in [([0.0, 0.0], [SIZE, lo]), ([0.0, hi], [SIZE, SIZE]), ([0.0, lo], [lo, hi]), ([hi, lo], [SIZE, hi])] {
        p.meadows.push(Meadow { lo: a, hi: b, cover: Cover::Forest, rise: 1.2, open: [true, true] });
        p.plants(dice, a.map(|v| v + 1.5), b.map(|v| v - 1.5), 4.6, &[Spruce, Spruce, Spruce, Spruce, Pine, Autumn], [10.0, 18.0]);
    }
}

/// Spruces between the houses and along the fence, birches and red trees in the open, dead ones on the hill; woods where the land is wide.
fn plant(p: &mut Plan, g: &mut Ground, dice: &mut Rng) {
    use Kind::*;
    let first = p.trees.len();
    let stands: Vec<([f32; 2], [f32; 2])> = p.blocks.iter().filter(|b| b.y[1] > GROUND + 0.4 && b.y[0] < GROUND + 3.0).map(|b| (b.lo, b.hi)).collect();
    for (lo, hi, apart, kinds, high) in [
        ([24.0, 80.0], [60.0, 174.0], 4.2, &[Spruce, Spruce, Spruce, Pine, Autumn][..], [8.0, 15.0]),
        ([66.0, 196.0], [156.0, 240.0], 4.6, &[Spruce, Spruce, Spruce, Birch, Dead][..], [7.0, 15.0]),
        ([68.0, 72.0], [196.0, 188.0], 7.0, &[Spruce, Spruce, Spruce, Birch, Autumn][..], [6.0, 13.0]),
        ([24.0, 24.0], [240.0, 240.0], 6.5, &[Spruce, Spruce, Spruce, Pine, Birch, Autumn][..], [6.0, 13.0]),
    ] {
        p.plants(dice, lo, hi, apart, kinds, high);
    }
    // On the hill: a few pines and dead trunks about the platform.
    for (x, z) in [(40.0, 200.0), (34.0, 214.0), (42.0, 232.0), (80.0, 232.0), (90.0, 218.0), (84.0, 202.0), (36.0, 226.0), (66.0, 236.0), (94.0, 210.0), (54.0, 237.0), (34.0, 202.0), (92.0, 230.0)] {
        p.trees.push(Tree { at: [x, z], kind: [Pine, Spruce, Dead][dice.below(3) as usize], high: dice.range_f32(6.0, 11.0) });
    }
    let on_hill = p.trees.len() - 12;
    let keep: Vec<bool> = p.trees.iter().enumerate().map(|(n, t)| {
        n < first || t.at[0] < EDGE || t.at[0] > SIZE - EDGE || t.at[1] < EDGE || t.at[1] > SIZE - EDGE || n >= on_hill
            || g.open(t.at, 1.6) && !stands.iter().any(|(lo, hi)| (0..2).all(|k| t.at[k] > lo[k] - 1.2 && t.at[k] < hi[k] + 1.2))
    }).collect();
    let mut n = 0;
    p.trees.retain(|_| {
        n += 1;
        keep[n - 1]
    });
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn walks(b: &mut Battle, to: [f32; 3]) {
        let stage = b.raid.as_ref().unwrap().stage.clone();
        let me = b.player();
        let mut way = stage.ways.way([me.x, me.y, me.z], to, &[]).unwrap_or_else(|| panic!("no way from {},{},{} to {to:?}", me.x, me.y, me.z));
        for _ in 0..8000 {
            let me = b.player();
            let here = [me.x, me.y, me.z];
            let Some(next) = stage.ways.next(&mut way, here) else { break };
            b.walk(0, (next[0] - here[0]).atan2(next[2] - here[2]), 3.0);
        }
        let me = b.player();
        assert!((me.x - to[0]).hypot(me.z - to[2]) < 1.5 && (me.y - to[1]).abs() < 0.2, "at {},{},{} and not {to:?}", me.x, me.y, me.z);
    }

    #[test]
    fn one_walks_from_the_yard_to_the_top_floor_down_to_the_bunkers_and_up_to_the_radar() {
        for seed in 0..3 {
            let mut b = Battle::new(seed, BattleConfig::raid_on(super::super::maps::Map::Garrison, 0.0));
            b.fighters.truncate(1);
            (0..b.doors.len()).for_each(|d| b.sets_door(d, 1.0));
            let stage = b.raid.as_ref().unwrap().stage.clone();
            let plan = &stage.plan;
            let find = |y: f32, what: Use| plan.rooms.iter().find(|r| r.0 == what && (r.1.y - y).abs() < 0.1).unwrap().1;
            let yard = find(GROUND, Use::Hall).middle();
            b.set_down(yard[0], yard[2], 0.0);
            b.fighters[0].y = GROUND;
            // The top storey of the first barrack, near the middle of its corridor.
            let barrack = find(THIRD, Use::Lockers).middle();
            walks(&mut b, barrack);
            walks(&mut b, find(UNDER, Use::Strongroom).middle());
            walks(&mut b, find(CROWN, Use::Office).middle());
        }
    }

    #[test]
    fn nothing_of_the_bunkers_lies_under_open_land_and_the_barracks_have_three_storeys() {
        for seed in 0..6 {
            let p = build(seed);
            let under: Vec<&House> = p.houses.iter().filter(|h| h.floor == CELLAR).collect();
            assert!(under.len() >= 5);
            for m in &p.meadows {
                assert!(under.iter().all(|h| (0..2).any(|k| m.hi[k] <= h.lo[k] + 0.01 || m.lo[k] >= h.hi[k] - 0.01)), "seed {seed}: land {:?} {:?} over a bunker", m.lo, m.hi);
            }
            // No house ends so high that the ground over it counts as within it.
            assert!(under.iter().all(|h| h.floor + STOREY < GROUND - 0.05));
            assert!(p.houses.iter().filter(|h| h.storeys == 3 && h.upper.is_some()).count() == 4);
            assert!(p.chests.len() >= 30 && p.chests.len() <= 90, "{}", p.chests.len());
            assert!(p.floors.len() >= 15 && p.floors.len() <= 40, "{}", p.floors.len());
        }
    }
}
