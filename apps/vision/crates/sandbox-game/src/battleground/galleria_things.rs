//! What only Galleria has and is more than boxes, made as the things of outdoor_things.rs are: a hull of boxes that stops feet, looks and rounds, and true
//! solids about it that are only drawn. The escalators that stopped, the fittings and goods of the shops, their signs, the fountain, the planters gone dry, the
//! ducts under the ceilings. Measures are those of the thing: x along it, z towards its front, y up from its foot.

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, V};
use super::props::{metal, of, plain, Build};

type C = [f32; 3];
/// A box of a hull: from, to, paint.
type Hull = (V, V, C);

/// What a shop sells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trade {
    Shoes,
    Books,
    Chemist,
    Electronics,
    Clothes,
    Toys,
    Cafe,
    Sports,
}

#[derive(Clone, Copy, Debug)]
pub enum Fit {
    /// One side of a stopped escalator: it climbs along z.
    Escalator { rise: f32, run: f32, treads: f32 },
    /// A unit of shelves 1.8 m broad with what is left on it.
    Shelf { trade: Trade, seed: u32 },
    /// The same pulled over, its goods about it.
    Toppled { trade: Trade, seed: u32 },
    /// What lies on a floor of what was sold there.
    Strewn { trade: Trade, seed: u32 },
    ClothesRail { seed: u32 },
    Mannequin { dress: C },
    /// A checkout: counter, belt and till.
    Till,
    /// A cold counter so long.
    Cooler { long: f32, seed: u32 },
    /// The board with the sign of a trade, as it hangs over a front or from a ceiling (`rods` long, 0 for none).
    Sign { trade: Trade, board: C, rods: f32 },
    Planter { seed: u32 },
    Fountain,
    /// A square pillar in tiles with a painted band.
    Pillar { high: f32, band: C },
    /// A duct of sheet and two pipes under a ceiling, along x.
    Duct { long: f32 },
}

/// One of them, and the house and storey in whose light it stands.
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub fit: Fit,
    pub house: u32,
    pub storey: u32,
    /// It is seen from the storey above as well.
    pub climbs: bool,
}

const GOODS: [C; 7] = [[150.0, 64.0, 52.0], [58.0, 100.0, 128.0], [180.0, 148.0, 60.0], [86.0, 122.0, 78.0], [122.0, 84.0, 130.0], [190.0, 178.0, 152.0], [60.0, 62.0, 68.0]];
const STEEL: C = [150.0, 154.0, 158.0];
const DARK: C = [40.0, 42.0, 46.0];
const WHITE: C = [188.0, 186.0, 176.0];
const WOOD: C = [136.0, 102.0, 70.0];
const SKIN: C = [190.0, 172.0, 148.0];

fn goods(dice: &mut Rng) -> C {
    GOODS[dice.below(GOODS.len() as u32) as usize]
}

/// One article of a trade, standing at `at` on something, turned a little by chance.
fn article(b: &mut Build, dice: &mut Rng, trade: Trade, at: V) {
    let [x, y, z] = at;
    let c = goods(dice);
    match trade {
        Trade::Shoes => {
            for dx in [-0.06, 0.06] {
                b.limb([x + dx, y + 0.035, z - 0.09], [x + dx, y + 0.028, z + 0.09], 0.035, 0.028, plain(c));
                b.limb([x + dx, y + 0.07, z - 0.08], [x + dx, y + 0.05, z - 0.04], 0.03, 0.028, plain(c));
            }
        }
        Trade::Books => {
            let mut at = x - 0.16;
            for _ in 0..2 + dice.below(5) {
                let (thick, high) = (dice.range_f32(0.02, 0.05), dice.range_f32(0.18, 0.3));
                b.cube([at, y, z - 0.08], [at + thick, y + high, z + 0.08], plain(goods(dice)));
                at += thick + 0.004;
            }
        }
        Trade::Chemist => {
            for dx in [-0.1, 0.0, 0.1] {
                if dice.below(3) > 0 {
                    let high = dice.range_f32(0.1, 0.2);
                    let c = if dice.below(2) == 0 { WHITE } else { [70.0, 150.0, 110.0] };
                    b.drum([x + dx, y, z], [x + dx, y + high, z], 0.038, plain(c));
                    b.drum([x + dx, y + high, z], [x + dx, y + high + 0.035, z], 0.018, plain(DARK));
                }
            }
        }
        Trade::Electronics => {
            if dice.below(2) == 0 {
                b.cube([x - 0.2, y + 0.06, z - 0.015], [x + 0.2, y + 0.31, z + 0.015], metal(DARK));
                b.cube([x - 0.18, y + 0.08, z + 0.015], [x + 0.18, y + 0.29, z + 0.02], of(Kind::Glass, [52.0, 66.0, 84.0]));
                b.cube([x - 0.07, y, z - 0.06], [x + 0.07, y + 0.015, z + 0.06], metal(DARK));
                b.cube([x - 0.015, y, z - 0.015], [x + 0.015, y + 0.07, z + 0.015], metal(DARK));
            } else {
                b.cube([x - 0.15, y, z - 0.12], [x + 0.15, y + 0.2, z + 0.12], plain(c));
                b.cube([x - 0.1, y + 0.05, z + 0.12], [x + 0.1, y + 0.15, z + 0.125], plain(WHITE));
            }
        }
        Trade::Clothes => {
            // Folded, one on another.
            for n in 0..1 + dice.below(4) {
                let up = y + 0.045 * n as f32;
                b.cube([x - 0.17, up, z - 0.13], [x + 0.17, up + 0.04, z + 0.13], of(Kind::Cloth, goods(dice)));
            }
        }
        Trade::Toys => match dice.below(3) {
            0 => b.ball([x, y + 0.1, z], 0.1, plain(c)),
            1 => {
                // A bear.
                let fur = of(Kind::Cloth, [140.0, 104.0, 68.0]);
                b.ball([x, y + 0.09, z], 0.09, fur);
                b.ball([x, y + 0.23, z], 0.065, fur);
                for dx in [-0.045, 0.045] {
                    b.ball([x + dx, y + 0.29, z], 0.025, fur);
                    b.limb([x + dx, y + 0.08, z], [x + dx * 2.4, y + 0.02, z + 0.07], 0.035, 0.028, fur);
                }
            }
            _ => {
                b.cube([x - 0.1, y, z - 0.08], [x + 0.1, y + 0.16, z + 0.08], plain(c));
                b.cube([x - 0.05, y + 0.16, z - 0.05], [x + 0.05, y + 0.26, z + 0.05], plain(goods(dice)));
            }
        },
        Trade::Cafe => {
            for dx in [-0.09, 0.09] {
                if dice.below(2) == 0 {
                    b.drum([x + dx, y, z], [x + dx, y + 0.18, z], 0.055, of(Kind::Glass, [150.0, 120.0, 86.0]));
                    b.drum([x + dx, y + 0.18, z], [x + dx, y + 0.2, z], 0.058, metal(STEEL));
                } else {
                    b.drum([x + dx, y, z], [x + dx, y + 0.1, z], 0.04, plain(WHITE));
                    b.tube([x + dx + 0.04, y + 0.03, z], [x + dx + 0.065, y + 0.07, z], 0.008, plain(WHITE));
                }
            }
        }
        Trade::Sports => match dice.below(3) {
            0 => b.ball([x, y + 0.12, z], 0.12, plain(c)),
            1 => {
                b.tube([x - 0.18, y + 0.04, z], [x + 0.18, y + 0.04, z], 0.014, metal(STEEL));
                for dx in [-0.16, 0.16] {
                    b.drum([x + dx - 0.025, y + 0.07, z], [x + dx + 0.025, y + 0.07, z], 0.07, metal(DARK));
                }
            }
            _ => {
                b.cube([x - 0.16, y, z - 0.1], [x + 0.16, y + 0.12, z + 0.1], plain(c));
            }
        },
    }
}

/// The sign of a trade in white strokes on a board whose front lies at `z`, about its middle at height `y`.
fn emblem(b: &mut Build, trade: Trade, y: f32, z: f32) {
    let p = plain([226.0, 222.0, 206.0]);
    let at = |x: f32, dy: f32| [x, y + dy, z];
    let mut line = |a: (f32, f32), c: (f32, f32), r: f32| b.tube(at(a.0, a.1), at(c.0, c.1), r, p);
    match trade {
        Trade::Shoes => {
            line((-0.2, -0.1), (0.2, -0.1), 0.028);
            line((-0.2, -0.1), (-0.2, 0.12), 0.028);
            line((-0.2, 0.12), (-0.05, 0.12), 0.028);
            line((-0.05, 0.12), (0.03, -0.02), 0.028);
            line((0.03, -0.02), (0.2, -0.04), 0.028);
            line((0.2, -0.04), (0.2, -0.1), 0.028);
        }
        Trade::Books => {
            for s in [-1.0, 1.0] {
                line((0.0, -0.12), (s * 0.22, -0.08), 0.022);
                line((0.0, 0.1), (s * 0.22, 0.14), 0.022);
                line((s * 0.22, -0.08), (s * 0.22, 0.14), 0.022);
            }
            line((0.0, -0.12), (0.0, 0.1), 0.022);
        }
        Trade::Chemist => {
            line((-0.13, 0.0), (0.13, 0.0), 0.055);
            line((0.0, -0.13), (0.0, 0.13), 0.055);
        }
        Trade::Electronics => {
            for (a, c) in [((-0.22, -0.06), (0.22, -0.06)), ((-0.22, 0.14), (0.22, 0.14)), ((-0.22, -0.06), (-0.22, 0.14)), ((0.22, -0.06), (0.22, 0.14)), ((-0.1, -0.13), (0.1, -0.13)), ((0.0, -0.06), (0.0, -0.13))] {
                line(a, c, 0.022);
            }
        }
        Trade::Clothes => {
            for (a, c) in [((-0.1, 0.13), (-0.24, 0.03)), ((-0.24, 0.03), (-0.17, -0.03)), ((-0.17, -0.03), (-0.11, 0.01)), ((-0.11, 0.01), (-0.11, -0.14)), ((-0.11, -0.14), (0.11, -0.14)), ((0.11, -0.14), (0.11, 0.01)), ((0.11, 0.01), (0.17, -0.03)), ((0.17, -0.03), (0.24, 0.03)), ((0.24, 0.03), (0.1, 0.13)), ((-0.1, 0.13), (0.0, 0.08)), ((0.0, 0.08), (0.1, 0.13))] {
                line(a, c, 0.018);
            }
        }
        Trade::Toys => {
            line((0.0, -0.04), (0.0, -0.041), 0.11);
            line((0.0, 0.09), (0.0, 0.091), 0.07);
            line((-0.07, 0.15), (-0.07, 0.151), 0.035);
            line((0.07, 0.15), (0.07, 0.151), 0.035);
        }
        Trade::Cafe => {
            for (a, c) in [((-0.14, 0.04), (-0.1, -0.12)), ((-0.1, -0.12), (0.08, -0.12)), ((0.08, -0.12), (0.12, 0.04)), ((-0.14, 0.04), (0.12, 0.04)), ((0.11, 0.0), (0.19, -0.02)), ((0.19, -0.02), (0.1, -0.08)), ((-0.06, 0.08), (-0.03, 0.15)), ((0.04, 0.08), (0.07, 0.15))] {
                line(a, c, 0.022);
            }
        }
        Trade::Sports => {
            for k in 0..12 {
                let (a, c) = (k as f32 * std::f32::consts::TAU / 12.0, (k + 1) as f32 * std::f32::consts::TAU / 12.0);
                line((0.14 * a.cos(), 0.14 * a.sin()), (0.14 * c.cos(), 0.14 * c.sin()), 0.022);
            }
            line((-0.14, 0.0), (0.14, 0.0), 0.016);
        }
    }
}

impl Fit {
    pub(super) fn reach(&self) -> f32 {
        match self {
            Fit::Escalator { .. } | Fit::Fountain => 60.0,
            Fit::Pillar { .. } => 45.0,
            Fit::Sign { .. } | Fit::Till | Fit::Cooler { .. } | Fit::Planter { .. } | Fit::Duct { .. } => 34.0,
            Fit::Shelf { .. } | Fit::ClothesRail { .. } | Fit::Mannequin { .. } | Fit::Toppled { .. } => 28.0,
            Fit::Strewn { .. } => 20.0,
        }
    }

    pub(super) fn hull(&self) -> Vec<Hull> {
        match *self {
            // Steps of boxes under the sloping panel.
            Fit::Escalator { rise, run, .. } => (0..8).map(|n| {
                let (a, b) = (run * n as f32 / 8.0, run * (n + 1) as f32 / 8.0);
                ([-0.06, 0.0, a], [0.06, rise * n as f32 / 8.0 + 0.5, b], [110.0, 114.0, 118.0])
            }).collect(),
            Fit::Shelf { .. } => vec![([-0.88, 0.0, -0.2], [0.88, 1.86, -0.17], [92.0, 94.0, 96.0]), ([-0.86, 0.01, -0.17], [0.86, 0.12, 0.17], [56.0, 58.0, 60.0])],
            Fit::Toppled { .. } => vec![([-0.86, 0.01, -0.28], [0.86, 0.3, 0.28], [82.0, 84.0, 86.0])],
            Fit::ClothesRail { .. } => vec![([-0.75, 0.75, -0.04], [0.75, 1.3, 0.04], [76.0, 70.0, 74.0])],
            Fit::Mannequin { .. } => vec![([-0.14, 0.01, -0.08], [0.14, 1.4, 0.08], [150.0, 136.0, 118.0])],
            Fit::Till => vec![([-1.03, 0.01, -0.33], [1.03, 0.84, 0.33], [96.0, 100.0, 104.0])],
            Fit::Cooler { long, .. } => vec![([-long / 2.0 + 0.03, 0.01, -0.5], [long / 2.0 - 0.03, 0.86, 0.47], [160.0, 162.0, 158.0])],
            Fit::Planter { .. } => vec![([-0.68, 0.01, -0.33], [0.68, 0.52, 0.33], [124.0, 108.0, 86.0])],
            Fit::Fountain => vec![
                ([-1.9, 0.0, -1.9], [1.9, 0.5, -1.65], [134.0, 120.0, 100.0]), ([-1.9, 0.0, 1.65], [1.9, 0.5, 1.9], [134.0, 120.0, 100.0]),
                ([-1.9, 0.0, -1.65], [-1.65, 0.5, 1.65], [134.0, 120.0, 100.0]), ([1.65, 0.0, -1.65], [1.9, 0.5, 1.65], [134.0, 120.0, 100.0]),
                ([-0.25, 0.0, -0.25], [0.25, 2.4, 0.25], [134.0, 120.0, 100.0]),
            ],
            Fit::Pillar { high, .. } => vec![([-0.24, 0.0, -0.24], [0.24, high, 0.24], [140.0, 142.0, 138.0])],
            Fit::Strewn { .. } | Fit::Sign { .. } | Fit::Duct { .. } => Vec::new(),
        }
    }

    pub(super) fn sketch(&self, b: &mut Build) {
        match *self {
            Fit::Escalator { rise, run, treads } => {
                // Across every step the dark grooves it was cut with.
                if treads > 0.0 {
                    for n in 0..11 {
                        let (z, y) = (run * n as f32 / 11.0, rise * (n + 1) as f32 / 11.0);
                        for k in 1..5 {
                            let at = z + 0.062 * k as f32;
                            b.cube([0.08, y, at], [0.08 + treads, y + 0.004, at + 0.018], metal([26.0, 27.0, 30.0]));
                        }
                    }
                }
                let slope = rise.hypot(run);
                let ways = [[1.0, 0.0, 0.0], [0.0, run / slope, -rise / slope], [0.0, rise / slope, run / slope]];
                // The panel of steel along the slope, on its skirt; the black band of rubber on top, round at both ends.
                b.leaning([0.0, rise / 2.0 + 0.4, run / 2.0], [0.07, 0.3, slope / 2.0], ways, plain([116.0, 122.0, 128.0]));
                b.leaning([0.0, rise / 2.0 + 0.12, run / 2.0], [0.085, 0.05, slope / 2.0], ways, metal(DARK));
                for n in 0..8 {
                    let (a, c) = (run * n as f32 / 8.0, run * (n + 1) as f32 / 8.0);
                    b.cube([-0.065, 0.0, a], [0.065, rise * n as f32 / 8.0 + 0.52, c], plain([92.0, 97.0, 102.0]));
                }
                let rubber = of(Kind::Rubber, [24.0, 24.0, 26.0]);
                let top = 0.4 + 0.3 * slope / run + 0.03;
                b.tube([0.0, top, -0.05], [0.0, rise + top, run + 0.05], 0.06, rubber);
                for (y, from, to) in [(top, -0.4, -0.05), (rise + top, run + 0.05, run + 0.4)] {
                    b.tube([0.0, y, from], [0.0, y, to], 0.06, rubber);
                    let end = if from < 0.0 { from } else { to };
                    b.tube([0.0, y, end], [0.0, y - 0.55, end], 0.06, rubber);
                    b.cube([-0.075, y - 0.95, end - 0.08], [0.075, y - 0.12, end + 0.08], metal(STEEL));
                }
            }
            Fit::Shelf { trade, seed } => {
                let mut dice = Rng::new(u64::from(seed) ^ 0x7368_656c);
                let frame = if trade == Trade::Chemist { metal(WHITE) } else if trade == Trade::Books { of(Kind::Wood, WOOD) } else { metal([96.0, 100.0, 104.0]) };
                b.cube([-0.9, 0.0, -0.22], [0.9, 1.9, -0.16], frame);
                b.cube([-0.88, 0.0, -0.18], [0.88, 0.13, 0.19], metal(DARK));
                for x in [-0.9, 0.86] {
                    b.cube([x, 0.0, -0.18], [x + 0.04, 1.9, 0.2], frame);
                }
                for up in [0.13, 0.58, 1.03, 1.48] {
                    b.cube([-0.88, up - 0.03, -0.17], [0.88, up, 0.2], frame);
                    b.cube([-0.88, up - 0.045, 0.2], [0.88, up + 0.005, 0.21], plain([170.0, 160.0, 110.0]));
                    let mut x = -0.68;
                    while x < 0.72 {
                        // Half of it was taken.
                        if dice.below(5) > 1 {
                            article(b, &mut dice, trade, [x, up, 0.02]);
                        }
                        x += 0.38;
                    }
                }
            }
            Fit::Toppled { trade, seed } => {
                let mut dice = Rng::new(u64::from(seed) ^ 0x746f_7070);
                let frame = metal([108.0, 112.0, 116.0]);
                for z in [-0.3, 0.26] {
                    b.cube([-0.9, 0.0, z], [0.9, 0.05, z + 0.04], frame);
                }
                for x in [-0.9, -0.45, 0.0, 0.45, 0.86] {
                    b.cube([x, 0.0, -0.3], [x + 0.04, 0.33, 0.3], frame);
                }
                b.leaning([0.0, 0.22, 0.05], [0.88, 0.015, 0.3], [[1.0, 0.0, 0.0], [0.0, 0.96, 0.28], [0.0, -0.28, 0.96]], frame);
                for _ in 0..7 {
                    let at = [dice.range_f32(-0.9, 0.9), 0.0, dice.range_f32(0.4, 0.9)];
                    article(b, &mut dice, trade, at);
                }
            }
            Fit::Strewn { trade, seed } => {
                let mut dice = Rng::new(u64::from(seed) ^ 0x7374_7265);
                for _ in 0..8 {
                    let at = [dice.range_f32(-1.1, 1.1), 0.0, dice.range_f32(-1.1, 1.1)];
                    article(b, &mut dice, trade, at);
                }
                for _ in 0..6 {
                    let (x, z) = (dice.range_f32(-1.3, 1.2), dice.range_f32(-1.3, 1.2));
                    b.cube([x, 0.0, z], [x + 0.2, 0.006, z + 0.28], plain(WHITE));
                }
            }
            Fit::ClothesRail { seed } => {
                let mut dice = Rng::new(u64::from(seed) ^ 0x636c_6f74);
                let steel = metal(STEEL);
                for x in [-0.8, 0.8] {
                    b.tube([x, 0.05, 0.0], [x, 1.5, 0.0], 0.022, steel);
                    b.tube([x, 0.05, -0.28], [x, 0.05, 0.28], 0.022, steel);
                }
                b.tube([-0.8, 1.5, 0.0], [0.8, 1.5, 0.0], 0.016, steel);
                let mut x = -0.72;
                while x < 0.74 {
                    if dice.below(4) > 0 {
                        let (c, low) = (of(Kind::Cloth, goods(&mut dice)), dice.range_f32(0.5, 0.85));
                        b.tube([x, 1.5, 0.0], [x, 1.42, 0.0], 0.006, steel);
                        for s in [-1.0, 1.0] {
                            b.tube([x, 1.42, 0.0], [x, 1.33, s * 0.21], 0.018, c);
                            b.limb([x, 1.31, s * 0.2], [x, 0.95, s * 0.26], 0.03, 0.022, c);
                        }
                        b.leaning([x, (1.36 + low) / 2.0, 0.0], [0.018, (1.36 - low) / 2.0, 0.16], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], c);
                    }
                    x += 0.13;
                }
            }
            Fit::Mannequin { dress } => {
                let (skin, cloth) = (of(Kind::Skin, SKIN), of(Kind::Cloth, dress));
                b.drum([0.0, 0.0, 0.0], [0.0, 0.03, 0.0], 0.22, metal(DARK));
                for s in [-1.0, 1.0] {
                    b.limb([s * 0.1, 0.05, 0.0], [s * 0.09, 0.9, 0.0], 0.04, 0.085, skin);
                    b.limb([s * 0.21, 1.4, 0.0], [s * 0.28, 1.1, 0.03], 0.045, 0.035, cloth);
                    b.limb([s * 0.28, 1.1, 0.03], [s * 0.31, 0.82, 0.1], 0.033, 0.025, skin);
                }
                b.limb([0.0, 0.88, 0.0], [0.0, 1.08, 0.0], 0.16, 0.11, cloth);
                b.limb([0.0, 1.08, 0.0], [0.0, 1.38, 0.0], 0.11, 0.17, cloth);
                b.tube([0.0, 1.4, 0.0], [0.0, 1.55, 0.0], 0.045, skin);
                b.ball([0.0, 1.64, 0.0], 0.11, skin);
            }
            Fit::Till => {
                let side = metal([104.0, 108.0, 112.0]);
                b.cube([-1.05, 0.0, -0.35], [1.05, 0.86, 0.35], side);
                b.cube([-1.05, 0.08, 0.35], [1.05, 0.2, 0.36], plain([170.0, 66.0, 52.0]));
                // The belt on its rollers, and the steel about it.
                b.cube([-1.0, 0.86, -0.24], [0.25, 0.875, 0.24], of(Kind::Rubber, [30.0, 30.0, 32.0]));
                for z in [-0.28, 0.25] {
                    b.cube([-1.05, 0.86, z], [1.05, 0.9, z + 0.03], metal(STEEL));
                }
                for x in [-1.0, 0.25] {
                    b.tube([x, 0.868, -0.24], [x, 0.868, 0.24], 0.022, metal(STEEL));
                }
                b.cube([0.45, 0.86, -0.18], [0.85, 0.96, 0.18], plain(DARK));
                b.tube([0.72, 0.96, -0.1], [0.72, 1.2, -0.1], 0.02, metal(DARK));
                b.leaning([0.72, 1.28, -0.1], [0.17, 0.11, 0.018], [[1.0, 0.0, 0.0], [0.0, 0.94, -0.34], [0.0, 0.34, 0.94]], plain(DARK));
                for k in 0..9 {
                    let (x, z) = (0.52 + 0.06 * (k % 3) as f32, 0.02 + 0.05 * (k / 3) as f32);
                    b.cube([x, 0.96, z], [x + 0.04, 0.972, z + 0.03], plain(WHITE));
                }
                b.tube([-1.15, 0.0, 0.35], [-1.15, 1.0, 0.35], 0.025, metal(STEEL));
                b.tube([-1.15, 1.0, 0.35], [-1.15, 1.0, -0.35], 0.025, metal(STEEL));
            }
            Fit::Cooler { long, seed } => {
                let mut dice = Rng::new(u64::from(seed) ^ 0x636f_6f6c);
                let (white, steel, half) = (plain(WHITE), metal(STEEL), long / 2.0);
                b.cube([-half, 0.0, -0.52], [half, 0.88, 0.49], white);
                b.cube([-half, 0.62, 0.49], [half, 0.72, 0.5], plain([80.0, 150.0, 172.0]));
                b.cube([-half, 0.02, 0.49], [half, 0.14, 0.5], metal(DARK));
                // The frame of the glass: bowed over the wares, and most of the panes gone.
                let mut x = -half + 0.03;
                while x <= half {
                    b.tube([x, 0.88, 0.47], [x, 1.18, 0.36], 0.014, steel);
                    b.tube([x, 1.18, 0.36], [x, 1.3, 0.02], 0.014, steel);
                    b.tube([x, 1.3, 0.02], [x, 0.88, -0.5], 0.014, steel);
                    x += (long - 0.06) / (long / 1.2).ceil();
                }
                b.tube([-half, 1.18, 0.36], [half, 1.18, 0.36], 0.016, steel);
                b.tube([-half, 1.3, 0.02], [half, 1.3, 0.02], 0.016, steel);
                let mut x = -half + 0.25;
                while x < half - 0.2 {
                    if dice.below(3) > 0 {
                        b.cube([x - 0.17, 0.88, -0.2], [x + 0.17, 0.91, 0.32], metal([170.0, 172.0, 170.0]));
                        for _ in 0..4 {
                            b.ball([x + dice.range_f32(-0.1, 0.1), 0.95, dice.range_f32(-0.1, 0.24)], 0.05, plain([96.0, 66.0, 50.0]));
                        }
                    }
                    x += 0.48;
                }
            }
            Fit::Sign { trade, board, rods } => {
                b.cube([-0.42, -0.23, -0.025], [0.42, 0.23, 0.025], plain(board));
                for y in [-0.25, 0.23] {
                    b.cube([-0.44, y, -0.035], [0.44, y + 0.02, 0.035], metal(STEEL));
                }
                emblem(b, trade, 0.0, 0.04);
                if rods > 0.0 {
                    emblem(b, trade, 0.0, -0.04);
                    for x in [-0.32, 0.32] {
                        b.tube([x, 0.24, 0.0], [x, 0.24 + rods, 0.0], 0.008, metal(DARK));
                    }
                }
            }
            Fit::Planter { seed } => {
                let mut dice = Rng::new(u64::from(seed) ^ 0x706c_616e);
                b.cube([-0.7, 0.0, -0.35], [0.7, 0.54, 0.35], plain([132.0, 114.0, 90.0]));
                b.cube([-0.74, 0.54, -0.39], [0.74, 0.6, 0.39], plain([104.0, 90.0, 72.0]));
                b.cube([-0.66, 0.6, -0.31], [0.66, 0.61, 0.31], plain([66.0, 52.0, 40.0]));
                for _ in 0..11 {
                    let from = [dice.range_f32(-0.55, 0.55), 0.6, dice.range_f32(-0.22, 0.22)];
                    let stem = [from[0] + dice.range_f32(-0.18, 0.18), 0.6 + dice.range_f32(0.25, 0.7), from[2] + dice.range_f32(-0.18, 0.18)];
                    let wood = plain([104.0, 82.0, 54.0]);
                    b.limb(from, stem, 0.012, 0.005, wood);
                    for _ in 0..3 {
                        let t = dice.range_f32(0.35, 0.95);
                        let at: V = std::array::from_fn(|k| from[k] + (stem[k] - from[k]) * t);
                        let tip = [at[0] + dice.range_f32(-0.14, 0.14), at[1] + dice.range_f32(0.0, 0.14), at[2] + dice.range_f32(-0.14, 0.14)];
                        b.limb(at, tip, 0.005, 0.002, wood);
                        b.ball(tip, 0.022, plain([128.0, 96.0, 48.0]));
                    }
                }
            }
            Fit::Fountain => {
                let (stone, dark, brass) = (plain([138.0, 124.0, 104.0]), plain([104.0, 94.0, 80.0]), metal([164.0, 132.0, 62.0]));
                for (a, c) in [([-1.95, -1.95], [1.95, -1.62]), ([-1.95, 1.62], [1.95, 1.95]), ([-1.95, -1.62], [-1.62, 1.62]), ([1.62, -1.62], [1.95, 1.62])] {
                    b.cube([a[0], 0.0, a[1]], [c[0], 0.5, c[1]], stone);
                    b.cube([a[0] - 0.04, 0.5, a[1] - 0.04], [c[0] + 0.04, 0.57, c[1] + 0.04], dark);
                }
                b.drum([0.0, 0.0, 0.0], [0.0, 1.1, 0.0], 0.36, stone);
                b.drum([0.0, 1.1, 0.0], [0.0, 1.24, 0.0], 1.0, dark);
                b.drum([0.0, 1.24, 0.0], [0.0, 2.1, 0.0], 0.24, stone);
                b.drum([0.0, 2.1, 0.0], [0.0, 2.2, 0.0], 0.62, dark);
                b.drum([0.0, 2.2, 0.0], [0.0, 2.6, 0.0], 0.1, brass);
                // Three bent blades of brass that once turned with the water.
                for k in 0..3 {
                    let (s, c) = (k as f32 * std::f32::consts::TAU / 3.0).sin_cos();
                    b.limb([0.0, 2.55, 0.0], [0.5 * s, 3.2, 0.5 * c], 0.07, 0.05, brass);
                    b.limb([0.5 * s, 3.2, 0.5 * c], [0.15 * c, 4.1, -0.15 * s], 0.05, 0.01, brass);
                }
                b.ball([0.0, 3.2, 0.0], 0.16, brass);
            }
            Fit::Pillar { high, band } => {
                b.cube([-0.26, 0.0, -0.26], [0.26, high, 0.26], plain([168.0, 170.0, 164.0]));
                b.cube([-0.3, 0.0, -0.3], [0.3, 0.14, 0.3], metal(DARK));
                let grout = plain([92.0, 90.0, 86.0]);
                let mut y = 0.34;
                while y < high - 0.05 {
                    b.cube([-0.263, y, -0.263], [0.263, y + 0.008, 0.263], grout);
                    y += 0.2;
                }
                for x in [-0.087, 0.087] {
                    b.cube([x, 0.14, -0.264], [x + 0.008, high, 0.264], grout);
                    b.cube([-0.264, 0.14, x], [0.264, high, x + 0.008], grout);
                }
                b.cube([-0.275, 1.9, -0.275], [0.275, 2.15, 0.275], plain(band));
            }
            Fit::Duct { long } => {
                let sheet = metal([138.0, 142.0, 144.0]);
                b.cube([0.0, 0.0, -0.22], [long, 0.3, 0.22], sheet);
                let mut x = 0.6;
                while x < long {
                    b.cube([x, -0.015, -0.235], [x + 0.04, 0.315, 0.235], metal([100.0, 104.0, 108.0]));
                    b.tube([x + 0.5, 0.3, -0.2], [x + 0.5, 0.5, -0.2], 0.008, metal(DARK));
                    b.tube([x + 0.5, 0.3, 0.2], [x + 0.5, 0.5, 0.2], 0.008, metal(DARK));
                    x += 1.2;
                }
                for (z, r, c) in [(0.4, 0.06, [128.0, 66.0, 48.0]), (0.56, 0.04, [72.0, 100.0, 116.0])] {
                    b.tube([0.0, 0.18, z], [long, 0.18, z], r, metal(c));
                }
            }
        }
    }
}
