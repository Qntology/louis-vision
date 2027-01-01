//! Kinds of rounds, in raids: what each does to flesh, to what level of armour it is made for, and how fast it wears that out. A gun takes them all; one
//! magazine holds one kind. `b` chooses what the next magazine is filled with.
//!
//! That a round is made for a level, does what it should against that and less against a higher one is the published kind of rule of such raids; every number
//! here is assumed. The plain ones against the second level do what rounds do in every other match.

use super::kit::{Find, Near, LAMP, RAIL};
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

/// What is known of a gun or a part on the floor: the kind of its rounds, and that the player brought it along.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Origin {
    pub kind: u8,
    pub own: bool,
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
        // While he loads the magazine is filled with what was chosen when he began.
        let Some(chosen) = self.raid.as_ref().filter(|_| self.player().reload_left == 0).map(|r| r.pouch.chosen) else { return };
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

    /// Of what kind the rounds in a gun that lies there are, and whether he brought it.
    pub(super) fn origin_of(&self, near: Near) -> Origin {
        match (&self.raid, near) {
            (Some(r), Near::Lying(n)) => r.origins.get(&n).copied().unwrap_or_default(),
            _ => Origin::default(),
        }
    }

    /// He is about to lay down a gun or a part: what is in it stays what it is.
    pub(super) fn notes_drop(&mut self, i: usize, what: &Find) {
        let (seat, n) = (self.seat(), self.lying.len());
        let hand = usize::from(self.fighters[i].kit.second);
        let began = self.config.begins_with(0).with(RAIL, LAMP);
        let Some(r) = self.raid.as_mut().filter(|_| i == seat) else { return };
        let origin = match what {
            Find::Gun(_) => Origin { kind: r.pouch.loaded[hand], own: r.own_guns[hand] },
            Find::Part { slot, kind } => Origin { own: (r.own_guns[0] || r.own_guns[1]) && began.0[*slot as usize] == *kind, ..Origin::default() },
            Find::Wear(_) | Find::Drone { .. } | Find::Wire => return,
        };
        r.origins.insert(n, origin);
    }

    /// The gun he took the rounds from stays where it lies, whosever it was.
    pub(super) fn notes_emptied(&mut self, i: usize, origin: Origin) {
        let (seat, n) = (self.seat(), self.lying.len());
        if let Some(r) = self.raid.as_mut().filter(|_| i == seat) {
            r.origins.insert(n, origin);
        }
    }

    /// The guns of who fell, from this one on, hold what he fired.
    pub(super) fn notes_fallen(&mut self, i: usize, first: usize) {
        let last = self.lying.len();
        if let Some(r) = self.raid.as_mut() {
            let kind = r.kinds.get(i).copied().unwrap_or(PLAIN);
            (first..last).for_each(|n| { r.origins.insert(n, Origin { kind, own: false }); });
        }
    }

    /// A gun that lay there is his now: in his hands, or on his back if he had one and room for a second.
    pub(super) fn notes_taken(&mut self, i: usize, origin: Origin, on_the_back: bool) {
        let seat = self.seat();
        let hand = usize::from(self.fighters[i].kit.second);
        if let Some(r) = self.raid.as_mut().filter(|_| i == seat) {
            let slot = if on_the_back { 1 - hand } else { hand };
            (r.pouch.loaded[slot], r.own_guns[slot]) = (origin.kind, origin.own);
        }
    }

    /// Rounds that somebody has beside his guns now: of the kind they are.
    pub(super) fn gets_rounds(&mut self, i: usize, kind: Option<u8>, n: u32) {
        match kind.filter(|_| self.raid.is_some() && i == self.seat()) {
            Some(kind) => self.adds_rounds(kind, n as i32),
            None => self.fighters[i].spare += n,
        }
    }

    /// The kind in the gun in his hands, or in the other.
    pub(super) fn kind_in(&self, i: usize, hand: bool) -> Option<u8> {
        let second = self.fighters[i].kit.second;
        self.raid.as_ref().map(|r| r.pouch.loaded[usize::from(second == hand)])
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
        assert!(bare[1] > bare[0] * 1.2 && bare[2] < bare[0] * 0.95 && bare[0] > 8.0, "{bare:?}");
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
    fn what_is_chosen_while_he_loads_waits_for_the_next_magazine() {
        let mut b = two();
        b.fighters[1].alive = false;
        b.adds_rounds(HARD, 30);
        (b.fighters[0].mag, b.fighters[0].spare) = (0, 60);
        b.act_unseen(&[StepInput::hold(&["r"], 1), StepInput::wait(5), StepInput::hold(&["b"], 1), StepInput::wait(120)]).unwrap();
        assert_eq!((b.player().mag, b.round_of(0).unwrap().made_for, b.rounds_of(PLAIN), b.rounds_of(HARD)), (30, 2, 30, 30));
    }

    #[test]
    fn rounds_stay_what_they_are_when_the_gun_changes_hands() {
        use super::super::kit::{Lying, Parts, Piece};
        let mut b = two();
        b.fighters[1].alive = false;
        b.raid.as_mut().unwrap().lying.clear();
        b.raid.as_mut().unwrap().chests.clear();
        let bare = |gun: u8, mag: u32| Piece { gun, mag, parts: Parts::default() };
        let press = |b: &mut Battle, key: &str| { b.act_unseen(&[StepInput::hold(&[key], 1), StepInput::wait(40)]).unwrap(); };
        // Somebody who fired hard ones left his gun: on his back it has them still, and in his hands.
        b.raid.as_mut().unwrap().kinds[1] = HARD;
        b.player_mut().spare = 200;
        let at = { let me = b.player(); [me.x, me.y, me.z] };
        b.lying.push(Lying { what: Find::Gun(bare(1, 30)), at, taken: false });
        let n = b.lying.len();
        b.notes_fallen(1, n - 1);
        press(&mut b, "f");
        assert_eq!((b.player().kit.other.map(|p| p.gun), b.raid.as_ref().unwrap().pouch.loaded), (Some(1), [PLAIN, HARD]));
        press(&mut b, "2");
        assert!(b.player().gun == 1 && b.round_of(0).unwrap().made_for == 3);
        // He lays it down for another and takes it up again.
        b.notes_drop(0, &Find::Gun(bare(1, 30)));
        b.lying.push(Lying { what: Find::Gun(bare(1, 30)), at, taken: false });
        let r = b.raid.as_mut().unwrap();
        r.pouch.loaded = [PLAIN; 2];
        let n = b.lying.len();
        assert_eq!(b.origin_of(Near::Lying(n - 1)).kind, HARD);
        // Only its rounds are wanted: they come to the hard ones.
        let f = b.player_mut();
        (f.spare, f.gun, f.mag) = (10, 0, 30);
        f.kit.other = Some(bare(0, 30));
        press(&mut b, "f");
        assert_eq!((b.rounds_of(HARD), b.rounds_of(PLAIN)), (30, 10));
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
