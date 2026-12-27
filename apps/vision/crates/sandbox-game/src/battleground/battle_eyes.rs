//! The eyes of the battle player: the first layers of EmbeddingGemma 2 give a vector for every patch of the picture, and
//! a small reader taught on our own island says on which patches people and things are, and how far each way is open.

use std::path::Path;

use anyhow::{Context, Result};
use candle_core::{DType, Device};
use candle_nn::VarBuilder;
use lv_core::gemma_vision::{preprocess_dense, RgbImage, VisionTower};

use super::{FRAME_H, FRAME_W};
use crate::render::GameFrame;

pub const PATCH: usize = 16;
/// The upper rows show the sky and the compass.
pub const SKY_ROWS: usize = 8;
pub const ROWS: usize = FRAME_H as usize / PATCH - SKY_ROWS;
pub const COLS: usize = FRAME_W as usize / PATCH;
pub const WIDE: usize = 768;

/// The first `layers` of the picture tower in the folder `gemma`.
pub fn tower(gemma: &Path, layers: usize, device: &Device) -> Result<VisionTower> {
    let weights = gemma.join("model.safetensors");
    // SAFETY: the model file is not written while it is mapped.
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[&weights], DType::F32, device)? };
    let mut tower = VisionTower::load(&vb, device).with_context(|| format!("loading {}", weights.display()))?;
    tower.keep_layers(layers)?;
    Ok(tower)
}

/// `ROWS * COLS` vectors of unit length, row by row.
pub fn patch_vectors(tower: &VisionTower, frame: &GameFrame) -> Result<Vec<f32>> {
    let below = SKY_ROWS * PATCH * frame.width as usize * 3;
    let image = RgbImage::new(frame.width as usize, ROWS * PATCH, frame.rgb[below..].to_vec())?;
    let prep = preprocess_dense(&image, ROWS * COLS)?;
    let mut v = tower.forward_dense_tap(&prep, false, None)?.h_tap.to_device(&Device::Cpu)?.flatten_all()?.to_dtype(DType::F32)?.to_vec1::<f32>()?;
    for patch in v.chunks_exact_mut(WIDE) {
        let n = patch.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
        patch.iter_mut().for_each(|x| *x /= n);
    }
    Ok(v)
}
