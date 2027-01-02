//! Border corridor: a strip of works, customs yards and dormitories in the woods, on both sides of a river, to be crossed from one end to the other.
//! One begins at one end and leaves at the other. Three ways lead over the river: a road bridge of concrete, a railway bridge of steel, and a plank way
//! low over the water that one has to know of. The banks are fenced from end to end, so these three are the only ways.
//!
//! Everything is laid out in the measure of the land (x east along the strip, z north), and the seed turns the whole of it about, so that the start is now
//! at the one end and now at the other.
//!
//! The ground is drawn on a grid of one metre first and cut into as few meadows and slabs as go, so that nothing is left bare and nothing lies twice.
//! Vehicles, wagons, containers, pylons, pipes, fences and small things are those of outdoor_things.rs, each at a place of a table and with a number of its own.

use sandbox_world::rng::Rng;

use super::doors::HALF_SINGLE;
use super::foundry::{amid, Area, Exit, Gap, Hangs, Kind, Meadow, Plan, Room, Tree, BARRED, GATE, GROUND, RUN};
use super::land::Cover;
use super::maps::{self, About};
use super::heavy_things::Wagon;
use super::land::Land;
use super::station_things::Station;
use super::outdoor_things::Out;
use super::vehicles::{Bed, Body, State};
use super::wall_things::{Sandbags, Stance};
use super::works_things::wires_between;
use super::yard_things::{Bin, Spoil};
use super::rooms::{House, Works, HIGH, SLAB, STOREY};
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
const REED: C = [186.0, 160.0, 102.0];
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
    ([53.0, 130.0], [83.0, 146.0], CONC), ([67.0, 146.0], [83.0, 160.0], PAVE), ([97.0, 143.0], [127.0, 161.0], CONC), ([83.0, 152.0], [97.0, 156.0], PAVE), ([97.0, 161.0], [101.0, 174.0], PAVE),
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
    ([53.0, 130.0], [55.0, 146.0], Lies::Field), ([58.0, 144.0], [66.0, 146.0], Lies::Field), ([73.0, 130.0], [83.0, 131.0], Lies::Field), ([81.0, 146.0], [83.0, 155.0], Lies::Field), ([104.0, 157.0], [114.0, 158.0], Lies::Field), ([125.0, 146.0], [127.0, 156.0], Lies::Field),
    ([246.0, 126.0], [249.0, 129.0], Lies::Field), ([252.0, 127.0], [270.0, 129.0], Lies::Field), ([279.0, 127.0], [298.0, 129.0], Lies::Field), ([299.0, 150.0], [302.0, 164.0], Lies::Field), ([246.0, 153.0], [249.0, 163.0], Lies::Field),
    ([248.0, 211.0], [251.0, 213.0], Lies::Field), ([283.0, 196.0], [286.0, 198.0], Lies::Field), ([268.0, 188.0], [272.0, 190.0], Lies::Field), ([297.0, 199.0], [298.0, 206.0], Lies::Field),
    ([207.0, 187.0], [209.0, 192.0], Lies::Field), ([236.0, 196.0], [240.0, 199.0], Lies::Field), ([231.0, 206.0], [240.0, 212.0], Lies::Field),
    ([43.0, 118.0], [45.0, 123.0], Lies::Field), ([85.0, 110.0], [87.0, 121.0], Lies::Field),
    // Paths that feet have worn through the grass.
    ([44.0, 160.0], [46.0, 174.0], Lies::Worn), ([44.0, 158.0], [53.0, 160.0], Lies::Worn), ([127.0, 150.0], [136.0, 152.0], Lies::Worn), ([142.0, 156.0], [150.0, 158.0], Lies::Worn), ([112.0, 161.0], [114.0, 174.0], Lies::Worn),
    ([96.0, 214.0], [98.0, 228.0], Lies::Worn), ([167.0, 200.0], [175.0, 202.0], Lies::Worn), ([36.0, 230.0], [38.0, 244.0], Lies::Worn), ([156.0, 233.0], [158.0, 251.0], Lies::Worn), ([262.0, 233.0], [264.0, 238.0], Lies::Worn),
    // Before the unfinished building and among the transformers it has grown over.
    ([212.0, 156.0], [220.0, 172.0], Lies::Field), ([226.0, 158.0], [232.0, 174.0], Lies::Field), ([143.0, 191.0], [147.0, 195.0], Lies::Field), ([159.0, 207.0], [165.0, 211.0], Lies::Field),
];

/// Rises of the ground with dry grass on them, where nothing stands: from, to, how high.
const HILLS: &[([f32; 2], [f32; 2], f32)] = &[
    ([26.0, 123.0], [42.0, 150.0], 1.6), ([26.0, 188.0], [36.0, 214.0], 1.1), ([44.0, 150.0], [61.0, 172.0], 1.4), ([44.0, 236.0], [96.0, 250.0], 2.2), ([108.0, 236.0], [170.0, 250.0], 1.7),
    ([90.0, 108.0], [118.0, 124.0], 1.8), ([156.0, 134.0], [174.0, 170.0], 1.2), ([100.0, 214.0], [136.0, 226.0], 1.0), ([214.0, 108.0], [248.0, 123.0], 1.9), ([256.0, 108.0], [316.0, 123.0], 1.5),
    ([306.0, 130.0], [325.0, 170.0], 1.8), ([206.0, 246.0], [300.0, 251.0], 0.9), ([36.0, 216.0], [96.0, 227.0], 1.3), ([322.0, 188.0], [334.0, 225.0], 1.4),
    // Ditches that drain the yards and the line, with what has been thrown into them.
    ([132.0, 186.0], [138.0, 212.0], -0.9), ([136.0, 146.0], [142.0, 172.0], -0.8), ([84.0, 124.0], [89.0, 142.0], -0.8), ([206.0, 233.0], [300.0, 238.0], -0.7), ([98.0, 233.0], [170.0, 236.0], -0.6),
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
const FENCES: &[([f32; 2], [f32; 2])] = &[
    // Behind and beside the customs yard.
    ([38.0, 214.0], [62.0, 214.0]), ([70.0, 214.0], [94.0, 214.0]), ([94.0, 189.0], [94.0, 201.0]), ([94.0, 206.0], [94.0, 214.0]), ([38.0, 193.0], [38.0, 214.0]),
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
    [41.0, 189.0], [40.0, 209.0], [88.0, 188.0], [91.0, 196.0], [68.0, 205.0], [56.0, 197.0], [39.5, 203.0], [80.0, 212.0],
    [54.0, 130.8], [81.5, 131.5], [81.0, 145.0], [68.5, 158.0], [80.0, 158.0], [98.0, 159.0], [125.5, 159.0], [125.5, 144.5],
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

fn shade(c: C, by: f32) -> C {
    c.map(|v| v * by)
}

/// Puts a thing of outdoor_things.rs on the ground of the strip, turned by quarters.
fn put(p: &mut Plan, what: Out, at: [f32; 2], quarter: u32) {
    p.things.push(what.stands(at, Some(GROUND), quarter));
}

/// A number of its own for each thing: no two are alike.
fn number(dice: &mut Rng) -> u32 {
    dice.below(10_000)
}

fn thing(p: &mut Plan, dice: &mut Rng, what: Thing, at: [f32; 2], along_z: bool) {
    let (quarter, seed) = (u32::from(along_z), number(dice));
    // What looks the other way as often as not.
    let turned = quarter + 2 * dice.below(2);
    match what {
        Thing::Lorry(c) => {
            let bed = [Bed::Box, Bed::Box, Bed::Flat, Bed::Tank][dice.below(4) as usize];
            let state = if dice.below(5) == 0 { State::Wrecked } else { State::Whole };
            put(p, Out::Lorry { bed, c, state, seed }, at, turned);
        }
        Thing::Van(c) => put(p, Out::Car { body: if dice.below(3) == 0 { Body::Minibus } else { Body::Van }, c, state: State::Whole, seed }, at, turned),
        Thing::Wreck => {
            let body = [Body::Hatchback, Body::Saloon, Body::Estate, Body::Pickup][dice.below(4) as usize];
            let state = if dice.below(2) == 0 { State::Burnt } else { State::Wrecked };
            put(p, Out::Car { body, c: super::vehicles::car_colour(seed), state, seed }, at, turned);
        }
        Thing::Box(c, over) => {
            put(p, Out::Container { long: false, c, open: dice.below(5) == 0, seed }, at, quarter);
            if over > 0 {
                let second = [RUST, BLUE_PAINT, OCHRE, RED_PAINT, GREEN_PAINT][dice.below(5) as usize];
                let shift = dice.range_f32(-0.25, 0.25);
                p.things.push(Out::Container { long: false, c: second, open: false, seed: number(dice) }.stands([at[0] + shift, at[1]], Some(GROUND + 2.59), quarter));
            }
        }
        Thing::Trailer(c) => {
            put(p, Out::Lorry { bed: Bed::Flat, c: PANEL, state: State::Whole, seed }, at, quarter);
            let back = if along_z { [at[0], at[1] - 1.45] } else { [at[0] - 1.45, at[1]] };
            p.things.push(Out::Container { long: false, c, open: false, seed: number(dice) }.stands(back, Some(GROUND + 1.17), quarter));
        }
        Thing::Wagon(c) => put(p, Out::Wagon { kind: Wagon::Closed, c, seed }, at, quarter),
        Thing::Tank => put(p, Out::Wagon { kind: Wagon::Tank, c: [86.0, 88.0, 82.0], seed }, at, quarter),
        Thing::Flat => put(p, Out::Wagon { kind: Wagon::Open, c: RUST, seed }, at, quarter),
    }
}

/// A fence of concrete panels with wire along x or z, a field every 2.5 m: here and there one leans or has fallen.
fn fence(p: &mut Plan, dice: &mut Rng, a: [f32; 2], b: [f32; 2]) {
    let k = usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs());
    let n = ((b[k] - a[k]) / 2.5).floor().max(1.0) as usize;
    for i in 0..n {
        let mut at = a;
        at[k] = a[k] + 2.5 * i as f32 + 1.29;
        let stance = match dice.below(14) { 0 => Stance::Leaning, 1 => Stance::Fallen, _ => Stance::Upright };
        put(p, Out::Panel { stance, wire: true, seed: number(dice) }, at, k as u32);
    }
}

/// Chain link about the transformers, cut here and there.
fn chain_link(p: &mut Plan, dice: &mut Rng, a: [f32; 2], b: [f32; 2]) {
    let k = usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs());
    let n = ((b[k] - a[k]) / 2.5).floor().max(1.0) as usize;
    for i in 0..n {
        let mut at = a;
        at[k] = a[k] + 2.5 * i as f32 + 1.27;
        put(p, Out::ChainLink { gap: dice.below(8) == 0, seed: number(dice) }, at, k as u32);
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

/// Two lagged heating pipes on supports along z, from one end to the other, which rise in a portal over what has to pass under them: `over` from south to north.
fn pipes(p: &mut Plan, dice: &mut Rng, x: f32, z: [f32; 2], over: &[[f32; 2]]) {
    let low = 0.8;
    let mut from = z[0];
    let run = |p: &mut Plan, dice: &mut Rng, a: f32, b: f32| {
        let n = ((b - a) / 20.0).ceil().max(1.0);
        let long = (b - a) / n;
        for k in 0..n as usize {
            put(p, Out::HeatPipes { long, high: low, seed: 2 * number(dice) }, [x, a + long * (k as f32 + 0.5)], 1);
        }
    };
    for o in over {
        run(p, dice, from, o[0] - 0.9);
        put(p, Out::PipePortal { wide: o[1] - o[0], low, high: 4.6, seed: 2 * number(dice) }, [x, (o[0] + o[1]) / 2.0], 1);
        from = o[1] + 0.9;
    }
    run(p, dice, from, z[1]);
}

/// Small things that lie about, on a slab or in the grass: by their kind.
fn clutter(p: &mut Plan, dice: &mut Rng, [x, z]: [f32; 2], kind: u32) {
    let seed = number(dice);
    let quarter = dice.below(4);
    let what = match kind % 10 {
        0 => Out::Pallets { n: 1 + dice.below(5), seed },
        1 => Out::Tyres { seed },
        2 => {
            for k in 0..2 + dice.below(3) {
                let at = [x + 0.65 * (k % 2) as f32, z + 0.65 * (k / 2) as f32];
                let c = [[60.0, 84.0, 110.0], [128.0, 62.0, 40.0], [82.0, 96.0, 70.0]][dice.below(3) as usize];
                put(p, Out::Barrel { c }, at, 0);
            }
            return;
        }
        3 => Out::CableDrum { seed },
        4 => Out::RubbishBags { seed },
        5 => Out::ConcreteBlock { cube: dice.below(2) == 0, seed },
        6 => Out::Planks { seed },
        7 => Out::Skip { c: [GREEN_PAINT, RUST, BLUE_PAINT][dice.below(3) as usize], seed },
        8 => Out::Crates { seed },
        _ => Out::Jerrycans { seed },
    };
    put(p, what, [x, z], quarter);
}

/// A lamp under the ceiling of a room: one of three burns no more.
fn lamp(p: &mut Plan, dice: &mut Rng, at: [f32; 3], tube: bool, along_x: bool) {
    p.lamps.push(Hangs { at, tube, along_x, burns: dice.below(3) > 0 });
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
    // Lamps on the parapets, and across the road the lorry that will never leave: one squeezes past its tail.
    for (x, z, quarter) in [(178.0, a + 0.45, 1), (191.0, b - 0.45, 3), (200.0, a + 0.45, 1)] {
        put(p, Out::Lamp { high: 6.0 }, [x, z], quarter);
    }
    put(p, Out::Lorry { bed: Bed::Box, c: [118.0, 92.0, 66.0], state: State::Burnt, seed: 11 }, [189.6, 180.9], 1);
    for (x, z) in [(187.4, 177.6), (192.2, 182.0), (186.8, 181.4)] {
        put(p, Out::Tyres { seed: 5 }, [x, z], 0);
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
    // Under the deck the girders that carry it: two along, and across them at every post.
    for z in [a + 1.5, b - 1.7] {
        stands(p, [from, to], [z, z + 0.2], [-0.75, -0.18], shade(c, 0.75));
    }
    for i in 0..=2 * n {
        let x = from + i as f32 * step / 2.0;
        stands(p, [x - 0.08, x + 0.08], [a, b], [-0.5, -0.18], shade(c, 0.9));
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
    for n in 0..96 {
        let z = if n < 30 { if n % 2 == 0 { dice.range_f32(108.0, 115.6) } else { dice.range_f32(120.4, 128.0) } } else { dice.range_f32(106.0, 253.0) };
        if CROSSINGS.iter().any(|c| z > c[0] - 1.4 && z < c[1] + 1.4) {
            continue;
        }
        let x = if n % 3 == 0 { hi - dice.range_f32(6.4, 9.0) } else { lo + dice.range_f32(6.4, 9.0) };
        for _ in 0..if n < 30 { 5 } else { 3 } {
            let (a, b) = (x + dice.range_f32(-0.9, 0.9), z + dice.range_f32(-1.1, 1.1));
            let top = dice.range_f32(0.5, 1.5);
            stands(p, [a - 0.011, a + 0.011], [b - 0.011, b + 0.011], [-GROUND - 0.5, -GROUND + top], shade(REED, 0.75 + 0.35 * dice.next_f32()));
            if dice.below(3) == 0 {
                stands(p, [a - 0.02, a + 0.02], [b - 0.02, b + 0.02], [-GROUND + top, -GROUND + top + 0.13], shade(REED, 0.65));
            }
        }
    }
}

/// A fallen trunk: lengths of it that do not quite line up, the stumps of boughs, and the plate of its roots. `y`: the ground under it.
fn log(p: &mut Plan, dice: &mut Rng, [x, z]: [f32; 2], y: f32, along_z: bool, long: f32) {
    let c = shade(BARK, 0.75 + 0.5 * dice.next_f32());
    let thick = dice.range_f32(0.22, 0.38);
    let block = |p: &mut Plan, a: [f32; 2], s: [f32; 2], up: [f32; 2], c: C| {
        let (u, v) = if along_z { ([x + s[0], x + s[1]], [z + a[0], z + a[1]]) } else { ([x + a[0], x + a[1]], [z + s[0], z + s[1]]) };
        p.stands([u[0], v[0]], [u[1], v[1]], [y + up[0], y + up[1]], Solid::Wall, c);
    };
    let piece = long / 3.0;
    for k in 0..3 {
        let (a, off) = (-long / 2.0 + piece * k as f32, dice.range_f32(-0.08, 0.08));
        let half = thick / 2.0 * (1.0 - 0.16 * k as f32);
        block(p, [a, a + piece + 0.05], [off - half, off + half], [-0.25, 2.0 * half], shade(c, 0.92 + 0.08 * k as f32));
    }
    block(p, [-long / 2.0 - 0.18, -long / 2.0], [-thick * 1.5, thick * 1.4], [-0.3, thick * 2.0], shade(c, 0.7));
    for _ in 0..3 {
        let (a, s) = (dice.range_f32(-long * 0.3, long * 0.45), if dice.below(2) == 0 { -1.0 } else { 1.0 });
        let reach = s * dice.range_f32(0.35, 0.8);
        block(p, [a, a + 0.08], [reach.min(0.0), reach.max(0.0)], [thick * 0.6, thick * 0.6 + 0.08], shade(c, 0.85));
    }
}

/// A boulder, half sunk into the ground at `y`.
fn stone(p: &mut Plan, dice: &mut Rng, [x, z]: [f32; 2], y: f32, size: f32) {
    let (a, b) = (size * dice.range_f32(0.6, 1.0), size * dice.range_f32(0.6, 1.0));
    p.solid([x - a / 2.0, z - b / 2.0], [x + a / 2.0, z + b / 2.0], [y - size * 0.4, y + size * dice.range_f32(0.3, 0.6)], Solid::Rock);
}

/// How high the bank or the bed of the river is, so far from the edge of its meadow.
fn bank(edge: f32) -> f32 {
    let t = (edge / (-BED * 2.2)).clamp(0.0, 1.0);
    GROUND - 0.02 + BED * t * t * (3.0 - 2.0 * t)
}

/// What the river has left at its banks: stones, driftwood, barrels that float, a boat that sank.
fn flotsam(p: &mut Plan, dice: &mut Rng) {
    let [lo, hi] = RIVER;
    let free = |z: f32| !CROSSINGS.iter().any(|c| z > c[0] - 2.0 && z < c[1] + 2.0);
    for n in 0..90 {
        let z = dice.range_f32(107.0, 252.0);
        let edge = dice.range_f32(4.5, 8.6);
        if free(z) {
            stone(p, dice, [if n % 2 == 0 { lo + edge } else { hi - edge }, z], bank(edge), if n % 7 == 0 { 1.2 } else { 0.55 });
        }
    }
    for (n, z) in [110.0, 131.0, 147.0, 162.0, 170.0, 192.0, 206.0, 219.0, 240.0, 250.0].into_iter().enumerate() {
        let edge = dice.range_f32(6.6, 8.2);
        let x = if n % 2 == 0 { lo + edge } else { hi - edge };
        let long = dice.range_f32(2.4, 4.6);
        let at = [x, z + dice.range_f32(-2.0, 2.0)];
        log(p, dice, at, bank(edge).max(-0.1), n % 3 != 0, long);
    }
    for (edge, z) in [(8.6, 124.0), (9.4, 158.0), (8.4, 188.0), (17.4, 203.0), (16.8, 140.0), (9.0, 238.0), (8.0, 112.0), (17.8, 170.5)] {
        let c = [[60.0, 84.0, 110.0], [128.0, 62.0, 40.0], [96.0, 86.0, 60.0]][dice.below(3) as usize];
        p.things.push(Out::Barrel { c }.stands([lo + edge, z], Some(-0.5), 0));
    }
    // A boat that has gone down by its stern: planks of its sides, thwarts, the bow still out.
    for (z, edge) in [(196.0, 8.9), (134.0, 16.6)] {
        let x = lo + edge;
        let c = shade([92.0, 78.0, 62.0], 1.0);
        for k in 0..6 {
            let (a, up) = (z - 1.8 + 0.6 * k as f32, -0.45 + 0.11 * k as f32);
            let half = if k == 5 { 0.35 } else { 0.75 };
            for sx in [-half, half - 0.08] {
                p.stands([x + sx, a], [x + sx + 0.08, a + 0.62], [up, up + 0.5], Solid::Wall, shade(c, 0.9 + 0.05 * k as f32));
            }
            p.stands([x - half, a], [x + half, a + 0.62], [up - 0.08, up], Solid::Wall, shade(c, 0.6));
            if k % 2 == 1 {
                p.stands([x - half, a + 0.2], [x + half, a + 0.4], [up + 0.3, up + 0.36], Solid::Wall, shade(c, 1.15));
            }
        }
        p.stands([x - 0.12, z + 1.8], [x + 0.12, z + 2.05], [0.1, 0.85], Solid::Wall, shade(c, 0.8));
    }
}

/// A line along x at a z from one place to another, in lengths of some 12 m.
fn track(p: &mut Plan, dice: &mut Rng, z: f32, x: [f32; 2]) {
    let n = ((x[1] - x[0]) / 12.0).ceil().max(1.0);
    let long = (x[1] - x[0]) / n;
    for k in 0..n as usize {
        put(p, Out::Rails { long, seed: number(dice) }, [x[0] + long * (k as f32 + 0.5), z], 0);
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
    for (side, x, out) in [(3u8, lo[0], -0.025f32), (1, hi[0], 0.025)] {
        let mut z = lo[1] + 0.3;
        while z < hi[1] - 0.5 {
            // Not over the door.
            if door != side || (z + 0.1 - mid[1]).abs() > 0.9 {
                let tone = shade(c, [0.62, 0.8, 1.15, 1.3][dice.below(4) as usize]);
                stands(p, [f32::min(x, x + out), f32::max(x, x + out)], [z, z + 0.22], [0.05, 2.25], tone);
            }
            z += 0.62;
        }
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
        p.roof(home);
        // Who the rooms belong to: one entry for each row and storey. The corridor and the stair hall have none and stay empty.
        let (lo, hi) = self.whole();
        for s in 0..self.storeys {
            // Each reaches half into the corridor, short of its middle: a row of small rooms alone has too little floor to be told of.
            let mid = (cz0 + cz1) / 2.0;
            for z in [[z0, mid - 0.15], [mid + 0.15, z0 + self.deep()]] {
                p.rooms.push((Use::Lockers, Area { lo: [first, z[0]], hi: [end, z[1]], y: GROUND + s as f32 * STOREY }));
            }
        }
        // Lamps of their own in every room, along the corridor and in the stair hall; tiles on the floor of the corridor and plates over it.
        // One lamp in three still burns.
        let mut hung = dice.below(3);
        let mut lamp = |p: &mut Plan, at: [f32; 3], tube: bool| {
            hung += 1;
            p.lamps.push(Hangs { at, tube, along_x: true, burns: hung % 3 == 0 });
        };
        for s in 0..self.storeys {
            let floor = GROUND + s as f32 * STOREY;
            let high = floor + HIGH - 0.1;
            for z in rows {
                for i in 0..self.per_side {
                    let x = room_x(i);
                    lamp(p, [(x[0] + x[1]) / 2.0, high, z + ROOM[1] / 2.0], false);
                }
            }
            let n = ((end - first) / 5.5).ceil().max(1.0);
            for k in 0..n as usize {
                lamp(p, [first + (end - first) * (k as f32 + 0.5) / n, high, mid], true);
            }
            lamp(p, [x0 + 3.5, high, z0 + self.deep() / 2.0], false);
            p.stands([first + 0.1, cz0 + 0.1], [end - 0.1, cz1 - 0.1], [floor, floor + 0.008], Solid::Floor, maps::TILES);
            p.stands([first + 0.1, cz0 + 0.1], [end - 0.1, cz1 - 0.1], [floor + HIGH - 0.035, floor + HIGH - 0.005], Solid::Floor, maps::PLATES);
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

/// Where the sheets of the warehouse roof have fallen in.
const HOLES: [([f32; 2], [f32; 2]); 3] = [([262.0, 144.0], [267.0, 148.5]), ([283.0, 137.0], [287.0, 140.0]), ([272.0, 152.0], [275.0, 158.0])];

/// The roof of the warehouse with its holes: sheets all around them, and one strip at its east end that says it is a roof.
fn broken_roof(p: &mut Plan, home: House) {
    let top = home.floor + home.storeys as f32 * STOREY;
    let y = [top - SLAB - 0.02, top - SLAB];
    let (lo, hi) = (home.lo, [home.hi[0] - 1.0, home.hi[1]]);
    let mut cuts: Vec<f32> = HOLES.iter().flat_map(|h| [h.0[0], h.1[0]]).chain([lo[0], hi[0]]).collect();
    cuts.sort_by(f32::total_cmp);
    for w in cuts.windows(2).filter(|w| w[1] - w[0] > 0.01) {
        match HOLES.iter().find(|h| h.0[0] < w[1] && h.1[0] > w[0]) {
            Some(h) => {
                p.solid([w[0], lo[1]], [w[1], h.0[1]], y, Solid::Wall);
                p.solid([w[0], h.1[1]], [w[1], hi[1]], y, Solid::Wall);
            }
            None => p.solid([w[0], lo[1]], [w[1], hi[1]], y, Solid::Wall),
        }
    }
    p.solid([hi[0], lo[1]], home.hi, y, Solid::Roof);
    p.houses.push(home);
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
    broken_roof(p, home);
    // The boiler house.
    let (lo, hi) = ([210.0, 190.0], [230.0, 208.0]);
    let gaps = [(0, 2, wide(217.0, 221.0)), (0, 3, Gap::Door(200.0)), (0, 0, Gap::Door(214.0)), (0, 0, wide(221.0, 225.0)), (0, 1, Gap::Window(195.0)), (0, 1, Gap::Window(205.0)), (0, 3, Gap::Window(193.0)), (0, 2, Gap::Window(213.0)), (0, 2, Gap::Window(226.5)), (1, 1, Gap::Window(196.0)), (1, 0, Gap::Window(214.0)), (1, 0, Gap::Window(227.0)), (1, 2, Gap::Window(214.0)), (1, 2, Gap::Window(226.0)), (1, 0, Gap::Window(220.0)), (1, 3, Gap::Window(196.0))];
    let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 2, works: Works::Lit, gaps: &gaps });
    p.roof(home);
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
    p.roof(home);
    p.locks.push(([311.0, GROUND, between], STRONG_KEY));
    // Two booths of the customs of the west, beside the road.
    for (x, z) in [(50.0, 186.5), (50.0, 168.5)] {
        let (lo, hi) = ([x, z], [x + 4.5, z + 4.0]);
        let gaps = [(0, 1, Gap::Door(z + 2.0)), (0, 3, Gap::Window(z + 2.0)), (0, 0, Gap::Window(x + 2.2)), (0, 2, Gap::Window(x + 2.2))];
        let home = p.walls(&Room { lo, hi, floor: GROUND, storeys: 1, works: Works::Lit, gaps: &gaps });
        p.roof(home);
    }
    // The dormitories: which rooms are locked is said by the seed.
    for (at, per_side, storeys, locks) in [([55.0, 132.0], 4, 3, 3), ([99.0, 145.0], 4, 2, 2)] {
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

/// The lamps of the houses that are not dormitories: one of three is dead.
fn lamps_of_the_houses(p: &mut Plan, dice: &mut Rng) {
    let low = GROUND + HIGH - 0.1;
    // In the halls two storeys high they hang from the roof.
    let tall = low + STOREY;
    // Few of them: every lamp of a hall is asked for at every point of it that is drawn.
    for x in [258.0, 274.0, 290.0] {
        for z in [138.5, 153.5] {
            lamp(p, dice, [x, tall, z], true, true);
        }
    }
    for [x, z] in [[214.0, 194.0], [226.0, 198.0], [216.0, 204.0]] {
        lamp(p, dice, [x, tall, z], true, false);
    }
    for k in 0..7 {
        lamp(p, dice, [47.8 + 5.6 * k as f32, low, 114.0], false, true);
    }
    for at in [[120.0, 193.5], [124.5, 196.5], [302.0, 192.5], [308.0, 192.5], [314.2, 192.5], [52.2, 188.5], [52.2, 170.5]] {
        lamp(p, dice, [at[0], low, at[1]], false, true);
    }
}

/// One of the things of a building site on a floor at `y`: by its turn.
fn builders(p: &mut Plan, dice: &mut Rng, [x, z]: [f32; 2], y: f32, kind: u32) {
    let seed = number(dice);
    let t = 0.85 + 0.25 * dice.next_f32();
    let put_on = |p: &mut Plan, what: Out, quarter: u32| p.things.push(what.stands([x, z], Some(y), quarter));
    let block = |p: &mut Plan, a: [f32; 2], b: [f32; 2], up: [f32; 2], c: C| p.stands([x + a[0], z + a[1]], [x + b[0], z + b[1]], [y + up[0], y + up[1]], Solid::Wall, c);
    match kind {
        // Bricks stacked on a pallet, the top course begun.
        0 => {
            block(p, [-0.6, -0.5], [0.6, 0.5], [0.0, 0.14], shade(WOOD, t));
            for k in 0..4 {
                let (inset, up) = (0.03 * (k % 2) as f32, 0.14 + 0.2 * k as f32);
                block(p, [-0.55 + inset, -0.45 + inset], [if k == 3 { 0.1 } else { 0.55 - inset }, 0.45 - inset], [up, up + 0.18], shade(BRICK, t * (0.9 + 0.06 * k as f32)));
            }
        }
        // Blocks of the walls not yet laid.
        1 => {
            for (a, b, up) in [(-0.9, -0.1, 0.0), (0.0, 0.8, 0.0), (-0.5, 0.3, 0.32), (-0.7, 0.1, 0.64)] {
                block(p, [a, -0.35], [b, 0.35], [up, up + 0.3], shade(PANEL, t * 0.85));
            }
        }
        2 => put_on(p, Out::Planks { seed }, 0),
        // Sacks of cement, some burst.
        3 => {
            for k in 0..6 {
                let (a, up) = (-0.8 + 0.55 * (k % 3) as f32, 0.2 * (k / 3) as f32);
                block(p, [a, -0.35], [a + 0.5, 0.35], [up, up + 0.2], shade([158.0, 150.0, 132.0], t * (0.86 + 0.04 * k as f32)));
            }
            block(p, [0.9, -0.5], [1.6, 0.4], [0.0, 0.03], [170.0, 166.0, 156.0]);
        }
        4 => put_on(p, Out::CementMixer { c: [176.0, 112.0, 48.0], seed }, dice.below(4)),
        // A bundle of rods for the concrete, on two battens.
        5 => {
            for a in [-1.3, 1.2] {
                block(p, [a, -0.4], [a + 0.12, 0.4], [0.0, 0.09], shade(WOOD, t));
            }
            for k in 0..9 {
                let (s, up) = (-0.3 + 0.07 * k as f32, 0.09 + 0.035 * (k % 3) as f32);
                let off = dice.range_f32(-0.15, 0.15);
                block(p, [-1.7 + off, s], [1.7 + off, s + 0.025], [up, up + 0.025], shade(RUST, 0.7 + 0.06 * k as f32));
            }
        }
        // A wall half built: every course shorter than the one below.
        6 | 7 => {
            let along = kind == 6;
            for k in 0..5 {
                let (a, b) = (-1.4 + 0.22 * k as f32, 1.4 - dice.range_f32(0.1, 0.4) * k as f32);
                let up = [0.25 * k as f32, 0.25 * k as f32 + 0.235];
                let c = shade(BRICK, t * if k % 2 == 0 { 1.0 } else { 0.86 });
                if along { block(p, [a, -0.12], [b, 0.12], up, c) } else { block(p, [-0.12, a], [0.12, b], up, c) }
            }
        }
        // A tower of scaffold poles and boards.
        _ => {
            for (a, b) in [(-1.0, -0.4), (1.0, -0.4), (-1.0, 0.4), (1.0, 0.4)] {
                block(p, [a - 0.025, b - 0.025], [a + 0.025, b + 0.025], [0.0, 2.2], STEEL);
            }
            block(p, [-1.05, -0.45], [1.05, 0.45], [1.35, 1.42], shade(WOOD, t));
            for up in [0.7, 2.14] {
                block(p, [-1.0, -0.425], [1.0, -0.38], [up, up + 0.045], STEEL);
                block(p, [-1.0, 0.38], [1.0, 0.425], [up, up + 0.045], STEEL);
            }
        }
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
    p.chest(Chest::Tools, [224.5, 150.9], 2, GROUND + 2.0 * STOREY, Use::Workshop);
    p.chest(Chest::Crate, [218.0, 131.25], 0, GROUND + 3.0 * STOREY, Use::Stores);
    p.chest(Chest::Crate, [229.0, 131.25], 0, GROUND, Use::Stores);
    // What the builders left on every floor, and the room entries of the floors.
    for k in 0..4 {
        let y = GROUND + k as f32 * STOREY;
        let mut spots: [[f32; 2]; 9] = [[220.0, 133.4], [225.2, 134.0], [230.4, 133.2], [219.6, 144.4], [224.4, 148.4], [229.8, 147.8], [230.6, 139.4], [224.6, 141.6], [218.8, 149.4]];
        for i in (1..spots.len()).rev() {
            spots.swap(i, dice.below(i as u32 + 1) as usize);
        }
        for (n, at) in spots.into_iter().enumerate() {
            // Not before what is to be searched.
            if !p.chests.iter().any(|c| (c.at[1] - y).abs() < 1.0 && (c.at[0] - at[0]).hypot(c.at[2] - at[1]) < 3.0) {
                builders(p, dice, at, y, n as u32);
            }
        }
        p.rooms.push((Use::Hall, Area { lo, hi, y }));
    }
    // Nets hung along the edges, torn here and there, and water that stands on the floors.
    for k in 1..4 {
        let y = k as f32 * STOREY;
        for (from, to, fixed, along_z) in [(132.0, 150.0, hi[0] + 0.05, true), (217.0, 232.0, lo[1] - 0.1, false)] {
            let mut a = from;
            while a < to - 0.5 {
                let b = f32::min(a + 3.6, to);
                if dice.below(4) > 0 {
                    let c = [74.0, 96.0, 74.0];
                    let low = y + dice.range_f32(1.1, 1.6);
                    for up in [low, low + 0.45, low + 0.9, y + STOREY - 0.3] {
                        let (x, z) = if along_z { ([fixed, fixed + 0.015], [a, b]) } else { ([a, b], [fixed, fixed + 0.015]) };
                        stands(p, x, z, [up, up + 0.02], c);
                    }
                    let mut u = a + 0.25;
                    while u < b {
                        let (x, z) = if along_z { ([fixed, fixed + 0.015], [u, u + 0.018]) } else { ([u, u + 0.018], [fixed, fixed + 0.015]) };
                        stands(p, x, z, [low, y + STOREY - 0.3], c);
                        u += 0.9;
                    }
                }
                a = b + 0.15;
            }
        }
        for _ in 0..5 {
            let (x, z) = (dice.range_f32(218.0, 230.0), dice.range_f32(132.0, 148.0));
            let (wide, deep) = (dice.range_f32(0.6, 2.2), dice.range_f32(0.5, 1.6));
            p.stands([x, z], [x + wide, z + deep], [GROUND + y, GROUND + y + 0.004], Solid::Floor, maps::WATER);
        }
    }
    // The hut of the site, open, and poles of the scaffold that lie beside it.
    p.things.push(Out::Container { long: false, c: [70.0, 104.0, 128.0], open: true, seed: number(dice) }.stands([209.0, 149.0], Some(GROUND), 1));
    for k in 0..5 {
        stands(p, [207.4 + 0.14 * k as f32, 207.47 + 0.14 * k as f32], [154.0, 157.6], [0.02 * k as f32, 0.07 + 0.02 * k as f32], STEEL);
    }
    p.rooms.push((Use::Hall, Area { lo, hi: [hi[0] - 7.0, hi[1]], y: GROUND + 4.0 * STOREY }));
    for (x, z, k) in [(228.0, 134.0, 1), (217.0, 148.0, 2), (222.0, 140.0, 3), (221.0, 133.0, 4)] {
        p.floors.push(([x, GROUND + k as f32 * STOREY, z], Use::Workshop));
    }
    for (x, z, n) in [(236.0, 134.0, 5), (235.5, 153.5, 3), (209.5, 142.0, 7)] {
        put(p, Out::Pallets { n, seed: number(dice) }, [x, z], 0);
    }
    put(p, Out::TowerCrane { high: 26.0, jib: 24.0, c: [172.0, 136.0, 56.0], seed: number(dice) }, [238.5, 139.0], 2);
    // A scaffold up its north face, and what the builders left on the ground.
    put(p, Out::Scaffold { fields: 4, tiers: 4, seed: number(dice) }, [227.0, 151.9], 0);
    put(p, Out::CementMixer { c: [170.0, 110.0, 50.0], seed: number(dice) }, [216.0, 154.5], 0);
    put(p, Out::Excavator { c: [176.0, 132.0, 40.0], seed: number(dice) }, [224.0, 165.0], 1);
    put(p, Out::Heap { what: Spoil::Sand, seed: number(dice) }, [211.0, 164.5], 0);
    put(p, Out::Heap { what: Spoil::Gravel, seed: number(dice) }, [236.0, 161.0], 0);
    put(p, Out::Beams { seed: number(dice) }, [218.0, 127.5], 0);
    put(p, Out::PipeStack { seed: number(dice) }, [229.0, 127.0], 0);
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
            // Goods on the floor and the shelves, each bay with its own kind.
            let deep = [z - 0.45, z + 0.45];
            for level in [0.0, 0.98, 2.18] {
                let mut x = a + 0.15;
                while x < b - 0.9 {
                    let wide = dice.range_f32(1.1, 1.7).min(b - 0.1 - x);
                    let mid = [x + wide / 2.0, z];
                    let seed = number(dice);
                    match dice.below(7) {
                        0 => p.things.push(Out::Crates { seed }.stands(mid, Some(GROUND + level), 0)),
                        1 => {
                            for k in 0..(wide / 0.62) as u32 {
                                let c = [[60.0, 84.0, 110.0], [128.0, 62.0, 40.0], [82.0, 96.0, 70.0]][seed as usize % 3];
                                p.things.push(Out::Barrel { c }.stands([x + 0.32 + 0.62 * k as f32, z], Some(GROUND + level), 0));
                            }
                        }
                        2 if level < 2.0 => p.things.push(Out::Station(Station::Cartons { seed }).stands(mid, Some(GROUND + level), 0)),
                        // Sacks in two courses, drums of cable, or cartons of one make.
                        3 => {
                            for k in 0..5 {
                                let (u, up) = (x + 0.42 * (k % 3) as f32 + 0.2 * (k / 3) as f32, level + 0.08 + 0.24 * (k / 3) as f32);
                                stands(p, [u, u + 0.4], deep, [up, up + 0.23], shade([156.0, 140.0, 108.0], 0.85 + 0.05 * k as f32));
                            }
                        }
                        4 => p.things.push(Out::CableDrum { seed: seed / 4 * 4 + 1 }.stands(mid, Some(GROUND + level), 0)),
                        5 => {
                            let high = dice.range_f32(0.35, if level == 0.0 { 0.75 } else { 0.9 });
                            let c = [[140.0, 112.0, 74.0], [106.0, 112.0, 84.0], [120.0, 92.0, 74.0], [110.0, 108.0, 100.0]][dice.below(4) as usize];
                            stands(p, [x, x + wide - 0.15], deep, [level + 0.08, level + 0.08 + high], shade(c, 0.85 + 0.25 * dice.next_f32()));
                        }
                        _ => {}
                    }
                    x += wide + 0.2;
                }
            }
        }
        if row == 1 || row == 2 {
            p.chest(Chest::Crate, [dice.range_f32(254.0, 260.0), if row == 1 { 144.4 } else { 147.1 }], if row == 1 { 0 } else { 2 }, GROUND, Use::Stores);
        }
    }
    // Pallets left standing in the aisles, and under each hole what came down: sheets, a girder that hangs, the pale light on the floor.
    for (x, z) in [(264.0, 138.5), (279.5, 153.0), (287.5, 153.0), (258.0, 153.2), (273.0, 133.4), (294.5, 138.8), (260.0, 153.0)] {
        let seed = number(dice);
        put(p, if seed % 2 == 0 { Out::Pallets { n: 2 + seed % 5, seed } } else { Out::Station(Station::Cartons { seed }) }, [x, z], seed % 2);
    }
    for (lo, hi) in HOLES {
        p.stands([lo[0] + 0.3, lo[1] + 0.4], [hi[0] - 0.2, hi[1] - 0.1], [GROUND, GROUND + 0.006], Solid::Floor, [206.0, 202.0, 190.0]);
        for k in 0..5 {
            let (x, z) = (dice.range_f32(lo[0], hi[0] - 1.6), dice.range_f32(lo[1], hi[1] - 1.0));
            let up = 0.03 + 0.04 * k as f32;
            stands(p, [x, x + dice.range_f32(0.7, 1.6)], [z, z + 0.8], [up, up + 0.03], shade(RUST, 0.7 + 0.12 * k as f32));
        }
        for k in 0..6 {
            let (x, up) = (lo[0] + 0.45 * k as f32, 6.2 - 0.42 * k as f32);
            stands(p, [x, x + 0.5], [lo[1] + 0.5, lo[1] + 0.66], [up - 0.22, up], shade(RUST, 0.65));
        }
    }
    // The office of the storekeeper: thin walls with panes, a roof of boards, a desk.
    let c = shade(OCHRE, 0.75);
    for (x, z) in [([291.0, 292.0], [143.4, 143.52]), ([293.6, 296.4], [143.4, 143.52]), ([291.0, 296.4], [148.5, 148.62]), ([291.0, 291.12], [143.52, 148.5])] {
        stands(p, x, z, [0.0, 1.0], c);
        stands(p, x, z, [2.05, 2.5], c);
        let long = usize::from(x[1] - x[0] < z[1] - z[0]);
        let (from, to) = if long == 0 { (x[0], x[1]) } else { (z[0], z[1]) };
        let mut u = from;
        while u <= to {
            let v = f32::min(u, to - 0.1);
            if long == 0 { stands(p, [v, v + 0.1], z, [1.0, 2.05], shade(c, 0.8)) } else { stands(p, x, [v, v + 0.1], [1.0, 2.05], shade(c, 0.8)) }
            u += 1.2;
        }
    }
    stands(p, [290.9, 296.5], [143.3, 148.72], [2.5, 2.62], shade(PANEL, 0.7));
    stands(p, [293.4, 295.4], [147.2, 148.1], [0.7, 0.78], WOOD);
    for x in [293.45, 295.25] {
        stands(p, [x, x + 0.08], [147.25, 148.05], [0.0, 0.7], DARK);
    }
    stands(p, [294.0, 294.6], [147.7, 147.9], [0.78, 1.18], [44.0, 52.0, 60.0]);
    p.chest(Chest::Cabinet, [296.3, 146.0], 3, GROUND, Use::Office);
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
    put(p, Out::ForkLift { c: [184.0, 140.0, 48.0], seed: number(dice) }, [274.0, 146.0], 1);
    for x in [254.0, 270.0, 293.0] {
        let kind = [0, 3, 8][dice.below(3) as usize];
        clutter(p, dice, [x, 163.8], kind);
    }
    for (x, side) in [(250.12, 1), (297.88, 3)] {
        for z in [134.0, 151.0, 159.0] {
            p.chest(if dice.below(2) == 0 { Chest::Crate } else { Chest::Tools }, [x, z], side, GROUND, Use::Stores);
        }
    }
    for (x, z) in [(263.0, 146.0), (279.0, 146.0), (286.0, 146.0), (257.0, 159.0), (285.0, 133.0)] {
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
            let seed = number(dice);
            put(p, Out::Car { body: [Body::Saloon, Body::Estate][(k / 4) as usize], c: super::vehicles::car_colour(seed), state: State::Wrecked, seed }, [x + 1.7, 114.0], 1);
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
    put(p, Out::Chimney { high: 30.0, seed: 3 }, [234.8, 193.0], 0);
    put(p, Out::Chimney { high: 24.0, seed: 8 }, [234.8, 203.0], 0);
    for z in [193.0, 203.0] {
        stands(p, [230.0, 233.4], [z - 0.35, z + 0.35], [2.6, 3.3], shade(RUST, 0.75));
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

/// A car stripped of what could be sold, up on stands.
fn on_stands(p: &mut Plan, dice: &mut Rng, [x, z]: [f32; 2], quarter: u32) {
    let seed = number(dice);
    let body = [Body::Saloon, Body::Hatchback, Body::Estate][dice.below(3) as usize];
    p.things.push(Out::Car { body, c: super::vehicles::car_colour(seed), state: State::Burnt, seed }.stands([x, z], Some(GROUND + 0.34), quarter));
    let along = quarter % 2 == 0;
    for a in [-1.4, 1.3] {
        for s in [-0.65, 0.55] {
            let (u, v) = if along { (x + a, z + s) } else { (x + s, z + a) };
            stands(p, [u, u + 0.16], [v, v + 0.16], [0.0, 0.55], shade(RED_PAINT, 0.8));
        }
    }
}

/// A rack of steel against a wall, with boxes, cans and parts on its boards.
fn shelves(p: &mut Plan, dice: &mut Rng, x: [f32; 2], z: [f32; 2]) {
    for u in [x[0], x[1] - 0.05] {
        stands(p, [u, u + 0.05], z, [0.0, 2.0], STEEL);
    }
    for y in [0.35, 0.95, 1.55] {
        stands(p, x, z, [y, y + 0.04], shade(STEEL, 0.8));
        let mut u = x[0] + 0.08;
        while u < x[1] - 0.25 {
            let (wide, high) = (dice.range_f32(0.14, 0.45), dice.range_f32(0.1, 0.4));
            if dice.below(4) > 0 {
                let c = [RED_PAINT, OCHRE, GREEN_PAINT, BLUE_PAINT, WOOD, PANEL][dice.below(6) as usize];
                stands(p, [u, f32::min(u + wide, x[1] - 0.06)], [z[0] + 0.05, z[1] - 0.05], [y + 0.04, y + 0.04 + high], shade(c, 0.85));
            }
            u += wide + 0.06;
        }
    }
}

/// The shelves of the strongroom, which no plan furnishes: what is worth most lies in the cabinets between them.
fn strongroom(p: &mut Plan, dice: &mut Rng) {
    shelves(p, dice, [313.4, 315.4], [196.3, 196.88]);
    shelves(p, dice, [311.5, 312.9], [196.3, 196.88]);
    shelves(p, dice, [315.9, 316.88], [189.6, 192.0]);
    shelves(p, dice, [315.9, 316.88], [192.4, 194.8]);
    for (x, z) in [(312.6, 190.6), (313.4, 190.7)] {
        put(p, Out::Station(Station::Safe), [x, z], 0);
    }
}

/// The workshop of the garages and the bay where cars were mended at the station.
fn workshops(p: &mut Plan, dice: &mut Rng) {
    for k in 0..7 {
        let x = 46.2 + 5.6 * k as f32;
        shelves(p, dice, [x + 3.45, x + 5.0], [110.62, 111.1]);
        // Tools on a board at the back.
        stands(p, [x + 2.4, x + 3.3], [110.62, 110.66], [1.1, 2.0], shade(WOOD, 0.7));
        for i in 0..5 {
            let u = x + 2.48 + 0.16 * i as f32;
            let down = dice.range_f32(1.25, 1.55);
            stands(p, [u, u + 0.04], [110.66, 110.69], [down, 1.9], STEEL);
            stands(p, [u - 0.04, u + 0.08], [110.66, 110.7], [down - 0.08, down], DARK);
        }
        // A pit with its edge of steel, boards across one end.
        if k % 3 == 0 {
            p.stands([x + 1.2, 112.2], [x + 2.2, 116.0], [GROUND, GROUND + 0.008], Solid::Floor, [22.0, 22.0, 22.0]);
            for u in [x + 1.12, x + 2.2] {
                p.stands([u, 112.1], [u + 0.08, 116.1], [GROUND, GROUND + 0.04], Solid::Floor, [150.0, 128.0, 60.0]);
            }
            p.stands([x + 1.1, 112.2], [x + 2.3, 112.9], [GROUND, GROUND + 0.05], Solid::Floor, maps::PLANKS);
        }
        let seed = number(dice);
        put(p, if seed % 2 == 0 { Out::Tyres { seed } } else { Out::Jerrycans { seed } }, [x - 0.2, 111.6], 0);
        if k == 2 || k == 5 {
            put(p, Out::CableDrum { seed }, [x + 0.5, 111.9], 0);
        }
    }
    on_stands(p, dice, [65.4 + 1.6, 114.0], 1);
    // South of the shop: a ramp of two beams, a car over it, what mending needs.
    on_stands(p, dice, [120.6, 187.6], 0);
    on_stands(p, dice, [111.0, 187.4], 2);
    shelves(p, dice, [123.4, 125.6], [189.4, 189.85]);
    shelves(p, dice, [125.8, 126.9], [189.4, 189.85]);
    for z in [186.6, 188.5] {
        p.stands([118.2, z], [123.0, z + 0.16], [GROUND, GROUND + 0.09], Solid::Floor, [140.0, 118.0, 60.0]);
    }
    p.stands([117.6, 186.2], [124.0, 189.0], [GROUND, GROUND + 0.005], Solid::Floor, maps::SOIL);
    for (x, z) in [(124.6, 186.4), (117.4, 189.2), (127.8, 193.0), (127.9, 196.5), (115.4, 199.8)] {
        let seed = number(dice);
        let what = match dice.below(4) { 0 => Out::Tyres { seed }, 1 => Out::Jerrycans { seed }, 2 => Out::Barrel { c: [128.0, 62.0, 40.0] }, _ => Out::Pallets { n: 2, seed } };
        put(p, what, [x, z], 0);
    }
    // The air pump and the hose beside the pumps.
    stands(p, [115.6, 116.1], [192.0, 192.5], [0.0, 1.2], shade(BLUE_PAINT, 1.1));
    stands(p, [115.7, 116.0], [192.1, 192.4], [1.2, 1.4], WHITE_PAINT);
}

/// A fire that one sees from far: stones, logs to sit on, and tongues of flame over what outdoor_things.rs lays.
fn big_fire(p: &mut Plan, dice: &mut Rng, [x, z]: [f32; 2], y: f32) {
    p.things.push(Out::CampFire { burns: true, seed: number(dice) }.stands([x, z], Some(y), 0));
    for (dx, dz, half, high, c) in [(0.0, 0.0, 0.13, 0.75, [238.0, 112.0, 28.0]), (0.04, -0.02, 0.06, 1.35, [252.0, 186.0, 62.0]), (-0.2, 0.13, 0.05, 0.95, [222.0, 86.0, 22.0]), (0.19, 0.17, 0.04, 0.7, [255.0, 214.0, 100.0]), (0.11, -0.2, 0.045, 1.05, [244.0, 140.0, 36.0])] {
        p.stands([x + dx - half, z + dz - half], [x + dx + half, z + dz + half], [y + 0.15, y + high], Solid::Wall, c);
    }
    log(p, dice, [x - 1.55, z], y + 0.02, true, 1.7);
    log(p, dice, [x + 1.55, z], y + 0.02, true, 1.5);
    log(p, dice, [x, z + 1.6], y + 0.02, false, 1.6);
}

/// About the sheds what a woodman and a hunter leave: hay, a chopping block with its axe, a stand to shoot from, tools against the walls.
fn about_the_sheds(p: &mut Plan, dice: &mut Rng) {
    let hay = [176.0, 146.0, 76.0];
    for (x, z, n) in [(143.4, 120.0, 5), (153.2, 127.8, 3), (163.0, 121.0, 4)] {
        for k in 0..n {
            let (u, up) = (x + 0.95 * (k % 2) as f32 + 0.4 * (k / 2) as f32, 0.5 * (k / 2) as f32);
            stands(p, [u, u + 0.9], [z, z + 0.55], [up, up + 0.48], shade(hay, 0.8 + 0.35 * dice.next_f32()));
        }
    }
    // The block and the axe in it, split wood about.
    stands(p, [154.0, 154.55], [124.5, 125.05], [0.0, 0.55], shade(BARK, 1.25));
    stands(p, [154.24, 154.3], [124.55, 125.15], [0.62, 0.68], WOOD);
    stands(p, [154.16, 154.38], [124.72, 124.8], [0.5, 0.7], STEEL);
    for _ in 0..12 {
        let (x, z) = (154.3 + dice.range_f32(-1.3, 1.3), 124.8 + dice.range_f32(-1.3, 1.3));
        let turn = dice.below(2) == 0;
        stands(p, [x, x + if turn { 0.4 } else { 0.1 }], [z, z + if turn { 0.1 } else { 0.4 }], [0.0, 0.09], shade([150.0, 118.0, 80.0], 0.8 + 0.4 * dice.next_f32()));
    }
    // A stack of firewood between posts.
    for k in 0..5 {
        stands(p, [135.4, 136.0], [126.4, 129.2], [0.22 * k as f32, 0.22 * k as f32 + 0.2], shade([128.0, 98.0, 66.0], 0.7 + 0.12 * (k % 3) as f32));
    }
    for z in [126.3, 129.2] {
        stands(p, [135.65, 135.77], [z, z + 0.1], [0.0, 1.35], BARK);
    }
    // The stand of the hunter: four legs, a floor with a low wall, a roof, a ladder.
    let (x, z) = (168.0, 125.5);
    for (dx, dz) in [(0.0, 0.0), (1.8, 0.0), (0.0, 1.8), (1.8, 1.8)] {
        stands(p, [x + dx, x + dx + 0.14], [z + dz, z + dz + 0.14], [-0.3, 4.9], BARK);
    }
    stands(p, [x - 0.1, x + 2.04], [z - 0.1, z + 2.04], [3.0, 3.1], WOOD);
    for (u, v) in [([x, x + 1.94], [z, z + 0.08]), ([x, x + 1.94], [z + 1.86, z + 1.94]), ([x + 1.86, x + 1.94], [z + 0.08, z + 1.86])] {
        stands(p, u, v, [3.1, 3.9], shade(WOOD, 0.85));
    }
    stands(p, [x - 0.3, x + 2.24], [z - 0.3, z + 2.24], [4.9, 5.02], shade(GREEN_PAINT, 0.7));
    for k in 0..9 {
        let up = 0.3 + 0.32 * k as f32;
        stands(p, [x - 0.5 + 0.045 * k as f32, x - 0.44 + 0.045 * k as f32], [z + 0.7, z + 1.25], [up, up + 0.05], WOOD);
    }
    // Shovel, rake and saw against the walls of the sheds.
    for (x, z) in [(138.4, 119.36), (139.0, 119.36), (147.2, 119.36), (151.0, 119.36), (157.5, 119.86)] {
        let top = dice.range_f32(1.3, 1.7);
        stands(p, [x, x + 0.045], [z - 0.06, z], [0.0, top], WOOD);
        stands(p, [x - 0.1, x + 0.14], [z - 0.08, z], [0.02, 0.32], shade(STEEL, 0.8));
    }
    for at in [[150.0, 128.5], [211.0, 158.5], [41.0, 157.0]] {
        big_fire(p, dice, at, GROUND);
    }
}

/// Nowhere bare: wherever on a grid of some metres nothing stands, something is put: in the grass bushes, stones, fallen trunks, junk and old fence, on the
/// concrete and gravel what is left on a yard. The roads, the lines, the ways to the crossings and what is to be come to stay clear.
fn fill(p: &mut Plan, dice: &mut Rng, seed: u64) {
    let [[x0, z0], [x1, z1]] = BOUNDS;
    let land = Land::laid(SIZE, seed, &p.meadows, &[]);
    let flat = Land::flat(SIZE);
    // What stands there, on squares of a metre.
    let (w, d) = ((x1 - x0) as usize, (z1 - z0) as usize);
    let mut taken = vec![false; w * d];
    let mut mark = |lo: [f32; 2], hi: [f32; 2]| {
        for z in ((lo[1] - z0).max(0.0) as usize)..((hi[1] - z0).ceil().max(0.0) as usize).min(d) {
            for x in ((lo[0] - x0).max(0.0) as usize)..((hi[0] - x0).ceil().max(0.0) as usize).min(w) {
                taken[z * w + x] = true;
            }
        }
    };
    p.blocks.iter().filter(|b| b.y[1] > GROUND + 0.25 && b.y[0] < GROUND + 1.5).for_each(|b| mark(b.lo, b.hi));
    p.things.iter().flat_map(|t| t.hull(&flat)).filter(|(b, _)| b.y[0] < 3.0).for_each(|(b, _)| mark(b.lo, b.hi));
    p.things.iter().for_each(|t| mark([t.at[0] - 0.5, t.at[1] - 0.5], [t.at[0] + 0.5, t.at[1] + 0.5]));
    p.trees.iter().for_each(|t| mark([t.at[0] - 0.3, t.at[1] - 0.3], [t.at[0] + 0.3, t.at[1] + 0.3]));
    let mut clear: Vec<([f32; 2], f32)> = p.chests.iter().map(|c| ([c.before[0], c.before[2]], 2.0)).chain(p.floors.iter().map(|f| ([f.0[0], f.0[2]], 1.5))).chain(p.starts.iter().map(|s| ([s[0], s[2]], 2.5))).collect();
    clear.extend(p.exits.iter().map(|e| ([e.area.middle()[0], e.area.middle()[2]], 5.0)));
    let houses: Vec<([f32; 2], [f32; 2])> = p.houses.iter().map(|h| (h.lo, h.hi)).chain(SHEDS.iter().map(|s| (s.0, s.1))).collect();
    let mut z = z0 + 3.0;
    while z < z1 - 2.0 {
        let mut x = x0 + 3.0;
        while x < x1 - 2.0 {
            let at = [x + dice.range_f32(-1.6, 1.6), z + dice.range_f32(-1.6, 1.6)];
            x += 6.0;
            let [u, v] = at;
            let lanes = v > ROAD[0] - 0.6 && v < ROAD[1] + 0.6 || [(221.0, 204.0, 320.0), (230.5, 25.0, 335.0), (241.0, 204.0, 301.0)].iter().any(|(l, a, b)| (v - l).abs() < 2.2 && u > a - 1.0 && u < b + 1.0) || u > RIVER[0] - 3.0 && u < RIVER[1] + 3.0 || v < z0 + 1.8 || v > z1 - 1.8 || u < x0 + 1.8 || u > x1 - 1.8;
            if lanes || clear.iter().any(|(c, r)| (c[0] - u).hypot(c[1] - v) < *r + 1.0) || houses.iter().any(|(lo, hi)| u > lo[0] - 3.0 && u < hi[0] + 3.0 && v > lo[1] - 3.0 && v < hi[1] + 3.0) {
                continue;
            }
            let near = |r: f32| {
                let cell = |a: f32, m: usize| (a.max(0.0) as usize).min(m - 1);
                (cell(v - r - z0, d)..=cell(v + r - z0, d)).any(|j| (cell(u - r - x0, w)..=cell(u + r - x0, w)).any(|i| taken[j * w + i]))
            };
            if near(3.0) {
                continue;
            }
            let meadow = p.meadows.iter().rev().find(|m| u >= m.lo[0] && u < m.hi[0] && v >= m.lo[1] && v < m.hi[1]).copied();
            let number = number(dice);
            if meadow.is_some() {
                let y = land.height(u, v);
                match dice.below(9) {
                    // A group of red brown bushes, or young spruces.
                    0 | 1 | 2 => {
                        let kind = if dice.below(3) == 0 { Kind::Spruce } else { Kind::Autumn };
                        for k in 0..2 + dice.below(3) {
                            let (a, b) = (u + dice.range_f32(-1.3, 1.3) + 0.4 * k as f32, v + dice.range_f32(-1.3, 1.3));
                            p.trees.push(Tree { at: [(a * 4.0).round() / 4.0, (b * 4.0).round() / 4.0], kind, high: if kind == Kind::Spruce { dice.range_f32(2.4, 5.0) } else { dice.range_f32(1.1, 2.4) } });
                        }
                    }
                    3 => {
                        for k in 0..1 + dice.below(4) {
                            let at = [u + 0.8 * k as f32 - 1.0, v + dice.range_f32(-0.8, 0.8)];
                            stone(p, dice, at, y, if k == 0 { 1.3 } else { 0.55 });
                        }
                    }
                    4 => {
                        let (turn, long) = (dice.below(2) == 0, dice.range_f32(2.6, 4.2));
                        log(p, dice, at, y, turn, long);
                    }
                    5 => {
                        p.things.push(Out::Tyres { seed: number }.stands(at, None, number % 4));
                        p.things.push(Out::Barrel { c: [110.0, 70.0, 46.0] }.stands([u + 0.9, v + 0.5], None, 0));
                        p.things.push(Out::CableDrum { seed: number }.stands([u - 0.9, v - 0.6], None, number % 4));
                    }
                    // What is left of a fence.
                    6 => {
                        for k in 0..3 {
                            let what = match (number + k) % 3 { 0 => Out::Panel { stance: Stance::Fallen, wire: false, seed: number + k }, 1 => Out::Panel { stance: Stance::Leaning, wire: false, seed: number + k }, _ => Out::IronFence { seed: number + k } };
                            p.things.push(what.stands([u - 2.5 + 2.5 * k as f32, v], None, 0));
                        }
                    }
                    7 => p.things.push(Out::Heap { what: Spoil::Rubble, seed: number }.stands(at, None, number % 4)),
                    _ => p.trees.push(Tree { at: [(u * 4.0).round() / 4.0, (v * 4.0).round() / 4.0], kind: Kind::Dead, high: dice.range_f32(3.0, 7.0) }),
                }
            } else {
                match dice.below(6) {
                    0 | 1 | 2 => {
                        let kind = dice.below(10);
                        let kind = if kind == 7 && (v - 179.5).abs() < 9.0 { 1 } else { kind };
                        clutter(p, dice, at, kind);
                    }
                    3 => put(p, Out::Pallets { n: 2 + number % 6, seed: number }, at, number % 4),
                    4 => put(p, Out::Station(Station::Cartons { seed: number }), at, number % 2),
                    _ => {
                        for _ in 0..3 {
                            let (a, b) = (u + dice.range_f32(-1.2, 1.2), v + dice.range_f32(-1.2, 1.2));
                            stands(p, [a, a + dice.range_f32(0.15, 0.7)], [b, b + dice.range_f32(0.12, 0.4)], [0.0, dice.range_f32(0.05, 0.22)], shade([112.0, 100.0, 88.0], 0.8 + 0.4 * dice.next_f32()));
                        }
                    }
                }
            }
            clear.push((at, 2.0));
        }
        z += 6.0;
    }
}

/// What stands out of doors: the things of the tables, fences, sheds, the barrier, the transformers, pylons, pipes, lamps and wires.
fn yards(p: &mut Plan, dice: &mut Rng) {
    for (what, at, along_z) in THINGS {
        // The seed moves them about a little.
        let shift = dice.range_f32(-0.5, 0.5);
        let at = if along_z { [at[0], at[1] + shift] } else { [at[0] + shift, at[1]] };
        thing(p, dice, what, at, along_z);
    }
    for &(a, b) in FENCES {
        fence(p, dice, a, b);
    }
    for (a, b) in [([141.0, 212.0], [167.0, 212.0]), ([141.0, 190.0], [149.0, 190.0]), ([157.0, 190.0], [167.0, 190.0]), ([141.0, 190.0], [141.0, 203.0]), ([167.0, 190.0], [167.0, 212.0])] {
        chain_link(p, dice, a, b);
    }
    for s in SHEDS {
        shed(p, dice, s);
    }
    station(p, dice);
    // The barrier of the customs, one arm down and one up, and sandbags by it.
    for (z, quarter, up) in [(178.3, 1, true), (181.1, 3, false)] {
        put(p, Out::LiftBarrier { up, seed: number(dice) }, [56.2, z], quarter);
    }
    put(p, Out::Booth { c: [92.0, 104.0, 88.0], seed: number(dice) }, [59.5, 185.6], 2);
    for (x, z, line, quarter) in [(54.0, 174.6, Sandbags::Slot, 1), (58.5, 174.4, Sandbags::Straight, 0), (312.0, 174.6, Sandbags::Curved, 0), (312.0, 184.6, Sandbags::Straight, 0)] {
        put(p, Out::SandbagWall { line, seed: number(dice) }, [x, z], quarter);
    }
    // Blocks in the road that a lorry has to weave through, and hedgehogs at the ends of the bridges.
    for (x, z) in [(64.5, 180.0), (66.5, 182.0), (106.0, 177.5), (140.0, 181.5), (143.0, 178.0), (238.0, 177.6), (241.0, 181.0), (318.0, 177.5), (321.0, 181.6)] {
        put(p, Out::ConcreteBlock { cube: dice.below(3) == 0, seed: number(dice) }, [x, z], 1);
    }
    for (x, z) in [(171.0, 177.4), (171.6, 181.4), (207.0, 181.6)] {
        put(p, Out::Hedgehog { seed: number(dice) }, [x, z], 0);
    }
    // Crash barriers beside the road where it comes to the river and along the yards.
    for [a, b] in [[139.0, 171.0], [207.0, 239.0]] {
        let mut x = a + 2.0;
        while x < b {
            put(p, Out::GuardRail { seed: number(dice) }, [x, 174.7], 0);
            put(p, Out::GuardRail { seed: number(dice) }, [x, 184.3], 2);
            x += 4.0;
        }
    }
    // The transformers, each on its pad, cabinets beside them, and a frame of steel over them that carries wires.
    for x in [146.0, 154.0, 162.0] {
        put(p, Out::Transformer { seed: number(dice) }, [x, 200.0], 1);
        put(p, Out::Cabinet { seed: number(dice) }, [x + 2.2, 196.0], 2);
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
    // Pylons across the strip, out into the woods, and their lines. Beyond the wall the ground of the woods stands higher.
    let line = [30.0, 100.0, 170.0, 252.0, 330.0f32].map(|z| {
        let base = if z < BOUNDS[0][1] || z > BOUNDS[1][1] { GROUND + 1.0 } else { GROUND };
        Out::Pylon { high: 24.0, seed: number(dice) }.stands([134.0, z], Some(base), 1)
    });
    for w in line.windows(2) {
        p.things.extend(wires_between(&w[0], &w[1], 1.8));
    }
    p.things.extend(line);
    // Pipes along the east bank side of the yards: over the way to the planks, the crane, the road and the sidings.
    pipes(p, dice, 243.6, [112.0, 247.0], &[[121.0, 127.0], [143.0, 151.0], [173.0, 187.0], [216.0, 244.0]]);
    // Lamps along the road, and in the yards.
    for (x, north) in LAMPS {
        let z = if north { 184.6 } else { 174.4 };
        p.things.push(Out::Lamp { high: 7.5 }.stands([x, z], Some(GROUND), if north { 3 } else { 1 }));
    }
    for (x, z) in [(40.0, 213.0), (90.0, 189.0), (66.0, 148.0), (96.0, 153.0), (128.0, 165.0), (166.0, 188.0), (206.0, 211.0), (247.0, 189.0), (296.0, 212.0), (249.0, 168.0), (300.0, 128.0), (40.0, 124.0)] {
        p.things.push(Out::Lamp { high: 6.0 }.stands([x, z], Some(GROUND), 0));
    }
    // Poles of wood along the railway with their wires.
    let mut before: Option<super::outdoor_things::Standing> = None;
    let mut x = 38.0;
    while x < 330.0 {
        let over_river = x > RIVER[0] - 6.0 && x < RIVER[1] + 6.0;
        if over_river {
            before = None;
        } else {
            let pole = Out::PowerPole { high: 8.0, concrete: false, seed: number(dice) }.stands([x, 225.9], Some(GROUND), 0);
            if let Some(a) = &before {
                p.things.extend(wires_between(a, &pole, 0.6));
            }
            p.things.push(pole.clone());
            before = Some(pole);
        }
        x += 24.0;
    }
    for at in CLUTTER {
        let kind = dice.below(10);
        // Nothing long by the road.
        let kind = if (at[1] - (ROAD[0] + ROAD[1]) / 2.0).abs() < 6.0 && matches!(kind, 6 | 7) { 1 } else { kind };
        clutter(p, dice, at, kind);
    }
}

/// What makes the yards places of their own: watch towers over the ends and the river, fuel tanks, a water tower, flood lights, and what people left behind.
fn landmarks(p: &mut Plan, dice: &mut Rng) {
    // The towers stand on the rises of the ground.
    for (x, z, q) in [(40.0, 243.0, 0), (166.0, 152.0, 1), (312.0, 150.0, 2), (236.0, 114.0, 0)] {
        p.things.push(Out::GuardTower { seed: number(dice) }.stands([x, z], None, q));
    }
    for (x, z) in [(103.5, 201.2), (111.0, 201.2)] {
        put(p, Out::GasTank { c: [128.0, 124.0, 112.0], seed: number(dice) }, [x, z], 0);
    }
    put(p, Out::WaterTower { seed: number(dice) }, [310.0, 235.5], 0);
    put(p, Out::Silo { seed: number(dice) }, [215.0, 184.9], 0);
    for (x, z, q) in [(40.5, 188.0, 0), (91.0, 213.0, 2), (250.0, 211.5, 0), (171.5, 172.0, 1), (206.0, 235.5, 0)] {
        put(p, Out::FloodLight { lit: dice.below(2) == 0 }, [x, z], q);
    }
    // The yard of the dormitories and the stop before it.
    put(p, Out::BusStop { c: [88.0, 108.0, 120.0], seed: number(dice) }, [99.0, 172.2], 0);
    for (x, z, q) in [(71.0, 147.5, 0), (103.0, 159.2, 2), (116.0, 159.2, 2)] {
        put(p, Out::Bench { c: [96.0, 82.0, 60.0], seed: number(dice) }, [x, z], q);
    }
    for (x, z, what) in [(82.0, 133.5, Bin::Large), (82.0, 136.5, Bin::Wheeled), (125.5, 147.5, Bin::Large), (116.0, 188.0, Bin::Litter), (129.0, 196.0, Bin::Wheeled)] {
        put(p, Out::Bin { what, c: [70.0, 92.0, 72.0], seed: number(dice) }, [x, z], 1);
    }
    put(p, Out::Swing { c: [128.0, 70.0, 50.0], seed: number(dice) }, [90.0, 145.0], 1);
    // Heaps and stacks where goods are handled.
    put(p, Out::Heap { what: Spoil::Rubble, seed: number(dice) }, [215.0, 210.8], 0);
    put(p, Out::Heap { what: Spoil::Gravel, seed: number(dice) }, [245.0, 224.0], 0);
    put(p, Out::Planks { seed: number(dice) }, [148.0, 126.5], 1);
    put(p, Out::ForkLift { c: [184.0, 140.0, 48.0], seed: number(dice) }, [271.0, 215.5], 0);
    put(p, Out::Locomotive { c: [96.0, 110.0, 74.0], seed: number(dice) }, [294.0, 221.0], 0);
    for (x, q) in [(204.6, 2), (318.6, 0)] {
        put(p, Out::BufferStop { c: RED_PAINT }, [x, 221.0], q);
    }
    for (x, q) in [(204.6, 2), (299.6, 0)] {
        put(p, Out::BufferStop { c: RED_PAINT }, [x, 241.0], q);
    }
    // Coils of wire along the foot of the bank fences, where nobody walks between them and the water.
    for x in [RIVER[0] - 0.4, RIVER[1] + 0.4] {
        let mut z = BOUNDS[0][1] + 4.0;
        while z < BOUNDS[1][1] - 4.0 {
            if !CROSSINGS.iter().any(|c| z > c[0] - 4.0 && z < c[1] + 4.0) {
                put(p, Out::RazorCoil { long: 3.0, seed: number(dice) }, [x, z], 1);
            }
            z += 7.0;
        }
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
    for at in [[322.6, 172.0], [326.2, 112.6], [317.0, 249.0]] {
        big_fire(p, dice, at, GROUND);
    }
    put(p, Out::Tent { c: [84.0, 92.0, 66.0], seed: 2 * number(dice) }, [320.0, 169.0], 0);
    put(p, Out::FieldKitchen { seed: number(dice) }, [315.0, 171.0], 0);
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
    for &(lo, hi, _) in HILLS {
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
    for &(lo, hi, rise) in HILLS {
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
    // What is more than boxes is asked for its hull as it will stand.
    let flat = super::land::Land::flat(SIZE);
    let things: Vec<([f32; 2], [f32; 2])> = p.things.iter().flat_map(|t| t.hull(&flat)).map(|(b, _)| (b.lo, b.hi)).collect();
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
        !blocks.iter().chain(&things).any(|b| near(1.2, b)) && !houses.iter().any(|b| near(2.0, b))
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
    track(&mut p, &mut dice, 230.5, [26.0, 334.0]);
    track(&mut p, &mut dice, 221.0, [204.0, 319.0]);
    track(&mut p, &mut dice, 241.0, [204.0, 300.0]);
    road_marks(&mut p, &mut dice);
    skeleton(&mut p, &mut dice);
    warehouse(&mut p, &mut dice);
    warehouse_outside(&mut p, &mut dice);
    boilers(&mut p);
    boiler_outside(&mut p);
    garage_doors(&mut p, &mut dice);
    lamps_of_the_houses(&mut p, &mut dice);
    litter(&mut p, &mut dice);
    yards(&mut p, &mut dice);
    landmarks(&mut p, &mut dice);
    gates(&mut p, &mut dice);
    finds(&mut p, &mut dice);
    flotsam(&mut p, &mut dice);
    workshops(&mut p, &mut dice);
    strongroom(&mut p, &mut dice);
    about_the_sheds(&mut p, &mut dice);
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
    fill(&mut p, &mut dice, seed);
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
    fn nothing_is_cut_off_whatever_the_seed_and_one_lamp_of_three_burns_in_the_dormitories() {
        for seed in 0..12 {
            let b = Battle::new(seed, BattleConfig::raid_on(Map::BorderCorridor, 0.0));
            assert_eq!(b.cut_off(), Vec::<String>::new(), "seed {seed}");
            let plan = &b.raid.as_ref().unwrap().stage.plan;
            let within: Vec<&Hangs> = plan.lamps.iter().filter(|l| plan.rooms.iter().any(|r| r.0 == Use::Lockers && r.1.y < l.at[1] && l.at[1] < r.1.y + STOREY && (0..2).all(|k| l.at[k * 2] > r.1.lo[k] && l.at[k * 2] < r.1.hi[k]))).collect();
            let burn = within.iter().filter(|l| l.burns).count() as f32 / within.len() as f32;
            assert!(within.len() > 30 && burn > 0.25 && burn < 0.42, "seed {seed}: {burn} of {}", within.len());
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
