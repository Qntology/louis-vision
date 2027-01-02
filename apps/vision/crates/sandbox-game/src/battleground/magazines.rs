//! Magazines as things: each has its size and its own rounds in it. A reload takes the fullest one out of a pouch of the vest, which is quick, or out of the bag,
//! which is slow, and the gun has then what was in that one and not a full one. The old one goes where the new one was. With the key for haste held the old one is
//! thrown away, and that is quicker. Rounds out of a carton are loose: with nothing better to put into the gun the key begins to press them into the magazines, one after the other, and
//! that takes its time; who fires, sprints or throws breaks it off. With `magazines`, for players; a bot has always had what its pouches hold at hand, which is as if its
//! magazines were filled by themselves. (The user's wish, 2027-01-02.)
//!
//! `spare` stays all that he has beside the gun for it: what is in magazines and what is loose. Times but those of the guns themselves are assumed.

use super::kit::{LONGER, MAGAZINE};
use super::sound::SoundKind;
use super::view::{read_number, View, FRAME_W, MAG_AT};
use super::world::Battle;
use super::STEPS_PER_S;
use crate::render::GameFrame;

/// Pouches on a vest, and pockets of who wears none. What is more is in the bag.
pub const POUCHES: usize = 3;
const POCKETS: usize = 1;
/// Steps that the bag costs more, and that a round takes.
pub const FROM_BAG: u32 = 5 * STEPS_PER_S / 2;
pub const PRESS: u32 = STEPS_PER_S / 3;
/// Before the first round he takes the magazine and the carton in his hands, and after the last he puts them away.
const HANDS_FULL: u32 = STEPS_PER_S * 2 / 3;
/// What it takes when the old one is thrown away.
const QUICK: f32 = 0.72;
/// With so many in it a magazine that is being filled is worth putting in.
const ENOUGH: u32 = 10;
/// The sizes there are for each gun: that of the gun itself first, then others that turn up.
const SIZES: [[u8; 3]; 4] = [[30, 20, 45], [30, 10, 40], [25, 25, 30], [10, 10, 20]];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Magazine {
    pub gun: u8,
    pub size: u8,
    pub rounds: u8,
    /// Of the kinds of a raid (rounds.rs). One magazine holds one.
    pub kind: u8,
}

/// For a place among the magazines: that which was in the gun. He has taken it out to fill it.
pub const OF_THE_GUN: usize = usize::MAX;

/// Rounds are being pressed into one of them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pressing {
    pub slot: usize,
    /// Steps until the next one is in.
    pub left: u32,
}

#[derive(Clone, Debug, Default)]
pub struct Magazines {
    /// Those of the vest first.
    pub all: Vec<Magazine>,
    /// How much the one in the gun holds, and for which gun that was said.
    in_gun: [u8; 4],
    /// The guns he has had magazines for: thrown away, they do not come back.
    had: u8,
    /// A reload under way: which one it takes, since when, and whether the old one was thrown away.
    pub taking: Option<(usize, u64, bool)>,
    pub pressing: Option<Pressing>,
    /// The key for haste was held with that for loading.
    pub hastes: bool,
    /// For the scorer: reloads out of the vest and out of the bag, quick ones, rounds pressed.
    pub did: [u32; 4],
}

impl Magazines {
    pub fn pouches(vest: bool) -> usize {
        if vest { POUCHES } else { POCKETS }
    }

    /// How much goes into the one in the gun.
    pub fn size_in(&self, gun: u8, usual: u32) -> u32 {
        match self.in_gun[usize::from(gun % 4)] { 0 => usual, size => u32::from(size) }
    }
}

impl Battle {
    pub(super) fn has_magazines(&self, i: usize) -> bool {
        self.config.magazines && self.is_a_player(i)
    }

    /// The kind that is to hand, and the one in the gun.
    fn kinds_of(&self, i: usize) -> (u8, u8) {
        let hand = usize::from(self.fighters[i].kit.second);
        self.raid.as_ref().map_or((0, 0), |r| (r.pouch.chosen, r.pouch.loaded[hand]))
    }

    /// Rounds for the gun in his hands that are in no magazine.
    pub fn loose(&self, i: usize) -> u32 {
        let (f, chosen) = (&self.fighters[i], self.kinds_of(i).0);
        f.spare.saturating_sub(f.mags.all.iter().filter(|m| m.gun == f.gun && m.kind == chosen).map(|m| u32::from(m.rounds)).sum())
    }

    /// With a gun come magazines for it, filled from what he has; and what he laid down or used up is in none.
    pub(super) fn sorts_magazines(&mut self, i: usize) {
        if !self.has_magazines(i) || !self.fighters[i].armed {
            return;
        }
        let chosen = self.kinds_of(i).0;
        let odd = (self.seed as usize).wrapping_add(i);
        let f = &mut self.fighters[i];
        let (gun, usual) = (f.gun, f.kit.parts.holds(f.gun) as u8);
        let had = f.mags.had & 1 << (gun % 4) != 0;
        f.mags.had |= 1 << (gun % 4);
        if !had && f.mags.all.iter().all(|m| m.gun != gun) {
            let sizes = [usual, usual, SIZES[gun as usize % 4][1 + odd % 2]];
            let mut left = f.spare;
            // Whoever had the gun had them filled. The first comes into the vest, also where those of the other gun fill it.
            let last = Magazines::pouches(f.vest) - 1;
            for (k, size) in sizes.into_iter().enumerate() {
                let rounds = left.min(u32::from(size));
                left -= rounds;
                let at = if k == 0 { last.min(f.mags.all.len()) } else { f.mags.all.len() };
                f.mags.all.insert(at, Magazine { gun, size, rounds: rounds as u8, kind: chosen });
            }
        } else if f.kit.parts.0[MAGAZINE] == LONGER && f.mags.size_in(gun, 0) < u32::from(usual) && f.mag <= u32::from(usual) && f.mags.all.iter().all(|m| m.gun != gun || m.size < usual) {
            // The longer one that he found is one more.
            f.mags.all.push(Magazine { gun, size: usual, rounds: 0, kind: chosen });
        }
        let mut over = f.mags.all.iter().filter(|m| m.gun == gun && m.kind == chosen).map(|m| u32::from(m.rounds)).sum::<u32>().saturating_sub(f.spare);
        for m in f.mags.all.iter_mut().rev().filter(|m| m.gun == gun && m.kind == chosen) {
            let less = over.min(u32::from(m.rounds));
            (m.rounds, over) = (m.rounds - less as u8, over - less);
        }
    }

    /// The fullest one with rounds to hand, those of the vest before those of the bag unless these have hardly any.
    fn best_magazine(&self, i: usize) -> Option<usize> {
        let (f, chosen) = (&self.fighters[i], self.kinds_of(i).0);
        let pouches = Magazines::pouches(f.vest);
        let of = |from: std::ops::Range<usize>| from.filter(|n| { let m = f.mags.all[*n]; m.gun == f.gun && m.kind == chosen && m.rounds > 0 }).max_by_key(|n| (f.mags.all[*n].rounds, std::cmp::Reverse(*n)));
        let n = f.mags.all.len();
        let (vest, bag) = (of(0..pouches.min(n)), of(pouches.min(n)..n));
        let rounds = |n: Option<usize>| n.map_or(0, |n| u32::from(f.mags.all[n].rounds));
        if rounds(vest) >= ENOUGH.min(u32::from(f.mags.all.first().map_or(0, |m| m.size))) || rounds(vest) >= rounds(bag) { vest } else { bag }
    }

    /// The key for loading. `time`: what the gun and his wounds make of it.
    pub(super) fn loads_a_magazine(&mut self, i: usize, hastes: bool, time: impl Fn(&super::world::Fighter) -> u32) {
        self.sorts_magazines(i);
        let (step, (chosen, loaded)) = (self.step, self.kinds_of(i));
        let f = &self.fighters[i];
        if !f.armed || f.kit.change > 0 || f.swims && f.moving {
            return;
        }
        if f.reload_left > 0 {
            return;
        }
        let best = self.best_magazine(i);
        let rounds = best.map_or(0, |n| u32::from(f.mags.all[n].rounds));
        let better = rounds > f.mag || rounds > 0 && loaded != chosen;
        if f.mags.pressing.is_some() && (rounds < ENOUGH.min(f.kit.parts.holds(f.gun)) && self.loose(i) > 0 || !better) {
            return;
        }
        if better {
            let n = best.expect("it has rounds");
            let slow = n >= Magazines::pouches(f.vest);
            let (at, empty) = (f.chest(), f.mag == 0);
            let takes = (time(f) as f32 * if hastes { QUICK } else { 1.0 }) as u32 + if slow { FROM_BAG } else { 0 };
            let f = &mut self.fighters[i];
            (f.reload_left, f.mags.pressing, f.mags.taking) = (takes, None, Some((n, step, hastes)));
            f.mags.did[usize::from(slow)] += 1;
            if i == self.seat() {
                self.tally.reloads += u32::from(empty);
            }
            self.sound(SoundKind::Reload, i, at);
            return;
        }
        if let Some(next) = self.presses_next(i) {
            self.fighters[i].mags.pressing = Some(next);
        }
    }

    /// Where the next rounds would go, if there is anything to do. Never a magazine into the gun: that only the key does.
    fn presses_next(&mut self, i: usize) -> Option<Pressing> {
        let (chosen, loaded) = self.kinds_of(i);
        let f = &self.fighters[i];
        let begins = |slot| Some(Pressing { slot, left: HANDS_FULL + PRESS });
        // Hardly anything is in the gun and nothing better anywhere: what there is goes into that which was in it.
        let own = loaded == chosen && f.spare > 0 && f.mag < f.mags.size_in(f.gun, f.kit.parts.holds(f.gun));
        let idle = self.loose(i) == 0 && self.donor(i, OF_THE_GUN).is_none();
        if own && (f.mag < ENOUGH || idle) {
            return begins(OF_THE_GUN);
        }
        if idle {
            return None;
        }
        // Into one that has some of this kind, else into an empty one, else one of another kind is emptied for it.
        let f = &mut self.fighters[i];
        let fits = |m: &Magazine| m.gun == f.gun && m.rounds < m.size;
        let slot = (0..f.mags.all.len()).filter(|n| fits(&f.mags.all[*n]) && f.mags.all[*n].kind == chosen && f.mags.all[*n].rounds > 0).max_by_key(|n| f.mags.all[*n].rounds);
        let slot = slot.or_else(|| f.mags.all.iter().position(|m| fits(m) && m.rounds == 0));
        let slot = slot.or_else(|| if loaded != chosen { f.mags.all.iter().position(|m| m.gun == f.gun && m.kind != chosen) } else { None });
        if let Some(slot) = slot {
            let m = &mut f.mags.all[slot];
            if m.kind != chosen {
                (m.kind, m.rounds) = (chosen, 0);
            }
            return begins(slot);
        }
        // All others are full, or full of another kind.
        if own { begins(OF_THE_GUN) } else { None }
    }

    /// With nothing loose left: the one with the fewest rounds, which go into fuller ones. None if there is no second one that is not full.
    fn donor(&self, i: usize, slot: usize) -> Option<usize> {
        let (f, chosen) = (&self.fighters[i], self.kinds_of(i).0);
        let part = |m: &Magazine| m.gun == f.gun && m.kind == chosen && m.rounds > 0 && m.rounds < m.size;
        let all: Vec<usize> = (0..f.mags.all.len()).filter(|n| part(&f.mags.all[*n])).collect();
        all.iter().copied().filter(|n| *n != slot).min_by_key(|n| f.mags.all[*n].rounds).filter(|_| all.len() > 1)
    }

    /// The new one is in.
    pub(super) fn magazine_is_in(&mut self, i: usize) {
        let Some((slot, _, quick)) = self.fighters[i].mags.taking.take() else { return };
        let (chosen, loaded) = self.kinds_of(i);
        let Some(slot) = Some(slot).filter(|n| self.fighters[i].mags.all.get(*n).is_some_and(|m| m.gun == self.fighters[i].gun && m.kind == chosen)) else { return };
        let f = &mut self.fighters[i];
        let new = f.mags.all[slot];
        let rounds = u32::from(new.rounds).min(f.spare);
        let old = Magazine { gun: f.gun, size: f.mags.size_in(f.gun, f.kit.parts.holds(f.gun)).max(f.mag) as u8, rounds: f.mag as u8, kind: loaded };
        f.spare -= rounds;
        f.mag = rounds;
        f.mags.in_gun[usize::from(f.gun % 4)] = new.size;
        if quick {
            f.mags.did[2] += 1;
            f.mags.all.remove(slot);
        } else {
            f.mags.all[slot] = old;
        }
        let hand = usize::from(f.kit.second);
        if let Some(r) = self.raid.as_mut() {
            r.pouch.loaded[hand] = chosen;
        }
        if !quick {
            // What is still in the old one is his as before.
            if self.raid.is_some() { self.adds_rounds(loaded, i32::from(old.rounds)) } else { self.fighters[i].spare += u32::from(old.rounds) }
        }
    }

    fn fills_the_guns_own(&mut self, i: usize, p: Pressing) {
        let (chosen, loaded) = self.kinds_of(i);
        let loose = self.loose(i);
        let f = &mut self.fighters[i];
        if !f.armed || chosen != loaded || f.spare == 0 || f.mag >= f.mags.size_in(f.gun, f.kit.parts.holds(f.gun)) {
            f.mags.pressing = None;
            return;
        }
        if p.left > 1 {
            f.mags.pressing = Some(Pressing { left: p.left - 1, ..p });
            return;
        }
        if loose == 0 {
            let gun = f.gun;
            if let Some(m) = f.mags.all.iter_mut().filter(|m| m.gun == gun && m.kind == chosen && m.rounds > 0).min_by_key(|m| m.rounds) {
                m.rounds -= 1;
            }
        }
        (f.mag, f.spare, f.mags.pressing) = (f.mag + 1, f.spare - 1, Some(Pressing { left: PRESS, ..p }));
        f.mags.did[3] += 1;
        let at = f.chest();
        self.sound(SoundKind::Press, i, at);
    }

    /// One step of pressing rounds into a magazine.
    pub(super) fn presses_rounds(&mut self, i: usize) {
        let f = &self.fighters[i];
        let Some(p) = f.mags.pressing else { return };
        let busy = f.reload_left > 0 || f.heal_left > 0 || f.throw_left > 0 || f.kit.change > 0 || f.swims || f.momentum.fast() > 3.6 || f.shaken.hold() > 0.3;
        if p.slot == OF_THE_GUN && !busy {
            return self.fills_the_guns_own(i, p);
        }
        let goes_on = f.armed && f.mags.all.get(p.slot).is_some_and(|m| m.gun == f.gun && m.kind == self.kinds_of(i).0 && m.rounds < m.size);
        let donor = if self.loose(i) == 0 { self.donor(i, p.slot) } else { None };
        if busy || !goes_on || self.loose(i) == 0 && donor.is_none() {
            self.fighters[i].mags.pressing = None;
            return;
        }
        let (at, f) = (f.chest(), &mut self.fighters[i]);
        if p.left > 1 {
            f.mags.pressing = Some(Pressing { left: p.left - 1, ..p });
            return;
        }
        if let Some(n) = donor {
            f.mags.all[n].rounds -= 1;
        }
        let m = &mut f.mags.all[p.slot];
        m.rounds += 1;
        f.mags.did[3] += 1;
        let full = m.rounds == m.size;
        f.mags.pressing = (!full).then_some(Pressing { left: PRESS, ..p });
        self.sound(SoundKind::Press, i, at);
        if full {
            // And the next one, as long as there is one: pressed, never put into the gun.
            self.fighters[i].mags.pressing = self.presses_next(i).map(|p| Pressing { left: PRESS, ..p });
        }
    }
}

/// Over the number of rounds: a bar for every magazine, as full as it is, white in the vest and brown in the bag, and how many rounds are loose. The plate has an
/// orange rim on the left while he presses them in.
const PLATE: (usize, usize, usize, usize) = (MAG_AT.0 - 50, MAG_AT.1 - 32, 150, 24);
const MOST: usize = 4;
const WIDE: usize = 9;
const HIGH: usize = 16;
const DARK: [f32; 3] = [30.0; 3];
const HOLLOW: [f32; 3] = [78.0, 80.0, 84.0];
const INK: [[f32; 3]; 2] = [[232.0; 3], [206.0, 150.0, 80.0]];
const PRESSES: [f32; 3] = [240.0, 130.0, 40.0];
const LOOSE: (usize, usize, usize) = (PLATE.0 + 146, PLATE.1 + 5, 3);

fn bar_at(n: usize, bag: bool) -> (usize, usize) {
    (PLATE.0 + 6 + (n + if bag { MOST } else { 0 }) * (WIDE + 3) + if bag { 4 } else { 0 }, PLATE.1 + 4)
}

/// What the plate says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MagazineSigns {
    /// How full each is, 0 to 1.
    pub vest: Vec<f32>,
    pub bag: Vec<f32>,
    pub loose: u32,
    pub pressing: bool,
}

impl MagazineSigns {
    /// There is something to do for a quiet minute.
    pub fn wants_pressing(&self) -> bool {
        let part = self.vest.iter().chain(&self.bag).filter(|m| **m > 0.0 && **m < 0.93).count();
        self.loose > 0 && self.vest.iter().chain(&self.bag).any(|m| *m < 0.93) || part > 1
    }
}

pub fn read(frame: &GameFrame) -> Option<MagazineSigns> {
    if !super::bodycam_eyes::written_on(frame, PLATE) {
        return None;
    }
    let near = |x: usize, y: usize, c: [f32; 3]| frame.pixel(x as u32, y as u32).iter().zip(c).all(|(p, c)| (f32::from(*p) - c).abs() < 45.0);
    let bars = |bag: bool| -> Vec<f32> {
        (0..MOST).map_while(|n| {
            let (x, y) = bar_at(n, bag);
            let full = (0..HIGH).filter(|k| near(x + WIDE / 2, y + k, INK[usize::from(bag)])).count();
            let hollow = (0..HIGH).filter(|k| near(x + WIDE / 2, y + k, HOLLOW)).count();
            (full + hollow > HIGH * 2 / 3).then_some(full as f32 / HIGH as f32)
        }).collect()
    };
    let (vest, bag) = (bars(false), bars(true));
    if vest.is_empty() && bag.is_empty() {
        return None;
    }
    Some(MagazineSigns { vest, bag, loose: read_number(frame, LOOSE, [240; 3]).unwrap_or(0), pressing: near(PLATE.0 + 3, PLATE.1 + 12, PRESSES) })
}

/// Where it stands, for who bends a picture (bodycam_eyes.rs).
pub(super) fn place(frame: &GameFrame) -> Option<[usize; 4]> {
    read(frame).map(|_| [PLATE.0, PLATE.1, PLATE.2, PLATE.3])
}

impl View<'_> {
    pub(super) fn magazine_signs(&mut self) {
        let game = self.game;
        let (i, me) = (game.seat(), game.player());
        if !game.has_magazines(i) || !me.armed || me.mags.all.iter().all(|m| m.gun != me.gun) {
            return;
        }
        const { assert!(PLATE.0 + PLATE.2 < FRAME_W as usize) };
        self.fill(PLATE.0, PLATE.1, PLATE.2, PLATE.3, DARK);
        if me.mags.pressing.is_some() {
            self.fill(PLATE.0 + 2, PLATE.1 + 4, 3, HIGH, PRESSES);
        }
        let pouches = Magazines::pouches(me.vest);
        for bag in [false, true] {
            let all = me.mags.all.iter().enumerate().filter(|(n, m)| (*n >= pouches) == bag && m.gun == me.gun).take(MOST);
            for (n, (_, m)) in all.enumerate() {
                let (x, y) = bar_at(n, bag);
                let full = if m.rounds == 0 { 0 } else { (usize::from(m.rounds) * HIGH).div_ceil(usize::from(m.size)).min(HIGH) };
                self.fill(x, y, WIDE, HIGH, HOLLOW);
                self.fill(x, y + HIGH - full, WIDE, full, INK[usize::from(bag)]);
            }
        }
        self.number(LOOSE.0, LOOSE.1, game.loose(i).min(999), LOOSE.2, [240.0; 3]);
    }
}

#[cfg(test)]
mod tests {
    use super::super::video::streamed;
    use super::super::{BattleConfig, Level, StepInput};
    use super::*;

    fn with(mags: &[(u8, u8)], mag: u32, spare: u32, vest: bool) -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, bots_play: Level::Low, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green, b.air, b.descent) = (true, true, None, None, Default::default());
        b.clear_field();
        b.stand(0, (200.0, 100.0), 0);
        b.stand(1, (300.0, 300.0), 0);
        let f = &mut b.fighters[0];
        (f.armed, f.gun, f.mag, f.spare, f.vest) = (true, 0, mag, spare, vest);
        f.mags.all = mags.iter().map(|(size, rounds)| Magazine { gun: 0, size: *size, rounds: *rounds, kind: 0 }).collect();
        b
    }

    fn until_loaded(b: &mut Battle) -> u64 {
        let from = b.step;
        b.act_unseen(&[StepInput::hold(&["r"], 1)]).unwrap();
        while b.fighters[0].reload_left > 0 {
            b.act_unseen(&[StepInput::wait(1)]).unwrap();
            assert!(b.step < from + 600);
        }
        b.step - from
    }

    #[test]
    fn the_gun_has_what_was_in_the_magazine_and_the_old_one_keeps_its_rounds() {
        let mut b = with(&[(30, 17), (30, 24), (20, 5)], 9, 46, true);
        until_loaded(&mut b);
        let f = &b.fighters[0];
        assert_eq!((f.mag, f.spare), (24, 31));
        assert_eq!(f.mags.all.iter().map(|m| m.rounds).collect::<Vec<_>>(), [17, 9, 5]);
        // Nothing better is there and nothing is loose: what is left in them goes together.
        assert_eq!(until_loaded(&mut b), 1);
        assert!(b.fighters[0].mags.pressing.is_some_and(|p| p.slot == 0) && b.fighters[0].mag == 24);
    }

    #[test]
    fn out_of_the_bag_it_takes_longer_and_in_haste_it_is_quicker_and_costs_the_old_one() {
        let vest = until_loaded(&mut with(&[(30, 30)], 3, 30, true));
        // Without a vest there is one pocket.
        let mut b = with(&[(30, 0), (30, 30)], 3, 30, false);
        let bag = until_loaded(&mut b);
        assert!(bag >= vest + u64::from(FROM_BAG) - 2 && b.fighters[0].mag == 30, "{vest} {bag}");
        let mut b = with(&[(30, 30)], 3, 30, true);
        let from = b.step;
        b.act_unseen(&[StepInput::hold(&["LeftShift", "r"], 1)]).unwrap();
        while b.fighters[0].reload_left > 0 {
            b.act_unseen(&[StepInput::wait(1)]).unwrap();
        }
        let quick = b.step - from;
        let f = &b.fighters[0];
        assert!(quick < vest * 9 / 10 && f.mag == 30 && f.spare == 0 && f.mags.all.is_empty(), "{quick} {vest} {:?}", f.mags);
    }

    #[test]
    fn loose_rounds_are_pressed_in_one_by_one_and_a_shot_breaks_it_off() {
        let mut b = with(&[(30, 0), (20, 0)], 12, 40, true);
        b.act_unseen(&[StepInput::hold(&["r"], 1), StepInput::wait(HANDS_FULL + PRESS * 8)]).unwrap();
        let f = &b.fighters[0];
        assert!((7..=9).contains(&f.mags.all[0].rounds) && f.spare == 40 && f.mags.pressing.is_some(), "{:?}", f.mags);
        let had = f.mags.all[0].rounds;
        b.act_unseen(&[StepInput { buttons: vec!["0".into()], ..StepInput::hold(&[], 3) }]).unwrap();
        assert!(b.fighters[0].mags.pressing.is_none() && b.fighters[0].mags.all[0].rounds <= had + 1);
        // All of it: both full, and nothing of forty is lost.
        let mag = b.fighters[0].mag;
        for _ in 0..40 {
            b.act_unseen(&[StepInput::hold(&["r"], 1), StepInput::wait(30)]).unwrap();
        }
        let f = &b.fighters[0];
        assert_eq!(f.mag + f.spare, mag + 40, "{:?}", f.mags);
        assert!(f.mag >= 20 && f.mags.all.iter().map(|m| u32::from(m.rounds)).sum::<u32>() == f.spare, "{} {:?}", f.mag, f.mags);
    }

    #[test]
    fn with_less_in_the_last_one_than_in_the_gun_all_of_it_goes_into_the_gun() {
        let mut b = with(&[(30, 5), (30, 0)], 8, 5, true);
        for _ in 0..12 {
            b.act_unseen(&[StepInput::hold(&["r"], 1), StepInput::wait(12)]).unwrap();
        }
        let f = &b.fighters[0];
        assert!(f.mag == 13 && f.spare == 0 && f.mags.all.iter().all(|m| m.rounds == 0), "{} {} {:?}", f.mag, f.spare, f.mags);
    }

    #[test]
    fn a_magazine_that_is_full_is_not_put_into_the_gun_by_itself() {
        let mut b = with(&[(30, 27)], 12, 40, true);
        b.act_unseen(&[StepInput::hold(&["r"], 1)]).unwrap();
        while b.fighters[0].reload_left > 0 {
            b.act_unseen(&[StepInput::wait(1)]).unwrap();
        }
        // The old one, of twelve, is filled from the thirteen loose ones; the gun keeps what it has.
        b.act_unseen(&[StepInput::hold(&["r"], 1), StepInput::wait(HANDS_FULL + PRESS * 20)]).unwrap();
        let f = &b.fighters[0];
        assert!(f.mag == 27 && f.reload_left == 0 && f.mags.taking.is_none() && f.mags.all[0].rounds == 25, "{} {:?}", f.mag, f.mags);
    }

    #[test]
    fn thrown_away_magazines_do_not_come_back() {
        let mut b = with(&[(30, 30)], 3, 30, true);
        b.act_unseen(&[StepInput::hold(&["LeftShift", "r"], 1), StepInput::wait(200)]).unwrap();
        assert!(b.fighters[0].mags.all.is_empty() && b.fighters[0].mag == 30, "{:?}", b.fighters[0].mags);
    }

    #[test]
    fn what_is_left_in_two_goes_into_one() {
        let mut b = with(&[(30, 12), (30, 9), (30, 30)], 30, 51, true);
        b.act_unseen(&[StepInput::hold(&["r"], 1), StepInput::wait(HANDS_FULL + PRESS * 9 + 4)]).unwrap();
        let f = &b.fighters[0];
        assert_eq!((f.mags.all.iter().map(|m| m.rounds).collect::<Vec<_>>(), f.spare, f.mags.pressing), (vec![21, 0, 30], 51, None));
    }

    #[test]
    fn the_plate_is_read_as_it_is_written() {
        let b = with(&[(30, 30), (30, 15), (20, 0), (45, 45)], 12, 97, true);
        let said = read(&b.frame()).expect("a plate");
        assert_eq!((said.loose, said.pressing, said.vest.len(), said.bag.len()), (7, false, 3, 1));
        assert!(said.vest[0] > 0.95 && (said.vest[1] - 0.5).abs() < 0.1 && said.vest[2] == 0.0 && said.bag[0] > 0.95 && said.wants_pressing(), "{said:?}");
        let through = read(&streamed(&b.frame(), 10.0)).expect("a plate");
        assert!(through.loose == 7 && through.vest.iter().zip(&said.vest).all(|(a, b)| (a - b).abs() < 0.13), "{through:?}");
    }
}
