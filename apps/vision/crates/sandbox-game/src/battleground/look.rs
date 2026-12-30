//! The light and the colours a match is painted in, with `close`. The eye that is taught on our island has to know people and houses, not our
//! paint: so every match has a sun, a haze and tints of its own, drawn from its seed. Nothing here is measured from another game or taken from it.

use sandbox_world::rng::Rng;

/// The paint of one match.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub seed: u64,
    /// Towards the sun, one long.
    pub sun: [f32; 3],
    /// What the sun adds to what it falls on, and what the sky gives everywhere: a white wall in full sun comes to about 1 in every colour.
    pub sunlight: [f32; 3],
    pub skylight: [f32; 3],
    /// The sky above and at the horizon.
    pub sky: [[f32; 3]; 2],
    /// The colour far things fade into, and after how many metres they are half gone.
    pub haze: [f32; 3],
    pub half_gone_m: f32,
    /// What the green of this match is multiplied by.
    pub leaf: [f32; 3],
    /// 0 to 1: how old and dirty walls are.
    pub worn: f32,
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t)
}

impl Style {
    /// `strange`: outside of what [`Style::of`] draws otherwise: a low red sun, a grey day, thick haze, or brown leaves.
    pub fn of(seed: u64, strange: bool) -> Self {
        let mut dice = Rng::new(seed ^ 0x6c69_6768_74);
        let (round, high) = (dice.range_f32(0.0, std::f32::consts::TAU), if strange { dice.range_f32(0.2, 0.45) } else { dice.range_f32(0.6, 1.25) });
        // How low the sun is, how grey the day.
        let (low, grey) = ((1.25 - high) / 0.65, if strange { dice.range_f32(0.55, 1.0) } else { dice.range_f32(0.0, 0.4) });
        let sunlight = mix([0.70, 0.66, 0.58], [0.72, 0.52, 0.34], low.clamp(0.0, 1.0) * if strange { 1.0 } else { 0.4 }).map(|v| v * (1.0 - 0.75 * grey));
        let skylight = mix([0.32, 0.37, 0.46], [0.56, 0.58, 0.62], grey);
        let tint = |dice: &mut Rng, by: f32| dice.range_f32(1.0 - by, 1.0 + by);
        let by = if strange { 0.3 } else { 0.12 };
        let leaf = if strange { [tint(&mut dice, by) + 0.35, tint(&mut dice, by) - 0.05, tint(&mut dice, by) - 0.1] } else { [tint(&mut dice, by), tint(&mut dice, by * 0.7), tint(&mut dice, by)] };
        let sky = [mix([84.0, 134.0, 200.0], [160.0, 168.0, 178.0], grey), mix([178.0, 204.0, 224.0], [196.0, 200.0, 204.0], grey)];
        Style {
            seed,
            sun: [high.cos() * round.sin(), high.sin(), high.cos() * round.cos()],
            sunlight,
            skylight,
            sky,
            haze: mix(sky[1], [214.0, 206.0, 190.0], 0.25 * low.clamp(0.0, 1.0)),
            half_gone_m: if strange { dice.range_f32(110.0, 220.0) } else { dice.range_f32(330.0, 700.0) },
            leaf,
            worn: dice.next_f32(),
        }
    }

    /// What a colour is multiplied by on a side that looks along `normal` (one long). `open`: 0 in the shadow of something, 1 in the sun.
    pub fn light(&self, normal: [f32; 3], open: f32) -> [f32; 3] {
        let falls = (0..3).map(|k| self.sun[k] * normal[k]).sum::<f32>().max(0.0) * open;
        // More of the sky reaches what looks up.
        let above = 0.72 + 0.28 * normal[1];
        [0, 1, 2].map(|k| self.skylight[k] * above + self.sunlight[k] * falls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_match_has_its_own_light_and_nothing_is_black_or_burnt() {
        for strange in [false, true] {
            let all: Vec<Style> = (0..200).map(|seed| Style::of(seed, strange)).collect();
            for s in &all {
                assert!((s.sun.iter().map(|v| v * v).sum::<f32>() - 1.0).abs() < 1e-3);
                let (full, none) = (s.light(s.sun, 1.0), s.light([0.0, -1.0, 0.0], 0.0));
                assert!(full.iter().all(|v| (0.5..1.35).contains(v)), "{full:?}");
                assert!(none.iter().all(|v| *v > 0.12), "{none:?}");
            }
            assert!(all.windows(2).all(|p| p[0].sun != p[1].sun));
        }
        assert_eq!(Style::of(4, false).sun, Style::of(4, false).sun);
        // What it is asked in was never taught.
        let hazes = |strange: bool| (0..200).map(move |seed| Style::of(seed, strange).half_gone_m);
        assert!(hazes(true).fold(0.0, f32::max) < hazes(false).fold(f32::INFINITY, f32::min));
    }
}
