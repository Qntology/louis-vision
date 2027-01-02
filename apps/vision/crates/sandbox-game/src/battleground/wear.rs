//! What is worn before the eyes and on the ears: what somebody has of it, what lies about, who wants what, the keys and the sign. What each thing does stands
//! in a file of its own (shades.rs, earwear.rs, night_sights.rs). The same for the player and for the bots.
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
pub const NIGHT: usize = 2;
pub const PLACES: usize = 3;
/// Of the eyes.
pub const SHADES: u8 = 1;
/// How many kinds there are for each place, without none.
pub const KINDS: [u8; PLACES] = [1, 3, 6];
/// How often each lies in a house.
const OFTEN: [&[f32]; PLACES] = [&[0.16], &[0.16, 0.10, 0.06], &[0.10, 0.07, 0.03, 0.015, 0.025, 0.015]];
/// So long both hands are at it when something comes before the eyes or away from them.
pub const HANDS_FULL: u32 = STEPS_PER_S;
/// So long he leaves it as it is after that: else he would do nothing else in a doorway.
const LEAVES_IT: u64 = 3 * STEPS_PER_S as u64;
/// Without the sight before its eye the player cannot tell dark from black: so long it takes a place to be as black as the cell said.
const REMEMBERS_BLACK: u64 = 40 * STEPS_PER_S as u64;

/// What is before the eyes just now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Before {
    #[default]
    Nothing,
    Shades,
    /// A sight for the night.
    Night,
}

/// How light a place is, as far as it matters for what one wears before the eyes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Light {
    #[default]
    Day,
    /// Light enough for bare eyes, and not through dark glasses.
    Lit,
    Dark,
    /// Nothing there for an intensifier to make stronger.
    Black,
}

/// From here on as much is seen through dark glasses as without them.
const NO_LESS_THROUGH_SHADES: f32 = 0.7;

impl Light {
    pub fn of(light: f32) -> Self {
        if light >= NO_LESS_THROUGH_SHADES { Light::Day } else if light >= super::lamp::DIM { Light::Lit } else if light > super::night_sights::NOTHING { Light::Dark } else { Light::Black }
    }
}

/// One thing to wear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Item {
    pub place: u8,
    pub kind: u8,
    /// Of its battery, in hundredths. The sign does not say it.
    pub left: u8,
}

impl Item {
    pub const fn new(place: usize, kind: u8) -> Self {
        Item { place: place as u8, kind, left: 100 }
    }
}

/// What somebody has of all this.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Gear {
    /// By place the kind he has; 0: none.
    pub has: [u8; PLACES],
    pub before: Before,
    /// When he last changed what is before his eyes.
    pub(super) since: u64,
    /// Steps the battery of his sight for the night still lasts.
    pub charge: u32,
}

impl Gear {
    /// Worth taking up in place of what he has there. `tight`: his helmet leaves no room for a headset.
    pub fn wants(&self, new: Item, tight: bool) -> bool {
        // The kinds for a place stand in the order of what they are worth, and an empty battery is worth nothing.
        let has = if new.place as usize == NIGHT && self.charge == 0 { 0 } else { self.has[new.place as usize] };
        new.kind > has && !(tight && new.place as usize == NIGHT && new.kind == super::night_sights::QUAD) && !(tight && new.place as usize == EARS && new.kind == super::earwear::HEADSET)
    }

    /// What he has at a place, as it would lie there.
    fn item(&self, place: usize) -> Option<Item> {
        let kind = self.has[place];
        (kind > 0).then(|| Item { left: if place == NIGHT { (self.charge * 100 / super::night_sights::lasts(kind)).min(100) as u8 } else { 100 }, ..Item::new(place, kind) })
    }

    /// What he wants before his eyes where it is so light. `hangs`: his helmet holds the sight he has.
    pub fn wishes(&self, light: Light, hangs: bool) -> Before {
        let (dark, shows) = (matches!(light, Light::Dark | Light::Black), light != Light::Black || super::night_sights::works_without_light(self.has[NIGHT]));
        if dark && hangs && shows && self.has[NIGHT] > 0 && self.charge > 0 { Before::Night } else if light == Light::Day && self.has[EYES] == SHADES { Before::Shades } else { Before::Nothing }
    }
}

/// How a thing to wear is written on the sign for what lies at the feet: numbers that no gun and no part has (kit_signs.rs).
const CODES: [u32; PLACES] = [63, 73, 82];

pub(super) fn code(item: Item) -> u32 {
    CODES[item.place as usize] + u32::from(item.kind)
}

pub(super) fn of_code(n: u32) -> Option<Item> {
    (0..PLACES).find(|p| n > CODES[*p] && n <= CODES[*p] + u32::from(KINDS[*p])).map(|p| Item::new(p, (n - CODES[p]) as u8))
}

impl super::world::Fighter {
    /// Under a helmet of the third level there is no room for anything large.
    pub(super) fn is_tight(&self) -> bool {
        self.helmet_worn().is_some_and(|k| k.level > 2)
    }

    /// He has a sight for the night that would work now.
    pub(super) fn has_a_tube(&self) -> bool {
        let gear = &self.kit.gear;
        gear.has[NIGHT] > 0 && gear.charge > 0 && self.can_hang(gear.has[NIGHT])
    }
}

impl Battle {
    /// Whether things for this place are on this island.
    fn has_place(&self, place: usize) -> bool {
        self.config.parts && match place { EYES => self.config.eyewear, EARS => self.config.earwear, _ => self.config.night_sights }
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
                        self.lying.push(Lying { what: Find::Wear(Item::new(place, kind as u8 + 1)), at: [x, self.land.surface(x, z), z], taken: false });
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
        if new.place as usize == NIGHT {
            self.fighters[i].kit.gear.charge = super::night_sights::lasts(new.kind) * u32::from(new.left) / 100;
        }
        true
    }

    /// It falls before his feet.
    pub(super) fn takes_off(&mut self, i: usize, place: usize) {
        if let Some(item) = self.fighters[i].kit.gear.item(place) {
            self.drops(i, Find::Wear(item));
        }
        let gear = &mut self.fighters[i].kit.gear;
        gear.has[place] = 0;
        // What he does not have is not before his eyes either.
        if (place, gear.before) == (NIGHT, Before::Night) || (place, gear.before) == (EYES, Before::Shades) {
            gear.before = Before::Nothing;
        }
    }

    /// Who fell leaves it.
    pub(super) fn leaves_wear(&mut self, i: usize) {
        let (gear, [x, y, z]) = (self.fighters[i].kit.gear, { let f = &self.fighters[i]; [f.x, f.y, f.z] });
        for (place, item) in (0..PLACES).filter_map(|p| Some((p, gear.item(p)?))) {
            self.lying.push(Lying { what: Find::Wear(item), at: [x + 0.35, y, z - 0.45 + 0.3 * place as f32], taken: false });
        }
    }

    /// Puts something before the eyes or takes it away. It wants both hands for a second.
    pub(super) fn puts_before(&mut self, i: usize, what: Before) -> bool {
        let (step, f) = (self.step, &mut self.fighters[i]);
        let has = match what { Before::Nothing => true, Before::Shades => f.kit.gear.has[EYES] == SHADES, Before::Night => f.has_a_tube() };
        if !has || f.kit.gear.before == what || f.kit.change > 0 {
            return false;
        }
        (f.kit.gear.before, f.kit.gear.since, f.kit.change) = (what, step, HANDS_FULL);
        (f.heal_left, f.reload_left) = (0, 0);
        true
    }

    /// The keys of the player: `h` for the glasses, `i` for the sight for the night.
    pub(super) fn wear_keys(&mut self, input: &StepInput) {
        for (key, what) in [("h", Before::Shades), ("i", Before::Night)] {
            if self.pressed(input, key) {
                let to = if self.player().kit.gear.before == what { Before::Nothing } else { what };
                self.puts_before(self.me, to);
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
        // It minds the darker of the two.
        let into = self.room_of([ahead[0], f.y + 0.3, ahead[2]]).is_some();
        let light = if into { self.light_at(here).min(self.light_at(ahead)) } else { self.light_at(here) };
        // The cheap one shows less than bare eyes do but in a room.
        let hangs = f.has_a_tube() && (into || f.kit.gear.has[NIGHT] != super::night_sights::DIGITAL || self.room_of([here[0], f.y + 0.3, here[2]]).is_some());
        self.puts_before(i, f.kit.gear.wishes(Light::of(light), hangs));
    }
}

/// Over the plate of the guns: one figure for each place, and what is before the eyes. Each a little more than it is, so that no number begins with a nought.
/// And with a sight for the night how much of its battery is left, 1 to 9, and what the cell on it says while it is on: 1 dark, 2 light, 3 it is off,
/// 4 as good as no light.
pub(super) const PLATE_AT: (usize, usize, usize, usize) = (112, 508, 86, 22);
const DOT_PX: usize = 3;
const NUMBER_AT: (usize, usize, usize) = (PLATE_AT.0 + 52, PLATE_AT.1 + 4, DOT_PX);
const POWER_AT: (usize, usize, usize) = (PLATE_AT.0 + 82, PLATE_AT.1 + 4, DOT_PX);
const PLATE: [f32; 3] = [30.0; 3];

/// What that plate says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Says {
    pub has: [u8; PLACES],
    pub before: Before,
    /// Of the battery, in ninths, and how light it is, while the sight for the night is on.
    pub power: u8,
    pub light: Option<Light>,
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
        if gear.has[NIGHT] > 0 {
            let full = super::night_sights::lasts(gear.has[NIGHT]);
            let cell = if gear.before != Before::Night { 3 } else { match Light::of(self.game.light_at(self.game.player().eye())) { Light::Dark => 1, Light::Day | Light::Lit => 2, Light::Black => 4 } };
            self.number(POWER_AT.0, POWER_AT.1, (gear.charge * 9).div_ceil(full).min(9) * 10 + cell, POWER_AT.2, [240.0; 3]);
        }
    }
}

pub fn read(frame: &GameFrame) -> Option<Says> {
    let (left, top, wide, high) = PLATE_AT;
    let dark = |(x, y): (usize, usize)| frame.pixel((left + x) as u32, (top + y) as u32).iter().all(|c| c.abs_diff(30) <= 34);
    if ![(1, 1), (wide - 2, 1), (1, high - 2), (wide - 2, high - 2)].into_iter().all(dark) {
        return None;
    }
    let n = read_number(frame, NUMBER_AT, [240; 3])?;
    let before = [Before::Nothing, Before::Shades, Before::Night].into_iter().find(|b| *b as u32 + 1 == n % 10)?;
    let digit = |p: usize| n / 10u32.pow((PLACES - p) as u32) % 10;
    if n >= 10u32.pow(PLACES as u32 + 1) || (0..PLACES).any(|p| digit(p) == 0 || digit(p) > u32::from(KINDS[p]) + 1) {
        return None;
    }
    let power = read_number(frame, POWER_AT, [240; 3]).filter(|n| *n < 100 && digit(NIGHT) > 1);
    Some(Says { has: std::array::from_fn(|p| digit(p) as u8 - 1), before, power: power.map_or(0, |n| (n / 10) as u8), light: match power.map(|n| n % 10) { Some(1) => Some(Light::Dark), Some(2) => Some(Light::Day), Some(4) => Some(Light::Black), _ => None } })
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
        // One eye, one tube, two, four, a square lens, and a tube with a second eye.
        (NIGHT, k) => {
            let tube = |x: f32, y: f32, r: f32| (u - x).hypot(h - y) < r;
            let glass = [70.0, 170.0, 90.0];
            let (lens, body) = match k {
                1 => (tube(0.0, 0.2, 0.05), (u.abs() < 0.17 && (h - 0.2).abs() < 0.1)),
                2 => (tube(0.0, 0.2, 0.08), tube(0.0, 0.2, 0.13)),
                3 => (tube(-0.13, 0.2, 0.07) || tube(0.13, 0.2, 0.07), tube(-0.13, 0.2, 0.11) || tube(0.13, 0.2, 0.11)),
                4 => ([-0.31, -0.105, 0.105, 0.31].iter().any(|x| tube(*x, 0.2, 0.06)), [-0.31, -0.105, 0.105, 0.31].iter().any(|x| tube(*x, 0.2, 0.1))),
                5 => (u.abs() < 0.08 && (h - 0.2).abs() < 0.08, u.abs() < 0.13 && (h - 0.2).abs() < 0.14),
                _ => (tube(-0.05, 0.2, 0.08), tube(-0.05, 0.2, 0.13) || u > 0.05 && u < 0.24 && (h - 0.27).abs() < 0.06),
            };
            if lens { Some(if k == 5 { [220.0, 120.0, 60.0] } else { glass }) } else { body.then_some(dark) }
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
    /// It wears a helmet, and one of the third level.
    pub helmet: bool,
    pub tight: bool,
    changed_at: Option<u64>,
    /// When the cell on its sight said that there is no light.
    black_at: Option<u64>,
    /// For the log: how often it put something before its eyes or took it away.
    pub times: u32,
}

impl Eyes {
    /// A plate that cannot be read this time says nothing new.
    pub fn looks(&mut self, frame: &GameFrame) {
        self.said = read(frame).unwrap_or(self.said);
    }

    pub fn gear(&self) -> Gear {
        Gear { has: self.said.has, before: self.said.before, since: 0, charge: u32::from(self.said.power) }
    }

    /// The key that changes what is before its eyes, if that is not what it wants there. `light`: how light the place is by its picture, the glasses taken into account, `dark`: from where on a place is dark.
    pub fn key(&mut self, light: f32, dark: f32, now: u64) -> Option<&'static str> {
        if self.said.has == [0; PLACES] || self.changed_at.is_some_and(|at| now < at + LEAVES_IT) {
            return None;
        }
        // From dark to light it has to be a good deal lighter, or it would do nothing else at dusk.
        let is_dark = light < dark * if self.said.before == Before::Nothing { 1.35 } else { 1.0 };
        // Through a sight for the night its own eye says nothing of the light; the cell on it does.
        if self.said.light == Some(Light::Black) {
            self.black_at = Some(now);
        }
        let black = self.black_at.is_some_and(|at| now < at + REMEMBERS_BLACK);
        let light = self.said.light.unwrap_or(if !is_dark { Light::Day } else if black { Light::Black } else { Light::Dark });
        let hangs = self.helmet && !(self.tight && self.said.has[NIGHT] == super::night_sights::QUAD);
        let wants = self.gear().wishes(light, hangs);
        if wants == self.said.before {
            return None;
        }
        (self.changed_at, self.times) = (Some(now), self.times + 1);
        // Taking off is the key of what is there.
        Some(if wants == Before::Night || wants == Before::Nothing && self.said.before == Before::Night { "i" } else { "h" })
    }
}

/// The player's ears were taught with nothing on them. Through cheap earpieces they know feet 35 m off 66 times of 96 and not 89, and take the hiss for loading;
/// through wireless ones a shot 60 m off 48 times and not 96. Through a headset they hear feet at 50 m 78 times and not 27 (ear_wear_drills.rs, 2026-12-31).
/// Its eye was taught by day: at night it finds 20 of 54 people with nothing before it, 21 of 59 through four tubes, 14 through a white one, and through the green
/// one, the cheap one and those for warmth 1 of 236 (`battle_wear looks`, 60 places, 2026-12-31).
/// Until they are taught with them, the player leaves all of these where they lie. A bot has neither.
pub(super) fn is_not_learned_yet(what: &Find) -> bool {
    matches!(what, Find::Wear(w) if w.place as usize == NIGHT || w.place as usize == EARS && w.kind != super::earwear::HEADSET)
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
        let mut b = Battle::new(5, BattleConfig { eyes_come_back: true, eyewear: true, earwear: true, night_sights: true, ..config });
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

    const GLASSES: Item = Item::new(EYES, SHADES);

    #[test]
    fn it_lies_there_by_dice_of_its_own() {
        let made = |on: bool| Battle::new(11, BattleConfig { eyewear: on, earwear: on, night_sights: on, ..BattleConfig::official_close() });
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
            b.fighters[1].kit.gear = Gear { has: std::array::from_fn(|p| u8::from(p == EYES)), before: if dark > 0.0 { Before::Shades } else { Before::Nothing }, ..Gear::default() };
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
    fn nobody_wants_dark_glasses_where_they_would_cost_him_sight() {
        let has = Gear { has: std::array::from_fn(|p| u8::from(p == EYES)), ..Gear::default() };
        let wants = |light: f32| has.wishes(Light::of(light), false) == Before::Shades;
        assert!(wants(1.0) && wants(0.75) && !wants(0.6) && !wants(0.2) && !wants(0.05));
        // A lit room at night: no sight for the night either.
        let both = Gear { has: std::array::from_fn(|_| 1), charge: 100, ..Gear::default() };
        assert_eq!([1.0, 0.6, 0.2].map(|l| both.wishes(Light::of(l), true)), [Before::Shades, Before::Nothing, Before::Night]);
    }

    #[test]
    fn the_player_reads_what_it_wears_and_knows_when_it_wants_it() {
        for dark in [0.0, 1.0] {
            for (has, before) in [(0, Before::Nothing), (SHADES, Before::Nothing), (SHADES, Before::Shades)] {
                let mut b = field(dark);
                b.fighters[0].kit.gear = Gear { has: std::array::from_fn(|p| if p == EYES { has } else { 0 }), before, ..Gear::default() };
                let clear = b.frame();
                for f in [&clear, &streamed(&clear, 10.0)] {
                    assert_eq!(read(f), (has > 0).then_some(Says { has: b.player().kit.gear.has, before, ..Says::default() }), "dark {dark}");
                    let mut eyes = Eyes::default();
                    eyes.looks(f);
                    let wants = has > 0 && (dark > 0.0) == (before == Before::Shades);
                    assert_eq!(eyes.key(super::super::own_kit::lightness(f) / super::super::shades::leaves(before), super::super::own_kit::DARK, 100).is_some(), wants, "dark {dark} {before:?}");
                }
            }
        }
    }

    #[test]
    fn the_player_takes_a_headset_and_glasses_and_leaves_what_its_ears_and_eyes_were_not_taught_with() {
        use super::super::earwear::{CHEAP, HEADSET, WIRELESS};
        for (item, want) in [(GLASSES, Want::Take), (Item::new(EARS, CHEAP), Want::Leave), (Item::new(EARS, WIRELESS), Want::Leave), (Item::new(EARS, HEADSET), Want::Take), (Item::new(NIGHT, 5), Want::Leave)] {
            let mut b = field(0.0);
            let at = [b.player().x, b.player().y, b.player().z + 0.3];
            b.lying.push(Lying { what: Find::Wear(item), at, taken: false });
            let (frame, mut hands) = (b.frame(), super::super::own_kit::Hands::of(&b.config));
            hands.looks(&frame, &super::super::player::read_signs(&frame));
            assert_eq!(hands.picks().map(|p| p.0), Some(want), "{item:?}");
            assert_eq!(b.holds(1).wants(&Find::Wear(item)), Want::Take, "a bot has none that were taught");
        }
    }

    #[test]
    fn its_number_is_no_part_and_no_gun_and_every_drawing_is_its_own() {
        let mut seen = std::collections::HashSet::new();
        for (place, kinds) in KINDS.iter().enumerate() {
            for kind in 1..=*kinds {
                let item = Item::new(place, kind);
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
