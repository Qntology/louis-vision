//! Barbed wire and coils of blades. Who only brushes it as he goes along makes it rattle, and everybody near hears that. Who runs or walks into it is caught and cut: it
//! holds his clothes for a moment, and he bleeds. Who feels his way slowly gets away with the noise. With `wire_cuts`. (The user's wish, 2027-01-02.)
//!
//! How much it cuts and for how long it holds is assumed.

use super::body::{ARMS, LEGS};
use super::outdoor_things::Standing;
use super::land::Land;
use super::sound::SoundKind;
use super::world::{Battle, BODY_R};
use super::STEPS_PER_S;

/// So near his body touches it.
const TOUCHES: f32 = BODY_R + 0.14;
/// Slower than this, in metres a second, nobody is cut: he sees to his sleeves.
const CAREFUL: f32 = 1.3;
/// Steps between two rattles, and between two cuts.
const RATTLES: u64 = 14;
const CUTS: u64 = 34;
/// What a cut takes of a hundred, walking and running, and how many of them bleed.
const HARM: [f32; 2] = [2.5, 6.0];
const BLEED: f32 = 0.85;
/// He is held for so many steps, and comes on so much slower.
const HELD: u64 = STEPS_PER_S as u64 / 2;
const SLOWED: f32 = 0.3;

/// A stretch of it: from, to over the ground, and between which heights.
#[derive(Clone, Copy, Debug)]
pub struct Stretch {
    pub lo: [f32; 2],
    pub hi: [f32; 2],
    pub y: [f32; 2],
}

/// When somebody rattled and was cut last.
#[derive(Clone, Copy, Debug, Default)]
pub struct Barbs {
    rattled: u64,
    cut: u64,
    /// For the scorer and the sign: how often.
    pub cuts: u32,
}

/// Where there is any on a map.
pub(super) fn of_things(things: &[Standing], land: &Land) -> Vec<Stretch> {
    things.iter().flat_map(|t| t.wire(land)).collect()
}

impl Battle {
    /// By how much wire that holds him slows somebody.
    pub(super) fn is_held(&self, i: usize) -> f32 {
        let b = &self.fighters[i].barbs;
        if b.cut > 0 && self.step < b.cut + HELD { SLOWED } else { 1.0 }
    }

    /// Whether wire stands between two places, as high as somebody who climbs there.
    pub(super) fn wire_between(&self, from: (f32, f32), to: (f32, f32), feet: f32) -> bool {
        (0..=24).map(|k| k as f32 / 24.0).any(|p| {
            let (x, z) = (from.0 + (to.0 - from.0) * p, from.1 + (to.1 - from.1) * p);
            self.wires.iter().any(|w| x >= w.lo[0] && x <= w.hi[0] && z >= w.lo[1] && z <= w.hi[1] && w.y[0] < feet + 1.45 && w.y[1] > feet + 0.1)
        })
    }

    /// Somebody has gone, or tried to go, so far in a step: whether wire is in his way.
    pub(super) fn meets_wire(&mut self, i: usize, [sx, sz]: [f32; 2], speed: f32) {
        if !self.config.wire_cuts || self.wires.is_empty() || sx.hypot(sz) < 1e-4 {
            return;
        }
        let f = &self.fighters[i];
        let tall = super::world::TALL[f.stance];
        let gap = |w: &Stretch| [(w.lo[0] - f.x).max(f.x - w.hi[0]).max(0.0), (w.lo[1] - f.z).max(f.z - w.hi[1]).max(0.0)];
        let near = self.wires.iter().filter(|w| w.y[0] < f.y + tall && w.y[1] > f.y + 0.1).map(|w| (gap(w), w)).filter(|(g, _)| g[0].hypot(g[1]) < TOUCHES).min_by(|a, b| a.0[0].hypot(a.0[1]).total_cmp(&b.0[0].hypot(b.0[1])));
        let Some((_, w)) = near else { return };
        // Towards the nearest place of it: does he go into it or along it?
        let to = [f.x.clamp(w.lo[0], w.hi[0]) - f.x, f.z.clamp(w.lo[1], w.hi[1]) - f.z];
        let far = to[0].hypot(to[1]);
        let into = if far < 1e-3 { 1.0 } else { (to[0] * sx + to[1] * sz) / (far * sx.hypot(sz)) };
        let at = [f.x + to[0], (f.y + 0.8).clamp(w.y[0], w.y[1]), f.z + to[1]];
        let (step, b) = (self.step, f.barbs);
        let bumps = into > 0.5 && speed > CAREFUL;
        if into < -0.2 {
            return;
        }
        if step >= b.rattled + if bumps { RATTLES / 2 } else { RATTLES } || b.rattled == 0 {
            self.fighters[i].barbs.rattled = step;
            self.sound(SoundKind::Wire, i, at);
        }
        if bumps && (b.cut == 0 || step >= b.cut + CUTS) {
            self.fighters[i].barbs.cut = step;
            self.fighters[i].barbs.cuts += 1;
            self.fighters[i].momentum = Default::default();
            let dice = [self.rng.next_f32(), self.rng.next_f32()];
            let harm = HARM[usize::from(speed > 4.0)];
            // Lying or crouched it gets his arms and back, standing mostly his legs.
            let limb = if f32::from(dice[0]) < if self.fighters[i].stance == 0 { 0.7 } else { 0.35 } { LEGS[usize::from(dice[0] * 10.0 % 2.0 < 1.0)] } else { ARMS[usize::from(dice[0] * 10.0 % 2.0 < 1.0)] };
            let harm = self.is_cut(i, limb, harm, dice[1] < BLEED);
            self.hurt_by_wire(i, harm);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::outdoor_things::Out;
    use super::super::{BattleConfig, Level, StepInput};
    use super::*;
    use std::sync::Arc;

    /// Somebody two metres before a coil that lies across his way.
    fn before_a_coil() -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, bots_play: Level::Low, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green, b.air, b.descent) = (true, true, None, None, Default::default());
        b.clear_field();
        b.stand(0, (200.0, 100.0), 0);
        b.stand(1, (300.0, 300.0), 0);
        let coil = Out::RazorCoil { long: 6.0, seed: 1 }.stands([200.0, 102.0], None, 0);
        b.wires = Arc::new(of_things(&[coil.clone()], &b.land));
        for (k, _) in coil.hull(&b.land) {
            b.adds_block(k);
        }
        b.fighters[0].yaw = 0.0;
        b
    }

    fn rattles(b: &Battle) -> usize {
        b.mixer.heard.iter().filter(|h| h.kind == SoundKind::Wire).count()
    }

    #[test]
    fn who_runs_into_it_is_cut_and_bleeds_and_who_brushes_it_is_only_heard() {
        let mut b = before_a_coil();
        b.act_unseen(&[StepInput::hold(&["w"], 45)]).unwrap();
        assert!(b.fighters[0].barbs.cuts >= 1 && b.fighters[0].health < 100.0 && rattles(&b) >= 1, "{:?} {} {}", b.fighters[0].barbs, b.fighters[0].health, rattles(&b));
        // Along it, a hand from it.
        let mut b = before_a_coil();
        let w = b.wires[0];
        (b.fighters[0].x, b.fighters[0].z) = (w.lo[0] + 0.5, w.lo[1] - BODY_R - 0.06);
        b.act_unseen(&[StepInput::hold(&["d"], 40)]).unwrap();
        assert!(b.fighters[0].barbs.cuts == 0 && b.fighters[0].health == 100.0 && rattles(&b) >= 1, "{:?} {}", b.fighters[0].barbs, rattles(&b));
        // Far from it nothing.
        let mut b = before_a_coil();
        b.act_unseen(&[StepInput::hold(&["s"], 40)]).unwrap();
        assert!(b.fighters[0].barbs.cuts == 0 && rattles(&b) == 0);
    }

    #[test]
    fn nobody_climbs_over_a_coil() {
        let mut b = before_a_coil();
        b.fighters[0].z = b.wires[0].lo[1] - BODY_R - 0.1;
        assert!(!b.vault(0) && b.wire_between((200.0, 101.0), (200.0, 103.5), b.fighters[0].y));
        b.config.wire_cuts = false;
        assert!(b.vault(0));
    }

    #[test]
    fn many_cuts_open_wounds_that_bleed_where_there_are_bodies() {
        let mut b = Battle::new(3, BattleConfig::raid_on(super::super::maps::Map::Foundry, 0.0));
        b.goes_on = true;
        let mut bled = 0;
        for k in 0..12 {
            b.raid.as_mut().unwrap().bodies[0].limbs.iter_mut().for_each(|l| l.bleeds = 0);
            b.fighters[0].barbs = Barbs::default();
            b.step += 200 + k;
            let f = &b.fighters[0];
            // A stretch right before him, wherever he stands.
            b.wires = Arc::new(vec![Stretch { lo: [f.x - 1.0, f.z + 0.2], hi: [f.x + 1.0, f.z + 0.6], y: [f.y, f.y + 1.0] }]);
            b.meets_wire(0, [0.0, 0.2], 6.0);
            assert_eq!(b.fighters[0].barbs.cuts, 1);
            bled += usize::from(b.raid.as_ref().unwrap().bodies[0].limbs.iter().any(|l| l.bleeds > 0));
        }
        assert!(bled >= 7, "{bled} of 12");
    }
}
