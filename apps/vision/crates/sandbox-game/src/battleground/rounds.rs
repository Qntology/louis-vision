//! Kinds of rounds, in raids: what each does to flesh, to what level of armour it is made for, and how fast it wears that out. A gun takes them all; one
//! magazine holds one kind. `b` chooses what the next magazine is filled with.
//!
//! That a round is made for a level, does what it should against that and less against a higher one is the published kind of rule of such raids; every number
//! here is assumed. The plain ones against the second level do what rounds do in every other match.

use super::wares::{CARTON, HARD_CARTON, SOFT_CARTON};
use super::world::Battle;
use super::SoundKind;

pub const KINDS: usize = 3;
pub const PLAIN: u8 = 0;
pub const SOFT: u8 = 1;
pub const HARD: u8 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Round {
    /// Of the harm of a plain one.
    pub harm: f32,
    /// The level of armour it is made for.
    pub made_for: u8,
    /// How fast it wears armour out.
    pub wears: f32,
    pub carton: u8,
}

pub const ROUNDS: [Round; KINDS] = [
    Round { harm: 1.0, made_for: 2, wears: 1.0, carton: CARTON },
    Round { harm: 1.3, made_for: 1, wears: 0.7, carton: SOFT_CARTON },
    Round { harm: 0.9, made_for: 3, wears: 1.25, carton: HARD_CARTON },
];

impl Round {
    /// What armour of a level still takes off, of what it takes off by the rules of every match.
    pub fn stopped(&self, takes: f32, level: u8) -> f32 {
        let by = f32::from(level) - f32::from(self.made_for);
        (takes * if by <= -1.0 { 0.4 } else if by > 0.0 { 1.0 + 0.35 * by } else { 1.0 }).min(0.9)
    }
}

/// The rounds of the player, beside those his gun is filled from.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pouch {
    /// Of the kinds that are not chosen.
    pub others: [u32; KINDS],
    pub chosen: u8,
    /// What is in the first gun and in the second.
    pub loaded: [u8; 2],
}

impl Battle {
    /// Of which kind a round is that somebody fires now. In every other match there is one.
    pub(super) fn round_of(&self, i: usize) -> Option<&'static Round> {
        let r = self.raid.as_ref()?;
        let kind = if i == self.seat() { r.pouch.loaded[usize::from(self.fighters[i].kit.second)] } else { r.kinds.get(i).copied().unwrap_or(PLAIN) };
        ROUNDS.get(kind as usize)
    }

    /// How many of a kind the player has beside those in the guns.
    pub fn rounds_of(&self, kind: u8) -> u32 {
        self.raid.as_ref().map_or(0, |r| if r.pouch.chosen == kind { self.player().spare } else { r.pouch.others[kind as usize] })
    }

    /// Puts rounds of a kind to the others, or takes them away.
    pub(super) fn adds_rounds(&mut self, kind: u8, n: i32) {
        let more = |v: u32| (v as i32 + n).max(0) as u32;
        let chosen = self.raid.as_ref().is_some_and(|r| r.pouch.chosen == kind);
        if chosen {
            let f = self.player_mut();
            f.spare = more(f.spare);
        } else if let Some(r) = self.raid.as_mut() {
            r.pouch.others[kind as usize] = more(r.pouch.others[kind as usize]);
        }
    }

    /// The next kind he has any of.
    pub(super) fn chooses_rounds(&mut self) {
        let Some(chosen) = self.raid.as_ref().map(|r| r.pouch.chosen) else { return };
        let Some(next) = (1..KINDS as u8).map(|k| (chosen + k) % KINDS as u8).find(|k| self.rounds_of(*k) > 0) else { return };
        let had = self.player().spare;
        let r = self.raid.as_mut().expect("a raid");
        r.pouch.others[chosen as usize] = had;
        let now = std::mem::take(&mut r.pouch.others[next as usize]);
        r.pouch.chosen = next;
        self.player_mut().spare = now;
        let at = self.player().chest();
        self.sound(SoundKind::Pin, self.seat(), at);
    }

    /// Before a magazine is filled with another kind, what is left in it goes back to its own.
    pub(super) fn empties_for_another_kind(&mut self, i: usize) {
        if i != self.seat() {
            return;
        }
        let f = self.player();
        let (gun, may) = (usize::from(f.kit.second), f.armed && f.reload_left == 0 && f.kit.change == 0 && f.spare > 0);
        let Some((loaded, chosen)) = self.raid.as_ref().map(|r| (r.pouch.loaded[gun], r.pouch.chosen)).filter(|_| may) else { return };
        if loaded != chosen {
            let left = std::mem::take(&mut self.player_mut().mag);
            self.adds_rounds(loaded, left as i32);
            self.raid.as_mut().expect("a raid").pouch.loaded[gun] = chosen;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::armour::Kit;
    use super::super::raid::Raid;
    use super::super::real::Bullet;
    use super::super::world::LootKind;
    use super::super::{BattleConfig, StepInput};
    use super::*;

    fn two() -> Battle {
        let mut b = Battle::new(2, BattleConfig { bots: 1, ..BattleConfig::raid(0.0) });
        b.third = false;
        let mid = b.raid.as_ref().unwrap().stage.plan.starts[4];
        for (i, z) in [(0, 0.0), (1, 4.0)] {
            let f = &mut b.fighters[i];
            (f.x, f.y, f.z, f.yaw) = (mid[0] + z, mid[1], mid[2], std::f32::consts::FRAC_PI_2 * if i == 0 { 1.0 } else { -1.0 });
            f.stays_put();
        }
        b
    }

    /// What a round at the chest does to somebody who wears a vest of a level, and what that costs the vest.
    fn shot(kind: u8, level: u8) -> (f32, f32) {
        let mut b = two();
        let r: &mut Raid = b.raid.as_mut().unwrap();
        r.pouch.loaded = [kind; 2];
        let kit = (level > 0).then(|| Kit::new(LootKind::Vest, level));
        b.fighters[1].puts(LootKind::Vest, kit);
        let (from, y) = (b.fighters[0].eye(), b.fighters[1].y + 1.2);
        let before = b.health_of(1);
        b.bullets.push(Bullet::leaves(0, [from[0], y, from[2]], [1.0, 0.0, 0.0], super::super::real::GUNS[0]));
        (0..4).for_each(|_| b.fly_bullets());
        (before - b.health_of(1), kit.map_or(0.0, |k| k.left - b.fighters[1].vest_left))
    }

    #[test]
    fn each_kind_does_its_own_to_flesh_and_to_every_level_of_armour() {
        let bare: Vec<f32> = [PLAIN, SOFT, HARD].map(|k| shot(k, 0).0).to_vec();
        assert!(bare[1] > bare[0] * 1.2 && bare[2] < bare[0] * 0.95 && bare[0] > 20.0, "{bare:?}");
        for level in 1..=3u8 {
            let [(plain, a), (soft, s), (hard, h)] = [PLAIN, SOFT, HARD].map(|k| shot(k, level));
            assert!(if level == 1 { soft > plain * 0.9 && hard < plain } else { soft < plain }, "level {level}: {plain} {soft} {hard}");
            assert!(level < 3 || hard > plain, "level {level}: {plain} {soft} {hard}");
            assert!(s < a && h > a, "it wears it out: {a} {s} {h}");
        }
        // The plain one against the second level is that of every match.
        let (plain, _) = shot(PLAIN, 2);
        assert!((plain / bare[0] - 0.6).abs() < 0.01, "{plain} of {}", bare[0]);
    }

    #[test]
    fn a_magazine_holds_one_kind_and_what_was_in_it_goes_back() {
        let mut b = two();
        b.fighters[1].alive = false;
        b.adds_rounds(HARD, 30);
        (b.fighters[0].mag, b.fighters[0].spare) = (12, 60);
        b.act_unseen(&[StepInput::hold(&["b"], 1)]).unwrap();
        assert_eq!((b.raid.as_ref().unwrap().pouch.chosen, b.player().spare, b.rounds_of(PLAIN), b.player().mag), (HARD, 30, 60, 12));
        assert_eq!(b.round_of(0).unwrap().made_for, 2, "till he loads it is the old one that he fires");
        b.act_unseen(&[StepInput::hold(&["r"], 1), StepInput::wait(110)]).unwrap();
        assert_eq!((b.player().mag, b.player().spare, b.rounds_of(PLAIN), b.round_of(0).unwrap().made_for), (30, 0, 72, 3));
        // Soft ones he has none of: the next kind is the plain one.
        b.act_unseen(&[StepInput::hold(&["b"], 1), StepInput::wait(1)]).unwrap();
        assert_eq!((b.raid.as_ref().unwrap().pouch.chosen, b.player().spare), (PLAIN, 72));
    }
}
