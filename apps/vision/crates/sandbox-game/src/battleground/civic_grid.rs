//! Civic Grid: the sixth map of the raids, a piece of an abandoned town of our own, 160 by 160 metres under the sky. A wide main street runs from east to
//! west, with two side streets to the north and two to the south of it. North of it stand a theatre with a colonnade, a tall block of flats with balconies
//! and a building site under a crane; south of it a hotel, a square with a monument and a house with boarded windows where the boss sits. A sewer goes under
//! the main street from a yard in the north to a square in the south.
//!
//! A house of more than three storeys is two houses, one standing on the other: the painter and the ear know at most three storeys of one.
//! Every room of a flat or of the hotel is a house of its own within its house, so that it is furnished for what it is.

use sandbox_world::rng::Rng;

use super::foundry::{amid, Area, Exit, Gap, Hangs, Kind, Meadow, Plan, Room, ABOVE, BARRED, BOXES, GATE, GROUND, RUN, TABLE, TOP, UNDER};
use super::outdoor_things::Out;
use super::vehicles::{car_colour, Bed, Body, State};
use super::wall_things::{Sandbags, Stance};
use super::works_things::wires_between;
use super::yard_things::{Bin, Spoil};
use super::maps::{About, ASPHALT, CONCRETE, GRASS, GRAVEL, PAVING, PLANKS, PLATES, SOIL, TILES, WATER};
use super::land::Cover;
use super::rooms::{House, Opening, Works, HIGH, SLAB, STOREY};
use super::wares::{Chest, Use, EAST_KEY, STRONG_KEY, WEST_KEY};
use super::world::Solid;

/// Side of the square of land. The town is laid out between [`LOW`] and [`HIGH_END`] and then moved by [`MARGIN`] to the middle of it, so that there is
/// room for the woods behind its wall.
pub const SIZE: f32 = 200.0;
const LOW: f32 = 8.0;
const HIGH_END: f32 = 168.0;
const MARGIN: f32 = 12.0;

pub const ABOUT: About = About { id: "civic_grid", built: true, size_m: SIZE, open: true, bots: 10, build };

type C = [f32; 3];
type Rect = ([f32; 2], [f32; 2]);

const IRON: C = [62.0, 64.0, 68.0];
const DARK_GLASS: C = [46.0, 54.0, 62.0];
const WHITE: C = [206.0, 202.0, 188.0];
const STONE: C = [172.0, 164.0, 148.0];
const SACK: C = [150.0, 132.0, 94.0];
const RUSTED: C = [128.0, 78.0, 52.0];
const CURTAIN: C = [126.0, 44.0, 42.0];
const CRANE: C = [198.0, 160.0, 46.0];
const BOARDS: C = [122.0, 96.0, 66.0];
/// Dark brick and worn plaster: brick red, ochre, slate, olive, old white.
const FACINGS: [C; 5] = [[112.0, 56.0, 44.0], [138.0, 100.0, 62.0], [70.0, 82.0, 96.0], [88.0, 92.0, 68.0], [140.0, 130.0, 112.0]];
/// Where high grass grows: lawns, verges and the yards that nobody sweeps any more, as rectangles of whole metres. Elsewhere, where nothing is paved or
/// built, lies trodden earth. Both are real land.
const GREENS: [Rect; 17] = [
    ([122.0, 148.0], [168.0, 154.0]), ([122.0, 165.0], [168.0, 168.0]), ([160.0, 154.0], [168.0, 165.0]), ([8.0, 156.0], [56.0, 168.0]), ([8.0, 8.0], [56.0, 20.0]),
    ([38.0, 32.0], [45.0, 40.0]), ([55.0, 32.0], [62.0, 40.0]), ([38.0, 48.0], [45.0, 56.0]), ([55.0, 48.0], [62.0, 56.0]),
    ([8.0, 38.0], [30.0, 56.0]), ([82.0, 38.0], [104.0, 58.0]), ([146.0, 42.0], [168.0, 58.0]), ([78.0, 152.0], [112.0, 168.0]), ([120.0, 116.0], [146.0, 126.0]),
    ([104.0, 8.0], [126.0, 36.0]), ([8.0, 116.0], [14.0, 156.0]), ([30.0, 8.0], [52.0, 28.0]),
];

/// A thing on the ground or on a floor must not make furniture stand there: a mat so thin that one does not notice it, but furniture does.
const MAT: f32 = 0.065;
/// How wide the core with the stairs is, and how long: a landing, the flight, a landing.
const CORE: f32 = 2.4;
const LANDING: f32 = 1.2;
const CORE_LONG: f32 = RUN + 2.0 * LANDING;

/// What one house is.
#[derive(Clone, Copy)]
struct Spec {
    lo: [f32; 2],
    hi: [f32; 2],
    storeys: u32,
    /// The side of the street: 0 towards z, 2 the other way.
    front: usize,
    /// At which end of it the stairs are.
    west: bool,
    shop: bool,
    facing: usize,
}

const fn spec(lo: [f32; 2], hi: [f32; 2], storeys: u32, front: usize, west: bool, shop: bool, facing: usize) -> Spec {
    Spec { lo, hi, storeys, front, west, shop, facing }
}

/// The ordinary houses. The theatre, the house of the boss and the building site are laid out by themselves.
const HOUSES: [Spec; 13] = [
    // North of the main street: along it, and behind.
    spec([14.0, 100.0], [32.0, 113.0], 3, 2, true, true, 1),
    spec([37.0, 100.0], [54.0, 113.0], 4, 2, false, true, 0),
    spec([72.0, 137.0], [90.0, 150.0], 2, 2, true, false, 3),
    spec([94.0, 136.0], [110.0, 149.0], 3, 2, false, false, 2),
    // The block of flats with balconies.
    spec([126.0, 101.0], [160.0, 114.0], 5, 2, true, false, 4),
    spec([126.0, 128.0], [142.0, 141.0], 2, 2, true, false, 0),
    spec([148.0, 126.0], [163.0, 140.0], 3, 2, false, false, 1),
    // South of it.
    spec([14.0, 62.0], [32.0, 76.0], 3, 0, true, true, 3),
    spec([37.0, 63.0], [53.0, 76.0], 2, 0, false, true, 2),
    spec([14.0, 22.0], [30.0, 35.0], 2, 0, true, false, 4),
    // The hotel.
    spec([84.0, 60.0], [120.0, 76.0], 4, 0, true, false, 1),
    spec([90.0, 22.0], [110.0, 35.0], 2, 0, false, false, 0),
    spec([141.0, 62.0], [162.0, 76.0], 3, 0, false, true, 2),
];
const FLATS: usize = 4;
const HOTEL: usize = 10;

const THEATRE: Rect = ([74.0, 104.0], [104.0, 129.0]);
const BOSS: Rect = ([142.0, 20.0], [162.0, 36.0]);
const STRONG: Rect = ([142.3, 20.3], [149.2, 28.5]);
const SITE: Rect = ([16.0, 122.0], [38.0, 146.0]);

/// The sewer, and where its two stairs are.
const SEWER: Rect = ([66.2, 12.0], [69.8, 128.0]);
const SEWER_NORTH: f32 = 128.0;
const SEWER_SOUTH: f32 = 42.0;

/// A cellar: the house it lies under, its rectangle and from where its stairs go up eastwards.
const CELLARS: [(usize, Rect, [f32; 2]); 3] = [
    (7, ([20.0, 63.0], [31.6, 73.0]), [26.5, 64.5]),
    (HOTEL, ([106.0, 61.0], [119.0, 70.0]), [110.0, 62.5]),
    (12, ([143.0, 65.0], [155.0, 73.0]), [146.5, 69.0]),
];

fn area(lo: [f32; 2], hi: [f32; 2], y: f32) -> Area {
    Area { lo, hi, y }
}

fn shade(c: C, by: f32) -> C {
    c.map(|v| (v * by).min(235.0))
}

/// A box by two corners on the ground floor, from so high to so high.
fn boxed(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], from: f32, to: f32, c: C) {
    p.stands(lo, hi, [GROUND + from, GROUND + to], Solid::Wall, c);
}

/// A box by its middle and half sizes between two heights.
fn block(p: &mut Plan, at: [f32; 2], half: [f32; 2], y: [f32; 2], c: C) {
    p.stands([at[0] - half[0], at[1] - half[1]], [at[0] + half[0], at[1] + half[1]], y, Solid::Wall, c);
}

/// Where no furniture is to be put.
fn keep(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], floor: f32, c: C) {
    p.stands(lo, hi, [floor, floor + MAT], Solid::Floor, c);
}

/// A wall of a house from `from` to `to` along an axis, with doorways at the given places.
fn partition(p: &mut Plan, axis: usize, across: f32, from: f32, to: f32, doors: &[f32], floor: f32) {
    let piece = |p: &mut Plan, a: f32, b: f32, y: [f32; 2]| {
        if b - a > 0.02 {
            let (mut lo, mut hi) = ([across - 0.06; 2], [across + 0.06; 2]);
            (lo[axis], hi[axis]) = (a, b);
            p.solid(lo, hi, y.map(|v| floor + v), Solid::Wall);
        }
    };
    let mut cuts: Vec<f32> = doors.to_vec();
    cuts.sort_by(f32::total_cmp);
    let mut begin = from;
    for d in cuts {
        let (a, b) = (amid(d) - 0.6, amid(d) + 0.6);
        piece(p, begin, a, [0.0, HIGH]);
        piece(p, a, b, [2.2, HIGH]);
        begin = b;
    }
    piece(p, begin, to, [0.0, HIGH]);
}

/// A doorway of a partition that nothing is put into.
fn threshold(p: &mut Plan, axis: usize, across: f32, at: f32, floor: f32) {
    for off in [-0.6, -0.2, 0.2, 0.6] {
        for along in [-0.3, 0.3] {
            let mut q = [across + off; 2];
            q[axis] = amid(at) + along;
            p.clear.push([q[0], floor, q[1]]);
        }
    }
}

/// Windows evenly along a wall from `a` to `b`, about so far apart.
fn row(a: f32, b: f32, apart: f32) -> Vec<f32> {
    let n = ((b - a - 1.0) / apart).floor().max(0.0) as usize;
    (0..n).map(|k| a + (b - a) * (k as f32 + 0.5) / n as f32).collect()
}

/// Where the core of stairs of a house lies: across, and from where along.
struct Core {
    x: [f32; 2],
    z: f32,
    /// The wall between the core and the rest.
    wall: f32,
}

fn core(s: &Spec) -> Core {
    let z = (((s.lo[1] + s.hi[1]) / 2.0 - CORE_LONG / 2.0) * 2.0).round() / 2.0;
    let x = if s.west { [s.lo[0] + 0.1, s.lo[0] + 0.1 + CORE] } else { [s.hi[0] - 0.1 - CORE, s.hi[0] - 0.1] };
    Core { x, z, wall: if s.west { x[1] + 0.06 } else { x[0] - 0.06 } }
}

/// The two lanes of a core: the flights take them in turn.
fn lane(c: &Core, n: u32) -> [f32; 2] {
    if n % 2 == 0 { [c.x[0], c.x[0] + 1.15] } else { [c.x[1] - 1.15, c.x[1]] }
}

/// From where to where the rooms of a house go beside its core.
fn inner(s: &Spec, c: &Core) -> [f32; 2] {
    if s.west { [c.wall + 0.06, s.hi[0] - 0.1] } else { [s.lo[0] + 0.1, c.wall - 0.06] }
}

/// A window, of which one in six has lost its glass and its frame.
fn pane(dice: &mut Rng, x: f32) -> Gap {
    if dice.below(6) == 0 { Gap::Hole(x - 0.9, x + 0.9, 1.0, 2.2) } else { Gap::Window(x) }
}

/// The doors and windows of the outer walls of the storeys from `base` on.
fn gaps_of(dice: &mut Rng, s: &Spec, c: &Core, base: u32, count: u32) -> Vec<(u32, usize, Gap)> {
    let mut gaps = Vec::new();
    let r = inner(s, c);
    let back = (s.front + 2) % 4;
    let door = (c.x[0] + c.x[1]) / 2.0;
    for local in 0..count {
        let ground = base + local == 0;
        for side in [0, 2] {
            if ground {
                // Into the core from the street and from the yard: two ways.
                gaps.push((local, side, Gap::Door(door)));
                if s.shop && side == s.front {
                    let mid = (r[0] + r[1]) / 2.0;
                    gaps.push((local, side, Gap::Door(mid)));
                    // Broad panes of the shop on both sides of its door.
                    for x in [(r[0] + mid) / 2.0, (r[1] + mid) / 2.0] {
                        for x in [x - 0.96, x + 0.96] {
                            // Here and there the pane is gone.
                            gaps.push((local, side, if dice.below(6) == 0 { Gap::Hole(x - 0.9, x + 0.9, 1.0, 2.2) } else { Gap::Window(x) }));
                        }
                    }
                } else if s.shop && side == back {
                    gaps.push((local, side, Gap::Door((r[0] + r[1]) / 2.0)));
                } else {
                    for x in row(r[0], r[1], 3.2) {
                        gaps.push((local, side, pane(dice, x)));
                    }
                }
            } else {
                for x in row(r[0], r[1], if side == s.front { 2.8 } else { 3.6 }) {
                    gaps.push((local, side, pane(dice, x)));
                }
                if side == s.front {
                    gaps.push((local, side, Gap::Window(door)));
                }
            }
        }
        // The end wall away from the stairs.
        let end = if s.west { 1 } else { 3 };
        for z in row(s.lo[1], s.hi[1], 4.4) {
            gaps.push((local, end, Gap::Window(z)));
        }
    }
    gaps
}

/// Walls, floors, stairs and rooms of a house; two of them where it is higher than three storeys.
fn house(p: &mut Plan, dice: &mut Rng, s: &Spec) {
    let c = core(s);
    let parts: &[(u32, u32)] = if s.storeys > 3 { &[(0, 3), (3, 2)] } else { &[(0, 3)] };
    for &(base, most) in parts {
        let count = most.min(s.storeys - base);
        let floor = GROUND + base as f32 * STOREY;
        let gaps = gaps_of(dice, s, &c, base, count);
        for local in 0..count {
            flat_rooms(p, dice, s, &c, base + local, floor + local as f32 * STOREY, &gaps, local);
        }
        let from = p.blocks.len();
        let mut home = p.walls(&Room { lo: s.lo, hi: s.hi, floor, storeys: count, works: Works::Lit, gaps: &gaps });
        // The outer walls in the colour of the house.
        for i in from..p.blocks.len() {
            p.paint.insert(i as u32, FACINGS[s.facing]);
        }
        let top = base + count;
        // The floors above, each with the hole over the flight that comes up through it. The lower of two lays the floor of the upper.
        for g in base + 1..=top {
            if g == s.storeys {
                continue;
            }
            let l = lane(&c, g - 1);
            let y = GROUND + g as f32 * STOREY;
            p.slab(s.lo, s.hi, [y - SLAB, y], &[([l[0], c.z + LANDING], [l[1], c.z + LANDING + RUN])]);
        }
        for g in base..top.min(s.storeys - 1) {
            let l = lane(&c, g);
            let y = GROUND + g as f32 * STOREY;
            let x = (l[0] + l[1]) / 2.0;
            // Up towards z on the one lane, and back on the other.
            let (from, way) = if g % 2 == 0 { (c.z + LANDING, 1.0) } else { (c.z + LANDING + RUN, -1.0) };
            p.flight([x, from], 1, way, 0.575, y, None);
            let ends = ([x, y, from - way * 0.6], [x, y + STOREY, from + way * (RUN + 0.6)]);
            match g - base {
                0 => home.stairs = Some(ends),
                1 => home.upper = Some(ends),
                _ => {}
            }
        }
        for local in 0..count {
            let (g, y) = (base + local, floor + local as f32 * STOREY);
            // The spine between the lanes, and the wall beside the core with a door from each landing.
            // It ends short of the landings: one who turns there would catch on its end.
            partition(p, 1, (c.x[0] + c.x[1]) / 2.0, c.z + LANDING + 0.35, c.z + LANDING + RUN - 0.35, &[], y);
            let (south, north) = (c.z + LANDING / 2.0, c.z + CORE_LONG - LANDING / 2.0);
            partition(p, 1, c.wall, s.lo[1] + 0.1, s.hi[1] - 0.1, &[south, north], y);
            for (axis, across, a, b, doors) in layout(s, &c, g).1 {
                partition(p, axis, across, a, b, &doors, y);
            }
        }
        if top < s.storeys {
            // The upper one stands on it: what ends its blocks is hidden in the floor between them.
            let y = floor + count as f32 * STOREY;
            p.solid(s.lo, [s.lo[0] + 0.05, s.lo[1] + 0.05], [y - 0.15, y - 0.1], Solid::Roof);
            p.houses.push(home);
        } else {
            p.roof(home);
        }
    }
}

/// A room of a flat or of the hotel: what stands in it is chosen by its use, and it is a house of its own within the house, with no walls but those about it.
struct Plot {
    lo: [f32; 2],
    hi: [f32; 2],
    what: Use,
    /// Doors that hang in it: on which side of it, and where along that.
    doors: Vec<(usize, f32)>,
}

/// A wall within: along which axis, where across, from, to, and its doorways.
type Wall = (usize, f32, f32, f32, Vec<f32>);

/// The rooms and inner walls of one storey: flats are two rooms deep, a living room and a kitchen to the street, a bedroom and a bath to the yard; shops and the
/// lobby are open; the hotel has a passage with rooms on both sides.
fn layout(s: &Spec, c: &Core, storey: u32) -> (Vec<Plot>, Vec<Wall>) {
    let (mut rooms, mut walls) = (Vec::new(), Vec::new());
    let r = inner(s, c);
    let mid = (s.lo[1] + s.hi[1]) / 2.0;
    let hotel = s.lo == HOUSES[HOTEL].lo;
    if storey == 0 && (s.shop || hotel) {
        return (rooms, walls);
    }
    if hotel {
        let from = r[0] + 2.4;
        let each = (r[1] - from) / 4.0;
        let doors: Vec<f32> = (0..4).map(|k| from + each * (k as f32 + 0.5)).collect();
        for (half, side) in [-1.0f32, 1.0].into_iter().enumerate() {
            let across = mid + side * 1.4;
            walls.push((0, across, from, r[1], doors.clone()));
            let (a, b) = if side < 0.0 { (s.lo[1], across) } else { (across, s.hi[1]) };
            for k in 1..4 {
                walls.push((1, from + each * k as f32, a + 0.1, b - 0.06, Vec::new()));
            }
            walls.push((1, from, a + 0.1, b - 0.06, Vec::new()));
            for k in 0..4 {
                let what = [Use::Lockers, Use::Lockers, Use::Office, Use::FirstAid][(k + half + storey as usize) % 4];
                let x = from + each * k as f32;
                rooms.push(Plot { lo: [x, a], hi: [if k == 3 { s.hi[0] } else { x + each }, b], what, doors: vec![(if side < 0.0 { 0 } else { 2 }, doors[k])] });
            }
        }
        return (rooms, walls);
    }
    let wide = r[1] - r[0];
    let parts: &[f32] = if wide > 20.0 { &[0.36, 0.28, 0.36] } else { &[0.58, 0.42] };
    // Where the columns begin and end, counted from the core.
    let (start, way, end) = if s.west { (c.wall, 1.0, s.hi[0]) } else { (c.wall, -1.0, s.lo[0]) };
    let mut edges = vec![start];
    let mut sum = 0.0;
    for part in &parts[..parts.len() - 1] {
        sum += part;
        edges.push(start + way * wide * sum);
    }
    edges.push(end);
    let (south, north) = (c.z + LANDING / 2.0, c.z + CORE_LONG - LANDING / 2.0);
    let mut mids = Vec::new();
    for (k, e) in edges.windows(2).enumerate() {
        let (a, b) = (e[0].min(e[1]), e[0].max(e[1]));
        if k != 1 {
            mids.push((a + b) / 2.0);
        }
        for high in [false, true] {
            let street = high == (s.front == 0);
            let what = match (k, street) {
                (0, true) => Use::Living,
                (0, false) => Use::Lockers,
                (1, true) => Use::Canteen,
                (1, false) => Use::FirstAid,
                _ => Use::Lockers,
            };
            let mut doors = Vec::new();
            if k == 0 {
                // The door of the flat, from its landing.
                doors.push((if s.west { 3 } else { 1 }, if high { north } else { south }));
            }
            if k == 1 && !street {
                doors.push((if s.west { 3 } else { 1 }, if high { (s.hi[1] + mid) / 2.0 } else { (s.lo[1] + mid) / 2.0 }));
            }
            let (z0, z1) = if high { (mid, s.hi[1]) } else { (s.lo[1], mid) };
            rooms.push(Plot { lo: [a, z0], hi: [b, z1], what, doors });
        }
    }
    walls.push((0, mid, r[0], r[1], mids));
    for x in &edges[1..edges.len() - 1] {
        walls.push((1, *x, s.lo[1] + 0.1, s.hi[1] - 0.1, vec![(s.lo[1] + mid) / 2.0, (s.hi[1] + mid) / 2.0]));
    }
    (rooms, walls)
}

/// The rooms of a storey as houses of their own, before the house that holds them: their doors and windows, what each is for, and a bulb in each. Gives back

fn flat_rooms(p: &mut Plan, dice: &mut Rng, s: &Spec, c: &Core, storey: u32, floor: f32, gaps: &[(u32, usize, Gap)], local: u32) {
    let r = inner(s, c);
    for room in layout(s, c, storey).0 {
        let (lo, hi) = (room.lo, room.hi);
        let mut openings = Vec::new();
        for (side, along) in room.doors {
            let across = [hi[1], hi[0], lo[1], lo[0]][side];
            let along = amid(along);
            let at = if side % 2 == 0 { [along, floor + 1.2, across] } else { [across, floor + 1.2, along] };
            openings.push(Opening { storey: 0, at, out: side as f32 * std::f32::consts::FRAC_PI_2, window: false, pane: None });
        }
        // The windows of the outer walls that are its own: furniture stands clear of them and day comes in by them. Their glass is that of the house, which keeps
        // them too, as its walls are lit by them: these are said to sit so high that no second pane is put into them.
        for &(_, side, gap) in gaps.iter().filter(|g| g.0 == local) {
            let Gap::Window(at) = gap else { continue };
            let k = side % 2;
            let across = [s.hi[1], s.hi[0], s.lo[1], s.lo[0]][side];
            let edge = [hi[1], hi[0], lo[1], lo[0]][side];
            if (edge - across).abs() < 0.01 && at > lo[k] && at < hi[k] {
                let at = if k == 0 { [at, floor + 2.55, across] } else { [across, floor + 2.55, at] };
                openings.push(Opening { storey: 0, at, out: side as f32 * std::f32::consts::FRAC_PI_2, window: true, pane: None });
            }
        }
        inner_house(p, lo, hi, floor, openings, Works::Lit);
        // Its entry reaches into the room beside it, that of a small room farther: enough of it has to be walked on, and it is the first to hold its middle.
        let reach = if room.what == Use::Canteen || room.what == Use::FirstAid { 3.4 } else { 1.5 };
        p.rooms.push((room.what, area([(lo[0] - reach).max(r[0]), lo[1] + 0.15], [(hi[0] + reach).min(r[1]), hi[1] - 0.15], floor)));
        let m = [(lo[0] + hi[0]) / 2.0 + 0.4, (lo[1] + hi[1]) / 2.0];
        // The ways from doorway to doorway stay free: the furniture knows only of the doors with leaves.
        let doors = doorways(s, c, storey, lo, hi);
        match doors.as_slice() {
            [(door, axis)] => {
                let mut to = *door;
                to[1 - axis] += 1.4 * ((lo[1 - axis] + hi[1 - axis]) / 2.0 - door[1 - axis]).signum();
                clear(p, *door, to, *axis, floor);
            }
            [(first, _), rest @ ..] => rest.iter().for_each(|(door, axis)| clear(p, *door, *first, *axis, floor)),
            [] => {}
        }
        lamp(p, dice, [m[0], floor, m[1]], false);
    }
}

/// The doorways of a room, those with leaves and those without: where, and along which axis their wall runs.
fn doorways(s: &Spec, c: &Core, storey: u32, lo: [f32; 2], hi: [f32; 2]) -> Vec<([f32; 2], usize)> {
    let (rooms, walls) = layout(s, c, storey);
    let mut all = Vec::new();
    for (side, along) in rooms.into_iter().filter(|q| q.lo == lo).flat_map(|q| q.doors) {
        let across = [hi[1], hi[0], lo[1], lo[0]][side];
        all.push((if side % 2 == 0 { [amid(along), across] } else { [across, amid(along)] }, side % 2));
    }
    for (axis, across, _, _, doors) in walls {
        let k = 1 - axis;
        for along in doors.into_iter().map(amid) {
            if ((lo[k] - across).abs() < 0.2 || (hi[k] - across).abs() < 0.2) && along > lo[axis] && along < hi[axis] {
                let mut at = [across; 2];
                at[axis] = along;
                if all.iter().all(|(o, _): &([f32; 2], usize)| (o[0] - at[0]).hypot(o[1] - at[1]) > 0.5) {
                    all.push((at, axis));
                }
            }
        }
    }
    all
}

/// Places from a doorway, first straight out of its wall and then along it, that are kept free of furniture. `axis`: along which the wall runs.
fn clear(p: &mut Plan, door: [f32; 2], to: [f32; 2], axis: usize, floor: f32) {
    let mut turn = door;
    turn[1 - axis] = to[1 - axis];
    // A wall of the same side as that of the door: out of it for a good step before turning.
    if (turn[1 - axis] - door[1 - axis]).abs() < 1.2 {
        turn[1 - axis] = door[1 - axis] + if to[1 - axis] >= door[1 - axis] { 1.2 } else { -1.2 };
    }
    for (a, b) in [(door, turn), (turn, [to[0], to[1]])] {
        let n = ((b[0] - a[0]).hypot(b[1] - a[1]) / 0.35).ceil().max(1.0) as usize;
        p.clear.extend((0..=n).map(|k| { let t = k as f32 / n as f32; [a[0] + (b[0] - a[0]) * t, floor, a[1] + (b[1] - a[1]) * t] }));
    }
}

/// A house within a house, without walls of its own: only what ends its blocks, hidden in the ceiling.
fn inner_house(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], floor: f32, openings: Vec<Opening>, works: Works) {
    let y = floor + HIGH + 0.05;
    p.solid([lo[0] + 0.01, lo[1] + 0.01], [lo[0] + 0.03, lo[1] + 0.03], [y, y + 0.02], Solid::Roof);
    p.houses.push(House { lo, hi, floor, storeys: 1, openings, stairs: None, upper: None, works });
}

/// A lamp a hand under the ceiling over a place on a floor. One of three is dead.
fn lamp(p: &mut Plan, dice: &mut Rng, at: [f32; 3], tube: bool) {
    let burns = dice.below(3) != 0;
    p.lamps.push(Hangs { at: [at[0], at[1] + HIGH - 0.1, at[2]], tube, along_x: true, burns });
}

/// What stands on the floors of a house after all houses are built: tiles, plates, lamps, things to search, and the outside of it.
fn dresses(p: &mut Plan, dice: &mut Rng, n: usize, s: &Spec) {
    let c = core(s);
    let r = inner(s, &c);
    let mid = (s.lo[1] + s.hi[1]) / 2.0;
    let wide = r[1] - r[0];
    let hotel = n == HOTEL;
    for g in 0..s.storeys {
        let y = GROUND + g as f32 * STOREY;
        // The landings of the core are tiled; a bulb on every second one.
        for (a, b) in [(s.lo[1] + 0.1, c.z + LANDING), (c.z + LANDING + RUN, s.hi[1] - 0.1)] {
            keep(p, [c.x[0], a], [c.x[1], b], y, TILES);
        }
        if g % 2 == 0 {
            let z = if g % 4 == 0 { c.z + LANDING / 2.0 } else { c.z + CORE_LONG - LANDING / 2.0 };
            lamp(p, dice, [(c.x[0] + c.x[1]) / 2.0, y, z], false);
        }
        // Doorways inside.
        for (axis, across, _, _, doors) in layout(s, &c, g).1 {
            for d in doors {
                threshold(p, axis, across, d, y);
            }
        }
        // Plates under the ceilings of the hotel and of offices.
        let rooms = layout(s, &c, g).0;
        for room in rooms.iter().filter(|q| hotel || q.what == Use::Office) {
            p.stands([room.lo[0] + 0.1, room.lo[1] + 0.1], [room.hi[0] - 0.1, room.hi[1] - 0.1], [y + HIGH - 0.03, y + HIGH], Solid::Floor, PLATES);
        }
        let what = match (g, s.shop, hotel) {
            (0, true, _) => [Use::Stores, Use::Canteen, Use::Workshop, Use::FirstAid][n % 4],
            (0, _, true) => Use::Office,
            (0, ..) => [Use::Canteen, Use::Lockers][n % 2],
            (_, _, true) => [Use::Lockers, Use::Office, Use::FirstAid][g as usize % 3],
            _ => [Use::Office, Use::Lockers, Use::Canteen, Use::FirstAid][(n + g as usize) % 4],
        };
        if g == 0 && (s.shop || hotel) {
            p.rooms.push((what, area([r[0], s.lo[1] + 0.1], [r[1], s.hi[1] - 0.1], y)));
            for k in 0..3 {
                lamp(p, dice, [r[0] + wide * (k as f32 + 0.5) / 3.0, y, mid + if k == 1 { -2.0 } else { 2.0 }], true);
            }
        }
        // Against the end wall; the rooms of the hotel have their own.
        if hotel && g > 0 {
            searched(p, what.furniture(), [r[0] + 5.0, s.lo[1]], 0, y, what);
            searched(p, what.furniture(), [r[1] - 4.0, s.hi[1]], 2, y, what);
            lamp(p, dice, [r[0] + 10.0, y, mid], false);
        } else {
            let (wall, side) = if s.west { (s.hi[0], 3) } else { (s.lo[0], 1) };
            let z = if dice.below(2) == 0 { s.lo[1] + 2.2 } else { s.hi[1] - 2.2 };
            searched(p, what.furniture(), [wall, z], side, y, what);
        }
        if g % 2 == 0 {
            p.floors.push(([r[0] + wide * 0.3, y, mid + if dice.below(2) == 0 { 2.2 } else { -2.2 }], what));
        }
    }
    facade(p, dice, s);
    entrance(p, dice, s);
    if s.shop {
        shop(p, dice, s, &c);
    }
}

/// Over the door to the stairs a roof on two brackets with a step under it, dishes on the front, and grass in the joints along the walls.
fn entrance(p: &mut Plan, dice: &mut Rng, s: &Spec) {
    let c = core(s);
    let door = amid((c.x[0] + c.x[1]) / 2.0);
    for front in [s.front, (s.front + 2) % 4] {
        let face = |from: f32, to: f32, near: f32, far: f32| before(&Spec { front, ..*s }, from, to, near, far);
        let (a, b) = face(door - 1.1, door + 1.1, 0.1, 1.2);
        p.stands(a, b, [GROUND + 2.45, GROUND + 2.6], Solid::Wall, shade(STONE, 0.7));
        for x in [door - 1.0, door + 0.92] {
            let (a, b) = face(x, x + 0.08, 0.1, 0.6);
            p.stands(a, b, [GROUND + 2.25, GROUND + 2.45], Solid::Wall, IRON);
        }
        let (a, b) = face(door - 1.0, door + 1.0, 0.1, 0.9);
        p.stands(a, b, [GROUND, GROUND + 0.09], Solid::Floor, shade(STONE, 0.8));
        let mut x = s.lo[0];
        while x < s.hi[0] - 1.5 {
            let long = dice.range_f32(0.5, 2.4);
            if (x + long / 2.0 - door).abs() > 2.0 && dice.below(2) == 0 {
                let (a, b) = face(x, (x + long).min(s.hi[0]), 0.2, 0.2 + dice.range_f32(0.15, 0.45));
                p.stands(a, b, [GROUND, GROUND + 0.015], Solid::Floor, GRASS);
            }
            x += long + 0.4;
        }
    }
    // Dishes: a pale round on an arm, here as two crossed plates.
    for _ in 0..s.storeys {
        let x = dice.range_f32(s.lo[0] + 1.0, s.hi[0] - 1.0);
        let y = GROUND + STOREY * (1 + dice.below(s.storeys.max(2) - 1)) as f32 + 2.4;
        let (a, b) = before(s, x - 0.36, x + 0.36, 0.34, 0.4);
        p.stands(a, b, [y + 0.08, y + 0.5], Solid::Wall, [176.0, 176.0, 170.0]);
        p.stands([a[0] + 0.12, a[1]], [b[0] - 0.12, b[1]], [y, y + 0.58], Solid::Wall, [176.0, 176.0, 170.0]);
        let (a, b) = before(s, x - 0.03, x + 0.03, 0.1, 0.34);
        p.stands(a, b, [y + 0.26, y + 0.32], Solid::Wall, IRON);
    }
}

/// Something to search.
fn searched(p: &mut Plan, chest: Chest, at: [f32; 2], side: usize, floor: f32, room: Use) {
    p.chest(chest, at, side, floor, room);
}

/// The outside of a house: bands between the storeys, pilasters at the corners, a parapet and what stands on the roof.
fn facade(p: &mut Plan, dice: &mut Rng, s: &Spec) {
    let paint = shade(FACINGS[s.facing], dice.range_f32(0.9, 1.08));
    let (lo, hi) = (s.lo, s.hi);
    let top = GROUND + s.storeys as f32 * STOREY;
    let band = |p: &mut Plan, y: [f32; 2], out: f32, c: C| {
        for (a, b) in [([lo[0] - out, lo[1] - out], [hi[0] + out, lo[1] - 0.1]), ([lo[0] - out, hi[1] + 0.1], [hi[0] + out, hi[1] + out]), ([lo[0] - out, lo[1] - 0.1], [lo[0] - 0.1, hi[1] + 0.1]), ([hi[0] + 0.1, lo[1] - 0.1], [hi[0] + out, hi[1] + 0.1])] {
            p.stands(a, b, y, Solid::Wall, c);
        }
    };
    for g in 1..s.storeys {
        let y = GROUND + g as f32 * STOREY;
        band(p, [y - 0.3, y + 0.05], 0.18, shade(STONE, 0.8));
    }
    // A cornice under the parapet.
    band(p, [top - 0.3, top - 0.05], 0.34, shade(STONE, 0.85));
    band(p, [top - 0.05, top + 0.7], 0.16, shade(paint, 0.85));
    fronts(p, dice, s);
    // The tall ones have their fronts parted by pilasters, every second window.
    if s.storeys > 3 {
        let r = inner(s, &core(s));
        let n = row(r[0], r[1], 3.0).len();
        for k in (1..n).step_by(2) {
            let x = r[0] + (r[1] - r[0]) * k as f32 / n as f32;
            let (a, b) = before(s, x - 0.18, x + 0.18, 0.1, 0.24);
            p.stands(a, b, [GROUND + STOREY, top], Solid::Wall, paint);
        }
    }
    for (x, z) in [(lo[0], lo[1]), (hi[0], lo[1]), (lo[0], hi[1]), (hi[0], hi[1])] {
        block(p, [x, z], [0.24, 0.24], [GROUND, top], paint);
    }
    for _ in 0..2 {
        let at = [dice.range_f32(lo[0] + 2.0, hi[0] - 2.0), dice.range_f32(lo[1] + 2.0, hi[1] - 2.0)];
        if dice.below(2) == 0 {
            block(p, at, [0.35, 0.35], [top, top + 1.4], [140.0, 100.0, 80.0]);
            block(p, at, [0.45, 0.45], [top + 1.4, top + 1.55], IRON);
        } else {
            block(p, at, [1.1, 0.9], [top + 0.4, top + 1.7], [120.0, 128.0, 132.0]);
            for dx in [-0.9, 0.9] {
                block(p, [at[0] + dx, at[1]], [0.07, 0.07], [top, top + 0.4], IRON);
            }
        }
    }
}

/// What hangs on and stands against the two long faces of a house: a plinth that leaves the doors free, drain pipes, sills, shutters, boxes that once
/// cooled, boards over windows below, and rubbish.
fn fronts(p: &mut Plan, dice: &mut Rng, s: &Spec) {
    let c = core(s);
    let r = inner(s, &c);
    let door = amid((c.x[0] + c.x[1]) / 2.0);
    let shutters = s.facing % 2 == 1;
    for front in [s.front, (s.front + 2) % 4] {
        let face = |from: f32, to: f32, near: f32, far: f32| before(&Spec { front, ..*s }, from, to, near, far);
        let street = front == s.front;
        let mut doors = vec![door];
        if s.shop {
            doors.push(amid((r[0] + r[1]) / 2.0));
        }
        doors.sort_by(f32::total_cmp);
        let mut from = s.lo[0];
        for (a, b) in doors.into_iter().map(|d| (d - 0.75, d + 0.75)).chain([(s.hi[0], s.hi[0])]) {
            if a - from > 0.1 {
                let (lo, hi) = face(from, a, 0.1, 0.2);
                p.stands(lo, hi, [GROUND, GROUND + 0.45], Solid::Wall, [86.0, 82.0, 78.0]);
            }
            from = b;
        }
        let top = GROUND + s.storeys as f32 * STOREY;
        let pipe = if s.west == street { s.hi[0] - 0.55 } else { s.lo[0] + 0.45 };
        let (lo, hi) = face(pipe, pipe + 0.11, 0.1, 0.22);
        p.stands(lo, hi, [GROUND, top], Solid::Wall, [78.0, 84.0, 86.0]);
        let windows = row(r[0], r[1], if street { 3.0 } else { 4.2 });
        for g in 1..s.storeys {
            let y = GROUND + g as f32 * STOREY;
            for x in &windows {
                if street {
                    let (lo, hi) = face(x - 1.0, x + 1.0, 0.1, 0.24);
                    p.stands(lo, hi, [y + 0.9, y + 1.0], Solid::Wall, STONE);
                }
                if street && shutters && dice.below(4) != 0 {
                    for a in [x - 1.4, x + 0.92] {
                        let (lo, hi) = face(a, a + 0.48, 0.1, 0.16);
                        p.stands(lo, hi, [y + 1.0, y + 2.2], Solid::Wall, [70.0, 92.0, 80.0]);
                    }
                }
                if dice.below(5) == 0 {
                    let (lo, hi) = face(x - 0.4, x + 0.4, 0.1, 0.42);
                    p.stands(lo, hi, [y + 0.3, y + 0.82], Solid::Wall, [166.0, 166.0, 158.0]);
                }
            }
        }
        // Boards nailed over some windows below, and bags and a bin by the wall.
        if !(s.shop && street) {
            for x in row(r[0], r[1], 3.6) {
                if dice.below(2) == 0 {
                    for low in [1.05, 1.65] {
                        let (lo, hi) = face(x - 1.05, x + 1.05, 0.1, 0.17);
                        let low = low + dice.range_f32(-0.05, 0.08);
                        p.stands(lo, hi, [GROUND + low, GROUND + low + 0.34], Solid::Wall, shade(BOARDS, dice.range_f32(0.85, 1.15)));
                    }
                }
            }
        }
        if !s.shop || !street {
            let x = dice.range_f32(r[0] + 0.5, r[1] - 2.5);
            if (x - door).abs() > 2.0 {
                let (lo, _) = face(x, x, 0.65, 0.65);
                rubbish(p, dice, [lo[0], lo[1]]);
            }
        }
    }
}

/// Black bags heaped up, and a bin beside them.
fn rubbish(p: &mut Plan, dice: &mut Rng, at: [f32; 2]) {
    let seed = lot(at[0], at[1]);
    put(p, Out::RubbishBags { seed }, at, GROUND, dice.below(4));
    let c = [[64.0, 92.0, 72.0], [70.0, 78.0, 92.0], [98.0, 90.0, 80.0]][dice.below(3) as usize];
    put(p, Out::Bin { what: Bin::Wheeled, c, seed: seed ^ 7 }, [at[0] + 1.3, at[1]], GROUND, dice.below(4));
}

/// An iron fence from one place to another along an axis, field by field.
fn fence(p: &mut Plan, a: [f32; 2], b: [f32; 2]) {
    let k = usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs());
    let n = ((b[k] - a[k]) / 2.5).round().max(1.0) as usize;
    for i in 0..n {
        let mut at = a;
        at[k] = a[k] + 2.5 * i as f32 + 1.25;
        put(p, Out::IronFence { seed: lot(at[0], at[1]) }, at, GROUND, k as u32);
    }
}


/// Wherever a square of open ground as large as a room has nothing on it, something is put down: a heap, crates, a barrier or rubbish.
fn fills(p: &mut Plan, dice: &mut Rng) {
    let mut taken = bare_grid(p);
    for z in 0..CELLS - ROOMY {
        for x in 0..CELLS - ROOMY {
            if !free(&taken, x, z) {
                continue;
            }
            let at = [LOW + (x + ROOMY / 2) as f32 + dice.range_f32(-0.8, 0.8), LOW + (z + ROOMY / 2) as f32 + dice.range_f32(-0.8, 0.8)];
            let (first, thing) = (p.blocks.len(), p.things.len());
            // The square is kept clear of heaps: there a bench stands.
            let square = (36.0..64.0).contains(&at[0]) && (30.0..58.0).contains(&at[1]);
            match if square { 5 } else { dice.below(5) } {
                5 => bench(p, at, dice.below(4)),
                0 | 1 => rubble(p, dice, at),
                2 => litter(p, dice, at),
                3 => rubbish(p, dice, at),
                _ => barrier(p, at, dice.below(2) as usize),
            }
            for b in &p.blocks[first..] {
                marks(&mut taken, b.lo, b.hi);
            }
            for t in &p.things[thing..] {
                marks(&mut taken, t.at.map(|v| v - 0.3), t.at.map(|v| v + 0.3));
            }
        }
    }
}

/// The town in squares of a metre, and how many of them make a square that is too empty.
const CELLS: usize = (HIGH_END - LOW) as usize;
const ROOMY: usize = 8;

/// Which squares have something on them, or need nothing: houses, the roadways, the lawns, the ways out and where one begins.
fn bare_grid(p: &Plan) -> Vec<bool> {
    let mut taken = vec![false; CELLS * CELLS];
    let stands = p.blocks.iter().filter(|b| b.y[0] < GROUND + 2.0 && b.y[1] > GROUND + 0.1).map(|b| (b.lo, b.hi));
    let flat = super::land::Land::flat(SIZE);
    let things: Vec<Rect> = p.things.iter().filter(|t| t.y.is_some_and(|y| y < GROUND + 1.0)).flat_map(|t| {
        let middle = (t.at.map(|v| v - 0.3), t.at.map(|v| v + 0.3));
        t.hull(&flat).into_iter().filter(|(b, _)| b.y[0] < GROUND + 2.0).map(|(b, _)| (b.lo, b.hi)).chain([middle])
    }).collect();
    let houses = p.houses.iter().map(|h| (h.lo, h.hi));
    let mut need_nothing: Vec<Rect> = vec![([LOW, 81.0], [HIGH_END, 95.0])];
    need_nothing.extend([(56.0, 99.0, HIGH_END), (112.0, 99.0, HIGH_END), (72.0, LOW, 77.0), (128.0, LOW, 77.0)].map(|(x, a, b)| ([x + 1.8, a], [x + 6.2, b])));
    need_nothing.extend(p.meadows.iter().filter(|m| m.cover != Cover::Road).map(|m| (m.lo, m.hi)));
    need_nothing.extend(p.exits.iter().map(|e| (e.area.lo, e.area.hi)));
    need_nothing.extend(p.starts.iter().map(|s| ([s[0] - 1.0, s[2] - 1.0], [s[0] + 1.0, s[2] + 1.0])));
    for (lo, hi) in stands.chain(things).chain(houses).chain(need_nothing) {
        marks(&mut taken, lo, hi);
    }
    taken
}

fn marks(taken: &mut [bool], lo: [f32; 2], hi: [f32; 2]) {
    let cell = |v: f32| ((v - LOW).max(0.0) as usize).min(CELLS);
    for j in cell(lo[1])..cell(hi[1] + 0.999) {
        for i in cell(lo[0])..cell(hi[0] + 0.999) {
            taken[j * CELLS + i] = true;
        }
    }
}

fn free(taken: &[bool], x: usize, z: usize) -> bool {
    (z..z + ROOMY).all(|j| !taken[j * CELLS + x..j * CELLS + x + ROOMY].iter().any(|t| *t))
}

/// Before the face of a house: from its wall outwards by so much, between two places along it.
fn before(s: &Spec, from: f32, to: f32, near: f32, far: f32) -> Rect {
    if s.front == 0 {
        ([from, s.hi[1] + near], [to, s.hi[1] + far])
    } else {
        ([from, s.lo[1] - far], [to, s.lo[1] - near])
    }
}

/// A shop: a board over the front, an awning, a counter and shelves.
fn shop(p: &mut Plan, dice: &mut Rng, s: &Spec, c: &Core) {
    let r = inner(s, c);
    let sign = [[66.0, 104.0, 90.0], [134.0, 62.0, 48.0], [62.0, 84.0, 124.0], [172.0, 128.0, 54.0]][dice.below(4) as usize];
    let (a, b) = before(s, r[0] + 0.5, r[1] - 0.5, 0.1, 0.24);
    p.stands(a, b, [GROUND + 2.62, GROUND + 3.05], Solid::Wall, sign);
    // Striped cloth over the panes, not over the door.
    let mid = (r[0] + r[1]) / 2.0;
    for x in [(r[0] + mid) / 2.0, (r[1] + mid) / 2.0] {
        for k in 0..4 {
            let (a, b) = before(s, x - 1.4 + 0.7 * k as f32, x - 0.7 + 0.7 * k as f32, 0.1, 1.1);
            p.stands(a, b, [GROUND + 2.5, GROUND + 2.58], Solid::Wall, if k % 2 == 0 { sign } else { WHITE });
        }
        // A shutter left half down over one of the two panes, in its slats.
        if dice.below(3) != 0 {
            let x = x + if dice.below(2) == 0 { -0.96 } else { 0.96 };
            for k in 0..5 {
                let (a, b) = before(s, x - 0.92, x + 0.92, 0.12, 0.17);
                let top = 2.42 - 0.13 * k as f32;
                p.stands(a, b, [GROUND + top - 0.11, GROUND + top], Solid::Wall, shade([118.0, 122.0, 118.0], 0.9 + 0.04 * (k % 2) as f32));
            }
        }
    }
    // Inside: a counter on the side of the stairs and shelves in rows.
    let inward = if s.front == 0 { -1.0 } else { 1.0 };
    let face = if s.front == 0 { s.hi[1] } else { s.lo[1] };
    let z = face + inward * 4.0;
    boxed(p, [r[0] + 1.6, z - 0.35], [r[0] + 4.4, z + 0.35], 0.0, 1.05, TABLE);
    // In the middle of the floor: stock on pallets, crates and a trolley.
    let far = face + inward * 7.5;
    for (k, x) in [r[0] + 3.0, mid + 1.8, r[1] - 3.2].into_iter().enumerate() {
        let what = [Out::Pallets { n: 2 + dice.below(4), seed: lot(x, far) }, Out::Crates { seed: lot(far, x) }, Out::Trolley { seed: lot(x, x) }][(k + dice.below(3) as usize) % 3].clone();
        put(p, what, [x, far + dice.range_f32(-0.5, 0.5)], GROUND, dice.below(4));
    }
}

/// Balconies on the front of the flats, one before every other window.
fn balconies(p: &mut Plan, dice: &mut Rng, s: &Spec) {
    let r = inner(s, &core(s));
    for g in 1..s.storeys {
        let y = GROUND + g as f32 * STOREY;
        for (n, x) in row(r[0], r[1], 3.0).into_iter().enumerate() {
            if (n + g as usize) % 2 == 1 {
                continue;
            }
            let (a, b) = before(s, x - 1.4, x + 1.4, 0.1, 1.3);
            p.stands(a, b, [y - 0.2, y], Solid::Floor, CONCRETE);
            let (a, b) = before(s, x - 1.4, x + 1.4, 1.24, 1.3);
            p.stands(a, b, [y + 0.95, y + 1.02], Solid::Wall, IRON);
            p.stands(a, b, [y + 0.12, y + 0.6], Solid::Wall, shade(FACINGS[(s.facing + n) % 5], 0.85));
            for side in [x - 1.4, x + 1.34] {
                let (a, b) = before(s, side, side + 0.06, 0.1, 1.3);
                p.stands(a, b, [y + 0.95, y + 1.02], Solid::Wall, IRON);
                p.stands(a, b, [y, y + 0.14], Solid::Wall, IRON);
            }
            let (a, b) = before(s, x - 0.7, x - 0.7, 0.65, 0.65);
            match dice.below(5) {
                0 => put(p, Out::Crates { seed: lot(x, y) }, [a[0], b[1]], y, 0),
                1 => put(p, Out::Jerrycans { seed: lot(y, x) }, [a[0] + 1.2, b[1]], y, 0),
                2 => put(p, Out::RubbishBags { seed: lot(x, x + y) }, [a[0] + 0.4, b[1]], y, 0),
                3 => {
                    let (a, b) = before(s, x - 1.1, x - 0.6, 0.4, 0.9);
                    p.stands(a, b, [y, y + 0.5], Solid::Wall, [96.0, 120.0, 70.0]);
                }
                _ => {}
            }
        }
    }
}

/// The front of the hotel: a canopy on posts over the pavement, and in the lobby a reception, pillars and seats.
fn hotel(p: &mut Plan, s: &Spec) {
    let x = (s.lo[0] + s.hi[0]) / 2.0;
    let z = s.hi[1];
    p.stands([x - 5.0, z + 0.1], [x + 5.0, z + 3.8], [GROUND + 3.0, GROUND + 3.25], Solid::Floor, [112.0, 40.0, 40.0]);
    boxed(p, [x - 5.1, z + 3.7], [x + 5.1, z + 3.95], 2.85, 3.4, [196.0, 162.0, 84.0]);
    for dx in [-4.7, -1.8, 1.8, 4.7] {
        boxed(p, [x + dx - 0.12, z + 3.4], [x + dx + 0.12, z + 3.64], 0.0, 3.0, [196.0, 162.0, 84.0]);
    }
    keep(p, [x - 4.0, z + 0.1], [x + 4.0, z + 3.4], GROUND, [128.0, 52.0, 48.0]);
    // Reception, its wall of keys, pillars, two groups of seats, and luggage left behind.
    boxed(p, [x + 6.0, z - 9.0], [x + 11.0, z - 8.3], 0.0, 1.1, [120.0, 82.0, 56.0]);
    boxed(p, [x + 5.9, z - 9.1], [x + 11.1, z - 8.2], 1.1, 1.18, STONE);
    boxed(p, [x + 6.5, z - 11.6], [x + 10.5, z - 11.3], 0.0, 2.4, [94.0, 66.0, 48.0]);
    for (dx, dz) in [(-6.0, -5.0), (-6.0, -11.0), (4.0, -5.0), (4.0, -11.0)] {
        block(p, [x + dx, z + dz], [0.3, 0.3], [GROUND, GROUND + HIGH], STONE);
    }
    for (dx, dz) in [(-2.0, -5.0), (-2.0, -11.0)] {
        for (side, deep) in [(-1.3f32, 0.45f32), (1.3, 0.45)] {
            boxed(p, [x + dx - 1.1, z + dz + side - deep], [x + dx + 1.1, z + dz + side + deep], 0.0, 0.45, [86.0, 104.0, 96.0]);
            let back = z + dz + side + deep * side.signum();
            boxed(p, [x + dx - 1.1, back - 0.12], [x + dx + 1.1, back + 0.12], 0.45, 1.0, [76.0, 92.0, 86.0]);
        }
        boxed(p, [x + dx - 0.6, z + dz - 0.35], [x + dx + 0.6, z + dz + 0.35], 0.0, 0.4, TABLE);
    }
    boxed(p, [x + 12.6, z - 6.0], [x + 13.4, z - 5.5], 0.0, 0.6, [110.0, 76.0, 52.0]);
    boxed(p, [x + 12.9, z - 5.4], [x + 13.5, z - 5.0], 0.0, 0.45, [60.0, 74.0, 96.0]);
}

/// The theatre: a foyer, a balcony over it that looks down into a hall with a stage and rows of seats.
fn theatre_house(p: &mut Plan) {
    let (lo, hi) = THEATRE;
    let mid = (lo[0] + hi[0]) / 2.0;
    let mut gaps = vec![
        (0, 2, Gap::Door(mid - 5.0)), (0, 2, Gap::Door(mid)), (0, 2, Gap::Door(mid + 5.0)),
        (0, 3, Gap::Door(lo[1] + 13.0)), (0, 1, Gap::Door(lo[1] + 13.0)),
        // Out of the back of the stage.
        (0, 0, Gap::Door(lo[0] + 3.0)),
    ];
    for x in [lo[0] + 4.0, mid - 7.0, mid, mid + 7.0, hi[0] - 4.0] {
        gaps.push((1, 2, Gap::Window(x)));
    }
    for z in [lo[1] + 5.0, lo[1] + 12.0, lo[1] + 19.0] {
        gaps.push((1, 1, Gap::Window(z)));
        gaps.push((1, 3, Gap::Window(z)));
    }
    // A hall, as its upper floor goes only over the foyer: nothing is put there by itself.
    let from = p.blocks.len();
    let mut home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 2, works: Works::Hall, gaps: &gaps });
    for i in from..p.blocks.len() {
        p.paint.insert(i as u32, [134.0, 112.0, 90.0]);
    }
    // The balcony, and the stairs to it at the west end of the foyer.
    let front = lo[1] + 7.5;
    let stairs = lo[0] + 0.9;
    p.slab(lo, [hi[0], front], [ABOVE - SLAB, ABOVE], &[([lo[0] + 0.1, lo[1] + 2.0], [lo[0] + 1.7, lo[1] + 2.0 + RUN])]);
    p.flight([stairs, lo[1] + 2.0], 1, 1.0, 0.8, GROUND, None);
    home.stairs = Some(([stairs, GROUND, lo[1] + 1.4], [stairs, ABOVE, lo[1] + 2.0 + RUN + 0.6]));
    // Between foyer and hall, three ways in.
    partition(p, 0, front - 0.1, lo[0] + 0.1, hi[0] - 0.1, &[mid - 8.0, mid, mid + 8.0], GROUND);
    p.roof(home);
}

/// Stage, curtain, seats, and on the street the colonnade with its gable.
fn theatre_things(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = THEATRE;
    let mid = (lo[0] + hi[0]) / 2.0;
    let front = lo[1] + 7.5;
    p.rooms.push((Use::Hall, area([lo[0], front], hi, GROUND)));
    p.rooms.push((Use::Office, area(lo, [hi[0], front - 0.2], GROUND)));
    p.rooms.push((Use::Hall, area(lo, [hi[0], front], ABOVE)));
    // The rail of the balcony and of the well of its stairs.
    p.rail([lo[0] + 0.1, front - 0.08], [hi[0] - 0.1, front - 0.08], ABOVE);
    p.rail([lo[0] + 1.75, lo[1] + 2.0], [lo[0] + 1.75, lo[1] + 2.0 + RUN - 0.4], ABOVE);
    p.rail([lo[0] + 0.1, lo[1] + 2.0], [lo[0] + 1.75, lo[1] + 2.0], ABOVE);
    // The stage: a step up, boards, the curtain drawn back and the frame about it.
    let stage = hi[1] - 6.0;
    p.stands([lo[0] + 0.1, stage], [hi[0] - 0.1, hi[1] - 0.1], [GROUND, GROUND + 0.45], Solid::Floor, [134.0, 100.0, 70.0]);
    for (a, b) in [(lo[0] + 0.1, lo[0] + 4.0), (hi[0] - 4.0, hi[0] - 0.1)] {
        boxed(p, [a, stage], [b, stage + 0.4], 0.45, HIGH + STOREY - 0.6, CURTAIN);
    }
    for k in 0..6 {
        for x in [lo[0] + 4.2 + 0.5 * k as f32, hi[0] - 4.5 - 0.5 * k as f32] {
            boxed(p, [x, stage + 0.1], [x + 0.3, stage + 0.55], 0.45, 4.6, shade(CURTAIN, 0.8));
        }
    }
    boxed(p, [lo[0] + 0.1, stage - 0.05], [hi[0] - 0.1, stage + 0.45], HIGH + STOREY - 1.5, HIGH + STOREY - 0.3, CURTAIN);
    // What was left of the last play.
    boxed(p, [mid - 6.0, hi[1] - 2.2], [mid - 2.0, hi[1] - 1.9], 0.45, 2.9, [110.0, 130.0, 150.0]);
    boxed(p, [mid + 3.0, hi[1] - 2.6], [mid + 5.0, hi[1] - 1.4], 0.45, 1.5, BOXES[0]);
    // Rows of seats with a way in the middle and along both walls; some are broken out.
    for row in 0..6 {
        let z = front + 2.0 + 1.6 * row as f32;
        for (a, b) in [(lo[0] + 2.5, mid - 1.3), (mid + 1.3, hi[0] - 2.5)] {
            let benches = ((b - a) / 2.4) as usize;
            for k in 0..benches {
                if dice.below(9) == 0 {
                    continue;
                }
                let x = a + 2.4 * k as f32;
                let c = shade(CURTAIN, dice.range_f32(0.85, 1.15));
                boxed(p, [x + 0.08, z], [x + 2.32, z + 0.5], 0.0, 0.45, c);
                boxed(p, [x + 0.08, z - 0.12], [x + 2.32, z], 0.0, 0.95, shade(c, 0.75));
            }
        }
    }
    // Along the front: columns, their beam and a stepped gable.
    for k in 0..8 {
        let x = lo[0] + 1.2 + (hi[0] - lo[0] - 2.4) * k as f32 / 7.0;
        block(p, [x, lo[1] - 2.6], [0.5, 0.5], [GROUND, GROUND + 0.35], STONE);
        block(p, [x, lo[1] - 2.6], [0.34, 0.34], [GROUND + 0.35, GROUND + 5.4], shade(STONE, 1.12));
        block(p, [x, lo[1] - 2.6], [0.48, 0.48], [GROUND + 5.4, GROUND + 5.7], STONE);
    }
    p.stands([lo[0], lo[1] - 3.2], [hi[0], lo[1] - 0.1], [GROUND + 5.7, GROUND + 6.4], Solid::Floor, STONE);
    for (n, narrow) in [0.0f32, 3.5, 7.5, 12.0].into_iter().enumerate() {
        let y = GROUND + 6.4 + 0.55 * n as f32;
        p.stands([lo[0] + narrow, lo[1] - 3.1], [hi[0] - narrow, lo[1] - 2.6], [y, y + 0.55], Solid::Wall, shade(STONE, 1.0 + 0.03 * n as f32));
    }
    // The high house of the fly floor behind it, and boards for the posters.
    p.stands([lo[0] + 3.0, hi[1] - 9.0], [hi[0] - 3.0, hi[1] - 1.0], [TOP, TOP + 3.4], Solid::Wall, [150.0, 132.0, 120.0]);
    p.stands([lo[0] + 2.6, hi[1] - 9.4], [hi[0] - 2.6, hi[1] - 0.6], [TOP + 3.4, TOP + 3.7], Solid::Wall, IRON);
    for x in [mid - 9.0, mid + 9.0] {
        boxed(p, [x - 1.0, lo[1] - 0.22], [x + 1.0, lo[1] - 0.1], 0.6, 2.7, [184.0, 150.0, 92.0]);
    }
    // In the foyer: a ticket booth, benches to wait on and pillars with old bills.
    put(p, Out::Booth { c: [120.0, 92.0, 66.0], seed: 31 }, [lo[0] + 7.0, lo[1] + 2.2], GROUND, 0);
    for x in [mid - 7.5, mid + 2.5, mid + 11.0] {
        put(p, Out::Bench { c: [126.0, 60.0, 50.0], seed: lot(x, lo[1]) }, [x, lo[1] + 4.0], GROUND, 0);
    }
    put(p, Out::NoticePillar { seed: 32 }, [hi[0] - 4.0, lo[1] + 2.5], GROUND, 0);
    for x in [lo[0] + 6.0, mid, hi[0] - 6.0] {
        lamp(p, dice, [x, GROUND, lo[1] + 3.5], true);
        lamp(p, dice, [x, ABOVE, lo[1] + 5.0], true);
        lamp(p, dice, [x, ABOVE, front + 8.0], true);
    }
    searched(p, Chest::Cabinet, [hi[0], lo[1] + 3.0], 3, GROUND, Use::Office);
    searched(p, Chest::Locker, [mid - 10.0, lo[1]], 0, GROUND, Use::Lockers);
    searched(p, Chest::Crate, [mid + 8.0, hi[1]], 2, GROUND + 0.45, Use::Stores);
    searched(p, Chest::Crate, [hi[0], lo[1] + 22.0], 3, GROUND + 0.45, Use::Stores);
    searched(p, Chest::Cabinet, [mid + 9.0, lo[1]], 0, ABOVE, Use::Office);
    p.floors.extend([([mid, GROUND, front + 11.6], Use::Hall), ([mid - 3.0, GROUND + 0.45, stage + 3.0], Use::Stores), ([mid + 6.0, ABOVE, lo[1] + 3.0], Use::Office)]);
}

/// The house of the boss: no window below, boards above, two doors, and the strongroom in a corner behind a locked one.
fn boss_house(p: &mut Plan) {
    // The strongroom first: it stands within the other.
    let (a, b) = STRONG;
    let door = (a[0] + b[0]) / 2.0;
    let home = p.walls(&Room { lo: a, hi: b, floor: GROUND, storeys: 1, works: Works::Dim, gaps: &[(0, 0, Gap::Door(door))] });
    p.solid(a, [a[0] + 0.05, a[1] + 0.05], [GROUND + HIGH - 0.1, GROUND + HIGH - 0.05], Solid::Roof);
    p.houses.push(home);
    p.locks.push(([amid(door), GROUND, b[1]], STRONG_KEY));

    let (lo, hi) = BOSS;
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let mut gaps = vec![(0, 0, Gap::Door(mid[0] + 3.0)), (0, 3, Gap::Door(hi[1] - 3.0))];
    for (side, places) in [(0, [lo[0] + 4.0, mid[0], hi[0] - 4.0]), (2, [lo[0] + 10.0, mid[0] + 3.0, hi[0] - 3.0])] {
        for x in places {
            gaps.push((1, side, Gap::Window(x)));
        }
    }
    for z in [lo[1] + 5.0, hi[1] - 5.0] {
        gaps.push((1, 1, Gap::Window(z)));
        gaps.push((1, 3, Gap::Window(z)));
    }
    let mut home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 2, works: Works::Lit, gaps: &gaps });
    let x = hi[0] - 0.9;
    let from = lo[1] + 3.0;
    p.slab(lo, hi, [ABOVE - SLAB, ABOVE], &[([hi[0] - 1.7, from], [hi[0] - 0.1, from + RUN])]);
    p.flight([x, from], 1, 1.0, 0.8, GROUND, None);
    home.stairs = Some(([x, GROUND, from - 0.6], [x, ABOVE, from + RUN + 0.6]));
    partition(p, 1, mid[0] - 1.0, lo[1] + 0.1, hi[1] - 0.1, &[mid[1] + 3.0, lo[1] + 2.0], GROUND);
    partition(p, 0, mid[1], mid[0] - 1.0, hi[0] - 2.4, &[mid[0] + 3.0], ABOVE);
    p.roof(home);
}

/// What the boss keeps, the boards over his windows and the sandbags about his yard.
fn boss_things(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = BOSS;
    let (a, b) = STRONG;
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    p.rooms.push((Use::Strongroom, area(a, b, GROUND)));
    // Nothing is put into it but its chests.
    keep(p, [a[0] + 0.9, a[1] + 0.9], [b[0] - 0.3, b[1] - 0.3], GROUND, CONCRETE);
    p.rooms.push((Use::Workshop, area([mid[0] - 1.0, lo[1]], hi, GROUND)));
    p.rooms.push((Use::Lockers, area(lo, hi, ABOVE)));
    p.rail([hi[0] - 1.75, lo[1] + 3.0], [hi[0] - 1.75, lo[1] + 3.0 + RUN - 0.5], ABOVE);
    p.rail([hi[0] - 1.75, lo[1] + 3.0], [hi[0] - 0.1, lo[1] + 3.0], ABOVE);
    for (at, side, chest) in [([a[0], a[1] + 1.6], 1, Chest::Crate), ([a[0], a[1] + 4.0], 1, Chest::Crate), ([a[0] + 3.4, a[1]], 0, Chest::Cabinet), ([a[0] + 5.0, a[1]], 0, Chest::Cabinet)] {
        searched(p, chest, at, side, GROUND, Use::Strongroom);
    }
    searched(p, Chest::Tools, [mid[0] + 1.0, lo[1]], 0, GROUND, Use::Workshop);
    searched(p, Chest::Locker, [lo[0] + 11.5, hi[1]], 2, ABOVE, Use::Lockers);
    searched(p, Chest::Locker, [lo[0] + 7.0, lo[1]], 0, ABOVE, Use::Lockers);
    searched(p, Chest::Cabinet, [lo[0], mid[1]], 1, ABOVE, Use::Office);
    threshold(p, 1, mid[0] - 1.0, mid[1] + 3.0, GROUND);
    threshold(p, 1, mid[0] - 1.0, lo[1] + 2.0, GROUND);
    threshold(p, 0, mid[1], mid[0] + 3.0, ABOVE);
    // Boards across the windows above, with a slit left to shoot through.
    let across = [(lo[0] + 4.0, hi[1]), (mid[0], hi[1]), (hi[0] - 4.0, hi[1]), (lo[0] + 10.0, lo[1]), (mid[0] + 3.0, lo[1]), (hi[0] - 3.0, lo[1])];
    let along = [(lo[0], lo[1] + 5.0), (lo[0], hi[1] - 5.0), (hi[0], lo[1] + 5.0), (hi[0], hi[1] - 5.0)];
    for (x, z, k) in across.map(|(x, z)| (x, z, 0)).into_iter().chain(along.map(|(x, z)| (x, z, 1))) {
        for (low, high) in [(1.0, 1.35), (1.72, 2.2)] {
            let lean = dice.range_f32(0.88, 1.1);
            let half = if k == 0 { [0.95, 0.14] } else { [0.14, 0.95] };
            block(p, [x, z], half, [ABOVE + low, ABOVE + high], shade(BOARDS, lean));
        }
    }
    // The yard behind sandbags with openings.
    let (ya, yb) = ([lo[0] - 4.0, lo[1] - 6.0], [hi[0] + 3.5, hi[1] + 6.0]);
    for (from, to) in [(ya[0], mid[0] - 6.0), (mid[0] - 2.0, yb[0])] {
        sandbags(p, dice, [from, yb[1]], [to, yb[1]]);
    }
    sandbags(p, dice, [ya[0], ya[1]], [yb[0], ya[1]]);
    for (from, to) in [(ya[1], mid[1] - 2.0), (mid[1] + 2.0, yb[1])] {
        sandbags(p, dice, [ya[0], from], [ya[0], to]);
    }
    sandbags(p, dice, [mid[0] - 2.0, hi[1] + 2.5], [mid[0] + 1.0, hi[1] + 2.5]);
    sandbags(p, dice, [lo[0] - 2.0, hi[1] - 5.0], [lo[0] - 2.0, hi[1] - 1.5]);
    // A transformer that feeds the lamps, drums, and wire on the ground.
    put(p, Out::Cabinet { seed: 21 }, [lo[0] + 2.5, lo[1] - 0.7], GROUND, 2);
    put(p, Out::FloodLight { lit: false }, [lo[0] - 2.0, hi[1] + 2.0], GROUND, 0);
    for k in 0..4 {
        drum(p, [hi[0] - 2.0 - 0.9 * k as f32, lo[1] - 2.4], GROUND, [RUSTED, IRON][k % 2]);
    }
    put(p, Out::RazorCoil { long: 5.0, seed: 22 }, [mid[0] - 9.0, hi[1] + 7.2], GROUND, 0);
    put(p, Out::CampFire { burns: false, seed: 23 }, [lo[0] - 2.2, lo[1] + 3.0], GROUND, 0);
    for (x, z) in [(a[0] + 3.0, a[1] + 4.0), (mid[0] - 5.0, mid[1]), (mid[0] + 4.0, mid[1] - 3.0)] {
        lamp(p, dice, [x, GROUND, z], false);
        lamp(p, dice, [x, ABOVE, z], false);
    }
    p.floors.extend([([a[0] + 3.0, GROUND, a[1] + 3.5], Use::Strongroom), ([mid[0] + 2.0, ABOVE, mid[1] + 4.0], Use::Lockers), ([mid[0] + 4.0, GROUND, hi[1] + 4.0], Use::Gate)]);
}

/// A seed of its own for whatever stands at a place.
fn lot(x: f32, z: f32) -> u32 {
    (x * 911.0) as u32 ^ ((z * 577.0) as u32).rotate_left(13)
}

fn put(p: &mut Plan, what: Out, at: [f32; 2], y: f32, quarter: u32) {
    p.things.push(what.stands(at, Some(y), quarter));
}

/// Walls of sandbags from one place towards another along an axis.
fn sandbags(p: &mut Plan, _dice: &mut Rng, a: [f32; 2], b: [f32; 2]) {
    let k = usize::from(b[1] - a[1] > b[0] - a[0]);
    let n = ((b[k] - a[k]) / 2.3).floor().max(1.0) as usize;
    let each = (b[k] - a[k]) / n as f32;
    for i in 0..n {
        let mut at = a;
        at[k] = a[k] + each * (i as f32 + 0.5);
        let line = if lot(at[0], at[1]) % 4 == 0 { Sandbags::Slot } else { Sandbags::Straight };
        put(p, Out::SandbagWall { line, seed: lot(at[0], at[1]) }, at, GROUND, k as u32);
    }
}

fn drum(p: &mut Plan, at: [f32; 2], floor: f32, c: C) {
    put(p, Out::Barrel { c }, at, floor, 0);
}

/// A car left where it was, most of them wrecked or burnt. `k`: along which axis it stands.
fn car(p: &mut Plan, dice: &mut Rng, at: [f32; 2], k: usize) {
    let seed = lot(at[0], at[1]);
    let body = [Body::Hatchback, Body::Saloon, Body::Estate, Body::Pickup, Body::Van, Body::Minibus][dice.below(6) as usize];
    let state = [State::Whole, State::Wrecked, State::Wrecked, State::Burnt][dice.below(4) as usize];
    put(p, Out::Car { body, c: car_colour(seed), state, seed }, at, GROUND, k as u32 + 2 * dice.below(2));
}

/// A lorry left behind. `k`: along which axis it stands.
fn lorry(p: &mut Plan, dice: &mut Rng, at: [f32; 2], k: usize) {
    let seed = lot(at[0], at[1]);
    let bed = [Bed::Flat, Bed::Box, Bed::Tank][dice.below(3) as usize];
    let state = [State::Whole, State::Wrecked, State::Burnt][dice.below(3) as usize];
    put(p, Out::Lorry { bed, c: car_colour(seed), state, seed }, at, GROUND, k as u32 + 2 * dice.below(2));
}

/// A road block of concrete. `k`: along which axis it stands.
fn barrier(p: &mut Plan, at: [f32; 2], k: usize) {
    let seed = lot(at[0], at[1]);
    put(p, Out::ConcreteBlock { cube: seed % 5 == 0, seed }, at, GROUND, k as u32);
}

/// A street lamp whose arm goes towards more or less z.
fn lamp_post(p: &mut Plan, at: [f32; 2], towards: f32) {
    p.things.push(Out::Lamp { high: 6.5 }.stands(at, Some(GROUND), if towards > 0.0 { 1 } else { 3 }));
}

/// A wire from one place to another at a height, sagging.
fn wire(p: &mut Plan, a: [f32; 2], b: [f32; 2], high: f32) {
    p.things.push(Out::Wire { from: [0.0, high, 0.0], to: [b[0] - a[0], high, b[1] - a[1]], sags: 0.45 }.stands(a, Some(GROUND), 0));
}

/// A bench that looks towards z, x, back along z or back along x, by quarters.
fn bench(p: &mut Plan, at: [f32; 2], quarter: u32) {
    let seed = lot(at[0], at[1]);
    put(p, Out::Bench { c: [118.0, 88.0, 60.0], seed }, at, GROUND, quarter);
}

fn rubble(p: &mut Plan, _dice: &mut Rng, at: [f32; 2]) {
    let seed = lot(at[0], at[1]);
    put(p, Out::Heap { what: if seed % 4 == 0 { Spoil::Gravel } else { Spoil::Rubble }, seed }, at, GROUND, seed % 4);
}

/// What lies about where people fight and nothing else stands.
fn litter(p: &mut Plan, dice: &mut Rng, at: [f32; 2]) {
    let seed = lot(at[0], at[1]);
    let what = match dice.below(8) {
        0 => Out::Pallets { n: 3 + seed % 5, seed },
        1 => Out::Crates { seed },
        2 => Out::Skip { c: [62.0, 104.0, 86.0], seed },
        3 => Out::Tyres { seed },
        4 => Out::CableDrum { seed },
        5 => Out::Bin { what: Bin::Large, c: [70.0, 88.0, 76.0], seed },
        6 => Out::Planks { seed },
        _ => {
            drum(p, [at[0] + 0.75, at[1] + 0.35], GROUND, [60.0, 92.0, 112.0]);
            Out::Barrel { c: RUSTED }
        }
    };
    put(p, what, at, GROUND, seed % 4);
}

/// The building site: slabs on columns with stairs, scaffolds, a crane, what the builders left, and a fence with gaps.
fn site(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = SITE;
    let wells = [([lo[0] + 2.0, lo[1] + 2.0], GROUND, ABOVE), ([lo[0] + 2.0, lo[1] + 10.0], ABOVE, TOP)];
    for (n, (at, floor, y)) in wells.into_iter().enumerate() {
        let hole = (at, [at[0] + 1.6, at[1] + RUN]);
        // A slab in four pieces about the hole.
        for (a, b) in [(lo, [hi[0], hole.0[1]]), ([lo[0], hole.1[1]], hi), ([lo[0], hole.0[1]], [hole.0[0], hole.1[1]]), ([hole.1[0], hole.0[1]], [hi[0], hole.1[1]])] {
            p.stands(a, b, [y - SLAB, y], Solid::Floor, shade(CONCRETE, 1.0 - 0.05 * n as f32));
        }
        p.flight([at[0] + 0.8, at[1]], 1, 1.0, 0.8, floor, Some([150.0, 146.0, 136.0]));
        p.rail([hole.1[0] + 0.05, at[1]], [hole.1[0] + 0.05, hole.1[1] - 0.5], y);
        p.rail([at[0], at[1] - 0.05], [hole.1[0], at[1] - 0.05], y);
    }
    // Columns through all of it, and their steel above.
    for i in 0..4 {
        for j in 0..4 {
            let at = [lo[0] + 0.5 + (hi[0] - lo[0] - 1.0) * i as f32 / 3.0, lo[1] + 0.5 + (hi[1] - lo[1] - 1.0) * j as f32 / 3.0];
            for floor in [GROUND, ABOVE] {
                block(p, at, [0.25, 0.25], [floor, floor + HIGH], shade(CONCRETE, 0.92));
            }
            block(p, at, [0.25, 0.25], [TOP, TOP + dice.range_f32(0.6, 2.4)], shade(CONCRETE, 0.9));
            for d in [-0.12, 0.12] {
                block(p, [at[0] + d, at[1] + d], [0.025, 0.025], [TOP + 0.6, TOP + 3.0], RUSTED);
            }
        }
    }
    // Parts of walls of brick, as far as the masons came: cover on every floor.
    for (a, b, floor) in [([22.0, 130.0], [28.0, 130.25], GROUND), ([30.0, 138.0], [30.25, 144.0], GROUND), ([lo[0] + 8.0, lo[1]], [lo[0] + 14.0, lo[1] + 0.25], ABOVE), ([hi[0] - 0.25, lo[1] + 6.0], [hi[0], lo[1] + 14.0], ABOVE), ([24.0, 136.0], [29.0, 136.25], ABOVE), ([26.0, 128.0], [26.25, 134.0], TOP), ([30.0, hi[1] - 0.25], [36.0, hi[1]], TOP)] {
        p.stands(a, b, [floor, floor + 1.2], Solid::Wall, [158.0, 118.0, 94.0]);
    }
    for (x, z, floor) in [(30.0, 127.0, GROUND), (33.0, 141.0, ABOVE), (24.0, 143.0, TOP)] {
        block(p, [x, z], [0.7, 0.5], [floor, floor + 0.9], [166.0, 132.0, 106.0]);
        block(p, [x + 1.4, z + 0.3], [0.4, 0.4], [floor, floor + 0.6], SACK);
    }
    // Scaffolds along the west side, and the crane with its jib over the site.
    for z in [lo[1] + 6.0, lo[1] + 18.0] {
        put(p, Out::Scaffold { fields: 4, tiers: 3, seed: lot(lo[0], z) }, [lo[0] - 0.7, z], GROUND, 1);
    }
    put(p, Out::TowerCrane { high: 26.0, jib: 24.0, c: CRANE, seed: 7 }, [42.5, 134.0], GROUND, 2);
    // The cabin of the builders, containers, pipes, beams, timber and heaps.
    put(p, Out::Container { long: false, c: [74.0, 110.0, 136.0], open: false, seed: 1 }, [45.0, 119.2], GROUND, 0);
    put(p, Out::Container { long: false, c: [128.0, 78.0, 52.0], open: true, seed: 2 }, [46.0, 149.5], GROUND, 2);
    put(p, Out::PipeStack { seed: 4 }, [45.0, 126.0], GROUND, 0);
    put(p, Out::Beams { seed: 5 }, [45.0, 130.0], GROUND, 0);
    put(p, Out::Planks { seed: 6 }, [42.0, 144.0], GROUND, 1);
    put(p, Out::CementMixer { c: [196.0, 120.0, 50.0], seed: 8 }, [40.0, 128.5], GROUND, 1);
    put(p, Out::Transformer { seed: 9 }, [47.0, 137.5], GROUND, 1);
    put(p, Out::Skip { c: [150.0, 120.0, 50.0], seed: 10 }, [20.0, 149.0], GROUND, 0);
    put(p, Out::Heap { what: Spoil::Sand, seed: 11 }, [27.0, 151.0], GROUND, 0);
    put(p, Out::Heap { what: Spoil::Gravel, seed: 12 }, [34.0, 152.0], GROUND, 0);
    // The fence of concrete panels, some pushed over and some down.
    for (a, b) in [([10.0f32, 116.4f32], [52.0f32, 116.4f32]), ([52.0, 120.0], [52.0, 156.0]), ([10.0, 156.0], [52.0, 156.0])] {
        let k = usize::from(b[1] - a[1] > b[0] - a[0]);
        let n = ((b[k] - a[k]) / 2.5) as usize;
        for i in (0..n).filter(|i| i % 6 != 2) {
            let mut at = a;
            at[k] = a[k] + 2.5 * i as f32 + 1.25;
            let stance = match dice.below(9) { 0 => Stance::Leaning, 1 => Stance::Fallen, _ => Stance::Upright };
            put(p, Out::Panel { stance, wire: dice.below(3) == 0, seed: lot(at[0], at[1]) }, at, GROUND, k as u32);
        }
    }
    for y in [GROUND, ABOVE, TOP] {
        p.rooms.push((Use::Workshop, area(lo, hi, y)));
    }
    searched(p, Chest::Tools, [48.5, 121.0], 0, GROUND, Use::Workshop);
    searched(p, Chest::Crate, [hi[0], 127.0], 3, GROUND, Use::Stores);
    searched(p, Chest::Tools, [27.0, hi[1]], 2, ABOVE, Use::Workshop);
    searched(p, Chest::Crate, [33.0, lo[1]], 0, TOP, Use::Stores);
    p.floors.extend([([27.0, GROUND, 141.0], Use::Workshop), ([20.0, ABOVE, 142.0], Use::Workshop), ([34.0, TOP, 134.0], Use::Stores), ([45.0, GROUND, 149.0], Use::Hall)]);
}

/// The sewer and the cellars: they lie lowest and are built before all.
fn below(p: &mut Plan) {
    let (lo, hi) = SEWER;
    let mut home = p.walls(&Room { lo, hi, floor: UNDER, storeys: 1, works: Works::Dim, gaps: &[] });
    p.solid(lo, hi, [UNDER - 0.05, UNDER], Solid::Floor);
    p.flight([lo[0] + 0.9, SEWER_NORTH - RUN - 0.02], 1, 1.0, 0.7, UNDER, None);
    p.flight([lo[0] + 0.9, SEWER_SOUTH + RUN], 1, -1.0, 0.7, UNDER, None);
    for z in [SEWER_NORTH - RUN / 2.0, SEWER_SOUTH + RUN / 2.0] {
        home.openings.push(Opening { storey: 0, at: [lo[0] + 0.9, UNDER + HIGH, z], out: 0.0, window: true, pane: None });
    }
    p.solid(lo, [lo[0] + 0.05, lo[1] + 0.05], [UNDER + HIGH - 0.1, UNDER + HIGH - 0.05], Solid::Roof);
    p.houses.push(home);
    for (_, (a, b), foot) in CELLARS {
        let mut home = p.walls(&Room { lo: a, hi: b, floor: UNDER, storeys: 1, works: Works::Dim, gaps: &[] });
        p.solid(a, b, [UNDER - 0.05, UNDER], Solid::Floor);
        p.flight(foot, 0, 1.0, 0.65, UNDER, None);
        home.openings.push(Opening { storey: 0, at: [foot[0] + RUN / 2.0, UNDER + HIGH, foot[1]], out: 0.0, window: true, pane: None });
        // Known as its stairs, so that no furniture is put on them or before them; they get their railings by it.
        home.stairs = Some(([foot[0] - 0.6, UNDER, foot[1]], [foot[0] + RUN + 0.6, GROUND, foot[1]]));
        p.solid(a, [a[0] + 0.05, a[1] + 0.05], [UNDER + HIGH - 0.1, UNDER + HIGH - 0.05], Solid::Roof);
        p.houses.push(home);
    }
}

fn below_things(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = SEWER;
    // A walk on both sides of the water; these mats keep furniture out of all of it.
    let mid = (lo[0] + hi[0]) / 2.0 + 0.5;
    for (a, b, c) in [(lo[0], mid - 0.45, CONCRETE), (mid - 0.45, mid + 0.45, WATER), (mid + 0.45, hi[0], CONCRETE)] {
        p.stands([a, lo[1]], [b, hi[1]], [UNDER, UNDER + MAT], Solid::Floor, c);
    }
    // Pipes along the east wall, and ribs of the vault.
    for (low, c) in [(2.35, RUSTED), (0.45, [84.0, 112.0, 96.0])] {
        p.stands([hi[0] - 0.4, lo[1] + 0.1], [hi[0] - 0.1, hi[1] - 0.1], [UNDER + low, UNDER + low + 0.28], Solid::Wall, c);
    }
    let mut z = lo[1] + 5.0;
    while z < hi[1] - 2.0 {
        for x in [lo[0] + 0.1, hi[0] - 0.24] {
            let stair = (SEWER_NORTH - RUN - 1.0..SEWER_NORTH).contains(&z) || (SEWER_SOUTH - 1.0..SEWER_SOUTH + RUN + 1.0).contains(&z);
            if x > mid || !stair {
                p.stands([x, z - 0.2], [x + 0.14, z + 0.2], [UNDER, UNDER + HIGH], Solid::Wall, [116.0, 96.0, 82.0]);
            }
        }
        z += 9.0;
    }
    // Its entry ends short of the middle of the sewer, so that nothing is put there as into a room.
    p.rooms.push((Use::Passage, area(lo, [hi[0], 69.0], UNDER)));
    let mut z = lo[1] + 4.0;
    while z < hi[1] {
        lamp(p, dice, [mid, UNDER, z], false);
        z += 12.0;
    }
    searched(p, Chest::Crate, [hi[0], 58.0], 3, UNDER + MAT, Use::Passage);
    searched(p, Chest::Tools, [hi[0], 108.0], 3, UNDER + MAT, Use::Pumps);
    p.floors.extend([30.0, 88.0, 114.0].map(|z| ([lo[0] + 1.0, UNDER, z], Use::Passage)));
    // Rails about the two stair holes.
    for (from, to, end) in [(SEWER_NORTH - RUN, SEWER_NORTH - 0.5, SEWER_NORTH - RUN), (SEWER_SOUTH + 0.5, SEWER_SOUTH + RUN, SEWER_SOUTH + RUN)] {
        for x in [lo[0] + 0.15, lo[0] + 1.65] {
            p.rail([x, from], [x, to], GROUND);
        }
        p.rail([lo[0] + 0.15, end], [lo[0] + 1.65, end], GROUND);
    }
    for (n, (a, b), foot) in CELLARS {
        let room = [Use::Stores, Use::Pumps, Use::Lockers][n % 3];
        p.rooms.push((room, area(a, b, UNDER)));
        for x in [a[0] + 2.5, b[0] - 3.0] {
            lamp(p, dice, [x, UNDER, (a[1] + b[1]) / 2.0 + 1.0], false);
        }
        keep(p, [foot[0] - 1.2, foot[1] - 0.8], [foot[0], foot[1] + 0.8], UNDER, CONCRETE);
        keep(p, [foot[0] + RUN, foot[1] - 0.8], [foot[0] + RUN + 1.2, foot[1] + 0.8], GROUND, CONCRETE);
        searched(p, Chest::Crate, [a[0] + 2.0, a[1]], 0, UNDER, room);
        searched(p, room.furniture(), [a[0] + 4.5, b[1]], 2, UNDER, room);
        p.floors.push(([a[0] + 2.0, UNDER, (a[1] + b[1]) / 2.0 + 1.0], room));
    }
}

fn grown(r: Rect, by: f32) -> Rect {
    (r.0.map(|v| v - by), r.1.map(|v| v + by))
}

/// Flat land just under the slabs, with nothing growing on it. A walker who steps from a slab onto a lawn is stopped where the land under the slab lies
/// lower than the lawn, as the engine compares the two lands and not the floors: so the land lies as high under all slabs but where something is below.
/// In strips a metre wide, whose land is level.
fn beds(p: &mut Plan) {
    let below: Vec<Rect> = std::iter::once(SEWER).chain(CELLARS.map(|c| c.1)).map(|r| grown(r, 1.0)).collect();
    let mut strips = Vec::new();
    for z in 0..CELLS {
        let bare = |x: usize| {
            let (a, b) = ([LOW + x as f32, LOW + z as f32], [LOW + x as f32 + 1.0, LOW + z as f32 + 1.0]);
            let on = |r: &Rect| (0..2).all(|k| r.0[k] < b[k] - 0.01 && r.1[k] > a[k] + 0.01);
            !below.iter().any(on) && !p.meadows.iter().any(|m| on(&(m.lo, m.hi)))
        };
        let mut x = 0;
        while x < CELLS {
            let long = (x..CELLS).take_while(|i| bare(*i)).count();
            if long > 0 {
                strips.push(Meadow { lo: [LOW + x as f32, LOW + z as f32], hi: [LOW + (x + long) as f32, LOW + z as f32 + 1.0], cover: Cover::Road, rise: 0.0, open: [false, false] });
            }
            x += long + 1;
        }
    }
    // Before the lawns: where they share an edge, the grass is theirs.
    p.meadows.splice(0..0, strips);
}

/// The squares of a metre that are set, as rectangles: the longest run along x, drawn on along z as far as it goes.
fn rectangles(mut cells: Vec<bool>) -> Vec<Rect> {
    let mut all = Vec::new();
    for z in 0..CELLS {
        for x in 0..CELLS {
            if !cells[z * CELLS + x] {
                continue;
            }
            let wide = (x..CELLS).take_while(|i| cells[z * CELLS + i]).count();
            let deep = (z..CELLS).take_while(|j| cells[j * CELLS + x..j * CELLS + x + wide].iter().all(|c| *c)).count();
            for j in z..z + deep {
                cells[j * CELLS + x..j * CELLS + x + wide].fill(false);
            }
            all.push(([LOW + x as f32, LOW + z as f32], [LOW + (x + wide) as f32, LOW + (z + deep) as f32]));
        }
    }
    all
}

/// Town trees on the land, where their stems stand well off everything built, and none over a way out or a start.
fn trees(p: &mut Plan, dice: &mut Rng) {
    let kinds = [Kind::Round, Kind::Autumn, Kind::Autumn, Kind::Birch, Kind::Birch, Kind::Dead, Kind::Spruce];
    p.plants(dice, [LOW + 1.0, LOW + 1.0], [HIGH_END - 1.0, HIGH_END - 1.0], 5.5, &kinds, [5.0, 9.0]);
    let (meadows, blocks) = (p.meadows.clone(), p.blocks.clone());
    p.trees.retain(|t| {
        let near = |lo: [f32; 2], hi: [f32; 2], by: f32| (0..2).all(|k| t.at[k] > lo[k] - by && t.at[k] < hi[k] + by);
        meadows.iter().any(|m| near(m.lo, m.hi, -0.4)) && !blocks.iter().any(|b| b.y[1] > GROUND + 0.1 && near(b.lo, b.hi, 1.5))
    });
}

/// Moves all of it by [`MARGIN`] along x and z, to the middle of the land.
fn centres(p: &mut Plan) {
    let flat = |v: &mut [f32; 2]| *v = v.map(|a| a + MARGIN);
    let point = |v: &mut [f32; 3]| (v[0], v[2]) = (v[0] + MARGIN, v[2] + MARGIN);
    for b in &mut p.blocks {
        flat(&mut b.lo);
        flat(&mut b.hi);
    }
    for h in &mut p.houses {
        flat(&mut h.lo);
        flat(&mut h.hi);
        h.openings.iter_mut().for_each(|o| point(&mut o.at));
        for (foot, head) in h.stairs.iter_mut().chain(&mut h.upper) {
            point(foot);
            point(head);
        }
    }
    for a in p.rooms.iter_mut().map(|r| &mut r.1).chain(&mut p.parts).chain(p.exits.iter_mut().map(|e| &mut e.area)) {
        flat(&mut a.lo);
        flat(&mut a.hi);
    }
    for m in &mut p.meadows {
        flat(&mut m.lo);
        flat(&mut m.hi);
    }
    p.trees.iter_mut().for_each(|t| flat(&mut t.at));
    p.things.iter_mut().for_each(|t| flat(&mut t.at));
    p.lamps.iter_mut().for_each(|l| point(&mut l.at));
    for c in &mut p.chests {
        point(&mut c.at);
        point(&mut c.before);
    }
    p.floors.iter_mut().for_each(|f| point(&mut f.0));
    p.clear.iter_mut().for_each(point);
    p.locks.iter_mut().for_each(|l| point(&mut l.0));
    p.starts.iter_mut().for_each(point);
    p.bounds.iter_mut().for_each(flat);
}

/// What the ground is made of: the later of the patches wins, and over the stairs there is none.
fn ground(p: &mut Plan, patches: &[(Rect, C)], holes: &[Rect]) {
    let cut = |k: usize| {
        let mut all: Vec<f32> = patches.iter().map(|q| q.0).chain(holes.iter().copied()).flat_map(|r| [r.0[k], r.1[k]]).filter(|v| (LOW..=HIGH_END).contains(v)).collect();
        all.sort_by(f32::total_cmp);
        all.dedup_by(|a, b| (*a - *b).abs() < 0.001);
        all
    };
    let (xs, zs) = (cut(0), cut(1));
    let holds = |r: &Rect, x: f32, z: f32| x > r.0[0] && x < r.1[0] && z > r.0[1] && z < r.1[1];
    // Runs of one paint along x, drawn on into the next band as long as they stay the same.
    let mut open: Vec<(f32, f32, f32, C)> = Vec::new();
    let mut done = Vec::new();
    for band in zs.windows(2) {
        let z = (band[0] + band[1]) / 2.0;
        let mut runs: Vec<(f32, f32, C)> = Vec::new();
        for w in xs.windows(2) {
            let x = (w[0] + w[1]) / 2.0;
            if holes.iter().any(|h| holds(h, x, z)) {
                continue;
            }
            let Some(paint) = patches.iter().rev().find(|q| holds(&q.0, x, z)).map(|q| q.1) else { continue };
            match runs.last_mut().filter(|r| r.1 == w[0] && r.2 == paint) {
                Some(r) => r.1 = w[1],
                None => runs.push((w[0], w[1], paint)),
            }
        }
        let mut next = Vec::new();
        for (a, b, c) in runs {
            let from = match open.iter().position(|o| o.0 == a && o.1 == b && o.3 == c) {
                Some(i) => open.swap_remove(i).2,
                None => band[0],
            };
            next.push((a, b, from, c));
        }
        done.extend(open.drain(..).map(|o| (o, band[0])));
        open = next;
    }
    let last = *zs.last().expect("cuts");
    done.extend(open.into_iter().map(|o| (o, last)));
    for ((a, b, from, c), to) in done {
        p.stands([a, from], [b, to], [GROUND - SLAB, GROUND], Solid::Floor, c);
    }
}

/// The streets, yards, the square and the park: the floor of all of it.
fn land(p: &mut Plan) {
    let r = |x0: f32, z0: f32, x1: f32, z1: f32| ([x0, z0], [x1, z1]);
    let mut patches: Vec<(Rect, C)> = vec![(r(LOW, LOW, HIGH_END, HIGH_END), SOIL)];
    patches.extend(GREENS.map(|g| (g, GRASS)));
    // Gravel in the passages and before the sheds, the square, and the concrete of the builders.
    patches.extend([
        (r(32.0, 56.0, 38.0, 62.0), GRAVEL), (r(120.0, 40.0, 128.0, 62.0), GRAVEL), (r(112.0, 130.0, 122.0, 134.0), GRAVEL), (r(122.0, 154.0, 160.0, 165.0), GRAVEL),
        (r(138.0, 40.0, 146.0, 62.0), GRAVEL),
        // The square.
        (r(36.0, 30.0, 64.0, 58.0), PAVING),
        // The building site and its concrete.
        (r(SITE.0[0] - 2.0, SITE.0[1], SITE.1[0], SITE.1[1]), CONCRETE),
    ]);
    // The square keeps its lawns.
    patches.extend(GREENS[5..9].iter().map(|g| (*g, GRASS)));
    // The side streets: pavements, then the roadway with its dashes. Then the main street over them.
    for (x, north) in [(56.0, true), (112.0, true), (72.0, false), (128.0, false)] {
        let (a, b) = if north { (99.0, HIGH_END) } else { (LOW, 77.0) };
        patches.push((r(x, a, x + 8.0, b), PAVING));
        patches.push((r(x + 1.8, a, x + 6.2, b), ASPHALT));
        let mut z = a + 2.0;
        while z < b - 3.0 {
            patches.push((r(x + 3.94, z, x + 4.06, z + 2.0), WHITE));
            z += 5.0;
        }
    }
    patches.push((r(8.0, 77.0, 168.0, 99.0), PAVING));
    patches.push((r(8.0, 81.0, 168.0, 95.0), ASPHALT));
    let mut x = 10.0;
    while x < HIGH_END - 3.0 {
        patches.push((r(x, 87.9, x + 2.4, 88.1), WHITE));
        x += 5.0;
    }
    for z in [81.4, 94.5] {
        patches.push((r(8.0, z, 168.0, z + 0.1), WHITE));
    }
    // Crossings, and puddles here and there.
    for x in [46.0, 106.0] {
        for k in 0..6 {
            patches.push((r(x + 0.4, 81.8 + 2.2 * k as f32, x + 4.0, 83.0 + 2.2 * k as f32), WHITE));
        }
    }
    for (x, z) in [(30.0, 90.0), (71.0, 83.0), (123.0, 91.0), (150.0, 84.0), (91.0, 55.0), (25.0, 52.0), (75.0, 158.0), (17.0, 79.0), (65.0, 96.0), (142.0, 79.5), (58.0, 112.0), (114.0, 64.0)] {
        patches.push((r(x, z, x + 2.6, z + 1.4), WATER));
    }
    // Inside the houses.
    for (n, s) in HOUSES.iter().enumerate() {
        patches.push(((s.lo, s.hi), if s.shop || n == HOTEL { TILES } else { PLANKS }));
    }
    patches.push((THEATRE, PLANKS));
    patches.push((r(THEATRE.0[0], THEATRE.0[1] - 3.4, THEATRE.1[0], THEATRE.0[1]), CONCRETE));
    patches.push((BOSS, CONCRETE));
    let mut holes: Vec<Rect> = CELLARS.iter().map(|(_, _, f)| r(f[0], f[1] - 0.65, f[0] + RUN, f[1] + 0.65)).collect();
    let x = SEWER.0[0] + 0.9;
    holes.push(r(x - 0.7, SEWER_NORTH - RUN - 0.02, x + 0.7, SEWER_NORTH - 0.02));
    holes.push(r(x - 0.7, SEWER_SOUTH, x + 0.7, SEWER_SOUTH + RUN));
    // What is neither paved nor built on, and has nothing under it, is real land: square metre by square metre.
    // Two metres are kept from the sewer: see [`beds`].
    let under: Vec<Rect> = std::iter::once(grown(SEWER, 2.0)).chain(holes.iter().copied()).collect();
    let earth = |c: C| c == SOIL || c == GRASS;
    for (paint, cover) in [(GRASS, Cover::Field), (SOIL, Cover::Village)] {
        let mut cells = vec![false; CELLS * CELLS];
        for z in 0..CELLS {
            for x in 0..CELLS {
                let (a, b) = ([LOW + x as f32, LOW + z as f32], [LOW + x as f32 + 1.0, LOW + z as f32 + 1.0]);
                let touches = |q: &Rect| (0..2).all(|k| q.0[k] < b[k] - 0.01 && q.1[k] > a[k] + 0.01);
                let on = patches.iter().rev().find(|q| (0..2).all(|k| (q.0).0[k] < a[k] + 0.5 && (q.0).1[k] > a[k] + 0.5)).map(|q| q.1);
                cells[z * CELLS + x] = on == Some(paint) && !under.iter().any(touches) && patches.iter().all(|q| earth(q.1) || !touches(&q.0));
            }
        }
        for (lo, hi) in rectangles(cells) {
            p.meadows.push(Meadow { lo, hi, cover, rise: 0.0, open: [false, false] });
        }
    }
    holes.extend(p.meadows.iter().map(|m| (m.lo, m.hi)));
    ground(p, &patches, &holes);
    // Drains at the kerbs.
    for k in 0..16 {
        let x = 14.0 + 10.0 * k as f32;
        for z in [81.05, 94.65] {
            p.stands([x, z], [x + 0.6, z + 0.3], [GROUND, GROUND + 0.008], Solid::Floor, IRON);
        }
    }
    // Kerbs, broken where side streets meet.
    for (z, mouths) in [(80.85, [72.0, 128.0]), (95.0, [56.0, 112.0])] {
        let mut from = 8.3;
        for a in mouths {
            p.stands([from, z], [a + 1.8, z + 0.15], [GROUND, GROUND + 0.12], Solid::Floor, shade(STONE, 0.95));
            from = a + 6.2;
        }
        p.stands([from, z], [167.7, z + 0.15], [GROUND, GROUND + 0.12], Solid::Floor, shade(STONE, 0.95));
    }
}

/// The main street: what stopped there, what was set up against it, and its lamps; and what stands in the side streets.
fn street(p: &mut Plan, dice: &mut Rng) {
    let shift = dice.range_f32(-2.0, 2.0);
    // Tram rails along the north of the roadway, a tram that stopped on them, and two buses.
    let mut x = LOW + 10.0;
    while x < HIGH_END {
        put(p, Out::Rails { long: 20.0, seed: lot(x, 91.0) }, [x.min(HIGH_END - 10.0), 91.2], GROUND, 0);
        x += 20.0;
    }
    put(p, Out::Tram { c: [150.0, 70.0, 56.0], state: State::Wrecked, seed: 41 }, [46.0 + shift, 91.2], GROUND, 0);
    put(p, Out::Bus { c: [176.0, 140.0, 58.0], state: State::Wrecked, seed: 42 }, [61.4 + shift, 87.0], GROUND, 1);
    put(p, Out::Bus { c: [70.0, 104.0, 130.0], state: State::Burnt, seed: 43 }, [110.0 + shift, 85.0], GROUND, 0);
    for (x, z, k) in [(19.0, 83.5, 0), (33.0, 92.5, 0), (46.0, 85.0, 1), (73.0, 83.5, 0), (88.0, 84.0, 0), (97.0, 87.0, 1), (122.0, 84.0, 0), (139.0, 91.5, 0), (153.0, 85.0, 1), (24.0, 97.5, 0), (131.0, 78.8, 0)] {
        let x = x + dice.range_f32(-1.5, 1.5);
        car(p, dice, [x, z], k);
    }
    // Barricades, staggered, so that who crosses runs from one to the next.
    for (x, z, k) in [(27.0, 88.0, 1), (40.0, 82.6, 0), (52.0, 90.0, 1), (80.0, 86.0, 1), (95.0, 81.9, 0), (117.0, 87.0, 1), (133.0, 85.6, 0), (146.0, 93.4, 0)] {
        barrier(p, [x, z], k);
    }
    sandbags(p, dice, [43.0, 93.6], [47.0, 93.6]);
    sandbags(p, dice, [146.0, 82.4], [146.0, 86.4]);
    for at in [[68.0, 93.0], [84.0, 95.8], [127.0, 93.0], [38.0, 79.0], [157.0, 97.0], [15.0, 95.0]] {
        rubble(p, dice, at);
    }
    // Bollards along both kerbs, and wires from front to front.
    for k in 0..20 {
        let x = 12.0 + 8.0 * k as f32;
        for z in [80.55, 95.45] {
            if dice.below(6) != 0 {
                block(p, [x, z], [0.09, 0.09], [GROUND, GROUND + 0.9], IRON);
            }
        }
    }
    for x in [25.0, 45.5, 66.0, 103.0, 139.0, 155.0] {
        wire(p, [x, 77.0], [x, 99.0], 6.4);
        wire(p, [x + 0.6, 77.0], [x + 3.5, 99.0], 5.9);
    }
    for (x, z) in [(60.0, 108.0), (60.0, 132.0), (116.0, 120.0), (116.0, 150.0), (76.0, 40.0), (76.0, 66.0), (132.0, 44.0), (132.0, 68.0)] {
        block(p, [x - 3.6, z], [0.07, 0.07], [GROUND, GROUND + 5.4], IRON);
        wire(p, [x - 3.6, z], [x + 3.6, z], 5.4);
    }
    lorry(p, dice, [34.0, 84.6], 0);
    lorry(p, dice, [134.0, 96.6], 0);
    lorry(p, dice, [60.0, 114.0], 1);
    lorry(p, dice, [132.0, 55.0], 1);
    for x in [22.0, 44.0, 69.0, 92.0, 124.0, 150.0] {
        lamp_post(p, [x, 80.2], 1.0);
        lamp_post(p, [x + 9.0, 95.8], -1.0);
    }
    put(p, Out::BusStop { c: [64.0, 104.0, 96.0], seed: 44 }, [78.5, 97.4], GROUND, 2);
    for (x, z) in [(26.0, 97.6), (118.0, 78.6)] {
        put(p, Out::PhoneBox { c: [150.0, 62.0, 48.0], seed: lot(x, z) }, [x, z], GROUND, 0);
    }
    for (x, z) in [(30.0, 88.0), (99.0, 83.0), (140.0, 89.0)] {
        put(p, Out::Hedgehog { seed: lot(x, z) }, [x, z], GROUND, 0);
    }
    for (x, z) in [(40.0, 96.8), (52.0, 79.4), (100.0, 97.0), (137.0, 78.6)] {
        put(p, Out::Tyres { seed: lot(x, z) }, [x, z], GROUND, 0);
        put(p, Out::RubbishBags { seed: lot(z, x) }, [x + 1.4, z], GROUND, 1);
    }
    // Poles along the side streets, wired one to the next.
    for (x, from, to) in [(56.7, 103.0, 163.0), (112.7, 103.0, 163.0), (72.7, 13.0, 73.0), (128.7, 13.0, 73.0)] {
        let poles: Vec<_> = (0..4).map(|k| { let z = from + (to - from) * k as f32 / 3.0; Out::PowerPole { high: 8.0, concrete: x < 100.0, seed: lot(x, z) }.stands([x, z], Some(GROUND), 1) }).collect();
        for w in poles.windows(2) {
            p.things.extend(wires_between(&w[0], &w[1], 0.5));
        }
        p.things.extend(poles);
    }
    // Side streets are shut at their ends by what was pushed together there.
    for (x, z) in [(58.0, 165.0), (114.0, 165.0), (74.0, 10.6), (130.0, 10.6)] {
        car(p, dice, [x + 2.0, z], 0);
        barrier(p, [x + 2.0, z + if z > 88.0 { -2.6 } else { 2.6 }], 0);
    }
    for (x, z) in [(59.0, 124.0), (117.5, 142.0), (77.5, 52.0), (131.0, 30.0), (60.0, 146.0)] {
        car(p, dice, [x, z], 1);
    }
}

/// The square with its monument, the small park, the playground and the yards between the houses.
fn yards(p: &mut Plan, dice: &mut Rng) {
    put(p, Out::Monument { seed: 51 }, [50.0, 44.0], GROUND, 0);
    for (x, z, quarter) in [(50.0, 35.0, 0), (50.0, 53.0, 2), (41.0, 44.0, 3), (59.0, 44.0, 1)] {
        bench(p, [x, z], quarter);
    }
    for (x, z) in [(38.0, 44.0), (62.0, 44.0), (140.0, 150.0), (156.0, 152.0)] {
        put(p, Out::ParkLamp { high: 3.6, seed: lot(x, z) }, [x, z], GROUND, 0);
    }
    for (x, z) in [(46.0, 35.0), (54.0, 53.0)] {
        put(p, Out::Bin { what: Bin::Litter, c: [70.0, 88.0, 76.0], seed: lot(x, z) }, [x, z], GROUND, 0);
    }
    put(p, Out::NoticePillar { seed: 52 }, [61.0, 31.5], GROUND, 0);
    // Iron fences about the square and the park, open in the middle of each side.
    for z in [29.6, 58.4] {
        fence(p, [35.6, z], [47.0, z]);
        fence(p, [53.0, z], [64.4, z]);
    }
    for x in [35.6, 64.4] {
        fence(p, [x, 29.6], [x, 41.0]);
        fence(p, [x, 47.0], [x, 58.4]);
    }
    for (a, b) in [(121.6, 133.0), (137.0, 153.0), (157.0, 167.6)] {
        fence(p, [a, 147.6], [b, 147.6]);
    }
    fence(p, [121.6, 147.6], [121.6, 167.6]);
    for (x, z) in [(126.0, 156.0), (145.0, 166.0), (163.0, 158.0), (126.0, 166.0), (22.0, 18.0), (36.0, 162.0)] {
        bench(p, [x, z], lot(x, z) % 4);
    }
    for (x, z) in [(44.0, 31.0), (56.0, 57.0), (36.6, 44.0)] {
        block(p, [x, z], [1.6, 0.45], [GROUND, GROUND + 0.8], STONE);
        block(p, [x, z], [1.4, 0.3], [GROUND + 0.8, GROUND + 1.05], [86.0, 108.0, 60.0]);
    }
    put(p, Out::Kiosk { c: [64.0, 96.0, 84.0], seed: 53 }, [32.5, 53.5], GROUND, 1);
    // A fountain basin with water gone green.
    for (a, b) in [([88.0, 47.0], [94.0, 47.4]), ([88.0, 51.6], [94.0, 52.0]), ([88.0, 47.4], [88.4, 51.6]), ([93.6, 47.4], [94.0, 51.6])] {
        boxed(p, a, b, 0.0, 0.7, STONE);
    }
    p.stands([88.4, 47.4], [93.6, 51.6], [GROUND, GROUND + 0.1], Solid::Floor, WATER);
    block(p, [91.0, 49.5], [0.35, 0.35], [GROUND, GROUND + 1.9], shade(STONE, 1.1));
    // The playground: swings, a slide, a frame to climb and a box of sand.
    put(p, Out::Swing { c: [176.0, 70.0, 56.0], seed: 54 }, [139.0, 158.0], GROUND, 0);
    put(p, Out::Slide { c: [70.0, 118.0, 150.0], seed: 55 }, [150.5, 156.5], GROUND, 0);
    put(p, Out::ClimbingFrame { c: [200.0, 160.0, 60.0], seed: 57 }, [146.0, 163.0], GROUND, 0);
    for (a, b) in [([154.0, 160.0], [158.0, 160.25]), ([154.0, 163.75], [158.0, 164.0]), ([154.0, 160.25], [154.25, 163.75]), ([157.75, 160.25], [158.0, 163.75])] {
        boxed(p, a, b, 0.0, 0.35, BOARDS);
    }
    // Between the houses: walls of brick higher than a man, with gaps.
    for (a, b) in [([8.3, 58.0], [24.0, 58.25]), ([28.0, 58.0], [50.0, 58.25]), ([84.0, 40.0], [84.25, 56.0]), ([104.0, 42.0], [120.0, 42.25]), ([92.0, 154.0], [92.25, 167.7]), ([122.0, 121.0], [134.0, 121.25]), ([146.0, 121.0], [167.7, 121.25]), ([145.0, 128.0], [145.25, 142.0]), ([138.0, 48.0], [156.0, 48.25]), ([33.0, 22.0], [33.25, 36.0]), ([114.0, 22.0], [114.25, 34.0])] {
        boxed(p, a, b, 0.0, 2.1, shade([150.0, 104.0, 84.0], dice.range_f32(0.85, 1.1)));
        boxed(p, [a[0] - 0.04, a[1] - 0.04], [b[0] + 0.04, b[1] + 0.04], 2.1, 2.2, STONE);
    }
    for (x, z) in [(10.0, 44.0), (106.0, 51.0), (78.0, 158.0), (156.0, 44.0), (122.0, 160.0)] {
        // A garage of sheets, open in front.
        let c = shade([128.0, 118.0, 108.0], dice.range_f32(0.85, 1.1));
        boxed(p, [x, z], [x + 0.15, z + 5.0], 0.0, 2.4, c);
        boxed(p, [x + 4.0, z], [x + 4.15, z + 5.0], 0.0, 2.4, c);
        boxed(p, [x + 0.15, z + 4.85], [x + 4.0, z + 5.0], 0.0, 2.4, shade(c, 0.9));
        p.stands([x - 0.2, z - 0.3], [x + 4.35, z + 5.2], [GROUND + 2.4, GROUND + 2.55], Solid::Floor, RUSTED);
    }
    for (x, z) in [(20.0, 45.0), (43.0, 16.0), (99.0, 45.0), (80.0, 134.0)] {
        for d in [0.0, 6.0] {
            block(p, [x + d, z], [0.06, 0.06], [GROUND, GROUND + 2.2], IRON);
        }
        block(p, [x + 3.0, z], [3.0, 0.012], [GROUND + 2.1, GROUND + 2.13], IRON);
        for (k, c) in [[170.0, 160.0, 150.0], [100.0, 120.0, 160.0], [160.0, 90.0, 80.0]].into_iter().enumerate() {
            block(p, [x + 1.0 + 1.8 * k as f32, z], [0.5, 0.02], [GROUND + 1.0, GROUND + 2.1], shade(c, dice.range_f32(0.85, 1.1)));
        }
    }
    // Containers, drums and timber in the yards, and wheels and bags against walls.
    for (x, z, quarter) in [(20.0, 50.0, 0), (98.0, 50.0, 1), (154.0, 53.0, 0), (100.0, 160.0, 1)] {
        put(p, Out::Container { long: false, c: [[120.0, 70.0, 52.0], [70.0, 96.0, 110.0]][dice.below(2) as usize], open: dice.below(2) == 0, seed: lot(x, z) }, [x, z], GROUND, quarter);
    }
    for (x, z) in [(12.0, 57.3), (46.0, 59.0), (90.0, 152.5), (130.0, 120.0), (160.0, 122.4), (32.0, 30.0)] {
        put(p, Out::Pallets { n: 2 + dice.below(5), seed: lot(x, z) }, [x, z], GROUND, dice.below(4));
        put(p, Out::Tyres { seed: lot(z, x) }, [x + 1.6, z], GROUND, 0);
    }
    // Cover where people go.
    for at in [[18.0, 48.0], [30.0, 40.0], [48.0, 60.0], [22.0, 11.0], [54.0, 24.0], [82.0, 30.0], [120.0, 46.0], [124.0, 28.0], [146.0, 54.0], [165.0, 30.0], [96.0, 14.0], [116.0, 12.0], [152.0, 14.0], [12.0, 80.0], [10.0, 148.0], [52.0, 162.0], [70.0, 133.0], [86.0, 164.0], [100.0, 158.0], [108.0, 132.0], [124.0, 123.0], [144.0, 145.0], [160.0, 123.0], [50.0, 128.0], [108.0, 112.0], [69.0, 110.0], [166.0, 110.0], [70.0, 66.0], [124.0, 70.0], [62.0, 18.0]] {
        let (x, z) = (at[0] + dice.range_f32(-0.8, 0.8), at[1] + dice.range_f32(-0.8, 0.8));
        litter(p, dice, [x, z]);
    }
    for (x, z) in [(45.0, 24.0), (124.0, 56.0), (80.0, 162.0), (162.0, 146.0)] {
        car(p, dice, [x, z], 0);
    }
}

/// Beyond the wall about it the town goes on: fronts of houses nobody comes to, of many heights, with rows of windows.
fn skyline(p: &mut Plan, dice: &mut Rng) {
    for side in 0..4 {
        let mut at = LOW - 10.0;
        while at < HIGH_END + 6.0 {
            let long = dice.range_f32(11.0, 19.0);
            let high = dice.range_f32(11.0, 20.0);
            let c = shade([[158.0, 152.0, 140.0], [146.0, 128.0, 104.0], [132.0, 136.0, 140.0]][dice.below(3) as usize], dice.range_f32(0.9, 1.1));
            // Along which axis the row runs, and how deep it stands beyond the wall.
            let k = side % 2;
            let (near, far) = if side < 2 { (HIGH_END + 5.5, HIGH_END + 11.0) } else { (LOW - 11.0, LOW - 5.5) };
            let part = |p: &mut Plan, a: f32, b: f32, deep: [f32; 2], y: [f32; 2], c: C| {
                let (mut lo, mut hi) = ([deep[0]; 2], [deep[1]; 2]);
                (lo[k], hi[k]) = (a, b);
                p.stands(lo, hi, y, Solid::Wall, c);
            };
            // The rows along x stop where those along z stand.
            let (from, to): (f32, f32) = if k == 0 { (at, (at + long).min(HIGH_END + 11.0)) } else { (at.max(LOW - 5.0), (at + long).min(HIGH_END + 5.0)) };
            if to - from > 4.0 {
                part(p, from, to - 0.3, [near, far], [UNDER, GROUND + high], c);
                let face = if side < 2 { [near - 0.08, near] } else { [far, far + 0.08] };
                let mut up = 0.4;
                while up + 3.5 < high {
                    part(p, from + 0.8, to - 1.1, face, [GROUND + up + 2.0, GROUND + up + 3.1], DARK_GLASS);
                    up += STOREY;
                }
                let pier = if side < 2 { [near - 0.16, near] } else { [far, far + 0.16] };
                let mut a = from + 2.6;
                while a < to - 2.0 {
                    part(p, a - 0.5, a + 0.5, pier, [GROUND, GROUND + high], c);
                    a += 3.2;
                }
                part(p, from - 0.1, to - 0.2, if side < 2 { [near - 0.2, far] } else { [near, far + 0.2] }, [GROUND + high, GROUND + high + 0.4], shade(c, 0.8));
            }
            at += long + dice.range_f32(0.0, 7.0);
        }
    }
    // Chimneys of some works far off.
    for (x, z) in [(40.0, HIGH_END + 8.0), (HIGH_END + 8.0, 60.0), (LOW - 8.0, 130.0)] {
        block(p, [x, z], [1.3, 1.3], [UNDER, GROUND + 34.0], [120.0, 74.0, 62.0]);
        block(p, [x, z], [1.5, 1.5], [GROUND + 30.0, GROUND + 31.5], [190.0, 186.0, 176.0]);
    }
}

/// The ways out: the east end of the main street, the sewer, and the west end.
fn exits(p: &mut Plan) {
    let marks = |p: &mut Plan, a: [f32; 2], b: [f32; 2], y: f32, c: C| {
        for (lo, hi) in [(a, [b[0], a[1] + 0.2]), ([a[0], b[1] - 0.2], b), ([a[0], a[1] + 0.2], [a[0] + 0.2, b[1] - 0.2]), ([b[0] - 0.2, a[1] + 0.2], [b[0], b[1] - 0.2])] {
            p.stands(lo, hi, [y - 0.01, y + 0.015], Solid::Floor, c);
        }
    };
    p.exits.push(Exit { area: area([162.0, 84.0], [167.4, 92.0], GROUND), asks: None });
    marks(p, [162.0, 84.0], [167.4, 92.0], GROUND, GATE);
    boxed(p, [167.55, 83.5], [167.7, 92.5], 0.0, 3.2, GATE);
    let (lo, hi) = SEWER;
    p.exits.push(Exit { area: area([lo[0] + 0.2, lo[1] + 0.4], [hi[0] - 0.5, lo[1] + 5.0], UNDER), asks: Some(EAST_KEY) });
    marks(p, [lo[0] + 0.2, lo[1] + 0.4], [hi[0] - 0.5, lo[1] + 5.0], UNDER + MAT, BARRED);
    p.stands([lo[0] + 0.2, lo[1] + 0.12], [hi[0] - 0.5, lo[1] + 0.24], [UNDER, UNDER + 2.6], Solid::Wall, BARRED);
    p.exits.push(Exit { area: area([8.6, 84.0], [14.0, 92.0], GROUND), asks: Some(WEST_KEY) });
    marks(p, [8.6, 84.0], [14.0, 92.0], GROUND, BARRED);
    boxed(p, [8.3, 83.5], [8.45, 92.5], 0.0, 3.2, BARRED);
}

pub fn build(seed: u64) -> Plan {
    let (mut p, mut dice) = laid(seed);
    for k in 0..2 {
        if dice.below(2) == 0 {
            p.mirrors(k);
        }
    }
    p
}

/// The town before the seed turns it.
fn laid(seed: u64) -> (Plan, Rng) {
    let mut dice = Rng::new(seed ^ 0x6369_7669_6367_7269);
    let mut p = Plan { size: SIZE, furnished: true, ..Plan::default() };
    // Houses first, what lies lowest first.
    below(&mut p);
    for s in &HOUSES {
        house(&mut p, &mut dice, s);
    }
    theatre_house(&mut p);
    boss_house(&mut p);

    // From here on all is loose.
    p.fences([LOW, LOW], [HIGH_END, HIGH_END], [GROUND, GROUND + 3.0], CONCRETE);
    land(&mut p);
    for (n, s) in HOUSES.iter().enumerate() {
        dresses(&mut p, &mut dice, n, s);
    }
    for n in [FLATS, 1, 6] {
        balconies(&mut p, &mut dice, &HOUSES[n]);
    }
    hotel(&mut p, &HOUSES[HOTEL]);
    theatre_things(&mut p, &mut dice);
    boss_things(&mut p, &mut dice);
    site(&mut p, &mut dice);
    below_things(&mut p, &mut dice);
    street(&mut p, &mut dice);
    yards(&mut p, &mut dice);
    skyline(&mut p, &mut dice);
    exits(&mut p);

    // Out of doors: the main street, the square, the park, the northern yards and the southern.
    let outdoors = [
        area([8.0, 77.0], [168.0, 99.0], GROUND), area([36.0, 30.0], [64.0, 58.0], GROUND), area([122.0, 146.0], [166.0, 166.0], GROUND),
        area([64.0, 132.0], [112.0, 166.0], GROUND), area([10.0, 38.0], [54.0, 58.0], GROUND),
    ];
    p.rooms.extend(outdoors.map(|a| (Use::Hall, a)));
    p.starts = [[12.0, 150.0], [12.0, 16.0], [20.0, 97.5], [60.0, 160.0], [80.0, 14.0], [12.0, 52.0]].map(|[x, z]: [f32; 2]| [x, GROUND, z]).to_vec();
    p.parts = vec![
        area([8.0, 81.0], [168.0, 95.0], GROUND),
        area([THEATRE.0[0], THEATRE.0[1] + 8.0], THEATRE.1, GROUND),
        area(HOUSES[HOTEL].lo, HOUSES[HOTEL].hi, GROUND),
        area([10.0, 117.0], [52.0, 156.0], GROUND),
        area([138.0, 16.0], [166.0, 44.0], GROUND),
        area([36.0, 30.0], [64.0, 58.0], GROUND),
        area(HOUSES[FLATS].lo, HOUSES[FLATS].hi, ABOVE),
    ];
    fills(&mut p, &mut dice);
    trees(&mut p, &mut dice);
    beds(&mut p);
    centres(&mut p);
    // The woods behind the wall, but for where the houses of the town beyond stand.
    let walls = p.blocks.clone();
    p.woods_about(&mut dice);
    let [lo, hi] = p.bounds;
    p.trees.retain(|t| (0..2).all(|k| t.at[k] > lo[k] && t.at[k] < hi[k]) || !walls.iter().any(|b| b.y[1] > GROUND + 1.0 && (0..2).all(|k| t.at[k] > b.lo[k] - 2.0 && t.at[k] < b.hi[k] + 2.0)));
    (p, dice)
}

#[cfg(test)]
mod tests {
    use super::super::maps::Map;
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn town(seed: u64) -> Battle {
        Battle::new(seed, BattleConfig::raid_on(Map::CivicGrid, 0.0))
    }

    #[test]
    fn the_second_flight_of_a_house_is_turned_with_it() {
        for seed in 0..8 {
            let p = build(seed);
            for h in &p.houses {
                for (foot, head) in h.stairs.iter().chain(&h.upper) {
                    assert!([foot, head].iter().all(|q| (0..2).all(|k| q[k * 2] > h.lo[k] && q[k * 2] < h.hi[k])), "seed {seed}: {q:?} out of {:?}", h.lo, q = foot);
                }
            }
        }
    }

    #[test]
    fn one_steps_from_every_paving_onto_the_land_beside_it() {
        for seed in 0..3 {
            let b = town(seed);
            let stage = b.raid.as_ref().unwrap().stage.clone();
            let ways = &stage.ways;
            // Every step of the net on the ground that ends off the slabs can be walked.
            let bare = |p: [f32; 3]| (p[1] - b.land.height(p[0], p[2])).abs() < 0.001;
            let mut stuck = Vec::new();
            let mut c = b.clone();
            c.fighters.truncate(1);
            (0..c.doors.len()).for_each(|d| c.sets_door(d, 1.0));
            for from in ways.places.iter().filter(|p| (p[1] - GROUND).abs() < 0.3) {
                for (dx, dz) in [(0.5f32, 0.0f32), (-0.5, 0.0), (0.0, 0.5), (0.0, -0.5)] {
                    let Some(to) = ways.near([from[0] + dx, from[1], from[2] + dz]).map(|n| ways.places[n as usize]) else { continue };
                    if bare(*from) || !bare(to) || (to[0] - from[0] - dx).abs() + (to[2] - from[2] - dz).abs() > 0.01 {
                        continue;
                    }
                    let f = &mut c.fighters[0];
                    (f.x, f.y, f.z) = (from[0], from[1], from[2]);
                    (0..12).for_each(|_| { c.sets_his_feet(0, dx.atan2(dz), 3.0); });
                    let f = &c.fighters[0];
                    if (f.x - from[0]) * dx + (f.z - from[2]) * dz < 0.15 {
                        stuck.push((*from, to));
                    }
                }
            }
            assert!(stuck.len() < 12, "seed {seed}: {} places, {:?}", stuck.len(), &stuck[..12.min(stuck.len())]);
        }
    }

    #[test]
    fn no_open_ground_as_large_as_a_room_is_left_bare() {
        for seed in 0..12 {
            let mut p = laid(seed).0;
            // Back to where it was laid out.
            let back = |v: f32| ((v - MARGIN) * 1000.0).round() / 1000.0;
            p.blocks.iter_mut().for_each(|b| (b.lo, b.hi) = (b.lo.map(back), b.hi.map(back)));
            p.houses.iter_mut().for_each(|h| (h.lo, h.hi) = (h.lo.map(|v| v - MARGIN), h.hi.map(|v| v - MARGIN)));
            p.things.iter_mut().for_each(|t| t.at = t.at.map(back));
            p.meadows.iter_mut().for_each(|m| (m.lo, m.hi) = (m.lo.map(|v| v - MARGIN), m.hi.map(|v| v - MARGIN)));
            p.exits.iter_mut().for_each(|e| (e.area.lo, e.area.hi) = (e.area.lo.map(|v| v - MARGIN), e.area.hi.map(|v| v - MARGIN)));
            p.starts.iter_mut().for_each(|s| (s[0], s[2]) = (s[0] - MARGIN, s[2] - MARGIN));
            let taken = bare_grid(&p);
            let empty: Vec<(usize, usize)> = (0..CELLS - ROOMY).flat_map(|z| (0..CELLS - ROOMY).map(move |x| (x, z))).filter(|(x, z)| free(&taken, *x, *z)).collect();
            assert!(empty.is_empty(), "seed {seed}: {empty:?}");
        }
    }

    #[test]
    fn one_walks_from_the_street_to_the_top_floor_of_the_flats_and_down_into_the_sewer() {
        for seed in 0..std::env::var("WALKS").ok().and_then(|v| v.parse().ok()).unwrap_or(6) {
            let mut b = town(seed);
            (0..b.doors.len()).for_each(|d| b.sets_door(d, 1.0));
            let stage = b.raid.as_ref().unwrap().stage.clone();
            // The highest room of the town, and the sewer.
            let top = stage.plan.rooms.iter().map(|r| r.1).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
            assert!((top.y - GROUND - 4.0 * STOREY).abs() < 0.01, "five storeys: {top:?}");
            let sewer = stage.plan.rooms.iter().find(|r| r.0 == Use::Passage).unwrap().1.middle();
            let up = *stage.ways.places.iter().find(|p| top.holds(**p)).expect("a place up there");
            for to in [up, sewer] {
                let me = b.player();
                let mut way = stage.ways.way([me.x, me.y, me.z], to, &[]).expect("a way");
                for _ in 0..12000 {
                    let me = b.player();
                    let here = [me.x, me.y, me.z];
                    let Some(next) = stage.ways.next(&mut way, here) else { break };
                    // Without a run-up: with it one circles a place that lies behind him.
                    b.sets_his_feet(0, (next[0] - here[0]).atan2(next[2] - here[2]), 3.0);
                }
                let me = b.player();
                assert!((me.x - to[0]).hypot(me.z - to[2]) < 1.5 && (me.y - to[1]).abs() < 0.1, "seed {seed}: at {},{},{} and not {to:?}", me.x, me.y, me.z);
            }
        }
    }

    #[test]
    fn every_storey_of_every_house_is_come_to_and_the_sewer_joins_both_sides_of_the_street() {
        let b = town(1);
        let stage = b.raid.as_ref().unwrap().stage.clone();
        for s in &HOUSES {
            for g in 0..s.storeys {
                let y = GROUND + g as f32 * STOREY;
                // The seed may have turned the town about either middle line.
                let turned = |p: &[f32; 3]| [[p[0], p[2]], [SIZE - p[0], p[2]], [p[0], SIZE - p[2]], [SIZE - p[0], SIZE - p[2]]];
                let n = stage.ways.places.iter().filter(|p| (p[1] - y).abs() < 0.1 && turned(p).iter().any(|q| (0..2).all(|k| q[k] > s.lo[k] + MARGIN + 0.2 && q[k] < s.hi[k] + MARGIN - 0.2))).count();
                assert!(n > 100, "storey {g} of {:?}: {n} places", s.lo);
            }
        }
        let sides: std::collections::HashSet<bool> = stage.ways.places.iter().filter(|p| p[1] < GROUND - 1.0).map(|p| p[2] > SIZE / 2.0).collect();
        assert_eq!(sides.len(), 2);
    }
}
