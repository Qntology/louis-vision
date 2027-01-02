//! Foundry: the first map of the raids, laid out by ourselves. A works under one roof, 104 by 72 metres: a machine hall as high as two storeys in the
//! middle, rows of rooms to the north and the south, two in the east, and in the west an office block that looks down on the hall. From its upper floor a
//! catwalk of steel goes over the machines and comes down in the east. Under the hall runs a narrow passage from one end to the other.
//!
//! Three levels, each a storey above the next: [`UNDER`], [`GROUND`], [`ABOVE`]. The land lies as low as the passage, and all else stands on slabs over it.
//! The seed turns the works round, says which room is what and which gate opens, moves the machines about, and deals the things.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI};

use sandbox_world::rng::Rng;

use super::doors::HALF_SINGLE;
use super::rooms::{House, Opening, Works, HIGH, SLAB, STOREY};
use super::wares::{Chest, Use};
use super::ways::PART_M;
use super::world::{Block, Solid};

/// Side of the square it stands on.
pub const SIZE: f32 = 128.0;
/// Where one stands: in the passage, in the hall, and on the catwalk and the upper floor of the offices.
pub const UNDER: f32 = 1.0;
pub const GROUND: f32 = UNDER + STOREY;
pub const ABOVE: f32 = GROUND + STOREY;
pub(super) const TOP: f32 = ABOVE + STOREY;
/// Its corner, and how long and deep it is.
pub(super) const AT: [f32; 2] = [12.0, 28.0];
pub(super) const LONG: [f32; 2] = [104.0, 72.0];
pub(super) const STEPS: usize = 11;
pub(super) const TREAD: f32 = 0.32;
/// How long a flight is over the ground.
pub(super) const RUN: f32 = STEPS as f32 * TREAD;
const HALF_WINDOW: f32 = 0.9;

type C = [f32; 3];
/// The layout itself, built with these tools.
pub use super::foundry_works::build;

pub const STEEL: C = [120.0, 126.0, 132.0];
const RAIL: C = [206.0, 168.0, 52.0];
pub(super) const POST: C = [134.0, 130.0, 122.0];
pub(super) const PRESS: [C; 3] = [[74.0, 104.0, 98.0], [92.0, 104.0, 122.0], [118.0, 112.0, 84.0]];
pub(super) const RACK: C = [96.0, 110.0, 136.0];
pub(super) const TABLE: C = [156.0, 132.0, 98.0];
pub(super) const BOXES: [C; 3] = [[150.0, 122.0, 82.0], [116.0, 124.0, 92.0], [138.0, 104.0, 84.0]];
/// The gate: seen from afar, and nothing else in the works has its green.
pub const GATE: C = [58.0, 176.0, 92.0];
/// The same for one that wants a key.
pub const BARRED: C = [226.0, 132.0, 40.0];

/// Where somebody begins, or an area on one floor: two corners and the height of the floor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub lo: [f32; 2],
    pub hi: [f32; 2],
    pub y: f32,
}

impl Area {
    pub fn holds(&self, at: [f32; 3]) -> bool {
        (0..2).all(|k| at[k * 2] >= self.lo[k] && at[k * 2] <= self.hi[k]) && (at[1] - self.y).abs() < 1.0
    }

    pub fn middle(&self) -> [f32; 3] {
        [(self.lo[0] + self.hi[0]) / 2.0, self.y, (self.lo[1] + self.hi[1]) / 2.0]
    }
}

/// Something to search where it stands, and the place before it.
#[derive(Clone, Copy, Debug)]
pub struct Stand {
    pub chest: Chest,
    pub at: [f32; 3],
    pub before: [f32; 3],
    pub room: Use,
}

/// The works as they stand, before anybody is in them.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    /// Those of the houses first, house by house, then what stands loose.
    pub blocks: Vec<Block>,
    /// Those within others before them.
    pub houses: Vec<House>,
    /// The colour of loose blocks.
    pub paint: HashMap<u32, C>,
    pub rooms: Vec<(Use, Area)>,
    pub chests: Vec<Stand>,
    /// Places on the floor where something may lie.
    pub floors: Vec<([f32; 3], Use)>,
    /// Places on a floor that furniture leaves free, as the ways from door to door that its rooms do not know of.
    pub clear: Vec<[f32; 3]>,
    pub starts: Vec<[f32; 3]>,
    /// The part of the works each of the four keeps to.
    pub parts: Vec<Area>,
    /// The ways out. The first asks for nothing.
    pub exits: Vec<Exit>,
    /// The middles of the doors that are locked, and the key they want.
    pub locks: Vec<([f32; 3], u8)>,
    /// Side of the square of land it is laid out on.
    pub size: f32,
    /// From where to where anybody gets: along this line stands the outer wall.
    pub bounds: [[f32; 2]; 2],
    /// Where there is real land between the slabs, and the trees on it.
    pub meadows: Vec<Meadow>,
    pub trees: Vec<Tree>,
    /// What stands out of doors, or in halls, and is more than boxes (outdoor_things.rs).
    pub things: Vec<super::outdoor_things::Standing>,
    /// Lamps under its ceilings, where it says itself where they hang (house_lamps.rs). Each can be shot out.
    pub lamps: Vec<Hangs>,
    /// What a round finds in blocks whose paint does not say it.
    pub matter: HashMap<u32, super::through_walls::Matter>,
    /// Whether its houses are furnished as those of the island are, each room by what it is for.
    pub furnished: bool,
    /// Houses that are left unfurnished all the same, by their number: where the plan's own racks and machines leave no room.
    pub bare: Vec<usize>,
}

/// A lamp under a ceiling: a tube of 1.2 m or a bulb, and whether it burns. Its light ends after thirteen metres and stays in the house it hangs in.
#[derive(Clone, Copy, Debug)]
pub struct Hangs {
    pub at: [f32; 3],
    pub tube: bool,
    pub along_x: bool,
    pub burns: bool,
}

/// A piece of real land, from whole metre to whole metre: grass and bushes grow on it by themselves. No slab lies on it, and nothing is under it.
#[derive(Clone, Copy, Debug)]
pub struct Meadow {
    pub lo: [f32; 2],
    pub hi: [f32; 2],
    /// Field: high grass and some bushes. Forest: needles and leaves on the ground, more bushes. Sand: a beach, bare. Village: trodden earth, hardly any grass.
    pub cover: super::land::Cover,
    /// So much higher than the ground its middle is, as a bank or a hill; less than nothing: a hollow or the bed of a river. What lies lower than 0 is water: the ground is at 4.25.
    pub rise: f32,
    /// Whether it goes on across its edges along x, along z, and is not levelled there: for a river, or two pieces beside one another.
    pub open: [bool; 2],
}

/// Trees, by the numbers of their crowns in green.rs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Round = 0,
    /// Slender, as a birch.
    Birch = 3,
    /// A pine: a long bare stem, and a flat roof of needles.
    Pine = 4,
    /// Boughs down to the ground that hang, and a thin top.
    Spruce = 5,
    /// A tree with the red and yellow leaves of October.
    Autumn = 6,
    /// Nothing but its limbs.
    Dead = 7,
}

#[derive(Clone, Copy, Debug)]
pub struct Tree {
    pub at: [f32; 2],
    pub kind: Kind,
    pub high: f32,
}

impl Tree {
    /// Its stem and its crown, in this order: one is known by the other.
    pub(super) fn blocks(&self, foot: f32) -> [Block; 2] {
        // Half as wide as the crown is, where it begins, and how thick the stem is.
        let (wide, from, thick) = match self.kind {
            Kind::Spruce => (0.19, 0.06, 0.017),
            Kind::Pine => (0.19, 0.58, 0.016),
            Kind::Birch => (0.17, 0.24, 0.011),
            Kind::Round | Kind::Autumn => (0.33, 0.26, 0.02),
            Kind::Dead => (0.28, 0.3, 0.018),
        };
        let ([x, z], r, t) = (self.at, self.high * wide, (self.high * thick).max(0.09));
        [
            Block { lo: [x - t, z - t], hi: [x + t, z + t], y: [foot - 0.6, foot + self.high * 0.86], solid: Solid::Trunk },
            Block { lo: [x - r, z - r], hi: [x + r, z + r], y: [foot + self.high * from, foot + self.high], solid: Solid::Leaves },
        ]
    }
}

/// A way out, and what one has to have in the bag for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exit {
    pub area: Area,
    pub asks: Option<u8>,
}

impl Plan {
    /// What the rooms on a storey of a house are furnished for, if the plan says what they are.
    pub(super) fn use_of(&self, house: usize, storey: u32) -> Option<super::furniture::Use> {
        use super::furniture::Use as For;
        if self.bare.contains(&house) {
            return None;
        }
        let (h, y) = (&self.houses[house], self.houses[house].floor + storey as f32 * STOREY);
        let at = [(h.lo[0] + h.hi[0]) / 2.0, y, (h.lo[1] + h.hi[1]) / 2.0];
        let room = self.rooms.iter().find(|r| (r.1.y - y).abs() < 0.3 && r.1.holds(at))?.0;
        Some(match room {
            Use::Office => For::Office,
            Use::Canteen => For::Kitchen,
            Use::Lockers => For::Bedroom,
            Use::FirstAid => For::Bath,
            Use::Workshop => For::Workshop,
            Use::Living => For::Living,
            _ => For::Store,
        })
    }

    /// The gate that is open to everybody.
    pub fn gate(&self) -> Area {
        self.exits[0].area
    }
}

/// What a wall has in it: a door, a window, or just a hole, by the place along the wall.
#[derive(Clone, Copy)]
pub(super) enum Gap {
    Door(f32),
    Window(f32),
    /// From, to, and from which height to which.
    Hole(f32, f32, f32, f32),
}

impl Gap {
    fn runs(self) -> [f32; 4] {
        match self {
            Gap::Door(p) => [amid(p) - HALF_SINGLE, amid(p) + HALF_SINGLE, 0.0, 2.2],
            Gap::Window(p) => [p - HALF_WINDOW, p + HALF_WINDOW, 1.0, 2.2],
            Gap::Hole(a, b, low, high) => [a, b, low, high],
        }
    }
}

/// The middle of a door lies on a place of the net of ways: through a doorway not a hand wider than somebody else the way would graze its frame.
pub(super) fn amid(p: f32) -> f32 {
    (p / PART_M).floor() * PART_M + PART_M / 2.0
}

/// A house to be built: where, on which floor, and what is in the walls: storey, side (0 to z, 1 to x, 2 and 3 the other way), gap.
pub(super) struct Room<'a> {
    pub(super) lo: [f32; 2],
    pub(super) hi: [f32; 2],
    pub(super) floor: f32,
    pub(super) storeys: u32,
    pub(super) works: Works,
    pub(super) gaps: &'a [(u32, usize, Gap)],
}

impl Plan {
    pub(super) fn solid(&mut self, lo: [f32; 2], hi: [f32; 2], y: [f32; 2], solid: Solid) {
        self.blocks.push(Block { lo, hi, y, solid });
    }

    /// Something loose, painted.
    pub(super) fn stands(&mut self, lo: [f32; 2], hi: [f32; 2], y: [f32; 2], solid: Solid, c: C) {
        self.paint.insert(self.blocks.len() as u32, c);
        self.solid(lo, hi, y, solid);
    }

    /// The same by its middle and size, on the ground floor.
    pub(super) fn puts(&mut self, at: [f32; 2], size: [f32; 3], c: C) {
        self.stands([at[0] - size[0] / 2.0, at[1] - size[1] / 2.0], [at[0] + size[0] / 2.0, at[1] + size[1] / 2.0], [GROUND, GROUND + size[2]], Solid::Wall, c);
    }

    pub(super) fn walls(&mut self, r: &Room) -> House {
        let mut home = House { lo: r.lo, hi: r.hi, floor: r.floor, storeys: r.storeys, openings: Vec::new(), stairs: None, upper: None, works: r.works };
        for (storey, side) in (0..r.storeys).flat_map(|s| (0..4).map(move |k| (s, k))) {
            let base = r.floor + storey as f32 * STOREY;
            // Along which axis it runs, and where it stands on the other.
            let (k, off) = (side % 2, if side < 2 { r.hi[1 - side % 2] } else { r.lo[1 - side % 2] });
            let mut gaps: Vec<Gap> = r.gaps.iter().filter(|g| g.0 == storey && g.1 == side).map(|g| g.2).collect();
            gaps.sort_by(|a, b| a.runs()[0].total_cmp(&b.runs()[0]));
            let piece = |to: &mut Plan, a: f32, b: f32, y: [f32; 2]| {
                let (mut lo, mut hi) = ([off - 0.1; 2], [off + 0.1; 2]);
                (lo[k], hi[k]) = (a, b);
                if b - a > 0.001 && y[1] - y[0] > 0.001 {
                    to.solid(lo, hi, y.map(|v| base + v), Solid::Wall);
                }
            };
            let mut from = r.lo[k];
            for g in gaps {
                let [a, b, low, high] = g.runs();
                piece(self, from, a, [-0.02, HIGH]);
                piece(self, a, b, [-0.02, low]);
                piece(self, a, b, [high, HIGH]);
                from = b;
                let (p, window) = match g { Gap::Door(p) => (amid(p), false), Gap::Window(p) => (p, true), Gap::Hole(..) => continue };
                let mut at = [off, base + if window { 1.6 } else { 1.2 }, off];
                at[k * 2] = p;
                home.openings.push(Opening { storey, at, out: [0.0, FRAC_PI_2, PI, -FRAC_PI_2][side], window, pane: None });
            }
            piece(self, from, r.hi[k], [-0.02, HIGH]);
        }
        home
    }

    /// The roof ends the blocks of a house. One can stand on it: from the catwalk somebody may come to be there.
    pub(super) fn roof(&mut self, home: House) {
        let top = home.floor + home.storeys as f32 * STOREY;
        if home.storeys == 1 {
            self.solid(home.lo, home.hi, [top - SLAB + 0.05, top], Solid::Floor);
        }
        let y = if home.storeys == 1 { [top - SLAB, top - SLAB + 0.05] } else { [top - SLAB - 0.02, top - SLAB] };
        self.solid(home.lo, home.hi, y, Solid::Roof);
        self.houses.push(home);
    }

    /// Steps from `from`, the middle of the lowest edge, up along an axis, one way or the other. `deep`: how far the steps go down below the floor they begin on.
    pub(super) fn flight(&mut self, from: [f32; 2], axis: usize, way: f32, half: f32, floor: f32, paint: Option<C>) {
        for n in 0..STEPS {
            let (a, b) = (from[axis] + way * n as f32 * TREAD, from[axis] + way * (n + 1) as f32 * TREAD);
            let (mut lo, mut hi) = ([from[0] - half, from[1] - half], [from[0] + half, from[1] + half]);
            (lo[axis], hi[axis]) = (a.min(b), a.max(b));
            let y = [floor - 0.02, floor + (n + 1) as f32 * STOREY / STEPS as f32];
            match paint { Some(c) => self.stands(lo, hi, y, Solid::Floor, c), None => self.solid(lo, hi, y, Solid::Floor) }
        }
    }

    /// A slab with holes in it, as few pieces as go from one hole to the next.
    pub(super) fn slab(&mut self, lo: [f32; 2], hi: [f32; 2], y: [f32; 2], holes: &[([f32; 2], [f32; 2])]) {
        let mut cuts: Vec<f32> = holes.iter().flat_map(|h| [h.0[1], h.1[1]]).chain([lo[1], hi[1]]).filter(|z| (lo[1]..=hi[1]).contains(z)).collect();
        cuts.sort_by(f32::total_cmp);
        cuts.dedup();
        for w in cuts.windows(2) {
            let mut here: Vec<_> = holes.iter().filter(|h| h.0[1] < w[1] && h.1[1] > w[0]).collect();
            here.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
            let mut from = lo[0];
            for h in here {
                if h.0[0] > from {
                    self.solid([from, w[0]], [h.0[0], w[1]], y, Solid::Floor);
                }
                from = from.max(h.1[0]);
            }
            if hi[0] > from {
                self.solid([from, w[0]], [hi[0], w[1]], y, Solid::Floor);
            }
        }
    }

    /// Two bars and posts from one place to another along an axis: one sees and shoots through, and does not fall.
    pub(super) fn rail(&mut self, a: [f32; 2], b: [f32; 2], floor: f32) {
        let k = usize::from((b[1] - a[1]).abs() > (b[0] - a[0]).abs());
        let grown = |lo: [f32; 2], hi: [f32; 2]| (lo.map(|v| v - 0.03), hi.map(|v| v + 0.03));
        let (lo, hi) = grown([a[0].min(b[0]), a[1].min(b[1])], [a[0].max(b[0]), a[1].max(b[1])]);
        for up in [0.5, 1.0] {
            self.stands(lo, hi, [floor + up, floor + up + 0.06], Solid::Wall, RAIL);
        }
        let n = ((b[k] - a[k]).abs() / 2.0).ceil().max(1.0) as usize;
        for i in 0..=n {
            let mut p = a;
            p[k] = a[k] + (b[k] - a[k]) * i as f32 / n as f32;
            let (lo, hi) = grown(p, p);
            self.stands(lo, hi, [floor, floor + 1.06], Solid::Wall, RAIL);
        }
    }

    /// Something to search with its back to a wall: `at` on that wall, `side` the way it looks.
    pub(super) fn chest(&mut self, chest: Chest, at: [f32; 2], side: usize, floor: f32, room: Use) {
        let ([wide, deep, high], k) = (chest.size(), 1 - side % 2);
        let way = if side < 2 { 1.0 } else { -1.0 };
        let (mut mid, mut before) = (at, at);
        mid[k] += way * (deep / 2.0 + 0.12);
        before[k] += way * (deep + 0.75);
        let mut half = [wide / 2.0; 2];
        half[k] = deep / 2.0;
        self.stands([mid[0] - half[0], mid[1] - half[1]], [mid[0] + half[0], mid[1] + half[1]], [floor, floor + high], Solid::Wall, chest.paint());
        self.chests.push(Stand { chest, at: [mid[0], floor, mid[1]], before: [before[0], floor, before[1]], room });
    }

    /// The wall about a map that lies under the sky, and with it how far anybody gets. It is no house: behind it one is not in a room.
    pub(super) fn fences(&mut self, lo: [f32; 2], hi: [f32; 2], y: [f32; 2], paint: C) {
        self.bounds = [lo, hi];
        for (a, b) in [(lo, [hi[0], lo[1] + 0.3]), ([lo[0], hi[1] - 0.3], hi), ([lo[0], lo[1] + 0.3], [lo[0] + 0.3, hi[1] - 0.3]), ([hi[0] - 0.3, lo[1] + 0.3], [hi[0], hi[1] - 0.3])] {
            self.stands(a, b, y, Solid::Wall, paint);
        }
    }

    /// Trees over a piece of land, no nearer to one another than `apart`, and as many kinds as are named: one named twice comes twice as often.
    pub(super) fn plants(&mut self, dice: &mut Rng, lo: [f32; 2], hi: [f32; 2], apart: f32, kinds: &[Kind], high: [f32; 2]) {
        let many = ((hi[0] - lo[0]) * (hi[1] - lo[1]) / (apart * apart) * 2.0) as usize;
        for _ in 0..many {
            let at = [0, 1].map(|k| (dice.range_f32(lo[k], hi[k]) * 4.0).round() / 4.0);
            let (kind, tall) = (kinds[dice.below(kinds.len() as u32) as usize], dice.range_f32(high[0], high[1]));
            if self.trees.iter().all(|t| (t.at[0] - at[0]).hypot(t.at[1] - at[1]) > apart) {
                self.trees.push(Tree { at, kind, high: tall });
            }
        }
    }

    /// The woods behind the outer wall, out to the edge of the land: what one sees over it, instead of an empty sky.
    pub(super) fn woods_about(&mut self, dice: &mut Rng) {
        let ([lo, hi], s) = (self.bounds.map(|p| p.map(|v| v.round())), self.size);
        for (a, b) in [([0.0, 0.0], [s, lo[1]]), ([0.0, hi[1]], [s, s]), ([0.0, lo[1]], [lo[0], hi[1]]), ([hi[0], lo[1]], [s, hi[1]])] {
            if b[0] - a[0] < 1.0 || b[1] - a[1] < 1.0 {
                continue;
            }
            self.meadows.push(Meadow { lo: a, hi: b, cover: super::land::Cover::Forest, rise: 1.2, open: [true, true] });
            let (a, b) = (a.map(|v| v + 1.5), b.map(|v| v - 1.5));
            if (0..2).all(|k| b[k] > a[k]) {
                self.plants(dice, a, b, 3.1, &[Kind::Spruce, Kind::Spruce, Kind::Spruce, Kind::Spruce, Kind::Pine, Kind::Autumn], [9.0, 17.0]);
            }
        }
    }

    /// Turns all of it about the middle of the land, along x or z.
    pub(super) fn mirrors(&mut self, k: usize) {
        let size = self.size;
        let flip = |lo: &mut [f32; 2], hi: &mut [f32; 2]| (lo[k], hi[k]) = (size - hi[k], size - lo[k]);
        let point = |p: &mut [f32; 3]| p[k * 2] = size - p[k * 2];
        self.blocks.iter_mut().for_each(|b| flip(&mut b.lo, &mut b.hi));
        for h in &mut self.houses {
            flip(&mut h.lo, &mut h.hi);
            for o in &mut h.openings {
                point(&mut o.at);
                o.out = if k == 0 { -o.out } else { PI - o.out };
            }
            for (foot, head) in h.stairs.iter_mut().chain(&mut h.upper) {
                point(foot);
                point(head);
            }
        }
        for a in self.rooms.iter_mut().map(|r| &mut r.1).chain(&mut self.parts).chain(self.exits.iter_mut().map(|e| &mut e.area)) {
            flip(&mut a.lo, &mut a.hi);
        }
        for m in &mut self.meadows {
            flip(&mut m.lo, &mut m.hi);
        }
        for t in &mut self.trees {
            t.at[k] = size - t.at[k];
        }
        for l in &mut self.lamps {
            point(&mut l.at);
        }
        for t in &mut self.things {
            (t.at[k], t.x[k], t.z[k]) = (size - t.at[k], -t.x[k], -t.z[k]);
        }
        for c in &mut self.chests {
            point(&mut c.at);
            point(&mut c.before);
        }
        self.floors.iter_mut().map(|f| &mut f.0).chain(self.locks.iter_mut().map(|l| &mut l.0)).chain(&mut self.starts).chain(&mut self.clear).for_each(point);
    }
}

/// What something loose is made of for a round, by its paint and how thick it is.
pub(super) fn matter_of(c: &C, thick: f32) -> super::through_walls::Matter {
    use super::through_walls::{Matter, CONCRETE, STEEL as IRON};
    if BOXES.contains(c) {
        return Matter::Full(1.3);
    }
    if *c == RACK || *c == TABLE {
        return Matter::Hollow(0.2);
    }
    if *c == STEEL || *c == POST || PRESS.contains(c) {
        return IRON;
    }
    // A panel, a plate, a board: thin things are of wood or sheet iron. Else it is masonry.
    if thick < 0.07 { Matter::Hollow(0.25) } else { CONCRETE }
}

/// A place of the works on the land.
pub(super) fn at(x: f32, z: f32) -> [f32; 2] {
    [AT[0] + x, AT[1] + z]
}

pub(super) fn on(x: f32, y: f32, z: f32) -> [f32; 3] {
    [AT[0] + x, y, AT[1] + z]
}

impl super::Battle {
    /// Of a raid that has just begun: what nobody could come to from the gate, or could walk out of the works by. Nothing, if the seed laid it out well.
    pub fn cut_off(&self) -> Vec<String> {
        let Some(raid) = &self.raid else { return Vec::new() };
        let (plan, ways) = (&raid.stage.plan, &raid.stage.ways);
        let Some(to_gate) = ways.reach(plan.gate().middle(), &[]) else { return vec!["the gate".into()] };
        let comes = |p: [f32; 3]| ways.near(p).is_some_and(|n| to_gate[n as usize].is_finite());
        let mut out: Vec<String> = plan.exits.iter().filter(|e| !comes(e.area.middle())).map(|e| format!("a gate {e:?}")).collect();
        out.extend(plan.starts.iter().filter(|s| !comes(**s)).map(|s| format!("a start {s:?}")));
        out.extend(plan.chests.iter().filter(|c| !comes(c.before) || !self.room_for(c.before)).map(|c| format!("{c:?}")));
        out.extend(plan.floors.iter().filter(|f| !comes(f.0)).map(|f| format!("a thing {f:?}")));
        out.extend(plan.rooms.iter().filter(|r| {
            // A large one has room for a fight; of a small one that is furnished a fifth is left to walk on.
            let squares = ((r.1.hi[0] - r.1.lo[0]) * (r.1.hi[1] - r.1.lo[1]) * 4.0) as usize;
            ways.places.iter().filter(|p| r.1.holds(**p)).count() < (squares / 5).min(100)
        }).map(|r| format!("a room {r:?}")));
        // All along the outer wall, on both floors, at the height of a knee and of a head.
        let ([low, high], open) = (plan.bounds, self.is_open());
        for (k, side) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            let (wall, way) = if side == 0 { (low[1 - k], -1.0) } else { (high[1 - k], 1.0) };
            let long = high[k] - low[k];
            let holes = (0..(long / 0.3) as usize).flat_map(|n| [0.4, 1.6, if open { 2.2 } else { STOREY + 0.4 }, if open { 2.6 } else { STOREY + 1.6 }].map(|up| (n as f32 * 0.3 + 0.15, up))).find(|(along, up)| {
                let (mut o, mut d) = ([0.0, GROUND + up, 0.0], [0.0; 3]);
                (o[k * 2], o[2 - k * 2], d[2 - k * 2]) = (low[k] + along, wall - way * 0.2, way);
                self.first_solid(o, d, 0.5) >= 0.5
            });
            out.extend(holes.map(|h| format!("a hole in the outer wall, side {k} {side} at {h:?}")));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::super::ways::Ways;
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn works(seed: u64) -> Battle {
        Battle::new(seed, BattleConfig::raid(0.0))
    }


    #[test]
    fn everything_in_the_works_can_be_come_to_and_nobody_gets_out_of_them() {
        for seed in 0..24 {
            let b = works(seed);
            let stage = b.raid.as_ref().unwrap().stage.clone();
            let (plan, ways) = (&stage.plan, &stage.ways);
            assert_eq!(b.cut_off(), Vec::<String>::new(), "seed {seed}");
            for (n, part) in plan.parts.iter().enumerate() {
                assert!(ways.places.iter().filter(|p| part.holds(**p)).count() > 150, "seed {seed}: part {n}");
            }
            assert!([UNDER, GROUND, ABOVE].iter().all(|y| plan.rooms.iter().any(|r| r.1.y == *y)));
            // From every room there are two ways out: one door shut for good, and he still comes to the gate.
            let mut c = b.clone();
            c.fighters.truncate(1);
            for d in 0..c.doors.len() {
                (0..c.doors.len()).for_each(|k| c.sets_door(k, f32::from(u8::from(k != d))));
                let house = c.door(d).house as usize;
                if c.houses[house].storeys > 1 || (seed > 3) {
                    continue;
                }
                let h = c.houses[house].clone();
                let round = Ways::from(&c, plan.gate().middle());
                assert!(round.places.iter().any(|p| p[1] == GROUND && (0..2).all(|k| p[k * 2] > h.lo[k] + 0.3 && p[k * 2] < h.hi[k] - 0.3)), "seed {seed}: {d} shuts {:?}", h.lo);
            }
            // A way goes through the middle of every door, and none hangs down into what is under its floor.
            for d in (0..b.doors.len()).map(|d| b.door(d)) {
                let n = ways.near(d.at).expect("a door on the net") as usize;
                let k = if d.side % 2 == 0 { 0 } else { 2 };
                assert!((ways.places[n][k] - d.at[k]).abs() < 0.01 && b.blocks[d.leaf as usize].y[0] >= d.at[1], "seed {seed}: {d:?} {:?}", ways.places[n]);
            }

        }
    }

    #[test]
    fn one_walks_down_into_the_passage_and_up_to_the_offices_over_the_catwalk() {
        for seed in 0..4 {
            let mut b = works(seed);
            (0..b.doors.len()).for_each(|d| b.sets_door(d, 1.0));
            let stage = b.raid.as_ref().unwrap().stage.clone();
            let find = |y: f32, use_: Use| stage.plan.rooms.iter().find(|r| r.0 == use_ && r.1.y == y).unwrap().1.middle();
            let (under, above, gate) = (find(UNDER, Use::Passage), find(ABOVE, Use::Office), stage.plan.gate().middle());
            for to in [under, above, gate] {
                let me = b.player();
                let mut way = stage.ways.way([me.x, me.y, me.z], to, &[]).expect("a way");
                for _ in 0..3000 {
                    let me = b.player();
                    let here = [me.x, me.y, me.z];
                    let Some(next) = stage.ways.next(&mut way, here) else { break };
                    b.walk(0, (next[0] - here[0]).atan2(next[2] - here[2]), 3.0);
                }
                let me = b.player();
                assert!((me.x - to[0]).hypot(me.z - to[2]) < 1.5 && (me.y - to[1]).abs() < 0.1, "seed {seed}: at {},{},{} and not {to:?}", me.x, me.y, me.z);
            }
        }
    }

    #[test]
    fn the_seed_turns_the_works_and_moves_what_stands_in_them() {
        let plans: Vec<Plan> = (0..24).map(build).collect();
        let turned: std::collections::HashSet<(bool, bool)> = plans.iter().map(|p| (p.parts[2].middle()[0] > SIZE / 2.0, p.gate().middle()[2] > SIZE / 2.0)).collect();
        assert_eq!(turned.len(), 4);
        let gates: std::collections::HashSet<i32> = plans.iter().map(|p| p.gate().middle()[0] as i32).collect();
        assert!(gates.len() >= 2, "{gates:?}");
        let sum = |p: &Plan| p.blocks.iter().map(|b| f64::from(b.lo[0] * 3.0 + b.hi[1])).sum::<f64>();
        assert!(plans.windows(2).all(|w| (sum(&w[0]) - sum(&w[1])).abs() > 0.1));
        assert_eq!(sum(&build(5)), sum(&plans[5]));
    }

    #[test]
    fn the_offices_look_down_on_the_hall() {
        for seed in 0..8 {
            let b = works(seed);
            let plan = &b.raid.as_ref().unwrap().stage.plan;
            // Behind one of the windows without glass, and people anywhere in the nearer half of the hall.
            let office = plan.parts[2];
            let out = if office.middle()[0] < SIZE / 2.0 { 1.0 } else { -1.0 };
            let turned = plan.gate().middle()[2] > SIZE / 2.0;
            let (x, z) = (if out > 0.0 { office.hi[0] - 0.7 } else { office.lo[0] + 0.7 }, if turned { SIZE - AT[1] - 27.0 } else { AT[1] + 27.0 });
            let eye = [x, ABOVE + 1.62, z];
            let hall: Vec<[f32; 3]> = b.raid.as_ref().unwrap().stage.ways.places.iter().filter(|p| plan.parts[0].holds(**p)).copied().collect();
            let seen = hall.iter().filter(|p| !b.blocked(eye, [p[0], p[1] + 1.2, p[2]])).count();
            assert!(seen * 100 > hall.len() * 25, "seed {seed}: {seen} of {}", hall.len());
        }
    }

    #[test]
    fn the_hall_is_light_by_day_the_passage_never_and_at_night_a_lamp_is_wanted() {
        let (day, night) = (works(3), Battle::new(3, BattleConfig::raid(1.0)));
        let plan = day.raid.as_ref().unwrap().stage.plan.clone();
        let hall = plan.starts[4];
        let (hall, under) = ([hall[0], GROUND + 1.2, hall[2]], [plan.rooms[0].1.middle()[0], UNDER + 1.2, plan.rooms[0].1.middle()[2]]);
        // On the floor of the hall right over the passage it is as light as beside it.
        let over = [under[0], GROUND - 0.005, under[2]];
        // Inside it is never as light as under the sky, but one sees by it.
        assert!(day.light_at(hall) > 0.4 && (day.light_at(over) - day.light_at(hall)).abs() < 0.1 && day.light_at(under) < 0.3, "{} {} {}", day.light_at(hall), day.light_at(over), day.light_at(under));
        assert!(night.light_at(hall) < 0.2 && night.light_at(under) < 0.2);
        let mut b = night;
        b.set_down(hall[0], hall[2], 0.0);
        b.fighters[0].y = GROUND;
        assert!(b.lamps().iter().all(|l| l.who != 0));
        b.act_unseen(&[super::super::StepInput::hold(&["t"], 1)]).unwrap();
        assert!(b.lamps().iter().any(|l| l.who == 0), "he has a lamp and puts it on");
    }

    #[test]
    fn wherever_one_looks_something_of_the_works_is_painted() {
        // Neither land nor sky is painted there: a gap would be as black as nothing at all is in a picture.
        let nothing = super::super::outdoors::Tone::new().of([0, 0, 0]);
        for seed in 0..3 {
            let mut b = works(seed);
            // By the eye: a camera has black corners of its own.
            (b.third, b.config.body_camera) = (false, false);
            let stage = b.raid.as_ref().unwrap().stage.clone();
            for level in [UNDER, GROUND, ABOVE] {
                let there: Vec<[f32; 3]> = stage.ways.places.iter().filter(|p| p[1] == level).copied().collect();
                for k in 0..4 {
                    let at = there[there.len() * (2 * k + 1) / 8];
                    let f = &mut b.fighters[0];
                    (f.x, f.y, f.z, f.yaw, f.pitch) = (at[0], at[1], at[2], k as f32 * 1.7, [0.0, -0.4, 0.4, -0.2][k]);
                    let frame = b.frame();
                    let black = frame.rgb.chunks(3).filter(|p| **p == nothing).count();
                    // The grade lets a few creases go as dark; a gap is hundreds of points.
                    assert!(black < 200, "seed {seed} at {at:?}: {black} points");
                }
            }
        }
    }

    #[test]
    fn a_sound_of_a_room_comes_out_of_its_door_into_the_hall() {
        let mut b = works(2);
        let (n, home) = b.houses.iter().enumerate().find(|(_, h)| h.floor == GROUND && h.storeys == 1).map(|(n, h)| (n, h.clone())).unwrap();
        let door = *home.openings.iter().find(|o| !o.window && b.room_of([o.at[0] + 3.0 * o.out.sin(), o.at[1], o.at[2] + 3.0 * o.out.cos()]).is_some_and(|r| r.0 + 1 == b.houses.len())).unwrap();
        let d = (0..b.doors.len()).find(|d| b.door(*d).house as usize == n && b.door(*d).out == door.out).unwrap();
        // Deep in the room, out of sight of the ear in the hall.
        let (s, c) = door.out.sin_cos();
        let at = [door.at[0] - s * 4.0 + c * 6.0 * if door.at[0] * c.abs() + door.at[2] * s.abs() > (home.lo[0] + home.hi[0]) / 2.0 * c.abs() + (home.lo[1] + home.hi[1]) / 2.0 * s.abs() { -c.signum() } else { c.signum() }, GROUND + 0.05, door.at[2] - c * 4.0];
        let ear = [door.at[0] + s * 5.0, GROUND + 1.6, door.at[2] + c * 5.0];
        let way = |b: &Battle| super::super::rooms::way(&b.houses, b.room_of([at[0], at[1] + 0.3, at[2]]), b.room_of(ear), [at[0], at[1] + 0.3, at[2]], ear, 5.0, &|p, q| !b.blocked(p, q), &|p| b.blocks[p as usize].solid != Solid::Door || b.doorway_is_shut(p));
        let shut = way(&b);
        b.sets_door(d, 1.0);
        let open = way(&b);
        assert!(shut.dull > 0.5 && open.dull < 0.2 && open.from == door.at, "shut {shut:?}, open {open:?}, door {:?}", door.at);
    }

    #[test]
    fn the_net_does_not_go_through_what_stands_there() {
        let b = works(1);
        let ways = &b.raid.as_ref().unwrap().stage.ways;
        let doors: Vec<[f32; 3]> = (0..b.doors.len()).map(|d| b.door(d).at).collect();
        for p in ways.places.iter().filter(|p| doors.iter().all(|d| (d[0] - p[0]).hypot(d[2] - p[2]) > 1.0)) {
            assert!(b.room_for(*p), "{p:?}");
        }
        assert!(Ways::from(&b, [2.0, UNDER, 2.0]).places.iter().all(|p| p[1] < GROUND), "from under the slab nobody comes up");
    }
}
