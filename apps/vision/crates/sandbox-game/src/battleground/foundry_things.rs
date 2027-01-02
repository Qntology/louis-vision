//! What makes the plain boxes of Foundry an old metal works (foundry_works.rs): the frames, wheels and guards of presses, the brick and plate of the oven, the
//! rollers of the belts, what lies in the racks, crates, workbenches, rivets on the columns, the crane and the ducts under the roof, and what is spilled on the
//! floor. As station_things.rs makes its things. Most have no hull: the box of the plan that they dress is their body, and they lie a finger about it or within
//! it. Sizes in metres: x along the thing, z across, both from its middle, y up from its foot.

use sandbox_world::rng::Rng;

use super::figure::solid::{Kind, V};
use super::props::{metal, of, plain, printed, Build};

type C = [f32; 3];

const IRON: C = [64.0, 66.0, 68.0];
const BARE: C = [150.0, 150.0, 146.0];
const RUST: C = [122.0, 74.0, 46.0];
/// No nearer to black: in the dusk of the hall it would be told from nothing at all.
const BLACK: C = [52.0, 50.0, 48.0];
const YELLOW: C = [198.0, 158.0, 36.0];
const WOOD: C = [128.0, 96.0, 62.0];
const BRICK: [C; 3] = [[136.0, 72.0, 52.0], [118.0, 60.0, 46.0], [150.0, 90.0, 64.0]];
const GREEN: C = [78.0, 104.0, 88.0];

#[derive(Clone, Copy, Debug)]
pub enum Metal {
    /// A level railing of round steel so long along x, drawn by railings.rs. Its lower bar lies higher than anybody steps up, or one would climb over by it.
    Rail { long: f32 },
    /// About a press whose bed is so wide and 2.4 across, with its posts and its head.
    Press { wide: f32 },
    /// About the oven of 6 by 5 metres and its upper part.
    Oven,
    /// About a piece of belt so long and a metre across.
    Belt { long: f32 },
    /// Uprights, boards and what lies on them before both faces of a box so large; its core is a thin wall in the middle.
    Rack { long: f32, deep: f32, high: f32, seed: u32 },
    /// About a box so large: a crate of boards, a bin of scrap or a stack of mould boxes, by the seed.
    Crate { wide: f32, deep: f32, high: f32, seed: u32 },
    /// About a pump of 1.8 by 1.4 and 1.5 high.
    Pump { seed: u32 },
    /// On a table so long: a vice, tools, and a small lathe or a drill.
    Bench { long: f32, seed: u32 },
    /// On a table where one eats or writes: mugs, plates, a bottle.
    Mess { long: f32, seed: u32 },
    /// On a table where somebody lies: a mattress, a pillow, a drip.
    Couch { long: f32 },
    /// About a column of half a metre, so high.
    Column { high: f32 },
    /// The flue of the oven, up through the roof.
    Flue { high: f32 },
    /// The bridge of a crane across the hall, its hook let down so far.
    Crane { span: f32, drop: f32 },
    /// A square duct along x, its underside at its foot.
    Duct { long: f32 },
    /// Pipes side by side along x.
    Pipes { long: f32 },
    /// A tray of cables along x on a wall that lies to -z.
    Tray { long: f32 },
    /// A shade of enamel over a lamp at its foot, on a rod so long.
    Shade { rod: f32 },
    /// A switch cabinet on a wall that lies to -z, from x 0.
    Cabinet { seed: u32 },
    /// Bars of a grating laid on a deck so long and wide.
    Grating { long: f32, wide: f32 },
    Stain { r: f32, seed: u32 },
    Scrap { seed: u32 },
    Sand { seed: u32 },
    Hose { seed: u32 },
    /// A lathe of 2.2 m that stands on the floor.
    Lathe { seed: u32 },
    /// A drill on its column.
    Drill,
    /// A cabinet of drawers on wheels.
    ToolChest { seed: u32 },
    /// Mould boxes stacked, and castings that cool beside them.
    Moulds { seed: u32 },
    /// A strip of dirty glass in its frame under a roof; its underside at its foot.
    Skylight { long: f32, wide: f32, seed: u32 },
}

type Hull = (V, V, C);

impl Metal {
    pub(super) fn reach(self) -> f32 {
        // What is drawn from far off costs a picture its time: the box of the plan stands for a thing there.
        match self {
            Metal::Stain { .. } | Metal::Hose { .. } | Metal::Mess { .. } | Metal::Scrap { .. } => 13.0,
            Metal::Sand { .. } | Metal::Bench { .. } | Metal::Couch { .. } | Metal::Grating { .. } | Metal::Tray { .. } => 18.0,
            Metal::Rack { .. } | Metal::Cabinet { .. } | Metal::Crate { .. } | Metal::Pump { .. } | Metal::ToolChest { .. } | Metal::Moulds { .. } => 24.0,
            Metal::Column { .. } | Metal::Belt { .. } | Metal::Lathe { .. } | Metal::Drill => 30.0,
            Metal::Press { .. } | Metal::Oven => 40.0,
            Metal::Skylight { .. } | Metal::Crane { .. } => 70.0,
            _ => 36.0,
        }
    }

    pub(super) fn hull(self) -> Vec<Hull> {
        let boxed = |x: f32, high: f32, z: f32, c: C| ([-x, 0.0, -z], [x, high, z], c);
        match self {
            Metal::Rail { long } => {
                // The handrail and the lower rail of railings.rs, and its posts.
                let hand = super::railings::HIGH_M - 0.024;
                let (first, last) = (0.07f32.min(long / 2.0), long - 0.07f32.min(long / 2.0));
                let n = ((last - first) / 1.3).ceil().max(1.0) as usize;
                let mut all = vec![([0.0, hand - 0.01, -0.01], [long, hand + 0.01, 0.01], IRON), ([0.0, hand - 0.266, -0.006], [long, hand - 0.254, 0.006], IRON)];
                all.extend((0..=n).map(|k| { let u = first + (last - first) * k as f32 / n as f32; ([u - 0.012, 0.0, -0.012], [u + 0.012, hand, 0.012], IRON) }));
                all
            }
            Metal::Lathe { .. } => vec![boxed(1.05, 0.92, 0.3, GREEN), ([-1.0, 0.92, -0.22], [-0.55, 1.3, 0.22], GREEN)],
            Metal::Drill => vec![boxed(0.25, 0.14, 0.35, IRON), ([-0.09, 0.14, -0.29], [0.09, 1.85, -0.11], IRON), ([-0.2, 0.86, -0.1], [0.2, 0.94, 0.28], IRON)],
            Metal::ToolChest { .. } => vec![boxed(0.4, 0.96, 0.24, [150.0, 52.0, 40.0])],
            Metal::Moulds { .. } => vec![boxed(0.62, 0.72, 0.45, RUST)],
            _ => Vec::new(),
        }
    }

    pub(super) fn sketch(self, b: &mut Build) {
        match self {
            // See outdoor_things.rs: a railing is made in the ways of the world.
            Metal::Rail { .. } => {}
            Metal::Press { wide } => press(b, wide),
            Metal::Oven => oven(b),
            Metal::Belt { long } => belt(b, long),
            Metal::Rack { long, deep, high, seed } => rack(&mut Rng::new(u64::from(seed)), b, long, deep, high),
            Metal::Crate { wide, deep, high, seed } => crate_of(&mut Rng::new(u64::from(seed)), b, wide, deep, high),
            Metal::Pump { seed } => pump(&mut Rng::new(u64::from(seed)), b),
            Metal::Bench { long, seed } => bench(&mut Rng::new(u64::from(seed)), b, long),
            Metal::Mess { long, seed } => mess(&mut Rng::new(u64::from(seed)), b, long),
            Metal::Couch { long } => {
                let half = long / 2.0 - 0.08;
                b.cube([-half, 0.86, -0.36], [half, 0.96, 0.36], of(Kind::Cloth, [148.0, 152.0, 140.0]));
                b.cube([-half + 0.05, 0.96, -0.26], [-half + 0.45, 1.05, 0.26], of(Kind::Cloth, [196.0, 194.0, 182.0]));
                b.cube([-half * 0.2, 0.962, -0.37], [half * 0.8, 0.98, 0.37], of(Kind::Cloth, [96.0, 108.0, 82.0]));
                b.tube([-half, 0.0, -0.44], [-half, 1.85, -0.44], 0.014, metal(BARE));
                b.cube([-half - 0.07, 1.55, -0.47], [-half + 0.07, 1.8, -0.41], of(Kind::Glass, [178.0, 196.0, 196.0]));
                b.tube([-half, 1.55, -0.44], [-half + 0.35, 1.0, -0.2], 0.004, plain([200.0, 190.0, 170.0]));
            }
            Metal::Column { high } => column(b, high),
            Metal::Flue { high } => {
                let iron = metal([84.0, 70.0, 60.0]);
                b.drum([0.0, 0.0, 0.0], [0.0, high, 0.0], 0.42, iron);
                let mut y = 0.06;
                while y < high {
                    b.drum([0.0, y, 0.0], [0.0, y + 0.07, 0.0], 0.47, metal(IRON));
                    y += 0.55;
                }
                b.limb([0.0, 0.0, 0.0], [0.0, 0.25, 0.0], 0.75, 0.42, iron);
                // A collar of sheet where it goes through the roof.
                b.cube([-0.75, high - 0.05, -0.75], [0.75, high, 0.75], metal(RUST));
                for x in [-0.55, 0.55] {
                    b.tube([x, high, 0.0], [x * 0.7, high - 0.7, 0.0], 0.018, metal(IRON));
                }
            }
            Metal::Crane { span, drop } => crane(b, span, drop),
            Metal::Duct { long } => {
                let zinc = metal([132.0, 136.0, 134.0]);
                let h = long / 2.0;
                b.cube([-h, 0.0, -0.35], [h, 0.5, 0.35], zinc);
                let mut x = -h + 0.6;
                while x < h {
                    b.cube([x - 0.03, -0.03, -0.38], [x + 0.03, 0.53, 0.38], metal([104.0, 106.0, 104.0]));
                    b.tube([x, 0.5, -0.3], [x, 1.3, -0.3], 0.008, metal(IRON));
                    b.tube([x, 0.5, 0.3], [x, 1.3, 0.3], 0.008, metal(IRON));
                    x += 2.4;
                }
                let mut x = -h + 2.0;
                while x < h - 1.0 {
                    b.cube([x, -0.02, -0.25], [x + 0.6, 0.0, 0.25], plain(BLACK));
                    x += 7.2;
                }
            }
            Metal::Pipes { long } => {
                let h = long / 2.0;
                for (z, y, r, c) in [(-0.2, 0.1, 0.09, [112.0, 78.0, 58.0]), (0.04, 0.08, 0.06, [82.0, 104.0, 96.0]), (0.22, 0.07, 0.045, [150.0, 130.0, 60.0])] {
                    b.tube([-h, y, z], [h, y, z], r, metal(c));
                    let mut x = -h + 0.4;
                    while x < h {
                        b.drum([x, y, z], [x + 0.07, y, z], r + 0.025, metal(IRON));
                        x += 3.1 + r * 10.0;
                    }
                }
                let mut x = -h + 1.0;
                while x < h {
                    b.cube([x, 0.18, -0.34], [x + 0.06, 0.22, 0.32], metal(IRON));
                    b.tube([x + 0.03, 0.2, 0.0], [x + 0.03, 0.9, 0.0], 0.008, metal(IRON));
                    x += 3.0;
                }
            }
            Metal::Tray { long } => {
                let h = long / 2.0;
                for z in [0.02, 0.24] {
                    b.cube([-h, 0.0, z], [h, 0.06, z + 0.015], metal(BARE));
                }
                let mut x = -h + 0.15;
                while x < h {
                    b.cube([x, 0.0, 0.02], [x + 0.03, 0.012, 0.25], metal(BARE));
                    x += 0.35;
                }
                for (k, c) in [BLACK, [120.0, 40.0, 30.0], BLACK, [50.0, 60.0, 90.0]].into_iter().enumerate() {
                    let z = 0.055 + 0.05 * k as f32;
                    b.tube([-h, 0.035, z], [h, 0.035, z], 0.018, of(Kind::Rubber, c));
                }
                let mut x = -h + 0.8;
                while x < h {
                    b.cube([x, -0.22, 0.0], [x + 0.04, 0.0, 0.04], metal(IRON));
                    b.tube([x + 0.02, -0.2, 0.02], [x + 0.02, 0.0, 0.25], 0.012, metal(IRON));
                    x += 2.4;
                }
            }
            Metal::Shade { rod } => {
                // A trough of enamel over two tubes, on two rods.
                let enamel = metal([46.0, 74.0, 60.0]);
                b.cube([-0.7, 0.11, -0.16], [0.7, 0.15, 0.16], enamel);
                for z in [-0.2f32, 0.2] {
                    b.leaning([0.0, 0.08, z], [0.72, 0.012, 0.07], [[1.0, 0.0, 0.0], [0.0, 0.77, 0.64 * z.signum()], [0.0, -0.64 * z.signum(), 0.77]], enamel);
                }
                for x in [-0.5, 0.5] {
                    b.tube([x, 0.15, 0.0], [x, rod, 0.0], 0.012, metal(IRON));
                }
            }
            Metal::Cabinet { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                let c = [[118.0, 122.0, 118.0], [96.0, 112.0, 104.0], [140.0, 130.0, 100.0]][dice.below(3) as usize];
                b.cube([0.0, 0.5, 0.0], [0.8, 1.75, 0.18], metal(c));
                b.cube([0.035, 0.54, 0.18], [0.39, 1.71, 0.19], metal(c.map(|v| v * 0.86)));
                b.cube([0.41, 0.54, 0.18], [0.765, 1.71, 0.19], metal(c.map(|v| v * 0.86)));
                b.cube([0.33, 1.05, 0.19], [0.36, 1.2, 0.215], metal(BLACK));
                b.cube([0.1, 1.45, 0.19], [0.3, 1.62, 0.194], printed(YELLOW, BLACK, seed));
                for k in 0..4 {
                    b.ball([0.48 + 0.07 * k as f32, 1.55, 0.19], 0.018, plain([[180.0, 40.0, 30.0], [60.0, 150.0, 60.0], BARE][dice.below(3) as usize]));
                }
                for x in [0.15, 0.6] {
                    b.tube([x, 1.75, 0.08], [x, 3.1, 0.08], 0.03, metal(IRON));
                    b.tube([x, 0.5, 0.08], [x + dice.range_f32(-0.2, 0.2), 0.02, 0.1], 0.022, of(Kind::Rubber, BLACK));
                }
            }
            Metal::Grating { long, wide } => {
                let (h, w) = (long / 2.0, wide / 2.0);
                let steel = metal([96.0, 100.0, 104.0]);
                for z in [-w + 0.03, -w / 3.0, w / 3.0, w - 0.03] {
                    b.cube([-h, 0.0, z - 0.012], [h, 0.012, z + 0.012], steel);
                }
                let mut x = -h + 0.05;
                while x < h {
                    b.cube([x, 0.0, -w], [x + 0.018, 0.008, w], steel);
                    x += 0.22;
                }
                for z in [-w, w - 0.02] {
                    b.cube([-h, -0.1, z], [h, 0.02, z + 0.02], metal(RUST));
                }
            }
            Metal::Stain { r, seed } => {
                let mut dice = Rng::new(u64::from(seed));
                for k in 0..5 {
                    let (x, z) = (dice.range_f32(-r, r) * 0.7, dice.range_f32(-r, r) * 0.7);
                    let y = 0.0015 + 0.0004 * k as f32;
                    b.drum([x, 0.0, z], [x, y, z], r * dice.range_f32(0.25, 0.7), of(Kind::Rubber, [52.0, 46.0, 36.0]));
                }
            }
            Metal::Scrap { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                for _ in 0..14 {
                    let (x, z, a) = (dice.range_f32(-0.6, 0.6), dice.range_f32(-0.4, 0.4), dice.range_f32(0.0, 6.3));
                    let turn = [[a.cos(), 0.0, a.sin()], [0.0, 1.0, 0.0], [-a.sin(), 0.0, a.cos()]];
                    let c = [RUST, IRON, BARE, [140.0, 100.0, 60.0]][dice.below(4) as usize];
                    match dice.below(3) {
                        0 => b.leaning([x, 0.02, z], [dice.range_f32(0.04, 0.18), 0.012, dice.range_f32(0.02, 0.08)], turn, metal(c)),
                        1 => b.tube([x, 0.025, z], [x + 0.3 * a.cos(), 0.025, z + 0.3 * a.sin()], 0.022, metal(c)),
                        _ => b.drum([x, 0.0, z], [x, dice.range_f32(0.02, 0.07), z], dice.range_f32(0.03, 0.09), metal(c)),
                    }
                }
            }
            Metal::Sand { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                let sand = [164.0, 138.0, 96.0];
                for k in 0..7 {
                    let (x, z) = (dice.range_f32(-0.6, 0.6), dice.range_f32(-0.45, 0.45));
                    b.drum([x, 0.0, z], [x, 0.008 + 0.006 * k as f32, z], 0.5 - 0.055 * k as f32, of(Kind::Canvas, sand.map(|v| v * dice.range_f32(0.85, 1.1))));
                }
                // A shovel left in it.
                b.tube([0.15, 0.05, 0.1], [0.75, 0.75, 0.35], 0.02, of(Kind::Timber, WOOD));
                b.leaning([0.08, 0.04, 0.07], [0.12, 0.01, 0.09], [[0.8, 0.55, 0.2], [-0.58, 0.81, 0.0], [-0.16, -0.11, 0.98]], metal(IRON));
            }
            Metal::Hose { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                let c = of(Kind::Rubber, [BLACK, [120.0, 44.0, 32.0], [44.0, 80.0, 60.0]][dice.below(3) as usize]);
                let mut at = [-1.2, 0.022, dice.range_f32(-0.3, 0.3)];
                for k in 0..9 {
                    let next = [-1.2 + 0.28 * (k + 1) as f32, 0.022, dice.range_f32(-0.4, 0.4)];
                    b.tube(at, next, 0.022, c);
                    at = next;
                }
                for k in 0..10 {
                    let (a, e) = (k as f32 * 0.628, (k + 1) as f32 * 0.628);
                    b.tube([1.5 + 0.3 * a.cos(), 0.03, 0.3 * a.sin()], [1.5 + 0.3 * e.cos(), 0.03, 0.3 * e.sin()], 0.022, c);
                }
                // A glove beside it.
                b.cube([-0.5, 0.0, 0.5], [-0.38, 0.035, 0.66], of(Kind::Canvas, [156.0, 122.0, 70.0]));
                for k in 0..4 {
                    b.tube([-0.49 + 0.03 * k as f32, 0.018, 0.66], [-0.49 + 0.033 * k as f32, 0.018, 0.74], 0.013, of(Kind::Canvas, [156.0, 122.0, 70.0]));
                }
            }
            Metal::Lathe { seed } => lathe(&mut Rng::new(u64::from(seed)), b),
            Metal::Drill => drill(b),
            Metal::ToolChest { seed } => {
                let mut dice = Rng::new(u64::from(seed));
                let c = [[160.0, 54.0, 40.0], [52.0, 80.0, 124.0], [96.0, 104.0, 96.0]][dice.below(3) as usize];
                b.cube([-0.42, 0.12, -0.25], [0.42, 0.95, 0.24], metal(c));
                b.cube([-0.44, 0.95, -0.27], [0.44, 0.975, 0.27], metal(IRON));
                let mut y = 0.17;
                for high in [0.22, 0.16, 0.12, 0.1, 0.09] {
                    b.cube([-0.39, y, 0.24], [0.39, y + high - 0.015, 0.252], metal(c.map(|v| v * 0.84)));
                    b.tube([-0.3, y + high - 0.04, 0.268], [0.3, y + high - 0.04, 0.268], 0.008, metal(BARE));
                    y += high;
                }
                for (x, z) in [(-0.36, -0.2), (0.36, -0.2), (-0.36, 0.2), (0.36, 0.2)] {
                    b.drum([x - 0.02, 0.06, z], [x + 0.02, 0.06, z], 0.06, of(Kind::Rubber, BLACK));
                }
                for _ in 0..4 {
                    let (x, z) = (dice.range_f32(-0.35, 0.2), dice.range_f32(-0.18, 0.15));
                    b.tube([x, 0.99, z], [x + dice.range_f32(0.08, 0.22), 0.99, z + dice.range_f32(-0.08, 0.08)], 0.013, metal(BARE));
                }
            }
            Metal::Moulds { seed } => moulds(&mut Rng::new(u64::from(seed)), b),
            Metal::Skylight { long, wide, seed } => {
                let mut dice = Rng::new(u64::from(seed));
                let (h, w) = (long / 2.0, wide / 2.0);
                let mut x = -h;
                while x < h - 0.2 {
                    let e = (x + 1.2).min(h);
                    // Each pane as dirty as it is; one is broken out.
                    let c = if dice.below(14) == 0 { [40.0, 46.0, 52.0] } else { let k = dice.range_f32(0.8, 1.0); [255.0 * k, 255.0 * k, 238.0 * k] };
                    b.cube([x + 0.03, 0.0, -w], [e - 0.03, 0.012, w], plain(c));
                    b.cube([x - 0.03, -0.05, -w], [x + 0.03, 0.02, w], metal(IRON));
                    x = e;
                }
                for z in [-w - 0.04, -0.02, w] {
                    b.cube([-h, -0.06, z], [h, 0.02, z + 0.04], metal(RUST));
                }
            }
        }
    }
}

/// Rivets in a row from one place to another.
fn rivets(b: &mut Build, from: V, to: V, n: u32) {
    for k in 0..n {
        let t = (k as f32 + 0.5) / n as f32;
        b.ball(std::array::from_fn(|i| from[i] + (to[i] - from[i]) * t), 0.022, metal([110.0, 104.0, 96.0]));
    }
}

/// Yellow and black slats along x before a face at `z`.
fn warned(b: &mut Build, x0: f32, x1: f32, y0: f32, y1: f32, z: f32) {
    let n = ((x1 - x0) / 0.18).round().max(2.0) as u32;
    let wide = (x1 - x0) / n as f32;
    for k in 0..n {
        let x = x0 + wide * k as f32;
        b.cube([x, y0, z - 0.005], [x + wide, y1, z + 0.005], plain(if k % 2 == 0 { YELLOW } else { BLACK }));
    }
}

fn press(b: &mut Build, wide: f32) {
    let h = wide / 2.0;
    for z in [-1.21f32, 1.21] {
        // The frame of the bed: ribs, a lip with stripes, and feet.
        warned(b, -h, h, 0.78, 0.92, z);
        for x in [-h + 0.04, -h / 3.0, h / 3.0, h - 0.04] {
            b.cube([x - 0.04, 0.0, z - 0.025], [x + 0.04, 0.78, z + 0.015], metal(IRON));
        }
        b.cube([-h, 0.0, z - 0.03], [h, 0.08, z + 0.02], metal(RUST));
        rivets(b, [-h, 0.7, z + 0.012 * z.signum()], [h, 0.7, z + 0.012 * z.signum()], 9);
    }
    // The table with its slots, and the die on it.
    b.cube([-h + 0.45, 0.95, -0.75], [h - 0.45, 1.06, 0.75], metal([112.0, 112.0, 108.0]));
    for z in [-0.45, 0.0, 0.45] {
        b.cube([-h + 0.45, 1.06, z - 0.025], [h - 0.45, 1.062, z + 0.025], plain(BLACK));
    }
    b.cube([-0.35, 1.06, -0.3], [0.35, 1.24, 0.3], metal([92.0, 84.0, 74.0]));
    // The ram that comes down from the head, on its two rods.
    b.cube([-h + 0.5, 1.72, -0.5], [h - 0.5, 1.94, 0.5], metal([100.0, 100.0, 96.0]));
    for x in [-0.5, 0.5] {
        b.drum([x, 1.94, 0.0], [x, 2.1, 0.0], 0.09, metal(BARE));
    }
    b.cube([-0.25, 1.52, -0.2], [0.25, 1.72, 0.2], metal([84.0, 78.0, 70.0]));
    // The flywheel before the head, its spokes and the belt to its motor.
    let (hub, z) = ([h * 0.35, 2.65], 0.9);
    let r = 0.52;
    for k in 0..20 {
        let (a, e) = (k as f32 * std::f32::consts::TAU / 20.0, (k + 1) as f32 * std::f32::consts::TAU / 20.0);
        b.tube([hub[0] + r * a.cos(), hub[1] + r * a.sin(), z], [hub[0] + r * e.cos(), hub[1] + r * e.sin(), z], 0.07, metal([148.0, 52.0, 36.0]));
    }
    for k in 0..5 {
        let a = k as f32 * std::f32::consts::TAU / 5.0;
        b.tube([hub[0], hub[1], z], [hub[0] + r * a.cos(), hub[1] + r * a.sin(), z], 0.035, metal([148.0, 52.0, 36.0]));
    }
    b.drum([hub[0], hub[1], 0.8], [hub[0], hub[1], z + 0.12], 0.13, metal(BARE));
    b.drum([-h * 0.5, 3.35, 0.4], [-h * 0.5, 3.35, 0.95], 0.18, metal(GREEN));
    for up in [0.18, -0.18] {
        b.tube([-h * 0.5, 3.35 + up, z], [hub[0], hub[1] + r * up.signum(), z], 0.014, of(Kind::Rubber, BLACK));
    }
    // Plates and rivets on the head, and a gauge.
    for z in [-0.81f32, 0.81] {
        b.cube([-h + 0.08, 2.16, z - 0.008], [h * 0.05, 3.14, z + 0.008], metal([96.0, 104.0, 98.0]));
        rivets(b, [-h + 0.14, 2.22, z + 0.012 * z.signum()], [h * 0.0, 2.22, z + 0.012 * z.signum()], 6);
        rivets(b, [-h + 0.14, 3.08, z + 0.012 * z.signum()], [h * 0.0, 3.08, z + 0.012 * z.signum()], 6);
    }
    b.drum([-h * 0.4, 2.5, 0.81], [-h * 0.4, 2.5, 0.87], 0.11, metal(BARE));
    b.drum([-h * 0.4, 2.5, 0.87], [-h * 0.4, 2.5, 0.875], 0.09, plain([214.0, 210.0, 196.0]));
    b.tube([-h * 0.4, 2.5, 0.88], [-h * 0.4 + 0.06, 2.55, 0.88], 0.006, plain(BLACK));
    // Rods that stiffen the posts, a guard of bars behind, and the box with its red button.
    for x in [-h + 0.2, h - 0.2] {
        for z in [-0.82, 0.82] {
            b.tube([x, 0.95, z], [x, 2.1, z], 0.045, metal(BARE));
            b.drum([x, 3.2, z], [x, 3.32, z], 0.08, metal(IRON));
        }
    }
    for y in [1.15, 1.45, 1.75] {
        b.tube([-h + 0.2, y, -0.9], [h - 0.2, y, -0.9], 0.016, metal(YELLOW));
    }
    b.cube([h - 0.16, 1.15, 0.82], [h + 0.02, 1.5, 0.94], metal(YELLOW));
    b.drum([h - 0.07, 1.33, 0.94], [h - 0.07, 1.33, 0.98], 0.045, plain([190.0, 34.0, 26.0]));
    b.tube([h - 0.07, 1.15, 0.88], [h - 0.07, 0.95, 0.9], 0.02, of(Kind::Rubber, BLACK));
}

fn oven(b: &mut Build) {
    // Courses of brick on all four faces, each brick a little out of line.
    let mut dice = Rng::new(0x6f76656e);
    for row in 0..11 {
        let y = 0.06 + 0.2 * row as f32;
        let mut u: f32 = -3.0 + if row % 2 == 0 { 0.0 } else { -0.22 };
        while u < 3.0 {
            let (a, e) = (u.max(-3.0), (u + 0.43).min(3.0));
            for z in [-2.5f32, 2.5] {
                if !(z > 0.0 && row < 7 && (a.abs() < 1.5 || e.abs() < 1.5)) {
                    b.cube([a, y, z - 0.012], [e, y + 0.18, z + 0.012], of(Kind::Canvas, BRICK[dice.below(3) as usize]));
                }
            }
            u += 0.45;
        }
        let mut u: f32 = -2.5 + if row % 2 == 0 { 0.0 } else { -0.22 };
        while u < 2.5 {
            let (a, e) = (u.max(-2.5), (u + 0.43).min(2.5));
            for x in [-3.0f32, 3.0] {
                b.cube([x - 0.012, y, a], [x + 0.012, y + 0.18, e], of(Kind::Canvas, BRICK[dice.below(3) as usize]));
            }
            u += 0.45;
        }
    }
    // Bands of steel about it, and angle irons at its corners.
    for y in [0.65, 1.55, 2.35] {
        for z in [-2.52, 2.52] {
            b.cube([-3.03, y, z - 0.015], [3.03, y + 0.09, z + 0.015], metal(IRON));
        }
        for x in [-3.02, 3.02] {
            b.cube([x - 0.015, y, -2.53], [x + 0.015, y + 0.09, 2.53], metal(IRON));
        }
    }
    for (x, z) in [(-3.0, -2.5), (3.0, -2.5), (-3.0, 2.5), (3.0, 2.5)] {
        b.cube([x - 0.07, 0.0, z - 0.07], [x + 0.07, 2.42, z + 0.07], metal(RUST));
    }
    // Two doors of plate on the face, with the fire behind their slits.
    for x in [-0.78f32, 0.78] {
        b.cube([x - 0.66, 0.35, 2.5], [x + 0.66, 1.55, 2.55], metal([70.0, 58.0, 50.0]));
        b.cube([x - 0.3, 1.2, 2.55], [x + 0.3, 1.27, 2.556], plain([255.0, 150.0, 40.0]));
        b.cube([x - 0.24, 1.215, 2.556], [x + 0.24, 1.255, 2.558], plain([255.0, 222.0, 120.0]));
        for y in [0.55, 1.4] {
            b.tube([x - 0.66, y, 2.57], [x + 0.3, y, 2.57], 0.025, metal(IRON));
        }
        b.tube([x + 0.4, 0.75, 2.62], [x + 0.4, 1.15, 2.62], 0.028, metal(BARE));
        rivets(b, [x - 0.6, 0.42, 2.552], [x + 0.6, 0.42, 2.552], 8);
    }
    warned(b, -1.6, 1.6, 0.06, 0.24, 2.53);
    // The upper part is plate: seams, rivets, hatches.
    let (hx, hz) = (2.0, 1.6);
    let mid = 0.6;
    for y in [2.48f32, 3.4, 4.3, 5.14] {
        for z in [mid - hz - 0.012, mid + hz + 0.012] {
            b.cube([-hx, y, z - 0.012], [hx, y + 0.05, z + 0.012], metal(IRON));
            rivets(b, [-hx, y + 0.12, z], [hx, y + 0.12, z], 14);
        }
        for x in [-hx - 0.012, hx + 0.012] {
            b.cube([x - 0.012, y, mid - hz], [x + 0.012, y + 0.05, mid + hz], metal(IRON));
        }
    }
    b.drum([-0.9, 3.9, mid + hz], [-0.9, 3.9, mid + hz + 0.06], 0.36, metal(RUST));
    b.tube([-1.1, 3.9, mid + hz + 0.1], [-0.7, 3.9, mid + hz + 0.1], 0.02, metal(BARE));
    // Pipes that come down beside the doors.
    for x in [-2.6, 2.6] {
        b.tube([x, 2.45, 2.2], [x, 2.75, 2.2], 0.13, metal([104.0, 90.0, 74.0]));
        b.tube([x, 2.75, 2.2], [x * 0.72, 3.5, 1.9], 0.13, metal([104.0, 90.0, 74.0]));
        b.tube([x, 0.0, 2.66], [x, 2.45, 2.66], 0.07, metal([112.0, 72.0, 50.0]));
        b.drum([x, 1.1, 2.66], [x, 1.1, 2.78], 0.13, metal([150.0, 44.0, 32.0]));
    }
    b.drum([2.2, 1.9, 2.52], [2.2, 1.9, 2.57], 0.14, metal(BARE));
    b.drum([2.2, 1.9, 2.57], [2.2, 1.9, 2.575], 0.115, plain([214.0, 210.0, 196.0]));
}

fn belt(b: &mut Build, long: f32) {
    let h = long / 2.0;
    let mut x = -h + 0.12;
    while x < h - 0.08 {
        b.drum([x, 0.955, -0.44], [x, 0.955, 0.44], 0.055, metal([128.0, 128.0, 122.0]));
        x += 0.26;
    }
    for z in [-0.52f32, 0.52] {
        b.cube([-h, 0.86, z - 0.02], [h, 1.02, z + 0.02], metal([186.0, 140.0, 36.0]));
        // A chain along its side, link by link.
        let mut x = -h + 0.1;
        while x < h - 0.1 {
            b.drum([x, 0.72, z - 0.01], [x, 0.72, z + 0.03], 0.035, metal(IRON));
            b.tube([x, 0.75, z + 0.01], [x + 0.26, 0.75, z + 0.01], 0.01, metal(IRON));
            x += 0.34;
        }
        let mut x = -h + 0.2;
        while x < h {
            b.cube([x - 0.05, 0.0, z - 0.03], [x + 0.05, 0.86, z + 0.03], metal(IRON));
            b.cube([x - 0.09, 0.0, z - 0.07], [x + 0.09, 0.03, z + 0.07], metal(RUST));
            x += 1.7;
        }
    }
    for x in [-h, h] {
        b.drum([x, 0.9, -0.5], [x, 0.9, 0.5], 0.1, metal(IRON));
    }
    b.cube([h - 0.9, 0.3, 0.5], [h - 0.4, 0.68, 0.68], metal(GREEN));
    b.drum([h - 0.4, 0.49, 0.59], [h - 0.28, 0.49, 0.59], 0.13, metal(IRON));
    // What was left on it.
    let mut x = -h + 0.7;
    let mut dice = Rng::new(long.to_bits().into());
    while x < h - 0.5 {
        match dice.below(3) {
            0 => b.drum([x, 1.01, 0.0], [x, 1.12, 0.0], 0.19, metal(RUST)),
            1 => b.cube([x - 0.2, 1.01, -0.22], [x + 0.2, 1.17, 0.22], metal([92.0, 84.0, 74.0])),
            _ => b.tube([x - 0.35, 1.06, -0.1], [x + 0.35, 1.06, 0.15], 0.06, metal(BARE)),
        }
        x += dice.range_f32(1.4, 2.8);
    }
}

fn rack(dice: &mut Rng, b: &mut Build, long: f32, deep: f32, high: f32) {
    let (h, d) = (long / 2.0, deep / 2.0);
    let post = metal([62.0, 82.0, 112.0]);
    let n = (long / 2.0).ceil().max(1.0) as usize;
    for i in 0..=n {
        let x = -h + 0.03 + (long - 0.06) * i as f32 / n as f32;
        for z in [-d + 0.025, d - 0.025] {
            b.cube([x - 0.03, 0.0, z - 0.025], [x + 0.03, high, z + 0.025], post);
        }
        b.tube([x, 0.15, -d], [x, high - 0.3, d], 0.012, post);
    }
    let shelves = [0.08, high * 0.36, high * 0.66, high - 0.06];
    for (k, y) in shelves.into_iter().enumerate() {
        for z in [-d, d - 0.05] {
            b.cube([-h, y - 0.06, z], [h, y, z + 0.05], metal([196.0, 112.0, 32.0]));
        }
        b.cube([-h, y - 0.015, -d + 0.05], [h, y - 0.005, d - 0.05], metal(IRON));
        let room = if k + 1 < shelves.len() { shelves[k + 1] - y - 0.1 } else { 0.22 };
        // Castings, rings, patterns and boxes, not all as high.
        let mut x = -h + 0.12;
        while x < h - 0.3 {
            let (w, up) = (dice.range_f32(0.22, 0.6).min(h - 0.08 - x), dice.range_f32(0.35, 0.95) * room);
            match dice.below(6) {
                0 => b.cube([x, y, -d + 0.07], [x + w, y + up, d - 0.07], of(Kind::Canvas, [[150.0, 120.0, 80.0], [112.0, 116.0, 92.0]][dice.below(2) as usize])),
                1 => {
                    let r = (w / 2.0).min(up / 2.0).min(d - 0.08);
                    for z in [-d * 0.5, d * 0.5] {
                        b.drum([x + r, y + r, z - 0.06], [x + r, y + r, z + 0.06], r, metal(RUST));
                        b.drum([x + r, y + r, z - 0.065], [x + r, y + r, z + 0.065], r * 0.4, plain(BLACK));
                    }
                }
                2 => {
                    for k in 0..3 {
                        let z = -d + 0.15 + (deep - 0.3) * k as f32 / 2.0;
                        b.tube([x, y + 0.05, z], [x + w, y + 0.05, z], 0.045, metal([BARE, RUST, IRON][k]));
                    }
                }
                3 => b.cube([x, y, -d + 0.09], [x + w, y + up * 0.7, d - 0.09], metal([92.0, 84.0, 74.0])),
                4 => b.cube([x, y, -d + 0.07], [x + w, y + up * 0.8, d - 0.07], of(Kind::Timber, WOOD)),
                _ => {}
            }
            x += w + dice.range_f32(0.04, 0.16);
        }
    }
}

fn crate_of(dice: &mut Rng, b: &mut Build, wide: f32, deep: f32, high: f32) {
    let (w, d) = (wide / 2.0, deep / 2.0);
    match dice.below(3) {
        0 => {
            // A crate: boards with gaps, battens at its edges and crosswise, and what was stencilled on it.
            let wood = [dice.range_f32(120.0, 150.0), dice.range_f32(94.0, 108.0), 64.0];
            let board = of(Kind::Timber, wood);
            let batten = of(Kind::Timber, wood.map(|v| v * 0.72));
            let rows = (high / 0.2).round().max(2.0) as u32;
            let each = high / rows as f32;
            for k in 0..rows {
                let y = each * k as f32;
                for z in [-d, d] {
                    b.cube([-w, y + 0.012, z - 0.008], [w, y + each - 0.012, z + 0.008], board);
                }
                for x in [-w, w] {
                    b.cube([x - 0.008, y + 0.012, -d], [x + 0.008, y + each - 0.012, d], board);
                }
            }
            for z in [-d - 0.008, d + 0.008] {
                for x in [-w + 0.05, w - 0.05] {
                    b.cube([x - 0.05, 0.0, z - 0.008], [x + 0.05, high, z + 0.008], batten);
                }
                for y in [0.05, high - 0.05] {
                    b.cube([-w + 0.1, y - 0.05, z - 0.008], [w - 0.1, y + 0.05, z + 0.008], batten);
                }
                super::outdoor_things::beam(b, [-w + 0.1, 0.1, z], [w - 0.1, high - 0.1, z], 0.08, 0.016, batten);
            }
            for x in [-w + 0.05, w - 0.05] {
                b.cube([x - 0.05, high, -d], [x + 0.05, high + 0.014, d], batten);
            }
            b.cube([-0.2, high * 0.55, d + 0.018], [0.2, high * 0.55 + 0.16, d + 0.02], printed([196.0, 180.0, 140.0], BLACK, dice.below(99)));
        }
        1 => {
            // A bin of steel with scrap standing out of it.
            let c = metal([[86.0, 100.0, 92.0], [72.0, 86.0, 112.0], [128.0, 92.0, 50.0]][dice.below(3) as usize]);
            for z in [-d, d] {
                b.cube([-w - 0.01, high - 0.08, z - 0.025], [w + 0.01, high, z + 0.025], c);
                for k in 0..4 {
                    let x = -w + 0.08 + (wide - 0.16) * k as f32 / 3.0;
                    b.cube([x - 0.025, 0.08, z - 0.02], [x + 0.025, high, z + 0.02], c);
                }
            }
            for x in [-w, w] {
                b.cube([x - 0.025, high - 0.08, -d], [x + 0.025, high, d], c);
            }
            for _ in 0..9 {
                let (x, z) = (dice.range_f32(-w + 0.15, w - 0.15), dice.range_f32(-d + 0.15, d - 0.15));
                let tip = [x + dice.range_f32(-0.3, 0.3), high + dice.range_f32(0.03, 0.3), z + dice.range_f32(-0.2, 0.2)];
                b.tube([x, high - 0.02, z], tip, dice.range_f32(0.012, 0.045), metal([RUST, IRON, BARE][dice.below(3) as usize]));
            }
        }
        _ => {
            // Mould boxes on one another, with their lugs and pins.
            let n = (high / 0.28).round().max(2.0) as u32;
            let each = high / n as f32;
            for k in 0..n {
                let y = each * k as f32;
                let iron = metal([dice.range_f32(86.0, 124.0), 70.0, 54.0]);
                for z in [-d, d] {
                    b.cube([-w - 0.012, y + 0.02, z - 0.012], [w + 0.012, y + each - 0.02, z + 0.012], iron);
                }
                for x in [-w, w] {
                    b.cube([x - 0.012, y + 0.02, -d], [x + 0.012, y + each - 0.02, d], iron);
                    b.cube([x - 0.05, y + each * 0.35, -0.1], [x + 0.05, y + each * 0.65, 0.1], metal(IRON));
                    b.drum([x, y, 0.0], [x, y + each, 0.0], 0.022, metal(BARE));
                }
            }
            b.drum([0.15, high, 0.0], [0.15, high + 0.06, 0.0], 0.12, of(Kind::Canvas, [150.0, 126.0, 88.0]));
        }
    }
}

fn pump(dice: &mut Rng, b: &mut Build) {
    let c = metal([[74.0, 104.0, 98.0], [92.0, 104.0, 122.0]][dice.below(2) as usize]);
    b.drum([-0.45, 1.75, -0.4], [0.45, 1.75, -0.4], 0.24, c);
    for k in 0..6 {
        let x = -0.35 + 0.14 * k as f32;
        b.drum([x, 1.75, -0.4], [x + 0.04, 1.75, -0.4], 0.27, c);
    }
    b.cube([-0.6, 1.5, -0.62], [0.6, 1.54, -0.18], metal(IRON));
    b.tube([0.45, 1.75, -0.4], [0.75, 1.75, -0.4], 0.05, metal(BARE));
    for x in [-0.6, 0.4] {
        b.tube([x, 1.5, 0.35], [x, 2.3, 0.35], 0.1, metal([112.0, 74.0, 52.0]));
        b.drum([x, 1.68, 0.35], [x, 1.76, 0.35], 0.16, metal(IRON));
    }
    b.tube([-0.6, 2.3, 0.35], [0.4, 2.3, 0.35], 0.1, metal([112.0, 74.0, 52.0]));
    for z in [-0.72f32, 0.72] {
        b.drum([0.2, 0.9, z - 0.02 * z.signum()], [0.2, 0.9, z + 0.05 * z.signum()], 0.17, metal([150.0, 44.0, 32.0]));
        b.drum([-0.45, 1.15, z], [-0.45, 1.15, z + 0.04 * z.signum()], 0.11, metal(BARE));
        b.drum([-0.45, 1.15, z + 0.04 * z.signum()], [-0.45, 1.15, z + 0.046 * z.signum()], 0.09, plain([214.0, 210.0, 196.0]));
        rivets(b, [-0.85, 1.42, z], [0.85, 1.42, z], 10);
        rivets(b, [-0.85, 0.1, z], [0.85, 0.1, z], 10);
    }
}

fn bench(dice: &mut Rng, b: &mut Build, long: f32) {
    let h = long / 2.0;
    // Its steel edge and legs, a drawer, and oil on the top.
    for z in [-0.46f32, 0.46] {
        b.cube([-h, 0.79, z - 0.012], [h, 0.86, z + 0.012], metal(IRON));
        b.cube([-h + 0.3, 0.62, z - 0.01], [-h + 0.85, 0.77, z + 0.01], metal([92.0, 104.0, 112.0]));
        b.tube([-h + 0.45, 0.7, z + 0.02 * z.signum()], [-h + 0.7, 0.7, z + 0.02 * z.signum()], 0.01, metal(BARE));
    }
    // A vice at one end.
    let v = h - 0.25;
    b.cube([v - 0.1, 0.85, 0.22], [v + 0.1, 0.95, 0.46], metal([64.0, 90.0, 120.0]));
    b.cube([v - 0.13, 0.95, 0.4], [v + 0.13, 1.05, 0.44], metal(IRON));
    b.cube([v - 0.13, 0.95, 0.48], [v + 0.13, 1.05, 0.52], metal(IRON));
    b.tube([v - 0.15, 0.9, 0.53], [v + 0.15, 0.9, 0.53], 0.012, metal(BARE));
    // A small machine, and tools lying about.
    let m = -h * 0.35;
    if dice.below(2) == 0 {
        b.cube([m - 0.4, 0.85, -0.18], [m + 0.4, 0.92, 0.05], metal(GREEN));
        b.cube([m - 0.4, 0.92, -0.2], [m - 0.18, 1.14, 0.08], metal(GREEN));
        b.drum([m - 0.18, 1.04, -0.06], [m - 0.1, 1.04, -0.06], 0.08, metal(BARE));
        b.tube([m - 0.1, 1.04, -0.06], [m + 0.25, 1.04, -0.06], 0.03, metal(BARE));
        b.cube([m + 0.25, 0.92, -0.14], [m + 0.38, 1.1, 0.02], metal(GREEN));
    } else {
        b.drum([m, 0.85, -0.1], [m, 0.89, -0.1], 0.18, metal(IRON));
        b.tube([m, 0.89, -0.18], [m, 1.5, -0.18], 0.035, metal(BARE));
        b.cube([m - 0.09, 1.32, -0.24], [m + 0.09, 1.52, 0.1], metal(GREEN));
        b.tube([m, 1.32, 0.02], [m, 1.1, 0.02], 0.018, metal(BARE));
        for a in [-0.14, 0.0, 0.14] {
            b.tube([m + 0.09, 1.4, -0.06], [m + 0.22, 1.4 + a, -0.06], 0.008, metal(IRON));
        }
    }
    for _ in 0..7 {
        let (x, z) = (dice.range_f32(-h + 0.15, h - 0.5), dice.range_f32(0.08, 0.38));
        let a = dice.range_f32(-1.2, 1.2);
        match dice.below(3) {
            0 => b.tube([x, 0.87, z], [x + 0.2 * a.cos(), 0.87, z + 0.2 * a.sin()], 0.012, metal(BARE)),
            1 => {
                b.tube([x, 0.87, z], [x + 0.22 * a.cos(), 0.87, z + 0.22 * a.sin()], 0.014, of(Kind::Timber, WOOD));
                b.cube([x - 0.05, 0.85, z - 0.03], [x + 0.03, 0.91, z + 0.03], metal(IRON));
            }
            _ => b.drum([x, 0.85, z], [x, 0.85 + dice.range_f32(0.05, 0.14), z], 0.045, metal([[150.0, 52.0, 40.0], [52.0, 80.0, 124.0], BARE][dice.below(3) as usize])),
        }
    }
}

fn mess(dice: &mut Rng, b: &mut Build, long: f32) {
    let h = long / 2.0;
    for _ in 0..4 + dice.below(5) {
        let (x, z) = (dice.range_f32(-h + 0.2, h - 0.2), dice.range_f32(-0.3, 0.3));
        match dice.below(4) {
            0 => b.drum([x, 0.85, z], [x, 0.96, z], 0.042, plain([[202.0, 198.0, 186.0], [60.0, 90.0, 130.0], [150.0, 60.0, 50.0]][dice.below(3) as usize])),
            1 => b.drum([x, 0.85, z], [x, 0.865, z], 0.12, plain([196.0, 196.0, 188.0])),
            2 => {
                b.drum([x, 0.85, z], [x, 1.07, z], 0.04, of(Kind::Glass, [80.0, 120.0, 70.0]));
                b.drum([x, 1.07, z], [x, 1.14, z], 0.014, of(Kind::Glass, [80.0, 120.0, 70.0]));
            }
            _ => b.cube([x - 0.1, 0.85, z - 0.14], [x + 0.1, 0.853, z + 0.14], printed([200.0, 196.0, 180.0], [60.0, 60.0, 66.0], dice.below(99))),
        }
    }
}

fn column(b: &mut Build, high: f32) {
    let plate = metal([104.0, 100.0, 92.0]);
    for y in [0.0, high - 0.06] {
        b.cube([-0.36, y, -0.36], [0.36, y + 0.06, 0.36], plate);
        for (x, z) in [(-0.3, -0.3), (0.3, -0.3), (-0.3, 0.3), (0.3, 0.3)] {
            b.drum([x, y + 0.06, z], [x, y + 0.1, z], 0.035, metal(IRON));
        }
    }
    // Its flanges and their rivets.
    for z in [-0.27f32, 0.27] {
        for x in [-0.23, 0.23] {
            b.cube([x - 0.045, 0.06, z - 0.02], [x + 0.045, high - 0.06, z + 0.02], plate);
            rivets(b, [x, 1.2, z + 0.025 * z.signum()], [x, high - 0.4, z + 0.025 * z.signum()], 6);
        }
        for k in 0..6 {
            b.cube([-0.26, 0.08 + 0.17 * k as f32, z - 0.012], [0.26, 0.165 + 0.17 * k as f32, z + 0.012], plain(if k % 2 == 0 { YELLOW } else { BLACK }));
        }
    }
    for x in [-0.27, 0.27] {
        for k in 0..6 {
            b.cube([x - 0.012, 0.08 + 0.17 * k as f32, -0.26], [x + 0.012, 0.165 + 0.17 * k as f32, 0.26], plain(if k % 2 == 0 { YELLOW } else { BLACK }));
        }
        // Bars across, as on a built column.
        let mut y = 1.3;
        while y < high - 0.9 {
            super::outdoor_things::beam(b, [x, y, -0.24], [x, y + 0.5, 0.24], 0.06, 0.015, plate);
            y += 0.6;
        }
    }
}

fn crane(b: &mut Build, span: f32, drop: f32) {
    let h = span / 2.0;
    let paint = metal([206.0, 156.0, 30.0]);
    // Two girders along x, cross ties, and the carriages at their ends on the runways.
    for z in [-0.35, 0.35] {
        b.cube([-h, 0.0, z - 0.09], [h, 0.06, z + 0.09], paint);
        b.cube([-h, 0.06, z - 0.015], [h, 0.44, z + 0.015], paint);
        b.cube([-h, 0.44, z - 0.09], [h, 0.5, z + 0.09], paint);
        let mut x = -h + 0.6;
        while x < h {
            b.cube([x, 0.06, z - 0.07], [x + 0.03, 0.44, z + 0.07], paint);
            x += 1.5;
        }
    }
    for x in [-h + 0.15, h - 0.15] {
        b.cube([x - 0.15, -0.05, -0.75], [x + 0.15, 0.3, 0.75], metal(IRON));
        for z in [-0.6, 0.6] {
            b.drum([x - 0.18, -0.05, z], [x + 0.18, -0.05, z], 0.14, metal(BARE));
        }
    }
    // The crab, its cable and the hook, and the box that hangs on its cord.
    let at = -h * 0.3;
    b.cube([at - 0.5, 0.5, -0.55], [at + 0.5, 0.8, 0.55], metal([70.0, 74.0, 78.0]));
    b.drum([at, 0.62, -0.4], [at, 0.62, 0.4], 0.22, metal(IRON));
    for x in [at - 0.12, at + 0.12] {
        b.tube([x, 0.5, 0.0], [x, -drop, 0.0], 0.014, metal(IRON));
    }
    b.cube([at - 0.22, -drop - 0.34, -0.12], [at + 0.22, -drop, 0.12], metal([206.0, 156.0, 30.0]));
    b.tube([at, -drop - 0.34, 0.0], [at, -drop - 0.55, 0.0], 0.04, metal(BARE));
    let bow: Vec<V> = (0..=7).map(|k| { let a = std::f32::consts::FRAC_PI_2 - k as f32 * 0.7; [at - 0.14 + 0.14 * a.sin(), -drop - 0.68 + 0.14 * a.cos(), 0.0] }).collect();
    b.tube([at, -drop - 0.55, 0.0], bow[2], 0.038, metal(BARE));
    bow[2..].windows(2).for_each(|w| b.tube(w[0], w[1], 0.038, metal(BARE)));
    b.tube([at + 0.45, 0.5, 0.3], [at + 0.45, -drop - 1.2, 0.3], 0.01, of(Kind::Rubber, BLACK));
    b.cube([at + 0.38, -drop - 1.45, 0.25], [at + 0.52, -drop - 1.2, 0.35], metal(YELLOW));
}

fn lathe(dice: &mut Rng, b: &mut Build) {
    let c = metal([[78.0, 104.0, 88.0], [96.0, 108.0, 116.0], [110.0, 112.0, 96.0]][dice.below(3) as usize]);
    // Two feet, the tray for chips, the bed with its ways.
    for x in [-0.85, 0.72] {
        b.cube([x - 0.22, 0.0, -0.3], [x + 0.22, 0.6, 0.3], c);
    }
    b.cube([-1.08, 0.6, -0.34], [1.08, 0.66, 0.34], metal(IRON));
    b.cube([-0.55, 0.66, -0.16], [1.05, 0.86, 0.16], c);
    for z in [-0.11, 0.11] {
        b.cube([-0.55, 0.86, z - 0.035], [1.05, 0.9, z + 0.035], metal(BARE));
    }
    // The headstock with chuck and levers.
    b.cube([-1.06, 0.66, -0.24], [-0.55, 1.3, 0.24], c);
    b.drum([-0.55, 1.08, 0.0], [-0.42, 1.08, 0.0], 0.17, metal(BARE));
    b.drum([-0.42, 1.08, 0.0], [-0.34, 1.08, 0.0], 0.08, metal(IRON));
    b.tube([-0.34, 1.08, 0.0], [0.5, 1.08, 0.0], 0.045, metal(BARE));
    for x in [-0.95, -0.75] {
        b.tube([x, 1.12, 0.24], [x + 0.05, 1.24, 0.33], 0.014, metal(BLACK));
        b.ball([x + 0.05, 1.24, 0.33], 0.028, metal(BLACK));
    }
    // The carriage with its wheels, and the tail that holds the other end.
    b.cube([-0.05, 0.9, -0.2], [0.2, 1.0, 0.26], c);
    b.cube([0.02, 1.0, -0.06], [0.12, 1.1, 0.04], metal(IRON));
    b.drum([0.08, 0.82, 0.26], [0.08, 0.82, 0.31], 0.11, metal(BARE));
    b.cube([0.62, 0.9, -0.12], [0.9, 1.16, 0.12], c);
    b.tube([0.5, 1.08, 0.0], [0.62, 1.08, 0.0], 0.03, metal(BARE));
    b.drum([0.9, 1.08, 0.0], [0.96, 1.08, 0.0], 0.1, metal(BARE));
    for _ in 0..12 {
        let (x, z) = (dice.range_f32(-0.4, 0.5), dice.range_f32(-0.3, 0.3));
        b.tube([x, 0.665, z], [x + dice.range_f32(-0.08, 0.08), 0.68, z + dice.range_f32(-0.05, 0.05)], 0.006, metal([170.0, 150.0, 110.0]));
    }
}

fn drill(b: &mut Build) {
    let c = metal([96.0, 108.0, 100.0]);
    b.cube([-0.27, 0.0, -0.36], [0.27, 0.1, 0.36], c);
    b.drum([0.0, 0.1, -0.2], [0.0, 1.9, -0.2], 0.085, metal(BARE));
    b.drum([0.0, 0.86, 0.08], [0.0, 0.93, 0.08], 0.22, c);
    b.cube([-0.09, 0.84, -0.22], [0.09, 0.9, 0.08], c);
    b.cube([-0.16, 1.45, -0.34], [0.16, 1.85, 0.24], c);
    b.drum([0.0, 1.85, -0.22], [0.0, 2.02, -0.22], 0.13, metal(IRON));
    b.drum([0.0, 1.28, 0.08], [0.0, 1.45, 0.08], 0.05, metal(BARE));
    b.tube([0.0, 1.08, 0.08], [0.0, 1.28, 0.08], 0.012, metal(BARE));
    for a in [0.0f32, 2.1, 4.2] {
        let tip = [0.24, 1.6 + 0.2 * a.sin(), 0.05 + 0.2 * a.cos()];
        b.tube([0.16, 1.6, 0.05], tip, 0.009, metal(IRON));
        b.ball(tip, 0.024, metal(BLACK));
    }
}

fn moulds(dice: &mut Rng, b: &mut Build) {
    let paint = |k: f32| metal([112.0 * k, 72.0 * k, 50.0 * k]);
    for (x, y, w) in [(-0.62, 0.0, 0.6), (0.02, 0.0, 0.6), (-0.6, 0.24, 0.58), (0.04, 0.24, 0.56), (-0.3, 0.48, 0.6)] {
        let k = dice.range_f32(0.75, 1.15);
        b.cube([x, y + 0.012, -0.45], [x + w, y + 0.23, 0.45], paint(k));
        b.cube([x + 0.05, y + 0.23, -0.38], [x + w - 0.05, y + 0.24, 0.38], of(Kind::Canvas, [96.0, 82.0, 60.0]));
        for z in [-0.47, 0.47] {
            b.cube([x + w / 2.0 - 0.08, y + 0.08, z - 0.02], [x + w / 2.0 + 0.08, y + 0.15, z + 0.02], metal(IRON));
        }
    }
    // Castings cool beside them.
    for k in 0..4 {
        let (x, z) = (dice.range_f32(-0.5, 0.5), 0.58 + 0.05 * k as f32);
        b.drum([x, 0.0, z], [x, 0.09, z], dice.range_f32(0.07, 0.13), metal([150.0, 140.0, 128.0]));
        b.drum([x, 0.09, z], [x, 0.14, z], 0.045, metal(IRON));
    }
}
