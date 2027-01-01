//! Dark glasses. They take a part of the light a lamp or a stun grenade throws into the eyes, never all of it, and the same part of the light one sees by: by
//! day that is nothing, in a dark room and at night it is much. Every number is assumed.

use super::wear::Before;
use super::world::{Battle, Fighter};

/// What they leave of the light one sees by, in the picture and for the bots.
const LEAVES: f32 = 0.5;
/// How strongly a lamp still blinds, and by how much sooner that passes.
const GLARE: f32 = 0.45;
const PASSES: f32 = 1.7;
/// Of the white of a stun grenade, and of the way back after it.
const WHITE: f32 = 0.45;
const WAY_BACK: f32 = 0.65;
/// What they colour the world: a little brown.
const TINT: [f32; 3] = [1.05, 1.0, 0.86];

/// What is left of the light behind what somebody has before his eyes.
pub fn leaves(before: Before) -> f32 {
    if before == Before::Shades { LEAVES } else { 1.0 }
}

impl Fighter {
    fn has_shades_on(&self) -> bool {
        self.kit.gear.before == Before::Shades
    }

    /// How much of a lamp's glare reaches his eyes.
    pub(super) fn lets_glare(&self) -> f32 {
        if self.has_shades_on() { GLARE } else { 1.0 }
    }

    /// What is left of being dazzled after a step, when bare eyes keep `part`.
    pub(super) fn keeps_glare(&self, part: f32) -> f32 {
        if self.has_shades_on() { part.powf(PASSES) } else { part }
    }

    /// Of a stun grenade: how much of the white and of the way back.
    pub(super) fn lets_stun(&self) -> (f32, f32) {
        if self.has_shades_on() { (WHITE, WAY_BACK) } else { (1.0, 1.0) }
    }
}

impl Battle {
    /// The picture through what is before the eyes of the player.
    pub(super) fn through_glasses(&self, rgb: &mut [u8]) {
        use rayon::prelude::*;
        if self.player().has_shades_on() {
            rgb.par_chunks_mut(3 * 1024).for_each(|row| row.iter_mut().enumerate().for_each(|(k, v)| *v = (f32::from(*v) * LEAVES * TINT[k % 3]) as u8));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::kit::{Parts, LAMP, RAIL};
    use super::super::wear::{tests::field, Before};
    use super::super::StepInput;
    use super::*;

    /// The most a lamp six metres off dazzles, and the steps until less than a tenth is left; of the player and of a bot.
    fn by_a_lamp(shades: bool, who: usize) -> (f32, usize) {
        let mut b = field(1.0);
        b.fighters[1].alive = true;
        b.stand(1, (200.0, 106.0), 0);
        let other = 1 - who;
        b.fighters[other].kit.parts = Parts::default().with(RAIL, LAMP);
        b.fighters[other].raised = 1.0;
        b.fighters[other].kit.lamp_on = true;
        b.fighters[who].kit.gear.before = if shades { Before::Shades } else { Before::Nothing };
        b.blinds_for(20);
        let most = b.fighters[who].kit.dazzled;
        b.fighters[other].kit.lamp_on = false;
        (most, (0..300).find(|_| { b.blinds_for(1); b.fighters[who].kit.dazzled < 0.1 }).unwrap())
    }

    #[test]
    fn a_lamp_blinds_less_and_shorter_through_them_but_blinds() {
        for who in [0, 1] {
            let (bare, shaded) = (by_a_lamp(false, who), by_a_lamp(true, who));
            assert!(shaded.0 < bare.0 * 0.6 && shaded.0 > 0.25 && shaded.1 * 2 < bare.1, "{who}: {bare:?} {shaded:?}");
        }
    }

    #[test]
    fn a_stun_grenade_blinds_less_and_shorter_through_them_but_blinds() {
        for who in [0, 1] {
            let after = |shades: bool| {
                let mut b = field(0.0);
                b.fighters[1].alive = true;
                b.fighters[who].kit.gear.before = if shades { Before::Shades } else { Before::Nothing };
                b.stuns(who, 5.0);
                let white = b.fighters[who].blind;
                let mut whole = 0;
                while b.fighters[who].veil() > 0.0 {
                    (b.fighters[who].blind, whole) = (b.fighters[who].blind.saturating_sub(1), whole + 1);
                    b.eyes_come_back();
                }
                (white, whole)
            };
            let (bare, shaded) = (after(false), after(true));
            assert!(shaded.0 * 2 < bare.0 && shaded.0 > 20 && shaded.1 * 10 < bare.1 * 7, "{bare:?} {shaded:?}");
        }
    }

    #[test]
    fn in_the_dark_one_sees_less_far_with_them_and_by_day_as_far() {
        for who in [0, 1] {
            let sees = |dark: f32, shades: bool| {
                (4..95).filter(|far| {
                    let mut b = field(dark);
                    b.fighters[1].alive = true;
                    b.stand(1, (200.0, 100.0 + *far as f32), 0);
                    b.fighters[who].kit.gear.before = if shades { Before::Shades } else { Before::Nothing };
                    b.sees(who, 1 - who, 95.0)
                }).max().unwrap_or(0)
            };
            assert_eq!(sees(0.0, true), sees(0.0, false));
            let (bare, shaded) = (sees(1.0, false), sees(1.0, true));
            assert!(shaded * 2 < bare && shaded > 4, "{bare} m and {shaded} m");
        }
    }

    #[test]
    fn the_picture_is_darker_through_them_and_the_signs_are_not() {
        let look = |shades: bool| {
            let mut b = field(0.0);
            (b.third, b.fighters[0].kit.gear.has[0]) = (false, 1);
            b.fighters[0].kit.gear.before = if shades { Before::Shades } else { Before::Nothing };
            b.frame()
        };
        let (bare, shaded) = (look(false), look(true));
        assert!(super::super::own_kit::lightness(&shaded) < super::super::own_kit::lightness(&bare) * 0.6);
        let signs = |f: &crate::render::GameFrame| { let mut s = super::super::player::read_signs(f); s.worse = false; s };
        assert_eq!(signs(&bare), signs(&shaded));
    }

    #[test]
    fn they_come_off_by_the_key_and_the_dark_is_as_it_was() {
        let mut b = field(1.0);
        b.fighters[0].kit.gear.has[0] = 1;
        b.act_unseen(&[StepInput::hold(&["h"], 1), StepInput::wait(40)]).unwrap();
        assert_eq!(leaves(b.player().kit.gear.before), LEAVES);
        b.act_unseen(&[StepInput::hold(&["h"], 1), StepInput::wait(40)]).unwrap();
        assert_eq!(leaves(b.player().kit.gear.before), 1.0);
    }
}
