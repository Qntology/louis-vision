//! What the ground, the water and the sky look like with `close`, and where the sun reaches: earth with dry and green patches, litter under
//! trees, packed roads with two ruts, sand that is wet at the water, stony slopes, small waves that mirror the sky, clouds, and the shadows
//! of all that stands. Only how things look is here: where the ground is and what hides stays with land.rs, green.rs and world.rs.
//!
//! Shadows are asked in two ways. For any point in the world every square of 4 m knows what can stand between it and the sun, and those few
//! are tried exactly ([`Outdoors::sunny`]). For the ground the answer is kept in squares that are made when somebody first looks there.

use std::sync::OnceLock;

use sandbox_world::rng::{fbm, hash2, value_noise};

use super::land::Cover;
use super::look::Style;
use super::world::{Battle, Block, Solid, CELL};

/// Marks a bush among the blocks that throw shadows.
const PLANT: u32 = 1 << 31;
/// Side of the squares that know what throws shadows into them, and of the parts they are made of.
const CAST_M: f32 = 64.0;
const PART_M: f32 = 4.0;
const PARTS: usize = 16;
/// The shadows on the ground near by and far off: side of a square in metres, and points to a side.
const CARPETS: [(f32, usize); 2] = [(32.0, 129), (64.0, 65)];
/// From here to there the near ones give way to the far ones.
const NEAR_CARPET_M: [f32; 2] = [34.0, 44.0];
/// Farther than this the ground has no shadows on it but its own.
const CARPET_M: f32 = 450.0;
/// So high above the lowest ground of a square a thing may stand and still be asked for its shadow.
const HIGHEST_M: f32 = 14.0;
/// Trees are drawn one by one as far as this; behind it woods are one dark skin over the ground.
const CANOPY_M: [f32; 2] = [300.0, 340.0];
pub const LAND_ENDS_M: f32 = 2600.0;

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// 0 up to `a`, 1 from `b`, softly between.
fn step(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A sheet of noise that can be laid side by side without a seam. Every value from 0 to 1 is as frequent as any other, so a threshold is a part of
/// the area. It is always the same sheet: looking it up is several times cheaper than making noise for every point.
fn sheet() -> &'static [f32] {
    static SHEET: OnceLock<Vec<f32>> = OnceLock::new();
    SHEET.get_or_init(|| {
        let at = |seed: u64, wave: i32, x: usize, y: usize| {
            let (u, v) = (x as f32 * wave as f32 / 256.0, y as f32 * wave as f32 / 256.0);
            let (iu, iv) = (u as i32, v as i32);
            let corner = |a: i32, b: i32| (hash2(seed, (iu + a) % wave, (iv + b) % wave) >> 40) as f32 / 16_777_216.0;
            let (fu, fv) = (step(0.0, 1.0, u - iu as f32), step(0.0, 1.0, v - iv as f32));
            let (top, low) = (corner(0, 0) * (1.0 - fu) + corner(1, 0) * fu, corner(0, 1) * (1.0 - fu) + corner(1, 1) * fu);
            top * (1.0 - fv) + low * fv
        };
        let raw: Vec<f32> = (0..256 * 256).map(|i| [(8, 0.8), (13, 0.8), (22, 0.6), (45, 0.4), (90, 0.25)].iter().map(|(wave, part)| part * at(77 + *wave as u64, *wave, i % 256, i / 256)).sum()).collect();
        let mut order: Vec<usize> = (0..raw.len()).collect();
        order.sort_by(|a, b| raw[*a].total_cmp(&raw[*b]));
        let mut even = vec![0.0; raw.len()];
        order.iter().enumerate().for_each(|(rank, i)| even[*i] = rank as f32 / 65_535.0);
        even
    })
}

/// The sheet with hills about `wave` metres wide, -0.5 to 0.5. `lies`: where it is taken from, so that two of them do not run together.
#[inline]
fn hills(sheet: &[f32], x: f32, z: f32, wave: f32, lies: f32) -> f32 {
    let by = 24.0 / wave;
    // Turned, or its squares would run along the walls.
    let (u, v) = ((x * 0.8 + z * 0.6) * by + lies * 37.3, (z * 0.8 - x * 0.6) * by + lies * 91.7);
    let (fu, fv) = (u.floor(), v.floor());
    let (iu, iv) = (fu as i32 as usize, fv as i32 as usize);
    let (fu, fv) = (u - fu, v - fv);
    let at = |a: usize, b: usize| sheet[(iv.wrapping_add(b) & 255) << 8 | iu.wrapping_add(a) & 255];
    let (top, low) = (at(0, 0) * (1.0 - fu) + at(1, 0) * fu, at(0, 1) * (1.0 - fu) + at(1, 1) * fu);
    top * (1.0 - fv) + low * fv - 0.5
}

/// What may stand between a square of 64 m and the sun.
struct Casts {
    /// Where the list of every part begins.
    from: Vec<u32>,
    ids: Vec<u32>,
    /// At the corners of the parts: how high the shadow of the hills reaches there.
    hill: Vec<f32>,
    /// The roads that run through, end to end.
    roads: Vec<[f32; 4]>,
}

/// The ground of a square, point by point: how much of the sun and of the sky reaches it, and how it rises to the east and to the north.
struct Carpet(Vec<[u8; 4]>);

/// The sky all around, looked up by direction.
struct Sky(Vec<[f32; 3]>);
const SKY_ROUND: usize = 1536;
const SKY_UP: usize = 144;

#[derive(Default)]
pub struct Outdoors {
    casts: OnceLock<Vec<OnceLock<Casts>>>,
    carpets: [OnceLock<Vec<OnceLock<Carpet>>>; 2],
    sky: OnceLock<Sky>,
}

fn squares(size: f32, side: f32) -> usize {
    (size / side).ceil() as usize
}

/// How a crown lets the sun through: 0 none of it.
fn through_leaves(at: [f32; 3], sun: [f32; 3], middle: [f32; 3], half: [f32; 2], coarse: bool, lies: f32) -> f32 {
    let from = [(at[0] - middle[0]) / half[0], (at[1] - middle[1]) / half[1], (at[2] - middle[2]) / half[0]];
    let way = [sun[0] / half[0], sun[1] / half[1], sun[2] / half[0]];
    let dot = |p: [f32; 3], q: [f32; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
    let (long, along) = (dot(way, way), dot(from, way));
    if along > 0.0 {
        return 1.0;
    }
    // How thick it is where the light goes through, 1 through the middle.
    let thick = 1.0 - (dot(from, from) - along * along / long);
    if thick <= 0.0 {
        return 1.0;
    }
    let full = step(0.0, 0.18, thick) * (0.42 + 0.48 * thick.sqrt());
    if coarse {
        return 1.0 - full;
    }
    // Along the way to the sun this place is the same, so the holes lie one behind the other for whatever stands in them.
    let (x, z) = (at[0] - at[1] * sun[0] / sun[1], at[2] - at[1] * sun[2] / sun[1]);
    1.0 - 0.96 * step(-0.13, 0.13, full - 0.5 - hills(sheet(), x, z, 1.5, lies))
}

/// How much of the sun gets past a block to a place, 0 to 1. What a place is inside of does not shade it: crowns and bushes are asked at their middle.
fn past(game: &Battle, b: &Block, at: [f32; 3], sun: [f32; 3], coarse: bool) -> f32 {
    let (mut near, mut far) = (f32::NEG_INFINITY, f32::INFINITY);
    for (o, d, lo, hi) in [(at[0], sun[0], b.lo[0], b.hi[0]), (at[1], sun[1], b.y[0], b.y[1]), (at[2], sun[2], b.lo[1], b.hi[1])] {
        let (p, q) = ((lo - o) / d, (hi - o) / d);
        (near, far) = (near.max(p.min(q)), far.min(p.max(q)));
    }
    if far <= near.max(0.0) || near <= 0.0 {
        return 1.0;
    }
    let (cx, cz, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
    match b.solid {
        Solid::Leaves => {
            let (middle, half) = ((b.y[0] + b.y[1]) / 2.0, (b.y[1] - b.y[0]) / 2.0);
            let lies = (cx + cz).fract() * 9.0;
            let part = |up: f32, wide: f32, high: f32| through_leaves(at, sun, [cx, middle + up * half, cz], [r * wide, half * high], coarse, lies);
            match super::green::crown_of(&game.land, b) {
                1 => part(-0.5, 0.95, 0.5).min(part(0.2, 0.55, 0.8)),
                2 => {
                    // Fronds: a star, where the light goes through their height.
                    let t = ((middle + 0.45 * half - at[1]) / sun[1]).max(0.0);
                    let (u, v) = (at[0] + sun[0] * t - cx, at[2] + sun[2] * t - cz);
                    let out = u.hypot(v) / r;
                    let leaf = ((u.atan2(v) * 9.0 + lies).sin() * 0.5 + 0.5) * (1.0 - 0.5 * out);
                    1.0 - 0.9 * (1.0 - step(0.85, 1.0, out)) * step(0.2, 0.55, leaf + 0.35 * (1.0 - step(0.0, 0.4, out)))
                }
                4 => part(0.5, 1.0, 0.5),
                _ => part(0.0, 1.0, 1.0),
            }
        }
        Solid::Trunk => {
            // Round, and so narrow that its edge is softer the farther the shadow falls.
            let flat = sun[0].hypot(sun[2]).max(1e-3);
            let aside = ((cx - at[0]) * sun[2] - (cz - at[2]) * sun[0]).abs() / flat;
            let soft = if coarse { 0.5 } else { 0.05 + 0.012 * near };
            1.0 - step(-soft, soft, r - aside) * (r / soft).min(1.0)
        }
        Solid::Glass => 1.0,
        // Where only a corner is in the way the edge of the shadow is soft.
        _ => 1.0 - step(0.0, (0.05 + 0.012 * near).min(0.2), far - near),
    }
}

impl Outdoors {
    fn casts(&self, game: &Battle, style: &Style, x: f32, z: f32) -> Option<&Casts> {
        let n = squares(game.land.size, CAST_M);
        let (i, j) = ((x / CAST_M).floor(), (z / CAST_M).floor());
        if i < 0.0 || j < 0.0 || i >= n as f32 || j >= n as f32 {
            return None;
        }
        let all = self.casts.get_or_init(|| (0..n * n).map(|_| OnceLock::new()).collect());
        Some(all[j as usize * n + i as usize].get_or_init(|| Casts::of(game, style, i * CAST_M, j * CAST_M)))
    }

    /// How much of the sun reaches a place at any height, 0 to 1.
    pub fn sunny(&self, game: &Battle, style: &Style, at: [f32; 3]) -> f32 {
        self.reaches(game, style, at, false)
    }

    fn reaches(&self, game: &Battle, style: &Style, at: [f32; 3], coarse: bool) -> f32 {
        let Some(casts) = self.casts(game, style, at[0], at[2]) else { return 1.0 };
        let (u, v) = ((at[0] / PART_M).rem_euclid(PARTS as f32), (at[2] / PART_M).rem_euclid(PARTS as f32));
        let (i, j) = ((u as usize).min(PARTS - 1), (v as usize).min(PARTS - 1));
        let (fu, fv) = (u - i as f32, v - j as f32);
        let hill = |a: usize, b: usize| casts.hill[(j + b) * (PARTS + 1) + i + a];
        let dark = (hill(0, 0) * (1.0 - fu) + hill(1, 0) * fu) * (1.0 - fv) + (hill(0, 1) * (1.0 - fu) + hill(1, 1) * fu) * fv;
        let mut open = step(-0.6, 1.4, at[1] - dark);
        // A little towards the sun, so that a wall does not shade its own face.
        let from = [0, 1, 2].map(|k| at[k] + style.sun[k] * 0.03);
        let part = j * PARTS + i;
        for &id in &casts.ids[casts.from[part] as usize..casts.from[part + 1] as usize] {
            if open < 0.02 {
                return 0.0;
            }
            open *= if id & PLANT != 0 {
                let Some(green) = &game.green else { continue };
                let p = &green.plants[(id & !PLANT) as usize];
                let (middle, half) = p.egg();
                if p.holds(from) { 1.0 } else { through_leaves(from, style.sun, [p.x, middle, p.z], [p.r, half], coarse, p.x.fract() * 9.0) }
            } else {
                past(game, &game.blocks[id as usize], from, style.sun, coarse)
            };
        }
        open
    }

    /// The ground at a place as it was kept: sun, sky, and how it rises to the east and to the north.
    fn carpet(&self, game: &Battle, style: &Style, which: usize, x: f32, z: f32) -> [f32; 4] {
        let (side, points) = CARPETS[which];
        let n = squares(game.land.size, side);
        let (i, j) = ((x / side).floor(), (z / side).floor());
        if i < 0.0 || j < 0.0 || i >= n as f32 || j >= n as f32 {
            return [1.0, 1.0, 0.0, 0.0];
        }
        let all = self.carpets[which].get_or_init(|| (0..n * n).map(|_| OnceLock::new()).collect());
        let kept = &all[j as usize * n + i as usize].get_or_init(|| Carpet::of(self, game, style, which, i * side, j * side)).0;
        let by = (points - 1) as f32 / side;
        let (u, v) = ((x - i * side) * by, (z - j * side) * by);
        let (a, b) = ((u as usize).min(points - 2), (v as usize).min(points - 2));
        let (fu, fv) = (u - a as f32, v - b as f32);
        let corners = [kept[b * points + a], kept[b * points + a + 1], kept[(b + 1) * points + a], kept[(b + 1) * points + a + 1]];
        let w = [(1.0 - fu) * (1.0 - fv), fu * (1.0 - fv), (1.0 - fu) * fv, fu * fv];
        let of = |k: usize| (0..4).map(|c| f32::from(corners[c][k]) * w[c]).sum::<f32>();
        [of(0) / 255.0, of(1) / 255.0, (of(2) - 128.0) / 80.0, (of(3) - 128.0) / 80.0]
    }

    /// The sky in a direction, one long.
    pub fn sky(&self, style: &Style, d: [f32; 3]) -> [f32; 3] {
        let sky = &self.sky.get_or_init(|| Sky::of(style)).0;
        let u = (d[0].atan2(d[2]) / std::f32::consts::TAU).rem_euclid(1.0) * SKY_ROUND as f32;
        let v = (d[1].max(0.0).sqrt() * (SKY_UP - 1) as f32).min(SKY_UP as f32 - 1.001);
        let (i, j) = (u as usize, v as usize);
        let (fu, fv) = (u - i as f32, v - j as f32);
        let at = |a: usize, b: usize| sky[(j + b) * SKY_ROUND + (i + a) % SKY_ROUND];
        mix(mix(at(0, 0), at(1, 0), fu), mix(at(0, 1), at(1, 1), fu), fv)
    }

    /// The sky must not be made for the first time by many at once.
    pub fn prepare(&self, style: &Style) {
        self.sky.get_or_init(|| Sky::of(style));
        sheet();
    }

    /// Land or water at a place on the ground, in its light but without the haze. `focal`: points of the picture to a unit of tangent.
    pub fn earth(&self, game: &Battle, style: &Style, eye: [f32; 3], focal: f32, x: f32, z: f32) -> [f32; 3] {
        let bed = game.land.height(x, z);
        let to = [x - eye[0], bed.max(0.0) - eye[1], z - eye[2]];
        let far = to.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.1);
        let flat = to[0].hypot(to[2]);
        let lie = if flat > CARPET_M {
            let rise = |dx: f32, dz: f32| (game.land.height(x + dx, z + dz) - game.land.height(x - dx, z - dz)) / 16.0;
            [1.0, 1.0, rise(8.0, 0.0), rise(0.0, 8.0)]
        } else {
            let t = step(NEAR_CARPET_M[0], NEAR_CARPET_M[1], flat);
            if t <= 0.0 {
                self.carpet(game, style, 0, x, z)
            } else if t >= 1.0 {
                self.carpet(game, style, 1, x, z)
            } else {
                let (a, b) = (self.carpet(game, style, 0, x, z), self.carpet(game, style, 1, x, z));
                std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
            }
        };
        if bed < 0.0 {
            return self.water(style, to, far, focal, x, z, -bed, lie);
        }
        self.land(game, style, to, far, focal, [x, bed, z], lie)
    }

    #[allow(clippy::too_many_arguments)]
    fn land(&self, game: &Battle, style: &Style, to: [f32; 3], far: f32, focal: f32, [x, bed, z]: [f32; 3], [open, above, east, north]: [f32; 4]) -> [f32; 3] {
        let long = (1.0 + east * east + north * north).sqrt();
        let normal = [-east / long, 1.0 / long, -north / long];
        // Metres of ground in one point of the picture, away from the eye.
        let faces = (-(to[0] * normal[0] + to[1] * normal[1] + to[2] * normal[2]) / far).max(0.02);
        let point = far / focal / faces.powf(0.6);
        let s = sheet();
        // Hills of the sheet that are smaller than some points are left out.
        let rough = |wave: f32, lies: f32| {
            let part = 1.5 - 4.2 * point / wave;
            if part <= 0.0 { 0.0 } else { hills(s, x, z, wave, lies) * part.min(1.0) }
        };
        let (broad, patch, tuft, clod, fine) = (hills(s, x, z, 38.0, 1.0), rough(7.0, 2.0), rough(1.6, 3.0), rough(0.42, 4.0), rough(0.13, 5.0));
        // Grains, and in grass the threads of it, a hand long and a finger wide.
        let grains = rough(0.045, 14.0);
        let part = (1.5 - 4.2 * point / 0.1).clamp(0.0, 1.0);
        let thread = if part > 0.0 { hills(s, x * 0.4, z * 1.25, 0.10, 13.0) * part } else { 0.0 };
        // What covers it: the four nearest corners, their borders bent and broken up.
        let (wx, wz) = (x + 2.6 * patch + 1.1 * tuft, z + 2.6 * rough(6.0, 6.0) + 1.1 * rough(1.5, 7.0));
        let mut is = [0.0f32; 5];
        {
            let (u, v) = (wx / PART_M, wz / PART_M);
            let (iu, iv) = (u.floor(), v.floor());
            let (fu, fv) = (step(0.1, 0.9, u - iu), step(0.1, 0.9, v - iv));
            for (a, b, w) in [(0.0, 0.0, (1.0 - fu) * (1.0 - fv)), (1.0, 0.0, fu * (1.0 - fv)), (0.0, 1.0, (1.0 - fu) * fv), (1.0, 1.0, fu * fv)] {
                is[game.land.cover((iu + a) * PART_M, (iv + b) * PART_M) as usize] += w;
            }
        }
        let [mut field, forest, mut sand, beside, village] = is;
        // Steep ground is bare stone and earth, and low ground at the water is sand whatever grows behind it.
        let steep = step(0.38, 0.75, east.hypot(north) + 0.25 * patch + 0.12 * tuft) * (1.0 - sand);
        let beach = step(0.85, 0.35, bed + 0.5 * patch + 0.25 * tuft);
        sand += (1.0 - sand) * beach;
        let rest = 1.0 - beach;
        let mut verge = beside * rest;
        // The road by its true middle, not by the corners it was marked at.
        let mut road = 0.0f32;
        let mut rut = 0.0f32;
        if beside + village > 0.02 && far < CARPET_M {
            if let Some(casts) = self.casts(game, style, x, z) {
                for r in &casts.roads {
                    let (dx, dz) = (r[2] - r[0], r[3] - r[1]);
                    let wide = dx.hypot(dz).max(1.0);
                    let t = ((x - r[0]) * dx + (z - r[1]) * dz) / (wide * wide);
                    let off = ((x - r[0]) * dz - (z - r[1]) * dx) / wide;
                    if !(0.0..=1.0).contains(&t) || off.abs() > 5.5 {
                        continue;
                    }
                    // It winds a little.
                    let off = off + 0.7 * hills(s, x, z, 30.0, 8.0);
                    let is = step(3.0, 2.2, off.abs() + 0.9 * tuft + 0.8 * clod);
                    if is >= road {
                        road = is;
                        let track = (off.abs() - 0.82).abs();
                        rut = step(0.42, 0.1, track + 0.16 * clod) * (1.0 - step(0.12, 0.45, point));
                    }
                }
            }
        }
        road *= 1.0 - 0.45 * village;
        // Off the road what was marked as road is grass again, with gravel at the edge.
        let edge = step(0.0, 0.4, road) * (1.0 - road);
        field += verge * (1.0 - edge);
        verge *= edge;

        let grass = mix(mix([104.0, 106.0, 58.0], [128.0, 120.0, 72.0], (0.5 + broad + 0.6 * patch).clamp(0.0, 1.0)), [84.0, 92.0, 48.0], (0.5 * tuft + clod).max(0.0) * 1.3).map(|v| v * (1.0 + 0.5 * thread));
        let grass = [0, 1, 2].map(|k| grass[k] * (1.0 + (style.leaf[k] - 1.0) * 0.8));
        let dry = mix([158.0, 138.0, 92.0], [132.0, 112.0, 74.0], (0.5 + clod + 0.9 * thread).clamp(0.0, 1.0));
        let soil = mix([130.0, 110.0, 82.0], [100.0, 83.0, 62.0], (0.5 + 0.7 * clod + 0.5 * tuft).clamp(0.0, 1.0));
        let meadow = mix(mix(grass, dry, step(0.02, 0.42, broad * 0.5 + 0.8 * patch + 0.4 * tuft)), soil, step(0.24, 0.5, 0.9 * tuft + 0.5 * clod + 0.2 * patch) * 0.8);
        // From far one sees what stands on it more than the earth between.
        let overgrown = step(45.0, 110.0, far) * 0.65;
        let meadow = mix(meadow, grass, overgrown);
        let litter = || {
            // Leaves of three ages, each as large as a hand.
            let leaf = rough(0.17, 9.0) + 0.4 * clod;
            let c = mix([112.0, 92.0, 66.0], [78.0, 66.0, 48.0], step(-0.1, 0.3, leaf));
            let c = mix(c, [156.0, 130.0, 88.0], step(0.3, 0.42, -leaf) * 0.7);
            mix(c, grass, step(-0.12, 0.3, patch + 0.6 * tuft + 0.3 * clod) * (0.75 - overgrown) + overgrown)
        };
        let shore = || {
            let ripple = if point < 0.12 { ((x * 0.6 + z * 0.8) * 13.0 + 9.0 * patch + 5.0 * tuft).sin() * (1.0 - point / 0.12) * step(0.3, 0.7, bed) } else { 0.0 };
            let c = mix([208.0, 190.0, 150.0], [186.0, 164.0, 124.0], (0.5 + 0.7 * patch + 0.35 * tuft).clamp(0.0, 1.0)).map(|v| v * (1.0 + 0.035 * ripple + 0.1 * fine + 0.05 * clod));
            // What the last tide left, and below it the sand is wet.
            let c = mix(c, [104.0, 84.0, 58.0], step(0.1, 0.02, (bed - 0.62 - 0.24 * patch - 0.1 * tuft).abs()) * step(0.0, 0.35, clod + 0.5 * tuft + 0.5 * fine) * 0.55);
            let wet = step(0.34, 0.12, bed + 0.16 * patch + 0.05 * tuft);
            mix(c, [c[0] * 0.68, c[1] * 0.68, c[2] * 0.71], wet)
        };
        let yard = || mix(mix([152.0, 132.0, 100.0], [128.0, 110.0, 82.0], (0.5 + 0.8 * patch + 0.4 * tuft).clamp(0.0, 1.0)), meadow, step(0.12, 0.4, 0.7 * patch + 0.6 * tuft + 0.3 * broad) * step(0.55, 0.8, above) * 0.8);
        let track = || {
            let c = mix([178.0, 158.0, 124.0], [150.0, 130.0, 100.0], (0.5 + 0.6 * patch + 0.5 * tuft + 0.3 * clod).clamp(0.0, 1.0));
            let c = mix(c, [c[0] * 0.84, c[1] * 0.82, c[2] * 0.8], rut);
            // Between the ruts something still grows.
            mix(c, meadow, (1.0 - rut) * step(0.18, 0.45, tuft + 0.4 * clod) * 0.55)
        };
        let gravel = || mix([150.0, 138.0, 118.0], [112.0, 100.0, 84.0], (0.5 + 1.1 * clod + 0.7 * fine).clamp(0.0, 1.0));
        let stony = || mix(mix([146.0, 134.0, 116.0], [106.0, 94.0, 80.0], (0.5 + 0.8 * tuft + 0.8 * clod).clamp(0.0, 1.0)), soil, step(0.0, 0.4, patch) * 0.6);

        let mut c = [0.0f32; 3];
        let mut all = 0.0;
        for (w, m) in [(field * rest, &(|| meadow) as &dyn Fn() -> [f32; 3]), (forest * rest, &litter), (sand, &shore), (verge, &gravel), (village * rest, &yard)] {
            if w > 0.004 {
                let m = m();
                all += w;
                (0..3).for_each(|k| c[k] += w * m[k]);
            }
        }
        let mut c = c.map(|v| v / all.max(1e-3));
        if steep > 0.0 {
            c = mix(c, stony(), steep * 0.85);
        }
        if road > 0.0 {
            c = mix(c, track(), road);
        }
        c = c.map(|v| v * (1.0 + 0.16 * fine + 0.08 * clod + 0.2 * grains));
        // How bumpy it is: the sheet a little towards the sun is higher or lower.
        let mut bump = 0.0;
        if point < 0.2 {
            let (tx, tz) = (style.sun[0], style.sun[2]);
            let dents = |wave: f32, lies: f32, here: f32| {
                let part = (1.5 - 4.2 * point / wave).clamp(0.0, 1.0);
                if part <= 0.0 { 0.0 } else { here - hills(s, x + tx * wave * 0.16, z + tz * wave * 0.16, wave, lies) * part }
            };
            let smooth = 1.0 - 0.55 * sand - 0.5 * rut;
            bump = (0.9 * dents(0.42, 4.0, clod) + 0.7 * dents(0.13, 5.0, fine) + 0.5 * dents(0.045, 14.0, grains)) * smooth + 0.5 * dents(1.6, 3.0, tuft);
        }
        let mut dip = 1.0;
        if point < 0.035 {
            let many = 0.10 + 0.5 * verge + 0.35 * steep + 0.22 * road * (1.0 - rut) + 0.12 * village - 0.08 * sand - 0.08 * forest;
            let part = 1.0 - step(0.015, 0.035, point);
            pebble(x, z, many, style, &mut c, &mut bump, &mut dip, part);
        }
        let sky = style.light(normal, 0.0);
        let full = style.light(normal, 1.0);
        // Hollows between clods see less of the sky, and what the sun shines on beside a shadow throws warm light into it.
        let above = above * dip * (1.0 + 0.22 * clod + 0.16 * tuft.min(0.0) + 0.2 * fine);
        let out = [0, 1, 2].map(|k| c[k] * (sky[k] * above * (1.0 + (1.0 - open) * [0.24, 0.13, 0.0][k]) + (full[k] - sky[k]) * open * (1.0 + 1.15 * bump).clamp(0.4, 1.6) * (0.5 + 0.5 * dip)));
        // Woods far off: their tops, for the trees are not drawn one by one there.
        let wood = forest * rest * step(CANOPY_M[0], CANOPY_M[1], to[0].hypot(to[2]));
        if wood > 0.0 {
            let leaf = [0, 1, 2].map(|k| [72.0, 88.0, 46.0][k] * style.leaf[k]);
            let lumps = 0.86 + 0.5 * hills(s, x, z, 14.0, 11.0) + 0.3 * hills(s, x, z, 5.0, 12.0);
            return mix(out, [0, 1, 2].map(|k| leaf[k] * full[k] * lumps), wood);
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn water(&self, style: &Style, to: [f32; 3], far: f32, focal: f32, x: f32, z: f32, deep: f32, [open, _, _, _]: [f32; 4]) -> [f32; 3] {
        let s = sheet();
        let v = to.map(|t| -t / far);
        let point = far / focal / v[1].max(0.02).powf(0.7);
        // Slopes of the waves: long ones across the wind and small ones over them.
        let mut lean = [0.0f32; 2];
        let mut lost = 0.0;
        for (wave, high, lies) in [(6.5f32, 0.15f32, 21.0f32), (1.9, 0.17, 22.0), (0.5, 0.15, 23.0)] {
            let part = (1.3 - 18.0 * point / wave).clamp(0.0, 1.0);
            lost += high * (1.0 - part);
            if part > 0.0 {
                let d = wave * 0.12;
                let at = |a: f32, b: f32| hills(s, x * 0.7 + a, z * 1.25 + b, wave, lies);
                let here = at(0.0, 0.0);
                lean[0] += (at(d, 0.0) - here) * high * part * 1.7;
                lean[1] += (at(0.0, d) - here) * high * part * 1.7;
            }
        }
        // No waves to speak of where it is a hand deep.
        let calm = 0.35 + 0.65 * step(0.1, 1.2, deep);
        let lean = lean.map(|l| l * calm);
        let long = (1.0 + lean[0] * lean[0] + lean[1] * lean[1]).sqrt();
        let n = [-lean[0] / long, 1.0 / long, -lean[1] / long];
        let faces = (v[0] * n[0] + v[1] * n[1] + v[2] * n[2]).max(0.0);
        // Waves too small to be told apart turn some of the surface to the eye all the same.
        let mirror = 0.02 + 0.98 * (1.0 - (faces + 0.05 + 0.25 * lost).min(1.0)).powi(5);
        let back = [0, 1, 2].map(|k| 2.0 * faces * n[k] - v[k]);
        let up = [back[0], back[1].abs() + 0.25 * lost + 0.03, back[2]];
        let long = up.iter().map(|k| k * k).sum::<f32>().sqrt();
        let sky = self.sky(style, up.map(|k| k / long));
        let light = style.light([0.0, 1.0, 0.0], open);
        // Sand shines through where it is shallow; red goes first.
        let way = deep * (1.0 + 0.35 / (0.35 + v[1]));
        let through = [1.5f32, 0.52, 0.46].map(|k| (-k * way).exp());
        let sand = [134.0 * (1.0 + 0.12 * hills(s, x, z, 2.0, 24.0)), 124.0, 100.0];
        let body = mix([40.0, 104.0, 108.0], [16.0, 58.0, 84.0], step(0.6, 3.6, deep));
        let below = [0, 1, 2].map(|k| (sand[k] * through[k] + body[k] * (1.0 - through[k])) * light[k]);
        let mut c = mix(below, sky, mirror);
        // The sun on the small faces that throw it to the eye.
        let glint = (0..3).map(|k| up[k] / long * style.sun[k]).sum::<f32>().max(0.0);
        let part = (1.3 - 14.0 * point / 1.3).clamp(0.0, 1.0);
        let broken = 0.25 + (step(0.05, 0.5, hills(s, x, z * 1.6, 1.3, 25.0)) - 0.25) * part;
        let shine = (glint.powi(300) * 1.6 + glint.powi(40) * 0.4 * broken) * open;
        (0..3).for_each(|k| c[k] += 255.0 * style.sunlight[k] * 1.3 * shine);
        // Foam where it runs out, in torn lines.
        let lace = 0.55 * hills(s, x, z, 2.6, 26.0) + 0.45 * hills(s, x, z, 0.7, 27.0);
        let line = |at: f32, wide: f32| step(wide, wide * 0.3, (deep - at - 0.22 * lace).abs());
        let foam = (line(0.03, 0.05) * 0.8).max(line(0.30, 0.05) * step(-0.05, 0.25, lace) * 0.55) * (1.0 - step(0.08, 0.6, point));
        mix(c, [228.0, 232.0, 230.0].map(|k: f32| k * light[1].min(1.0)), foam)
    }
}

/// How far the tops of a wood stand over the ground where its trees are no longer drawn one by one.
pub fn canopy(game: &Battle, x: f32, z: f32, bed: f32, far: f32) -> f32 {
    if far < CANOPY_M[0] || bed < 0.5 || game.land.cover(x, z) != Cover::Forest {
        return 0.0;
    }
    step(CANOPY_M[0], CANOPY_M[1], far) * (4.6 + 4.0 * hills(sheet(), x, z, 14.0, 11.0) + 2.4 * hills(sheet(), x, z, 5.0, 12.0))
}

/// A small stone here and there: its lit side, its dark side, and the dark at its foot.
#[allow(clippy::too_many_arguments)]
fn pebble(x: f32, z: f32, many: f32, style: &Style, c: &mut [f32; 3], bump: &mut f32, dip: &mut f32, part: f32) {
    const WIDE: f32 = 0.24;
    let (i, j) = ((x / WIDE).floor(), (z / WIDE).floor());
    let dice = hash2(91, i as i32, j as i32);
    let of = |shift: u32| (dice >> shift & 255) as f32 / 255.0;
    if of(0) > many {
        return;
    }
    let r = 0.012 + 0.042 * of(8) * of(16) * of(56);
    let (px, pz) = ((i + 0.3 + 0.4 * of(24)) * WIDE, (j + 0.3 + 0.4 * of(32)) * WIDE);
    let turn = of(40) * 3.1;
    let (u, v) = ((x - px) * turn.cos() + (z - pz) * turn.sin(), ((z - pz) * turn.cos() - (x - px) * turn.sin()) * 1.45);
    // No two alike, and none quite round.
    let off = u.hypot(v) / r * (1.0 + 0.16 * (u.atan2(v) * 3.0 + of(48) * 9.0).sin());
    if off < 1.0 {
        let is = step(1.0, 0.8, off) * part;
        *c = mix(*c, mix(mix([170.0, 160.0, 142.0], [118.0, 107.0, 94.0], of(48)), *c, 0.35), is);
        *bump = *bump * (1.0 - is) + is * 0.45 * ((x - px) * style.sun[0] + (z - pz) * style.sun[2]) / r;
    } else {
        *dip = 1.0 - 0.32 * step(1.6, 0.9, off) * part;
    }
}

impl Casts {
    fn of(game: &Battle, style: &Style, x0: f32, z0: f32) -> Self {
        let land = &game.land;
        let sun = style.sun;
        let slant = [sun[0] / sun[1], sun[2] / sun[1]];
        let climb = sun[1] / sun[0].hypot(sun[2]).max(1e-3);
        let flat = sun[0].hypot(sun[2]).max(1e-3);
        let mut hill = Vec::with_capacity((PARTS + 1) * (PARTS + 1));
        let mut lowest = f32::INFINITY;
        for j in 0..=PARTS {
            for i in 0..=PARTS {
                let (x, z) = (x0 + i as f32 * PART_M, z0 + j as f32 * PART_M);
                lowest = lowest.min(land.surface(x, z));
                let (mut dark, mut t) = (f32::NEG_INFINITY, 5.0f32);
                while t < 260.0 && t * climb < 110.0 {
                    dark = dark.max(land.surface(x + sun[0] / flat * t, z + sun[2] / flat * t) - t * climb);
                    t += 3.0 + t * 0.12;
                }
                hill.push(dark);
            }
        }
        // Whatever stands towards the sun within reach of its shadow.
        let reach = [slant[0] * HIGHEST_M, slant[1] * HIGHEST_M];
        let (lo, hi) = ([x0 + reach[0].min(0.0), z0 + reach[1].min(0.0)], [x0 + CAST_M + reach[0].max(0.0), z0 + CAST_M + reach[1].max(0.0)]);
        let mut parts: Vec<Vec<u32>> = vec![Vec::new(); PARTS * PARTS];
        let mut into = |id: u32, b_lo: [f32; 2], b_hi: [f32; 2], top: f32| {
            let long = (top - lowest).clamp(0.0, HIGHEST_M);
            let sweep = [-slant[0] * long, -slant[1] * long];
            let part = |v: f32| ((v / PART_M).floor().max(0.0) as usize).min(PARTS);
            let (from, to) = ([b_lo[0] + sweep[0].min(0.0) - x0, b_lo[1] + sweep[1].min(0.0) - z0], [b_hi[0] + sweep[0].max(0.0) - x0, b_hi[1] + sweep[1].max(0.0) - z0]);
            if to[0] < 0.0 || to[1] < 0.0 {
                return;
            }
            for j in part(from[1])..(part(to[1]) + 1).min(PARTS) {
                for i in part(from[0])..(part(to[0]) + 1).min(PARTS) {
                    let (px, pz) = (x0 + i as f32 * PART_M, z0 + j as f32 * PART_M);
                    // Whether the box, moved along its shadow, ever lies over this part.
                    let (mut near, mut far) = (0.0f32, 1.0f32);
                    for (d, gap_lo, gap_hi) in [(sweep[0], px - b_hi[0], px + PART_M - b_lo[0]), (sweep[1], pz - b_hi[1], pz + PART_M - b_lo[1])] {
                        if d.abs() < 1e-5 {
                            if gap_lo > 0.0 || gap_hi < 0.0 {
                                far = -1.0;
                            }
                        } else {
                            let (p, q) = (gap_lo / d, gap_hi / d);
                            (near, far) = (near.max(p.min(q)), far.min(p.max(q)));
                        }
                    }
                    if near <= far {
                        parts[j * PARTS + i].push(id);
                    }
                }
            }
        };
        each_block(game, lo, hi, |i, b| if b.solid != Solid::Glass { into(i, b.lo, b.hi, b.y[1]) });
        each_plant(game, lo, hi, |i, p| into(i | PLANT, [p.x - p.r, p.z - p.r], [p.x + p.r, p.z + p.r], p.y + p.high));
        let (mut from, mut ids) = (vec![0u32], Vec::new());
        for part in parts {
            ids.extend(part);
            from.push(ids.len() as u32);
        }
        let middle = (x0 + CAST_M / 2.0, z0 + CAST_M / 2.0);
        let roads = roads(game).into_iter().filter(|r| {
            let (dx, dz) = (r[2] - r[0], r[3] - r[1]);
            let t = (((middle.0 - r[0]) * dx + (middle.1 - r[1]) * dz) / (dx * dx + dz * dz).max(1.0)).clamp(0.0, 1.0);
            (r[0] + dx * t - middle.0).hypot(r[1] + dz * t - middle.1) < CAST_M * 0.71 + 6.0
        });
        Casts { from, ids, hill, roads: roads.collect() }
    }
}

/// Every village has a road to the nearest one named before it, as in land.rs.
fn roads(game: &Battle) -> Vec<[f32; 4]> {
    let all = &game.land.villages;
    let far = |a: usize, b: usize| (all[a].x - all[b].x).hypot(all[a].z - all[b].z);
    (1..all.len()).filter_map(|i| (0..i).min_by(|a, b| far(*a, i).total_cmp(&far(*b, i))).map(|to| [all[i].x, all[i].z, all[to].x, all[to].z])).collect()
}

fn cells(game: &Battle, lo: [f32; 2], hi: [f32; 2]) -> impl Iterator<Item = (usize, usize)> {
    let last = game.cells_across() - 1;
    let cell = move |v: f32| ((v / CELL).max(0.0) as usize).min(last);
    let (x, z) = ((cell(lo[0]), cell(hi[0])), (cell(lo[1]), cell(hi[1])));
    (z.0..=z.1).flat_map(move |cz| (x.0..=x.1).map(move |cx| (cx, cz)))
}

/// Every block that reaches between two corners, once.
fn each_block(game: &Battle, lo: [f32; 2], hi: [f32; 2], mut each: impl FnMut(u32, &Block)) {
    let mut ids: Vec<u32> = cells(game, lo, hi).flat_map(|(cx, cz)| game.grid_at(cx, cz).iter().copied()).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter().for_each(|i| each(i, &game.blocks[i as usize]));
}

fn each_plant(game: &Battle, lo: [f32; 2], hi: [f32; 2], mut each: impl FnMut(u32, &super::green::Plant)) {
    let Some(green) = &game.green else { return };
    let mut ids: Vec<u32> = cells(game, lo, hi).flat_map(|(cx, cz)| green.grid[cz * game.cells_across() + cx].iter().copied()).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter().for_each(|i| each(i, &green.plants[i as usize]));
}

impl Carpet {
    fn of(out: &Outdoors, game: &Battle, style: &Style, which: usize, x0: f32, z0: f32) -> Self {
        let (side, points) = CARPETS[which];
        let gap = side / (points - 1) as f32;
        let land = &game.land;
        let place = |i: usize| (x0 + (i % points) as f32 * gap, z0 + (i / points) as f32 * gap);
        let mut heights: Vec<f32> = (0..points * points).map(place).map(|(x, z)| land.surface(x, z)).collect();
        // How much of the sky each place sees: less at the foot of a wall, under leaves and under a roof.
        let mut above = vec![1.0f32; points * points];
        let mut dims = |lo: [f32; 2], hi: [f32; 2], reach: f32, by: &dyn Fn(f32, f32, f32) -> f32| {
            let part = |v: f32, from: f32| (((v - from) / gap).max(0.0) as usize).min(points);
            for j in part(lo[1] - reach, z0)..(part(hi[1] + reach, z0) + 1).min(points) {
                for i in part(lo[0] - reach, x0)..(part(hi[0] + reach, x0) + 1).min(points) {
                    let k = j * points + i;
                    let (x, z) = place(k);
                    above[k] *= by(x, z, heights[k]);
                }
            }
        };
        let (lo, hi) = ([x0 - 3.0, z0 - 3.0], [x0 + side + 3.0, z0 + side + 3.0]);
        each_block(game, lo, hi, |_, b| {
            let (cx, cz, r) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.hi[0] - b.lo[0]) / 2.0);
            let off = |x: f32, z: f32| (b.lo[0] - x).max(x - b.hi[0]).max(0.0).hypot((b.lo[1] - z).max(z - b.hi[1]).max(0.0));
            match b.solid {
                Solid::Wall | Solid::Rock => dims(b.lo, b.hi, 1.4, &|x, z, h| if b.y[0] > h + 1.0 { 1.0 } else { 1.0 - 0.34 * (-off(x, z) * 2.4).exp() * step(0.0, 1.4, b.y[1] - h) }),
                Solid::Trunk => dims(b.lo, b.hi, 0.8, &|x, z, _| 1.0 - 0.4 * (-off(x, z) * 4.0).exp()),
                Solid::Leaves => dims(b.lo, b.hi, 0.0, &|x, z, _| 1.0 - 0.32 * (1.0 - ((x - cx).powi(2) + (z - cz).powi(2)) / (r * r)).max(0.0)),
                // The light comes in at the sides.
                Solid::Roof => dims(b.lo, b.hi, 0.0, &|x, z, h| {
                    let inside = (x - b.lo[0]).min(b.hi[0] - x).min(z - b.lo[1]).min(b.hi[1] - z);
                    if inside <= 0.0 || b.y[0] < h { 1.0 } else { 0.92 - 0.2 * step(0.3, 3.5, inside) }
                }),
                _ => {}
            }
        });
        each_plant(game, lo, hi, |_, p| dims([p.x - p.r, p.z - p.r], [p.x + p.r, p.z + p.r], 0.5, &|x, z, _| 1.0 - 0.45 * step(1.35, 0.6, (x - p.x).hypot(z - p.z) / p.r)));
        let kept = (0..points * points).map(|k| {
            let (x, z) = place(k);
            let h = std::mem::take(&mut heights[k]);
            let open = out.reaches(game, style, [x, h + 0.02, z], which == 1);
            let rise = |dx: f32, dz: f32| (land.height(x + dx, z + dz) - land.height(x - dx, z - dz)) / 5.0;
            let byte = |v: f32| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
            let slope = |v: f32| (v * 80.0 + 128.5).clamp(0.0, 255.0) as u8;
            [byte(open), byte(above[k].max(0.3)), slope(rise(2.5, 0.0)), slope(rise(0.0, 2.5))]
        });
        Carpet(kept.collect())
    }
}

impl Sky {
    fn of(style: &Style) -> Self {
        let seed = style.seed ^ 0x736b_79;
        // How much of it is clouded, how large the clouds are, and which way they are drawn out.
        let dice = |k: i32| (hash2(seed, k, 3) >> 40) as f32 / 16_777_216.0;
        let grey = ((0.70 - style.sunlight[0]) / 0.55).clamp(0.0, 1.0);
        let (cover, wide, way) = (0.30 + 0.2 * dice(1) + 0.24 * grey, 0.9 + 0.7 * dice(2), dice(3) * 6.28);
        let (wc, ws) = (way.cos(), way.sin());
        let cloud = |x: f32, z: f32, fine: u32| {
            let (u, v) = ((x * wc + z * ws) * wide, (z * wc - x * ws) * wide * 1.2);
            step(1.0 - cover, 1.0 - cover + 0.3, fbm(seed, u, v, fine) * 1.25 - 0.06)
        };
        let glow = [1.0f32, 0.93, 0.8];
        let mut all = Vec::with_capacity(SKY_ROUND * SKY_UP);
        for j in 0..SKY_UP {
            let up = (j as f32 / (SKY_UP - 1) as f32).powi(2);
            let flat = (1.0 - up * up).max(0.0).sqrt();
            for i in 0..SKY_ROUND {
                let round = i as f32 / SKY_ROUND as f32 * std::f32::consts::TAU;
                let d = [round.sin() * flat, up, round.cos() * flat];
                let near = (0..3).map(|k| d[k] * style.sun[k]).sum::<f32>().max(0.0);
                let mut c = mix(style.haze, mix(style.sky[1], style.sky[0], step(-0.1, 0.75, up).powf(0.8)), step(0.0, 0.14, up));
                let warm = (near.powi(6) * 0.22 + near.powi(60) * 0.4) * (1.0 - 0.6 * grey);
                c = [0, 1, 2].map(|k| c[k] + (255.0 * glow[k] - c[k]).max(0.0) * warm);
                if up > 0.004 {
                    // A sheet of clouds over the island, closer together towards the horizon.
                    let away = 1.0 / (up + 0.13);
                    let (x, z) = (d[0] * away, d[2] * away);
                    let thick = cloud(x, z, 6);
                    if thick > 0.0 {
                        // Darker below where more of it lies towards the sun.
                        let before = cloud(x + style.sun[0] * 0.2, z + style.sun[2] * 0.2, 4);
                        let lit = (1.0 - 0.42 * before * thick) * (1.0 - 0.1 * thick);
                        let white = [0, 1, 2].map(|k| ([184.0, 190.0, 200.0][k] + [76.0, 68.0, 52.0][k] * (2.0 * lit - 1.0).max(0.0)) * (0.96 + 0.25 * near.powi(8)) * (1.0 - 0.12 * grey));
                        c = mix(c, white, thick * 0.92 * step(0.0, 0.13, up));
                    }
                    let veil = step(0.45, 0.9, value_noise(seed ^ 5, (x * wc + z * ws) * 0.5, (z * wc - x * ws) * 2.6)) * fbm(seed ^ 6, (x * wc + z * ws) * 1.4, (z * wc - x * ws) * 9.0, 3);
                    c = mix(c, [236.0, 238.0, 240.0], veil * 0.35 * step(0.05, 0.3, up));
                }
                // The sun itself, too bright to look at.
                let disc = step(0.99955, 0.9998, near) * (1.0 - 0.7 * grey);
                all.push(mix(c, [255.0, 252.0, 240.0], disc));
            }
        }
        Sky(all)
    }
}

/// How a photograph keeps light and dark: a soft toe, a soft shoulder, and colours a little less full.
pub struct Tone([f32; 256]);

impl Tone {
    pub fn new() -> Self {
        Tone(std::array::from_fn(|i| {
            let v = i as f32 / 255.0;
            // A little longer in the light, then steepest in the middle and flat at both ends.
            let v = v.powf(0.76);
            let bent = v * v * (3.0 - 2.0 * v);
            let c = v + (bent - v) * 0.42;
            255.0 * (0.018 + 0.952 * c)
        }))
    }

    pub fn of(&self, c: [u8; 3]) -> [u8; 3] {
        let c = c.map(|v| self.0[v as usize]);
        let grey = 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2];
        c.map(|v| (grey + (v - grey) * 0.87 + 0.5) as u8)
    }
}

impl Default for Tone {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::super::BattleConfig;
    use super::*;

    fn island(close: bool) -> Battle {
        Battle::new(11, BattleConfig { size_m: 300.0, bots: 1, green: true, close, ..BattleConfig::default() })
    }

    fn dry(game: &Battle, many: usize) -> Vec<[f32; 3]> {
        let at = |i: u32, k: i32| 20.0 + (hash2(5, i as i32, k) % 26_000) as f32 / 100.0;
        (0..).map(|i| (at(i, 1), at(i, 2))).map(|(x, z)| [x, game.land.height(x, z), z]).filter(|p| p[1] > 0.3).take(many).collect()
    }

    #[test]
    fn a_shadow_lies_where_something_stands_before_the_sun_at_any_height() {
        let game = island(true);
        let style = Style::of(game.seed, false);
        let (mut lit, mut dark, mut wrong) = (0, 0, Vec::new());
        for (i, p) in dry(&game, 12_000).into_iter().enumerate() {
            let at = [p[0], p[1] + 0.05 + (i % 5) as f32 * 0.9, p[2]];
            // Leaves let some of it through, and what a place is inside of does not count.
            let inside = game.blocks.iter().any(|b| at[0] > b.lo[0] && at[0] < b.hi[0] && at[2] > b.lo[1] && at[2] < b.hi[1] && at[1] > b.y[0] && at[1] < b.y[1]);
            let hit = |leaves: bool| game.blocks.iter().filter(|b| b.solid != Solid::Glass && (b.solid == Solid::Leaves) == leaves).any(|b| super::super::world::ray_box(at, style.sun, b).is_some_and(|t| t > 0.0));
            if inside || hit(true) {
                continue;
            }
            let (open, stands) = (game.outdoors.sunny(&game, &style, at), hit(false));
            if stands { dark += 1 } else { lit += 1 }
            // Bushes and hills are not among the blocks, so what is free of blocks may be dark all the same, but seldom.
            if stands && open > 0.95 || !stands && open < 0.05 {
                wrong.push((at, open));
            }
        }
        assert!(lit > 1000 && dark > 100, "{lit} lit, {dark} dark");
        assert!(wrong.len() * 100 < lit + dark, "{} of {}: {:?}", wrong.len(), lit + dark, &wrong[..wrong.len().min(5)]);
    }

    #[test]
    fn the_kept_shadows_of_the_ground_are_those_of_its_points() {
        let game = island(true);
        let style = Style::of(game.seed, false);
        let all = dry(&game, 3000);
        for which in 0..2 {
            let off: f32 = all.iter().map(|p| (game.outdoors.carpet(&game, &style, which, p[0], p[2])[0] - game.outdoors.sunny(&game, &style, [p[0], p[1] + 0.02, p[2]])).abs()).sum::<f32>() / all.len() as f32;
            assert!(off < [0.05, 0.09][which], "{which}: {off}");
        }
    }

    #[test]
    fn a_picture_does_not_depend_on_what_was_looked_at_before() {
        let (mut a, mut b) = (island(true), island(true));
        b.set_down(200.0, 90.0, 2.0);
        b.clear_frame();
        for game in [&mut a, &mut b] {
            game.set_down(120.0, 150.0, 0.7);
        }
        assert_eq!(a.clear_frame().rgb, b.clear_frame().rgb);
    }

    #[test]
    fn the_small_map_stays_as_it_was() {
        use super::super::view::{MAP_AT, MAP_PX};
        let [mut a, mut b] = [island(true), island(false)];
        for game in [&mut a, &mut b] {
            game.set_down(150.0, 150.0, 0.7);
        }
        let (a, b) = (a.clear_frame(), b.clear_frame());
        let map = |f: &crate::render::GameFrame| -> Vec<[u8; 3]> { (0..MAP_PX * MAP_PX).map(|i| f.pixel((MAP_AT.0 + i % MAP_PX) as u32, (MAP_AT.1 + i / MAP_PX) as u32)).collect() };
        assert!(map(&a) == map(&b));
        assert_ne!(a.rgb, b.rgb);
    }

    #[test]
    fn what_is_lighter_stays_lighter_and_grey_stays_grey() {
        let tone = Tone::new();
        let all: Vec<[u8; 3]> = (0..=255).map(|v| tone.of([v; 3])).collect();
        assert!(all.iter().all(|c| c[0].abs_diff(c[1]) <= 1 && c[0].abs_diff(c[2]) <= 1));
        assert!(all.windows(2).all(|p| p[1][0] >= p[0][0]));
        assert!(all[0][0] < 12 && all[255][0] > 240);
        // The sheet is even: a threshold is a part of the area.
        let s = sheet();
        assert_eq!(s.iter().filter(|v| **v < 0.25).count(), 16384);
    }
}
