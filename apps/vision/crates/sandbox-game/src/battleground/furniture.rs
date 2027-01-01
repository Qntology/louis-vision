//! What people live with stands in the houses: tables with chairs, desks, beds, sofas, shelves, wardrobes, a kitchen. Each thing is made of boxes as it would be
//! built: a table is a top on four legs, and one sees and shoots between them. Thin wood and cloth hide whom they hide and stop no round; a stove, a
//! refrigerator and a counter of brick do. Nothing stands in the way between the doors and the stairs, before a window or over a stair.

use std::collections::HashMap;

use sandbox_world::rng::Rng;

use super::houses::cloud;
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

#[derive(Clone, Copy, Debug, PartialEq)]
enum Thing {
    Bed,
    Wardrobe,
    Shelf,
    Desk,
    Table,
    Sofa,
    Counter,
    Fridge,
    Cupboard,
    Boxes,
}

/// A box in the measure of its thing: from the left along the wall, from the wall into the room, and up.
struct Part([f32; 2], [f32; 2], [f32; 2], Stuff, C, bool);

const WOODS: [C; 5] = [[132.0, 92.0, 58.0], [98.0, 66.0, 44.0], [168.0, 130.0, 88.0], [84.0, 58.0, 46.0], [186.0, 178.0, 162.0]];
const CLOTHS: [C; 6] = [[92.0, 104.0, 122.0], [122.0, 78.0, 66.0], [112.0, 116.0, 92.0], [148.0, 134.0, 112.0], [74.0, 82.0, 78.0], [134.0, 112.0, 62.0]];
const WHITE: C = [204.0, 202.0, 194.0];
const DARK: C = [52.0, 54.0, 58.0];

impl Thing {
    /// How long it is along the wall and how deep.
    fn size(self) -> [f32; 2] {
        match self {
            Thing::Bed => [2.05, 0.98],
            Thing::Wardrobe => [1.15, 0.58],
            Thing::Shelf => [0.95, 0.32],
            Thing::Desk => [1.30, 1.15],
            Thing::Table => [1.45, 2.00],
            Thing::Sofa => [1.90, 0.88],
            Thing::Counter => [1.90, 0.60],
            Thing::Fridge => [0.62, 0.62],
            Thing::Cupboard => [1.20, 0.42],
            Thing::Boxes => [1.00, 0.75],
        }
    }

    fn parts(self, dice: &mut Rng) -> Vec<Part> {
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
            Thing::Counter => {
                all.push(Part([0.02, 1.88], [0.0, 0.52], [0.0, 0.09], Wood, DARK, false));
                all.push(Part([0.0, 1.90], [0.0, 0.57], [0.09, 0.87], Doors, if dice.below(2) == 0 { WHITE } else { wood }, false));
                all.push(Part([0.0, 1.90], [0.0, 0.60], [0.87, 0.91], Steel, [126.0, 124.0, 120.0], false));
                all.push(Part([0.25, 0.28], [0.05, 0.08], [0.91, 1.16], Steel, [176.0, 178.0, 180.0], true));
                all.push(Part([0.25, 0.28], [0.08, 0.24], [1.13, 1.16], Steel, [176.0, 178.0, 180.0], true));
                all.push(Part([1.20, 1.62], [0.16, 0.44], [0.91, 1.04], Steel, [70.0, 72.0, 76.0], true));
            }
            Thing::Fridge => {
                all.push(Part([0.0, 0.62], [0.02, 0.62], [0.02, 1.72], Doors, [198.0, 200.0, 200.0], false));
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

/// The things of a room in the order in which they look for a place: a room is lived in, slept in, worked in, or full of boxes.
fn wants(dice: &mut Rng, storey: u32, works: bool) -> Vec<Thing> {
    use Thing::{Bed, Boxes, Counter, Cupboard, Desk, Fridge, Shelf, Sofa, Table, Wardrobe};
    if works {
        // Nobody lives there: desks, files and what has been delivered.
        return match dice.below(3) {
            0 => vec![Desk, Shelf, Cupboard, Boxes, Shelf],
            1 => vec![Boxes, Shelf, Boxes, Table, Boxes],
            _ => vec![Table, Counter, Cupboard, Boxes],
        };
    }
    match (storey, dice.below(4)) {
        (0, 0) => vec![Counter, Fridge, Table, Cupboard, Shelf],
        (0, 1) => vec![Sofa, Table, Shelf, Cupboard, Counter, Fridge],
        (0, 2) => vec![Desk, Shelf, Desk, Cupboard, Sofa, Boxes],
        (0, _) => vec![Boxes, Shelf, Table, Boxes, Cupboard],
        (_, 0 | 1) => vec![Bed, Wardrobe, Desk, Bed, Cupboard],
        (_, 2) => vec![Desk, Shelf, Bed, Wardrobe, Boxes],
        _ => vec![Bed, Cupboard, Sofa, Shelf, Boxes],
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
const WAY_M: f32 = 0.55;

/// Puts furniture into the houses, after all else that has a number among the blocks.
/// `lies`: where something lies on a floor already.
pub(super) fn furnishes(seed: u64, houses: &[House], blocks: &mut Vec<Block>, lies: &[[f32; 3]]) -> (HashMap<u32, Piece>, HashMap<(u32, u32), Vec<Shade>>) {
    let mut dice = Rng::new(seed ^ 0x6675_726e);
    let (mut pieces, mut shades) = (HashMap::new(), HashMap::<(u32, u32), Vec<Shade>>::new());
    // What stands in and about each house already: chests, steps, leaves of doors.
    let before = blocks.len();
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
            let ways: Vec<([f32; 2], [f32; 2])> = (0..ends.len()).flat_map(|i| (i + 1..ends.len()).map(move |j| (i, j))).map(|(i, j)| (ends[i], ends[j])).collect();
            let flights: Vec<([f32; 2], [f32; 2])> = [Some(storey), storey.checked_sub(1)].into_iter().flatten().filter_map(|s| h.flight(s)).map(|f| (flat(f.0), flat(f.1))).collect();
            let windows: Vec<[f32; 2]> = h.openings.iter().filter(|o| o.window && o.storey == storey).map(|o| [o.at[0], o.at[2]]).collect();
            let doors: Vec<[f32; 2]> = h.openings.iter().filter(|o| !o.window && o.storey == storey).map(|o| [o.at[0], o.at[2]]).collect();
            let mut stands: Vec<([f32; 2], [f32; 2])> = near.iter().filter(|b| !matches!(b.solid, Solid::Roof | Solid::Slope | Solid::Leaves) && b.y[1] > floor + 0.06 && b.y[0] < floor + 2.1).map(|b| (b.lo, b.hi)).collect();
            stands.extend(lies.iter().filter(|p| (p[1] - floor).abs() < 1.0).map(|p| ([p[0] - 0.25, p[2] - 0.25], [p[0] + 0.25, p[2] + 0.25])));
            // A large room takes more than one set of them.
            let large = (h.hi[0] - h.lo[0]) * (h.hi[1] - h.lo[1]);
            let sets = (large / 45.0).round().clamp(1.0, 4.0) as u32;
            let all: Vec<Thing> = (0..sets).flat_map(|_| wants(&mut dice, storey, h.works != Works::No)).collect();
            let mut kitchens = 0;
            for thing in all {
                // One kitchen is enough.
                if matches!(thing, Thing::Counter | Thing::Fridge) {
                    kitchens += 1;
                    if kitchens > 2 {
                        continue;
                    }
                }
                let parts = thing.parts(&mut dice);
                let [long, deep] = thing.size();
                let high = parts.iter().map(|p| p.2[1]).fold(0.0, f32::max);
                let place = (0..18).find_map(|_| {
                    let (side, t) = (dice.below(4) as usize, dice.next_f32());
                    let (k, far) = (side / 2, side % 2 == 1);
                    let along = 1 - k;
                    let (from, to) = (h.lo[along] + OFF_M + 0.03, h.hi[along] - OFF_M - 0.03 - long);
                    if from >= to {
                        return None;
                    }
                    // A table stands off the wall: one sits on both sides of it. In a corner things stand in the corner.
                    let at = from + (to - from) * if t < 0.3 { 0.0 } else if t > 0.7 { 1.0 } else { (t - 0.3) / 0.4 };
                    let off = OFF_M + if thing == Thing::Table { 0.25 } else { 0.0 };
                    let (mut lo, mut hi) = ([0.0f32; 2], [0.0f32; 2]);
                    (lo[along], hi[along]) = (at, at + long);
                    (lo[k], hi[k]) = if far { (h.hi[k] - off - deep, h.hi[k] - off) } else { (h.lo[k] + off, h.lo[k] + off + deep) };
                    let gap = |p: [f32; 2]| (p[0] - p[0].clamp(lo[0], hi[0])).hypot(p[1] - p[1].clamp(lo[1], hi[1]));
                    let taken = stands.iter().any(|(a, b)| a[0] < hi[0] + 0.04 && b[0] > lo[0] - 0.04 && a[1] < hi[1] + 0.04 && b[1] > lo[1] - 0.04);
                    let spots = || (0..=6).flat_map(|i| (0..=4).map(move |j| (i as f32 / 6.0, j as f32 / 4.0))).map(|(u, v)| [lo[0] + (hi[0] - lo[0]) * u, lo[1] + (hi[1] - lo[1]) * v]);
                    let shuts = doors.iter().any(|d| gap(*d) < 1.15)
                        || windows.iter().any(|w| gap(*w) < if high > 0.95 { 0.85 } else { 0.0 })
                        || spots().any(|p| ways.iter().any(|(a, b)| off_the_way(p, *a, *b) < WAY_M) || flights.iter().any(|(a, b)| off_the_way(p, *a, *b) < 0.95));
                    (!taken && !shuts).then_some((lo, hi, k, far))
                });
                let Some((lo, hi, k, far)) = place else { continue };
                let along = 1 - k;
                let turned = dice.below(2) == 1;
                for Part(x, z, y, stuff, c, thin) in parts {
                    let x = if turned { [long - x[1], long - x[0]] } else { x };
                    let (mut a, mut b) = ([0.0f32; 2], [0.0f32; 2]);
                    (a[along], b[along]) = (lo[along] + x[0], lo[along] + x[1]);
                    (a[k], b[k]) = if far { (hi[k] - z[1], hi[k] - z[0]) } else { (lo[k] + z[0], lo[k] + z[1]) };
                    pieces.insert(blocks.len() as u32, Piece { house: n as u32, stuff, c, front: (k * 2 + usize::from(!far)) as u8, thin });
                    blocks.push(Block { lo: a, hi: b, y: [floor + y[0], floor + y[1]], solid: Solid::Wall });
                }
                let much = match thing { Thing::Table | Thing::Desk => 0.34, _ => 0.62 };
                shades.entry((n as u32, storey)).or_default().push(([lo[0], lo[1]], [hi[0], hi[1]], much));
                stands.push((lo, hi));
            }
        }
    }
    (pieces, shades)
}

/// The colour of a box at a place of one of its sides, or of its top. `s`, `v`: along it and up it, `long` and `high`: how large that side is.
pub(super) fn colour(p: &Piece, front: bool, [s, long]: [f32; 2], [v, high]: [f32; 2], [ps, pv]: [f32; 2], number: u32) -> C {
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

    /// For the eye: SHOW=FOLDER writes pictures of rooms.
    #[test]
    fn rooms_to_look_at() {
        let Some(folder) = std::env::var_os("SHOW") else { return };
        let mut b = Battle::new(3, BattleConfig { size_m: 800.0, bots: 1, whole: true, ..BattleConfig::field() });
        (b.third, b.config.body_camera, b.goes_on) = (false, false, true);
        b.fighters[1].alive = false;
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
