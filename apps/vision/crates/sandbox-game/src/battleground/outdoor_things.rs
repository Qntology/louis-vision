//! What stands out of doors on the maps of the raids, and in their halls, and is more than boxes: lamp posts, pylons with their wires, pipes on supports, fences with
//! wire on top, cars, lorries, containers, barrels. Each has a hull of boxes among the blocks, which stops feet, looks and rounds, and true solids about it that are
//! only drawn (props.rs). The hull lies a finger within the solids, so that it is never seen where they are near enough to be drawn; far off it stands for them.
//!
//! A thing says where it is and which way its own x and z go over the land: turned or mirrored maps need nothing else.

use super::figure::solid::{Kind, Paint, V};
use super::figure::Dark;
use super::heavy_things::{self, Wagon};
use super::land::Land;
use super::props::{metal, of, plain, Build, Prop};
use super::street_things;
use super::vehicles::{self, Bed, Body, State};
use super::wall_things::{self, Sandbags, Stance};
use super::works_things;
use super::world::{Block, Solid};
use super::yard_things::{self, Bin, Spoil};

type C = [f32; 3];

/// The house of a thing that belongs to none.
pub const NOWHERE: u32 = u32::MAX;

/// What there is. Sizes in metres, in the measure of the thing: x along it, z across, both from its middle, y up from its foot.
#[derive(Clone, Debug)]
pub enum Out {
    /// A street lamp on a bent pole.
    Lamp { high: f32 },
    /// A wire that hangs between two places; each is from the foot of the thing.
    Wire { from: V, to: V, sags: f32 },
    /// A drum for oil.
    Barrel { c: C },
    /// A thing of the station under the ground (station_things.rs).
    Station(super::station_things::Station),
    /// A thing of the old works (foundry_things.rs).
    Metal(super::foundry_things::Metal),
    /// What only Galleria has (galleria_things.rs); it stands in the light of a house.
    Galleria(super::galleria_things::Piece),
    /// Any of these within a house: it stands in its light, and is hidden as its things are.
    Within { what: Box<Out>, house: u32, storey: u32 },
    /// A car, van or pick-up, 4 to 5.2 m long, its nose to +x.
    Car { body: Body, c: C, state: State, seed: u32 },
    /// A lorry of 7.4 m.
    Lorry { bed: Bed, c: C, state: State, seed: u32 },
    /// A town bus of 11.5 m.
    Bus { c: C, state: State, seed: u32 },
    /// A tram car of 14 m on its bogies.
    Tram { c: C, state: State, seed: u32 },
    /// A battle tank that was left: 6.8 m, its gun farther.
    Tank { c: C, state: State, seed: u32 },
    /// An armoured carrier on eight wheels, 7.6 m.
    Carrier { c: C, state: State, seed: u32 },
    /// A goods wagon of 12.7 m over its buffers, on rails 0.2 high.
    Wagon { kind: Wagon, c: C, seed: u32 },
    /// A shunting engine of 13.7 m.
    Locomotive { c: C, seed: u32 },
    /// A length of line along x.
    Rails { long: f32, seed: u32 },
    /// The end of a line; its buffers look to -x.
    BufferStop { c: C },
    ForkLift { c: C, seed: u32 },
    Excavator { c: C, seed: u32 },
    /// A tower crane: its mast so high, its jib so long along +x.
    TowerCrane { high: f32, jib: f32, c: C, seed: u32 },
    /// A sea container, 6.1 m or with `long` 12.2 m, 2.44 by 2.59, its doors at +x. To stack them give the upper one a foot 2.59 higher.
    Container { long: bool, c: C, open: bool, seed: u32 },
    /// An open skip, 3.7 m.
    Skip { c: C, seed: u32 },
    /// So many pallets on one another.
    Pallets { n: u32, seed: u32 },
    /// Pipes laid up in a pyramid: concrete ones 3 m long with an even seed, steel ones of 5 m with an odd one.
    PipeStack { seed: u32 },
    /// Steel beams of 4.8 m on spacers.
    Beams { seed: u32 },
    /// A cable drum 1.1 to 2 m across; every fourth seed lies flat.
    CableDrum { seed: u32 },
    Tyres { seed: u32 },
    /// A heap some 3.5 m across and 1.2 high.
    Heap { what: Spoil, seed: u32 },
    /// A stack of boards 3.8 m long.
    Planks { seed: u32 },
    CementMixer { c: C, seed: u32 },
    /// A scaffold of fields of 2.5 m and tiers of 2 m; the wall it serves is to its -z.
    Scaffold { fields: u32, tiers: u32, seed: u32 },
    Crates { seed: u32 },
    Jerrycans { seed: u32 },
    Bin { what: Bin, c: C, seed: u32 },
    RubbishBags { seed: u32 },
    Trolley { seed: u32 },
    /// Where trolleys are left: 3.4 by 1.4 m.
    TrolleyShelter { seed: u32 },
    /// A shelter of 3.8 m open to +z, with its post beside it.
    BusStop { c: C, seed: u32 },
    /// A park bench of 1.85 m that looks to +z.
    Bench { c: C, seed: u32 },
    NoticePillar { seed: u32 },
    PhoneBox { c: C, seed: u32 },
    /// A kiosk of 2.8 by 2 m, its counter to +z.
    Kiosk { c: C, seed: u32 },
    Swing { c: C, seed: u32 },
    /// Its ladder at -x, the chute down to +x.
    Slide { c: C, seed: u32 },
    ClimbingFrame { c: C, seed: u32 },
    /// Steps 4.2 m across, some 7.5 m high.
    Monument { seed: u32 },
    FlagPole { high: f32, c: C, seed: u32 },
    /// A radar dome on its house, some 8 m high.
    RadarDome { seed: u32 },
    /// A watch tower, its deck 4.6 m up.
    GuardTower { seed: u32 },
    /// With an even seed 5 by 4 m, with an odd one a small tent for two.
    Tent { c: C, seed: u32 },
    /// A net of 6.4 by 4 m on poles, 2.5 high.
    CamoNet { seed: u32 },
    CampFire { burns: bool, seed: u32 },
    FieldKitchen { seed: u32 },
    /// A lattice pylon of 18 to 26 m; the line runs along x, its arms reach to 5.4 m across. Wires: works_things::wires_between.
    Pylon { high: f32, seed: u32 },
    /// A pole of a line along the streets, of concrete or wood.
    PowerPole { high: f32, concrete: bool, seed: u32 },
    /// A thick cable of a high line between two places, as Wire.
    Line { from: V, to: V, sags: f32 },
    /// On its pad of 3.2 by 2.5 m.
    Transformer { seed: u32 },
    /// A switch cabinet of 1.35 m, its doors to +z.
    Cabinet { seed: u32 },
    /// A work light on a tripod, its lamps to +z.
    FloodLight { lit: bool },
    /// A street lamp with two arms along x.
    DoubleLamp { high: f32 },
    ParkLamp { high: f32, seed: u32 },
    /// Two lagged heating pipes along x, their underside `high`, on supports.
    HeatPipes { long: f32, high: f32, seed: u32 },
    /// They go up from `low` over a road: risers `wide` apart, the run between `high` up. Runs of HeatPipes of height `low` join at both ends, 0.9 m beyond.
    PipePortal { wide: f32, low: f32, high: f32, seed: u32 },
    /// A corner of the heating pipes, from -x to +z: a square of 1.6 by 1.9 m.
    PipeBend { high: f32, seed: u32 },
    /// A valve with its wheel in 2 m of pipe along x.
    Valve { seed: u32 },
    /// A pipe on sleepers along x.
    LowPipe { long: f32, seed: u32 },
    /// A lying tank of 6 m.
    GasTank { c: C, seed: u32 },
    /// Some 20 m high, 7 m across.
    WaterTower { seed: u32 },
    /// Some 12 m.
    Silo { seed: u32 },
    Chimney { high: f32, seed: u32 },
    /// A panel of a concrete fence, 2.5 m along x with its post at -x.
    Panel { stance: Stance, wire: bool, seed: u32 },
    /// A coil of razor wire on the ground.
    RazorCoil { long: f32, seed: u32 },
    /// A field of chain link of 2.5 m.
    ChainLink { gap: bool, seed: u32 },
    /// A field of an iron park fence of 2.5 m.
    IronFence { seed: u32 },
    /// 4 m of crash barrier, its face to +z.
    GuardRail { seed: u32 },
    /// A concrete road block: 2 m long, or a cube of 1.2 m.
    ConcreteBlock { cube: bool, seed: u32 },
    Hedgehog { seed: u32 },
    SandbagWall { line: Sandbags, seed: u32 },
    /// Two leaves and their posts, 4 m clear; `open` 0 shut to 1.
    Gate { open: f32, c: C, seed: u32 },
    /// Pier at -x, an arm of 4 m to +x.
    LiftBarrier { up: bool, seed: u32 },
    /// 2 by 2 m, its door to +z.
    Booth { c: C, seed: u32 },
}

#[derive(Clone, Debug)]
pub struct Standing {
    pub what: Out,
    pub at: [f32; 2],
    /// How high its foot is; none: on the land, as high as that is there.
    pub y: Option<f32>,
    /// Which way its own x and z go: one long, along the land.
    pub x: [f32; 2],
    pub z: [f32; 2],
}

/// A box of a hull: from, to, paint.
pub(super) type Hull = (V, V, C);

pub(super) const RUST: C = [126.0, 76.0, 48.0];
pub(super) const MUD: C = [96.0, 82.0, 62.0];
pub(super) const SOOT: C = [34.0, 30.0, 28.0];

pub(super) fn mix(a: C, b: C, t: f32) -> C {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
}

pub(super) fn dim(c: C, k: f32) -> C {
    c.map(|v| v * k)
}

pub(super) fn glass(c: C) -> Paint {
    of(Kind::Glass, c)
}

pub(super) fn rubber(c: C) -> Paint {
    of(Kind::Rubber, c)
}

/// A square bar from one place to another, `wide` across and `deep` the other way.
pub(super) fn beam(b: &mut Build, from: V, to: V, wide: f32, deep: f32, paint: Paint) {
    use super::figure::solid::{cross, len, mul, sub, unit};
    let along = sub(to, from);
    let long = len(along);
    let up = unit(along);
    // Across lies level, but for a bar that stands upright.
    let right = if up[1].abs() > 0.999 { [0.0, 0.0, 1.0] } else { unit(cross(up, [0.0, 1.0, 0.0])) };
    let mid = mul(std::array::from_fn(|k| from[k] + to[k]), 0.5);
    b.leaning(mid, [wide / 2.0, long / 2.0, deep / 2.0], [right, up, cross(right, up)], paint);
}

/// A plate whose profile runs from `p` to `q` (x and y), from z0 to z1 across.
pub(super) fn slant(b: &mut Build, p: [f32; 2], q: [f32; 2], z0: f32, z1: f32, thick: f32, paint: Paint) {
    let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
    let long = dx.hypot(dy).max(1e-4);
    let (c, s) = (dx / long, dy / long);
    b.leaning([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0, (z0 + z1) / 2.0], [long / 2.0, thick / 2.0, (z1 - z0).abs() / 2.0], [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]], paint);
}

/// A thing of out of doors while it is made: what props.rs can say, and blocks with leaning sides, which a car, a roof or a heap cannot do without.
#[derive(Default)]
pub(super) struct Sketch {
    b: Build,
    /// The eight corners of each such block: at its foot, then at its head; back and front along x, then the two sides of z.
    blocks: Vec<([V; 8], Paint)>,
}

impl std::ops::Deref for Sketch {
    type Target = Build;
    fn deref(&self) -> &Build {
        &self.b
    }
}

impl std::ops::DerefMut for Sketch {
    fn deref_mut(&mut self) -> &mut Build {
        &mut self.b
    }
}

impl Sketch {
    /// A box from one corner to the other, in the measure of the thing. Said as one that leans by nothing, so that it turns with the thing by any angle:
    /// an upright box of props.rs turns by quarters only and grows to a slab at any other.
    pub fn cube(&mut self, lo: V, hi: V, paint: Paint) {
        let mid = std::array::from_fn(|k| (lo[k] + hi[k]) / 2.0);
        let half = std::array::from_fn(|k| ((hi[k] - lo[k]) / 2.0).abs().max(0.0015));
        self.b.leaning(mid, half, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], paint);
    }

    /// A block whose ends and sides may lean: at y0 it reaches from `foot[0]` to `foot[1]` along x and from `wide[0]` to `wide[1]` across, at y1 from
    /// `head[0]` to `head[1]` and from `narrow[0]` to `narrow[1]`.
    #[allow(clippy::too_many_arguments)]
    pub fn frustum(&mut self, foot: [f32; 2], head: [f32; 2], y: [f32; 2], wide: [f32; 2], narrow: [f32; 2], paint: Paint) {
        let corner = |k: usize| -> V {
            let (up, front, side) = (k & 4 != 0, k & 1, k >> 1 & 1);
            [if up { head[front] } else { foot[front] }, y[usize::from(up)], if up { narrow[side] } else { wide[side] }]
        };
        self.blocks.push((std::array::from_fn(corner), paint));
    }

    /// The same with upright sides.
    #[allow(clippy::too_many_arguments)]
    pub fn trapezoid(&mut self, foot: [f32; 2], head: [f32; 2], y0: f32, y1: f32, z0: f32, z1: f32, paint: Paint) {
        self.frustum(foot, head, [y0, y1], [z0, z1], [z0, z1], paint);
    }

    /// The prop of it at `foot` with its x and z going `x` and `z`.
    fn stands(self, foot: V, x: V, z: V, reach: f32) -> Option<Prop> {
        use super::figure::solid::{add, cross, dot, mul, sub, unit, Heap};
        if self.b.is_empty() && self.blocks.is_empty() {
            return None;
        }
        let mut p = self.b.stands(foot, x, z, None, NOWHERE, 0, reach);
        let mut heap = Heap::default();
        for (corners, paint) in self.blocks {
            let at = corners.map(|[u, y, w]: V| add(add(mul(x, u), mul(z, w)), [0.0, y, 0.0]));
            let mid = mul(at.iter().fold([0.0; 3], |a, c| add(a, *c)), 0.125);
            let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for c in at {
                lo = std::array::from_fn(|k| lo[k].min(c[k]));
                hi = std::array::from_fn(|k| hi[k].max(c[k]));
            }
            // Foot, head, back, front, and the two sides, each by three of its corners.
            let planes = [[0, 1, 2], [4, 5, 6], [0, 2, 4], [1, 3, 5], [0, 1, 4], [2, 3, 6]].map(|[a, b, c]| {
                let n = unit(cross(sub(at[b], at[a]), sub(at[c], at[a])));
                let n = if dot(n, sub(at[a], mid)) < 0.0 { mul(n, -1.0) } else { n };
                (n, dot(n, at[a]))
            });
            // A face without size says no way.
            let planes: Vec<(V, f32)> = planes.into_iter().filter(|(n, _)| dot(*n, *n) > 0.5).collect();
            heap.hull(planes, lo, hi, paint);
            for (k, i) in [(0usize, 0usize), (1, 2)] {
                p.lo[k] = p.lo[k].min(foot[i] + lo[i]);
                p.hi[k] = p.hi[k].max(foot[i] + hi[i]);
            }
        }
        p.solids.extend(heap.all);
        Some(p)
    }
}

/// A wheel with its tyre on an axle along z: its outer face at `z`, looking to `side`.
#[allow(clippy::too_many_arguments)]
pub(super) fn wheel(b: &mut Build, x: f32, y: f32, z: f32, side: f32, r: f32, wide: f32, rim: C) {
    let black = rubber([28.0, 27.0, 26.0]);
    let at = |out: f32| [x, y, z + side * out];
    if r > 0.4 {
        // The shoulder of a big tyre is rounded off.
        b.drum(at(-wide), at(-0.035), r, black);
        b.drum(at(-0.035), at(0.0), r - 0.03, black);
    } else {
        b.drum(at(-wide), at(0.0), r - 0.008, black);
    }
    b.drum(at(-0.02), at(0.008), r * 0.62, metal(rim));
    b.drum(at(0.008), at(0.012), r * 0.46, metal(dim(rim, 0.6)));
    b.drum(at(0.012), at(0.045), r * 0.2, metal(rim));
    // Small wheels are told by three holes, big ones by five.
    let holes: u8 = if r > 0.4 { 5 } else { 3 };
    for k in 0..holes {
        let a = f32::from(k) * std::f32::consts::TAU / f32::from(holes) + x;
        let (dx, dy) = (a.cos() * r * 0.34, a.sin() * r * 0.34);
        b.drum([x + dx, y + dy, z + side * 0.01], [x + dx, y + dy, z + side * 0.017], r * 0.075, metal([30.0, 30.0, 30.0]));
    }
}

/// A cone or a funnel of `n` round slices, from radius `r0` at y0 to `r1` at y1: a limb has round ends and swells to a ball.
pub(super) fn cone(b: &mut Build, y0: f32, y1: f32, r0: f32, r1: f32, n: u32, paint: Paint) {
    for k in 0..n {
        let (a, e) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
        b.drum([0.0, y0 + (y1 - y0) * a, 0.0], [0.0, y0 + (y1 - y0) * e, 0.0], r0 + (r1 - r0) * (a + e) / 2.0, paint);
    }
}

/// A mast of four legs that draws in: `low(k)` and `top(k)` are its corners in turn, in `fields` with a ring and crossed braces each.
#[allow(clippy::too_many_arguments)]
pub(super) fn lattice(b: &mut Build, low: &dyn Fn(usize) -> V, top: &dyn Fn(usize) -> V, fields: u32, leg: f32, brace: f32, paint: Paint) {
    let at = |k: usize, t: f32| -> V { std::array::from_fn(|i| low(k % 4)[i] + (top(k % 4)[i] - low(k % 4)[i]) * t) };
    (0..4).for_each(|k| b.tube(at(k, 0.0), at(k, 1.0), leg, paint));
    for n in 0..fields {
        let (a, e) = (n as f32 / fields as f32, (n + 1) as f32 / fields as f32);
        for k in 0..4 {
            b.tube(at(k, e), at(k + 1, e), brace, paint);
            // One brace on each face, turned about from field to field, crosses in the eye with that of the face behind.
            let (p, q) = if (n as usize + k) % 2 == 0 { (at(k, a), at(k + 1, e)) } else { (at(k + 1, a), at(k, e)) };
            b.tube(p, q, brace, paint);
        }
    }
}

impl Out {
    /// So that it stands at a place, turned by quarters: 0 with its x along x.
    pub fn stands(self, at: [f32; 2], y: Option<f32>, quarter: u32) -> Standing {
        let (x, z) = [([1.0, 0.0], [0.0, 1.0]), ([0.0, 1.0], [-1.0, 0.0]), ([-1.0, 0.0], [0.0, -1.0]), ([0.0, -1.0], [1.0, 0.0])][quarter as usize % 4];
        Standing { what: self, at, y, x, z }
    }

    /// Turned by an angle: only for what has no hull, or one that is as wide as long.
    pub fn leans(self, at: [f32; 2], y: Option<f32>, angle: f32) -> Standing {
        let (s, c) = angle.sin_cos();
        Standing { what: self, at, y, x: [c, s], z: [-s, c] }
    }

    /// What a round finds in it (through_walls.rs).
    pub(super) fn matter(&self) -> super::through_walls::Matter {
        use super::through_walls::{Matter, CONCRETE, STEEL};
        match self {
            // Two doors and a seat, or two skins of a box.
            Out::Car { .. } | Out::Lorry { .. } | Out::Bus { .. } | Out::Tram { .. } | Out::Wagon { .. } | Out::Container { .. } | Out::Skip { .. } | Out::CementMixer { .. } | Out::ForkLift { .. } => Matter::Hollow(0.3),
            Out::Tank { .. } | Out::Carrier { .. } | Out::Locomotive { .. } => Matter::Stops,
            Out::Excavator { .. } | Out::Transformer { .. } | Out::PipeStack { .. } | Out::Beams { .. } | Out::BufferStop { .. } => STEEL,
            Out::Panel { .. } | Out::ConcreteBlock { .. } | Out::Chimney { .. } | Out::WaterTower { .. } | Out::Monument { .. } | Out::NoticePillar { .. } | Out::RadarDome { .. } => CONCRETE,
            Out::SandbagWall { .. } | Out::Heap { .. } => Matter::Full(8.0),
            Out::Pallets { .. } | Out::Crates { .. } | Out::Planks { .. } => Matter::Full(1.3),
            Out::CableDrum { .. } | Out::Tyres { .. } => Matter::Full(1.8),
            Out::ChainLink { .. } | Out::IronFence { .. } | Out::RazorCoil { .. } | Out::Scaffold { .. } | Out::Gate { .. } | Out::CamoNet { .. } | Out::Tent { .. } | Out::Trolley { .. } => Matter::Hollow(0.03),
            Out::Within { what, .. } => what.matter(),
            _ => Matter::Hollow(0.25),
        }
    }

    /// From how far it is drawn as it is.
    fn reach(&self) -> f32 {
        match self {
            Out::Lamp { .. } => 90.0,
            Out::Wire { .. } => 110.0,
            Out::Barrel { .. } => 45.0,
            Out::Station(s) => s.reach(),
            Out::Metal(m) => m.reach(),
            Out::Galleria(piece) => piece.fit.reach(),
            Out::Within { what, .. } => what.reach().min(45.0),
            Out::Car { .. } => 140.0,
            Out::ForkLift { .. } => 100.0,
            Out::Lorry { .. } | Out::Bus { .. } | Out::Tram { .. } | Out::Tank { .. } | Out::Carrier { .. } | Out::Excavator { .. } => 200.0,
            Out::Wagon { .. } | Out::Locomotive { .. } => 250.0,
            Out::Rails { .. } => 80.0,
            Out::BufferStop { .. } => 80.0,
            Out::TowerCrane { .. } => 500.0,
            Out::Container { .. } | Out::Scaffold { .. } => 200.0,
            Out::Monument { .. } | Out::RadarDome { .. } | Out::GuardTower { .. } => 250.0,
            Out::Skip { .. } | Out::Kiosk { .. } | Out::BusStop { .. } | Out::Tent { .. } | Out::CamoNet { .. } => 130.0,
            Out::Heap { .. } | Out::PipeStack { .. } | Out::Beams { .. } | Out::Planks { .. } | Out::FlagPole { .. } | Out::NoticePillar { .. } | Out::PhoneBox { .. } => 110.0,
            Out::Swing { .. } | Out::Slide { .. } | Out::ClimbingFrame { .. } | Out::TrolleyShelter { .. } | Out::CementMixer { .. } | Out::CableDrum { .. } | Out::FieldKitchen { .. } => 90.0,
            Out::Pallets { .. } | Out::Crates { .. } | Out::Bin { .. } | Out::Bench { .. } => 80.0,
            Out::Tyres { .. } | Out::RubbishBags { .. } | Out::Trolley { .. } | Out::CampFire { .. } => 60.0,
            Out::Jerrycans { .. } => 45.0,
            Out::Pylon { .. } | Out::Chimney { .. } | Out::WaterTower { .. } => 500.0,
            Out::Silo { .. } => 300.0,
            Out::Line { .. } => 220.0,
            Out::PowerPole { .. } | Out::DoubleLamp { .. } | Out::Transformer { .. } | Out::GasTank { .. } | Out::HeatPipes { .. } | Out::PipePortal { .. } | Out::PipeBend { .. } => 180.0,
            Out::Panel { .. } | Out::Booth { .. } | Out::Gate { .. } => 150.0,
            Out::ParkLamp { .. } | Out::ConcreteBlock { .. } | Out::SandbagWall { .. } | Out::LiftBarrier { .. } | Out::GuardRail { .. } | Out::IronFence { .. } | Out::LowPipe { .. } => 100.0,
            Out::Cabinet { .. } | Out::FloodLight { .. } | Out::Hedgehog { .. } | Out::Valve { .. } | Out::ChainLink { .. } | Out::RazorCoil { .. } => 80.0,
        }
    }

    fn hull(&self) -> Vec<Hull> {
        match self {
            Out::Lamp { high } => vec![([-0.07, 0.0, -0.07], [0.07, high * 0.9, 0.07], [92.0, 92.0, 90.0])],
            Out::Wire { .. } => Vec::new(),
            Out::Barrel { c } => vec![([-0.2, 0.0, -0.2], [0.2, 0.86, 0.2], c.map(|v| v * 0.8))],
            Out::Station(s) => s.hull(),
            Out::Metal(m) => m.hull(),
            Out::Galleria(piece) => piece.fit.hull(),
            Out::Within { what, .. } => what.hull(),
            Out::Car { body, c, state, seed } => vehicles::car_hull(*body, *c, *state, *seed),
            Out::Lorry { bed, c, state, seed } => vehicles::lorry_hull(*bed, *c, *state, *seed),
            Out::Bus { c, state, seed } => vehicles::bus_hull(*c, *state, *seed),
            Out::Tram { c, state, .. } => vehicles::tram_hull(*c, *state),
            Out::Tank { c, .. } => heavy_things::tank_hull(*c),
            Out::Carrier { c, .. } => heavy_things::carrier_hull(*c),
            Out::Wagon { kind, c, .. } => heavy_things::wagon_hull(*kind, *c),
            Out::Locomotive { c, .. } => heavy_things::locomotive_hull(*c),
            Out::Rails { .. } => Vec::new(),
            Out::BufferStop { c } => vec![([-0.1, 1.0, -1.35], [0.08, 1.3, 1.35], *c)],
            Out::ForkLift { c, .. } => heavy_things::fork_lift_hull(*c),
            Out::Excavator { c, .. } => heavy_things::excavator_hull(*c),
            Out::TowerCrane { high, c, .. } => heavy_things::tower_crane_hull(*high, *c),
            Out::Container { long, c, open, seed } => yard_things::container_hull(*long, *c, *open, *seed),
            Out::Skip { c, .. } => yard_things::skip_hull(*c),
            Out::Pallets { n, .. } => yard_things::pallets_hull(*n),
            Out::PipeStack { seed } => yard_things::pipe_stack_hull(*seed),
            Out::Beams { .. } => yard_things::beams_hull(),
            Out::CableDrum { seed } => yard_things::cable_drum_hull(*seed),
            Out::Tyres { seed } => yard_things::tyres_hull(*seed),
            Out::Heap { what, .. } => yard_things::spoil_hull(*what),
            Out::Planks { .. } => yard_things::planks_hull(),
            Out::CementMixer { c, .. } => yard_things::cement_mixer_hull(*c),
            Out::Scaffold { fields, tiers, .. } => yard_things::scaffold_hull(*fields, *tiers),
            Out::Crates { seed } => yard_things::crates_hull(*seed),
            Out::Bin { what, c, .. } => yard_things::bin_hull(*what, *c),
            Out::TrolleyShelter { .. } => yard_things::trolley_shelter_hull(),
            Out::BusStop { c, .. } => street_things::bus_stop_hull(*c),
            Out::Bench { c, .. } => street_things::bench_hull(*c),
            Out::NoticePillar { .. } => street_things::notice_pillar_hull(),
            Out::PhoneBox { c, .. } => street_things::phone_box_hull(*c),
            Out::Kiosk { c, .. } => street_things::kiosk_hull(*c),
            Out::Swing { c, .. } => street_things::swing_hull(*c),
            Out::Slide { c, .. } => street_things::slide_hull(*c),
            Out::ClimbingFrame { c, seed } => street_things::climbing_frame_hull(*c, *seed),
            Out::Monument { seed } => street_things::monument_hull(*seed),
            Out::FlagPole { high, .. } => vec![([-0.022, 0.18, -0.022], [0.022, high * 0.6, 0.022], [140.0, 142.0, 140.0])],
            Out::RadarDome { seed } => street_things::radar_dome_hull(*seed),
            Out::GuardTower { seed } => street_things::guard_tower_hull(*seed),
            Out::Tent { c, seed } => street_things::tent_hull(*c, *seed),
            Out::CamoNet { .. } => street_things::camo_net_hull(),
            Out::FieldKitchen { .. } => street_things::field_kitchen_hull(),
            Out::Jerrycans { .. } | Out::RubbishBags { .. } | Out::Trolley { .. } | Out::CampFire { .. } => Vec::new(),
            Out::Pylon { high, .. } => works_things::pylon_hull(*high),
            Out::PowerPole { high, .. } => works_things::power_pole_hull(*high),
            Out::Line { .. } => Vec::new(),
            Out::Transformer { .. } => works_things::transformer_hull(),
            Out::Cabinet { .. } => works_things::switch_cabinet_hull(),
            Out::FloodLight { .. } => vec![([-0.018, 0.0, -0.018], [0.018, 1.6, 0.018], [70.0, 72.0, 72.0])],
            Out::DoubleLamp { high } => vec![([-0.075, 0.0, -0.075], [0.075, high * 0.9, 0.075], [92.0, 92.0, 90.0])],
            Out::ParkLamp { high, .. } => vec![([-0.035, 0.0, -0.035], [0.035, high - 0.4, 0.035], [60.0, 62.0, 60.0])],
            Out::HeatPipes { long, high, seed } => works_things::heat_pipes_hull(*long, *high, *seed),
            Out::PipePortal { wide, low, high, .. } => works_things::pipe_portal_hull(*wide, *low, *high),
            Out::PipeBend { high, .. } => works_things::pipe_bend_hull(*high),
            Out::Valve { .. } => works_things::valve_hull(),
            Out::LowPipe { long, .. } => works_things::low_pipe_hull(*long),
            Out::GasTank { c, .. } => works_things::gas_tank_hull(*c),
            Out::WaterTower { .. } => works_things::water_tower_hull(),
            Out::Silo { .. } => works_things::silo_hull(),
            Out::Chimney { high, .. } => works_things::chimney_hull(*high),
            Out::Panel { stance, .. } => wall_things::panel_hull(*stance),
            Out::RazorCoil { long, .. } => wall_things::razor_coil_hull(*long),
            Out::ChainLink { gap, .. } => wall_things::chain_link_hull(*gap),
            Out::IronFence { .. } => wall_things::iron_fence_hull(),
            Out::GuardRail { .. } => wall_things::guard_rail_hull(),
            Out::ConcreteBlock { cube, .. } => wall_things::block_hull(*cube),
            Out::Hedgehog { .. } => wall_things::hedgehog_hull(),
            Out::SandbagWall { line, .. } => wall_things::sandbags_hull(*line),
            Out::Gate { open, .. } => wall_things::gate_hull(*open),
            Out::LiftBarrier { up, .. } => wall_things::lift_barrier_hull(*up),
            Out::Booth { c, .. } => wall_things::booth_hull(*c),
        }
    }

    fn sketch(&self, b: &mut Sketch) {
        match self {
            Out::Lamp { high } => {
                let grey = metal([128.0, 128.0, 124.0]);
                b.limb([0.0, 0.0, 0.0], [0.0, high * 0.9, 0.0], 0.095, 0.055, grey);
                b.cube([-0.14, 0.0, -0.14], [0.14, 0.5, 0.14], grey);
                // The arm bends over the road.
                let bow: Vec<V> = (0..=5).map(|k| { let t = k as f32 / 5.0; [1.5 * t, high * 0.9 + high * 0.1 * (t * std::f32::consts::FRAC_PI_2).sin(), 0.0] }).collect();
                bow.windows(2).for_each(|w| b.tube(w[0], w[1], 0.04, grey));
                b.cube([1.35, high - 0.07, -0.13], [2.05, high + 0.06, 0.13], metal([150.0, 150.0, 146.0]));
                b.cube([1.5, high - 0.1, -0.1], [1.98, high - 0.06, 0.1], of(Kind::Glass, [214.0, 208.0, 190.0]));
            }
            Out::Wire { from, to, sags } => {
                let at = |t: f32| -> V { std::array::from_fn(|k| from[k] + (to[k] - from[k]) * t - if k == 1 { 4.0 * sags * t * (1.0 - t) } else { 0.0 }) };
                (0..14).for_each(|k| b.tube(at(k as f32 / 14.0), at((k + 1) as f32 / 14.0), 0.022, plain([34.0, 33.0, 32.0])));
            }
            Out::Station(s) => s.sketch(&mut b.b),
            Out::Metal(m) => m.sketch(&mut b.b),
            Out::Barrel { c } => {
                b.drum([0.0, 0.0, 0.0], [0.0, 0.88, 0.0], 0.292, metal(*c));
                for y in [0.02, 0.3, 0.59, 0.86] {
                    b.drum([0.0, y - 0.014, 0.0], [0.0, y + 0.014, 0.0], 0.303, metal(c.map(|v| v * 0.86)));
                }
                b.drum([0.14, 0.88, 0.0], [0.14, 0.9, 0.0], 0.035, metal([150.0, 146.0, 138.0]));
            }
            Out::Galleria(piece) => piece.fit.sketch(b),
            Out::Within { what, .. } => what.sketch(b),
            Out::Car { body, c, state, seed } => vehicles::car(b, *body, *c, *state, *seed),
            Out::Lorry { bed, c, state, seed } => vehicles::lorry(b, *bed, *c, *state, *seed),
            Out::Bus { c, state, seed } => vehicles::bus(b, *c, *state, *seed),
            Out::Tram { c, state, seed } => vehicles::tram(b, *c, *state, *seed),
            Out::Tank { c, state, seed } => heavy_things::tank(b, *c, *state, *seed),
            Out::Carrier { c, state, seed } => heavy_things::carrier(b, *c, *state, *seed),
            Out::Wagon { kind, c, seed } => heavy_things::wagon(b, *kind, *c, *seed),
            Out::Locomotive { c, seed } => heavy_things::locomotive(b, *c, *seed),
            Out::Rails { long, seed } => heavy_things::rails(b, *long, *seed),
            Out::BufferStop { c } => heavy_things::buffer_stop(b, *c),
            Out::ForkLift { c, seed } => heavy_things::fork_lift(b, *c, *seed),
            Out::Excavator { c, seed } => heavy_things::excavator(b, *c, *seed),
            Out::TowerCrane { high, jib, c, seed } => heavy_things::tower_crane(b, *high, *jib, *c, *seed),
            Out::Container { long, c, open, seed } => yard_things::container(b, *long, *c, *open, *seed),
            Out::Skip { c, seed } => yard_things::skip(b, *c, *seed),
            Out::Pallets { n, seed } => yard_things::pallets(b, *n, *seed),
            Out::PipeStack { seed } => yard_things::pipe_stack(b, *seed),
            Out::Beams { seed } => yard_things::beams(b, *seed),
            Out::CableDrum { seed } => yard_things::cable_drum(b, *seed),
            Out::Tyres { seed } => yard_things::tyres(b, *seed),
            Out::Heap { what, seed } => yard_things::spoil(b, *what, *seed),
            Out::Planks { seed } => yard_things::planks(b, *seed),
            Out::CementMixer { c, seed } => yard_things::cement_mixer(b, *c, *seed),
            Out::Scaffold { fields, tiers, seed } => yard_things::scaffold(b, *fields, *tiers, *seed),
            Out::Crates { seed } => yard_things::crates(b, *seed),
            Out::Jerrycans { seed } => yard_things::jerrycans(b, *seed),
            Out::Bin { what, c, seed } => yard_things::bin(b, *what, *c, *seed),
            Out::RubbishBags { seed } => yard_things::rubbish_bags(b, *seed),
            Out::Trolley { seed } => yard_things::trolley(b, *seed),
            Out::TrolleyShelter { seed } => yard_things::trolley_shelter(b, *seed),
            Out::BusStop { c, seed } => street_things::bus_stop(b, *c, *seed),
            Out::Bench { c, seed } => street_things::bench(b, *c, *seed),
            Out::NoticePillar { seed } => street_things::notice_pillar(b, *seed),
            Out::PhoneBox { c, seed } => street_things::phone_box(b, *c, *seed),
            Out::Kiosk { c, seed } => street_things::kiosk(b, *c, *seed),
            Out::Swing { c, seed } => street_things::swing(b, *c, *seed),
            Out::Slide { c, seed } => street_things::slide(b, *c, *seed),
            Out::ClimbingFrame { c, seed } => street_things::climbing_frame(b, *c, *seed),
            Out::Monument { seed } => street_things::monument(b, *seed),
            Out::FlagPole { high, c, seed } => street_things::flag_pole(b, *high, *c, *seed),
            Out::RadarDome { seed } => street_things::radar_dome(b, *seed),
            Out::GuardTower { seed } => street_things::guard_tower(b, *seed),
            Out::Tent { c, seed } => street_things::tent(b, *c, *seed),
            Out::CamoNet { seed } => street_things::camo_net(b, *seed),
            Out::CampFire { burns, seed } => street_things::camp_fire(b, *burns, *seed),
            Out::FieldKitchen { seed } => street_things::field_kitchen(b, *seed),
            Out::Pylon { high, seed } => works_things::pylon(b, *high, *seed),
            Out::PowerPole { high, concrete, seed } => works_things::power_pole(b, *high, *concrete, *seed),
            Out::Line { from, to, sags } => works_things::line(b, *from, *to, *sags),
            Out::Transformer { seed } => works_things::transformer(b, *seed),
            Out::Cabinet { seed } => works_things::switch_cabinet(b, *seed),
            Out::FloodLight { lit } => works_things::flood_light(b, *lit),
            Out::DoubleLamp { high } => works_things::double_lamp(b, *high),
            Out::ParkLamp { high, seed } => works_things::park_lamp(b, *high, *seed),
            Out::HeatPipes { long, high, seed } => works_things::heat_pipes(b, *long, *high, *seed),
            Out::PipePortal { wide, low, high, seed } => works_things::pipe_portal(b, *wide, *low, *high, *seed),
            Out::PipeBend { high, seed } => works_things::pipe_bend(b, *high, *seed),
            Out::Valve { seed } => works_things::valve(b, *seed),
            Out::LowPipe { long, seed } => works_things::low_pipe(b, *long, *seed),
            Out::GasTank { c, seed } => works_things::gas_tank(b, *c, *seed),
            Out::WaterTower { seed } => works_things::water_tower(b, *seed),
            Out::Silo { seed } => works_things::silo(b, *seed),
            Out::Chimney { high, seed } => works_things::chimney(b, *high, *seed),
            Out::Panel { stance, wire, seed } => wall_things::panel(b, *stance, *wire, *seed),
            Out::RazorCoil { long, seed } => wall_things::razor_coil(b, *long, *seed),
            Out::ChainLink { gap, seed } => wall_things::chain_link(b, *gap, *seed),
            Out::IronFence { seed } => wall_things::iron_fence(b, *seed),
            Out::GuardRail { seed } => wall_things::guard_rail(b, *seed),
            Out::ConcreteBlock { cube, seed } => wall_things::block(b, *cube, *seed),
            Out::Hedgehog { seed } => wall_things::hedgehog(b, *seed),
            Out::SandbagWall { line, seed } => wall_things::sandbags(b, *line, *seed),
            Out::Gate { open, c, seed } => wall_things::gate(b, *open, *c, *seed),
            Out::LiftBarrier { up, seed } => wall_things::lift_barrier(b, *up, *seed),
            Out::Booth { c, seed } => wall_things::booth(b, *c, *seed),
        }
    }
}

impl Standing {
    fn foot(&self, land: &Land) -> V {
        [self.at[0], self.y.unwrap_or_else(|| land.height(self.at[0], self.at[1]) - 0.02), self.at[1]]
    }

    /// Its boxes where it stands, with their paint.
    pub(super) fn hull(&self, land: &Land) -> Vec<(Block, C)> {
        let foot = self.foot(land);
        let over = |p: V| [0, 1].map(|k| self.at[k] + self.x[k] * p[0] + self.z[k] * p[2]);
        self.what.hull().into_iter().map(|(a, b, c)| {
            let (mut p, mut q) = (over(a), over(b));
            // At any other angle than a quarter a box cannot follow: a square about its middle that lies within it.
            if self.x[0].abs().min(self.x[1].abs()) > 1e-4 {
                let mid = over([(a[0] + b[0]) / 2.0, 0.0, (a[2] + b[2]) / 2.0]);
                let half = (b[0] - a[0]).abs().min((b[2] - a[2]).abs()) * 0.35;
                (p, q) = (mid.map(|v| v - half), mid.map(|v| v + half));
            }
            (Block { lo: [p[0].min(q[0]), p[1].min(q[1])], hi: [p[0].max(q[0]), p[1].max(q[1])], y: [foot[1] + a[1], foot[1] + b[1]], solid: Solid::Wall }, c)
        }).collect()
    }

    /// The barbed wire on it, if it has any.
    pub(super) fn wire(&self, land: &Land) -> Option<super::barbed::Stretch> {
        let (a, b): (V, V) = match &self.what {
            Out::RazorCoil { long, .. } => ([-long / 2.0, 0.0, -0.4], [long / 2.0, 0.85, 0.4]),
            Out::Panel { stance: wall_things::Stance::Upright, wire: true, .. } => ([-1.25, 2.5, -0.25], [1.25, 3.0, 0.25]),
            _ => return None,
        };
        let foot = self.foot(land);
        let corners = [[a[0], a[2]], [a[0], b[2]], [b[0], a[2]], [b[0], b[2]]].map(|[u, w]| [0, 1].map(|k| self.at[k] + self.x[k] * u + self.z[k] * w));
        let low = [0, 1].map(|k| corners.iter().map(|c| c[k]).fold(f32::INFINITY, f32::min));
        let high = [0, 1].map(|k| corners.iter().map(|c| c[k]).fold(f32::NEG_INFINITY, f32::max));
        Some(super::barbed::Stretch { lo: low, hi: high, y: [foot[1] + a[1], foot[1] + b[1]] })
    }

    pub(super) fn drawn(&self, land: &Land) -> Option<Prop> {
        // A railing is laid as those of the stairs of houses are (railings.rs).
        let railing = match self.what {
            Out::Station(super::station_things::Station::Rail { long, rise }) => Some((long, rise)),
            Out::Metal(super::foundry_things::Metal::Rail { long }) => Some((long, 0.0)),
            _ => None,
        };
        if let Some((long, rise)) = railing {
            let from = self.foot(land);
            let to = [from[0] + self.x[0] * long, from[1] + rise, from[2] + self.x[1] * long];
            // A flight's line goes through the front edges of its steps.
            let run = if rise == 0.0 {
                super::railings::Run::level(from, to)
            } else {
                let high = super::rooms::STOREY / super::rooms::STEPS as f32;
                super::railings::Run { from: [from[0], from[1] + high, from[2]], to, wall: None, steps: Some((super::rooms::TREAD, high)), beyond: [0.25; 2] }
            };
            return super::railings::along(&[run], NOWHERE, 0, false, [104.0, 110.0, 114.0]).pop().map(|p| Prop { reach: self.what.reach(), ..p });
        }
        let mut b = Sketch::default();
        self.what.sketch(&mut b);
        let level = |w: [f32; 2]| [w[0], 0.0, w[1]];
        let mut prop = b.stands(self.foot(land), level(self.x), level(self.z), self.what.reach())?;
        // A thing of a house stands in its light and is hidden as its things are.
        match &self.what {
            Out::Galleria(piece) => (prop.house, prop.storey, prop.climbs) = (piece.house, piece.storey, piece.climbs),
            Out::Within { house, storey, .. } => (prop.house, prop.storey) = (*house, *storey),
            _ => {}
        }
        // Painted steel is smooth: the grain of bare metal made it look like stone.
        for s in &mut prop.solids {
            if s.paint.kind == Kind::Metal {
                s.paint.kind = Kind::Enamel;
            }
        }
        prop.dark = self.contact(land, &prop);
        Some(prop)
    }

    /// The patches under it: of a vehicle, a container or a shed one under the whole of its hull, of what stands on legs or feet one under each, of what
    /// is small and has no hull one under its outline. What hangs or lies flat has none.
    fn contact(&self, land: &Land, prop: &Prop) -> Vec<Dark> {
        let mut what = &self.what;
        while let Out::Within { what: inner, .. } = what {
            what = inner;
        }
        if matches!(what, Out::Wire { .. } | Out::Line { .. } | Out::Rails { .. } | Out::Galleria(_) | Out::Station(_)) {
            return Vec::new();
        }
        let foot = self.foot(land);
        let whole = matches!(what, Out::Car { .. } | Out::Lorry { .. } | Out::Bus { .. } | Out::Tram { .. } | Out::Tank { .. } | Out::Carrier { .. } | Out::Wagon { .. } | Out::Locomotive { .. } | Out::ForkLift { .. } | Out::Excavator { .. }
            | Out::Container { .. } | Out::Skip { .. } | Out::Booth { .. } | Out::Kiosk { .. } | Out::Tent { .. } | Out::Transformer { .. } | Out::GasTank { .. } | Out::Heap { .. } | Out::Pallets { .. } | Out::Crates { .. } | Out::Bin { .. }
            | Out::Bench { .. } | Out::CementMixer { .. } | Out::FieldKitchen { .. } | Out::PipeStack { .. } | Out::Beams { .. } | Out::CableDrum { .. } | Out::Tyres { .. } | Out::ConcreteBlock { .. } | Out::SandbagWall { .. });
        let hull = self.hull(land);
        let union = |all: &mut dyn Iterator<Item = ([f32; 2], [f32; 2])>| all.reduce(|a, b| ([a.0[0].min(b.0[0]), a.0[1].min(b.0[1])], [a.1[0].max(b.1[0]), a.1[1].max(b.1[1])]));
        let under: Vec<([f32; 2], [f32; 2])> = if hull.is_empty() {
            let size = (prop.hi[0] - prop.lo[0]).max(prop.hi[1] - prop.lo[1]);
            (size < 2.6).then_some((prop.lo, prop.hi)).into_iter().collect()
        } else if whole {
            union(&mut hull.iter().map(|(b, _)| (b.lo, b.hi))).into_iter().collect()
        } else {
            hull.iter().filter(|(b, _)| b.y[0] - foot[1] < 0.6).take(8).map(|(b, _)| (b.lo, b.hi)).collect()
        };
        under.into_iter().flat_map(|(lo, hi)| {
            let mid = [(lo[0] + hi[0]) / 2.0 - foot[0], (lo[1] + hi[1]) / 2.0 - foot[2]];
            let k = usize::from(hi[1] - lo[1] > hi[0] - lo[0]);
            let (long, short) = ((hi[k] - lo[k]) / 2.0, (hi[1 - k] - lo[1 - k]) / 2.0);
            let reach = (long - 0.6 * short).max(0.0);
            let (mut from, mut to) = (mid, mid);
            from[k] -= reach;
            to[k] += reach;
            let wide = short + 0.28;
            let hand = crate::battleground::figure::dark(from, to, wide, wide.min(0.5), if short < 0.1 { 0.45 } else { 0.6 });
            // Where light comes least of all.
            let core = (short >= 0.1).then(|| crate::battleground::figure::dark(from, to, short * 0.9, short.min(0.35), 0.45));
            std::iter::once(hand).chain(core)
        }).collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Every thing there is, in every shape and state, each with a few numbers.
    pub(crate) fn one_of_each() -> Vec<Out> {
        let mut all = vec![Out::Lamp { high: 7.0 }, Out::Wire { from: [0.0, 6.0, 0.0], to: [30.0, 6.0, 4.0], sags: 0.8 }, Out::Barrel { c: [60.0, 84.0, 110.0] }];
        let c = [110.0, 70.0, 50.0];
        for seed in 0..6 {
            for state in [State::Whole, State::Wrecked, State::Burnt] {
                for body in [Body::Hatchback, Body::Saloon, Body::Estate, Body::Pickup, Body::Van, Body::Minibus] {
                    all.push(Out::Car { body, c, state, seed });
                }
                for bed in [Bed::Flat, Bed::Box, Bed::Tank] {
                    all.push(Out::Lorry { bed, c, state, seed });
                }
                all.extend([Out::Bus { c, state, seed }, Out::Tram { c, state, seed }, Out::Tank { c, state, seed }, Out::Carrier { c, state, seed }]);
            }
            for kind in [Wagon::Open, Wagon::Closed, Wagon::Tank] {
                all.push(Out::Wagon { kind, c, seed });
            }
            all.extend([Out::Locomotive { c, seed }, Out::Rails { long: 12.0, seed }, Out::ForkLift { c, seed }, Out::Excavator { c, seed }]);
            all.push(Out::TowerCrane { high: 22.0 + seed as f32 * 3.0, jib: 24.0, c, seed });
        }
        all.push(Out::BufferStop { c });
        for seed in 0..8 {
            for long in [false, true] {
                all.extend([Out::Container { long, c, open: false, seed }, Out::Container { long, c, open: true, seed }]);
            }
            for what in [Spoil::Sand, Spoil::Gravel, Spoil::Rubble] {
                all.push(Out::Heap { what, seed });
            }
            for what in [Bin::Wheeled, Bin::Large, Bin::Litter] {
                all.push(Out::Bin { what, c, seed });
            }
            all.extend([Out::Skip { c, seed }, Out::Pallets { n: 1 + seed * 2, seed }, Out::PipeStack { seed }, Out::Beams { seed }, Out::CableDrum { seed }, Out::Tyres { seed }, Out::Planks { seed }, Out::CementMixer { c, seed }]);
            all.extend([Out::Scaffold { fields: 1 + seed % 4, tiers: 1 + seed % 3, seed }, Out::Crates { seed }, Out::Jerrycans { seed }, Out::RubbishBags { seed }, Out::Trolley { seed }, Out::TrolleyShelter { seed }]);
            all.extend([Out::BusStop { c, seed }, Out::Bench { c, seed }, Out::NoticePillar { seed }, Out::PhoneBox { c, seed }, Out::Kiosk { c, seed }, Out::Swing { c, seed }, Out::Slide { c, seed }, Out::ClimbingFrame { c, seed }]);
            all.extend([Out::Monument { seed }, Out::FlagPole { high: 9.0, c, seed }, Out::RadarDome { seed }, Out::GuardTower { seed }, Out::Tent { c, seed }, Out::CamoNet { seed }, Out::CampFire { burns: seed % 2 == 0, seed }, Out::FieldKitchen { seed }]);
            let high = 18.0 + seed as f32;
            all.extend([Out::Pylon { high, seed }, Out::PowerPole { high: 9.0, concrete: seed % 2 == 0, seed }, Out::Line { from: [0.0, 12.0, 0.0], to: [40.0, 12.0, 3.0], sags: 1.5 }, Out::Transformer { seed }, Out::Cabinet { seed }]);
            all.extend([Out::FloodLight { lit: seed % 2 == 0 }, Out::DoubleLamp { high: 8.0 }, Out::ParkLamp { high: 3.5, seed }, Out::HeatPipes { long: 6.0 + seed as f32 * 3.0, high: 0.8 + seed as f32 * 0.4, seed }]);
            all.extend([Out::PipePortal { wide: 7.0, low: 0.6, high: 4.6, seed }, Out::PipeBend { high: 1.2, seed }, Out::Valve { seed }, Out::LowPipe { long: 8.0, seed }, Out::GasTank { c, seed }, Out::WaterTower { seed }, Out::Silo { seed }, Out::Chimney { high: 20.0 + seed as f32 * 3.0, seed }]);
            for stance in [Stance::Upright, Stance::Leaning, Stance::Fallen] {
                all.extend([Out::Panel { stance, wire: false, seed }, Out::Panel { stance, wire: true, seed }]);
            }
            for line in [Sandbags::Straight, Sandbags::Curved, Sandbags::Slot] {
                all.push(Out::SandbagWall { line, seed });
            }
            all.extend([Out::RazorCoil { long: 3.0, seed }, Out::ChainLink { gap: seed % 2 == 1, seed }, Out::IronFence { seed }, Out::GuardRail { seed }, Out::ConcreteBlock { cube: seed % 2 == 0, seed }, Out::Hedgehog { seed }]);
            all.extend([Out::Gate { open: (seed % 3) as f32 / 2.0, c, seed }, Out::LiftBarrier { up: seed % 2 == 0, seed }, Out::Booth { c, seed }]);
        }
        all
    }

    #[test]
    fn a_hull_lies_within_what_is_drawn_about_it_whichever_way_it_stands() {
        let land = Land::flat(96.0);
        for what in one_of_each() {
            for quarter in 0..4 {
                let s = what.clone().stands([40.0, 50.0], None, quarter);
                let p = s.drawn(&land).unwrap();
                let top = p.solids.iter().flat_map(|s| s.tips()).map(|t| t[1]).fold(f32::NEG_INFINITY, f32::max) + p.at[1];
                for (b, _) in s.hull(&land) {
                    assert!((0..2).all(|k| b.lo[k] > p.lo[k] - 0.01 && b.hi[k] < p.hi[k] + 0.01), "{what:?} turned {quarter}: {b:?} {:?} {:?}", p.lo, p.hi);
                    assert!(b.y[1] < top + 0.01 && b.lo[0] < b.hi[0] && b.lo[1] < b.hi[1] && b.y[0] < b.y[1], "{what:?}: {b:?} under {top}");
                }
            }
        }
    }

    #[test]
    fn every_thing_is_drawn_and_costs_no_more_than_it_may() {
        let land = Land::flat(96.0);
        let mut over = Vec::new();
        for what in one_of_each() {
            let n = what.clone().stands([40.0, 50.0], None, 0).drawn(&land).map_or(0, |p| p.solids.len());
            let most = match what {
                Out::Lamp { .. } | Out::Wire { .. } | Out::Barrel { .. } | Out::BufferStop { .. } => 25,
                Out::Car { .. } => 130,
                Out::Pylon { .. } => 90,
                _ => 200,
            };
            if n == 0 || n > most {
                over.push(format!("{what:?}: {n} solids"));
            }
        }
        assert!(over.is_empty(), "{over:#?}");
    }
}
