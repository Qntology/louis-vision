//! Shared 16-slot LRU `PrejudiceCache` over active vocabulary rows (`K`) + single-row cold
//! prejudice evaluation (`scalar_prejudice`). Zero-Net / Zero-DB / Zero-Async (Tier 1).

use std::collections::VecDeque;
use std::sync::Mutex;

use anyhow::Result;
use candle_core::{DType, Device, Tensor, D};
use once_cell::sync::Lazy;

pub const PREJUDICE_LRU_CAP: usize = 16;
const VOCAB_CHUNK: usize = 4_096;

#[derive(Clone)]
pub struct CachedPrejudice {
    pub key: String,
    pub target_norm_cpu: Vec<f32>,
    pub values: Tensor,
}

static CACHE: Lazy<Mutex<VecDeque<CachedPrejudice>>> =
    Lazy::new(|| Mutex::new(VecDeque::with_capacity(PREJUDICE_LRU_CAP)));

#[inline]
pub fn scalar_prejudice(w_row: &[f32], target_norm: &[f32]) -> f32 {
    if w_row.len() != target_norm.len() || w_row.is_empty() {
        return 0.0;
    }
    let (dot_wt, norm_w_sq) =
        premium_discount_cpu_kernels::dot_and_norm_sq_f32_simd(w_row, target_norm);
    premium_discount_cpu_kernels::q8::prejudice_from_stats(dot_wt, norm_w_sq)
}

pub fn get_or_build<F>(
    cache_key: &str,
    target_vec: &Tensor,
    num_rows: usize,
    device: &Device,
    mut rows_f32: F,
) -> Result<CachedPrejudice>
where
    F: FnMut(usize, usize) -> Result<Tensor>,
{
    {
        let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(pos) = g
            .iter()
            .position(|e| e.key == cache_key && e.values.device().same_device(device))
        {
            let entry = g.remove(pos).unwrap();
            g.push_back(entry.clone());
            return Ok(entry);
        }
    }

    let target_f32 = target_vec.to_dtype(DType::F32)?;
    let target_norm = target_f32.sqr()?.sum_all()?.sqrt()?;
    let target_normalized = target_f32.broadcast_div(&target_norm)?;
    let target_norm_cpu = target_normalized
        .to_device(&Device::Cpu)?
        .flatten_all()?
        .to_vec1::<f32>()?;
    let target_col = target_normalized.unsqueeze(1)?.contiguous()?;

    let mut sim_parts: Vec<Tensor> = Vec::with_capacity(num_rows / VOCAB_CHUNK + 1);
    let mut off = 0usize;
    while off < num_rows {
        let take = (num_rows - off).min(VOCAB_CHUNK);
        let blk = rows_f32(off, take)?.to_dtype(DType::F32)?;
        let blk_norm = blk.sqr()?.sum_keepdim(D::Minus1)?.sqrt()?;
        let blk_normalized = blk.broadcast_div(&blk_norm)?;
        sim_parts.push(blk_normalized.matmul(&target_col)?.squeeze(1)?);
        off += take;
    }
    let sim = Tensor::cat(&sim_parts, 0)?;
    let threshold = Tensor::new(0.65f32, device)?;
    let one = Tensor::new(1.0f32, device)?;
    let sim_relu = sim.broadcast_sub(&threshold)?.relu()?;
    let values = sim_relu.affine(15.0, 0.0)?.exp()?.broadcast_sub(&one)?;

    let entry = CachedPrejudice {
        key: cache_key.to_string(),
        target_norm_cpu,
        values,
    };
    {
        let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if g.len() >= PREJUDICE_LRU_CAP {
            g.pop_front();
        }
        g.push_back(entry.clone());
    }
    Ok(entry)
}

pub fn cache_len() -> usize {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).len()
}

pub fn clear_cache() {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scalar_and_lru_cache_behave_deterministically() {
        let t = vec![1.0f32, 0.0, 0.0, 0.0];
        assert_eq!(scalar_prejudice(&[0.5, 0.866, 0.0, 0.0], &t), 0.0);
        assert!(scalar_prejudice(&[1.0, 0.0, 0.0, 0.0], &t) > 100.0);
        assert_eq!(scalar_prejudice(&[-1.0, 0.0, 0.0, 0.0], &t), 0.0);

        clear_cache();
        let tv = Tensor::from_slice(&[1.0f32, 0.0, 0.0, 0.0], 4, &Device::Cpu).unwrap();
        let table = Tensor::from_vec(
            vec![
                1.0f32, 0.0, 0.0, 0.0,
                0.0, 1.0, 0.0, 0.0,
                0.8, 0.6, 0.0, 0.0,
            ],
            (3, 4),
            &Device::Cpu,
        )
        .unwrap();
        let entry = get_or_build("k1", &tv, 3, &Device::Cpu, |off, len| {
            Ok(table.narrow(0, off, len)?)
        })
        .unwrap();
        assert_eq!(entry.values.dims(), &[3]);
        assert_eq!(cache_len(), 1);
    }
}
