//! How eyes come back after a stun grenade: white at first, and then the world comes through bit by bit, instead of all at once.
//!
//! Published is how long it blinds (5.5 s close by, one at twenty metres); how it passes is assumed. The whole of it lasts a little longer than that and
//! the white less, so that half of the light is back about when all of it was before. One law for the picture and for the eyes of the bots.

use super::lamp::soft;
use super::survivor::on_trial;
use super::world::{Battle, BattleConfig, Fighter};
use super::STEPS_PER_S;

/// Of the time a stun grenade is said to blind so much is white, and so much is the way back after it.
const WHITE: f32 = 0.6;
const WAY_BACK: f32 = 0.8;
/// What lies over the world as the white ends: not all of it, or nobody would see that it does.
const FIRST: f32 = 0.96;
/// The white itself, as the picture had it before.
const PAPER: f32 = 250.0;
/// Through a veil this thick nobody is made out at any distance; through a thinner one as far as this, by the light that is left.
const TOO_THICK: f32 = 0.85;
const CLEAR_M: f32 = 100.0;

/// What is left of a stun grenade in somebody's eyes once the white is over.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dazed {
    /// Steps until it is gone, and how many there were.
    left: u32,
    of: u32,
}

impl Dazed {
    /// 0 to 1: how much of the world it hides.
    pub fn veil(&self) -> f32 {
        if self.left == 0 { 0.0 } else { FIRST * soft(0.0, 1.0, self.left as f32 / self.of as f32) }
    }
}

impl Fighter {
    /// How much a stun grenade hides from him just now: all in the white, less and less after it.
    pub fn veil(&self) -> f32 {
        if self.blind > 0 { 1.0 } else { self.kit.dazed.veil() }
    }
}

impl BattleConfig {
    /// What this and the files of what is worn add, each by its word of `BATTLE_TRY`, for the player and the bots alike.
    pub(super) fn with_eyes_and_ears(self) -> Self {
        BattleConfig { eyes_come_back: on_trial("eyewear") || on_trial("night-sights"), eyewear: on_trial("eyewear"), earwear: on_trial("earwear"), lamps_break: on_trial("lamps-break"), night_sights: on_trial("night-sights"), ..self }
    }
}

impl Battle {
    /// A stun grenade went off before somebody and blinds him for so many seconds, as the published rule counts them.
    pub(super) fn stuns(&mut self, j: usize, seconds: f32) {
        let steps = seconds * STEPS_PER_S as f32;
        let f = &mut self.fighters[j];
        if !self.config.eyes_come_back {
            f.blind = f.blind.max(steps as u32);
            return;
        }
        let ((lets, comes), tube) = (f.lets_stun(), f.tube_glares().1);
        let (white, back) = ((steps * WHITE * lets * tube) as u32, (steps * WAY_BACK * comes * tube) as u32);
        // The longer of two, not their sum.
        if white + back > f.blind + f.kit.dazed.left {
            f.kit.dazed = Dazed { left: back, of: back };
        }
        f.blind = f.blind.max(white);
    }

    /// One step of all eyes. The white is counted down with everything else that passes by itself.
    pub(super) fn eyes_come_back(&mut self) {
        if self.config.eyes_come_back {
            self.fighters.iter_mut().filter(|f| f.blind == 0).for_each(|f| f.kit.dazed.left = f.kit.dazed.left.saturating_sub(1));
        }
    }

    /// Whether what is left of a stun grenade hides somebody so far away.
    pub(super) fn is_veiled(&self, i: usize, far: f32) -> bool {
        let veil = self.fighters[i].kit.dazed.veil();
        veil > 0.0 && (veil > TOO_THICK || far > CLEAR_M * (1.0 - veil).powf(1.6))
    }
}

/// Lays it over a picture. The sky is as white as the ground: that is what is left of the light.
pub(super) fn veils(rgb: &mut [u8], veil: f32) {
    use rayon::prelude::*;
    if veil > 0.0 {
        rgb.par_chunks_mut(3 * 1024).for_each(|row| row.iter_mut().for_each(|v| *v = (f32::from(*v) + (PAPER - f32::from(*v)) * veil) as u8));
    }
}

#[cfg(test)]
mod tests {
    use super::super::StepInput;
    use super::*;

    /// Two on a plain who look at each other.
    pub(in super::super) fn plain(far: f32, config: BattleConfig) -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, like: false, ..config });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        for (i, z, yaw) in [(0, 100.0, 0.0), (1, 100.0 + far, std::f32::consts::PI)] {
            b.stand(i, (200.0, z), 0);
            let f = &mut b.fighters[i];
            (f.yaw, f.pitch) = (yaw, 0.0);
            f.stays_put();
        }
        b
    }

    fn fades(on: bool) -> BattleConfig {
        BattleConfig { eyes_come_back: on, ..BattleConfig::official_close() }
    }

    /// The veil of the player in every step after a grenade of so many seconds.
    fn after(on: bool, seconds: f32) -> Vec<f32> {
        let mut b = plain(20.0, fades(on));
        b.fighters[1].alive = false;
        b.stuns(0, seconds);
        (0..260).map(|_| { b.act_unseen(&[StepInput::wait(1)]).unwrap(); b.player().veil() }).collect()
    }

    #[test]
    fn eyes_come_back_bit_by_bit_and_without_the_rule_all_at_once() {
        let (with, without) = (after(true, 5.0), after(false, 5.0));
        let jump = |v: &[f32]| v.windows(2).map(|w| w[0] - w[1]).fold(0.0, f32::max);
        assert!(jump(&with) < 0.05 && jump(&without) == 1.0, "{} {}", jump(&with), jump(&without));
        assert!(with.windows(2).all(|w| w[1] <= w[0]) && with[0] == 1.0 && with[259] == 0.0);
        // Half of the light is back about when all of it was.
        let when = |v: &[f32]| v.iter().position(|v| *v < 0.5).unwrap() as f32;
        assert!((when(&with) / when(&without) - 1.0).abs() < 0.1, "{} {}", when(&with), when(&without));
        // The longer of two counts, and a small one after it changes nothing.
        let mut b = plain(20.0, fades(true));
        b.stuns(0, 5.0);
        let was = (b.player().blind, b.player().kit.dazed);
        b.stuns(0, 1.0);
        assert_eq!((b.player().blind, b.player().kit.dazed), was);
    }

    #[test]
    fn a_grenade_that_bursts_blinds_by_this_rule_and_not_who_looks_away() {
        let bursts = |on: bool, yaw: f32| {
            let mut b = plain(12.0, fades(on));
            (b.fighters[0].yaw, b.fighters[1].alive, b.fighters[1].stuns) = (yaw, true, 1);
            (b.fighters[1].pitch, b.fighters[1].throw_hard) = (-1.2, 0.05);
            b.pull_pin(1, super::super::world::LootKind::Stun);
            let mut veils = Vec::new();
            for _ in 0..200 {
                b.fighters[1].armed = false;
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
                veils.push(b.player().veil());
            }
            veils
        };
        let between = |v: &[f32]| v.iter().filter(|v| **v > 0.0 && **v < 1.0).count();
        assert!(between(&bursts(true, 0.0)) > 40 && between(&bursts(false, 0.0)) == 0);
        assert!(bursts(true, std::f32::consts::PI).iter().all(|v| *v == 0.0));
    }

    #[test]
    fn a_bot_sees_who_is_near_before_who_is_far() {
        let sees_from = |far: f32| {
            let mut b = plain(far, fades(true));
            b.stuns(1, 3.0);
            (0..260).find(|_| { b.eyes_come_back(); b.fighters[1].blind = b.fighters[1].blind.saturating_sub(1); b.sees(1, 0, 95.0) }).expect("it passes")
        };
        let (near, middle, away) = (sees_from(6.0), sees_from(30.0), sees_from(80.0));
        assert!(near + 5 < middle && middle + 5 < away, "{near} {middle} {away}");
    }

    #[test]
    fn a_bot_sees_no_lamp_through_a_thick_veil() {
        use super::super::kit::{Parts, LAMP, RAIL};
        let sees = |veiled: bool| {
            let mut b = plain(50.0, BattleConfig { dark: 1.0, ..fades(true) });
            let f = &mut b.fighters[0];
            (f.armed, f.raised, f.kit.parts, f.kit.lamp_on) = (true, 1.0, Parts::default().with(RAIL, LAMP), true);
            if veiled {
                b.stuns(1, 3.0);
                b.fighters[1].blind = 0;
            }
            b.sees_a_lamp(1).is_some()
        };
        assert!(sees(false) && !sees(true));
    }

    #[test]
    fn the_picture_is_paler_than_clear_and_not_white() {
        let light = |veil: Option<u32>| {
            let mut b = plain(20.0, fades(true));
            b.third = false;
            if let Some(left) = veil {
                b.fighters[0].kit.dazed = Dazed { left, of: 100 };
            }
            let f = b.frame();
            let some: Vec<f32> = (0..200).map(|k| f32::from(f.pixel(300 + k % 20 * 20, 330 + k as u32 / 20 * 10)[1])).collect();
            let mean = some.iter().sum::<f32>() / 200.0;
            (mean, (some.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / 200.0).sqrt())
        };
        let (clear, half, much) = (light(None), light(Some(50)), light(Some(80)));
        assert!(clear.0 + 30.0 < half.0 && half.0 + 20.0 < much.0 && much.0 < 249.0, "{clear:?} {half:?} {much:?}");
        assert!(much.1 < half.1 && half.1 < clear.1 && much.1 > 0.0, "{clear:?} {half:?} {much:?}");
    }
}
