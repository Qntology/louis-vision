//! The player's own hands: which gun, which parts, which sight and when the lamp. It knows only what its screen says (kit_signs.rs), how light its picture is,
//! and what it did itself; what is worth having says the rule that the bots follow as well (kit.rs).

use super::kit::{self, Find, Piece, Want, LAMP, LEAST_POWER, RAIL, SIGHT, SIX};
use super::kit_signs::{self, KitSigns};
use super::player::Signs;
use super::survivor::on_trial;
use super::StepInput;
use crate::render::GameFrame;

/// From here on it takes the sights before it shoots: nearer they cost more than they give.
const SIGHTS_FROM_M: f32 = 65.0;
/// Behind a sight that magnifies nothing they are not worth the time before this.
const BARE_FROM_M: f32 = 85.0;
/// Metres for every power.
const POWER_M: f32 = 25.0;
/// The sides of a picture darker than this, of 255, are those of a dark place.
const DARK: f32 = 46.0;
/// Whom it lights up, to see him and to blind him.
const NEAR_M: f32 = 14.0;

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
    /// Rounds in both guns as it last knew.
    mags: [u32; 2],
    /// How light the sides of its pictures are.
    pub light: f32,
    changed_at: u64,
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
        Hands { on: config.two_guns || config.parts, lamps: config.lamps, light: 255.0, mags: [30; 2], ..Hands::default() }
    }

    /// Before it decides.
    pub fn looks(&mut self, frame: &GameFrame, signs: &Signs) {
        if !self.on || signs.aloft.is_some() || signs.speed.is_some() {
            return;
        }
        let said = kit_signs::read(frame);
        if signs.mag.is_none() {
            self.said = KitSigns { found: said.found, ..KitSigns::default() };
            return;
        }
        // A row that cannot be read this time says nothing new.
        let was = self.said;
        self.said = if said.guns[said.hand].is_some() { said } else { KitSigns { found: said.found, ..was } };
        if self.said.guns[1 - self.said.hand].is_none() && said.guns[said.hand].is_none() {
            self.said.guns = was.guns;
        }
        if was.guns[1 - self.said.hand].is_none() {
            // The one on its back was just taken up.
            if let Some((gun, parts)) = self.said.guns[1 - self.said.hand] {
                self.mags[1 - self.said.hand] = super::real::GUNS[gun as usize].mag.min(parts.holds(gun));
            }
        }
        if let Some(mag) = signs.mag {
            self.mags[self.said.hand] = mag;
        }
        if !signs.map_open {
            self.light = lightness(frame);
        }
    }

    fn piece(&self, k: usize) -> Option<Piece> {
        self.said.guns[k].map(|(gun, parts)| Piece { gun, mag: self.mags[k], parts })
    }

    /// Which gun it has in its hands, for what it has learned of each.
    pub fn slot(&self) -> usize {
        self.said.hand
    }

    fn other_key(&self) -> &'static str {
        ["2", "1"][self.said.hand]
    }

    /// The sign says that something can be taken up: is it worth it? Ordinary things always.
    pub fn picks(&mut self) -> (Want, &'static str) {
        let Some(found) = self.said.found.filter(|_| self.on) else { return (Want::Take, "f") };
        let (hand, other) = (self.piece(self.said.hand), self.piece(1 - self.said.hand));
        // A gun in its hands whose row it could not read: only what changes nothing.
        let want = if hand.is_none() && self.said.guns != [None; 2] { Want::Leave } else { kit::wants(hand, other, true, &found) };
        self.counts[usize::from(want == Want::Leave)] += 1;
        (want, self.other_key())
    }

    /// The key for the other gun, if that is the better one now.
    pub fn changes(&mut self, metres: f32, now: u64) -> Option<&'static str> {
        let (hand, other) = (self.piece(self.said.hand)?, self.piece(1 - self.said.hand)?);
        if !self.on || now < self.changed_at + 90 || !kit::changes(hand, other, metres.min(200.0)) {
            return None;
        }
        self.changed_at = now;
        self.counts[2] += 1;
        Some(self.other_key())
    }

    /// Whether and how it takes the sights for somebody so far away; a sight whose power can be turned is turned to fit him.
    pub fn sights(&mut self, metres: f32, single: bool) -> Option<Sights> {
        let p = self.piece(self.said.hand).filter(|_| self.on && !on_trial("no-sights"))?;
        let from = if p.parts.times() > 1.0 { SIGHTS_FROM_M } else { BARE_FROM_M };
        if !(from..400.0).contains(&metres) || single && metres < from + 20.0 {
            return None;
        }
        self.counts[4] += 1;
        let up = (super::world::SIGHTS_UP as f32 * p.parts.does().comes_up).round() as u32 + 1;
        let power = (metres / POWER_M).round().clamp(LEAST_POWER, 6.0) as i32;
        let turns = self.said.power.filter(|_| p.parts.0[SIGHT] == SIX).map_or(0, |now| power - now as i32);
        Some(Sights { up, key: (turns != 0).then(|| (if turns > 0 { "Equal" } else { "Minus" }, turns.unsigned_abs())) })
    }

    /// In a room the power is turned down again, one press an act: the sight may be needed at once.
    pub fn turns_down(&self, indoors: bool) -> Option<&'static str> {
        let p = self.piece(self.said.hand)?;
        (self.on && indoors && p.parts.0[SIGHT] == SIX && self.said.power.is_some_and(|n| n > LEAST_POWER as u32)).then_some("Minus")
    }

    /// Whether the key for the lamp is pressed now. `room`: it is in a house or before its door; `metres`: how far the nearest one it sees is.
    pub fn lamp(&mut self, room: bool, metres: Option<f32>) -> bool {
        let Some((_, parts)) = self.said.guns[self.said.hand].filter(|_| self.on && self.lamps) else { return false };
        let Some(on) = self.said.lamp.filter(|_| parts.0[RAIL] == LAMP) else { return false };
        // With the lamp on the sides of the picture are a little lighter.
        let dark = self.light < DARK * if on { 1.35 } else { 1.0 };
        let wants = dark && (room || metres.is_some_and(|m| m < NEAR_M));
        self.counts[3] += u32::from(wants && !on);
        wants != on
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
