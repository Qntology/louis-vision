//! The second look of the battle player. The quick eye sees the whole picture and has sixteen points for a place; of 602 bursts at nobody
//! all went to somebody it had invented, mostly the dark door of a house, and people who stood eight metres off were passed over. So it names a few
//! places of which it is not sure, and a small net looks at each of them again as a person would: at the place as it is, and at what is about it.

use anyhow::{Context, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::{Conv2d, Conv2dConfig, Linear, Module, VarBuilder};

use super::island_eyes::{PATCH, SKY_ROWS};
use crate::render::GameFrame;

const OWN: &[u8] = include_bytes!("../../assets/second_look.safetensors");
/// The places the quick eye names for it: as sure as this at least, and the surest of them.
pub const NAMES: f32 = -2.5;
pub const MOST: usize = 8;
/// Points on a side of what the net sees, of the place itself and of a stretch three times as wide.
const SIDE: usize = 64;
const WIDER: usize = 3;
/// Two answers so near to each other are one person.
const ONE: f32 = 27.0;
const HALVES: [bool; 7] = [true, true, false, true, false, true, false];

pub struct SecondLook {
    layers: Vec<Conv2d>,
    last: [Linear; 2],
    device: Device,
    /// Above the first somebody is there. The second: how much the certainty of the quick eye counts beside its own. Above the third somebody may be there.
    limit: [f32; 3],
}

impl SecondLook {
    pub fn own(device: &Device) -> Result<Self> {
        // Another one than its own, to set two beside each other before one goes into the program.
        match std::env::var_os("BATTLE_SECOND") {
            Some(file) => {
                eprintln!("[BATTLE SECOND] not its own: {}", file.to_string_lossy());
                Self::load(&std::fs::read(file)?, device)
            }
            None => Self::load(OWN, device),
        }
    }

    pub fn load(bytes: &[u8], device: &Device) -> Result<Self> {
        let raw = candle_core::safetensors::load_buffer(bytes, device)?;
        let limit = raw.get("limit").context("the second look has no limit")?.to_dtype(DType::F32)?.to_vec1::<f32>()?;
        let vb = VarBuilder::from_tensors(raw, DType::F32, device);
        let layer = |(i, halves): (usize, &bool)| -> Result<Conv2d> {
            let vb = vb.pp(format!("net.{i}"));
            let weight = vb.get_unchecked("weight")?;
            let wide = weight.dim(0)?;
            Ok(Conv2d::new(weight, Some(vb.get(wide, "bias")?), Conv2dConfig { stride: if *halves { 2 } else { 1 }, padding: 1, ..Default::default() }))
        };
        let linear = |name: &str| -> Result<Linear> { Ok(Linear::new(vb.pp(name).get_unchecked("weight")?, Some(vb.pp(name).get_unchecked("bias")?))) };
        Ok(SecondLook { layers: HALVES.iter().enumerate().map(layer).collect::<Result<_>>()?, last: [linear("a")?, linear("b")?], device: device.clone(), limit: [limit[0], limit[1], limit.get(2).copied().unwrap_or(limit[0])] })
    }

    /// `places`: points of the picture and how sure the quick eye was of each. Which of them show somebody, the surest first, and nobody twice; and
    /// whether that is sure.
    pub fn people(&self, frame: &GameFrame, places: &[((f32, f32), f32)]) -> Result<Vec<((f32, f32), bool)>> {
        let (at, first): (Vec<_>, Vec<_>) = places.iter().copied().unzip();
        let sure: Vec<f32> = self.sure(frame, &at)?.iter().zip(first).map(|(own, first)| own + self.limit[1] * first).collect();
        let mut by: Vec<usize> = (0..sure.len()).filter(|&i| sure[i] > self.limit[2].min(self.limit[0])).collect();
        by.sort_by(|a, b| sure[*b].total_cmp(&sure[*a]));
        let mut there: Vec<((f32, f32), bool)> = Vec::new();
        for i in by {
            let at = at[i];
            if there.iter().all(|(t, _)| (t.0 - at.0).hypot(t.1 - at.1) >= ONE) {
                there.push((at, sure[i] > self.limit[0]));
            }
        }
        Ok(there)
    }

    /// How sure it is that somebody is at each of the first [`MOST`] places.
    fn sure(&self, frame: &GameFrame, places: &[(f32, f32)]) -> Result<Vec<f32>> {
        let places = &places[..places.len().min(MOST)];
        if places.is_empty() {
            return Ok(Vec::new());
        }
        // Always as many: a graphics card makes ready anew for every other number.
        let mut all = vec![0f32; MOST * 6 * SIDE * SIDE];
        for (one, at) in all.chunks_exact_mut(6 * SIDE * SIDE).zip(places) {
            cut(frame, *at, one);
        }
        let mut h = Tensor::from_vec(all, (MOST, 6, SIDE, SIDE), &self.device)?;
        for (layer, halves) in self.layers.iter().zip(HALVES) {
            let next = layer.forward(&h)?.relu()?;
            h = if halves { next } else { (h + next)? };
        }
        let out = self.last[1].forward(&self.last[0].forward(&h.flatten_from(1)?)?.relu()?)?;
        let mut out = out.flatten_all()?.to_device(&Device::Cpu)?.to_vec1::<f32>()?;
        out.truncate(places.len());
        Ok(out)
    }
}

/// The place as it is and three times as wide, three colours each, from -1 to 1. Beyond the picture its edge goes on, and the sky's rows, which the
/// quick eye does not see, are beyond it.
fn cut(frame: &GameFrame, (x, y): (f32, f32), out: &mut [f32]) {
    let (wide, high, sky) = (frame.width as i32, frame.height as i32, (SKY_ROWS * PATCH) as i32);
    let (x, y) = (x.round() as i32, y.round() as i32);
    let point = |x: i32, y: i32| ((y.clamp(sky, high - 1) * wide + x.clamp(0, wide - 1)) * 3) as usize;
    let (near, far) = out.split_at_mut(3 * SIDE * SIDE);
    let (half, step) = (SIDE as i32 / 2, WIDER as i32);
    for row in 0..SIDE as i32 {
        for col in 0..SIDE as i32 {
            let to = (row as usize) * SIDE + col as usize;
            let from = point(x - half + col, y - half + row);
            let mut sum = [0u32; 3];
            for (dy, dx) in (0..step).flat_map(|a| (0..step).map(move |b| (a, b))) {
                let from = point(x + (col - half) * step + dx, y + (row - half) * step + dy);
                (0..3).for_each(|c| sum[c] += u32::from(frame.rgb[from + c]));
            }
            for c in 0..3 {
                near[c * SIDE * SIDE + to] = f32::from(frame.rgb[from + c]) / 127.5 - 1.0;
                far[c * SIDE * SIDE + to] = (sum[c] as f32 / (step * step) as f32).round() / 127.5 - 1.0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battleground::senses::people_shown;
    use crate::battleground::{Battle, BattleConfig, FRAME_H, FRAME_W};
    use sandbox_world::rng::Rng;

    /// What the net that was taught (tools/distill/second_look.py) says of three places in each of three made pictures. Written by its export.
    const TAUGHT: [[f32; 3]; 3] = [[-0.52143234, -1.8650204, -4.2764497], [0.99685127, -3.179918, -3.312298], [0.30238846, -3.7685556, -1.9166298]];

    #[test]
    fn it_says_what_the_net_said_that_was_taught() {
        let look = SecondLook::own(&Device::Cpu).unwrap();
        for (seed, taught) in TAUGHT.iter().enumerate() {
            let mut frame = GameFrame { width: FRAME_W, height: FRAME_H, rgb: vec![0; (FRAME_W * FRAME_H * 3) as usize] };
            for (i, v) in frame.rgb[SKY_ROWS * PATCH * FRAME_W as usize * 3..].iter_mut().enumerate() {
                let (x, y, c) = (i / 3 % FRAME_W as usize, i / 3 / FRAME_W as usize, i % 3);
                *v = ((x * (seed + 1) + y * 3 + c * 40) % 251) as u8;
            }
            // Places at the edge as well: the picture goes on there as it ends.
            let said = look.sure(&frame, &[(512.0, 300.0), (10.0, 140.0), (1015.0, 570.0)]).unwrap();
            for (a, b) in said.iter().zip(taught) {
                assert!((a - b).abs() < (b.abs() * 0.01).max(0.03), "{said:?} and not {taught:?}");
            }
        }
    }

    #[test]
    fn who_is_put_into_the_picture_is_there_and_then_everybody_is_where_he_was() {
        let mut shown = 0;
        for seed in 0..6 {
            let mut game = Battle::new(seed, BattleConfig { bots: 12, ..BattleConfig::official_close() });
            game.air = None;
            let (x, y, z) = (game.fighters[1].x, game.fighters[1].y, game.fighters[1].z);
            (game.fighters[0].x, game.fighters[0].y, game.fighters[0].z) = (x + 1.0, y, z);
            let were: Vec<_> = game.fighters.iter().map(|f| (f.x, f.z, f.stance)).collect();
            let before = game.crowd(4, &mut Rng::new(seed));
            shown += people_shown(&game).len();
            game.as_before(before);
            assert_eq!(were, game.fighters.iter().map(|f| (f.x, f.z, f.stance)).collect::<Vec<_>>());
        }
        assert!(shown > 8, "{shown} seen of 24");
    }
}
