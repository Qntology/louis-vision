//! The second: a clean, bright station for research, all of it under the ground, 100 by 96 metres under one lid of rock and concrete.
//!
//! In the middle stands a hall two storeys high round a column of blue glass. Its control room looks down on it from behind a wall of glass; a gallery of
//! steel runs opposite and a catwalk joins the two. A ring of corridor goes round the hall, and four wings lie about it, each with its colour and letter:
//! A, the laboratories, to the north, with the goods lift between them; B, the servers and the cold store with the strongroom, to the east; C, the test chamber
//! with the machine that is as high as the hall, to the south; D, offices, canteen and quarters, to the west. Under all four lies the machine level, low and
//! dim, with tanks, pumps, pipes and grated walks, and a stair comes down into it from every wing.
//!
//! It is dusk down here: few lamps, every third of the corridors dead, and only the canteen, one laboratory and the control room are bright. Stripes and
//! letters are thin painted blocks before the walls of the houses; along the walls of the rooms stands what furniture.rs brings for each use, and in their
//! middles what this station has of its own (station_things.rs), so that no floor is bare and no corridor an empty tube. The seed turns the station, says which room of D is what, which key opens which of
//! the two quiet ways out, and moves what stands about.

use sandbox_world::rng::Rng;

use super::doors::HALF_SINGLE;
use super::land::Land;
use super::outdoor_things::Out;
use super::station_things::Station;
use super::foundry::{amid, Area, Exit, Gap, Plan, Room, BARRED, BOXES, GATE, GROUND, ABOVE, RUN, STEEL, TABLE, TOP, UNDER};
use super::maps::About;
use super::rooms::{Opening, Works, HIGH, SLAB, STOREY, TREAD};
use super::wares::{Chest, Use, EAST_KEY, STRONG_KEY, WEST_KEY};
use super::world::Solid;

const SIZE: f32 = 128.0;
pub const ABOUT: About = About { id: "undercroft", built: true, size_m: SIZE, open: false, bots: super::raid::BOTS, build };

type C = [f32; 3];
const WHITE: C = [208.0, 212.0, 212.0];
const PANEL: C = [184.0, 192.0, 196.0];
const FLOOR: C = super::maps::TILES;
const CEILING: C = super::maps::PLATES;
const GROUT: C = [92.0, 98.0, 102.0];
const UNDERSIDE: C = [78.0, 80.0, 84.0];
const DARK: C = [52.0, 56.0, 62.0];
const YELLOW: C = [214.0, 180.0, 46.0];
const BLACK: C = [34.0, 34.0, 36.0];
const CORE: C = [84.0, 176.0, 224.0];
const LEAF: C = [78.0, 128.0, 72.0];
const BLUE_LIGHT: C = [70.0, 170.0, 240.0];
const GREEN_LIGHT: C = [110.0, 226.0, 190.0];
const BLANKET: [C; 3] = [[92.0, 112.0, 152.0], [148.0, 98.0, 104.0], [112.0, 132.0, 112.0]];
const PIPE: [C; 4] = [[170.0, 82.0, 60.0], [82.0, 124.0, 154.0], [188.0, 158.0, 64.0], [140.0, 146.0, 150.0]];
const TANK: [C; 3] = [[150.0, 156.0, 160.0], [104.0, 132.0, 128.0], [160.0, 118.0, 82.0]];
/// The colours of the wings A to D: blue, green, yellow, red.
const WING: [C; 4] = [[40.0, 98.0, 196.0], [24.0, 140.0, 112.0], [222.0, 170.0, 24.0], [186.0, 46.0, 42.0]];

/// The corner of the station on the land, and how long and deep it is. Whole numbers: a place of the net of ways stays one.
const AT: [f32; 2] = [14.0, 16.0];
const LONG: [f32; 2] = [100.0, 96.0];
const HALL: [[f32; 2]; 2] = [[36.0, 36.0], [64.0, 68.0]];
/// The mezzanine of the control room begins here, and its wall of glass stands here.
const CONTROL: f32 = 59.0;
/// The machine level.
const DEEP: [[f32; 2]; 2] = [[4.0, 22.0], [96.0, 80.0]];
/// The stairs down, one in each wing: where their lowest step begins, along which axis and which way they rise.
const STAIRS: [([f32; 2], usize, f32); 4] = [([61.0, 77.5], 0, 1.0), ([73.0, 38.5], 0, 1.0), ([35.0, 28.5], 1, -1.0), ([13.0, 52.0], 0, -1.0)];
const HALF_STAIR: f32 = 1.0;
/// How far the panels stand before the walls.
const PROUD: f32 = 0.05;
/// Where somebody may begin: nothing is put there.
const STARTS: [(f32, f32); 6] = [(5.0, 32.5), (96.0, 32.5), (4.0, 15.0), (5.0, 71.5), (96.0, 71.5), (34.0, 33.5)];
/// Below a lamp burns at the foot of every stair and over the pumps, and nowhere else.
const DEEP_LAMPS: [(f32, f32); 6] = [(59.5, 77.5), (71.5, 38.5), (35.0, 30.5), (15.0, 52.0), (29.0, 31.0), (67.0, 66.0)];

/// The lamps of the corridors, one after the other along each, and whether it burns: every third is dead.
fn corridor_lamps() -> impl Iterator<Item = (f32, f32, bool)> {
    let long = [32.5, 70.5].into_iter().flat_map(|z| (0..9).map(move |i| (6.0 + 11.0 * i as f32, z)));
    let sides = [33.8, 66.2].into_iter().flat_map(|x| [41.0, 51.5, 62.0].map(|z| (x, z)));
    long.chain(sides).chain([(5.0, 12.0), (5.0, 24.0)]).enumerate().map(|(n, (x, z))| (x, z, n % 3 != 2))
}

/// So many places in rows over a floor, about so far apart, at a height.
fn in_rows(lo: [f32; 2], hi: [f32; 2], high: f32, apart: f32) -> Vec<[f32; 3]> {
    let n: [usize; 2] = std::array::from_fn(|k| ((hi[k] - lo[k]) / apart).round().max(1.0) as usize);
    (0..n[0]).flat_map(|i| (0..n[1]).map(move |j| [i, j])).map(|m| {
        let m: [f32; 2] = std::array::from_fn(|k| lo[k] + (hi[k] - lo[k]) * (m[k] as f32 + 0.5) / n[k] as f32);
        [m[0], high, m[1]]
    }).collect()
}

/// A thing of the station at a place. `quarter`: 0 with its x along x and its z along z, and on by quarters.
fn thing(p: &mut Plan, what: Station, m: [f32; 2], floor: f32, quarter: u32) {
    p.things.push(Out::Station(what).stands(at(m[0], m[1]), Some(floor), quarter));
}

fn barrel(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    let c = [[52.0, 96.0, 140.0], [150.0, 60.0, 46.0], [86.0, 104.0, 80.0], [176.0, 140.0, 40.0]][dice.below(4) as usize];
    p.things.push(Out::Barrel { c }.stands(at(m[0], m[1]), Some(floor), 0));
}

/// Pallets and their cartons at a place, turned any of four ways.
fn cartons(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    let seed = dice.below(1 << 20);
    thing(p, Station::Cartons { seed }, m, floor, dice.below(4));
}

/// A level railing of steel from one place to another, which lie along x or along z.
fn rail(p: &mut Plan, a: [f32; 2], b: [f32; 2], floor: f32) {
    let (long, quarter) = if (b[0] - a[0]).abs() > (b[1] - a[1]).abs() { ((b[0] - a[0]).abs(), if b[0] > a[0] { 0 } else { 2 }) } else { ((b[1] - a[1]).abs(), if b[1] > a[1] { 1 } else { 3 }) };
    thing(p, Station::Rail { long, rise: 0.0 }, a, floor, quarter);
}

/// The steel of a flight of stairs: a side plate and a sloping railing on each hand, and a plate of landing before its lowest step.
fn steelwork(p: &mut Plan, foot: [f32; 2], axis: usize, way: f32, half: f32, floor: f32) {
    let quarter = match (axis, way > 0.0) { (0, true) => 0, (1, true) => 1, (0, false) => 2, _ => 3 };
    for side in [-1.0, 1.0] {
        let mut m = foot;
        m[1 - axis] += side * (half + 0.02);
        thing(p, Station::Stringer { long: RUN, rise: STOREY }, m, floor, quarter);
        m[1 - axis] -= side * 0.09;
        thing(p, Station::Rail { long: RUN - TREAD, rise: STOREY }, m, floor, quarter);
    }
    let (mut a, mut b) = ([0.0; 2], [0.0; 2]);
    (a[axis], b[axis]) = ((foot[axis] - way * 0.9).min(foot[axis]), (foot[axis] - way * 0.9).max(foot[axis]));
    (a[1 - axis], b[1 - axis]) = (foot[1 - axis] - half, foot[1 - axis] + half);
    deck(p, a, b, [floor, floor + 0.02], STEEL);
}

/// A place of the station on the land.
fn at(x: f32, z: f32) -> [f32; 2] {
    [AT[0] + x, AT[1] + z]
}

fn on(x: f32, y: f32, z: f32) -> [f32; 3] {
    [AT[0] + x, y, AT[1] + z]
}

fn area(lo: [f32; 2], hi: [f32; 2], y: f32) -> Area {
    Area { lo: at(lo[0], lo[1]), hi: at(hi[0], hi[1]), y }
}

/// A box by the corners of its ground in the station and from which height to which over a floor.
fn cube(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], floor: f32, y: [f32; 2], c: C) {
    p.stands(at(lo[0], lo[1]), at(hi[0], hi[1]), [floor + y[0], floor + y[1]], Solid::Wall, c);
}

/// The same by its middle and how wide and deep it is.
fn lump(p: &mut Plan, m: [f32; 2], size: [f32; 2], floor: f32, y: [f32; 2], c: C) {
    cube(p, [m[0] - size[0] / 2.0, m[1] - size[1] / 2.0], [m[0] + size[0] / 2.0, m[1] + size[1] / 2.0], floor, y, c);
}

/// Something flat: a step, a deck, a line on the floor.
fn deck(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], y: [f32; 2], c: C) {
    p.stands(at(lo[0], lo[1]), at(hi[0], hi[1]), y, Solid::Floor, c);
}

fn pane(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], y: [f32; 2]) {
    p.solid(at(lo[0], lo[1]), at(hi[0], hi[1]), y, Solid::Glass);
}

/// Something round, as strips side by side: tanks, columns, the machine.
fn round(p: &mut Plan, m: [f32; 2], r: f32, floor: f32, y: [f32; 2], c: C) {
    let n = ((r * 2.0 / 0.7).round() as i32).clamp(3, 9);
    for i in 0..n {
        let (a, b) = (-r + 2.0 * r * i as f32 / n as f32, -r + 2.0 * r * (i + 1) as f32 / n as f32);
        let mid = (a + b) / 2.0;
        let half = (r * r - mid * mid).sqrt();
        cube(p, [m[0] - half, m[1] + a], [m[0] + half, m[1] + b], floor, y, c);
    }
}

/// Slats of yellow and black along a line, on the floor or up a wall.
fn warns(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], y: [f32; 2]) {
    let k = usize::from(hi[1] - lo[1] > hi[0] - lo[0]);
    let n = ((hi[k] - lo[k]) / 0.7).round().max(2.0) as usize;
    for i in 0..n {
        let (mut a, mut b) = (lo, hi);
        a[k] = lo[k] + (hi[k] - lo[k]) * i as f32 / n as f32;
        b[k] = lo[k] + (hi[k] - lo[k]) * (i + 1) as f32 / n as f32;
        p.stands(at(a[0], a[1]), at(b[0], b[1]), y, if y[1] - y[0] < 0.05 { Solid::Floor } else { Solid::Wall }, if i % 2 == 0 { YELLOW } else { BLACK });
    }
}

/// White panels before a face of a wall, with a dark foot and a stripe of the colour of the wing; `gaps`: from, to, and from which height to which nothing is.
/// `k`: the axis along which the wall runs, `off`: where its face is on the other, `out`: which way the face looks.
fn clad(p: &mut Plan, k: usize, off: f32, out: f32, [from, to]: [f32; 2], floor: f32, gaps: &[[f32; 4]], stripe: C) {
    let mut cuts: Vec<f32> = gaps.iter().flat_map(|g| [g[0], g[1]]).chain([from, to]).filter(|v| (from..=to).contains(v)).collect();
    cuts.sort_by(f32::total_cmp);
    cuts.dedup();
    for w in cuts.windows(2).filter(|w| w[1] - w[0] > 0.02) {
        let open = gaps.iter().find(|g| g[0] < w[1] - 0.01 && g[1] > w[0] + 0.01);
        for (a, b, c) in [(0.0, 1.0, PANEL), (1.0, 1.4, stripe), (1.4, HIGH, WHITE)] {
            let parts = match open { Some(g) => [[a, b.min(g[2])], [a.max(g[3]), b]], None => [[a, b], [0.0, 0.0]] };
            for y in parts.into_iter().filter(|y| y[1] - y[0] > 0.02) {
                // Proud enough that far off it is still told from the wall behind it.
                let (mut lo, mut hi) = ([off.min(off + out * PROUD); 2], [off.max(off + out * PROUD); 2]);
                (lo[k], hi[k]) = (w[0], w[1]);
                cube(p, lo, hi, floor, y, c);
            }
        }
    }
}

/// Letters and figures of our own, five rows of three.
fn glyph(c: char) -> [u8; 5] {
    match c {
        'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b011, 0b100, 0b100, 0b100, 0b011],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b110, 0b001, 0b010, 0b100, 0b111],
        '3' => [0b110, 0b001, 0b010, 0b001, 0b110],
        _ => [0b101, 0b101, 0b111, 0b001, 0b001],
    }
}

/// A word on a wall. Painted after the station was turned, or it would be read in a mirror.
struct Sign {
    /// The middle of its foot, on the face of the wall, in the station.
    at: [f32; 2],
    /// The way the face looks: 0 to z, 1 to x, 2 and 3 the other way.
    looks: usize,
    word: &'static str,
    wing: usize,
    cell: f32,
    up: f32,
}

impl Sign {
    fn stamps(&self, p: &mut Plan, turned: [bool; 2]) {
        let mut m = at(self.at[0], self.at[1]);
        let mut n = [[0.0, 1.0], [1.0, 0.0], [0.0, -1.0], [-1.0, 0.0]][self.looks];
        for k in 0..2 {
            if turned[k] {
                (m[k], n[k]) = (SIZE - m[k], -n[k]);
            }
        }
        // To the right of one who reads it.
        let right = [-n[1], n[0]];
        let wide = (self.word.len() * 4 - 1) as f32 * self.cell;
        let place = |along: f32, out: f32| [m[0] + right[0] * along + n[0] * out, m[1] + right[1] * along + n[1] * out];
        let mut stamp = |along: [f32; 2], y: [f32; 2], out: [f32; 2], c: C| {
            let (a, b) = (place(along[0], out[0]), place(along[1], out[1]));
            p.stands([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])], [GROUND + y[0], GROUND + y[1]], Solid::Wall, c);
        };
        // A panel of the colour of the wing, and on it white letters.
        let (left, high) = (-wide / 2.0, self.cell * 5.0);
        stamp([left - self.cell, -left + self.cell], [self.up - self.cell, self.up + high + self.cell], [0.0, 0.07], WING[self.wing]);
        for (i, ch) in self.word.chars().enumerate() {
            for (row, bits) in glyph(ch).iter().enumerate() {
                let y = self.up + (4 - row) as f32 * self.cell;
                // A run of cells in a row is one block.
                let mut col = 0;
                while col < 3 {
                    let run = (col..3).take_while(|c| bits >> (2 - c) & 1 == 1).count();
                    if run > 0 {
                        let from = left + (i * 4 + col) as f32 * self.cell;
                        stamp([from, from + run as f32 * self.cell], [y, y + self.cell], [0.07, 0.09], WHITE);
                    }
                    col += run.max(1);
                }
            }
        }
    }
}

/// A room of a wing: where, what it is used for, which wing, what is in its walls (side, gap), which of its sides look on a corridor and are clad there.
struct Chamber {
    lo: [f32; 2],
    hi: [f32; 2],
    what: Use,
    wing: usize,
    storeys: u32,
    works: Works,
    gaps: Vec<(usize, Gap)>,
    clad: &'static [usize],
}

/// From, to, and from which height to which a gap opens, along its wall.
fn runs(g: Gap) -> [f32; 4] {
    match g {
        Gap::Door(p) => [amid(p) - HALF_SINGLE, amid(p) + HALF_SINGLE, 0.0, 2.2],
        Gap::Window(p) => [p - 0.9, p + 0.9, 1.0, 2.2],
        Gap::Hole(a, b, low, high) => [a, b, low, high],
    }
}

/// The same in places of the land.
fn laid(g: Gap, k: usize) -> Gap {
    let by = AT[k];
    match g {
        Gap::Door(p) => Gap::Door(p + by),
        Gap::Window(p) => Gap::Window(p + by),
        Gap::Hole(a, b, low, high) => Gap::Hole(a + by, b + by, low, high),
    }
}

/// A door from a room into the one beside it: a leaf in the wall of the first, a hole in that of the second.
fn through(side: usize, m: f32) -> [(usize, Gap); 2] {
    [(side, Gap::Door(m)), ((side + 2) % 4, Gap::Hole(amid(m) - HALF_SINGLE, amid(m) + HALF_SINGLE, 0.0, 2.2))]
}

fn door(side: usize, m: f32) -> (usize, Gap) {
    (side, Gap::Door(m))
}

/// A long window of glass with a sill; it breaks with the first round.
fn glazed(side: usize, a: f32, b: f32) -> (usize, Gap) {
    (side, Gap::Hole(a, b, 0.9, 2.4))
}

fn chambers(dice: &mut Rng) -> Vec<Chamber> {
    let room = |lo: [f32; 2], hi: [f32; 2], what: Use, wing: usize, gaps: Vec<(usize, Gap)>, clad: &'static [usize]| {
        // Most rooms are dark but for a pool under a lamp; the canteen and one laboratory are lit all over.
        let works = if what == Use::Canteen || lo == [22.6, 73.0] { Works::Lit } else { Works::Dim };
        Chamber { lo, hi, what, wing, storeys: 1, works, gaps, clad }
    };
    // Which room of the living wing is what.
    let mut living = [Use::Canteen, Use::Office, Use::Lockers];
    for i in (1..3).rev() {
        living.swap(i, dice.below(i as u32 + 1) as usize);
    }
    let mut all = vec![
        // A: the laboratories, two and two, the goods lift between the pairs.
        room([0.4, 73.0], [22.0, 95.6], Use::Workshop, 0, vec![door(2, 12.0), glazed(2, 3.0, 9.0), glazed(2, 15.0, 20.0), through(1, 84.0)[0]], &[2]),
        room([22.6, 73.0], [43.0, 95.6], Use::Workshop, 0, vec![through(1, 84.0)[1], door(2, 34.0), glazed(2, 24.0, 31.0), glazed(2, 37.0, 42.0), door(1, 79.0), glazed(1, 82.0, 86.0)], &[2, 1]),
        room([57.0, 73.0], [77.4, 95.6], Use::Workshop, 0, vec![door(3, 79.0), glazed(3, 82.0, 86.0), door(2, 72.0), glazed(2, 59.0, 66.0), through(1, 88.0)[0]], &[2, 3]),
        room([78.0, 73.0], [99.6, 95.6], Use::Office, 0, vec![through(1, 88.0)[1], door(2, 90.0), glazed(2, 81.0, 87.0), glazed(2, 93.0, 97.0)], &[2]),
        // B: the servers, the cold store and the strongroom behind them.
        room([68.6, 34.0], [86.0, 70.0], Use::Stores, 1, vec![door(3, 43.0), door(3, 61.0), glazed(3, 47.0, 57.0), door(2, 80.0), door(0, 74.0), through(1, 47.0)[0], through(1, 63.0)[0]], &[0, 2, 3]),
        room([86.6, 34.0], [99.6, 52.0], Use::Stores, 1, vec![through(1, 47.0)[1], door(2, 93.0)], &[2]),
        room([86.6, 52.6], [99.6, 70.0], Use::Strongroom, 1, vec![through(1, 63.0)[1], door(0, 93.0)], &[0]),
        // C: the pumps, the test chamber two storeys high, and its workshop.
        room([10.0, 0.4], [29.4, 31.0], Use::Pumps, 2, vec![door(0, 20.0), door(3, 8.0), through(1, 12.0)[0]], &[0, 3]),
        room([70.6, 0.4], [99.6, 31.0], Use::Workshop, 2, vec![through(1, 14.0)[1], door(0, 80.0), door(0, 95.0), glazed(0, 85.0, 91.0)], &[0]),
    ];
    let mut test = room([30.0, 0.4], [70.0, 31.0], Use::Hall, 2, vec![through(1, 12.0)[1], through(1, 14.0)[0], door(0, 41.0), door(0, 59.0), glazed(0, 45.0, 55.0), glazed(0, 32.0, 37.0), glazed(0, 63.0, 68.0)], &[0]);
    test.storeys = 2;
    all.push(test);
    // D: where people live, one behind the other.
    for (n, z) in [[34.0, 46.0], [46.6, 58.0], [58.6, 70.0]].into_iter().enumerate() {
        let mid = (z[0] + z[1]) / 2.0;
        let mut gaps = vec![door(1, mid), glazed(1, z[0] + 1.2, mid - 1.8), glazed(1, mid + 1.8, z[1] - 1.2)];
        if n < 2 { gaps.push(through(0, 24.0)[0]); }
        if n > 0 { gaps.push(through(0, 24.0)[1]); }
        if n == 0 { gaps.push(door(2, 14.0)); }
        if n == 2 { gaps.push(door(0, 14.0)); }
        all.push(room([0.4, z[0]], [31.4, z[1]], living[n], 3, gaps, &[0, 1, 2]));
    }
    all
}

impl Chamber {
    fn builds(&self, p: &mut Plan) {
        let gaps: Vec<(u32, usize, Gap)> = self.gaps.iter().map(|(side, g)| (0, *side, laid(*g, side % 2))).collect();
        let home = p.walls(&Room { lo: at(self.lo[0], self.lo[1]), hi: at(self.hi[0], self.hi[1]), floor: GROUND, storeys: self.storeys, works: self.works, gaps: &gaps });
        for (n, m) in self.lamps().into_iter().enumerate() {
            // In the dark rooms some are dead.
            lamps(p, home.floor, &[m], self.works == Works::Lit || n % 3 != 2);
        }
        if self.storeys > 1 { tall(p, home) } else { p.roof(home) }
    }

    /// Where its lamps hang: rows of tubes every few steps where it is bright, else one strong pool here and there.
    fn lamps(&self) -> Vec<[f32; 3]> {
        in_rows(self.lo, self.hi, HIGH - 0.1, if self.works == Works::Lit { 4.0 } else { 10.5 })
    }

    /// Its faces to the corridor, frames about its doors and glass in its long windows.
    fn dresses(&self, p: &mut Plan) {
        for side in 0..4usize {
            let (k, other) = (side % 2, 1 - side % 2);
            let (line, out) = if side < 2 { (self.hi[other], 1.0) } else { (self.lo[other], -1.0) };
            let gaps: Vec<[f32; 4]> = self.gaps.iter().filter(|g| g.0 == side).map(|g| runs(g.1)).collect();
            if self.clad.contains(&side) {
                clad(p, k, line + out * 0.1, out, [self.lo[k] - 0.1, self.hi[k] + 0.1], GROUND, &gaps, WING[self.wing]);
            }
            let piece = |p: &mut Plan, along: [f32; 2], across: [f32; 2], y: [f32; 2], c: C| {
                let (mut lo, mut hi) = ([line + across[0]; 2], [line + across[1]; 2]);
                (lo[k], hi[k]) = (along[0], along[1]);
                cube(p, lo, hi, GROUND, y, c);
            };
            for (_, g) in self.gaps.iter().filter(|g| g.0 == side) {
                let [a, b, low, high] = runs(*g);
                match g {
                    Gap::Door(_) => {
                        for along in [[a - 0.12, a], [b, b + 0.12]] {
                            piece(p, along, [-0.15, 0.15], [0.0, high + 0.12], STEEL);
                        }
                        piece(p, [a, b], [-0.15, 0.15], [high, high + 0.12], WING[self.wing]);
                    }
                    Gap::Hole(..) if low > 0.5 => {
                        let (mut lo, mut hi) = ([line - 0.02; 2], [line + 0.02; 2]);
                        (lo[k], hi[k]) = (a, b);
                        pane(p, lo, hi, [GROUND + low, GROUND + high]);
                        let n = ((b - a) / 1.8).round().max(1.0) as usize;
                        for i in 0..=n {
                            let m = a + (b - a) * i as f32 / n as f32;
                            piece(p, [m - 0.05, m + 0.05], [-0.13, 0.13], [low, high], STEEL);
                        }
                        piece(p, [a, b], [-0.16, 0.16], [low - 0.06, low], STEEL);
                    }
                    _ => {}
                }
            }
        }
    }
}

/// Ends a room that is two storeys high. To the engine it is a house of one storey under a beam, or furniture would be stood in the air over it;
/// the walls above are loose.
fn tall(p: &mut Plan, home: super::rooms::House) {
    let (lo, hi) = (home.lo, home.hi);
    p.solid(lo, [hi[0], lo[1] + 0.1], [GROUND + HIGH - 0.05, GROUND + HIGH], Solid::Roof);
    p.houses.push(home);
}

/// The upper walls of such a room.
fn upper(p: &mut Plan, lo: [f32; 2], hi: [f32; 2]) {
    for (a, b) in [(lo, [hi[0], lo[1]]), ([lo[0], hi[1]], hi), (lo, [lo[0], hi[1]]), ([hi[0], lo[1]], hi)] {
        cube(p, [a[0] - 0.1, a[1] - 0.1], [b[0] + 0.1, b[1] + 0.1], GROUND, [HIGH, 2.0 * STOREY - SLAB], PANEL);
    }
}

/// Lamps of a house: real ones, that somebody can shoot out. Each makes a pool of light, and a few steps off it is dusk.
fn lamps(p: &mut Plan, floor: f32, at_: &[[f32; 3]], burns: bool) {
    for m in at_ {
        p.lamps.push(super::foundry::Hangs { at: on(m[0], floor + m[1] - 0.06, m[2]), tube: true, along_x: true, burns });
    }
}

/// The top of the walls of a room from inside, a stripe of the colour of the wing and white over it, and a pale ceiling. Lower nothing is laid on them:
/// there stands the furniture.
fn lines(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], storeys: u32, stripe: C) {
    for side in 0..4usize {
        let (k, other) = (side % 2, 1 - side % 2);
        let (line, out) = if side < 2 { (hi[other] - 0.1, -1.0) } else { (lo[other] + 0.1, 1.0) };
        for (from, to, c) in [(2.45, 2.7, stripe), (2.7, HIGH, WHITE)] {
            let (mut a, mut b) = ([line.min(line + out * PROUD); 2], [line.max(line + out * PROUD); 2]);
            (a[k], b[k]) = (lo[k] + 0.1, hi[k] - 0.1);
            cube(p, a, b, GROUND, [from, to], c);
        }
    }
    let y = GROUND + storeys as f32 * STOREY - SLAB;
    deck(p, [lo[0] + 0.1, lo[1] + 0.1], [hi[0] - 0.1, hi[1] - 0.1], [y - 0.06, y - 0.03], CEILING);
}

/// What stands between the walls of two rooms beside the door from one to the other. `x0`, `x1`: the walls of the two on the axis that is not `k`.
fn jambs(p: &mut Plan, k: usize, m: f32, [x0, x1]: [f32; 2]) {
    let m = amid(m);
    for (a, b, y) in [(m - 0.8, m - HALF_SINGLE, [0.0, HIGH]), (m + HALF_SINGLE, m + 0.8, [0.0, HIGH]), (m - HALF_SINGLE, m + HALF_SINGLE, [2.2, HIGH])] {
        let (mut lo, mut hi) = ([x0 + 0.1; 2], [x1 - 0.1; 2]);
        (lo[k], hi[k]) = (a, b);
        cube(p, lo, hi, GROUND, y, STEEL);
    }
}

pub fn build(seed: u64) -> Plan {
    let mut dice = Rng::new(seed ^ 0x756e_6465_7263);
    let mut p = Plan { size: SIZE, bounds: [at(0.0, 0.0), at(LONG[0], LONG[1])], ..Plan::default() };
    let (whole, end) = (at(0.0, 0.0), at(LONG[0], LONG[1]));

    // The machine level first, it lies lowest. Its ceiling is the floor above: only a beam of its own ends its blocks.
    let (lo, hi) = (at(DEEP[0][0], DEEP[0][1]), at(DEEP[1][0], DEEP[1][1]));
    let mut home = p.walls(&Room { lo, hi, floor: UNDER, storeys: 1, works: Works::Dim, gaps: &[] });
    p.solid(lo, hi, [UNDER - 0.05, UNDER], Solid::Floor);
    for (foot, axis, way) in STAIRS {
        p.flight(at(foot[0], foot[1]), axis, way, HALF_STAIR, UNDER, None);
        // A little light falls down them.
        let mut m = foot;
        m[axis] += way * RUN / 2.0;
        home.openings.push(Opening { storey: 0, at: on(m[0], UNDER + HIGH, m[1]), out: 0.0, window: true, pane: None });
    }
    // Down here hardly anything burns.
    lamps(&mut p, home.floor, &DEEP_LAMPS.map(|(x, z)| [x, HIGH - 0.1, z]), true);
    p.solid(at(50.0, DEEP[0][1]), at(50.3, DEEP[1][1]), [UNDER + HIGH - 0.15, UNDER + HIGH], Solid::Roof);
    p.houses.push(home);

    // The wings.
    let rooms = chambers(&mut dice);
    rooms.iter().for_each(|r| r.builds(&mut p));

    // The hall, two storeys high, with its doors on all four sides.
    let hall_gaps: Vec<(usize, Gap)> = vec![
        door(0, 44.0), door(0, 56.0), glazed(0, 47.5, 52.5), door(2, 42.0), door(2, 57.0), glazed(2, 46.5, 52.5),
        door(1, 45.0), glazed(1, 49.0, 55.0), door(1, 64.0), door(3, 47.0), glazed(3, 40.0, 44.0), door(3, 64.0),
    ];
    let gaps: Vec<(u32, usize, Gap)> = hall_gaps.iter().map(|(side, g)| (0, *side, laid(*g, side % 2))).collect();
    let home = p.walls(&Room { lo: at(HALL[0][0], HALL[0][1]), hi: at(HALL[1][0], HALL[1][1]), floor: GROUND, storeys: 1, works: Works::Dim, gaps: &gaps });
    // Down in the hall it is dusk: a lamp by the column and one under the control room, which itself is bright.
    lamps(&mut p, home.floor, &[[46.0, HIGH - 0.1, 46.0], [55.0, HIGH - 0.1, 55.0], [50.0, HIGH - 0.1, 63.0]], true);
    lamps(&mut p, home.floor, &[[50.0, HIGH - 0.1, 39.0], [40.0, HIGH - 0.1, 55.0]], false);
    tall(&mut p, home);

    // The lid over all of them, without a way out; its floor with the holes of the stairs, dark from below and pale from above; and a low ceiling over the corridors.
    let home = p.walls(&Room { lo: whole, hi: end, floor: GROUND, storeys: 2, works: Works::Hall, gaps: &[] });
    // The lamps of the corridors: far apart, so that light and dusk take turns.
    let burning: Vec<[f32; 3]> = corridor_lamps().filter(|l| l.2).map(|l| [l.0, HIGH - 0.15, l.1]).collect();
    lamps(&mut p, home.floor, &burning, true);
    let dead: Vec<[f32; 3]> = corridor_lamps().filter(|l| !l.2).map(|l| [l.0, HIGH - 0.15, l.1]).collect();
    lamps(&mut p, home.floor, &dead, false);
    // The control room upstairs and the lobby of the lift are bright all over.
    lamps(&mut p, home.floor + STOREY, &in_rows([36.0, CONTROL], HALL[1], 2.55, 4.0), true);
    lamps(&mut p, home.floor, &in_rows([43.0, 73.0], [57.0, 95.6], HIGH - 0.1, 4.0), true);
    p.solid(whole, end, [TOP - SLAB, TOP], Solid::Roof);
    p.houses.push(home);
    let wells: Vec<([f32; 2], [f32; 2])> = STAIRS.iter().map(|(foot, axis, way)| {
        let (mut a, mut b) = ([foot[0] - HALF_STAIR, foot[1] - HALF_STAIR], [foot[0] + HALF_STAIR, foot[1] + HALF_STAIR]);
        (a[*axis], b[*axis]) = (foot[*axis].min(foot[*axis] + way * RUN), foot[*axis].max(foot[*axis] + way * RUN));
        (at(a[0], a[1]), at(b[0], b[1]))
    }).collect();
    let from = p.blocks.len();
    p.slab(whole, end, [GROUND - SLAB, GROUND - 0.06], &wells);
    let half = p.blocks.len();
    p.slab(whole, end, [GROUND - 0.06, GROUND], &wells);
    let built: Vec<([f32; 2], [f32; 2])> = rooms.iter().map(|r| (r.lo, r.hi)).chain([(HALL[0], HALL[1])]).map(|(a, b)| (at(a[0] - 0.1, a[1] - 0.1), at(b[0] + 0.1, b[1] + 0.1))).collect();
    let top = p.blocks.len();
    p.slab(whole, end, [GROUND + HIGH, ABOVE], &built);
    for i in from..p.blocks.len() {
        p.paint.insert(i as u32, if i < half { UNDERSIDE } else if i < top { FLOOR } else { CEILING });
    }

    // From here on all is loose.
    rooms.iter().for_each(|r| r.dresses(&mut p));
    rooms.iter().for_each(|r| lines(&mut p, r.lo, r.hi, r.storeys, WING[r.wing]));
    lines(&mut p, HALL[0], HALL[1], 2, WING[0]);
    upper(&mut p, HALL[0], HALL[1]);
    for r in rooms.iter().filter(|r| r.storeys > 1) {
        upper(&mut p, r.lo, r.hi);
    }
    for (k, m, across) in [(1, 84.0, [22.0, 22.6]), (1, 88.0, [77.4, 78.0]), (1, 47.0, [86.0, 86.6]), (1, 63.0, [86.0, 86.6]), (1, 12.0, [29.4, 30.0]), (1, 14.0, [70.0, 70.6]), (0, 24.0, [46.0, 46.6]), (0, 24.0, [58.0, 58.6])] {
        jambs(&mut p, k, m, across);
    }
    corridors(&mut p, &mut dice, &hall_gaps);
    stairwells(&mut p);
    hall(&mut p, &mut dice);
    laboratories(&mut p, &mut dice);
    servers(&mut p, &mut dice);
    chamber(&mut p, &mut dice);
    living(&mut p, &mut dice, &rooms[rooms.len() - 3..]);
    machine_level(&mut p, &mut dice);
    ways_out(&mut p, &mut dice);
    clutter(&mut p, &mut dice, &rooms, &hall_gaps);
    overhead(&mut p, &mut dice, &rooms);
    fills(&mut p, &mut dice, &rooms);
    tiles(&mut p);
    mats(&mut p);

    // The rooms, for who asks where he is.
    for r in &rooms {
        p.rooms.push((r.what, area(r.lo, r.hi, GROUND)));
    }
    p.rooms.push((Use::Office, area(HALL[0], HALL[1], GROUND)));
    p.rooms.push((Use::Office, area([36.0, CONTROL], HALL[1], ABOVE)));
    p.rooms.push((Use::Pumps, area(DEEP[0], [50.0, 80.0], UNDER)));
    p.rooms.push((Use::Passage, area([50.0, 22.0], DEEP[1], UNDER)));
    p.rooms.push((Use::Hall, area([0.0, 0.0], LONG, GROUND)));
    // Their doors are locked: both to the strongroom.
    p.locks.push((on(86.0, GROUND, amid(63.0)), STRONG_KEY));
    p.locks.push((on(amid(93.0), GROUND, 70.0), STRONG_KEY));

    // Along the walls of the rooms stands what each is for (furniture.rs); what is particular to this station stands here.
    p.furnished = true;
    // Far from the lift, at the ends of the corridors.
    p.starts = STARTS.map(|(x, z)| on(x, GROUND, z)).to_vec();
    p.parts = vec![
        area([0.0, 68.0], [100.0, 96.0], GROUND), area([64.0, 31.0], [100.0, 73.0], GROUND), area([0.0, 0.0], [100.0, 34.0], GROUND),
        area([0.0, 31.0], [36.0, 73.0], GROUND), area(HALL[0], [HALL[1][0], CONTROL], GROUND), area(DEEP[0], DEEP[1], UNDER),
    ];
    let turned = [dice.below(2) == 0, dice.below(2) == 0];
    for k in (0..2).filter(|k| turned[*k]) {
        p.mirrors(k);
    }
    signs().iter().for_each(|s| s.stamps(&mut p, turned));
    p
}

/// Every wing is named where one comes to it, and its rooms are counted.
fn signs() -> Vec<Sign> {
    let sign = |x: f32, z: f32, looks: usize, word: &'static str, wing: usize, cell: f32| Sign { at: [x, z], looks, word, wing, cell, up: if cell > 0.2 { 1.55 } else { 2.45 } };
    vec![
        // A, over the corridor before the laboratories.
        sign(18.0 - 3.6, 72.87, 2, "A1", 0, 0.1), sign(36.4, 72.87, 2, "A2", 0, 0.1), sign(69.6, 72.87, 2, "A3", 0, 0.1), sign(87.6, 72.87, 2, "A4", 0, 0.1),
        sign(43.13, 90.0, 1, "A", 0, 0.26), sign(56.87, 90.0, 3, "A", 0, 0.26), sign(68.0, 95.87, 2, "A", 0, 0.24), sign(43.13, 75.5, 1, "A", 0, 0.24),
        // B.
        sign(68.47, 51.9, 3, "B1", 1, 0.1), sign(68.47, 38.0, 3, "B", 1, 0.26), sign(68.47, 66.5, 3, "B", 1, 0.26), sign(99.87, 32.5, 3, "B", 1, 0.22),
        sign(83.0, 33.87, 2, "B1", 1, 0.1), sign(96.4, 33.87, 2, "B2", 1, 0.1), sign(96.4, 70.13, 0, "B3", 1, 0.1),
        // C.
        sign(50.0, 31.13, 0, "C1", 2, 0.1), sign(25.0, 31.13, 0, "C", 2, 0.26), sign(75.0, 31.13, 0, "C", 2, 0.26), sign(17.0, 31.13, 0, "C2", 2, 0.1), sign(83.0, 31.13, 0, "C3", 2, 0.1),
        sign(39.0, 31.13, 0, "C", 2, 0.24), sign(61.5, 31.13, 0, "C", 2, 0.24), sign(0.13, 24.0, 1, "C", 2, 0.26),
        // D.
        sign(31.53, 37.0, 1, "D", 3, 0.22), sign(31.53, 55.6, 1, "D2", 3, 0.1), sign(31.53, 67.0, 1, "D", 3, 0.22), sign(31.53, 42.0, 1, "D1", 3, 0.1), sign(31.53, 61.0, 1, "D3", 3, 0.1),
        sign(0.13, 71.5, 1, "D", 3, 0.22), sign(0.13, 32.5, 1, "D", 3, 0.22),
    ]
}

/// The corridors: the faces of the hall and of the outer wall, lines on the floor that lead to the wings, lamps, and here and there something to get behind.
fn corridors(p: &mut Plan, dice: &mut Rng, hall: &[(usize, Gap)]) {
    for side in 0..4usize {
        let (k, other) = (side % 2, 1 - side % 2);
        let (line, out) = if side < 2 { (HALL[1][other], 1.0) } else { (HALL[0][other], -1.0) };
        let gaps: Vec<[f32; 4]> = hall.iter().filter(|g| g.0 == side).map(|g| runs(g.1)).collect();
        // The side of the hall that a wing faces has its colour.
        clad(p, k, line + out * 0.1, out, [HALL[0][k] - 0.1, HALL[1][k] + 0.1], GROUND, &gaps, WING[[0, 1, 2, 3][side]]);
        for (_, g) in hall.iter().filter(|g| g.0 == side) {
            let [a, b, low, high] = runs(*g);
            let (mut lo, mut hi) = ([line - 0.02; 2], [line + 0.02; 2]);
            (lo[k], hi[k]) = (a, b);
            if low > 0.5 {
                pane(p, lo, hi, [GROUND + low, GROUND + high]);
            } else {
                for along in [[a - 0.12, a], [b, b + 0.12]] {
                    (lo[k], hi[k], lo[other], hi[other]) = (along[0], along[1], line - 0.15, line + 0.15);
                    cube(p, lo, hi, GROUND, [0.0, 2.32], STEEL);
                }
                (lo[k], hi[k]) = (a, b);
                cube(p, lo, hi, GROUND, [2.2, 2.32], WING[side]);
            }
        }
    }
    // The outer wall where a corridor runs along it or ends at it.
    for (k, off, out, run, wing) in [
        (1, 0.1, 1.0, [0.1, 34.0], 2), (1, 0.1, 1.0, [70.0, 73.0], 3), (1, 99.9, -1.0, [31.0, 34.0], 1), (1, 99.9, -1.0, [70.0, 73.0], 1),
        (0, 0.1, 1.0, [0.1, 10.0], 2), (0, 95.9, -1.0, [43.0, 57.0], 0),
    ] {
        clad(p, k, off, out, run, GROUND, &[], WING[wing]);
    }
    // Lines on the floor: a pair of colours round the ring, along each side that of the wing it passes.
    for (lo, hi, wing) in [
        ([32.6, 72.0], [67.4, 72.15], 0), ([67.6, 34.5], [67.75, 70.0], 1), ([32.6, 31.9], [67.4, 32.05], 2), ([32.25, 34.5], [32.4, 70.0], 3),
        ([1.0, 71.45], [31.0, 71.6], 3), ([69.0, 71.45], [99.0, 71.6], 1), ([1.0, 32.45], [31.0, 32.6], 2), ([69.0, 32.45], [99.0, 32.6], 2),
    ] {
        deck(p, lo, hi, [GROUND, GROUND + 0.012], WING[wing]);
    }
    // Trolleys with their loads against a wall, each side of the ring its own.
    for (m, along) in [([32.2, 51.0], 1), ([35.2, 58.0], 1), ([67.7, 51.5], 1), ([64.8, 58.5], 1), ([39.0, 69.0], 0), ([60.5, 71.9], 0), ([39.5, 31.9], 0), ([66.0, 31.9], 0), ([6.5, 24.0], 1), ([8.0, 70.7], 0), ([91.0, 70.7], 0)] {
        let m = [m[0] + if along == 0 { dice.range_f32(-1.0, 1.0) } else { 0.0 }, m[1] + if along == 1 { dice.range_f32(-1.0, 1.0) } else { 0.0 }];
        thing(p, Station::Trolley { seed: dice.below(1 << 20) }, m, GROUND, along);
    }
    for (x, z) in [(32.6, 36.8), (67.4, 68.6), (32.6, 68.8), (67.4, 35.2)] {
        lump(p, [x, z], [0.9, 0.9], GROUND, [0.0, 0.55], WHITE);
        lump(p, [x, z], [0.7, 0.7], GROUND, [0.55, 0.9], LEAF);
        lump(p, [x, z], [0.4, 0.4], GROUND, [0.9, 1.35], LEAF.map(|v| v * 1.15));
    }
    // A glass screen stands half across the ring on two sides, and one has to look round it.
    for (x, z0, z1) in [(50.0, 31.1, 33.2), (50.0, 70.8, 72.9)] {
        pane(p, [x - 0.02, z0], [x + 0.02, z1], [GROUND + 0.5, GROUND + 2.3]);
        cube(p, [x - 0.06, z0], [x + 0.06, z1], GROUND, [0.0, 0.5], PANEL);
        cube(p, [x - 0.06, z0], [x + 0.06, z1], GROUND, [2.3, 2.42], STEEL);
    }
    for (x, z) in [(20.0, 32.4), (45.0, 71.0), (67.0, 42.0), (33.0, 63.0), (82.0, 71.4)] {
        p.floors.push((on(x + dice.range_f32(-1.0, 1.0), GROUND, z), Use::Passage));
    }
    // Lockers of those who pass, and a cabinet of first aid.
    p.chest(Chest::Locker, at(17.0, 70.13), 0, GROUND, Use::Lockers);
    p.chest(Chest::Cabinet, at(8.0, 33.87), 2, GROUND, Use::FirstAid);
    p.chest(Chest::Cabinet, at(76.0, 70.13), 0, GROUND, Use::FirstAid);
    p.chest(Chest::Locker, at(HALL[1][0] + 0.13, 40.0), 1, GROUND, Use::Lockers);
}

/// Rails about the holes of the stairs, and on the floor the warning before their heads.
fn stairwells(p: &mut Plan) {
    for (foot, axis, way) in STAIRS {
        let across = 1 - axis;
        let head = foot[axis] + way * RUN;
        let place = |a: f32, c: f32| { let mut m = [0.0; 2]; (m[axis], m[across]) = (a, foot[across] + c); m };
        for c in [-HALF_STAIR - 0.06, HALF_STAIR + 0.06] {
            rail(p, place(foot[axis], c), place(head, c), GROUND);
        }
        rail(p, place(foot[axis] - way * 0.06, -HALF_STAIR - 0.06), place(foot[axis] - way * 0.06, HALF_STAIR + 0.06), GROUND);
        steelwork(p, foot, axis, way, HALF_STAIR, UNDER);
        let (mut a, mut b) = ([0.0; 2], [0.0; 2]);
        (a[axis], b[axis]) = ((head + way * 0.05).min(head + way * 0.35), (head + way * 0.05).max(head + way * 0.35));
        (a[across], b[across]) = (foot[across] - HALF_STAIR, foot[across] + HALF_STAIR);
        warns(p, a, b, [GROUND, GROUND + 0.012]);
    }
}

/// The hall: the column in its middle, desks and screens in the control room behind its glass, the gallery opposite and the catwalk between them.
fn hall(p: &mut Plan, dice: &mut Rng) {
    let [lo, hi] = HALL;
    // The mezzanine of the control room, a gallery opposite and a walk along the east that joins them.
    deck(p, [lo[0] + 0.1, CONTROL], [hi[0] - 0.1, hi[1] - 0.1], [ABOVE - 0.1, ABOVE], PANEL);
    deck(p, [lo[0] + 0.1, lo[1] + 0.1], [hi[0] - 0.1, 40.0], [ABOVE - 0.08, ABOVE], STEEL);
    deck(p, [61.0, 40.0], [hi[0] - 0.1, CONTROL], [ABOVE - 0.08, ABOVE], STEEL);
    rail(p, [lo[0] + 0.1, 40.0], [45.0, 40.0], ABOVE);
    rail(p, [47.0, 40.0], [61.0, 40.0], ABOVE);
    rail(p, [61.0, 40.0], [61.0, CONTROL], ABOVE);
    // A stair up to each.
    p.flight(at(38.5, CONTROL - RUN), 1, 1.0, 0.8, GROUND, Some(STEEL));
    p.flight(at(46.0, 40.0 + RUN), 1, -1.0, 0.9, GROUND, Some(STEEL));
    steelwork(p, [38.5, CONTROL - RUN], 1, 1.0, 0.8, GROUND);
    steelwork(p, [46.0, 40.0 + RUN], 1, -1.0, 0.9, GROUND);
    for (x, z) in [(43.0, CONTROL), (50.0, CONTROL), (57.0, CONTROL), (42.0, 40.0), (52.0, 40.0), (61.0, 46.0), (61.0, 53.0)] {
        cube(p, [x - 0.15, z - 0.15], [x + 0.15, z + 0.15], GROUND, [0.0, STOREY - 0.1], STEEL);
    }
    // The wall of glass, with a way in at either end: at the head of the stair and from the walk.
    for (a, b) in [(lo[0] + 0.1, 37.6), (39.4, 61.2)] {
        cube(p, [a, CONTROL - 0.06], [b, CONTROL + 0.06], ABOVE, [0.0, 0.85], WHITE);
        cube(p, [a, CONTROL - 0.07], [b, CONTROL + 0.07], ABOVE, [2.5, 2.75], DARK);
        pane(p, [a, CONTROL - 0.02], [b, CONTROL + 0.02], [ABOVE + 0.85, ABOVE + 2.5]);
        let n = ((b - a) / 2.8).round().max(1.0) as usize;
        for i in 0..=n {
            let x = a + (b - a) * i as f32 / n as f32;
            cube(p, [x - 0.06, CONTROL - 0.08], [x + 0.06, CONTROL + 0.08], ABOVE, [0.0, 2.75], STEEL);
        }
    }
    // Desks that look through it, a wall of screens behind them, and under it all a counter where one is received.
    for x in [42.0, 47.5, 53.0, 58.0] {
        cube(p, [x - 0.9, CONTROL + 1.4], [x + 0.9, CONTROL + 2.2], ABOVE, [0.0, 0.78], TABLE);
        chair(p, [x + dice.range_f32(-0.3, 0.3), CONTROL + 3.0], ABOVE, 0, dice.below(5) == 0);
        desk_things(p, dice, [x, CONTROL + 1.8], ABOVE);
    }
    cube(p, [43.0, hi[1] - 0.2], [57.0, hi[1] - 0.13], ABOVE, [0.9, 2.6], DARK);
    for i in 0..6 {
        let x = 43.4 + i as f32 * 2.25;
        cube(p, [x, hi[1] - 0.23], [x + 1.9, hi[1] - 0.2], ABOVE, [1.15, 2.35], if i % 2 == 0 { BLUE_LIGHT.map(|v| v * 0.75) } else { GREEN_LIGHT.map(|v| v * 0.6) });
    }
    p.chest(Chest::Cabinet, at(39.0, hi[1] - 0.13), 2, ABOVE, Use::Office);
    p.chest(Chest::Cabinet, at(61.0, hi[1] - 0.13), 2, ABOVE, Use::Office);
    p.chest(Chest::Locker, at(lo[0] + 0.13, 63.5), 1, ABOVE, Use::Office);
    p.chest(Chest::Crate, at(49.0, lo[1] + 0.13), 0, ABOVE, Use::Hall);
    p.floors.push((on(55.0, ABOVE, 64.0 + dice.range_f32(-1.0, 1.0)), Use::Office));
    p.floors.push((on(57.0, ABOVE, 38.0), Use::Hall));
    // The column: a plinth, blue glass in steel rings up to the ceiling. One sees it from every door.
    let m = [50.0, 50.0];
    round(p, m, 3.0, GROUND, [0.0, 0.45], WHITE);
    round(p, m, 2.3, GROUND, [0.45, 1.0], STEEL);
    round(p, m, 1.35, GROUND, [1.0, 5.6], CORE);
    for y in [2.2, 3.7] {
        round(p, m, 1.65, GROUND, [y, y + 0.22], STEEL);
    }
    round(p, m, 2.0, GROUND, [5.6, STOREY * 2.0 - SLAB], STEEL);
    for (x, z) in [(46.6, 46.6), (53.4, 46.6), (46.6, 53.4), (53.4, 53.4)] {
        lump(p, [x, z], [0.25, 0.25], GROUND, [0.0, 6.0], DARK);
    }
    // Low walls, planters and a counter about it: cover at every few steps.
    for (a, b) in [([41.0, 46.0], [43.6, 46.8]), ([56.4, 53.2], [59.0, 54.0]), ([44.0, 55.6], [48.0, 56.4]), ([52.0, 43.4], [56.0, 44.2])] {
        let shift = dice.range_f32(-0.7, 0.7);
        cube(p, [a[0] + shift, a[1]], [b[0] + shift, b[1]], GROUND, [0.0, 0.8], WHITE);
        cube(p, [a[0] + shift + 0.1, a[1] + 0.1], [b[0] + shift - 0.1, b[1] - 0.1], GROUND, [0.8, 1.25], LEAF);
    }
    // The counter under the control room.
    cube(p, [46.0, 61.4], [54.0, 62.2], GROUND, [0.0, 1.05], PANEL);
    cube(p, [45.9, 61.3], [54.1, 62.3], GROUND, [1.05, 1.13], DARK);
    cube(p, [46.0, 61.36], [54.0, 61.4], GROUND, [0.45, 0.6], WING[0]);
    for (x, z) in [(58.5, 44.5), (42.0, 52.0)] {
        cartons(p, dice, [x, z], GROUND);
    }
    p.chest(Chest::Cabinet, at(50.0, hi[1] - 0.13), 2, GROUND, Use::Office);
    p.chest(Chest::Crate, at(lo[0] + 0.13, 52.0), 1, GROUND, Use::Hall);
    p.chest(Chest::Crate, at(hi[0] - 0.13, 60.0), 3, GROUND, Use::Stores);
    for (x, z) in [(50.0, 63.5), (44.0, 38.5), (57.0, 48.0)] {
        p.floors.push((on(x + dice.range_f32(-0.8, 0.8), GROUND, z), Use::Hall));
    }
}

/// A long bench of a laboratory along z.
fn bench(p: &mut Plan, dice: &mut Rng, lo: [f32; 2], hi: [f32; 2]) {
    thing(p, Station::Island { long: hi[1] - lo[1], seed: dice.below(1 << 20) }, [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0], GROUND, 1);
}

/// A hood against a wall: a cupboard below, sides, a dark hollow behind glass, and a duct up to the ceiling. `side`: the way it looks.
fn hood(p: &mut Plan, m: [f32; 2], side: usize) {
    let (k, way) = (1 - side % 2, if side < 2 { 1.0 } else { -1.0 });
    let boxed = |p: &mut Plan, along: [f32; 2], deep: [f32; 2], y: [f32; 2], c: C| {
        let (mut lo, mut hi) = ([0.0; 2], [0.0; 2]);
        (lo[1 - k], hi[1 - k]) = (m[1 - k] + along[0], m[1 - k] + along[1]);
        (lo[k], hi[k]) = ((m[k] + way * deep[0]).min(m[k] + way * deep[1]), (m[k] + way * deep[0]).max(m[k] + way * deep[1]));
        cube(p, lo, hi, GROUND, y, c);
    };
    boxed(p, [-0.8, 0.8], [0.0, 0.8], [0.0, 0.9], PANEL);
    boxed(p, [-0.8, 0.8], [0.0, 0.1], [0.9, 2.1], DARK);
    for x in [[-0.8, -0.68], [0.68, 0.8]] {
        boxed(p, x, [0.1, 0.8], [0.9, 2.1], WHITE);
    }
    boxed(p, [-0.8, 0.8], [0.0, 0.85], [2.1, 2.45], WHITE);
    boxed(p, [-0.68, 0.68], [0.74, 0.78], [1.45, 2.1], CORE.map(|v| v * 1.1));
    boxed(p, [-0.25, 0.25], [0.15, 0.55], [2.45, HIGH], STEEL);
}

/// Wing A: benches in long rows, hoods along the walls, a screen of glass across each laboratory.
fn laboratories(p: &mut Plan, dice: &mut Rng) {
    for (n, (x0, x1)) in [(0.4, 22.0), (22.6, 43.0), (57.0, 77.4), (78.0, 99.6)].into_iter().enumerate() {
        // Hoods on the far wall.
        for i in 0..3 {
            let x = x0 + 3.5 + i as f32 * (x1 - x0 - 7.0) / 2.0;
            hood(p, [x + dice.range_f32(-0.6, 0.6), 95.47], 2);
        }
        if n == 3 {
            // The last is where results are written down: desks in pairs.
            for (x, z) in [(83.0, 79.0), (91.0, 79.0), (83.0, 85.0), (95.0, 84.0), (91.0, 91.0)] {
                let m = [x + dice.range_f32(-0.8, 0.8), z + dice.range_f32(-0.6, 0.6)];
                cube(p, [m[0] - 0.9, m[1] - 0.4], [m[0] + 0.9, m[1] + 0.4], GROUND, [0.0, 0.78], TABLE);
                cube(p, [m[0] - 1.1, m[1] + 0.5], [m[0] + 1.1, m[1] + 0.6], GROUND, [0.0, 1.5], PANEL);
                chair(p, [m[0] + dice.range_f32(-0.5, 0.5), m[1] - 0.95], GROUND, 2, dice.below(3) == 0);
                desk_things(p, dice, m, GROUND);
            }
        } else {
            let mid = (x0 + x1) / 2.0;
            // The laboratory with the stair leaves the south end to it.
            let from = if n == 2 { 81.5 } else { 77.0 };
            for (i, x) in [mid - 5.2, mid, mid + 5.2].into_iter().enumerate() {
                let shift = dice.range_f32(-0.5, 0.5);
                let z0 = from + if i == 1 { 1.5 } else { 0.0 } + shift;
                bench(p, dice, [x - 0.65, z0], [x + 0.65, (z0 + 6.0).min(87.0)]);
                if i != 1 {
                    bench(p, dice, [x - 0.65, 89.2 + shift], [x + 0.65, 92.6 + shift]);
                }
            }
        }
        // A screen of glass across half of it.
        if n != 3 {
            let (a, b) = if n % 2 == 0 { (x0 + 0.1, x0 + 7.5) } else { (x1 - 7.5, x1 - 0.1) };
            cube(p, [a, 87.94], [b, 88.06], GROUND, [0.0, 0.5], PANEL);
            pane(p, [a, 87.98], [b, 88.02], [GROUND + 0.5, GROUND + 2.2]);
            cube(p, [a, 87.94], [b, 88.06], GROUND, [2.2, 2.3], WING[0]);
        }
        // Things to search along the side walls.
        let (west, east) = (x0 + 0.13, x1 - 0.13);
        let what = [Use::Workshop, Use::FirstAid, Use::Workshop, Use::Office][n];
        p.chest(what.furniture(), at(west, 76.5 + dice.range_f32(-0.5, 0.5)), 1, GROUND, what);
        p.chest(what.furniture(), at(east, 92.0 + dice.range_f32(-0.5, 0.5)), 3, GROUND, what);
        p.chest(Chest::Cabinet, at(west, 91.5), 1, GROUND, what);
        p.floors.push((on((x0 + x1) / 2.0 + 2.6, GROUND, 82.0 + dice.range_f32(-2.0, 2.0)), what));
    }
}

/// Wing B: racks in rows with their little lights; the cold store with frosted shelves; the strongroom.
fn servers(p: &mut Plan, dice: &mut Rng) {
    for (row, z) in [42.5, 46.8, 51.0, 55.2, 59.4, 63.8].into_iter().enumerate() {
        // A way through the rows, never at the same place twice.
        let split = 75.0 + dice.range_f32(0.0, 4.5) + if row % 2 == 0 { 0.0 } else { 1.5 };
        for (a, b) in [(71.2, split - 0.9), (split + 0.9, 83.4)] {
            if b - a < 1.0 {
                continue;
            }
            let n = ((b - a) / 1.2).round().max(1.0) as usize;
            let wide = (b - a) / n as f32;
            // One door of a run stands open.
            let open = dice.below(n as u32) as usize;
            for i in 0..n {
                let what = Station::Rack { wide: wide - 0.05, seed: dice.below(1 << 20), open: i == open };
                thing(p, what, [a + wide * (i as f32 + 0.5), z], GROUND, if row % 2 == 0 { 0 } else { 2 });
            }
        }
        // A tray of cables over the aisle.
        cube(p, [69.0, z + 1.9], [85.8, z + 2.2], GROUND, [2.62, 2.72], DARK);
    }
    for (x, z) in [(73.0, 66.8), (77.0, 49.0), (82.0, 57.3), (71.0, 53.0)] {
        p.floors.push((on(x, GROUND, z + dice.range_f32(-0.3, 0.3)), Use::Office));
    }
    p.chest(Chest::Cabinet, at(85.87, 55.0), 3, GROUND, Use::Office);
    p.chest(Chest::Cabinet, at(85.87, 39.0), 3, GROUND, Use::Office);
    p.chest(Chest::Tools, at(68.73, 68.0), 1, GROUND, Use::Workshop);
    p.chest(Chest::Tools, at(83.0, 69.87), 2, GROUND, Use::Workshop);
    p.chest(Chest::Locker, at(71.0, 34.13), 0, GROUND, Use::Lockers);
    p.chest(Chest::Locker, at(76.5, 69.87), 2, GROUND, Use::Lockers);
    // The cold store: shelves with frosted boxes, and the plant that keeps it cold on the wall.
    for z in [39.5, 44.0] {
        for (a, b) in [(89.0, 92.0), (94.2, 97.4)] {
            let shift = dice.range_f32(-0.4, 0.4);
            for y in [0.15, 1.0, 1.85] {
                cube(p, [a + shift, z - 0.4], [b + shift, z + 0.4], GROUND, [y, y + 0.07], STEEL);
                let mut x = a + shift + 0.1;
                while x < b + shift - 0.6 {
                    let w = dice.range_f32(0.4, 0.8);
                    let c = [[186.0, 214.0, 228.0], [216.0, 226.0, 232.0], [150.0, 184.0, 206.0]][dice.below(3) as usize];
                    cube(p, [x, z - 0.32], [(x + w).min(b + shift - 0.1), z + 0.32], GROUND, [y + 0.07, y + 0.07 + dice.range_f32(0.25, 0.65)], c);
                    x += w + 0.12;
                }
            }
            for x in [a + shift, b + shift - 0.08] {
                cube(p, [x, z - 0.4], [x + 0.08, z + 0.4], GROUND, [0.0, 2.2], STEEL);
            }
        }
    }
    cube(p, [91.0, 50.6], [96.0, 51.87], GROUND, [2.0, 2.9], PANEL);
    for x in [91.6, 93.5, 95.4] {
        lump(p, [x, 50.55], [1.1, 0.1], GROUND, [2.15, 2.75], DARK);
    }
    p.chest(Chest::Crate, at(99.47, 38.0), 3, GROUND, Use::Stores);
    p.chest(Chest::Crate, at(99.47, 48.5), 3, GROUND, Use::Stores);
    p.chest(Chest::Crate, at(90.0, 51.87), 2, GROUND, Use::Stores);
    p.floors.push((on(93.0, GROUND, 47.0), Use::Stores));
    // The strongroom: a cage of steel bars about a plinth, and the best along its walls.
    for (x, z) in [(99.47, 56.0), (99.47, 60.0), (99.47, 64.0), (99.47, 67.5)] {
        p.chest(Chest::Cabinet, at(x, z), 3, GROUND, Use::Strongroom);
    }
    p.chest(Chest::Crate, at(90.0, 52.73), 0, GROUND, Use::Strongroom);
    p.chest(Chest::Crate, at(89.0, 69.87), 2, GROUND, Use::Strongroom);
    // Cases of glass in the middle, and safes along the wall by the door.
    for (z, quarter) in [(60.4, 2), (61.6, 0)] {
        thing(p, Station::Case { seed: dice.below(1 << 20) }, [93.0, z], GROUND, quarter);
    }
    for z in [55.0, 56.2, 57.4] {
        thing(p, Station::Safe, [87.15, z], GROUND, 3);
    }
    for (x, z) in [(91.6, 59.6), (94.4, 59.6), (91.6, 62.4), (94.4, 62.4)] {
        lump(p, [x, z], [0.1, 0.1], GROUND, [0.0, 2.6], STEEL);
    }
    p.floors.push((on(93.0, GROUND, 64.5), Use::Strongroom));
}

/// Wing C: the machine that is tried, as high as the chamber, with a balcony over it; pumps to one side and the workshop to the other.
fn chamber(p: &mut Plan, dice: &mut Rng) {
    let m = [50.0, 13.5];
    round(p, m, 5.2, GROUND, [0.0, 0.5], DARK);
    round(p, m, 4.4, GROUND, [0.5, 1.3], WHITE);
    round(p, m, 3.6, GROUND, [1.3, 3.2], TANK[0]);
    round(p, m, 4.2, GROUND, [1.75, 2.05], WING[2]);
    round(p, m, 4.2, GROUND, [2.55, 2.85], WING[2]);
    round(p, m, 2.4, GROUND, [3.2, 4.1], CORE);
    round(p, m, 3.2, GROUND, [4.1, 4.7], WHITE);
    round(p, m, 1.2, GROUND, [4.7, STOREY * 2.0 - SLAB], STEEL);
    // Pipes that come to it from the walls, and its legs.
    for (a, b) in [([30.1, 13.2], [45.0, 13.8]), ([55.0, 13.2], [69.9, 13.8])] {
        cube(p, a, b, GROUND, [3.4, 3.9], PIPE[1]);
        cube(p, [(a[0] + b[0]) / 2.0 - 0.15, a[1]], [(a[0] + b[0]) / 2.0 + 0.15, b[1]], GROUND, [0.0, 3.4], STEEL);
    }
    for (x, z) in [(45.6, 9.1), (54.4, 9.1), (45.6, 17.9), (54.4, 17.9)] {
        lump(p, [x, z], [0.5, 0.5], GROUND, [0.0, 4.4], WING[2]);
        lump(p, [x, z], [0.7, 0.7], GROUND, [4.4, 4.9], DARK);
    }
    // The line that nobody should cross while it runs.
    for (a, b) in [([43.4, 6.9], [56.6, 7.25]), ([43.4, 19.75], [56.6, 20.1]), ([43.4, 7.25], [43.75, 19.75]), ([56.25, 7.25], [56.6, 19.75])] {
        warns(p, a, b, [GROUND, GROUND + 0.012]);
    }
    // The balcony along the far wall with a stair at either end.
    deck(p, [30.1, 0.5], [69.9, 3.5], [ABOVE - 0.08, ABOVE], STEEL);
    // The lowest step begins just before a place of the net of ways, or nobody who is led would find it low enough to get on.
    p.flight(at(33.0, 3.5 + RUN), 1, -1.0, 0.9, GROUND, Some(STEEL));
    p.flight(at(67.0, 3.5 + RUN), 1, -1.0, 0.9, GROUND, Some(STEEL));
    rail(p, [34.0, 3.5], [66.0, 3.5], ABOVE);
    rail(p, [30.2, 3.5], [32.0, 3.5], ABOVE);
    rail(p, [68.0, 3.5], [69.8, 3.5], ABOVE);
    for x in [33.0, 67.0] {
        steelwork(p, [x, 3.5 + RUN], 1, -1.0, 0.9, GROUND);
    }
    for x in [39.0, 45.0, 55.0, 61.0] {
        lump(p, [x, 3.4], [0.25, 0.25], GROUND, [0.0, STOREY - 0.08], STEEL);
        warns(p, [x - 0.5, 4.4], [x + 0.5, 4.9], [GROUND, GROUND + 1.1]);
    }
    p.chest(Chest::Tools, at(50.0, 0.53), 0, ABOVE, Use::Workshop);
    p.floors.push((on(42.0 + dice.range_f32(-2.0, 2.0), ABOVE, 2.0), Use::Workshop));
    // Where it is watched from: a booth of glass with desks, open to the side.
    cube(p, [58.0, 20.9], [66.0, 21.06], GROUND, [0.0, 0.9], PANEL);
    pane(p, [58.0, 20.96], [66.0, 21.0], [GROUND + 0.9, GROUND + 2.4]);
    cube(p, [58.0, 20.9], [66.0, 21.06], GROUND, [2.4, 2.55], WING[2]);
    for x in [58.0, 62.0, 66.0] {
        lump(p, [x, 20.98], [0.14, 0.18], GROUND, [0.0, 2.55], STEEL);
    }
    for x in [60.0, 64.0] {
        cube(p, [x - 0.9, 21.9], [x + 0.9, 22.7], GROUND, [0.0, 0.78], TABLE);
    }
    // Drums, cases and a gantry of steel about the floor.
    for (x, z) in [(38.0, 10.0), (38.6, 17.5), (62.5, 9.0), (61.5, 16.5), (41.0, 24.0), (50.0, 25.0), (66.5, 26.0)] {
        let (x, z) = (x + dice.range_f32(-0.8, 0.8), z + dice.range_f32(-0.8, 0.8));
        if dice.below(2) == 0 {
            for dx in [-0.35, 0.3] {
                barrel(p, dice, [x + dx, z], GROUND);
            }
        } else {
            cartons(p, dice, [x, z], GROUND);
        }
    }
    p.chest(Chest::Crate, at(30.13, 6.5), 1, GROUND, Use::Stores);
    p.chest(Chest::Crate, at(69.87, 6.5), 3, GROUND, Use::Stores);
    p.chest(Chest::Tools, at(30.13, 22.0), 1, GROUND, Use::Workshop);
    p.chest(Chest::Tools, at(69.87, 18.0), 3, GROUND, Use::Workshop);
    for (x, z) in [(36.0, 13.0), (64.0, 12.0), (50.0, 28.0)] {
        p.floors.push((on(x, GROUND, z + dice.range_f32(-1.0, 1.0)), Use::Hall));
    }
    // Pumps: two rows of them on their feet.
    for x in [15.5, 23.5] {
        for z in [6.0, 16.0, 24.0] {
            pump(p, [x + dice.range_f32(-0.5, 0.5), z + dice.range_f32(-0.8, 0.8)], GROUND, dice.below(3) as usize);
        }
        cube(p, [x - 0.14, 0.5], [x + 0.14, 30.9], GROUND, [2.5, 2.78], PIPE[dice.below(4) as usize]);
    }
    p.chest(Chest::Tools, at(10.13, 14.0), 1, GROUND, Use::Pumps);
    p.chest(Chest::Tools, at(29.27, 20.0), 3, GROUND, Use::Pumps);
    p.chest(Chest::Tools, at(20.0, 0.53), 0, GROUND, Use::Pumps);
    p.floors.push((on(19.5, GROUND, 11.0), Use::Pumps));
    // The workshop: benches in the middle, racks along a wall, a lift of chains.
    for (x, z) in [(78.0, 8.0), (88.0, 8.0), (78.0, 18.0), (91.0, 18.0)] {
        let m = [x + dice.range_f32(-1.0, 1.0), z + dice.range_f32(-1.0, 1.0)];
        cube(p, [m[0] - 1.6, m[1] - 0.6], [m[0] + 1.6, m[1] + 0.6], GROUND, [0.78, 0.9], [128.0, 98.0, 66.0]);
        for dx in [-1.4, 1.4] {
            lump(p, [m[0] + dx, m[1]], [0.14, 1.0], GROUND, [0.0, 0.78], DARK);
        }
        lump(p, [m[0] + dice.range_f32(-0.8, 0.8), m[1]], [0.7, 0.5], GROUND, [0.9, 1.25], TANK[dice.below(3) as usize]);
    }
    for (a, b) in [(73.0, 80.0), (84.0, 90.0), (93.0, 97.0)] {
        for y in [0.1, 0.9, 1.7] {
            cube(p, [a, 0.5], [b, 1.3], GROUND, [y, y + 0.08], DARK);
            for i in 0..((b - a) / 1.4) as usize {
                let x = a + 0.2 + i as f32 * 1.4;
                cube(p, [x, 0.6], [x + dice.range_f32(0.6, 1.1), 1.2], GROUND, [y + 0.08, y + dice.range_f32(0.35, 0.7)], BOXES[dice.below(3) as usize]);
            }
        }
    }
    p.chest(Chest::Tools, at(99.47, 8.0), 3, GROUND, Use::Workshop);
    p.chest(Chest::Tools, at(99.47, 22.0), 3, GROUND, Use::Workshop);
    p.chest(Chest::Crate, at(86.0, 30.87), 2, GROUND, Use::Stores);
    p.floors.push((on(83.0, GROUND, 13.0 + dice.range_f32(-1.0, 1.0)), Use::Workshop));
}

/// A pump: a bed, a motor, a round body and a pipe up from it.
fn pump(p: &mut Plan, m: [f32; 2], floor: f32, n: usize) {
    lump(p, m, [2.4, 1.3], floor, [0.0, 0.25], DARK);
    lump(p, [m[0] - 0.55, m[1]], [1.0, 0.85], floor, [0.25, 1.05], TANK[(n + 1) % 3]);
    lump(p, [m[0] - 0.55, m[1]], [0.8, 0.6], floor, [1.05, 1.25], STEEL);
    round(p, [m[0] + 0.55, m[1]], 0.55, floor, [0.25, 1.35], TANK[n % 3]);
    lump(p, [m[0] + 0.55, m[1]], [0.28, 0.28], floor, [1.35, 2.6], PIPE[n % 4]);
}

/// Wing D: canteen, offices and quarters, whichever room is which.
fn living(p: &mut Plan, dice: &mut Rng, rooms: &[Chamber]) {
    for (n, r) in rooms.iter().enumerate() {
        let (z0, z1) = (r.lo[1], r.hi[1]);
        let mid = (z0 + z1) / 2.0;
        // The middle room has the stair along its middle: things stand to its sides.
        let stair = n == 1;
        match r.what {
            Use::Canteen => {
                for x in [5.5, 11.5, 17.0, 28.0] {
                    for z in [z0 + 3.0, z1 - 3.0] {
                        if stair && (7.0..16.0).contains(&x) {
                            continue;
                        }
                        let x = x + dice.range_f32(-0.5, 0.5);
                        lump(p, [x, z], [2.0, 1.0], GROUND, [0.72, 0.8], WHITE);
                        lump(p, [x, z], [0.16, 0.7], GROUND, [0.0, 0.72], STEEL);
                        for side in [-0.85, 0.85] {
                            lump(p, [x, z + side], [1.8, 0.35], GROUND, [0.38, 0.46], WING[3]);
                            lump(p, [x, z + side], [0.12, 0.25], GROUND, [0.0, 0.38], STEEL);
                        }
                    }
                }
                // The counter where food is handed out.
                cube(p, [0.5, mid - 3.0], [2.0, mid + 3.0], GROUND, [0.0, 1.0], PANEL);
                cube(p, [0.5, mid - 3.05], [2.1, mid + 3.05], GROUND, [1.0, 1.07], DARK);
                cube(p, [0.5, mid - 3.0], [0.7, mid + 3.0], GROUND, [1.8, 2.4], WING[3]);
                // Out of the corners beside the counter, where what stands about would wall them in.
                p.chest(Chest::Cabinet, at(8.5, z0 + 0.13), 0, GROUND, r.what);
                p.chest(Chest::Cabinet, at(8.5, z1 - 0.13), 2, GROUND, r.what);
            }
            Use::Office => {
                for x in [4.5, 10.5, 18.0, 28.0] {
                    for z in [z0 + 2.8, z1 - 2.8] {
                        if stair && (7.0..16.0).contains(&x) {
                            continue;
                        }
                        let x = x + dice.range_f32(-0.5, 0.5);
                        cube(p, [x - 0.9, z - 0.4], [x + 0.9, z + 0.4], GROUND, [0.0, 0.78], TABLE);
                        cube(p, [x - 1.2, z + 0.55], [x + 1.2, z + 0.65], GROUND, [0.0, 1.45], WING[3].map(|v| v * 0.8 + 40.0));
                        chair(p, [x + dice.range_f32(-0.4, 0.4), z - 0.95], GROUND, 2, dice.below(4) == 0);
                        desk_things(p, dice, [x, z], GROUND);
                    }
                }
                for z in [z0 + 1.6, mid, z1 - 1.6] {
                    p.chest(Chest::Cabinet, at(0.53, z), 1, GROUND, r.what);
                }
            }
            _ => {
                // Bunks, two high, their heads to the wall.
                for x in [3.0, 6.5, 18.0, 21.0, 27.5] {
                    for (wall, way) in [(z0 + 0.12, 1.0), (z1 - 0.12, -1.0)] {
                        // The door to the corridor beside the next room stays free.
                        if stair && (5.0..16.0).contains(&x) {
                            continue;
                        }
                        let z = wall + way * 1.05;
                        for y in [0.3, 1.45] {
                            lump(p, [x, z], [1.0, 2.05], GROUND, [y, y + 0.18], STEEL);
                            lump(p, [x, z + way * 0.15], [0.92, 1.7], GROUND, [y + 0.18, y + 0.32], BLANKET[dice.below(3) as usize]);
                            lump(p, [x, z - way * 0.8], [0.7, 0.35], GROUND, [y + 0.18, y + 0.36], WHITE);
                        }
                        for (dx, dz) in [(-0.5, -1.0), (0.5, -1.0), (-0.5, 1.0), (0.5, 1.0)] {
                            lump(p, [x + dx, z + dz], [0.08, 0.08], GROUND, [0.0, 2.0], STEEL);
                        }
                    }
                }
                for z in [mid - 2.5, mid - 1.6, mid + 1.6, mid + 2.5] {
                    p.chest(Chest::Locker, at(0.53, z), 1, GROUND, r.what);
                }
            }
        }
        p.chest(r.what.furniture(), at(31.27, z0 + 0.9), 3, GROUND, r.what);
        p.floors.push((on(20.0 + dice.range_f32(-1.0, 1.0), GROUND, mid + 0.5), r.what));
        p.floors.push((on(5.0, GROUND, mid + dice.range_f32(-0.8, 0.8)), r.what));
    }
}

/// A chair on five wheels, or one that was knocked over in a hurry. `back`: the side its back is on, as the sides of a wall.
fn chair(p: &mut Plan, m: [f32; 2], floor: f32, back: usize, tipped: bool) {
    thing(p, Station::Chair { tipped }, m, floor, [0, 3, 2, 1][back % 4]);
}

/// What lies on a desk: a telephone, sheets, and a folder here and there.
fn desk_things(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    let x = m[0] - 0.65 + dice.range_f32(-0.08, 0.08);
    lump(p, [x, m[1]], [0.22, 0.18], floor, [0.78, 0.86], BLACK);
    lump(p, [m[0] + 0.35, m[1] - 0.2], [0.21, 0.28], floor, [0.78, 0.792], WHITE);
    if dice.below(2) == 0 {
        let c = [[52.0, 90.0, 160.0], [180.0, 60.0, 50.0], [210.0, 180.0, 90.0]][dice.below(3) as usize];
        lump(p, [m[0] + 0.7, m[1]], [0.24, 0.32], floor, [0.78, 0.88], c);
    }
}

/// A machine that sells drinks or bars, lit from within.
fn vending(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    let c = [[176.0, 48.0, 44.0], [40.0, 84.0, 170.0]][dice.below(2) as usize];
    lump(p, m, [1.0, 0.8], floor, [0.0, 1.95], c);
    for side in [-0.42, 0.42] {
        lump(p, [m[0] - 0.14, m[1] + side], [0.6, 0.04], floor, [0.7, 1.75], [190.0, 226.0, 240.0]);
        for (row, y) in [0.85, 1.15, 1.45].into_iter().enumerate() {
            lump(p, [m[0] - 0.14, m[1] + side * 1.06], [0.5, 0.02], floor, [y, y + 0.16], [YELLOW, GREEN_LIGHT, [196.0, 90.0, 60.0]][row]);
        }
        lump(p, [m[0] + 0.32, m[1] + side], [0.18, 0.04], floor, [1.0, 1.4], BLACK);
        lump(p, [m[0] - 0.1, m[1] + side], [0.5, 0.04], floor, [0.2, 0.42], BLACK);
    }
}

fn water(p: &mut Plan, m: [f32; 2], floor: f32) {
    lump(p, m, [0.36, 0.36], floor, [0.0, 1.0], WHITE);
    lump(p, m, [0.16, 0.4], floor, [0.75, 0.86], DARK);
    lump(p, m, [0.14, 0.14], floor, [1.0, 1.08], BLUE_LIGHT);
    lump(p, m, [0.3, 0.3], floor, [1.08, 1.45], [130.0, 190.0, 232.0]);
}

/// Bottles of gas chained to their posts.
fn gas(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    let what = Station::Bottles { many: 2 + dice.below(3), seed: dice.below(1 << 20) };
    thing(p, what, m, floor, dice.below(4));
}

/// Shelves between two ends with boxes on them, along x or z.
fn shelves(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32, k: usize) {
    let across = |along: f32, deep: f32| if k == 0 { [along, deep] } else { [deep, along] };
    let place = |a: f32, d: f32| if k == 0 { [m[0] + a, m[1] + d] } else { [m[0] + d, m[1] + a] };
    for a in [-1.15, 1.15] {
        lump(p, place(a, 0.0), across(0.06, 0.66), floor, [0.0, 2.0], STEEL);
    }
    for y in [0.15, 0.85, 1.55] {
        lump(p, m, across(2.3, 0.66), floor, [y, y + 0.05], DARK);
        let mut a = -1.05;
        while a < 0.6 {
            let (wide, high) = (dice.range_f32(0.5, 1.0), dice.range_f32(0.2, 0.55));
            let c = [BOXES[0], BOXES[1], BOXES[2], WHITE, [70.0, 100.0, 140.0]][dice.below(5) as usize];
            lump(p, place(a + wide / 2.0, 0.0), across(wide, 0.5), floor, [y + 0.05, y + 0.05 + high], c);
            a += wide + dice.range_f32(0.05, 0.25);
        }
    }
}

/// A table with its chairs, one of them now and then on the floor.
fn table(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    lump(p, m, [1.4, 0.9], floor, [0.72, 0.78], WHITE);
    lump(p, m, [0.14, 0.14], floor, [0.0, 0.72], STEEL);
    lump(p, m, [0.6, 0.5], floor, [0.0, 0.05], STEEL);
    lump(p, [m[0] + 0.3, m[1]], [0.32, 0.26], floor, [0.78, 0.8], [160.0, 80.0, 60.0]);
    lump(p, [m[0] - 0.35, m[1] + 0.1], [0.08, 0.08], floor, [0.78, 0.9], CORE);
    chair(p, [m[0] - 0.3, m[1] - 0.8], floor, 2, dice.below(4) == 0);
    chair(p, [m[0] + 0.3, m[1] + 0.8], floor, 0, dice.below(4) == 0);
}

fn drawers(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    let n = 2 + dice.below(2);
    for i in 0..n {
        let x = m[0] + (i as f32 - (n - 1) as f32 / 2.0) * 0.56;
        lump(p, [x, m[1]], [0.5, 0.62], floor, [0.0, 1.35], [128.0, 136.0, 144.0]);
        for y in [0.35, 0.75, 1.15] {
            lump(p, [x, m[1]], [0.2, 0.68], floor, [y, y + 0.05], DARK);
        }
    }
    lump(p, [m[0] + 0.1, m[1]], [0.4, 0.4], floor, [1.35, 1.6], BOXES[0]);
}

fn drums(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    for (x, z) in [(-0.4, -0.2), (0.35, -0.1), (0.0, 0.5)].into_iter().take(2 + dice.below(2) as usize) {
        barrel(p, dice, [m[0] + x, m[1] + z], floor);
    }
}

/// A drum of cable on its side.
fn reel(p: &mut Plan, m: [f32; 2], floor: f32) {
    for x in [-0.4, 0.4] {
        lump(p, [m[0] + x, m[1]], [0.1, 1.1], floor, [0.18, 0.92], [128.0, 98.0, 66.0]);
        lump(p, [m[0] + x, m[1]], [0.1, 0.75], floor, [0.0, 1.1], [128.0, 98.0, 66.0]);
    }
    lump(p, m, [0.7, 0.62], floor, [0.24, 0.86], BLACK);
}

/// Ducts, trays of cables and pipes under the ceilings.
fn overhead(p: &mut Plan, dice: &mut Rng, rooms: &[Chamber]) {
    let mut run = |p: &mut Plan, lo: [f32; 2], hi: [f32; 2], floor: f32, y: [f32; 2], c: C| {
        cube(p, lo, hi, floor, y, c);
        // Straps and joints along it.
        let k = usize::from(hi[1] - lo[1] > hi[0] - lo[0]);
        let mut at_ = lo[k] + 1.0 + dice.range_f32(0.0, 1.5);
        while at_ < hi[k] - 0.5 {
            let (mut a, mut b) = (lo.map(|v| v - 0.03), hi.map(|v| v + 0.03));
            (a[k], b[k]) = (at_, at_ + 0.12);
            cube(p, a, b, floor, [y[0] - 0.03, y[1] + 0.03], DARK);
            at_ += 8.0;
        }
    };
    let duct = [166.0, 172.0, 178.0];
    for r in rooms {
        let high = if r.storeys > 1 { 2.0 * STOREY - SLAB - 0.35 } else { HIGH - 0.35 };
        let z = r.lo[1] + (r.hi[1] - r.lo[1]) * 0.3;
        run(p, [r.lo[0] + 0.2, z - 0.3], [r.hi[0] - 0.2, z + 0.3], GROUND, [high, high + 0.28], duct);
        run(p, [r.lo[0] + 0.2, z + 1.1], [r.hi[0] - 0.2, z + 1.35], GROUND, [high + 0.18, high + 0.26], DARK);
        run(p, [r.hi[0] - 0.75, r.lo[1] + 0.2], [r.hi[0] - 0.6, r.hi[1] - 0.2], GROUND, [high - 0.02, high + 0.1], PIPE[r.wing % 4]);
    }
    for (lo, hi) in [([1.0, 70.4], [35.0, 70.9]), ([65.0, 70.4], [99.0, 70.9]), ([1.0, 31.5], [35.0, 32.0]), ([65.0, 31.5], [99.0, 32.0]), ([35.0, 34.6], [35.5, 68.0]), ([64.5, 34.6], [65.0, 68.0])] {
        run(p, lo, hi, GROUND, [2.55, 2.85], duct);
    }
    for (lo, hi) in [([1.0, 33.1], [35.0, 33.25]), ([65.0, 33.1], [99.0, 33.25]), ([1.0, 72.3], [35.0, 72.45]), ([65.0, 72.3], [99.0, 72.45]), ([32.6, 34.0], [32.75, 70.0]), ([67.25, 34.0], [67.4, 70.0])] {
        run(p, lo, hi, GROUND, [2.75, 2.88], PIPE[(lo[1] as usize) % 4]);
    }
}

/// No floor is left bare over more than so much, both ways.
const BARE_M: f32 = 5.0;

/// The floors on which nothing may be left bare: the rooms, the hall and the machine level, by their corners, height, and what belongs there.
fn floors_to_fill(rooms: &[Chamber]) -> Vec<([f32; 2], [f32; 2], f32, Use)> {
    let mut all: Vec<_> = rooms.iter().map(|r| (r.lo, r.hi, GROUND, r.what)).collect();
    all.push((HALL[0], HALL[1], GROUND, Use::Hall));
    all.push(([36.0, CONTROL], HALL[1], ABOVE, Use::Office));
    all.push((DEEP[0], DEEP[1], UNDER, Use::Passage));
    all.push(([43.0, 73.0], [57.0, 87.0], GROUND, Use::Gate));
    all.push(([0.0, 0.0], [10.0, 31.0], GROUND, Use::Gate));
    all.into_iter().map(|(lo, hi, y, u)| (lo.map(|v| v + 0.1), hi.map(|v| v - 0.1), y, u)).collect()
}

/// Places that have to stay free: before doors and things to search, about stairs, ways out, starts and what lies on the floor.
fn kept_free(p: &Plan, rooms: &[Chamber]) -> Vec<([f32; 2], [f32; 2], f32)> {
    let mut all = Vec::new();
    let mut about = |m: [f32; 2], r: f32, y: f32| all.push(([m[0] - r, m[1] - r], [m[0] + r, m[1] + r], y));
    for (x, z) in STARTS {
        about([x, z], 0.9, GROUND);
    }
    for r in rooms {
        for (side, g) in &r.gaps {
            let [a, b, low, _] = runs(*g);
            if low < 0.5 {
                let (k, mut m) = (side % 2, [0.0; 2]);
                m[k] = (a + b) / 2.0;
                m[1 - k] = if *side < 2 { r.hi[1 - k] } else { r.lo[1 - k] };
                about(m, 1.8, GROUND);
            }
        }
    }
    for m in [[44.0, 68.0], [56.0, 68.0], [42.0, 36.0], [57.0, 36.0], [64.0, 45.0], [64.0, 64.0], [36.0, 47.0], [36.0, 64.0]] {
        about(m, 1.8, GROUND);
    }
    for c in &p.chests {
        about([c.before[0] - AT[0], c.before[2] - AT[1]], 1.0, c.before[1]);
    }
    for f in &p.floors {
        about([f.0[0] - AT[0], f.0[2] - AT[1]], 0.6, f.0[1]);
    }
    for (foot, axis, way) in STAIRS {
        for (step, y) in [(-1.2, UNDER), (0.4, UNDER), (2.0, UNDER), (1.5, GROUND), (3.5, GROUND), (4.8, GROUND)] {
            let mut m = foot;
            m[axis] += way * step;
            about(m, 1.6, y);
        }
    }
    // The stairs and the rails of the hall, of the chamber and the walks below.
    for (m, y) in [([38.5, 54.5], GROUND), ([38.5, 57.5], GROUND), ([46.0, 42.0], GROUND), ([46.0, 45.0], GROUND), ([33.0, 5.5], GROUND), ([33.0, 8.5], GROUND), ([67.0, 5.5], GROUND), ([67.0, 8.5], GROUND), ([92.0, 51.0], UNDER)] {
        about(m, 1.6, y);
    }
    for x in [26.0, 30.0, 34.0, 38.0, 42.0] {
        about([x, 50.5], 1.9, UNDER);
    }
    for x in [59.0, 63.0, 67.0, 71.0, 75.0, 79.0] {
        about([x, 44.8], 1.9, UNDER);
    }
    all
}

/// The first bare square of a floor, by its middle.
fn bare(taken: &[([f32; 2], [f32; 2])], lo: [f32; 2], hi: [f32; 2]) -> Option<[f32; 2]> {
    let steps = |k: usize| (0..).map(move |i| lo[k] + i as f32 * 0.5).take_while(move |v| v + BARE_M <= hi[k]);
    steps(0).flat_map(|x| steps(1).map(move |z| [x, z])).find(|c| !taken.iter().any(|(a, b)| a[0] < c[0] + BARE_M + 0.05 && b[0] > c[0] - 0.05 && a[1] < c[1] + BARE_M + 0.05 && b[1] > c[1] - 0.05)).map(|c| c.map(|v| v + BARE_M / 2.0))
}

/// The walls of the corridors, each by the axis it runs along, where its face is, which way that looks, and from where to where.
const FACES: [(usize, f32, f32, [f32; 2]); 13] = [
    (0, 68.16, 1.0, [37.0, 63.0]), (0, 35.84, -1.0, [37.0, 63.0]), (1, 35.84, -1.0, [37.0, 67.0]), (1, 64.16, 1.0, [37.0, 67.0]),
    (1, 31.56, 1.0, [35.0, 69.0]), (1, 68.44, -1.0, [35.0, 69.0]), (0, 72.84, -1.0, [2.0, 42.0]), (0, 72.84, -1.0, [58.0, 98.0]),
    (0, 31.16, 1.0, [11.0, 98.0]), (0, 70.16, 1.0, [2.0, 30.0]), (0, 33.84, -1.0, [2.0, 30.0]), (1, 43.16, 1.0, [74.0, 86.0]), (1, 56.84, -1.0, [74.0, 86.0]),
];

/// Along the corridors: extinguishers, boards, clocks, benches, niches, doors left open, trolleys and loads, papers and broken glass; in three places a wall of
/// sandbags, and here and there a tray of cables that has come down. Never before a door, nor where something stands already.
fn clutter(p: &mut Plan, dice: &mut Rng, rooms: &[Chamber], hall: &[(usize, Gap)]) {
    let free = kept_free(p, rooms);
    // The doors, as places in the station.
    let all = rooms.iter().map(|r| (r.lo, r.hi, &r.gaps[..])).chain([(HALL[0], HALL[1], hall)]);
    let doors: Vec<[f32; 2]> = all.flat_map(|(lo, hi, gaps)| gaps.iter().filter(|g| matches!(g.1, Gap::Door(_))).map(move |(side, g)| {
        let [a, b, ..] = runs(*g);
        let (k, mut m) = (side % 2, [0.0; 2]);
        (m[k], m[1 - k]) = ((a + b) / 2.0, if *side < 2 { hi[1 - k] } else { lo[1 - k] });
        m
    })).collect();
    for (m, quarter) in [([31.7, 45.0], 0), ([68.3, 58.0], 2), ([44.0, 83.0], 0)] {
        let m = if quarter == 0 { [m[0] + 1.1, m[1]] } else { [m[0] - 1.1, m[1]] };
        thing(p, Station::Sandbags { seed: dice.below(1 << 20) }, m, GROUND, quarter);
    }
    for (m, quarter) in [([19.0, 70.5], 0), ([81.0, 32.2], 2), ([55.0, 70.6], 2)] {
        thing(p, Station::FallenTray { seed: dice.below(1 << 20) }, m, GROUND, quarter);
    }
    for (k, face, out, [from, to]) in FACES {
        // Which way the thing's own z looks into the corridor, and with it its x.
        let quarter: u32 = match (k, out > 0.0) { (0, true) => 0, (1, false) => 1, (0, false) => 2, _ => 3 };
        let along = if quarter == 0 || quarter == 1 { 1.0 } else { -1.0 };
        let mut u = from + dice.range_f32(0.0, 1.5);
        while u < to {
            let place = |a: f32, deep: f32| { let mut m = [0.0; 2]; (m[k], m[1 - k]) = (a, face + out * deep); m };
            let (a, b) = (place(u - 1.0, 0.08), place(u + 1.0, 0.85));
            let (lo, hi) = ([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]);
            let door = doors.iter().any(|d| (d[1 - k] - face).abs() < 1.0 && (d[k] - u).abs() < 1.9);
            let taken = taken_on(p, &free, GROUND).iter().any(|(a, b)| a[0] < hi[0] && b[0] > lo[0] && a[1] < hi[1] && b[1] > lo[1]);
            if door || taken {
                u += 0.8;
                continue;
            }
            let seed = dice.below(1 << 20);
            let kind = dice.below(9);
            match kind {
                0 => {
                    thing(p, Station::Extinguisher, place(u, 0.0), GROUND, quarter);
                    thing(p, Station::Litter { seed }, place(u + 0.7, 0.6), GROUND, quarter);
                }
                1 => {
                    thing(p, Station::Notice { seed }, place(u - along * 0.5, 0.01), GROUND + 1.42, quarter);
                    thing(p, Station::Clock { seed }, place(u + along * 0.85, 0.01), GROUND + 2.15, quarter);
                }
                2 => thing(p, Station::Bench, place(u, 0.3), GROUND, quarter),
                3 => thing(p, Station::Niche { seed }, place(u, 0.0), GROUND, quarter),
                4 => {
                    thing(p, Station::OpenDoor, place(u, 0.0), GROUND, quarter);
                    thing(p, Station::Litter { seed }, place(u + 0.5, 0.8), GROUND, quarter);
                }
                5 => cartons(p, dice, place(u, 0.72), GROUND),
                6 => {
                    barrel(p, dice, place(u - 0.3, 0.4), GROUND);
                    barrel(p, dice, place(u + 0.35, 0.45), GROUND);
                }
                7 => thing(p, Station::BrokenGlass { seed }, place(u, 0.7), GROUND, quarter),
                _ => {
                    thing(p, Station::Extinguisher, place(u - 0.6, 0.0), GROUND, quarter);
                    thing(p, Station::Litter { seed }, place(u, 0.5), GROUND, quarter);
                    thing(p, Station::BrokenGlass { seed }, place(u + 0.6, 0.5), GROUND, quarter);
                }
            }
            u += dice.range_f32(3.0, 4.6);
        }
    }
}

/// What stands on a floor and what has to stay free of it, as corners in the station.
fn taken_on(p: &Plan, free: &[([f32; 2], [f32; 2], f32)], y: f32) -> Vec<([f32; 2], [f32; 2])> {
    let stands = p.blocks.iter().filter(|b| b.y[0] < y + 1.9 && b.y[1] > y + 0.15 && b.hi[0] - b.lo[0] < 40.0 && b.hi[1] - b.lo[1] < 40.0);
    // The hulls of the things are laid only when the match is set up: they are asked here.
    let land = Land::paved(SIZE);
    let hulls: Vec<_> = p.things.iter().flat_map(|t| t.hull(&land)).map(|h| h.0).filter(|b| b.y[0] < y + 1.9 && b.y[1] > y + 0.15).collect();
    let stands = stands.copied().chain(hulls).map(|b| ([b.lo[0] - AT[0], b.lo[1] - AT[1]], [b.hi[0] - AT[0], b.hi[1] - AT[1]]));
    stands.chain(free.iter().filter(|f| (f.2 - y).abs() < 0.5).map(|f| (f.0, f.1))).collect()
}

/// Wherever a floor is still bare something is put that belongs there. It stands in the middle of a bare square, so there is room all about it.
fn fills(p: &mut Plan, dice: &mut Rng, rooms: &[Chamber]) {
    let free = kept_free(p, rooms);
    for (lo, hi, y, what) in floors_to_fill(rooms) {
        for n in 0..240 {
            // Looked at anew each time, by the same measure as anybody would ask afterwards.
            let taken = taken_on(p, &free, y);
            let Some(m) = bare(&taken, lo, hi) else { break };
            let m = [m[0] + dice.range_f32(-0.25, 0.25), m[1] + dice.range_f32(-0.25, 0.25)];
            let kind = (n + dice.below(2) as usize) % 4;
            let along = dice.below(2) as usize;
            match (what, kind) {
                (Use::Workshop, 0) => island(p, dice, m, y),
                (Use::Workshop, 1) => stripped(p, dice, m, y),
                (Use::Workshop, 2) => gas(p, dice, m, y),
                (Use::Workshop, _) => thing(p, Station::Trolley { seed: dice.below(1 << 20) }, m, y, along as u32),
                (Use::Office, 0 | 1) => pair(p, dice, m, y),
                (Use::Office, 2) => drawers(p, dice, m, y),
                (Use::Office, _) => water(p, m, y),
                (Use::Canteen, 0) => vending(p, dice, m, y),
                (Use::Canteen, _) => table(p, dice, m, y),
                (Use::Lockers, 0 | 1) => bunks(p, dice, m, y),
                (Use::Lockers, 2) => table(p, dice, m, y),
                (Use::Lockers, _) => drawers(p, dice, m, y),
                (Use::Stores | Use::Strongroom, 0 | 1) => shelves(p, dice, m, y, along),
                (Use::Stores | Use::Strongroom, _) => cartons(p, dice, m, y),
                (Use::Pumps, 0) => drums(p, dice, m, y),
                (Use::Pumps, 1) => gas(p, dice, m, y),
                (Use::Pumps, 2) => pump(p, m, y, dice.below(3) as usize),
                (Use::Pumps, _) => reel(p, m, y),
                (Use::Hall, 0) => stripped(p, dice, m, y),
                (Use::Hall, 1) => pair(p, dice, m, y),
                (Use::Passage, 0) => drums(p, dice, m, y),
                (Use::Passage, 1) => reel(p, m, y),
                _ => cartons(p, dice, m, y),
            }
        }
    }
}

/// A rubber mat before everything that is searched. It is high enough that no furniture is stood on it, and low enough that nobody notices the step.
fn mats(p: &mut Plan) {
    for c in p.chests.clone() {
        let [x, y, z] = c.before;
        p.stands([x - 0.35, z - 0.35], [x + 0.35, z + 0.35], [y, y + 0.065], Solid::Floor, BLACK);
    }
}

/// The laboratories have floors of tiles and ceilings of panels: their joints, the two ways not at one height.
fn tiles(p: &mut Plan) {
    for (x0, x1) in [(0.4, 22.0), (22.6, 43.0), (57.0, 77.4), (78.0, 99.6)] {
        let (lo, hi) = ([x0 + 0.1, 73.1], [x1 - 0.1, 95.5]);
        for (k, up) in [(0, 0.005), (1, 0.007)] {
            let mut at_ = lo[k] + 2.0;
            while at_ < hi[k] - 0.5 {
                let (mut a, mut b) = (lo, hi);
                (a[k], b[k]) = (at_, at_ + 0.04);
                // Not over the well of the stair.
                if !(x0 == 57.0 && (k == 0 && at_ > 60.5 && at_ < 65.0 || k == 1 && at_ > 76.0 && at_ < 79.0)) {
                    deck(p, a, b, [GROUND, GROUND + up], GROUT);
                    deck(p, a, b, [GROUND + HIGH - 0.06 - up, GROUND + HIGH - 0.06], GROUT);
                }
                at_ += 2.0;
            }
        }
    }
}

/// Two desks back to back with a screen of cloth between them.
fn pair(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    lump(p, m, [2.0, 0.08], floor, [0.0, 1.35], [96.0, 118.0, 138.0]);
    for side in [-1.0, 1.0] {
        let z = m[1] + side * 0.5;
        cube(p, [m[0] - 0.9, z - 0.4], [m[0] + 0.9, z + 0.4], floor, [0.0, 0.78], TABLE);
        desk_things(p, dice, [m[0], z], floor);
        chair(p, [m[0] + dice.range_f32(-0.4, 0.4), z + side * 0.85], floor, if side < 0.0 { 2 } else { 0 }, dice.below(5) == 0);
    }
}

/// A bench that stands free, worked at from both sides.
fn island(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    thing(p, Station::Island { long: 2.6, seed: dice.below(1 << 20) }, m, floor, dice.below(2));
}

/// A machine taken apart on a trolley: its bed, what is left in it, and its panels leaning and lying.
fn stripped(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    lump(p, m, [2.0, 1.1], floor, [0.28, 0.38], YELLOW);
    for (a, b) in [(-0.9, -0.45), (0.9, -0.45), (-0.9, 0.45), (0.9, 0.45)] {
        lump(p, [m[0] + a, m[1] + b], [0.14, 0.14], floor, [0.0, 0.28], BLACK);
    }
    round(p, [m[0] - 0.4, m[1]], 0.42, floor, [0.38, 1.15], TANK[dice.below(3) as usize]);
    lump(p, [m[0] + 0.45, m[1]], [0.7, 0.7], floor, [0.38, 0.9], DARK);
    for i in 0..3 {
        lump(p, [m[0] + 0.2 + 0.24 * i as f32, m[1]], [0.08, 0.5], floor, [0.9, 1.1 + 0.08 * i as f32], PIPE[i]);
    }
    lump(p, [m[0] + 1.15, m[1]], [0.08, 0.9], floor, [0.0, 1.05], PANEL);
    lump(p, [m[0] - 0.2, m[1] - 0.85], [0.8, 0.4], floor, [0.0, 0.07], PANEL);
    lump(p, [m[0] + 0.7, m[1] + 0.8], [0.5, 0.25], floor, [0.0, 0.22], [176.0, 48.0, 44.0]);
}

/// Two bunks side by side.
fn bunks(p: &mut Plan, dice: &mut Rng, m: [f32; 2], floor: f32) {
    for x in [m[0] - 0.65, m[0] + 0.65] {
        for y in [0.3, 1.45] {
            lump(p, [x, m[1]], [1.0, 2.05], floor, [y, y + 0.16], STEEL);
            lump(p, [x, m[1] + 0.12], [0.92, 1.75], floor, [y + 0.16, y + 0.3], BLANKET[dice.below(3) as usize]);
        }
        for dz in [-1.0, 1.0] {
            lump(p, [x, m[1] + dz], [1.0, 0.07], floor, [0.0, 1.9], DARK);
        }
    }
}

/// The machine level: walls that cut it into bays, pipes under the ceiling, tanks and pumps, and walks of grating a step over the floor.
fn machine_level(p: &mut Plan, dice: &mut Rng) {
    let [lo, hi] = DEEP;
    let concrete = [112.0, 110.0, 104.0];
    // Walls across with two ways through each.
    for x in [24.0, 44.0, 57.0, 82.0] {
        let (a, b) = (32.0 + dice.range_f32(0.0, 6.0), 60.0 + dice.range_f32(0.0, 8.0));
        for (z0, z1) in [(lo[1] + 0.1, a), (a + 2.4, b), (b + 2.4, hi[1] - 0.1)] {
            cube(p, [x - 0.15, z0], [x + 0.15, z1], UNDER, [0.0, HIGH], concrete);
        }
        for z in [a, b] {
            warns(p, [x - 0.18, z - 0.25], [x + 0.18, z], [UNDER, UNDER + 2.2]);
            warns(p, [x - 0.18, z + 2.4], [x + 0.18, z + 2.65], [UNDER, UNDER + 2.2]);
        }
    }
    // Pipes along it, under the ceiling and low along the outer walls, with collars.
    for (n, z) in [32.0, 43.0, 62.0, 74.0].into_iter().enumerate() {
        let wide = 0.16 + 0.05 * (n % 2) as f32;
        cube(p, [lo[0] + 0.1, z - wide], [hi[0] - 0.1, z + wide], UNDER, [2.5, 2.5 + 2.0 * wide], PIPE[n]);
        let mut x = lo[0] + 5.0;
        while x < hi[0] - 2.0 {
            cube(p, [x, z - wide - 0.06], [x + 0.18, z + wide + 0.06], UNDER, [2.44, 2.56 + 2.0 * wide], DARK);
            x += 7.0;
        }
    }
    for (z0, z1, c) in [(lo[1] + 0.1, lo[1] + 0.5, PIPE[1]), (hi[1] - 0.5, hi[1] - 0.1, PIPE[0])] {
        cube(p, [lo[0] + 0.1, z0], [hi[0] - 0.1, z1], UNDER, [0.35, 0.75], c);
    }
    // Rows of tanks and of pumps, a bay each.
    for x in [10.0, 17.0] {
        for z in [30.0, 38.0, 66.0, 73.0] {
            let m = [x + dice.range_f32(-1.0, 1.0), z + dice.range_f32(-1.0, 1.0)];
            let c = TANK[dice.below(3) as usize];
            round(p, m, 1.5, UNDER, [0.0, 2.3], c);
            round(p, m, 1.58, UNDER, [0.5, 0.65], DARK);
            round(p, m, 1.58, UNDER, [1.7, 1.85], DARK);
            lump(p, m, [0.3, 0.3], UNDER, [2.3, HIGH], PIPE[dice.below(4) as usize]);
        }
    }
    for x in [29.0, 40.0, 67.0, 74.0] {
        for z in [29.0, 68.0] {
            pump(p, [x + dice.range_f32(-1.0, 1.0), z + dice.range_f32(-1.5, 1.5)], UNDER, dice.below(3) as usize);
        }
    }
    // Great ducts and switch cabinets in the middle bays.
    for (x, z) in [(31.0, 46.0), (38.0, 55.0), (48.0, 33.0), (52.0, 66.0), (63.0, 50.0), (78.0, 55.0), (88.0, 34.0), (89.0, 66.0), (48.0, 50.0), (30.0, 61.0), (67.0, 60.0)] {
        let m = [x + dice.range_f32(-1.0, 1.0), z + dice.range_f32(-1.0, 1.0)];
        match dice.below(3) {
            0 => {
                lump(p, m, [3.0, 1.0], UNDER, [0.0, 1.9], [96.0, 106.0, 112.0]);
                for i in 0..3 {
                    lump(p, [m[0] - 1.0 + i as f32, m[1]], [0.6, 1.06], UNDER, [1.3, 1.45], [GREEN_LIGHT, YELLOW, BLUE_LIGHT][i]);
                }
            }
            1 => {
                cartons(p, dice, m, UNDER);
                barrel(p, dice, [m[0] + 1.2, m[1]], UNDER);
            }
            _ => {
                lump(p, m, [1.2, 1.2], UNDER, [0.0, HIGH], concrete);
                lump(p, m, [1.3, 1.3], UNDER, [0.9, 1.15], YELLOW);
            }
        }
    }
    // Walks of grating two steps up, over pipes that run under them.
    for (x0, x1, z) in [(26.0, 42.0, 50.5), (59.0, 80.0, 44.8)] {
        deck(p, [x0, z - 1.0], [x1, z + 1.0], [UNDER + 0.48, UNDER + 0.56], STEEL);
        deck(p, [x0 - 0.8, z - 1.0], [x0, z + 1.0], [UNDER, UNDER + 0.28], STEEL);
        deck(p, [x1, z - 1.0], [x1 + 0.8, z + 1.0], [UNDER, UNDER + 0.28], STEEL);
        for side in [-1.0, 1.0] {
            cube(p, [x0, z + side * 0.7 - 0.12], [x1, z + side * 0.7 + 0.12], UNDER, [0.1, 0.4], PIPE[2]);
        }
        rail(p, [x0, z + 1.0], [x0 + 5.0, z + 1.0], UNDER + 0.56);
        rail(p, [x1 - 5.0, z - 1.0], [x1, z - 1.0], UNDER + 0.56);
    }
    p.chest(Chest::Tools, at(13.0, lo[1] + 0.53), 0, UNDER, Use::Pumps);
    p.chest(Chest::Tools, at(33.0, hi[1] - 0.53), 2, UNDER, Use::Pumps);
    p.chest(Chest::Tools, at(lo[0] + 0.13, 45.0), 1, UNDER, Use::Pumps);
    p.chest(Chest::Crate, at(48.0, lo[1] + 0.53), 0, UNDER, Use::Pumps);
    p.chest(Chest::Crate, at(53.0, hi[1] - 0.53), 2, UNDER, Use::Pumps);
    p.chest(Chest::Crate, at(70.0, lo[1] + 0.53), 0, UNDER, Use::Passage);
    p.chest(Chest::Locker, at(hi[0] - 0.13, 30.0), 3, UNDER, Use::Lockers);
    p.chest(Chest::Crate, at(76.0, hi[1] - 0.53), 2, UNDER, Use::Passage);
    for (x, z, what) in [(20.5, 52.0, Use::Pumps), (33.0, 40.0, Use::Pumps), (46.0, 59.0, Use::Passage), (54.0, 45.0, Use::Passage), (66.0, 35.0, Use::Passage), (76.0, 70.0, Use::Passage), (86.0, 48.0, Use::Pumps), (8.0, 55.0, Use::Pumps)] {
        p.floors.push((on(x + dice.range_f32(-0.8, 0.8), UNDER, z), what));
    }
}

/// The goods lift, loud and open to all; the blast hatch in the corner of wing C and the shaft at the east end of the machine level, each behind a key.
fn ways_out(p: &mut Plan, dice: &mut Rng) {
    // The lift: a car of steel between guide rails at the end of a wide bay, warning stripes round its mouth, the back of it green.
    p.exits.push(Exit { area: area([45.0, 88.0], [55.0, 95.0], GROUND), asks: None });
    cube(p, [45.5, 95.6], [54.5, 95.86], GROUND, [0.0, 2.8], GATE);
    for x in [44.4, 55.6] {
        lump(p, [x, 88.0], [0.7, 0.7], GROUND, [0.0, HIGH], DARK);
        warns(p, [x - 0.37, 87.55], [x + 0.37, 87.63], [GROUND, GROUND + 2.4]);
        cube(p, [x - 0.1, 88.4], [x + 0.1, 95.86], GROUND, [1.0, 1.15], YELLOW);
        cube(p, [x - 0.1, 88.4], [x + 0.1, 95.86], GROUND, [2.2, 2.35], STEEL);
        for z in [91.0, 94.0] {
            lump(p, [x, z], [0.2, 0.2], GROUND, [0.0, HIGH], STEEL);
        }
    }
    warns(p, [44.7, 87.75], [55.3, 88.25], [GROUND + 2.55, GROUND + HIGH]);
    warns(p, [44.8, 87.4], [55.2, 87.8], [GROUND, GROUND + 0.012]);
    deck(p, [44.8, 87.8], [55.2, 95.5], [GROUND, GROUND + 0.012], [124.0, 128.0, 130.0]);
    // Goods that wait for it.
    for (x, z) in [(46.5, 79.0), (52.8, 82.5), (46.0, 84.0), (54.5, 76.5)] {
        let m = [x + dice.range_f32(-0.5, 0.5), z + dice.range_f32(-0.5, 0.5)];
        cartons(p, dice, m, GROUND);
    }
    p.chest(Chest::Crate, at(43.13, 85.0), 1, GROUND, Use::Gate);
    p.floors.push((on(50.0, GROUND, 80.0), Use::Gate));
    // Which key opens which of the quiet ones.
    let keys = if dice.below(2) == 0 { [WEST_KEY, EAST_KEY] } else { [EAST_KEY, WEST_KEY] };
    // The blast hatch: a thick door in the wall with a wheel of a lock.
    p.exits.push(Exit { area: area([0.5, 2.5], [4.0, 7.5], GROUND), asks: Some(keys[0]) });
    cube(p, [0.13, 3.0], [0.3, 7.0], GROUND, [0.0, 2.7], BARRED);
    for z in [2.7, 7.0] {
        cube(p, [0.13, z], [0.6, z + 0.3], GROUND, [0.0, HIGH], DARK);
    }
    cube(p, [0.3, 4.5], [0.38, 5.5], GROUND, [1.0, 2.0], STEEL);
    cube(p, [0.38, 4.85], [0.46, 5.15], GROUND, [1.35, 1.65], DARK);
    for (a, b) in [([4.0, 2.5], [4.15, 7.5]), ([0.4, 2.35], [4.15, 2.5]), ([0.4, 7.5], [4.15, 7.65])] {
        deck(p, a, b, [GROUND, GROUND + 0.012], BARRED);
    }
    // The shaft: a ladder up a round throat at the far end of the machine level.
    p.exits.push(Exit { area: area([91.5, 48.5], [95.5, 53.5], UNDER), asks: Some(keys[1]) });
    cube(p, [95.6, 49.2], [95.87, 52.8], UNDER, [0.0, HIGH], BARRED);
    for z in [50.4, 51.6] {
        cube(p, [95.45, z - 0.06], [95.6, z + 0.06], UNDER, [0.0, HIGH], STEEL);
    }
    for i in 0..8 {
        cube(p, [95.48, 50.46], [95.54, 51.54], UNDER, [0.3 + 0.35 * i as f32, 0.36 + 0.35 * i as f32], STEEL);
    }
    for z in [48.4, 53.4] {
        lump(p, [94.8, z], [1.6, 0.4], UNDER, [0.0, HIGH], [112.0, 110.0, 104.0]);
    }
    for (a, b) in [([91.35, 48.6], [91.5, 53.2]), ([91.5, 48.6], [94.0, 48.75]), ([91.5, 53.05], [94.0, 53.2])] {
        deck(p, a, b, [UNDER, UNDER + 0.012], BARRED);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig};
    use super::super::maps::Map;
    use super::*;

    fn station(seed: u64) -> Battle {
        Battle::new(seed, BattleConfig::raid_on(Map::Undercroft, 0.0))
    }

    #[test]
    fn from_behind_its_glass_the_control_room_sees_the_floor_of_the_hall() {
        for seed in 0..4 {
            let b = station(seed);
            let stage = b.raid.as_ref().unwrap().stage.clone();
            let control = stage.plan.rooms.iter().find(|r| r.1.y == ABOVE).unwrap().1;
            let floor = stage.plan.parts[4];
            let m = control.middle();
            // At the edge of the control room that is nearer to the hall, at the height of his eyes.
            let to = floor.middle()[2] - m[2];
            let eye = [m[0] + 3.0, ABOVE + 1.62, if to > 0.0 { control.hi[1] - 0.4 } else { control.lo[1] + 0.4 }];
            let there: Vec<[f32; 3]> = stage.ways.places.iter().filter(|p| p[1] == GROUND && floor.holds(**p)).copied().collect();
            let seen = there.iter().filter(|p| {
                // Glass is seen through: what stops a look is asked without it.
                let mut c = b.clone();
                let panes: Vec<u32> = (0..c.blocks.len() as u32).filter(|i| c.blocks[*i as usize].solid == Solid::Glass).collect();
                c.broken.extend(panes);
                !c.blocked(eye, [p[0], p[1] + 1.2, p[2]])
            }).step_by(12).take(20).count();
            assert!(seen >= 12, "seed {seed}: {seen}");
        }
    }

    #[test]
    fn whatever_the_seed_furniture_and_all_leaves_every_place_to_be_come_to() {
        for seed in 0..12 {
            let b = station(seed);
            assert_eq!(b.cut_off(), Vec::<String>::new(), "seed {seed}");
            println!("seed {seed}: {} blocks, {} of the plan", b.blocks.len(), build(seed).blocks.len());
        }
    }

    #[test]
    fn no_floor_is_left_bare() {
        for seed in 0..4 {
            let plan = build(seed);
            let mut dice = Rng::new(seed ^ 0x756e_6465_7263);
            let rooms = chambers(&mut dice);
            // As it was before it was turned.
            let turned = |k: usize| if k == 0 { plan.parts[1].lo[0] != AT[0] + 64.0 } else { plan.parts[0].lo[1] != AT[1] + 68.0 };
            let mut straight = plan.clone();
            (0..2).filter(|k| turned(*k)).for_each(|k| straight.mirrors(k));
            let free = kept_free(&straight, &rooms);
            for (lo, hi, y, what) in floors_to_fill(&rooms) {
                assert_eq!(bare(&taken_on(&straight, &free, y), lo, hi), None, "seed {seed}: {what:?} {lo:?}");
            }
            assert!(straight.blocks.len() < 7200, "seed {seed}: {}", straight.blocks.len());
        }
    }

    #[test]
    fn a_stair_goes_down_from_every_wing_and_a_way_out_waits_below() {
        for seed in 0..4 {
            let mut b = station(seed);
            (0..b.doors.len()).for_each(|d| b.sets_door(d, 1.0));
            let stage = b.raid.as_ref().unwrap().stage.clone();
            let (plan, ways) = (&stage.plan, &stage.ways);
            assert!(plan.exits.iter().filter(|e| e.area.y == UNDER && e.asks.is_some()).count() == 1 && plan.exits[0].asks.is_none() && plan.locks.len() == 2);
            // From the middle of each wing one is down in the machine level after a short walk: by the stair of that wing.
            let deep = plan.parts[5];
            for (n, part) in plan.parts.iter().take(4).enumerate() {
                let from = *ways.places.iter().filter(|p| p[1] == GROUND && part.holds(**p)).min_by(|a, b| { let m = part.middle(); (a[0] - m[0]).hypot(a[2] - m[2]).total_cmp(&(b[0] - m[0]).hypot(b[2] - m[2])) }).unwrap();
                let reach = ways.reach(from, &[]).unwrap();
                let short = ways.places.iter().zip(&reach).filter(|(p, _)| p[1] == UNDER && deep.holds(**p)).map(|p| *p.1).fold(f32::INFINITY, f32::min);
                assert!(short < 45.0, "seed {seed}: wing {n} is {short} m from the machine level");
            }
        }
    }
}
