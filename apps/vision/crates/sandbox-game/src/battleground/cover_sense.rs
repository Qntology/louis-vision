//! What stands about that somebody could get behind, from two pictures of the player's own camera with a short step between them. It has one eye; the step
//! gives it a second place to look from, and SGBM ([`lv_spatial::stereo`]) says how far everything is. The way of the step is known from the keys and the
//! published pace. Trunks, rocks and walls are near and stand still: what this is good for.
//!
//! Nothing here knows the island: two pictures, a few numbers of the player's own, and [`Upright`]s come out.

use lv_spatial::frame::Rgb;
use lv_spatial::pyramid::PyramidCfg;
use lv_spatial::stereo::{sgbm, SgbmCfg, StereoRig};
use rayon::prelude::*;

use super::view::{under_map, under_signs, FRAME_H, FRAME_W};
use super::world::EYE;
use crate::render::GameFrame;

/// The pictures are matched at half their size.
const W: usize = FRAME_W as usize / 2;
const H: usize = FRAME_H as usize / 2;
/// Rows of it that are matched, and how many of them lie above the horizon: uphill things stand high in the picture.
const ROWS: usize = 224;
const OVER: usize = 96;
/// Where the camera stands behind the shoulder: back, aside and up from the eye (docs/battleground_frames.md of the harness).
pub const BEHIND: [f32; 3] = [2.7, 0.3, 0.4];
/// Farther than this from the camera a quarter of a point is metres.
const FAR_M: f32 = 33.0;
/// Squares of the ground before it: their side, and how many aside and ahead.
const PATCH_M: f32 = 2.5;
const PATCHES: (usize, usize) = (28, 14);
/// Of a step that came all its way the ground hardly ever seems to lie deeper than this many times its depth: of 170 whole steps that nothing else spoke
/// against one in sixteen. On a slope a step that came three quarters of its way cannot be told from a whole one by the ground alone.
const TOO_DEEP: f32 = 1.7;
/// What rises less than this over where it stands hides nobody, not even crouched.
const LEAST_M: f32 = 0.55;

/// What the player did between the two pictures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moved {
    /// So many metres to the right, or to the left if less than nothing.
    Aside(f32),
    /// The camera rose by so much, or sank.
    Up(f32),
}

/// How a picture was taken, as far as the player knows it itself.
#[derive(Clone, Copy, Debug)]
pub struct Stood {
    /// From behind the shoulder.
    pub third: bool,
    /// By the camera on its chest, its picture made straight (bodycam_eyes.rs).
    pub chest: bool,
    /// 0 standing, 1 crouched, 2 lying.
    pub stance: usize,
    /// How far up it looked.
    pub pitch: f32,
    /// Points to a unit of tangent.
    pub focal: f32,
}

impl Stood {
    fn camera_high(&self) -> f32 {
        if self.chest {
            return super::bodycam::HIGH[self.stance.min(2)];
        }
        EYE[self.stance.min(2)] + if self.third { BEHIND[2] + BEHIND[0] * -self.pitch.sin() } else { 0.0 }
    }

    /// Where the camera stands from its eye: back, to the right, up.
    pub fn back(&self) -> [f32; 3] {
        let k = self.stance.min(2);
        if self.chest { [-super::bodycam::BEFORE, 0.0, super::bodycam::HIGH[k] - EYE[k]] } else if self.third { BEHIND } else { [0.0; 3] }
    }
}

/// Something that stands up from the ground.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Upright {
    /// Its left and its right end as the player sees them: metres to the right of its own feet and before them.
    pub ends: [[f32; 2]; 2],
    /// How far its top is over the ground there, as far as was asked, and as much of it as was seen.
    pub high: f32,
    pub tall: f32,
    /// It would stop a round: smooth and closed. Leaves and grass do not.
    pub stops: bool,
    pub looks: Texture,
}

/// By what the solid is told from the green.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Texture {
    /// The part of it of which a depth is known.
    pub filled: f32,
    /// How much the depth goes to and fro from point to point, in parts of itself.
    pub rough: f32,
    /// How uneven its top is from column to column, in metres.
    pub ragged: f32,
    /// How much green there is more than red and blue, of all light.
    pub green: f32,
    /// How bright it is, 0 to 1, and how much that changes from point to point.
    pub light: f32,
    pub grain: f32,
    /// That green less the green of the ground before the player, whatever the light is.
    pub greener: f32,
    /// Columns of the matched picture.
    pub columns: usize,
    /// Where it is in the picture at half size: left, top, right, bottom.
    pub shown: [usize; 4],
}

impl Upright {
    pub fn middle(&self) -> [f32; 2] {
        [(self.ends[0][0] + self.ends[1][0]) / 2.0, (self.ends[0][1] + self.ends[1][1]) / 2.0]
    }
    pub fn wide(&self) -> f32 {
        (self.ends[1][0] - self.ends[0][0]).hypot(self.ends[1][1] - self.ends[0][1])
    }
    /// How far to the right its middle is, and how far off.
    pub fn way(&self) -> (f32, f32) {
        let m = self.middle();
        (m[0].atan2(m[1]), m[0].hypot(m[1]))
    }
}

/// Why a pair says nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
pub enum Refused {
    /// The step is too short or too long to be one.
    NoStep,
    /// The two pictures are of one place: something stood in the way.
    Blocked,
    /// The ground lies too deep for the whole step: something stopped it when it had come so many parts of a hundred.
    Short(u32),
    /// Its own back does not stand where it does when the camera is as far behind it as ever: something behind pushes the camera forward.
    Pushed,
    /// The ground does not lie where it must if the step was what it was meant to be.
    WrongGround,
    /// Too little could be matched.
    Unlike,
}

/// What is known of one end of a wall.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub enum End {
    /// Beside it one sees farther than the wall goes: there it ends, or turns away.
    Open,
    /// Past it the wall may go on: nothing is known there, or something stands before it.
    #[default]
    Unknown,
    /// There ends what two pictures have in common.
    Cut,
}

/// A stretch of something flat that stands up from the ground: whatever its pieces were taken for, they lie on one line.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Wall {
    pub thing: Upright,
    pub ends_are: [End; 2],
}

/// All that came of a pair. The depth is for pictures of it only.
#[derive(Clone, Debug, Default)]
pub struct Seen {
    pub uprights: Vec<Upright>,
    /// What of it is flat, and the columns in which that stands. The uprights are said as if nothing were known of it.
    pub walls: Vec<Wall>,
    pub flat: Vec<bool>,
    /// Metres from the camera, straight ahead, for every point of the later picture at half its size; not a number where nothing is known.
    pub depth: Vec<f32>,
    /// By how much the camera rose for every metre of the step, as far as the pictures tell.
    pub leans: f32,
    /// How deep the ground seems to lie, of how deep it does, if the step was what it was meant to be.
    pub ground: f32,
}

pub const DEPTH_W: usize = W;
pub const DEPTH_H: usize = H;

/// A picture at half its size, only how light it is.
pub(super) fn half(frame: &GameFrame) -> Vec<f32> {
    let (w, rgb) = (FRAME_W as usize, &frame.rgb);
    let mut out = vec![0.0; W * H];
    out.par_chunks_mut(W).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            let mut sum = 0u32;
            for i in [(2 * y * w + 2 * x) * 3, ((2 * y + 1) * w + 2 * x) * 3] {
                let p = &rgb[i..i + 6];
                sum += 2 * (u32::from(p[0]) + u32::from(p[3])) + 5 * (u32::from(p[1]) + u32::from(p[4])) + u32::from(p[2]) + u32::from(p[5]);
            }
            *v = sum as f32 / 32.0;
        }
    });
    out
}

pub(super) fn between(img: &[f32], x: f32, y: f32) -> f32 {
    let (x, y) = (x.clamp(0.0, W as f32 - 1.001), y.clamp(0.0, H as f32 - 1.001));
    let (i, j) = (x as usize, y as usize);
    let (a, b, k) = (x - i as f32, y - j as f32, j * W + i);
    (img[k] * (1.0 - a) + img[k + 1] * a) * (1.0 - b) + (img[k + W] * (1.0 - a) + img[k + W + 1] * a) * b
}

/// Whether the player's own back stands there in a picture from behind the shoulder, or a sign lies over it: x and y at half size.
fn own(x: f32, y: f32, horizon: f32, s: &Stood) -> bool {
    let (fx, fy) = (x * 2.0, y * 2.0);
    if under_map(fx, fy) || under_signs(fx, fy) || fy > 530.0 && (380.0..650.0).contains(&fx) || (fx - 512.0).abs() < 9.0 && (fy - 288.0).abs() < 9.0 {
        return true;
    }
    if s.chest {
        // His rifle from the lower right to a little under the middle, and the sleeve under it, with what they sway.
        let below = fy - 352.0;
        return below > 0.0 && fx > 530.0 && fx < 640.0 + below * 1.15 || fy > 462.0 && fx > 330.0 && fx < 860.0;
    }
    if !s.third {
        return false;
    }
    let f = s.focal / 2.0;
    // His head is a little under the camera; the arms and the rifle reach out to the right.
    let (left, right) = (W as f32 / 2.0 - 0.72 / BEHIND[0] * f, W as f32 / 2.0 + 0.16 / BEHIND[0] * f);
    let top = horizon + (BEHIND[2] - 0.24) / BEHIND[0] * f;
    (left..right).contains(&x) && y > top
}

/// How much the camera rose for each metre aside, by the few hundred places that are easiest to find again.
fn leaning(after: &[f32], before: &[f32], horizon: f32, mirrored: bool, most: usize, s: &Stood) -> f32 {
    const LEANS: i32 = 14;
    const R: i32 = 3;
    let at = |img: &[f32], x: i32, y: i32| img[y.clamp(0, H as i32 - 1) as usize * W + if mirrored { W as i32 - 1 - x } else { x }.clamp(0, W as i32 - 1) as usize];
    // In the dark all that is to be told apart differs by less, and by as much of its light.
    let (mut sum, mut n) = (0.0, 0.0f32);
    for y in (horizon as i32..horizon as i32 + 100).step_by(9).filter(|y| (0..H as i32).contains(y)) {
        for x in (8..W as i32 - 8).step_by(17) {
            (sum, n) = (sum + at(after, x, y), n + 1.0);
        }
    }
    let least = 14.0 * (sum / n.max(1.0) / 80.0).clamp(0.12, 1.0);
    let mut spots = Vec::new();
    for y in (horizon as i32 - 16..horizon as i32 + 100).step_by(9).filter(|y| (8..H as i32 - 8).contains(y)) {
        for x in (most as i32 / 2..W as i32 - 8).step_by(17) {
            let own_x = if mirrored { W as i32 - 1 - x } else { x };
            let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
            for k in -R..=R {
                let v = at(after, x + k, y);
                (low, high) = (low.min(v), high.max(v));
            }
            if high - low > least && !own(own_x as f32, y as f32, horizon, s) {
                spots.push((x, y));
            }
        }
    }
    let costs: Vec<[f32; 2 * LEANS as usize + 1]> = spots.par_iter().map(|(x, y)| {
        std::array::from_fn(|k| {
            let lean = (k as i32 - LEANS) as f32 * 0.04;
            let mut best = f32::INFINITY;
            for d in 2..most as i32 {
                let down = (d as f32 * lean).round() as i32;
                let mut sum = 0.0;
                for j in -R..=R {
                    for i in -R..=R {
                        sum += (at(after, x + i, y + j) - at(before, x + i - d, y + j - down)).abs();
                    }
                    if sum >= best {
                        break;
                    }
                }
                best = best.min(sum);
            }
            best.min(1200.0)
        })
    }).collect();
    let total: Vec<f32> = (0..=2 * LEANS as usize).map(|k| costs.iter().map(|c| c[k]).sum()).collect();
    let (best, _) = total.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1)).expect("some leans");
    if costs.len() < 12 || total[LEANS as usize] < total[best] * 1.02 {
        return 0.0;
    }
    let part = if (1..total.len() - 1).contains(&best) {
        let (a, b, c) = (total[best - 1], total[best], total[best + 1]);
        ((a - c) / (2.0 * (a + c - 2.0 * b)).max(1e-3)).clamp(-0.5, 0.5)
    } else { 0.0 };
    (best as f32 - LEANS as f32 + part) * 0.04
}

/// `before` and `after`: the pictures at the two ends of the step, both looking the same way. What comes out is said from where the later one was taken.
pub fn two_looks(before: &GameFrame, after: &GameFrame, moved: Moved, s: &Stood) -> Result<Seen, Refused> {
    let (base, up) = match moved { Moved::Aside(m) => (m, false), Moved::Up(m) => (m, true) };
    if !(0.2..1.6).contains(&base.abs()) || (before.width, before.height) != (FRAME_W, FRAME_H) || (after.width, after.height) != (FRAME_W, FRAME_H) {
        return Err(Refused::NoStep);
    }
    let (a, b) = rayon::join(|| half(after), || half(before));
    let f = s.focal / 2.0;
    let horizon = H as f32 / 2.0 + f * s.pitch.tan();
    // The nearest that is asked for: from behind the shoulder nothing nearer than its own back.
    let nearest = if s.chest { 1.2 } else if !s.third { 1.1 } else if base.abs() < 0.5 { 2.9 } else { 3.2 };
    if same_place(&a, &b, horizon, s) {
        return Err(Refused::Blocked);
    }
    // While it gets up or down its own body moves in the picture.
    if s.third && !up && s.stance < 2 && !its_back_stands_still(&a, &b, horizon, s) {
        return Err(Refused::Pushed);
    }
    let most = (f * base.abs() / nearest).ceil() as usize + 1;
    // Seen from the later picture everything has gone against the step. Turned over where that is to the left, it is to the right.
    let mirrored = base > 0.0 && !up || base < 0.0 && up;
    let leans = if up { 0.0 } else { leaning(&a, &b, horizon, mirrored, most, s) };
    let (gw, gh) = if up { (H, W) } else { (W, ROWS) };
    let top = (horizon - OVER as f32).round().clamp(0.0, (H - ROWS) as f32);
    let long = (1.0 + leans * leans).sqrt();
    let (c, n) = (1.0 / long, leans / long);
    let middle = (W as f32 / 2.0, horizon);
    let flip = |x: f32| if mirrored { W as f32 - 1.0 - x } else { x };
    // Where a point of the matched pictures lies in the picture itself.
    let place = |x: usize, y: usize| -> (f32, f32) {
        if up {
            return (y as f32, if mirrored { (H - 1 - x) as f32 } else { x as f32 });
        }
        let (p, q) = (x as f32 - middle.0, y as f32 + top - middle.1);
        (flip(middle.0 + p * c - q * n), middle.1 + p * n + q * c)
    };
    let picture = |img: &[f32], rows: std::ops::Range<usize>| {
        let mut data = vec![0u8; gw * rows.len() * 3];
        data.par_chunks_mut(gw * 3).zip(rows.clone().into_par_iter()).for_each(|(row, y)| {
            for x in 0..gw {
                let (px, py) = place(x, y);
                row[x * 3..x * 3 + 3].fill(between(img, px, py).clamp(0.0, 254.0) as u8);
            }
        });
        Rgb::new(gw as u32, rows.len() as u32, data)
    };
    // Four ways to a point and not eight: as many trunks were found, in two thirds of the time.
    let cfg = SgbmCfg { min_depth_m: nearest * long, max_depth_m: 60.0, min_texture: 0.5, max_rel_sigma: 0.6, saturated: 255, paths: 4, speckle_size: 12, uniqueness: 0.05, ..SgbmCfg::default() };
    let rig = StereoRig { focal_px: f, baseline_m: base.abs() * long, subpixel_px: 0.25 };
    // In two halves that lie over each other by some rows, as the matcher itself goes down the picture and up in one thread each.
    let part = |rows: std::ops::Range<usize>| -> Option<Vec<f32>> {
        let grid = PyramidCfg { l1_short: gw.min(rows.len()) / 16, l1_budget: gw / 16 * rows.len() / 16, ..PyramidCfg::default() };
        let (one, two) = rayon::join(|| picture(&a, rows.clone()), || picture(&b, rows.clone()));
        sgbm(&one, &two, &rig, &cfg, Some(&grid)).ok().map(|out| out.depth).filter(|d| (d.width as usize, d.height as usize) == (gw, rows.len())).map(|d| d.data)
    };
    const LAPS: usize = 16;
    let (upper, lower) = rayon::join(|| part(0..gh / 2 + LAPS), || part(gh / 2 - LAPS..gh));
    let (mut found, lower) = (upper.ok_or(Refused::Unlike)?, lower.ok_or(Refused::Unlike)?);
    found.truncate(gh / 2 * gw);
    found.extend_from_slice(&lower[LAPS * gw..]);
    // Back to the later picture, point by point.
    let mut depth = vec![f32::NAN; W * H];
    depth.par_chunks_mut(W).enumerate().for_each(|(y, row)| {
        for (x, v) in row.iter_mut().enumerate() {
            if own(x as f32, y as f32, horizon, s) {
                continue;
            }
            let (gx, gy) = if up {
                (if mirrored { (H - 1 - y) as f32 } else { y as f32 }, x as f32)
            } else {
                let (p, q) = (flip(x as f32) - middle.0, y as f32 - middle.1);
                (middle.0 + p * c + q * n, middle.1 - p * n + q * c - top)
            };
            let (i, j) = (gx.round(), gy.round());
            if i >= 0.0 && j >= 0.0 && (i as usize) < gw && (j as usize) < gh {
                *v = found[j as usize * gw + i as usize];
            }
        }
    });
    let known = depth.iter().filter(|z| z.is_finite()).count();
    if known < 1500 {
        return Err(Refused::Unlike);
    }
    let land = Ground::under(&depth, horizon, s);
    if !up {
        let deep = land.fits.max(land.deep);
        if deep > TOO_DEEP {
            return Err(Refused::Short((100.0 / deep) as u32));
        }
    }
    if !(0.5..1.75).contains(&land.fits) {
        return Err(Refused::WrongGround);
    }
    let columns: Vec<Option<Column>> = (0..W).into_par_iter().map(|x| stands_in(&depth, x, base.abs(), horizon, s, &land)).collect();
    let uprights = uprights(after, &columns, horizon, s);
    // Of a step to the left the left rim of the later picture is not in the earlier one, and what stands behind the left side of something is not either.
    let step = if up { 0 } else if base < 0.0 { -1 } else { 1 };
    let (walls, flat) = walls(after, &depth, &columns, base.abs(), step, horizon, s);
    Ok(Seen { uprights, walls, flat, depth, leans, ground: land.fits })
}

/// What a depth says that came otherwise than by a step of its own: for every point of this picture at half size metres straight ahead, or not a number.
/// None: too little of it is known, or the ground is not where it must be.
pub fn reads_a_depth(depth: Vec<f32>, frame: &GameFrame, s: &Stood) -> Option<Seen> {
    // As fine as by a step of this length.
    const AS_BY_M: f32 = 0.6;
    if depth.iter().filter(|z| z.is_finite()).count() < 1500 {
        return None;
    }
    let horizon = H as f32 / 2.0 + s.focal / 2.0 * s.pitch.tan();
    let land = Ground::under(&depth, horizon, s);
    let columns: Vec<Option<Column>> = (0..W).into_par_iter().map(|x| stands_in(&depth, x, AS_BY_M, horizon, s, &land)).collect();
    let uprights = uprights(frame, &columns, horizon, s);
    let (walls, flat) = walls(frame, &depth, &columns, AS_BY_M, 0, horizon, s);
    Some(Seen { uprights, walls, flat, depth, leans: 0.0, ground: land.fits })
}

/// Its own head goes along with the camera and stands in both pictures at one place, a hand's breadth under the middle and to the left: if the camera is as
/// far behind it as ever. Something close behind it pushes the camera forward, and then the head is elsewhere or not to be seen; everything would be
/// written down too near by as much. Something between the two hides it as well, and that is too near to be matched.
fn its_back_stands_still(a: &[f32], b: &[f32], horizon: f32, s: &Stood) -> bool {
    let to = s.focal / 2.0 / BEHIND[0];
    let (mut differs, mut n) = (0.0, 0.0f32);
    for y in (horizon as usize + 10..H.min(horizon as usize + 110)).step_by(3) {
        for x in (6..W - 6).step_by(3).filter(|x| !own(*x as f32, y as f32, horizon, s)) {
            (differs, n) = (differs + (a[y * W + x] - a[y * W + x - 3]).abs(), n + 1.0);
        }
    }
    let least = 0.4 * differs / n.max(1.0);
    if least < 0.08 {
        return true;
    }
    let (mut same, mut all) = (0, 0);
    for y in (horizon + 0.295 * to) as usize..((horizon + 0.443 * to) as usize).min(H) {
        for x in (W as f32 / 2.0 - 0.38 * to) as usize..(W as f32 / 2.0 - 0.21 * to) as usize {
            (same, all) = (same + usize::from((a[y * W + x] - b[y * W + x]).abs() < least), all + 1);
        }
    }
    same * 5 > all * 2
}

/// Two pictures taken the same way are of one place: whoever ran between them ran against something.
pub fn still_there(before: &GameFrame, after: &GameFrame, s: &Stood) -> bool {
    let is_one = |f: &GameFrame| (f.width, f.height) == (FRAME_W, FRAME_H);
    is_one(before) && is_one(after) && same_place(&half(after), &half(before), H as f32 / 2.0 + s.focal / 2.0 * s.pitch.tan(), s)
}

/// Hardly any point of the lower half of the picture has changed, for how much there is to be told apart in it at all: at dusk a step changes few levels
/// of grey, and before a bare wall none. There nothing can be said, and nothing is.
fn same_place(a: &[f32], b: &[f32], horizon: f32, s: &Stood) -> bool {
    let (mut sum, mut differs, mut n) = (0.0, 0.0, 0.0);
    for y in (horizon as usize + 10..H.min(horizon as usize + 110)).step_by(3) {
        for x in (6..W - 6).step_by(3).filter(|x| !own(*x as f32, y as f32, horizon, s)) {
            sum += (a[y * W + x] - b[y * W + x]).abs();
            differs += (a[y * W + x] - a[y * W + x - 3]).abs();
            n += 1.0;
        }
    }
    differs > 0.2 * n && sum < 0.55 * differs
}

/// The ground before the player as a gently bent sheet. It begins at its feet: that is known. Heights are said from the camera.
struct Ground {
    k: [f32; 6],
    /// What it lies higher or lower than that in squares of [`PATCH_M`].
    more: Vec<f32>,
    /// How deep under the camera the near ground would lie at the player's feet if it went on evenly, of how deep it does. Of a step that was cut short
    /// everything seems too far away by the same part, and the ground too deep.
    fits: f32,
    /// The same by [`how_deep`].
    deep: f32,
}

/// How deep the ground lies under the camera at the player's feet, of how deep it must, if nothing is taken for known: from several depths to begin with
/// the one that most points agree with. Of a step that was cut short by a half all the ground lies too far down to be taken for ground near the feet.
fn how_deep(points: &[([f32; 6], f32, f32)], feet: ([f32; 6], f32)) -> f32 {
    let near: Vec<_> = points.iter().filter(|p| p.2 < 15.0).collect();
    if near.len() < 80 {
        return 1.0;
    }
    let of = |k: &[f32; 6], b: &[f32; 6]| k.iter().zip(b).map(|(k, b)| k * b).sum::<f32>();
    let mut best: Option<(f32, f32)> = None;
    for begins in [1.0f32, 1.33, 1.7, 2.2, 3.0] {
        let first = feet.1 * begins;
        let mut k = [first, 0.0, 0.0, 0.0, 0.0, 0.0];
        for wide in [4.0f32, 2.5, 1.8, 1.3, 1.0, 1.0] {
            let (mut m, mut v) = ([[0.0f64; 6]; 6], [0.0f64; 6]);
            for (b, y, z) in &near {
                let off = (y - of(&k, b)) / ((0.1 + 0.02 * z) * wide);
                let w = if off > 0.0 { 1.0 / (1.0 + off * off).powi(2) } else { 1.0 / (1.0 + 0.25 * off * off) };
                for i in 0..6 {
                    v[i] += f64::from(w * b[i] * y);
                    (0..6).for_each(|j| m[i][j] += f64::from(w * b[i] * b[j]));
                }
            }
            v[0] += f64::from(first);
            for (i, hold) in [1.0, 2.0, 2.0, 30.0, 30.0, 30.0].into_iter().enumerate() {
                m[i][i] += hold;
            }
            k = solved(m, v);
        }
        let agree = near.iter().map(|(b, y, z)| { let off = (y - of(&k, b)) / (0.1 + 0.02 * z); f32::from(off.abs() < 1.0) - f32::from(off < -2.0) }).sum::<f32>();
        if best.is_none_or(|b| agree > b.0 * 1.03) {
            best = Some((agree, of(&k, &feet.0) / feet.1));
        }
    }
    best.map_or(1.0, |b| b.1)
}

fn bends(x: f32, z: f32) -> [f32; 6] {
    let (x, z) = (x / 10.0, z / 10.0);
    [1.0, x, z, x * x, x * z, z * z]
}

impl Ground {
    fn under(depth: &[f32], horizon: f32, s: &Stood) -> Ground {
        let f = s.focal / 2.0;
        let mut points: Vec<([f32; 6], f32, f32)> = Vec::new();
        for y in (((horizon - OVER as f32).max(0.0) as usize)..H - 2).step_by(3) {
            for x in (3..W - 3).step_by(5) {
                let z = depth[y * W + x];
                if z.is_finite() && z < 28.0 {
                    points.push((bends((x as f32 - W as f32 / 2.0) * z / f, z), -(y as f32 - horizon) * z / f, z));
                }
            }
        }
        let back = s.back();
        let feet = (bends(-back[1], back[0]), -s.camera_high());
        let mut g = Ground { k: [feet.1, 0.0, 0.0, 0.0, 0.0, 0.0], more: vec![0.0; PATCHES.0 * PATCHES.1], fits: 1.0, deep: 1.0 };
        for wide in [6.0f32, 4.0, 2.5, 1.8, 1.3, 1.0, 1.0] {
            let (mut m, mut v) = ([[0.0f64; 6]; 6], [0.0f64; 6]);
            let mut add = |b: &[f32; 6], y: f32, w: f32| {
                for i in 0..6 {
                    v[i] += f64::from(w * b[i] * y);
                    for j in 0..6 {
                        m[i][j] += f64::from(w * b[i] * b[j]);
                    }
                }
            };
            add(&feet.0, feet.1, 400.0);
            for (b, y, z) in &points {
                let off = (y - g.of(b)) / ((0.12 + 0.02 * z) * wide);
                // What rises from the ground is over it, and hardly anything is under it.
                let w = if off > 0.0 { 1.0 / (1.0 + off * off).powi(2) } else { 1.0 / (1.0 + 0.25 * off * off) };
                add(b, *y, w);
            }
            for (i, hold) in [(0, 0.01), (1, 2.0), (2, 2.0), (3, 12.0), (4, 12.0), (5, 12.0)] {
                m[i][i] += hold;
            }
            g.k = solved(m, v);
        }
        (g.fits, g.deep) = (g.without_the_feet(&points, feet), how_deep(&points, feet));
        g.bends_to(&points);
        g
    }

    fn without_the_feet(&self, points: &[([f32; 6], f32, f32)], feet: ([f32; 6], f32)) -> f32 {
        let near: Vec<_> = points.iter().filter(|(b, y, z)| *z < 15.0 && (y - self.of(b)).abs() < 0.5 + 0.03 * z).collect();
        if near.len() < 80 {
            return 1.0;
        }
        let (mut m, mut v) = ([[0.0f64; 6]; 6], [0.0f64; 6]);
        for (b, y, _) in near {
            for i in 0..3 {
                v[i] += f64::from(b[i] * y);
                (0..3).for_each(|j| m[i][j] += f64::from(b[i] * b[j]));
            }
        }
        (0..6).for_each(|i| m[i][i] += if i < 3 { 0.01 } else { 1.0 });
        let k = solved(m, v);
        k.iter().zip(&feet.0).map(|(k, b)| k * b).sum::<f32>() / feet.1
    }

    /// Square by square it is moved to where the lower points lie.
    fn bends_to(&mut self, points: &[([f32; 6], f32, f32)]) {
        let mut there: Vec<Vec<f32>> = vec![Vec::new(); PATCHES.0 * PATCHES.1];
        for (b, y, z) in points {
            let (i, j) = ((b[1] * 10.0 / PATCH_M + PATCHES.0 as f32 / 2.0).floor(), (z / PATCH_M).floor());
            let off = y - self.of(b);
            if i >= 0.0 && (i as usize) < PATCHES.0 && (j as usize) < PATCHES.1 && off.abs() < 2.5 {
                there[j as usize * PATCHES.0 + i as usize].push(off);
            }
        }
        let low: Vec<(f32, f32)> = there.into_iter().map(|mut v| {
            if v.len() < 6 {
                return (0.0, 0.0);
            }
            let k = v.len() * 3 / 10;
            (*v.select_nth_unstable_by(k, f32::total_cmp).1, (v.len() as f32).min(20.0))
        }).collect();
        for j in 0..PATCHES.1 as i32 {
            for i in 0..PATCHES.0 as i32 {
                let (mut sum, mut n) = (0.0, 6.0);
                for (a, b) in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (i + a, j + b))).filter(|(a, b)| (0..PATCHES.0 as i32).contains(a) && (0..PATCHES.1 as i32).contains(b)) {
                    let (off, w) = low[b as usize * PATCHES.0 + a as usize];
                    let w = w * if (a, b) == (i, j) { 2.0 } else { 1.0 };
                    (sum, n) = (sum + off * w, n + w);
                }
                self.more[j as usize * PATCHES.0 + i as usize] = sum / n;
            }
        }
    }

    fn of(&self, b: &[f32; 6]) -> f32 {
        self.k.iter().zip(b).map(|(k, b)| k * b).sum()
    }

    /// How far over the ground a place is that lies `y` over the camera.
    fn over(&self, x: f32, y: f32, z: f32) -> f32 {
        let (u, v) = ((x / PATCH_M + PATCHES.0 as f32 / 2.0 - 0.5).clamp(0.0, PATCHES.0 as f32 - 1.01), (z / PATCH_M - 0.5).clamp(0.0, PATCHES.1 as f32 - 1.01));
        let (i, j) = (u as usize, v as usize);
        let (a, b, k) = (u - i as f32, v - j as f32, j * PATCHES.0 + i);
        let more = (self.more[k] * (1.0 - a) + self.more[k + 1] * a) * (1.0 - b) + (self.more[k + PATCHES.0] * (1.0 - a) + self.more[k + PATCHES.0 + 1] * a) * b;
        y - self.of(&bends(x, z)) - more
    }
}

fn solved(mut m: [[f64; 6]; 6], mut v: [f64; 6]) -> [f32; 6] {
    for i in 0..6 {
        let p = (i..6).max_by(|a, b| m[*a][i].abs().total_cmp(&m[*b][i].abs())).expect("six rows");
        m.swap(i, p);
        v.swap(i, p);
        for j in i + 1..6 {
            let t = m[j][i] / m[i][i];
            for k in i..6 {
                m[j][k] -= t * m[i][k];
            }
            v[j] -= t * v[i];
        }
    }
    let mut out = [0.0; 6];
    for i in (0..6).rev() {
        out[i] = (v[i] - (i + 1..6).map(|k| m[i][k] * out[k]).sum::<f64>()) / m[i][i];
    }
    out.map(|v| v as f32)
}

/// What stands in one column of the picture.
#[derive(Clone, Copy, Debug)]
struct Column {
    /// Metres from the camera, straight ahead.
    z: f32,
    top: f32,
    foot: f32,
    rows: (usize, usize),
    filled: f32,
    rough: f32,
}

/// The nearest thing in a column that has the same distance over more than half a metre from below to above. The ground gets nearer with every row.
fn stands_in(depth: &[f32], x: usize, base: f32, horizon: f32, s: &Stood, land: &Ground) -> Option<Column> {
    let f = s.focal / 2.0;
    let aside = (x as f32 - W as f32 / 2.0) / f;
    let near = if s.third { 2.85 } else if s.chest { 1.1 } else { 0.9 };
    // Row, disparity, height over the feet.
    let mut points: Vec<(usize, f32, f32)> = Vec::with_capacity(ROWS);
    let mut asked = vec![false; H];
    // Behind its own back only what stands out over its head is seen.
    let most = if own(x as f32, horizon + 0.25 * f, horizon, s) { 3.4 } else { 2.4 };
    let top = (horizon - OVER as f32).max(2.0) as usize;
    for y in top..(top + ROWS).min(H - 2) {
        asked[y] = !own(x as f32, y as f32, horizon, s);
        let z = depth[y * W + x];
        if !z.is_finite() || !(near..FAR_M).contains(&z) {
            continue;
        }
        let over = land.over(aside * z, -(y as f32 - horizon) * z / f, z);
        if (0.15..most).contains(&over) {
            points.push((y, f * base / z, over));
        }
    }
    // A rock leans back: half a metre from its foot to its top is one thing still.
    let width = |d: f32| (0.06f32.max(0.45 * d / (f * base)) * d).max(0.6);
    let of = |d: f32| -> Option<(f32, Column)> {
        let z = f * base / d;
        let on: Vec<&(usize, f32, f32)> = points.iter().filter(|p| (p.1 - d).abs() <= width(d)).collect();
        if (on.len() as f32) * z / f < LEAST_M || on.len() < 6 {
            return None;
        }
        // The longest stretch without a hole of more than a third of a metre, apart from what its own back hides.
        let gap = ((0.35 * f / z) as usize).max(3);
        let (mut best, mut from) = ((0, 0), 0);
        for k in 1..=on.len() {
            let leaps = k == on.len() || (on[k - 1].0 + 1..on[k].0).filter(|y| asked[*y]).count() > gap;
            if leaps {
                if k - from > best.1 - best.0 {
                    best = (from, k);
                }
                from = k;
            }
        }
        let on = &on[best.0..best.1];
        let tall = on.len() as f32 * z / f;
        if tall < LEAST_M || on.len() < 6 {
            return None;
        }
        let rows = (on[0].0, on[on.len() - 1].0);
        let open = (rows.0..=rows.1).filter(|y| asked[*y]).count().max(1);
        let rough = on.windows(2).map(|p| (p[0].1 - p[1].1).abs()).sum::<f32>() / on.len() as f32 / d;
        let at = on.iter().map(|p| p.1).sum::<f32>() / on.len() as f32;
        let height = |y: usize| land.over(aside * z, -(y as f32 - horizon) * z / f, z);
        // It stands on the ground, or its foot is behind its own back or behind something nearer; and it hides a chest.
        let (top, foot) = (height(rows.0), height(rows.1));
        let hangs = foot > 0.75 && (rows.1 + 1..(rows.1 + 1 + (0.4 * f / z) as usize).min(H)).filter(|y| asked[*y]).count() * 2 > (0.4 * f / z) as usize;
        if top < 0.85 || hangs {
            return None;
        }
        Some((tall, Column { z: f * base / at, top, foot, rows, filled: on.len() as f32 / open as f32, rough }))
    };
    let mut tries: Vec<f32> = points.iter().step_by(2).map(|p| p.1).collect();
    tries.sort_by(|a, b| b.total_cmp(a));
    let first = tries.iter().position(|d| of(*d).is_some())?;
    let d = tries[first];
    tries[first..].iter().take_while(|t| **t > d - 1.5 * width(d)).filter_map(|t| of(*t)).max_by(|a, b| a.0.total_cmp(&b.0)).map(|b| b.1)
}

/// Columns that stand side by side at one distance are one thing.
fn uprights(after: &GameFrame, columns: &[Option<Column>], horizon: f32, s: &Stood) -> Vec<Upright> {
    let grass = green_of_the_ground(after, horizon, s);
    let f = s.focal / 2.0;
    let mut out = Vec::new();
    let mut taken = vec![false; W];
    // Where its own back stands nothing is known, and a thing may go on behind it.
    let behind_me: Vec<bool> = (0..W).map(|x| own(x as f32, (horizon + 0.25 * f).min(H as f32 - 1.0), horizon, s)).collect();
    for x in 0..W {
        let Some(first) = columns[x].filter(|_| !taken[x]) else { continue };
        let (mut all, mut last, mut gap) = (vec![(x, first)], first.z, 1);
        for (k, c) in columns.iter().enumerate().skip(x + 1) {
            if gap > 3 {
                break;
            }
            if let Some(c) = c.filter(|c| (c.z - last).abs() < (0.045 * last).max(0.3) * gap as f32) {
                all.push((k, c));
                (last, gap) = (last * 0.5 + c.z * 0.5, 1);
            } else if !behind_me[k] || last > 9.0 {
                gap += 1;
            }
        }
        all.iter().for_each(|c| taken[c.0] = true);
        if all.len() < 2 {
            continue;
        }
        // Something close by that ends where its back begins ends somewhere behind it: whoever wants to get past it had better take it for as wide as that.
        let (end, c) = all[all.len() - 1];
        if c.z < 6.0 && end + 1 < W && behind_me[end + 1] {
            let to = (end + 1..W).take_while(|k| behind_me[*k]).last().unwrap_or(end);
            all.push((to, c));
        }
        out.extend(upright(after, &all, f, horizon, s, grass));
    }
    joined(out)
}

/// A wall in one colour, or a pipe on it, leaves holes in the depth: what stands end to end close before it is one thing.
fn joined(all: Vec<Upright>) -> Vec<Upright> {
    let mut out: Vec<Upright> = Vec::with_capacity(all.len());
    for u in all {
        let to = out.iter_mut().find(|o| {
            let gap = (u.ends[0][0] - o.ends[1][0]).hypot(u.ends[0][1] - o.ends[1][1]);
            o.stops && u.stops && u.looks.shown[0] > o.looks.shown[2] && gap < 0.3 + 0.05 * o.way().1.min(u.way().1) && u.way().1.min(o.way().1) < 8.0 && (u.high - o.high).abs() < 0.8
        });
        match to {
            Some(o) => {
                o.ends[1] = u.ends[1];
                o.high = o.high.max(u.high);
                o.looks.shown[2] = u.looks.shown[2];
                o.looks.columns += u.looks.columns;
            }
            None => out.push(u),
        }
    }
    out
}

/// So far from the camera a wall is told from a row of other things.
const FLAT_M: f32 = 14.0;
/// Narrower than this it may be a trunk or a post: those are the same from all sides.
const LEAST_WALL_M: f32 = 0.8;
/// What is flat and lower is the face of a rock: those get narrower upwards and are the same from all sides too. Of 124 looks at walls the lowest was 2.32.
const WALL_HIGH_M: f32 = 2.2;
/// A door, a window, or plaster in one colour in which nothing can be matched: across so much it is one wall still.
const HOLE_M: f32 = 1.6;

/// The walls: seen from the front a plane that stands upright is a straight line in what it shifts from picture to picture, column by column. The line on
/// which the most of what stands about lies is one, then the next. `step`: to which side the camera went, 0 if up or down.
fn walls(after: &GameFrame, depth: &[f32], columns: &[Option<Column>], base: f32, step: i32, horizon: f32, s: &Stood) -> (Vec<Wall>, Vec<bool>) {
    let f = s.focal / 2.0;
    let shift: Vec<Option<f32>> = columns.iter().map(|c| c.filter(|c| c.z < FLAT_M && c.top > 1.5).map(|c| f * base / c.z)).collect();
    let (mut free, mut out): (Vec<bool>, Vec<Wall>) = (shift.iter().map(|d| d.is_some()).collect(), Vec::new());
    let grass = green_of_the_ground(after, horizon, s);
    let wide = |k: f32| 0.6 + 0.012 * k;
    // Where a line of shifts has a column: to the right of the camera and before it.
    let at = |l: (f32, f32), x: f32| { let z = f * base / (l.0 + l.1 * x).max(1.0); [(x - W as f32 / 2.0) * z / f, z] };
    let apart = |l: (f32, f32), a: usize, b: usize| { let (p, q) = (at(l, a as f32), at(l, b as f32)); (p[0] - q[0]).hypot(p[1] - q[1]) };
    // The columns on a line that hang together, from where it was drawn.
    let run = |l: (f32, f32), from: usize, free: &[bool]| -> Vec<usize> {
        let is_on = |x: usize| free[x] && shift[x].is_some_and(|d| (d - l.0 - l.1 * x as f32).abs() < wide(d));
        let mut all = vec![from];
        for right in [true, false] {
            let mut last = from;
            let mut x = from;
            loop {
                x = if right { x + 1 } else { x.wrapping_sub(1) };
                if x >= W || l.0 + l.1 * x as f32 <= f * base / (FLAT_M + 4.0) || apart(l, last, x) > HOLE_M {
                    break;
                }
                if is_on(x) {
                    last = x;
                    all.push(x);
                }
            }
        }
        all.sort_unstable();
        all
    };
    let covers = |l: (f32, f32), all: &[usize]| all.iter().map(|x| apart(l, *x, x + 1).min(0.2)).sum::<f32>();
    for _ in 0..6 {
        let tries: Vec<(usize, usize)> = (0..W).step_by(3).filter(|x| free[*x]).flat_map(|x| {
            let part = shift[x].unwrap_or(1.0) / base;
            [0.5f32, 0.9, 1.6].map(|m| x + (m * part) as usize)
                .into_iter().filter_map(|y| (y..(y + 4).min(W)).find(|y| free[*y])).filter(move |y| *y > x + 5).map(move |y| (x, y))
        }).collect();
        let best = tries.par_iter().map(|(x, y)| {
            let (a, b) = (shift[*x].unwrap_or(0.0), shift[*y].unwrap_or(0.0));
            let slope = (b - a) / (*y as f32 - *x as f32);
            let l = (a - slope * *x as f32, slope);
            (covers(l, &run(l, *x, &free)), *x, l)
        }).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let Some((much, from, mut l)) = best.filter(|b| b.0 > 0.6 * LEAST_WALL_M) else { break };
        let mut all = run(l, from, &free);
        for _ in 0..2 {
            // By all that lies on it, and what lies on that.
            let n = all.len() as f32;
            let of = |g: &dyn Fn(usize) -> f32| all.iter().map(|x| g(*x)).sum::<f32>() / n;
            let (mx, md) = (of(&|x| x as f32), of(&|x| shift[x].unwrap_or(0.0)));
            let (xx, xd) = (of(&|x| (x as f32 - mx).powi(2)), of(&|x| (x as f32 - mx) * (shift[x].unwrap_or(0.0) - md)));
            let slope = xd / xx.max(1e-3);
            l = (md - slope * mx, slope);
            let Some(near) = all.iter().copied().find(|x| shift[*x].is_some_and(|d| (d - l.0 - l.1 * *x as f32).abs() < wide(d))) else { break };
            all = run(l, near, &free);
        }
        // Whatever comes of it, it is not asked again.
        all.iter().for_each(|x| free[*x] = false);
        // A sliver at its end, past a hole, is mostly something else that happens to lie on the line.
        for right in [true, false] {
            while let Some(k) = (1..all.len()).map(|k| if right { all.len() - k } else { k }).find(|k| apart(l, all[*k - 1], all[*k]) > 0.3) {
                let end = if right { &all[k..] } else { &all[..k] };
                if covers(l, end) > 0.35 {
                    break;
                }
                if right { all.truncate(k) } else { all.drain(..k); }
            }
        }
        let (a, b) = (all[0], all[all.len() - 1]);
        if all.len() < 10 || much < 0.6 * LEAST_WALL_M || apart(l, a, b) < LEAST_WALL_M || covers(l, &all) < 0.35 * apart(l, a, b) {
            continue;
        }
        let its: Vec<(usize, Column)> = all.iter().filter_map(|x| columns[*x].map(|c| (*x, c))).collect();
        let Some(mut thing) = upright(after, &its, f, horizon, s, grass) else { continue };
        if thing.high < WALL_HIGH_M || all.len() * 2 < b + 1 - a {
            continue;
        }
        let back = s.back();
        thing.ends = [(a as f32), b as f32 + 1.0].map(|x| { let p = at(l, x); [p[0] + back[1], p[1] - back[0] * s.pitch.cos()] });
        let ends_are = [false, true].map(|right| end_of(depth, l, if right { b } else { a }, right, base, step, horizon, s));
        out.push(Wall { thing, ends_are });
    }
    let mut flat = vec![false; W];
    for w in &out {
        flat[w.thing.looks.shown[0]..=w.thing.looks.shown[2]].fill(true);
    }
    (out, flat)
}

/// What is known past the end of a wall in column `x`: how far one sees beside it, between the knees and the head.
fn end_of(depth: &[f32], l: (f32, f32), x: usize, right: bool, base: f32, step: i32, horizon: f32, s: &Stood) -> End {
    let f = s.focal / 2.0;
    let its = l.0 + l.1 * x as f32;
    // On the side to which the camera went nothing stands in both pictures, as far in as something so near is shifted.
    let rim = if step == if right { 1 } else { -1 } { its as usize + 4 } else { 7 };
    if if right { x + rim >= W } else { x < rim } {
        return End::Cut;
    }
    // On that side also, what it hid from the first place is not known, though the wall has ended.
    let hidden = if step == if right { 1 } else { -1 } { its } else { 0.0 };
    let z = f * base / its;
    let (metre, mut far, mut on, mut first) = (f / z, 0, 0, None);
    for k in 2..(hidden + metre * 0.9) as usize {
        let at = if right { x + k } else { match x.checked_sub(k) { Some(at) => at, None => break } };
        if at >= W {
            break;
        }
        let line = f * base / (l.0 + l.1 * at as f32).max(1.0);
        let (top, foot) = ((horizon + (s.camera_high() - 1.6) * f / z).max(2.0) as usize, ((horizon + (s.camera_high() - 0.6) * f / z) as usize).min(H - 3));
        let mut all: Vec<f32> = (top..foot).filter(|y| !own(at as f32, *y as f32, horizon, s)).map(|y| depth[y * W + at]).filter(|z| z.is_finite()).collect();
        if all.len() * 4 < foot.saturating_sub(top).max(8) {
            continue;
        }
        let k2 = all.len() / 2;
        let there = *all.select_nth_unstable_by(k2, f32::total_cmp).1;
        first.get_or_insert(k as f32 / metre);
        if there > line + 0.3 + 0.05 * z { far += 1 } else { on += 1 }
    }
    if far >= 4 && far > 2 * on && first.is_some_and(|m| m < 0.35 + hidden / metre) { End::Open } else { End::Unknown }
}

fn greenness(p: [f32; 3]) -> f32 {
    (p[1] - (p[0] + p[2]) / 2.0) / (p[0] + p[1] + p[2]).max(12.0)
}

fn green_of_the_ground(after: &GameFrame, horizon: f32, s: &Stood) -> f32 {
    let from = (horizon as usize + 40).min(H - 24);
    median((from..H - 8).step_by(6).flat_map(|y| (8..W - 8).step_by(12).map(move |x| (x, y))).filter(|(x, y)| !own(*x as f32, *y as f32, horizon, s)).map(|(x, y)| greenness(after.pixel(2 * x as u32, 2 * y as u32).map(f32::from))).chain([0.0]).collect())
}

fn median(mut v: Vec<f32>) -> f32 {
    let k = v.len() / 2;
    *v.select_nth_unstable_by(k, f32::total_cmp).1
}

fn upright(after: &GameFrame, all: &[(usize, Column)], f: f32, horizon: f32, s: &Stood, grass: f32) -> Option<Upright> {
    let of = |part: &[(usize, Column)]| median(part.iter().map(|c| c.1.z).collect());
    let some = (all.len() / 4).max(1);
    let (left, right) = (of(&all[..some]), of(&all[all.len() - some..]));
    let (a, b) = (all[0].0 as f32, all[all.len() - 1].0 as f32 + 1.0);
    // From the camera to the player's feet.
    let back = s.back();
    let at = |x: f32, z: f32| [(x - W as f32 / 2.0) * z / f + back[1], z - back[0] * s.pitch.cos()];
    let mean = |of: &dyn Fn(&Column) -> f32| all.iter().map(|c| of(&c.1)).sum::<f32>() / all.len() as f32;
    let tops: Vec<f32> = all.iter().map(|c| c.1.top).collect();
    let (high, foot) = (median(tops.clone()), median(all.iter().map(|c| c.1.foot).collect()));
    let ragged = tops.windows(2).map(|t| (t[0] - t[1]).abs()).sum::<f32>() / tops.len() as f32;
    let (mut light, mut green, mut grain, mut n) = (0.0, 0.0, 0.0, 0.0f32);
    for (x, c) in all.iter().step_by((all.len() / 24).max(1)) {
        let mut was: Option<f32> = None;
        for y in (c.rows.0..=c.rows.1).filter(|y| !own(*x as f32, *y as f32, horizon, s)) {
            let p = after.pixel(2 * *x as u32, 2 * y as u32).map(f32::from);
            let all = p[0] + p[1] + p[2];
            green += greenness(p);
            light += all / 765.0;
            grain += was.map_or(0.0, |w| (w - all / 765.0).abs());
            was = Some(all / 765.0);
            n += 1.0;
        }
    }
    let (n, by_rows) = (n.max(1.0), |of: &dyn Fn(&Column) -> usize| { let mut v: Vec<usize> = all.iter().map(|c| of(&c.1)).collect(); v.sort_unstable(); v[v.len() / 2] });
    let looks = Texture { filled: mean(&|c| c.filled), rough: mean(&|c| c.rough), ragged, green: green / n, light: light / n, grain: grain / n, greener: green / n - grass, columns: all.len(), shown: [all[0].0, by_rows(&|c| c.rows.0), all[all.len() - 1].0, by_rows(&|c| c.rows.1)] };
    let mut thing = Upright { ends: [at(a, left), at(b, right)], high, tall: high - foot, stops: false, looks };
    thing.stops = is_solid(&thing);
    (thing.way().1 > 0.15).then_some(thing)
}

/// What each look of a thing says for bark, stone and plaster and against leaves and grass: how wide it is (the logarithm), how much of it was seen, how
/// high it is, filled, rough, ragged, green, greener than the ground, how far (the logarithm); and what is said without any. First for what is lower than
/// [`LOW_M`], rocks and bushes, then for what is higher, trunks and walls. Fitted to 9,900 things of 800 looks on islands of their own, half of them in
/// light of other colours and half behind a stream (seeds 7000 to 7799; two thirds to fit, a third to see whether it holds). How bright it is said
/// something as well, but another light would change that, so it is not asked.
const SAYS: [[f32; 10]; 2] = [
    [-0.269, -0.852, 2.911, 1.776, -128.4, 2.814, -28.23, -53.56, -0.371, -4.039],
    [-0.566, 1.183, -0.005, -0.249, -131.9, -1.093, -20.04, -18.88, -0.155, 0.742],
];
const LOW_M: f32 = 1.7;

fn is_solid(u: &Upright) -> bool {
    let (l, metres, high) = (&u.looks, u.way().1.max(0.3), usize::from(u.high >= LOW_M));
    let of = [u.wide().max(0.1).ln(), u.tall, u.high, l.filled, l.rough, l.ragged, l.green, l.greener, metres.ln(), 1.0];
    SAYS[high].iter().zip(of).map(|(k, v)| k * v).sum::<f32>() > if high == 1 { 0.3 } else { 0.1 }
}

/// For the counts: whether the player's own back or a sign lies over this point of a picture of full size.
pub(super) fn hidden_by_own(x: f32, y: f32, s: &Stood) -> bool {
    own(x / 2.0, y / 2.0, H as f32 / 2.0 + s.focal / 2.0 * s.pitch.tan(), s)
}

#[cfg(test)]
mod tests {
    use super::super::cover_drills::{measure, stood, Pictures};
    use super::super::world::{Battle, Block, Solid};
    use super::super::{BattleConfig, StepInput};
    use super::*;

    fn plain(blocks: Vec<Block>) -> Battle {
        let mut b = Battle::new(5, BattleConfig { bots: 1, size_m: 300.0, like: false, ..BattleConfig::official_close() });
        b.sets_up(blocks);
        b.set_down(150.0, 150.0, 0.0);
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare) = (true, 30, 90);
        (b.fighters[1].x, b.fighters[1].z) = (20.0, 20.0);
        b.act_unseen(&[StepInput::wait(8)]).unwrap();
        b
    }

    fn pair(b: &mut Battle, key: &str, steps: u32) -> (GameFrame, GameFrame, f32) {
        let before = b.frame();
        b.act_unseen(&[StepInput::hold(&[key], steps)]).unwrap();
        (before, b.frame(), steps as f32 / 30.0 * super::super::real::SPEED[0])
    }

    #[test]
    fn a_post_is_found_where_it_stands_from_a_step_to_either_side() {
        for (key, side) in [("d", 1.0), ("a", -1.0)] {
            let mut b = plain(vec![Block { lo: [153.0, 160.0], hi: [153.6, 160.6], y: [-5.0, 9.0], solid: Solid::Trunk }]);
            let (before, after, metres) = pair(&mut b, key, 4);
            let seen = two_looks(&before, &after, Moved::Aside(side * metres), &stood(&b)).unwrap();
            let me = b.player();
            let (aside, ahead) = (153.3 - me.x, 160.0 - me.z);
            let found = seen.uprights.iter().find(|u| (u.middle()[0] - aside).abs() < 0.3 && (u.middle()[1] - ahead).abs() < 0.7);
            let u = found.unwrap_or_else(|| panic!("{key}: a post at {aside:.1}, {ahead:.1} and not {:?}", seen.uprights));
            assert!(u.stops && (u.wide() - 0.6).abs() < 0.35 && u.high > 1.8, "{u:?}");
            assert!(seen.leans.abs() < 0.03);
        }
    }

    #[test]
    fn a_part_of_a_wall_is_a_wall_and_its_end_is_known() {
        use super::super::cover_drills::{set_at_cover, Begins};
        // Three metres beside the corner of a house, where a duel begins: of the wall a metre or two is in the picture.
        let (mut asked, mut right, mut wrong) = (0, 0, 0);
        for seed in (4203..4260).step_by(5) {
            let Ok((mut b, cover)) = set_at_cover(seed, BattleConfig::official_close(), super::super::Level::High, Begins { beside: 3.0, told: false, after_s: 0.0 }) else { continue };
            b.fighters[1].armed = false;
            b.act_unseen(&[StepInput::wait(10)]).unwrap();
            let (before, after, metres) = pair(&mut b, "a", 4);
            let Ok(seen) = two_looks(&before, &after, Moved::Aside(-metres), &stood(&b)) else { continue };
            let me = b.player().clone();
            let ends = cover.place.wall.unwrap().map(|e| { let (dx, dz) = (e[0] - me.x, e[1] - me.z); [dx * me.yaw.cos() - dz * me.yaw.sin(), dx * me.yaw.sin() + dz * me.yaw.cos()] });
            let end = if ends[0][0] > ends[1][0] { ends[0] } else { ends[1] };
            asked += 1;
            // Whatever is said to end there ends there: that is what it leans out at.
            let near: Vec<_> = seen.walls.iter().filter(|w| w.thing.ends[1][0] < 0.0 && w.thing.way().1 < 6.0 && w.ends_are[1] == End::Open).collect();
            right += u32::from(near.iter().any(|w| (w.thing.ends[1][0] - end[0]).hypot(w.thing.ends[1][1] - end[1]) < 0.3));
            wrong += u32::from(near.iter().any(|w| w.thing.ends[1][0] < end[0] - 0.4 && (w.thing.ends[1][1] - end[1]).abs() < 0.5));
        }
        println!("{right} of {asked} right ends, {wrong} where it goes on");
        assert!(asked > 7 && right * 10 >= asked * 7 && wrong == 0, "{right} of {asked}, {wrong} wrong");
        // A trunk is none.
        let mut b = plain(vec![Block { lo: [147.0, 154.0], hi: [147.6, 154.6], y: [-5.0, 9.0], solid: Solid::Trunk }]);
        let (before, after, metres) = pair(&mut b, "a", 4);
        assert!(two_looks(&before, &after, Moved::Aside(-metres), &stood(&b)).unwrap().walls.is_empty());
    }

    #[test]
    fn a_hole_in_the_depth_is_not_the_end_of_a_wall() {
        let s = Stood { third: true, chest: false, stance: 0, pitch: 0.0, focal: 512.0 };
        let (horizon, base) = (H as f32 / 2.0, 0.627);
        // It stands five metres from the camera, a little aslant; in the middle nothing of it could be matched, a metre wide.
        let z = |x: usize| 1.0 / (0.2 + (x as f32 - 256.0) * 1.5e-4);
        for (hole, beyond, right) in [(320..370, Some(20.0f32), End::Open), (320..370, None, End::Unknown), (320..370, Some(4.0), End::Unknown)] {
            let (mut depth, mut columns) = (vec![f32::NAN; W * H], vec![None; W]);
            for x in 280..440usize {
                let there = if x < 410 { Some(z(x)).filter(|_| !hole.contains(&x)) } else { beyond };
                let Some(there) = there else { continue };
                (60..240).for_each(|y| depth[y * W + x] = there);
                if x < 410 {
                    columns[x] = Some(Column { z: there, top: 2.4, foot: 0.1, rows: (110, 230), filled: 0.9, rough: 0.003 });
                }
            }
            let grey = GameFrame { width: FRAME_W, height: FRAME_H, rgb: vec![120; (FRAME_W * FRAME_H * 3) as usize] };
            let (found, _) = walls(&grey, &depth, &columns, base, -1, horizon, &s);
            let [w] = &found[..] else { panic!("{found:?}") };
            assert_eq!((w.thing.looks.shown[0], w.thing.looks.shown[2], w.ends_are[1]), (280, 409, right), "{beyond:?}");
        }
    }

    #[test]
    fn its_own_back_and_bare_ground_are_no_cover() {
        for key in ["d", "a"] {
            let mut b = plain(Vec::new());
            let (before, after, metres) = pair(&mut b, key, 4);
            let seen = two_looks(&before, &after, Moved::Aside(if key == "d" { metres } else { -metres }), &stood(&b)).unwrap();
            assert!(seen.uprights.iter().all(|u| !u.stops), "{:?}", seen.uprights);
        }
    }

    #[test]
    fn a_step_that_did_not_go_as_it_was_meant_is_refused() {
        let mut b = plain(vec![Block { lo: [153.0, 160.0], hi: [153.6, 160.6], y: [-5.0, 9.0], solid: Solid::Trunk }]);
        let s = stood(&b);
        let here = b.frame();
        assert_eq!(two_looks(&here, &here, Moved::Aside(0.6), &s).unwrap_err(), Refused::Blocked);
        assert_eq!(two_looks(&here, &here, Moved::Aside(0.05), &s).unwrap_err(), Refused::NoStep);
        // It came a third as far as it believes: the ground would lie three times as deep as it is.
        let (before, after, metres) = pair(&mut b, "d", 2);
        assert!(matches!(two_looks(&before, &after, Moved::Aside(3.0 * metres), &s).unwrap_err(), Refused::Short(25..42)));
        // Something right beside it stops it after half of the way: it says about how far it came.
        let feet = b.player().y;
        for steps in [4, 5] {
            let mut b = plain(vec![Block { lo: [150.62, 149.6], hi: [151.0, 150.2], y: [-5.0, feet + 1.2], solid: Solid::Trunk }]);
            let from = b.player().x;
            let (before, after, metres) = pair(&mut b, "d", steps);
            let came = (b.player().x - from) / metres;
            let why = two_looks(&before, &after, Moved::Aside(metres), &s).map(|s| s.ground);
            assert!(came < 0.56 && matches!(why, Err(Refused::Short(part)) if (part as f32 / 100.0 - came).abs() < 0.15), "{came} of {steps} steps: {why:?}");
        }
    }

    #[test]
    fn a_camera_that_is_pushed_forward_is_noticed() {
        let post = Block { lo: [153.0, 160.0], hi: [153.6, 160.6], y: [-5.0, 9.0], solid: Solid::Trunk };
        // A wall right behind it, one a little farther, and the edge of one past which the camera leaps back.
        for (behind, from) in [(148.7, 140.0), (147.9, 140.0), (148.7, 150.2)] {
            let wall = Block { lo: [from, behind - 0.4], hi: [160.0, behind], y: [-5.0, 9.0], solid: Solid::Wall };
            let mut b = plain(vec![post, wall]);
            let far = |b: &Battle| b.player().z - b.camera()[2];
            let s = stood(&b);
            let (before, after, metres) = pair(&mut b, "a", 4);
            assert!(far(&b) < 2.0 || from > 150.0 && far(&b) > 2.6, "{}", far(&b));
            assert_eq!(two_looks(&before, &after, Moved::Aside(-metres), &s).err(), Some(Refused::Pushed), "a wall {behind} from {from}");
        }
    }

    #[test]
    fn on_a_slope_in_the_dark_the_camera_climbs_as_by_day() {
        let (mut asked, mut right) = (0, 0);
        for seed in 0..40 {
            let (m, Pictures { before, after, .. }, b) = measure(4100 + seed, BattleConfig::official_close(), false, 4);
            if m.refused.is_some() || m.leans.abs() < 0.12 {
                continue;
            }
            let dim = |f: &GameFrame| GameFrame { rgb: f.rgb.iter().map(|v| v / 5).collect(), ..f.clone() };
            let moved = Moved::Aside(if seed % 2 == 0 { m.meant } else { -m.meant });
            asked += 1;
            right += usize::from(two_looks(&dim(&before), &dim(&after), moved, &stood(&b)).is_ok_and(|s| (s.leans - m.leans).abs() < 0.06));
        }
        println!("{right} of {asked} slopes are the same in the dark");
        assert!(asked >= 4 && right * 4 >= asked * 3, "{right} of {asked}");
    }

    #[test]
    fn in_the_dark_a_step_is_still_a_step() {
        let mut b = plain(vec![Block { lo: [153.0, 160.0], hi: [153.6, 160.6], y: [-5.0, 9.0], solid: Solid::Trunk }]);
        let s = stood(&b);
        let (before, after, metres) = pair(&mut b, "d", 4);
        let dim = |f: &GameFrame| GameFrame { rgb: f.rgb.iter().map(|v| v / 8).collect(), ..f.clone() };
        assert_ne!(two_looks(&dim(&before), &dim(&after), Moved::Aside(metres), &s).err(), Some(Refused::Blocked));
        assert_eq!(two_looks(&dim(&after), &dim(&after), Moved::Aside(metres), &s).err(), Some(Refused::Blocked));
        let blank = GameFrame { rgb: vec![60; before.rgb.len()], ..before.clone() };
        assert_eq!(two_looks(&blank, &blank, Moved::Aside(metres), &s).err(), Some(Refused::Unlike));
    }

    #[test]
    fn most_of_what_stands_about_is_found_and_little_else() {
        for strange in [false, true] {
            let config = BattleConfig { strange, ..BattleConfig::official_close() };
            let (mut asked, mut found, mut said, mut wrong, mut refused, mut off) = (0, 0, 0, 0, 0, Vec::new());
            for seed in 0..24 {
                let (m, _, _) = measure(4000 + seed, config, false, 4);
                if m.refused.is_some() {
                    refused += 1;
                    continue;
                }
                asked += m.stands.len();
                found += m.stands.iter().filter(|s| s.found).count();
                for u in m.said.iter().filter(|u| u.thing.stops && u.metres < super::super::cover_drills::ASKED_M) {
                    said += 1;
                    wrong += u32::from(u.meets.is_none());
                    off.extend(u.meets.map(|t| (t - u.metres).abs()));
                }
            }
            off.sort_by(f32::total_cmp);
            println!("strange {strange}: {refused} refused, {found} of {asked} found, {wrong} of {said} stop nothing, off by {:.2} m", off[off.len() / 2]);
            assert!(refused < 5 && found * 100 > asked * 55 && wrong * 100 < said * 35 && off[off.len() / 2] < 0.6);
        }
    }
}
