//! How the finished picture is graded: how dark its shadows, how full its colours, how sharp its grain. Set beside pictures of the game this is modelled on
//! ours were pale: on the ground the darkest and the lightest twentieth stood 76 and 159 apart from black where there it is 21 and 196, colours were half as
//! full, and points beside one another half as different (docs/battleground_graphics_gap.md of the benchmark repository). And no two players have it alike,
//! for each sets it to his taste: from grey and dark to more than full. So every match draws its own from between those, and the eye has to bear them all.

use rayon::prelude::*;
use sandbox_world::rng::Rng;

use super::night_sights::Coarse;
use super::view::FRAME_W;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    /// Above one: darker in the middle, the ends stay.
    pub darker: f32,
    pub contrast: f32,
    /// How much more a point differs from what is about it.
    pub crisp: f32,
    pub full: f32,
    pub tint: [f32; 3],
}

impl Grade {
    /// The one in the middle of them.
    pub const USUAL: Grade = Grade { darker: 1.12, contrast: 1.5, crisp: 1.3, full: 1.8, tint: [1.0; 3] };

    pub fn of(seed: u64) -> Grade {
        let mut dice = Rng::new(seed ^ 0x6772_6164);
        let warm = dice.range_f32(-0.05, 0.05);
        Grade { darker: dice.range_f32(1.0, 1.3), contrast: dice.range_f32(1.35, 1.7), crisp: dice.range_f32(0.9, 1.6), full: dice.range_f32(1.3, 2.2), tint: [1.0 + warm, 1.0, 1.0 - warm] }
    }

    pub fn on(&self, rgb: &mut [u8]) {
        self.on_all(rgb, None);
    }

    /// With more left of the shade on people, with `detailed`: a lens and an eye see into the shaded side of somebody, and a curve that is made for the
    /// whole of a picture makes him a black cut-out against light ground.
    pub(super) fn on_people(&self, rgb: &mut [u8], people: &(dyn Fn(usize, usize) -> bool + Sync)) {
        self.on_all(rgb, Some(people));
    }

    /// By day with `detailed`, for the whole picture. What is painted in detail has its light and shade already, and the curve above, made to give flat paint
    /// some, took both away again: dark metal in the shade went to black, whatever stood before the sky got a bright ring eight to twenty points wide, thin
    /// bright edges broke into white dots, and dry ground turned yellow. Here every match still has its own taste, but less than half as much of it; the
    /// dark end keeps two thirds of the light it had and more; a point is set off from what is about it only by little, however much they differ, so that no ring is
    /// seen; and what is full of colour already is made fuller by less.
    pub(super) fn on_detail(&self, rgb: &mut [u8]) {
        const W: usize = FRAME_W as usize;
        const MOST: f32 = 0.035;
        let (darker, contrast, crisp) = (1.0 + (self.darker - 1.0) * 0.35, 1.0 + (self.contrast - 1.0) * 0.45, self.crisp * 0.45);
        let fuller = (self.full - 1.0) * 0.45;
        let light: Vec<f32> = rgb.par_chunks_exact(3).map(|p| (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / (8.0 * 255.0)).collect();
        let about = Coarse::of(&light, |v| v);
        // The curve, which knows nothing of what is about a point.
        let bent: Vec<f32> = (0..=1020).map(|i| {
            let was = (i as f32 / 1020.0).powf(darker);
            let (line, least) = (0.46 + (was - 0.46) * contrast, was * 0.80);
            let near = (0.10 - (line - least).abs()).max(0.0) / 0.10;
            line.max(least) + near * near * 0.025
        }).collect();
        rgb.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| {
            for (x, p) in row.chunks_exact_mut(3).enumerate() {
                let was = light[y * W + x].max(0.004);
                let over = ((was - about.at(x, y)) / MOST).clamp(-3.0, 3.0);
                // Nearly the hyperbolic tangent, without asking for it half a million times.
                let over = MOST * over * (27.0 + over * over) / (27.0 + 9.0 * over * over);
                let much = bent[(was * 1020.0) as usize] + over * crisp;
                let much = if much > 0.80 { 1.0 - 0.20 * (-(much - 0.80) / 0.20).exp() } else { much.max(0.01) };
                let c: [f32; 3] = std::array::from_fn(|k| f32::from(p[k]) * much / was * self.tint[k]);
                let (most, least) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
                let has = (most - least) / most.max(1.0);
                let full = 1.0 + fuller * (has / 0.22).min(1.0) * (1.0 - 0.8 * ((has - 0.35) / 0.35).clamp(0.0, 1.0));
                let grey = much * 255.0;
                (0..3).for_each(|k| p[k] = (grey + (c[k] - grey) * full).clamp(0.0, 255.0) as u8);
            }
        });
    }

    fn on_all(&self, rgb: &mut [u8], people: Option<&(dyn Fn(usize, usize) -> bool + Sync)>) {
        const W: usize = FRAME_W as usize;
        let light: Vec<f32> = rgb.par_chunks_exact(3).map(|p| (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / (8.0 * 255.0)).collect();
        let about = Coarse::of(&light, |v| v);
        let bent: Vec<f32> = (0..=255).map(|i| (i as f32 / 255.0).powf(self.darker)).collect();
        rgb.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| {
            for (x, p) in row.chunks_exact_mut(3).enumerate() {
                let was = light[y * W + x].max(0.004);
                let mid = bent[(was * 255.0) as usize];
                let over = was - about.at(x, y);
                let much = match people {
                    Some(people) if mid < 0.46 && people(x, y) => 0.46 + (mid - 0.46) * (1.0 + (self.contrast - 1.0) * 0.30) + over * if over < 0.0 { 0.22 * self.crisp } else { self.crisp },
                    _ => 0.46 + (mid - 0.46) * self.contrast + over * self.crisp,
                };
                // Black and white are reached softly: dark clothes keep their folds, and clouds their shape.
                let much = if much < 0.2 { 0.2 * (much / 0.2 - 1.0).exp() } else if much > 0.86 { 1.0 - 0.14 * (-(much - 0.86) / 0.14).exp() } else { much };
                let times = much / was;
                // Skies and walls, which are nearly grey, are made fuller by less: else a white cloud turns blue.
                let c: [f32; 3] = std::array::from_fn(|k| f32::from(p[k]) * times * self.tint[k]);
                let (most, least) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
                let has = (most - least) / most.max(1.0);
                let full = 1.0 + (self.full - 1.0) * (has / 0.22).min(1.0);
                let grey = much * 255.0;
                (0..3).for_each(|k| p[k] = (grey + (c[k] - grey) * full).clamp(0.0, 255.0) as u8);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn spread(rgb: &[u8]) -> (f32, f32, f32) {
        let from = 330 * FRAME_W as usize * 3;
        let near = &rgb[from..from + 160 * FRAME_W as usize * 3];
        let mut light: Vec<f32> = near.chunks_exact(3).map(|p| (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / 8.0).collect();
        light.sort_by(f32::total_cmp);
        let full = near.chunks_exact(3).map(|p| { let (a, b) = (*p.iter().max().unwrap(), *p.iter().min().unwrap()); f32::from(a - b) / f32::from(a.max(1)) }).sum::<f32>() / (near.len() / 3) as f32;
        (light[light.len() / 20], light[light.len() * 19 / 20], full)
    }

    #[test]
    fn it_has_darker_shadows_and_fuller_colours_and_every_match_its_own() {
        let game = |graded: bool| { let mut b = Battle::new(7001, BattleConfig { bots: 2, graded, ..BattleConfig::official_close() }); b.air = None; b.set_down(400.0, 400.0, 0.3); b.clear_frame().rgb };
        let ((dark, light, full), (dark_was, light_was, full_was)) = (spread(&game(true)), spread(&game(false)));
        assert!(light - dark > (light_was - dark_was) * 1.15 && dark < dark_was && full > full_was * 1.1, "{dark} {light} {full}, was {dark_was} {light_was} {full_was}");
        assert!(Grade::of(1) != Grade::of(2) && Grade::of(1) == Grade::of(1));
    }

    /// A dark thing with a little form before a light wall: with the curve for what is painted in detail its form is still there, and no ring stands about it.
    #[test]
    fn in_detail_what_is_dark_keeps_its_form_and_nothing_gets_a_ring() {
        let (w, h) = (FRAME_W as usize, super::super::view::FRAME_H as usize);
        let inside = |x: usize, y: usize| (400..600).contains(&x) && (200..400).contains(&y);
        let made = |how: &dyn Fn(&Grade, &mut [u8])| {
            let mut all = Vec::new();
            for seed in 0..12 {
                let mut rgb: Vec<u8> = (0..w * h).flat_map(|i| { let (x, y) = (i % w, i / w); [if inside(x, y) { if x / 20 % 2 == 0 { 34 } else { 46 } } else { 176 }; 3] }).collect();
                how(&Grade::of(seed), &mut rgb);
                let at = |x: usize, y: usize| f32::from(rgb[(y * w + x) * 3 + 1]);
                all.push((at(510, 300), at(530, 300), at(396, 300) - at(100, 300)));
            }
            let n = all.len() as f32;
            all.iter().fold((0.0, 0.0, 0.0), |s, a| (s.0 + a.0 / n, s.1 + a.1 / n, s.2 + a.2 / n))
        };
        let (one, two, ring) = made(&|g, rgb| g.on_detail(rgb));
        let (_, _, ring_was) = made(&|g, rgb| g.on(rgb));
        assert!(one.min(two) > 21.0 && (one - two).abs() > 7.0, "{one} and {two}");
        assert!(ring < 7.0 && ring_was > 2.0 * ring, "a ring of {ring}, was {ring_was}");
    }
}
