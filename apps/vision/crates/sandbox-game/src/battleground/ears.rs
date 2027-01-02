//! The ears of the battle player: a small net on the loudness of 48 bands in both ears and on how much later a sound
//! comes to one ear, taught on the sounds of our own island. It tells foreign shots, steps, loading and pins of grenades,
//! how likely every direction is, and how far away they are.

use anyhow::{Context, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::{BatchNorm, BatchNormConfig, Conv1d, Conv2d, Conv2dConfig, Module, ModuleT, VarBuilder};

use super::hearing::{Noise, NoiseKind, WAYS_ROUND};
use super::sound::AUDIO_RATE;

const FFT: usize = 1024;
const HOP: usize = 640;
const BANDS: usize = 48;
/// Samples by which one ear may lag, to either side.
const LAG: usize = 24;
const KINDS: usize = NoiseKind::ALL.len();
/// Whether it is there, the logarithm of its distance, and every direction.
const SAID: usize = 2 + WAYS_ROUND;
const OWN: &[u8] = include_bytes!("../../assets/battle_ears.safetensors");

/// In place, for a power of two; `back` without the division by the length.
pub(super) fn fft(re: &mut [f32], im: &mut [f32], back: bool) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = std::f64::consts::TAU / len as f64 * if back { 1.0 } else { -1.0 };
        for k in 0..len / 2 {
            let (sin, cos) = (angle * k as f64).sin_cos();
            let (sin, cos) = (sin as f32, cos as f32);
            for start in (0..n).step_by(len) {
                let (a, b) = (start + k, start + k + len / 2);
                let (x, y) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                (re[b], im[b]) = (re[a] - x, im[a] - y);
                (re[a], im[a]) = (re[a] + x, im[a] + y);
            }
        }
        len *= 2;
    }
}

/// Weights of the bands over the bins, evenly spaced as the ear hears pitch, from 60 Hz to 15 kHz.
fn bands() -> Vec<Vec<f32>> {
    let mel = |f: f64| 2595.0 * (1.0 + f / 700.0).log10();
    let hz = |m: f64| 700.0 * (10f64.powf(m / 2595.0) - 1.0);
    let edge = |i: usize| hz(mel(60.0) + (mel(15_000.0) - mel(60.0)) * i as f64 / (BANDS + 1) as f64);
    let bin = |k: usize| k as f64 * f64::from(AUDIO_RATE) / FFT as f64;
    (0..BANDS).map(|b| (0..=FFT / 2).map(|k| ((bin(k) - edge(b)) / (edge(b + 1) - edge(b))).min((edge(b + 2) - bin(k)) / (edge(b + 2) - edge(b + 1))).max(0.0) as f32).collect()).collect()
}

/// `[3, 48, frames]`: loudness, right against left, and the lag between the ears.
fn features(left: &[f32], right: &[f32], bands: &[Vec<f32>]) -> (Vec<f32>, usize) {
    let n = left.len();
    let frames = n / HOP + 1;
    let window: Vec<f32> = (0..FFT).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT as f32).cos()).collect();
    let mut out = vec![0.0f32; 3 * BANDS * frames];
    // Mirrored beyond both ends.
    let at = |v: &[f32], i: i64| v[(if i < 0 { -i } else if i >= n as i64 { 2 * (n as i64 - 1) - i } else { i }) as usize];
    for t in 0..frames {
        let from = (t * HOP) as i64 - FFT as i64 / 2;
        let half = |v: &[f32]| {
            let mut re: Vec<f32> = (0..FFT).map(|i| at(v, from + i as i64) * window[i]).collect();
            let mut im = vec![0.0; FFT];
            fft(&mut re, &mut im, false);
            (re, im)
        };
        let ((lr, li), (rr, ri)) = (half(left), half(right));
        for (b, w) in bands.iter().enumerate() {
            let loud = |re: &[f32], im: &[f32]| (w.iter().enumerate().map(|(k, w)| w * (re[k] * re[k] + im[k] * im[k])).sum::<f32>() + 1e-7).ln();
            let (l, r) = (loud(&lr, &li), loud(&rr, &ri));
            out[b * frames + t] = (l + r) / 2.0;
            out[(BANDS + b) * frames + t] = l - r;
        }
        // Left against right with every pitch counting the same; its peak stands at the lag.
        let (mut re, mut im) = (vec![0.0f32; FFT], vec![0.0f32; FFT]);
        for k in 0..FFT {
            let (x, y) = (lr[k] * rr[k] + li[k] * ri[k], li[k] * rr[k] - lr[k] * ri[k]);
            let size = x.hypot(y) + 1e-9;
            (re[k], im[k]) = (x / size, y / size);
        }
        fft(&mut re, &mut im, true);
        for b in 0..BANDS {
            out[(2 * BANDS + b) * frames + t] = re[(b + FFT - LAG) % FFT] / FFT as f32 * 4.0;
        }
    }
    (out, frames)
}

pub struct Ears {
    layers: Vec<(Conv2d, BatchNorm)>,
    place: Tensor,
    heed: Conv1d,
    out: Conv1d,
    mean: Tensor,
    spread: Tensor,
    /// Above these it was heard.
    limits: [f32; KINDS],
    bands: Vec<Vec<f32>>,
}

impl Ears {
    pub fn own() -> Result<Self> {
        let raw = candle_core::safetensors::load_buffer(OWN, &Device::Cpu)?;
        let limits = raw.get("limits").context("the ears have no limits")?.to_dtype(DType::F32)?.to_vec1::<f32>()?;
        let vb = VarBuilder::from_tensors(raw, DType::F32, &Device::Cpu);
        let mut layers = Vec::new();
        for (i, stride) in [(1, 1), (2, 2), (2, 2), (2, 1)].into_iter().enumerate() {
            let dims = vb.get_unchecked(&format!("net.{i}.0.weight"))?.dims().to_vec();
            // The last layer steps over bands only, which is done after it.
            let config = Conv2dConfig { padding: 1, stride: if stride.0 == stride.1 { stride.0 } else { 1 }, ..Default::default() };
            let conv = candle_nn::conv2d_no_bias(dims[1], dims[0], 3, config, vb.pp(format!("net.{i}.0")))?;
            layers.push((conv, candle_nn::batch_norm(dims[0], BatchNormConfig::default(), vb.pp(format!("net.{i}.1")))?));
        }
        let place = vb.get_unchecked("pos")?;
        let wide = place.dim(1)? * place.dim(2)?;
        Ok(Ears {
            layers,
            place,
            heed: candle_nn::conv1d(wide, KINDS, 1, Default::default(), vb.pp("att"))?,
            out: candle_nn::conv1d(wide, KINDS * SAID, 1, Default::default(), vb.pp("out"))?,
            mean: vb.get_unchecked("mu")?,
            spread: vb.get_unchecked("sd")?,
            limits: std::array::from_fn(|k| limits[k]),
            bands: bands(),
        })
    }

    /// For each kind what the net says. `audio` is a second long.
    pub fn answer(&self, audio: &[i16]) -> Result<Vec<Vec<f32>>> {
        let ear = |e: usize| audio.iter().skip(e).step_by(2).map(|v| f32::from(*v) / 32_768.0).collect::<Vec<_>>();
        let (x, frames) = features(&ear(0), &ear(1), &self.bands);
        let mut h = Tensor::from_vec(x, (1, 3, BANDS, frames), &Device::Cpu)?.broadcast_sub(&self.mean)?.broadcast_div(&self.spread)?;
        for (i, (conv, norm)) in self.layers.iter().enumerate() {
            h = conv.forward(&h)?;
            if i == 3 {
                // The last layer steps over every other band and over no time.
                let keep: Vec<u32> = (0..h.dim(2)? as u32).step_by(2).collect();
                h = h.index_select(&Tensor::new(keep, &Device::Cpu)?, 2)?;
            }
            h = norm.forward_t(&h, false)?.relu()?;
        }
        let h = h.broadcast_add(&self.place)?.flatten(1, 2)?;
        let times = h.dim(2)?;
        let out = self.out.forward(&h)?.reshape((KINDS, SAID, times))?;
        let heed = candle_nn::ops::softmax(&self.heed.forward(&h)?, 2)?.reshape((KINDS, 1, times))?;
        Ok(out.broadcast_mul(&heed)?.sum(2)?.to_vec2::<f32>()?)
    }

    /// Foreign sounds in a piece of at most a second that was heard with a still head. What is missing to a second is silence before it.
    pub fn hear_piece(&self, audio: &[i16]) -> Result<Vec<Noise>> {
        let second = AUDIO_RATE as usize * 2;
        let audio = &audio[audio.len().saturating_sub(second)..];
        let mut piece = vec![0i16; second];
        piece[second - audio.len()..].copy_from_slice(audio);
        let said = self.answer(&piece)?;
        Ok(NoiseKind::ALL
            .into_iter()
            .zip(said)
            .zip(self.limits)
            .filter(|((_, said), limit)| said[0] > *limit)
            .map(|((kind, said), _)| {
                let top = said[2..].iter().copied().fold(f32::NEG_INFINITY, f32::max);
                let all = said[2..].iter().map(|c| (c - top).exp()).sum::<f32>().ln() + top;
                Noise { kind, sure: 1.0 / (1.0 + (-said[0]).exp()), chances: std::array::from_fn(|i| said[2 + i] - all), metres: (said[1] * 3.0).exp().clamp(1.0, 600.0), up: 0.0, tone: [0.0; super::hearing::TONES], on: [0.0; super::ground_sense::FLOORS], within: 0.0 }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_transform_finds_a_tone_and_comes_back() {
        let tone: Vec<f32> = (0..FFT).map(|i| (std::f32::consts::TAU * 37.0 * i as f32 / FFT as f32).sin()).collect();
        let (mut re, mut im) = (tone.clone(), vec![0.0; FFT]);
        fft(&mut re, &mut im, false);
        let loudest = (0..FFT / 2).max_by(|a, b| re[*a].hypot(im[*a]).total_cmp(&re[*b].hypot(im[*b]))).unwrap();
        assert_eq!(loudest, 37);
        fft(&mut re, &mut im, true);
        assert!(re.iter().zip(&tone).all(|(a, b)| (a / FFT as f32 - b).abs() < 1e-4));
    }

    #[test]
    fn the_lag_between_the_ears_is_found() {
        let mut rng = sandbox_world::rng::Rng::new(4);
        let noise: Vec<f32> = (0..AUDIO_RATE as usize + 64).map(|_| rng.range_f32(-0.5, 0.5)).collect();
        let n = AUDIO_RATE as usize;
        let (x, frames) = features(&noise[..n], &noise[9..n + 9], &bands());
        let at = |b: usize| x[(2 * BANDS + b) * frames + 20];
        let peak = (0..BANDS).max_by(|a, b| at(*a).total_cmp(&at(*b))).unwrap();
        assert_eq!(peak as i32 - LAG as i32, 9);
    }

    /// What a player hears of one sound at a place, for a second.
    fn second_of(kind: super::super::SoundKind, at: [f32; 3], seed: u64) -> Vec<i16> {
        let mut mixer = super::super::sound::Mixer::new(seed, 0);
        let mut out = Vec::new();
        for step in 1..=30 {
            if step == 5 {
                mixer.make(kind, 1, at, step);
            }
            mixer.step(step, [0.0, 1.6, 0.0], 0.0, &|_| false, &mut out);
        }
        out
    }

    #[test]
    fn shots_are_heard_on_their_side_and_the_wind_is_nothing() {
        use super::super::SoundKind;
        let ears = Ears::own().unwrap();
        let side = |n: &Noise| (0..WAYS_ROUND).map(|i| n.chances[i].exp() * super::super::hearing::middle_of(i).sin()).sum::<f32>();
        let (mut right, mut as_far) = (0, 0);
        for seed in 0..40u64 {
            let to = if seed % 2 == 0 { 1.0 } else { -1.0 };
            let far = 15.0 + 10.0 * (seed % 7) as f32;
            let heard = ears.hear_piece(&second_of(SoundKind::Shot, [to * far, 1.6, 5.0], seed)).unwrap();
            let shot = heard.iter().find(|n| n.kind == NoiseKind::Shot);
            right += usize::from(shot.is_some_and(|n| side(n) * to > 0.3));
            as_far += usize::from(shot.is_some_and(|n| (n.metres / far).ln().abs() < 0.8));
        }
        assert!(right >= 32 && as_far >= 24, "side {right}, distance {as_far} of 40 shots");
        let quiet = (0..10).filter(|seed| ears.hear_piece(&second_of(SoundKind::Walk, [0.0, 0.0, 400.0], *seed)).unwrap().is_empty()).count();
        assert!(quiet >= 9, "{quiet} of 10 quiet seconds");
    }

    #[test]
    fn a_short_piece_is_heard_with_silence_before_it() {
        use super::super::SoundKind;
        let ears = Ears::own().unwrap();
        let heard = (0..20).filter(|seed| ears.hear_piece(&second_of(SoundKind::Shot, [30.0, 1.6, 0.0], *seed)[..40_000]).unwrap().iter().any(|n| n.kind == NoiseKind::Shot)).count();
        assert!(heard >= 15, "{heard} of 20");
        assert!(ears.hear_piece(&[]).unwrap().is_empty());
    }

    #[test]
    fn a_kicked_door_and_broken_armour_are_new_to_them_and_what_they_say_of_them_is_written_down() {
        use super::super::SoundKind;
        let ears = Ears::own().unwrap();
        for kind in [SoundKind::Door, SoundKind::Glass, SoundKind::Kick, SoundKind::Crack] {
            let mut said = std::collections::BTreeMap::new();
            for (seed, far) in (0..24u64).map(|s| (s, [5.0, 12.0, 25.0, 60.0][s as usize % 4])) {
                let heard = ears.hear_piece(&second_of(kind, [far, 1.0, 2.0], seed)).unwrap();
                *said.entry(heard.first().map_or("nothing".to_string(), |n| format!("{:?}", n.kind))).or_insert(0) += 1;
            }
            println!("{kind:?}: {said:?} of 24");
        }
        // The sounds they were taught begin as they did: new ones come after them, and move none.
        let voices = super::super::SoundKind::ALL;
        assert_eq!(voices[..8], [SoundKind::Shot, SoundKind::Run, SoundKind::Walk, SoundKind::Reload, SoundKind::Pin, SoundKind::Blast, SoundKind::Glass, SoundKind::Door]);
        let sum = second_of(SoundKind::Door, [5.0, 1.0, 2.0], 3).iter().map(|v| i64::from(*v).abs()).sum::<i64>();
        println!("a door sums up to {sum}");
    }

    #[test]
    fn loading_and_the_pin_of_a_grenade_are_told_apart() {
        use super::super::SoundKind;
        let ears = Ears::own().unwrap();
        let (mut loads, mut pins) = (0, 0);
        for seed in 0..12u64 {
            let hears = |kind, wanted: NoiseKind, not: NoiseKind| {
                let heard = ears.hear_piece(&second_of(kind, [6.0, 1.2, 4.0], seed)).unwrap();
                usize::from(heard.iter().any(|n| n.kind == wanted) && !heard.iter().any(|n| n.kind == not))
            };
            loads += hears(SoundKind::Reload, NoiseKind::Reload, NoiseKind::Pin);
            pins += hears(SoundKind::Pin, NoiseKind::Pin, NoiseKind::Reload);
        }
        assert!(loads >= 9 && pins >= 9, "{loads} and {pins} of 12");
    }
}
