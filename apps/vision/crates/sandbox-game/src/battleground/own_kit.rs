//! The player's own hands: which gun, which parts, which sight and when the lamp. It knows only what its screen says (kit_signs.rs), how light its picture is,
//! and what it did itself; what is worth having says the rule that the bots follow as well (kit.rs).

use super::fitting;
use super::kit::{self, Find, Holds, Piece, Want, LAMP, RAIL, SIGHT, SIX};
use super::kit_signs::{self, KitSigns};
use super::player::Signs;
use super::survivor::on_trial;
use super::wear::Before;
use super::StepInput;
use crate::render::GameFrame;

/// From here on it takes the sights before it shoots. On the shooting range (somebody who stands still, 8 seeds, 2026-12-30) at 80 m a red dot hit as often as
/// the bare shoulder, 0.42, and scopes less, 0.30 to 0.34; at 120 m the dot and six powers hit 0.32 and 0.31 and the shoulder 0.24 (each +- 0.04).
const SIGHTS_FROM_M: f32 = 100.0;
/// Without a sight on the gun it gained nothing anywhere.
const BARE_FROM_M: f32 = 200.0;
/// Metres for every power.
const POWER_M: f32 = 25.0;
/// The sides of a picture darker than this, of 255, are those of a dark place.
pub(super) const DARK: f32 = 46.0;
/// No place is as light as this at night.
const DAY: f32 = 80.0;
/// Whom it lights up, to see him and to blind him.
const NEAR_M: f32 = 14.0;
/// So far aside of its middle the beam still lights and blinds somebody.
const BEFORE_IT: f32 = 0.3;
/// From so far somebody comes for a light, or fires at it.
const COMES_M: f32 = 60.0;

/// By what the player decides when his lamp is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LampBy {
    /// In dark rooms, and for somebody it sees near by.
    #[default]
    Eye,
    /// The ear as well: on for one who is heard near by and before it, which shows him and blinds him; and in a room not while somebody is heard who is too far
    /// off to be blinded and near enough to come for the light.
    Ear,
    Never,
    Always,
}

/// Somebody who was heard just now: how far aside of where it looks, and how far off.
pub type Heard = (f32, f32);

/// How it takes the sights in an act: steps until they are up, and the key for the power with how often it is pressed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sights {
    pub up: u32,
    pub key: Option<(&'static str, u32)>,
}

#[derive(Clone, Debug, Default)]
pub struct Hands {
    on: bool,
    lamps: bool,
    said: KitSigns,
    /// Rounds in both guns as it last read them, and beside them.
    mags: [u32; 2],
    spare: u32,
    /// Parts go by the class of a gun (fitting.rs), and rounds too: how many it has for each, as its screen said when that gun was in its hands, and as it
    /// took some up since.
    fit: bool,
    calibres: bool,
    rounds: [u32; fitting::CALIBRES],
    /// When its lamp is on.
    pub by: LampBy,
    /// How light the sides of its pictures are.
    pub light: f32,
    /// It has seen daylight in this match: then what is dark is a room.
    day: bool,
    changed_at: Option<u64>,
    /// Drones and wires are of these rules, and what the plate says it has of them.
    flies: bool,
    pub pack: super::drone_signs::Has,
    /// What it has before its eyes, and when it wants its hands for that (wear.rs).
    pub eyes: super::wear::Eyes,
    /// For the log: how often it took something of all this up, left it, changed guns, put the lamp on and took the sights.
    pub counts: [u32; 5],
}

/// How light the sides of a picture are, away from the signs, the open sky and the middle that a lamp lights: the lower third of all points there.
pub fn lightness(frame: &GameFrame) -> f32 {
    let of = |x: u32, y: u32| { let p = frame.pixel(x, y); (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / 8.0 };
    let mut all: Vec<f32> = (120..480).step_by(18).flat_map(|y| (30..230).step_by(20).chain((800..860).step_by(20)).map(move |x| (x, y))).map(|(x, y)| of(x, y)).collect();
    all.sort_by(f32::total_cmp);
    all[all.len() / 3]
}

impl Hands {
    pub fn of(config: &super::BattleConfig) -> Self {
        Hands { fit: config.parts_fit, calibres: config.calibres(), on: config.two_guns || config.parts, lamps: config.lamps, by: if on_trial("lamp-by-eye") { LampBy::Eye } else if on_trial("lamp-by-ear") { LampBy::Ear } else { LampBy::default() }, light: 255.0, flies: config.drones, mags: [30; 2], ..Hands::default() }
    }

    /// Before it decides.
    pub fn looks(&mut self, frame: &GameFrame, signs: &Signs) {
        if !self.on || signs.aloft.is_some() || signs.speed.is_some() {
            return;
        }
        let said = kit_signs::read(frame);
        self.eyes.looks(frame);
        self.pack = super::drone_signs::read_pack(frame).unwrap_or_default();
        self.eyes.helmet = signs.helmet.is_some();
        self.eyes.tight = signs.helmet.is_some_and(|p| p.level > 2);
        if signs.mag.is_none() {
            self.said = KitSigns { found: said.found, make: said.make, ..KitSigns::default() };
            return;
        }
        // A row that cannot be read this time says nothing new.
        let was = self.said;
        self.said = if said.guns[said.hand].is_some() { said } else { KitSigns { found: said.found, make: said.make, ..was } };
        if self.said.guns[1 - self.said.hand].is_none() && said.guns[said.hand].is_none() {
            self.said.guns = was.guns;
        }
        // The gun of somebody who fell has the rounds he left in it: read, not guessed.
        for (mag, read) in self.mags.iter_mut().zip(said.rounds) {
            *mag = read.unwrap_or(*mag);
        }
        self.spare = signs.spare;
        if let Some((gun, _)) = said.guns[said.hand] {
            self.rounds[gun as usize % fitting::CALIBRES] = signs.spare;
        }
        if let Some(mag) = signs.mag {
            self.mags[self.said.hand] = mag;
        }
        // A picture without any scenery, as those who are told everything get, says nothing.
        let light = if signs.map_open { 0.0 } else { lightness(frame) / super::shades::leaves(self.eyes.said.before) };
        // What a sight for the night makes of the light says nothing of the place, nor does the picture of a drone.
        if light > 0.0 && super::drone_signs::read_box(frame).is_none() && self.eyes.said.before != Before::Night {
            self.light = light;
            self.day |= light > DAY;
        }
    }

    fn holds(&self) -> Holds {
        Holds { hand: self.piece(self.said.hand), other: self.piece(1 - self.said.hand), spare: self.spare, rounds: self.calibres.then_some(self.rounds), fit: self.fit, two: true, gear: self.eyes.gear(), tight: self.eyes.tight, flier: self.flies.then_some((self.pack.drone, self.pack.wires)) }
    }

    fn piece(&self, k: usize) -> Option<Piece> {
        self.said.guns[k].map(|(gun, parts)| Piece { gun, mag: self.mags[k], parts })
    }

    /// Which gun it has in its hands, for what it has learned of each.
    pub fn slot(&self) -> usize {
        self.said.hand
    }

    /// How the rounds of the gun in its hands fly, as its plate names it: by the rules under which that differs (fly.rs).
    pub(super) fn flies(&self) -> Option<&'static super::fly::Flies> {
        self.said.guns[self.said.hand].filter(|_| self.fit).map(|(gun, _)| super::fly::Flies::of(gun))
    }

    /// So far over him it has to look, as an angle, for somebody so far away.
    pub(super) fn holds_over(&self, metres: f32) -> f32 {
        self.flies().map_or(0.0, |f| f.hold_over(metres) / metres.max(5.0))
    }

    fn other_key(&self) -> &'static str {
        ["2", "1"][self.said.hand]
    }

    /// The sign says that something can be taken up: is it worth it? Ordinary things always. None: it cannot read what it has, and leaves it for now.
    pub fn picks(&mut self) -> Option<(Want, &'static str)> {
        let holds = self.holds();
        let Some(found) = self.said.found.filter(|_| self.on) else {
            // Rounds say by a mark for which gun they are.
            let Some(gun) = self.said.make.filter(|m| self.calibres && (*m as usize) < fitting::CALIBRES) else { return Some((Want::Take, "f")) };
            let wants = holds.wants_rounds(gun);
            self.counts[usize::from(!wants)] += 1;
            if wants {
                self.rounds[gun as usize] += 30;
            }
            return Some((if wants { Want::Take } else { Want::Leave }, "f"));
        };
        if holds.hand.is_none() && self.said.guns != [None; 2] {
            return None;
        }
        let want = if super::wear::is_not_learned_yet(&found) { Want::Leave } else { holds.wants_made(&found, self.said.make) };
        if let (Want::Rounds, Find::Gun(p)) = (want, found) {
            self.rounds[p.gun as usize % fitting::CALIBRES] += p.mag;
        }
        self.counts[usize::from(want == Want::Leave)] += 1;
        Some((want, self.other_key()))
    }

    /// The key for the other gun, if that is the better one now. `heard`: how far off the ear has him. By the picture alone nobody can say it of somebody who
    /// stands level with the eye or higher, and then only an empty gun is reason enough.
    pub fn changes(&mut self, heard: Option<f32>, now: u64) -> Option<&'static str> {
        let (hand, other) = (self.piece(self.said.hand)?, self.piece(1 - self.said.hand)?);
        if !self.on || self.changed_at.is_some_and(|at| now < at + 90) || !kit::changes(hand, other, heard.unwrap_or(0.0).min(200.0), self.fit) {
            return None;
        }
        self.changed_at = Some(now);
        self.counts[2] += 1;
        Some(self.other_key())
    }

    /// The key for the better gun, when nothing happens and the worse one is in its hands.
    pub fn rather(&mut self, now: u64) -> Option<&'static str> {
        if let Some(key) = self.eyes.key(self.light, DARK, now) {
            return Some(key);
        }
        if !self.on || self.changed_at.is_some_and(|at| now < at + 90) || !self.holds().rather_has_the_other() {
            return None;
        }
        self.changed_at = Some(now);
        self.counts[2] += 1;
        Some(self.other_key())
    }

    /// Whether and how it takes the sights for somebody so far away; a sight whose power can be turned is turned to fit him.
    pub fn sights(&mut self, metres: f32, single: bool) -> Option<Sights> {
        let p = self.piece(self.said.hand).filter(|_| self.on && !on_trial("no-sights"))?;
        let from = if p.parts.0[SIGHT] > 0 { SIGHTS_FROM_M } else { BARE_FROM_M };
        let (from, to) = if self.fit && p.parts.0[SIGHT] > 0 { fitting::sights_from_to(p.gun) } else { (from, 400.0) };
        if !(from..to).contains(&metres) || single && metres < from + 20.0 {
            return None;
        }
        self.counts[4] += 1;
        let up = (super::world::SIGHTS_UP as f32 * (if self.fit { p.parts.does_on(p.gun) } else { p.parts.does() }).comes_up).round() as u32 + 1;
        let power = (metres / POWER_M).round().clamp(kit::least_power(self.fit), 6.0) as i32;
        let turns = self.said.power.filter(|_| p.parts.0[SIGHT] == SIX).map_or(0, |now| power - now as i32);
        Some(Sights { up, key: (turns != 0).then(|| (if turns > 0 { "Equal" } else { "Minus" }, turns.unsigned_abs())) })
    }

    /// In a room the power is turned down again, one press an act: the sight may be needed at once.
    pub fn turns_down(&self, indoors: bool) -> Option<&'static str> {
        let p = self.piece(self.said.hand)?;
        (self.on && indoors && p.parts.0[SIGHT] == SIX && self.said.power.is_some_and(|n| n > kit::least_power(self.fit) as u32)).then_some("Minus")
    }

    /// Whether the key for the lamp is pressed now. `room`: it is in a house or before its door; `metres`: how far the nearest one it sees is.
    /// `heard`: everybody it heard just now and is sure of the side of.
    pub fn lamp(&mut self, room: bool, metres: Option<f32>, heard: &[Heard]) -> bool {
        let Some((_, parts)) = self.said.guns[self.said.hand].filter(|_| self.on && self.lamps) else { return false };
        let Some(on) = self.said.lamp.filter(|_| parts.0[RAIL] == LAMP) else { return false };
        // With the lamp on the sides of the picture are a little lighter.
        let dark = self.light < DARK * if on { 1.35 } else { 1.0 };
        let near = metres.is_some_and(|m| m < NEAR_M);
        let wanted = match self.by {
            LampBy::Never => false,
            LampBy::Always => true,
            LampBy::Eye => room || self.day || near,
            LampBy::Ear => {
                let before = heard.iter().any(|(off, m)| off.abs() < BEFORE_IT && *m < NEAR_M);
                let comes = heard.iter().any(|(_, m)| (NEAR_M..COMES_M).contains(m));
                near || before || (room || self.day) && !comes
            }
        };
        let wants = dark && self.eyes.said.before != Before::Night && wanted;
        self.counts[3] += u32::from(wants && !on);
        wants != on
    }

    /// Its own lamp is on, as its screen says.
    pub(super) fn shines(&self) -> bool {
        self.said.lamp == Some(true)
    }

    /// There are lamps on guns by these rules, and it is not day: from a dim room the open door is as white as a lamp.
    pub(super) fn minds_lamps(&self) -> bool {
        self.lamps && !self.day
    }

    /// Whether what lies there is something of the kind it has to think about.
    pub fn found(&self) -> Option<Find> {
        self.said.found
    }
}

/// What comes before and after a burst through the sights: the tap that takes them, the time they need, and the tap that lets them go.
pub fn through(sights: Sights, burst: Vec<StepInput>, keys: &[String]) -> Vec<StepInput> {
    let tap = || StepInput { buttons: vec!["1".into()], ..StepInput::wait(1) };
    let mut act: Vec<StepInput> = Vec::new();
    if let Some((key, times)) = sights.key {
        (0..times).for_each(|_| act.extend([StepInput::hold(&[key], 1), StepInput::wait(1)]));
    }
    act.push(tap());
    act.push(StepInput { keys: keys.to_vec(), ..StepInput::wait(sights.up) });
    act.extend(burst.into_iter().map(|mut s| { s.buttons.retain(|b| b != "1"); s }));
    act.extend([tap(), StepInput::wait(1)]);
    act
}

#[cfg(test)]
mod tests {
    use super::super::kit::{Lying, Parts, FOUR, GRIP, SILENCER, UPRIGHT};
    use super::super::player::read_signs;
    use super::super::senses::Numb;
    use super::super::survivor::{play_on, Survivor, Told};
    use super::super::{check_act, Battle, BattleConfig};
    use super::*;

    const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };

    /// Two on a plain by the rules of the closer look, the other one far off and without a gun.
    fn plain(dark: f32) -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 600.0, bots: 1, like: false, two_guns: true, parts: true, lamps: true, dim_rooms: true, dark, ..BattleConfig::official_close() });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        b.stand(0, (300.0, 100.0), 0);
        b.stand(1, (300.0, 590.0), 0);
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare, me.yaw, me.pitch) = (true, 30, 90, 0.0, 0.0);
        me.stays_put();
        b
    }

    fn looked(b: &Battle) -> Hands {
        let mut hands = Hands::of(&b.config);
        let frame = b.frame();
        hands.looks(&frame, &read_signs(&frame));
        hands
    }

    #[test]
    fn it_takes_what_is_worth_it_and_leaves_the_rest_by_what_the_screen_says() {
        for (slot, kind, has, want) in [(GRIP, UPRIGHT, 0, Want::Take), (GRIP, UPRIGHT, UPRIGHT, Want::Leave), (SIGHT, FOUR, 0, Want::Take)] {
            let mut b = plain(0.0);
            b.fighters[0].kit.parts = Parts::default().with(slot, has);
            let at = [300.0, b.player().y, 100.4];
            b.lying.push(Lying { what: Find::Part { slot: slot as u8, kind }, at, taken: false });
            assert_eq!(looked(&b).picks().unwrap().0, want, "slot {slot} kind {kind} with {has}");
        }
        // The grip does not go on the AKM in its hands: the other gun first.
        let mut b = plain(0.0);
        (b.fighters[0].gun, b.fighters[0].kit.other) = (1, Some(Piece { gun: 0, mag: 30, parts: Parts::default() }));
        let at = [300.0, b.player().y, 100.4];
        b.lying.push(Lying { what: Find::Part { slot: GRIP as u8, kind: UPRIGHT }, at, taken: false });
        assert_eq!(looked(&b).picks(), Some((Want::Change, "2")));
    }

    #[test]
    fn dark_glasses_do_not_make_the_day_dark_nor_does_it_want_its_lamp_for_them() {
        let through = |before: Before| {
            let mut b = plain(0.0);
            b.fighters[0].kit.parts = Parts::default().with(RAIL, LAMP);
            (b.fighters[0].kit.gear.has[super::super::wear::EYES], b.fighters[0].kit.gear.before) = (super::super::wear::SHADES, before);
            looked(&b)
        };
        let (bare, mut shaded) = (through(Before::Nothing), through(Before::Shades));
        assert!((shaded.light / bare.light - 1.0).abs() < 0.12, "{} {}", bare.light, shaded.light);
        assert!(bare.day && shaded.day && !shaded.lamp(true, None, &[]));
    }

    #[test]
    fn it_fits_a_part_that_lies_before_it_by_itself() {
        let mut b = plain(0.0);
        // Beside its own back, which hides what lies straight before it.
        let at = [301.8, b.player().y, 105.0];
        b.lying.push(Lying { what: Find::Part { slot: GRIP as u8, kind: UPRIGHT }, at, taken: false });
        let mut player = Survivor::of(&b.config);
        play_on(&mut b, &mut player, &mut Numb, 600, ALL, false).unwrap();
        assert_eq!(b.player().kit.parts.0[GRIP], UPRIGHT, "{:?}", player.hands.counts);
    }

    #[test]
    fn with_an_empty_gun_and_somebody_before_it_it_takes_the_other_one() {
        let mut b = plain(0.0);
        (b.fighters[0].mag, b.fighters[0].spare) = (0, 60);
        b.fighters[0].kit.other = Some(Piece { gun: 2, mag: 25, parts: Parts::default() });
        b.stand(1, (300.0, 118.0), 0);
        let mut player = Survivor::of(&b.config);
        play_on(&mut b, &mut player, &mut Numb, 90, ALL, false).unwrap();
        assert!(b.player().gun == 2 && b.truth().shots > 0 && b.player().kit.second, "{:?}", b.player().kit);
    }

    #[test]
    fn the_power_fits_the_distance_and_goes_down_in_a_room() {
        let mut b = plain(0.0);
        b.fighters[0].takes_in_hand(Piece { gun: 0, mag: 30, parts: Parts::default().with(SIGHT, SIX) });
        let mut hands = looked(&b);
        assert_eq!(hands.sights(30.0, false), None, "near by the shoulder is enough");
        assert_eq!(hands.sights(150.0, false).unwrap().key, None);
        assert_eq!(hands.sights(105.0, false).unwrap().key, Some(("Minus", 2)));
        assert_eq!((hands.turns_down(true), hands.turns_down(false)), (Some("Minus"), None));
        // Six powers come up later than a red dot.
        b.fighters[0].takes_in_hand(Piece { gun: 0, mag: 30, parts: Parts::default().with(SIGHT, kit::DOT) });
        assert!(looked(&b).sights(150.0, false).unwrap().up < hands.sights(150.0, false).unwrap().up);
    }

    #[test]
    fn a_burst_through_the_sights_is_lawful_and_goes_off_with_the_sights_up() {
        let mut b = plain(0.0);
        b.fighters[0].takes_in_hand(Piece { gun: 0, mag: 30, parts: Parts::default().with(SIGHT, SIX) });
        let mut hands = looked(&b);
        let mut own = super::super::arms::Own::of(&b.config);
        let act = through(hands.sights(100.0, false).unwrap(), own.burst(false, true, 1.0), &["LeftShift".to_string()]);
        check_act(&act).unwrap();
        let (mut fired, mut through_them) = (0, 0);
        for one in act.iter().flat_map(|s| std::iter::repeat_n(StepInput { repeat: super::super::Repeat(1), ..s.clone() }, s.repeat.0 as usize)) {
            let before = b.player().mag;
            b.act_unseen(&[one]).unwrap();
            if b.player().mag < before {
                (fired, through_them) = (fired + 1, through_them + u32::from(b.aiming && b.aims_for > b.player().sights_up()));
            }
        }
        assert!(fired >= 3 && through_them == fired && !b.aiming && b.player().kit.times() == 4.0, "{fired} {through_them} {}", b.player().kit.times());
    }

    #[test]
    fn the_lamp_goes_on_in_a_dark_room_or_for_somebody_near_and_off_in_the_open() {
        let mut b = plain(1.0);
        b.fighters[0].kit.parts = Parts::default().with(RAIL, LAMP);
        let mut hands = looked(&b);
        assert!(hands.light < DARK, "{}", hands.light);
        assert!(hands.lamp(true, None, &[]) && hands.lamp(false, Some(8.0), &[]) && !hands.lamp(false, None, &[]) && !hands.lamp(false, Some(60.0), &[]));
        b.fighters[0].kit.lamp_on = true;
        let mut hands = looked(&b);
        assert!(!hands.lamp(true, None, &[]) && hands.lamp(false, None, &[]), "on it stays in the room and goes off outside: {}", hands.light);
        let mut day = plain(0.0);
        day.fighters[0].kit.parts = Parts::default().with(RAIL, LAMP);
        let mut hands = looked(&day);
        assert!(!hands.lamp(true, Some(5.0), &[]), "{}", hands.light);
    }

    #[test]
    fn by_ear_the_lamp_goes_on_for_one_near_and_before_it_and_stays_off_while_one_farther_off_may_come() {
        let mut b = plain(1.0);
        b.fighters[0].kit.parts = Parts::default().with(RAIL, LAMP);
        let mut hands = looked(&b);
        hands.by = LampBy::Ear;
        let mut on = |room: bool, heard: &[Heard]| hands.lamp(room, None, heard);
        assert!(on(false, &[(0.1, 9.0)]), "near and before it");
        assert!(!on(false, &[(1.2, 9.0)]), "aside of it: it turns first");
        assert!(!on(false, &[(0.1, 30.0)]) && !on(false, &[]));
        assert!(on(true, &[]) && !on(true, &[(1.2, 30.0)]) && on(true, &[(1.2, 90.0)]), "in a room by who may come");
    }

    #[test]
    fn a_silenced_shot_is_heard_near_by_only() {
        let heard = |kind: u8, far: f32| {
            let mut b = plain(0.0);
            b.stand(1, (300.0, 100.0 + far), 0);
            let f = &mut b.fighters[1];
            (f.armed, f.mag, f.yaw, f.kit.parts) = (true, 30, 1.0, Parts::default().with(kit::MUZZLE, kind));
            b.act_unseen(&[StepInput::wait(2)]).unwrap();
            b.fighters[1].yaw = 1.0;
            b.fire(1, 0.0);
            b.act_unseen(&[StepInput::wait(60)]).unwrap();
            b.mixer.heard.iter().filter(|h| h.by == 1 && h.kind == super::super::SoundKind::Shot).map(|h| h.level).next()
        };
        let (loud, quiet) = (heard(0, 60.0).unwrap(), heard(SILENCER, 60.0).unwrap());
        assert!(quiet < loud * 0.5 && heard(0, 220.0).is_some() && heard(SILENCER, 220.0).is_none(), "{loud} {quiet}");
    }
}
