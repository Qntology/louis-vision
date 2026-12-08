//! Zero-Net Qwen4-Exp Per-Layer Embedding (PLE) config, integer n-gram hasher, and >512 MiB mmap table row-gatherer.

use std::sync::Arc;

use anyhow::{anyhow, Result};
use candle_core::safetensors::MmapedSafetensors;
use candle_core::{DType, Device, Tensor};
use serde::Deserialize;

const GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
const M1: u64 = 0xBF58_476D_1CE4_E5B9;
const M2: u64 = 0x94D0_49BB_1331_11EB;
const PRIME_1: u64 = 10_007;

pub const DEFAULT_PLE_DENSE_MB: usize = 512;

/// Dense n-gram limit in bytes (`LV_QWEN4_PLE_DENSE_MB` -> `LOGIS_QWEN4_PLE_DENSE_MB` -> 512 MiB).
pub fn ple_dense_limit_bytes() -> usize {
    std::env::var("LV_QWEN4_PLE_DENSE_MB")
        .or_else(|_| std::env::var("LOGIS_QWEN4_PLE_DENSE_MB"))
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(DEFAULT_PLE_DENSE_MB)
        .saturating_mul(1024 * 1024)
}

#[derive(Debug, Clone, Deserialize)]
pub struct Qwen4ExpTextConfig {
    pub vocab_size: usize,
    pub hidden_size: usize,
    pub num_hidden_layers: usize,
    pub ple_embed_dim: Option<usize>,
    pub ngram_size: usize,
    pub heads_per_ngram: usize,
    pub ngram_vocab_size_base: u64,
    pub make_ngram_vocab_size_divisible_by: u64,
    pub seed: u64,
    pub eos_token_id: u32,
}

impl Default for Qwen4ExpTextConfig {
    fn default() -> Self {
        Self {
            vocab_size: 248_320,
            hidden_size: 2048,
            num_hidden_layers: 40,
            ple_embed_dim: Some(256),
            ngram_size: 3,
            heads_per_ngram: 8,
            ngram_vocab_size_base: 20_000_000,
            make_ngram_vocab_size_divisible_by: 128,
            seed: 1234,
            eos_token_id: 248_044,
        }
    }
}

#[inline]
pub fn splitmix64(v: u64) -> u64 {
    let mut v = v.wrapping_add(GAMMA);
    v = (v ^ (v >> 30)).wrapping_mul(M1);
    v = (v ^ (v >> 27)).wrapping_mul(M2);
    v ^ (v >> 31)
}

fn is_prime(v: u64) -> bool {
    if v < 2 {
        return false;
    }
    if v.is_multiple_of(2) {
        return v == 2;
    }
    let mut d = 3u64;
    while d * d <= v {
        if v.is_multiple_of(d) {
            return false;
        }
        d += 2;
    }
    true
}

#[derive(Debug, Clone)]
pub struct NgramHasher {
    pub multipliers: Vec<u64>,
    pub head_sizes: Vec<u64>,
    pub head_offsets: Vec<u64>,
    pub padded_rows: usize,
    pub eos: u32,
    pub n: usize,
    pub heads_per_ngram: usize,
}

impl NgramHasher {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        vocab: usize,
        n: usize,
        hpn: usize,
        base: u64,
        divisor: u64,
        seed: u64,
        ple_idx: usize,
        eos: u32,
    ) -> Self {
        let n = n.max(2);
        let g = (n - 1) * hpn;
        let mut head_sizes = Vec::with_capacity(g);
        let mut prime = base.saturating_sub(1);
        let skip = ple_idx * g;
        for i in 0..skip + g {
            prime += 1;
            while !is_prime(prime) {
                prime += 1;
            }
            if i >= skip {
                head_sizes.push(prime);
            }
        }
        let mut head_offsets = Vec::with_capacity(g);
        let mut total = 0u64;
        for &p in &head_sizes {
            head_offsets.push(total);
            total += p;
        }
        let div = divisor.max(1);
        let padded_rows = (total.div_ceil(div) * div) as usize;

        let max_long = i64::MAX as u64;
        let half = ((max_long / (vocab.max(1) as u64)) / 2).max(1);
        let base_seed = seed.wrapping_add(PRIME_1.wrapping_mul(ple_idx as u64));
        let multipliers = (0..n)
            .map(|i| {
                let v = base_seed.wrapping_add(GAMMA.wrapping_mul(i as u64 + 1));
                2 * (splitmix64(v) % half) + 1
            })
            .collect();
        Self {
            multipliers,
            head_sizes,
            head_offsets,
            padded_rows,
            eos,
            n,
            heads_per_ngram: hpn,
        }
    }

    pub fn num_heads(&self) -> usize {
        self.head_sizes.len()
    }

    pub fn ids(&self, ctx: &[u32], toks: &[u32]) -> Vec<u32> {
        let c = self.n - 1;
        debug_assert_eq!(ctx.len(), c);
        let hist: Vec<u32> = ctx.iter().chain(toks.iter()).copied().collect();
        let g = self.num_heads();
        let mut out = Vec::with_capacity(toks.len() * g);
        let mut prev_eos: Option<usize> = None;
        for (pos, &tok) in hist.iter().enumerate() {
            if pos >= c {
                let mut s = vec![0u64; self.n];
                s[0] = tok as u64;
                for (k, sk) in s.iter_mut().enumerate().skip(1) {
                    let valid = pos >= k && prev_eos.is_none_or(|e| e < pos - k);
                    *sk = if valid { hist[pos - k] as u64 } else { self.eos as u64 };
                }
                for ng in 2..=self.n {
                    let mut mix = s[0].wrapping_mul(self.multipliers[0]);
                    for j in 1..ng {
                        mix ^= s[j].wrapping_mul(self.multipliers[j]);
                    }
                    for h in 0..self.heads_per_ngram {
                        let gi = (ng - 2) * self.heads_per_ngram + h;
                        out.push((mix % self.head_sizes[gi] + self.head_offsets[gi]) as u32);
                    }
                }
            }
            if tok == self.eos {
                prev_eos = Some(pos);
            }
        }
        out
    }
}

/// Switches between dense on-device Tensor (`<= dense_limit`) and zero-VRAM safetensors mmap row gather (`> dense_limit`).
pub enum PleMmapTable {
    Dense(Tensor),
    Mmap {
        st: Arc<MmapedSafetensors>,
        shards: Vec<(String, usize)>,
        dh: usize,
        st_dtype: DType,
    },
}

impl PleMmapTable {
    pub fn should_use_mmap(table_bytes: usize) -> bool {
        table_bytes > ple_dense_limit_bytes()
    }

    pub fn gather(&self, ids: &[u32], dtype: DType, device: &Device) -> Result<Tensor> {
        match self {
            Self::Dense(t) => {
                let idx = Tensor::from_slice(ids, ids.len(), t.device())?;
                Ok(t.index_select(&idx, 0)?.to_dtype(dtype)?)
            }
            Self::Mmap {
                st,
                shards,
                dh,
                st_dtype,
            } => {
                let mut datas: Vec<(&[u8], usize)> = Vec::with_capacity(shards.len());
                for (name, n) in shards {
                    datas.push((st.get(name)?.data(), *n));
                }
                let row_bytes = dh * st_dtype.size_in_bytes();
                let mut buf: Vec<u8> = Vec::with_capacity(ids.len() * row_bytes);
                for &id in ids {
                    let mut r = id as usize;
                    let mut found = None;
                    for &(data, n) in &datas {
                        if r < n {
                            found = Some(data);
                            break;
                        }
                        r -= n;
                    }
                    let data = found
                        .ok_or_else(|| anyhow!("[QWEN4-EXP] n-gram row {id} out of range"))?;
                    buf.extend_from_slice(&data[r * row_bytes..(r + 1) * row_bytes]);
                }
                let t = Tensor::from_raw_buffer(&buf, *st_dtype, &[ids.len(), *dh], &Device::Cpu)?;
                Ok(t.to_dtype(dtype)?.to_device(device)?)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hasher_and_512mb_mmap_threshold_behave_cleanly() {
        let cfg = Qwen4ExpTextConfig::default();
        assert_eq!(cfg.vocab_size, 248_320);
        let h = NgramHasher::new(248_320, 3, 2, 100, 16, 1234, 0, cfg.eos_token_id);
        assert_eq!(h.num_heads(), 4);
        let ids = h.ids(&[cfg.eos_token_id, cfg.eos_token_id], &[10, 20, 30]);
        assert_eq!(ids.len(), 3 * 4);
        assert!(PleMmapTable::should_use_mmap(600 * 1024 * 1024));
        assert!(!PleMmapTable::should_use_mmap(128 * 1024 * 1024));
    }
}
