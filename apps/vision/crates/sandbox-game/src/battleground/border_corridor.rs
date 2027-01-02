//! Border corridor: a strip of works, customs yards and dormitories in the woods, on both sides of a river, to be crossed from one end to the other.
//! One begins at one end and leaves at the other. Three ways lead over the river: a road bridge of concrete, a railway bridge of steel, and a plank way
//! low over the water that one has to know of. The banks are fenced from end to end, so these three are the only ways.
//!
//! Everything is laid out in the measure of the land (x east along the strip, z north), and the seed turns the whole of it about, so that the start is now
//! at the one end and now at the other.
//!
//! The ground is drawn on a grid of one metre first and cut into as few meadows and slabs as go, so that nothing is left bare and nothing lies twice.
//! Vehicles, containers, pylons, pipes and fences are hulls of boxes for now, each in a table of places, to be swapped for the things of outdoor_things.rs.

use std::f32::consts::PI;

use sandbox_world::rng::Rng;

use super::doors::HALF_SINGLE;
use super::foundry::{amid, Area, Exit, Gap, Kind, Meadow, Plan, Room, BARRED, GATE, GROUND, RUN};
use super::land::Cover;
use super::maps::{self, About};
use super::outdoor_things::Out;
use super::rooms::{House, Works, SLAB, STOREY};
use super::wares::{Chest, Use, EAST_KEY, STRONG_KEY, WEST_KEY};
use super::world::Solid;

pub const ABOUT: About = About { id: "border_corridor", built: true, size_m: SIZE, open: true, bots: 8, build };

const SIZE: f32 = 360.0;
/// The strip that anybody gets about in; the rest is woods.
const BOUNDS: [[f32; 2]; 2] = [[25.0, 105.0], [335.0, 255.0]];
/// The river, from bank to bank, across the strip. Its bed lies shallow enough that one never swims, for feet on a deck over it would else be taken to swim.
const RIVER: [f32; 2] = [176.0, 202.0];
const BED: f32 = -5.0;
/// Where the three ways over it lie, by their z: the road, the railway, the planks.
const CROSSINGS: [[f32; 2]; 3] = [[175.5, 183.5], [227.5, 233.5], [117.0, 119.0]];
const ROAD: [f32; 2] = [176.0, 183.0];

type C = [f32; 3];
const BARK: C = [84.0, 66.0, 48.0];
const STEEL: C = [96.0, 100.0, 102.0];
const DARK: C = [46.0, 46.0, 48.0];
const RUST: C = [122.0, 76.0, 50.0];
const OCHRE: C = [148.0, 122.0, 78.0];
const BRICK: C = [118.0, 70.0, 54.0];
const PANEL: C = [128.0, 126.0, 118.0];
const GREEN_PAINT: C = [76.0, 94.0, 72.0];
const BLUE_PAINT: C = [66.0, 86.0, 108.0];
const RED_PAINT: C = [132.0, 58.0, 44.0];
const WHITE_PAINT: C = [170.0, 168.0, 158.0];
const TYRE: C = [36.0, 35.0, 34.0];
const REED: C = [146.0, 122.0, 74.0];
const LIGHT: C = [226.0, 196.0, 120.0];
const WOOD: C = [110.0, 84.0, 58.0];

/// What lies on a square metre of the ground.
#[derive(Clone, Copy, PartialEq)]
enum Lies {
    Field,
    Woods,
    Worn,
    Hill,
    River,
    /// A slab, by its paint in [`SURFACES`].
    Slab(u8),
}

const SURFACES: [C; 5] = [maps::ASPHALT, maps::CONCRETE, maps::PAVING, maps::GRAVEL, maps::SOIL];
const TAR: Lies = Lies::Slab(0);
const CONC: Lies = Lies::Slab(1);
const PAVE: Lies = Lies::Slab(2);
const GRIT: Lies = Lies::Slab(3);
const EARTH: Lies = Lies::Slab(4);

/// What lies on the ground, from (x, z) to (x, z). What comes later lies over what came before; all else is a field.
const GROUNDS: &[([f32; 2], [f32; 2], Lies)] = &[
    // Woods at the north and south of the strip.
    ([25.0, 105.0], [175.0, 109.0], Lies::Woods), ([203.0, 105.0], [335.0, 109.0], Lies::Woods), ([25.0, 251.0], [175.0, 255.0], Lies::Woods), ([203.0, 251.0], [335.0, 255.0], Lies::Woods),
    // The road from end to end and its shoulders.
    ([25.0, 176.0], [335.0, 183.0], TAR), ([25.0, 174.0], [175.0, 176.0], GRIT), ([25.0, 183.0], [175.0, 185.0], GRIT), ([203.0, 174.0], [335.0, 176.0], GRIT), ([203.0, 183.0], [335.0, 185.0], GRIT),
    // The railway lies in gravel, and two sidings with it.
    ([25.0, 228.0], [175.0, 233.0], GRIT), ([203.0, 228.0], [335.0, 233.0], GRIT), ([203.0, 218.0], [321.0, 224.0], GRIT), ([203.0, 238.0], [302.0, 244.0], GRIT),
    // The garages and the lane before them.
    ([43.0, 110.0], [87.0, 119.0], CONC), ([43.0, 119.0], [87.0, 123.0], GRIT), ([63.0, 123.0], [67.0, 174.0], GRIT),
    // The dormitories, their yard and the ways to their doors.
    ([53.0, 130.0], [83.0, 146.0], CONC), ([67.0, 146.0], [83.0, 160.0], PAVE), ([97.0, 143.0], [123.0, 161.0], CONC), ([83.0, 152.0], [97.0, 156.0], PAVE), ([97.0, 161.0], [101.0, 174.0], PAVE),
    // The wooden sheds and the way down to the planks.
    ([136.0, 118.0], [164.0, 132.0], Lies::Worn), ([164.0, 117.0], [176.0, 119.0], EARTH), ([202.0, 117.0], [214.0, 119.0], EARTH), ([150.0, 132.0], [153.0, 174.0], EARTH), ([120.0, 125.0], [136.0, 128.0], EARTH),
    // The customs yard of the west end.
    ([38.0, 186.0], [94.0, 214.0], CONC), ([44.0, 185.0], [58.0, 186.0], CONC),
    // The petrol station.
    ([95.0, 185.0], [131.0, 203.0], CONC),
    // The yard of the transformers.
    ([141.0, 190.0], [167.0, 212.0], GRIT), ([150.0, 185.0], [156.0, 190.0], GRIT),
    // East of the river: the boiler house and its coal.
    ([207.0, 187.0], [240.0, 212.0], CONC), ([207.0, 209.0], [216.0, 214.0], Lies::Worn),
    // The building that never was finished, and its crane.
    ([208.0, 126.0], [242.0, 156.0], Lies::Worn), ([212.0, 156.0], [232.0, 174.0], GRIT), ([212.0, 130.0], [234.0, 152.0], CONC),
    // The warehouse and its yard.
    ([246.0, 126.0], [302.0, 167.0], CONC), ([258.0, 167.0], [268.0, 176.0], CONC), ([282.0, 167.0], [290.0, 176.0], CONC), ([240.0, 142.0], [246.0, 152.0], CONC),
    // The yard of containers of the east and the house of the customs.
    ([248.0, 188.0], [296.0, 213.0], CONC), ([262.0, 185.0], [274.0, 188.0], CONC), ([297.0, 186.0], [321.0, 206.0], CONC), ([303.0, 183.0], [307.0, 186.0], CONC),
    // The goods dock beside the sidings.
    ([248.0, 213.0], [300.0, 218.0], CONC), ([240.0, 206.0], [248.0, 228.0], GRIT),
    // The ways to the two gates that want a key.
    ([327.0, 109.0], [335.0, 114.0], EARTH), ([318.0, 246.0], [326.0, 255.0], EARTH), ([318.0, 233.0], [323.0, 246.0], EARTH), ([327.0, 114.0], [330.0, 174.0], EARTH),
    // Where the concrete has broken, grass stands high: along the fences and walls, and in patches out in the yards.
    ([39.0, 212.0], [62.0, 214.0], Lies::Field), ([70.0, 212.0], [93.0, 214.0], Lies::Field), ([38.0, 194.0], [40.0, 212.0], Lies::Field), ([92.0, 190.0], [94.0, 201.0], Lies::Field),
    ([56.0, 196.0], [59.0, 199.0], Lies::Field), ([79.0, 196.0], [83.0, 198.0], Lies::Field), ([66.0, 205.0], [71.0, 207.0], Lies::Field), ([40.0, 186.0], [43.0, 189.0], Lies::Field),
    ([95.0, 201.0], [108.0, 203.0], Lies::Field), ([112.0, 201.0], [126.0, 203.0], Lies::Field), ([129.0, 190.0], [131.0, 199.0], Lies::Field), ([95.0, 185.0], [96.0, 196.0], Lies::Field),
    ([53.0, 130.0], [55.0, 146.0], Lies::Field), ([58.0, 144.0], [66.0, 146.0], Lies::Field), ([73.0, 130.0], [83.0, 131.0], Lies::Field), ([81.0, 146.0], [83.0, 155.0], Lies::Field), ([104.0, 157.0], [114.0, 158.0], Lies::Field), ([121.0, 146.0], [123.0, 156.0], Lies::Field),
    ([246.0, 126.0], [249.0, 129.0], Lies::Field), ([252.0, 127.0], [270.0, 129.0], Lies::Field), ([279.0, 127.0], [298.0, 129.0], Lies::Field), ([299.0, 150.0], [302.0, 164.0], Lies::Field), ([246.0, 153.0], [249.0, 163.0], Lies::Field),
    ([248.0, 211.0], [251.0, 213.0], Lies::Field), ([283.0, 196.0], [286.0, 198.0], Lies::Field), ([268.0, 188.0], [272.0, 190.0], Lies::Field), ([297.0, 199.0], [298.0, 206.0], Lies::Field),
    ([207.0, 187.0], [209.0, 192.0], Lies::Field), ([236.0, 196.0], [240.0, 199.0], Lies::Field), ([231.0, 206.0], [240.0, 212.0], Lies::Field),
    ([43.0, 118.0], [45.0, 123.0], Lies::Field), ([85.0, 110.0], [87.0, 121.0], Lies::Field),
    // Before the unfinished building and among the transformers it has grown over.
    ([212.0, 156.0], [220.0, 172.0], Lies::Field), ([226.0, 158.0], [232.0, 174.0], Lies::Field), ([143.0, 191.0], [147.0, 195.0], Lies::Field), ([159.0, 207.0], [165.0, 211.0], Lies::Field),
];

/// Rises of the ground with dry grass on them, where nothing stands: from, to, how high.
const HILLS: [([f32; 2], [f32; 2], f32); 14] = [
    ([26.0, 123.0], [42.0, 150.0], 1.6), ([26.0, 188.0], [36.0, 214.0], 1.1), ([44.0, 150.0], [61.0, 172.0], 1.4), ([44.0, 236.0], [96.0, 250.0], 2.2), ([108.0, 236.0], [170.0, 250.0], 1.7),
    ([90.0, 108.0], [118.0, 124.0], 1.8), ([156.0, 134.0], [174.0, 170.0], 1.2), ([100.0, 214.0], [136.0, 226.0], 1.0), ([214.0, 108.0], [248.0, 123.0], 1.9), ([256.0, 108.0], [316.0, 123.0], 1.5),
    ([306.0, 130.0], [325.0, 170.0], 1.8), ([206.0, 246.0], [300.0, 251.0], 0.9), ([36.0, 216.0], [96.0, 227.0], 1.3), ([322.0, 188.0], [334.0, 225.0], 1.4),
];

/// A thing of the road, the yards and the rails.
#[derive(Clone, Copy)]
enum Thing {
    /// A lorry with a box behind it; the paint of the cab.
    Lorry(C),
    Van(C),
    Wreck,
    /// A container on the ground, with one stacked on it if the number says so.
    Box(C, u32),
    /// A trailer with a container, no lorry.
    Trailer(C),
    Wagon(C),
    Tank,
    Flat,
}

/// Where they stand: what, its middle, and whether it lies along z.
const THINGS: [(Thing, [f32; 2], bool); 44] = [
    // On the road: a queue before the barrier that nobody moved, and what was left behind.
    (Thing::Lorry(BLUE_PAINT), [60.5, 178.0], false), (Thing::Van(WHITE_PAINT), [71.5, 178.2], false), (Thing::Lorry(RED_PAINT), [82.0, 181.2], false), (Thing::Wreck, [121.0, 178.0], false),
    (Thing::Van(OCHRE), [163.0, 180.5], false), (Thing::Wreck, [224.0, 181.0], false), (Thing::Lorry(GREEN_PAINT), [256.0, 178.0], false), (Thing::Wreck, [289.0, 181.4], false),
    // The customs yard of the west: rows of containers and lorries.
    (Thing::Box(RED_PAINT, 1), [46.0, 193.0], false), (Thing::Box(BLUE_PAINT, 0), [54.0, 193.0], false), (Thing::Box(RUST, 1), [62.0, 193.0], false), (Thing::Box(GREEN_PAINT, 0), [76.0, 193.0], false),
    (Thing::Box(OCHRE, 0), [52.0, 201.0], false), (Thing::Box(WHITE_PAINT, 1), [62.0, 201.0], false), (Thing::Box(BLUE_PAINT, 0), [70.0, 201.0], false), (Thing::Box(RUST, 1), [84.0, 201.0], false),
    (Thing::Lorry(GREEN_PAINT), [46.0, 209.0], false), (Thing::Trailer(RED_PAINT), [61.0, 209.0], false), (Thing::Lorry(RUST), [76.0, 209.0], false), (Thing::Box(OCHRE, 0), [90.0, 208.0], true),
    // The yard of containers east of the river.
    (Thing::Box(BLUE_PAINT, 1), [253.0, 193.0], false), (Thing::Box(RUST, 0), [261.0, 193.0], false), (Thing::Box(RED_PAINT, 0), [276.0, 193.0], false), (Thing::Box(GREEN_PAINT, 1), [287.0, 193.0], false),
    (Thing::Box(OCHRE, 0), [253.0, 201.0], false), (Thing::Box(RUST, 1), [266.0, 201.0], false), (Thing::Box(WHITE_PAINT, 0), [281.0, 201.0], false), (Thing::Trailer(BLUE_PAINT), [257.0, 209.0], false),
    (Thing::Lorry(OCHRE), [276.0, 209.0], false), (Thing::Box(GREEN_PAINT, 0), [292.0, 207.0], true),
    // Before the warehouse.
    (Thing::Lorry(WHITE_PAINT), [276.0, 170.5], false), (Thing::Trailer(RUST), [296.0, 170.5], false),
    // Wagons on the sidings and on the line.
    (Thing::Wagon(RUST), [212.0, 221.0], false), (Thing::Wagon(GREEN_PAINT), [224.8, 221.0], false), (Thing::Flat, [237.6, 221.0], false), (Thing::Tank, [262.0, 221.0], false),
    (Thing::Tank, [275.0, 221.0], false), (Thing::Wagon(BRICK), [311.0, 221.0], false), (Thing::Wagon(RUST), [231.0, 241.0], false), (Thing::Flat, [256.0, 241.0], false),
    (Thing::Wagon(GREEN_PAINT), [289.0, 241.0], false), (Thing::Wagon(BRICK), [96.0, 230.5], false), (Thing::Tank, [109.0, 230.5], false), (Thing::Flat, [285.0, 230.5], false),
];

/// Street lamps along the road: where, and whether they stand on its north side.
const LAMPS: [(f32, bool); 10] = [(36.0, true), (66.0, false), (95.0, true), (126.0, false), (158.0, true), (214.0, false), (244.0, true), (272.0, false), (300.0, true), (326.0, false)];

/// Panel fences with wire on top: from, to, along x or z. Gaps between them are the ways in.
const FENCES: [([f32; 2], [f32; 2]); 20] = [
    // Behind and beside the customs yard.
    ([38.0, 214.0], [62.0, 214.0]), ([70.0, 214.0], [94.0, 214.0]), ([94.0, 189.0], [94.0, 201.0]), ([94.0, 206.0], [94.0, 214.0]), ([38.0, 193.0], [38.0, 214.0]),
    // The transformers.
    ([141.0, 212.0], [167.0, 212.0]), ([141.0, 190.0], [149.0, 190.0]), ([157.0, 190.0], [167.0, 190.0]), ([141.0, 190.0], [141.0, 203.0]), ([167.0, 190.0], [167.0, 212.0]),
    // Between the dormitories and the road.
    ([68.0, 170.0], [84.0, 170.0]), ([104.0, 170.0], [134.0, 170.0]),
    // The eastern containers and the back of the warehouse yard.
    ([248.0, 213.4], [262.0, 213.4]), ([272.0, 213.4], [296.0, 213.4]), ([246.0, 126.2], [270.0, 126.2]), ([278.0, 126.2], [302.0, 126.2]),
    ([302.0, 126.0], [302.0, 142.0]), ([302.0, 150.0], [302.0, 167.0]),
    // And at the gate.
    ([325.0, 174.0], [334.0, 174.0]), ([325.0, 185.0], [334.0, 185.0]),
];

/// Wooden sheds by the way down to the planks: from, to, and on which side the door is (0 north, 1 east, 3 west).
const SHEDS: [([f32; 2], [f32; 2], u8); 4] = [([137.0, 119.5], [142.5, 124.0], 0), ([146.0, 119.5], [152.0, 124.0], 0), ([156.0, 120.0], [161.0, 125.5], 3), ([138.0, 127.0], [144.0, 131.0], 1)];

/// Where small things lie about; what lies there is said by the seed.
const CLUTTER: [[f32; 2]; 73] = [
    [41.0, 189.0], [42.0, 211.0], [88.0, 188.0], [91.0, 196.0], [68.0, 205.0], [56.0, 197.0], [39.5, 203.0], [80.0, 212.0],
    [54.0, 130.8], [81.5, 131.5], [81.0, 145.0], [68.5, 158.0], [80.0, 158.0], [98.0, 159.0], [121.0, 159.0], [121.5, 144.5],
    [44.0, 120.5], [61.0, 121.0], [85.5, 120.5], [135.0, 120.0], [163.0, 129.0], [154.0, 131.0], [144.0, 125.5],
    [97.0, 188.0], [129.5, 188.0], [129.0, 196.0], [144.0, 193.0], [163.5, 210.0],
    [208.5, 189.0], [238.0, 208.0], [238.0, 189.0], [208.5, 199.0], [211.0, 127.5], [236.0, 154.0], [214.0, 158.0], [231.0, 162.0],
    [248.0, 128.0], [300.0, 130.0], [299.0, 165.0], [248.0, 165.0], [274.0, 128.0], [249.5, 190.0], [294.0, 189.0], [272.0, 196.0],
    [249.5, 211.0], [295.0, 197.0], [319.0, 189.0], [320.0, 204.0], [298.5, 201.0], [262.0, 215.5], [284.0, 215.5], [294.0, 216.0],
    [207.0, 176.8], [230.0, 174.8], [173.5, 184.4], [132.0, 184.0], [35.0, 184.5], [113.0, 201.5],
    [55.0, 170.0], [310.0, 202.0], [158.0, 128.0], [86.0, 172.0], [206.0, 226.0], [173.0, 226.0], [40.0, 226.5], [330.0, 226.5], [213.0, 190.0], [136.0, 172.0],
    [270.0, 204.5], [262.5, 196.8], [284.0, 205.0], [221.0, 164.0], [207.5, 170.0],
];

/// A box of something loose, by its corners and its heights over the ground.
fn stands(p: &mut Plan, x: [f32; 2], z: [f32; 2], y: [f32; 2], c: C) {
    p.stands([x[0], z[0]], [x[1], z[1]], [GROUND + y[0], GROUND + y[1]], Solid::Wall, c);
}

/// The same for something that lies along x or z, said in its own measure: how far along from its middle, how far aside, how high.
fn part(p: &mut Plan, at: [f32; 2], along_z: bool, a: [f32; 2], s: [f32; 2], y: [f32; 2], c: C) {
    let (x, z) = if along_z { ([at[0] + s[0], at[0] + s[1]], [at[1] + a[0], at[1] + a[1]]) } else { ([at[0] + a[0], at[0] + a[1]], [at[1] + s[0], at[1] + s[1]]) };
    stands(p, x, z, y, c);
}

fn shade(c: C, by: f32) -> C {
    c.map(|v| v * by)
}

/// A container: its sides ribbed, its doors at one end, a frame round its top and foot.
fn container(p: &mut Plan, at: [f32; 2], along_z: bool, lift: f32, c: C) {
    // Lighter than its name: under a dark sky the sides in shadow would else be black.
    let c = shade(c, 1.22);
    part(p, at, along_z, [-3.0, 3.0], [-1.2, 1.2], [lift + 0.1, lift + 2.55], c);
    part(p, at, along_z, [-3.04, 3.04], [-1.24, 1.24], [lift + 2.42, lift + 2.6], shade(c, 0.7));
    part(p, at, along_z, [-3.04, 3.04], [-1.24, 1.24], [lift, lift + 0.16], shade(c, 0.55));
    for k in 0..4 {
        let a = -2.25 + 1.5 * k as f32;
        part(p, at, along_z, [a - 0.07, a + 0.07], [-1.27, 1.27], [lift + 0.16, lift + 2.42], shade(c, 0.82));
    }
    for s in [-1.28f32, 1.25] {
        part(p, at, along_z, [0.9, 2.2], [s, s + 0.03], [lift + 1.5, lift + 2.1], [158.0, 154.0, 140.0]);
        part(p, at, along_z, [-2.2, -1.4], [s, s + 0.03], [lift + 0.16, lift + 0.8], shade(RUST, 0.9));
    }
    for s in [-0.6f32, 0.6] {
        part(p, at, along_z, [3.0, 3.06], [s - 0.03, s + 0.03], [lift + 0.3, lift + 2.3], DARK);
    }
}

fn wheels(p: &mut Plan, at: [f32; 2], along_z: bool, along: &[f32], wide: f32) {
    for a in along {
        for s in [-wide, wide - 0.35] {
            part(p, at, along_z, [a - 0.5, a + 0.5], [s, s + 0.35], [0.0, 1.0], TYRE);
            part(p, at, along_z, [a - 0.18, a + 0.18], [s - 0.03, s + 0.38], [0.32, 0.68], shade(STEEL, 0.9));
        }
    }
}

fn thing(p: &mut Plan, dice: &mut Rng, what: Thing, at: [f32; 2], along_z: bool) {
    let tint = 0.88 + 0.2 * dice.next_f32();
    match what {
        Thing::Lorry(c) => {
            let c = shade(c, tint);
            wheels(p, at, along_z, &[-2.9, -1.7, 2.6], 1.25);
            part(p, at, along_z, [-3.9, 3.6], [-0.9, 0.9], [0.6, 1.0], DARK);
            // The cab: a lower part, glass, a roof, lamps and a bumper.
            part(p, at, along_z, [2.0, 4.0], [-1.25, 1.25], [0.75, 1.9], c);
            part(p, at, along_z, [2.05, 3.8], [-1.22, 1.22], [1.9, 2.55], [44.0, 52.0, 58.0]);
            part(p, at, along_z, [2.0, 3.85], [-1.26, 1.26], [2.55, 2.8], c);
            part(p, at, along_z, [3.95, 4.08], [-1.0, -0.65], [0.95, 1.2], LIGHT);
            part(p, at, along_z, [3.95, 4.08], [0.65, 1.0], [0.95, 1.2], LIGHT);
            part(p, at, along_z, [3.9, 4.12], [-1.3, 1.3], [0.55, 0.85], DARK);
            // A box behind it, under canvas.
            let load = [PANEL, RUST, GREEN_PAINT, BLUE_PAINT][dice.below(4) as usize];
            part(p, at, along_z, [-4.0, 1.7], [-1.28, 1.28], [1.05, 3.3], shade(load, 0.95));
            for a in [-3.4, -1.9, -0.4, 1.1] {
                part(p, at, along_z, [a - 0.06, a + 0.06], [-1.31, 1.31], [1.05, 3.32], shade(load, 0.72));
            }
        }
        Thing::Van(c) => {
            let c = shade(c, tint);
            wheels(p, at, along_z, &[-1.5, 1.5], 1.05);
            part(p, at, along_z, [-2.4, 2.4], [-1.0, 1.0], [0.55, 1.35], c);
            part(p, at, along_z, [-2.4, 1.6], [-0.98, 0.98], [1.35, 2.3], c);
            part(p, at, along_z, [1.6, 2.1], [-0.9, 0.9], [1.35, 2.05], [40.0, 48.0, 54.0]);
            part(p, at, along_z, [-0.6, 1.4], [-1.01, 1.01], [1.45, 2.0], [46.0, 54.0, 60.0]);
            part(p, at, along_z, [2.38, 2.48], [-0.85, -0.55], [0.85, 1.05], LIGHT);
            part(p, at, along_z, [2.38, 2.48], [0.55, 0.85], [0.85, 1.05], LIGHT);
        }
        Thing::Wreck => {
            // Burnt out: no glass, rust, sunk on its rims.
            let c = shade(RUST, tint * 0.8);
            wheels(p, at, along_z, &[-1.3, 1.4], 0.95);
            part(p, at, along_z, [-2.2, 2.1], [-0.9, 0.9], [0.35, 0.95], c);
            part(p, at, along_z, [-1.1, 0.8], [-0.82, 0.82], [1.5, 1.62], shade(c, 0.6));
            for (a, s) in [(-1.1, -0.82), (-1.1, 0.74), (0.72, -0.82), (0.72, 0.74)] {
                part(p, at, along_z, [a, a + 0.08], [s, s + 0.08], [0.95, 1.5], shade(c, 0.55));
            }
        }
        Thing::Box(c, over) => {
            let c = shade(c, tint);
            container(p, at, along_z, 0.0, c);
            if over > 0 {
                let second = [RUST, BLUE_PAINT, OCHRE, RED_PAINT, GREEN_PAINT][dice.below(5) as usize];
                let shift = dice.range_f32(-0.25, 0.25);
                container(p, [at[0] + shift, at[1]], along_z, 2.6, shade(second, tint));
            }
        }
        Thing::Trailer(c) => {
            wheels(p, at, along_z, &[-2.2, -1.1], 1.25);
            part(p, at, along_z, [-3.1, 3.2], [-0.9, 0.9], [0.65, 1.0], DARK);
            part(p, at, along_z, [2.5, 2.75], [-0.75, -0.55], [0.0, 0.65], STEEL);
            part(p, at, along_z, [2.5, 2.75], [0.55, 0.75], [0.0, 0.65], STEEL);
            container(p, at, along_z, 1.0, shade(c, tint));
        }
        Thing::Wagon(c) => {
            let c = shade(c, tint);
            wagon_frame(p, at, along_z);
            part(p, at, along_z, [-5.6, 5.6], [-1.4, 1.4], [1.25, 3.5], c);
            part(p, at, along_z, [-5.7, 5.7], [-1.3, 1.3], [3.5, 3.72], shade(c, 0.6));
            for k in 0..5 {
                let a = -5.2 + 2.57 * k as f32;
                part(p, at, along_z, [a, a + 0.12], [-1.45, 1.45], [1.25, 3.5], shade(c, 0.78));
            }
            part(p, at, along_z, [-1.0, 1.0], [-1.46, 1.46], [1.4, 3.3], shade(c, 0.9));
        }
        Thing::Tank => {
            let c = shade([92.0, 92.0, 86.0], tint);
            wagon_frame(p, at, along_z);
            // Round in steps.
            for (half, y) in [(0.75, [1.25, 1.65]), (1.2, [1.65, 2.05]), (1.35, [2.05, 2.75]), (1.2, [2.75, 3.15]), (0.75, [3.15, 3.5])] {
                part(p, at, along_z, [-5.0, 5.0], [-half, half], y, c);
            }
            for a in [-3.0, 3.0] {
                part(p, at, along_z, [a - 0.12, a + 0.12], [-1.4, 1.4], [1.25, 3.2], shade(c, 0.6));
            }
            part(p, at, along_z, [-0.5, 0.5], [-0.5, 0.5], [3.5, 3.85], shade(c, 0.7));
        }
        Thing::Flat => {
            wagon_frame(p, at, along_z);
            part(p, at, along_z, [-5.6, 5.6], [-1.4, 1.4], [1.25, 1.4], WOOD);
            for a in [-5.4, -2.0, 1.8, 5.3] {
                for s in [-1.45, 1.33] {
                    part(p, at, along_z, [a, a + 0.12], [s, s + 0.12], [1.4, 2.1], shade(RUST, 0.8));
                }
            }
            let stacked = [WOOD, PANEL, RUST][dice.below(3) as usize];
            for (k, y) in [[1.4, 1.75], [1.75, 2.05]].into_iter().enumerate() {
                let in_ = 0.2 + 0.2 * k as f32;
                part(p, at, along_z, [-4.8 + in_, -0.8 - in_], [-1.1 + in_, 1.1 - in_], y, shade(stacked, 0.9));
            }
        }
    }
}

fn wagon_frame(p: &mut Plan, at: [f32; 2], along_z: bool) {
    for bogie in [-4.2, 4.2] {
        part(p, at, along_z, [bogie - 1.1, bogie + 1.1], [-0.85, 0.85], [0.35, 0.8], DARK);
        for a in [bogie - 0.65, bogie + 0.65] {
            part(p, at, along_z, [a - 0.4, a + 0.4], [-0.95, -0.75], [0.0, 0.8], shade(RUST, 0.6));
            part(p, at, along_z, [a - 0.4, a + 0.4], [0.75, 0.95], [0.0, 0.8], shade(RUST, 0.6));
        }
    }
    part(p, at, along_z, [-5.9, 5.9], [-1.15, 1.15], [0.8, 1.25], DARK);
    for a in [-6.25, 5.9] {
        part(p, at, along_z, [a, a + 0.35], [-0.15, 0.15], [0.85, 1.1], DARK);
    }
}

/// A panel fence along x or z: concrete slabs with posts between them, and two strands of wire over them.
fn fence(p: &mut Plan, dice: &mut Rng, a: [f32; 2], b: [f32; 2]) {
    let along_z = (b[1] - a[1]).abs() > (b[0] - a[0]).abs();
    let k = usize::from(along_z);
    let long = b[k] - a[k];
    let n = (long / 3.3).ceil().max(1.0) as usize;
    let step = long / n as f32;
    for i in 0..n {
        let from = a[k] + i as f32 * step;
        let mut middle = a;
        middle[k] = from + step / 2.0;
        let high = 2.1 + 0.08 * (dice.below(3) as f32);
        part(p, middle, along_z, [-step / 2.0, step / 2.0 - 0.14], [-0.07, 0.07], [0.0, high], shade(PANEL, 0.82 + 0.26 * dice.next_f32()));
        let mut post = a;
        post[k] = from + step - 0.07;
        part(p, post, along_z, [-0.09, 0.09], [-0.11, 0.11], [0.0, 2.75], shade(PANEL, 0.7));
    }
    for y in [2.45, 2.7] {
        let mut middle = a;
        middle[k] = a[k] + long / 2.0;
        part(p, middle, along_z, [-long / 2.0, long / 2.0], [-0.012, 0.012], [y, y + 0.025], DARK);
    }
}

/// A fence of posts and wire along a bank: one sees through it, nobody gets through or over it.
fn wire_fence(p: &mut Plan, x: f32, z: [f32; 2]) {
    let n = ((z[1] - z[0]) / 3.0).ceil().max(1.0) as usize;
    for i in 0..=n {
        let at = z[0] + (z[1] - z[0]) * i as f32 / n as f32;
        stands(p, [x - 0.05, x + 0.05], [at - 0.05, at + 0.05], [-0.5, 2.35], shade(PANEL, 0.9));
    }
    for y in [0.45, 1.05, 1.65, 2.2] {
        stands(p, [x - 0.008, x + 0.008], z, [y, y + 0.016], shade(STEEL, 0.9));
    }
}

/// A pylon of lattice that narrows upward, with three cross arms.
fn pylon(p: &mut Plan, [x, z]: [f32; 2], base: f32) {
    let c = shade(STEEL, 0.82);
    let half = |y: f32| 2.0 - 1.45 * (y / 22.0);
    for n in 0..5 {
        let (low, high) = (n as f32 * 4.4, (n + 1) as f32 * 4.4);
        let h = half(low + 2.2);
        for (dx, dz) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            stands(p, [x + dx * h - 0.09, x + dx * h + 0.09], [z + dz * h - 0.09, z + dz * h + 0.09], [base + low, base + high], c);
        }
        let h = half(high) + 0.1;
        for s in [-h, h] {
            stands(p, [x - h, x + h], [z + s - 0.05, z + s + 0.05], [base + high - 0.1, base + high], c);
            stands(p, [x + s - 0.05, x + s + 0.05], [z - h, z + h], [base + high - 0.1, base + high], c);
        }
    }
    for (y, arm) in [(16.5, 4.2), (19.5, 3.4), (22.0, 2.4)] {
        stands(p, [x - arm, x + arm], [z - 0.14, z + 0.14], [base + y, base + y + 0.22], c);
        for s in [-arm + 0.2, arm - 0.2] {
            stands(p, [x + s - 0.06, x + s + 0.06], [z - 0.06, z + 0.06], [base + y - 0.7, base + y], [80.0, 104.0, 100.0]);
        }
    }
}

/// A chimney of a boiler house: brick that narrows, with pale and red bands at its top.
fn chimney(p: &mut Plan, [x, z]: [f32; 2], high: f32) {
    let parts = 10;
    for n in 0..parts {
        let (low, top) = (high * n as f32 / parts as f32, high * (n + 1) as f32 / parts as f32);
        let h = 1.25 - 0.5 * n as f32 / parts as f32;
        let c = if n >= parts - 3 && n % 2 == 0 { WHITE_PAINT } else if n >= parts - 3 { RED_PAINT } else { shade(BRICK, if n % 2 == 0 { 1.0 } else { 0.92 }) };
        stands(p, [x - h, x + h], [z - h, z + h], [low, top], c);
    }
    stands(p, [x - 0.95, x + 0.95], [z - 0.95, z + 0.95], [high, high + 0.25], DARK);
}

/// A tower crane beside the building that was never finished.
fn crane(p: &mut Plan, [x, z]: [f32; 2]) {
    let c = shade(OCHRE, 1.05);
    stands(p, [x - 1.4, x + 1.4], [z - 1.4, z + 1.4], [0.0, 0.6], PANEL);
    for (dx, dz) in [(-0.6, -0.6), (0.6, -0.6), (-0.6, 0.6), (0.6, 0.6)] {
        stands(p, [x + dx - 0.07, x + dx + 0.07], [z + dz - 0.07, z + dz + 0.07], [0.6, 24.0], c);
    }
    for k in 1..12 {
        let y = 2.0 * k as f32;
        for s in [-0.6, 0.6] {
            stands(p, [x - 0.6, x + 0.6], [z + s - 0.04, z + s + 0.04], [y, y + 0.08], c);
            stands(p, [x + s - 0.04, x + s + 0.04], [z - 0.6, z + 0.6], [y + 1.0, y + 1.08], c);
        }
    }
    // The jib over the building, the short arm behind with its weights, and a hook that hangs.
    for y in [24.0, 25.1] {
        stands(p, [x - 20.0, x + 7.0], [z - 0.35, z - 0.23], [y, y + 0.14], c);
        stands(p, [x - 20.0, x + 7.0], [z + 0.23, z + 0.35], [y, y + 0.14], c);
    }
    for k in 0..14 {
        let a = x - 20.0 + 2.0 * k as f32;
        stands(p, [a, a + 0.1], [z - 0.35, z + 0.35], [24.0, 25.2], c);
    }
    stands(p, [x + 5.0, x + 7.0], [z - 0.8, z + 0.8], [22.9, 24.0], PANEL);
    stands(p, [x - 0.9, x - 0.1], [z - 1.3, z - 0.45], [22.6, 24.0], [52.0, 60.0, 66.0]);
    stands(p, [x - 13.02, x - 12.98], [z - 0.02, z + 0.02], [15.0, 24.0], DARK);
    stands(p, [x - 13.25, x - 12.75], [z - 0.12, z + 0.12], [14.4, 15.0], DARK);
}

/// Two hot pipes on supports along z, which rise over what has to pass under them: `over` from south to north.
fn pipes(p: &mut Plan, x: f32, z: [f32; 2], over: &[[f32; 2]]) {
    let (low, high, c) = (0.85, 4.6, [156.0, 152.0, 140.0]);
    let mut from = z[0];
    let mut runs = Vec::new();
    for o in over {
        runs.push((from, o[0], low));
        runs.push((o[0], o[1], high));
        // The rise on both sides.
        for at in [o[0], o[1]] {
            for dx in [-0.35, 0.35] {
                stands(p, [x + dx - 0.2, x + dx + 0.2], [at - 0.2, at + 0.2], [low, high + 0.4], c);
            }
        }
        from = o[1];
    }
    runs.push((from, z[1], low));
    for (a, b, y) in runs {
        for dx in [-0.35, 0.35] {
            stands(p, [x + dx - 0.2, x + dx + 0.2], [a, b], [y, y + 0.4], shade(c, if dx > 0.0 { 1.0 } else { 0.86 }));
        }
        // Wrappings and supports.
        let n = ((b - a) / 5.0).floor() as usize;
        for i in 0..=n {
            let at = a + (b - a) * (i as f32 + 0.5) / (n as f32 + 1.0);
            if y == low {
                stands(p, [x - 0.65, x + 0.65], [at - 0.14, at + 0.14], [0.0, low], shade(PANEL, 0.7));
            }
            stands(p, [x - 0.62, x + 0.62], [at + 0.7, at + 0.84], [y - 0.03, y + 0.43], shade(RUST, 0.8));
        }
    }
}

/// A transformer: its tank, ribs to cool it, and three bushings on top.
fn transformer(p: &mut Plan, [x, z]: [f32; 2]) {
    let c = [82.0, 96.0, 92.0];
    stands(p, [x - 2.1, x + 2.1], [z - 1.6, z + 1.6], [0.0, 0.25], PANEL);
    stands(p, [x - 1.4, x + 1.4], [z - 1.0, z + 1.0], [0.25, 2.4], c);
    stands(p, [x - 1.5, x + 1.5], [z - 1.1, z + 1.1], [2.4, 2.6], shade(c, 0.8));
    for k in 0..6 {
        let a = x - 1.2 + 0.48 * k as f32;
        for s in [-1.45, 1.2] {
            stands(p, [a, a + 0.14], [z + s, z + s + 0.25], [0.5, 2.2], shade(c, 0.9));
        }
    }
    for k in [-0.9, 0.0, 0.9] {
        stands(p, [x + k - 0.08, x + k + 0.08], [z - 0.08, z + 0.08], [2.6, 3.5], [150.0, 130.0, 100.0]);
        stands(p, [x + k - 0.17, x + k + 0.17], [z - 0.17, z + 0.17], [2.95, 3.05], [112.0, 80.0, 62.0]);
        stands(p, [x + k - 0.17, x + k + 0.17], [z - 0.17, z + 0.17], [3.25, 3.35], [112.0, 80.0, 62.0]);
    }
}

/// Small things that lie about, on a slab or in the grass: by their kind.
fn clutter(p: &mut Plan, dice: &mut Rng, [x, z]: [f32; 2], kind: u32) {
    let t = 0.85 + 0.25 * dice.next_f32();
    match kind % 8 {
        // A stack of pallets.
        0 => {
            for k in 0..1 + dice.below(3) {
                let y = 0.18 * k as f32;
                stands(p, [x - 0.6, x + 0.6], [z - 0.45, z + 0.45], [y + 0.11, y + 0.16], shade(WOOD, t));
                for s in [-0.4, 0.0, 0.4] {
                    stands(p, [x - 0.6, x + 0.6], [z + s - 0.04, z + s + 0.04], [y - 0.1, y + 0.11], shade(WOOD, t * 0.7));
                }
            }
        }
        // Tyres.
        1 => {
            for k in 0..1 + dice.below(4) {
                let (y, off) = (0.22 * k as f32, dice.range_f32(-0.06, 0.06));
                stands(p, [x - 0.42 + off, x + 0.42 + off], [z - 0.42, z + 0.42], [y - 0.1, y + 0.2], shade(TYRE, t));
            }
        }
        // Barrels.
        2 => {
            for k in 0..2 + dice.below(3) {
                let at = [x + 0.65 * (k % 2) as f32, z + 0.65 * (k / 2) as f32];
                let c = [[60.0, 84.0, 110.0], [128.0, 62.0, 40.0], [82.0, 96.0, 70.0]][dice.below(3) as usize];
                p.things.push(Out::Barrel { c }.stands(at, Some(GROUND), 0));
            }
        }
        // A drum of cable.
        3 => {
            for s in [-0.55, 0.4] {
                stands(p, [x - 0.75, x + 0.75], [z + s, z + s + 0.15], [-0.1, 1.5], shade(WOOD, t * 0.95));
            }
            stands(p, [x - 0.4, x + 0.4], [z - 0.4, z + 0.4], [0.35, 1.15], DARK);
        }
        // Sacks, one on another.
        4 => {
            for k in 0..5 {
                let (a, y) = (x - 0.7 + 0.55 * (k % 3) as f32, 0.22 * (k / 3) as f32);
                stands(p, [a, a + 0.5], [z - 0.35, z + 0.35], [y - 0.1, y + 0.22], shade([150.0, 132.0, 100.0], t * (0.9 + 0.05 * k as f32)));
            }
        }
        // Blocks of concrete.
        5 => {
            stands(p, [x - 0.9, x + 0.9], [z - 0.35, z + 0.35], [-0.1, 0.75], shade(PANEL, t));
            stands(p, [x - 0.9, x + 0.9], [z - 0.15, z + 0.15], [0.75, 0.95], shade(PANEL, t * 0.9));
        }
        // Rubble and broken planks.
        6 => {
            for _ in 0..6 {
                let (a, b) = (x + dice.range_f32(-1.0, 1.0), z + dice.range_f32(-1.0, 1.0));
                let (wide, deep, high) = (dice.range_f32(0.15, 0.7), dice.range_f32(0.12, 0.5), dice.range_f32(0.05, 0.3));
                stands(p, [a, a + wide], [b, b + deep], [-0.1, high], shade([[112.0, 100.0, 88.0], BRICK, WOOD][dice.below(3) as usize], t));
            }
        }
        // A skip.
        _ => {
            let c = shade([GREEN_PAINT, RUST, BLUE_PAINT][dice.below(3) as usize], t);
            stands(p, [x - 1.5, x + 1.5], [z - 0.8, z + 0.8], [0.15, 1.15], c);
            stands(p, [x - 1.6, x + 1.6], [z - 0.9, z + 0.9], [1.15, 1.25], shade(c, 0.7));
            for a in [-1.0, 1.0] {
                stands(p, [x + a - 0.1, x + a + 0.1], [z - 0.88, z + 0.88], [-0.1, 1.15], shade(c, 0.6));
            }
        }
    }
}

/// A camp fire: a ring of stones, crossed logs, a flame over them.
fn camp_fire(p: &mut Plan, [x, z]: [f32; 2]) {
    for k in 0..8 {
        let a = k as f32 * PI / 4.0;
        let (sx, sz) = (x + 0.62 * a.cos(), z + 0.62 * a.sin());
        stands(p, [sx - 0.14, sx + 0.14], [sz - 0.14, sz + 0.14], [-0.1, 0.2], [96.0, 92.0, 84.0]);
    }
    stands(p, [x - 0.5, x + 0.5], [z - 0.07, z + 0.07], [0.02, 0.16], BARK);
    stands(p, [x - 0.07, x + 0.07], [z - 0.5, z + 0.5], [0.06, 0.2], BARK);
    for (dx, dz, half, high, c) in [(0.0, 0.0, 0.24, 0.75, [236.0, 118.0, 30.0]), (0.03, -0.02, 0.13, 1.25, [252.0, 190.0, 66.0]), (-0.24, 0.16, 0.09, 0.6, [214.0, 84.0, 24.0]), (0.22, 0.2, 0.08, 0.5, [255.0, 214.0, 100.0])] {
        stands(p, [x + dx - half, x + dx + half], [z + dz - half, z + dz + half], [0.1, high], c);
    }
}

/// The road bridge of concrete slabs on piers, with parapets and a rail over them that nobody gets over.
fn road_bridge(p: &mut Plan) {
    let ([a, b], [lo, hi]) = (CROSSINGS[0], RIVER);
    let (from, to) = (lo - 1.0, hi + 1.0);
    p.stands([from, a], [to, b], [GROUND - 0.3, GROUND], Solid::Floor, maps::ASPHALT);
    for z in [a, b - 0.3] {
        stands(p, [from, to], [z, z + 0.3], [-0.85, -0.3], PANEL);
        stands(p, [from, to], [z, z + 0.3], [0.0, 0.9], shade(PANEL, 1.05));
        for y in [1.3, 1.8] {
            stands(p, [from, to], [z + 0.11, z + 0.19], [y, y + 0.07], STEEL);
        }
        let mut x = from;
        while x <= to {
            stands(p, [x - 0.06, x + 0.06], [z + 0.09, z + 0.21], [0.9, 1.87], STEEL);
            x += 2.33;
        }
    }
    // Two piers with their caps, and the abutments, which also keep whoever wades from coming up under the deck.
    for x in [184.0, 193.4] {
        stands(p, [x, x + 0.9], [a + 0.9, b - 0.9], [-5.6, -0.75], shade(PANEL, 0.72));
        stands(p, [x - 0.3, x + 1.2], [a + 0.4, b - 0.4], [-0.75, -0.3], shade(PANEL, 0.8));
    }
    for x in [lo + 3.6, hi - 4.2] {
        stands(p, [x, x + 0.6], [a, b], [-4.5, -0.32], shade(PANEL, 0.66));
    }
    // The line down the middle, slab by slab.
    let mut x = from + 3.0;
    while x < to - 2.0 {
        p.stands([x, (a + b) / 2.0 - 0.06], [x + 2.2, (a + b) / 2.0 + 0.06], [GROUND, GROUND + 0.012], Solid::Floor, [170.0, 166.0, 150.0]);
        x += 5.5;
    }
}

/// The railway bridge of steel: a deck of plates between two trusses, open so that one sees and shoots through them.
fn rail_bridge(p: &mut Plan) {
    let ([a, b], [lo, hi]) = (CROSSINGS[1], RIVER);
    let (from, to) = (lo - 1.0, hi + 1.0);
    let c = [90.0, 66.0, 52.0];
    p.stands([from, a], [to, b], [GROUND - 0.18, GROUND], Solid::Floor, super::foundry::STEEL);
    let n = 8;
    let step = (to - from) / n as f32;
    for z in [a - 0.05, b - 0.15] {
        // Girders below the deck, low chords and the top chord.
        stands(p, [from, to], [z, z + 0.2], [-0.9, -0.18], shade(c, 0.8));
        for (y, t) in [(0.5, 0.1), (1.05, 0.1), (1.75, 0.12), (3.9, 0.24)] {
            stands(p, [from, to], [z + 0.04, z + 0.16], [y, y + t], c);
        }
        for i in 0..=n {
            let x = from + i as f32 * step;
            stands(p, [x - 0.12, x + 0.12], [z, z + 0.2], [0.0, 4.14], c);
        }
        // The braces of each field go up and down by turns, in short pieces.
        for i in 0..n {
            for k in 0..4 {
                let t = (k as f32 + 0.5) / 4.0;
                let x = from + (i as f32 + t) * step;
                let y = 0.2 + 3.7 * if i % 2 == 0 { t } else { 1.0 - t };
                stands(p, [x - step / 13.0, x + step / 13.0], [z + 0.06, z + 0.14], [y - 0.47, y + 0.47], shade(c, 0.9));
            }
        }
    }
    for i in 0..=n {
        let x = from + i as f32 * step;
        stands(p, [x - 0.08, x + 0.08], [a - 0.05, b + 0.05], [4.14, 4.3], shade(c, 0.85));
    }
    stands(p, [188.5, 189.7], [a + 0.6, b - 0.6], [-5.6, -0.9], shade(PANEL, 0.66));
    for x in [lo + 3.6, hi - 4.2] {
        stands(p, [x, x + 0.6], [a, b], [-4.5, -0.2], shade(PANEL, 0.6));
    }
}

/// The plank way low over the water, on posts, narrow and without a rail.
fn plank_way(p: &mut Plan, dice: &mut Rng) {
    let ([a, b], [lo, hi]) = (CROSSINGS[2], RIVER);
    let (from, to) = (lo + 6.6, hi - 6.6);
    let y = |v: f32| v - GROUND;
    let mid = (a + b) / 2.0;
    let mut x = from;
    while x < to - 0.05 {
        let end = (x + dice.range_f32(1.2, 2.4)).min(to);
        let wide = dice.range_f32(0.55, 0.65);
        p.stands([x, mid - wide], [end, mid + wide], [0.22, 0.4], Solid::Floor, maps::PLANKS);
        for dz in [-wide, wide - 0.14] {
            stands(p, [x + 0.05, x + 0.19], [mid + dz, mid + dz + 0.14], [y(-1.4), y(0.22)], shade(WOOD, 0.6));
        }
        x = end;
    }
}

/// Clumps of reed at the edge of the water on both sides, thicker about the planks.
fn reeds(p: &mut Plan, dice: &mut Rng) {
    let [lo, hi] = RIVER;
    for n in 0..44 {
        let z = if n < 16 { if n % 2 == 0 { dice.range_f32(108.0, 115.6) } else { dice.range_f32(120.4, 128.0) } } else { dice.range_f32(106.0, 253.0) };
        if CROSSINGS.iter().any(|c| z > c[0] - 1.4 && z < c[1] + 1.4) {
            continue;
        }
        let x = if n % 3 == 0 { hi - dice.range_f32(6.4, 9.0) } else { lo + dice.range_f32(6.4, 9.0) };
        for _ in 0..if n < 16 { 7 } else { 4 } {
            let (a, b) = (x + dice.range_f32(-0.6, 0.6), z + dice.range_f32(-0.8, 0.8));
            let top = dice.range_f32(1.0, 1.9);
            stands(p, [a - 0.024, a + 0.024], [b - 0.024, b + 0.024], [-GROUND - 0.5, -GROUND + top], shade(REED, 0.75 + 0.35 * dice.next_f32()));
            if dice.below(3) == 0 {
                stands(p, [a - 0.035, a + 0.035], [b - 0.035, b + 0.035], [-GROUND + top, -GROUND + top + 0.18], shade(BARK, 0.9));
            }
        }
    }
}

/// Rails on their sleepers along x at a z, from one place to another.
fn track(p: &mut Plan, z: f32, x: [f32; 2], on_deck: bool) {
    for dz in [-0.75, 0.75] {
        p.stands([x[0], z + dz - 0.04], [x[1], z + dz + 0.04], [GROUND, GROUND + 0.1], Solid::Floor, [86.0, 66.0, 56.0]);
    }
    let mut at = x[0] + 0.5;
    let step = if on_deck { 0.75 } else { 2.9 };
    while at < x[1] - 0.25 {
        p.stands([at, z - 1.25], [at + 0.26, z + 1.25], [GROUND, GROUND + 0.015], Solid::Floor, if on_deck { [58.0, 46.0, 36.0] } else { [82.0, 66.0, 50.0] });
        at += step;
    }
}

/// A wooden shed: plank walls with a door, a roof of sheets that hangs over, a chest inside.
fn shed(p: &mut Plan, dice: &mut Rng, (lo, hi, door): ([f32; 2], [f32; 2], u8)) {
    let c = shade([158.0, 136.0, 110.0], 0.85 + 0.3 * dice.next_f32());
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    // Each wall in two parts and a lintel where the door is. `k`: the axis it runs along.
    let wall = |p: &mut Plan, x: [f32; 2], z: [f32; 2], open: bool, k: usize| {
        if !open {
            stands(p, x, z, [-0.2, 2.3], c);
            return;
        }
        let (mut a, mut b) = ([x, z], [x, z]);
        a[k][1] = mid[k] - 0.65;
        b[k][0] = mid[k] + 0.65;
        stands(p, a[0], a[1], [-0.2, 2.3], c);
        stands(p, b[0], b[1], [-0.2, 2.3], c);
        let mut over = [x, z];
        over[k] = [mid[k] - 0.65, mid[k] + 0.65];
        stands(p, over[0], over[1], [2.1, 2.3], c);
    };
    wall(p, [lo[0], hi[0]], [hi[1] - 0.12, hi[1]], door == 0, 0);
    wall(p, [lo[0], hi[0]], [lo[1], lo[1] + 0.12], false, 0);
    wall(p, [lo[0], lo[0] + 0.12], [lo[1] + 0.12, hi[1] - 0.12], door == 3, 1);
    wall(p, [hi[0] - 0.12, hi[0]], [lo[1] + 0.12, hi[1] - 0.12], door == 1, 1);
    for x in [lo[0], hi[0] - 0.14] {
        for z in [lo[1], hi[1] - 0.14] {
            stands(p, [x - 0.01, x + 0.15], [z - 0.01, z + 0.15], [0.0, 2.35], shade(c, 0.65));
        }
    }
    let roof = shade(if dice.below(2) == 0 { RUST } else { [104.0, 108.0, 108.0] }, 0.9);
    stands(p, [lo[0] - 0.35, hi[0] + 0.35], [lo[1] - 0.35, hi[1] + 0.35], [2.35, 2.47], roof);
    stands(p, [lo[0] - 0.1, hi[0] + 0.1], [mid[1] - 0.9, mid[1] + 0.9], [2.47, 2.66], shade(roof, 0.9));
    stands(p, [lo[0] - 0.05, hi[0] + 0.05], [mid[1] - 0.25, mid[1] + 0.25], [2.66, 2.82], shade(roof, 0.8));
    // Battens over the joints of the planks, a window boarded up, and firewood stacked along the back.
    let mut x = lo[0] + 0.3;
    while x < hi[0] - 0.5 {
        // A plank that is newer, older or gone green stands a finger out of the wall.
        let tone = shade(c, [0.62, 0.8, 1.15, 1.3][dice.below(4) as usize]);
        stands(p, [x, x + 0.22], [lo[1] - 0.025, lo[1]], [0.05, 2.25], tone);
        if door != 0 {
            stands(p, [x + 0.3, x + 0.5], [hi[1], hi[1] + 0.025], [0.05, 2.25], shade(tone, 0.9));
        }
        x += 0.62;
    }
    stands(p, [mid[0] - 0.55, mid[0] + 0.55], [lo[1] - 0.07, lo[1]], [1.1, 1.75], [38.0, 40.0, 42.0]);
    stands(p, [mid[0] - 0.65, mid[0] + 0.65], [lo[1] - 0.09, lo[1]], [1.36, 1.46], shade(c, 1.2));
    for k in 0..3 {
        let up = 0.28 * k as f32;
        stands(p, [lo[0] + 0.2 * k as f32, mid[0] - 0.9], [lo[1] - 0.6, lo[1] - 0.1], [up - 0.1, up + 0.26], shade([128.0, 98.0, 66.0], 0.7 + 0.15 * k as f32));
    }
    // Against a wall that has no door.
    let (at, side) = match door { 0 => ([mid[0], lo[1] + 0.12], 0), 3 => ([hi[0] - 0.12, mid[1]], 3), _ => ([lo[0] + 0.12, mid[1]], 1) };
    p.chest(if dice.below(2) == 0 { Chest::Crate } else { Chest::Tools }, at, side, GROUND, Use::Workshop);
}

/// A dormitory: a stair hall at the west end, and along a corridor small rooms on both sides, each a house of its own, two and two joined by a door.
struct Dorm {
    at: [f32; 2],
    per_side: usize,
    storeys: u32,
    /// Which rooms are locked: side (0 south), storey, number.
    locked: Vec<(usize, u32, usize)>,
    /// A stair of steel outside its far end, up to the first storey.
    escape: bool,
}

const ROOM: [f32; 2] = [4.0, 4.4];
const HALL_W: f32 = 4.2;
const CORRIDOR: f32 = 2.2;

impl Dorm {
    fn long(&self) -> f32 {
        HALL_W + self.per_side as f32 * (ROOM[0] + 0.2)
    }

    fn deep(&self) -> f32 {
        2.0 * ROOM[1] + CORRIDOR + 0.4
    }

    fn whole(&self) -> ([f32; 2], [f32; 2]) {
        (self.at, [self.at[0] + self.long(), self.at[1] + self.deep()])
    }

    /// A house of it, with floors in the upper storeys. `out`: how far they reach over each side (x low, x high, z low, z high), half way to the next house, so that
    /// one walks through the doors between them.
    fn house(&self, p: &mut Plan, lo: [f32; 2], hi: [f32; 2], out: [f32; 4], works: Works, gaps: &[(u32, usize, Gap)]) -> House {
        let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: self.storeys, works, gaps });
        for k in 1..self.storeys {
            let y = GROUND + k as f32 * STOREY;
            p.slab([lo[0] - out[0], lo[1] - out[2]], [hi[0] + out[1], hi[1] + out[3]], [y - SLAB, y], &[]);
        }
        home
    }

    fn build(&self, p: &mut Plan, dice: &mut Rng) {
        let [x0, z0] = self.at;
        let rows = [z0, z0 + ROOM[1] + 0.4 + CORRIDOR];
        let (cz0, cz1) = (z0 + ROOM[1] + 0.2, z0 + ROOM[1] + 0.2 + CORRIDOR);
        let first = x0 + HALL_W + 0.2;
        let room_x = |i: usize| [first + i as f32 * (ROOM[0] + 0.2), first + i as f32 * (ROOM[0] + 0.2) + ROOM[0]];
        // The doors of the rooms onto the corridor, where the wall of the corridor has a hole.
        let door_at = |i: usize, side: usize| {
            let x = room_x(i);
            amid(x[0] + if (i + side) % 2 == 0 { 1.2 } else { ROOM[0] - 1.2 })
        };
        for (side, z) in rows.into_iter().enumerate() {
            for i in 0..self.per_side {
                let x = room_x(i);
                let (corridor, outer) = if side == 0 { (0, 2) } else { (2, 0) };
                let between = amid(z + if side == 0 { 1.1 } else { ROOM[1] - 1.1 });
                let mut gaps = Vec::new();
                for s in 0..self.storeys {
                    gaps.push((s, corridor, Gap::Door(door_at(i, side))));
                    gaps.push((s, outer, Gap::Window((x[0] + x[1]) / 2.0)));
                    // Two and two are joined, unless one of them is locked.
                    let pair = i ^ 1;
                    let locked = self.locked.iter().any(|l| l.0 == side && l.1 == s && (l.2 == i || l.2 == pair));
                    if pair < self.per_side && !locked {
                        if i % 2 == 0 {
                            gaps.push((s, 1, Gap::Door(between)));
                        } else {
                            gaps.push((s, 3, Gap::Hole(between - HALF_SINGLE, between + HALF_SINGLE, 0.0, 2.2)));
                        }
                    }
                }
                let joined = |on: bool| if on { 0.1 } else { 0.0 };
                let out = [joined(i % 2 == 1), joined(i % 2 == 0 && i + 1 < self.per_side), joined(side == 1), joined(side == 0)];
                let home = self.house(p, [x[0], z], [x[1], z + ROOM[1]], out, Works::Lit, &gaps);
                // Before the hole in the wall from the next room furniture is not to stand: it does not know of it.
                if i % 2 == 1 {
                    for s in 0..self.storeys {
                        let y = GROUND + s as f32 * STOREY;
                        p.solid([x[0] + 0.1, between - 0.7], [x[0] + 1.2, between + 0.7], [y, y + 0.07], Solid::Floor);
                    }
                }
                p.roof(home);
            }
        }
        // The corridor: its holes match the doors of the rooms; a window at its far end and a door out below.
        let end = first + self.per_side as f32 * (ROOM[0] + 0.2) - 0.2;
        let mid = (cz0 + cz1) / 2.0;
        let mut gaps = Vec::new();
        for s in 0..self.storeys {
            for i in 0..self.per_side {
                for side in 0..2 {
                    let at = door_at(i, side);
                    gaps.push((s, if side == 0 { 2 } else { 0 }, Gap::Hole(at - HALF_SINGLE, at + HALF_SINGLE, 0.0, 2.2)));
                }
            }
            gaps.push((s, 3, Gap::Hole(mid - 0.8, mid + 0.8, 0.0, 2.4)));
            gaps.push((s, 1, if s == 0 || s == 1 && self.escape { Gap::Door(mid) } else { Gap::Window(mid) }));
        }
        let home = self.house(p, [first, cz0], [end, cz1], [0.1, 0.0, 0.1, 0.1], Works::Lit, &gaps);
        // A runner on the floor: furniture keeps off what something lies on already, and the corridor stays free.
        for s in 0..self.storeys {
            let y = GROUND + s as f32 * STOREY;
            p.solid([first + 0.15, cz0 + 0.15], [end - 0.15, cz1 - 0.15], [y, y + 0.07], Solid::Floor);
        }
        p.roof(home);
        // The stair hall: flights side by side along its west wall, and an open strip to the corridor.
        let (hall_hi, flights) = ([x0 + HALL_W, z0 + self.deep()], [x0 + 0.85, x0 + 2.25]);
        // A walker gets onto a flight only if a place of the net lies on its first step: so it begins on a whole half metre.
        let foot = z0 + 2.5;
        let mut gaps = vec![(0, 2, Gap::Door(x0 + 3.4)), (0, 0, Gap::Door(x0 + 2.4)), (0, 3, Gap::Window(z0 + 9.0))];
        for s in 0..self.storeys {
            gaps.push((s, 1, Gap::Hole(mid - 0.8, mid + 0.8, 0.0, 2.4)));
            if s > 0 {
                gaps.extend([(s, 2, Gap::Window(x0 + 2.0)), (s, 0, Gap::Window(x0 + 2.0)), (s, 3, Gap::Window(z0 + 8.0))]);
            }
        }
        let mut home = p.walls(&Room { lo: self.at, hi: hall_hi, floor: GROUND, storeys: self.storeys, works: Works::Lit, gaps: &gaps });
        let on = |x: f32, s: u32, z: f32| [x, GROUND + s as f32 * STOREY, z];
        for s in 0..self.storeys - 1 {
            let (x, up) = (flights[s as usize % 2], s % 2 == 0);
            let y = GROUND + s as f32 * STOREY;
            if up {
                p.flight([x, foot], 1, 1.0, 0.65, y, None);
            } else {
                p.flight([x, foot + RUN], 1, -1.0, 0.65, y, None);
            }
            p.slab(self.at, [hall_hi[0] + 0.1, hall_hi[1]], [y + STOREY - SLAB, y + STOREY], &[([x - 0.65, foot], [x + 0.65, foot + RUN])]);
            let ends = if up { (on(x, s, foot - 0.6), on(x, s + 1, foot + RUN + 0.6)) } else { (on(x, s, foot + RUN + 0.6), on(x, s + 1, foot - 0.6)) };
            if s == 0 { home.stairs = Some(ends) } else { home.upper = Some(ends) }
        }
        // Mats where nothing is to be put.
        for s in 0..self.storeys {
            let y = GROUND + s as f32 * STOREY;
            p.solid([x0 + 3.0, z0 + 0.3], [x0 + HALL_W - 0.15, z0 + self.deep() - 0.3], [y, y + 0.07], Solid::Floor);
            p.solid([x0 + 0.3, foot + RUN + 0.2], [x0 + 3.0, foot + RUN + 1.6], [y, y + 0.07], Solid::Floor);
        }
        p.roof(home);
        // Who the rooms belong to: one entry for the whole of each storey.
        let (lo, hi) = self.whole();
        for s in 0..self.storeys {
            p.rooms.push((Use::Lockers, Area { lo, hi, y: GROUND + s as f32 * STOREY }));
        }
        // Locks, and what is to be searched: lockers at the side walls of rooms, the rich ones behind locks.
        for (side, z) in rows.into_iter().enumerate() {
            for i in 0..self.per_side {
                for s in 0..self.storeys {
                    let floor = GROUND + s as f32 * STOREY;
                    let locked = self.locked.contains(&(side, s, i));
                    let x = room_x(i);
                    if locked {
                        let wall = if side == 0 { z + ROOM[1] } else { z };
                        p.locks.push(([door_at(i, side), floor, wall], STRONG_KEY));
                    }
                    if locked || dice.below(3) == 0 {
                        // Beside the door, on the side wall that has no door to the next room.
                        let west = i % 2 == 0;
                        let at = [if west { x[0] + 0.1 } else { x[1] - 0.1 }, z + if side == 0 { 3.5 } else { 0.9 }];
                        p.chest(if dice.below(2) == 0 { Chest::Locker } else { Chest::Cabinet }, at, if west { 1 } else { 3 }, floor, if locked { Use::Strongroom } else { Use::Lockers });
                    }
                }
            }
        }
        // Things on the floor of the corridor.
        for s in 0..self.storeys {
            p.floors.push(([dice.range_f32(first + 2.0, end - 2.0), GROUND + s as f32 * STOREY + 0.07, mid], Use::Lockers));
        }
        if self.escape {
            // The stair begins on a whole half metre, as the flights inside do. A landing at the door, with a rail about it.
            let (a, foot, up) = (end + 0.1, 133.5, GROUND + STOREY);
            let (x, head) = (a + 1.0, foot + RUN);
            p.flight([x, foot], 1, 1.0, 0.7, GROUND, Some(STEEL));
            p.stands([a, head], [x + 0.75, head + 1.8], [up - 0.12, up], Solid::Floor, super::foundry::STEEL);
            p.rail([x + 0.7, head], [x + 0.7, head + 1.75], up);
            p.rail([a + 0.05, head + 1.75], [x + 0.7, head + 1.75], up);
            for (u, v) in [(x + 0.55, head + 0.1), (x + 0.55, head + 1.55)] {
                stands(p, [u, u + 0.15], [v, v + 0.15], [0.0, STOREY - 0.12], STEEL);
            }
        }
        // What hangs on it outside: canopies over the doors, drainpipes, bands between the storeys, a cornice and what stands on the roof.
        let top = self.storeys as f32 * STOREY;
        for (x, z) in [(x0 + 3.4, lo[1] - 0.75), (x0 + 2.4, hi[1] + 0.1)] {
            stands(p, [x - 1.1, x + 1.1], [z, z + 0.65], [2.45, 2.58], shade(RUST, 0.8));
        }
        for (z, out) in [(lo[1] - 0.22, -1.0f32), (hi[1] + 0.1, 1.0)] {
            for i in 0..=self.per_side {
                let x = if i == self.per_side { end + 0.05 } else { room_x(i)[0] - 0.1 };
                stands(p, [x - 0.06, x + 0.06], [z, z + 0.12], [0.0, top], shade(DARK, 1.4));
            }
            stands(p, [lo[0], hi[0]], [z, z + 0.12], [top - 0.22, top + 0.1], shade(BRICK, 0.7));
            let near = z + if out > 0.0 { 0.0 } else { 0.06 };
            for s in 1..self.storeys {
                stands(p, [lo[0], hi[0]], [near, near + 0.06], [s as f32 * STOREY - 0.24, s as f32 * STOREY + 0.02], shade(BRICK, 0.75));
            }
        }
        for _ in 0..7 {
            let (x, z) = (dice.range_f32(lo[0] + 0.5, hi[0] - 2.0), dice.range_f32(lo[1] + 0.5, hi[1] - 2.0));
            let (wide, high) = (dice.range_f32(0.5, 1.4), dice.range_f32(0.4, 1.3));
            stands(p, [x, x + wide], [z, z + 0.7], [top, top + high], shade(PANEL, dice.range_f32(0.6, 0.9)));
        }
    }
}

/// So that no furniture comes into a hall by itself: what stands in it is put there here. Something lies on all of its floor, a hand high.
fn bare_floor(p: &mut Plan, home: &House) {
    p.solid([home.lo[0] + 0.12, home.lo[1] + 0.12], [home.hi[0] - 0.12, home.hi[1] - 0.12], [home.floor, home.floor + 0.07], Solid::Floor);
}

/// The houses that are not dormitories, and then those. Their furniture comes by itself, by the rooms.
fn houses(p: &mut Plan, dice: &mut Rng) {
    // The warehouse: tall, of sheets, with wide doors on the long sides and small ones at the ends.
    let (lo, hi) = ([250.0, 130.0], [298.0, 162.0]);
    let wide = |a: f32, b: f32| Gap::Hole(a, b, 0.0, 3.0);
    let mut gaps = vec![(0, 0, wide(261.0, 266.0)), (0, 0, wide(283.0, 288.0)), (0, 2, wide(272.0, 276.0)), (0, 3, Gap::Door(146.0)), (0, 1, Gap::Door(140.0)), (0, 1, Gap::Door(155.0))];
    for k in 0..9 {
        let x = 252.5 + 5.0 * k as f32;
        gaps.push((1, 0, Gap::Window(x)));
        gaps.push((1, 2, Gap::Window(x + 1.5)));
    }
    for x in [253.5, 256.5, 270.5, 275.5, 279.0, 292.0, 295.0] {
        gaps.push((0, 0, Gap::Window(x)));
    }
    for x in [253.0, 258.0, 263.0, 268.0, 280.0, 285.0, 290.0, 295.0] {
        gaps.push((0, 2, Gap::Window(x)));
    }
    gaps.extend([134.0, 150.0, 158.0].into_iter().flat_map(|z| [(1, 1, Gap::Window(z)), (1, 3, Gap::Window(z))]));
    let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 2, works: Works::Lit, gaps: &gaps });
    bare_floor(p, &home);
    p.roof(home);
    p.rooms.push((Use::Stores, Area { lo, hi, y: GROUND }));
    // The boiler house.
    let (lo, hi) = ([210.0, 190.0], [230.0, 208.0]);
    let gaps = [(0, 2, wide(217.0, 221.0)), (0, 3, Gap::Door(200.0)), (0, 0, Gap::Door(214.0)), (0, 0, wide(221.0, 225.0)), (0, 1, Gap::Window(195.0)), (0, 1, Gap::Window(205.0)), (0, 3, Gap::Window(193.0)), (0, 2, Gap::Window(213.0)), (0, 2, Gap::Window(226.5)), (1, 1, Gap::Window(196.0)), (1, 0, Gap::Window(214.0)), (1, 0, Gap::Window(227.0)), (1, 2, Gap::Window(214.0)), (1, 2, Gap::Window(226.0)), (1, 0, Gap::Window(220.0)), (1, 3, Gap::Window(196.0))];
    let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 2, works: Works::Lit, gaps: &gaps });
    bare_floor(p, &home);
    p.roof(home);
    p.rooms.push((Use::Pumps, Area { lo, hi, y: GROUND }));
    // The garages: one long house, a wide door to each.
    let (lo, hi) = ([45.0, 110.5], [85.0, 117.5]);
    let gaps: Vec<(u32, usize, Gap)> = (0..7).map(|k| (0, 0, Gap::Hole(46.2 + 5.6 * k as f32, 49.6 + 5.6 * k as f32, 0.0, 2.6))).chain([(0, 3, Gap::Door(114.0))]).collect();
    let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 1, works: Works::Hall, gaps: &gaps });
    p.roof(home);
    p.rooms.push((Use::Workshop, Area { lo, hi, y: GROUND }));
    // The shop of the petrol station.
    let (lo, hi) = ([117.0, 190.0], [127.0, 199.0]);
    let gaps = [(0, 3, Gap::Door(194.0)), (0, 2, Gap::Window(120.0)), (0, 2, Gap::Window(124.0)), (0, 0, Gap::Door(124.0)), (0, 1, Gap::Window(194.0))];
    let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 1, works: Works::Lit, gaps: &gaps });
    p.roof(home);
    p.rooms.push((Use::Canteen, Area { lo, hi, y: GROUND }));
    // The house of the customs in the east, and behind a door of its own the strongroom.
    let (lo, hi) = ([299.0, 188.0], [311.0, 197.0]);
    let between = amid(192.5);
    let gaps = [(0, 2, Gap::Door(305.0)), (0, 3, Gap::Door(193.0)), (0, 0, Gap::Window(302.0)), (0, 0, Gap::Window(308.0)), (0, 2, Gap::Window(301.0)), (0, 2, Gap::Window(309.0)), (0, 1, Gap::Door(between))];
    let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 1, works: Works::Lit, gaps: &gaps });
    p.roof(home);
    p.rooms.push((Use::Office, Area { lo, hi, y: GROUND }));
    let (lo, hi) = ([311.2, 188.0], [317.0, 197.0]);
    // A slit high in its wall lets in a little light.
    let gaps = [(0, 3, Gap::Hole(between - HALF_SINGLE, between + HALF_SINGLE, 0.0, 2.2)), (0, 0, Gap::Hole(313.3, 315.0, 1.75, 2.15))];
    let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 1, works: Works::Lit, gaps: &gaps });
    p.solid([lo[0] + 0.1, between - 0.8], [lo[0] + 1.5, between + 0.8], [GROUND, GROUND + 0.07], Solid::Floor);
    p.roof(home);
    p.rooms.push((Use::Strongroom, Area { lo, hi, y: GROUND }));
    p.locks.push(([311.0, GROUND, between], STRONG_KEY));
    // Two booths of the customs of the west, beside the road.
    for (x, z) in [(50.0, 186.5), (50.0, 168.5)] {
        let (lo, hi) = ([x, z], [x + 4.5, z + 4.0]);
        let gaps = [(0, 1, Gap::Door(z + 2.0)), (0, 3, Gap::Window(z + 2.0)), (0, 0, Gap::Window(x + 2.2)), (0, 2, Gap::Window(x + 2.2))];
        let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 1, works: Works::Lit, gaps: &gaps });
        p.roof(home);
    }
    // The dormitories: which rooms are locked is said by the seed.
    for (at, per_side, storeys, locks) in [([55.0, 132.0], 4, 3, 3), ([99.0, 145.0], 3, 2, 2)] {
        let mut locked: Vec<(usize, u32, usize)> = Vec::new();
        while locked.len() < locks {
            let l = (dice.below(2) as usize, dice.below(storeys), dice.below(per_side as u32) as usize);
            // Not two beside one another: the door between them is shut as well.
            if !locked.iter().any(|o| o.0 == l.0 && o.1 == l.1 && (o.2 ^ l.2) <= 1) {
                locked.push(l);
            }
        }
        Dorm { at, per_side, storeys, locked, escape: storeys == 3 }.build(p, dice);
    }
}

/// The frame of a building of four storeys with nothing but floors, columns and stairs, and its crane.
fn skeleton(p: &mut Plan, dice: &mut Rng) {
    let (lo, hi) = ([213.0, 131.0], [233.0, 151.0]);
    let concrete = shade(PANEL, 0.95);
    let flights = [lo[0] + 1.3, lo[0] + 2.9];
    let foot = lo[1] + 5.0;
    for k in 0..4 {
        let floor = GROUND + k as f32 * STOREY;
        let (x, up) = (flights[k % 2], k % 2 == 0);
        if up {
            p.flight([x, foot], 1, 1.0, 0.65, floor, Some(concrete));
        } else {
            p.flight([x, foot + RUN], 1, -1.0, 0.65, floor, Some(concrete));
        }
    }
    for k in 1..=4 {
        let y = GROUND + k as f32 * STOREY;
        // The floor with its hole over the flight from below; the top storey is not finished, only a part of it is laid.
        let x = flights[(k - 1) % 2];
        let hole = ([x - 0.65, foot], [x + 0.65, foot + RUN]);
        let end = if k == 4 { [hi[0] - 7.0, hi[1]] } else { hi };
        for w in [lo[1], hole.0[1], hole.1[1], end[1]].windows(2) {
            let spans = if w[0] >= hole.0[1] && w[1] <= hole.1[1] { vec![[lo[0], hole.0[0]], [hole.1[0], end[0]]] } else { vec![[lo[0], end[0]]] };
            for s in spans {
                p.stands([s[0], w[0]], [s[1], w[1]], [y - 0.22, y], Solid::Floor, maps::CONCRETE);
            }
        }
        // Low walls along parts of the edges: cover, and what is still open is open.
        let c = shade(if k % 2 == 0 { BRICK } else { PANEL }, 0.85);
        for (a, b) in [(lo[0], lo[0] + 7.0), (lo[0] + 10.0, lo[0] + 13.0)] {
            stands(p, [a, b], [lo[1], lo[1] + 0.22], [y - GROUND, y - GROUND + 1.0], c);
        }
        if k < 4 {
            stands(p, [hi[0] - 0.22, hi[0]], [lo[1] + 8.0, hi[1] - 2.0], [y - GROUND, y - GROUND + 1.05], c);
            p.rail([lo[0] + 7.0, hi[1] - 0.1], [hi[0] - 0.5, hi[1] - 0.1], y);
        }
    }
    // Columns from the ground through all floors, and iron that sticks out of them at the top.
    for i in 0..5 {
        for j in 0..5 {
            let (x, z) = (lo[0] + 0.25 + 4.87 * i as f32, lo[1] + 0.25 + 4.87 * j as f32);
            // Not in a flight, nor at its foot or head.
            if x < lo[0] + 5.0 && z > foot - 1.5 && z < foot + RUN + 1.5 {
                continue;
            }
            let top = 4.0 * STOREY + if i < 3 { 1.1 } else { -0.22 };
            stands(p, [x - 0.22, x + 0.22], [z - 0.22, z + 0.22], [0.0, top], concrete);
            if i < 3 {
                for (a, b) in [(-0.14, -0.14), (0.12, -0.1), (0.0, 0.13)] {
                    stands(p, [x + a, x + a + 0.04], [z + b, z + b + 0.04], [top, top + dice.range_f32(0.5, 1.2)], RUST);
                }
            }
        }
    }
    // What the builders left on the floors.
    for k in 0..4 {
        let y = GROUND + k as f32 * STOREY;
        for _ in 0..4 {
            let (x, z) = (dice.range_f32(lo[0] + 6.0, hi[0] - 8.0), dice.range_f32(lo[1] + 1.5, hi[1] - 2.5));
            let (wide, high) = (dice.range_f32(0.6, 1.8), dice.range_f32(0.35, 1.1));
            let c = [shade(PANEL, 0.75), shade(BRICK, 0.9), shade(WOOD, 0.85)][dice.below(3) as usize];
            p.stands([x, z], [x + wide, z + 0.6], [y, y + high], Solid::Wall, c);
        }
        p.rooms.push((Use::Hall, Area { lo, hi, y }));
    }
    p.rooms.push((Use::Hall, Area { lo, hi: [hi[0] - 7.0, hi[1]], y: GROUND + 4.0 * STOREY }));
    for (x, z, k) in [(228.0, 134.0, 1), (217.0, 148.0, 2), (222.0, 140.0, 3), (221.0, 133.0, 4)] {
        p.floors.push(([x, GROUND + k as f32 * STOREY, z], Use::Workshop));
    }
    p.chest(Chest::Tools, [224.5, 150.9], 2, GROUND + 2.0 * STOREY, Use::Workshop);
    p.chest(Chest::Crate, [218.0, 131.25], 0, GROUND + 3.0 * STOREY, Use::Stores);
    p.chest(Chest::Crate, [229.0, 131.25], 0, GROUND, Use::Stores);
    // Heaps of bricks and boards beside it.
    for (x, z) in [(236.0, 134.0), (235.0, 152.5), (209.0, 142.0)] {
        for k in 0..3 {
            let h = 0.4 * k as f32;
            stands(p, [x + 0.2 * k as f32, x + 2.4 - 0.2 * k as f32], [z + 0.1 * k as f32, z + 1.4 - 0.1 * k as f32], [h, h + 0.4], shade([BRICK, PANEL, WOOD][dice.below(3) as usize], 0.85));
        }
    }
    crane(p, [238.5, 139.0]);
}

/// What stands in the warehouse: rows of racks with goods on them, a gantry over them, a dock outside.
fn warehouse(p: &mut Plan, dice: &mut Rng) {
    // Racks in four rows along x with a wide lane between them and ways across.
    for (row, z) in [135.5f32, 141.5, 150.0, 156.0].into_iter().enumerate() {
        for [a, b] in [[253.0, 260.5], [267.5, 271.0], [277.0, 282.0], [289.0, 296.0]] {
            let c = shade(BLUE_PAINT, 0.9 + 0.2 * dice.next_f32());
            let bays = ((b - a) / 2.5_f32).floor().max(1.0);
            for i in 0..=bays as usize {
                let x = a + (b - a) * i as f32 / bays;
                for s in [-0.55, 0.45] {
                    stands(p, [x - 0.05, x + 0.05], [z + s, z + s + 0.1], [0.0, 3.6], c);
                }
            }
            for y in [0.9, 2.1, 3.3] {
                stands(p, [a, b], [z - 0.55, z + 0.55], [y, y + 0.08], shade(RUST, 1.1));
            }
            // Goods on the floor and the shelves.
            for level in [0.0, 0.98, 2.18] {
                let mut x = a + 0.15;
                while x < b - 0.7 {
                    let wide = dice.range_f32(1.0, 1.9).min(b - 0.1 - x);
                    if dice.below(3) > 0 {
                        let high = dice.range_f32(0.4, if level == 0.0 { 0.85 } else { 1.0 });
                        let c = [[140.0, 112.0, 74.0], [106.0, 112.0, 84.0], [120.0, 92.0, 74.0], [110.0, 108.0, 100.0]][dice.below(4) as usize];
                        stands(p, [x, x + wide - 0.1], [z - 0.45, z + 0.45], [level, level + high], shade(c, 0.85 + 0.25 * dice.next_f32()));
                    }
                    x += wide + 0.15;
                }
            }
        }
        if row == 1 || row == 2 {
            p.chest(Chest::Crate, [dice.range_f32(254.0, 284.0), if row == 1 { 144.4 } else { 147.1 }], if row == 1 { 0 } else { 2 }, GROUND, Use::Stores);
        }
    }
    // The gantry: rails on brackets along the walls, a bridge over the hall with its trolley and hook.
    for (z, wall) in [(131.0, 130.1), (161.0, 161.9)] {
        stands(p, [251.0, 297.0], [z - 0.15, z + 0.15], [4.7, 4.95], shade(OCHRE, 0.8));
        let mut x = 252.0;
        while x < 297.0 {
            stands(p, [x, x + 0.25], [f32::min(z, wall), f32::max(z, wall)], [4.5, 4.7], shade(OCHRE, 0.65));
            x += 6.0;
        }
    }
    let x = dice.range_f32(258.0, 290.0);
    for dx in [0.0, 0.9] {
        stands(p, [x + dx, x + dx + 0.25], [131.0, 161.0], [4.95, 5.4], OCHRE);
    }
    stands(p, [x - 0.1, x + 1.25], [144.0, 145.4], [4.5, 4.95], DARK);
    stands(p, [x + 0.55, x + 0.59], [144.68, 144.72], [3.1, 4.5], DARK);
    stands(p, [x + 0.42, x + 0.72], [144.58, 144.82], [2.75, 3.1], RUST);
    // The dock along the north side outside, under a roof of sheets on posts.
    stands(p, [252.0, 297.0], [162.1, 165.4], [3.35, 3.47], [104.0, 108.0, 108.0]);
    for x in [252.2, 259.0, 268.0, 280.0, 290.0, 296.6] {
        stands(p, [x, x + 0.18], [165.1, 165.28], [0.0, 3.35], STEEL);
    }
    for x in [254.0, 270.0, 293.0] {
        let kind = [0, 3, 4][dice.below(3) as usize];
        clutter(p, dice, [x, 163.8], kind);
    }
    for (x, side) in [(250.12, 1), (297.88, 3)] {
        for z in [134.0, 151.0, 159.0] {
            p.chest(if dice.below(2) == 0 { Chest::Crate } else { Chest::Tools }, [x, z], side, GROUND, Use::Stores);
        }
    }
    for (x, z) in [(263.0, 146.0), (279.0, 146.0), (292.0, 145.0), (257.0, 159.0), (285.0, 133.0)] {
        p.floors.push(([x, GROUND, z], Use::Stores));
    }
}

/// What hangs on the long walls of the warehouse outside: piers, downpipes, doors that slid half open, vents and tanks on its roof, a ladder up to it.
fn warehouse_outside(p: &mut Plan, dice: &mut Rng) {
    for x in [250.0, 259.5, 269.0, 279.0, 290.0, 297.6] {
        stands(p, [x, x + 0.4], [129.7, 129.9], [0.0, 6.4], shade(BRICK, 0.8));
        stands(p, [x + 0.48, x + 0.6], [129.74, 129.86], [0.0, 6.1], shade(DARK, 1.3));
    }
    stands(p, [249.8, 298.2], [129.68, 129.9], [6.2, 6.55], shade(RUST, 0.75));
    // The doors hang on rails beside their openings.
    for (a, b) in [(266.1, 268.8), (269.6, 271.9)] {
        stands(p, [a, b], [129.72, 129.86], [0.05, 3.05], shade(GREEN_PAINT, 0.8));
        stands(p, [a - 0.2, b + 0.2], [129.66, 129.9], [3.1, 3.22], DARK);
        let mut x = a + 0.35;
        while x < b - 0.2 {
            stands(p, [x, x + 0.08], [129.68, 129.72], [0.15, 2.95], shade(GREEN_PAINT, 0.6));
            x += 0.55;
        }
    }
    for _ in 0..9 {
        let (x, z) = (dice.range_f32(252.0, 293.0), dice.range_f32(133.0, 157.0));
        let high = dice.range_f32(0.5, 1.3);
        stands(p, [x, x + 1.1], [z, z + 1.1], [6.5, 6.5 + high], shade(PANEL, 0.6));
        stands(p, [x - 0.15, x + 1.25], [z - 0.15, z + 1.25], [6.5 + high, 6.62 + high], DARK);
    }
    // The ladder at the east end.
    for z in [146.6, 147.2] {
        stands(p, [298.12, 298.18], [z, z + 0.06], [0.2, 7.3], STEEL);
    }
    for k in 0..16 {
        let y = 0.4 + 0.42 * k as f32;
        stands(p, [298.12, 298.17], [146.6, 147.26], [y, y + 0.04], STEEL);
    }
}

/// What hangs on the boiler house: a hopper for the coal, pipes along its wall, hoops about the chimneys.
fn boiler_outside(p: &mut Plan) {
    for y in [4.3, 4.9] {
        stands(p, [210.0, 230.0], [189.55, 189.8], [y, y + 0.25], shade([118.0, 116.0, 108.0], if y > 4.5 { 1.0 } else { 0.85 }));
    }
    for x in [211.0, 216.0, 222.0, 228.0] {
        stands(p, [x, x + 0.14], [189.5, 189.9], [4.15, 5.25], shade(RUST, 0.8));
    }
    stands(p, [229.0, 229.25], [189.55, 189.8], [0.0, 4.3], [118.0, 116.0, 108.0]);
    for (x, z, high) in [(234.5f32, 193.0f32, 27.0f32), (234.5, 203.0, 22.0)] {
        for k in 1..6 {
            let y = high * k as f32 / 6.0;
            let h = 1.34 - 0.5 * k as f32 / 6.0;
            stands(p, [x - h, x + h], [z - h, z + h], [y, y + 0.12], DARK);
        }
    }
    // The hopper: a funnel on legs with the belt that ran up into the wall.
    for (x, z) in [(219.0, 210.6), (222.6, 210.6)] {
        stands(p, [x, x + 0.18], [z, z + 0.18], [0.0, 2.2], STEEL);
        stands(p, [x, x + 0.18], [z + 1.4, z + 1.58], [0.0, 2.2], STEEL);
    }
    for (half, y) in [(0.7, [1.6, 2.2]), (1.2, [2.2, 2.8]), (1.9, [2.8, 3.5])] {
        stands(p, [220.9 - half, 220.9 + half], [211.4 - half * 0.7, 211.4 + half * 0.7], y, shade(RUST, 0.85));
    }
    for k in 0..7 {
        let t = k as f32;
        stands(p, [220.4, 221.4], [210.2 - 0.32 * t, 210.5 - 0.32 * t], [2.9 + 0.35 * t, 3.15 + 0.35 * t], shade(DARK, 1.2));
    }
}

/// The shutters of the garages, rolled half down, and what was left standing in some of them.
fn garage_doors(p: &mut Plan, dice: &mut Rng) {
    for k in 0..7 {
        let x = 46.2 + 5.6 * k as f32;
        let down: f32 = [0.25, 0.25, 0.9, 1.3, 0.25, 0.5, 2.6][(dice.below(7) + k) as usize % 7];
        let c = shade([RUST, GREEN_PAINT, BLUE_PAINT, PANEL][dice.below(4) as usize], 0.8);
        stands(p, [x - 0.05, x + 3.45], [117.62, 117.74], [2.6 - down.min(0.6), 2.95], c);
        // One is shut but for a hand; into the others one walks under what hangs.
        if down < 1.0 {
            stands(p, [x, x + 3.4], [117.65, 117.71], [2.5 - down.min(0.6), 2.6 - down.min(0.6)], DARK);
        }
        if k == 1 || k == 4 {
            thing(p, dice, Thing::Van([OCHRE, WHITE_PAINT][(k / 4) as usize]), [x + 1.4, 114.1], true);
        }
    }
}

/// What lies along the road and about the yards: heaps of grit, broken slabs, lines of bays, water that stands.
fn litter(p: &mut Plan, dice: &mut Rng) {
    for _ in 0..46 {
        let x = dice.range_f32(28.0, 330.0);
        if x > RIVER[0] - 5.0 && x < RIVER[1] + 2.0 {
            continue;
        }
        let z = if dice.below(2) == 0 { dice.range_f32(ROAD[0] - 1.9, ROAD[0] - 0.4) } else { dice.range_f32(ROAD[1] + 0.3, ROAD[1] + 1.7) };
        let (wide, high) = (dice.range_f32(0.2, 0.9), dice.range_f32(0.05, 0.22));
        stands(p, [x, x + wide], [z, z + wide * 0.6], [0.0, high], shade([[112.0, 104.0, 92.0], [86.0, 70.0, 52.0], [140.0, 136.0, 124.0]][dice.below(3) as usize], 0.9));
    }
    // Bays painted in the customs yard and before the warehouse.
    for x in [42.0, 50.0, 58.0, 66.0, 72.0, 80.0, 88.0] {
        p.stands([x, 203.6], [x + 0.14, 206.6], [GROUND, GROUND + 0.012], Solid::Floor, [168.0, 164.0, 146.0]);
    }
    p.stands([40.0, 196.9], [92.0, 197.05], [GROUND, GROUND + 0.012], Solid::Floor, [150.0, 128.0, 70.0]);
    for (lo, hi) in [([40.0f32, 187.0f32], [92.0f32, 212.0f32]), ([96.0, 186.0], [130.0, 202.0]), ([210.0, 188.0], [238.0, 189.0]), ([248.0, 189.0], [294.0, 212.0]), ([248.0, 168.0], [300.0, 174.0]), ([54.0, 147.0], [80.0, 158.0])] {
        for _ in 0..6 {
            let (x, z) = (dice.range_f32(lo[0], hi[0] - 2.0), dice.range_f32(lo[1], hi[1] - 0.8));
            let (wide, deep) = (dice.range_f32(0.5, 2.0), dice.range_f32(0.3, 0.8));
            p.stands([x, z], [x + wide, z + deep], [GROUND, GROUND + 0.004], Solid::Floor, if dice.below(3) == 0 { maps::SOIL } else { maps::WATER });
        }
    }
    // The yard of the dormitories: poles with lines, benches, bins.
    for z in [150.0, 155.5] {
        for x in [70.0, 78.0] {
            stands(p, [x - 0.06, x + 0.06], [z - 0.06, z + 0.06], [0.0, 2.1], STEEL);
            stands(p, [x - 0.04, x + 0.04], [z - 0.5, z + 0.5], [2.05, 2.12], STEEL);
        }
        for dz in [-0.4, 0.4] {
            stands(p, [70.0, 78.0], [z + dz - 0.006, z + dz + 0.006], [2.07, 2.085], DARK);
        }
        let x = dice.range_f32(71.0, 75.0);
        stands(p, [x, x + 1.4], [z - 0.41, z - 0.39], [1.2, 2.07], [128.0, 120.0, 104.0]);
    }
    for (x, z) in [(68.5, 147.5), (101.0, 159.0), (116.0, 159.0)] {
        stands(p, [x, x + 1.8], [z, z + 0.45], [0.42, 0.5], WOOD);
        stands(p, [x, x + 1.8], [z + 0.45, z + 0.52], [0.6, 0.95], WOOD);
        for a in [0.1, 1.6] {
            stands(p, [x + a, x + a + 0.1], [z, z + 0.5], [0.0, 0.42], DARK);
        }
        stands(p, [x + 2.3, x + 2.9], [z, z + 0.6], [0.0, 0.95], shade(GREEN_PAINT, 0.8));
        stands(p, [x + 2.25, x + 2.95], [z - 0.05, z + 0.65], [0.95, 1.02], DARK);
    }
}

/// What stands in the boiler house and outside it.
fn boilers(p: &mut Plan) {
    for z in [194.0, 202.0] {
        // A boiler: a drum in steps on two saddles, with a door and a pipe up through the roof.
        for x in [219.0, 225.0] {
            stands(p, [x, x + 0.6], [z - 1.1, z + 1.1], [0.0, 0.7], BRICK);
        }
        for (half, y) in [(1.0, [0.7, 1.1]), (1.45, [1.1, 1.7]), (1.55, [1.7, 2.7]), (1.45, [2.7, 3.2]), (1.0, [3.2, 3.6])] {
            stands(p, [217.5, 227.5], [z - half, z + half], y, shade(RUST, 0.9));
        }
        stands(p, [217.35, 217.5], [z - 0.5, z + 0.5], [1.5, 2.4], DARK);
        stands(p, [224.0, 224.7], [z - 0.35, z + 0.35], [3.6, 6.25], STEEL);
    }
    stands(p, [212.6, 213.8], [196.0, 200.0], [0.0, 1.6], [92.0, 104.0, 100.0]);
    for z in [196.2, 197.8] {
        stands(p, [213.8, 214.1], [z, z + 0.5], [1.0, 1.4], RED_PAINT);
    }
    for (x, z, side) in [(210.12, 194.0, 1), (210.12, 205.0, 1), (229.88, 198.0, 3)] {
        p.chest(Chest::Tools, [x, z], side, GROUND, Use::Pumps);
    }
    chimney(p, [234.5, 193.0], 27.0);
    chimney(p, [234.5, 203.0], 22.0);
    for z in [193.0, 203.0] {
        stands(p, [230.0, 233.4], [z - 0.35, z + 0.35], [2.6, 3.3], shade(RUST, 0.75));
    }
    // A heap of coal.
    for (k, half) in [(0.0f32, 3.0f32), (1.0, 2.1), (2.0, 1.3), (3.0, 0.6)] {
        stands(p, [214.0 - half, 214.0 + half], [211.6 - half * 0.5, 211.6 + half * 0.5], [k * 0.35 - 0.1, (k + 1.0) * 0.35], [40.0, 38.0, 38.0]);
    }
    for (x, z) in [(222.0, 198.0), (215.0, 206.0)] {
        p.floors.push(([x, GROUND, z], Use::Pumps));
    }
}

/// The petrol station: a roof on columns over two islands of pumps, and a sign on a pole.
fn station(p: &mut Plan, dice: &mut Rng) {
    for x in [99.5, 111.5] {
        stands(p, [x - 0.2, x + 0.2], [193.8, 194.2], [0.0, 4.2], WHITE_PAINT);
        stands(p, [x - 2.0, x + 2.0], [193.4, 194.6], [0.0, 0.15], shade(PANEL, 1.1));
        for dx in [-1.2, 1.2] {
            stands(p, [x + dx - 0.35, x + dx + 0.35], [193.7, 194.3], [0.15, 1.65], RED_PAINT);
            stands(p, [x + dx - 0.3, x + dx + 0.3], [193.65, 194.35], [1.0, 1.4], [38.0, 44.0, 50.0]);
            stands(p, [x + dx - 0.38, x + dx + 0.38], [193.68, 194.32], [1.65, 1.8], WHITE_PAINT);
        }
    }
    stands(p, [96.5, 114.5], [189.5, 198.5], [4.2, 4.65], shade(WHITE_PAINT, 0.85));
    stands(p, [96.4, 114.6], [189.4, 198.6], [4.28, 4.5], RED_PAINT);
    stands(p, [97.0, 97.2], [187.0, 187.2], [0.0, 7.0], STEEL);
    stands(p, [96.1, 98.1], [186.97, 187.23], [5.6, 7.2], shade(RED_PAINT, 1.1));
    stands(p, [96.4, 97.8], [186.95, 187.25], [6.1, 6.7], WHITE_PAINT);
    for (x, z) in [(103.0, 201.0), (106.0, 201.0), (128.5, 201.0)] {
        let kind = [2, 7, 1][dice.below(3) as usize];
        clutter(p, dice, [x, z], kind);
    }
    // Inside the shop a counter and two rows of shelves with what nobody has taken.
    stands(p, [123.6, 126.4], [195.6, 196.3], [0.0, 1.05], shade(WOOD, 0.9));
    stands(p, [123.5, 126.5], [195.5, 196.4], [1.05, 1.12], [70.0, 72.0, 74.0]);
    for z in [192.4, 194.2] {
        for y in [0.15, 0.75, 1.35] {
            stands(p, [119.4, 123.0], [z, z + 0.45], [y, y + 0.05], STEEL);
            let mut x = 119.5;
            while x < 122.6 {
                let wide = dice.range_f32(0.2, 0.5);
                if dice.below(3) > 0 {
                    let c = [RED_PAINT, OCHRE, GREEN_PAINT, WHITE_PAINT, BLUE_PAINT][dice.below(5) as usize];
                    let high = dice.range_f32(0.18, 0.4);
                    stands(p, [x, x + wide - 0.05], [z + 0.08, z + 0.38], [y + 0.05, y + 0.05 + high], shade(c, 0.9));
                }
                x += wide;
            }
        }
        for x in [119.35, 121.2, 123.0] {
            stands(p, [x, x + 0.05], [z, z + 0.45], [0.0, 1.75], STEEL);
        }
    }
    stands(p, [116.72, 116.9], [191.5, 196.5], [2.7, 3.15], shade(RED_PAINT, 0.9));
    p.chest(Chest::Cabinet, [126.88, 191.5], 3, GROUND, Use::Canteen);
    p.chest(Chest::Crate, [121.0, 198.88], 2, GROUND, Use::Stores);
}

/// What stands out of doors: the things of the tables, fences, sheds, the barrier, the transformers, pylons, pipes, lamps and wires.
fn yards(p: &mut Plan, dice: &mut Rng) {
    for (what, at, along_z) in THINGS {
        // The seed moves them about a little.
        let shift = dice.range_f32(-0.5, 0.5);
        let at = if along_z { [at[0], at[1] + shift] } else { [at[0] + shift, at[1]] };
        thing(p, dice, what, at, along_z);
    }
    for (a, b) in FENCES {
        fence(p, dice, a, b);
    }
    for s in SHEDS {
        shed(p, dice, s);
    }
    station(p, dice);
    // The barrier of the customs: posts with weights, and arms in red and white, one of them up.
    for (z, open) in [(183.4, false), (175.6, true)] {
        stands(p, [56.0, 56.5], [z - 0.25, z + 0.25], [0.0, 1.25], WHITE_PAINT);
        stands(p, [56.05, 56.45], [z - 0.3, z + 0.3], [1.25, 1.45], RED_PAINT);
        for k in 0..6 {
            let c = if k % 2 == 0 { RED_PAINT } else { WHITE_PAINT };
            if open {
                stands(p, [56.2, 56.34], [z - 0.07, z + 0.07], [1.45 + 0.7 * k as f32, 2.15 + 0.7 * k as f32], c);
            } else {
                stands(p, [56.2, 56.34], [z - 0.7 * (k + 1) as f32, z - 0.7 * k as f32], [1.05, 1.19], c);
            }
        }
    }
    // Blocks in the road that a lorry has to weave through.
    for (x, z) in [(64.5, 180.0), (66.5, 182.0), (106.0, 177.5), (140.0, 181.5), (143.0, 178.0), (238.0, 177.6), (241.0, 181.0), (318.0, 177.5), (321.0, 181.6)] {
        clutter(p, dice, [x, z], 5);
    }
    // The transformers, each in its bay, and a frame of steel over them that carries wires.
    for x in [146.0, 154.0, 162.0] {
        transformer(p, [x, 200.0]);
    }
    for x in [142.6, 150.0, 158.0, 165.6] {
        stands(p, [x - 0.12, x + 0.12], [206.0, 206.24], [0.0, 6.4], STEEL);
    }
    stands(p, [142.6, 165.6], [206.0, 206.24], [6.2, 6.4], STEEL);
    stands(p, [142.6, 165.6], [206.0, 206.2], [5.0, 5.1], STEEL);
    stands(p, [142.0, 145.0], [208.0, 211.0], [0.0, 2.6], shade(BRICK, 0.85));
    stands(p, [141.8, 145.2], [207.8, 211.2], [2.6, 2.8], DARK);
    p.chest(Chest::Tools, [145.1, 209.5], 1, GROUND, Use::Pumps);
    p.chest(Chest::Cabinet, [165.9, 194.0], 3, GROUND, Use::Pumps);
    // Pylons across the strip, out into the woods, and their wires.
    let line = [40.0, 129.0, 213.0, 290.0f32];
    for z in line {
        // Beyond the wall the ground of the woods stands higher.
        pylon(p, [134.0, z], if z < BOUNDS[0][1] || z > BOUNDS[1][1] { 1.0 } else { 0.0 });
    }
    for w in line.windows(2) {
        for (dx, y) in [(-4.0, 16.4), (4.0, 16.4), (-3.2, 19.4), (3.2, 19.4)] {
            p.things.push(Out::Wire { from: [0.0, y, 0.0], to: [w[1] - w[0], y, 0.0], sags: 1.6 }.stands([134.0 + dx, w[0]], Some(GROUND), 1));
        }
    }
    // Pipes along the east bank side of the yards: over the way to the planks, the crane, the road and the sidings.
    pipes(p, 243.6, [112.0, 247.0], &[[121.0, 127.0], [143.0, 151.0], [173.0, 187.0], [215.0, 246.0]]);
    // Lamps along the road, and in the yards.
    for (x, north) in LAMPS {
        let z = if north { 184.6 } else { 174.4 };
        p.things.push(Out::Lamp { high: 7.5 }.stands([x, z], Some(GROUND), if north { 3 } else { 1 }));
    }
    for (x, z) in [(40.0, 213.0), (90.0, 189.0), (66.0, 148.0), (96.0, 153.0), (128.0, 165.0), (166.0, 188.0), (206.0, 211.0), (247.0, 189.0), (296.0, 212.0), (249.0, 168.0), (300.0, 128.0), (40.0, 124.0)] {
        p.things.push(Out::Lamp { high: 6.0 }.stands([x, z], Some(GROUND), 0));
    }
    // Poles of wood along the railway with their wire.
    let mut poles = Vec::new();
    let mut x = 38.0;
    while x < 330.0 {
        if !(x > RIVER[0] - 6.0 && x < RIVER[1] + 6.0) {
            poles.push(x);
            stands(p, [x - 0.12, x + 0.12], [226.0, 226.24], [-0.3, 6.6], BARK);
            stands(p, [x - 0.06, x + 0.06], [225.4, 226.8], [6.1, 6.22], BARK);
        }
        x += 24.0;
    }
    for w in poles.windows(2).filter(|w| w[1] - w[0] < 30.0) {
        p.things.push(Out::Wire { from: [0.0, 6.2, 0.0], to: [w[1] - w[0], 6.2, 0.0], sags: 0.6 }.stands([w[0], 225.5], Some(GROUND), 0));
    }
    for at in CLUTTER {
        let kind = dice.below(8);
        // Nothing long by the road.
        let kind = if (at[1] - (ROAD[0] + ROAD[1]) / 2.0).abs() < 6.0 && kind == 7 { 1 } else { kind };
        clutter(p, dice, at, kind);
    }
}

/// Dashes on the road, kerbs where people walk beside it, and puddles.
fn road_marks(p: &mut Plan, dice: &mut Rng) {
    let mid = (ROAD[0] + ROAD[1]) / 2.0;
    let mut x = 27.0;
    while x < 332.0 {
        if !(x > RIVER[0] - 5.0 && x < RIVER[1] + 2.0) {
            p.stands([x, mid - 0.07], [x + 2.4, mid + 0.07], [GROUND, GROUND + 0.012], Solid::Floor, [168.0, 164.0, 146.0]);
        }
        x += 6.5;
    }
    for z in [ROAD[0], ROAD[1] - 0.18] {
        for [a, b] in [[94.0, 134.0], [244.0, 300.0]] {
            p.stands([a, z], [b, z + 0.18], [GROUND, GROUND + 0.12], Solid::Floor, [150.0, 146.0, 134.0]);
        }
    }
    for _ in 0..34 {
        let (x, z) = (dice.range_f32(27.0, 330.0), dice.range_f32(ROAD[0] + 0.4, ROAD[1] - 1.6));
        if x > RIVER[0] - 5.0 && x < RIVER[1] + 2.0 {
            continue;
        }
        let (wide, deep) = (dice.range_f32(0.5, 2.6), dice.range_f32(0.3, 1.2));
        p.stands([x, z], [x + wide, z + deep], [GROUND, GROUND + 0.004], Solid::Floor, maps::WATER);
    }
}

/// The ways out, each with its sign: a fire and a lamp, paint on the ground, and a gate in the wall behind.
fn gates(p: &mut Plan, dice: &mut Rng) {
    let keys = if dice.below(2) == 0 { [WEST_KEY, EAST_KEY] } else { [EAST_KEY, WEST_KEY] };
    let places: [([f32; 2], [f32; 2], Option<u8>); 3] = [([329.0, 177.0], [333.5, 182.0], None), ([328.5, 106.5], [333.0, 111.5], Some(keys[0])), ([319.0, 249.0], [325.0, 253.5], Some(keys[1]))];
    for (lo, hi, asks) in places {
        p.exits.push(Exit { area: Area { lo, hi, y: GROUND }, asks });
        let c = if asks.is_some() { BARRED } else { GATE };
        for (a, b) in [([lo[0], lo[1]], [lo[0] + 0.15, hi[1]]), ([lo[0] + 0.15, lo[1]], [hi[0], lo[1] + 0.15]), ([lo[0] + 0.15, hi[1] - 0.15], [hi[0], hi[1]])] {
            p.stands(a, b, [GROUND, GROUND + 0.02], Solid::Floor, c);
        }
    }
    stands(p, [334.5, 334.69], [176.0, 183.0], [0.0, 2.9], shade(GATE, 0.7));
    stands(p, [334.5, 334.69], [106.0, 112.0], [0.0, 2.9], shade(BARRED, 0.7));
    stands(p, [319.0, 325.0], [254.5, 254.69], [0.0, 2.9], shade(BARRED, 0.7));
    camp_fire(p, [327.5, 184.0]);
    camp_fire(p, [327.0, 110.5]);
    camp_fire(p, [317.5, 250.0]);
    for (x, z) in [(328.0, 175.0), (326.5, 106.5), (317.5, 253.0)] {
        p.things.push(Out::Lamp { high: 5.0 }.stands([x, z], Some(GROUND), 0));
    }
}

/// The wall about the strip. Across the river it goes down to the bed, as a weir does.
fn walls_about(p: &mut Plan) {
    p.bounds = BOUNDS;
    let [[x0, z0], [x1, z1]] = BOUNDS;
    for (a, b) in [(x0, RIVER[0]), (RIVER[1], x1)] {
        for z in [z0, z1 - 0.3] {
            p.stands([a, z], [b, z + 0.3], [GROUND - 0.6, GROUND + 3.0], Solid::Wall, maps::CONCRETE);
        }
    }
    for x in [x0, x1 - 0.3] {
        p.stands([x, z0 + 0.3], [x + 0.3, z1 - 0.3], [GROUND - 0.6, GROUND + 3.0], Solid::Wall, maps::CONCRETE);
    }
    for z in [z0, z1 - 0.3] {
        p.stands([RIVER[0], z], [RIVER[1], z + 0.3], [-1.5, GROUND + 3.0], Solid::Wall, maps::CONCRETE);
    }
    // Wire on top of it all, on short posts.
    for z in [z0 + 0.15, z1 - 0.15] {
        let mut x = x0 + 2.0;
        while x < x1 {
            stands(p, [x - 0.04, x + 0.04], [z - 0.04, z + 0.04], [3.0, 3.5], DARK);
            x += 6.0;
        }
        stands(p, [x0, x1], [z - 0.01, z + 0.01], [3.4, 3.42], DARK);
    }
}

/// Posts and wire along both banks, open only where the three ways cross.
fn bank_fences(p: &mut Plan) {
    let [[_, z0], [_, z1]] = BOUNDS;
    let mut gaps = CROSSINGS;
    gaps.sort_by(|a, b| a[0].total_cmp(&b[0]));
    for x in [RIVER[0] + 0.4, RIVER[1] - 0.4] {
        let mut from = z0 + 0.3;
        for g in gaps {
            wire_fence(p, x, [from, g[0]]);
            from = g[1];
        }
        wire_fence(p, x, [from, z1 - 0.3]);
    }
}

/// The ground on a grid of a metre, cut into as few slabs and meadows as go, and the river with its banks of sand and grass.
fn ground(p: &mut Plan, dice: &mut Rng) {
    let [[x0, z0], [x1, z1]] = BOUNDS;
    let (w, d) = ((x1 - x0) as usize, (z1 - z0) as usize);
    let mut grid = vec![Lies::Field; w * d];
    let mut paint = |lo: [f32; 2], hi: [f32; 2], what: Lies| {
        for z in (lo[1].max(z0) - z0) as usize..(hi[1].min(z1) - z0) as usize {
            for x in (lo[0].max(x0) - x0) as usize..(hi[0].min(x1) - x0) as usize {
                grid[z * w + x] = what;
            }
        }
    };
    for &(lo, hi, what) in GROUNDS {
        paint(lo, hi, what);
    }
    for (lo, hi, _) in HILLS {
        paint(lo, hi, Lies::Hill);
    }
    paint([RIVER[0], z0], [RIVER[1], z1], Lies::River);
    let mut done = vec![false; w * d];
    let meadow = |lo: [f32; 2], hi: [f32; 2], cover, rise, open| Meadow { lo, hi, cover, rise, open };
    for z in 0..d {
        for x in 0..w {
            let what = grid[z * w + x];
            if done[z * w + x] || what == Lies::Hill || what == Lies::River {
                continue;
            }
            let mut end = x;
            while end < w && grid[z * w + end] == what && !done[z * w + end] {
                end += 1;
            }
            let mut far = z + 1;
            while far < d && (x..end).all(|k| grid[far * w + k] == what && !done[far * w + k]) {
                far += 1;
            }
            for j in z..far {
                (x..end).for_each(|k| done[j * w + k] = true);
            }
            let (lo, hi) = ([x0 + x as f32, z0 + z as f32], [x0 + end as f32, z0 + far as f32]);
            match what {
                Lies::Field => p.meadows.push(meadow(lo, hi, Cover::Field, 0.0, [false; 2])),
                Lies::Woods => p.meadows.push(meadow(lo, hi, Cover::Forest, 0.0, [false; 2])),
                Lies::Worn => p.meadows.push(meadow(lo, hi, Cover::Village, 0.0, [false; 2])),
                Lies::Slab(n) => p.stands(lo, hi, [GROUND - SLAB, GROUND], Solid::Floor, SURFACES[n as usize]),
                Lies::Hill | Lies::River => {}
            }
        }
    }
    for (lo, hi, rise) in HILLS {
        p.meadows.push(meadow(lo, hi, Cover::Field, rise, [false; 2]));
    }
    // The river goes on through the woods beyond the strip, with sand at it here and grass there.
    p.meadows.push(meadow([RIVER[0], 0.0], [RIVER[1], SIZE], Cover::Field, BED, [false, true]));
    let mut z = 0.0;
    while z < SIZE {
        let long = dice.range_f32(8.0, 26.0).round();
        if dice.below(5) < 3 {
            p.meadows.push(meadow([RIVER[0], z], [RIVER[1], (z + long).min(SIZE)], Cover::Sand, BED, [false, true]));
        }
        z += long + dice.range_f32(4.0, 14.0).round();
    }
}

/// The woods behind the wall, out to the edge of the land: close behind it two rows of spruces, thinner farther off.
fn woods(p: &mut Plan, dice: &mut Rng) {
    use Kind::{Autumn, Birch, Pine, Spruce};
    let [[x0, z0], [x1, z1]] = BOUNDS;
    for (a, b) in [([0.0, 0.0], [x0, SIZE]), ([x1, 0.0], [SIZE, SIZE]), ([x0, 0.0], [RIVER[0], z0]), ([RIVER[1], 0.0], [x1, z0]), ([x0, z1], [RIVER[0], SIZE]), ([RIVER[1], z1], [x1, SIZE])] {
        p.meadows.push(Meadow { lo: a, hi: b, cover: Cover::Forest, rise: 1.2, open: [true, true] });
    }
    // Along the wall first: they are the horizon of every yard.
    let near = 12.0;
    let spruces = [Spruce, Spruce, Spruce, Spruce, Spruce, Pine, Birch, Autumn];
    for (a, b) in [([x0 - near, z0 - near], [RIVER[0] - 1.0, z0 - 1.5]), ([RIVER[1] + 1.0, z0 - near], [x1 + near, z0 - 1.5]), ([x0 - near, z1 + 1.5], [RIVER[0] - 1.0, z1 + near]), ([RIVER[1] + 1.0, z1 + 1.5], [x1 + near, z1 + near]), ([x0 - near, z0 - 1.5], [x0 - 1.5, z1 + 1.5]), ([x1 + 1.5, z0 - 1.5], [x1 + near, z1 + 1.5])] {
        p.plants(dice, a, b, 5.8, &spruces, [9.0, 16.0]);
    }
    let far = [Spruce, Spruce, Spruce, Pine, Autumn];
    for (a, b) in [([2.0, 2.0], [RIVER[0] - 2.0, z0 - near]), ([RIVER[1] + 2.0, 2.0], [SIZE - 2.0, z0 - near]), ([2.0, z1 + near], [RIVER[0] - 2.0, SIZE - 2.0]), ([RIVER[1] + 2.0, z1 + near], [SIZE - 2.0, SIZE - 2.0]), ([2.0, z0 - near], [x0 - near, z1 + near]), ([x1 + near, z0 - near], [SIZE - 2.0, z1 + near])] {
        p.plants(dice, a, b, 13.0, &far, [12.0, 19.0]);
    }
}

/// Groups of spruces, red brown bushes and dead trees between the yards.
fn growth(p: &mut Plan, dice: &mut Rng) {
    use Kind::{Autumn, Birch, Dead, Spruce};
    let groups: [([f32; 2], [f32; 2], f32); 20] = [
        ([27.0, 107.0], [42.0, 150.0], 5.5), ([27.0, 150.0], [44.0, 170.0], 6.0), ([27.0, 188.0], [36.0, 250.0], 5.0), ([44.0, 234.0], [96.0, 251.0], 6.5), ([100.0, 235.0], [172.0, 251.0], 6.0),
        ([88.0, 107.0], [134.0, 128.0], 6.0), ([127.0, 136.0], [174.0, 172.0], 7.5), ([44.0, 150.0], [62.0, 172.0], 6.0), ([98.0, 207.0], [132.0, 226.0], 6.5), ([169.0, 188.0], [175.0, 226.0], 4.0),
        ([204.0, 107.0], [250.0, 125.0], 5.5), ([256.0, 107.0], [326.0, 123.0], 5.5), ([305.0, 128.0], [326.0, 172.0], 6.0), ([322.0, 188.0], [333.0, 248.0], 5.5), ([204.0, 246.0], [316.0, 252.0], 5.0),
        ([203.0, 155.0], [212.0, 174.0], 5.0), ([203.0, 189.0], [207.0, 216.0], 4.0), ([303.0, 207.0], [320.0, 218.0], 6.0), ([86.0, 122.0], [96.0, 142.0], 6.0), ([128.0, 128.0], [136.0, 168.0], 6.0),
    ];
    for (lo, hi, apart) in groups {
        p.plants(dice, lo, hi, apart, &[Spruce, Spruce, Spruce, Spruce, Birch, Dead], [6.0, 13.0]);
    }
    // Bushes: small red brown crowns close to the ground, along the banks, the fences and the edges of the road.
    let bushes: [([f32; 2], [f32; 2]); 22] = [
        ([171.0, 106.0], [175.0, 174.0]), ([203.0, 106.0], [207.0, 174.0]), ([171.0, 185.0], [175.0, 226.0]), ([203.0, 185.0], [207.0, 216.0]), ([171.0, 235.0], [175.0, 250.0]),
        ([27.0, 168.0], [50.0, 174.0]), ([86.0, 162.0], [140.0, 173.0]), ([40.0, 216.0], [94.0, 227.0]), ([96.0, 210.0], [140.0, 218.0]), ([142.0, 213.0], [168.0, 226.0]),
        ([208.0, 108.0], [248.0, 128.0]), ([300.0, 185.0], [318.0, 187.0]), ([240.0, 154.0], [246.0, 174.0]), ([305.0, 150.0], [325.0, 174.0]), ([205.0, 234.0], [300.0, 237.0]),
        ([26.0, 234.0], [110.0, 250.0]), ([88.0, 120.0], [118.0, 130.0]), ([124.0, 110.0], [134.0, 160.0]), ([140.0, 135.0], [168.0, 160.0]), ([26.0, 106.0], [42.0, 140.0]),
        ([204.0, 224.0], [320.0, 227.0]), ([44.0, 148.0], [52.0, 172.0]),
    ];
    for (lo, hi) in bushes {
        p.plants(dice, lo, hi, 4.6, &[Autumn], [1.4, 2.8]);
    }
}

/// No tree stands in anything: every one of the strip is on a meadow, a step from whatever is there, and out of the water.
fn clear_of_things(p: &mut Plan) {
    let [[x0, z0], [x1, z1]] = BOUNDS;
    let blocks: Vec<([f32; 2], [f32; 2])> = p.blocks.iter().filter(|b| b.y[1] > GROUND + 0.005 || b.solid == Solid::Floor && (b.y[1] - GROUND).abs() < 0.01).map(|b| (b.lo, b.hi)).collect();
    let houses: Vec<([f32; 2], [f32; 2])> = p.houses.iter().map(|h| (h.lo, h.hi)).collect();
    p.trees.retain(|t| {
        let [x, z] = t.at;
        if x < x0 - 1.4 || x > x1 + 1.4 || z < z0 - 1.4 || z > z1 + 1.4 {
            return true;
        }
        // Not in the wall, nor in the river.
        if (x - x0).abs() < 1.4 || (x - x1).abs() < 1.4 || (z - z0).abs() < 1.4 || (z - z1).abs() < 1.4 || x > RIVER[0] - 1.0 && x < RIVER[1] + 1.0 {
            return false;
        }
        let near = |m: f32, (lo, hi): &([f32; 2], [f32; 2])| x > lo[0] - m && x < hi[0] + m && z > lo[1] - m && z < hi[1] + m;
        !blocks.iter().any(|b| near(1.2, b)) && !houses.iter().any(|b| near(2.0, b))
    });
}

/// Chests and things that lie about, out of doors and in what no room of the plan furnishes.
fn finds(p: &mut Plan, dice: &mut Rng) {
    for (x, z, side, what) in [
        (302.0, 188.12, 0, Use::Office), (309.5, 196.88, 2, Use::Office), (312.6, 188.12, 0, Use::Strongroom), (314.8, 188.12, 0, Use::Strongroom), (315.6, 196.88, 2, Use::Strongroom),
        (43.0, 213.85, 2, Use::Stores), (78.0, 186.12, 0, Use::Stores), (286.0, 188.12, 0, Use::Stores), (227.0, 208.1, 0, Use::Stores),
    ] {
        p.chest(if matches!(what, Use::Stores) { Chest::Crate } else { Chest::Cabinet }, [x, z], side, GROUND, what);
    }
    // At the back of some of the garages.
    for k in [0, 2, 3, 5, 6] {
        p.chest(if dice.below(2) == 0 { Chest::Tools } else { Chest::Crate }, [47.9 + 5.6 * k as f32, 110.62], 0, GROUND, Use::Workshop);
    }
    for (x, z, what) in [
        (44.0, 197.0, Use::Stores), (70.0, 196.0, Use::Stores), (86.0, 206.0, Use::Stores), (42.0, 179.0, Use::Gate), (58.0, 121.0, Use::Workshop),
        (140.0, 126.0, Use::Hall), (153.0, 196.0, Use::Pumps), (171.0, 118.0, Use::Passage), (207.0, 118.0, Use::Passage), (220.0, 174.0, Use::Hall),
        (260.0, 186.5, Use::Stores), (283.0, 197.0, Use::Stores), (268.0, 225.0, Use::Hall), (300.0, 236.0, Use::Hall), (322.0, 180.0, Use::Gate),
    ] {
        p.floors.push(([x, GROUND, z], what));
    }
}

pub fn build(seed: u64) -> Plan {
    let mut dice = Rng::new(seed ^ 0x626f_7264_6572);
    let mut p = Plan { size: SIZE, furnished: true, ..Plan::default() };
    houses(&mut p, &mut dice);
    // Everything from here on is loose.
    ground(&mut p, &mut dice);
    walls_about(&mut p);
    bank_fences(&mut p);
    road_bridge(&mut p);
    rail_bridge(&mut p);
    plank_way(&mut p, &mut dice);
    reeds(&mut p, &mut dice);
    track(&mut p, 230.5, [26.0, RIVER[0] - 1.0], false);
    track(&mut p, 230.5, [RIVER[0] - 1.0, RIVER[1] + 1.0], true);
    track(&mut p, 230.5, [RIVER[1] + 1.0, 334.0], false);
    track(&mut p, 221.0, [204.0, 319.0], false);
    track(&mut p, 241.0, [204.0, 300.0], false);
    road_marks(&mut p, &mut dice);
    skeleton(&mut p, &mut dice);
    warehouse(&mut p, &mut dice);
    warehouse_outside(&mut p, &mut dice);
    boilers(&mut p);
    boiler_outside(&mut p);
    garage_doors(&mut p, &mut dice);
    litter(&mut p, &mut dice);
    yards(&mut p, &mut dice);
    gates(&mut p, &mut dice);
    finds(&mut p, &mut dice);
    // Out of doors, named: where one begins and where the others keep to.
    for (what, lo, hi) in [
        (Use::Stores, [38.0, 186.0], [94.0, 214.0]), (Use::Pumps, [142.0, 191.0], [166.0, 211.0]), (Use::Workshop, [43.0, 118.0], [90.0, 130.0]),
        (Use::Hall, [134.0, 117.0], [166.0, 134.0]), (Use::Gate, [304.0, 160.0], [334.0, 248.0]), (Use::Passage, [96.0, 184.0], [134.0, 206.0]),
    ] {
        p.rooms.push((what, Area { lo, hi, y: GROUND }));
    }
    woods(&mut p, &mut dice);
    growth(&mut p, &mut dice);
    clear_of_things(&mut p);
    p.starts = vec![[29.0, GROUND, 180.0], [31.0, GROUND, 120.0], [29.0, GROUND, 231.0], [31.0, GROUND, 161.0], [34.0, GROUND, 214.5], [36.0, GROUND, 108.0]];
    let part = |lo: [f32; 2], hi: [f32; 2]| Area { lo, hi, y: GROUND };
    p.parts = vec![
        part([44.0, 184.0], [94.0, 214.0]), part([56.0, 130.0], [124.0, 172.0]), part([98.0, 184.0], [166.0, 214.0]),
        part([206.0, 128.0], [242.0, 174.0]), part([248.0, 128.0], [300.0, 175.0]), part([206.0, 188.0], [298.0, 220.0]),
    ];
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
    use std::collections::{HashMap, HashSet};

    use super::super::maps::Map;
    use super::super::{Battle, BattleConfig};
    use super::*;

    /// Whether a walker comes from the first start to the first way out, if the places of the net over the river are taken away in the given crossings.
    fn comes_across(b: &Battle, shut: &[usize]) -> bool {
        let stage = b.raid.as_ref().unwrap().stage.clone();
        let (plan, places) = (&stage.plan, &stage.ways.places);
        // As the seed has turned it.
        let east = plan.gate().middle()[0] > SIZE / 2.0;
        let north = plan.starts.iter().any(|s| (s[2] - (SIZE - 120.0)).abs() < 0.5);
        let river = if east { RIVER } else { [SIZE - RIVER[1], SIZE - RIVER[0]] };
        let bands: Vec<[f32; 2]> = shut.iter().map(|k| if north { [SIZE - CROSSINGS[*k][1], SIZE - CROSSINGS[*k][0]] } else { CROSSINGS[*k] }).collect();
        let taken = |p: [f32; 3]| p[0] > river[0] && p[0] < river[1] && bands.iter().any(|g| p[2] > g[0] - 0.4 && p[2] < g[1] + 0.4);
        let cell = |p: [f32; 3]| ((p[0] * 2.0).floor() as i32, (p[2] * 2.0).floor() as i32);
        let mut at: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        places.iter().enumerate().filter(|(_, p)| !taken(**p)).for_each(|(n, p)| at.entry(cell(*p)).or_default().push(n));
        let start = stage.ways.near(plan.starts[0]).unwrap() as usize;
        let goal = plan.gate().middle();
        let (mut seen, mut open) = (HashSet::from([start]), vec![start]);
        while let Some(n) = open.pop() {
            let p = places[n];
            if (p[0] - goal[0]).hypot(p[2] - goal[2]) < 1.0 {
                return true;
            }
            let (cx, cz) = cell(p);
            for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                for m in at.get(&(cx + dx, cz + dz)).into_iter().flatten() {
                    if (places[*m][1] - p[1]).abs() < 0.6 && seen.insert(*m) {
                        open.push(*m);
                    }
                }
            }
        }
        false
    }

    #[test]
    fn three_ways_lead_over_the_river_each_is_enough_and_there_is_no_fourth() {
        for seed in 0..3 {
            let mut b = Battle::new(seed, BattleConfig::raid_on(Map::BorderCorridor, 0.0));
            (0..b.doors.len()).for_each(|d| b.sets_door(d, 1.0));
            for only in 0..3 {
                let others: Vec<usize> = (0..3).filter(|k| *k != only).collect();
                assert!(comes_across(&b, &others), "seed {seed}: crossing {only} alone");
            }
            assert!(!comes_across(&b, &[0, 1, 2]), "seed {seed}: a fourth way");
        }
    }

    #[test]
    fn one_begins_at_one_end_and_leaves_at_the_other_and_the_seed_turns_it() {
        let mut turned = HashSet::new();
        for seed in 0..12 {
            let p = build(seed);
            let gate = p.gate().middle();
            assert!(p.starts.iter().all(|s| (s[0] - gate[0]).abs() > 280.0), "seed {seed}");
            turned.insert((gate[0] > SIZE / 2.0, gate[2] > SIZE / 2.0));
            assert!(p.trees.len() < 1800, "seed {seed}: {} trees", p.trees.len());
            assert!(p.locks.len() >= 6, "seed {seed}");
            assert!(p.exits.len() == 3 && p.exits[0].asks.is_none());
        }
        assert!(turned.len() >= 3, "{turned:?}");
    }
}

#[cfg(test)]
mod temporary {
    use super::super::maps::Map;
    use super::super::{Battle, BattleConfig};
    use super::*;
    use crate::render::GameFrame;

    #[test]
    fn looks() {
        let seed: u64 = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
        let dark = if std::env::var("NIGHT").is_ok() { 1.0 } else { 0.0 };
        let dir = std::env::var("LOOK").unwrap();
        std::fs::create_dir_all(&dir).unwrap();
        let mut b = Battle::new(seed, BattleConfig::raid_on(Map::BorderCorridor, dark));
        b.third = false;
        let stage = b.raid.as_ref().unwrap().stage.clone();
        let east = stage.plan.gate().middle()[0] > SIZE / 2.0;
        let north = stage.plan.starts.iter().any(|s| (s[2] - (SIZE - 120.0)).abs() < 0.5);
        let turn = |p: [f32; 2]| [if east { p[0] } else { SIZE - p[0] }, if north { SIZE - p[1] } else { p[1] }];
        // name, from, how high over the ground of the strip, towards, pitch
        let views: [(&str, [f32; 2], f32, [f32; 2], f32); 42] = [
            ("over_west", [40.0, 120.0], 28.0, [110.0, 190.0], -0.35),
            ("over_mid", [140.0, 112.0], 30.0, [200.0, 200.0], -0.35),
            ("over_east", [330.0, 130.0], 28.0, [250.0, 180.0], -0.35),
            ("road_bridge", [168.5, 178.0], 0.0, [200.0, 181.0], -0.04),
            ("on_bridge", [188.0, 179.5], 0.0, [188.0 + 10.0, 200.0], -0.15),
            ("rail_bridge", [166.0, 230.5], 0.0, [200.0, 230.5], -0.02),
            ("bank_south", [173.0, 140.0], 0.0, [188.0, 120.0], -0.12),
            ("plank", [174.0, 118.0], 0.0, [200.0, 118.0], -0.22),
            ("river_up", [174.5, 200.0], 0.0, [186.0, 150.0], -0.12),
            ("customs", [40.0, 180.0], 0.0, [80.0, 196.0], 0.0),
            ("containers", [44.0, 197.0], 0.0, [90.0, 197.0], 0.0),
            ("station", [90.0, 180.0], 0.0, [112.0, 195.0], 0.03),
            ("transformers", [152.0, 183.0], 0.0, [152.0, 203.0], 0.05),
            ("dorms", [92.0, 172.0], 0.0, [65.0, 140.0], 0.08),
            ("dorm_b", [90.0, 133.0], 0.0, [112.0, 152.0], 0.08),
            ("sheds", [133.0, 122.0], 0.0, [160.0, 122.0], 0.0),
            ("garages", [88.0, 122.0], 0.0, [45.0, 118.0], 0.0),
            ("skeleton", [210.0, 178.0], 0.0, [226.0, 140.0], 0.18),
            ("warehouse", [240.0, 179.0], 0.0, [275.0, 150.0], 0.04),
            ("boilers", [207.0, 172.0], 0.0, [232.0, 200.0], 0.15),
            ("sidings", [205.0, 224.0], 0.0, [260.0, 221.0], 0.0),
            ("east_gate", [300.0, 179.0], 0.0, [334.0, 180.0], 0.0),
            ("woods_edge", [120.0, 240.0], 0.0, [100.0, 270.0], 0.02),
            ("warehouse_in", [252.0, 146.0], 0.0, [296.0, 147.0], 0.02),
            ("plank_mid", [182.5, 118.0], -3.85, [196.0, 118.5], 0.02),
            ("bank_low", [180.0, 140.0], -2.0, [196.0, 110.0], 0.0),
            ("room", [60.0, 135.8], 3.25, [62.8, 132.2], -0.15),
            ("corridor", [60.0, 137.7], 3.25, [77.0, 137.7], -0.03),
            ("stairhall", [58.4, 142.4], 0.0, [55.6, 134.0], 0.05),
            ("escape", [86.0, 127.0], 0.0, [76.0, 139.0], 0.12),
            ("shed", [147.0, 131.0], 0.0, [149.0, 120.0], -0.06),
            ("garage_front", [60.0, 124.0], 0.0, [52.0, 114.0], -0.03),
            ("shop", [118.2, 197.8], 0.0, [126.0, 191.0], -0.15),
            ("boiler_in", [211.0, 191.0], 0.0, [226.0, 204.0], 0.08),
            ("warehouse_south", [262.0, 114.0], 0.0, [282.0, 134.0], 0.12),
            ("customs_low", [68.0, 189.0], 0.0, [52.0, 204.0], -0.04),
            ("barrier", [48.0, 180.5], 0.0, [62.0, 179.0], -0.02),
            ("fire", [321.0, 180.0], 0.0, [328.0, 184.5], -0.12),
            ("trafos", [149.0, 193.0], 0.0, [153.0, 204.0], 0.08),
            ("wagons", [206.0, 215.0], 0.0, [240.0, 221.0], 0.03),
            ("yard_east", [249.0, 196.5], 0.0, [296.0, 199.0], 0.0),
            ("strongroom", [312.0, 195.5], 0.0, [316.0, 188.5], -0.15),
        ];
        let ground = crate::battleground::foundry::GROUND;
        for (name, from, up, to, pitch) in views {
            let (from, to) = (turn(from), turn(to));
            let y = if up != 0.0 { ground + up } else { b.land.height(from[0], from[1]).max(ground) };
            let f = &mut b.fighters[0];
            (f.x, f.y, f.z, f.yaw, f.pitch) = (from[0], y, from[1], (to[0] - from[0]).atan2(to[1] - from[1]), pitch);
            f.kit.lamp_on = dark > 0.0;
            let GameFrame { rgb, width, height } = b.frame();
            std::fs::write(format!("{dir}/{name}.ppm"), [format!("P6 {width} {height} 255\n").into_bytes(), rgb].concat()).unwrap();
        }
        // Places out of doors with nothing within 8 m in three of eight directions, by squares of 16 m in the measure of the plan.
        let mut bare = std::collections::BTreeMap::new();
        let mut all = 0;
        for p in stage.ways.places.iter().filter(|p| (p[1] - ground).abs() < 0.1).step_by(11) {
            if b.first_solid([p[0], p[1] + 1.6, p[2]], [0.0, 1.0, 0.0], 30.0) < 30.0 {
                continue;
            }
            all += 1;
            let near = (0..8).filter(|k| {
                let (s, c) = (*k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                b.first_solid([p[0], p[1] + 0.5, p[2]], [s, 0.0, c], 8.0) < 8.0 || (2..=16).any(|m| b.land.cover(p[0] + s * m as f32 * 0.5, p[2] + c * m as f32 * 0.5) != crate::battleground::land::Cover::Road)
            }).count();
            if near < 3 {
                let q = turn([p[0], p[2]]);
                *bare.entry(((q[0] / 12.0) as u32 * 12, (q[1] / 12.0) as u32 * 12)).or_insert(0) += 1;
            }
        }
        println!("ms a picture: bare {} of {all}: {:?} cut off", bare.values().sum::<i32>(), bare);
        let since = std::time::Instant::now();
        (0..8).for_each(|k| { b.fighters[0].yaw = k as f32 * 0.8; let _ = b.frame(); });
        println!("{:.0} ms a picture, {} blocks, {} trees", since.elapsed().as_secs_f32() * 125.0, b.blocks.len(), stage.plan.trees.len());
        let mut count = std::collections::BTreeMap::new();
        b.blocks.iter().for_each(|k| *count.entry(format!("{:?}", k.solid)).or_insert(0) += 1);
        println!("{count:?} cut off {:?}", b.cut_off());
    }
}
