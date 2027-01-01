//! The eyes of the battle player: the first layers of EmbeddingGemma 2 give a vector for every patch of the picture, and
//! a small reader taught on our own island says on which patches people and things are, and how far each way is open.

use std::path::Path;

use anyhow::{Context, Result};
use candle_core::{DType, Device, Tensor};
use candle_nn::{Conv2d, Conv2dConfig, Linear, Module, VarBuilder};
use lv_core::gemma_vision::{preprocess_dense, RgbImage, VisionTower};

use super::ears::Ears;
use super::hearing::{Noise, NoiseKind};
use super::onsets::Onsets;
use super::quick_eye::QuickEye;
use super::second_look::{self, SecondLook};
use super::view::{under_map, under_signs, MODE_AT};
use super::senses::{turn_to_pixel, Drawn, Look, Senses, Sight, SightKind, WAYS, WAY_M};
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

/// Layers of the picture tower the reader was taught on.
pub const LAYERS: usize = 8;
const OWN_READER: &[u8] = include_bytes!("../../assets/battle_reader.safetensors");

/// What the reader says of one picture, before anything is chosen.
pub(super) struct Said {
    /// For people and for things: how sure, and where in the patch, from its middle in patches.
    pub sure: [Vec<f32>; 2],
    pub aside: Vec<f32>,
    pub down: Vec<f32>,
    pub ways: Vec<f32>,
}

struct Reader {
    narrow: Conv2d,
    around: Conv2d,
    out: Conv2d,
    column: Conv2d,
    way: [Linear; 2],
    /// Above these a patch counts, for people and for things.
    limits: [f32; 2],
}

impl Reader {
    fn load(bytes: &[u8]) -> Result<Self> {
        let raw = candle_core::safetensors::load_buffer(bytes, &Device::Cpu)?;
        let limits = raw.get("limits").context("the reader has no limits")?.to_dtype(DType::F32)?.to_vec1::<f32>()?;
        let vb = VarBuilder::from_tensors(raw, DType::F32, &Device::Cpu);
        let conv = |name: &str, i: usize, o: usize, k: usize| candle_nn::conv2d(i, o, k, Conv2dConfig { padding: k / 2, ..Default::default() }, vb.pp(name));
        let wide = vb.get_unchecked("narrow.weight")?.dim(0)?;
        let thin = vb.get_unchecked("column.weight")?.dim(0)?;
        let hidden = vb.get_unchecked("way0.weight")?.dim(0)?;
        let each = COLS / WAYS;
        Ok(Reader {
            narrow: conv("narrow", WIDE, wide, 1)?,
            around: conv("around", wide, wide, 3)?,
            out: conv("out", wide, 4, 1)?,
            column: conv("column", wide, thin, 1)?,
            way: [candle_nn::linear(thin * ROWS * each * 3, hidden, vb.pp("way0"))?, candle_nn::linear(hidden, 1, vb.pp("way1"))?],
            limits: [limits[0], limits[1]],
        })
    }

    fn said_and_ways(&self, vectors: Vec<f32>) -> Result<Said> {
        let x = Tensor::from_vec(vectors, (1, ROWS, COLS, WIDE), &Device::Cpu)?.permute((0, 3, 1, 2))?.contiguous()?;
        let x = (x * (WIDE as f64).sqrt())?;
        let h = self.narrow.forward(&x)?.gelu_erf()?;
        let h = (&h + self.around.forward(&h)?.gelu_erf()?)?;
        let out = self.out.forward(&h)?.squeeze(0)?;
        let row = |i: usize| -> Result<Vec<f32>> { Ok(out.get(i)?.flatten_all()?.to_vec1::<f32>()?) };
        // Every way looks at its own upright strip of the picture and the strips beside it.
        let each = COLS / WAYS;
        let c = self.column.forward(&h)?.gelu_erf()?.pad_with_zeros(3, each, each)?;
        let strips = (0..WAYS).map(|i| c.narrow(3, i * each, each * 3)?.flatten_from(1)).collect::<candle_core::Result<Vec<_>>>()?;
        let ways = self.way[1].forward(&self.way[0].forward(&Tensor::cat(&strips, 0)?)?.gelu_erf()?)?;
        let ways = ways.flatten_all()?.to_vec1::<f32>()?.into_iter().map(|v| WAY_M / (1.0 + (-v).exp())).collect();
        Ok(Said { sure: [row(0)?, row(1)?], aside: row(2)?, down: row(3)?, ways })
    }
}

/// So much less sure it may be of somebody whom the ear has heard there.
const WITH_A_SOUND: f32 = 0.85;

enum Eyes {
    /// Looks at the picture itself: a few steps of the game sooner, and needs no other model. One for every way of
    /// drawing, and which of them looks now.
    Quick(Box<[QuickEye; 3]>, Drawn),
    /// The reader over the first layers of EmbeddingGemma 2, the eyes until 2026-12-28. Kept to measure against.
    Patient(Box<VisionTower>, Reader),
}

/// Eyes and ears that were taught on our own island.
pub struct Learned {
    eyes: Eyes,
    /// Looks again at the places where the quick eye may have seen somebody, in the pictures of `close`.
    second: Option<SecondLook>,
    /// Hears loading and pins.
    ears: Ears,
    /// Hears everybody who shoots or walks, each by himself.
    onsets: Onsets,
    /// The same for the field, where every floor has a voice, and whether it plays there.
    treads: (Onsets, bool),
}

impl Learned {
    /// The player's eyes and ears. They are inside the program.
    pub fn own(device: &Device) -> Result<Self> {
        let second = if super::survivor::on_trial("looks-once") { None } else { Some(SecondLook::own(device)?) };
        Ok(Learned { eyes: Eyes::Quick(Box::new([QuickEye::own(device, Drawn::Flat)?, QuickEye::own(device, Drawn::Close)?, QuickEye::own(device, Drawn::Graded)?]), Drawn::Flat), second, ears: Ears::own()?, onsets: Onsets::own()?, treads: (Onsets::field()?, false) })
    }

    /// `gemma`: the folder of `embeddinggemma-2`.
    pub fn patient(gemma: &Path, device: &Device) -> Result<Self> {
        // Another reader than its own, to set two beside each other before one goes into the program.
        let reader = match std::env::var_os("BATTLE_READER") {
            Some(file) => {
                eprintln!("[BATTLE READER] not its own: {}", file.to_string_lossy());
                Reader::load(&std::fs::read(file)?)?
            }
            None => Reader::load(OWN_READER)?,
        };
        Ok(Learned { eyes: Eyes::Patient(Box::new(tower(gemma, LAYERS, device)?), reader), second: None, ears: Ears::own()?, onsets: Onsets::own()?, treads: (Onsets::field()?, false) })
    }

    /// The same without making a dark picture lighter first.
    #[cfg(test)]
    pub(super) fn look_as_it_is(&self, frame: &GameFrame) -> Look {
        self.look_by(frame, frame)
    }

    /// `lit`: the same picture for the eye. What is written on it is asked of the picture as it came: lifted, the dark plate behind the signs is none any more.
    fn look_by(&self, frame: &GameFrame, lit: &GameFrame) -> Look {
        self.people_and_things(frame, lit).unwrap_or_else(|e| {
            eprintln!("[ISLAND EYES] the picture could not be read: {e:#}");
            Look::default()
        })
    }

    /// How sure it is, as it counts inside, that somebody is at this place of the picture or in a patch beside it: to weigh two pictures of one look.
    pub fn sureness_at(&self, frame: &GameFrame, x: f32, y: f32) -> Option<f32> {
        let (said, _) = self.say(&super::lifts::lifted(frame)).ok()?;
        let (col, row) = ((x / PATCH as f32).floor() as i32, (y / PATCH as f32).floor() as i32 - SKY_ROWS as i32);
        (-1..=1).flat_map(|a| (-1..=1).map(move |b| (row + a, col + b))).filter(|(r, c)| (0..ROWS as i32).contains(r) && (0..COLS as i32).contains(c)).map(|(r, c)| said.sure[0][r as usize * COLS + c as usize]).max_by(f32::total_cmp)
    }

    /// What it says of the picture, and the limits above which a patch counts.
    fn say(&self, frame: &GameFrame) -> Result<(Said, [f32; 2])> {
        Ok(match &self.eyes {
            Eyes::Quick(eyes, now) => (eyes[*now as usize].say(frame)?, eyes[*now as usize].limits),
            Eyes::Patient(tower, reader) => (reader.said_and_ways(patch_vectors(tower, frame)?)?, reader.limits),
        })
    }

    fn people_and_things(&self, frame: &GameFrame, lit: &GameFrame) -> Result<Look> {
        let (said, limits) = self.say(lit)?;
        let mut sights = Vec::new();
        let near = |at: [u8; 3], ink: u8, wide: u8| at.iter().all(|c| c.abs_diff(ink) < wide);
        let marks = near(frame.pixel(MODE_AT.0 as u32 + 3, MODE_AT.1 as u32 + 3), 255, 60) && near(frame.pixel(MODE_AT.0 as u32 - 2, MODE_AT.1 as u32 - 2), 30, 60);
        let place = |i: usize| (((i % COLS) as f32 + 0.5 + said.aside[i]) * PATCH as f32, ((i / COLS + SKY_ROWS) as f32 + 0.5 + said.down[i]) * PATCH as f32);
        let people = match self.second.as_ref().filter(|_| matches!(self.eyes, Eyes::Quick(_, Drawn::Close))) {
            Some(second) => {
                let mut named = peaks(&said.sure[0], second_look::NAMES);
                named.sort_by(|a, b| said.sure[0][*b].total_cmp(&said.sure[0][*a]));
                named.truncate(second_look::MOST);
                second.people(lit, &named.into_iter().map(|i| (place(i), said.sure[0][i])).collect::<Vec<_>>())?
            }
            // What is a little under the limit is nobody by itself. With a sound from there it is: of people in the dark the eye alone finds 53 of a hundred, and
            // with the ear 67, while of a hundred places where nobody is it then takes 6 for somebody (192 pictures at dusk and at night, 2027-01-01).
            None => {
                let less = if matches!(self.eyes, Eyes::Quick(_, Drawn::Graded)) { WITH_A_SOUND } else { 0.0 };
                peaks(&said.sure[0], limits[0] - less).into_iter().map(|i| (place(i), said.sure[0][i] > limits[0])).collect()
            }
        };
        let things: Vec<_> = peaks(&said.sure[1], limits[1]).into_iter().map(|i| (place(i), true)).collect();
        let mut maybe = Vec::new();
        for (kind, places) in [(SightKind::Person, people), (SightKind::Thing, things)] {
            for ((x, y), sure) in places {
                if under_map(x, y) || marks && kind == SightKind::Thing && under_signs(x, y) {
                    continue;
                }
                let (right, up) = turn_to_pixel(x, y, 0.0);
                if sure { &mut sights } else { &mut maybe }.push(Sight { kind, right, up });
            }
        }
        Ok(Look { sights, ways: said.ways, maybe })
    }
}

/// Patches above the limit that are surer than all patches around them.
fn peaks(sure: &[f32], limit: f32) -> Vec<usize> {
    let around = |i: usize| {
        let (row, col) = ((i / COLS) as i32, (i % COLS) as i32);
        (-1..=1).flat_map(move |a| (-1..=1).map(move |b| (row + a, col + b))).filter(|(a, b)| *a >= 0 && *b >= 0 && *a < ROWS as i32 && *b < COLS as i32).map(|(a, b)| a as usize * COLS + b as usize)
    };
    (0..sure.len()).filter(|&i| sure[i] > limit && around(i).all(|j| j == i || sure[j] < sure[i] || (sure[j] == sure[i] && j > i))).collect()
}

impl Senses for Learned {
    fn name(&self) -> &str {
        "learned"
    }

    fn painted(&mut self, drawn: Drawn) {
        self.treads.1 = drawn == Drawn::Graded && !super::survivor::on_trial("old-ears");
        if let Eyes::Quick(_, now) = &mut self.eyes {
            // To set the eye for graded pictures beside the one of before, second look and lifting with it.
            *now = if drawn == Drawn::Graded && super::survivor::on_trial("old-eye") { Drawn::Close } else { drawn };
        }
    }

    fn look_at_picture(&mut self, frame: &GameFrame) -> Look {
        self.look_by(frame, &super::lifts::lifted(frame))
    }

    fn listen_to_piece(&mut self, audio: &[i16]) -> Vec<Noise> {
        let both = || -> Result<Vec<Noise>> {
            let mut noises = if self.treads.1 { &self.treads.0 } else { &self.onsets }.hear_piece(audio)?;
            noises.extend(self.ears.hear_piece(audio)?.into_iter().filter(|n| matches!(n.kind, NoiseKind::Reload | NoiseKind::Pin)));
            Ok(noises)
        };
        both().unwrap_or_else(|e| {
            eprintln!("[BATTLE EARS] the sound could not be read: {e:#}");
            Vec::new()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mark_on_the_small_map_is_nobody() {
        // It shot at its own mark, and told everybody where it stood: 536 shots in six matches, 16 hits.
        let mut eyes = Learned::own(&Device::Cpu).unwrap();
        for seed in 0..12 {
            let mut game = super::super::Battle::new(seed, super::super::BattleConfig { bots: 1, ..Default::default() });
            game.fighters[1].alive = false;
            game.fighters[0].yaw = seed as f32;
            let look = eyes.look_at_picture(&game.frame());
            let there = look.sights.iter().filter(|s| s.kind == SightKind::Person && s.right > 0.4 && s.up < -0.2).count();
            assert_eq!(there, 0, "seed {seed}: {look:?}");
        }
    }

    #[test]
    fn the_signs_of_its_own_screen_are_nothing_to_pick_up() {
        // The three white marks of the firing mode were a thing 3.7 m away in 84 of 480 pictures, and a thing comes before healing and the zone.
        let mut eyes = Learned::own(&Device::Cpu).unwrap();
        let mut found = Vec::new();
        // In the dark the picture is lifted for its eye, and the dark plate behind the marks with it.
        for (seed, dark) in (0..24).flat_map(|s| [(s, 0.0), (s, 0.9)]) {
            let mut game = super::super::Battle::new(seed, super::super::BattleConfig { bots: 1, streamed: true, dark, ..super::super::BattleConfig::official_like() });
            // Where a bot begins one can stand.
            let (x, y, z) = (game.fighters[1].x, game.fighters[1].y, game.fighters[1].z);
            (game.fighters[1].alive, game.air) = (false, None);
            game.loot.clear();
            let me = &mut game.fighters[0];
            (me.x, me.y, me.z, me.pitch) = (x, y, z, 0.0);
            (me.armed, me.mag, me.spare, me.yaw, me.gun) = (true, 30, 60, seed as f32 * 0.7, 0);
            let look = eyes.look_at_picture(&game.frame());
            found.extend(look.sights.iter().filter(|s| s.kind == SightKind::Thing && s.right.abs() < 0.15 && s.up < -0.35).map(|s| (seed, dark, s.right, s.up)));
        }
        assert!(found.is_empty(), "{found:?}");
    }

    #[test]
    fn the_plates_of_what_it_wears_are_nothing_to_pick_up_and_change_nothing_it_sees() {
        use super::super::armour::Kit;
        use super::super::world::LootKind;
        let mut eyes = Learned::own(&Device::Cpu).unwrap();
        eyes.painted(Drawn::Close);
        let (mut found, mut other) = (Vec::new(), 0);
        for seed in 0..16 {
            let mut game = super::super::Battle::new(seed, super::super::BattleConfig { bots: 1, streamed: true, size_m: 800.0, ..super::super::BattleConfig::official_close() });
            let (x, z) = (game.fighters[1].x, game.fighters[1].z);
            game.fighters[1].alive = false;
            game.set_down(x, z, seed as f32 * 0.7);
            game.loot.clear();
            (game.fighters[0].armed, game.fighters[0].mag, game.third) = (true, 30, seed % 2 == 0);
            let before = eyes.look_at_picture(&game.frame());
            // The clothes on its back are not what is asked here.
            let bare = game.clear_frame();
            for kind in [LootKind::Helmet, LootKind::Vest] {
                game.fighters[0].puts(kind, Some(Kit::new(kind, 1 + (seed % 3) as u8)));
            }
            let mut with = game.clear_frame();
            for (i, p) in with.rgb.iter_mut().enumerate() {
                let (x, y) = (i / 3 % 1024, i / 3 / 1024);
                if !(x > 636 && y > 536) { *p = bare.rgb[i]; }
            }
            let after = eyes.look_at_picture(&super::super::video::streamed(&with, 10.0));
            other += usize::from(before.sights.iter().filter(|s| s.kind == SightKind::Person).count() != after.sights.iter().filter(|s| s.kind == SightKind::Person).count());
            found.extend(after.sights.iter().filter(|s| s.kind == SightKind::Thing && s.right > 0.15 && s.right < 0.6 && s.up < -0.3 && !before.sights.iter().any(|b| b.kind == s.kind && (b.right - s.right).abs() < 0.05)).map(|s| (seed, s.right, s.up)));
        }
        println!("things at the plates {found:?}, other people in {other} of 16");
        assert!(found.is_empty() && other <= 1, "{found:?}, {other}");
    }

    #[test]
    fn of_neighbours_only_the_surest_patch_is_someone() {
        let mut sure = vec![-5.0; ROWS * COLS];
        (sure[100], sure[101], sure[100 + COLS], sure[300]) = (2.0, 3.0, 2.5, 1.0);
        assert_eq!(peaks(&sure, 0.0), [101, 300]);
        (sure[500], sure[501]) = (1.0, 1.0);
        assert_eq!(peaks(&sure, 0.0), [101, 300, 500]);
    }
}
