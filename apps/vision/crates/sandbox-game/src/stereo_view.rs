//! Reading the first-person view with measured depth instead of assumed ground.
//!
//! [`crate::fps::read_view`] knows where a pixel lies only because it assumes flat ground
//! and 1 m blocks.  On hills that is wrong.  Here two pictures taken 40 cm apart go
//! through louis-vision's Census-SGBM (`lv_spatial::stereo::sgbm`); each pixel then has a
//! measured distance, lands in the column it belongs to, and the column is named by the
//! colours of its own pixels.

use std::collections::BTreeMap;

use anyhow::Result;
use lv_spatial::frame::Rgb;
use lv_spatial::stereo::{sgbm, SgbmCfg, StereoRig};

use crate::fps::{sky_gain, Pose, Seen, EARTH, EYE_M, FAR_M, FOCAL, GROUND, SHADE, SKY};
use crate::registry::BlockId;
use crate::render::{block_rgb, GameFrame, MOB_RGB};

/// Head movement between the two pictures.
pub const BASELINE_M: f32 = 0.4;

/// Average pictures taken from the same spot: the scene stays, the noise fades. Their
/// different light levels are evened out first.
pub fn steady(frames: &[GameFrame], pose: &Pose) -> GameFrame {
    let gains: Vec<[f64; 3]> = frames.iter().map(|f| sky_gain(f, pose).unwrap_or([1.0; 3])).collect();
    let mut out = frames[0].clone();
    for (i, v) in out.rgb.iter_mut().enumerate() {
        let c = i % 3;
        let sum: f64 = frames.iter().zip(&gains).map(|(f, g)| f.rgb[i] as f64 * gains[0][c] / g[c]).sum();
        *v = (sum / frames.len() as f64).round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// How sure [`read_stereo`] must be before it names a block.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoReader {
    pub min_pixels: u32,
    /// A block must fit this much better per pixel than plain ground (squared colour units).
    pub margin: f64,
    /// SGBM matching window.
    pub block: u32,
}

impl Default for StereoReader {
    fn default() -> Self {
        StereoReader { min_pixels: 25, margin: 400.0, block: 2 }
    }
}

/// What a column can be, with every shade its surfaces show.
fn looks() -> Vec<(Option<Seen>, Vec<[f64; 3]>)> {
    let shades = |rgb: [f64; 3]| SHADE.iter().map(|s| rgb.map(|v| v * *s as f64)).collect::<Vec<_>>();
    let mut ground = vec![GROUND.map(f64::from)];
    ground.extend(SHADE[1..].iter().map(|s| EARTH.map(|v| (v * s) as f64)));
    let mut out = vec![(None, ground)];
    for block in BlockId::ALL.into_iter().filter(|b| !matches!(b, BlockId::Grass | BlockId::Dirt)) {
        out.push((Some(Seen::Block(block)), shades(block_rgb(block).map(f64::from))));
    }
    out.push((Some(Seen::Mob), shades(MOB_RGB.map(f64::from))));
    out
}

#[derive(Default)]
struct Column {
    /// Clipped squared colour distance to every look, summed over the pixels.
    misfit: Vec<f64>,
    pixels: u32,
    /// Heights of the pixels above the player's feet.
    heights: Vec<f32>,
}

/// One column as read from a stereo view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StereoColumn {
    pub cell: (i32, i32),
    pub seen: Option<Seen>,
    /// Ground level of the column in blocks above (or below) the player's feet.
    pub level: i32,
}

/// Read the columns within `radius` from stereo pairs (left, right, pose of the left one).
pub fn read_stereo(pairs: &[(GameFrame, GameFrame, Pose)], radius: f32, how: StereoReader) -> Result<Vec<StereoColumn>> {
    const CLIP: f64 = 45.0 * 45.0;
    let looks = looks();
    let mut columns: BTreeMap<(i32, i32), Column> = BTreeMap::new();
    let rig = StereoRig { focal_px: FOCAL, baseline_m: BASELINE_M, subpixel_px: 0.25 };
    let cfg = SgbmCfg { min_depth_m: 0.6, max_depth_m: radius + 3.0, min_texture: 0.5, max_rel_sigma: 0.5, block: how.block, ..SgbmCfg::default() };
    let rgb = |f: &GameFrame| Rgb::new(f.width, f.height, f.rgb.clone());
    for (left, right, pose) in pairs {
        let Some(gain) = sky_gain(left, pose) else { continue };
        let depth = sgbm(&rgb(left), &rgb(right), &rig, &cfg, None)?.depth;
        let (sx, sy) = (left.width as f32 / depth.width as f32, left.height as f32 / depth.height as f32);
        for gy in 0..depth.height {
            for gx in 0..depth.width {
                let z = depth.at(gx, gy);
                if !z.is_finite() || z <= 0.0 {
                    continue;
                }
                let (px, py) = ((gx as f32 + 0.5) * sx, (gy as f32 + 0.5) * sy);
                let ray = pose.ray(px, py);
                let flat = ray[0].hypot(ray[2]);
                // A side face lies exactly on the border of its column: step just inside.
                let reach = z + 0.12 / flat.max(0.2);
                let (x, z_world) = (pose.x + ray[0] * reach, pose.z + ray[2] * reach);
                if (x - pose.x).hypot(z_world - pose.z) > radius + 0.7 {
                    continue;
                }
                let mut seen = [0.0f64; 3];
                let (x0, y0) = ((gx as f32 * sx) as u32, (gy as f32 * sy) as u32);
                let (nx, ny) = ((sx.round() as u32).max(1), (sy.round() as u32).max(1));
                for y in y0..(y0 + ny).min(left.height) {
                    for x in x0..(x0 + nx).min(left.width) {
                        let p = left.pixel(x, y);
                        (0..3).for_each(|c| seen[c] += p[c] as f64 / gain[c] / (nx * ny) as f64);
                    }
                }
                let fog = (z * (ray[0] * ray[0] + ray[1] * ray[1] + ray[2] * ray[2]).sqrt() / FAR_M).clamp(0.0, 1.0).powi(2) as f64;
                let column = columns.entry((x.floor() as i32, z_world.floor() as i32)).or_default();
                column.misfit.resize(looks.len(), 0.0);
                for (sum, (_, shades)) in column.misfit.iter_mut().zip(&looks) {
                    let error = |rgb: &[f64; 3]| (0..3).map(|c| (seen[c] - rgb[c] * (1.0 - fog) - SKY[c] as f64 * fog).powi(2)).sum::<f64>();
                    *sum += shades.iter().map(error).fold(CLIP, f64::min);
                }
                column.pixels += 1;
                column.heights.push(EYE_M + ray[1] * z);
            }
        }
    }
    Ok(columns
        .into_iter()
        .filter(|(_, c)| c.pixels >= how.min_pixels)
        .map(|(cell, mut c)| {
            let best = (0..looks.len()).min_by(|a, b| c.misfit[*a].total_cmp(&c.misfit[*b])).expect("looks");
            let sure = c.misfit[0] - c.misfit[best] >= how.margin * c.pixels as f64;
            let seen = looks[best].0.filter(|_| sure);
            // The highest pixels show the top; a cube stands one block above its ground.
            c.heights.sort_by(f32::total_cmp);
            let top = c.heights[(c.heights.len() * 9 / 10).min(c.heights.len() - 1)];
            let level = if seen.is_some() { top - 1.0 } else { top };
            StereoColumn { cell, seen, level: level.round() as i32 }
        })
        .collect())
}

/// Read columns whose ground level is already known from single pictures. Knowing the
/// level says where on the picture a block's top and front would be, and where the bare
/// ground would be; whichever looks right wins. Columns hidden from view are left out.
pub fn read_known(shots: &[(GameFrame, Pose)], levels: &[((i32, i32), i32)]) -> Vec<((i32, i32), Option<Seen>)> {
    let looks = looks();
    let gains: Vec<_> = shots.iter().map(|(f, p)| sky_gain(f, p)).collect();
    // Colour at a point `y` above the player's feet, with the fog in front of it.
    let sample = |x: f32, y: f32, z: f32| {
        shots.iter().zip(&gains).find_map(|((frame, pose), gain)| {
            let gain = (*gain)?;
            let (dx, dy, dz) = (x - pose.x, y - EYE_M, z - pose.z);
            let along = dx * pose.yaw.cos() + dz * pose.yaw.sin();
            let side = dz * pose.yaw.cos() - dx * pose.yaw.sin();
            let depth = along * pose.pitch.cos() + dy * pose.pitch.sin();
            if depth < 0.2 {
                return None;
            }
            let up = dy * pose.pitch.cos() - along * pose.pitch.sin();
            let (px, py) = (frame.width as f32 / 2.0 + side / depth * FOCAL, frame.height as f32 / 2.0 - up / depth * FOCAL);
            if px < 0.0 || py < 0.0 || px >= frame.width as f32 || py >= frame.height as f32 {
                return None;
            }
            let p = frame.pixel(px as u32, py as u32);
            let distance = (dx * dx + dy * dy + dz * dz).sqrt();
            Some(([0, 1, 2].map(|c| p[c] as f64 / gain[c]), (distance / FAR_M).clamp(0.0, 1.0).powi(2) as f64))
        })
    };
    let misfit = |points: &[([f64; 3], f64)], rgb: [f64; 3]| {
        let sum: f64 = points.iter().map(|(p, fog)| (0..3).map(|c| (p[c] - rgb[c] * (1.0 - fog) - SKY[c] as f64 * fog).powi(2)).sum::<f64>().min(3600.0)).sum();
        sum / points.len().max(1) as f64
    };
    let grid = [0.2f32, 0.4, 0.6, 0.8];
    let mut out = Vec::new();
    for &(cell, level) in levels {
        let (x, z, y) = (cell.0 as f32, cell.1 as f32, level as f32);
        let plane = |h: f32| grid.iter().flat_map(|a| grid.iter().map(move |b| (*a, *b))).filter_map(|(a, b)| sample(x + a, h, z + b)).collect::<Vec<_>>();
        let (top, floor) = (plane(y + 1.0), plane(y));
        if top.len() < 8 || floor.len() < 8 {
            continue;
        }
        let bare = misfit(&floor, GROUND.map(f64::from));
        let best = looks[1..].iter().map(|(seen, shades)| (misfit(&top, shades[0]), *seen)).min_by(|a, b| a.0.total_cmp(&b.0)).expect("looks");
        if best.0 < 500.0 && best.0 < bare {
            out.push((cell, best.1));
        } else if bare < 700.0 {
            out.push((cell, None));
        }
    }
    out
}

/// Find mobs, and the level they stand on, from single pictures. For every column and
/// level this asks: if a 1 m red cube stood here, would its place in the picture be red and
/// the space around it not? Size and position must both fit, so neither flat ground nor a
/// second picture is needed.
pub fn spot_mobs(shots: &[(GameFrame, Pose)], radius: f32) -> Vec<((i32, i32), i32)> {
    let mut found: Vec<(f32, (i32, i32), i32)> = Vec::new();
    for (frame, pose) in shots {
        let Some(gain) = sky_gain(frame, pose) else { continue };
        let (w, h) = (frame.width as i32, frame.height as i32);
        let red: Vec<bool> = (0..w * h)
            .map(|i| {
                let p = &frame.rgb[i as usize * 3..i as usize * 3 + 3];
                let c = [0, 1, 2].map(|c| p[c] as f64 / gain[c]);
                c[0] > 1.6 * c[1].max(c[2]) && c[0] > 60.0
            })
            .collect();
        if red.iter().filter(|r| **r).count() < 12 {
            continue;
        }
        // Is the picture red at a point (metres from the eye: ahead, right, up)?
        let (sp, cp) = pose.pitch.sin_cos();
        let look = |along: f32, side: f32, up: f32| -> Option<bool> {
            let depth = along * cp + up * sp;
            if depth < 0.15 {
                return None;
            }
            let px = (w as f32 / 2.0 + side / depth * FOCAL) as i32;
            let py = (h as f32 / 2.0 - (up * cp - along * sp) / depth * FOCAL) as i32;
            (px >= 0 && py >= 0 && px < w && py < h).then(|| red[(py * w + px) as usize])
        };
        let (sy, cy) = pose.yaw.sin_cos();
        let r = radius.ceil() as i32;
        let (cx, cz) = (pose.x.floor() as i32, pose.z.floor() as i32);
        for x in cx - r..=cx + r {
            for z in cz - r..=cz + r {
                let (dx, dz) = (x as f32 + 0.5 - pose.x, z as f32 + 0.5 - pose.z);
                let distance = dx.hypot(dz);
                if (x, z) == (cx, cz) || distance > radius || dx * cy + dz * sy < 0.3 {
                    continue;
                }
                let see = |wx: f32, wz: f32, y: f32| look(wx * cy + wz * sy, wz * cy - wx * sy, y - EYE_M);
                let (ux, uz) = (dx / distance, dz / distance);
                for level in -3..=3 {
                    let base = level as f32;
                    let share = |points: &[Option<bool>]| {
                        let seen: Vec<bool> = points.iter().filter_map(|p| *p).collect();
                        (seen.len(), seen.iter().filter(|r| **r).count() as f32 / seen.len().max(1) as f32)
                    };
                    let mut body = Vec::new();
                    for a in [-0.4f32, -0.2, 0.0, 0.2, 0.4] {
                        for y in [0.1f32, 0.35, 0.6, 0.9] {
                            // The two sides that face the camera.
                            body.push(see(dx - 0.5 * dx.signum(), dz + a, base + y));
                            body.push(see(dx + a, dz - 0.5 * dz.signum(), base + y));
                        }
                    }
                    if dx.abs() < 0.5 {
                        body.iter_mut().step_by(2).for_each(|p| *p = None);
                    }
                    if dz.abs() < 0.5 {
                        body.iter_mut().skip(1).step_by(2).for_each(|p| *p = None);
                    }
                    let mut around = Vec::new();
                    for a in [-0.3f32, 0.0, 0.3] {
                        around.push(see(dx - uz * a + ux * 0.5, dz + ux * a + uz * 0.5, base + 1.3));
                        around.push(see(dx - uz * a - ux * 1.0, dz + ux * a - uz * 1.0, base));
                        for side in [-0.95f32, 0.95] {
                            around.push(see(dx - uz * side, dz + ux * side, base + 0.5 + a));
                        }
                    }
                    let ((n, inside), (m, outside)) = (share(&body), share(&around));
                    if n >= 6 && m >= 4 && inside > 0.75 && inside - outside > 0.5 {
                        found.push((inside - outside, (x, z), level));
                    }
                }
            }
        }
    }
    // Best fits first; a mob explains the weaker fits right beside it.
    found.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut out: Vec<((i32, i32), i32)> = Vec::new();
    for (score, cell, level) in found {
        let beside = out.iter().any(|(o, _)| (o.0 - cell.0).abs() <= 1 && (o.1 - cell.1).abs() <= 1);
        if !out.iter().any(|(o, _)| *o == cell) && (!beside || score > 0.95) {
            out.push((cell, level));
        }
    }
    out
}
