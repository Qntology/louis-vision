//! How guns are really fitted out, by the gun and by what it fires: with `parts_fit`, in place of the tables of the official game in kit.rs. Our own rules,
//! for a field and for raids. What was read for it, with every source and with what is assumed, stands in gun_rules.md beside the notes of the lap.
//!
//! The four guns stand for four classes, each with a cartridge of its own, so that the number of the gun is that of its rounds too:
//! 0 a 5.56x45 carbine with a flat top and rails about its fore-end, 1 a 7.62x39 rifle of the AK kind with wood about its barrel, 2 a .45 submachine gun
//! with short rails, 3 a 7.62x51 battle rifle that fires single rounds.

use std::collections::HashMap;

use sandbox_world::rng::Rng;

use super::kit::{
    worth_by, Does, Find, Holds, Lying, Near, Parts, Piece, COMPENSATOR, DOT, FOUR, GRIP, HIDER, HOLO, LAMP, LASER, LIGHT, LONGER, MAGAZINE, MUZZLE, QUICK, SIGHT, SILENCER, SIX, SLOTS,
    THREE, TWO, UPRIGHT, ANGLED,
};
use super::world::{Battle, BattleConfig, Fighter, Loot, LootKind};

pub const CALIBRES: usize = 4;
/// Made for a flat rail, wherever there is one: not for the one kind of gun.
pub const RAILED: u8 = 4;

/// What goes on which gun at all, if it is the right one of its kind (see [`made_for`]).
const FITS: [[&[u8]; SLOTS]; CALIBRES] = [
    // A flat top: dots for near, three and four powers for the 500 m that the round is good for. The one that turns is the 1 to 6 power sight that the
    // army chose for this very carbine.
    [&[DOT, HOLO, TWO, THREE, FOUR, SIX], &[COMPENSATOR, HIDER, SILENCER], &[UPRIGHT, ANGLED, LIGHT], &[LONGER, QUICK], &[LAMP, LASER]],
    // Sights stand on a mount at its left side: dots and up to four powers were made for that. Six are more than its 300 m ask for.
    [&[DOT, HOLO, TWO, THREE, FOUR], &[COMPENSATOR, HIDER, SILENCER], &[UPRIGHT, ANGLED, LIGHT], &[LONGER, QUICK], &[LAMP, LASER]],
    // Good for 65 m: nothing that magnifies. Lugs at the muzzle hold a suppressor and nothing else; its maker has no magazine for more than 25.
    [&[DOT, HOLO], &[SILENCER], &[UPRIGHT, ANGLED, LIGHT], &[QUICK], &[LAMP, LASER]],
    // A rail on the cover of the receiver holds any sight. Its fore-end has no rail for a grip: what such rifles have there is a bipod.
    [&[DOT, HOLO, TWO, THREE, FOUR, SIX], &[COMPENSATOR, HIDER, SILENCER], &[], &[LONGER, QUICK], &[LAMP, LASER]],
];

pub fn goes_on(gun: u8, slot: usize, kind: u8) -> bool {
    FITS[gun as usize % CALIBRES][slot].contains(&kind)
}

/// For what the part on this gun is made. Threads and wells differ from gun to gun, so a muzzle and a magazine belong to one. A sight or a grip for the
/// AK comes with the mount or the railed fore-end that it needs there, and with that it goes on nothing else. Lamps are clamped on anything.
pub fn made_for(gun: u8, slot: usize) -> Option<u8> {
    match slot {
        MUZZLE | MAGAZINE => Some(gun),
        SIGHT | GRIP => Some(if gun == 1 { 1 } else { RAILED }),
        _ => None,
    }
}

/// `make`: what the sign beside it says; none: nothing is known, and it goes on whatever such a part can go on.
pub fn fits(gun: u8, slot: usize, kind: u8, make: Option<u8>) -> bool {
    goes_on(gun, slot, kind) && make.is_none_or(|m| made_for(gun, slot).is_none_or(|own| own == m))
}

/// What a gun of its kind has on it in the hands of somebody who prepared himself: a dot and a grip, the slanted end of the AKM, a holo sight, and the four
/// powers and the flash hider of the old battle rifle.
pub fn usual(gun: u8) -> Parts {
    Parts([[DOT, 0, UPRIGHT, 0, 0], [0, COMPENSATOR, 0, 0, 0], [HOLO, 0, 0, 0, 0], [FOUR, HIDER, 0, 0, 0]][gun as usize % CALIBRES])
}

/// Kilograms with a full magazine: 3.5, 3.3 and 2.65 and 4.34 published for the carbine loaded and the others without rounds, the rest reckoned.
const KG: [f32; CALIBRES] = [3.5, 4.1, 3.2, 5.0];
/// Kilograms of each part. Published: 0.34 a four power sight, 0.30 a three power one, 0.3 to 0.5 a suppressor. The others are assumed.
const PART_KG: [[f32; 7]; SLOTS] = [[0.0, 0.15, 0.30, 0.25, 0.30, 0.34, 0.65], [0.0, 0.10, 0.08, 0.45, 0.0, 0.0, 0.0], [0.0, 0.12, 0.08, 0.08, 0.0, 0.0, 0.0], [0.0, 0.18, 0.05, 0.0, 0.0, 0.0, 0.0], [0.0, 0.15, 0.10, 0.0, 0.0, 0.0, 0.0]];
/// The mount at the side of the AK, and its railed fore-end in place of the wood. Assumed.
const MOUNT_KG: f32 = 0.18;

pub fn kg(gun: u8, parts: Parts) -> f32 {
    let on: f32 = (0..SLOTS).map(|s| PART_KG[s][parts.0[s] as usize % 7]).sum();
    let mounts = if gun == 1 { f32::from(u8::from(parts.0[SIGHT] > 0) + u8::from(parts.0[GRIP] > 0)) * MOUNT_KG } else { 0.0 };
    KG[gun as usize % CALIBRES] + on + mounts
}

/// How far a shot carries through a suppressor, of what it does without. The round of the .45 is slower than sound, and little is left of it; that of a
/// rifle still cracks along its way. Published is the crack, and for suppressed rounds slower than sound 10 to 12 dB less. In metres it is assumed: 70 and 200 of 450.
pub fn carries(gun: u8) -> f32 {
    if gun == 2 { 0.15 } else { 0.45 }
}

/// What is left at a distance of what a gun is worth, beyond what the flight of its rounds takes: their harm, and the farther, the less of its time a gun that
/// fires on can fire on: some rounds, and the aim is taken again. From 40 to 120 m it goes down to 0.55, after bursts of three rounds and the time their
/// climb needs to settle (arms.rs).
pub fn reaches(gun: u8, metres: f32) -> f32 {
    let bursts = if super::real::GUNS[gun as usize % CALIBRES].auto { 1.0 - 0.45 * ((metres - 40.0) / 80.0).clamp(0.0, 1.0) } else { 1.0 };
    bursts * super::fly::Flies::of(gun).harm_left(metres)
}

/// From where and how far somebody uses the sights of a gun of the class. Assumed.
pub fn sights_from_to(gun: u8) -> (f32, f32) {
    [(100.0, 400.0), (100.0, 300.0), (50.0, 150.0), (80.0, 400.0)][gun as usize % CALIBRES]
}

/// For what distances each class is fitted out: near, middle and far. Assumed, after the reach of its round.
const USED: [[(f32, f32); 3]; CALIBRES] = [[(12.0, 0.35), (40.0, 0.35), (90.0, 0.30)], [(12.0, 0.45), (40.0, 0.35), (90.0, 0.20)], [(12.0, 0.65), (40.0, 0.35), (90.0, 0.0)], [(12.0, 0.15), (40.0, 0.30), (120.0, 0.55)]];

/// How good it is for what it is used for. Only the same gun with other parts is set beside it.
pub fn worth_as_used(p: &Piece) -> f32 {
    USED[p.gun as usize % CALIBRES].iter().map(|(far, part)| part * worth_by(p.gun, p.parts, *far, true) / worth_by(p.gun, Parts::default(), *far, true)).sum()
}

/// So many rounds are enough for a gun to be worth what it is; with only a few it is worth little more than half, and without any next to nothing: then
/// every gun with something in it is a better one. Assumed.
const PLENTY: f32 = 60.0;

pub fn by_its_rounds(rounds: u32) -> f32 {
    if rounds == 0 { 0.1 } else { 0.55 + 0.45 * (rounds as f32 / PLENTY).min(1.0) }
}

impl Parts {
    /// The same with the weight of everything: with equal strength what is heavier comes up later, by the root of it. Handling beyond that is not known.
    pub fn does_on(&self, gun: u8) -> Does {
        let mut all = self.does();
        if self.0[SIGHT] == SIX {
            // That it is slow is in its weight here.
            all.comes_up *= 0.8;
        }
        all.comes_up *= (kg(gun, *self) / KG[0]).sqrt();
        all
    }

    /// By the rules of this file or those of the official game.
    pub fn may(gun: u8, slot: usize, kind: u8, fit: bool) -> bool {
        if fit { goes_on(gun, slot, kind) } else { Parts::goes_on(gun, slot, kind) }
    }
}

impl BattleConfig {
    /// What is on a gun that somebody has from the beginning.
    pub(super) fn begins_with(&self, gun: u8) -> Parts {
        if self.parts_fit { usual(gun) } else { Parts::default() }
    }

    /// Rounds are counted by what they are for. Not in a raid: there cartons are of a kind for armour and not for a gun (rounds.rs).
    pub fn calibres(&self) -> bool {
        self.parts_fit && self.parts && self.mode.is_zone()
    }
}

impl Holds {
    pub fn spare_for(&self, gun: u8) -> u32 {
        self.rounds.map_or(self.spare, |r| r[gun as usize % CALIBRES])
    }

    /// He has a gun or two, and not a round for any of them.
    pub fn is_out_of_rounds(&self) -> bool {
        let empty = |p: Piece| p.mag + self.spare_for(p.gun) == 0;
        self.rounds.is_some() && self.hand.is_some_and(empty) && self.other.is_none_or(empty)
    }

    /// Whether rounds that lie there go into a gun of his. Who has none yet takes some along for the one he will find.
    pub fn wants_rounds(&self, gun: u8) -> bool {
        let Some(rounds) = self.rounds else { return true };
        match (self.hand, self.other) {
            (None, None) => (rounds[gun as usize % CALIBRES] as f32) < PLENTY,
            (a, b) => a.into_iter().chain(b).any(|p| p.gun == gun),
        }
    }
}

impl Fighter {
    /// Rounds come to those for the gun in his hands, or to the others that he carries.
    pub(super) fn gets_calibre(&mut self, gun: u8, n: u32) {
        if self.armed && self.gun == gun { self.spare += n } else { self.kit.rounds[gun as usize % CALIBRES] += n }
    }

    /// Before a gun comes into his hands: those at hand go to the others, and those for the new one come.
    pub(super) fn sorts_rounds(&mut self, gun: u8) {
        if self.armed {
            self.kit.rounds[self.gun as usize % CALIBRES] += std::mem::take(&mut self.spare);
        }
        self.spare += std::mem::take(&mut self.kit.rounds[gun as usize % CALIBRES]);
    }

    /// All he has beside the guns, by what it is for.
    pub fn rounds_by_calibre(&self) -> [u32; CALIBRES] {
        let mut all = self.kit.rounds;
        if self.armed {
            all[self.gun as usize % CALIBRES] += self.spare;
        }
        all
    }
}

impl Battle {
    /// For what a thing that lies there is made, as far as its sign says it: a gun by its number, or [`RAILED`].
    pub(super) fn make_of(&self, near: Near) -> Option<u8> {
        match near {
            Near::Loot(n) => self.make_of_loot(&self.loot[n]),
            Near::Lying(n) => self.makes.get(&n).copied().filter(|_| self.config.parts_fit),
        }
    }

    pub(super) fn make_of_loot(&self, l: &Loot) -> Option<u8> {
        (l.kind == LootKind::Ammo && self.config.calibres() || l.kind == LootKind::Scope && self.config.parts_fit).then_some(l.gun)
    }

    /// Whether somebody would take up what lies there, by the rule that the bots and the player go by.
    pub fn has_use_for(&self, i: usize, lying: usize) -> bool {
        self.holds(i).wants_made(&self.lying[lying].what, self.make_of(Near::Lying(lying))) != super::kit::Want::Leave
    }

    /// Lays a part or a thing of before at a place, for a picture or a count; `make`: for what it is.
    pub fn lays(&mut self, what: Find, make: Option<u8>, at: [f32; 3]) {
        if let Some(m) = make {
            self.makes.insert(self.lying.len(), m);
        }
        self.lying.push(Lying { what, at, taken: false });
    }

    /// The part that is about to fall off a gun: whoever finds it is told for what it is.
    pub(super) fn notes_make(&mut self, gun: u8, slot: usize) {
        if let Some(make) = made_for(gun, slot).filter(|_| self.config.parts_fit) {
            self.makes.insert(self.lying.len(), make);
        }
    }
}

/// So near a gun rounds are for it. In the original, too, rounds lie beside their gun; how near is assumed.
const BESIDE_M: f32 = 9.0;
/// How often each gun lies about, of eight (world.rs).
const OFTEN: [u32; CALIBRES] = [3, 2, 2, 1];

fn one_of(dice: &mut Rng, may: impl Fn(u8) -> bool) -> u8 {
    let often = |g: u8| if may(g) { OFTEN[g as usize] } else { 0 };
    let mut left = dice.below((0..CALIBRES as u8).map(often).sum::<u32>().max(1));
    (0..CALIBRES as u8).find(|g| { let n = often(*g); let here = left < n; left = left.saturating_sub(n); here }).unwrap_or(0)
}

/// Says of the rounds and the parts that lie about for what they are, with dice of its own: nothing lies elsewhere for it.
pub(super) fn marks(seed: u64, loot: &mut [Loot], lying: &[Lying]) -> HashMap<usize, u8> {
    let mut dice = Rng::new(seed ^ 0x6669_7473);
    let guns: Vec<([f32; 3], u8)> = loot.iter().filter(|l| l.kind == LootKind::Rifle).map(|l| ([l.x, l.y, l.z], l.gun)).collect();
    // By squares of that side: on a big island there are thousands.
    let square = |x: f32, z: f32| ((x / BESIDE_M) as i32, (z / BESIDE_M) as i32);
    let mut near: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (n, (at, _)) in guns.iter().enumerate() {
        near.entry(square(at[0], at[2])).or_default().push(n);
    }
    // One of four sights and grips has with it what the AK needs, as one gun of four is one.
    let rail = |dice: &mut Rng| if dice.below(4) == 0 { 1 } else { RAILED };
    for l in loot.iter_mut() {
        match l.kind {
            LootKind::Ammo => {
                let other = one_of(&mut dice, |_| true);
                let (a, b) = square(l.x, l.z);
                let about = (-1..=1).flat_map(|p| (-1..=1).map(move |q| (a + p, b + q))).filter_map(|s| near.get(&s)).flatten();
                let far = |n: usize| { let at = guns[n].0; (at[0] - l.x).hypot(at[2] - l.z) + 2.0 * (at[1] - l.y).abs() };
                l.gun = about.map(|n| (far(*n), guns[*n].1)).filter(|g| g.0 < BESIDE_M).min_by(|a, b| a.0.total_cmp(&b.0)).map_or(other, |g| g.1);
            }
            LootKind::Scope => l.gun = rail(&mut dice),
            _ => {}
        }
    }
    let mut makes = HashMap::new();
    for (n, l) in lying.iter().enumerate() {
        let Find::Part { slot, kind } = l.what else { continue };
        let make = match slot as usize {
            MUZZLE | MAGAZINE => one_of(&mut dice, |g| goes_on(g, slot as usize, kind)),
            GRIP => rail(&mut dice),
            SIGHT if goes_on(1, SIGHT, kind) => rail(&mut dice),
            SIGHT => RAILED,
            _ => continue,
        };
        makes.insert(n, make);
    }
    makes
}

#[cfg(test)]
mod tests {
    use super::super::kit::{worth, Want, KINDS, RAIL};
    use super::super::kit_signs;
    use super::super::player::read_signs;
    use super::super::senses::Numb;
    use super::super::survivor::{play_on, Survivor, Told};
    use super::super::video::streamed;
    use super::super::{Level, StepInput};
    use super::*;
    use rayon::prelude::*;

    /// gun_rules.md, line by line: y goes on, m goes on with a mount or a fore-end of its own, - does not.
    const TABLE: [(usize, u8, &str); 16] = [
        (SIGHT, DOT, "ymyy"), (SIGHT, HOLO, "ymyy"), (SIGHT, TWO, "ym-y"), (SIGHT, THREE, "ym-y"), (SIGHT, FOUR, "ym-y"), (SIGHT, SIX, "y--y"),
        (MUZZLE, COMPENSATOR, "yy-y"), (MUZZLE, HIDER, "yy-y"), (MUZZLE, SILENCER, "yyyy"),
        (GRIP, UPRIGHT, "ymy-"), (GRIP, ANGLED, "ymy-"), (GRIP, LIGHT, "ymy-"),
        (MAGAZINE, LONGER, "yy-y"), (MAGAZINE, QUICK, "yyyy"), (RAIL, LAMP, "yyyy"), (RAIL, LASER, "yyyy"),
    ];

    #[test]
    fn every_part_goes_on_every_gun_as_the_table_says() {
        assert_eq!(TABLE.len(), KINDS.iter().map(|k| *k as usize).sum::<usize>());
        for (slot, kind, says) in TABLE {
            for (gun, c) in says.chars().enumerate() {
                let g = gun as u8;
                assert_eq!(goes_on(g, slot, kind), c != '-', "gun {gun} slot {slot} kind {kind}");
                for make in 0..=RAILED {
                    let own = match slot { MUZZLE | MAGAZINE => make == g, RAIL => true, _ => make == if c == 'm' { 1 } else { RAILED } };
                    assert_eq!(fits(g, slot, kind, Some(make)), c != '-' && own, "gun {gun} slot {slot} kind {kind} made for {make}");
                }
            }
        }
        for gun in 0..4u8 {
            assert!((0..SLOTS).all(|s| usual(gun).0[s] == 0 || goes_on(gun, s, usual(gun).0[s])), "what gun {gun} begins with");
        }
    }

    /// Two on a plain by the rules for a field, nothing lying about.
    fn plain() -> Battle {
        ground(true)
    }

    /// Without the bag: rounds are counted by the gun they are for, and the key swaps parts.
    fn bagless() -> Battle {
        ground(false)
    }

    fn ground(whole: bool) -> Battle {
        let mut b = Battle::new(5, BattleConfig { whole, size_m: 400.0, bots: 1, like: false, drones: false, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        b.makes.clear();
        b.stand(0, (200.0, 60.0), 0);
        b.stand(1, (200.0, 390.0), 0);
        for f in &mut b.fighters {
            (f.armed, f.mag, f.spare, f.yaw, f.pitch) = (true, 30, 0, 0.0, 0.0);
            f.stays_put();
        }
        b
    }

    fn lay(b: &mut Battle, i: usize, kind: LootKind, gun: u8) {
        let f = &b.fighters[i];
        b.loot.push(Loot { kind, x: f.x, y: f.y, z: f.z + 0.3, taken: false, gun });
    }

    fn lay_part(b: &mut Battle, slot: usize, kind: u8, make: u8) {
        let f = &b.fighters[0];
        let at = [f.x, f.y, f.z + 0.3];
        b.makes.insert(b.lying.len(), make);
        b.lying.push(Lying { what: Find::Part { slot: slot as u8, kind }, at, taken: false });
    }

    fn press(b: &mut Battle, key: &str, wait: u32) {
        b.act_unseen(&[StepInput::hold(&[key], 1), StepInput::wait(wait)]).unwrap();
    }

    #[test]
    fn rounds_go_into_their_own_gun_only() {
        let mut b = bagless();
        // A bot with a carbine leaves those of the AK, and takes its own.
        for (gun, left) in [(1, true), (0, false)] {
            b.loot.clear();
            lay(&mut b, 1, LootKind::Ammo, gun);
            assert_eq!(b.has_no_use(1, &b.loot[0]), left);
            b.takes_what_lies_there(1);
            assert_eq!(b.loot[0].taken, !left);
        }
        assert_eq!(b.fighters[1].rounds_by_calibre(), [30, 0, 0, 0]);
        // The key takes what lies there, as ever, but it never comes into the magazine.
        b.loot.clear();
        b.fighters[0].mag = 0;
        lay(&mut b, 0, LootKind::Ammo, 1);
        press(&mut b, "f", 1);
        press(&mut b, "r", 120);
        assert_eq!((b.player().mag, b.player().spare, b.player().rounds_by_calibre()), (0, 0, [0, 30, 0, 0]));
        // With an AK on his back they are there as soon as it is in his hands, and those of the other stay with the other.
        b.fighters[0].spare = 7;
        b.fighters[0].kit.other = Some(Piece { gun: 1, mag: 0, parts: Parts::default() });
        press(&mut b, "2", 40);
        assert_eq!((b.player().gun, b.player().spare, b.player().rounds_by_calibre()), (1, 30, [7, 30, 0, 0]));
        press(&mut b, "r", 120);
        assert_eq!((b.player().mag, b.player().rounds_by_calibre()), (30, [7, 0, 0, 0]));
        // Who falls leaves of each what he had.
        b.loot.clear();
        b.fall(0, super::super::world::DeathCause::Zone);
        assert_eq!(b.loot.iter().filter(|l| l.kind == LootKind::Ammo).map(|l| l.gun).collect::<Vec<_>>(), [0]);
    }

    #[test]
    fn a_part_made_for_another_gun_stays_where_it_lies() {
        for (slot, kind, make, gun, goes) in [(MUZZLE, COMPENSATOR, 0, 0, true), (MUZZLE, COMPENSATOR, 1, 0, false), (MAGAZINE, QUICK, 2, 2, true), (MAGAZINE, QUICK, 0, 2, false), (SIGHT, DOT, RAILED, 1, false), (SIGHT, DOT, 1, 1, true), (SIGHT, FOUR, RAILED, 2, false), (GRIP, UPRIGHT, RAILED, 1, false), (GRIP, UPRIGHT, 1, 1, true), (GRIP, UPRIGHT, RAILED, 3, false)] {
            let mut b = bagless();
            (b.fighters[0].gun, b.fighters[0].mag) = (gun, 5);
            lay_part(&mut b, slot, kind, make);
            let find = b.lying[0].what;
            assert_eq!(b.holds(0).wants_made(&find, Some(make)) == Want::Take, goes, "gun {gun} slot {slot} made for {make}");
            press(&mut b, "f", 1);
            assert_eq!(b.player().kit.parts.0[slot], if goes { kind } else { 0 }, "gun {gun} slot {slot} made for {make}");
        }
        // What falls off a gun says for what it is.
        let mut b = bagless();
        b.fighters[0].kit.parts = Parts([DOT, COMPENSATOR, 0, 0, 0]);
        lay_part(&mut b, MUZZLE, SILENCER, 0);
        press(&mut b, "f", 1);
        assert!(b.lying.iter().enumerate().any(|(n, l)| !l.taken && l.what == Find::Part { slot: MUZZLE as u8, kind: COMPENSATOR } && b.make_of(Near::Lying(n)) == Some(0)));
    }

    #[test]
    fn the_mark_beside_the_sign_is_read_clean_and_through_a_stream() {
        let (mut wrong, mut all) = (0, 0);
        for seed in 0..24u8 {
            let mut b = plain();
            b.fighters[0].x += f32::from(seed) * 5.0;
            let make = if seed % 2 == 0 { lay(&mut b, 0, LootKind::Ammo, seed / 2 % 4); seed / 2 % 4 } else { let m = seed / 2 % 5; lay_part(&mut b, if m == RAILED { SIGHT } else { MUZZLE }, HIDER, m); m };
            let clear = b.frame();
            let said = kit_signs::read(&clear);
            assert!(read_signs(&clear).can_pick && said.make == Some(make) && said.found.is_some() == (seed % 2 == 1), "{seed}: {said:?} and not {make}");
            let blurred = kit_signs::read(&streamed(&clear, 10.0));
            (all, wrong) = (all + 1, wrong + u32::from(blurred.make != Some(make)));
        }
        assert!(wrong * 20 <= all, "{wrong} of {all} read wrong through a stream");
        // A part whose mark is not known has none, and its own number is not taken for one.
        let mut b = plain();
        let at = [b.fighters[0].x, b.fighters[0].y, b.fighters[0].z + 0.3];
        b.lays(Find::Part { slot: RAIL as u8, kind: LAMP }, None, at);
        let said = kit_signs::read(&b.frame());
        assert!(said.make.is_none() && said.found.is_some(), "{said:?}");
        let mut bare = plain();
        assert_eq!(kit_signs::read(&bare.frame()).make, None);
        bare.fighters[0].armed = false;
        assert_eq!(kit_signs::read(&bare.frame()), kit_signs::KitSigns::default());
    }

    #[test]
    fn the_player_leaves_rounds_for_another_gun_by_what_its_screen_says() {
        for (gun, want) in [(0, Want::Take), (1, Want::Leave), (2, Want::Leave), (3, Want::Leave)] {
            let mut b = plain();
            lay(&mut b, 0, LootKind::Ammo, gun);
            let mut hands = super::super::own_kit::Hands::of(&b.config);
            let frame = b.frame();
            hands.looks(&frame, &read_signs(&frame));
            assert_eq!(hands.picks().unwrap().0, want, "rounds for gun {gun}");
        }
    }

    #[test]
    fn what_lies_about_lies_where_it_did() {
        let made = |parts_fit: bool| Battle::new(11, BattleConfig { parts_fit, ..BattleConfig::field() });
        let (with, without) = (made(true), made(false));
        let all = |b: &Battle| (b.loot.iter().map(|l| (l.kind, l.x.to_bits(), l.y.to_bits(), l.z.to_bits())).collect::<Vec<_>>(), b.lying.iter().map(|l| (format!("{:?}", l.what), l.at.map(f32::to_bits))).collect::<Vec<_>>());
        assert!(all(&with) == all(&without) && without.makes.is_empty());
        assert!(with.fighters.iter().zip(&without.fighters).all(|(a, b)| (a.x, a.z, a.yaw) == (b.x, b.z, b.yaw)));
        let guns = |b: &Battle| b.loot.iter().filter(|l| l.kind == LootKind::Rifle).map(|l| l.gun).collect::<Vec<_>>();
        assert_eq!(guns(&with), guns(&without));
        // Rounds for every gun, about as often as the gun.
        let of = |kind: LootKind, g: u8| with.loot.iter().filter(|l| l.kind == kind && l.gun == g).count() as f32 / with.loot.iter().filter(|l| l.kind == kind).count() as f32;
        for g in 0..4u8 {
            assert!((of(LootKind::Ammo, g) - of(LootKind::Rifle, g)).abs() < 0.05, "gun {g}: {} of the rounds, {} of the guns", of(LootKind::Ammo, g), of(LootKind::Rifle, g));
        }
        // Nothing lies there for a gun that cannot have it.
        for (n, l) in with.lying.iter().enumerate() {
            if let (Find::Part { slot, kind }, Some(m)) = (l.what, with.make_of(Near::Lying(n))) {
                assert!((0..4u8).any(|g| fits(g, slot as usize, kind, Some(m))), "{:?} made for {m}", l.what);
            }
        }
    }

    #[test]
    fn a_submachine_gun_is_for_near_and_a_battle_rifle_for_far() {
        for gun in 0..4u8 {
            println!("gun {gun}: bare {:?} usual {:?}", [12.0, 40.0, 90.0, 150.0, 250.0].map(|m| (worth_by(gun, Parts::default(), m, true) / worth_by(0, Parts::default(), m, true) * 100.0).round()), [12.0, 40.0, 90.0, 150.0, 250.0].map(|m| (worth_by(gun, usual(gun), m, true) / worth_by(0, Parts::default(), m, true) * 100.0).round()));
            for (slot, kind, _) in TABLE.iter().filter(|t| goes_on(gun, t.0, t.1)) {
                print!(" {slot}.{kind} {:.3}", worth_as_used(&Piece { gun, mag: 0, parts: Parts::default().with(*slot, *kind) }));
            }
            println!("  up {:.2} {:.2}", Parts::default().does_on(gun).comes_up, usual(gun).does_on(gun).comes_up);
        }
        let of = |gun: u8, m: f32| worth_by(gun, usual(gun), m, true);
        assert!(of(2, 12.0) > 1.5 * of(3, 12.0) && of(3, 150.0) > 2.0 * of(2, 150.0) && of(3, 150.0) > of(0, 150.0) && of(0, 90.0) > of(2, 90.0));
        // By its use the battle rifle has more of four powers than the carbine.
        let gain = |gun: u8, kind: u8| worth_as_used(&Piece { gun, mag: 0, parts: Parts::default().with(SIGHT, kind) });
        assert!(gain(3, FOUR) > gain(3, DOT) && gain(2, DOT) > 1.01 && gain(2, HOLO) > 1.01);
        // What is heavier comes up later.
        let up = |gun: u8, parts: Parts| parts.does_on(gun).comes_up;
        assert!(up(0, Parts::default().with(MUZZLE, SILENCER)) > up(0, Parts::default()) && up(3, Parts::default()) > up(2, Parts::default()));
        assert_eq!(worth(1, usual(1), 40.0), worth_by(1, usual(1), 40.0, false));
    }

    #[test]
    fn a_suppressed_45_is_really_quiet_and_a_rifle_still_cracks() {
        let carried = |gun: u8, kind: u8| {
            let mut b = plain();
            (b.fighters[1].gun, b.fighters[1].kit.parts) = (gun, Parts::default().with(MUZZLE, kind));
            b.silenced(1)
        };
        assert!(carried(2, SILENCER) < 0.5 * carried(0, SILENCER) && carried(0, SILENCER) < 0.6 && carried(2, 0) == 1.0);
    }

    #[test]
    fn the_player_takes_a_sight_for_its_short_gun_and_passes_one_that_does_not_go_on_it() {
        for (kind, make, takes) in [(DOT, RAILED, true), (HOLO, RAILED, true), (DOT, 1, false), (FOUR, RAILED, false)] {
            let mut b = plain();
            b.third = false;
            (b.fighters[0].gun, b.fighters[0].mag, b.fighters[0].spare) = (2, 25, 75);
            let at = [201.8, b.player().y, 65.0];
            b.lays(Find::Part { slot: SIGHT as u8, kind }, Some(make), at);
            let mut player = Survivor::of(&b.config);
            play_on(&mut b, &mut player, &mut Numb, 600, ALL, false).unwrap();
            assert_eq!(b.player().kit.parts.0[SIGHT] == kind, takes, "sight {kind} made for {make}: {:?}", player.hands.counts);
        }
    }

    #[test]
    fn who_is_out_of_rounds_takes_any_gun_that_has_some() {
        let piece = |gun: u8, mag: u32| Piece { gun, mag, parts: usual(gun) };
        let holds = |spare: [u32; 4]| Holds { hand: Some(piece(0, 0)), other: Some(piece(1, 0)), rounds: Some(spare), fit: true, two: true, ..Holds::default() };
        let lies = Find::Gun(Piece { gun: 3, mag: 10, parts: Parts::default() });
        assert!(holds([0, 0, 0, 90]).is_out_of_rounds() && !holds([0, 30, 0, 0]).is_out_of_rounds());
        assert_ne!(holds([0; 4]).wants_made(&lies, None), Want::Leave);
        assert_eq!(holds([90, 90, 0, 0]).wants_made(&lies, None), Want::Leave, "with rounds for both he keeps them");
    }

    const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };

    #[test]
    fn in_thirty_matches_no_gun_has_what_does_not_go_on_it_nor_rounds_of_another() {
        // What pictures are drawn with is made once, by many hands: before the matches take all of them, or both would wait for each other.
        plain().frame();
        let seeds: Vec<[usize; 6]> = (985_640..985_670u64).into_par_iter().map(|seed| {
            let mut b = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 40, bots_play: Level::High, ..BattleConfig::field() });
            b.goes_on = true;
            let mut player = Survivor::of(&b.config);
            let mut n = [0; 6];
            let sound = |b: &Battle| for (i, f) in b.fighters.iter().enumerate() {
                for p in f.piece().into_iter().chain(f.kit.other) {
                    assert!((0..SLOTS).all(|s| p.parts.0[s] == 0 || goes_on(p.gun, s, p.parts.0[s])), "seed {seed} fighter {i}: {p:?}");
                    assert!((p.gun != 2 || p.parts.times() <= 1.0) && p.mag <= p.parts.holds(p.gun), "seed {seed} fighter {i}: {p:?}");
                }
            };
            // Some seconds of the player, then some steps of everybody one by one: what comes into a magazine was there for it.
            while b.step < 30 * 180 && !b.over() {
                let until = b.step + 60;
                if b.player().alive {
                    play_on(&mut b, &mut player, &mut Numb, until, ALL, false).unwrap();
                }
                sound(&b);
                for _ in 0..60 {
                    let was: Vec<_> = b.fighters.iter().map(|f| (f.armed, f.gun, f.mag, f.rounds_by_calibre(), f.kit.second)).collect();
                    b.advance(&StepInput::wait(1));
                    for (i, (f, w)) in b.fighters.iter().zip(was).enumerate() {
                        if f.alive && w.0 && (f.gun, f.kit.second) == (w.1, w.4) && f.mag > w.2 && f.mag > 0 && f.kit.change == 0 {
                            let (now, had) = (f.rounds_by_calibre(), w.3);
                            let g = f.gun as usize;
                            assert!(now[g] + (f.mag - w.2) <= had[g] + 30 && (0..4).all(|k| k == g || now[k] >= had[k]), "seed {seed} fighter {i} gun {g}: {had:?} to {now:?}, {} to {}", w.2, f.mag);
                            n[5] += 1;
                        }
                    }
                }
            }
            for f in b.fighters.iter().filter(|f| f.armed) {
                n[0] += 1;
                n[1] += usize::from(f.kit.parts != Parts::default());
                n[2] += usize::from(f.mag + f.spare == 0);
                n[3] += usize::from(f.gun == 2);
                n[4] += usize::from(f.gun == 2 && f.kit.parts.0[SIGHT] > 0);
            }
            n
        }).collect();
        let sum: Vec<usize> = (0..6).map(|k| seeds.iter().map(|s| s[k]).sum()).collect();
        println!("{} armed after 180 s, {} with parts, {} without a round, {} with a submachine gun, {} of them with a sight; {} magazines filled", sum[0], sum[1], sum[2], sum[3], sum[4], sum[5]);
        assert!(sum[0] > 100 && sum[1] * 8 > sum[0] && sum[2] * 8 < sum[0] && sum[3] > 20 && sum[4] > 0 && sum[5] > 5, "{sum:?}");
    }
}
