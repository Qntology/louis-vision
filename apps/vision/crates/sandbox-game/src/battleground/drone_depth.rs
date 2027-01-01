//! How far off everything is that the camera of a drone sees, by the drone itself. Small drones carry two cameras side by side to hold their distance from
//! what is about them; ours has them too ([`TWINS_M`]), and both see one moment, so whoever walks is no nearer and no farther for it. For what is far off
//! that is too little: a shift of a quarter of a point is metres there. Then its own flight is the second camera: two pictures of the same way, taken some
//! metres apart sideways, whose places its own instruments know. In those whoever walked is wrong, and only what stands still counts.
//!
//! The pictures are those of from_air.rs, graded or through its tube, and they are matched as the player's own are (cover_sense.rs): SGBM at half size.
//! Nothing here knows the island. Where nothing could be matched there is no number, and that is said.
//!
//! Assumed: how far apart the two cameras are, that they are true to each other, and that the instruments of the drone know a move of some metres well.

use lv_spatial::frame::Rgb;
use lv_spatial::pyramid::PyramidCfg;
use lv_spatial::stereo::{sgbm, SgbmCfg, StereoRig};
use rayon::prelude::*;

use super::cover_sense::{between, half, DEPTH_H as H, DEPTH_W as W};
use super::from_air::{self, AirCam};
use super::night_sights::tube;
use super::world::Battle;
use crate::render::GameFrame;

/// So far apart are the two cameras of one drone, metres.
pub const TWINS_M: f32 = 0.28;
/// Two pictures of its flight are a pair if they were taken so far apart, if the way between goes across the look and not along it, and if both look nearly
/// the same way: what one sees the other has to see too.
const FLOWN_M: (f32, f32) = (0.8, 7.0);
const FORWARD: f32 = 0.45;
const SLANTS: f32 = 0.6;
const TURNED: f32 = 0.40;
/// What shifts by more points than this is not asked for. Of two places far apart the nearest thing in the picture, which is somewhat nearer than the ground
/// straight below, still has to be within that.
const MOST_PX: f32 = 120.0;
/// Farther than this nothing is asked for.
pub const ASKED_M: f32 = 90.0;
/// How well a shift is known, in points of the matched pictures, in the middle: as measured beside the truth from 8 to 40 m, by day, for both kinds of pair
/// (`battle_scout depth`, 2027-01-01). Nine of ten lie within three times that.
const SHIFT_PX: f32 = 0.09;

/// What a pair says: for every point of the first picture at half size how far before the camera it lies.
#[derive(Clone, Debug)]
pub struct Depth {
    pub cam: AirCam,
    /// Metres between the two places it was seen from.
    pub base: f32,
    /// Along the middle of the picture; not a number where nothing is known.
    pub ahead: Vec<f32>,
    /// It is from two moments: whoever moved between them is at a wrong place.
    pub flown: bool,
}

/// To the right in the picture, up in it and into it.
pub fn ways_of(cam: &AirCam) -> [[f32; 3]; 3] {
    let (s, c) = cam.yaw.sin_cos();
    let (st, ct) = cam.tilt.sin_cos();
    [[c, 0.0, -s], [-s * st, ct, -c * st], [s * ct, st, c * ct]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The camera and the other one on its right.
pub fn twins(cam: &AirCam) -> [AirCam; 2] {
    let right = ways_of(cam)[0];
    [*cam, AirCam { at: [0, 1, 2].map(|k| cam.at[k] + right[k] * TWINS_M), ..*cam }]
}

/// How far apart two pictures of one flight were taken, if they are a pair. `high`: metres over the ground.
pub fn flown(a: &AirCam, b: &AirCam, high: f32) -> Option<f32> {
    if (a.focal - b.focal).abs() > 0.5 || a.tube != b.tube {
        return None;
    }
    let ([right, up, ahead], other) = (ways_of(a), ways_of(b)[2]);
    let d = [0, 1, 2].map(|k| b.at[k] - a.at[k]);
    let base = dot(d, d).sqrt();
    let most = FLOWN_M.1.min(high * 0.7 * MOST_PX / (a.focal / 2.0));
    (base > FLOWN_M.0 && base < most && dot(ahead, d).abs() < FORWARD * base && dot(up, d).abs() < SLANTS * base && dot(right, d).abs() > 0.5 * base && dot(ahead, other) > TURNED.cos()).then_some(base)
}

/// What the two cameras of a drone say at one moment. `first`: the picture of the left one, if it is there already.
pub fn by_twins(game: &Battle, cam: &AirCam, first: Option<&GameFrame>) -> Option<Depth> {
    let [a, b] = twins(cam);
    let own;
    let one = match first { Some(f) => f, None => { own = from_air::picture(game, &a); &own } };
    matched(one, &from_air::picture(game, &b), &a, &b, false)
}

/// The same from two moments of its flight, said from where the first was taken.
pub fn by_flight(one: (&GameFrame, &AirCam), other: (&GameFrame, &AirCam), high: f32) -> Option<Depth> {
    flown(one.1, other.1, high)?;
    matched(one.0, other.0, one.1, other.1, true)
}

/// Both pictures are turned as if the cameras had stood beside each other and looked the same way, across the way between them; that needs no more than to
/// know how each stood. Then what one sees lies in the same row of the other.
pub fn matched(one: &GameFrame, other: &GameFrame, cam: &AirCam, second: &AirCam, flown: bool) -> Option<Depth> {
    let (ours, theirs) = (ways_of(cam), ways_of(second));
    let d = [0, 1, 2].map(|k| second.at[k] - cam.at[k]);
    let base = dot(d, d).sqrt();
    let x = d.map(|v| v / base);
    let look = [0, 1, 2].map(|k| ours[2][k] + theirs[2][k]);
    let along = dot(look, x);
    let z = [0, 1, 2].map(|k| look[k] - along * x[k]);
    let long = dot(z, z).sqrt();
    let z = z.map(|v| v / long);
    // Up, so that the three are a camera as the others are; where the second stands to the left both pictures come to lie on their heads, which is no matter.
    let y = [z[1] * x[2] - z[2] * x[1], z[2] * x[0] - z[0] * x[2], z[0] * x[1] - z[1] * x[0]];
    let (a, b) = rayon::join(|| half(one), || half(other));
    let (cx, cy) = (W as f32 / 2.0 - 0.5, H as f32 / 2.0 - 0.5);
    let f = cam.focal / 2.0;
    // Where a point of the turned picture lies in that of a camera.
    let place = |w: &[[f32; 3]; 3], i: f32, j: f32| {
        let (u, v) = ((i - cx) / f, (cy - j) / f);
        let d = [0, 1, 2].map(|k| z[k] + x[k] * u + y[k] * v);
        let deep = dot(d, w[2]).max(1e-3);
        (cx + dot(d, w[0]) / deep * f, cy - dot(d, w[1]) / deep * f)
    };
    let picture = |img: &[f32], w: &[[f32; 3]; 3], rows: std::ops::Range<usize>| {
        let mut data = vec![0u8; W * rows.len() * 3];
        data.par_chunks_mut(W * 3).zip(rows.clone().into_par_iter()).for_each(|(row, j)| {
            for i in 0..W {
                let (px, py) = place(w, i as f32, j as f32);
                // Beside the picture it is black on both, and black says nothing.
                let inside = px > -0.6 && py > -0.6 && px < W as f32 - 0.4 && py < H as f32 - 0.4;
                row[i * 3..i * 3 + 3].fill(if inside { between(img, px, py).clamp(0.0, 254.0) as u8 } else { 0 });
            }
        });
        Rgb::new(W as u32, rows.len() as u32, data)
    };
    let f = cam.focal / 2.0;
    // Nothing is as near as this to who flies over it; a pair that is far apart is not asked for what is near, or it would take for ever.
    let nearest = (f * base / MOST_PX).max(1.6);
    let cfg = SgbmCfg { min_depth_m: nearest, max_depth_m: ASKED_M, min_texture: 0.5, max_rel_sigma: 0.45, saturated: 255, paths: 4, speckle_size: 20, uniqueness: 0.05, ..SgbmCfg::default() };
    let rig = StereoRig { focal_px: f, baseline_m: base, subpixel_px: 0.25 };
    let part = |rows: std::ops::Range<usize>| -> Option<Vec<f32>> {
        let grid = PyramidCfg { l1_short: W.min(rows.len()) / 16, l1_budget: W / 16 * rows.len() / 16, ..PyramidCfg::default() };
        let (one, two) = rayon::join(|| picture(&a, &ours, rows.clone()), || picture(&b, &theirs, rows.clone()));
        sgbm(&one, &two, &rig, &cfg, Some(&grid)).ok().map(|out| out.depth).filter(|d| (d.width as usize, d.height as usize) == (W, rows.len())).map(|d| d.data)
    };
    const LAPS: usize = 16;
    let (upper, lower) = rayon::join(|| part(0..H / 2 + LAPS), || part(H / 2 - LAPS..H));
    let (mut found, lower) = (upper?, lower?);
    found.truncate(H / 2 * W);
    found.extend_from_slice(&lower[LAPS * W..]);
    // Where a tube is black at its rim nothing is to be seen.
    let rim = if cam.tube > 0 { 512.0 * from_air::half_of_a_tube(tube(cam.tube)) * 0.5 * 0.96 } else { f32::INFINITY };
    let mut ahead = vec![f32::NAN; W * H];
    ahead.par_chunks_mut(W).enumerate().for_each(|(j, row)| {
        for (i, v) in row.iter_mut().enumerate() {
            if (i as f32 - cx).hypot(j as f32 - cy) > rim {
                continue;
            }
            // The line of sight of this point, one metre along the middle of its picture, and where that lies in the turned one.
            let (u, w) = ((i as f32 - cx) / f, (cy - j as f32) / f);
            let d = [0, 1, 2].map(|k| ours[2][k] + ours[0][k] * u + ours[1][k] * w);
            let deep = dot(d, z);
            if deep < 0.2 {
                continue;
            }
            let (gx, gy) = ((cx + dot(d, x) / deep * f).round(), (cy - dot(d, y) / deep * f).round());
            if gx >= 0.0 && gy >= 0.0 && (gx as usize) < W && (gy as usize) < H {
                *v = found[gy as usize * W + gx as usize] / deep;
            }
        }
    });
    Some(Depth { cam: *cam, base, ahead, flown })
}

/// The truth with an error as large as was measured, in place of a match: for drills that are to go fast. `dice`: another number, other errors.
pub fn by_a_ruler(game: &Battle, cam: &AirCam, base: f32, dice: u64) -> Depth {
    let metres = from_air::metres_to_all(game, cam);
    let mut d = Depth { cam: *cam, base, ahead: vec![f32::NAN; W * H], flown: base > TWINS_M };
    let noise = |seed: u64, x: usize, y: usize| sandbox_world::rng::hash2(seed ^ dice, x as i32, y as i32) as u32 as f32 / u32::MAX as f32;
    for i in 0..W * H {
        let (x, y) = (i % W, i / W);
        let z = metres[i] * d.along(x as f32, y as f32);
        // Errors hang together over some points, as those of a match do, and some points are never found.
        let (near, one) = (noise(1, x / 6, y / 6) + noise(2, x / 6, y / 6) - 1.0, noise(3, x, y) + noise(4, x, y) - 1.0);
        if z.is_finite() && z < ASKED_M && noise(5, x / 3, y / 3) > 0.12 {
            d.ahead[i] = z + d.wrong_at(z) * (near * 3.2 + one * 1.8);
        }
    }
    d
}

impl Depth {
    /// By how many metres a place so far before the camera may be wrong, in the middle.
    pub fn wrong_at(&self, ahead: f32) -> f32 {
        ahead * ahead * SHIFT_PX / (self.cam.focal / 2.0 * self.base)
    }

    /// The way through a point of the half picture, one metre along the middle of it.
    pub fn way(&self, x: f32, y: f32) -> [f32; 3] {
        let [right, up, ahead] = ways_of(&self.cam);
        let f = self.cam.focal / 2.0;
        // The middle of a point at half size is the corner of four whole ones.
        let (a, b) = ((x + 0.5 - W as f32 / 2.0) / f, (H as f32 / 2.0 - y - 0.5) / f);
        [0, 1, 2].map(|k| ahead[k] + right[k] * a + up[k] * b)
    }

    /// How much of its own way a point lies along the middle of the picture.
    pub(super) fn along(&self, x: f32, y: f32) -> f32 {
        let w = self.way(x, y);
        1.0 / dot(w, w).sqrt()
    }

    /// Metres along the line of sight of a point.
    pub fn metres(&self, x: usize, y: usize) -> Option<f32> {
        Some(self.ahead[y * W + x]).filter(|z| z.is_finite()).map(|z| z / self.along(x as f32, y as f32))
    }

    /// Where what is seen in a point stands, in the same numbers in which the camera was said to stand.
    pub fn place(&self, x: usize, y: usize) -> Option<[f32; 3]> {
        let z = self.ahead[y * W + x];
        let w = self.way(x as f32, y as f32);
        z.is_finite().then(|| [0, 1, 2].map(|k| self.cam.at[k] + w[k] * z))
    }

    pub fn filled(&self) -> f32 {
        self.ahead.iter().filter(|z| z.is_finite()).count() as f32 / self.ahead.len() as f32
    }
}

/// How good a pair was beside the truth.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Erred {
    /// The middle and the ninth of ten of how far the depth is off, in hundredths of it, and the share of all points for which there is one.
    pub middle: f32,
    pub most: f32,
    pub filled: f32,
    /// The middle of the same in metres.
    pub metres: f32,
}

/// Beside how far everything truly is from the same place. What is the sky, or too far to be asked for, is left out.
pub fn errs(game: &Battle, d: &Depth) -> Erred {
    let truth = from_air::metres_to_all(game, &d.cam);
    let asked: Vec<usize> = (0..W * H).filter(|i| truth[*i].is_finite() && truth[*i] < ASKED_M).collect();
    let mut off: Vec<(f32, f32)> = asked.iter().filter_map(|i| d.metres(i % W, i / W).map(|m| ((m - truth[*i]).abs() / truth[*i] * 100.0, (m - truth[*i]).abs()))).collect();
    if off.is_empty() {
        return Erred::default();
    }
    let n = off.len();
    off.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (middle, most) = (off[n / 2].0, off[n * 9 / 10].0);
    off.sort_by(|a, b| a.1.total_cmp(&b.1));
    Erred { middle, most, filled: n as f32 / asked.len().max(1) as f32, metres: off[n / 2].1 }
}

#[cfg(test)]
mod tests {
    use super::super::BattleConfig;
    use super::*;

    fn over_a_village() -> (Battle, AirCam) {
        let mut g = Battle::new(981_101, BattleConfig { size_m: 800.0, bots: 3, like: false, ..BattleConfig::field() });
        g.config.like = true;
        let v = g.land.villages[0];
        let at = [v.x, g.land.surface(v.x, v.z) + 15.0, v.z];
        (g, AirCam { at, yaw: 0.0, tilt: -1.05, focal: 512.0, tube: 0 })
    }

    #[test]
    fn two_cameras_a_hand_apart_know_the_depth_to_some_hundredths_and_its_own_flight_knows_it_better() {
        let (g, cam) = over_a_village();
        let one = from_air::picture(&g, &cam);
        let twins = errs(&g, &by_twins(&g, &cam, Some(&one)).unwrap());
        let right = ways_of(&cam)[0];
        let other = AirCam { at: [0, 1, 2].map(|k| cam.at[k] + right[k] * 2.0), ..cam };
        let flight = errs(&g, &by_flight((&one, &cam), (&from_air::picture(&g, &other), &other), 15.0).unwrap());
        assert!(twins.middle < 5.0 && twins.filled > 0.7, "{twins:?}");
        assert!(flight.middle < 1.0 && flight.middle < twins.middle / 2.0 && flight.filled > 0.5, "{flight:?}");
    }

    #[test]
    fn a_pair_of_its_flight_may_lie_aslant_and_be_turned_a_little() {
        let (g, cam) = over_a_village();
        let [right, up, _] = ways_of(&cam);
        let other = AirCam { at: [0, 1, 2].map(|k| cam.at[k] - right[k] * 2.0 + up[k] * 0.8), yaw: cam.yaw + 0.05, tilt: cam.tilt + 0.03, ..cam };
        let d = by_flight((&from_air::picture(&g, &cam), &cam), (&from_air::picture(&g, &other), &other), 15.0).unwrap();
        let e = errs(&g, &d);
        assert!(e.middle < 1.5 && e.filled > 0.4, "{e:?}");
    }

    /// The drone swings after its point: turned by nearly as much as is allowed it is still the other half of a good pair, only less of it is in both.
    #[test]
    fn a_pair_turned_as_far_as_is_allowed_is_still_a_good_one() {
        let (g, cam) = over_a_village();
        let right = ways_of(&cam)[0];
        let other = AirCam { at: [0, 1, 2].map(|k| cam.at[k] + right[k] * 2.0), yaw: cam.yaw + 0.5, tilt: cam.tilt + 0.15, ..cam };
        let e = errs(&g, &by_flight((&from_air::picture(&g, &cam), &cam), (&from_air::picture(&g, &other), &other), 15.0).unwrap());
        assert!(e.middle < 1.5 && e.filled > 0.25, "{e:?}");
    }

    #[test]
    fn who_flies_straight_ahead_or_has_turned_away_has_no_pair() {
        let (_, cam) = over_a_village();
        let [right, _, ahead] = ways_of(&cam);
        let at = |way: [f32; 3], by: f32| AirCam { at: [0, 1, 2].map(|k| cam.at[k] + way[k] * by), ..cam };
        assert!(flown(&cam, &at(right, 2.0), 15.0).is_some());
        assert!(flown(&cam, &at(ahead, 2.0), 15.0).is_none());
        assert!(flown(&cam, &at(right, 0.3), 15.0).is_none() && flown(&cam, &at(right, 8.0), 40.0).is_none() && flown(&cam, &at(right, 6.0), 8.0).is_none());
        assert!(flown(&cam, &AirCam { yaw: cam.yaw + 1.1, ..at(right, 2.0) }, 15.0).is_none());
    }

    #[test]
    fn the_ruler_errs_as_the_matched_pictures_do() {
        let (g, cam) = over_a_village();
        let real = errs(&g, &by_twins(&g, &cam, None).unwrap());
        let ruler = errs(&g, &by_a_ruler(&g, &cam, TWINS_M, 3));
        assert!((0.5..2.0).contains(&(ruler.middle / real.middle)), "{ruler:?} beside {real:?}");
    }

    /// The twins see one moment: one who runs between two looks is no farther and no nearer for it.
    #[test]
    fn who_runs_spoils_a_pair_of_the_flight_and_not_the_twins() {
        let (mut g, _) = over_a_village();
        let (x, z) = (g.land.villages[0].x, g.land.villages[0].z);
        g.clear_field();
        g.blocks = Default::default();
        g.green = None;
        let y = g.land.height(x, z);
        g.stand(1, (x, z), 0);
        let cam = AirCam { at: [x, y + 12.0, z - 7.0], yaw: 0.0, tilt: -1.04, focal: 512.0, tube: 0 };
        let him = from_air::shown(&g, &cam).into_iter().find(|s| s.0 == 1).expect("he stands below");
        let off = |d: &Depth, g: &Battle| {
            let truth = from_air::metres_to_all(g, &d.cam);
            let (x, y) = (him.2 as usize / 2, him.3 as usize / 2);
            d.metres(x, y).map(|m| (m - truth[y * W + x]).abs())
        };
        let one = from_air::picture(&g, &cam);
        let twins = by_twins(&g, &cam, Some(&one)).unwrap();
        assert!(off(&twins, &g).is_some_and(|m| m < 2.5), "{:?}", off(&twins, &g));
        let other = AirCam { at: [cam.at[0] + 2.0, cam.at[1], cam.at[2]], ..cam };
        let still = g.clone();
        g.stand(1, (x + 1.5, z), 0);
        let flight = by_flight((&one, &cam), (&from_air::picture(&g, &other), &other), 12.0).unwrap();
        assert!(off(&flight, &still).is_none_or(|m| m > 1.5), "{:?}", off(&flight, &still));
    }
}
