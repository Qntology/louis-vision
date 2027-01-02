//! What stands in the station under the ground (undercroft.rs) and is more than boxes: pallets of strapped cartons, a safe and a case of glass, laboratory
//! benches with their sinks and glassware, racks of a server room, bottles of gas, chairs, trolleys, sandbags, what hangs on the walls of a corridor and lies
//! on its floor, and steel railings. Made as outdoor_things.rs makes its things: a hull of boxes among the blocks that lies a finger within true solids, which
//! are only drawn. Sizes in metres: x along the thing, z across, both from its middle, y up from its foot. What hangs on a wall begins at x 0 and stands out
//! of the wall towards z.

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, V};
use super::props::{metal, of, plain, printed, Build};
use super::room_things;

type C = [f32; 3];

const STEEL: C = [132.0, 138.0, 144.0];
const DARK: C = [52.0, 56.0, 62.0];
const BLACK: C = [30.0, 30.0, 32.0];
const WHITE: C = [206.0, 208.0, 204.0];
const WOOD: C = [136.0, 106.0, 72.0];
const CARD: [C; 4] = [[158.0, 128.0, 86.0], [136.0, 108.0, 74.0], [172.0, 146.0, 104.0], [112.0, 120.0, 96.0]];
const GLASS: C = [150.0, 196.0, 204.0];
const YELLOW: C = [196.0, 160.0, 40.0];
/// The top of a handrail of railings.rs less its half thickness: there its hull lies.
const HAND: f32 = super::railings::HIGH_M - 0.024;

#[derive(Clone, Copy, Debug)]
pub enum Station {
    /// A pallet with cartons of several sizes, strapped down.
    Cartons { seed: u32 },
    Safe,
    /// A cabinet with a case of glass on it in a frame of steel.
    Case { seed: u32 },
    /// A bench of a laboratory, worked at from both sides, so long along x.
    Island { long: f32, seed: u32 },
    /// A cabinet of a server room with its front towards +z; now and then the door stands open.
    Rack { wide: f32, seed: u32, open: bool },
    Bottles { many: u32, seed: u32 },
    Chair { tipped: bool },
    Trolley { seed: u32 },
    /// A seat for those who wait.
    Bench,
    Sandbags { seed: u32 },
    /// A tray of cables that has come down from the ceiling at one end.
    FallenTray { seed: u32 },
    Extinguisher,
    Notice { seed: u32 },
    Clock { seed: u32 },
    /// Two piers and a beam before a wall, with shelves between them.
    Niche { seed: u32 },
    /// A leaf of a door that stands open from the wall.
    OpenDoor,
    Litter { seed: u32 },
    BrokenGlass { seed: u32 },
    /// A straight railing so long along x; with `rise` it climbs so much as a flight of stairs does. Drawn by railings.rs.
    Rail { long: f32, rise: f32 },
    /// The steel side of a flight of stairs.
    Stringer { long: f32, rise: f32 },
}

/// A box of a hull: from, to, paint.
type Hull = (V, V, C);

impl Station {
    /// From how far it is drawn as it is.
    pub(super) fn reach(self) -> f32 {
        match self {
            Station::Litter { .. } | Station::BrokenGlass { .. } => 14.0,
            Station::Extinguisher | Station::Clock { .. } | Station::Notice { .. } => 22.0,
            Station::Rail { .. } => 34.0,
            _ => 26.0,
        }
    }

    pub(super) fn hull(self) -> Vec<Hull> {
        let boxed = |x: f32, high: f32, z: f32, c: C| ([-x, 0.0, -z], [x, high, z], c);
        match self {
            Station::Cartons { .. } => vec![boxed(0.72, 0.13, 0.55, WOOD), ([-0.62, 0.13, -0.45], [0.55, 0.85, 0.42], CARD[1])],
            Station::Safe => vec![boxed(0.43, 1.55, 0.38, [78.0, 86.0, 84.0])],
            Station::Case { .. } => vec![boxed(0.68, 0.86, 0.33, DARK)],
            Station::Island { long, .. } => vec![boxed(long / 2.0 - 0.07, 0.86, 0.55, [180.0, 184.0, 182.0]), ([-long / 2.0, 0.86, -0.62], [long / 2.0, 0.92, 0.62], DARK), ([-long / 2.0 + 0.3, 1.3, -0.1], [long / 2.0 - 0.3, 1.34, 0.1], STEEL)],
            Station::Rack { wide, .. } => vec![boxed(wide / 2.0 - 0.02, 2.13, 0.43, [36.0, 40.0, 48.0])],
            Station::Bottles { many, .. } => vec![boxed(many as f32 * 0.14, 1.25, 0.1, [96.0, 100.0, 104.0])],
            Station::Chair { tipped: false } => vec![boxed(0.18, 0.48, 0.18, DARK), ([-0.18, 0.48, 0.19], [0.18, 0.95, 0.23], DARK)],
            Station::Chair { tipped: true } => vec![boxed(0.22, 0.32, 0.2, DARK)],
            Station::Trolley { .. } => vec![boxed(0.6, 0.82, 0.32, CARD[0])],
            Station::Bench => vec![boxed(0.86, 0.44, 0.2, [86.0, 104.0, 112.0])],
            Station::Sandbags { .. } => vec![boxed(1.05, 0.86, 0.22, [128.0, 112.0, 82.0])],
            Station::FallenTray { .. } => vec![([-1.3, 0.0, -0.12], [-0.4, 0.14, 0.12], DARK)],
            Station::Niche { .. } => vec![([-0.9, 0.0, 0.0], [-0.72, 2.3, 0.26], STEEL), ([0.72, 0.0, 0.0], [0.9, 2.3, 0.26], STEEL)],
            Station::OpenDoor => vec![([-0.02, 0.0, 0.04], [0.02, 2.05, 0.74], [118.0, 128.0, 134.0])],
            Station::Rail { long, rise } if rise == 0.0 => {
                let mut all = vec![([0.0, HAND - 0.01, -0.01], [long, HAND + 0.01, 0.01], STEEL), ([0.0, HAND - 0.266, -0.006], [long, HAND - 0.254, 0.006], STEEL)];
                // Where railings.rs puts its posts.
                let (first, last) = (0.07f32.min(long / 2.0), long - 0.07f32.min(long / 2.0));
                let n = ((last - first) / 1.3).ceil().max(1.0) as usize;
                all.extend((0..=n).map(|k| { let u = first + (last - first) * k as f32 / n as f32; ([u - 0.012, 0.0, -0.012], [u + 0.012, HAND, 0.012], STEEL) }));
                all
            }
            _ => Vec::new(),
        }
    }

    pub(super) fn sketch(self, b: &mut Build) {
        match self {
            Station::Cartons { seed } => cartons(&mut Rng::new(u64::from(seed)), b),
            Station::Safe => safe(b),
            Station::Case { seed } => case(&mut Rng::new(u64::from(seed)), b),
            Station::Island { long, seed } => island(&mut Rng::new(u64::from(seed)), b, long),
            Station::Rack { wide, seed, open } => rack(&mut Rng::new(u64::from(seed)), b, wide, open),
            Station::Bottles { many, seed } => bottles(&mut Rng::new(u64::from(seed)), b, many),
            Station::Chair { tipped } => chair(b, tipped),
            Station::Trolley { seed } => trolley(&mut Rng::new(u64::from(seed)), b),
            Station::Bench => {
                for z in [-0.16, 0.0, 0.16] {
                    b.cube([-0.9, 0.42, z - 0.06], [0.9, 0.46, z + 0.06], of(Kind::Timber, WOOD));
                }
                for x in [-0.75, 0.75] {
                    b.tube([x, 0.0, -0.17], [x, 0.43, -0.17], 0.025, metal(DARK));
                    b.tube([x, 0.0, 0.17], [x, 0.43, 0.17], 0.025, metal(DARK));
                    b.tube([x, 0.4, -0.2], [x, 0.4, 0.2], 0.02, metal(DARK));
                }
            }
            Station::Sandbags { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                for row in 0..4 {
                    let shift = if row % 2 == 0 { 0.0 } else { 0.21 };
                    for i in 0..if row % 2 == 0 { 5 } else { 4 } {
                        let x = -0.84 + 0.42 * i as f32 + shift + dice.range_f32(-0.03, 0.03);
                        let y = 0.11 + 0.21 * row as f32;
                        let c = [[142.0, 124.0, 90.0], [124.0, 110.0, 80.0], [112.0, 108.0, 78.0]][dice.below(3) as usize];
                        b.limb([x - 0.13, y, dice.range_f32(-0.03, 0.03)], [x + 0.13, y, 0.0], 0.13, 0.13, of(Kind::Canvas, c));
                        b.cube([x - 0.18, y - 0.07, -0.22], [x + 0.18, y + 0.07, 0.22], of(Kind::Canvas, c));
                    }
                }
            }
            Station::FallenTray { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                // One end lies on the floor, the other still hangs.
                let (low, high): (V, V) = ([-1.4, 0.05, 0.0], [1.4, 2.7, 0.15]);
                for z in [-0.14, 0.14] {
                    b.tube([low[0], low[1] + 0.06, z], [high[0], high[1], high[2] + z], 0.02, metal(STEEL));
                }
                for k in 0..9 {
                    let t = k as f32 / 8.0;
                    let m = [low[0] + (high[0] - low[0]) * t, low[1] + (high[1] - low[1]) * t, high[2] * t];
                    b.tube([m[0], m[1] + 0.04 * (1.0 - t), m[2] - 0.15], [m[0], m[1] + 0.04 * (1.0 - t), m[2] + 0.15], 0.012, metal(STEEL));
                }
                for k in 0..4 {
                    let c = [BLACK, [150.0, 40.0, 34.0], [40.0, 70.0, 130.0], YELLOW][k];
                    let z = -0.09 + 0.06 * k as f32;
                    let knee = [dice.range_f32(-1.0, -0.4), 0.03, z + dice.range_f32(-0.3, 0.3)];
                    b.tube([0.9, 2.15, z + 0.1], knee, 0.014, of(Kind::Rubber, c));
                    b.tube(knee, [knee[0] - dice.range_f32(0.2, 0.8), 0.02, knee[2] + dice.range_f32(-0.4, 0.4)], 0.014, of(Kind::Rubber, c));
                }
            }
            Station::Extinguisher => room_things::extinguisher(b),
            Station::Notice { seed } => room_things::notice_board(&mut Rng::new(u64::from(seed)), b),
            Station::Clock { seed } => room_things::clock(&mut Rng::new(u64::from(seed)), b),
            Station::Niche { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                for x in [-0.81, 0.81] {
                    b.cube([x - 0.1, 0.0, 0.0], [x + 0.1, 2.32, 0.28], metal([150.0, 156.0, 160.0]));
                    b.cube([x - 0.12, 0.0, 0.0], [x + 0.12, 0.12, 0.3], metal(DARK));
                }
                b.cube([-0.93, 2.3, 0.0], [0.93, 2.46, 0.3], metal([128.0, 134.0, 140.0]));
                for y in [0.9, 1.4, 1.9] {
                    b.cube([-0.71, y, 0.0], [0.71, y + 0.025, 0.24], metal(STEEL));
                    let mut x = -0.66;
                    while x < 0.45 {
                        let (w, h) = (dice.range_f32(0.07, 0.24), dice.range_f32(0.1, 0.34));
                        match dice.below(3) {
                            0 => b.cube([x, y + 0.025, 0.03], [x + w, y + 0.025 + h, 0.2], of(Kind::Canvas, CARD[dice.below(4) as usize])),
                            1 => b.cube([x, y + 0.025, 0.03], [x + w * 0.4, y + 0.3, 0.2], plain([[140.0, 52.0, 44.0], [48.0, 80.0, 130.0], WHITE][dice.below(3) as usize])),
                            _ => b.drum([x + 0.07, y + 0.025, 0.12], [x + 0.07, y + 0.025 + h, 0.12], 0.06, metal(STEEL)),
                        }
                        x += w + dice.range_f32(0.03, 0.14);
                    }
                }
            }
            Station::OpenDoor => {
                let leaf = metal([122.0, 132.0, 138.0]);
                b.cube([-0.025, 0.02, 0.02], [0.025, 2.07, 0.76], leaf);
                for (y, h) in [(0.18, 0.75), (1.1, 0.8)] {
                    b.cube([-0.032, y, 0.12], [0.032, y + h, 0.66], metal([106.0, 114.0, 120.0]));
                }
                for x in [-0.06, 0.06] {
                    b.tube([x, 1.02, 0.62], [x, 1.02, 0.5], 0.014, metal(BLACK));
                }
                for y in [0.25, 1.05, 1.85] {
                    b.drum([0.0, y - 0.06, 0.02], [0.0, y + 0.06, 0.02], 0.022, metal(DARK));
                }
            }
            Station::Litter { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                (0..3).for_each(|_| room_things::litter(&mut dice, b));
            }
            Station::BrokenGlass { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                for k in 0..22 {
                    let (x, z, a) = (dice.range_f32(-0.7, 0.7) * dice.next_f32(), dice.range_f32(-0.5, 0.5), dice.range_f32(0.0, 6.3));
                    let turn = [[a.cos(), 0.0, a.sin()], [0.0, 1.0, 0.0], [-a.sin(), 0.0, a.cos()]];
                    b.leaning([x, 0.004 + 0.0003 * k as f32, z], [dice.range_f32(0.015, 0.08), 0.002, dice.range_f32(0.008, 0.04)], turn, of(Kind::Glass, [180.0, 214.0, 220.0]));
                }
            }
            Station::Rail { .. } => {}
            Station::Stringer { long, rise } => {
                // A plate along the slope, its top a hand over the front of the steps.
                let far = long.hypot(rise);
                let ways = [[long / far, rise / far, 0.0], [-rise / far, long / far, 0.0], [0.0, 0.0, 1.0]];
                let mid = [long / 2.0, rise / 2.0 + 0.04, 0.0];
                b.leaning(mid, [far / 2.0, 0.17, 0.018], ways, metal([92.0, 100.0, 108.0]));
                for edge in [-0.17, 0.17] {
                    let m = [mid[0] + ways[1][0] * edge, mid[1] + ways[1][1] * edge, 0.0];
                    b.leaning(m, [far / 2.0, 0.015, 0.035], ways, metal([128.0, 134.0, 140.0]));
                }
            }
        }
    }
}

fn cartons(dice: &mut Rng, b: &mut Build) {
    let wood = of(Kind::Timber, WOOD);
    for z in [-0.5, -0.06, 0.38] {
        b.cube([-0.75, 0.0, z], [0.75, 0.035, z + 0.12], wood);
        for x in [-0.72, -0.07, 0.58] {
            b.cube([x, 0.035, z], [x + 0.14, 0.1, z + 0.12], wood);
        }
    }
    for i in 0..7 {
        let x = -0.74 + 0.22 * i as f32;
        b.cube([x, 0.1, -0.57], [x + 0.16, 0.13, 0.57], wood);
    }
    // Two rows of cartons, each of its own size, some set aslant on the ones below.
    let mut stack = |b: &mut Build, x: f32, z: f32, w: f32, h: f32, d: f32, y: f32| {
        let c = CARD[dice.below(4) as usize];
        b.cube([x, y, z], [x + w, y + h, z + d], of(Kind::Canvas, c));
        // Tape over its top and down two sides, and a label.
        let tape = plain([186.0, 166.0, 124.0]);
        b.cube([x - 0.004, y + h - 0.004, z + d / 2.0 - 0.025], [x + w + 0.004, y + h + 0.004, z + d / 2.0 + 0.025], tape);
        b.cube([x + w * 0.15, y + h * 0.4, z - 0.004], [x + w * 0.55, y + h * 0.75, z], printed(WHITE, [40.0, 40.0, 46.0], dice.below(99)));
    };
    stack(b, -0.68, -0.5, 0.62, 0.42, 0.5, 0.13);
    stack(b, -0.03, -0.48, 0.66, 0.55, 0.46, 0.13);
    stack(b, -0.66, 0.04, 0.5, 0.58, 0.46, 0.13);
    stack(b, -0.12, 0.05, 0.4, 0.34, 0.44, 0.13);
    stack(b, 0.31, 0.02, 0.38, 0.46, 0.5, 0.13);
    stack(b, -0.6, -0.44, 0.44, 0.3, 0.42, 0.55);
    stack(b, 0.02, -0.42, 0.34, 0.24, 0.36, 0.68);
    stack(b, -0.4, 0.1, 0.36, 0.32, 0.34, 0.71);
    // Straps over all, drawn tight.
    let strap = of(Kind::Canvas, [60.0, 64.0, 70.0]);
    for x in [-0.4, 0.22] {
        for (p, q) in [([x, 0.08, -0.56], [x, 0.9, -0.44]), ([x, 0.9, -0.44], [x, 1.02, 0.18]), ([x, 1.02, 0.18], [x, 0.08, 0.56])] {
            b.tube(p, q, 0.012, strap);
        }
        b.cube([x - 0.04, 0.45, -0.55], [x + 0.04, 0.52, -0.51], metal(YELLOW));
    }
}

fn safe(b: &mut Build) {
    let body = metal([86.0, 96.0, 92.0]);
    b.cube([-0.45, 0.07, -0.4], [0.45, 1.6, 0.38], body);
    for x in [-0.4, 0.32] {
        b.cube([x, 0.0, -0.36], [x + 0.08, 0.07, 0.34], metal(BLACK));
    }
    // The door stands a little before the body, with its joint about it.
    b.cube([-0.39, 0.14, 0.38], [0.39, 1.53, 0.385], metal(BLACK));
    b.cube([-0.37, 0.16, 0.385], [0.37, 1.51, 0.43], metal([104.0, 114.0, 110.0]));
    for y in [0.35, 1.25] {
        b.drum([-0.4, y, 0.42], [-0.4, y + 0.16, 0.42], 0.03, metal(STEEL));
    }
    b.drum([-0.08, 1.12, 0.43], [-0.08, 1.12, 0.47], 0.085, metal(STEEL));
    b.drum([-0.08, 1.12, 0.47], [-0.08, 1.12, 0.49], 0.05, metal(BLACK));
    b.tube([-0.08, 1.15, 0.49], [-0.08, 1.2, 0.49], 0.006, metal(WHITE));
    // The wheel that draws the bolts.
    let hub: V = [0.08, 0.72, 0.47];
    b.drum([hub[0], hub[1], 0.43], hub, 0.05, metal(STEEL));
    for k in 0..3 {
        let a = k as f32 * std::f32::consts::TAU / 3.0 + 0.4;
        let tip = [hub[0] + 0.17 * a.cos(), hub[1] + 0.17 * a.sin(), hub[2]];
        b.tube(hub, tip, 0.016, metal(STEEL));
        b.ball(tip, 0.03, metal(BLACK));
    }
    b.cube([-0.2, 1.34, 0.43], [0.2, 1.42, 0.436], printed(WHITE, [40.0, 40.0, 46.0], 5));
}

fn case(dice: &mut Rng, b: &mut Build) {
    b.cube([-0.7, 0.08, -0.35], [0.7, 0.86, 0.35], metal([66.0, 72.0, 80.0]));
    b.cube([-0.66, 0.0, -0.31], [0.66, 0.08, 0.31], metal(BLACK));
    for x in [-0.34, 0.35] {
        b.cube([x - 0.31, 0.16, 0.35], [x + 0.31, 0.78, 0.358], metal([84.0, 92.0, 102.0]));
        b.tube([x - 0.06, 0.6, 0.37], [x + 0.06, 0.6, 0.37], 0.01, metal(STEEL));
    }
    // The frame of the glass, and a light along its top.
    for (x, z) in [(-0.68, -0.33), (0.68, -0.33), (-0.68, 0.33), (0.68, 0.33)] {
        b.tube([x, 0.86, z], [x, 1.52, z], 0.016, metal(STEEL));
    }
    for y in [0.88, 1.52] {
        for z in [-0.33, 0.33] {
            b.tube([-0.68, y, z], [0.68, y, z], 0.016, metal(STEEL));
        }
        for x in [-0.68, 0.68] {
            b.tube([x, y, -0.33], [x, y, 0.33], 0.016, metal(STEEL));
        }
    }
    b.cube([-0.6, 1.49, -0.03], [0.6, 1.505, 0.03], plain([236.0, 240.0, 232.0]));
    b.cube([-0.66, 0.86, -0.31], [0.66, 0.875, 0.31], of(Kind::Cloth, [88.0, 30.0, 40.0]));
    // What is kept under it: bars, a flask, a folder.
    for i in 0..3 {
        let x = -0.5 + 0.17 * i as f32;
        b.cube([x, 0.875, -0.1], [x + 0.14, 0.93, 0.12], metal([206.0, 164.0, 70.0]));
    }
    b.cube([-0.34, 0.93, -0.08], [-0.2, 0.985, 0.1], metal([214.0, 172.0, 76.0]));
    b.ball([0.18, 0.96, 0.0], 0.085, of(Kind::Glass, [90.0, 190.0, 150.0]));
    b.tube([0.18, 1.02, 0.0], [0.18, 1.14, 0.0], 0.022, of(Kind::Glass, GLASS));
    b.cube([0.36, 0.875, -0.16], [0.6, 0.9 + dice.range_f32(0.0, 0.03), 0.16], printed([168.0, 60.0, 48.0], WHITE, 3));
    // Glints where the panes are.
    for z in [-0.33, 0.33] {
        b.tube([-0.55, 1.05, z], [-0.25, 1.45, z], 0.004, plain([220.0, 236.0, 240.0]));
    }
}

fn island(dice: &mut Rng, b: &mut Build, long: f32) {
    let half = long / 2.0;
    let white = plain([196.0, 200.0, 198.0]);
    b.cube([-half + 0.06, 0.1, -0.56], [half - 0.06, 0.86, 0.56], white);
    b.cube([-half + 0.12, 0.0, -0.5], [half - 0.12, 0.1, 0.5], plain(BLACK));
    b.cube([-half, 0.86, -0.64], [half, 0.93, 0.64], of(Kind::Plain, [44.0, 48.0, 54.0]));
    // Doors and drawers on both sides, with their joints and handles.
    let n = ((long - 0.12) / 0.6).floor().max(1.0) as usize;
    let wide = (long - 0.12) / n as f32;
    for i in 0..n {
        let x = -half + 0.06 + wide * i as f32;
        for side in [-1.0f32, 1.0] {
            let z = 0.562 * side;
            b.cube([x + 0.006, 0.13, z - 0.004], [x + 0.014, 0.83, z + 0.004], plain(DARK));
            b.cube([x + 0.01, 0.66, z - 0.004], [x + wide - 0.01, 0.668, z + 0.004], plain(DARK));
            b.tube([x + wide / 2.0 - 0.07, 0.75, z + 0.02 * side], [x + wide / 2.0 + 0.07, 0.75, z + 0.02 * side], 0.009, metal(STEEL));
            b.tube([x + wide - 0.07, 0.45, z + 0.02 * side], [x + wide - 0.07, 0.58, z + 0.02 * side], 0.009, metal(STEEL));
        }
    }
    // The sink at one end, with its swan's neck of a tap.
    let s = half - 0.38;
    b.cube([s - 0.24, 0.93, -0.22], [s + 0.24, 0.94, 0.22], metal([186.0, 190.0, 194.0]));
    b.cube([s - 0.19, 0.94, -0.17], [s + 0.19, 0.942, 0.17], metal([58.0, 62.0, 68.0]));
    let neck: [V; 4] = [[s, 0.93, -0.25], [s, 1.2, -0.25], [s, 1.27, -0.17], [s, 1.18, -0.09]];
    neck.windows(2).for_each(|w| b.tube(w[0], w[1], 0.014, metal([190.0, 194.0, 198.0])));
    for x in [s - 0.1, s + 0.1] {
        b.ball([x, 0.98, -0.25], 0.026, metal([190.0, 194.0, 198.0]));
    }
    // A shelf for bottles along the middle.
    let (a, e) = (-half + 0.25, half - 0.75);
    for x in [a, (a + e) / 2.0, e] {
        b.tube([x, 0.93, 0.0], [x, 1.62, 0.0], 0.016, metal(STEEL));
    }
    for y in [1.3, 1.6] {
        b.cube([a - 0.05, y, -0.11], [e + 0.05, y + 0.018, 0.11], metal(STEEL));
        let mut x = a + 0.06;
        while x < e - 0.08 {
            let c = [[150.0, 90.0, 40.0], [70.0, 130.0, 180.0], [190.0, 210.0, 210.0], [80.0, 150.0, 90.0]][dice.below(4) as usize];
            let h = dice.range_f32(0.08, 0.19);
            b.drum([x, y + 0.018, 0.0], [x, y + 0.018 + h, 0.0], 0.042, of(Kind::Glass, c));
            b.drum([x, y + 0.018 + h, 0.0], [x, y + 0.05 + h, 0.0], 0.018, plain(BLACK));
            x += dice.range_f32(0.11, 0.24);
        }
    }
    // A microscope.
    let m = -half + 0.45;
    let iron = metal([206.0, 204.0, 196.0]);
    b.cube([m - 0.09, 0.93, 0.24], [m + 0.09, 0.96, 0.46], iron);
    b.limb([m, 0.95, 0.4], [m, 1.18, 0.43], 0.028, 0.022, iron);
    b.tube([m, 1.18, 0.43], [m, 1.26, 0.33], 0.022, iron);
    b.tube([m, 1.27, 0.34], [m, 1.08, 0.33], 0.032, metal(BLACK));
    b.tube([m, 1.27, 0.34], [m, 1.34, 0.4], 0.018, metal(BLACK));
    b.cube([m - 0.07, 1.03, 0.27], [m + 0.07, 1.045, 0.4], metal(BLACK));
    // A monitor with its keys, on the other side.
    let t = dice.range_f32(-0.3, 0.3);
    b.cube([t - 0.26, 1.02, -0.4], [t + 0.26, 1.35, -0.37], plain(BLACK));
    b.cube([t - 0.235, 1.04, -0.405], [t + 0.235, 1.33, -0.4], printed([44.0, 92.0, 112.0], [150.0, 220.0, 200.0], dice.below(99)));
    b.tube([t, 0.93, -0.37], [t, 1.05, -0.37], 0.02, metal(DARK));
    b.cube([t - 0.18, 0.93, -0.6], [t + 0.18, 0.955, -0.46], plain(DARK));
    // Flasks and a rack of tubes.
    for _ in 0..3 {
        let (x, z) = (dice.range_f32(-half + 0.8, half - 0.8), if dice.below(2) == 0 { 0.36 } else { -0.26 });
        let c = [[90.0, 200.0, 170.0], [200.0, 160.0, 60.0], [120.0, 160.0, 220.0]][dice.below(3) as usize];
        b.limb([x, 0.965, z], [x, 1.07, z], 0.06, 0.018, of(Kind::Glass, c));
        b.tube([x, 1.07, z], [x, 1.13, z], 0.017, of(Kind::Glass, GLASS));
    }
    let r = dice.range_f32(0.2, half - 0.8);
    b.cube([r, 0.96, 0.3], [r + 0.3, 0.975, 0.4], plain([150.0, 110.0, 70.0]));
    for k in 0..6 {
        let x = r + 0.03 + 0.048 * k as f32;
        b.tube([x, 0.94, 0.35], [x, 1.08, 0.35], 0.012, of(Kind::Glass, [[180.0, 60.0, 60.0], [70.0, 180.0, 120.0], GLASS][dice.below(3) as usize]));
    }
}

fn rack(dice: &mut Rng, b: &mut Build, wide: f32, open: bool) {
    let half = wide / 2.0;
    let frame = metal([42.0, 46.0, 54.0]);
    b.cube([-half, 0.06, -0.45], [half, 2.15, 0.42], frame);
    for x in [-half + 0.04, half - 0.1] {
        b.cube([x, 0.0, -0.4], [x + 0.06, 0.06, 0.4], metal(BLACK));
    }
    // Units one over another, each with its slots and little lamps.
    let mut y = 0.14;
    while y < 1.95 {
        let high = [0.09, 0.13, 0.18][dice.below(3) as usize];
        if dice.below(8) != 0 {
            b.cube([-half + 0.06, y, 0.42], [half - 0.06, y + high - 0.014, 0.432], metal([[70.0, 76.0, 86.0], [96.0, 100.0, 108.0], [58.0, 62.0, 72.0]][dice.below(3) as usize]));
            for k in 0..4 {
                let x = -half + 0.13 + 0.08 * k as f32;
                b.cube([x, y + 0.02, 0.432], [x + 0.05, y + high - 0.035, 0.436], plain(BLACK));
            }
            for k in 0..1 + dice.below(3) {
                let c = [[90.0, 240.0, 130.0], [80.0, 170.0, 255.0], [250.0, 170.0, 40.0]][dice.below(3) as usize];
                b.ball([half - 0.12 - 0.04 * k as f32, y + high / 2.0, 0.436], 0.011, plain(c));
            }
        }
        y += high;
    }
    // Cables out of the front of some, down to the floor.
    for _ in 0..if open { 7 } else { 2 } {
        let (x, up) = (dice.range_f32(-half + 0.1, half - 0.1), dice.range_f32(0.5, 1.8));
        let c = [BLACK, [40.0, 90.0, 190.0], [200.0, 170.0, 40.0], [170.0, 50.0, 40.0]][dice.below(4) as usize];
        let knee = [x + dice.range_f32(-0.15, 0.15), up * dice.range_f32(0.2, 0.6), 0.48];
        b.tube([x, up, 0.43], knee, 0.008, of(Kind::Rubber, c));
        b.tube(knee, [knee[0] + dice.range_f32(-0.1, 0.1), 0.02, 0.5], 0.008, of(Kind::Rubber, c));
    }
    // The door: a frame with bars, shut before the units or swung open.
    let door = metal([88.0, 96.0, 108.0]);
    if open {
        let (hinge, tip) = (-half, -half + 0.12);
        let out = 0.43 + (wide - 0.06).min(0.9);
        for y in [0.1, 1.1, 2.1] {
            b.tube([hinge, y, 0.44], [tip, y, out], 0.018, door);
        }
        b.tube([hinge, 0.1, 0.44], [hinge, 2.1, 0.44], 0.018, door);
        b.tube([tip, 0.1, out], [tip, 2.1, out], 0.018, door);
    } else {
        for x in [-half + 0.025, half - 0.025] {
            b.tube([x, 0.1, 0.45], [x, 2.1, 0.45], 0.018, door);
        }
        b.cube([half - 0.11, 1.0, 0.445], [half - 0.07, 1.16, 0.47], metal(STEEL));
    }
    b.cube([-0.12, 2.0, 0.42], [0.12, 2.09, 0.436], printed(WHITE, [40.0, 40.0, 46.0], dice.below(99)));
}

fn bottles(dice: &mut Rng, b: &mut Build, many: u32) {
    for i in 0..many {
        let x = (i as f32 - (many - 1) as f32 / 2.0) * 0.28;
        let c = [[170.0, 52.0, 44.0], [50.0, 120.0, 90.0], [150.0, 154.0, 160.0], [48.0, 90.0, 150.0]][dice.below(4) as usize];
        let paint = metal(c);
        b.drum([x, 0.0, 0.0], [x, 1.24, 0.0], 0.115, paint);
        b.limb([x, 1.24, 0.0], [x, 1.34, 0.0], 0.115, 0.045, paint);
        b.drum([x, 1.34, 0.0], [x, 1.4, 0.0], 0.032, metal(DARK));
        b.tube([x - 0.06, 1.41, 0.0], [x + 0.06, 1.41, 0.0], 0.012, metal([190.0, 150.0, 70.0]));
        b.drum([x, 1.41, 0.0], [x, 1.47, 0.0], 0.026, metal(BLACK));
        b.drum([x, 0.75, 0.0], [x, 0.92, 0.0], 0.118, printed(WHITE, [60.0, 40.0, 40.0], i));
    }
    // A chain holds them to their post.
    let end = many as f32 * 0.14 + 0.03;
    for x in [-end, end] {
        b.tube([x, 0.0, -0.1], [x, 1.05, -0.1], 0.02, metal(DARK));
    }
    let links = (end * 2.0 / 0.07) as u32;
    for k in 0..links {
        let at = |k: u32| { let t = k as f32 / links as f32; [-end + 2.0 * end * t, 1.02 - 0.24 * t * (1.0 - t), 0.125] };
        b.tube(at(k), at(k + 1), 0.009, metal([160.0, 164.0, 170.0]));
    }
}

fn chair(b: &mut Build, tipped: bool) {
    let (black, cloth) = (metal(BLACK), of(Kind::Cloth, [54.0, 66.0, 86.0]));
    // Where a point of it standing lies when it is on its back.
    let at = |[x, y, z]: V| if tipped { [x, 0.05 + z + 0.24, y - 0.4] } else { [x, y, z] };
    for k in 0..5 {
        let a = k as f32 * std::f32::consts::TAU / 5.0;
        let tip = [0.28 * a.cos(), 0.06, 0.28 * a.sin()];
        b.tube(at([0.0, 0.1, 0.0]), at(tip), 0.022, black);
        b.ball(at([tip[0], 0.035, tip[2]]), 0.032, plain(BLACK));
    }
    b.tube(at([0.0, 0.1, 0.0]), at([0.0, 0.43, 0.0]), 0.03, metal(STEEL));
    for x in [-0.12, 0.0, 0.12] {
        b.limb(at([x, 0.47, -0.17]), at([x, 0.47, 0.17]), 0.07, 0.07, cloth);
        b.limb(at([x, 0.66, 0.25]), at([x, 0.98, 0.28]), 0.065, 0.065, cloth);
    }
    b.tube(at([0.0, 0.45, 0.16]), at([0.0, 0.72, 0.25]), 0.018, black);
    for x in [-0.24, 0.24] {
        b.tube(at([x, 0.47, 0.06]), at([x, 0.66, 0.06]), 0.014, black);
        b.tube(at([x, 0.67, -0.1]), at([x, 0.67, 0.16]), 0.022, plain(BLACK));
    }
}

fn trolley(dice: &mut Rng, b: &mut Build) {
    let steel = metal(STEEL);
    b.cube([-0.65, 0.22, -0.36], [0.65, 0.27, 0.36], metal([70.0, 84.0, 112.0]));
    for (x, z) in [(-0.52, -0.28), (0.52, -0.28), (-0.52, 0.28), (0.52, 0.28)] {
        b.drum([x, 0.08, z - 0.03], [x, 0.08, z + 0.03], 0.08, of(Kind::Rubber, BLACK));
        b.tube([x, 0.08, z], [x, 0.22, z], 0.02, steel);
    }
    for z in [-0.32, 0.32] {
        b.tube([0.65, 0.25, z], [0.78, 1.05, z], 0.02, steel);
    }
    b.tube([0.78, 1.05, -0.32], [0.78, 1.05, 0.32], 0.026, plain(BLACK));
    let mut x = -0.6;
    while x < 0.3 {
        let (w, h) = (dice.range_f32(0.25, 0.55), dice.range_f32(0.2, 0.55));
        let c = CARD[dice.below(4) as usize];
        b.cube([x, 0.27, -0.3], [x + w, 0.27 + h, dice.range_f32(0.1, 0.31)], of(Kind::Canvas, c));
        if dice.below(2) == 0 {
            b.drum([x + w / 2.0, 0.27 + h, -0.08], [x + w / 2.0, 0.27 + h + 0.2, -0.08], 0.09, metal([150.0, 60.0, 46.0]));
        }
        x += w + 0.04;
    }
}
