//! What is worn before the eyes and on the ears: what somebody has of it, what lies about, who wants what, the keys and the sign. What each thing does stands
//! in a file of its own (shades.rs, earwear.rs). The same for the player and for the bots.
//!
//! All of this is our own, and every number in it is assumed. With `parts`, or there is nothing to take it up by.

use sandbox_world::rng::Rng;
use serde::Serialize;

use super::kit::{Find, Lying, Want};
use super::view::{read_number, View};
use super::world::Battle;
use super::{StepInput, STEPS_PER_S};
use crate::render::GameFrame;

/// The places something is worn at.
pub const EYES: usize = 0;
pub const EARS: usize = 1;
pub const PLACES: usize = 2;
/// Of the eyes.
pub const SHADES: u8 = 1;
/// How many kinds there are for each place, without none.
pub const KINDS: [u8; PLACES] = [1, 3];
/// How often each lies in a house.
const OFTEN: [&[f32]; PLACES] = [&[0.16], &[0.16, 0.10, 0.06]];
/// So long both hands are at it when something comes before the eyes or away from them.
pub const HANDS_FULL: u32 = STEPS_PER_S;
/// So long he leaves it as it is after that: else he would do nothing else in a doorway.
const LEAVES_IT: u64 = 3 * STEPS_PER_S as u64;

/// What is before the eyes just now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Before {
    #[default]
    Nothing,
    Shades,
}

/// One thing to wear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    pub place: u8,
    pub kind: u8,
}

/// What somebody has of all this.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gear {
    /// By place the kind he has; 0: none.
    pub has: [u8; PLACES],
    pub before: Before,
    /// When he last changed what is before his eyes.
    pub(super) since: u64,
}

impl Gear {
    /// Worth taking up in place of what he has there. `tight`: his helmet leaves no room for a headset.
    pub fn wants(&self, new: Item, tight: bool) -> bool {
        // The kinds for the ears stand in the order of what they are worth.
        new.kind > self.has[new.place as usize] && !(tight && new.place as usize == EARS && new.kind == super::earwear::HEADSET)
    }

    /// What he wants before his eyes where it is so light: 1 is day.
    pub fn wishes(&self, dark: bool) -> Before {
        if !dark && self.has[EYES] == SHADES { Before::Shades } else { Before::Nothing }
    }
}

/// How a thing to wear is written on the sign for what lies at the feet: numbers that no gun and no part has (kit_signs.rs).
const CODES: [u32; PLACES] = [63, 73];

pub(super) fn code(item: Item) -> u32 {
    CODES[item.place as usize] + u32::from(item.kind)
}

pub(super) fn of_code(n: u32) -> Option<Item> {
    (0..PLACES).find(|p| n > CODES[*p] && n <= CODES[*p] + u32::from(KINDS[*p])).map(|p| Item { place: p as u8, kind: (n - CODES[p]) as u8 })
}

impl super::world::Fighter {
    /// Under a helmet of the third level there is no room for anything large.
    pub(super) fn is_tight(&self) -> bool {
        self.helmet_worn().is_some_and(|k| k.level > 2)
    }
}

impl Battle {
    /// Whether things for this place are on this island.
    fn has_place(&self, place: usize) -> bool {
        self.config.parts && match place { EYES => self.config.eyewear, EARS => self.config.earwear, _ => false }
    }

    /// Lays it all out, with dice of its own for each place: nothing else on the island moves, and not what is worn elsewhere either.
    pub(super) fn strews_wear(&mut self) {
        let houses = self.houses.clone();
        for place in 0..PLACES {
            if !self.has_place(place) {
                continue;
            }
            let mut dice = Rng::new(self.seed ^ 0x7765_6172 ^ (place as u64) << 40);
            for h in houses.iter() {
                for (kind, chance) in OFTEN[place].iter().enumerate() {
                    let (lies, x, z) = (dice.next_f32() < *chance, dice.range_f32(h.lo[0] + 1.2, h.hi[0] - 1.2), dice.range_f32(h.lo[1] + 1.2, h.hi[1] - 1.2));
                    if lies {
                        self.lying.push(Lying { what: Find::Wear(Item { place: place as u8, kind: kind as u8 + 1 }), at: [x, self.land.surface(x, z), z], taken: false });
                    }
                }
            }
        }
    }

    /// Takes one up. What he had there falls to the ground. A thing for the eyes is only put in the pocket.
    pub(super) fn wears(&mut self, i: usize, new: Item) -> bool {
        if !self.has_place(new.place as usize) {
            return false;
        }
        self.takes_off(i, new.place as usize);
        self.fighters[i].kit.gear.has[new.place as usize] = new.kind;
        true
    }

    /// It falls before his feet.
    pub(super) fn takes_off(&mut self, i: usize, place: usize) {
        let kind = std::mem::take(&mut self.fighters[i].kit.gear.has[place]);
        if kind > 0 {
            self.drops(i, Find::Wear(Item { place: place as u8, kind }));
        }
    }

    /// Who fell leaves it.
    pub(super) fn leaves_wear(&mut self, i: usize) {
        let (gear, [x, y, z]) = (self.fighters[i].kit.gear, { let f = &self.fighters[i]; [f.x, f.y, f.z] });
        for (place, kind) in gear.has.into_iter().enumerate().filter(|g| g.1 > 0) {
            self.lying.push(Lying { what: Find::Wear(Item { place: place as u8, kind }), at: [x + 0.35, y, z - 0.45 + 0.3 * place as f32], taken: false });
        }
    }

    /// Puts something before the eyes or takes it away. It wants both hands for a second.
    pub(super) fn puts_before(&mut self, i: usize, what: Before) -> bool {
        let (step, f) = (self.step, &mut self.fighters[i]);
        let has = match what { Before::Nothing => true, Before::Shades => f.kit.gear.has[EYES] == SHADES };
        if !has || f.kit.gear.before == what || f.kit.change > 0 {
            return false;
        }
        (f.kit.gear.before, f.kit.gear.since, f.kit.change) = (what, step, HANDS_FULL);
        (f.heal_left, f.reload_left) = (0, 0);
        true
    }

    /// The key of the player: `h` for the glasses.
    pub(super) fn wear_keys(&mut self, input: &StepInput) {
        for (key, what) in [("h", Before::Shades)] {
            if self.pressed(input, key) {
                let to = if self.player().kit.gear.before == what { Before::Nothing } else { what };
                self.puts_before(0, to);
            }
        }
    }

    /// A bot does it while it sees nobody, by how light it is where it stands and in the room it is about to go into.
    pub(super) fn bot_minds_its_eyes(&mut self, i: usize) {
        let f = &self.fighters[i];
        if f.kit.gear.has == [0; PLACES] || f.mind.known.is_some_and(|k| k.seen) || f.kit.change > 0 || f.reload_left > 0 || f.heal_left > 0 || self.step < f.kit.gear.since + LEAVES_IT {
            return;
        }
        let here = f.eye();
        let ahead = [here[0] + 2.5 * f.yaw.sin(), here[1], here[2] + 2.5 * f.yaw.cos()];
        let dark = self.light_at(here) < super::lamp::DIM || self.room_of([ahead[0], f.y + 0.3, ahead[2]]).is_some() && self.light_at(ahead) < super::lamp::DIM;
        self.puts_before(i, f.kit.gear.wishes(dark));
    }
}

/// Over the plate of the guns: one figure for each place, and what is before the eyes. Each a little more than it is, so that no number begins with a nought.
const PLATE_AT: (usize, usize, usize, usize) = (112, 508, 56, 22);
const DOT_PX: usize = 3;
const NUMBER_AT: (usize, usize, usize) = (PLATE_AT.0 + 52, PLATE_AT.1 + 4, DOT_PX);
const PLATE: [f32; 3] = [30.0; 3];

/// What that plate says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Says {
    pub has: [u8; PLACES],
    pub before: Before,
}

impl View<'_> {
    pub(super) fn wear_signs(&mut self) {
        let gear = self.game.player().kit.gear;
        if gear.has == [0; PLACES] {
            return;
        }
        let (left, top, wide, high) = PLATE_AT;
        self.fill(left, top, wide, high, PLATE);
        let n = gear.has.iter().fold(0, |n, k| n * 10 + u32::from(*k) + 1) * 10 + 1 + gear.before as u32;
        self.number(NUMBER_AT.0, NUMBER_AT.1, n, NUMBER_AT.2, [240.0; 3]);
    }
}

pub fn read(frame: &GameFrame) -> Option<Says> {
    let (left, top, wide, high) = PLATE_AT;
    let dark = |(x, y): (usize, usize)| frame.pixel((left + x) as u32, (top + y) as u32).iter().all(|c| c.abs_diff(30) <= 34);
    if ![(1, 1), (wide - 2, 1), (1, high - 2), (wide - 2, high - 2)].into_iter().all(dark) {
        return None;
    }
    let n = read_number(frame, NUMBER_AT, [240; 3])?;
    let before = [Before::Nothing, Before::Shades].into_iter().find(|b| *b as u32 + 1 == n % 10)?;
    let digit = |p: usize| n / 10u32.pow((PLACES - p) as u32) % 10;
    if n >= 10u32.pow(PLACES as u32 + 1) || (0..PLACES).any(|p| digit(p) == 0 || digit(p) > u32::from(KINDS[p]) + 1) {
        return None;
    }
    Some(Says { has: std::array::from_fn(|p| digit(p) as u8 - 1), before })
}

/// A small drawing for the sign that it lies at the feet: `u` to the right of its middle and `h` up, as those of the parts.
pub(super) fn icon(item: Item, u: f32, h: f32) -> Option<[f32; 3]> {
    let (dark, rim) = ([26.0, 27.0, 30.0], [70.0, 62.0, 54.0]);
    match (item.place as usize, item.kind) {
        // A small one in each ear, with a wire or with a stalk; and the headset, whose cups a band holds.
        (EARS, k @ 1..=2) => {
            let (x, y) = (u.abs() - 0.16, h - 0.27);
            if x.hypot(y) < 0.07 { Some(dark) } else if k == 1 { ((x + 0.01).abs() < 0.015 && y < 0.0 && h > 0.06 || (h - 0.05).abs() < 0.02 && u.abs() < 0.17).then_some(rim) } else { (x.abs() < 0.03 && y < 0.0 && h > 0.08).then_some(dark) }
        }
        (EARS, _) => {
            let round = u.hypot(h - 0.17);
            if (u.abs() - 0.2).abs() < 0.06 && (0.05..0.25).contains(&h) { Some(dark) } else { (h > 0.17 && (round - 0.21).abs() < 0.025).then_some(rim) }
        }
        (EYES, _) => {
            let (x, y) = (u.abs() - 0.17, h - 0.2);
            if (x / 0.13).powi(2) + (y / 0.1).powi(2) < 1.0 && y < 0.06 { Some(dark) } else { (y > 0.02 && y < 0.07 && u.abs() < 0.36).then_some(rim) }
        }
        _ => None,
    }
}

/// The player's own side: what it reads off its screen, and when it wants its hands for it.
#[derive(Clone, Debug, Default)]
pub struct Eyes {
    pub said: Says,
    /// It wears a helmet of the third level.
    pub tight: bool,
    changed_at: Option<u64>,
    /// For the log: how often it put something before its eyes or took it away.
    pub times: u32,
}

impl Eyes {
    /// A plate that cannot be read this time says nothing new.
    pub fn looks(&mut self, frame: &GameFrame) {
        self.said = read(frame).unwrap_or(self.said);
    }

    pub fn gear(&self) -> Gear {
        Gear { has: self.said.has, before: self.said.before, since: 0 }
    }

    /// The key that changes what is before its eyes, if that is not what it wants there. `light`: how light its picture is, `dark`: from where on a place is dark.
    pub fn key(&mut self, light: f32, dark: f32, now: u64) -> Option<&'static str> {
        if self.said.has == [0; PLACES] || self.changed_at.is_some_and(|at| now < at + LEAVES_IT) {
            return None;
        }
        // Through the glasses everything is darker than it is.
        let light = light / super::shades::leaves(self.said.before);
        // From dark to light it has to be a good deal lighter, or it would do nothing else at dusk.
        let is_dark = light < dark * if self.said.before == Before::Nothing { 1.35 } else { 1.0 };
        let wants = self.gear().wishes(is_dark);
        if wants == self.said.before {
            return None;
        }
        (self.changed_at, self.times) = (Some(now), self.times + 1);
        Some("h")
    }
}

/// The player's ears were taught with nothing on them. Through cheap earpieces they know feet 35 m off 66 times of 96 and not 89, and take the hiss for loading;
/// through wireless ones a shot 60 m off 48 times and not 96. Through a headset they hear feet at 50 m 78 times and not 27 (ear_wear_drills.rs, 2026-12-31).
/// Until they are taught with them, the player leaves the first two where they lie.
pub(super) fn is_not_for_learned_ears(what: &Find) -> bool {
    matches!(what, Find::Wear(w) if w.place as usize == EARS && w.kind != super::earwear::HEADSET)
}

/// What the rule says of something to wear.
pub(super) fn wanted(gear: &Gear, tight: bool, item: Item) -> Want {
    if gear.wants(item, tight) { Want::Take } else { Want::Leave }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::video::streamed;
    use super::super::BattleConfig;
    use super::*;

    /// One on a plain with a rifle, by the rules of the closer look and all that is worn.
    pub fn field(dark: f32) -> Battle {
        let config = BattleConfig { size_m: 400.0, bots: 1, like: false, two_guns: true, parts: true, lamps: true, dim_rooms: true, dark, ..BattleConfig::official_close() };
        let mut b = Battle::new(5, BattleConfig { eyes_come_back: true, eyewear: true, earwear: true, ..config });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        for (i, z, yaw) in [(0, 100.0, 0.0), (1, 120.0, std::f32::consts::PI)] {
            b.stand(i, (200.0, z), 0);
            let f = &mut b.fighters[i];
            (f.armed, f.mag, f.spare, f.yaw, f.pitch) = (true, 30, 90, yaw, 0.0);
            f.stays_put();
        }
        b.fighters[1].alive = false;
        b
    }

    fn act(b: &mut Battle, key: &str, wait: u32) {
        b.act_unseen(&[StepInput::hold(&[key], 1), StepInput::wait(wait)]).unwrap();
    }

    const GLASSES: Item = Item { place: EYES as u8, kind: SHADES };

    #[test]
    fn it_lies_there_by_dice_of_its_own() {
        let made = |on: bool| Battle::new(11, BattleConfig { eyewear: on, earwear: on, ..BattleConfig::official_close() });
        let (with, without) = (made(true), made(false));
        let old = |b: &Battle| b.lying.iter().filter(|l| !matches!(l.what, Find::Wear(_))).map(|l| (format!("{:?}", l.what), l.at.map(f32::to_bits))).collect::<Vec<_>>();
        assert!(old(&with) == old(&without) && old(&without).len() == without.lying.len());
        assert!(with.fighters.iter().zip(&without.fighters).all(|(a, b)| (a.x, a.z, a.yaw) == (b.x, b.z, b.yaw)));
        for place in 0..PLACES {
            let each = with.lying.iter().filter(|l| matches!(l.what, Find::Wear(w) if w.place as usize == place)).count() as f32 / with.houses.len() as f32;
            let said: f32 = OFTEN[place].iter().sum();
            assert!((each / said - 1.0).abs() < 0.35, "{each} of place {place} a house, and not {said}");
        }
    }

    #[test]
    fn it_is_taken_up_put_on_with_both_hands_and_left_by_who_falls() {
        let mut b = field(0.0);
        let at = [b.player().x, b.player().y, b.player().z + 0.3];
        b.lying.push(Lying { what: Find::Wear(GLASSES), at, taken: false });
        act(&mut b, "h", 1);
        assert_eq!(b.player().kit.gear.before, Before::Nothing, "it has none yet");
        act(&mut b, "f", 1);
        assert_eq!((b.player().kit.gear.has[EYES], b.player().kit.gear.before), (SHADES, Before::Nothing));
        // For a second it cannot fire.
        let fire = |n: u32| StepInput { buttons: vec!["0".into()], ..StepInput::wait(n) };
        b.act_unseen(&[StepInput::hold(&["h"], 1), fire(HANDS_FULL - 3)]).unwrap();
        assert_eq!((b.player().kit.gear.before, b.truth().shots), (Before::Shades, 0));
        b.act_unseen(&[StepInput::wait(4), fire(4)]).unwrap();
        assert!(b.truth().shots > 0);
        act(&mut b, "h", 40);
        assert_eq!(b.player().kit.gear.before, Before::Nothing);
        // A second pair is of no use to him.
        assert_eq!(b.holds(0).wants(&Find::Wear(GLASSES)), Want::Leave);
        b.lying.clear();
        b.fall(0, super::super::DeathCause::Shot);
        assert!(b.lying.iter().any(|l| l.what == Find::Wear(GLASSES)));
    }

    #[test]
    fn without_the_rule_nothing_lies_there_and_nobody_takes_any() {
        let mut b = field(0.0);
        b.config.eyewear = false;
        let at = [b.player().x, b.player().y, b.player().z + 0.3];
        b.lying.push(Lying { what: Find::Wear(GLASSES), at, taken: false });
        act(&mut b, "f", 1);
        assert_eq!(b.player().kit.gear, Gear::default());
        assert!(Battle::new(11, BattleConfig { size_m: 800.0, ..BattleConfig::official_close() }).lying.iter().all(|l| !matches!(l.what, Find::Wear(_))));
    }

    #[test]
    fn a_bot_wears_them_by_day_and_not_at_night() {
        for (dark, wants) in [(0.0, Before::Shades), (1.0, Before::Nothing)] {
            let mut b = field(dark);
            b.fighters[1].alive = true;
            b.fighters[1].kit.gear = Gear { has: std::array::from_fn(|p| u8::from(p == EYES)), before: if dark > 0.0 { Before::Shades } else { Before::Nothing }, since: 0 };
            b.step = 200;
            b.bot_minds_its_eyes(1);
            assert_eq!((b.fighters[1].kit.gear.before, b.fighters[1].kit.change), (wants, HANDS_FULL));
            // And then leaves it so for a while.
            b.fighters[1].kit.change = 0;
            b.config.dark = 1.0 - dark;
            b.bot_minds_its_eyes(1);
            assert_eq!(b.fighters[1].kit.gear.before, wants);
        }
    }

    #[test]
    fn the_player_reads_what_it_wears_and_knows_when_it_wants_it() {
        for dark in [0.0, 1.0] {
            for (has, before) in [(0, Before::Nothing), (SHADES, Before::Nothing), (SHADES, Before::Shades)] {
                let mut b = field(dark);
                b.fighters[0].kit.gear = Gear { has: std::array::from_fn(|p| if p == EYES { has } else { 0 }), before, since: 0 };
                let clear = b.frame();
                for f in [&clear, &streamed(&clear, 10.0)] {
                    assert_eq!(read(f), (has > 0).then_some(Says { has: b.player().kit.gear.has, before }), "dark {dark}");
                    let mut eyes = Eyes::default();
                    eyes.looks(f);
                    let wants = has > 0 && (dark > 0.0) == (before == Before::Shades);
                    assert_eq!(eyes.key(super::super::own_kit::lightness(f), super::super::own_kit::DARK, 100).is_some(), wants, "dark {dark} {before:?}");
                }
            }
        }
    }

    #[test]
    fn the_player_takes_a_headset_and_glasses_and_leaves_what_its_ears_were_not_taught_with() {
        use super::super::earwear::{CHEAP, HEADSET, WIRELESS};
        for (item, want) in [(GLASSES, Want::Take), (Item { place: EARS as u8, kind: CHEAP }, Want::Leave), (Item { place: EARS as u8, kind: WIRELESS }, Want::Leave), (Item { place: EARS as u8, kind: HEADSET }, Want::Take)] {
            let mut b = field(0.0);
            let at = [b.player().x, b.player().y, b.player().z + 0.3];
            b.lying.push(Lying { what: Find::Wear(item), at, taken: false });
            let (frame, mut hands) = (b.frame(), super::super::own_kit::Hands::of(&b.config));
            hands.looks(&frame, &super::super::player::read_signs(&frame));
            assert_eq!(hands.picks().map(|p| p.0), Some(want), "{item:?}");
            assert_eq!(b.holds(1).wants(&Find::Wear(item)), Want::Take, "a bot has no taught ears");
        }
    }

    #[test]
    fn its_number_is_no_part_and_no_gun_and_every_drawing_is_its_own() {
        let mut seen = std::collections::HashSet::new();
        for (place, kinds) in KINDS.iter().enumerate() {
            for kind in 1..=*kinds {
                let item = Item { place: place as u8, kind };
                let n = code(item);
                assert_eq!(of_code(n), Some(item));
                assert!(n > 50 && n < 100 && (n / 10 - 5 >= 5 || n % 10 > u32::from(super::super::kit::KINDS[n as usize / 10 - 5])), "{n} is a part");
                let drawn: Vec<bool> = (0..52 * 26).map(|i| icon(item, ((i % 52) as f32 - 25.5) / 60.0, (25.5 - (i / 52) as f32) / 60.0).is_some()).collect();
                assert!(drawn.iter().filter(|d| **d).count() > 60 && seen.insert(drawn), "{item:?}");
                let mut b = field(0.0);
                let at = [b.player().x, b.player().y, b.player().z];
                b.lying.push(Lying { what: Find::Wear(item), at, taken: false });
                assert_eq!(super::super::kit_signs::read(&b.frame()).found, Some(Find::Wear(item)));
            }
        }
    }
}
