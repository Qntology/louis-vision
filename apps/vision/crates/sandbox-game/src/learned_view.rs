//! Reading the first-person view with EmbeddingGemma 2.
//!
//! [`crate::fps::read_view`] and [`crate::stereo_view::read_stereo`] compare pixels with a
//! table of colours, so they fail when the colours change, and they need flat ground or a
//! second picture taken from one step aside. Here every picture goes through the vision
//! tower of EmbeddingGemma 2: one vector per patch that says what is there. (A dense patch
//! head distilled from TIPSv2, louis-vision `tools/distill`, can be put behind it; reading and
//! playing were no better with it.) A small network, taught on synthetic pictures, then looks along four upright lines through every column around the
//! player and names what stands on it and how high its ground is, from one picture.

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use anyhow::{bail, Context, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::VarBuilder;
use lv_core::gemma_vision::{preprocess_dense, resize_bicubic, RgbImage, VisionTower, PATCH_SIZE};
use premium_discount_distill::heads::candle_runtime::GemmaDensePatchHead;
use premium_discount_distill::heads::DensePatchHeadConfig;

use crate::fps::{Pose, Seen, EYE_M, FOCAL, HEIGHT, WIDTH};
use crate::registry::BlockId;
use crate::render::GameFrame;
use crate::stereo_view::StereoColumn;

/// Something that names the columns around the player from pictures taken in four directions
/// from one place.
pub trait LookReader {
    /// The columns it can make out, and how many tenths of a second pass before the answer
    /// is there, counted from the last picture.
    fn read(&mut self, shots: &[(GameFrame, Pose)]) -> (Vec<StereoColumn>, u64);
    /// Called once before the first look of all.
    fn warm_up(&mut self) {}
}

const LINES: usize = 4;
const HEIGHTS: usize = 15;
const POINTS: usize = LINES * HEIGHTS;
const MOB: usize = 15;
const RADIUS: f32 = 8.5;
/// Cosine of half the field of view: a picture says something about columns up to 50 degrees
/// off its middle.
const VIEW_COS: f32 = 0.642_787_6;

/// `y = x W^T + b` for many rows at once.
struct Layer {
    w: Tensor,
    b: Tensor,
    out: usize,
}

impl Layer {
    fn new(vb: &VarBuilder, name: &str, out: usize, inp: usize) -> Result<Self> {
        let vb = vb.pp(name);
        Ok(Layer { w: vb.get((out, inp), "weight")?.t()?.contiguous()?, b: vb.get(out, "bias")?, out })
    }

    fn forward(&self, x: Vec<f32>) -> Result<Vec<f32>> {
        let inp = self.w.dim(0)?;
        let rows = x.len() / inp;
        Ok(Tensor::from_vec(x, (rows, inp), &Device::Cpu)?.matmul(&self.w)?.broadcast_add(&self.b)?.flatten_all()?.to_vec1()?)
    }
}

fn gelu(v: &mut [f32]) {
    // Exact GELU through the error function (Abramowitz and Stegun 7.1.26, error < 1.5e-7).
    for x in v {
        let z = *x as f64 / std::f64::consts::SQRT_2;
        let t = 1.0 / (1.0 + 0.327_591_1 * z.abs());
        let tail = t * (0.254_829_592 + t * (-0.284_496_736 + t * (1.421_413_741 + t * (-1.453_152_027 + t * 1.061_405_429)))) * (-z * z).exp();
        let erf = if z >= 0.0 { 1.0 - tail } else { tail - 1.0 };
        *x = (*x as f64 * 0.5 * (1.0 + erf)) as f32;
    }
}

/// The small network on top of the patch vectors.
struct Columns {
    keep: usize,
    /// `(vector - mean) * scale`, folded into the first layer.
    down: Tensor,
    down_b: Tensor,
    net: [Layer; 2],
    /// 3x3 windows on the ground plan: compares neighbouring columns, so that one block is
    /// not claimed twice along the same line of sight.
    plan: Vec<Layer>,
    kind: Layer,
    level: Layer,
    seen: Layer,
}

/// Side of the ground plan around the player, in columns.
const PLAN: usize = 19;

/// One 3x3 window over the plan; `x` is `[PLAN * PLAN, inp]`, the weights `[out, inp * 9]`
/// (inputs first, then rows and columns, as PyTorch stores them). Columns outside are zero.
fn window(layer: &Layer, x: &[f32]) -> Result<Vec<f32>> {
    let inp = x.len() / (PLAN * PLAN);
    let mut around = vec![0.0f32; PLAN * PLAN * inp * 9];
    for (at, row) in around.chunks_exact_mut(inp * 9).enumerate() {
        for k in 0..9 {
            let (r, c) = ((at / PLAN + k / 3) as i32 - 1, (at % PLAN + k % 3) as i32 - 1);
            if r >= 0 && c >= 0 && r < PLAN as i32 && c < PLAN as i32 {
                let from = (r as usize * PLAN + c as usize) * inp;
                for (i, v) in x[from..from + inp].iter().enumerate() {
                    row[i * 9 + k] = *v;
                }
            }
        }
    }
    let mut y = layer.forward(around)?;
    gelu(&mut y);
    Ok(y)
}

/// EmbeddingGemma 2, a distilled patch head if there is one, and the column reader.
pub struct LearnedView {
    tower: VisionTower,
    /// `None`: the reader was trained on the tower's own patch vectors.
    head: Option<GemmaDensePatchHead>,
    columns: Columns,
    grid: (usize, usize),
    /// Patches that are looked at; empty for all of them.
    open: Vec<usize>,
    /// The reader was trained with every picture that shows a column (two of them near the
    /// diagonals) instead of the one that points at it best.
    both_views: bool,
    /// Added to the score of "nothing here": higher claims less.
    pub caution: f32,
    /// Wall-clock milliseconds the last picture took; how many there were and their sum.
    pub last_ms: f64,
    pub pictures: u64,
    pub total_ms: f64,
}

/// The column network that learned from our own simulator, on the raw patch vectors (benchmark ledger IL-026, IL-029).
const OWN_READER: &[u8] = include_bytes!("../assets/column_reader.safetensors");

impl LearnedView {
    /// The eyes that every program with this crate has: only the folder of `embeddinggemma-2` is needed.
    pub fn own(gemma: &Path, device: &Device) -> Result<Self> {
        Self::open(gemma, None, candle_core::safetensors::load_buffer(OWN_READER, &Device::Cpu)?, "the reader inside the program", device)
    }

    /// `gemma`: folder of `embeddinggemma-2`. `head`: the distilled `GemmaDensePatchHead`, if
    /// the reader was trained with one.
    /// `reader`: the column network, with its patch grid in `grid` and `open`.
    pub fn load(gemma: &Path, head: Option<&Path>, reader: &Path, device: &Device) -> Result<Self> {
        Self::open(gemma, head, candle_core::safetensors::load(reader, &Device::Cpu)?, &reader.display().to_string(), device)
    }

    fn open(gemma: &Path, head: Option<&Path>, raw: HashMap<String, Tensor>, name: &str, device: &Device) -> Result<Self> {
        let weights = gemma.join("model.safetensors");
        let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[&weights], DType::F32, device)? };
        let mut tower = VisionTower::load(&vb, device).with_context(|| format!("loading {}", weights.display()))?;
        let head = head.map(|h| GemmaDensePatchHead::from_safetensors(h, DensePatchHeadConfig::default(), device)).transpose()?;
        let shape = raw.get("grid").context("reader has no grid")?.to_dtype(DType::F32)?.to_vec1::<f32>()?;
        let open = match raw.get("open") {
            Some(t) => t.to_dtype(DType::F32)?.to_vec1::<f32>()?.iter().enumerate().filter(|(_, v)| **v > 0.5).map(|(i, _)| i).collect(),
            None => Vec::new(),
        };
        let (keep, wide, mid) = (raw["down.weight"].dim(0)?, raw["net.0.weight"].dim(0)?, raw["net.1.weight"].dim(0)?);
        let both_views = raw.contains_key("views");
        // The two kinds of patch vectors have the same size; mixing them up would only show as
        // wrong answers.
        if let Some(t) = raw.get("with_head") {
            let wanted = t.to_dtype(DType::F32)?.to_vec1::<f32>()?[0] > 0.5;
            if wanted != head.is_some() {
                bail!("{name} was trained {} the distilled head", if wanted { "with" } else { "without" });
            }
        }
        let layers = raw.get("layers").map(|t| t.to_dtype(DType::F32)?.to_vec1::<f32>()).transpose()?.map(|v| v[0] as usize);
        let vb = VarBuilder::from_tensors(raw, DType::F32, &Device::Cpu);
        let inputs = keep * POINTS + 5 + POINTS;
        let mut plan = Vec::new();
        for name in ["p1", "p2", "p3"] {
            if vb.contains_tensor(&format!("{name}.weight")) {
                let dims = vb.get_unchecked(&format!("{name}.weight"))?.dims().to_vec();
                plan.push(Layer::new(&vb, name, dims[0], dims[1])?);
            }
        }
        let extra = plan.last().map_or(0, |l: &Layer| l.out);
        let columns = Columns {
            keep,
            down: vb.get((keep, 768), "down.weight")?.t()?.contiguous()?,
            down_b: vb.get(keep, "down.bias")?,
            net: [Layer::new(&vb, "net.0", wide, inputs)?, Layer::new(&vb, "net.1", mid, wide)?],
            plan,
            kind: Layer::new(&vb, "kind", MOB + 1, mid + extra)?,
            level: Layer::new(&vb, "level", 7, mid + extra)?,
            seen: Layer::new(&vb, "seen", 1, mid + extra)?,
        };
        if let Some(layers) = layers {
            tower.keep_layers(layers)?;
        }
        let grid = (shape[0] as usize, shape[1] as usize);
        if grid.0 * grid.1 == 0 || open.iter().any(|c| *c >= grid.0 * grid.1) {
            bail!("reader grid {grid:?} does not fit its open patches");
        }
        Ok(LearnedView { tower, head, columns, grid, open, both_views, caution: 0.0, last_ms: 0.0, pictures: 0, total_ms: 0.0 })
    }

    /// Patch vectors of one picture, shortened for the column network: `[rows * cols, keep]`.
    fn patches(&self, frame: &GameFrame) -> Result<Vec<f32>> {
        let (rows, cols) = self.grid;
        let image = RgbImage::new(frame.width as usize, frame.height as usize, frame.rgb.clone())?;
        let prep = preprocess_dense(&resize_bicubic(&image, rows * PATCH_SIZE, cols * PATCH_SIZE), rows * cols)?;
        let vectors = match &self.head {
            Some(head) if self.open.is_empty() => head.forward_masked(&self.tower.forward_dense_tap(&prep, false, None)?.h_tap, self.grid, &[])?.patch_embeds,
            Some(head) => {
                let mut dense = self.tower.encode_dense_grid_sparse(&self.tower.forward_dense_sparse(&prep, &self.open, None)?, head)?;
                std::mem::take(&mut dense.patch_embeds)
            }
            None => {
                let tap = if self.open.is_empty() { self.tower.forward_dense_tap(&prep, false, None)?.h_tap } else { self.tower.forward_dense_sparse(&prep, &self.open, None)?.h_tap };
                let mut v = tap.to_device(&Device::Cpu)?.flatten_all()?.to_vec1::<f32>()?;
                // Unit length, like the head's answers.
                for patch in v.chunks_exact_mut(768) {
                    let n = patch.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
                    patch.iter_mut().for_each(|x| *x /= n);
                }
                v
            }
        };
        let n = vectors.len() / 768;
        let short = Tensor::from_vec(vectors, (n, 768), &Device::Cpu)?.matmul(&self.columns.down)?.broadcast_add(&self.columns.down_b)?.flatten_all()?.to_vec1::<f32>()?;
        if self.open.is_empty() {
            return Ok(short);
        }
        let keep = self.columns.keep;
        let mut full = vec![0.0f32; rows * cols * keep];
        for (row, cell) in short.chunks_exact(keep).zip(&self.open) {
            full[cell * keep..(cell + 1) * keep].copy_from_slice(row);
        }
        Ok(full)
    }

    /// What this picture says about every column in reach that it shows: the place on the
    /// ground plan and the column's vector.
    fn column_vectors(&self, patches: &[f32], pose: &Pose, index: usize, places: &mut Vec<usize>, vectors: &mut Vec<f32>) -> Result<()> {
        let (rows, cols) = self.grid;
        let keep = self.columns.keep;
        let own = (pose.x.floor() as i32, pose.z.floor() as i32);
        let (sp, cp) = pose.pitch.sin_cos();
        let quarter = std::f32::consts::FRAC_PI_2;
        let width = keep * POINTS + 5 + POINTS;
        let mut all: Vec<f32> = Vec::new();
        for at in 0..PLAN * PLAN {
            let (dx, dz) = ((at % PLAN) as i32 - 9, (at / PLAN) as i32 - 9);
            let (wx, wz) = ((own.0 + dx) as f32 + 0.5 - pose.x, (own.1 + dz) as f32 + 0.5 - pose.z);
            let distance = wx.hypot(wz);
            let along = wx * pose.yaw.cos() + wz * pose.yaw.sin();
            let shown = if self.both_views { along >= distance * VIEW_COS } else { ((wz.atan2(wx) / quarter).round() as i32).rem_euclid(4) as usize == index };
            if (dx, dz) == (0, 0) || distance > RADIUS || !shown {
                continue;
            }
            let side = wz * pose.yaw.cos() - wx * pose.yaw.sin();
            let (ux, us) = (along / distance.max(0.3), side / distance.max(0.3));
            let lines = [(along - 0.55 * ux, side - 0.55 * us), (along + 0.42 * us, side - 0.42 * ux), (along - 0.42 * us, side + 0.42 * ux), (along + 0.5 * ux, side + 0.5 * us)];
            places.push(at);
            all.resize(all.len() + width, 0.0);
            let start = all.len() - width;
            let x = &mut all[start..];
            for (l, (a, s)) in lines.iter().enumerate() {
                for h in 0..HEIGHTS {
                    let up = -3.0 + 0.5 * h as f32 - EYE_M;
                    let depth = a * cp + up * sp;
                    if depth <= 0.15 {
                        continue;
                    }
                    let px = 0.5 + s / depth * FOCAL / WIDTH as f32;
                    let py = 0.5 - (up * cp - a * sp) / depth * FOCAL / HEIGHT as f32;
                    let point = l * HEIGHTS + h;
                    if px > 0.0 && px < 1.0 && py > 0.0 && py < 1.0 {
                        x[keep * POINTS + 5 + point] = 1.0;
                    }
                    // Blend the four patches around the point; outside the picture is zero.
                    let (gx, gy) = (px * cols as f32 - 0.5, py * rows as f32 - 0.5);
                    let (x0, y0) = (gx.floor(), gy.floor());
                    for (cx, cy, w) in [(x0, y0, (x0 + 1.0 - gx) * (y0 + 1.0 - gy)), (x0 + 1.0, y0, (gx - x0) * (y0 + 1.0 - gy)), (x0, y0 + 1.0, (x0 + 1.0 - gx) * (gy - y0)), (x0 + 1.0, y0 + 1.0, (gx - x0) * (gy - y0))] {
                        if cx >= 0.0 && cy >= 0.0 && cx < cols as f32 && cy < rows as f32 {
                            let from = (cy as usize * cols + cx as usize) * keep;
                            for k in 0..keep {
                                x[point * keep + k] += w * patches[from + k];
                            }
                        }
                    }
                }
            }
            x[keep * POINTS..keep * POINTS + 5].copy_from_slice(&[distance / 8.0, us, along / 8.0, side / 8.0, 1.0 / distance.max(0.5)]);
        }
        if !all.is_empty() {
            for layer in &self.columns.net {
                all = layer.forward(all)?;
                gelu(&mut all);
            }
            vectors.extend(all);
        }
        Ok(())
    }

    /// Name the columns: compare neighbours on the ground plan, then answer.
    fn answers(&self, places: &[usize], vectors: &[f32], own: (i32, i32)) -> Result<Vec<StereoColumn>> {
        if places.is_empty() {
            return Ok(Vec::new());
        }
        let mid = vectors.len() / places.len();
        // Two views of one column are averaged.
        let mut views = vec![0.0f32; PLAN * PLAN];
        let mut sums = vec![0.0f32; PLAN * PLAN * mid];
        for (at, v) in places.iter().zip(vectors.chunks_exact(mid)) {
            views[*at] += 1.0;
            sums[at * mid..(at + 1) * mid].iter_mut().zip(v).for_each(|(a, b)| *a += b);
        }
        let places: Vec<usize> = (0..PLAN * PLAN).filter(|at| views[*at] > 0.0).collect();
        let vectors: Vec<f32> = places.iter().flat_map(|at| sums[at * mid..(at + 1) * mid].iter().map(|v| v / views[*at]).collect::<Vec<_>>()).collect();
        let mut beside: Vec<f32> = Vec::new();
        if let Some(first) = self.columns.plan.first() {
            let mut plan = vec![0.0f32; PLAN * PLAN * (mid + 1)];
            for (at, v) in places.iter().zip(vectors.chunks_exact(mid)) {
                plan[at * (mid + 1)..at * (mid + 1) + mid].copy_from_slice(v);
                plan[at * (mid + 1) + mid] = if self.both_views { views[*at] / 2.0 } else { 1.0 }; // looked at
            }
            beside = window(first, &plan)?;
            for layer in &self.columns.plan[1..] {
                let more = window(layer, &beside)?;
                beside.iter_mut().zip(more).for_each(|(a, b)| *a += b);
            }
        }
        let extra = self.columns.plan.last().map_or(0, |l| l.out);
        let x: Vec<f32> = places.iter().zip(vectors.chunks_exact(mid)).flat_map(|(at, v)| v.iter().chain(&beside[at * extra..(at + 1) * extra]).copied()).collect();
        let (seen, level, mut kind) = (self.columns.seen.forward(x.clone())?, self.columns.level.forward(x.clone())?, self.columns.kind.forward(x)?);
        let best = |v: &[f32]| (0..v.len()).max_by(|a, b| v[*a].total_cmp(&v[*b])).expect("not empty");
        let mut out = Vec::new();
        for (i, at) in places.iter().enumerate() {
            if seen[i] <= 0.0 {
                continue; // hidden: neither empty nor taken
            }
            let kind = &mut kind[i * (MOB + 1)..(i + 1) * (MOB + 1)];
            kind[0] += self.caution;
            let seen = match best(kind) {
                0 => None,
                MOB => Some(Seen::Mob),
                b => Some(Seen::Block(BlockId::ALL[b - 1])),
            };
            let cell = (own.0 + (at % PLAN) as i32 - 9, own.1 + (at / PLAN) as i32 - 9);
            out.push(StereoColumn { cell, seen, level: best(&level[i * 7..(i + 1) * 7]) as i32 - 3 });
        }
        Ok(out)
    }

    /// The first pictures take seconds, because the device puts its programs together then. One look at nothing takes that time,
    /// so that it is not charged to the first game as thinking.
    pub fn warm_up(&mut self) -> Result<()> {
        let shots: Vec<_> = (0..4)
            .map(|i| (GameFrame { width: 320, height: 240, rgb: vec![128; 320 * 240 * 3] }, Pose { x: 0.5, z: 0.5, yaw: i as f32 * std::f32::consts::FRAC_PI_2, pitch: -0.45 }))
            .collect();
        self.columns(&shots)?;
        (self.last_ms, self.pictures, self.total_ms) = (0.0, 0, 0.0);
        Ok(())
    }

    /// Read pictures taken from one column: a whole look, or some of its directions. The
    /// reader learned from pictures along the axes (yaw 0, 90, 180, 270 degrees) with the
    /// pitch the agent uses.
    pub fn columns(&mut self, shots: &[(GameFrame, Pose)]) -> Result<Vec<StereoColumn>> {
        let (mut places, mut vectors) = (Vec::new(), Vec::new());
        for (frame, pose) in shots {
            let start = Instant::now();
            let patches = self.patches(frame)?;
            let index = ((pose.yaw / std::f32::consts::FRAC_PI_2).round() as i32).rem_euclid(4) as usize;
            self.column_vectors(&patches, pose, index, &mut places, &mut vectors)?;
            self.last_ms = start.elapsed().as_secs_f64() * 1000.0;
            self.pictures += 1;
            self.total_ms += self.last_ms;
        }
        let start = Instant::now();
        let own = shots.first().map_or((0, 0), |(_, p)| (p.x.floor() as i32, p.z.floor() as i32));
        let out = self.answers(&places, &vectors, own)?;
        let more = start.elapsed().as_secs_f64() * 1000.0;
        self.last_ms += more;
        self.total_ms += more;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_is_a_plain_convolution_with_zero_borders() {
        // Two inputs, three outputs, numbers that differ everywhere.
        let (inp, out) = (2usize, 3usize);
        let w: Vec<f32> = (0..out * inp * 9).map(|i| ((i * 37 % 23) as f32 - 11.0) / 40.0).collect();
        let b = vec![0.1f32, -0.2, 0.3];
        let layer = Layer {
            w: Tensor::from_vec(w.clone(), (out, inp * 9), &Device::Cpu).unwrap().t().unwrap().contiguous().unwrap(),
            b: Tensor::from_vec(b.clone(), out, &Device::Cpu).unwrap(),
            out,
        };
        let x: Vec<f32> = (0..PLAN * PLAN * inp).map(|i| ((i * 31 % 17) as f32 - 8.0) / 9.0).collect();
        let y = window(&layer, &x).unwrap();
        for (row, col) in [(0usize, 0usize), (0, 9), (7, 11), (18, 18)] {
            for o in 0..out {
                let mut sum = b[o];
                for i in 0..inp {
                    for k in 0..9 {
                        let (r, c) = (row as i32 + k / 3 - 1, col as i32 + k % 3 - 1);
                        if (0..PLAN as i32).contains(&r) && (0..PLAN as i32).contains(&c) {
                            sum += w[(o * inp + i) * 9 + k as usize] * x[(r as usize * PLAN + c as usize) * inp + i];
                        }
                    }
                }
                let mut want = [sum];
                gelu(&mut want);
                assert!((y[(row * PLAN + col) * out + o] - want[0]).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn the_reader_inside_the_program_is_the_one_that_was_judged() {
        let raw = candle_core::safetensors::load_buffer(OWN_READER, &Device::Cpu).unwrap();
        let numbers = |name: &str| raw[name].to_dtype(DType::F32).unwrap().to_vec1::<f32>().unwrap();
        assert_eq!((numbers("grid"), numbers("layers"), raw["down.weight"].dims()), (vec![30.0, 40.0], vec![8.0], &[32, 768][..]));
        assert_eq!(numbers("open").iter().filter(|open| **open > 0.5).count(), 522);
        assert!(raw.get("with_head").is_none_or(|_| numbers("with_head")[0] < 0.5), "it reads the raw patch vectors");
        use sha2::Digest;
        assert_eq!(format!("{:x}", sha2::Sha256::digest(OWN_READER)), "c86a92d433ebc1cb3dd5c8050c50b797e5cbee954f51e65472f6c12fd296ab4f");
    }

    #[test]
    fn gelu_matches_known_values() {
        let mut v = [-3.0f32, -1.0, 0.0, 0.5, 2.0];
        gelu(&mut v);
        for (a, b) in v.iter().zip([-0.004_049_69, -0.158_655_25, 0.0, 0.345_731_23, 1.954_499_7]) {
            assert!((a - b).abs() < 1e-5, "{a} {b}");
        }
    }
}
