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
    /// How many of the bushes have turned, 0 to 1.
    pub autumn: f32,
    /// By how much more of the day comes into rooms than a clear day gives.
    pub indoors: f32,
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
            autumn: 0.0,
            indoors: 1.0,
        }
    }

    /// The light of a match.
    pub(super) fn in_match(game: &super::Battle) -> Self {
        if game.config.misty { Style::misty(game.seed) } else { Style::of(game.seed, game.config.strange) }
    }

    /// A day late in the year behind mist: a pale warm sky, hardly any sun, ground and houses five times as dark as the sky (bodycam.rs sets the film for it), and woods
    /// that fade one row after another. Some days are greyer, some end in red.
    pub fn misty(seed: u64) -> Self {
        let was = Style::of(seed, false);
        let mut dice = Rng::new(seed ^ 0x6d69_7374);
        let (kind, round, high) = (dice.next_f32(), dice.range_f32(0.0, std::f32::consts::TAU), dice.range_f32(0.35, 0.7));
        let (sky, haze, sunlight) = if kind < 0.6 {
            ([[186.0, 170.0, 156.0], [216.0, 196.0, 176.0]], [196.0, 178.0, 160.0], [0.075, 0.062, 0.045])
        } else if kind < 0.85 {
            ([[172.0, 176.0, 178.0], [206.0, 206.0, 200.0]], [186.0, 187.0, 182.0], [0.05, 0.05, 0.047])
        } else {
            ([[166.0, 132.0, 122.0], [232.0, 168.0, 110.0]], [206.0, 156.0, 116.0], [0.24, 0.14, 0.07])
        };
        Style {
            sun: [high.cos() * round.sin(), high.sin(), high.cos() * round.cos()],
            sunlight, sky, haze,
            skylight: [0.60, 0.57, 0.53],
            half_gone_m: dice.range_f32(62.0, 125.0),
            leaf: [dice.range_f32(0.96, 1.12), dice.range_f32(0.84, 0.95), dice.range_f32(0.74, 0.88)],
            autumn: dice.range_f32(0.25, 0.5),
            // The film is set by the pale sky (bodycam.rs): without this the rooms come out black.
            indoors: 2.1,
            ..was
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
    fn a_misty_day_is_dark_below_and_light_above_and_has_no_hard_shadows() {
        for s in (0..100).map(Style::misty) {
            let (lit, shade) = (s.light([0.0, 1.0, 0.0], 1.0), s.light([0.0, 1.0, 0.0], 0.0));
            assert!((0..3).all(|k| lit[k] < shade[k] * 1.5 && shade[k] > 0.4 && shade[k] < 0.7), "{s:?}");
            assert!(s.half_gone_m < 130.0 && s.sky[1][0] > s.sky[1][2] && s.autumn > 0.2, "{s:?}");
        }
    }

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
