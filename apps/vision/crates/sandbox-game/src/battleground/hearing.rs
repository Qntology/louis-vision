//! What a listener makes of single sounds over time. One look of a still head cannot tell front from back: both ears get
//! the same. So every piece says how likely each direction is, the directions are kept in the world, and a turn of the
//! head lets the wrong half die out. And whoever shoots is counted: after thirty rounds he has to load.

use std::f32::consts::{PI, TAU};

use super::sound::AUDIO_RATE;
use super::world::turn_between;

/// Directions round about, from behind over the left, the front and the right.
pub const WAYS_ROUND: usize = 36;
const STEPS_PER_S: f32 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoiseKind {
    Shot,
    Steps,
    Reload,
    Pin,
}

impl NoiseKind {
    pub const ALL: [NoiseKind; 4] = [NoiseKind::Shot, NoiseKind::Steps, NoiseKind::Reload, NoiseKind::Pin];
}

/// One foreign sound in a piece heard with a still head.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Noise {
    pub kind: NoiseKind,
    /// 0 to 1: that it was there at all.
    pub sure: f32,
    /// Logarithms of the chance of every direction, seen from the head.
    pub chances: [f32; WAYS_ROUND],
    pub metres: f32,
}

pub fn middle_of(i: usize) -> f32 {
    (i as f32 + 0.5) * TAU / WAYS_ROUND as f32 - PI
}

impl Noise {
    /// Somebody who knows says where it was.
    pub fn known(kind: NoiseKind, right: f32, metres: f32) -> Self {
        let chances = std::array::from_fn(|i| -(turn_between(right, middle_of(i)) / 0.1).powi(2) / 2.0);
        Noise { kind, sure: 1.0, chances, metres }
    }
}

/// Where a kind of sound is believed to come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Belief {
    /// Direction in the world.
    pub at: f32,
    /// Share of the chances within 25 degrees of it: a half when front and back are open, near one when it is known.
    pub sure: f32,
    pub metres: f32,
    /// Seconds since the last such sound.
    pub age: f32,
}

#[derive(Clone, Copy, Debug)]
struct Trace {
    chances: [f32; WAYS_ROUND],
    metres: f32,
    step: u64,
}

#[derive(Clone, Debug, Default)]
pub struct SoundMap {
    traces: [Option<Trace>; NoiseKind::ALL.len()],
}

impl SoundMap {
    /// `yaw`: where the head looked while it was heard, `step`: when.
    pub fn add(&mut self, noise: &Noise, yaw: f32, step: u64) {
        let slot = &mut self.traces[NoiseKind::ALL.iter().position(|k| *k == noise.kind).unwrap_or(0)];
        let turned = |i: usize| {
            // The direction of the world as the head had it, between two of its own directions.
            let at = (turn_between(yaw, middle_of(i)) + PI) / TAU * WAYS_ROUND as f32 - 0.5;
            let (low, rest) = (at.floor(), at - at.floor());
            let of = |k: f32| noise.chances[(k as i32).rem_euclid(WAYS_ROUND as i32) as usize];
            of(low) * (1.0 - rest) + of(low + 1.0) * rest
        };
        let old = slot.filter(|t| step.saturating_sub(t.step) < 240);
        // Somebody much nearer or farther is somebody else.
        let old = old.filter(|t| (t.metres.max(1.0) / noise.metres.max(1.0)).ln().abs() < 1.1);
        let fades = old.map_or(0.0, |t| (-((step - t.step) as f32) / STEPS_PER_S / 2.5).exp());
        let chances = std::array::from_fn(|i| old.map_or(0.0, |t| t.chances[i]) * fades + turned(i) * noise.sure);
        let metres = old.map_or(noise.metres, |t| (t.metres * noise.metres).sqrt());
        *slot = Some(Trace { chances, metres, step });
    }

    pub fn belief(&self, kind: NoiseKind, now: u64) -> Option<Belief> {
        let trace = self.traces[NoiseKind::ALL.iter().position(|k| *k == kind)?]?;
        let top = trace.chances.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let chances = trace.chances.map(|c| (c - top).exp());
        let all: f32 = chances.iter().sum();
        let best = (0..WAYS_ROUND).max_by(|a, b| chances[*a].total_cmp(&chances[*b]))?;
        let near = |i: usize| turn_between(middle_of(best), middle_of(i)).abs() < 0.45;
        let (mut x, mut y, mut sure) = (0.0, 0.0, 0.0);
        for i in (0..WAYS_ROUND).filter(|i| near(*i)) {
            sure += chances[i] / all;
            x += chances[i] * middle_of(i).sin();
            y += chances[i] * middle_of(i).cos();
        }
        Some(Belief { at: x.atan2(y), sure, metres: trace.metres, age: now.saturating_sub(trace.step) as f32 / STEPS_PER_S })
    }

    pub fn forget(&mut self, kind: NoiseKind) {
        if let Some(i) = NoiseKind::ALL.iter().position(|k| *k == kind) {
            self.traces[i] = None;
        }
    }
}

/// Stretches of an act in which the head was still, as `(first step, steps, turn still to come)`; at most a second each.
pub fn held(turns: &[f32]) -> Vec<(usize, usize, f32)> {
    let end = turns.last().copied().unwrap_or(0.0);
    let (mut out, mut from) = (Vec::new(), 0);
    for i in 1..=turns.len() {
        if i == turns.len() || (turns[i] - turns[i - 1]).abs() > 0.02 || i - from == 30 {
            if i - from >= 9 {
                out.push((from, i - from, end - turns[from]));
            }
            from = i;
        }
    }
    out
}

/// Rounds that somebody near has fired since he last loaded, as far as they can be heard.
#[derive(Clone, Debug, Default)]
pub struct Rounds {
    pub fired: u32,
    last: u64,
    loud: Vec<f32>,
    low: f32,
}

const HOP: usize = AUDIO_RATE as usize / 200;

impl Rounds {
    /// Jumps of the loudness above the lower voices: every shot begins with one.
    pub fn listen(&mut self, audio: &[i16], first_step: u64) {
        let begun = self.loud.len();
        for piece in audio.chunks_exact(HOP * 2) {
            let mut power = 0.0f32;
            for both in piece.chunks_exact(2) {
                let x = (f32::from(both[0]) + f32::from(both[1])) / 65_536.0;
                self.low += (x - self.low) * 0.26; // about 1.5 kHz
                power += (x - self.low).powi(2);
            }
            self.loud.push((power / HOP as f32 + 1e-9).ln());
        }
        let keep = 400;
        let cut = self.loud.len().saturating_sub(keep.max(self.loud.len() - begun + 4));
        let (begun, loud) = (begun - cut.min(begun), &self.loud[cut..]);
        let mut sorted = loud.to_vec();
        sorted.sort_by(f32::total_cmp);
        let top = sorted.get(sorted.len() * 98 / 100).copied().unwrap_or(f32::NEG_INFINITY);
        let mut i = begun.max(3);
        while i < loud.len() {
            let before = loud[i - 3].min(loud[i - 2]).min(loud[i - 1]);
            let here = loud[i..loud.len().min(i + 3)].iter().copied().fold(f32::NEG_INFINITY, f32::max);
            if loud[i] - before > 0.9 && here > top - 2.5 && here > -13.0 {
                let step = first_step + ((i - begun) * 30 / 200) as u64;
                if step.saturating_sub(self.last) > 62 {
                    self.fired = 0; // so long a rest is long enough to load
                }
                self.fired += 1;
                self.last = step;
                i += 14;
            } else {
                i += 1;
            }
        }
        self.loud.drain(..cut);
    }

    /// He has fired what a magazine holds, or nearly, and is silent since a moment.
    pub fn is_empty(&self, now: u64) -> bool {
        self.fired >= 26 && (5..62).contains(&now.saturating_sub(self.last))
    }

    pub fn loaded(&mut self) {
        self.fired = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::super::sound::{Mixer, SoundKind};
    use super::*;

    /// As a still head hears it: the direction and its mirror are equally likely.
    fn mirrored(right: f32) -> Noise {
        let (a, b) = (Noise::known(NoiseKind::Shot, right, 60.0), Noise::known(NoiseKind::Shot, PI - right, 60.0));
        Noise { chances: std::array::from_fn(|i| (a.chances[i].exp() + b.chances[i].exp() + 1e-4).ln()), ..a }
    }

    #[test]
    fn a_turn_of_the_head_tells_front_from_back() {
        for truth in [0.3f32, 1.2, 2.4, -0.7, -2.0, 3.0] {
            let mut still = SoundMap::default();
            let mut turning = SoundMap::default();
            for (n, yaw) in [0.0, 0.7, -0.7].into_iter().enumerate() {
                still.add(&mirrored(truth), 0.0, 30 * n as u64);
                turning.add(&mirrored(turn_between(yaw, truth)), yaw, 30 * n as u64);
            }
            assert!(still.belief(NoiseKind::Shot, 90).unwrap().sure < 0.75 || (truth.abs() - PI / 2.0).abs() < 0.4);
            let belief = turning.belief(NoiseKind::Shot, 90).unwrap();
            assert!(turn_between(belief.at, truth).abs() < 0.15 && belief.sure > 0.9, "{truth}: {belief:?}");
        }
    }

    #[test]
    fn only_pieces_with_a_still_head_are_used_for_directions() {
        let mut turns = vec![0.0; 20];
        turns.extend([0.3, 0.6, 0.9]);
        turns.extend(vec![0.9; 40]);
        let held = held(&turns);
        assert_eq!(held.iter().map(|h| (h.0, h.1)).collect::<Vec<_>>(), [(0, 20), (22, 30), (52, 11)]);
        assert!((held[0].2 - 0.9).abs() < 1e-6 && held[1].2.abs() < 1e-6);
    }

    #[test]
    fn a_magazine_is_counted_by_ear_and_a_long_rest_begins_a_new_one() {
        for far in [12.0f32, 40.0, 90.0] {
            let mut mixer = Mixer::new(5, 0);
            let mut rounds = Rounds::default();
            let mut fired = 0;
            for piece in 0..5u64 {
                let mut audio = Vec::new();
                for step in piece * 30 + 1..=piece * 30 + 30 {
                    if step < 130 && step % 3 == 0 && step / 20 % 3 != 2 {
                        mixer.make(SoundKind::Shot, 1, [far, 1.5, 0.0], step);
                        fired += 1;
                    }
                    mixer.step(step, [0.0, 1.6, 0.0], 0.0, &|_| false, &mut audio);
                }
                rounds.listen(&audio, piece * 30);
            }
            assert!(rounds.fired.abs_diff(fired) <= 3, "{far} m: heard {} of {fired}", rounds.fired);
            assert!(rounds.is_empty(150), "{far} m");
            assert!(!rounds.is_empty(260));
        }
    }
}
