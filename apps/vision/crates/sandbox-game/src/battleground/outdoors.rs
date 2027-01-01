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
use super::fine_ground::{self, Made};
use super::soils::{cloth, Feel, Point, Soil};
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
const HIGHEST_M: f32 = 40.0;
/// How strong the blue wall of the zone is close by, and how much of it is left however far it is.
const WALL: [f32; 2] = [0.4, 0.12];
/// Trees are drawn one by one as far as this; behind it woods are one dark skin over the ground.
const CANOPY_M: [f32; 2] = [300.0, 340.0];
/// No top of a far wood is higher than this.
pub const CANOPY_HIGH_M: f32 = 12.0;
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

/// The next whole number below. The same as `floor`, which on an old processor is a call and is asked here some twenty times for every point.
#[inline]
pub(super) fn below(v: f32) -> f32 {
    let whole = v as i32 as f32;
    if whole > v { whole - 1.0 } else { whole }
}

/// The sheet with hills about `wave` metres wide, -0.5 to 0.5. `lies`: where it is taken from, so that two of them do not run together.
#[inline]
fn hills(sheet: &[f32], x: f32, z: f32, wave: f32, lies: f32) -> f32 {
    let by = 24.0 / wave;
    // Turned, or its squares would run along the walls.
    let (u, v) = ((x * 0.8 + z * 0.6) * by + lies * 37.3, (z * 0.8 - x * 0.6) * by + lies * 91.7);
    let (fu, fv) = (below(u), below(v));
    let (iu, iv) = (fu as i32 as usize, fv as i32 as usize);
    let (fu, fv) = (u - fu, v - fv);
    let at = |a: usize, b: usize| sheet[(iv.wrapping_add(b) & 255) << 8 | iu.wrapping_add(a) & 255];
    let (top, low) = (at(0, 0) * (1.0 - fu) + at(1, 0) * fu, at(0, 1) * (1.0 - fu) + at(1, 1) * fu);
    top * (1.0 - fv) + low * fv - 0.5
}

/// The same from a sheet of bytes, a quarter as large: with `detailed` a point of the ground asks for some twenty hills.
#[inline]
fn hills_of(x: f32, z: f32, wave: f32, lies: f32) -> f32 {
    static SMALL: OnceLock<Vec<u8>> = OnceLock::new();
    let sheet = SMALL.get_or_init(|| sheet().iter().map(|v| (v * 255.0 + 0.5) as u8).collect());
    let by = 24.0 / wave;
    let (u, v) = ((x * 0.8 + z * 0.6) * by + lies * 37.3, (z * 0.8 - x * 0.6) * by + lies * 91.7);
    let (fu, fv) = (below(u), below(v));
    let (iu, iv) = (fu as i32 as usize, fv as i32 as usize);
    let (fu, fv) = (u - fu, v - fv);
    let at = |a: usize, b: usize| f32::from(sheet[(iv.wrapping_add(b) & 255) << 8 | iu.wrapping_add(a) & 255]);
    let (top, low) = (at(0, 0) * (1.0 - fu) + at(1, 0) * fu, at(0, 1) * (1.0 - fu) + at(1, 1) * fu);
    (top * (1.0 - fv) + low * fv) / 255.0 - 0.5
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
    /// The floors of the houses: their corners.
    floors: Vec<[f32; 4]>,
    /// Where people go from door to door, end to end. Only looked at with `detailed`.
    paths: Vec<[f32; 4]>,
}

/// The ground of a square, point by point: how much of the sun and of the sky reaches it, and how it rises to the east and to the north.
struct Carpet(Vec<[u8; 4]>);

/// What of the ground changes slowly: where it was asked for, and its wide hills. Who goes down a line of the picture keeps it from one point to the next,
/// for they lie a few centimetres apart. Only with `detailed`.
#[derive(Clone, Copy)]
pub struct Wide {
    at: [f32; 2],
    hills: [f32; 8],
    /// What the last point of earth was made of: turf, litter, stones, mud, sand, tar, bare earth; and whether water stood there.
    made: [f32; 8],
}

impl Default for Wide {
    fn default() -> Self {
        Wide { at: [f32::NEG_INFINITY; 2], hills: [0.0; 8], made: [0.0; 8] }
    }
}

/// The sky all around, looked up by direction.
struct Sky {
    all: Vec<[f32; 3]>,
    /// Points around and up.
    round: usize,
    high: usize,
}
const SKY_ROUND: usize = 1536;
const SKY_UP: usize = 144;

#[derive(Default)]
pub struct Outdoors {
    casts: OnceLock<Vec<OnceLock<Casts>>>,
    carpets: [OnceLock<Vec<OnceLock<Carpet>>>; 2],
    /// Plain, and with more detail.
    skies: [OnceLock<Sky>; 2],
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
            match super::green::crown_of(&game.land, b, true) {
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
        // A door moves and what is kept of a shadow does not.
        Solid::Glass | Solid::Door => 1.0,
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
    pub(super) fn carpet(&self, game: &Battle, style: &Style, which: usize, x: f32, z: f32) -> [f32; 4] {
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

    /// How much of the sun reaches the ground at a place so far off, as it was kept.
    pub fn open(&self, game: &Battle, style: &Style, x: f32, z: f32, far: f32) -> f32 {
        if far > CARPET_M { 1.0 } else { self.carpet(game, style, usize::from(far > NEAR_CARPET_M[1]), x, z)[0] }
    }

    /// The sky in a direction, one long.
    pub fn sky(&self, style: &Style, d: [f32; 3], detailed: bool) -> [f32; 3] {
        let sky = self.skies[usize::from(detailed)].get_or_init(|| Sky::of(style, detailed));
        let u = (d[0].atan2(d[2]) / std::f32::consts::TAU).rem_euclid(1.0) * sky.round as f32;
        let v = (d[1].max(0.0).sqrt() * (sky.high - 1) as f32).min(sky.high as f32 - 1.001);
        let (i, j) = (u as usize, v as usize);
        let (fu, fv) = (u - i as f32, v - j as f32);
        let at = |a: usize, b: usize| sky.all[(j + b) * sky.round + (i + a) % sky.round];
        mix(mix(at(0, 0), at(1, 0), fu), mix(at(0, 1), at(1, 1), fu), fv)
    }

    /// The sky must not be made for the first time by many at once.
    pub fn prepare(&self, style: &Style, detailed: bool) {
        self.skies[usize::from(detailed)].get_or_init(|| Sky::of(style, detailed));
        sheet();
        super::soils::weave();
        if detailed {
            super::soils::weave_more();
        }
    }

    /// What one steps on out there: the same that the picture shows, for it is the painter who is asked.
    pub fn underfoot(&self, game: &Battle, x: f32, z: f32) -> super::sound::Floor {
        use super::sound::Floor;
        let high = game.land.height(x, z);
        if high < 0.0 {
            return Floor::Puddle;
        }
        let mut kept = Wide::default();
        let _ = self.earth(game, &Style::of(game.seed, game.config.strange), [x + 0.3, high + 1.6, z + 0.3], 640.0, x, z, 0.0, true, &mut kept);
        let [turf, litter, stones, mud, sand, tar, grit, wet] = kept.made;
        if wet > 0.5 {
            return Floor::Puddle;
        }
        let each = [(turf, Floor::Grass), (litter, Floor::Leaves), (stones, Floor::Gravel), (mud, Floor::Mud), (sand, Floor::Sand), (tar, Floor::Asphalt), (grit, Floor::Soil)];
        each.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).filter(|m| m.0 > 0.0).map_or(Floor::Soil, |m| m.1)
    }

    /// Land or water at a place on the ground and the light on it: the one times the other is what is seen without the haze. `focal`: points of the
    /// picture to a unit of tangent. `rise`: how far over the ground the look meets it, where woods are drawn as one skin.
    /// `bare`: whether one sees the ground itself; under grass its mean colour is enough.
    #[allow(clippy::too_many_arguments)]
    pub fn earth(&self, game: &Battle, style: &Style, eye: [f32; 3], focal: f32, x: f32, z: f32, rise: f32, bare: bool, kept: &mut Wide) -> [[f32; 3]; 2] {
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
            return [self.water(style, game.config.detailed, to, far, focal, x, z, -bed, lie), [1.0; 3]];
        }
        self.land(game, style, to, far, focal, [x, bed, z], lie, rise, bare, kept)
    }

    #[allow(clippy::too_many_arguments)]
    fn land(&self, game: &Battle, style: &Style, to: [f32; 3], far: f32, focal: f32, [x, bed, z]: [f32; 3], [open, above, east, north]: [f32; 4], rise: f32, seen: bool, kept: &mut Wide) -> [[f32; 3]; 2] {
        let casts = if far < CARPET_M { self.casts(game, style, x, z) } else { None };
        if let Some(f) = casts.and_then(|c| c.floors.iter().find(|f| x > f[0] && x < f[2] && z > f[1] && z < f[3])) {
            return floor(style, f, x, z, far / focal, open, above);
        }
        let flat = to[0].hypot(to[2]).max(1e-3);
        let long = (1.0 + east * east + north * north).sqrt();
        // Metres of ground in one point of the picture: across the look, along it, and between the two.
        let faces = (-(to[1] - to[0] * east - to[2] * north) / (far * long)).max(0.02);
        let across = far / focal;
        let point = Point { across, along: across / faces, way: [to[0] / flat, to[2] / flat] };
        let wide = across / faces.powf(0.6);
        let s = sheet();
        let fine = game.config.detailed;
        let hill = |x: f32, z: f32, wave: f32, lies: f32| if fine { hills_of(x, z, wave, lies) } else { hills(s, x, z, wave, lies) };
        // Hills of the sheet that are smaller than some points are left out.
        let rough = |wave: f32, lies: f32| {
            let part = 1.5 - 4.2 * wide / wave;
            if part <= 0.0 { 0.0 } else { hill(x, z, wave, lies) * part.min(1.0) }
        };
        if fine && (x - kept.at[0]).abs().max((z - kept.at[1]).abs()) > (2.5 * wide).clamp(0.06, 0.25) {
            *kept = Wide { made: [0.0; 8], at: [x, z], hills: [hill(x, z, 38.0, 1.0), rough(7.0, 2.0), rough(6.0, 6.0), hill(x, z, 27.0, 4.0), hill(x, z, 17.0, 41.0), hill(x, z, 11.0, 42.0), hill(x, z, 14.0, 43.0), hill(x, z, 9.0, 44.0)] };
        }
        let wide_hill = |k: usize, make: &dyn Fn() -> f32| if fine { kept.hills[k] } else { make() };
        let (broad, patch, tuft) = (wide_hill(0, &|| hill(x, z, 38.0, 1.0)), wide_hill(1, &|| rough(7.0, 2.0)), rough(1.6, 3.0));
        // What covers it: the four nearest corners, their borders bent and broken up.
        let (wx, wz) = (x + 2.6 * patch + 1.1 * tuft, z + 2.6 * wide_hill(2, &|| rough(6.0, 6.0)) + 1.1 * rough(1.5, 7.0));
        let mut is = [0.0f32; 5];
        {
            let (u, v) = (wx / PART_M, wz / PART_M);
            let (iu, iv) = (u.floor(), v.floor());
            let (fu, fv) = (step(0.1, 0.9, u - iu), step(0.1, 0.9, v - iv));
            for (a, b, w) in [(0.0, 0.0, (1.0 - fu) * (1.0 - fv)), (1.0, 0.0, fu * (1.0 - fv)), (0.0, 1.0, (1.0 - fu) * fv), (1.0, 1.0, fu * fv)] {
                is[game.land.cover((iu + a) * PART_M, (iv + b) * PART_M) as usize] += w;
            }
        }
        let [mut field, mut forest, mut sand, beside, mut village] = is;
        // With more detail: tar on the road, how far along it one is, and where people walk from door to door.
        let (mut tar, mut along, mut aside, mut walked) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        // Off the road what was marked as road is grass again.
        field += beside;
        // Steep ground is bare rock and earth, and low ground at the water is sand whatever grows behind it.
        let slope = east.hypot(north);
        let steep = step(0.46, 0.86, slope + 0.24 * patch + 0.2 * tuft) * (1.0 - sand);
        let beach = step(0.85, 0.35, bed + 0.4 * patch + 0.2 * tuft);
        sand += (1.0 - sand) * beach;
        let rest = (1.0 - beach) * (1.0 - steep);
        // The road by its true middle, not by the corners it was marked at.
        let (mut road, mut edge, mut rut, mut middle) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        let mut groove = [0.0f32; 2];
        if beside + village > 0.02 {
            for r in casts.iter().flat_map(|c| &c.roads) {
                let (dx, dz) = (r[2] - r[0], r[3] - r[1]);
                let whole = dx.hypot(dz).max(1.0);
                let t = ((x - r[0]) * dx + (z - r[1]) * dz) / (whole * whole);
                let off = ((x - r[0]) * dz - (z - r[1]) * dx) / whole;
                if !(0.0..=1.0).contains(&t) || off.abs() > 5.5 {
                    continue;
                }
                // It winds a little.
                let off = off + 0.35 * hill(x, z, 30.0, 8.0);
                let torn = off.abs() + 0.5 * tuft;
                let on = step(2.35, 1.95, torn);
                if on >= road {
                    if fine {
                        // Some roads are tarred where they come to a village, and the tar is broken at its edges and where it ends.
                        let ends = t.min(1.0 - t) * whole;
                        tar = if hash2(91, r[0] as i32, r[2] as i32) & 1 == 0 { step(74.0, 62.0, ends + 14.0 * patch) * step(2.15, 2.0, off.abs() + 0.45 * tuft + 0.3 * patch) } else { 0.0 };
                        (along, aside) = (t * whole, off);
                    }
                    road = on;
                    edge = (step(2.9, 2.4, torn) - on) * step(-0.35, 0.2, patch + tuft) * step(0.6, 0.3, slope);
                    let track = (off.abs() - 0.82) / 0.24;
                    rut = (-track * track).exp();
                    middle = step(0.60, 0.1, off.abs()).max(step(1.3, 2.1, off.abs()));
                    // Wheels have pressed two grooves into it: one flank lies in the light and the other in the dark.
                    let falls = 0.07 * 2.0 * track / 0.24 * rut * off.signum() * step(0.3, 0.1, wide);
                    groove = [falls * dz / whole, -falls * dx / whole];
                }
            }
        }
        if fine && village > 0.02 {
            for p in casts.iter().flat_map(|c| &c.paths) {
                let (dx, dz) = (p[2] - p[0], p[3] - p[1]);
                let t = (((x - p[0]) * dx + (z - p[1]) * dz) / (dx * dx + dz * dz).max(0.01)).clamp(0.0, 1.0);
                let off = (x - p[0] - dx * t).hypot(z - p[1] - dz * t) + 0.7 * kept.hills[7] + 0.35 * tuft;
                walked = walked.max(step(0.85, 0.25, off));
            }
        }
        let paved = 1.0 - 0.4 * village * (1.0 - tar);
        (road, edge) = (road * paved * (1.0 - beach * 0.7), edge * paved * (1.0 - beach) * (1.0 - village));
        let left = 1.0 - road - edge;
        for w in [&mut field, &mut forest, &mut village] {
            *w *= rest * left;
        }
        sand *= left;
        let steep = steep * (1.0 - beach) * left;

        // From far one sees what stands on it more than the earth between.
        let overgrown = step(35.0, 90.0, far);
        let bare = step(0.05, 0.60, 0.9 * tuft + 0.45 * patch) * (1.0 - overgrown);
        let moss = step(-0.25, 0.45, patch + 0.6 * tuft);
        let weedy = step(0.0, 0.5, 0.7 * patch + 0.6 * tuft + 0.3 * broad) * step(0.55, 0.8, above) * (1.0 - walked);
        let grows = middle * step(-0.45, 0.4, tuft + 0.5 * patch) * road * 0.75 * (1.0 - tar);
        // Red earth in patches as wide as a house, where nothing grows (docs/battleground_graphics_gap.md): the meadow of real play is no one cloth.
        let red = if game.config.graded { step(0.10, 0.30, wide_hill(3, &|| hill(x, z, 27.0, 4.0)) + 0.30 * patch + 0.22 * tuft) * (1.0 - 0.45 * overgrown) } else { 0.0 };
        let bare = bare.max(red);
        // With more detail other kinds of earth come through as well, each in patches of its own size, and trees throw their leaves on the meadow too.
        let (mut pale, mut scree, mut mud, mut fallen) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
        if fine {
            let near = 1.0 - 0.6 * overgrown;
            pale = step(0.20, 0.36, kept.hills[4] + 0.28 * patch + 0.2 * tuft) * near * (1.0 - red);
            scree = step(0.27, 0.40, kept.hills[5] + 0.2 * tuft + if kept.hills[5] > 0.08 { 0.16 * rough(0.6, 45.0) } else { 0.0 }) * near;
            mud = step(0.27, 0.40, kept.hills[6] + 0.16 * patch + 0.1 * tuft) * step(0.16, 0.05, slope) * near;
            fallen = step(0.985, 0.80, above) * (1.0 - overgrown) * (0.45 + 0.9 * (tuft + 0.5)).min(1.0);
        }
        let bare = bare.max(pale * 0.7).max(scree * 0.9).max(mud);
        let moss = moss * (1.0 - 0.4 * fallen);
        let turf = field * (1.0 - bare) * (1.0 - 0.75 * fallen) + forest * moss + village * weedy * 0.85 + grows;
        let (litter, tarred) = (forest * (1.0 - moss) + field * (1.0 - bare) * 0.75 * fallen, tar * road);
        let bare_field = field * bare;
        let kinds = scree + mud + pale + 1e-3;
        let (stones, muddy) = (bare_field * scree * scree / kinds + village * (1.0 - weedy) * scree * 0.8 * (1.0 - walked), (bare_field * mud * mud / kinds + village * (1.0 - weedy) * mud * 0.9) * (1.0 - tar) + road * mud * rut * 0.8 * (1.0 - tar));
        let grit = field * bare + village * (1.0 - weedy * 0.85) + road - grows + steep * 0.25;
        let grit = if fine { (grit - stones - muddy - tarred).max(0.0) } else { grit };

        // Every cloth is taken from one of two places, by patches, so that one does not see it repeat.
        let other = step(-0.03, 0.03, hill(x, z, 5.0, 15.0));
        let feel = |soil: Soil| -> Feel {
            let c = cloth(soil);
            if !seen {
                return c.mean;
            }
            let lies = |a: f32, b: f32| c.feel(x + a, z + b, point);
            if other <= 0.0 {
                lies(0.0, 0.0)
            } else if other >= 1.0 {
                lies(1.13, 0.71)
            } else {
                blend(lies(0.0, 0.0), lies(1.13, 0.71), other)
            }
        };
        let tint = |c: [f32; 3]| [0, 1, 2].map(|k| c[k] * (1.0 + (style.leaf[k] - 1.0) * 0.8));
        let green = || mix(tint([92.0, 113.0, 50.0]), tint([118.0, 126.0, 62.0]), (0.5 + broad + 0.5 * patch).clamp(0.0, 1.0));
        let straw = (0.24 + 0.8 * broad + 0.7 * patch + 0.4 * tuft).clamp(0.05, 0.75);

        let mut parts = [([0.0f32; 3], 0.0f32, Feel { tone: 1.0, kind: 0.5, lean: [0.0; 2] }, 0.0f32); 9];
        let mut n = 0;
        let mut add = |w: f32, c: [f32; 3], f: Feel, deep: f32| {
            parts[n] = (c.map(|v| v * f.tone), w, f, deep);
            n += 1;
        };
        #[allow(non_snake_case)]
        let SEEN: f32 = if fine { 0.04 } else { 0.012 };
        if turf > SEEN {
            let f = feel(Soil::Turf);
            // Some blades are dry, and in dry places most of them.
            let c = mix(green(), [168.0, 150.0, 96.0], step(-0.12, 0.12, straw - f.kind) * 0.75);
            add(turf, c, f, 0.55);
        }
        if grit > SEEN {
            let f = feel(Soil::Grit);
            let trodden = (road + village).min(1.0);
            let earth = mix(mix([122.0, 98.0, 72.0], [140.0, 116.0, 86.0], 0.5 + 0.6 * patch), [176.0, 112.0, 66.0], red * 0.8);
            let earth = if fine { mix(earth, [190.0, 166.0, 124.0], pale * 0.75 * (1.0 - scree)) } else { earth };
            let c = mix(earth, mix([166.0, 144.0, 110.0], [178.0, 158.0, 124.0], 0.5 + 0.6 * patch), trodden);
            // Where wheels go it is smooth and paler, and its stones are pressed in.
            let pressed = rut * road;
            let c = mix(c, [c[0] * 1.08, c[1] * 1.08, c[2] * 1.09], pressed).map(|v| v * (1.0 + 0.1 * tuft + 0.06 * broad));
            let c = mix(c, [150.0, 142.0, 130.0], step(0.55, 0.9, f.kind) * 0.5);
            // Many feet have made it smooth and light.
            let c = if fine { mix(c, [186.0, 164.0, 128.0], walked * 0.6) } else { c };
            let pressed = pressed.max(walked);
            add(grit, c, Feel { tone: 1.0 + (f.tone - 1.0) * (1.0 - 0.45 * pressed), ..f }, 0.6 * (1.0 - 0.5 * pressed));
        }
        if litter > SEEN {
            let f = feel(Soil::Litter);
            let c = mix(mix([92.0, 70.0, 48.0], [138.0, 108.0, 70.0], f.kind * 1.6), [172.0, 142.0, 88.0], step(0.62, 0.95, f.kind));
            // Some have fallen red and some green.
            let c = if fine { mix(mix(c, [158.0, 88.0, 46.0], step(0.10, 0.16, f.kind) * step(0.30, 0.24, f.kind) * 0.8), [112.0, 118.0, 56.0], step(0.44, 0.48, f.kind) * step(0.56, 0.52, f.kind) * 0.75) } else { c };
            add(litter, c, f, 0.6);
        }
        if stones > SEEN {
            let f = feel(Soil::Gravel);
            let c = mix(mix([150.0, 132.0, 108.0], [166.0, 158.0, 146.0], f.kind), [140.0, 98.0, 70.0], step(0.78, 0.95, f.kind) * 0.7);
            add(stones, c, Feel { tone: 0.5 + 0.5 * f.tone, ..f }, 0.6);
        }
        if muddy > SEEN {
            let f = feel(Soil::Mud);
            add(muddy, mix([104.0, 80.0, 58.0], [126.0, 100.0, 74.0], f.kind), f, 0.55);
        }
        if tarred > SEEN {
            let f = feel(Soil::Asphalt);
            let c = mix([96.0, 95.0, 94.0], [118.0, 114.0, 108.0], (0.5 + broad + 0.6 * patch).clamp(0.0, 1.0));
            // Somebody has mended it with darker squares, and sand lies over its sides.
            let (i, j) = ((along / 5.3).floor(), i32::from(aside > 0.0));
            let mended = hash2(92, i as i32, j) % 5 == 0 && (along / 5.3 - i) > 0.22 && (along / 5.3 - i) < 0.71;
            let c = if mended { c.map(|v| v * 0.66) } else { c };
            let sandy = (step(1.0, 1.9, aside.abs()) * 0.75 + 0.5 * step(0.1, 0.4, patch + tuft)).min(0.85);
            add(tarred, mix(c, [170.0, 150.0, 118.0], sandy * (0.55 + 0.45 * (1.5 - f.tone).clamp(0.0, 1.0))), f, 0.6);
        }
        if sand > SEEN {
            let f = feel(Soil::Sand);
            let c = mix([216.0, 197.0, 156.0], [202.0, 181.0, 140.0], (0.5 + 0.55 * broad + 0.35 * patch + 0.1 * tuft).clamp(0.0, 1.0));
            // What the last tide left, and below it the sand is wet, dark and smooth.
            let left = step(0.09, 0.02, (bed - 0.62 - 0.2 * patch - 0.08 * tuft).abs()) * step(-0.05, 0.6, rough(0.42, 4.0) + 0.7 * tuft);
            let wet = step(0.34, 0.14, bed + 0.14 * patch + 0.04 * tuft);
            let c = mix(mix(c, [112.0, 92.0, 66.0], left * 0.4), [c[0] * 0.66, c[1] * 0.66, c[2] * 0.69], wet);
            add(sand, c, f, 0.75 * (1.0 - 0.8 * wet));
        }
        if edge > SEEN {
            let f = feel(Soil::Gravel);
            add(edge, mix([164.0, 146.0, 118.0], [146.0, 136.0, 120.0], f.kind), Feel { tone: 0.5 + 0.5 * f.tone, ..f }, 0.55);
        }
        if steep > SEEN {
            // On a slope the cloth hangs down along the height, seen from the side the slope looks to.
            let c = cloth(Soil::Rock);
            let hung = |along: f32, way: f32| c.feel(along, bed * 1.8, Point { way: [way, 0.0], ..point });
            let side = step(0.35, 0.65, east * east / (slope * slope).max(1e-6));
            let f = if side >= 1.0 { hung(z, point.way[1]) } else if side <= 0.0 { hung(x + 0.9, point.way[0]) } else { blend(hung(x + 0.9, point.way[0]), hung(z, point.way[1]), side) };
            let up = [east / slope.max(1e-3), north / slope.max(1e-3)];
            let lean = [f.lean[1] * up[0] + f.lean[0] * (1.0 - side), f.lean[1] * up[1] + f.lean[0] * side];
            let c = mix(mix([126.0, 106.0, 84.0], [178.0, 164.0, 142.0], f.kind), [142.0, 114.0, 86.0], (0.2 + 0.8 * patch).clamp(0.0, 0.6));
            add(steep * 0.75 + 0.004, c, Feel { lean, ..f }, 0.7);
        }

        // Where two kinds meet, what stands higher shows first: stones out of the grass, leaves over the earth.
        let all: f32 = parts[..n].iter().map(|p| p.1).sum::<f32>().max(1e-3);
        let height = |p: &([f32; 3], f32, Feel, f32)| p.1 / all + 0.6 * (p.2.tone - 1.0).clamp(-1.0, 1.0) * (p.1 / all * 4.0).min(1.0);
        let top = parts[..n].iter().map(height).fold(0.0, f32::max) - 0.5;
        let (mut c, mut lean, mut sum) = ([0.0f32; 3], [east + groove[0], north + groove[1]], 1e-4f32);
        let mut tone = 0.0;
        for p in &parts[..n] {
            // Where the kinds are smooth, as far away, they flow into each other.
            let w = (height(p) - top).max(0.0) * p.1;
            sum += w;
            tone += w * p.2.tone;
            (0..3).for_each(|k| c[k] += w * p.0[k]);
            (0..2).for_each(|k| lean[k] += w * p.2.lean[k] * p.3);
        }
        (0..3).for_each(|k| c[k] /= sum);
        (0..2).for_each(|k| lean[k] = [east + groove[0], north + groove[1]][k] + (lean[k] - [east + groove[0], north + groove[1]][k]) / sum);
        tone /= sum;
        // A meadow far off has the mean colour of its blades.
        let meadow = ((field + forest) / all).min(1.0) * overgrown;
        let mut c = mix(c, sward(style, c), meadow);

        let (mut open, mut dim) = (open, 1.0f32);
        let mut wet = 0.0f32;
        if fine && seen {
            // Between the leaves of a crown the sun comes through in spots, and the shadow of an edge is not a mist.
            if open > 0.02 && open < 0.98 {
                let holes = 0.9 * rough(0.55, 46.0) + 0.7 * rough(0.19, 47.0);
                open += (step(0.24, 0.76, open + holes * (4.0 * open * (1.0 - open)).sqrt()) - open) * 0.85;
            }
            // The ground is nowhere even: humps as wide as a step and as a hand.
            for (wave, high, lies) in [(1.7f32, 0.075f32, 48.0f32), (0.5, 0.026, 49.0)] {
                let high = high * (1.5 - 9.0 * wide / wave).clamp(0.0, 1.0) * (1.0 - 0.7 * tarred.max(walked));
                if high > 0.0 {
                    let d = wave * 0.10;
                    let here = hill(x, z, wave, lies);
                    lean[0] += (hill(x + d, z, wave, lies) - here) / d * high;
                    lean[1] += (hill(x, z + d, wave, lies) - here) / d * high;
                }
            }
            let made = Made { stony: (edge + 0.5 * steep + 0.8 * stones) / all, leafy: (litter + 0.25 * fallen * turf) / all, lived: (0.6 * village * (1.0 - 0.6 * walked) + 0.1 * road) / all, bare: (0.7 * grit + 0.4 * muddy + 0.12 * sand) / all };
            let slant = [style.sun[0], style.sun[2]].map(|v| (v / style.sun[1]).clamp(-2.5, 2.5));
            if let Some(l) = fine_ground::lies(style.seed, &made, x, z, wide, slant) {
                c = mix(c, l.c, l.cover);
                lean = [0, 1].map(|k| lean[k] + (l.lean[k] + [east, north][k] - lean[k]) * l.cover);
                open *= 1.0 - 0.75 * l.shade;
                dim = 1.0 - 0.35 * l.shade;
            }
            // Where mud lies level water stands in it after the rain.
            let stands = step(0.2, 0.55, muddy / all) * step(0.13, 0.05, slope);
            let low = if stands > 0.0 { hill(x, z, 3.4, 50.0) + 0.3 * hill(x, z, 0.9, 51.0) } else { -1.0 };
            wet = step(0.13, 0.16 + 0.5 * wide.min(0.1), low) * stands;
            c = mix(c, c.map(|v| v * 0.62), step(-0.06, 0.13, low) * stands * (1.0 - wet));
            lean = lean.map(|l| l * (1.0 - 0.9 * wet));
        }

        kept.made = [turf, litter, stones, muddy, sand, tarred, grit, wet];
        let long = (1.0 + lean[0] * lean[0] + lean[1] * lean[1]).sqrt();
        let normal = [-lean[0] / long, 1.0 / long, -lean[1] / long];
        let (sky, full) = (style.light(normal, 0.0), style.light(normal, 1.0));
        // Hollows see less of the sky, but it is never night in them: the lit ground about throws warm light into every shadow.
        let hollow = (above * (0.55 + 0.45 * tone.min(1.0))).max(if fine { 0.42 } else { 0.6 }) * dim;
        let turned = 1.0 - (0..3).map(|k| style.sun[k] * normal[k]).sum::<f32>().max(0.0) * open;
        let mut light = [0, 1, 2].map(|k| sky[k] * hollow + style.sunlight[k] * [0.17, 0.14, 0.10][k] * turned * above + (full[k] - sky[k]) * open);
        // Woods far off: their tops, for the trees are not drawn one by one there.
        if wet > 0.0 {
            // Brown water that shows the sky, the more the flatter one looks at it.
            let (down, ripple) = ((-to[1] / far).clamp(0.0, 1.0), 0.05 * rough(0.3, 52.0));
            let up = [to[0] / far + ripple, down + 0.04, to[2] / far - ripple];
            let long = up.iter().map(|v| v * v).sum::<f32>().sqrt();
            let (sky, shows) = (self.sky(style, up.map(|v| v / long), true), 0.10 + 0.85 * (1.0 - down).powi(4));
            c = [0, 1, 2].map(|k| { let stuff = [84.0, 70.0, 50.0][k] * light[k]; (c[k] * light[k] * (1.0 - wet) + (stuff * (1.0 - shows) + sky[k] * shows * (0.35 + 0.65 * above)) * wet) / light[k].max(0.02) });
        }
        let wood = if flat > CANOPY_M[0] { step(CANOPY_M[0], CANOPY_M[1], flat) * step(0.1, 0.5, wooded(game, x, z)) } else { 0.0 };
        if wood > 0.0 && bed > 0.5 {
            let single = 1.0 - step(700.0, 1300.0, flat);
            // The side towards the sun is lighter, and low between the trees it is dark.
            let faces = if single > 0.0 { (dome(x, z) - dome(x + style.sun[0] * 2.2, z + style.sun[2] * 2.2)) * single } else { 0.0 };
            let tops = 0.62 + 0.42 * (rise / 7.0).min(1.0) + 0.5 * faces.clamp(-0.6, 0.6) + 0.3 * hill(x, z, 60.0, 12.0) + 0.25 * hills(s, x + z, bed + rise, 9.0, 16.0) * single;
            let leaf = [0, 1, 2].map(|k| [74.0, 92.0, 46.0][k] * style.leaf[k] * tops);
            light = [0, 1, 2].map(|k| light[k] + (full[k] - light[k]) * wood);
            return [mix(c, leaf, wood), light];
        }
        [c, light]
    }

    #[allow(clippy::too_many_arguments)]
    fn water(&self, style: &Style, detailed: bool, to: [f32; 3], far: f32, focal: f32, x: f32, z: f32, deep: f32, [open, _, _, _]: [f32; 4]) -> [f32; 3] {
        let s = sheet();
        let v = to.map(|t| -t / far);
        let point = far / focal / v[1].max(0.02).powf(0.7);
        // Slopes of the waves: long ones across the wind and small ones over them.
        let mut lean = [0.0f32; 2];
        let mut lost = 0.0;
        for (wave, high, lies) in [(6.5f32, 0.15f32, 21.0f32), (1.9, 0.17, 22.0), (0.5, 0.15, 23.0), (0.17, 0.10, 28.0)].into_iter().take(if detailed { 4 } else { 3 }) {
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
        let sky = self.sky(style, up.map(|k| k / long), detailed);
        let light = style.light([0.0, 1.0, 0.0], open);
        // Sand shines through where it is shallow; red goes first.
        let way = deep * (1.0 + 0.35 / (0.35 + v[1]));
        let through = [1.5f32, 0.52, 0.46].map(|k| (-k * way).exp());
        let sand = [134.0 * (1.0 + 0.12 * hills(s, x, z, 2.0, 24.0)), 124.0, 100.0];
        // On the bottom the light lies in a net that the waves draw, and there are stones and weed.
        let sand = if detailed {
            let fades = (1.3 - 9.0 * point).clamp(0.0, 1.0) * step(1.6, 0.2, deep);
            // Where the lines of two nets cross it is brightest: one alone would look like the heights on a map.
            let line = |wave: f32, lies: f32| 1.0 - (hills(s, x + 0.2 * hills(s, x, z, 0.8, 29.0), z, wave, lies).abs() * 4.0).min(1.0);
            let net = (line(0.55, 30.0) * line(0.42, 37.0)).sqrt();
            let weed = step(0.25, 0.42, hills(s, x, z, 4.3, 32.0) + 0.3 * hills(s, x, z, 0.6, 33.0));
            sand.map(|v| v * (0.9 + 0.7 * net * net * open * fades) * (1.0 - 0.4 * weed))
        } else {
            sand
        };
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
        // Close by it is made of bubbles, and where the last wave ran out it lies as a thin lace.
        let foam = if detailed {
            let holes = (1.3 - 14.0 * point).clamp(0.0, 1.0);
            let bubbles = step(-0.22, 0.12, hills(s, x, z, 0.19, 34.0) + 0.7 * hills(s, x, z, 0.07, 35.0) + 0.25 * lace);
            let thin = step(0.22, 0.03, deep) * step(0.16, 0.0, hills(s, x, z, 0.33, 36.0).abs()) * step(0.0, 0.25, hills(s, x, z, 0.21, 38.0)) * 0.5 * holes;
            (foam * (1.0 - holes * 0.75 * (1.0 - bubbles))).max(thin * step(-0.1, 0.2, lace))
        } else {
            foam
        };
        mix(c, [228.0, 232.0, 230.0].map(|k: f32| k * light[1].min(1.0)), foam)
    }
}

fn blend(a: Feel, b: Feel, t: f32) -> Feel {
    let of = |a: f32, b: f32| a + (b - a) * t;
    Feel { tone: of(a.tone, b.tone), kind: of(a.kind, b.kind), lean: [of(a.lean[0], b.lean[0]), of(a.lean[1], b.lean[1])] }
}

/// The floor of a house on the ground: boards of a hand and a half, with straight joints, along its longer side.
fn floor(style: &Style, [x0, z0, x1, z1]: &[f32; 4], x: f32, z: f32, point: f32, open: f32, above: f32) -> [[f32; 3]; 2] {
    let (u, v) = if x1 - x0 > z1 - z0 { (x - x0, z - z0) } else { (z - z0, x - x0) };
    const WIDE: f32 = 0.16;
    let row = (v / WIDE).floor();
    let of = |k: i32, n: f32| (hash2(63 + (x0 * 7.0) as u64, row as i32 * 8 + k, n as i32) & 255) as f32 / 255.0;
    // Boards end somewhere, each row at another place.
    let along = u / 2.6 + of(0, 0.0);
    let board = of(1, along.floor());
    let fades = |wide: f32| (1.5 - 1.6 * point / wide).clamp(0.0, 1.0);
    let joint = |off: f32, wide: f32| 1.0 - 0.6 * step(wide + point, wide * 0.4, off) * (wide / (wide + point)).min(1.0);
    let edge = (v / WIDE - row - 0.5).abs();
    let end = (along - along.floor()).min(along.ceil() - along) * 2.6;
    let vein = hills(sheet(), u * 0.12, v, 0.05, 31.0) * fades(0.03) + 0.7 * hills(sheet(), u * 0.2, v, 0.35, 32.0) * fades(0.12);
    let tone = (1.0 + (0.26 * (board - 0.5)) * fades(WIDE) + 0.3 * vein) * joint((0.5 - edge) * WIDE, 0.004) * joint(end, 0.004);
    let c = mix([176.0, 142.0, 102.0], [150.0, 126.0, 98.0], style.worn).map(|v| v * tone * (1.0 + 0.12 * hills(sheet(), x, z, 1.8, 33.0)));
    let (sky, full) = (style.light([0.0, 1.0, 0.0], 0.0), style.light([0.0, 1.0, 0.0], 1.0));
    [c, [0, 1, 2].map(|k| sky[k] * (0.9 * above).max(0.6) + style.sunlight[k] * [0.22, 0.18, 0.13][k] + (full[k] - sky[k]) * open)]
}

/// Which part of the land about a place is wood, 0 to 1: it runs out over the width of a tree, not along the squares of the map.
fn wooded(game: &Battle, x: f32, z: f32) -> f32 {
    const WIDE: f32 = 8.0;
    let s = sheet();
    let (u, v) = ((x + 7.0 * hills(s, x, z, 19.0, 6.0)) / WIDE, (z + 7.0 * hills(s, x, z, 19.0, 7.0)) / WIDE);
    let (iu, iv) = (u.floor(), v.floor());
    let (fu, fv) = (u - iu, v - iv);
    let is = |a: f32, b: f32| if game.land.cover((iu + a) * WIDE, (iv + b) * WIDE) == Cover::Forest { 1.0 } else { 0.0 };
    (is(0.0, 0.0) * (1.0 - fu) + is(1.0, 0.0) * fu) * (1.0 - fv) + (is(0.0, 1.0) * (1.0 - fu) + is(1.0, 1.0) * fu) * fv
}

/// The round top of the nearest tree of a far wood: 0 in the gaps, 1 at its highest.
fn dome(x: f32, z: f32) -> f32 {
    const WIDE: f32 = 6.0;
    let (i, j) = ((x / WIDE).floor() as i32, (z / WIDE).floor() as i32);
    let mut top = 0.0f32;
    for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (a, b))) {
        let dice = hash2(57, i + a, j + b);
        let of = |shift: u32| (dice >> shift & 255) as f32 / 255.0;
        let (cx, cz, r) = (((i + a) as f32 + of(0)) * WIDE, ((j + b) as f32 + of(8)) * WIDE, 3.2 + 2.2 * of(16));
        let off = ((x - cx).powi(2) + (z - cz).powi(2)) / (r * r);
        if off < 1.0 {
            top = top.max((1.0 - off).sqrt() * (0.55 + 0.45 * of(24)));
        }
    }
    top
}

/// How far the tops of a wood stand over the ground where its trees are no longer drawn one by one.
pub fn canopy(game: &Battle, x: f32, z: f32, bed: f32, far: f32) -> f32 {
    if far < CANOPY_M[0] || bed < 0.5 {
        return 0.0;
    }
    let wood = wooded(game, x, z);
    if wood < 0.1 {
        return 0.0;
    }
    // Farther off single trees are smaller than a point.
    let single = 1.0 - step(700.0, 1300.0, far);
    let top = if single > 0.0 { 0.6 + (dome(x, z) - 0.6) * single } else { 0.6 };
    step(CANOPY_M[0], CANOPY_M[1], far) * step(0.1, 0.75, wood) * (2.0 + 7.5 * top + 3.0 * hills(sheet(), x, z, 40.0, 11.0))
}

/// How strongly the blue wall of the zone lies over what is behind it, the wall being so far away: haze takes it like everything else.
pub fn wall(style: &Style, far: f32) -> f32 {
    WALL[1] + (WALL[0] - WALL[1]) * 0.5f32.powf(far / style.half_gone_m)
}

/// The same against the sky, `up` metres above the eye and `round` metres along the wall: it runs out above, in faint upright streaks.
pub fn wall_in_the_sky(style: &Style, far: f32, up: f32, round: f32) -> f32 {
    let high = (up / 60.0).clamp(0.0, 1.0);
    let streak = value_noise(71, round / 5.0, 0.5) + 0.5 * value_noise(72, round / 1.7, 0.5) - 0.75;
    let part = 1.0 - step(700.0, 1500.0, far);
    wall(style, far) * (1.0 - step(0.25, 1.0, high + 0.16 * streak * part * high)) * (1.0 + 0.5 * streak * part * high)
}

/// The colour of a meadow whose blades are not told apart: between them one sees the earth.
pub fn sward(style: &Style, earth: [f32; 3]) -> [f32; 3] {
    mix(earth, blades(style), 0.55).map(|v| v * 0.85)
}

/// The blades of the grass of a match.
pub fn blades(style: &Style) -> [f32; 3] {
    [0, 1, 2].map(|k| [94.0, 122.0, 52.0][k] * (1.0 + (style.leaf[k] - 1.0) * 0.8))
}

impl Casts {
    fn of(game: &Battle, style: &Style, x0: f32, z0: f32) -> Self {
        let land = &game.land;
        let sun = style.sun;
        let slant = [sun[0] / sun[1], sun[2] / sun[1]];
        let climb = sun[1] / sun[0].hypot(sun[2]).max(1e-3);
        let flat = sun[0].hypot(sun[2]).max(1e-3);
        let mut hill = Vec::with_capacity((PARTS + 1) * (PARTS + 1));
        let mut ground = Vec::with_capacity((PARTS + 1) * (PARTS + 1));
        let mut lowest = f32::INFINITY;
        for j in 0..=PARTS {
            for i in 0..=PARTS {
                let (x, z) = (x0 + i as f32 * PART_M, z0 + j as f32 * PART_M);
                ground.push(land.surface(x, z));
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
                    // Where its shadow comes to this part it may already lie below the ground.
                    let k = j * (PARTS + 1) + i;
                    let bottom = ground[k].min(ground[k + 1]).min(ground[k + PARTS + 1]).min(ground[k + PARTS + 2]);
                    if near <= far && top - long * near > bottom - 0.05 {
                        parts[j * PARTS + i].push(id);
                    }
                }
            }
        };
        each_block(game, lo, hi, |i, b| if !matches!(b.solid, Solid::Glass | Solid::Door) { into(i, b.lo, b.hi, b.y[1]) });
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
        let floors = game.houses.iter().map(|h| [h.lo[0], h.lo[1], h.hi[0], h.hi[1]]).filter(|h| h[0] < x0 + CAST_M && h[2] > x0 && h[1] < z0 + CAST_M && h[3] > z0);
        Casts { from, ids, hill, roads: roads.collect(), floors: floors.collect(), paths: paths(game, x0, z0) }
    }
}

/// Every village has a road to the nearest one named before it, as in land.rs.
fn roads(game: &Battle) -> Vec<[f32; 4]> {
    let all = &game.land.villages;
    let far = |a: usize, b: usize| (all[a].x - all[b].x).hypot(all[a].z - all[b].z);
    (1..all.len()).filter_map(|i| (0..i).min_by(|a, b| far(*a, i).total_cmp(&far(*b, i))).map(|to| [all[i].x, all[i].z, all[to].x, all[to].z])).collect()
}

/// From every door to the next one of another house, if that is near: there nothing grows.
fn paths(game: &Battle, x0: f32, z0: f32) -> Vec<[f32; 4]> {
    let near = |x: f32, z: f32| (x - x0 - CAST_M / 2.0).abs() < CAST_M && (z - z0 - CAST_M / 2.0).abs() < CAST_M;
    let doors: Vec<(usize, [f32; 2], [f32; 2])> = game.houses.iter().enumerate().flat_map(|(i, h)| h.openings.iter().filter(|o| !o.window && o.storey == 0).map(move |o| (i, [o.at[0], o.at[2]], [o.at[0] + o.out.sin() * 1.7, o.at[2] + o.out.cos() * 1.7]))).filter(|d| near(d.1[0], d.1[1])).collect();
    let far = |a: &[f32; 2], b: &[f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let to = |d: &(usize, [f32; 2], [f32; 2])| doors.iter().filter(|e| e.0 != d.0).min_by(|a, b| far(&a.2, &d.2).total_cmp(&far(&b.2, &d.2))).filter(|e| far(&e.2, &d.2) < 32.0).map(|e| [d.2[0], d.2[1], e.2[0], e.2[1]]);
    let all = doors.iter().flat_map(|d| [Some([d.1[0], d.1[1], d.2[0], d.2[1]]), to(d)]).flatten();
    all.filter(|p| p[0].min(p[2]) < x0 + CAST_M + 1.5 && p[0].max(p[2]) > x0 - 1.5 && p[1].min(p[3]) < z0 + CAST_M + 1.5 && p[1].max(p[3]) > z0 - 1.5).collect()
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
    fn of(style: &Style, detailed: bool) -> Self {
        if detailed {
            return Sky::fine(style);
        }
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
        Sky { all, round: SKY_ROUND, high: SKY_UP }
    }
}

impl Sky {
    /// The same sky in twice as many points each way, whose clouds are heaps: bright where the sun meets them, grey where they lie in their own shadow,
    /// and frayed at their edges.
    fn fine(style: &Style) -> Self {
        let seed = style.seed ^ 0x736b_79;
        let dice = |k: i32| (hash2(seed, k, 3) >> 40) as f32 / 16_777_216.0;
        let grey = ((0.70 - style.sunlight[0]) / 0.55).clamp(0.0, 1.0);
        let (cover, wide, way) = (0.30 + 0.2 * dice(1) + 0.24 * grey, 0.9 + 0.7 * dice(2), dice(3) * 6.28);
        let (wc, ws) = (way.cos(), way.sin());
        // How thick the cloud is over a place, 0 where there is none.
        let thick = |x: f32, z: f32, fine: u32| {
            let (u, v) = ((x * wc + z * ws) * wide, (z * wc - x * ws) * wide * 1.2);
            let base = fbm(seed, u, v, 4) * 1.25 - 0.06 - (1.0 - cover);
            if base < -0.16 {
                return 0.0;
            }
            // Heaps upon heaps: every one round above its neighbours.
            let heaps = (0..fine).map(|k| { let by = 5.3 * 2.1f32.powi(k as i32); (value_noise(seed ^ (40 + u64::from(k)), u * by + 3.1, v * by) * 2.0 - 1.0).abs() * 0.56f32.powi(k as i32) }).sum::<f32>();
            (base + 0.20 * (0.62 - heaps)).max(0.0)
        };
        let glow = [1.0f32, 0.93, 0.8];
        let (round, high) = (SKY_ROUND * 2, SKY_UP * 2);
        let row = |j: usize| -> Vec<[f32; 3]> {
            let up = (j as f32 / (high - 1) as f32).powi(2);
            let flat = (1.0 - up * up).max(0.0).sqrt();
            (0..round).map(|i| {
                let turn = i as f32 / round as f32 * std::f32::consts::TAU;
                let d = [turn.sin() * flat, up, turn.cos() * flat];
                let near = (0..3).map(|k| d[k] * style.sun[k]).sum::<f32>().max(0.0);
                let mut c = mix(style.haze, mix(style.sky[1], style.sky[0], step(-0.1, 0.75, up).powf(0.8)), step(0.0, 0.16, up));
                let warm = (near.powi(6) * 0.20 + near.powi(40) * 0.25 + near.powi(400) * 0.35) * (1.0 - 0.6 * grey);
                c = [0, 1, 2].map(|k| c[k] + (255.0 * glow[k] - c[k]).max(0.0) * warm);
                if up > 0.004 {
                    let away = 1.0 / (up + 0.13);
                    let (x, z) = (d[0] * away, d[2] * away);
                    let veil = step(0.45, 0.9, value_noise(seed ^ 5, (x * wc + z * ws) * 0.5, (z * wc - x * ws) * 2.6)) * fbm(seed ^ 6, (x * wc + z * ws) * 1.4, (z * wc - x * ws) * 9.0, 4);
                    c = mix(c, [236.0, 238.0, 240.0], veil * 0.30 * step(0.05, 0.3, up));
                    let here = thick(x, z, 5);
                    if here > 0.0 {
                        // What lies between this place and the sun takes its light, the nearest of it most.
                        let before: f32 = [(0.05f32, 1.0f32), (0.13, 0.8), (0.27, 0.6)].iter().map(|(t, by)| by * thick(x + style.sun[0] * t, z + style.sun[2] * t, 3)).sum();
                        let lit = (-5.5 * before - 1.2 * here).exp();
                        let edge = (1.0 - here / 0.12).clamp(0.0, 1.0);
                        let (dark, bright) = ([146.0, 156.0, 174.0].map(|v: f32| v * (1.0 - 0.14 * grey)), [255.0, 251.0, 243.0].map(|v: f32| v * (1.0 - 0.16 * grey)));
                        let white = mix(dark, bright, (0.16 + 0.95 * lit + 0.35 * edge * near.powi(4)).min(1.0));
                        // Low ones lie behind more air.
                        c = mix(c, mix(white, style.haze, 0.35 * step(0.30, 0.03, up)), (here / 0.085).min(1.0).powf(0.8) * 0.96 * step(0.0, 0.10, up));
                    }
                }
                let disc = step(0.99955, 0.9998, near) * (1.0 - 0.7 * grey);
                mix(c, [255.0, 252.0, 240.0], disc)
            }).collect()
        };
        // On threads of their own, as the pictures of leaves are: whoever draws may be waiting for this sky.
        let many = std::thread::available_parallelism().map_or(1, |n| n.get()).min(6);
        let mut rows: Vec<(usize, Vec<[f32; 3]>)> = std::thread::scope(|s| {
            let row = &row;
            let hands: Vec<_> = (0..many).map(|k| s.spawn(move || (k..high).step_by(many).map(|j| (j, row(j))).collect::<Vec<_>>())).collect();
            hands.into_iter().flat_map(|h| h.join().expect("a sky is painted")).collect()
        });
        rows.sort_by_key(|r| r.0);
        Sky { all: rows.into_iter().flat_map(|r| r.1).collect(), round, high }
    }
}

/// How a photograph keeps light and dark: a soft toe, a soft shoulder, and colours a little less full.
pub struct Tone([f32; 256]);

impl Tone {
    pub fn new() -> Self {
        Tone(std::array::from_fn(|i| {
            let v = i as f32 / 255.0;
            // A little longer in the light, then steepest in the middle and flat at both ends.
            let v = v.powf(0.74);
            let bent = v * v * (3.0 - 2.0 * v);
            let c = v + (bent - v) * 0.34;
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

    /// Whatever stands towards the sun, tried against every block of the island.
    fn shadows_told_wrong(game: &Battle, style: &Style, all: impl Iterator<Item = [f32; 3]>) -> (usize, usize, Vec<([f32; 3], f32)>) {
        let (mut lit, mut dark, mut wrong) = (0, 0, Vec::new());
        for (i, p) in all.enumerate() {
            let at = [p[0], p[1] + 0.05 + (i % 5) as f32 * 0.9, p[2]];
            // Leaves let some of it through, and what a place is inside of does not count.
            let inside = game.blocks.iter().any(|b| at[0] > b.lo[0] && at[0] < b.hi[0] && at[2] > b.lo[1] && at[2] < b.hi[1] && at[1] > b.y[0] && at[1] < b.y[1]);
            let hit = |leaves: bool| game.blocks.iter().filter(|b| b.solid != Solid::Glass && (b.solid == Solid::Leaves) == leaves).any(|b| super::super::world::ray_box(at, style.sun, b).is_some_and(|t| t > 0.0));
            if inside || hit(true) {
                continue;
            }
            let (open, stands) = (game.outdoors.sunny(game, style, at), hit(false));
            if stands { dark += 1 } else { lit += 1 }
            // Bushes and hills are not among the blocks, so what is free of blocks may be dark all the same, but seldom.
            if stands && open > 0.95 || !stands && open < 0.05 {
                wrong.push((at, open));
            }
        }
        (lit, dark, wrong)
    }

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
        let (lit, dark, wrong) = shadows_told_wrong(&game, &style, dry(&game, 12_000).into_iter());
        assert!(lit > 1000 && dark > 100, "{lit} lit, {dark} dark");
        assert!(wrong.len() * 100 < lit + dark, "{} of {}: {:?}", wrong.len(), lit + dark, &wrong[..wrong.len().min(5)]);
    }

    #[test]
    fn what_stands_high_on_a_bank_throws_its_shadow_down_to_its_foot_under_a_low_sun() {
        let game = Battle::new(7002, BattleConfig { green: true, close: true, strange: true, ..BattleConfig::official_like() });
        let style = Style::of(game.seed, true);
        // From the middle of everything solid down along the light, to where its shadow lies far below it.
        let mut fell = 0;
        for b in game.blocks.iter().filter(|b| matches!(b.solid, Solid::Rock | Solid::Trunk | Solid::Wall | Solid::Roof)) {
            let from = [(b.lo[0] + b.hi[0]) / 2.0, (b.y[0] + b.y[1]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0];
            let at = |t: f32| [0, 1, 2].map(|k| from[k] - style.sun[k] * t);
            let Some(t) = (1..260).map(|t| t as f32 * 0.5).find(|t| at(*t)[1] < game.land.surface(at(*t)[0], at(*t)[2]) + 0.3) else { continue };
            // Not so far below that the edge of the shadow is all there is.
            if (16.0..30.0).contains(&(style.sun[1] * t)) {
                fell += 1;
                let open = game.outdoors.sunny(&game, &style, at(t - 0.5));
                assert!(open < 0.95, "{:?} at {from:?} throws none on {:?}: {open}", b.solid, at(t));
            }
        }
        assert!(fell > 20, "{fell}");
    }

    #[test]
    fn the_wall_of_the_zone_fades_with_its_distance_and_ends_softly_above() {
        for style in (0..20).map(|seed| Style::of(seed, seed % 2 == 0)) {
            let far: Vec<f32> = (0..30).map(|k| wall(&style, k as f32 * 100.0)).collect();
            assert!(far[0] == WALL[0] && far.windows(2).all(|p| p[1] < p[0]) && far[29] >= WALL[1]);
            // Where it meets the land it is as strong as over the land, and its end cannot be seen.
            for d in [50.0, 800.0] {
                assert!((wall_in_the_sky(&style, d, 0.0, 7.0) - wall(&style, d)).abs() < 1e-3);
                let up: Vec<f32> = (0..=70).map(|h| wall_in_the_sky(&style, d, h as f32, 7.0)).collect();
                assert!(up[70] == 0.0 && up.windows(2).all(|p| (p[1] - p[0]).abs() < 0.03));
            }
        }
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
