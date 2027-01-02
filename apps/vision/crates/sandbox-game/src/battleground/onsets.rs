//! Several people shoot at once: the net in `ears.rs` was taught to name one direction for every kind of sound and hears
//! one of two shooters half the time. Here every beginning of a sound is a question of its own. A rule cuts the
//! beginnings out, a small net says of each what it is, how likely every direction is and how far away it was, and
//! those that come from the same side are one person. Taught by `tools/distill/battle_onsets.py` on the island's sounds.

use anyhow::{Context, Result};
use candle_core::{DType, Device, Tensor};
use rayon::prelude::*;

use super::ears::fft;
use super::ground_sense::FLOORS;
use super::hearing::{middle_of, Noise, NoiseKind, TONES, WAYS_ROUND};
use super::sound::AUDIO_RATE;

/// Five milliseconds.
const HOP: usize = 160;
/// The first moment, which is of the new sound alone, and a longer stretch that says what it is.
const FIRST: usize = 512;
const LONGER: usize = 1280;
const PRE: usize = 80;
const BANDS: usize = 24;
const LAG: usize = 24;
const LAGS: usize = 2 * LAG + 1;
const WIDE: usize = 5 * BANDS + 2 * LAGS;
/// Nothing, shot, steps, loading, pin, its own or a blast; then the distance, every direction, and below, level or above.
const KINDS: usize = 6;
const HEIGHTS: usize = KINDS + 1 + WAYS_ROUND;
const SAID: usize = HEIGHTS + 3;
/// Beginnings from sides nearer than this are of one person.
const ONE_PERSON: f32 = 0.244;
const OWN: &[u8] = include_bytes!("../../assets/battle_onsets.safetensors");
/// Taught on the steps of the field as well, where each floor has a voice of its own: it also says what was stepped on.
const FIELD: &[u8] = include_bytes!("../../assets/field_onsets.safetensors");

/// For every band the first bin and the weights from there on, evenly spaced as the ear hears pitch, from 100 Hz to 15 kHz.
fn bands(n: usize) -> Vec<(usize, Vec<f32>)> {
    let mel = |f: f64| 2595.0 * (1.0 + f / 700.0).log10();
    let hz = |m: f64| 700.0 * (10f64.powf(m / 2595.0) - 1.0);
    let edge = |i: usize| hz(mel(100.0) + (mel(15_000.0) - mel(100.0)) * i as f64 / (BANDS + 1) as f64);
    let bin = |k: usize| k as f64 * f64::from(AUDIO_RATE) / n as f64;
    (0..BANDS)
        .map(|b| {
            let all: Vec<f32> = (0..=n / 2).map(|k| ((bin(k) - edge(b)) / (edge(b + 1) - edge(b))).min((edge(b + 2) - bin(k)) / (edge(b + 2) - edge(b + 1))).max(0.0) as f32).collect();
            let first = all.iter().position(|w| *w > 0.0).unwrap_or(0);
            let last = all.iter().rposition(|w| *w > 0.0).unwrap_or(0);
            (first, all[first..=last].to_vec())
        })
        .collect()
}

fn spectrum(v: &[f32], window: Option<&[f32]>, n: usize) -> (Vec<f32>, Vec<f32>) {
    let mut re: Vec<f32> = v.iter().enumerate().map(|(i, x)| x * window.map_or(1.0, |w| w[i])).collect();
    re.resize(n, 0.0);
    let mut im = vec![0.0; n];
    fft(&mut re, &mut im, false);
    (re, im)
}

/// How much later one ear got it, every pitch between 150 Hz and 9 kHz counting the same.
fn lags(l: &(Vec<f32>, Vec<f32>), r: &(Vec<f32>, Vec<f32>), n: usize, out: &mut Vec<f32>) {
    let (mut re, mut im) = (vec![0.0f32; n], vec![0.0f32; n]);
    for k in 0..n {
        let hz = k.min(n - k) as f32 * AUDIO_RATE as f32 / n as f32;
        if (150.0..=9000.0).contains(&hz) {
            let (x, y) = (l.0[k] * r.0[k] + l.1[k] * r.1[k], l.1[k] * r.0[k] - l.0[k] * r.1[k]);
            let size = x.hypot(y) + 1e-9;
            (re[k], im[k]) = (x / size, y / size);
        }
    }
    fft(&mut re, &mut im, true);
    out.extend((0..LAGS).map(|i| re[(i + n - LAG) % n] / n as f32 * 4.0));
}

/// Hops at which something begins: the loudness of an ear jumps, above 1.5 kHz or as a whole.
fn beginnings(ears: &[Vec<f32>; 2]) -> Vec<usize> {
    let hops = ears[0].len() / HOP;
    let mut rise = vec![0.0f32; hops];
    for ear in ears {
        let mut low = 0.0f32;
        let high: Vec<f32> = ear.iter().map(|x| { low += (x - low) * 0.26; x - low }).collect();
        for signal in [&high, ear] {
            let loud: Vec<f32> = signal.chunks_exact(HOP).map(|c| (c.iter().map(|x| x * x).sum::<f32>() / HOP as f32 + 1e-9).ln()).collect();
            for i in 0..hops {
                let before = (1..=3).map(|b| if i >= b { loud[i - b] } else { -20.0 }).fold(f32::INFINITY, f32::min);
                if loud[i] > -15.5 {
                    rise[i] = rise[i].max(loud[i] - before);
                }
            }
        }
    }
    let mut found: Vec<usize> = (0..hops).filter(|&i| rise[i] > 0.45 && rise[i.saturating_sub(1)..(i + 2).min(hops)].iter().all(|r| rise[i] >= *r)).collect();
    found.sort_by(|a, b| rise[*b].total_cmp(&rise[*a]));
    let mut keep: Vec<usize> = Vec::new();
    for i in found {
        if keep.iter().all(|k| k.abs_diff(i) >= 3) {
            keep.push(i);
        }
    }
    keep.sort_unstable();
    keep
}

pub struct Onsets {
    layers: Vec<(Tensor, Tensor)>,
    mean: Vec<f32>,
    spread: Vec<f32>,
    limits: Vec<f32>,
    short: Vec<(usize, Vec<f32>)>,
    long: Vec<(usize, Vec<f32>)>,
    windows: [Vec<f32>; 2],
    /// What a step was on, from the loudness of the first bands alone: layers, middles and spreads. Only the ears for the field have it.
    under: Option<(Vec<(Tensor, Tensor)>, Vec<f32>, Vec<f32>)>,
}

impl Onsets {
    pub fn own() -> Result<Self> {
        Self::load(OWN)
    }

    /// For the rules of the field.
    pub fn field() -> Result<Self> {
        Self::load(FIELD)
    }

    fn load(bytes: &[u8]) -> Result<Self> {
        let raw = candle_core::safetensors::load_buffer(bytes, &Device::Cpu)?;
        let get = |name: &str| raw.get(name).with_context(|| format!("the ears for beginnings have no {name}"))?.to_dtype(DType::F32).map_err(anyhow::Error::from);
        let window = |n: usize| (0..n).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / (n - 1) as f32).cos()).collect();
        let layers = |of: &str| ["a", "b", "c"].iter().map(|n| Ok((get(&format!("{of}{n}.weight"))?.t()?.contiguous()?, get(&format!("{of}{n}.bias"))?))).collect::<Result<Vec<_>>>();
        Ok(Onsets {
            layers: layers("")?,
            mean: get("mu")?.to_vec1()?,
            spread: get("sd")?.to_vec1()?,
            limits: get("limits")?.to_vec1()?,
            short: bands(1024),
            long: bands(2048),
            windows: [window(FIRST), window(LONGER)],
            under: if raw.contains_key("on.mu") { Some((layers("on.")?, get("on.mu")?.to_vec1()?, get("on.sd")?.to_vec1()?)) } else { None },
        })
    }

    fn describe(&self, ears: &[Vec<f32>; 2], hop: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(WIDE);
        // Silence before the piece and after it.
        let from = (hop * HOP) as i64 - PRE as i64;
        let cut = |e: usize, at: i64, n: usize| (at..at + n as i64).map(|i| if i < 0 { 0.0 } else { ears[e].get(i as usize).copied().unwrap_or(0.0) }).collect::<Vec<f32>>();
        let power = |s: &(Vec<f32>, Vec<f32>), bands: &[(usize, Vec<f32>)]| bands.iter().map(|(first, w)| w.iter().enumerate().map(|(i, w)| w * (s.0[first + i].powi(2) + s.1[first + i].powi(2))).sum::<f32>()).collect::<Vec<f32>>();
        let first = [0, 1].map(|e| spectrum(&cut(e, from, FIRST), Some(&self.windows[0]), 1024));
        let whole = [0, 1].map(|e| cut(e, from, LONGER));
        let a = [0, 1].map(|e| power(&first[e], &self.short));
        let b = [0, 1].map(|e| power(&spectrum(&whole[e], Some(&self.windows[1]), 2048), &self.long));
        let c = [0, 1].map(|e| power(&spectrum(&cut(e, from - FIRST as i64, FIRST), Some(&self.windows[0]), 1024), &self.short));
        let ln = |v: f32| (v + 1e-6).ln();
        for p in [&a, &b, &c] {
            out.extend((0..BANDS).map(|i| (ln(p[0][i]) + ln(p[1][i])) / 2.0));
        }
        out.extend((0..BANDS).map(|i| ln(a[0][i]) - ln(a[1][i])));
        let new = |e: usize, i: usize| ((a[e][i] - c[e][i]).max(0.0) + 1e-5).ln();
        out.extend((0..BANDS).map(|i| new(0, i) - new(1, i)));
        lags(&first[0], &first[1], 1024, &mut out);
        lags(&spectrum(&whole[0], None, 2048), &spectrum(&whole[1], None, 2048), 2048, &mut out);
        out
    }

    /// Everybody who shot or walked in a piece of at most a second, heard with a still head.
    pub fn hear_piece(&self, audio: &[i16]) -> Result<Vec<Noise>> {
        let ears = [0, 1].map(|e| audio.iter().skip(e).step_by(2).map(|v| f32::from(*v) / 32_768.0).collect::<Vec<f32>>());
        let at = beginnings(&ears);
        if at.is_empty() {
            return Ok(Vec::new());
        }
        let mut x: Vec<f32> = at.par_iter().flat_map_iter(|hop| self.describe(&ears, *hop)).collect();
        // The first bands describe the loudness of the first moment: beside their middle they are the tone.
        let tones: Vec<[f32; TONES]> = x.chunks_exact(WIDE).map(|d| { let middle = d[..TONES].iter().sum::<f32>() / TONES as f32; std::array::from_fn(|i| d[i] - middle) }).collect();
        // And what was stepped on.
        let on: Vec<[f32; FLOORS]> = match &self.under {
            Some((layers, mean, spread)) => {
                let wide = mean.len();
                let y: Vec<f32> = x.chunks_exact(WIDE).flat_map(|d| (0..wide).map(|i| (d[i] - mean[i]) / spread[i])).collect();
                let through = |x: &Tensor, i: usize| x.matmul(&layers[i].0)?.broadcast_add(&layers[i].1);
                let h = through(&through(&Tensor::from_vec(y, (at.len(), wide), &Device::Cpu)?, 0)?.relu()?, 1)?.relu()?;
                through(&h, 2)?.to_vec2::<f32>()?.iter().map(|s| { let top = s.iter().copied().fold(f32::NEG_INFINITY, f32::max); let all = s.iter().map(|v| (v - top).exp()).sum::<f32>().ln() + top; std::array::from_fn(|i| s[i] - all) }).collect()
            }
            None => vec![[0.0; FLOORS]; at.len()],
        };
        x.iter_mut().enumerate().for_each(|(i, v)| *v = (*v - self.mean[i % WIDE]) / self.spread[i % WIDE]);
        let x = Tensor::from_vec(x, (at.len(), WIDE), &Device::Cpu)?;
        let through = |x: &Tensor, i: usize| x.matmul(&self.layers[i].0)?.broadcast_add(&self.layers[i].1);
        let h = through(&x, 0)?.relu()?;
        let h = (&h + through(&h, 1)?.relu()?)?;
        let said = through(&h, 2)?.to_vec2::<f32>()?;
        Ok([(NoiseKind::Shot, 1), (NoiseKind::Steps, 2)].into_iter().flat_map(|(kind, k)| people(kind, said.iter().zip(&tones).zip(&on).filter_map(|((s, t), o)| one(s, t, o, k, self.limits[k - 1])).collect())).collect())
    }
}

/// One beginning: to which side (front and back folded), how sure, what the net said.
struct One<'a> {
    side: f32,
    sure: f32,
    said: &'a [f32],
    tone: &'a [f32; TONES],
    on: &'a [f32; FLOORS],
    up: f32,
}

fn one<'a>(said: &'a [f32], tone: &'a [f32; TONES], on: &'a [f32; FLOORS], kind: usize, limit: f32) -> Option<One<'a>> {
    debug_assert_eq!(said.len(), SAID);
    let top = said[..KINDS].iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let sure = (said[kind] - top).exp() / said[..KINDS].iter().map(|v| (v - top).exp()).sum::<f32>();
    if sure <= limit {
        return None;
    }
    let ways = &said[KINDS + 1..HEIGHTS];
    let best = (0..WAYS_ROUND).max_by(|a, b| ways[*a].total_cmp(&ways[*b]))?;
    let (mut all, mut sum) = (0.0f32, 0.0f32);
    for i in (0..WAYS_ROUND).filter(|i| (middle_of(*i).sin() - middle_of(best).sin()).abs() < 0.3) {
        let c = (ways[i] - ways[best]).exp();
        (all, sum) = (all + c, sum + c * middle_of(i).sin());
    }
    let heights = &said[HEIGHTS..SAID];
    let most = heights.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let share = heights.iter().map(|h| (h - most).exp()).sum::<f32>();
    let up = ((heights[2] - most).exp() - (heights[0] - most).exp()) / share;
    Some(One { side: (sum / all).clamp(-1.0, 1.0).asin(), sure, said, tone, on, up })
}

fn people(kind: NoiseKind, mut ones: Vec<One>) -> Vec<Noise> {
    ones.sort_by(|a, b| b.sure.total_cmp(&a.sure));
    // Side, weight, logarithm of the distance, chances of the directions, the surest, the height, the tone, the floor.
    let mut found: Vec<(f32, f32, f32, [f32; WAYS_ROUND], f32, f32, [f32; TONES], [f32; FLOORS])> = Vec::new();
    for o in &ones {
        // Every step says it anew: what several say weighs more than what one says.
        let on = if kind == NoiseKind::Steps { *o.on } else { [0.0; FLOORS] };
        let ways = &o.said[KINDS + 1..HEIGHTS];
        let top = ways.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let all = ways.iter().map(|w| (w - top).exp()).sum::<f32>().ln() + top;
        let far = o.said[KINDS] * 3.0;
        if let Some(p) = found.iter_mut().find(|p| (p.0 - o.side).abs() < ONE_PERSON) {
            p.1 += o.sure;
            let part = o.sure / p.1;
            p.0 += (o.side - p.0) * part;
            p.2 += (far - p.2) * part;
            p.5 += (o.up - p.5) * part;
            p.7.iter_mut().zip(on).for_each(|(a, b)| *a += b * 0.6 * o.sure);
            p.6.iter_mut().zip(o.tone).for_each(|(a, b)| *a += (b - *a) * part);
            p.3.iter_mut().zip(ways).for_each(|(c, w)| *c += (w - all - *c) * part);
        } else {
            found.push((o.side, o.sure, far, std::array::from_fn(|i| ways[i] - all), o.sure, o.up, *o.tone, on));
        }
    }
    found.into_iter().map(|p| Noise { kind, sure: p.4, chances: p.3, metres: p.2.exp().clamp(1.0, 600.0), up: p.5, tone: p.6, on: p.7, within: 0.0 }).collect()
}

#[cfg(test)]
mod tests {
    use super::super::sound::{Mixer, SoundKind};
    use super::*;

    /// A second in which each of these shoots, with a rhythm of his own.
    fn second_of(shooters: &[(f32, f32)], seed: u64) -> Vec<i16> {
        let mut mixer = Mixer::new(seed, 0);
        let mut out = Vec::new();
        for step in 1..=30u64 {
            for (who, (side, far)) in shooters.iter().enumerate() {
                if step >= 2 + who as u64 * 2 && (step - 2 - who as u64 * 2) % (7 + who as u64 * 2) == 0 {
                    mixer.make(SoundKind::Shot, who + 1, [side.sin() * far, 1.6, side.cos() * far], step);
                }
            }
            mixer.step(step, [0.0, 1.6, 0.0], 0.0, &|_| false, &mut out);
        }
        out
    }

    fn sides(heard: &[Noise]) -> Vec<f32> {
        heard.iter().filter(|n| n.kind == NoiseKind::Shot).map(|n| (0..WAYS_ROUND).map(|i| n.chances[i].exp() * middle_of(i).sin()).sum::<f32>().clamp(-1.0, 1.0).asin()).collect()
    }

    #[test]
    fn two_who_shoot_at_once_are_two() {
        let ears = Onsets::own().unwrap();
        let (mut found, mut invented) = (0, 0);
        for seed in 0..30u64 {
            let (left, right) = (-0.5 - 0.03 * seed as f32, 0.4 + 0.025 * seed as f32);
            let heard = sides(&ears.hear_piece(&second_of(&[(left, 30.0 + seed as f32), (right, 60.0)], seed)).unwrap());
            found += [left, right].iter().filter(|s| heard.iter().any(|h| (h - **s).abs() < 0.3)).count();
            invented += heard.iter().filter(|h| [left, right].iter().all(|s| (*h - s).abs() > 0.3)).count();
        }
        assert!(found >= 48 && invented <= 12, "{found} of 60, {invented} invented");
    }

    #[test]
    fn one_is_one_and_the_wind_is_nobody() {
        let ears = Onsets::own().unwrap();
        let many: usize = (0..20).map(|seed| sides(&ears.hear_piece(&second_of(&[(0.8, 40.0)], seed)).unwrap()).len()).sum();
        assert!((18..=26).contains(&many), "{many} people in 20 pieces with one");
        let wind: usize = (0..10).map(|seed| ears.hear_piece(&second_of(&[], seed)).unwrap().len()).sum();
        assert!(wind <= 3 && ears.hear_piece(&[]).unwrap().is_empty(), "{wind}");
    }
}
