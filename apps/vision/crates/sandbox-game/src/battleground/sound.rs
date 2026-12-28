//! What the player hears: every sound leaves its place, comes later the farther it is, reaches the two ears apart,
//! and is dull behind a wall, behind the head and from afar. All voices are made here from noise and tones.

use sandbox_world::rng::Rng;
use serde::Serialize;

use super::STEPS_PER_S;

pub const AUDIO_RATE: u32 = 32_000;
const SPEED_OF_SOUND: f32 = 343.0;
const HEAD_R: f32 = 0.0875;
const VARIANTS: usize = 6;
/// A sound softer than this in the mix is not called heard.
const HEARD_LEVEL: f32 = 0.004;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SoundKind {
    Shot,
    Run,
    Walk,
    Reload,
    /// The pin of a grenade.
    Pin,
    Blast,
}

impl SoundKind {
    pub const ALL: [SoundKind; 6] = [SoundKind::Shot, SoundKind::Run, SoundKind::Walk, SoundKind::Reload, SoundKind::Pin, SoundKind::Blast];

    /// Loudness at the source, the distance at which half is left, and the distance beyond which it is dropped.
    fn carries(self) -> (f32, f32, f32) {
        match self {
            SoundKind::Shot => (0.9, 22.0, 450.0),
            SoundKind::Run => (0.22, 5.0, 56.0),
            SoundKind::Walk => (0.12, 4.0, 23.0),
            SoundKind::Reload => (0.16, 4.0, 25.0),
            SoundKind::Pin => (0.15, 4.0, 22.0),
            SoundKind::Blast => (1.4, 40.0, 450.0),
        }
    }
}

/// What really reached the ears, for scoring and teaching.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Heard {
    pub kind: SoundKind,
    /// The player's own sound.
    pub own: bool,
    /// Who made it.
    pub by: usize,
    /// Number of the sample at which it arrived.
    pub sample: u64,
    /// Radians to the right of straight ahead.
    pub bearing: f32,
    /// The same as a direction of the world, which a turn of the head does not change.
    pub world: f32,
    pub distance_m: f32,
    pub level: f32,
    pub behind_wall: bool,
}

#[derive(Clone, Debug)]
struct Made {
    kind: SoundKind,
    by: usize,
    at: [f32; 3],
    step: u64,
    voice: usize,
    /// Gain and delay in samples of the left and the right ear, and how dull, at the end of the last step.
    was: Option<([f32; 2], [f32; 2], f32)>,
    told: bool,
    wall: bool,
}

#[derive(Clone, Default)]
struct Voice {
    clear: Vec<f32>,
    dull: Vec<f32>,
}

#[derive(Clone)]
pub struct Mixer {
    voices: std::sync::Arc<Vec<Voice>>,
    made: Vec<Made>,
    pub heard: Vec<Heard>,
    rng: Rng,
    wind: [f32; 2],
    gust: f32,
}

impl Default for Mixer {
    fn default() -> Self {
        Mixer { voices: Default::default(), made: Vec::new(), heard: Vec::new(), rng: Rng::new(0), wind: [0.0; 2], gust: 0.0 }
    }
}

fn first_sample(step: u64) -> u64 {
    step * u64::from(AUDIO_RATE) / u64::from(STEPS_PER_S)
}

impl Mixer {
    pub fn new(seed: u64, family: u32) -> Self {
        let mut rng = Rng::new(0x766f_6963_6573 ^ u64::from(family) << 32);
        let voices = SoundKind::ALL.iter().flat_map(|k| (0..VARIANTS).map(move |_| *k)).map(|k| voice(k, family, &mut rng)).collect();
        Mixer { voices: std::sync::Arc::new(voices), rng: Rng::new(seed ^ 0x6561_7273), ..Mixer::default() }
    }

    /// Nobody listens.
    pub(super) fn forget(&mut self) {
        self.made.clear();
        self.heard.clear();
    }

    pub fn make(&mut self, kind: SoundKind, by: usize, at: [f32; 3], step: u64) {
        let which = SoundKind::ALL.iter().position(|k| *k == kind).unwrap_or(0) * VARIANTS + self.rng.below(VARIANTS as u32) as usize;
        self.made.push(Made { kind, by, at, step, voice: which, was: None, told: false, wall: false });
    }

    /// Adds the sound of step number `step` (from 1) to `out`, left and right in turn.
    pub fn step(&mut self, step: u64, ear: [f32; 3], yaw: f32, blocked: &dyn Fn([f32; 3]) -> bool, out: &mut Vec<i16>) {
        let (s0, s1) = (first_sample(step - 1), first_sample(step));
        let n = (s1 - s0) as usize;
        let mut mix = vec![[0.0f32; 2]; n];
        let (voices, heard) = (&self.voices, &mut self.heard);
        self.made.retain_mut(|m| {
            let (loud, half, reach) = m.kind.carries();
            let (dx, dy, dz) = (m.at[0] - ear[0], m.at[1] - ear[1], m.at[2] - ear[2]);
            let far = (dx * dx + dy * dy + dz * dz).sqrt();
            let voice = &voices[m.voice];
            let start = first_sample(m.step - 1) as f64;
            if far > reach || s0 as f64 > start + f64::from(reach / SPEED_OF_SOUND * AUDIO_RATE as f32) + voice.clear.len() as f64 {
                return false;
            }
            let own = m.by == 0;
            let bearing = if own { 0.0 } else { super::world::turn_between(yaw, dx.atan2(dz)) };
            if m.was.is_none() {
                m.wall = !own && blocked(m.at);
            }
            let side = if own { 0.0 } else { (bearing.sin() * dx.hypot(dz) / far.max(1e-3)).clamp(-1.0, 1.0) };
            let lag = HEAD_R / SPEED_OF_SOUND * (side.asin() + side) * AUDIO_RATE as f32;
            // The last fifth of the way it dies down, so that nothing stops at a line.
            let whole = loud * half / (half + far) * if m.wall { 0.55 } else { 1.0 } * ((reach - far) / (reach * 0.2)).clamp(0.0, 1.0);
            let delay = far / SPEED_OF_SOUND * AUDIO_RATE as f32 + 16.0;
            let gain = [whole * (1.0 - 0.6 * side.max(0.0)), whole * (1.0 - 0.6 * (-side).max(0.0))];
            let late = [delay + lag / 2.0, delay - lag / 2.0];
            let behind = if own { 0.0 } else { (-bearing.cos()).max(0.0) * 0.35 };
            let dull = (far / reach * 0.8 + behind + if m.wall { 0.5 } else { 0.0 }).min(1.0);
            let (g0, l0, d0) = m.was.replace((gain, late, dull)).unwrap_or((gain, late, dull));
            if !m.told && s1 as f64 >= start + f64::from(delay) {
                m.told = true;
                let level = whole * voice.clear.iter().fold(0.0f32, |a, v| a.max(v.abs()));
                if level > HEARD_LEVEL {
                    heard.push(Heard { kind: m.kind, own, by: m.by, sample: (start + f64::from(delay)) as u64, bearing, world: bearing + yaw, distance_m: far, level, behind_wall: m.wall });
                }
            }
            for (i, both) in mix.iter_mut().enumerate() {
                let part = i as f32 / n as f32;
                let dull = d0 + (dull - d0) * part;
                for ear in 0..2 {
                    let late = l0[ear] + (late[ear] - l0[ear]) * part;
                    let at = (s0 as f64 + i as f64 - start) as f32 - late;
                    if at >= 0.0 && (at as usize) + 1 < voice.clear.len() {
                        let (k, rest) = (at as usize, at.fract());
                        let take = |v: &[f32]| v[k] + (v[k + 1] - v[k]) * rest;
                        both[ear] += (g0[ear] + (gain[ear] - g0[ear]) * part) * (take(&voice.clear) * (1.0 - dull) + take(&voice.dull) * dull);
                    }
                }
            }
            true
        });
        // The wind, apart in each ear, so that silence is never exact.
        self.gust = (self.gust + self.rng.range_f32(-0.06, 0.06)).clamp(-0.5, 0.8);
        out.reserve(n * 2);
        for both in mix {
            for (ear, v) in both.into_iter().enumerate() {
                self.wind[ear] += (self.rng.range_f32(-1.0, 1.0) - self.wind[ear]) * 0.05;
                let v = v + self.wind[ear] * 0.012 * (1.0 + self.gust);
                out.push((v.tanh() * 32_000.0) as i16);
            }
        }
    }
}

fn low_pass(v: &[f32], hz: f32) -> Vec<f32> {
    let k = 1.0 - (-std::f32::consts::TAU * hz / AUDIO_RATE as f32).exp();
    let (mut a, mut b) = (0.0, 0.0);
    v.iter()
        .map(|x| {
            a += (x - a) * k;
            b += (a - b) * k;
            b
        })
        .collect()
}

fn voice(kind: SoundKind, family: u32, rng: &mut Rng) -> Voice {
    let other = family != 0;
    // The other family is lower and longer, with other mixtures: another recording of the same thing.
    let (deep, long) = if other { (rng.range_f32(0.62, 0.8), rng.range_f32(1.3, 1.6)) } else { (rng.range_f32(0.88, 1.15), rng.range_f32(0.85, 1.15)) };
    let secs = match kind {
        SoundKind::Shot => 0.9,
        SoundKind::Run | SoundKind::Walk => 0.16,
        SoundKind::Reload => 0.7,
        SoundKind::Pin => 0.3,
        SoundKind::Blast => 1.6,
    } * long;
    let n = (secs * AUDIO_RATE as f32) as usize;
    let noise: Vec<f32> = (0..n).map(|_| rng.range_f32(-1.0, 1.0)).collect();
    let clear: Vec<f32> = match kind {
        SoundKind::Shot => {
            let (body, tail) = (low_pass(&noise, 2600.0 * deep), low_pass(&noise, 700.0 * deep));
            let (crack, boom) = if other { (0.45, 0.9) } else { (0.8, 0.6) };
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32 / long;
                    let hz = (95.0 - 60.0 * t.min(0.5)) * deep;
                    crack * noise[i] * (-t / 0.005).exp() + 1.6 * body[i] * (-t / 0.045).exp() + boom * (std::f32::consts::TAU * hz * t).sin() * (-t / 0.09).exp() + 1.8 * tail[i] * (-t / 0.25).exp()
                })
                .collect()
        }
        SoundKind::Run | SoundKind::Walk => {
            let hard = if kind == SoundKind::Run { 1.0 } else { 0.7 };
            let (thud, grass) = (low_pass(&noise, 320.0 * deep * hard), low_pass(&noise, 2400.0 * deep));
            let toe = rng.range_f32(0.045, 0.07) * long;
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let hit = |at: f32, wide: f32| if t < at { 0.0 } else { ((t - at) / 0.003).min(1.0) * (-(t - at) / (wide * long)).exp() };
                    6.0 * thud[i] * (hit(0.0, 0.028) + 0.6 * hit(toe, 0.022)) + if other { 0.35 } else { 0.7 } * grass[i] * hit(0.0, 0.05)
                })
                .collect()
        }
        SoundKind::Pin => {
            // A thin ring of metal and the spring lever after it.
            let (hz, lever) = (rng.range_f32(4200.0, 5600.0) * deep, rng.range_f32(0.07, 0.11));
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let ring = ((std::f32::consts::TAU * hz * t).sin() + 0.5 * (std::f32::consts::TAU * hz * 1.51 * t).sin()) * (-t / 0.05).exp();
                    let click = if t < lever { 0.0 } else { noise[i] * (-(t - lever) / 0.006).exp() };
                    0.5 * ring + 0.8 * click
                })
                .collect()
        }
        SoundKind::Blast => {
            let (body, tail) = (low_pass(&noise, 900.0 * deep), low_pass(&noise, 240.0 * deep));
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32 / long;
                    2.4 * body[i] * (-t / 0.09).exp() + (std::f32::consts::TAU * (55.0 - 20.0 * t.min(1.0)) * deep * t).sin() * (-t / 0.2).exp() + 4.0 * tail[i] * (-t / 0.45).exp()
                })
                .collect()
        }
        SoundKind::Reload => {
            let clicks: Vec<(f32, f32)> = [0.02, 0.27, 0.52].iter().map(|at| (at * long + rng.range_f32(0.0, 0.04), rng.range_f32(1500.0, 3800.0) * deep)).collect();
            (0..n)
                .map(|i| {
                    let t = i as f32 / AUDIO_RATE as f32;
                    let ring = |&(at, hz): &(f32, f32)| if t < at { 0.0 } else { ((std::f32::consts::TAU * hz * (t - at)).sin() + 0.8 * noise[i]) * (-(t - at) / 0.012).exp() };
                    clicks.iter().map(ring).sum::<f32>() * 0.6
                })
                .collect()
        }
    };
    // The end fades, so that no voice stops with a click.
    let fade = (n / 10).max(1);
    let clear: Vec<f32> = clear.iter().enumerate().map(|(i, v)| v * ((n - i) as f32 / fade as f32).min(1.0)).collect();
    Voice { dull: low_pass(&clear, 420.0).iter().map(|v| v * 1.3).collect(), clear }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot_from(at: [f32; 3], wall: bool) -> (Vec<f32>, Vec<f32>, Vec<Heard>) {
        let mut m = Mixer::new(1, 0);
        m.make(SoundKind::Shot, 1, at, 1);
        let mut out = Vec::new();
        for step in 1..=30 {
            m.step(step, [0.0, 1.6, 0.0], 0.0, &|_| wall, &mut out);
        }
        assert_eq!(out.len(), 2 * AUDIO_RATE as usize);
        let ear = |e: usize| out.iter().skip(e).step_by(2).map(|v| f32::from(*v) / 32_768.0).collect::<Vec<_>>();
        (ear(0), ear(1), m.heard)
    }

    fn power(v: &[f32]) -> f32 {
        v.iter().map(|x| x * x).sum()
    }

    fn starts(v: &[f32]) -> usize {
        v.iter().position(|x| x.abs() > 0.05).expect("something sounds")
    }

    #[test]
    fn a_sound_on_the_right_is_louder_and_sooner_in_the_right_ear() {
        let (left, right, heard) = shot_from([20.0, 1.6, 0.0], false);
        assert!(power(&right) > 2.0 * power(&left));
        assert!(starts(&right) < starts(&left));
        assert!((heard[0].bearing - std::f32::consts::FRAC_PI_2).abs() < 1e-3);
        let (left, right, _) = shot_from([0.0, 1.6, 20.0], false);
        assert!((power(&right) / power(&left) - 1.0).abs() < 0.05);
    }

    #[test]
    fn a_far_sound_comes_later_and_softer_and_a_wall_dulls_it() {
        let (near, ..) = shot_from([0.0, 1.6, 10.0], false);
        let (far, _, heard) = shot_from([0.0, 1.6, 100.0], false);
        let late = starts(&far) as f32 - starts(&near) as f32;
        assert!((late / AUDIO_RATE as f32 - 90.0 / SPEED_OF_SOUND).abs() < 0.02, "{late}");
        assert!(power(&near) > 5.0 * power(&far));
        assert_eq!(heard.len(), 1);
        let (walled, ..) = shot_from([0.0, 1.6, 10.0], true);
        let edges = |v: &[f32]| v.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum::<f32>() / power(v);
        assert!(edges(&walled) < 0.5 * edges(&near));
    }
}
