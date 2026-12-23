//! First-person view of the `minecraft_like` world, and reading that view back.
//!
//! * [`render`] draws what a player sees: 1 m cubes on flat ground from an eye at
//!   1.62 m, face shading, texture, distance fog, and per-frame light and pixel noise.
//! * [`crosshair`] is the game side of a mouse click: the first thing the centre ray
//!   hits. Mining, placing and attacking go through it, never through coordinates.
//! * [`read_view`] is the agent side: it gets pixels and its own pose, nothing else.
//!
//! Our own simple look, not Minecraft's assets. Position and inventory are still read as
//! text (like the coordinate overlay), so this is a step towards `vision_only`, not all
//! of it.

use std::collections::BTreeMap;

use sandbox_world::rng::{hash2, Rng};

use crate::registry::BlockId;
use crate::render::{block_rgb, GameFrame, MOB_RGB};
use crate::state::GameState;

pub const EYE_M: f32 = 1.62;
pub const WIDTH: u32 = 320;
pub const HEIGHT: u32 = 240;
/// Focal length in pixels: a 100 degree horizontal field of view.
pub(crate) const FOCAL: f32 = 134.3;
pub(crate) const FAR_M: f32 = 28.0;
pub(crate) const SKY: [f32; 3] = [130.0, 175.0, 240.0];
pub(crate) const GROUND: [f32; 3] = [96.0, 156.0, 72.0];
/// The side of a step in the ground.
pub(crate) const EARTH: [f32; 3] = [128.0, 96.0, 64.0];
/// Brightness of the top, the z-facing and the x-facing sides.
pub(crate) const SHADE: [f32; 3] = [1.0, 0.8, 0.6];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub x: f32,
    pub z: f32,
    /// Radians; 0 looks along +x, growing towards +z.
    pub yaw: f32,
    /// Radians; negative looks down.
    pub pitch: f32,
}

impl Pose {
    /// Look at a point from here.
    pub fn aim(x: f32, z: f32, at: (f32, f32, f32)) -> Pose {
        let (dx, dy, dz) = (at.0 - x, at.1 - EYE_M, at.2 - z);
        Pose { x, z, yaw: dz.atan2(dx), pitch: dy.atan2((dx * dx + dz * dz).sqrt()) }
    }

    /// World direction of the ray through a pixel position.
    pub(crate) fn ray(&self, px: f32, py: f32) -> [f32; 3] {
        let right = (px - WIDTH as f32 / 2.0) / FOCAL;
        let up = (HEIGHT as f32 / 2.0 - py) / FOCAL;
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        let ahead = cp - up * sp;
        [ahead * cy - right * sy, sp + up * cp, ahead * sy + right * cy]
    }
}

/// Light of one frame: a level, a colour cast and noise.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub seed: u64,
    pub min_level: f32,
    pub noise: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Block(i32, i32),
    Mob(u32),
    Ground(i32, i32),
}

struct Trace {
    hit: Hit,
    distance: f32,
    face: usize,
    /// Position on the face, for the texture.
    uv: (f32, f32),
}

#[derive(Clone, Copy)]
enum Cube {
    Block(BlockId),
    Mob(u32),
}

/// Texels along one side of a pack's tile.
const TILE: usize = 16;

/// What a surface is made of, for a texture pack.
#[derive(Clone, Copy)]
enum Stuff {
    Block(BlockId),
    Mob,
    Ground,
    Earth,
}

/// The textures of one pack. Colours and patterns change from pack to pack; what a thing
/// looks like in words does not: a log is striped wood, an ore is stone with spots of its
/// metal, gravel is pebbles, a mob is green with dark eyes. A fixed table of colours cannot
/// read it; knowing what things look like can.
struct Pack {
    tiles: Vec<[[f32; 3]; TILE * TILE]>,
}

impl Pack {
    const KINDS: usize = BlockId::ALL.len() + 3;

    fn index(stuff: Stuff) -> usize {
        match stuff {
            Stuff::Block(b) => b as usize,
            Stuff::Mob => BlockId::ALL.len(),
            Stuff::Ground => BlockId::ALL.len() + 1,
            Stuff::Earth => BlockId::ALL.len() + 2,
        }
    }

    fn new(pack: u64) -> Pack {
        Pack { tiles: (0..Self::KINDS).map(|kind| Self::tile(pack, kind)).collect() }
    }

    fn tile(pack: u64, kind: usize) -> [[f32; 3]; TILE * TILE] {
        let mut rng = Rng::new(pack.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (kind as u64 + 1).wrapping_mul(0xD1B5_4A32_D192_ED03));
        // Stone and the ores in it share one tint: only the spots tell them apart.
        let mut rock = Rng::new(pack.wrapping_mul(0xA24B_AED4_963E_E407) ^ 0x524F_434B);
        let tint = |rng: &mut Rng, rgb: [f32; 3]| {
            let all = rng.range_f32(0.8, 1.2);
            rgb.map(|v| (v * all * rng.range_f32(0.85, 1.15)).clamp(8.0, 245.0))
        };
        let stone = tint(&mut rock, [140.0, 140.0, 146.0]);
        let block = BlockId::ALL.get(kind).copied();
        let base = match (block, kind - BlockId::ALL.len().min(kind)) {
            (Some(BlockId::Stone | BlockId::CoalOre | BlockId::IronOre | BlockId::Furnace), _) => stone,
            (Some(BlockId::Cobblestone), _) => stone.map(|v| v * 0.85),
            (Some(BlockId::Bedrock), _) => tint(&mut rng, [70.0, 70.0, 74.0]),
            (Some(BlockId::Gravel), _) => tint(&mut rng, [150.0, 142.0, 130.0]),
            (Some(b), _) => tint(&mut rng, block_rgb(b).map(f32::from)),
            (None, 0) => tint(&mut rng, [92.0, 142.0, 82.0]),
            (None, 1) => tint(&mut rng, GROUND),
            (None, _) => tint(&mut rng, EARTH),
        };
        let mut out = [[0.0f32; 3]; TILE * TILE];
        // A slow wave plus grain on everything.
        let grain = rng.range_f32(0.04, 0.10) + if kind == BlockId::ALL.len() + 1 { 0.10 } else { 0.0 };
        let coarse: Vec<f32> = (0..25).map(|_| rng.range_f32(0.88, 1.12)).collect();
        for v in 0..TILE {
            for u in 0..TILE {
                let (gu, gv) = (u as f32 / TILE as f32 * 4.0, v as f32 / TILE as f32 * 4.0);
                let (iu, iv, fu, fv) = (gu as usize, gv as usize, gu.fract(), gv.fract());
                let c = |a: usize, b: usize| coarse[b * 5 + a];
                let wave = (c(iu, iv) * (1.0 - fu) + c(iu + 1, iv) * fu) * (1.0 - fv) + (c(iu, iv + 1) * (1.0 - fu) + c(iu + 1, iv + 1) * fu) * fv;
                let k = wave * rng.range_f32(1.0 - grain, 1.0 + grain);
                out[v * TILE + u] = base.map(|x| x * k);
            }
        }
        let mut paint = |inside: &dyn Fn(f32, f32) -> bool, rgb: [f32; 3], mix: f32| {
            for v in 0..TILE {
                for u in 0..TILE {
                    if inside((u as f32 + 0.5) / TILE as f32, (v as f32 + 0.5) / TILE as f32) {
                        let at = &mut out[v * TILE + u];
                        (0..3).for_each(|c| at[c] = at[c] * (1.0 - mix) + rgb[c] * mix);
                    }
                }
            }
        };
        let mut spots = |rng: &mut Rng, n: u32, small: f32, large: f32, rgb: [f32; 3], mix: f32| {
            for _ in 0..n {
                let (a, b, r) = (rng.range_f32(0.05, 0.95), rng.range_f32(0.05, 0.95), rng.range_f32(small, large));
                paint(&|u, v| (u - a).powi(2) + (v - b).powi(2) < r * r, rgb, mix);
            }
        };
        match block {
            Some(BlockId::CoalOre) => {
                let (n, ink) = (6 + rng.below(5), tint(&mut rng, [30.0, 30.0, 34.0]));
                spots(&mut rng, n, 0.07, 0.13, ink, 0.95);
            }
            Some(BlockId::IronOre) => {
                let (n, ink) = (6 + rng.below(5), tint(&mut rng, [216.0, 166.0, 130.0]));
                spots(&mut rng, n, 0.07, 0.13, ink, 0.95);
            }
            Some(BlockId::Obsidian) => {
                let ink = tint(&mut rng, [84.0, 50.0, 128.0]);
                spots(&mut rng, 6, 0.05, 0.12, ink, 0.7);
            }
            Some(BlockId::Gravel) => {
                for shade in [0.6, 1.3, 0.75, 1.2] {
                    spots(&mut rng, 7, 0.05, 0.10, base.map(|v| (v * shade).min(250.0)), 0.9);
                }
            }
            Some(BlockId::Bedrock) => {
                for shade in [0.3, 1.8] {
                    spots(&mut rng, 8, 0.06, 0.14, base.map(|v| v * shade), 0.9);
                }
            }
            Some(BlockId::Cobblestone) => {
                spots(&mut rng, 9, 0.10, 0.17, base.map(|v| (v * 1.3).min(250.0)), 0.9);
            }
            Some(BlockId::Log) => {
                let (n, dark) = (4 + rng.below(3), rng.range_f32(0.45, 0.7));
                paint(&|u, _| (u * n as f32).fract() < 0.4, base.map(|v| v * dark), 0.9);
            }
            Some(BlockId::Planks | BlockId::CraftingTable) => {
                paint(&|_, v| (v * 4.0).fract() < 0.25, base.map(|v| v * 0.6), 0.9);
                if block == Some(BlockId::CraftingTable) {
                    paint(&|u, v| !(0.15..0.85).contains(&u) || !(0.15..0.85).contains(&v), base.map(|v| v * 0.4), 0.9);
                }
            }
            Some(BlockId::Furnace) => paint(&|u, v| (0.2..0.8).contains(&u) && (0.15..0.6).contains(&v), [24.0, 22.0, 22.0], 0.95),
            Some(BlockId::Portal) => paint(&|u, v| ((u * 9.0).sin() + (v * 7.0 + u * 4.0).cos()) > 0.4, [190.0, 90.0, 240.0], 0.7),
            None if kind == BlockId::ALL.len() => {
                let (eye, cloth) = (tint(&mut rng, [22.0, 22.0, 26.0]), tint(&mut rng, [54.0, 74.0, 150.0]));
                paint(&|_, v| v < 0.35, cloth, 0.95);
                paint(&|u, v| ((0.15..0.4).contains(&u) || (0.6..0.85).contains(&u)) && (0.6..0.78).contains(&v), eye, 0.95);
            }
            _ => {}
        }
        out
    }

    /// Colour at a place on a face; `v` grows upwards on the sides.
    fn colour(&self, stuff: Stuff, uv: (f32, f32)) -> [f32; 3] {
        let texel = |t: f32| ((t - t.floor()) * TILE as f32) as usize % TILE;
        self.tiles[Self::index(stuff)][texel(uv.1) * TILE + texel(uv.0)]
    }
}

/// The world as a flat table, so that a ray step is one array read.
struct Scene {
    dims: (i32, i32),
    cubes: Vec<Option<Cube>>,
    heights: Vec<i32>,
}

impl Scene {
    fn new(game: &GameState) -> Self {
        let dims = game.dims;
        let mut cubes = vec![None; (dims.0.max(0) * dims.1.max(0)) as usize];
        let blocks = game.blocks.iter().map(|(at, b)| (*at, Cube::Block(*b)));
        for ((x, z), cube) in blocks.chain(game.mobs.iter().map(|m| ((m.x, m.z), Cube::Mob(m.id)))) {
            if x >= 0 && z >= 0 && x < dims.0 && z < dims.1 {
                cubes[(z * dims.0 + x) as usize] = Some(cube);
            }
        }
        let mut heights = vec![0; cubes.len()];
        for ((x, z), h) in &game.heights {
            if *x >= 0 && *z >= 0 && *x < dims.0 && *z < dims.1 {
                heights[(z * dims.0 + x) as usize] = *h;
            }
        }
        Scene { dims, cubes, heights }
    }

    fn height(&self, x: i32, z: i32) -> f32 {
        if x >= 0 && z >= 0 && x < self.dims.0 && z < self.dims.1 { self.heights[(z * self.dims.0 + x) as usize] as f32 } else { 0.0 }
    }

    /// Eye height above the zero level for a player standing at this pose.
    fn eye(&self, pose: &Pose) -> f32 {
        self.height(pose.x.floor() as i32, pose.z.floor() as i32) + EYE_M
    }

    fn at(&self, x: i32, z: i32) -> Option<Cube> {
        (x >= 0 && z >= 0 && x < self.dims.0 && z < self.dims.1).then(|| self.cubes[(z * self.dims.0 + x) as usize]).flatten()
    }
}

/// Walk the ray through the columns. Each column is ground up to its height, with at most
/// one 1 m cube (block or mob) on top.
fn trace(scene: &Scene, pose: &Pose, eye: f32, d: [f32; 3]) -> Option<Trace> {
    let (mut cx, mut cz) = (pose.x.floor() as i32, pose.z.floor() as i32);
    let step = |v: f32| if v > 0.0 { 1 } else { -1 };
    let first = |p: f32, c: i32, v: f32| if v == 0.0 { f32::INFINITY } else { (c as f32 + if v > 0.0 { 1.0 } else { 0.0 } - p) / v };
    let (mut tx, mut tz) = (first(pose.x, cx, d[0]), first(pose.z, cz, d[2]));
    let (dtx, dtz) = ((1.0 / d[0]).abs(), (1.0 / d[2]).abs());
    let (mut t, mut face) = (0.0f32, 0usize);
    let limit = FAR_M / (d[0] * d[0] + d[2] * d[2]).sqrt().max(1e-6);
    let at = |t: f32| (pose.x + d[0] * t, pose.z + d[2] * t);
    loop {
        let leave = tx.min(tz);
        let ground = scene.height(cx, cz);
        let cube = scene.at(cx, cz).map(|cube| match cube {
            Cube::Mob(id) => Hit::Mob(id),
            Cube::Block(_) => Hit::Block(cx, cz),
        });
        let y = eye + d[1] * t;
        let side = |hit: Hit, base: f32| {
            let (x, z) = at(t);
            Trace { hit, distance: t, face, uv: (if face == 1 { x } else { z }, y - base) }
        };
        if t > 0.0 && t <= limit {
            if let Some(hit) = cube.filter(|_| (ground..=ground + 1.0).contains(&y)) {
                return Some(side(hit, ground));
            }
            if y < ground {
                return Some(side(Hit::Ground(cx, cz), 0.0));
            }
        }
        if d[1] < 0.0 {
            if let Some(hit) = cube {
                let top = (ground + 1.0 - eye) / d[1];
                if top >= t && top < leave {
                    return Some(Trace { hit, distance: top, face: 0, uv: at(top) });
                }
            }
            let floor = (ground - eye) / d[1];
            if floor >= t && floor <= leave && floor <= limit {
                return Some(Trace { hit: Hit::Ground(cx, cz), distance: floor, face: 0, uv: at(floor) });
            }
        }
        if leave > limit {
            return None;
        }
        t = leave;
        if tx < tz {
            cx += step(d[0]);
            tx += dtx;
            face = 2;
        } else {
            cz += step(d[2]);
            tz += dtz;
            face = 1;
        }
    }
}

/// Draw one frame. `index` makes the light and noise differ from frame to frame.
pub fn render(game: &GameState, pose: &Pose, light: &Light, index: u64) -> GameFrame {
    render_from(game, pose, 0.0, light, index)
}

/// [`render`] with the head moved `aside` metres to the right: the second picture of a
/// stereo pair, taken one after the other by a single camera.
pub fn render_from(game: &GameState, pose: &Pose, aside: f32, light: &Light, index: u64) -> GameFrame {
    let scene = Scene::new(game);
    let eye = scene.eye(pose);
    let pose = &Pose { x: pose.x - pose.yaw.sin() * aside, z: pose.z + pose.yaw.cos() * aside, ..*pose };
    let mut rng = Rng::new(light.seed ^ index.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    let level = rng.range_f32(light.min_level, 1.0);
    let pack = (game.pack != 0).then(|| Pack::new(game.pack));
    let gain = [0; 3].map(|_| level * rng.range_f32(0.92, 1.0));
    let span = (2 * light.noise + 1).max(1) as u32;
    let mut rgb = Vec::with_capacity((WIDTH * HEIGHT * 3) as usize);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let d = pose.ray(x as f32 + 0.5, y as f32 + 0.5);
            let colour = match trace(&scene, pose, eye, d) {
                None => SKY,
                Some(t) => {
                    let base = match t.hit {
                        Hit::Ground(..) if t.face == 0 => GROUND,
                        Hit::Ground(..) => EARTH,
                        Hit::Mob(_) => MOB_RGB.map(f32::from),
                        Hit::Block(bx, bz) => match scene.at(bx, bz) {
                            Some(Cube::Block(block)) => block_rgb(block).map(f32::from),
                            _ => unreachable!("the ray hit a block"),
                        },
                    };
                    let texel = hash2(7 + t.face as u64, (t.uv.0 * 8.0).floor() as i32, (t.uv.1 * 8.0).floor() as i32);
                    let mut texture = 0.88 + 0.24 * (texel % 1000) as f32 / 999.0;
                    let base = match &pack {
                        None => base,
                        Some(pack) => {
                            texture = 1.0;
                            let stuff = match t.hit {
                                Hit::Ground(..) if t.face == 0 => Stuff::Ground,
                                Hit::Ground(..) => Stuff::Earth,
                                Hit::Mob(_) => Stuff::Mob,
                                Hit::Block(bx, bz) => match scene.at(bx, bz) {
                                    Some(Cube::Block(block)) => Stuff::Block(block),
                                    _ => unreachable!("the ray hit a block"),
                                },
                            };
                            pack.colour(stuff, t.uv)
                        }
                    };
                    let fog = (t.distance / FAR_M).clamp(0.0, 1.0).powi(2);
                    [0, 1, 2].map(|c| base[c] * SHADE[t.face] * texture * (1.0 - fog) + SKY[c] * fog)
                }
            };
            for c in 0..3 {
                let noise = rng.below(span) as i32 - light.noise;
                rgb.push(((colour[c] * gain[c]) as i32 + noise).clamp(0, 255) as u8);
            }
        }
    }
    GameFrame { width: WIDTH, height: HEIGHT, rgb }
}

/// True distance along the view axis for a pixel (tests and tuning only).
#[doc(hidden)]
pub fn true_depth(game: &GameState, pose: &Pose, px: f32, py: f32) -> Option<f32> {
    let scene = Scene::new(game);
    trace(&scene, pose, scene.eye(pose), pose.ray(px, py)).map(|t| t.distance)
}

/// What a pixel shows: the thing, its distance along the ray and its face (0 top, 1 and 2
/// sides). The truth behind a picture, for training and scoring readers only.
#[doc(hidden)]
pub fn look_up(game: &GameState, pose: &Pose, px: f32, py: f32) -> Option<(Hit, f32, usize)> {
    thread_local! {
        static LAST: std::cell::RefCell<Option<(u64, Scene)>> = const { std::cell::RefCell::new(None) };
    }
    // Asked for every pixel of a picture: keep the scene as long as the world is the same.
    let key = game.seed ^ (game.blocks.len() as u64) << 40 ^ game.mobs.iter().fold(game.tick, |k, m| k.wrapping_mul(31).wrapping_add((m.x * 64 + m.z) as u64));
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if last.as_ref().is_none_or(|(k, _)| *k != key) {
            *last = Some((key, Scene::new(game)));
        }
        let scene = &last.as_ref().expect("just set").1;
        trace(scene, pose, scene.eye(pose), pose.ray(px, py)).map(|t| (t.hit, t.distance, t.face))
    })
}

/// What the player is pointing at, within reach.
pub fn crosshair(game: &GameState, pose: &Pose) -> Option<Hit> {
    crosshairs(game)(pose)
}

/// [`crosshair`] for many aims at the same moment.
pub fn crosshairs(game: &GameState) -> impl Fn(&Pose) -> Option<Hit> {
    let scene = Scene::new(game);
    move |pose| trace(&scene, pose, scene.eye(pose), pose.ray(WIDTH as f32 / 2.0, HEIGHT as f32 / 2.0)).map(|t| t.hit)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    Block(BlockId),
    Mob,
}

/// The pixels that would show the top of one column, if it had a block.
#[derive(Clone, Copy, Default)]
struct Patch {
    colour: [f64; 3],
    /// Colour and pixel count of each quarter of the column.
    quarters: [([f64; 3], u32); 4],
    /// Fog in front of the block top, and in front of the ground seen past an empty column.
    fog_top: f64,
    fog_ground: f64,
    pixels: u32,
}

/// Light and colour cast of a frame, from the sky in it.
pub(crate) fn sky_gain(frame: &GameFrame, pose: &Pose) -> Option<[f64; 3]> {
    let mut sky = ([0.0f64; 3], 0u32);
    for y in (0..frame.height).step_by(2) {
        for x in (0..frame.width).step_by(4) {
            if pose.ray(x as f32 + 0.5, y as f32 + 0.5)[1] > 0.01 {
                let p = frame.pixel(x, y);
                (0..3).for_each(|c| sky.0[c] += p[c] as f64);
                sky.1 += 1;
            }
        }
    }
    (sky.1 >= 50).then(|| [0, 1, 2].map(|c| (sky.0[c] / sky.1 as f64 / SKY[c] as f64).max(0.05)))
}

/// Blocks further off than [`read_view`] can tell, as places worth walking to. From afar
/// a block shows its side, not its top: the side has the block's darker colours, and the
/// ground right in front of it gives the distance. Rough on purpose; look again up close.
pub fn far_blocks(shots: &[(GameFrame, Pose)], from: f32, to: f32) -> Vec<((i32, i32), BlockId)> {
    let mut out = BTreeMap::new();
    for (frame, pose) in shots {
        let Some(gain) = sky_gain(frame, pose) else { continue };
        let ahead = (pose.yaw.cos(), pose.yaw.sin());
        let (sp, cp) = pose.pitch.sin_cos();
        // Mean colour of the pixels around a point `along` metres ahead, `side` to the right.
        let sample = |along: f32, side: f32, y: f32| {
            let up = y - EYE_M;
            let depth = along * cp + up * sp;
            let (sx, sy) = (side / depth, (up * cp - along * sp) / depth);
            let (px, py) = (WIDTH as f32 / 2.0 + sx * FOCAL, HEIGHT as f32 / 2.0 - sy * FOCAL);
            (depth > 0.5 && px >= 1.0 && py >= 1.0 && px < WIDTH as f32 - 2.0 && py < HEIGHT as f32 - 2.0).then(|| {
                let mut sum = [0.0f64; 3];
                for dy in 0..2 {
                    for dx in 0..3 {
                        let p = frame.pixel(px as u32 + dx - 1, py as u32 + dy);
                        (0..3).for_each(|c| sum[c] += p[c] as f64 / gain[c] / 6.0);
                    }
                }
                sum
            })
        };
        let fogged = |rgb: [f64; 3], distance: f32| {
            let fog = (distance / FAR_M).clamp(0.0, 1.0).powi(2) as f64;
            [0, 1, 2].map(|c| rgb[c] * (1.0 - fog) + SKY[c] as f64 * fog)
        };
        let gap = |a: [f64; 3], b: [f64; 3]| (0..3).map(|c| (a[c] - b[c]).powi(2)).sum::<f64>().sqrt();
        let r = to.ceil() as i32;
        let (cx, cz) = (pose.x.floor() as i32, pose.z.floor() as i32);
        for x in cx - r..=cx + r {
            for z in cz - r..=cz + r {
                let (dx, dz) = (x as f32 + 0.5 - pose.x, z as f32 + 0.5 - pose.z);
                let distance = dx.hypot(dz);
                let (along, side) = (dx * ahead.0 + dz * ahead.1, dz * ahead.0 - dx * ahead.1);
                if !(from..=to).contains(&distance) || along < side.abs() {
                    continue;
                }
                let near = 1.0 - 0.55 / distance; // the face towards the camera
                let points: Option<Vec<_>> = [(0.3, -0.2), (0.3, 0.2), (0.55, 0.0), (0.75, -0.2), (0.75, 0.2)]
                    .iter()
                    .map(|(y, off)| sample(along * near, side * near + off, *y))
                    .collect();
                let front = 1.0 - 1.6 / distance; // the ground just before it
                let (Some(points), Some(ground)) = (points, sample(along * front, side * front, 0.0)) else { continue };
                let mean = [0, 1, 2].map(|c| points.iter().map(|p| p[c]).sum::<f64>() / points.len() as f64);
                // One face has one colour; and past its top edge something else begins.
                if points.iter().any(|p| gap(*p, mean) > 30.0) {
                    continue;
                }
                let Some(above) = sample(along, side, 1.45) else { continue };
                if gap(above, mean) < 26.0 {
                    continue;
                }
                let grass = |d: f32| fogged(GROUND.map(f64::from), d);
                if gap(ground, grass(distance - 1.6)) > 20.0 || gap(mean, grass(distance + 1.0)) < 30.0 {
                    continue;
                }
                let natural = [BlockId::Log, BlockId::Stone, BlockId::CoalOre, BlockId::IronOre, BlockId::Gravel, BlockId::Obsidian];
                let best = natural
                    .into_iter()
                    .flat_map(|b| SHADE[1..].iter().map(move |s| (b, *s as f64)))
                    .map(|(b, s)| (gap(mean, fogged(block_rgb(b).map(|v| v as f64 * s), distance)), b))
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                if let Some((_, block)) = best.filter(|b| b.0 < 14.0) {
                    out.insert((x, z), block);
                }
            }
        }
    }
    out.into_iter().collect()
}

#[derive(Default)]
pub struct Reading {
    cells: BTreeMap<(i32, i32), Patch>,
}

impl Reading {
    /// Add one frame. Every block is 1 m tall and the eye is higher, so nothing can hide
    /// the top of a block: a pixel whose ray crosses the 1 m plane inside a column shows
    /// that block's top, or something further away when the column is empty.
    pub fn add(&mut self, frame: &GameFrame, pose: &Pose, radius: f32) {
        let Some(gain) = sky_gain(frame, pose) else { return };
        for y in 0..frame.height {
            for x in 0..frame.width {
                let d = pose.ray(x as f32 + 0.5, y as f32 + 0.5);
                if d[1] >= -0.02 {
                    continue;
                }
                let t = (1.0 - EYE_M) / d[1];
                let (wx, wz) = (pose.x + d[0] * t, pose.z + d[2] * t);
                if (wx - pose.x).powi(2) + (wz - pose.z).powi(2) > (radius + 1.0).powi(2) {
                    continue;
                }
                let (fx, fz) = (wx - wx.floor(), wz - wz.floor());
                if !(0.08..=0.92).contains(&fx) || !(0.08..=0.92).contains(&fz) {
                    continue;
                }
                let fog = |t: f32| (t / FAR_M).clamp(0.0, 1.0).powi(2) as f64;
                let patch = self.cells.entry((wx.floor() as i32, wz.floor() as i32)).or_default();
                let quarter = usize::from(fx >= 0.5) * 2 + usize::from(fz >= 0.5);
                let p = frame.pixel(x, y);
                for c in 0..3 {
                    let v = p[c] as f64 / gain[c];
                    patch.colour[c] += v;
                    patch.quarters[quarter].0[c] += v;
                }
                patch.quarters[quarter].1 += 1;
                patch.fog_top += fog(t);
                patch.fog_ground += fog(-EYE_M / d[1]);
                patch.pixels += 1;
            }
        }
    }

    /// Columns read with enough pixels, and what stands on them (`None` = empty).
    pub fn columns(&self, min_pixels: u32, max_error: f64) -> Vec<((i32, i32), Option<Seen>)> {
        let known = BlockId::ALL
            .into_iter()
            .filter(|b| *b != BlockId::Grass)
            .map(|b| (Seen::Block(b), block_rgb(b).map(f64::from)))
            .chain([(Seen::Mob, MOB_RGB.map(f64::from))]);
        let known: Vec<_> = known.collect();
        self.cells
            .iter()
            .filter(|(_, patch)| patch.pixels >= min_pixels)
            .map(|(cell, patch)| {
                let n = patch.pixels as f64;
                let mean = patch.colour.map(|v| v / n);
                // Fog mixes in linearly, so the mean fog gives the exact expected mean colour.
                let error = |rgb: &[f64; 3], fog: f64| {
                    (0..3).map(|c| (mean[c] - rgb[c] * (1.0 - fog / n) - SKY[c] as f64 * fog / n).powi(2)).sum::<f64>().sqrt()
                };
                let best = known
                    .iter()
                    .map(|(seen, rgb)| (error(rgb, patch.fog_top), *seen))
                    .min_by(|a, b| a.0.total_cmp(&b.0))
                    .expect("known colours");
                // Past an empty column the camera sees the ground, or the darker side of a
                // block somewhere between the 1 m plane and the ground.
                let between = (patch.fog_top + patch.fog_ground) / 2.0;
                let sides = known.iter().flat_map(|(_, rgb)| SHADE[1..].iter().map(|s| error(&rgb.map(|v| v * *s as f64), between)));
                let empty = sides.fold(error(&GROUND.map(f64::from), patch.fog_ground), f64::min);
                // A real top has one colour all over; a mix of ground and sides does not.
                let even = patch.quarters.iter().filter(|(_, k)| *k >= 4).all(|(sum, k)| {
                    let noise = 60.0 / (*k as f64).sqrt();
                    (0..3).map(|c| (sum[c] / *k as f64 - mean[c]).powi(2)).sum::<f64>().sqrt() <= 10.0 + noise
                });
                (*cell, (best.0 <= max_error && best.0 < empty && even).then_some(best.1))
            })
            .collect()
    }
}

/// Look around in four directions and read the columns within `radius`.
pub fn read_view(shots: &[(GameFrame, Pose)], radius: f32) -> Vec<((i32, i32), Option<Seen>)> {
    let mut reading = Reading::default();
    for (frame, pose) in shots {
        reading.add(frame, pose, radius);
    }
    reading.columns(6, 14.0)
}
