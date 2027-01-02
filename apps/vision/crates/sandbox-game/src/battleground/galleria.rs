//! Galleria: the third map, an abandoned house of shops in the middle of its car parks, laid out by ourselves. In the middle stands the body of two floors
//! round an atrium that is open through both to the strips of its skylight: a gallery with rails, two bridges, escalators and two flights of stairs, and shops
//! behind glass on both floors. West of it, set off and joined by a covered way, the store of furniture with its made-up rooms and high racks; east the store
//! of tools; north the market of food with its docks behind. Under the body lies a garage that a ramp from the southern car park goes down into. Around all
//! of it car parks, a road, and a small house of power in the north-east.
//!
//! The seed turns the land round, says which shop sells what, which end of the south wall has the open gate, where the cars were left, and deals the things.

use sandbox_world::rng::Rng;

use super::foundry::Hangs;
use super::galleria_things::{Fit, Piece, Trade};
use super::foundry::{amid, Area, Exit, Gap, Kind, Meadow, Plan, Room, Tree, ABOVE, BARRED, GATE, GROUND, RUN, TOP, UNDER};
use super::land::Cover;
use super::outdoor_things::{Out, NOWHERE};
use super::vehicles::{car_colour, Bed, Body, State};
use super::wall_things::Sandbags;
use super::works_things::wires_between;
use super::yard_things::{Bin, Spoil};
use super::maps::{About, ASPHALT, CONCRETE, PAVING, PLANKS, PLATES, TILES, WATER};
use super::rooms::{House, Opening, Works, HIGH, SLAB, STOREY};
use super::wares::{Chest, Use, EAST_KEY, STRONG_KEY, WEST_KEY};
use super::world::Solid;

/// What one walks on is 164 m on a side; around it the woods behind the fence want 20 m more.
const SIZE: f32 = 204.0;
/// All of it is laid out from [6, 6] to [170, 170] and moved by so much onto the land when it is done.
const ONTO: f32 = 14.0;

pub const ABOUT: About = About { id: "galleria", built: true, size_m: SIZE, open: true, bots: 8, build };

type C = [f32; 3];
type Rect = ([f32; 2], [f32; 2]);

// Where the houses stand: two corners each.
const CORE: Rect = ([66.0, 76.0], [114.0, 116.0]);
const FURNITURE: Rect = ([32.0, 76.0], [60.0, 114.0]);
const TOOLS: Rect = ([120.0, 80.0], [146.0, 120.0]);
const MARKET: Rect = ([70.0, 122.0], [110.0, 142.0]);
const POWER: Rect = ([150.0, 132.0], [158.0, 142.0]);
/// The houses by their numbers, in the order in which they are built.
const BODY: u32 = 2;
const FURNITURE_HOUSE: u32 = 3;
const TOOLS_HOUSE: u32 = 4;
const MARKET_HOUSE: u32 = 5;
const GARAGE: u32 = 0;
/// The strips of glass that is gone in the roofs of the stores: from x to x, and from z to z.
const FURNITURE_STRIPS: [Rect; 3] = [([39.0, 80.0], [40.4, 110.0]), ([45.3, 80.0], [46.7, 110.0]), ([51.6, 80.0], [53.0, 110.0])];
const TOOL_STRIPS: [Rect; 3] = [([125.4, 84.0], [126.8, 116.0]), ([132.3, 84.0], [133.7, 116.0]), ([139.2, 84.0], [140.6, 116.0])];
const MARKET_STRIPS: [Rect; 3] = [([79.0, 125.0], [80.4, 139.0]), ([89.3, 125.0], [90.7, 139.0]), ([101.4, 125.0], [102.8, 139.0])];
/// The locked shop in the north-west corner of the body.
const JEWELLER: Rect = ([66.4, 108.0], [74.0, 115.6]);
const ATRIUM: Rect = ([74.0, 90.0], [106.0, 102.0]);
/// The trench of the ramp from the southern car park down into the garage.
const RAMP: Rect = ([100.0, 63.0], [105.0, 76.0]);
/// The flights of the body up to the gallery and down into the garage: the ground each covers. All of them climb northwards.
const UP: [Rect; 2] = [([66.4, 85.5], [68.0, 85.5 + RUN]), ([112.0, 103.0], [113.6, 103.0 + RUN])];
const DOWN: [Rect; 2] = [([68.8, 103.0], [70.4, 103.0 + RUN]), ([108.4, 85.5], [110.0, 85.5 + RUN])];

/// The ground that is not paved, from whole metre to whole metre, each with its cover and how much its middle rises: real land, on which nothing is laid.
const GREEN: [(Rect, Cover, f32); 14] = [
    // The verge between the road and the fence.
    (([6.0, 6.0], [170.0, 10.0]), Cover::Field, 0.5), (([6.0, 166.0], [170.0, 170.0]), Cover::Field, 0.5), (([6.0, 10.0], [10.0, 166.0]), Cover::Field, 0.5), (([166.0, 10.0], [170.0, 166.0]), Cover::Field, 0.5),
    // The strips between the rows of the southern car park.
    (([22.0, 27.0], [78.0, 29.0]), Cover::Village, 0.3), (([98.0, 27.0], [152.0, 29.0]), Cover::Village, 0.3), (([22.0, 46.0], [78.0, 48.0]), Cover::Field, 0.3), (([98.0, 46.0], [152.0, 48.0]), Cover::Field, 0.3),
    // Beside the pavement, and the waste ground behind the house.
    (([25.0, 72.0], [29.0, 118.0]), Cover::Field, 0.3), (([149.0, 72.0], [152.0, 126.0]), Cover::Field, 0.3), (([18.0, 124.0], [29.0, 134.0]), Cover::Forest, 0.6),
    (([18.0, 134.0], [36.0, 156.0]), Cover::Forest, 0.9), (([36.0, 136.0], [60.0, 156.0]), Cover::Field, 0.4), (([114.0, 146.0], [147.0, 158.0]), Cover::Field, 0.4),
];

// Colours, all a little muted.
const LINE: C = [196.0, 194.0, 180.0];
const YELLOW: C = [190.0, 158.0, 64.0];
const KERB: C = [158.0, 154.0, 144.0];
const DARK: C = [46.0, 48.0, 52.0];
const METAL: C = [112.0, 118.0, 124.0];
const FRAME: C = [68.0, 74.0, 80.0];
const PLASTER: C = [142.0, 132.0, 112.0];
const STONE: C = [136.0, 114.0, 84.0];
const BRICK: C = [108.0, 68.0, 54.0];
const RUST: C = [112.0, 70.0, 46.0];
const ROOF: C = [96.0, 94.0, 92.0];
const WOOD: C = [142.0, 110.0, 76.0];
const WHITE: C = [176.0, 174.0, 164.0];
const TYRE: C = [28.0, 28.0, 30.0];
const GLASS: C = [150.0, 180.0, 190.0];
const STEELWORK: C = [146.0, 150.0, 154.0];
const CARTON: [C; 3] = [[160.0, 128.0, 86.0], [146.0, 118.0, 84.0], [172.0, 148.0, 108.0]];
const GOODS: [C; 6] = [[150.0, 70.0, 58.0], [66.0, 104.0, 128.0], [176.0, 146.0, 66.0], [92.0, 122.0, 80.0], [128.0, 90.0, 130.0], [188.0, 176.0, 150.0]];
/// The boards of the big stores, each its own: furniture, tools, market, the body.
const BLUE: C = [52.0, 82.0, 128.0];
const ORANGE: C = [196.0, 104.0, 44.0];
const LEAF: C = [64.0, 112.0, 70.0];
const PLUM: C = [108.0, 62.0, 100.0];
const GOLD: C = [206.0, 170.0, 70.0];

/// A box of one colour that one walks against.
fn cube(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], y: [f32; 2], c: C) {
    p.stands(lo, hi, y, Solid::Wall, c);
}

/// The same from the floor it stands on: by its ends along x and z and how high it is.
fn stack(p: &mut Plan, x: [f32; 2], z: [f32; 2], floor: f32, high: f32, c: C) {
    cube(p, [x[0], z[0]], [x[1], z[1]], [floor, floor + high], c);
}

/// A slab one walks on, or a mark on it.
fn slab(p: &mut Plan, lo: [f32; 2], hi: [f32; 2], y: [f32; 2], c: C) {
    p.stands(lo, hi, y, Solid::Floor, c);
}

/// Paint on the ground.
fn mark(p: &mut Plan, x: [f32; 2], z: [f32; 2], floor: f32, c: C) {
    slab(p, [x[0], z[0]], [x[1], z[1]], [floor, floor + 0.012], c);
}

/// One floor of many pieces: each later patch lies over the earlier ones, one without a colour leaves a hole, and no two slabs overlap.
fn floored(p: &mut Plan, patches: &[(Rect, Option<C>)], y: [f32; 2]) {
    let cuts = |k: usize| {
        let mut all: Vec<f32> = patches.iter().flat_map(|(r, _)| [r.0[k], r.1[k]]).collect();
        all.sort_by(f32::total_cmp);
        all.dedup_by(|a, b| (*a - *b).abs() < 0.001);
        all
    };
    let (xs, zs) = (cuts(0), cuts(1));
    // Runs along x of one colour, and those of the rows before that may still grow.
    let mut open: Vec<([f32; 2], [f32; 2], C)> = Vec::new();
    let mut done = Vec::new();
    for z in zs.windows(2) {
        let mut runs: Vec<([f32; 2], C)> = Vec::new();
        for x in xs.windows(2) {
            let mid = [(x[0] + x[1]) / 2.0, (z[0] + z[1]) / 2.0];
            let Some(c) = patches.iter().rev().find(|(r, _)| (0..2).all(|k| mid[k] > r.0[k] && mid[k] < r.1[k])).and_then(|(_, c)| *c) else { continue };
            match runs.last_mut() {
                Some((run, was)) if *was == c && (run[1] - x[0]).abs() < 0.001 => run[1] = x[1],
                _ => runs.push(([x[0], x[1]], c)),
            }
        }
        let mut next = Vec::new();
        for (run, c) in runs {
            match open.iter().position(|o| o.0 == run && o.2 == c && (o.1[1] - z[0]).abs() < 0.001) {
                Some(n) => {
                    let mut grown = open.swap_remove(n);
                    grown.1[1] = z[1];
                    next.push(grown);
                }
                None => next.push((run, [z[0], z[1]], c)),
            }
        }
        done.append(&mut open);
        open = next;
    }
    done.append(&mut open);
    for (x, z, c) in done {
        slab(p, [x[0], z[0]], [x[1], z[1]], y, c);
    }
}

/// Posts, a rail of steel at the knee and one of wood for the hand, from one place to another along an axis.
fn balustrade(p: &mut Plan, a: [f32; 2], b: [f32; 2], floor: f32) {
    let k = usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs());
    let (lo, hi) = ([a[0].min(b[0]) - 0.03, a[1].min(b[1]) - 0.03], [a[0].max(b[0]) + 0.03, a[1].max(b[1]) + 0.03]);
    cube(p, lo, hi, [floor + 0.5, floor + 0.54], METAL);
    cube(p, lo, hi, [floor + 1.0, floor + 1.08], WOOD);
    let n = ((b[k] - a[k]).abs() / 2.0).ceil().max(1.0) as usize;
    for i in 0..=n {
        let mut at = a;
        at[k] = a[k] + (b[k] - a[k]) * i as f32 / n as f32;
        cube(p, [at[0] - 0.04, at[1] - 0.04], [at[0] + 0.04, at[1] + 0.04], [floor, floor + 1.0], FRAME);
    }
}

/// A wall of glass in frames, along x (`k` 0) or z at `off`, with ways through it left free.
fn glazed(p: &mut Plan, k: usize, off: f32, run: [f32; 2], y: [f32; 2], ways: &[[f32; 2]]) {
    let place = |a: f32, b: f32, half: f32| {
        let (mut lo, mut hi) = ([off - half; 2], [off + half; 2]);
        (lo[k], hi[k]) = (a, b);
        (lo, hi)
    };
    let post = |p: &mut Plan, at: f32| {
        let (lo, hi) = place(at - 0.05, at + 0.05, 0.07);
        cube(p, lo, hi, y, FRAME);
    };
    let mut from = run[0];
    for way in ways.iter().copied().chain([[run[1], run[1]]]) {
        let n = ((way[0] - from) / 2.6).ceil().max(0.0) as usize;
        for i in 0..n {
            let long = (way[0] - from) / n as f32;
            let (a, b) = (from + long * i as f32, from + long * (i as f32 + 1.0));
            post(p, a + 0.05);
            let (lo, hi) = place(a + 0.1, b, 0.02);
            p.stands(lo, hi, y, Solid::Glass, GLASS);
        }
        if n > 0 {
            post(p, way[0] - 0.05);
        }
        // Over a way a beam, and glass again above it where the wall is tall.
        if way[1] > way[0] && y[1] - y[0] > 2.35 {
            let (lo, hi) = place(way[0], way[1], 0.06);
            cube(p, lo, hi, [y[0] + 2.25, y[0] + 2.35], FRAME);
            let (lo, hi) = place(way[0], way[1], 0.02);
            p.stands(lo, hi, [y[0] + 2.35, y[1]], Solid::Glass, GLASS);
        }
        from = way[1];
    }
}

/// Light that falls into a house at a place of one of its storeys, as through a hole high up.
fn light(home: &mut House, storey: u32, x: f32, z: f32) {
    let y = home.floor + storey as f32 * STOREY + 2.9;
    home.openings.push(Opening { storey, at: [x, y, z], out: 0.0, window: true, pane: None });
}

/// A seed of its own for a thing at a place.
fn seeded(at: [f32; 2]) -> u32 {
    (at[0] * 977.0 + at[1] * 61.0) as u32
}

/// One of the engine's things on a floor, turned by quarters. Within one of the houses it stands in the light of that house.
fn set(p: &mut Plan, what: Out, at: [f32; 2], floor: f32, quarter: u32) {
    let inside = |(lo, hi): Rect| (0..2).all(|k| at[k] > lo[k] && at[k] < hi[k]);
    let house = if floor < GROUND - 1.0 { Some(GARAGE) } else { [(CORE, BODY), (FURNITURE, FURNITURE_HOUSE), (TOOLS, TOOLS_HOUSE), (MARKET, MARKET_HOUSE)].into_iter().find(|h| inside(h.0)).map(|h| h.1) };
    let what = match house {
        Some(house) => Out::Within { what: Box::new(what), house, storey: u32::from(floor > ABOVE - 0.5 && house == BODY) },
        None => what,
    };
    p.things.push(what.stands(at, Some(floor), quarter));
}

/// One of the things of its own, in the light of a house. `quarter`: which way its front looks: 0 north, 1 west, 2 south, 3 east.
fn fit(p: &mut Plan, fit: Fit, house: u32, at: [f32; 2], floor: f32, quarter: u32) {
    // A sign high up on the ground floor is still of the ground floor.
    let storey = u32::from(floor > GROUND + 2.9 && house == BODY);
    p.things.push(Out::Galleria(Piece { fit, house, storey, climbs: false }).stands(at, Some(floor), quarter));
}

/// The same, seen from the gallery as well as from below it.
fn tall_fit(p: &mut Plan, fit: Fit, at: [f32; 2], floor: f32, quarter: u32) {
    p.things.push(Out::Galleria(Piece { fit, house: BODY, storey: 0, climbs: true }).stands(at, Some(floor), quarter));
}

/// A tube under the ceiling of the storey whose floor is at `floor`; one that does not burn hangs there all the same.
fn hang(p: &mut Plan, x: f32, floor: f32, z: f32, along_x: bool, burns: bool) {
    p.lamps.push(Hangs { at: [x, floor + HIGH - 0.1, z], tube: true, along_x, burns });
}

/// A plate that ends the blocks of a house, and the house among the others.
fn covered(p: &mut Plan, home: House, (lo, hi): Rect, y: [f32; 2]) {
    p.solid(lo, hi, y, Solid::Roof);
    p.houses.push(home);
}

/// A house of one of the stores, its holes given by side and place along the wall: north is side 0, east 1, south 2, west 3.
fn shell(p: &mut Plan, (lo, hi): Rect, storeys: u32, gaps: &[(u32, usize, Gap)]) -> House {
    p.walls(&Room { lo, hi, floor: GROUND, storeys, works: Works::Dim, gaps })
}

/// A hole as high as a storey.
fn wide(a: f32, b: f32) -> Gap {
    Gap::Hole(a, b, 0.0, HIGH)
}

/// A car that was left, each with a body and a colour of its own, most whole and some wrecked. `k`: the axis along which it is long. `back`: which end
/// is its rear.
fn car(p: &mut Plan, at: [f32; 2], k: usize, back: f32, floor: f32) {
    let seed = seeded(at);
    let body = [Body::Hatchback, Body::Saloon, Body::Estate, Body::Saloon, Body::Hatchback, Body::Pickup, Body::Van, Body::Minibus][(seed % 8) as usize];
    let state = if seed % 9 == 4 { State::Wrecked } else { State::Whole };
    let quarter = [[2, 0], [3, 1]][k][usize::from(back < 0.0)];
    set(p, Out::Car { body, c: car_colour(seed), state, seed }, at, floor, quarter);
}

fn lamp_post(p: &mut Plan, at: [f32; 2]) {
    stack(p, [at[0] - 0.22, at[0] + 0.22], [at[1] - 0.22, at[1] + 0.22], GROUND, 0.35, CONCRETE);
    p.things.push(Out::Lamp { high: 7.0 }.stands(at, Some(GROUND), 0));
    // The island about its foot, where only dry shrubs are left.
    let island = Piece { fit: Fit::Planter { seed: (at[0] * 7.0 + at[1]) as u32 }, house: NOWHERE, storey: 0, climbs: false };
    p.things.push(Out::Galleria(island).stands([at[0] + 1.1, at[1]], Some(GROUND), 0));
}

/// A shelter for trolleys, and some of them left in and about it.
fn trolleys(p: &mut Plan, x: f32, z: f32, dice: &mut Rng) {
    set(p, Out::TrolleyShelter { seed: seeded([x, z]) }, [x + 2.5, z + 1.0], GROUND, 0);
    for (dx, dz) in [(5.2, 0.6), (5.9, 1.4)] {
        let seed = dice.below(100_000);
        p.things.push(Out::Trolley { seed }.leans([x + dx, z + dz], Some(GROUND), dice.range_f32(-1.5, 1.5)));
    }
}

/// A raised dock along a back wall with its roller doors, its bumpers and a roof over it.
fn dock(p: &mut Plan, x: [f32; 2], z: f32, doors: &[f32]) {
    slab(p, [x[0], z], [x[1], z + 3.0], [GROUND, GROUND + 0.45], CONCRETE);
    p.stands([x[0], z], [x[1], z + 3.4], [GROUND + 3.0, GROUND + 3.14], Solid::Roof, METAL);
    for &at in doors {
        stack(p, [at - 1.4, at + 1.4], [z, z + 0.06], GROUND + 0.45, 2.3, [120.0, 124.0, 128.0]);
        for n in 0..5 {
            cube(p, [at - 1.4, z + 0.06], [at + 1.4, z + 0.08], [GROUND + 0.8 + 0.4 * n as f32, GROUND + 0.86 + 0.4 * n as f32], FRAME);
        }
        for side in [at - 1.9, at + 1.7] {
            stack(p, [side, side + 0.2], [z + 3.0, z + 3.12], GROUND, 0.6, DARK);
        }
    }
}

/// A high rack along x (`k` 0) or z: uprights, boards and what is left on them.
fn rack(p: &mut Plan, dice: &mut Rng, k: usize, off: f32, run: [f32; 2], paint: C, goods: &[C]) {
    let place = |a: f32, b: f32, half: f32| {
        let (mut lo, mut hi) = ([off - half; 2], [off + half; 2]);
        (lo[k], hi[k]) = (a, b);
        (lo, hi)
    };
    let n = ((run[1] - run[0]) / 2.8).round().max(1.0) as usize;
    let long = (run[1] - run[0]) / n as f32;
    for i in 0..=n {
        let at = run[0] + long * i as f32;
        let (lo, hi) = place(at - 0.06, at + 0.06, 0.55);
        cube(p, lo, hi, [GROUND, GROUND + 4.0], paint);
    }
    for up in [0.15, 1.45, 2.75] {
        let (lo, hi) = place(run[0] + 0.06, run[1] - 0.06, 0.5);
        cube(p, lo, hi, [GROUND + up - 0.1, GROUND + up], ORANGE.map(|v| v * 0.8));
        for i in 0..n {
            if dice.below(5) == 0 {
                continue;
            }
            let a = run[0] + long * i as f32 + 0.15 + dice.range_f32(0.0, 0.25);
            let b = a + long * dice.range_f32(0.55, 0.78);
            let (lo, hi) = place(a, b.min(run[0] + long * (i + 1) as f32 - 0.1), 0.42);
            cube(p, lo, hi, [GROUND + up, GROUND + up + dice.range_f32(0.55, 1.05)], goods[dice.below(goods.len() as u32) as usize]);
        }
    }
}

/// A checkout with its belt and till.
fn till(p: &mut Plan, x: f32, z: f32, floor: f32, house: u32) {
    fit(p, Fit::Till, house, [x, z], floor, 0);
}

/// A table of a food court with its chairs, some of them gone.
fn dining(p: &mut Plan, dice: &mut Rng, x: f32, z: f32, floor: f32) {
    stack(p, [x - 0.07, x + 0.07], [z - 0.07, z + 0.07], floor, 0.72, METAL);
    stack(p, [x - 0.5, x + 0.5], [z - 0.5, z + 0.5], floor + 0.72, 0.05, WHITE);
    let c = GOODS[dice.below(3) as usize];
    for (dx, dz) in [(-0.85f32, 0.0f32), (0.85, 0.0), (0.0, -0.85), (0.0, 0.85)] {
        if dice.below(4) == 0 {
            continue;
        }
        stack(p, [x + dx - 0.22, x + dx + 0.22], [z + dz - 0.22, z + dz + 0.22], floor + 0.38, 0.08, c);
        stack(p, [x + dx - 0.05, x + dx + 0.05], [z + dz - 0.05, z + dz + 0.05], floor, 0.38, DARK);
        let (bx, bz) = (x + dx * 1.22, z + dz * 1.22);
        let half = if dx == 0.0 { [0.22, 0.03] } else { [0.03, 0.22] };
        stack(p, [bx - half[0], bx + half[0]], [bz - half[1], bz + half[1]], floor + 0.46, 0.42, c);
    }
}

/// What a shop sells, the colour of its board, and what kind of room it is to whoever searches it.
const SHOPS: [(Trade, C, Use); 15] = [
    (Trade::Clothes, [128.0, 58.0, 98.0], Use::Lockers), (Trade::Electronics, [48.0, 76.0, 124.0], Use::Office), (Trade::Chemist, [48.0, 118.0, 92.0], Use::FirstAid), (Trade::Cafe, [106.0, 68.0, 46.0], Use::Canteen),
    (Trade::Toys, [176.0, 116.0, 44.0], Use::Stores), (Trade::Clothes, [128.0, 58.0, 98.0], Use::Lockers), (Trade::Books, [58.0, 88.0, 56.0], Use::Office), (Trade::Shoes, [132.0, 78.0, 46.0], Use::Stores),
    (Trade::Sports, [152.0, 54.0, 48.0], Use::Lockers), (Trade::Electronics, [48.0, 76.0, 124.0], Use::Office), (Trade::Books, [58.0, 88.0, 56.0], Use::Office), (Trade::Chemist, [48.0, 118.0, 92.0], Use::FirstAid),
    (Trade::Shoes, [132.0, 78.0, 46.0], Use::Stores), (Trade::Cafe, [106.0, 68.0, 46.0], Use::Canteen), (Trade::Clothes, [128.0, 58.0, 98.0], Use::Lockers),
];
/// The shops of the body: from x to x, the row (south or north) and the floor. Those of a floor from west to east.
const UNITS: [([f32; 2], usize, f32); 15] = [
    ([66.0, 74.0], 0, GROUND), ([74.0, 82.0], 0, GROUND), ([98.0, 106.0], 0, GROUND), ([106.0, 114.0], 0, GROUND), ([74.0, 82.0], 1, GROUND), ([98.0, 106.0], 1, GROUND), ([106.0, 114.0], 1, GROUND),
    ([66.0, 74.0], 0, ABOVE), ([74.0, 82.0], 0, ABOVE), ([98.0, 106.0], 0, ABOVE), ([106.0, 114.0], 0, ABOVE), ([66.0, 74.0], 1, ABOVE), ([74.0, 82.0], 1, ABOVE), ([98.0, 106.0], 1, ABOVE), ([106.0, 114.0], 1, ABOVE),
];

/// One shop: a front of glass with its door, board and sign, sometimes a shutter that stopped half way down; inside, what belongs to its trade, half of
/// it gone and some on the floor, and something to search.
fn shop(p: &mut Plan, dice: &mut Rng, ([x0, x1], row, floor): ([f32; 2], usize, f32), (trade, board, what): (Trade, C, Use), lit: bool) {
    // From the front at the gallery to the outer wall.
    let (front, back, way) = if row == 0 { (84.0f32, 76.1f32, -1.0f32) } else { (108.0, 115.9, 1.0) };
    let between = |a: f32, b: f32| { let (a, b) = (front + way * a, front + way * b); [a.min(b), a.max(b)] };
    // Which way the front of a thing looks that is turned to the gallery.
    let out = if row == 0 { 0 } else { 2 };
    // A wall to each neighbour, built once: every shop builds the one to its west, and one with nobody east of it that one too.
    let alone = !UNITS.iter().any(|u| (u.0[0] - x1).abs() < 0.1 && u.1 == row && u.2 == floor);
    for (x, mine) in [(x0, true), (x1, alone)] {
        // At the ends of the body its own wall serves, and beside the locked shop the wall of that.
        let locked = row == 1 && floor < ABOVE && (x - JEWELLER.1[0]).abs() < 0.1;
        if mine && !locked && x > CORE.0[0] + 0.1 && x < CORE.1[0] - 0.1 {
            stack(p, [x - 0.08, x + 0.08], between(0.1, (back - front).abs()), floor, HIGH, PLASTER);
        }
    }
    let west = dice.below(2) == 0;
    let door = amid(if west { x0 + 1.9 } else { x1 - 1.9 });
    let mid = (x0 + x1) / 2.0;
    // Of every other front a pane is gone.
    let broken = (dice.below(2) == 0).then(|| if west { [door + 1.0, door + 3.0] } else { [door - 3.0, door - 1.0] });
    let mut ways = vec![[door - 0.85, door + 0.85]];
    ways.extend(broken);
    ways.sort_by(|a, b| a[0].total_cmp(&b[0]));
    glazed(p, 0, front, [x0 + 0.1, x1 - 0.1], [floor, floor + 2.45], &ways);
    if let Some([a, b]) = broken {
        fit(p, Fit::Shards { wide: b - a, seed: dice.below(100_000) }, BODY, [(a + b) / 2.0, front], floor, 0);
    }
    stack(p, [x0 + 0.1, x1 - 0.1], [front - 0.09, front + 0.09], floor + 2.45, HIGH - 2.45, PLASTER);
    stack(p, [x0 + 1.0, x1 - 1.0], between(-0.14, -0.09), floor + 2.5, 0.48, board);
    for x in [mid - 1.6, mid, mid + 1.6] {
        fit(p, Fit::Sign { trade, board, rods: 0.0 }, BODY, [x, front - way * 0.17], floor + 2.74, out);
    }
    // And one that sticks out into the gallery, to be seen along it.
    fit(p, Fit::Sign { trade, board, rods: 0.4 }, BODY, [x0 + 0.7, front - way * 0.75], floor + 2.32, 1);
    if dice.below(5) < 3 {
        // The shutter over the window beside the door.
        let x = if west { [door + 1.0, x1 - 0.15] } else { [x0 + 0.15, door - 1.0] };
        let low = dice.range_f32(0.9, 1.4);
        stack(p, x, between(-0.13, -0.08), floor + low, 2.45 - low, [108.0, 110.0, 112.0]);
        let mut y = low;
        while y < 2.3 {
            stack(p, x, between(-0.145, -0.13), floor + y, 0.05, FRAME);
            y += 0.28;
        }
    }
    hang(p, mid, floor, front + way * 3.6, true, lit);
    // The counter on the side away from the door.
    till(p, if west { x1 - 2.2 } else { x0 + 2.2 }, front + way * 2.2, floor, BODY);
    let seed = dice.below(100_000);
    for (n, x) in [x0 + 1.5, x1 - 1.5].into_iter().enumerate() {
        fit(p, Fit::Shelf { trade, seed: seed + n as u32 }, BODY, [x, back - way * 0.27], floor, out);
    }
    // Both side walls carry something along all their length, and before one stands another unit.
    for (x, quarter, n) in [(x0 + 0.11, 3, 7), (x1 - 0.11, 1, 8)] {
        fit(p, Fit::ShopWall { trade, seed: seed + n }, BODY, [x, front + way * 4.0], floor, quarter);
    }
    let (side, quarter) = if west { (x0 + 0.5, 3) } else { (x1 - 0.5, 1) };
    fit(p, Fit::Shelf { trade, seed: seed + 2 }, BODY, [side, front + way * 5.4], floor, quarter);
    let middle = mid + dice.range_f32(-0.4, 0.4);
    let depth = |d: f32| front + way * d;
    match trade {
        Trade::Clothes | Trade::Sports => {
            fit(p, Fit::ClothesRail { seed }, BODY, [middle - 0.4, depth(4.3)], floor, 0);
            if trade == Trade::Clothes {
                fit(p, Fit::ClothesRail { seed: seed + 1 }, BODY, [middle + 0.4, depth(5.7)], floor, 0);
                for (n, dx) in [-0.5, 0.35].into_iter().enumerate() {
                    let x = if west { x1 - 2.0 } else { x0 + 2.0 };
                    fit(p, Fit::Mannequin { dress: GOODS[(seed as usize + n) % 6] }, BODY, [x + dx, depth(0.75)], floor, out);
                }
            } else {
                fit(p, Fit::Shelf { trade, seed: seed + 3 }, BODY, [middle + 0.5, depth(5.6)], floor, out);
            }
        }
        Trade::Cafe => {
            for (n, (dx, d)) in [(-1.6, 4.4), (1.4, 5.2)].into_iter().enumerate() {
                dining(p, dice, mid + dx + 0.1 * n as f32, depth(d), floor);
            }
        }
        Trade::Shoes => {
            bench(p, middle, depth(4.2), floor);
            fit(p, Fit::Shelf { trade, seed: seed + 3 }, BODY, [middle, depth(5.6)], floor, out);
        }
        Trade::Books | Trade::Electronics => {
            fit(p, Fit::Shelf { trade, seed: seed + 3 }, BODY, [middle - 0.6, depth(4.4)], floor, out);
            fit(p, Fit::Toppled { trade, seed: seed + 4 }, BODY, [middle + 0.7, depth(5.6)], floor, out);
        }
        Trade::Chemist | Trade::Toys => {
            for (n, d) in [4.2, 5.8].into_iter().enumerate() {
                fit(p, Fit::Shelf { trade, seed: seed + 3 + n as u32 }, BODY, [middle, depth(d)], floor, out);
            }
        }
    }
    fit(p, Fit::Strewn { trade, seed: seed + 5 }, BODY, [middle + if west { 0.6 } else { -0.6 }, depth(2.9)], floor, 0);
    p.chest(what.furniture(), [mid, back], if row == 0 { 0 } else { 2 }, floor, what);
    p.floors.push(([x0 + dice.range_f32(1.4, 6.6), floor, depth(3.4)], what));
    p.rooms.push((what, Area { lo: [x0, front.min(back)], hi: [x1, front.max(back)], y: floor }));
}

/// The body: the shops round the atrium, the gallery above, the bridges and escalators, and what stands in the atrium.
fn body(p: &mut Plan, dice: &mut Rng) {
    let mut kinds = SHOPS;
    for i in (1..kinds.len()).rev() {
        kinds.swap(i, dice.below(i as u32 + 1) as usize);
    }
    for (n, (unit, kind)) in UNITS.into_iter().zip(kinds).enumerate() {
        // Some were left lit; most are dark.
        shop(p, dice, unit, kind, [0, 2, 5, 8, 10, 13].contains(&n));
    }
    let ([ax0, az0], [ax1, az1]) = ATRIUM;
    // Escalators: two at the southern edge that climb southwards, two at the northern; their steps stopped, dark, the edges still yellow.
    for (x, foot, way) in [(79.7, az0 + RUN, -1.0f32), (81.7, az0 + RUN, -1.0), (97.4, az1 - RUN, 1.0), (99.4, az1 - RUN, 1.0)] {
        p.flight([x, foot], 1, way, 0.7, GROUND, Some([58.0, 60.0, 64.0]));
        for side in [-0.78f32, 0.78] {
            // The side whose own x points inwards draws the grooves of the steps.
            let treads = if side * way < 0.0 { 1.42 } else { 0.0 };
            tall_fit(p, Fit::Escalator { rise: STOREY, run: RUN, treads }, [x + side, foot], GROUND, if way > 0.0 { 0 } else { 2 });
        }
        for n in 0..11 {
            let at = foot + way * 0.32 * n as f32;
            mark(p, [x - 0.66, x + 0.66], [at.min(at + way * 0.05), at.max(at + way * 0.05)], GROUND + STOREY * (n + 1) as f32 / 11.0, YELLOW);
        }
        // The plates one steps off and onto.
        for (at, floor) in [(foot - way * 0.9, GROUND), (foot + way * RUN + way * 0.05, ABOVE)] {
            let (a, b) = (at, at + way * 0.85);
            mark(p, [x - 0.7, x + 0.7], [a.min(b), a.max(b)], floor, STEELWORK);
            for k in 1..5 {
                let z = a.min(b) + 0.17 * k as f32;
                mark(p, [x - 0.62, x + 0.62], [z, z + 0.025], floor + 0.012, DARK);
            }
        }
    }
    // Two bridges, and rails all round but where one steps onto a bridge or an escalator.
    for x in [86.0, 93.0] {
        slab(p, [x, az0], [x + 2.4, az1], [ABOVE - 0.16, ABOVE], PAVING);
        balustrade(p, [x + 0.05, az0], [x + 0.05, az1], ABOVE);
        balustrade(p, [x + 2.35, az0], [x + 2.35, az1], ABOVE);
        cube(p, [x - 0.05, az0], [x, az1], [ABOVE - 0.42, ABOVE - 0.02], PLUM);
        cube(p, [x + 2.4, az0], [x + 2.45, az1], [ABOVE - 0.42, ABOVE - 0.02], PLUM);
    }
    for (z, ways) in [(az0 - 0.06, [[78.9, 82.5], [86.0, 88.4], [93.0, 95.4]]), (az1 + 0.06, [[86.0, 88.4], [93.0, 95.4], [96.6, 100.2]])] {
        let mut from = ax0;
        for [a, b] in ways.into_iter().chain([[ax1, ax1]]) {
            balustrade(p, [from, z], [a, z], ABOVE);
            from = b;
        }
    }
    balustrade(p, [ax0 - 0.06, az0], [ax0 - 0.06, az1], ABOVE);
    balustrade(p, [ax1 + 0.06, az0], [ax1 + 0.06, az1], ABOVE);
    // The edge of the gallery, seen from below, and columns through both floors.
    for (lo, hi) in [([ax0, az0 - 0.04], [ax1, az0]), ([ax0, az1], [ax1, az1 + 0.04]), ([ax0 - 0.04, az0], [ax0, az1]), ([ax1, az0], [ax1 + 0.04, az1])] {
        cube(p, lo, hi, [ABOVE - 0.5, ABOVE - SLAB], STONE);
    }
    for x in [73.6, 84.0, 91.0, 106.4] {
        for z in [az0 - 0.4, az1 + 0.4] {
            fit(p, Fit::Pillar { high: HIGH, band: PLUM }, BODY, [x, z], GROUND, 0);
            fit(p, Fit::Pillar { high: HIGH, band: ORANGE }, BODY, [x, z], ABOVE, 0);
        }
    }
    for (lo, hi) in [([ax0, az0 - 0.06], [ax1, az0 - 0.04]), ([ax0, az1 + 0.04], [ax1, az1 + 0.06])] {
        cube(p, lo, hi, [ABOVE - 0.42, ABOVE - 0.28], PLUM);
    }
    // The one thing everybody remembers: a dry fountain with blades of brass between the bridges, and a planter gone dry at each end.
    let (fx, fz) = (90.7, 96.0);
    tall_fit(p, Fit::Fountain, [fx, fz], GROUND, 0);
    slab(p, [fx - 1.6, fz - 1.6], [fx + 1.6, fz + 1.6], [GROUND, GROUND + 0.04], WATER);
    for (n, x) in [76.5, 103.5].into_iter().enumerate() {
        for z in [94.6, 97.4] {
            fit(p, Fit::Planter { seed: n as u32 * 7 + z as u32 }, BODY, [x, z], GROUND, 0);
        }
    }
    // Benches, a stall that sold something, and the tables of the food court on the eastern gallery and below.
    for (x, z) in [(80.0, 95.0), (80.0, 97.6), (100.0, 95.0), (86.5, 91.6), (94.5, 100.6)] {
        stack(p, [x - 0.9, x + 0.9], [z - 0.22, z + 0.22], GROUND + 0.38, 0.08, WOOD);
        for dx in [-0.75, 0.65] {
            stack(p, [x + dx, x + dx + 0.1], [z - 0.2, z + 0.2], GROUND, 0.38, DARK);
        }
    }
    let stall = [84.0 + dice.range_f32(-0.5, 0.5), 97.5];
    stack(p, [stall[0] - 1.2, stall[0] + 1.2], [stall[1] - 0.9, stall[1] + 0.9], GROUND, 1.05, ORANGE);
    for dx in [-1.15, 1.07] {
        stack(p, [stall[0] + dx, stall[0] + dx + 0.08], [stall[1] - 0.85, stall[1] - 0.77], GROUND + 1.05, 1.25, METAL);
    }
    p.stands([stall[0] - 1.4, stall[1] - 1.1], [stall[0] + 1.4, stall[1] + 1.1], [GROUND + 2.3, GROUND + 2.46], Solid::Roof, PLUM);
    for (x, z, floor) in [(108.5, 92.0, ABOVE), (111.3, 95.5, ABOVE), (108.5, 99.0, ABOVE), (110.6, 88.6, ABOVE), (108.2, 105.0, ABOVE), (70.0, 93.0, GROUND), (71.0, 99.5, GROUND), (101.0, 98.0, GROUND)] {
        let (dx, dz) = (dice.range_f32(-0.3, 0.3), dice.range_f32(-0.3, 0.3));
        dining(p, dice, x + dx, z + dz, floor);
    }
    // The counters that served the food, against the eastern wall of the gallery, with their boards.
    for (z, c) in [(89.0, ORANGE), (101.0, LEAF)] {
        stack(p, [112.4, 113.1], [z - 1.4, z + 1.4], ABOVE, 1.05, c);
        stack(p, [113.75, 113.9], [z - 1.4, z + 1.4], ABOVE + 1.9, 0.7, c);
    }
    // The flights have rails round their holes on the floor above them.
    for (rect, floor) in [(UP[0], ABOVE), (UP[1], ABOVE), (DOWN[0], GROUND), (DOWN[1], GROUND)] {
        let (lo, hi) = rect;
        balustrade(p, [lo[0] - 0.05, lo[1]], [lo[0] - 0.05, hi[1]], floor);
        balustrade(p, [hi[0] + 0.05, lo[1]], [hi[0] + 0.05, hi[1]], floor);
        balustrade(p, [lo[0], lo[1] - 0.05], [hi[0], lo[1] - 0.05], floor);
    }
    // The skylight: bars across its strips, its frames on the roof, and the machines that cooled the house.
    let mut x = 76.0;
    while x < 105.0 {
        p.stands([x, 91.0], [x + 0.14, 101.0], [TOP - SLAB - 0.08, TOP - SLAB], Solid::Roof, FRAME);
        x += 2.9;
    }
    for z in [90.9, 101.0] {
        stack(p, [75.0, 105.0], [z, z + 0.1], TOP, 0.4, METAL);
    }
    for _ in 0..9 {
        let (x, z) = (dice.range_f32(68.0, 108.0), if dice.below(2) == 0 { dice.range_f32(78.0, 86.0) } else { dice.range_f32(105.0, 112.0) });
        let (long, high) = (dice.range_f32(1.6, 3.4), dice.range_f32(0.7, 1.6));
        stack(p, [x, x + long], [z, z + 1.8], TOP, high, METAL);
        stack(p, [x + 0.3, x + 0.9], [z + 0.3, z + 0.9], TOP + high, 0.5, DARK);
    }
    // What is to be searched and what was left on the floor of the atrium and the galleries.
    p.chest(Chest::Crate, [78.0 + dice.range_f32(-1.0, 1.0), 101.9], 2, GROUND, Use::Hall);
    p.chest(Chest::Crate, [102.0, 90.1], 0, GROUND, Use::Hall);
    p.chest(Chest::Cabinet, [CORE.0[0] + 0.1, 101.0], 1, ABOVE, Use::Office);
    p.chest(Chest::Cabinet, [90.0, CORE.0[1] + 0.1], 0, ABOVE, Use::Office);
    p.chest(Chest::Locker, [86.0, CORE.0[1] + 0.1], 0, ABOVE, Use::Lockers);
    for (x, floor, z) in [(77.0, GROUND, 87.0), (103.0, GROUND, 105.0), (82.0, GROUND, 93.5), (99.0, ABOVE, 87.0), (70.0, ABOVE, 104.0), (108.0, ABOVE, 96.5)] {
        p.floors.push(([x + dice.range_f32(-1.0, 1.0), floor, z], Use::Hall));
    }
    // The lounge over the entrance, behind its glass: sofas left where they stood.
    for x in [85.5, 91.0] {
        stack(p, [x, x + 2.6], [80.0, 80.9], ABOVE, 0.45, [110.0, 74.0, 66.0]);
        stack(p, [x, x + 2.6], [79.75, 80.0], ABOVE, 0.9, [96.0, 62.0, 56.0]);
        stack(p, [x + 0.6, x + 1.8], [82.0, 82.7], ABOVE, 0.4, WOOD);
    }
}

/// The locked shop: glittering counters, cases along the walls.
fn jeweller(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = JEWELLER;
    for x in [68.2, 70.4] {
        p.chest(Chest::Cabinet, [x, hi[1] - 0.1], 2, GROUND, Use::Strongroom);
    }
    p.chest(Chest::Cabinet, [lo[0] + 0.1, 113.0], 1, GROUND, Use::Strongroom);
    p.chest(Chest::Locker, [72.8, hi[1] - 0.1], 2, GROUND, Use::Strongroom);
    for x in [68.2, 70.6] {
        stack(p, [x, x + 1.5], [111.0, 111.7], GROUND, 0.85, [60.0, 40.0, 50.0]);
        p.stands([x + 0.05, 111.05], [x + 1.45, 111.65], [GROUND + 0.85, GROUND + 1.1], Solid::Glass, WHITE);
        for n in 0..3 {
            stack(p, [x + 0.2 + 0.4 * n as f32, x + 0.4 + 0.4 * n as f32], [111.25, 111.45], GROUND + 0.86, 0.1 + 0.05 * dice.below(3) as f32, GOLD);
        }
    }
    // Its board, gold on plum, over its door to the gallery.
    stack(p, [67.6, 72.8], [lo[1] - 0.2, lo[1] - 0.12], GROUND + 2.45, 0.5, PLUM);
    stack(p, [69.0, 71.4], [lo[1] - 0.24, lo[1] - 0.2], GROUND + 2.55, 0.3, GOLD);
    for x in [68.0, 72.4] {
        p.floors.push(([x, GROUND, 109.4], Use::Strongroom));
    }
    p.rooms.push((Use::Strongroom, Area { lo, hi, y: GROUND }));
}

/// The store of furniture: made-up rooms in the front, high racks of flat packs in the back.
fn furniture(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = FURNITURE;
    // The made-up rooms, west and east of the way in: two walls to the shoulder, a rug, and their things.
    let mut kinds = [0, 1, 2, 3];
    for i in (1..4).rev() {
        kinds.swap(i, dice.below(i as u32 + 1) as usize);
    }
    for (&(wall, z, way), kind) in [(32.1f32, 77.6f32, 1.0f32), (32.1, 86.4, 1.0), (59.9, 77.6, -1.0), (59.9, 86.4, -1.0)].iter().zip(kinds) {
        let x = |a: f32, b: f32| { let (a, b) = (wall + way * a, wall + way * b); [a.min(b), a.max(b)] };
        let paint = [[150.0, 164.0, 160.0], [180.0, 156.0, 130.0], [140.0, 150.0, 172.0], [172.0, 170.0, 138.0]][kind];
        stack(p, x(0.0, 7.0), [z - 0.1, z], GROUND, 2.1, paint);
        stack(p, x(6.9, 7.0), [z, z + 2.2], GROUND, 2.1, paint);
        mark(p, x(0.8, 5.6), [z + 1.2, z + 6.0], GROUND, GOODS[(kind + 1) % 5]);
        let c = GOODS[dice.below(5) as usize].map(|v| v * 0.85);
        match kind {
            // A bedroom: bed, pillows, wardrobe, night table.
            0 => {
                stack(p, x(1.4, 3.8), [z + 0.2, z + 2.4], GROUND, 0.45, WOOD);
                stack(p, x(1.5, 3.7), [z + 0.7, z + 2.45], GROUND + 0.45, 0.16, c);
                stack(p, x(1.7, 3.5), [z + 0.25, z + 0.65], GROUND + 0.45, 0.22, WHITE);
                stack(p, x(1.4, 3.8), [z + 0.02, z + 0.2], GROUND, 1.1, WOOD);
                stack(p, x(4.6, 6.4), [z + 0.05, z + 0.7], GROUND, 2.0, WOOD.map(|v| v * 1.15));
                stack(p, x(0.4, 1.0), [z + 0.2, z + 0.8], GROUND, 0.55, WOOD);
            }
            // A living room: sofa with arms, low table, a screen on a bench.
            1 => {
                stack(p, x(1.2, 4.0), [z + 0.3, z + 1.2], GROUND, 0.45, c);
                stack(p, x(1.2, 4.0), [z + 0.05, z + 0.3], GROUND, 0.95, c.map(|v| v * 0.85));
                for a in [0.9, 4.0] {
                    stack(p, x(a, a + 0.3), [z + 0.1, z + 1.2], GROUND, 0.65, c.map(|v| v * 0.75));
                }
                stack(p, x(2.0, 3.2), [z + 2.2, z + 2.9], GROUND, 0.4, WOOD);
                stack(p, x(1.6, 3.6), [z + 5.6, z + 6.1], GROUND, 0.5, DARK);
                stack(p, x(1.9, 3.3), [z + 5.8, z + 5.9], GROUND + 0.5, 0.8, [24.0, 28.0, 34.0]);
            }
            // A dining room: table, chairs, a sideboard with things on it.
            2 => {
                dining(p, dice, wall + way * 2.6, z + 3.2, GROUND);
                stack(p, x(0.6, 3.4), [z + 0.05, z + 0.55], GROUND, 0.9, WOOD);
                for a in [0.9, 1.8, 2.7] {
                    stack(p, x(a, a + 0.3), [z + 0.15, z + 0.45], GROUND + 0.9, dice.range_f32(0.15, 0.4), GOODS[dice.below(6) as usize]);
                }
            }
            // A study: desk, chair, bookcase.
            _ => {
                stack(p, x(1.4, 3.0), [z + 0.15, z + 0.85], GROUND + 0.72, 0.05, WOOD);
                stack(p, x(1.45, 1.55), [z + 0.2, z + 0.8], GROUND, 0.72, DARK);
                stack(p, x(2.85, 2.95), [z + 0.2, z + 0.8], GROUND, 0.72, DARK);
                stack(p, x(1.9, 2.5), [z + 1.2, z + 1.7], GROUND, 0.5, DARK);
                stack(p, x(4.4, 6.2), [z + 0.05, z + 0.4], GROUND, 2.0, WOOD);
                for (a, up) in [(4.55, 0.5), (5.2, 0.5), (4.7, 1.1), (5.5, 1.5)] {
                    stack(p, x(a, a + 0.45), [z + 0.4, z + 0.46], GROUND + up, 0.35, GOODS[dice.below(6) as usize]);
                }
            }
        }
        p.chest(Chest::Cabinet, [if way > 0.0 { lo[0] + 0.1 } else { hi[0] - 0.1 }, z + 4.4], if way > 0.0 { 1 } else { 3 }, GROUND, Use::Stores);
    }
    for x in [41.0, 51.0] {
        till(p, x, 80.6, GROUND, FURNITURE_HOUSE);
    }
    // The warehouse: rows of racks from side to side with a way through their middle.
    for z in [98.0, 102.6, 107.2] {
        for run in [[34.2, 44.8], [47.6, 57.8]] {
            let off = z + dice.range_f32(-0.2, 0.2);
            rack(p, dice, 0, off, run, BLUE, &CARTON);
        }
    }
    // Pallets of packs left in the aisles.
    for (x, z) in [(38.0, 111.0), (53.0, 100.3), (41.0, 104.9), (56.0, 110.8)] {
        let x = x + dice.range_f32(-1.5, 1.5);
        pallet(p, dice, x, z, GROUND);
    }
    p.chest(Chest::Crate, [36.0, hi[1] - 0.1], 2, GROUND, Use::Stores);
    p.chest(Chest::Crate, [52.0, hi[1] - 0.1], 2, GROUND, Use::Stores);
    p.chest(Chest::Crate, [lo[0] + 0.1, 104.9], 1, GROUND, Use::Stores);
    p.chest(Chest::Locker, [hi[0] - 0.1, 104.9], 3, GROUND, Use::Lockers);
    p.chest(Chest::Tools, [hi[0] - 0.1, 111.0], 3, GROUND, Use::Workshop);
    for (x, z) in [(46.0, 84.0), (46.0, 94.5), (37.0, 100.3), (55.0, 104.9), (46.0, 110.5)] {
        p.floors.push(([x + dice.range_f32(-1.0, 1.0), GROUND, z], Use::Stores));
    }
    p.rooms.push((Use::Stores, Area { lo, hi, y: GROUND }));
}

/// The store of tools: racks to four metres, timber, pipes, benches and a small lifting truck.
fn tools(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = TOOLS;
    for x in [125.0, 129.8, 136.2, 141.0] {
        for run in [[100.4, 108.6], [110.8, 117.0]] {
            let off = x + dice.range_f32(-0.2, 0.2);
            rack(p, dice, 1, off, run, [84.0, 88.0, 96.0], &[GOODS[0], GOODS[1], GOODS[2], CARTON[0], METAL]);
        }
    }
    // Timber in stacks of planks, and pipes on trestles.
    for x in [124.0, 128.5] {
        for n in 0..4 {
            let shift = dice.range_f32(-0.2, 0.2);
            stack(p, [x + shift, x + 2.4 + shift], [84.0, 85.3], GROUND + 0.28 * n as f32, 0.24, WOOD.map(|v| v * (1.0 + 0.1 * (n % 2) as f32)));
        }
    }
    for z in [88.4, 88.9, 89.4] {
        stack(p, [123.5, 130.5], [z, z + 0.24], GROUND + 0.7, 0.24, METAL);
    }
    for x in [124.0, 129.8] {
        stack(p, [x, x + 0.2], [88.2, 89.8], GROUND, 0.7, DARK);
    }
    // Paint in tins on a low stand, mowers, a workbench with its board of tools.
    stack(p, [134.0, 140.0], [85.0, 86.0], GROUND, 0.5, METAL);
    let mut x = 134.15;
    while x < 139.6 {
        for z in [85.1, 85.55] {
            stack(p, [x, x + 0.35], [z, z + 0.4], GROUND + 0.5, 0.4, GOODS[dice.below(6) as usize]);
        }
        x += 0.45;
    }
    for x in [134.5, 138.0] {
        stack(p, [x, x + 0.9], [90.0, 91.4], GROUND + 0.18, 0.32, LEAF);
        stack(p, [x + 0.25, x + 0.65], [90.3, 90.8], GROUND + 0.5, 0.3, DARK);
        stack(p, [x + 0.15, x + 0.75], [91.4, 91.5], GROUND + 0.5, 0.6, METAL);
    }
    stack(p, [145.0, 145.9], [84.0, 88.0], GROUND, 0.88, WOOD);
    stack(p, [145.8, 145.9], [84.0, 88.0], GROUND + 1.2, 0.9, [120.0, 96.0, 70.0]);
    for z in [84.4, 85.2, 86.1, 87.0] {
        stack(p, [145.74, 145.8], [z, z + 0.3], GROUND + 1.4, dice.range_f32(0.2, 0.55), DARK);
    }
    // The lifting truck where it was left.
    let at = [132.9, 96.0 + dice.range_f32(-1.0, 1.0)];
    set(p, Out::ForkLift { c: YELLOW, seed: seeded(at) }, at, GROUND, 1);
    for x in [126.0, 139.0] {
        till(p, x, 82.8, GROUND, TOOLS_HOUSE);
    }
    for (x, z, side) in [(hi[0], 93.0, 3), (hi[0], 106.0, 3), (lo[0], 104.0, 1), (lo[0], 88.0, 1)] {
        p.chest(Chest::Tools, [if side == 1 { x + 0.1 } else { x - 0.1 }, z], side, GROUND, Use::Workshop);
    }
    p.chest(Chest::Crate, [128.0, hi[1] - 0.1], 2, GROUND, Use::Workshop);
    p.chest(Chest::Crate, [143.0, hi[1] - 0.1], 2, GROUND, Use::Stores);
    p.chest(Chest::Locker, [lo[0] + 0.1, 116.0], 1, GROUND, Use::Lockers);
    for (x, z) in [(127.4, 104.0), (133.0, 112.0), (138.6, 103.0), (143.5, 98.0), (136.0, 93.0)] {
        p.floors.push(([x, GROUND, z + dice.range_f32(-1.5, 1.5)], Use::Workshop));
    }
    p.rooms.push((Use::Workshop, Area { lo, hi, y: GROUND }));
}

/// The market of food: low shelves in rows, cold counters along the back, tills before the way in.
fn market(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = MARKET;
    for (n, x) in [74.0, 77.6, 81.2, 84.8, 92.4, 96.0, 99.6].into_iter().enumerate() {
        // Units back to back in a row, with a board over it that shows the way to the bread.
        for k in 0..4 {
            let (z, seed) = (129.3 + 1.82 * k as f32, dice.below(100_000));
            let trade = if n % 3 == 1 { Trade::Chemist } else { Trade::Cafe };
            fit(p, Fit::Shelf { trade, seed }, MARKET_HOUSE, [x - 0.23, z], GROUND, 1);
            fit(p, Fit::Shelf { trade, seed: seed + 1 }, MARKET_HOUSE, [x + 0.23, z], GROUND, 3);
        }
        stack(p, [x - 0.5, x + 0.5], [132.2, 132.3], GROUND + 2.25, 0.3, LEAF);
    }
    for x in [75.5, 80.5, 97.5, 102.5] {
        till(p, x, 124.8, GROUND, MARKET_HOUSE);
    }
    // Cold counters along the back.
    for (x, long) in [(86.5, 7.0), (96.0, 10.0)] {
        let seed = dice.below(100_000);
        fit(p, Fit::Cooler { long, seed }, MARKET_HOUSE, [x, 140.0], GROUND, 2);
    }
    // Standing coolers with glass doors in the north-west, and stands of fruit gone bad in the east.
    for n in 0..4 {
        let x = 70.6 + 1.5 * n as f32;
        stack(p, [x, x + 1.4], [141.1, 141.9], GROUND, 2.1, METAL);
        p.stands([x + 0.1, 141.04], [x + 1.3, 141.09], [GROUND + 0.4, GROUND + 1.95], Solid::Glass, WHITE);
    }
    for z in [128.6, 132.0, 135.4] {
        let x = 104.2;
        stack(p, [x - 1.2, x + 1.2], [z - 0.7, z + 0.7], GROUND, 0.75, WOOD);
        for (n, c) in [[110.0, 96.0, 44.0], [120.0, 60.0, 40.0], [86.0, 100.0, 48.0]].into_iter().enumerate() {
            stack(p, [x - 1.1 + 0.75 * n as f32, x - 0.45 + 0.75 * n as f32], [z - 0.6, z + 0.6], GROUND + 0.75, dice.range_f32(0.06, 0.26), c);
        }
    }
    for x in [72.0, 88.6, 105.8] {
        let z = 126.5 + dice.range_f32(-0.5, 0.5);
        stack(p, [x - 0.6, x + 0.6], [z - 0.5, z + 0.5], GROUND, dice.range_f32(0.9, 1.5), CARTON[dice.below(3) as usize]);
    }
    p.chest(Chest::Cabinet, [lo[0] + 0.1, 128.0], 1, GROUND, Use::Canteen);
    p.chest(Chest::Cabinet, [lo[0] + 0.1, 137.0], 1, GROUND, Use::Canteen);
    p.chest(Chest::Crate, [hi[0] - 0.1, 127.0], 3, GROUND, Use::Canteen);
    p.chest(Chest::Crate, [hi[0] - 0.1, 138.0], 3, GROUND, Use::Stores);
    p.chest(Chest::Locker, [108.0, hi[1] - 0.1], 2, GROUND, Use::Lockers);
    for (x, z) in [(75.8, 132.0), (83.0, 130.0), (94.2, 134.0), (101.6, 130.0), (90.0, 124.0)] {
        p.floors.push(([x, GROUND, z + dice.range_f32(-2.0, 2.0)], Use::Canteen));
    }
    p.rooms.push((Use::Canteen, Area { lo, hi, y: GROUND }));
}

/// The garage under the body: columns, painted bays, cars that never left.
fn garage(p: &mut Plan, dice: &mut Rng) {
    for x in [74.0, 82.0, 90.0, 98.0, 106.0] {
        for z in [86.0, 96.0, 106.0] {
            stack(p, [x - 0.3, x + 0.3], [z - 0.3, z + 0.3], UNDER, HIGH, CONCRETE);
            stack(p, [x - 0.32, x + 0.32], [z - 0.32, z + 0.32], UNDER + 0.9, 0.35, YELLOW);
        }
    }
    // Rows of bays at the north wall, the south wall and down the middle.
    for (z, back) in [([110.4, 115.4], 1.0f32), ([76.6, 81.6], -1.0), ([89.0, 94.0], -1.0)] {
        let mut x = 72.4;
        while x < 99.0 {
            mark(p, [x, x + 0.12], z, UNDER, LINE);
            if x < 96.0 && dice.below(5) < 2 {
                car(p, [x + 1.4, (z[0] + z[1]) / 2.0], 1, back, UNDER);
            }
            x += 2.8;
        }
    }
    // Arrows on the floor from the ramp, and drums in a corner.
    for z in [80.0, 84.0, 98.0] {
        mark(p, [102.3, 102.7], [z, z + 1.8], UNDER, YELLOW);
        mark(p, [101.9, 103.1], [z + 1.8, z + 2.1], UNDER, YELLOW);
    }
    for (x, z) in [(67.6, 78.0), (68.5, 78.2), (67.8, 79.0), (111.6, 113.8), (112.4, 113.0)] {
        stack(p, [x - 0.3, x + 0.3], [z - 0.3, z + 0.3], UNDER, 0.95, [90.0, 104.0, 120.0]);
    }
    p.chest(Chest::Tools, [CORE.0[0] + 0.1, 92.0], 1, UNDER, Use::Passage);
    p.chest(Chest::Crate, [CORE.0[0] + 0.1, 100.0], 1, UNDER, Use::Passage);
    p.chest(Chest::Locker, [CORE.1[0] - 0.1, 94.0], 3, UNDER, Use::Passage);
    p.chest(Chest::Crate, [CORE.1[0] - 0.1, 103.0], 3, UNDER, Use::Passage);
    p.chest(Chest::Tools, [110.0, CORE.0[1] + 0.1], 0, UNDER, Use::Passage);
    for (x, z) in [(78.0, 101.0), (94.0, 99.0), (102.0, 111.0), (86.0, 108.6), (110.0, 96.0)] {
        p.floors.push(([x + dice.range_f32(-1.5, 1.5), UNDER, z], Use::Passage));
    }
    p.rooms.push((Use::Passage, Area { lo: CORE.0, hi: [89.0, CORE.1[1]], y: UNDER }));
}

/// The house of power in the north-east, and the transformers behind their fence.
fn power(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = POWER;
    for x in [152.2, 156.2] {
        set(p, Out::Transformer { seed: seeded([x, 147.2]) }, [x, 147.2], GROUND, 0);
    }
    for n in 0..4 {
        let x = 150.6 + 2.5 * n as f32;
        for z in [144.6, 149.8] {
            set(p, Out::ChainLink { gap: n == 1 && z < 147.0, seed: seeded([x, z]) }, [x, z], GROUND, 0);
        }
    }
    p.chest(Chest::Tools, [hi[0] - 0.1, 135.0], 3, GROUND, Use::Pumps);
    p.chest(Chest::Cabinet, [153.0, hi[1] - 0.1], 2, GROUND, Use::Pumps);
    p.chest(Chest::Locker, [lo[0] + 0.1, 139.5], 1, GROUND, Use::Pumps);
    stack(p, [156.0, 157.6], [137.0, 139.4], GROUND, 1.4, [74.0, 104.0, 98.0]);
    p.floors.push(([153.0 + dice.range_f32(-1.0, 1.0), GROUND, 136.0], Use::Pumps));
    p.rooms.push((Use::Pumps, Area { lo, hi, y: GROUND }));
    // A stack that tells the place from afar.
    stack(p, [156.4, 157.4], [133.0, 134.0], GROUND + STOREY, 5.0, [146.0, 92.0, 72.0]);
    stack(p, [156.3, 157.5], [132.9, 134.1], GROUND + STOREY + 4.4, 0.3, WHITE);
}

/// Car parks, the road round them, green strips, lamp posts, carts, the covered ways, the docks and the yard.
fn outdoors(p: &mut Plan, dice: &mut Rng) {
    // A road all round inside the wall, with a broken line down its middle and a kerb on its inner side, open every so often where one drives in.
    let mut at = 16.0;
    while at < 158.0 {
        for z in [12.9, 162.9] {
            mark(p, [at, at + 2.5], [z, z + 0.15], GROUND, LINE);
        }
        for x in [12.9, 162.9] {
            mark(p, [x, x + 0.15], [at, at + 2.5], GROUND, LINE);
        }
        at += 5.0;
    }
    let mut at = 20.0;
    while at < 150.0 {
        for z in [16.0, 159.8] {
            slab(p, [at, z], [at + 9.0, z + 0.2], [GROUND, GROUND + 0.12], KERB);
        }
        for x in [16.0, 159.8] {
            slab(p, [x, at], [x + 0.2, at + 9.0], [GROUND, GROUND + 0.12], KERB);
        }
        at += 14.0;
    }
    // The southern car park: rows of bays, two green strips with trees between.
    for (z, back) in [([20.0, 25.0], -1.0f32), ([31.4, 36.4], 1.0), ([36.4, 41.4], -1.0), ([51.0, 56.0], 1.0)] {
        let mut x = 22.0;
        while x < 154.0 {
            mark(p, [x, x + 0.12], z, GROUND, LINE);
            if x < 152.0 && dice.below(10) < 4 {
                let off = dice.range_f32(-0.15, 0.15);
                car(p, [x + 1.4 + off, (z[0] + z[1]) / 2.0 + off], 1, back, GROUND);
            }
            x += 2.8;
        }
    }
    for z in [[27.4, 29.4], [46.0, 48.2]] {
        for x in [[22.0, 78.0], [98.0, 152.0]] {
            for zz in [z[0] - 0.15, z[1]] {
                slab(p, [x[0], zz], [x[1], zz + 0.15], [GROUND, GROUND + 0.12], KERB);
            }
        }
    }
    for x in [36.0, 64.0, 112.0, 140.0] {
        for z in [24.0, 45.0, 59.0] {
            lamp_post(p, [x, z]);
        }
    }
    for (x, z) in [(36.0, 59.0), (112.0, 59.0), (36.0, 24.0), (112.0, 24.0)] {
        p.things.push(Out::Wire { from: [0.0, 6.2, 0.0], to: [28.0, 6.2, 0.0], sags: 0.7 }.stands([x, z], Some(GROUND), 0));
    }
    trolleys(p, 72.0, 58.0, dice);
    trolleys(p, 112.0, 52.0, dice);
    trolleys(p, 44.0, 68.0, dice);
    // A totem by the way in from the road: the boards of all four, one over the other.
    for x in [85.0, 94.8] {
        stack(p, [x, x + 0.3], [22.4, 22.7], GROUND, 7.4, FRAME);
    }
    for (n, c) in [PLUM, BLUE, ORANGE, LEAF].into_iter().enumerate() {
        let up = 1.1 * n as f32;
        stack(p, [85.3, 94.8], [22.45, 22.65], GROUND + 3.0 + up, 0.95, c);
        stack(p, [87.0 + n as f32 * 0.7, 91.0 + n as f32 * 0.4], [22.4, 22.45], GROUND + 3.35 + up, 0.28, WHITE);
    }
    // Cars left crooked on the way to the entrance, and two vans: cover between the rows and the house.
    for (x, z, k) in [(57.0, 62.0, 0), (126.0, 66.0, 0), (80.0, 63.0, 1), (140.0, 72.0, 1), (30.0, 64.0, 1), (92.0, 50.0, 0)] {
        car(p, [x + dice.range_f32(-2.0, 2.0), z], k, if dice.below(2) == 0 { 1.0 } else { -1.0 }, GROUND);
    }
    for x in [52.0, 120.0] {
        let seed = seeded([x, 71.5]);
        set(p, Out::Lorry { bed: Bed::Box, c: [150.0, 148.0, 140.0], state: State::Whole, seed }, [x + 2.5, 70.6], GROUND, 0);
    }
    // The side car parks, west of the furniture and east of the tools.
    for x in [[19.0, 24.0], [152.0, 157.0]] {
        let mut z = 64.0;
        while z < 127.0 {
            mark(p, x, [z, z + 0.12], GROUND, LINE);
            if z < 124.0 && dice.below(10) < 3 {
                car(p, [(x[0] + x[1]) / 2.0, z + 1.4], 0, if x[0] < 50.0 { -1.0 } else { 1.0 }, GROUND);
            }
            z += 2.8;
        }
        for z in [70.0, 96.0, 122.0] {
            lamp_post(p, [if x[0] < 50.0 { 26.5 } else { 149.5 }, z]);
        }
    }
    // The covered ways from the body to the three stores: a roof, low walls with glass over them, and a way out at each side.
    for (k, run, off) in [(0, [60.0, 66.0], [92.9, 99.1]), (0, [114.0, 120.0], [92.9, 99.1]), (1, [116.0, 122.0], [86.9, 94.1])] {
        let (mut lo, mut hi) = ([off[0] - 0.3; 2], [off[1] + 0.3; 2]);
        (lo[k], hi[k]) = (run[0] + 0.1, run[1] - 0.1);
        p.stands(lo, hi, [GROUND + 3.0, GROUND + 3.22], Solid::Roof, ROOF);
        for z in off {
            for end in [[run[0] + 0.1, run[0] + 1.6], [run[1] - 1.6, run[1] - 0.1]] {
                let (mut lo, mut hi) = ([z - 0.08; 2], [z + 0.08; 2]);
                (lo[k], hi[k]) = (end[0], end[1]);
                cube(p, lo, hi, [GROUND, GROUND + 0.9], STONE);
                glazed(p, k, z, end, [GROUND + 0.9, GROUND + 3.0], &[]);
            }
        }
    }
    // The docks behind the market and the furniture, and their trailers.
    dock(p, [73.0, 107.0], MARKET.1[1] + 0.12, &[84.5, 90.5, 100.5]);
    dock(p, [35.0, 57.0], FURNITURE.1[1] + 0.12, &[48.0]);
    for (x, z, c) in [(84.5, MARKET.1[1] + 3.3, WHITE), (100.5, MARKET.1[1] + 3.3, [142.0, 80.0, 62.0]), (48.0, FURNITURE.1[1] + 3.3, BLUE.map(|v| v * 1.3))] {
        let at = [x, z + 3.8 + dice.range_f32(0.0, 1.2)];
        set(p, Out::Lorry { bed: Bed::Box, c, state: State::Whole, seed: seeded(at) }, at, GROUND, 1);
    }
    // The yard behind the tools: containers, skips, pallets with bins beside them.
    for (x, z, c) in [(125.0, 129.2, [120.0, 72.0, 56.0]), (135.0, 137.2, [66.0, 100.0, 110.0])] {
        let x = x + dice.range_f32(-1.0, 1.0);
        set(p, Out::Container { long: false, c, open: dice.below(2) == 0, seed: seeded([x, z]) }, [x, z], GROUND, 0);
    }
    set(p, Out::Skip { c: [96.0, 104.0, 72.0], seed: 31 }, [139.5, 127.0], GROUND, 1);
    for (x, z) in [(124.0, 122.6), (143.0, 130.0), (62.0, 122.0), (62.0, 145.0), (114.0, 146.0), (28.0, 130.0), (42.0, 146.0), (138.0, 152.0), (92.0, 156.5), (22.0, 146.0)] {
        let at = [x + dice.range_f32(-1.5, 1.5), z + dice.range_f32(-1.0, 1.0)];
        set(p, Out::Pallets { n: 2 + dice.below(7), seed: seeded(at) }, at, GROUND, dice.below(4));
        let beside = [at[0] + 2.2, at[1]];
        let seed = seeded(beside);
        let what = match seed % 4 {
            0 => Out::Bin { what: Bin::Large, c: LEAF, seed },
            1 => Out::Crates { seed },
            2 => Out::CableDrum { seed },
            _ => Out::RubbishBags { seed },
        };
        set(p, what, beside, GROUND, 0);
    }
    for (x, z, side) in [(117.0, 126.0, 0), (66.0, 150.0, 0), (146.0, 146.0, 2), (31.0, 120.0, 1), (96.0, 60.0, 2)] {
        p.chest(Chest::Crate, [x, z], side, GROUND, Use::Hall);
    }
    for (x, z) in [(45.0, 26.0), (120.0, 44.0), (66.0, 49.5), (38.0, 140.0), (124.0, 143.0)] {
        p.floors.push(([x + dice.range_f32(-1.5, 1.5), GROUND, z], Use::Hall));
    }
}

/// A trolley where it was let go of; one that was thrown down lies askew.
fn trolley(p: &mut Plan, x: f32, z: f32, floor: f32, fallen: bool) {
    let seed = seeded([x, z]);
    p.things.push(Out::Trolley { seed }.leans([x, z], Some(floor), if fallen { 2.2 + seed as f32 % 1.7 } else { 1.57 }));
}

/// A stack of pallets of a delivery, or the crates that came on one.
fn pallet(p: &mut Plan, dice: &mut Rng, x: f32, z: f32, floor: f32) {
    let seed = seeded([x, z]) + dice.below(97);
    let what = if dice.below(3) == 0 { Out::Crates { seed } } else { Out::Pallets { n: 1 + dice.below(6), seed } };
    set(p, what, [x, z], floor, dice.below(2) * 2);
}

fn bench(p: &mut Plan, x: f32, z: f32, floor: f32) {
    stack(p, [x - 0.9, x + 0.9], [z - 0.24, z + 0.24], floor + 0.38, 0.08, WOOD);
    stack(p, [x - 0.9, x + 0.9], [z - 0.27, z - 0.21], floor + 0.62, 0.3, WOOD.map(|v| v * 0.85));
    for dx in [-0.75, 0.65] {
        stack(p, [x + dx, x + dx + 0.1], [z - 0.26, z + 0.2], floor, 0.38, DARK);
    }
}

fn planter(p: &mut Plan, dice: &mut Rng, x: f32, z: f32, floor: f32) {
    fit(p, Fit::Planter { seed: dice.below(100_000) }, BODY, [x, z], floor, 0);
}

/// Panels of the ceiling that came down together, the rail that held them and a cable.
fn fallen(p: &mut Plan, dice: &mut Rng, x: f32, z: f32, floor: f32) {
    for n in 0..4 {
        let (dx, dz) = (dice.range_f32(-0.9, 0.6), dice.range_f32(-0.9, 0.6));
        mark(p, [x + dx, x + dx + 0.6], [z + dz, z + dz + 0.6], floor + 0.002 * n as f32, [176.0, 172.0, 158.0].map(|v| v * dice.range_f32(0.85, 1.05)));
    }
    mark(p, [x - 1.4, x + 1.2], [z - 0.04, z + 0.02], floor + 0.012, METAL);
    mark(p, [x + 0.3, x + 0.35], [z - 1.2, z + 0.9], floor + 0.014, TYRE);
    stack(p, [x + 0.3, x + 0.33], [z + 0.9, z + 0.93], floor + 2.1, HIGH - 2.1, TYRE);
}

/// A stall of a market that was held on the car park: a table with what was for sale, four poles and a cloth over it.
/// `floor`: where it stands.
fn stall(p: &mut Plan, dice: &mut Rng, x: f32, z: f32, floor: f32, cloth: C) {
    stack(p, [x - 1.3, x + 1.3], [z - 0.5, z + 0.5], floor + 0.75, 0.07, WOOD);
    for (dx, dz) in [(-1.25, -0.45), (1.15, -0.45), (-1.25, 0.35), (1.15, 0.35)] {
        stack(p, [x + dx, x + dx + 0.1], [z + dz, z + dz + 0.1], floor, 0.75, DARK);
    }
    for (dx, dz) in [(-1.5, -0.9), (1.42, -0.9), (-1.5, 0.82), (1.42, 0.82)] {
        stack(p, [x + dx, x + dx + 0.08], [z + dz, z + dz + 0.08], floor, 2.25, METAL);
    }
    p.stands([x - 1.6, z - 1.0], [x + 1.6, z + 1.0], [floor + 2.25, floor + 2.38], Solid::Roof, cloth);
    stack(p, [x - 1.5, x + 1.5], [z - 1.0, z - 0.98], floor + 1.85, 0.4, cloth.map(|v| v * 0.85));
    for n in 0..5 {
        let at = x - 1.15 + 0.48 * n as f32;
        stack(p, [at, at + 0.34], [z - 0.3, z + 0.25], floor + 0.82, dice.range_f32(0.08, 0.34), GOODS[dice.below(6) as usize]);
    }
    stack(p, [x - 0.9, x - 0.1], [z + 0.65, z + 1.15], floor, 0.45, CARTON[dice.below(3) as usize]);
}

/// What was left in groups, each for a reason: a delivery at a dock, a barricade, stalls, trolleys pushed out and dropped.
fn leftovers(p: &mut Plan, dice: &mut Rng) {
    // Deliveries that were never carried in, on the docks and in the yard.
    for x in [75.2, 76.7, 78.2, 94.8, 96.3, 104.8] {
        pallet(p, dice, x, MARKET.1[1] + 1.0, GROUND + 0.45);
    }
    for x in [37.0, 38.5, 42.0] {
        pallet(p, dice, x, FURNITURE.1[1] + 1.0, GROUND + 0.45);
    }
    for (x, z) in [(124.0, 122.6), (125.5, 122.6), (127.0, 122.6), (124.0, 124.0), (125.5, 124.0), (66.0, 119.0), (66.0, 120.4), (67.5, 119.0)] {
        pallet(p, dice, x, z, GROUND);
    }
    // A barricade of sandbags and drums before the western way in, burnt cars and blocks of concrete about both.
    for (x, z, quarter) in [(82.6, 73.4, 0), (87.8, 73.2, 0)] {
        set(p, Out::SandbagWall { line: Sandbags::Straight, seed: seeded([x, z]) }, [x, z], GROUND, quarter);
    }
    for (x, z, quarter) in [(75.0, 68.5, 0), (106.5, 69.0, 2), (46.5, 72.0, 1)] {
        let seed = seeded([x, z]);
        set(p, Out::Car { body: [Body::Saloon, Body::Estate, Body::Van][(seed % 3) as usize], c: car_colour(seed), state: State::Burnt, seed }, [x, z], GROUND, quarter);
    }
    for (x, z, cube) in [(78.5, 68.0, false), (101.5, 68.0, false), (99.5, 72.5, true), (70.5, 72.5, true), (45.0, 13.0, true), (131.0, 13.0, true), (122.0, 75.0, false), (144.5, 75.0, true)] {
        set(p, Out::ConcreteBlock { cube, seed: seeded([x, z]) }, [x, z], GROUND, 0);
    }
    for (x, z) in [(88.9, 72.8), (80.0, 72.9)] {
        set(p, Out::Barrel { c: [128.0, 70.0, 48.0] }, [x, z], GROUND, 0);
    }
    // Tyres thrown down at the docks, rubbish that was put out and never fetched, and heaps where work stopped.
    for (x, z) in [(71.5, 145.8), (86.0, 145.8), (108.3, 145.6), (34.5, 117.8), (56.0, 117.8)] {
        set(p, Out::Tyres { seed: seeded([x, z]) }, [x, z], GROUND, 0);
    }
    for (x, z) in [(111.0, 124.5), (118.5, 123.2), (64.5, 76.5), (115.5, 113.0), (30.5, 97.0), (147.6, 98.0), (95.0, 76.6), (60.5, 135.0), (149.5, 60.0)] {
        set(p, Out::RubbishBags { seed: seeded([x, z]) }, [x, z], GROUND, 0);
    }
    for (x, z, what) in [(30.0, 150.5, Spoil::Rubble), (152.0, 30.0, Spoil::Gravel), (65.0, 140.0, Spoil::Sand)] {
        set(p, Out::Heap { what, seed: seeded([x, z]) }, [x, z], GROUND, 0);
    }
    set(p, Out::PipeStack { seed: 12 }, [80.0, 149.5 + 9.0], GROUND, 0);
    for (x, z) in [(112.4, 119.5), (63.4, 110.0)] {
        set(p, Out::Jerrycans { seed: seeded([x, z]) }, [x, z], GROUND, 0);
    }
    // Trolleys pushed out of the doors and dropped, in a trail.
    for (x, z, down) in [(95.0, 72.0, false), (95.8, 69.6, true), (97.5, 67.0, false), (46.0, 70.0, false), (46.8, 70.2, false), (47.6, 70.0, false), (132.0, 74.0, true), (133.6, 72.6, false), (103.0, 119.0, false), (103.7, 119.0, false), (104.4, 119.0, false)] {
        trolley(p, x, z, GROUND, down);
    }
    // A market that was held on the car park, two rows of stalls with an aisle between them.
    for (n, x) in [46.0, 51.0, 56.0, 61.0, 120.0, 125.0, 130.0, 135.0].into_iter().enumerate() {
        let cloth = [[120.0, 62.0, 50.0], [58.0, 84.0, 96.0], [126.0, 106.0, 58.0], [74.0, 94.0, 66.0]][n % 4];
        stall(p, dice, x, 61.5, GROUND, cloth);
        if n % 3 != 2 {
            stall(p, dice, x + 1.5, 67.5, GROUND, cloth.map(|v| v * 0.9));
        }
    }
    // Drums in groups where something was worked with them, and wires from lamp to lamp.
    for (x, z) in [(147.2, 123.0), (148.0, 123.4), (147.5, 124.1), (63.5, 130.0), (64.3, 130.4), (159.0, 143.0), (159.6, 143.7), (26.0, 66.0), (26.8, 66.5), (26.2, 67.2), (116.0, 74.0), (116.8, 74.3)] {
        set(p, Out::Barrel { c: [[60.0, 84.0, 110.0], [116.0, 68.0, 46.0], [90.0, 92.0, 70.0]][dice.below(3) as usize] }, [x, z], GROUND, 0);
    }
    for (x, z) in [(98.0, 113.5), (98.6, 114.2), (68.0, 78.0), (68.8, 78.3), (68.2, 79.1)] {
        set(p, Out::Barrel { c: [70.0, 92.0, 104.0] }, [x, z], UNDER, 0);
    }
    // Containers set down along the north of the yard to be fetched, one on another, and pipes that were never laid.
    for (x, z, c, long, up) in [(69.0, 154.7, BLUE, false, 0.0), (76.0, 155.2, RUST, false, 0.0), (76.4, 155.2, [90.0, 104.0, 82.0], false, 2.59), (104.0, 154.2, [96.0, 100.0, 104.0], false, 0.0), (153.0, 21.0, RUST, false, 0.0), (22.0, 21.0, BLUE, false, 0.0)] {
        set(p, Out::Container { long, c, open: false, seed: seeded([x, z + up]) }, [x, z], GROUND + up, 0);
    }
    for (x, z) in [(87.0, 157.5), (33.0, 143.0), (155.0, 62.0)] {
        set(p, Out::PipeStack { seed: seeded([x, z]) * 2 }, [x, z], GROUND, 1);
    }
    // Concrete blocks across a lane of the southern car park, and bins in a row behind the shops.
    for x in [64.0, 66.4, 68.8] {
        set(p, Out::ConcreteBlock { cube: false, seed: seeded([x, 35.3]) }, [x, 35.3], GROUND, 0);
    }
    for x in [112.5, 113.9, 115.3, 116.7] {
        set(p, Out::Bin { what: Bin::Large, c: [62.0, 88.0, 70.0], seed: seeded([x, 123.5]) }, [x, 123.5], GROUND, 0);
    }
    // Where a stretch would lie bare: cars that did not get out (0), works on the road that were left (1), goods set down (2), a skip of rubble (3).
    for (x, z, what) in [
        (155.0, 157.5, 3), (124.0, 136.8, 2), (117.5, 136.5, 1), (157.0, 50.0, 0), (147.0, 62.5, 1), (157.0, 39.0, 3), (156.0, 30.0, 0), (112.0, 67.5, 2), (57.0, 126.0, 3),
        (38.5, 126.0, 1), (122.5, 17.3, 1), (103.0, 17.0, 3), (81.0, 17.0, 2), (52.0, 17.5, 0), (42.0, 19.0, 1), (18.0, 40.0, 1), (18.0, 60.0, 0), (17.5, 84.0, 2), (17.8, 98.5, 3), (37.5, 66.0, 2),
    ] {
        match what {
            0 => car(p, [x, z], usize::from(x > 20.0 && x < 150.0 && z > 20.0), 1.0, GROUND),
            1 => {
                for dz in [-0.9, 0.9] {
                    set(p, Out::ConcreteBlock { cube: false, seed: seeded([x, z + dz]) }, [x, z + dz], GROUND, 0);
                }
                set(p, Out::Barrel { c: [150.0, 78.0, 44.0] }, [x + 1.4, z], GROUND, 0);
            }
            2 => {
                pallet(p, dice, x - 0.7, z, GROUND);
                pallet(p, dice, x + 0.8, z + 0.2, GROUND);
            }
            _ => set(p, Out::Skip { c: RUST, seed: seeded([x, z]) }, [x, z], GROUND, 0),
        }
    }
    // In the houses: planters and benches in a line along the gallery, mannequins thrown down before a window, and where the ceiling gave way.
    for x in [76.0, 104.0] {
        for z in [87.2, 104.8] {
            planter(p, dice, x, z, GROUND);
            bench(p, x + 2.2, z, GROUND);
        }
    }
    for (x, z) in [(70.0, 86.0), (109.0, 105.5), (78.0, 104.5)] {
        bench(p, x, z, ABOVE);
    }
    for (x, z, floor) in [(83.5, 86.5, GROUND), (101.0, 86.0, GROUND), (92.0, 106.0, GROUND), (73.0, 103.0, GROUND), (78.0, 87.0, ABOVE), (102.0, 105.0, ABOVE), (42.0, 93.0, GROUND), (131.0, 96.0, GROUND), (90.0, 126.0, GROUND), (104.0, 105.0, UNDER)] {
        fallen(p, dice, x, z, floor);
    }
    // Checkouts in a row inside the doors of the furniture and of the tools.
    for x in [37.0, 55.0] {
        till(p, x, 93.0, GROUND, FURNITURE_HOUSE);
    }
    // Sofas set out in a row to be sat on before one bought, and sacks of cement on their pallets.
    for (x, c) in [(35.5, GOODS[1]), (39.5, GOODS[0])] {
        stack(p, [x, x + 2.6], [95.0, 95.8], GROUND, 0.45, c.map(|v| v * 0.75));
        stack(p, [x, x + 2.6], [94.75, 95.0], GROUND, 0.9, c.map(|v| v * 0.65));
    }
    for z in [94.5, 96.2] {
        stack(p, [142.6, 143.9], [z - 0.6, z + 0.6], GROUND, 0.14, WOOD);
        for n in 0..4 {
            stack(p, [142.7 + 0.03 * n as f32, 143.8], [z - 0.5, z + 0.5], GROUND + 0.14 + 0.19 * n as f32, 0.17, [150.0, 142.0, 126.0].map(|v| v * (1.0 - 0.05 * n as f32)));
        }
    }
}

/// The land itself and what grows on it: rows of trees in the strips, a young wood on the waste ground. Autumn: red, yellow, and dark spruces.
fn plant(p: &mut Plan, dice: &mut Rng) {
    p.meadows.extend(GREEN.map(|((lo, hi), cover, rise)| Meadow { lo, hi, cover, rise, open: [false, false] }));
    for ((lo, hi), _, _) in &GREEN[4..8] {
        let mut x = lo[0] + 4.0;
        while x < hi[0] - 2.0 {
            let kind = [Kind::Autumn, Kind::Birch, Kind::Autumn, Kind::Dead][dice.below(4) as usize];
            p.trees.push(Tree { at: [(x + dice.range_f32(-1.0, 1.0)).round(), (lo[1] + hi[1]) / 2.0], kind, high: dice.range_f32(4.5, 7.0) });
            x += 10.0;
        }
    }
    let kinds = [Kind::Spruce, Kind::Spruce, Kind::Autumn, Kind::Birch, Kind::Round];
    for ((lo, hi), apart) in [(GREEN[10].0, 4.0), (GREEN[11].0, 4.2), (GREEN[12].0, 6.0), (GREEN[13].0, 6.0)] {
        p.plants(dice, lo.map(|v| v + 1.5), hi.map(|v| v - 1.5), apart, &kinds, [5.0, 11.0]);
    }
    // What is to be come to stands free of stems.
    let wanted: Vec<[f32; 3]> = p.chests.iter().map(|c| c.before).chain(p.floors.iter().map(|f| f.0)).chain(p.starts.iter().copied()).collect();
    p.trees.retain(|t| wanted.iter().all(|at| (at[0] - t.at[0]).hypot(at[2] - t.at[1]) > 1.6));
}

/// What is seen over the fence from everywhere: a line of pylons with its wires beyond the north, and a chimney in the east.
fn horizon(p: &mut Plan) {
    let pylons: Vec<_> = [-2.0f32, 47.0, 96.0, 145.0, 184.0].into_iter().enumerate().map(|(n, x)| Out::Pylon { high: 24.0, seed: 40 + n as u32 }.stands([x, 181.0], Some(GROUND), 0)).collect();
    for pair in pylons.windows(2) {
        p.things.extend(wires_between(&pair[0], &pair[1], 1.6));
    }
    p.things.extend(pylons);
    p.things.push(Out::Chimney { high: 32.0, seed: 5 }.stands([181.0, 118.0], Some(GROUND), 0));
}

/// Moves all of it over the land.
fn moved(p: &mut Plan, by: f32) {
    let flat = |v: &mut [f32; 2]| *v = v.map(|v| v + by);
    let point = |v: &mut [f32; 3]| (v[0], v[2]) = (v[0] + by, v[2] + by);
    for b in &mut p.blocks {
        flat(&mut b.lo);
        flat(&mut b.hi);
    }
    for h in &mut p.houses {
        flat(&mut h.lo);
        flat(&mut h.hi);
        h.openings.iter_mut().for_each(|o| point(&mut o.at));
        if let Some((foot, head)) = &mut h.stairs {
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
    p.floors.iter_mut().map(|f| &mut f.0).chain(p.locks.iter_mut().map(|l| &mut l.0)).chain(&mut p.starts).for_each(point);
    p.bounds.iter_mut().for_each(flat);
}

/// A painted lining on the inner side of the walls of a store, in its own colour, darker to the height of a hand rail; the ways through are left open.
/// `open`: by side (north, east, south, west), from and to along it.
fn lining(p: &mut Plan, (lo, hi): Rect, c: C, open: &[(usize, f32, f32)], storeys: u32) {
    for side in 0..4 {
        let k = side % 2;
        let off = [hi[1] - 0.12, hi[0] - 0.12, lo[1] + 0.12, lo[0] + 0.12][side];
        let mut ways: Vec<(f32, f32)> = open.iter().filter(|o| o.0 == side).map(|o| (o.1, o.2)).collect();
        ways.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = lo[k] + 0.14;
        for (a, b) in ways.into_iter().chain([(hi[k] - 0.14, hi[k])]) {
            if a - from > 0.05 {
                let (mut q, mut w) = ([off - 0.02; 2], [off + 0.02; 2]);
                (q[k], w[k]) = (from, a);
                cube(p, q, w, [GROUND, GROUND + 1.2], c.map(|v| v * 0.62));
                cube(p, q, w, [GROUND + 1.2, GROUND + 1.28], WHITE);
                cube(p, q, w, [GROUND + 1.28, GROUND + HIGH], c);
                if storeys > 1 {
                    cube(p, q, w, [ABOVE, TOP - SLAB], c.map(|v| v * 0.9));
                }
            }
            from = b;
        }
    }
}

/// The lamps of all that is not a shop, the linings of the stores, the signs that hang, and the ducts under the ceilings.
fn fittings(p: &mut Plan) {
    // The garage: a tube every ten metres, one of three dead.
    for (i, x) in [71.0, 81.0, 91.0, 101.0, 111.0].into_iter().enumerate() {
        for (j, z) in [81.0, 91.0, 101.0, 111.0].into_iter().enumerate() {
            hang(p, x, UNDER, z, false, (i + j) % 3 != 2);
        }
    }
    // Market, tools and furniture: rows, every second one dead.
    for (row, z) in [126.0, 130.5, 135.0, 139.5].into_iter().enumerate() {
        for x in [74.5, 82.5, 88.0, 94.5, 104.0] {
            hang(p, x, GROUND, z, true, row % 2 == 0);
        }
    }
    for (row, x) in [122.6, 127.4, 133.0, 138.6, 143.5].into_iter().enumerate() {
        for z in [86.0, 94.0, 104.0, 113.0] {
            hang(p, x, GROUND, z, false, row % 2 == 0);
        }
    }
    for (row, z) in [82.0, 91.0, 100.3, 104.9, 111.0].into_iter().enumerate() {
        for x in [36.5, 46.0, 55.5] {
            hang(p, x, GROUND, z, true, row % 2 == 0);
        }
    }
    // The galleries: one here and there.
    for (n, (x, z)) in [(70.0, 81.0), (70.0, 96.0), (70.0, 111.0), (110.0, 81.0), (110.0, 96.0), (110.0, 111.0), (80.0, 87.0), (100.0, 87.0), (80.0, 105.0), (100.0, 105.0), (90.0, 106.0)].into_iter().enumerate() {
        if !(x < 74.0 && z > 106.0) {
            hang(p, x, GROUND, z, false, n % 3 != 2);
        }
        hang(p, x, ABOVE, z, false, n % 2 == 0);
    }
    hang(p, 70.2, GROUND, 112.0, true, true);
    hang(p, 154.0, GROUND, 137.0, true, true);
    lining(p, FURNITURE, [92.0, 106.0, 132.0], &[(2, 37.0, 55.0), (1, 93.2, 98.8), (3, 95.3, 96.7), (0, 39.3, 40.7), (0, 55.3, 56.7)], 2);
    lining(p, TOOLS, [150.0, 100.0, 62.0], &[(2, 124.0, 142.0), (3, 93.2, 98.8), (3, 111.3, 112.7), (1, 99.3, 100.7), (0, 132.3, 133.7)], 2);
    lining(p, MARKET, [92.0, 122.0, 94.0], &[(2, 76.3, 77.7), (2, 87.2, 93.8), (2, 96.0, 106.0), (0, 78.3, 79.7), (0, 104.3, 105.7), (3, 131.3, 132.7), (1, 131.3, 132.7)], 1);
    for (x, z, floor, trade, board, house) in [
        (86.0, 87.0, GROUND, Trade::Cafe, PLUM, BODY), (95.0, 87.0, ABOVE, Trade::Clothes, PLUM, BODY), (90.0, 105.0, GROUND, Trade::Chemist, LEAF, BODY),
        (46.0, 92.5, GROUND, Trade::Books, BLUE, FURNITURE_HOUSE), (38.0, 95.5, GROUND, Trade::Books, BLUE, FURNITURE_HOUSE), (133.0, 91.0, GROUND, Trade::Sports, ORANGE, TOOLS_HOUSE),
        (81.2, 127.0, GROUND, Trade::Cafe, LEAF, MARKET_HOUSE), (96.0, 127.0, GROUND, Trade::Chemist, LEAF, MARKET_HOUSE),
    ] {
        fit(p, Fit::Sign { trade, board, rods: HIGH - 2.6 }, house, [x, z], floor + 2.36, 0);
    }
    for (x0, long, z, floor, house) in [
        (66.3f32, 47.4f32, 85.6, GROUND, BODY), (66.3, 47.4, 106.2, GROUND, BODY), (66.3, 47.4, 85.6, ABOVE, BODY), (66.3, 47.4, 106.2, ABOVE, BODY),
        (70.3, 39.4, 128.2, GROUND, MARKET_HOUSE), (70.3, 39.4, 136.8, GROUND, MARKET_HOUSE), (66.5, 47.0, 88.4, UNDER, GARAGE), (66.5, 47.0, 103.0, UNDER, GARAGE),
    ] {
        let mut x = x0;
        while x < x0 + long - 0.5 {
            fit(p, Fit::Duct { long: (x0 + long - x).min(8.0) }, house, [x, z], floor + HIGH - 0.46, 0);
            x += 8.0;
        }
    }
}

/// The atrium, the entrance and the food court as a crowd left them: stalls half taken down, kiosks, overturned tables, benches, dry planters, a banner,
/// a barricade, trolleys, and under the roof that is open what blew in.
fn crowded(p: &mut Plan, dice: &mut Rng) {
    // Under the skylight.
    for (x, z) in [(77.0, 92.5), (84.0, 99.5), (88.0, 92.0), (95.0, 99.5), (98.0, 91.5), (102.0, 96.0), (91.0, 100.5), (75.5, 100.5), (91.0, 91.5), (85.0, 95.0)] {
        fit(p, Fit::Leaves { seed: seeded([x, z]) }, BODY, [x, z], GROUND, 0);
    }
    for (x, z, c) in [(97.5, 94.5, PLUM), (74.5, 87.0, BLUE)] {
        tall_fit(p, Fit::Banner { c }, [x, z], GROUND, 0);
    }
    // Rubbish in the dry fountain, and about it.
    for (x, z) in [(89.6, 95.0), (91.8, 97.2), (89.4, 97.0)] {
        set(p, Out::RubbishBags { seed: seeded([x, z]) }, [x, z], GROUND, 0);
    }
    fit(p, Fit::Strewn { trade: Trade::Cafe, seed: 71 }, BODY, [91.4, 95.2], GROUND, 0);
    fit(p, Fit::Leaves { seed: 72 }, BODY, [90.7, 96.0], GROUND + 0.05, 0);
    // Kiosks and what was left of two stalls.
    for (x, z, c, floor, q) in [(100.8, 93.0, ORANGE, GROUND, 2), (83.5, 100.2, LEAF, GROUND, 0), (70.0, 104.5, PLUM, ABOVE, 1)] {
        fit(p, Fit::Kiosk { c, seed: seeded([x, z]) }, BODY, [x, z], floor, q);
    }
    stall(p, dice, 101.0, 99.6, GROUND, [58.0, 84.0, 96.0]);
    stall(p, dice, 75.5, 103.8, GROUND, [120.0, 62.0, 50.0]);
    // Furniture heaped inside the entrance.
    for (x, z, q) in [(88.2, 79.6, 0), (91.6, 79.9, 2), (84.2, 81.6, 0), (98.8, 86.6, 1), (73.0, 91.0, 1)] {
        fit(p, Fit::Barricade { seed: seeded([x, z]) }, BODY, [x, z], GROUND, q);
    }
    // Tables thrown over, benches, planters.
    for (x, z, floor, q) in [
        (97.5, 89.0, GROUND, 0), (73.0, 97.5, GROUND, 1), (104.0, 105.5, GROUND, 2), (86.0, 104.0, GROUND, 0), (95.0, 86.5, GROUND, 3),
        (109.5, 90.5, ABOVE, 1), (112.0, 97.0, ABOVE, 0), (108.0, 101.5, ABOVE, 2), (110.5, 106.0, ABOVE, 3), (109.0, 86.0, ABOVE, 0), (95.0, 105.0, ABOVE, 1), (71.0, 88.0, ABOVE, 2),
    ] {
        fit(p, Fit::TippedTable { seed: seeded([x, z]) }, BODY, [x, z], floor, q);
    }
    for (x, z, floor) in [(73.0, 94.8, GROUND), (107.5, 94.0, GROUND), (107.5, 102.0, GROUND), (78.0, 106.6, GROUND), (97.0, 106.6, GROUND), (86.0, 85.2, GROUND), (81.0, 105.0, ABOVE), (92.0, 87.0, ABOVE)] {
        bench(p, x, z, floor);
    }
    for (x, z, floor) in [(72.8, 89.5, GROUND), (107.5, 88.0, GROUND), (93.0, 86.2, GROUND), (84.5, 107.0, GROUND), (107.6, 96.0, ABOVE), (84.0, 106.8, ABOVE), (96.0, 85.0, ABOVE), (71.5, 100.0, ABOVE)] {
        planter(p, dice, x, z, floor);
    }
    for (x, z, floor) in [(78.5, 86.0, GROUND), (99.0, 103.8, GROUND), (104.5, 92.5, GROUND), (72.0, 106.0, GROUND), (89.5, 103.5, GROUND), (82.5, 88.0, GROUND), (108.5, 94.0, ABOVE), (77.0, 86.5, ABOVE), (104.0, 106.5, ABOVE)] {
        trolley(p, x, z, floor, dice.below(3) == 0);
    }
    for (x, z, floor) in [(107.6, 103.5, ABOVE), (113.2, 95.0, ABOVE), (66.9, 91.0, GROUND), (113.0, 91.5, GROUND), (67.5, 97.0, ABOVE)] {
        set(p, Out::Bin { what: Bin::Large, c: [62.0, 88.0, 70.0], seed: seeded([x, z]) }, [x, z], floor, 0);
    }
    for (x, z, floor) in [(110.0, 94.0, ABOVE), (108.0, 106.0, ABOVE), (111.0, 87.0, ABOVE), (80.0, 88.0, GROUND), (92.5, 104.0, GROUND), (70.5, 97.0, GROUND)] {
        fit(p, Fit::Strewn { trade: Trade::Cafe, seed: seeded([x, z]) }, BODY, [x, z], floor, 0);
    }
}

/// The garage: numbers on its pillars, water on its floor, pipes along its walls, a barricade before the ramp, dead lamps that hang.
fn below(p: &mut Plan) {
    let mut n = 1;
    for x in [74.0, 82.0, 90.0, 98.0, 106.0] {
        for z in [86.0, 96.0, 106.0] {
            fit(p, Fit::Number { n }, GARAGE, [x, z], UNDER + 1.4, 0);
            n += 1;
        }
    }
    for (x, z, w, d) in [(78.0, 92.0, 3.4, 2.2), (95.0, 103.0, 2.6, 3.0), (103.0, 81.0, 2.2, 5.0), (70.0, 109.0, 2.0, 1.6), (86.5, 83.0, 1.8, 1.4), (110.0, 99.0, 2.4, 2.0)] {
        mark(p, [x - w / 2.0, x + w / 2.0], [z - d / 2.0, z + d / 2.0], UNDER + 0.002, WATER);
        mark(p, [x - w / 3.0, x + w / 1.7], [z + d / 2.0, z + d / 2.0 + 0.5], UNDER + 0.004, WATER);
    }
    // Pipes along the west and east walls under the ceiling, and down two pillars.
    for x in [CORE.0[0] + 0.18, CORE.1[0] - 0.18] {
        for (up, c) in [(2.35, RUST), (2.62, [72.0, 100.0, 116.0])] {
            cube(p, [x - 0.06, CORE.0[1] + 0.3], [x + 0.06, CORE.1[1] - 0.3], [UNDER + up, UNDER + up + 0.12], c);
        }
    }
    for (x, z) in [(74.36, 86.0), (106.36, 106.0)] {
        cube(p, [x - 0.06, z - 0.06], [x + 0.06, z + 0.06], [UNDER, UNDER + HIGH], RUST);
    }
    for (x, z, q) in [(99.5, 82.5, 0), (106.0, 82.8, 0)] {
        set(p, Out::ConcreteBlock { cube: false, seed: seeded([x, z]) }, [x, z], UNDER, q);
    }
    set(p, Out::SandbagWall { line: Sandbags::Straight, seed: 44 }, [96.0, 83.5], UNDER, 0);
    for (x, z) in [(78.0, 101.0), (94.0, 91.0), (102.0, 101.0), (110.0, 108.0), (70.0, 86.0), (86.0, 111.0)] {
        fit(p, Fit::HangingTube { drop: HIGH, seed: seeded([x, z]) }, GARAGE, [x, z], UNDER, 0);
    }
    for (x, z) in [(71.0, 96.5), (112.0, 85.0)] {
        set(p, Out::Tyres { seed: seeded([x, z]) }, [x, z], UNDER, 0);
    }
}

/// The faces of the houses from outside: boards of their own colour, pilasters, canopies, parapets and windows.
fn faces(p: &mut Plan, dice: &mut Rng) {
    // Parapets on all flat roofs.
    for ((lo, hi), top, c) in [(CORE, TOP, STONE), (FURNITURE, TOP, BLUE), (TOOLS, TOP, ORANGE), (MARKET, GROUND + STOREY, LEAF), (POWER, GROUND + STOREY, PLASTER)] {
        let c = c.map(|v| v * 0.55 + 34.0);
        for (a, b) in [([lo[0] - 0.2, lo[1] - 0.2], [hi[0] + 0.2, lo[1] + 0.05]), ([lo[0] - 0.2, hi[1] - 0.05], [hi[0] + 0.2, hi[1] + 0.2]), ([lo[0] - 0.2, lo[1] + 0.05], [lo[0] + 0.05, hi[1] - 0.05]), ([hi[0] - 0.05, lo[1] + 0.05], [hi[0] + 0.2, hi[1] - 0.05])] {
            cube(p, a, b, [top - 0.05, top + 0.7], c);
        }
    }
    // Dark brick to the height of a man and more on the blind walls, with a plinth of stained concrete and rust running from the pipes.
    for (x, z) in [([66.0, 81.8], [75.78, 75.9]), ([98.2, 99.6], [75.78, 75.9]), ([105.4, 114.0], [75.78, 75.9]), ([32.0, 36.8], [75.78, 75.9]), ([55.2, 60.0], [75.78, 75.9]), ([120.0, 123.8], [79.78, 79.9]), ([142.2, 146.0], [79.78, 79.9])] {
        stack(p, x, z, GROUND + 0.5, 2.5, BRICK);
        stack(p, x, [z[0] - 0.05, z[1]], GROUND, 0.5, CONCRETE.map(|v| v * 0.75));
        let at = dice.range_f32(x[0], x[1] - 0.3);
        stack(p, [at, at + 0.25], [z[0] - 0.02, z[0]], GROUND + 0.5, dice.range_f32(0.8, 2.4), RUST);
    }
    for (x, z) in [([31.76, 31.88], [76.0, 95.2]), ([31.76, 31.88], [96.9, 114.0]), ([146.12, 146.24], [80.0, 99.2]), ([146.12, 146.24], [100.9, 120.0])] {
        stack(p, x, z, GROUND, 2.4, BRICK.map(|v| v * 0.9));
    }
    // The band of each store's colour under its parapet; that of the market over its glass.
    for ((lo, hi), c, y, high) in [(FURNITURE, BLUE, TOP - 1.3, 0.8), (TOOLS, ORANGE, TOP - 1.3, 0.8), (MARKET, LEAF, GROUND + 3.02, 0.22)] {
        stack(p, [lo[0] - 0.16, hi[0] + 0.16], [lo[1] - 0.16, lo[1] - 0.11], y, high, c);
        stack(p, [lo[0] - 0.16, lo[0] - 0.11], [lo[1] - 0.11, hi[1] + 0.11], y, high, c);
        stack(p, [hi[0] + 0.11, hi[0] + 0.16], [lo[1] - 0.11, hi[1] + 0.11], y, high, c);
        stack(p, [lo[0] - 0.16, hi[0] + 0.16], [hi[1] + 0.11, hi[1] + 0.16], y, high, c);
    }
    // Great signs that stand over the roofs.
    for (x, z, long, c) in [(40.0, 76.2, 12.0, BLUE), (127.0, 80.2, 12.0, ORANGE), (84.0, 122.2, 12.0, LEAF), (83.0, 76.2, 14.0, PLUM)] {
        let top = if c == LEAF { GROUND + STOREY } else { TOP };
        stack(p, [x, x + long], [z, z + 0.3], top + 0.7, 2.0, c);
        stack(p, [x + 1.5, x + long - 1.5], [z - 0.06, z], top + 1.4, 0.55, if c == PLUM { GOLD } else { WHITE });
        for at in [x + 1.0, x + long - 1.2] {
            stack(p, [at, at + 0.2], [z + 0.3, z + 0.5], top, 2.4, FRAME);
        }
    }
    // The canopies before the ways in, on their posts.
    for (x, z, deep, c, posts) in [([80.0, 100.0], 75.9, 5.0, PLUM, [80.2, 99.6]), ([39.0, 53.0], 75.9, 3.6, BLUE, [39.2, 52.6]), ([126.0, 140.0], 79.9, 3.6, ORANGE, [126.2, 139.6])] {
        p.stands([x[0], z - deep], [x[1], z], [GROUND + 3.3, GROUND + 3.5], Solid::Roof, METAL);
        stack(p, x, [z - deep - 0.08, z - deep], GROUND + 3.15, 0.5, c);
        for at in posts {
            stack(p, [at, at + 0.2], [z - deep + 0.15, z - deep + 0.35], GROUND, 3.3, FRAME);
        }
    }
    // Posts that keep cars off the glass.
    let mut x = 78.0;
    while x < 99.5 {
        if !(83.0..87.5).contains(&x) && !(92.5..97.0).contains(&x) {
            stack(p, [x, x + 0.3], [70.2, 70.5], GROUND, 0.9, YELLOW);
        }
        x += 1.6;
    }
    // Pilasters along the long blind walls, so that no face is one flat sheet; and drain pipes.
    let mut z = 80.0;
    while z < 112.0 {
        if !(91.0..101.0).contains(&z) {
            stack(p, [FURNITURE.0[0] - 0.4, FURNITURE.0[0] - 0.16], [z, z + 0.5], GROUND, TOP - GROUND - 1.3, PLASTER);
        }
        if !(91.0..101.0).contains(&(z + 2.0)) {
            stack(p, [TOOLS.1[0] + 0.16, TOOLS.1[0] + 0.4], [z + 2.0, z + 2.5], GROUND, TOP - GROUND - 1.3, PLASTER);
        }
        z += 6.0;
    }
    for (x, z) in [(65.65, 76.0), (113.95, 76.0), (65.65, 115.6), (113.95, 115.6)] {
        stack(p, [x, x + 0.4], [z, z + 0.4], GROUND, TOP - GROUND, METAL);
    }
    // Dark windows high on the south wall of the body.
    let mut x = 68.0;
    while x < 112.0 {
        if !(79.0..99.0).contains(&x) {
            cube(p, [x, CORE.0[1] - 0.14], [x + 2.4, CORE.0[1] - 0.11], [ABOVE + 1.0, ABOVE + 2.2], [48.0, 60.0, 72.0]);
            stack(p, [x - 0.1, x + 2.5], [CORE.0[1] - 0.22, CORE.0[1] - 0.1], ABOVE + 0.9, 0.1, WHITE);
            stack(p, [x + 1.16, x + 1.24], [CORE.0[1] - 0.16, CORE.0[1] - 0.14], ABOVE + 1.0, 1.2, FRAME);
        }
        x += 5.2;
    }
    // Machines and vents on the roofs of the stores.
    for ((lo, hi), top) in [(FURNITURE, TOP), (TOOLS, TOP), (MARKET, GROUND + STOREY)] {
        for _ in 0..5 {
            let (x, z) = (dice.range_f32(lo[0] + 2.0, hi[0] - 5.0), dice.range_f32(lo[1] + 4.0, hi[1] - 4.0));
            let high = dice.range_f32(0.8, 1.8);
            stack(p, [x, x + dice.range_f32(1.4, 3.0)], [z, z + 1.6], top, high, METAL);
        }
    }
}

/// The ground of everything inside the wall with its holes, the floor of the gallery, the roof of the body and the ramp.
fn floors(p: &mut Plan) {
    let mut patches: Vec<(Rect, Option<C>)> = vec![(([6.0, 6.0], [170.0, 170.0]), Some(ASPHALT))];
    // The pavement round the houses, and the yards of concrete behind them.
    patches.push((([29.0, 72.0], [149.0, 122.0]), Some(PAVING)));
    patches.push((([66.0, 66.0], [99.5, 76.0]), Some(PAVING)));
    patches.push((([33.0, 114.0], [62.0, 133.0]), Some(CONCRETE)));
    patches.push((([66.0, 120.0], [114.0, 158.0]), Some(CONCRETE)));
    patches.push((([118.0, 122.0], [148.0, 150.0]), Some(CONCRETE)));
    patches.push((([148.0, 130.0], [159.5, 151.0]), Some(PAVING)));
    // The floors inside.
    patches.push((CORE, Some(TILES)));
    patches.push((FURNITURE, Some(CONCRETE)));
    patches.push(((FURNITURE.0, [FURNITURE.1[0], 94.0]), Some(PLANKS)));
    patches.push((TOOLS, Some(CONCRETE)));
    patches.push((MARKET, Some(TILES)));
    patches.push((POWER, Some(CONCRETE)));
    patches.extend([RAMP, DOWN[0], DOWN[1]].map(|hole| (hole, None)));
    patches.extend(GREEN.map(|green| (green.0, None)));
    floored(p, &patches, [GROUND - SLAB, GROUND]);
    // The floor of the gallery: open over the atrium and the stairs.
    floored(p, &[(CORE, Some(TILES)), (ATRIUM, None), (UP[0], None), (UP[1], None)], [ABOVE - SLAB, ABOVE]);
    // The flat roof of the body, open in three strips over the atrium; the beam that ends the blocks of the body lies in the middle one.
    let mut roof: Vec<(Rect, Option<C>)> = vec![(CORE, Some(ROOF))];
    roof.extend([[91.0, 93.6], [94.8, 97.4], [98.6, 101.0]].map(|z| (([75.0, z[0]], [105.0, z[1]]), None)));
    roof.push((([74.9, 95.95], [105.1, 96.25]), None));
    let from = p.blocks.len();
    floored(p, &roof, [TOP - SLAB, TOP]);
    p.blocks[from..].iter_mut().for_each(|b| b.solid = Solid::Roof);
    // Plates under the ceilings, where the houses have ceilings at all, and the roofs of the stores with their strips.
    floored(p, &[(CORE, Some(PLATES)), (ATRIUM, None), (UP[0], None), (UP[1], None)], [ABOVE - SLAB - 0.04, ABOVE - SLAB]);
    floored(p, &[(CORE, Some(PLATES)), (([75.0, 91.0], [105.0, 101.0]), None)], [TOP - SLAB - 0.04, TOP - SLAB]);
    let mut market: Vec<(Rect, Option<C>)> = vec![(MARKET, Some(PLATES))];
    market.extend(MARKET_STRIPS.map(|strip| (strip, None)));
    floored(p, &market, [GROUND + HIGH - 0.04, GROUND + HIGH]);
    for (house, strips, y) in [(FURNITURE, FURNITURE_STRIPS, [TOP - SLAB, TOP]), (TOOLS, TOOL_STRIPS, [TOP - SLAB, TOP]), (MARKET, MARKET_STRIPS, [GROUND + HIGH, GROUND + STOREY])] {
        let mut roof: Vec<(Rect, Option<C>)> = vec![(house, Some(ROOF))];
        roof.extend(strips.map(|strip| (strip, None)));
        let from = p.blocks.len();
        floored(p, &roof, y);
        p.blocks[from..].iter_mut().for_each(|b| b.solid = Solid::Roof);
        // The bars that held the glass.
        for (lo, hi) in strips {
            let mut z = lo[1] + 1.8;
            while z < hi[1] - 0.5 {
                p.stands([lo[0], z], [hi[0], z + 0.1], [y[0] + 0.05, y[0] + 0.17], Solid::Roof, FRAME);
                z += 2.4;
            }
        }
    }
    // The ramp: steps as long as a pace down into the garage, its walls, and rails along its edges.
    for n in 0..13 {
        let z = RAMP.0[1] + n as f32;
        slab(p, [RAMP.0[0], z], [RAMP.1[0], z + 1.0], [UNDER - 0.05, GROUND - 0.25 * (n + 1) as f32], if n % 2 == 0 { ASPHALT } else { [82.0, 83.0, 86.0] });
    }
    for (x, edge) in [(RAMP.0[0] - 0.25, RAMP.0[0] - 0.08), (RAMP.1[0], RAMP.1[0] + 0.08)] {
        cube(p, [x, RAMP.0[1]], [x + 0.25, RAMP.1[1] - 0.12], [UNDER - 0.05, GROUND - SLAB], CONCRETE);
        balustrade(p, [edge, RAMP.0[1]], [edge, RAMP.1[1] - 0.2], GROUND);
    }
}

pub fn build(seed: u64) -> Plan {
    let mut dice = Rng::new(seed ^ 0x6761_6c6c_6572_6961);
    let mut p = Plan { size: SIZE, furnished: true, ..Plan::default() };
    let open_west = dice.below(2) == 0;

    // The garage first: what lies lowest is asked for first where one house stands over another.
    let (lo, hi) = CORE;
    let mut home = p.walls(&Room { lo, hi, floor: UNDER, storeys: 1, works: Works::Dim, gaps: &[(0, 2, wide(RAMP.0[0], RAMP.1[0]))] });
    p.solid(lo, hi, [UNDER - 0.05, UNDER], Solid::Floor);
    for (a, b) in DOWN {
        p.flight([(a[0] + b[0]) / 2.0, a[1]], 1, 1.0, (b[0] - a[0]) / 2.0, UNDER, None);
        light(&mut home, 0, (a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0);
    }
    light(&mut home, 0, 102.5, 77.0);
    light(&mut home, 0, 102.5, 81.0);
    // A beam under its ceiling ends its blocks; the ceiling itself is the floor above.
    covered(&mut p, home, ([90.0, 101.0], [114.0, 101.4]), [UNDER + HIGH - 0.25, UNDER + HIGH]);

    // The locked shop, within the body and so before it.
    let (lo, hi) = JEWELLER;
    let doors = [(0, 2, Gap::Door(70.2)), (0, 1, Gap::Door(112.5))];
    let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 1, works: Works::Dim, gaps: &doors });
        covered(&mut p, home, JEWELLER, [GROUND + HIGH - 0.06, GROUND + HIGH]);
    p.locks.push(([amid(70.2), GROUND, lo[1]], STRONG_KEY));
    p.locks.push(([hi[0], GROUND, amid(112.5)], STRONG_KEY));

    // The body: its entrance in the south, the three covered ways, and two small doors.
    let (lo, hi) = CORE;
    let gaps = [
        (0, 2, wide(82.0, 98.0)), (1, 2, wide(82.0, 98.0)), (0, 3, wide(93.2, 98.8)), (0, 1, wide(93.2, 98.8)), (0, 0, wide(87.2, 93.8)),
        (0, 3, Gap::Door(87.0)), (0, 1, Gap::Door(105.0)), (1, 0, wide(84.0, 96.0)),
    ];
    let mut home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 2, works: Works::Dim, gaps: &gaps });
    for (a, b) in UP {
        p.flight([(a[0] + b[0]) / 2.0, a[1]], 1, 1.0, (b[0] - a[0]) / 2.0, GROUND, None);
    }
    let x = (UP[0].0[0] + UP[0].1[0]) / 2.0;
    home.stairs = Some(([x, GROUND, UP[0].0[1] - 0.6], [x, ABOVE, UP[0].1[1] + 0.6]));
    // Light from the skylight on both floors, and from the glass of the entrance, of the north and of the covered ways.
    for storey in 0..2 {
        for x in [76.0, 80.0, 84.0, 88.0, 92.0, 96.0, 100.0, 104.0] {
            for z in [92.5, 96.0, 99.5] {
                light(&mut home, storey, x, z);
            }
        }
        for x in [86.0, 94.0] {
            light(&mut home, storey, x, 77.5);
        }
    }
    for x in [67.5, 112.5] {
        light(&mut home, 0, x, 96.0);
    }
    // Glass lets the day in for some metres.
    for x in [86.0, 94.0] {
        light(&mut home, 0, x, 82.0);
    }
    light(&mut home, 0, 90.0, 114.5);
    light(&mut home, 1, 90.0, 114.5);
    covered(&mut p, home, ([74.9, 95.95], [105.1, 96.25]), [TOP - SLAB, TOP]);

    // The furniture: tall glass in the south, its door to the covered way, doors to the west and to the dock.
    let gaps = [(0, 2, wide(37.0, 55.0)), (1, 2, wide(37.0, 55.0)), (0, 1, wide(93.2, 98.8)), (0, 3, Gap::Door(96.0)), (0, 0, Gap::Door(40.0)), (0, 0, Gap::Door(56.0))];
    let mut home = shell(&mut p, FURNITURE, 2, &gaps);
    for storey in 0..2 {
        for x in [40.0, 46.0, 52.0] {
            light(&mut home, storey, x, 78.0);
        }
    }
    for x in [40.0, 46.0, 52.0] {
        light(&mut home, 0, x, 83.5);
    }
    // Under the strips of the roof it is day.
    for strip in FURNITURE_STRIPS {
        for n in 0..5 {
            let z = strip.0[1] + 2.0 + (strip.1[1] - strip.0[1] - 4.0) * n as f32 / 4.0;
            for storey in 0..2 {
                light(&mut home, storey, (strip.0[0] + strip.1[0]) / 2.0, z);
            }
        }
    }
    covered(&mut p, home, ([FURNITURE.0[0], FURNITURE.0[1] + 1.0], [FURNITURE.1[0], FURNITURE.0[1] + 1.15]), [TOP - SLAB - 0.12, TOP - SLAB - 0.02]);

    let gaps = [(0, 2, wide(124.0, 142.0)), (1, 2, wide(124.0, 142.0)), (0, 3, wide(93.2, 98.8)), (0, 1, Gap::Door(100.0)), (0, 0, Gap::Door(133.0)), (0, 3, Gap::Door(112.0))];
    let mut home = shell(&mut p, TOOLS, 2, &gaps);
    for storey in 0..2 {
        for x in [128.0, 133.0, 138.0] {
            light(&mut home, storey, x, 82.0);
        }
    }
    for x in [128.0, 138.0] {
        light(&mut home, 0, x, 87.0);
    }
    // Under the strips of the roof it is day.
    for strip in TOOL_STRIPS {
        for n in 0..5 {
            let z = strip.0[1] + 2.0 + (strip.1[1] - strip.0[1] - 4.0) * n as f32 / 4.0;
            for storey in 0..2 {
                light(&mut home, storey, (strip.0[0] + strip.1[0]) / 2.0, z);
            }
        }
    }
    covered(&mut p, home, ([TOOLS.0[0], TOOLS.0[1] + 1.0], [TOOLS.1[0], TOOLS.0[1] + 1.15]), [TOP - SLAB - 0.12, TOP - SLAB - 0.02]);

    let gaps = [(0, 2, wide(87.2, 93.8)), (0, 2, wide(96.0, 106.0)), (0, 2, Gap::Door(77.0)), (0, 0, Gap::Door(79.0)), (0, 0, Gap::Door(105.0)), (0, 3, Gap::Door(132.0)), (0, 1, Gap::Door(132.0))];
    let mut home = shell(&mut p, MARKET, 1, &gaps);
    for (x, z) in [(98.5, 123.5), (103.5, 123.5), (90.5, 123.0)] {
        light(&mut home, 0, x, z);
    }
    for x in [98.5, 103.5] {
        light(&mut home, 0, x, 128.0);
    }
    // Under the strips of the roof it is day.
    for strip in MARKET_STRIPS {
        for n in 0..5 {
            let z = strip.0[1] + 2.0 + (strip.1[1] - strip.0[1] - 4.0) * n as f32 / 4.0;
            for storey in 0..1 {
                light(&mut home, storey, (strip.0[0] + strip.1[0]) / 2.0, z);
            }
        }
    }
    covered(&mut p, home, ([MARKET.0[0], MARKET.0[1] + 1.0], [MARKET.1[0], MARKET.0[1] + 1.15]), [GROUND + HIGH - 0.12, GROUND + HIGH - 0.02]);

    let home = shell(&mut p, POWER, 1, &[(0, 2, Gap::Door(154.0)), (0, 3, Gap::Door(136.0))]);
    covered(&mut p, home, POWER, [GROUND + HIGH, GROUND + STOREY]);

    // From here on all is loose.
    p.fences([6.0, 6.0], [170.0, 170.0], [GROUND, GROUND + 3.0], CONCRETE);
    floors(&mut p);
    // The glass of the houses: tall fronts on both floors, each with its ways in.
    glazed(&mut p, 0, CORE.0[1], [82.0, 98.0], [GROUND, GROUND + HIGH], &[[83.6, 86.3], [93.7, 96.4]]);
    glazed(&mut p, 0, CORE.0[1], [82.0, 98.0], [ABOVE, ABOVE + HIGH], &[]);
    glazed(&mut p, 0, CORE.1[1], [84.0, 96.0], [ABOVE, ABOVE + HIGH], &[]);
    for (z, run, door) in [(FURNITURE.0[1], [37.0, 55.0], [44.7, 47.3]), (TOOLS.0[1], [124.0, 142.0], [131.7, 134.3])] {
        glazed(&mut p, 0, z, run, [GROUND, GROUND + HIGH], &[door]);
        glazed(&mut p, 0, z, run, [ABOVE, ABOVE + HIGH], &[]);
    }
    glazed(&mut p, 0, MARKET.0[1], [96.0, 106.0], [GROUND, GROUND + HIGH], &[[100.0, 101.8]]);

    body(&mut p, &mut dice);
    jeweller(&mut p, &mut dice);
    furniture(&mut p, &mut dice);
    tools(&mut p, &mut dice);
    market(&mut p, &mut dice);
    garage(&mut p, &mut dice);
    power(&mut p, &mut dice);
    outdoors(&mut p, &mut dice);
    faces(&mut p, &mut dice);
    fittings(&mut p);
    let mut left = Rng::new(seed ^ 0x6372_6f77);
    crowded(&mut p, &mut left);
    below(&mut p);

    // The open gate in the south wall, in the west or the east of it; one in the north for a key, one by the house of power for another.
    let gate = if open_west { 38.0 } else { 124.0 };
    let exit = |p: &mut Plan, lo: [f32; 2], hi: [f32; 2], asks: Option<u8>, side: usize| {
        let c = if asks.is_some() { BARRED } else { GATE };
        p.exits.push(Exit { area: Area { lo, hi, y: GROUND }, asks });
        // A board on the wall of the map, and lines round the ground before it.
        let k = side % 2;
        let (mut a, mut b) = (lo, hi);
        a[1 - k] = if side < 2 { 169.58 } else { 6.3 };
        b[1 - k] = a[1 - k] + 0.12;
        cube(p, a, b, [GROUND, GROUND + 2.9], c);
        for (a, b) in [(lo, [hi[0], lo[1] + 0.2]), ([lo[0], hi[1] - 0.2], hi), ([lo[0], lo[1] + 0.2], [lo[0] + 0.2, hi[1] - 0.2]), ([hi[0] - 0.2, lo[1] + 0.2], [hi[0], hi[1] - 0.2])] {
            slab(p, a, b, [GROUND + 0.012, GROUND + 0.024], c);
        }
    };
    exit(&mut p, [gate, 6.5], [gate + 14.0, 10.5], None, 2);
    exit(&mut p, [44.0, 165.4], [56.0, 169.4], Some(WEST_KEY), 0);
    exit(&mut p, [165.4, 143.0], [169.4, 153.0], Some(EAST_KEY), 1);

    // In the far corners and along the sides, on the road.
    p.starts = [[13.0, 150.0], [13.0, 100.0], [30.0, 163.0], [100.0, 162.0], [140.0, 162.0], [163.0, 112.0], [163.0, 66.0]].map(|[x, z]| [x, GROUND, z]).to_vec();
    let part = |(lo, hi): Rect, y: f32| Area { lo, hi, y };
    p.parts = vec![
        part(([20.0, 18.0], [156.0, 72.0]), GROUND), part(FURNITURE, GROUND), part(([74.0, 84.0], [114.0, 108.0]), GROUND), part(([66.0, 76.0], [114.0, 90.0]), ABOVE),
        part(TOOLS, GROUND), part(MARKET, GROUND), part(CORE, UNDER), part(([30.0, 130.0], [146.0, 160.0]), GROUND),
    ];
    leftovers(&mut p, &mut Rng::new(seed ^ 0x6a75_6e6b));
    // The atrium, the gallery, the car park and the gate are rooms too.
    p.rooms.insert(0, (Use::Hall, part((ATRIUM.0, [89.0, ATRIUM.1[1]]), GROUND)));
    p.rooms.push((Use::Hall, part(([66.0, 84.0], [114.0, 90.0]), ABOVE)));
    p.rooms.push((Use::Hall, part(([20.0, 18.0], [156.0, 72.0]), GROUND)));
    p.rooms.push((Use::Gate, part(([gate - 2.0, 6.3], [gate + 16.0, 18.0]), GROUND)));

    let mut wild = Rng::new(seed ^ 0x776f_6f64);
    plant(&mut p, &mut wild);
    horizon(&mut p);
    moved(&mut p, ONTO);
    p.woods_about(&mut wild);
    // Under the line and about the chimney the wood was cleared.
    let tall: Vec<[f32; 2]> = p.things.iter().filter(|t| matches!(t.what, Out::Pylon { .. } | Out::Chimney { .. })).map(|t| t.at).collect();
    p.trees.retain(|tree| tall.iter().all(|at| (tree.at[0] - at[0]).hypot(tree.at[1] - at[1]) > 6.0));
    if dice.below(2) == 0 {
        p.mirrors(0);
    }
    if dice.below(2) == 0 {
        p.mirrors(1);
    }
    p
}

#[cfg(test)]
mod tests {
    use super::super::maps::Map;
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn galleria(seed: u64) -> Battle {
        Battle::new(seed, BattleConfig::raid_on(Map::Galleria, 0.0))
    }

    #[test]
    fn one_walks_from_the_gate_down_into_the_garage_and_up_onto_the_gallery() {
        for seed in 0..12 {
            let b = galleria(seed);
            assert_eq!(b.cut_off(), Vec::<String>::new(), "seed {seed}");
            let stage = b.raid.as_ref().unwrap().stage.clone();
            let gate = stage.plan.gate().middle();
            for y in [UNDER, ABOVE] {
                let there = stage.plan.parts.iter().find(|p| p.y == y).unwrap();
                let place = stage.ways.places.iter().find(|p| there.holds(**p) && (p[1] - y).abs() < 0.05).expect("a place");
                assert!(stage.ways.way(gate, *place, &[]).is_some(), "seed {seed}: no way to {y}");
            }
        }
    }

    #[test]
    fn the_day_comes_into_the_atrium_more_than_into_the_garage_and_many_lamps_are_dead() {
        for seed in 0..6 {
            let b = galleria(seed);
            let stage = b.raid.as_ref().unwrap().stage.clone();
            // How much of the day there is on the whole where one can stand in an area, the lamps left aside.
            let mean = |area: &Area| {
                let all: Vec<f32> = stage.ways.places.iter().filter(|p| area.holds(**p) && (p[1] - area.y).abs() < 0.05).step_by(11).map(|p| b.light_without_lamps([p[0], p[1] + 1.2, p[2]])).collect();
                all.iter().sum::<f32>() / all.len() as f32
            };
            // The atrium is the first room; the second part is the furniture, the fifth the tools, the sixth the market, the seventh the garage.
            let atrium = mean(&stage.plan.rooms[0].1);
            let rest = [1, 4, 5, 6].map(|n| mean(&stage.plan.parts[n]));
            let dead = stage.plan.lamps.iter().filter(|l| !l.burns).count();
            println!("seed {seed}: atrium {atrium:.2}, furniture, tools, market, garage {rest:.2?}; {dead} of {} lamps dead", stage.plan.lamps.len());
            assert!(atrium > 0.6 && rest.iter().all(|r| *r > 0.15) && rest[3] < 0.5 && rest[3] + 0.2 < atrium, "seed {seed}: {atrium} {rest:?}");
            assert!(dead * 4 > stage.plan.lamps.len() && stage.plan.lamps.len() > 80, "seed {seed}: {dead} of {}", stage.plan.lamps.len());
        }
    }

    #[test]
    fn the_locked_shop_has_two_locked_doors_and_cases_to_search() {
        for seed in 0..6 {
            let b = galleria(seed);
            let r = b.raid.as_ref().unwrap();
            assert_eq!(r.locks.len(), 2, "seed {seed}");
            assert!(r.stage.plan.chests.iter().filter(|c| c.room == Use::Strongroom).count() >= 4);
        }
    }
}
