//! The quick eye of the battle player: a small net that looks at the picture itself, taught on looks as they come in matches of
//! our own island. It answers what the reader over EmbeddingGemma 2 answers ([`super::island_eyes`]): on which patches people and
//! things are, and how far each way is open.

use anyhow::{Context, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::{Conv2d, Conv2dConfig, Linear, Module, VarBuilder};

use super::island_eyes::{Said, COLS, PATCH, ROWS, SKY_ROWS};
use super::senses::{Drawn, WAYS, WAY_M};
use crate::render::GameFrame;

const OWN: &[u8] = include_bytes!("../../assets/island_eye.safetensors");
/// Taught on what `close` draws, as wide as the official screen shows it.
const CLOSER: &[u8] = include_bytes!("../../assets/closer_eye.safetensors");
/// Taught on what `close` and `graded` draw together: by day, at dusk, at night, and through dark glasses and sights for the night.
const GRADED: &[u8] = include_bytes!("../../assets/graded_eye.safetensors");

/// Which layers halve the picture. The others add to what comes in.
const HALVES: [bool; 8] = [true, true, false, true, false, true, false, false];

pub struct QuickEye {
    layers: Vec<Conv2d>,
    out: Conv2d,
    /// Every step of these sees twice as much; they answer for the ways, which need the whole wall and not a patch of it.
    wide: [Conv2d; 2],
    column: Conv2d,
    way: [Linear; 2],
    device: Device,
    /// Above these a patch counts, for people and for things.
    pub limits: [f32; 2],
}

impl QuickEye {
    pub fn own(device: &Device, drawn: Drawn) -> Result<Self> {
        // Another eye than its own, to set two beside each other before one goes into the program.
        match std::env::var_os("BATTLE_EYE") {
            Some(file) => {
                eprintln!("[BATTLE EYE] not its own: {}", file.to_string_lossy());
                Self::load(&std::fs::read(file)?, device)
            }
            None => Self::load(match drawn { Drawn::Flat => OWN, Drawn::Close => CLOSER, Drawn::Graded => GRADED }, device),
        }
    }

    pub fn load(bytes: &[u8], device: &Device) -> Result<Self> {
        let raw = candle_core::safetensors::load_buffer(bytes, device)?;
        let limits = raw.get("limits").context("the eye has no limits")?.to_dtype(DType::F32)?.to_vec1::<f32>()?;
        let vb = VarBuilder::from_tensors(raw, DType::F32, device);
        let conv = |name: String, stride: usize, padding: usize| -> Result<Conv2d> {
            let vb = vb.pp(name);
            let weight = vb.get_unchecked("weight")?;
            let wide = weight.dim(0)?;
            Ok(Conv2d::new(weight, Some(vb.get(wide, "bias")?), Conv2dConfig { stride, padding, ..Default::default() }))
        };
        let linear = |name: &str| -> Result<Linear> { Ok(Linear::new(vb.pp(name).get_unchecked("weight")?, Some(vb.pp(name).get_unchecked("bias")?))) };
        Ok(QuickEye {
            layers: HALVES.iter().enumerate().map(|(i, halves)| conv(format!("net.{i}"), if *halves { 2 } else { 1 }, 1)).collect::<Result<_>>()?,
            out: conv("out".into(), 1, 0)?,
            wide: [conv("wide.0".into(), 2, 1)?, conv("wide.1".into(), 1, 1)?],
            column: conv("column".into(), 1, 0)?,
            way: [linear("way0")?, linear("way1")?],
            device: device.clone(),
            limits: [limits[0], limits[1]],
        })
    }

    pub(super) fn say(&self, frame: &GameFrame) -> Result<Said> {
        let all = self.answers(frame)?;
        let row = |i: usize| all[i * ROWS * COLS..(i + 1) * ROWS * COLS].to_vec();
        Ok(Said { sure: [row(0), row(1)], aside: row(2), down: row(3), ways: all[4 * ROWS * COLS..].iter().map(|v| WAY_M / (1.0 + (-v).exp())).collect() })
    }

    /// Four numbers for every patch, then one for every way, before they are made metres.
    fn answers(&self, frame: &GameFrame) -> Result<Vec<f32>> {
        let (high, wide) = (ROWS * PATCH, frame.width as usize);
        let below = &frame.rgb[SKY_ROWS * PATCH * wide * 3..];
        let x = Tensor::from_slice(below, (high, wide, 3), &Device::Cpu)?.permute((2, 0, 1))?.contiguous()?.to_device(&self.device)?;
        let mut h = x.to_dtype(DType::F32)?.affine(1.0 / 127.5, -1.0)?.unsqueeze(0)?;
        for (layer, halves) in self.layers.iter().zip(HALVES) {
            let next = layer.forward(&h)?.relu()?;
            h = if halves { next } else { (h + next)? };
        }
        let out = self.out.forward(&h)?.squeeze(0)?.flatten_from(1)?;
        // Every way looks at its own upright strip of the picture and the strips beside it.
        let h = self.wide[0].forward(&h)?.relu()?;
        let h = (&h + self.wide[1].forward(&h)?.relu()?)?;
        let c = self.column.forward(&h)?.relu()?.pad_with_zeros(3, 1, 1)?;
        let strips = (0..WAYS).map(|i| c.narrow(3, i, 3)?.flatten_from(1)).collect::<candle_core::Result<Vec<_>>>()?;
        let ways = self.way[1].forward(&self.way[0].forward(&Tensor::cat(&strips, 0)?)?.relu()?)?.flatten_all()?;
        // One way back from the graphics card, not two.
        Ok(Tensor::cat(&[&out.flatten_all()?, &ways], 0)?.to_device(&Device::Cpu)?.to_vec1::<f32>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::battleground::{FRAME_H, FRAME_W};

    /// What the net that was taught (tools/distill/island_eye.py) says of three made pictures: how sure of people on the whole, the surest
    /// thing, the places in one patch, and two ways that differ, before they are made metres: open ones are all ten there. Written by its export.
    const TAUGHT: [[f32; 6]; 3] = [[-4.150571, 1.46743, 0.273102, -0.309941, 33.491173, 34.221958], [-5.959038, -2.396233, 0.51964, 0.162629, 36.107796, 37.194492], [-10.42768, -3.012019, 0.399793, -0.045872, 31.806868, 18.631565]];
    /// The same of the eye for the closer look.
    const TAUGHT_CLOSER: [[f32; 6]; 3] = [[-4.953091, -1.625789, -0.143984, -0.161382, -0.167932, -0.390772], [-5.252926, -1.887118, -0.120616, -0.060046, 0.394402, -0.916507], [-6.086765, -2.057728, 0.051893, 0.137466, -0.630959, -1.790342]];

    /// The same of the eye for graded pictures.
    const TAUGHT_GRADED: [[f32; 6]; 3] = [[-6.052677, -1.750926, 0.000243, 0.01626, 0.070139, 0.298454], [-6.927229, -2.545006, 0.040845, 0.24666, -0.506754, -0.614472], [-7.8813, -3.154907, -0.075657, 0.019895, -0.399031, -0.370593]];

    #[test]
    fn it_says_what_the_net_said_that_was_taught() {
        for (drawn, answers) in [(Drawn::Flat, TAUGHT), (Drawn::Close, TAUGHT_CLOSER), (Drawn::Graded, TAUGHT_GRADED)] {
            the_eye_says(drawn, answers);
        }
    }

    fn the_eye_says(drawn: Drawn, answers: [[f32; 6]; 3]) {
        let eye = QuickEye::own(&Device::Cpu, drawn).unwrap();
        for (seed, taught) in answers.iter().enumerate() {
            let mut frame = GameFrame { width: FRAME_W, height: FRAME_H, rgb: vec![0; (FRAME_W * FRAME_H * 3) as usize] };
            for (i, v) in frame.rgb[SKY_ROWS * PATCH * FRAME_W as usize * 3..].iter_mut().enumerate() {
                let (x, y, c) = (i / 3 % FRAME_W as usize, i / 3 / FRAME_W as usize, i % 3);
                *v = ((x * (seed + 1) + y * 3 + c * 40) % 251) as u8;
            }
            let (said, all) = (eye.say(&frame).unwrap(), eye.answers(&frame).unwrap());
            let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
            let here = [mean(&said.sure[0]), said.sure[1].iter().copied().fold(f32::NEG_INFINITY, f32::max), said.aside[900], said.down[900], all[4 * ROWS * COLS + 7], all[4 * ROWS * COLS + 24]];
            for (a, b) in here.iter().zip(taught) {
                assert!((a - b).abs() < (b.abs() * 0.004).max(0.03), "{here:?} and not {taught:?}");
            }
        }
    }
}
