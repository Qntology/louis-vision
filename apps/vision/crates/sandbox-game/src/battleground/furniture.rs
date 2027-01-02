//! What people live with stands in the houses: tables with chairs, desks, beds, sofas, shelves, wardrobes, a kitchen. Each thing is made of boxes as it would be
//! built: a table is a top on four legs, and one sees and shoots between them. Thin wood and cloth hide whom they hide and stop no round; a stove, a
//! refrigerator and a counter of brick do. Nothing stands in the way between the doors and the stairs, before a window or over a stair.

use std::collections::HashMap;

use sandbox_world::rng::Rng;

use super::figure::solid::V;
use super::houses::cloud;
use super::props::{Build, Prop};
use super::room_things::{self, Face};
use super::rooms::{House, Works, STOREY};
use super::world::{Block, Solid};

type C = [f32; 3];

/// What a box of it is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Stuff {
    Wood,
    Cloth,
    Steel,
    /// Doors of a wardrobe or a counter on the side that looks into the room.
    Doors,
    Books,
    Glass,
    Card,
    /// A side with relief of its own (room_things.rs).
    Face(Face),
}

/// A box of a thing: which house and storey it stands in, its make and its colour, and which way its front looks: 0 and 1 to less and more x, 2 and 3 of z.
#[derive(Clone, Copy, Debug)]
pub(super) struct Piece {
    pub house: u32,
    pub stuff: Stuff,
    pub c: C,
    pub front: u8,
    /// Rounds go through it.
    pub thin: bool,
}

impl Piece {
    /// What a round finds in it. Cupboards are boards about air, books are as good as a sand bag.
    pub(super) fn matter(&self) -> super::through_walls::Matter {
        use super::through_walls::Matter::{Full, Hollow};
        match self.stuff {
            _ if self.thin => Hollow(0.03),
            Stuff::Cloth => Full(0.35),
            Stuff::Card => Full(0.5),
            Stuff::Glass => Hollow(0.02),
            Stuff::Books => Full(4.5),
            Stuff::Steel => Hollow(0.3),
            Stuff::Wood | Stuff::Doors => Hollow(0.28),
            Stuff::Face(_) => Hollow(0.35),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Thing {
    Bed,
    Wardrobe,
    Shelf,
    Bookcase,
    Desk,
    Table,
    Sofa,
    Fridge,
    Cupboard,
    Boxes,
    Filing,
    Cabinet,
    Lockers,
    Dispenser,
    ToolCabinet,
    Workbench,
    OfficeDesk,
    Kitchen,
    Rack,
    Pallets,
    Sacks,
    Canisters,
    Bathtub,
    Basin,
    /// A wall of cupboards and shelves with a glass front, as a living room has.
    WallUnit,
    TvSet,
    /// From here on what stands free in the middle of a room.
    DeskPair,
    Lounge,
    RackRow,
    Engine,
    Cartons,
    BedTable,
    FreeBench,
    LowTable,
}

/// A box in the measure of its thing: from the left along the wall, from the wall into the room, and up.
pub(super) struct Part(pub [f32; 2], pub [f32; 2], pub [f32; 2], pub Stuff, pub C, pub bool);

const WOODS: [C; 5] = [[132.0, 92.0, 58.0], [98.0, 66.0, 44.0], [168.0, 130.0, 88.0], [84.0, 58.0, 46.0], [186.0, 178.0, 162.0]];
const CLOTHS: [C; 6] = [[92.0, 104.0, 122.0], [122.0, 78.0, 66.0], [112.0, 116.0, 92.0], [148.0, 134.0, 112.0], [74.0, 82.0, 78.0], [134.0, 112.0, 62.0]];
const WHITE: C = [204.0, 202.0, 194.0];
const DARK: C = [52.0, 54.0, 58.0];

impl Thing {
    /// How long it is along the wall and how deep, with the room that its doors and drawers ask.
    fn size(self) -> [f32; 2] {
        match self {
            Thing::Bed => [2.05, 0.98],
            Thing::Wardrobe => [1.15, 0.58],
            Thing::Shelf => [0.95, 0.32],
            Thing::Desk => [1.30, 1.15],
            Thing::Table => [1.45, 2.00],
            Thing::Sofa => [1.90, 0.88],
            Thing::Bookcase => [0.95, 0.34],
            Thing::Filing => [0.49, 0.86],
            Thing::Cabinet => [0.93, 0.86],
            Thing::Lockers => [0.93, 0.80],
            Thing::Dispenser => [0.39, 0.40],
            Thing::ToolCabinet => [0.78, 0.50],
            Thing::Workbench => [1.80, 0.80],
            Thing::OfficeDesk => [1.40, 1.20],
            Thing::Kitchen => [1.80, 0.62],
            Thing::Rack => [1.30, 0.47],
            Thing::Pallets => [1.22, 0.84],
            Thing::Sacks => [1.12, 0.60],
            Thing::Canisters => [0.93, 0.44],
            Thing::Bathtub => [1.73, 0.86],
            Thing::Basin => [1.25, 0.46],
            Thing::WallUnit => [2.20, 0.46],
            Thing::TvSet => [1.20, 0.44],
            Thing::LowTable => [1.90, 1.60],
            Thing::DeskPair => [1.40, 2.46],
            Thing::Lounge => [1.90, 2.84],
            Thing::RackRow => [2.64, 0.96],
            Thing::Engine => [1.54, 0.94],
            Thing::Cartons => [1.36, 1.56],
            Thing::BedTable => [2.05, 1.52],
            Thing::FreeBench => [1.80, 0.72],
            Thing::Fridge => [0.62, 0.62],
            Thing::Cupboard => [1.20, 0.42],
            Thing::Boxes => [1.00, 0.75],
        }
    }

    /// Its boxes, and what of it is only drawn, which goes into `sketch`.
    fn parts(self, dice: &mut Rng, sketch: &mut Build) -> Vec<Part> {
        use Stuff::{Books, Card, Cloth, Doors, Glass, Steel, Wood};
        let wood = WOODS[dice.below(5) as usize];
        let cloth = CLOTHS[dice.below(6) as usize];
        let dim = |c: C, k: f32| c.map(|v| v * k);
        let mut all = Vec::new();
        // A chair with its back to `back`: 1 towards the room, -1 towards the wall.
        let chair = |all: &mut Vec<Part>, x: f32, z: f32, back: f32, c: C| {
            for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let (x, z) = (x + sx * 0.19, z + sz * 0.19);
                let high = if sz == back { 0.90 } else { 0.43 };
                all.push(Part([x - 0.02, x + 0.02], [z - 0.02, z + 0.02], [0.0, high], Wood, c, true));
            }
            all.push(Part([x - 0.22, x + 0.22], [z - 0.22, z + 0.22], [0.43, 0.47], Wood, c, true));
            let z = z + back * 0.19;
            for up in [[0.58, 0.66], [0.74, 0.90]] {
                all.push(Part([x - 0.17, x + 0.17], [z - 0.012, z + 0.012], up, Wood, c, true));
            }
        };
        let legs = |all: &mut Vec<Part>, x: [f32; 2], z: [f32; 2], high: f32, w: f32, c: C| {
            for a in [x[0], x[1] - w] {
                for b in [z[0], z[1] - w] {
                    all.push(Part([a, a + w], [b, b + w], [0.0, high], Wood, c, true));
                }
            }
        };
        match self {
            Thing::Bed => {
                legs(&mut all, [0.0, 2.05], [0.02, 0.96], 0.16, 0.07, wood);
                all.push(Part([0.0, 2.05], [0.02, 0.96], [0.16, 0.32], Wood, wood, true));
                all.push(Part([0.0, 0.05], [0.02, 0.96], [0.32, 0.98], Wood, wood, true));
                all.push(Part([2.00, 2.05], [0.02, 0.96], [0.32, 0.55], Wood, wood, true));
                all.push(Part([0.05, 2.00], [0.05, 0.93], [0.32, 0.50], Cloth, [206.0, 200.0, 186.0], true));
                all.push(Part([0.10, 0.48], [0.20, 0.78], [0.50, 0.60], Cloth, WHITE, true));
                all.push(Part([0.62, 1.99], [0.03, 0.955], [0.36, 0.545], Cloth, cloth, true));
            }
            Thing::Wardrobe => {
                all.push(Part([0.03, 1.12], [0.03, 0.55], [0.0, 0.07], Wood, dim(wood, 0.6), true));
                all.push(Part([0.0, 1.15], [0.0, 0.56], [0.07, 1.96], Doors, wood, true));
                all.push(Part([-0.02, 1.17], [0.0, 0.58], [1.96, 2.02], Wood, dim(wood, 1.08), true));
            }
            Thing::Shelf => {
                all.push(Part([0.0, 0.95], [0.0, 0.02], [0.0, 1.85], Wood, dim(wood, 0.7), true));
                for x in [0.0, 0.925] {
                    all.push(Part([x, x + 0.025], [0.02, 0.32], [0.0, 1.85], Wood, wood, true));
                }
                for (k, y) in [0.06f32, 0.42, 0.78, 1.14, 1.50, 1.825].into_iter().enumerate() {
                    all.push(Part([0.025, 0.925], [0.02, 0.31], [y, y + 0.025], Wood, wood, true));
                    if k < 5 && dice.below(5) > 0 {
                        let (from, long) = (dice.range_f32(0.03, 0.30), dice.range_f32(0.30, 0.60));
                        all.push(Part([from, from + long], [0.05, 0.05 + dice.range_f32(0.15, 0.20)], [y + 0.025, y + 0.025 + dice.range_f32(0.20, 0.28)], if dice.below(4) == 0 { Card } else { Books }, if dice.below(2) == 0 { [156.0, 126.0, 92.0] } else { cloth }, true));
                    }
                }
            }
            Thing::Desk => {
                all.push(Part([0.0, 1.30], [0.0, 0.62], [0.72, 0.755], Wood, wood, true));
                all.push(Part([0.0, 0.03], [0.04, 0.58], [0.0, 0.72], Wood, wood, true));
                all.push(Part([0.88, 1.28], [0.04, 0.58], [0.0, 0.72], Doors, dim(wood, 0.92), true));
                all.push(Part([0.03, 0.88], [0.03, 0.05], [0.25, 0.72], Wood, dim(wood, 0.8), true));
                // A screen on its foot, and papers.
                all.push(Part([0.34, 0.56], [0.14, 0.30], [0.755, 0.77], Steel, DARK, true));
                all.push(Part([0.43, 0.47], [0.20, 0.23], [0.77, 0.88], Steel, DARK, true));
                all.push(Part([0.18, 0.72], [0.17, 0.20], [0.85, 1.18], Glass, [26.0, 29.0, 34.0], true));
                all.push(Part([0.90, 1.11], [0.20, 0.50], [0.755, 0.775], Card, WHITE, true));
                chair(&mut all, 0.46, 0.80, 1.0, dim(wood, 0.85));
            }
            Thing::Table => {
                let z = [0.58, 1.42];
                all.push(Part([0.0, 1.45], z, [0.72, 0.755], Wood, wood, true));
                all.push(Part([0.07, 1.38], [z[0] + 0.07, z[1] - 0.07], [0.64, 0.72], Wood, dim(wood, 0.85), true));
                legs(&mut all, [0.06, 1.39], [z[0] + 0.06, z[1] - 0.06], 0.64, 0.06, wood);
                for (x, at, back) in [(0.40, 0.42, -1.0), (1.05, 0.38, -1.0), (0.44, 1.60, 1.0), (1.03, 1.57, 1.0)] {
                    if dice.below(5) > 0 {
                        chair(&mut all, x, at, back, dim(wood, 0.9));
                    }
                }
                if dice.below(2) == 0 {
                    all.push(Part([0.62, 0.72], [0.96, 1.06], [0.755, 0.98], Glass, [58.0, 86.0, 62.0], true));
                }
                // Plates, mugs and what was left of a meal.
                for (x, at) in [(0.40, 0.74), (1.05, 0.74), (0.44, 1.26), (1.03, 1.26)] {
                    if dice.below(3) > 0 {
                        sketch.drum([x, 0.755, at], [x, 0.768, at], 0.105, super::props::plain([212.0, 208.0, 196.0]));
                        sketch.drum([x, 0.768, at], [x, 0.771, at], 0.07, super::props::plain([150.0, 122.0, 86.0]));
                    }
                    if dice.below(2) == 0 {
                        sketch.drum([x + 0.17, 0.755, at], [x + 0.17, 0.85, at], 0.038, super::props::plain([[170.0, 60.0, 48.0], [60.0, 96.0, 140.0], [206.0, 200.0, 184.0]][dice.below(3) as usize]));
                    }
                }
            }
            Thing::Sofa => {
                all.push(Part([0.03, 1.87], [0.05, 0.84], [0.0, 0.10], Wood, DARK, true));
                all.push(Part([0.0, 1.90], [0.02, 0.86], [0.10, 0.30], Cloth, dim(cloth, 0.9), true));
                all.push(Part([0.0, 1.90], [0.0, 0.24], [0.30, 0.84], Cloth, cloth, true));
                for x in [0.0, 1.72] {
                    all.push(Part([x, x + 0.18], [0.24, 0.87], [0.30, 0.60], Cloth, cloth, true));
                }
                for x in [0.19, 0.96] {
                    all.push(Part([x, x + 0.75], [0.24, 0.88], [0.30, 0.45], Cloth, dim(cloth, 1.08), true));
                }
            }
            Thing::WallUnit => {
                let c = WOODS[dice.below(4) as usize];
                all.push(Part([0.02, 2.18], [0.0, 0.42], [0.0, 0.08], Wood, DARK, true));
                // A tall cupboard at one end, drawers under the shelves, and a lower cupboard under glass at the other end.
                all.push(Part([0.0, 0.60], [0.0, 0.44], [0.08, 1.96], Doors, c, false));
                all.push(Part([0.60, 1.56], [0.0, 0.44], [0.08, 0.56], Doors, dim(c, 0.9), false));
                all.push(Part([1.56, 2.20], [0.0, 0.44], [0.08, 0.90], Doors, c, false));
                all.push(Part([0.60, 2.20], [0.0, 0.02], [0.56, 1.96], Wood, dim(c, 0.65), true));
                for y in [1.02, 1.48, 1.92] {
                    all.push(Part([0.60, 1.56], [0.02, 0.32], [y, y + 0.03], Wood, c, true));
                }
                for x in [1.56, 2.17] {
                    all.push(Part([x, x + 0.03], [0.02, 0.32], [0.90, 1.96], Wood, c, true));
                }
                all.push(Part([1.56, 2.20], [0.0, 0.34], [1.92, 1.96], Wood, dim(c, 1.1), true));
                all.push(Part([1.60, 2.16], [0.30, 0.312], [0.92, 1.90], Glass, [96.0, 116.0, 120.0], true));
                for y in [1.02, 1.48] {
                    let mut x = 0.64;
                    while x < 1.40 {
                        let long = dice.range_f32(0.08, 0.20);
                        if dice.below(3) != 0 {
                            all.push(Part([x, x + long], [0.06, 0.22], [y + 0.03, y + 0.03 + dice.range_f32(0.18, 0.34)], Books, CLOTHS[dice.below(6) as usize], true));
                        }
                        x += long + 0.02;
                    }
                }
                sketch.drum([1.86, 1.40, 0.16], [1.86, 1.62, 0.16], 0.07, room_things_glass());
            }
            Thing::TvSet => {
                let c = WOODS[dice.below(4) as usize];
                all.push(Part([0.0, 1.20], [0.0, 0.42], [0.06, 0.48], Doors, c, false));
                for x in [0.04, 1.10] {
                    all.push(Part([x, x + 0.06], [0.04, 0.38], [0.0, 0.06], Wood, DARK, true));
                }
                all.push(Part([0.54, 0.66], [0.14, 0.24], [0.48, 0.58], Steel, DARK, true));
                all.push(Part([0.17, 1.03], [0.15, 0.23], [0.58, 1.10], Glass, [34.0, 40.0, 48.0], true));
                all.push(Part([0.15, 1.05], [0.13, 0.15], [0.56, 1.12], Steel, DARK, true));
            }
            Thing::LowTable => {
                // A carpet with its border, and on it a low table with what was left there.
                let pile = [[116.0, 54.0, 46.0], [70.0, 82.0, 104.0], [120.0, 104.0, 74.0]][dice.below(3) as usize];
                let cloth = |k: f32| super::props::of(super::figure::solid::Kind::Cloth, dim(pile, k));
                sketch.cube([0.0, 0.0, 0.0], [1.90, 0.008, 1.60], cloth(0.7));
                sketch.cube([0.14, 0.008, 0.14], [1.76, 0.011, 1.46], cloth(1.0));
                let c = WOODS[dice.below(4) as usize];
                legs(&mut all, [0.45, 1.45], [0.52, 1.08], 0.38, 0.05, dim(c, 0.8));
                all.push(Part([0.42, 1.48], [0.50, 1.10], [0.38, 0.43], Wood, c, true));
                all.push(Part([0.62, 0.92], [0.62, 0.86], [0.43, 0.45], Card, WHITE, true));
                sketch.drum([1.22, 0.43, 0.90], [1.22, 0.54, 0.90], 0.04, super::props::plain([168.0, 60.0, 48.0]));
            }
            Thing::Filing => room_things::filing(dice, &mut all, sketch),
            Thing::Cabinet => room_things::document_cabinet(dice, &mut all, sketch),
            Thing::Lockers => room_things::lockers(dice, &mut all, sketch),
            Thing::Dispenser => room_things::dispenser(dice, &mut all, sketch),
            Thing::ToolCabinet => room_things::tool_cabinet(dice, &mut all, sketch),
            Thing::Workbench => room_things::workbench(dice, &mut all, sketch, true),
            Thing::FreeBench => room_things::workbench(dice, &mut all, sketch, false),
            Thing::OfficeDesk => {
                room_things::office_desk(dice, &mut all, sketch, cloth);
                if dice.below(3) > 0 {
                    let mut shelf = Build::new();
                    room_things::wall_shelf(dice, &mut shelf);
                    sketch.takes(shelf, [0.66, 1.52, 0.0], false);
                }
            }
            Thing::DeskPair => room_things::desk_pair(dice, &mut all, sketch, cloth),
            Thing::RackRow => room_things::rack_row(dice, &mut all, sketch),
            Thing::Engine => room_things::engine(dice, &mut all, sketch),
            Thing::Cartons => room_things::cartons(dice, &mut all, sketch),
            Thing::Lounge => {
                let sofa = Thing::Sofa.parts(dice, sketch);
                room_things::lounge(dice, &mut all, sketch, sofa, cloth);
            }
            Thing::BedTable => {
                let bed = Thing::Bed.parts(dice, sketch);
                room_things::bed_and_table(dice, &mut all, sketch, bed);
            }
            Thing::Kitchen => room_things::kitchen_row(dice, &mut all, sketch),
            Thing::Rack => room_things::rack(dice, &mut all, sketch),
            Thing::Pallets => room_things::pallets(dice, &mut all, sketch),
            Thing::Sacks => room_things::sacks(dice, &mut all, sketch),
            Thing::Canisters => room_things::canisters(dice, &mut all, sketch),
            Thing::Bathtub => room_things::bathtub(dice, &mut all, sketch),
            Thing::Basin => room_things::basin(dice, &mut all, sketch),
            Thing::Bookcase => {
                let c = WOODS[dice.below(4) as usize];
                all.push(Part([0.0, 0.95], [0.0, 0.02], [0.0, 2.0], Wood, dim(c, 0.65), true));
                for x in [0.0, 0.92] {
                    all.push(Part([x, x + 0.03], [0.02, 0.32], [0.0, 2.0], Wood, c, true));
                }
                all.push(Part([-0.015, 0.965], [0.0, 0.34], [2.0, 2.035], Wood, dim(c, 1.1), true));
                all.push(Part([0.03, 0.92], [0.02, 0.29], [0.0, 0.08], Wood, dim(c, 0.8), true));
                let half_empty = dice.below(5);
                for k in 0..5 {
                    let y = 0.08 + k as f32 * 0.39;
                    all.push(Part([0.03, 0.92], [0.02, 0.31], [y, y + 0.028], Wood, c, true));
                    let y = y + 0.028;
                    let mut x = 0.035;
                    while x < if k == half_empty { 0.45 } else { 0.82 } {
                        let long = dice.range_f32(0.10, 0.34).min(0.915 - x);
                        let cover = CLOTHS[dice.below(6) as usize];
                        match dice.below(6) {
                            // A few lie on one another.
                            0 => {
                                let mut up = y;
                                for n in 0..2 + dice.below(3) {
                                    let high = dice.range_f32(0.025, 0.05);
                                    let (a, b) = (x + 0.005 * n as f32, x + dice.range_f32(0.15, 0.22));
                                    all.push(Part([a, b.min(0.915)], [0.07, 0.26], [up, up + high], Cloth, CLOTHS[dice.below(6) as usize], true));
                                    up += high;
                                }
                                x += 0.24;
                            }
                            1 => x += dice.range_f32(0.06, 0.16),
                            _ => {
                                all.push(Part([x, x + long], [0.06, 0.06 + dice.range_f32(0.15, 0.22)], [y, y + dice.range_f32(0.20, 0.34)], Books, cover, true));
                                x += long + 0.004;
                            }
                        }
                    }
                }
                // Things on the top of it.
                if dice.below(2) == 0 {
                    sketch.limb([0.25, 2.06, 0.16], [0.25, 2.24, 0.16], 0.07, 0.035, room_things_glass());
                }
                if dice.below(2) == 0 {
                    all.push(Part([0.50, 0.84], [0.05, 0.30], [2.035, 2.22], Card, [158.0, 126.0, 88.0], true));
                }
            }
            Thing::Fridge => {
                all.push(Part([0.0, 0.62], [0.02, 0.62], [0.02, 1.72], Doors, [198.0, 200.0, 200.0], false));
                sketch.tube([0.06, 1.18, 0.645], [0.06, 1.55, 0.645], 0.012, super::props::metal([176.0, 178.0, 180.0]));
                sketch.tube([0.06, 0.72, 0.645], [0.06, 1.02, 0.645], 0.012, super::props::metal([176.0, 178.0, 180.0]));
            }
            Thing::Cupboard => {
                legs(&mut all, [0.02, 1.18], [0.02, 0.40], 0.14, 0.05, dim(wood, 0.8));
                all.push(Part([0.0, 1.20], [0.0, 0.41], [0.14, 0.82], Doors, wood, true));
                all.push(Part([-0.01, 1.21], [0.0, 0.42], [0.82, 0.85], Wood, dim(wood, 1.06), true));
                all.push(Part([0.30, 0.52], [0.12, 0.28], [0.85, 1.05], Card, cloth, true));
            }
            Thing::Boxes => {
                all.push(Part([0.0, 0.52], [0.05, 0.50], [0.0, 0.38], Card, [158.0, 126.0, 88.0], true));
                all.push(Part([0.56, 0.98], [0.10, 0.44], [0.0, 0.30], Card, [146.0, 116.0, 82.0], true));
                all.push(Part([0.08, 0.50], [0.10, 0.44], [0.38, 0.66], Card, [166.0, 134.0, 94.0], true));
            }
        }
        all
    }
}

fn room_things_glass() -> super::figure::solid::Paint {
    super::props::of(super::figure::solid::Kind::Glass, [86.0, 120.0, 96.0])
}

/// What a room is used for: what stands in it belongs together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Use {
    Living,
    Bedroom,
    Kitchen,
    Office,
    Workshop,
    Store,
    Bath,
}

fn use_of(dice: &mut Rng, storey: u32, works: bool) -> Use {
    use Use::{Bath, Bedroom, Kitchen, Living, Office, Store, Workshop};
    if works {
        // Nobody lives there: desks, files, tools and what has been delivered.
        return [Office, Store, Workshop][dice.below(3) as usize];
    }
    if storey == 0 {
        [Living, Kitchen, Kitchen, Living, Office, Workshop, Store][dice.below(7) as usize]
    } else {
        [Bedroom, Bedroom, Bedroom, Office, Bath, Store, Living][dice.below(7) as usize]
    }
}

impl Use {
    /// What has to be there first, and what may fill the walls after that.
    fn wants(self) -> (&'static [Thing], &'static [Thing]) {
        use Thing::*;
        match self {
            Use::Living => (&[Sofa, TvSet, WallUnit, Bookcase], &[Cupboard, Shelf, Bookcase, Cupboard, Desk, Boxes]),
            Use::Bedroom => (&[Bed, Wardrobe], &[Bed, Cupboard, Desk, Wardrobe, Bookcase, Shelf, Boxes]),
            Use::Kitchen => (&[Kitchen, Fridge, Table], &[Dispenser, Cupboard, Shelf, Sacks, Cupboard, Canisters, Boxes]),
            Use::Office => (&[OfficeDesk, Filing, Cabinet], &[Filing, Filing, OfficeDesk, Dispenser, Bookcase, Cabinet, Lockers, Shelf, Boxes]),
            Use::Workshop => (&[Workbench, ToolCabinet, Rack], &[Lockers, Canisters, Rack, Pallets, Cabinet, ToolCabinet, Sacks, Boxes]),
            Use::Store => (&[Rack, Rack, Pallets], &[Rack, Boxes, Sacks, Canisters, Rack, Pallets, Lockers, Cabinet, Boxes]),
            Use::Bath => (&[Bathtub, Basin], &[Lockers, Cupboard, Shelf, Boxes, Wardrobe]),
        }
    }

    /// What stands free in the middle: the groups it asks for, and what may fill what is left.
    fn middle(self) -> (&'static [Thing], &'static [Thing]) {
        use Thing::*;
        match self {
            Use::Living => (&[LowTable], &[Table, Cartons, Boxes]),
            Use::Bedroom => (&[BedTable, BedTable], &[BedTable, Cartons, Lounge, Table, Boxes]),
            Use::Kitchen => (&[Table, Table], &[Cartons, Table, Pallets, Sacks, Boxes]),
            Use::Office => (&[DeskPair, DeskPair], &[DeskPair, Cartons, Table, DeskPair, Boxes]),
            Use::Workshop => (&[FreeBench, Engine, RackRow], &[Engine, FreeBench, Pallets, Cartons, Canisters, RackRow]),
            Use::Store => (&[RackRow, RackRow, Pallets], &[RackRow, Cartons, Pallets, Sacks, Cartons, Boxes]),
            Use::Bath => (&[Cartons], &[Boxes, Cartons, Sacks]),
        }
    }
}

impl Thing {
    /// So many of it may stand in one room.
    fn most(self) -> u32 {
        use Thing::*;
        match self {
            Kitchen | Fridge | Dispenser | Workbench | Bathtub | Basin | WallUnit | TvSet | LowTable => 1,
            Table | Sofa | ToolCabinet | Lockers | Desk | Wardrobe | Sacks | Pallets => 2,
            Rack | Filing => 7,
            _ => 4,
        }
    }
}

/// What stands on a floor and keeps the light from it: the corners of the thing, and how much.
pub(super) type Shade = ([f32; 2], [f32; 2], f32);

/// How light the floor is at a place beside and under furniture.
pub(super) fn shaded(all: &[Shade], p: [f32; 2]) -> f32 {
    all.iter().map(|(lo, hi, much)| {
        let off = (p[0] - p[0].clamp(lo[0], hi[0])).hypot(p[1] - p[1].clamp(lo[1], hi[1]));
        1.0 - much * (1.0 - off / 0.34).clamp(0.0, 1.0).powi(2)
    }).product()
}

/// The tables that a works has by its plan, as they are built: a top on legs, drawers, and a screen where somebody writes. Nothing stands out of the box that
/// the plan gave them, so every way through the works stays as it is.
pub(super) fn dresses(seed: u64, houses: &[House], blocks: &mut Vec<Block>, paint: &HashMap<u32, C>, of: C) -> (HashMap<u32, Piece>, HashMap<(u32, u32), Vec<Shade>>) {
    let mut dice = Rng::new(seed ^ 0x6465_736b);
    let (mut pieces, mut shades) = (HashMap::new(), HashMap::<(u32, u32), Vec<Shade>>::new());
    let mut all: Vec<u32> = paint.iter().filter(|(_, c)| **c == of).map(|(i, _)| *i).collect();
    all.sort_unstable();
    for i in all {
        let b = blocks[i as usize];
        let mid = [(b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0];
        let inside = |h: &&House| mid[0] > h.lo[0] && mid[0] < h.hi[0] && mid[1] > h.lo[1] && mid[1] < h.hi[1] && b.y[0] > h.floor - 0.5;
        let Some((n, _)) = houses.iter().enumerate().filter(|(_, h)| inside(h)).min_by(|(_, p), (_, q)| (b.y[0] - p.floor).abs().total_cmp(&(b.y[0] - q.floor).abs()).then(((p.hi[0] - p.lo[0]) * (p.hi[1] - p.lo[1])).total_cmp(&((q.hi[0] - q.lo[0]) * (q.hi[1] - q.lo[1]))))) else { continue };
        let k = usize::from(b.hi[1] - b.lo[1] > b.hi[0] - b.lo[0]);
        let (long, deep, high) = (b.hi[k] - b.lo[k], b.hi[1 - k] - b.lo[1 - k], b.y[1] - b.y[0]);
        let (wood, writes) = (WOODS[dice.below(5) as usize], dice.below(3) > 0);
        let dim = |c: C, by: f32| c.map(|v| v * by);
        let mut parts = vec![Part([0.0, long], [0.0, deep], [high - 0.04, high], Stuff::Wood, wood, true)];
        for x in [0.03, long - 0.08] {
            for z in [0.03, deep - 0.08] {
                parts.push(Part([x, x + 0.05], [z, z + 0.05], [0.0, high - 0.04], Stuff::Steel, DARK, true));
            }
        }
        if writes {
            parts.push(Part([long - 0.52, long - 0.10], [0.04, deep - 0.06], [0.08, high - 0.05], Stuff::Doors, dim(wood, 0.9), true));
            parts.push(Part([0.50, 0.72], [0.14, 0.30], [high, high + 0.015], Stuff::Steel, DARK, true));
            parts.push(Part([0.59, 0.63], [0.20, 0.23], [high, high + 0.12], Stuff::Steel, DARK, true));
            parts.push(Part([0.34, 0.88], [0.17, 0.20], [high + 0.09, high + 0.42], Stuff::Glass, [26.0, 29.0, 34.0], true));
            parts.push(Part([1.05, 1.26], [0.25, 0.55], [high, high + 0.02], Stuff::Card, WHITE, true));
        } else {
            parts.push(Part([0.30, 0.62], [0.20, 0.45], [high, high + 0.22], Stuff::Card, [158.0, 126.0, 88.0], true));
            parts.push(Part([1.10, 1.18], [0.30, 0.38], [high, high + 0.11], Stuff::Steel, [156.0, 60.0, 48.0], true));
        }
        for (m, Part(x, z, y, stuff, c, thin)) in parts.into_iter().enumerate() {
            let (mut lo, mut hi) = ([0.0f32; 2], [0.0f32; 2]);
            (lo[k], hi[k], lo[1 - k], hi[1 - k]) = (b.lo[k] + x[0], b.lo[k] + x[1], b.lo[1 - k] + z[0], b.lo[1 - k] + z[1]);
            let it = Block { lo, hi, y: [b.y[0] + y[0], b.y[0] + y[1]], solid: Solid::Wall };
            let number = if m == 0 { blocks[i as usize] = it; i } else { blocks.push(it); blocks.len() as u32 - 1 };
            pieces.insert(number, Piece { house: n as u32, stuff, c, front: ((1 - k) * 2 + 1) as u8, thin });
        }
        shades.entry((n as u32, 0)).or_default().push((b.lo, b.hi, 0.4));
    }
    (pieces, shades)
}

/// How far a place is from the way between two others.
fn off_the_way(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let (d, v) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let t = ((d[0] * v[0] + d[1] * v[1]) / (d[0] * d[0] + d[1] * d[1]).max(1e-6)).clamp(0.0, 1.0);
    (v[0] - d[0] * t).hypot(v[1] - d[1] * t)
}

/// From the line of a wall to what stands before it; and what somebody needs who goes through a room.
const OFF_M: f32 = 0.14;
const WAY_M: f32 = 0.6;

/// The inner face of a wall, from the line of its house.
const FACE_M: f32 = 0.1;
/// So much of the free length of the walls of a room gets something.
const FILLED: f32 = 0.76;
/// Half the width of the way that stays clear between doors, windows and stairs, and the room left about what stands free.
const CLEAR_M: f32 = 0.62;
const ABOUT_M: f32 = 0.5;

/// What a storey leaves to stand things: its walls, its ways, and what is there already.
struct Room<'a> {
    home: &'a House,
    floor: f32,
    ways: Vec<([f32; 2], [f32; 2])>,
    /// The ways that what stands free keeps clear.
    clear: Vec<([f32; 2], [f32; 2])>,
    flights: Vec<([f32; 2], [f32; 2])>,
    windows: Vec<[f32; 2]>,
    doors: Vec<[f32; 2]>,
    stands: Vec<([f32; 2], [f32; 2])>,
    /// On a map of the raids: where one can walk, which nothing may cut in two.
    net: Option<super::room_net::Net>,
}

impl Room<'_> {
    /// From where to where along a wall something so long may begin. A side: 0 and 1 the low and the high wall across x, 2 and 3 across z.
    fn along(&self, side: usize, long: f32) -> (f32, f32) {
        let along = 1 - side / 2;
        (self.home.lo[along] + OFF_M + 0.03, self.home.hi[along] - OFF_M - 0.03 - long)
    }

    /// The ground that something would take before a wall, if it may stand there. `off`: how far it stands from the wall.
    fn fits(&self, side: usize, at: f32, [long, deep]: [f32; 2], high: f32, off: f32) -> Option<([f32; 2], [f32; 2])> {
        let (k, far) = (side / 2, side % 2 == 1);
        let along = 1 - k;
        let (from, to) = self.along(side, long);
        if at < from || at > to {
            return None;
        }
        let h = self.home;
        let (mut lo, mut hi) = ([0.0f32; 2], [0.0f32; 2]);
        (lo[along], hi[along]) = (at, at + long);
        (lo[k], hi[k]) = if far { (h.hi[k] - off - deep, h.hi[k] - off) } else { (h.lo[k] + off, h.lo[k] + off + deep) };
        if lo[k] < h.lo[k] + off - 1e-3 || hi[k] > h.hi[k] - off + 1e-3 {
            return None;
        }
        let gap = |p: [f32; 2]| (p[0] - p[0].clamp(lo[0], hi[0])).hypot(p[1] - p[1].clamp(lo[1], hi[1]));
        let taken = self.stands.iter().any(|(a, b)| a[0] < hi[0] + 0.04 && b[0] > lo[0] - 0.04 && a[1] < hi[1] + 0.04 && b[1] > lo[1] - 0.04);
        let spots = || (0..=6).flat_map(|i| (0..=4).map(move |j| (i as f32 / 6.0, j as f32 / 4.0))).map(|(u, v)| [lo[0] + (hi[0] - lo[0]) * u, lo[1] + (hi[1] - lo[1]) * v]);
        let shuts = self.doors.iter().any(|d| gap(*d) < 1.15)
            || self.windows.iter().any(|w| gap(*w) < if high > 0.95 { 0.85 } else { 0.65 })
            || spots().any(|p| self.ways.iter().any(|(a, b)| off_the_way(p, *a, *b) < WAY_M) || self.flights.iter().any(|(a, b)| off_the_way(p, *a, *b) < 0.95));
        (!taken && !shuts).then_some((lo, hi))
    }

    /// The same for what stands free: clear of the ways, which here go from door to door and stair and from every window to the nearest of them, and with
    /// room to go about it.
    fn fits_free(&self, lo: [f32; 2], hi: [f32; 2], high: f32) -> bool {
        let h = self.home;
        if (0..2).any(|k| lo[k] < h.lo[k] + OFF_M + 0.4 || hi[k] > h.hi[k] - OFF_M - 0.4) {
            return false;
        }
        if self.stands.iter().any(|(a, b)| a[0] < hi[0] + ABOUT_M && b[0] > lo[0] - ABOUT_M && a[1] < hi[1] + ABOUT_M && b[1] > lo[1] - ABOUT_M) {
            return false;
        }
        let gap = |p: [f32; 2]| (p[0] - p[0].clamp(lo[0], hi[0])).hypot(p[1] - p[1].clamp(lo[1], hi[1]));
        if self.doors.iter().any(|d| gap(*d) < 1.3) || self.windows.iter().any(|w| gap(*w) < if high > 0.95 { 1.0 } else { 0.7 }) {
            return false;
        }
        let n = [0, 1].map(|k| ((hi[k] - lo[k]) / 0.25).ceil().max(1.0) as u32);
        !(0..=n[0]).flat_map(|i| (0..=n[1]).map(move |j| (i, j))).any(|(i, j)| {
            let p = [lo[0] + (hi[0] - lo[0]) * i as f32 / n[0] as f32, lo[1] + (hi[1] - lo[1]) * j as f32 / n[1] as f32];
            self.clear.iter().any(|(a, b)| off_the_way(p, *a, *b) < CLEAR_M) || self.flights.iter().any(|(a, b)| off_the_way(p, *a, *b) < 1.1)
        })
    }

    /// How much of the walls could hold something low and narrow.
    fn free_length(&self) -> f32 {
        (0..4).map(|side| {
            let (from, to) = self.along(side, 0.25);
            (0..).map(|n| from + 0.25 * n as f32).take_while(|at| *at <= to).filter(|at| self.fits(side, *at, [0.25, 0.32], 0.8, OFF_M).is_some()).count() as f32 * 0.25
        }).sum()
    }
}

/// What is put into a room: its boxes, and with `detailed` what is drawn of it.
struct Furnishing<'a> {
    house: u32,
    storey: u32,
    detailed: bool,
    blocks: &'a mut Vec<Block>,
    pieces: &'a mut HashMap<u32, Piece>,
    props: &'a mut Vec<Prop>,
    shades: &'a mut HashMap<(u32, u32), Vec<Shade>>,
}

impl Furnishing<'_> {
    #[allow(clippy::too_many_arguments)]
    fn put(&mut self, room: &mut Room, thing: Thing, side: usize, lo: [f32; 2], hi: [f32; 2], parts: Vec<Part>, sketch: Build, turned: bool) {
        let (k, far) = (side / 2, side % 2 == 1);
        let along = 1 - k;
        let long = thing.size()[0];
        let floor = room.floor;
        if room.net.as_mut().is_some_and(|n| !n.leaves_the_ways(lo, hi)) {
            return;
        }
        for Part(x, z, y, stuff, c, thin) in parts {
            let x = if turned { [long - x[1], long - x[0]] } else { x };
            let (mut a, mut b) = ([0.0f32; 2], [0.0f32; 2]);
            (a[along], b[along]) = (lo[along] + x[0], lo[along] + x[1]);
            (a[k], b[k]) = if far { (hi[k] - z[1], hi[k] - z[0]) } else { (lo[k] + z[0], lo[k] + z[1]) };
            self.pieces.insert(self.blocks.len() as u32, Piece { house: self.house, stuff, c, front: (k * 2 + usize::from(!far)) as u8, thin });
            self.blocks.push(Block { lo: a, hi: b, y: [floor + y[0], floor + y[1]], solid: Solid::Wall });
        }
        if self.detailed && !sketch.is_empty() {
            let (mut origin, mut x, mut z) = ([0.0, floor, 0.0], [0.0f32; 3], [0.0f32; 3]);
            (origin[along * 2], origin[k * 2]) = (lo[along], if far { hi[k] } else { lo[k] });
            x[along * 2] = 1.0;
            z[k * 2] = if far { -1.0 } else { 1.0 };
            self.props.push(sketch.stands(origin, x, z, turned.then_some(long), self.house, self.storey, DETAIL_M));
        }
        let much = match thing { Thing::Table | Thing::Desk | Thing::OfficeDesk | Thing::Workbench | Thing::Rack => 0.34, _ => 0.62 };
        self.shades.entry((self.house, self.storey)).or_default().push((lo, hi, much));
        room.stands.push((lo, hi));
    }

    /// Fills the middle of a room: the groups of its use first, then more as long as anything finds a place.
    fn fills_the_middle(&mut self, room: &mut Room, dice: &mut Rng, of: Use) {
        let (first, then) = of.middle();
        let mut queue: Vec<Thing> = first.to_vec();
        for _ in 0..5 {
            let mut turn = then.to_vec();
            for i in (1..turn.len()).rev() {
                turn.swap(i, dice.below(i as u32 + 1) as usize);
            }
            queue.extend(turn);
        }
        let h = room.home;
        let area = (h.hi[0] - h.lo[0]) * (h.hi[1] - h.lo[1]);
        let mut most = (area / 9.0) as u32;
        for thing in queue {
            if most == 0 {
                break;
            }
            let mut sketch = Build::new();
            let mut of_it = Rng::new(u64::from(dice.below(u32::MAX)));
            let parts = thing.parts(&mut of_it, &mut sketch);
            let size = thing.size();
            let high = parts.iter().map(|p| p.2[1]).fold(0.0, f32::max);
            let place = (0..40).find_map(|_| {
                let side = dice.below(4) as usize;
                let along = 1 - side / 2;
                let mut wide = [0.0; 2];
                (wide[along], wide[1 - along]) = (size[0], size[1]);
                if (0..2).any(|k| h.hi[k] - h.lo[k] < wide[k] + 1.2) {
                    return None;
                }
                let lo = [0, 1].map(|k| dice.range_f32(h.lo[k] + 0.55, h.hi[k] - 0.55 - wide[k]));
                let hi = [lo[0] + wide[0], lo[1] + wide[1]];
                room.fits_free(lo, hi, high).then_some((side, lo, hi))
            });
            if let Some((side, lo, hi)) = place {
                self.put(room, thing, side, lo, hi, parts, sketch, false);
                most -= 1;
            }
        }
    }

    /// Furnishes a room by its use: what belongs there first, then along the walls until enough of them is taken.
    fn fills(&mut self, room: &mut Room, dice: &mut Rng, of: Use) {
        let (first, then) = of.wants();
        let mut queue: Vec<Thing> = first.to_vec();
        let mut rest: Vec<Thing> = then.to_vec();
        // Each turn through them in another order.
        for _ in 0..6 {
            for i in (1..rest.len()).rev() {
                rest.swap(i, dice.below(i as u32 + 1) as usize);
            }
            queue.extend_from_slice(&rest);
        }
        let mut stood: Vec<Thing> = Vec::new();
        let may = |stood: &[Thing], t: Thing| stood.iter().filter(|s| **s == t).count() < t.most() as usize;
        // A table stands off the wall: one sits on both sides of it. It looks for its place first.
        while let Some(n) = queue.iter().take(first.len()).position(|t| *t == Thing::Table) {
            queue.remove(n);
            let mut sketch = Build::new();
            let parts = Thing::Table.parts(dice, &mut sketch);
            let size = Thing::Table.size();
            let place = (0..24).find_map(|_| {
                let side = dice.below(4) as usize;
                let (from, to) = room.along(side, size[0]);
                (from < to).then(|| dice.range_f32(from, to)).and_then(|at| room.fits(side, at, size, 0.9, OFF_M + 0.25)).map(|(lo, hi)| (side, lo, hi))
            });
            if let Some((side, lo, hi)) = place {
                self.put(room, Thing::Table, side, lo, hi, parts, sketch, false);
                stood.push(Thing::Table);
            }
        }
        let want = room.free_length() * FILLED;
        let mut taken = 0.0;
        let begin = dice.below(4) as usize;
        for side in (0..4).map(|i| (begin + i) % 4) {
            let mut at = room.along(side, 0.0).0;
            let mut group = 0;
            while at < room.along(side, 0.35).1 && taken < want {
                let mut put = false;
                let mut n = 0;
                let mut asked = 0;
                // The next few that it wants, so that a narrow place gets what is narrow.
                while n < queue.len() && asked < 6 {
                    let thing = queue[n];
                    if thing == Thing::Table || !may(&stood, thing) {
                        n += 1;
                        continue;
                    }
                    asked += 1;
                    let mut sketch = Build::new();
                    let mut of_it = Rng::new(u64::from(dice.below(u32::MAX)));
                    let parts = thing.parts(&mut of_it, &mut sketch);
                    let size = thing.size();
                    let high = parts.iter().map(|p| p.2[1]).fold(0.0, f32::max);
                    // In a corner it stands in the corner.
                    let end = room.along(side, size[0]).1;
                    let here = if end - at < 0.35 && end >= at - 0.2 { end } else { at };
                    if let Some((lo, hi)) = room.fits(side, here, size, high, OFF_M) {
                        let turned = dice.below(2) == 1;
                        self.put(room, thing, side, lo, hi, parts, sketch, turned);
                        stood.push(thing);
                        queue.remove(n);
                        group += 1;
                        // Things of a group stand close, and a gap lies between two groups.
                        let gap = if group >= 3 { group = 0; dice.range_f32(0.4, 0.9) } else { dice.range_f32(0.05, 0.2) };
                        at = here + size[0] + gap;
                        taken += size[0] + 0.1;
                        put = true;
                        break;
                    }
                    n += 1;
                }
                if !put {
                    at += 0.15;
                }
            }
        }
    }
}

/// Puts furniture into the houses, after all else that has a number among the blocks, and with `detailed` what is only drawn: the round and aslant
/// parts of the things, and what hangs on the walls and lies on the floors. `lies`: where something lies on a floor already.
#[allow(clippy::type_complexity)]
pub(super) fn furnishes(seed: u64, houses: &[House], blocks: &mut Vec<Block>, lies: &[[f32; 3]], detailed: bool, told: &dyn Fn(usize, u32) -> Option<Option<Use>>) -> (HashMap<u32, Piece>, HashMap<(u32, u32), Vec<Shade>>, Vec<Prop>) {
    let mut dice = Rng::new(seed ^ 0x6675_726e);
    let (mut pieces, mut shades, mut props) = (HashMap::new(), HashMap::<(u32, u32), Vec<Shade>>::new(), Vec::new());
    // What stands in and about each house already: chests, steps, leaves of doors.
    let before = blocks.len();
    // No room is used as the one before it.
    let mut last = None;
    // Through the halls of a works one runs and fights; what stands there was put there by its plan.
    for (n, h) in houses.iter().enumerate().filter(|(_, h)| h.works != Works::Hall) {
        let near: Vec<Block> = blocks[..before].iter().filter(|b| b.lo[0] < h.hi[0] && b.hi[0] > h.lo[0] && b.lo[1] < h.hi[1] && b.hi[1] > h.lo[1]).copied().collect();
        for storey in 0..h.storeys {
            let floor = h.floor + storey as f32 * STOREY;
            // One goes from every door to every door, to the foot of the stairs up and from the head of those that came up.
            let mut ends: Vec<[f32; 2]> = h.openings.iter().filter(|o| !o.window && o.storey == storey).map(|o| [o.at[0], o.at[2]]).collect();
            let flat = |p: [f32; 3]| [p[0], p[2]];
            ends.extend(h.flight(storey).map(|f| flat(f.0)));
            ends.extend(storey.checked_sub(1).and_then(|s| h.flight(s)).map(|f| flat(f.1)));
            let middle = [(h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0];
            ends.push(middle);
            let mut room = Room {
                home: h,
                floor,
                ways: (0..ends.len()).flat_map(|i| (i + 1..ends.len()).map(move |j| (i, j))).map(|(i, j)| (ends[i], ends[j])).collect(),
                flights: [Some(storey), storey.checked_sub(1)].into_iter().flatten().filter_map(|s| h.flight(s)).map(|f| (flat(f.0), flat(f.1))).collect(),
                windows: h.openings.iter().filter(|o| o.window && o.storey == storey).map(|o| [o.at[0], o.at[2]]).collect(),
                doors: h.openings.iter().filter(|o| !o.window && o.storey == storey).map(|o| [o.at[0], o.at[2]]).collect(),
                clear: {
                    let flat = |p: [f32; 3]| [p[0], p[2]];
                    let doors: Vec<[f32; 2]> = h.openings.iter().filter(|o| !o.window && o.storey == storey).map(|o| flat(o.at)).collect();
                    let mut ends = doors.clone();
                    ends.extend(h.flight(storey).map(|f| flat(f.0)));
                    ends.extend(storey.checked_sub(1).and_then(|s| h.flight(s)).map(|f| flat(f.1)));
                    let mut clear: Vec<([f32; 2], [f32; 2])> = (0..ends.len()).flat_map(|i| (i + 1..ends.len()).map(move |j| (i, j))).map(|(i, j)| (ends[i], ends[j])).collect();
                    // From a door somebody comes towards the middle, and through a window towards the nearest door or stair.
                    clear.extend(doors.iter().map(|d| (*d, [d[0] + (middle[0] - d[0]) * 0.85, d[1] + (middle[1] - d[1]) * 0.85])));
                    for w in h.openings.iter().filter(|o| o.window && o.storey == storey && !o.is_well(h.floor)).map(|o| flat(o.at)) {
                        let far = |p: &[f32; 2]| (p[0] - w[0]).hypot(p[1] - w[1]);
                        clear.extend(ends.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map(|e| (w, *e)));
                    }
                    clear
                },
                stands: near.iter().filter(|b| !matches!(b.solid, Solid::Roof | Solid::Slope | Solid::Leaves) && b.y[1] > floor + 0.06 && b.y[0] < floor + 2.1).map(|b| (b.lo, b.hi)).collect(),
                net: told(n, storey).is_some().then(|| super::room_net::Net::of(h, floor, &near, lies)),
            };
            room.stands.extend(lies.iter().filter(|p| (p[1] - floor).abs() < 1.0).map(|p| ([p[0] - 0.25, p[2] - 0.25], [p[0] + 0.25, p[2] + 0.25])));
            let mut of = use_of(&mut dice, storey, h.works != Works::No);
            for _ in 0..4 {
                if last == Some(of) {
                    of = use_of(&mut dice, storey, h.works != Works::No);
                }
            }
            last = Some(of);
            // On a map of the raids its plan knows what each room is for, and where there is none: in the upper half of a high one nothing may stand.
            let Some(of) = told(n, storey).unwrap_or(Some(of)) else { continue };
            let mut into = Furnishing { house: n as u32, storey, detailed, blocks, pieces: &mut pieces, props: &mut props, shades: &mut shades };
            into.fills(&mut room, &mut dice, of);
            into.fills_the_middle(&mut room, &mut dice, of);
            if detailed {
                // With dice of its own: nothing that has a body stands elsewhere for it.
                let mut dice = Rng::new(seed ^ 0x6465_636f_72 ^ (n as u64) << 20 ^ u64::from(storey) << 40);
                decorates(&room, &near, &blocks[before..], &mut dice, of, n as u32, storey, &mut props);
            }
        }
    }
    (pieces, shades, props)
}

/// Farther off than this the round and aslant parts of furniture are not drawn, nor what hangs on walls or lies on floors.
const DETAIL_M: f32 = 22.0;
const WALL_M: f32 = 18.0;
const LITTER_M: f32 = 13.0;

/// What hangs on the walls of a room and lies on its floor. `near`: what stood there before the furniture; `stands`: the furniture.
#[allow(clippy::too_many_arguments)]
fn decorates(room: &Room, near: &[Block], stands: &[Block], dice: &mut Rng, of: Use, house: u32, storey: u32, props: &mut Vec<Prop>) {
    let (h, floor) = (room.home, room.floor);
    // A place on a wall: its side, how far along it from the low corner of the house, and the ways there.
    let place = |side: usize, along_at: f32, sketch: Build, reach: f32, props: &mut Vec<Prop>| {
        let (k, far) = (side / 2, side % 2 == 1);
        let along = 1 - k;
        let (mut origin, mut x, mut z): (V, V, V) = ([0.0, floor, 0.0], [0.0; 3], [0.0; 3]);
        (origin[along * 2], origin[k * 2]) = (along_at, if far { h.hi[k] - FACE_M } else { h.lo[k] + FACE_M });
        x[along * 2] = 1.0;
        z[k * 2] = if far { -1.0 } else { 1.0 };
        props.push(sketch.stands(origin, x, z, None, house, storey, reach));
    };
    let side_of = |p: [f32; 3]| (0..4).min_by(|a, b| { let off = |s: &usize| (p[(*s / 2) * 2] - if s % 2 == 1 { h.hi[s / 2] } else { h.lo[s / 2] }).abs(); off(a).total_cmp(&off(b)) }).unwrap_or(0);
    // Whether a flight runs along a stretch of a wall.
    let stair_by = |side: usize, from: f32, to: f32| {
        let (k, far) = (side / 2, side % 2 == 1);
        let along = 1 - k;
        let line = if far { h.hi[k] - 0.6 } else { h.lo[k] + 0.6 };
        room.flights.iter().any(|(a, b)| (a[k] - line).abs() < 0.9 && (b[k] - line).abs() < 0.9 && a[along].min(b[along]) < to && a[along].max(b[along]) > from)
    };
    // Whether nothing stands before a stretch of a wall between two heights, and no opening is in it.
    let bare = |side: usize, from: f32, to: f32, y: [f32; 2]| {
        let (k, far) = (side / 2, side % 2 == 1);
        let along = 1 - k;
        let strip = if far { [h.hi[k] - 0.55, h.hi[k]] } else { [h.lo[k], h.lo[k] + 0.55] };
        from > h.lo[along] + 0.15 && to < h.hi[along] - 0.15
            && !stair_by(side, from, to)
            && !h.openings.iter().any(|o| o.storey == storey && side_of(o.at) == side && o.at[along * 2] + 1.25 > from && o.at[along * 2] - 1.25 < to)
            && !near.iter().chain(stands).any(|b| b.solid != Solid::Roof && b.lo[along] < to && b.hi[along] > from && b.lo[k] < strip[1] && b.hi[k] > strip[0] && b.y[0] < floor + y[1] && b.y[1] > floor + y[0] && b.hi[k] - b.lo[k] > 0.005 && !(b.hi[k] - b.lo[k] < 0.25 && (b.lo[k] < h.lo[k] + FACE_M - 0.02 || b.hi[k] > h.hi[k] - FACE_M + 0.02)))
    };
    let somewhere = |dice: &mut Rng, wide: f32, y: [f32; 2]| (0..30).find_map(|_| {
        let side = dice.below(4) as usize;
        let along = 1 - side / 2;
        let at = dice.range_f32(h.lo[along] + 0.3, (h.hi[along] - 0.3 - wide).max(h.lo[along] + 0.31));
        bare(side, at, at + wide, y).then_some((side, at))
    });
    for o in h.openings.iter().filter(|o| o.storey == storey) {
        let side = side_of(o.at);
        let (k, along) = (side / 2, 1 - side / 2);
        let mid = o.at[along * 2];
        if o.window && !o.is_well(h.floor) {
            // As wide as the wall under it is.
            let sill = near.iter().find(|b| b.solid == Solid::Wall && (b.y[1] - floor - 1.0).abs() < 0.05 && b.lo[0] <= o.at[0] + 0.02 && b.hi[0] >= o.at[0] - 0.02 && b.lo[1] <= o.at[2] + 0.02 && b.hi[1] >= o.at[2] - 0.02);
            let Some(wide) = sill.map(|b| b.hi[along] - b.lo[along]).filter(|w| (1.0..3.0).contains(w)) else { continue };
            let from = mid - wide / 2.0;
            // Under it the radiator, where nothing stands there.
            let strip = if side % 2 == 1 { [h.hi[k] - 0.4, h.hi[k] - FACE_M - 0.02] } else { [h.lo[k] + FACE_M + 0.02, h.lo[k] + 0.4] };
            let taken = stands.iter().any(|b| b.y[0] < floor + 0.8 && b.y[1] > floor && b.lo[along] < mid + 0.7 && b.hi[along] > mid - 0.7 && b.lo[k] < strip[1] && b.hi[k] > strip[0]);
            if !taken && dice.below(5) > 0 {
                let long = (wide - 0.4).min(1.2);
                let mut sketch = Build::new();
                room_things::radiator(dice, &mut sketch, long);
                place(side, mid - long / 2.0, sketch, WALL_M, props);
            }
            let mut sketch = Build::new();
            match dice.below(3) {
                0 => room_things::curtains(dice, &mut sketch, wide),
                1 => room_things::blinds(dice, &mut sketch, wide),
                _ => continue,
            }
            place(side, from, sketch, 24.0, props);
        } else if !o.window {
            // The switch beside the door, on the side of it where the wall goes on.
            let beside = [mid + 1.28, mid - 1.28].into_iter().find(|at| *at > h.lo[along] + 0.2 && *at < h.hi[along] - 0.65);
            if let Some(at) = beside {
                let mut sketch = Build::new();
                room_things::switch(&mut sketch, STOREY - super::rooms::SLAB - 0.01);
                place(side, at, sketch, WALL_M, props);
            }
        }
    }
    if dice.below(3) > 0 {
        if let Some((side, at)) = somewhere(dice, 0.5, [0.1, 1.2]) {
            let mut sketch = Build::new();
            room_things::extinguisher(&mut sketch);
            place(side, at + 0.25, sketch, WALL_M, props);
        }
    }
    // Along every wall, over what is low: pictures, a calendar, a board, a shelf, a lamp, and now and then the clock.
    let mut clock = of != Use::Bath;
    for side in 0..4usize {
        let along = 1 - side / 2;
        let mut at = h.lo[along] + dice.range_f32(0.4, 1.4);
        while at < h.hi[along] - 0.8 {
            let what = dice.below(6);
            let (wide, y) = match what {
                0 => (0.9, [1.4, 2.15]),
                1 => (0.4, [1.35, 1.95]),
                2 => (1.1, [1.25, 2.0]),
                3 => (1.15, [1.5, 2.05]),
                4 => (0.35, [1.75, 2.25]),
                _ => (0.4, [1.95, 2.4]),
            };
            if what == 5 && !clock || !bare(side, at, at + wide, y) {
                at += 0.5;
                continue;
            }
            let mut drawn = Build::new();
            match what {
                0 => room_things::picture(dice, &mut drawn),
                1 => room_things::calendar(dice, &mut drawn),
                2 => room_things::notice_board(dice, &mut drawn),
                3 => room_things::wall_shelf(dice, &mut drawn),
                4 => room_things::wall_lamp(&mut drawn),
                _ => {
                    room_things::clock(dice, &mut drawn);
                    clock = false;
                }
            }
            // Where its own zero hangs on the wall.
            let (x, high) = match what { 3 => (wide / 2.0, 1.72), 4 => (wide / 2.0, 1.9), 5 => (wide / 2.0, 2.18), 2 => (0.05, 1.28), 1 => (0.03, 1.36), _ => (0.04, 1.45) };
            let mut sketch = Build::new();
            sketch.takes(drawn, [0.0, high, 0.0], false);
            place(side, at + x, sketch, WALL_M, props);
            at += wide + dice.range_f32(0.5, 1.8);
        }
        // Pipes or a cable duct under the ceiling.
        if dice.below(5) < 2 && !stair_by(side, h.lo[along], h.hi[along]) {
            let mut sketch = Build::new();
            room_things::pipes(dice, &mut sketch, h.hi[along] - h.lo[along] - 2.0 * FACE_M - 0.1, STOREY - super::rooms::SLAB);
            place(side, h.lo[along] + FACE_M + 0.05, sketch, DETAIL_M, props);
        }
    }
    // Bins along the walls.
    for _ in 0..match of { Use::Office | Use::Kitchen => 2, Use::Bath => 0, _ => 1 } {
        if let Some((side, at)) = somewhere(dice, 0.6, [0.0, 0.5]) {
            let mut sketch = Build::new();
            room_things::bin(dice, &mut sketch);
            place(side, at, sketch, WALL_M, props);
        }
    }
    // On the floor: anywhere but on the stairs.
    let flat = |dice: &mut Rng| (0..20).find_map(|_| {
        let p = [dice.range_f32(h.lo[0] + 0.8, h.hi[0] - 0.8), dice.range_f32(h.lo[1] + 0.8, h.hi[1] - 0.8)];
        (!room.flights.iter().any(|(a, b)| off_the_way(p, *a, *b) < 1.3)).then_some(p)
    });
    // No stretch of floor is left clean: something has fallen or was thrown down on every other step.
    let cells = [0, 1].map(|k| ((h.hi[k] - h.lo[k] - 2.1) / 1.45).max(1.0) as u32);
    for i in 0..cells[0] {
        for j in 0..cells[1] {
            let p = [0, 1].map(|k| h.lo[k] + 1.05 + (h.hi[k] - h.lo[k] - 2.1) * ([i, j][k] as f32 + dice.range_f32(0.05, 0.95)) / cells[k] as f32);
            let under = stands.iter().any(|b| b.y[0] < floor + 0.3 && b.y[1] > floor - 0.1 && b.lo[0] < p[0] && b.hi[0] > p[0] && b.lo[1] < p[1] && b.hi[1] > p[1]);
            if under || dice.below(8) == 0 || room.flights.iter().any(|(a, b)| off_the_way(p, *a, *b) < 1.3) {
                continue;
            }
            let mut sketch = Build::new();
            room_things::litter(dice, &mut sketch);
            props.push(sketch.done([p[0], floor + 0.001, p[1]], house, storey, LITTER_M));
        }
    }
    // Chairs that were knocked over.
    for _ in 0..dice.below(3) {
        if let Some(p) = flat(dice).filter(|p| !stands.iter().any(|b| b.lo[0] < p[0] + 0.6 && b.hi[0] > p[0] - 0.6 && b.lo[1] < p[1] + 0.6 && b.hi[1] > p[1] - 0.6)) {
            let mut sketch = Build::new();
            room_things::fallen_chair(dice, &mut sketch);
            props.push(sketch.done([p[0], floor, p[1]], house, storey, WALL_M));
        }
    }
}

/// The colour of a box at a place of one of its sides, or of its top. `s`, `v`: along it and up it, `long` and `high`: how large that side is.
pub(super) fn colour(p: &Piece, front: bool, top: bool, [s, long]: [f32; 2], [v, high]: [f32; 2], [ps, pv]: [f32; 2], number: u32) -> C {
    let times = |c: C, k: f32| c.map(|v| v * k);
    let mix = |a: C, b: C, k: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k.clamp(0.0, 1.0));
    let fine = ps.max(pv);
    let odd = number as f32 * 0.37;
    // How much of a dark line of this width is there.
    let line = |off: f32, wide: f32, p: f32| (1.0 - (off.abs() - wide).max(0.0) / p.max(0.0015)).clamp(0.0, 1.0) * (wide * 2.0 / (wide * 2.0).max(p)).min(1.0);
    let rim = s.min(long - s).min(v).min(high - v).max(0.0);
    // Edges are worn lighter, and where two boxes meet it is darker.
    let worn = |c: C| times(c, 1.0 + 0.16 * (1.0 - rim / 0.006).clamp(0.0, 1.0) * (0.006 / fine).min(1.0));
    let wood = |c: C| {
        // The grain runs along the longer side.
        let (a, b, pa, pb) = if long >= high { (s, v, ps, pv) } else { (v, s, pv, ps) };
        let bent = b + 0.012 * cloud(a / 0.5 + odd, b / 0.2, fine / 0.3);
        let grain = cloud(a / 0.42 + odd, bent / 0.013, (pa / 0.42).max(pb / 0.013));
        let broad = cloud(a / 1.3 - odd, bent / 0.09, (pa / 1.3).max(pb / 0.09));
        // Painted wood hides its grain.
        let much = if c[2] > 150.0 { 0.25 } else { 1.0 };
        times(c, (1.0 - much * (0.20 - 0.22 * grain)) * (1.0 - much * (0.14 - 0.28 * broad)))
    };
    match p.stuff {
        Stuff::Face(face) => room_things::paint(face, p.c, front, top, [s, long], [v, high], [ps, pv], number),
        Stuff::Wood => worn(wood(p.c)),
        Stuff::Cloth => {
            let weave = 0.5 + 0.5 * (s * std::f32::consts::TAU / 0.011).sin() * (v * std::f32::consts::TAU / 0.011).sin();
            let weave = 0.5 + (weave - 0.5) * (1.0 - fine / 0.005).clamp(0.0, 1.0);
            let folds = cloud(s / 0.31 + odd, v / 0.22, fine / 0.25);
            let c = times(p.c, (0.80 + 0.34 * folds) * (0.93 + 0.14 * weave));
            // A seam runs a finger's breadth from the edge.
            times(c, 1.0 - 0.28 * line(rim - 0.018, 0.002, fine))
        }
        Stuff::Steel => {
            let c = times(p.c, 0.92 + 0.16 * cloud(s / 0.4 + odd, v / 0.05, (ps / 0.4).max(pv / 0.05)));
            worn(c)
        }
        Stuff::Glass => {
            // What is before it stands in it, dark and aslant.
            let shine = (1.0 - ((s + v * 0.7) / (long + high * 0.7) - 0.38).abs() / 0.10).clamp(0.0, 1.0);
            mix(p.c, [150.0, 156.0, 160.0], 0.18 * shine + if rim < 0.012 { 0.16 } else { 0.0 })
        }
        Stuff::Card => {
            let c = times(p.c, 0.90 + 0.20 * cloud(s / 0.2 + odd, v / 0.2, fine / 0.2));
            // Tape along the middle of its lid.
            if high > 0.12 && (s - long / 2.0).abs() < 0.025 { mix(c, [196.0, 178.0, 140.0], 0.55) } else { times(c, 1.0 - 0.25 * line(rim, 0.003, fine)) }
        }
        Stuff::Books if front => {
            // Backs of books, each as wide and as dark as it is.
            let k = (s / 0.034 + 0.35 * (s * 41.0 + odd).sin()).floor();
            let of = |m: f32| ((k * m + odd * 7.13).sin() * 43758.547).fract().abs();
            const BACKS: [C; 6] = [[128.0, 46.0, 40.0], [48.0, 70.0, 96.0], [62.0, 88.0, 62.0], [170.0, 152.0, 116.0], [58.0, 52.0, 52.0], [150.0, 108.0, 52.0]];
            if v > high * (0.78 + 0.22 * of(12.989)) {
                return [30.0, 26.0, 22.0];
            }
            let c = times(BACKS[((of(78.233) * 6.0) as usize).min(5)], 0.8 + 0.4 * of(3.7));
            let label = (v / high - 0.62).abs() < 0.05;
            let edge = (s / 0.034 + 0.35 * (s * 41.0 + odd).sin()).fract();
            let c = if label { mix(c, [206.0, 184.0, 128.0], 0.6) } else { c };
            times(c, if edge < 0.10 { 0.45 } else { 1.0 })
        }
        Stuff::Books => times([186.0, 176.0, 152.0], 0.8 + 0.3 * cloud(s / 0.01, v / 0.15, fine / 0.01)),
        Stuff::Doors => {
            let pale = p.c[2] > 150.0;
            let c = if pale { times(p.c, 0.95 + 0.08 * cloud(s / 0.6 + odd, v / 0.6, fine / 0.6)) } else { wood(p.c) };
            if !front {
                return worn(c);
            }
            // A refrigerator has one door over another; a drawer block three drawers; all else doors side by side with frames.
            let (wide, tall, knob) = if long < 0.5 { (long, high / 3.0, [long / 2.0, high / 6.0]) } else if high > 1.2 && long < 0.8 { (long, high * 0.64, [0.06, high * 0.5]) } else {
                let n = (long / 0.5).round().max(1.0);
                (long / n, high, [0.0, if high > 1.2 { 1.0 } else { high - 0.12 }])
            };
            let (k, u) = ((s / wide).floor(), s.rem_euclid(wide));
            let w = v.rem_euclid(tall);
            let edge = u.min(wide - u).min(w).min((tall - w).min(high - v).max(0.0));
            let mut c = times(c, 1.0 - 0.65 * line(edge, 0.003, fine));
            if !pale && wide > 0.3 && tall > 0.5 {
                // The panel lies a little deeper than its frame.
                c = times(c, 1.0 - 0.30 * line(edge - 0.065, 0.004, fine));
                if edge > 0.07 { c = times(c, 0.93); }
            }
            let x = if knob[0] > 0.0 { knob[0] } else if k as i32 % 2 == 0 { wide - 0.045 } else { 0.045 };
            let (a, b) = ((u - x).abs(), (w - knob[1]).abs());
            let (hw, ht) = if long < 0.5 { (0.05, 0.008) } else { (0.008, 0.055) };
            if a < hw && b < ht { [186.0, 184.0, 178.0] } else if a < hw + 0.006 && w < knob[1] && b < ht + 0.02 { times(c, 0.6) } else { c }
        }
    }
}

impl super::world::Battle {
    /// What of the furniture is so near to a place.
    pub(super) fn touches_furniture(&self, at: [f32; 3], reach: f32) -> Option<Stuff> {
        let pieces = self.furniture().filter(|p| !p.is_empty())?;
        self.ids_around(at[0], at[2], reach).find_map(|i| {
            let (p, b) = (pieces.get(&i)?, &self.blocks[i as usize]);
            let off = [at[0] - at[0].clamp(b.lo[0], b.hi[0]), at[1] - at[1].clamp(b.y[0], b.y[1]), at[2] - at[2].clamp(b.lo[1], b.hi[1])];
            (off.iter().map(|v| v * v).sum::<f32>() < reach * reach).then_some(p.stuff)
        })
    }

    /// Who runs into a chair is heard: wood knocks on wood, as loud as a step.
    pub(super) fn knocks(&mut self, i: usize, [x, y, z]: [f32; 3], [sx, sz]: [f32; 2], speed: f32) {
        if !self.config.furnished || speed < 1.5 || self.step < self.fighters[i].momentum.knocked + 20 {
            return;
        }
        let long = sx.hypot(sz).max(1e-6);
        let at = [x + sx / long * 0.45, y + 0.5, z + sz / long * 0.45];
        if self.touches_furniture(at, 0.35).is_some() {
            self.fighters[i].momentum.knocked = self.step;
            self.sound(super::SoundKind::Walk, i, at);
        }
    }

    /// What of the houses is only drawn: railings, and what is round or aslant in their rooms.
    pub(super) fn props(&self) -> &[Prop] {
        self.homes.as_ref().map_or(&[], |h| &h.props)
    }

    /// For a test of what is drawn: the same island with other things that are only drawn.
    #[cfg(test)]
    pub(super) fn sets_props(&mut self, props: Vec<Prop>) {
        let homes = self.homes.as_mut().and_then(std::sync::Arc::get_mut).expect("homes of its own");
        homes.props = props;
    }

    /// What stands in the houses, by the numbers of its boxes.
    pub(super) fn furniture(&self) -> Option<&HashMap<u32, Piece>> {
        self.homes.as_ref().map(|h| &h.pieces)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig, StepInput};
    use super::*;

    fn island(seed: u64) -> Battle {
        Battle::new(seed, BattleConfig { size_m: 800.0, bots: 1, ..BattleConfig::field() })
    }

    /// The houses are lived in, the ways through them are free, and one can sit at a table and shoot under it.
    #[test]
    fn rooms_are_furnished_and_their_ways_are_free() {
        let b = island(3);
        let pieces = b.furniture().expect("furniture");
        let lived_in: std::collections::HashSet<u32> = pieces.values().map(|p| p.house).collect();
        assert!(lived_in.len() * 10 > b.houses.len() * 8, "{} of {}", lived_in.len(), b.houses.len());
        for (i, p) in pieces {
            let (k, h) = (b.blocks[*i as usize], &b.houses[p.house as usize]);
            assert!((0..2).all(|a| k.lo[a] > h.lo[a] + 0.09 && k.hi[a] < h.hi[a] - 0.09), "{p:?} {k:?} stands in a wall of {h:?}");
        }
        // From the door to the middle and from the stairs on one comes through.
        for h in b.houses.iter() {
            for s in 0..h.storeys {
                let floor = h.floor + s as f32 * STOREY;
                let mid = [(h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0];
                for o in h.openings.iter().filter(|o| !o.window && o.storey == s) {
                    for t in [0.35f32, 0.6, 0.85] {
                        let p = [o.at[0] + (mid[0] - o.at[0]) * t, floor, o.at[2] + (mid[1] - o.at[2]) * t];
                        let held = pieces.keys().any(|i| { let k = b.blocks[*i as usize]; (p[0] - p[0].clamp(k.lo[0], k.hi[0])).hypot(p[2] - p[2].clamp(k.lo[1], k.hi[1])) < 0.4 && k.y[0] < floor + 1.7 && k.y[1] > floor });
                        assert!(!held, "something stands in the way in {h:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_round_goes_through_a_chair_and_not_through_a_refrigerator() {
        let b = island(3);
        let pieces = b.furniture().unwrap();
        let (mut through, mut stopped) = (0, 0);
        for (i, p) in pieces.iter().filter(|(_, p)| p.stuff != Stuff::Glass) {
            let k = b.blocks[*i as usize];
            let m = [(k.lo[0] + k.hi[0]) / 2.0, (k.y[0] + k.y[1]) / 2.0, k.hi[1] + 0.005];
            let d = [0.0, 0.0, -1.0];
            let long = k.hi[1] - k.lo[1];
            if b.first_solid(m, d, long) < long {
                if p.thin { through += u32::from(b.first_for_rounds(m, d, 0.008) >= 0.008); } else { stopped += u32::from(b.first_for_rounds(m, d, long) < long); }
            }
        }
        assert!(through > 300 && stopped > 20, "{through} {stopped}");
    }

    /// Somebody runs at a table in the dark: everybody in the house knows it.
    #[test]
    fn who_runs_into_a_table_is_heard() {
        let mut b = Battle::new(3, BattleConfig { size_m: 800.0, bots: 1, like: false, drones: false, ..BattleConfig::field() });
        b.goes_on = true;
        let mut heard = 0;
        let tables: Vec<(u32, [f32; 2], f32)> = b.furniture().unwrap().iter().filter(|(_, p)| p.stuff == Stuff::Doors).map(|(i, _)| { let k = b.blocks[*i as usize]; (*i, [(k.lo[0] + k.hi[0]) / 2.0, k.hi[1]], k.y[0]) }).collect();
        for (i, at, y) in tables.into_iter().take(40) {
            let from = [at[0], y.floor() * 0.0 + b.houses[b.furniture().unwrap()[&i].house as usize].storey_at([at[0], y + 0.2, at[1]]).map_or(y, |s| b.houses[b.furniture().unwrap()[&i].house as usize].floor + s as f32 * STOREY), at[1] + 1.0];
            if !b.room_for([from[0], from[1] + 0.02, from[2]]) {
                continue;
            }
            b.stand(0, (from[0], from[2]), 0);
            (b.fighters[0].y, b.fighters[0].yaw) = (from[1] + 0.01, std::f32::consts::PI);
            b.fighters[0].stays_put();
            let known = b.mixer.heard.len();
            b.act_unseen(&[StepInput::hold(&["w"], 25)]).unwrap();
            heard += u32::from(b.mixer.heard[known..].iter().any(|h| h.own && h.floor == super::super::Floor::Wood));
        }
        assert!(heard >= 5, "{heard}");
    }

    /// Nothing of it is there where the rules do not ask for it.
    #[test]
    fn the_official_island_has_none() {
        let b = Battle::new(3, BattleConfig { size_m: 800.0, bots: 1, ..BattleConfig::official_close() });
        assert!(b.furniture().is_none_or(|p| p.is_empty()));
    }

    /// How long a picture of a room takes: TIME=1 says it, for the eye of the chest and for the eye itself.
    #[test]
    fn a_picture_of_a_room_is_timed() {
        if std::env::var_os("TIME").is_none() { return }
        for chest in [true, false] {
            let mut b = Battle::new(3, BattleConfig { size_m: 800.0, bots: 1, whole: true, ..BattleConfig::field() });
            (b.third, b.config.body_camera, b.goes_on) = (false, chest, true);
            b.fighters[1].alive = false;
            b.air = None;
            // What of the time is the things that are only drawn.
            if std::env::var_os("NOPROPS").is_some() {
                b.sets_props(Vec::new());
            }
            let mut places = Vec::new();
            for h in b.houses.clone().iter() {
                for s in 0..h.storeys {
                    if places.len() >= 24 { break; }
                    let floor = h.floor + s as f32 * STOREY;
                    let mid = [(h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0];
                    let corners = [[h.lo[0] + 0.7, h.lo[1] + 0.7], [h.hi[0] - 0.7, h.lo[1] + 0.7], [h.lo[0] + 0.7, h.hi[1] - 0.7], [h.hi[0] - 0.7, h.hi[1] - 0.7]];
                    let Some(c) = corners.into_iter().find(|c| b.room_for([c[0], floor + 0.02, c[1]])) else { continue };
                    places.push((c, floor, (mid[0] - c[0]).atan2(mid[1] - c[1])));
                }
            }
            let mut all = Vec::new();
            for round in 0..4 {
                for (c, floor, yaw) in &places {
                    b.stand(0, (c[0], c[1]), 0);
                    let f = &mut b.fighters[0];
                    (f.y, f.yaw, f.pitch, f.armed) = (floor + 0.01, *yaw, -0.22, false);
                    f.stays_put();
                    let begun = std::time::Instant::now();
                    std::hint::black_box(b.frame());
                    if round > 0 { all.push(begun.elapsed().as_secs_f32() * 1000.0); }
                }
            }
            all.sort_by(f32::total_cmp);
            println!("chest {chest}: {} pictures, mean {:.2} ms, middle {:.2}, 90% {:.2}", all.len(), all.iter().sum::<f32>() / all.len() as f32, all[all.len() / 2], all[all.len() * 9 / 10]);
        }
    }

    /// For the eye: SHOW=FOLDER writes pictures of rooms.
    #[test]
    fn rooms_to_look_at() {
        let Some(folder) = std::env::var_os("SHOW") else { return };
        let mut b = Battle::new(3, BattleConfig { size_m: 800.0, bots: 1, whole: true, ..BattleConfig::field() });
        (b.third, b.config.body_camera, b.goes_on) = (false, false, true);
        b.fighters[1].alive = false;
        b.air = None;
        let mut n = 0;
        for (i, h) in b.houses.clone().iter().enumerate() {
            for s in 0..h.storeys {
                if n >= 24 { break; }
                // From the corner that shows most of it.
                let floor = h.floor + s as f32 * STOREY;
                let mid = [(h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0];
                let corners = [[h.lo[0] + 0.7, h.lo[1] + 0.7], [h.hi[0] - 0.7, h.lo[1] + 0.7], [h.lo[0] + 0.7, h.hi[1] - 0.7], [h.hi[0] - 0.7, h.hi[1] - 0.7]];
                let Some(c) = corners.into_iter().find(|c| b.room_for([c[0], floor + 0.02, c[1]])) else { continue };
                b.stand(0, (c[0], c[1]), 0);
                let f = &mut b.fighters[0];
                (f.y, f.yaw, f.pitch, f.armed) = (floor + 0.01, (mid[0] - c[0]).atan2(mid[1] - c[1]), -0.22, false);
                f.stays_put();
                let f = b.frame();
                std::fs::write(std::path::Path::new(&folder).join(format!("room{n:02}_{i}_{s}.ppm")), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb.clone()].concat()).unwrap();
                n += 1;
            }
        }
        let _ = StepInput::wait(1);
    }
}
