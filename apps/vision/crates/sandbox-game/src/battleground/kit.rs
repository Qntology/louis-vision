//! Two long guns, what can be fixed to them, and the one rule for what is worth taking up. The same for the player and for the bots.
//!
//! **Where the numbers come from** (read 2026-12-30): the community wiki pubg.wiki.gg has a page for every part with what it changes in per cent, from the
//! game's data of 2018 to 2019, and for the M416, AKM, UMP45 and SLR which parts go on them, what a longer magazine holds and the "ready delay". Its page
//! for the quick magazine says 60 % less time to load, a list of the same data at greenmangaming.com 30 %: the smaller is taken. What no page says
//! is marked as assumed. A lamp on a rifle is our own, and so are its slot and its key.

use sandbox_world::rng::Rng;
use serde::Serialize;

use super::land::Land;
use super::real;
use super::world::{Battle, Block, Fighter, Loot, LootKind, Solid};
use super::{StepInput, STEPS_PER_S};

pub const SLOTS: usize = 5;
pub const SIGHT: usize = 0;
pub const MUZZLE: usize = 1;
pub const GRIP: usize = 2;
pub const MAGAZINE: usize = 3;
pub const RAIL: usize = 4;

pub const DOT: u8 = 1;
pub const HOLO: u8 = 2;
pub const TWO: u8 = 3;
pub const THREE: u8 = 4;
pub const FOUR: u8 = 5;
/// The one whose power can be turned down.
pub const SIX: u8 = 6;
pub const COMPENSATOR: u8 = 1;
pub const HIDER: u8 = 2;
pub const SILENCER: u8 = 3;
pub const UPRIGHT: u8 = 1;
pub const ANGLED: u8 = 2;
pub const LIGHT: u8 = 3;
pub const LONGER: u8 = 1;
pub const QUICK: u8 = 2;
pub const LAMP: u8 = 1;
pub const LASER: u8 = 2;

/// How many there are of each slot, without the empty one.
pub const KINDS: [u8; SLOTS] = [6, 3, 3, 2, 2];
/// What each sight magnifies. The four power one is read off a match, see [`real::SCOPE_TIMES`]; the others are what they are called.
pub const TIMES: [f32; 7] = [1.0, 1.0, 1.0, 2.0, 3.0, real::SCOPE_TIMES, 6.0];
/// The least power of [`SIX`]. Published.
pub const LEAST_POWER: f32 = 3.0;

/// How far the power of [`SIX`] goes down. With `parts_fit` it is the 1 to 6 power sight that carbines and marksmen's rifles are issued with.
pub fn least_power(fit: bool) -> f32 {
    if fit { 1.0 } else { LEAST_POWER }
}

/// Which slots a gun has. Published but for the last, the rail, which is ours.
const HAS: [[bool; SLOTS]; 4] = [[true; 5], [true, true, false, true, true], [true; 5], [true, true, false, true, true]];
/// Rounds more in a longer magazine: 40, 40, 35, 20. Published.
const MORE: u32 = 10;

/// Steps until the other gun is up: "ready delay" 500 ms, the AKM 400; before that the one in his hands goes down, which is assumed.
const READY: [u32; 4] = [15, 12, 15, 15];
const PUTS_AWAY: u32 = 8;

/// What is fixed to a gun, by slot; 0: nothing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
pub struct Parts(pub [u8; SLOTS]);

/// One long gun with what is on it and in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Piece {
    pub gun: u8,
    pub mag: u32,
    pub parts: Parts,
}

/// What parts do together: every number is what a value without them is multiplied by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Does {
    pub climbs: f32,
    /// The first round of a burst.
    pub jumps: f32,
    pub aside: f32,
    pub sways: f32,
    /// Time until the sights are up.
    pub comes_up: f32,
    /// How far rounds stray, and how far without the sights.
    pub strays: f32,
    pub blind: f32,
    pub loads: f32,
}

impl Parts {
    pub fn with(mut self, slot: usize, kind: u8) -> Self {
        self.0[slot] = kind;
        self
    }

    pub fn goes_on(gun: u8, slot: usize, kind: u8) -> bool {
        // No four power scope on the UMP45. Published.
        HAS[gun as usize % HAS.len()][slot] && !(gun == 2 && slot == SIGHT && kind == FOUR)
    }

    pub fn does(&self) -> Does {
        let [sight, muzzle, grip, magazine, rail] = self.0;
        // "Recoil pattern" times "vertical recoil", as the climb of the guns is made in arms.rs.
        let (up_m, side_m, stray_m) = [(1.0, 1.0, 1.0), (0.75 * 0.85, 0.90, 0.90), (0.90 * 0.90, 0.90, 1.0), (1.0, 1.0, 0.95)][muzzle as usize % 4];
        let (up_g, side_g, sway_g, aims_g) = [(1.0, 1.0, 1.0, 1.0), (0.80 * 0.85, 1.0, 1.0, 1.0), (0.80, 0.85, 1.20, 1.10), (0.80, 1.0, 0.80, 1.0)][grip as usize % 4];
        // Speed of coming up: red dot +20 %, two power +10 %, six power -20 %. For the holo sight nothing was found: as the dot. Three and four power: as bare.
        let aims_s = [1.0, 1.2, 1.2, 1.1, 1.0, 1.0, 0.8][sight as usize % 7];
        Does {
            climbs: up_m * up_g,
            jumps: if grip == LIGHT { 0.85 } else { 1.0 },
            aside: side_m * side_g,
            sways: sway_g,
            comes_up: 1.0 / (aims_g * aims_s),
            strays: stray_m,
            blind: if rail == LASER { 0.70 } else { 1.0 },
            loads: if magazine == QUICK { 0.70 } else { 1.0 },
        }
    }

    pub fn holds(&self, gun: u8) -> u32 {
        real::GUNS[gun as usize % 4].mag + if self.0[MAGAZINE] == LONGER { MORE } else { 0 }
    }

    pub fn times(&self) -> f32 {
        TIMES[self.0[SIGHT] as usize % 7]
    }
}

/// How well a gun as it is ends a fight at this distance: harm a second that arrives, a third of it by what a whole magazine and its loading leave.
/// How wide a chest, how unsteady an eye and how much of a climb count is set so that the bare guns come out about as they did for the player on the
/// shooting range (somebody who stands still, 50, 100 and 150 m: M416 0.58, 0.32, 0.17 of the rounds, AKM 0.68, 0.32, 0.17, UMP45 0.58, 0.28, 0.12).
pub fn worth(gun: u8, parts: Parts, metres: f32) -> f32 {
    worth_by(gun, parts, metres, false)
}

/// The same by the rules of fitting.rs, if `fit`.
pub fn worth_by(gun: u8, parts: Parts, metres: f32, fit: bool) -> f32 {
    let (g, d, kick) = (real::GUNS[gun as usize % 4], if fit { parts.does_on(gun) } else { parts.does() }, super::arms::KICKS[gun as usize % 4]);
    let sights = metres > 25.0;
    // Near by he shoots without the sights and does not stand still.
    let strays = if sights { super::world::STRAYS[2] } else { super::world::STRAYS[1] * 2.5 * d.blind } * d.strays;
    // Of the climb of a few rounds most is drawn down, of the way to the side nothing is known beforehand; after a single round he aims again.
    let (climbs, aside) = if g.auto { (kick.climbs * d.climbs * 0.4, kick.aside * d.aside * 1.4) } else { (kick.climbs * d.climbs * 0.12, kick.aside * d.aside * 0.6) };
    let sways = 0.0022 * d.sways;
    // An eye sees half as wrong through four powers.
    let eye = 0.0042 / parts.times().sqrt();
    // The slower the round, the more he has moved, and the more it falls.
    let fast = if fit { metres / super::fly::Flies::of(gun).time(metres) } else { g.speed };
    // Of how he goes some is misjudged. By the rules of fitting.rs, where rounds may need half a second, as much as a quarter of a run: assumed.
    let wrong = if fit { 1.2 } else { 0.35 };
    let (leads, drops) = (wrong / fast, 1.5 * metres / (fast * fast));
    let off = metres * (strays * strays + climbs * climbs + aside * aside + sways * sways + eye * eye + leads * leads + drops * drops).sqrt();
    let hits = 1.0 - (-(0.30 / off.max(0.01)).powi(2)).exp();
    let every = g.every * if g.auto { 1.0 } else { 1.35 };
    let (now, mag) = (g.damage * STEPS_PER_S as f32 / every, parts.holds(gun) as f32);
    let long = mag * g.damage * STEPS_PER_S as f32 / (mag * every + g.reload_empty as f32 * d.loads);
    // The first round after the sights are up; at close range a high power costs more than it shows.
    let near_by = if fit && parts.0[SIGHT] == SIX { least_power(fit) } else { parts.times() };
    let slow = if sights { 1.0 - 0.2 * (d.comes_up - 1.0) } else { 1.0 - 0.03 * (near_by - 1.0) };
    // A dot is found sooner near by too, and weight tells there.
    let slow = if !fit { slow } else if sights { slow * super::fitting::reaches(gun, metres) } else { slow * (1.0 - 0.2 * (d.comes_up / Parts::default().does_on(gun).comes_up - 1.0)) * super::fitting::reaches(gun, metres) };
    // Who is not seen or heard to shoot is shot at less; a lamp is worth having for the rooms.
    let quiet = if !fit { 1.03 } else if gun == 2 { 1.05 } else { 1.02 };
    let hidden = [1.0, 1.0, 1.01, quiet][parts.0[MUZZLE] as usize % 4];
    let lamp = if parts.0[RAIL] == LAMP { 1.04 } else { 1.0 };
    (0.67 * now + 0.33 * long) * hits * slow * hidden * lamp
}

/// Most fights are near, some are not.
pub fn worth_of(p: &Piece) -> f32 {
    worth_of_by(p, false)
}

fn worth_of_by(p: &Piece, fit: bool) -> f32 {
    [(12.0, 0.4), (40.0, 0.4), (90.0, 0.2)].iter().map(|(far, part)| part * worth_by(p.gun, p.parts, *far, fit) / worth_by(0, Parts::default(), *far, fit)).sum()
}

/// What lies there beyond the things of before.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Find {
    Gun(Piece),
    Part { slot: u8, kind: u8 },
    /// Something for the eyes or the ears.
    Wear(super::wear::Item),
    /// A drone by its camera, and how much of its battery is left, in hundredths; the sign says only the camera.
    Drone { camera: u8, left: u8 },
    /// A roll of thin wire (tripwire.rs).
    Wire,
}

#[derive(Clone, Copy, Debug)]
pub struct Lying {
    pub what: Find,
    pub at: [f32; 3],
    pub taken: bool,
}

/// More wires than so nobody carries on purpose.
const WIRES: u8 = 2;

/// What to do about something that lies there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    Leave,
    Take,
    /// Only the rounds in it: the gun stays where it lies.
    Rounds,
    /// The gun on his back is the one to give away, or to put it on: that one first.
    Change,
}

/// Spare rounds with which nobody unloads another gun; and with fewer than the second he goes out of his way for one.
const ENOUGH: u32 = 90;
const SHORT: u32 = 30;
/// So much better a gun has to be for him to give one away, and to be the one in his hands while nothing happens.
const WORTH_IT: f32 = 1.12;
const RATHER: f32 = 1.03;

/// What somebody has of guns, as far as he knows it himself: all that the rule asks for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Holds {
    /// In his hands and on his back.
    pub hand: Option<Piece>,
    pub other: Option<Piece>,
    pub spare: u32,
    /// With rounds for each gun of their own: how many he has of each beside those in the guns. None: `spare` goes into all of them.
    pub rounds: Option<[u32; super::fitting::CALIBRES]>,
    /// Parts go by the class of a gun (fitting.rs).
    pub fit: bool,
    /// He may carry two.
    pub two: bool,
    /// What he wears, and whether his helmet leaves no room for a headset under it.
    pub gear: super::wear::Gear,
    pub tight: bool,
    /// Whether he has a use for drones and wires, the camera of the one he has and one, and how many wires.
    pub flier: Option<(u8, u8)>,
}

impl Holds {
    /// The rule for what lies there. A gun has to be a good deal better, for it takes time and a full magazine away.
    pub fn wants(&self, what: &Find) -> Want {
        self.wants_made(what, None)
    }

    /// What a gun is worth to him, with the rounds that he has for it.
    fn values(&self, p: &Piece) -> f32 {
        worth_of_by(p, self.fit) * if self.rounds.is_some() { super::fitting::by_its_rounds(p.mag + self.spare_for(p.gun)) } else { 1.0 }
    }

    /// The same with what its sign says it is made for (fitting.rs).
    pub fn wants_made(&self, what: &Find, make: Option<u8>) -> Want {
        if let Find::Wear(item) = what {
            return super::wear::wanted(&self.gear, self.tight, *item);
        }
        if let (Find::Drone { .. } | Find::Wire, uses) = (what, self.flier) {
            let wants = uses.is_some_and(|(camera, wires)| match what { Find::Drone { camera: new, .. } => new + 1 > camera, _ => wires < WIRES });
            return if wants { Want::Take } else { Want::Leave };
        }
        let Some(hand) = self.hand else { return if matches!(what, Find::Gun(_)) { Want::Take } else { Want::Leave } };
        match what {
            Find::Gun(new) => {
                let (loaded, spare) = (new.mag > 0, self.spare_for(new.gun));
                let better = |old: &Piece| (loaded || spare > 0) && self.values(new) > WORTH_IT * self.values(old);
                let kept = match self.other {
                    None if self.two && (loaded || spare > 0) => Want::Take,
                    Some(other) if self.two && self.values(&other) < self.values(&hand) => if better(&other) { Want::Change } else { Want::Leave },
                    _ if better(&hand) => Want::Take,
                    _ => Want::Leave,
                };
                if kept == Want::Leave && loaded && spare < ENOUGH && self.wants_rounds(new.gun) { Want::Rounds } else { kept }
            }
            Find::Part { slot, kind } => {
                let gains = |p: &Piece| {
                    let s = *slot as usize;
                    if self.fit {
                        let with = Piece { parts: p.parts.with(s, *kind), ..*p };
                        return super::fitting::fits(p.gun, s, *kind, make) && super::fitting::worth_as_used(&with) > 1.01 * super::fitting::worth_as_used(p);
                    }
                    Parts::goes_on(p.gun, s, *kind) && worth_of(&Piece { parts: p.parts.with(s, *kind), ..*p }) > 1.01 * worth_of(p)
                };
                if gains(&hand) { Want::Take } else if self.other.as_ref().is_some_and(gains) { Want::Change } else { Want::Leave }
            }
            Find::Wear(_) | Find::Drone { .. } | Find::Wire => Want::Leave,
        }
    }

    /// With nobody about the better of the two belongs into the hands: a part or an exchange may have left the worse one there.
    /// An empty one can be loaded there while there are rounds for it; without any the rounds in the guns decide first.
    pub fn rather_has_the_other(&self) -> bool {
        let fires = |p: &Piece| p.mag > 0 || self.spare_for(p.gun) > 0;
        self.hand.zip(self.other).is_some_and(|(hand, other)| fires(&other) && (!fires(&hand) || self.values(&other) > RATHER * self.values(&hand) && (self.spare_for(other.gun) > 0 || other.mag >= hand.mag)))
    }
}

/// Whether the gun on his back is the better one at this distance by enough to be worth the time. Empty hands count for little when he is near.
pub fn changes(hand: Piece, other: Piece, metres: f32, fit: bool) -> bool {
    if other.mag == 0 {
        return false;
    }
    if hand.mag == 0 {
        return true;
    }
    metres > 30.0 && worth_by(other.gun, other.parts, metres, fit) > 1.5 * worth_by(hand.gun, hand.parts, metres, fit)
}

/// What he has beyond the gun in his hands.
#[derive(Clone, Copy, Debug, Default)]
pub struct Kit {
    /// On the gun in his hands.
    pub parts: Parts,
    /// The one on his back, and whether the one in his hands is the second.
    pub other: Option<Piece>,
    pub second: bool,
    /// Steps until the other gun is ready; the two change places on the way.
    pub change: u32,
    pub lamp_on: bool,
    /// The power [`SIX`] is turned to; 0: as high as it goes.
    pub power: f32,
    /// 0 to 1: how blind a lamp has made him, and whether one shines into his eyes just now (lamp.rs).
    pub dazzled: f32,
    pub glares: bool,
    /// Where that lamp was in his view: to the right and up.
    pub glare_at: [f32; 2],
    /// What a stun grenade has left in his eyes (dazed.rs).
    pub dazed: super::dazed::Dazed,
    /// What he wears before his eyes and on his ears (wear.rs).
    pub gear: super::wear::Gear,
    /// His drone and his wires (drone.rs).
    pub pack: super::drone::Pack,
    /// What is on his guns counts by their class (fitting.rs), and rounds for the guns that are not in his hands, by gun.
    pub fit: bool,
    pub rounds: [u32; super::fitting::CALIBRES],
}

impl Kit {
    pub fn has_lamp(&self) -> bool {
        self.parts.0[RAIL] == LAMP
    }

    /// What the sight shows now.
    pub fn times(&self) -> f32 {
        if self.parts.0[SIGHT] == SIX && self.power > 0.0 { self.power } else { self.parts.times() }
    }

    /// The fire before the muzzle can be seen in this step.
    pub fn flashes(&self, left: u32) -> bool {
        // A step is over before anybody's picture of it is drawn: what a hider leaves of the fire no picture ever showed, and only bots saw it.
        left > [0, 0, u32::MAX, u32::MAX][self.parts.0[MUZZLE] as usize % 4]
    }
}

impl Fighter {
    /// What the parts on the gun in his hands do.
    pub(super) fn does(&self) -> Does {
        if self.kit.fit { self.kit.parts.does_on(self.gun) } else { self.kit.parts.does() }
    }

    pub fn piece(&self) -> Option<Piece> {
        self.armed.then_some(Piece { gun: self.gun, mag: self.mag, parts: self.kit.parts })
    }

    pub(super) fn takes_in_hand(&mut self, p: Piece) {
        (self.armed, self.gun, self.mag, self.kit.parts, self.kit.power) = (true, p.gun, p.mag, p.parts, 0.0);
        // What the older rules know of sights: a scope or none.
        self.scope = p.parts.times() > 1.0;
        self.kit.lamp_on &= self.kit.has_lamp();
        self.reload_left = 0;
    }

    /// Steps until the sights are up.
    pub(super) fn sights_up(&self) -> u32 {
        (super::world::SIGHTS_UP as f32 * self.does().comes_up).round() as u32
    }
}

/// What lies about beyond what lay there before, with dice of its own: nothing else on the island moves. How often is assumed.
pub(super) fn strew(seed: u64, land: &Land, blocks: &[Block]) -> Vec<Lying> {
    const OFTEN: [(usize, u8, f32); 15] = [
        (SIGHT, DOT, 0.16), (SIGHT, HOLO, 0.12), (SIGHT, TWO, 0.10), (SIGHT, THREE, 0.07), (SIGHT, SIX, 0.04), (MUZZLE, COMPENSATOR, 0.10), (MUZZLE, HIDER, 0.10), (MUZZLE, SILENCER, 0.06),
        (GRIP, UPRIGHT, 0.10), (GRIP, ANGLED, 0.10), (GRIP, LIGHT, 0.08), (MAGAZINE, LONGER, 0.12), (MAGAZINE, QUICK, 0.12), (RAIL, LAMP, 0.20), (RAIL, LASER, 0.10),
    ];
    let mut dice = Rng::new(seed ^ 0x7061_7274_73);
    let mut all = Vec::new();
    for b in blocks.iter().filter(|b| b.solid == Solid::Roof) {
        for (slot, kind, chance) in OFTEN {
            if dice.next_f32() < chance {
                let (x, z) = (dice.range_f32(b.lo[0] + 1.2, b.hi[0] - 1.2), dice.range_f32(b.lo[1] + 1.2, b.hi[1] - 1.2));
                all.push(Lying { what: Find::Part { slot: slot as u8, kind }, at: [x, land.surface(x, z), z], taken: false });
            }
        }
    }
    all
}

/// One of the things of before as something for the rule here; none: it is taken up as ever.
fn as_find(l: &Loot) -> Option<Find> {
    match l.kind {
        LootKind::Rifle => Some(Find::Gun(Piece { gun: l.gun, mag: real::GUNS[l.gun as usize].mag, parts: Parts::default() })),
        LootKind::Scope => Some(Find::Part { slot: SIGHT as u8, kind: FOUR }),
        _ => None,
    }
}

/// The nearest thing at somebody's feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Near {
    Loot(usize),
    Lying(usize),
}

impl Battle {
    /// Guns and parts are taken up by the rules of this file.
    pub(super) fn has_kits(&self) -> bool {
        self.config.two_guns || self.config.parts
    }

    /// How far the shots of somebody carry, of what a shot does. Published is only that a silencer makes it less; how much is assumed: 110 m for 450.
    pub(super) fn silenced(&self, by: usize) -> f32 {
        match self.fighters.get(by).filter(|f| f.kit.parts.0[MUZZLE] == SILENCER) {
            Some(f) if f.kit.fit => super::fitting::carries(f.gun),
            Some(_) => 0.25,
            None => 1.0,
        }
    }

    pub(super) fn holds(&self, i: usize) -> Holds {
        let f = &self.fighters[i];
        Holds { hand: f.piece(), other: f.kit.other, spare: f.spare, rounds: if self.counts_calibres(i) { Some(f.rounds_by_calibre()) } else if i == self.me { self.rounds_for_each() } else { None }, fit: self.config.parts_fit, two: self.config.two_guns, gear: f.kit.gear, tight: f.is_tight(), flier: (self.config.drones && self.is_a_player(i)).then(|| (if self.drones.iter().any(|d| d.by == i) { u8::MAX } else { f.kit.pack.drone }, f.kit.pack.wires)) }
    }

    /// Everything somebody can take up where he stands, in the one order that the key, the sign and the bots go by: what he wants before what he does not, and
    /// of both the nearest first. Armour he would not put on is not among it: the key does nothing with that.
    pub(super) fn at_his_feet(&self, i: usize) -> Vec<(Near, Option<Find>, Want)> {
        let (f, holds) = (&self.fighters[i], self.holds(i));
        let far = |x: f32, z: f32| (x - f.x).hypot(z - f.z);
        let mut all: Vec<(f32, Near, Option<Find>)> = self.loot.iter().enumerate().filter(|(_, l)| l.in_reach_of(f) && self.wants(i, l)).map(|(n, l)| (far(l.x, l.z), Near::Loot(n), as_find(l))).collect();
        all.extend(self.lying.iter().enumerate().filter(|(_, l)| !l.taken && (l.at[1] - f.y).abs() < 1.6 && far(l.at[0], l.at[2]) < 1.8).map(|(n, l)| (far(l.at[0], l.at[2]), Near::Lying(n), Some(l.what))));
        let mut all: Vec<_> = all.into_iter().map(|(far, near, what)| (far, near, what, what.map_or(Want::Take, |w| holds.wants_made(&w, self.make_of(near))))).collect();
        for (_, near, _, want) in all.iter_mut() {
            // Rounds for no gun of his.
            if matches!(*near, Near::Loot(n) if self.loot[n].kind == LootKind::Ammo && self.has_no_use(i, &self.loot[n])) {
                *want = Want::Leave;
            }
        }
        all.sort_by(|a, b| (a.3 == Want::Leave).cmp(&(b.3 == Want::Leave)).then(a.0.total_cmp(&b.0)));
        all.into_iter().map(|(_, near, what, want)| (near, what, want)).collect()
    }

    /// What the player's sign shows and his key takes.
    pub(super) fn nearest_find(&self) -> Option<(Near, Option<Find>)> {
        self.at_his_feet(self.me).first().map(|(near, what, _)| (*near, *what))
    }

    /// A gun or a scope of before, which only the rules here may take up.
    pub(super) fn is_a_find(&self, l: &Loot) -> bool {
        self.has_kits() && as_find(l).is_some()
    }

    /// Takes up what these rules know. False: something else comes first, and it goes on as before.
    pub(super) fn takes_up(&mut self, i: usize) -> bool {
        if !self.has_kits() {
            return false;
        }
        let Some(&(near, what, want)) = self.at_his_feet(i).first() else { return false };
        // A bot leaves what it does not want. The player's key takes it, unless there is a door to open or a car to get into.
        if want == Want::Leave && (i != self.me || self.raid.is_some() || self.door_before(self.me).is_some_and(|d| self.is_shut(d)) || self.car_near().is_some()) {
            return true;
        }
        let Some(what) = what else { return false };
        if i != self.me && want == Want::Change {
            self.changes_places(i);
        }
        let (origin, make) = (self.origin_of(near), self.make_of(near));
        let on_the_back = self.config.two_guns && self.fighters[i].armed && self.fighters[i].kit.other.is_none();
        let done = match what {
            Find::Gun(gun) if want == Want::Rounds => {
                if self.counts_calibres(i) {
                    self.fighters[i].gets_calibre(gun.gun, gun.mag);
                } else {
                    self.gets_rounds(i, Some(origin.kind), gun.mag);
                }
                self.notes_emptied(i, origin);
                self.lying.push(Lying { what: Find::Gun(Piece { mag: 0, ..gun }), at: self.place_of(near), taken: false });
                true
            }
            Find::Gun(new) => {
                let done = self.takes_gun(i, new);
                self.notes_taken(i, origin, on_the_back);
                done
            }
            Find::Part { slot, kind } => self.fits(i, slot as usize, kind, make),
            Find::Wear(item) => self.wears(i, item),
            Find::Drone { camera, left } => self.takes_drone(i, camera, left),
            Find::Wire => self.takes_wire(i),
        };
        if done {
            match near {
                Near::Loot(n) => self.loot[n].taken = true,
                Near::Lying(n) => self.lying[n].taken = true,
            }
        }
        if i == self.me && done {
            self.has_picked();
        }
        true
    }

    fn place_of(&self, near: Near) -> [f32; 3] {
        match near {
            Near::Loot(n) => [self.loot[n].x, self.loot[n].y, self.loot[n].z],
            Near::Lying(n) => self.lying[n].at,
        }
    }

    fn takes_gun(&mut self, i: usize, new: Piece) -> bool {
        let (two, f) = (self.config.two_guns, &mut self.fighters[i]);
        if let Some(old) = f.piece() {
            if two && f.kit.other.is_none() {
                f.kit.other = Some(new);
                return true;
            }
            self.drops(i, Find::Gun(old));
        }
        let calibres = self.counts_calibres(i);
        let f = &mut self.fighters[i];
        if calibres {
            f.sorts_rounds(new.gun);
        }
        self.turns_to_the_rounds_of(i, new.gun);
        let f = &mut self.fighters[i];
        f.takes_in_hand(new);
        f.kit.change = if f.kit.change > 0 { f.kit.change } else { READY[new.gun as usize % 4] };
        true
    }

    /// On the gun in his hands, else on the other. What was there falls to the ground.
    fn fits(&mut self, i: usize, slot: usize, kind: u8, make: Option<u8>) -> bool {
        if !self.config.parts && !(slot == SIGHT && kind == FOUR) {
            return false;
        }
        let fit = self.config.parts_fit;
        let goes = |gun: u8| if fit { super::fitting::fits(gun, slot, kind, make) } else { Parts::goes_on(gun, slot, kind) };
        let f = &mut self.fighters[i];
        let (old, over, hand, gun) = if f.armed && goes(f.gun) {
            let old = f.kit.parts.0[slot];
            let (p, left) = (f.piece().expect("he is armed"), f.reload_left);
            f.takes_in_hand(Piece { parts: p.parts.with(slot, kind), ..p });
            f.reload_left = left;
            // Rounds for which there is no room any more go to the others.
            let over = f.mag.saturating_sub(f.kit.parts.holds(f.gun));
            f.mag -= over;
            (old, over, true, f.gun)
        } else if let Some(p) = f.kit.other.as_mut().filter(|p| goes(p.gun)) {
            let old = p.parts.0[slot];
            p.parts = p.parts.with(slot, kind);
            let over = p.mag.saturating_sub(p.parts.holds(p.gun));
            p.mag -= over;
            (old, over, false, p.gun)
        } else {
            return false;
        };
        if self.counts_calibres(i) {
            self.fighters[i].gets_calibre(gun, over);
        } else {
            let kind = self.kind_in(i, hand);
            self.gets_rounds(i, kind, over);
        }
        if old > 0 {
            self.notes_make(gun, slot);
            self.drops(i, Find::Part { slot: slot as u8, kind: old });
        }
        true
    }

    /// Before his feet, so that it is not what lies nearest the next moment.
    pub(super) fn drops(&mut self, i: usize, what: Find) {
        self.notes_drop(i, &what);
        let f = &self.fighters[i];
        let (x, z) = (f.x + 0.7 * f.yaw.sin(), f.z + 0.7 * f.yaw.cos());
        let at = [x, self.lies_at(x, z, f.y + 0.1), z];
        self.lying.push(Lying { what, at, taken: false });
    }

    /// Who fell leaves both guns as they are.
    pub(super) fn leaves_guns(&mut self, i: usize) {
        let f = &self.fighters[i];
        let (hand, other, at, first) = (f.piece(), f.kit.other, [f.x, f.y, f.z], self.lying.len());
        for (k, p) in [hand, other].into_iter().flatten().enumerate() {
            let x = at[0] - 0.5 * k as f32;
            self.lying.push(Lying { what: Find::Gun(p), at: [x, at[1], at[2]], taken: false });
        }
        self.notes_fallen(i, first);
        self.leaves_wear(i);
        self.leaves_pack(i);
        self.fighters[i].kit = Kit { fit: self.config.parts_fit, ..Kit::default() };
    }

    /// The two guns change places at once, and the time for it begins.
    fn changes_places(&mut self, i: usize) -> bool {
        let calibres = self.counts_calibres(i);
        let f = &mut self.fighters[i];
        let (Some(hand), Some(other)) = (f.piece(), f.kit.other) else { return false };
        if calibres {
            f.sorts_rounds(other.gun);
        }
        self.turns_to_the_rounds_of(i, other.gun);
        let f = &mut self.fighters[i];
        f.takes_in_hand(other);
        (f.kit.other, f.kit.second, f.kit.change) = (Some(hand), !f.kit.second, READY[other.gun as usize % 4] + PUTS_AWAY);
        (f.heal_left, f.arms.last) = (0, 0);
        true
    }

    /// Takes the other gun into his hands. Nothing can be fired or loaded until it is up.
    pub(super) fn takes_other_gun(&mut self, i: usize) -> bool {
        let f = &self.fighters[i];
        self.config.two_guns && f.kit.change == 0 && f.throw_left == 0 && !f.swims && self.changes_places(i)
    }

    /// The keys of the player for all of this: `1` and `2` for the guns, `t` for the lamp, `Equal` and `Minus` for the power of a sight.
    pub(super) fn kit_keys(&mut self, input: &StepInput) {
        if !self.has_kits() {
            return;
        }
        // Glasses are put on without a gun as well.
        self.wear_keys(input);
        if !self.fighters[self.me].armed {
            return;
        }
        let [one, two, lamp, more, less] = ["1", "2", "t", "Equal", "Minus"].map(|k| self.pressed(input, k));
        let kit = &mut self.fighters[self.me].kit;
        if self.config.lamps && lamp && kit.has_lamp() {
            kit.lamp_on = !kit.lamp_on;
        }
        if kit.parts.0[SIGHT] == SIX && more != less {
            kit.power = (kit.times() + if more { 1.0 } else { -1.0 }).clamp(least_power(kit.fit), TIMES[SIX as usize]);
        }
        if one && kit.second || two && !kit.second {
            self.takes_other_gun(self.me);
        }
    }

    /// What a bot does with it: the better gun for the distance, and its lamp.
    pub(super) fn bot_uses_kit(&mut self, i: usize) {
        if !self.has_kits() || !self.fighters[i].armed || (self.step + i as u64) % 8 != 0 {
            return;
        }
        let f = &self.fighters[i];
        if let (Some(hand), Some(other), Some(known), 0) = (f.piece(), f.kit.other, f.mind.known, f.reload_left) {
            let far = (known.at.0 - f.x).hypot(known.at.1 - f.z);
            if known.seen && changes(hand, other, far, self.config.parts_fit) {
                self.takes_other_gun(i);
            }
        } else if f.mind.known.is_none() && f.reload_left == 0 && f.heal_left == 0 && self.holds(i).rather_has_the_other() {
            self.takes_other_gun(i);
        } else if f.mind.known.is_none() && f.mag == 0 && f.spare > 0 && f.reload_left == 0 && f.heal_left == 0 && f.kit.change == 0 {
            // The one that came back empty.
            self.reload(i);
        }
        if self.config.lamps {
            self.bot_uses_lamp(i);
        }
        self.bot_minds_its_eyes(i);
    }

    /// By these rules a gun or a scope of before is not worth the way for him: else he would stand before it for ever.
    pub(super) fn has_no_use(&self, i: usize, l: &Loot) -> bool {
        self.has_kits() && as_find(l).is_some_and(|what| self.holds(i).wants_made(&what, self.make_of_loot(l)) == Want::Leave)
            || l.kind == LootKind::Ammo && self.config.calibres() && !self.holds(i).wants_rounds(l.gun)
    }

    /// The nearest thing beyond those of before that a bot would go for, within reach of `best`.
    pub(super) fn worth_going_for(&self, i: usize, best: f32) -> Option<(f32, f32, f32)> {
        let f = &self.fighters[i];
        if !self.has_kits() {
            return None;
        }
        // A longer way than so for a part nobody goes.
        let holds = self.holds(i);
        let reach = best.min(if f.armed && !holds.is_out_of_rounds() { 40.0 } else { 120.0 });
        let far = |at: &[f32; 3]| (at[0] - f.x).hypot(at[2] - f.z);
        let about = |at: &[f32; 3], what: &Find, make: Option<u8>| {
            // For something to wear nobody without a gun goes a way.
            far(at) < if f.armed || !matches!(what, Find::Wear(_) | Find::Drone { .. } | Find::Wire) { reach } else { 3.0 } && self.next_zone.outside(at[0], at[2]) == 0.0 && match holds.wants_made(what, make) { Want::Leave => false, Want::Rounds => (if let Find::Gun(p) = what { holds.spare_for(p.gun) } else { holds.spare }) < SHORT, _ => true }
        };
        let lying = self.lying.iter().enumerate().filter(|(n, l)| !l.taken && about(&l.at, &l.what, self.make_of(Near::Lying(*n)))).map(|(_, l)| l.at);
        // A second gun among the things of before.
        let guns = self.loot.iter().filter(|l| f.armed && !l.taken && l.kind == LootKind::Rifle).filter_map(|l| Some(([l.x, l.y, l.z], as_find(l)?))).filter(|(at, what)| about(at, what, None)).map(|g| g.0);
        lying.chain(guns).min_by(|a, b| far(a).total_cmp(&far(b))).map(|at| (at[0], at[2], at[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BattleConfig, Level};
    use super::*;
    use rayon::prelude::*;

    fn piece(gun: u8) -> Piece {
        Piece { gun, mag: real::GUNS[gun as usize].mag, parts: Parts::default() }
    }

    /// With rounds enough, so that nobody unloads anything.
    fn holds(hand: Option<Piece>, other: Option<Piece>) -> Holds {
        Holds { hand, other, spare: ENOUGH, two: true, ..Holds::default() }
    }

    pub(super) fn field() -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, like: false, two_guns: true, parts: true, lamps: true, ..BattleConfig::official_close() });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        b.stand(0, (200.0, 60.0), 0);
        b.stand(1, (200.0, 390.0), 0);
        b.fighters[1].alive = false;
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare, me.yaw, me.pitch) = (true, 30, 90, 0.0, 0.0);
        me.stays_put();
        b
    }

    fn lay(b: &mut Battle, what: Find) {
        let f = &b.fighters[0];
        let at = [f.x, f.y, f.z + 0.3];
        b.lying.push(Lying { what, at, taken: false });
    }

    fn act(b: &mut Battle, key: &str, wait: u32) {
        b.act_unseen(&[StepInput::hold(&[key], 1), StepInput::wait(wait)]).unwrap();
    }

    #[test]
    fn two_guns_are_carried_and_keep_their_rounds_and_parts() {
        let mut b = field();
        b.fighters[0].mag = 12;
        lay(&mut b, Find::Gun(Piece { gun: 1, mag: 7, parts: Parts([DOT, HIDER, 0, 0, 0]) }));
        act(&mut b, "f", 1);
        assert_eq!((b.player().gun, b.player().mag, b.player().kit.other.unwrap().gun), (0, 12, 1), "the second one goes on his back");
        act(&mut b, "1", 30);
        assert_eq!(b.player().gun, 0, "it is in his hands already");
        // In the time it takes nothing is fired.
        b.act_unseen(&[StepInput::hold(&["2"], 1), StepInput { buttons: vec!["0".into()], ..StepInput::wait(15) }]).unwrap();
        assert_eq!((b.player().gun, b.player().mag, b.truth().shots), (1, 7, 0));
        b.act_unseen(&[StepInput::wait(8), StepInput { buttons: vec!["0".into()], ..StepInput::wait(4) }]).unwrap();
        assert!(b.player().mag < 7);
        let left = b.player().mag;
        // With both hands full it is an exchange on the ground.
        lay(&mut b, Find::Gun(piece(3)));
        act(&mut b, "f", 1);
        assert_eq!((b.player().gun, b.player().kit.other.unwrap()), (3, Piece { gun: 0, mag: 12, parts: Parts::default() }));
        let lies = b.lying.iter().find(|l| !l.taken).unwrap();
        assert_eq!(lies.what, Find::Gun(Piece { gun: 1, mag: left, parts: Parts([DOT, HIDER, 0, 0, 0]) }));
    }

    #[test]
    fn a_part_goes_where_it_fits_and_the_old_one_falls() {
        let mut b = field();
        (b.fighters[0].gun, b.fighters[0].kit.other) = (1, Some(piece(0)));
        lay(&mut b, Find::Part { slot: GRIP as u8, kind: UPRIGHT });
        act(&mut b, "f", 1);
        assert_eq!((b.player().kit.parts.0[GRIP], b.player().kit.other.unwrap().parts.0[GRIP]), (0, UPRIGHT), "no grip goes on the AKM");
        for kind in [DOT, SIX] {
            b.lying.clear();
            lay(&mut b, Find::Part { slot: SIGHT as u8, kind });
            act(&mut b, "f", 1);
            assert_eq!(b.player().kit.parts.0[SIGHT], kind);
        }
        assert!(b.lying.iter().any(|l| !l.taken && l.what == Find::Part { slot: 0, kind: DOT }));
        // The power goes from six to three and no further.
        for (key, times) in [("Minus", 5.0), ("Minus", 4.0), ("Minus", 3.0), ("Minus", 3.0), ("Equal", 4.0)] {
            act(&mut b, key, 1);
            assert_eq!(b.player().kit.times(), times);
        }
        // Rounds that no longer have room are not lost.
        b.fighters[0].kit.parts = Parts([0, 0, 0, LONGER, 0]);
        (b.fighters[0].mag, b.fighters[0].spare) = (40, 5);
        b.lying.clear();
        lay(&mut b, Find::Part { slot: MAGAZINE as u8, kind: QUICK });
        act(&mut b, "f", 1);
        assert_eq!((b.player().mag, b.player().spare), (30, 15));
    }

    #[test]
    fn a_magazine_holds_more_or_loads_faster() {
        let loads = |kind: u8| {
            let mut b = field();
            (b.fighters[0].mag, b.fighters[0].kit.parts) = (0, Parts::default().with(MAGAZINE, kind));
            act(&mut b, "r", 1);
            let steps = (0..200).take_while(|_| { b.act_unseen(&[StepInput::wait(1)]).unwrap(); b.player().mag == 0 }).count();
            (steps, b.player().mag)
        };
        let (bare, longer, quick) = (loads(0), loads(LONGER), loads(QUICK));
        assert_eq!((bare.1, longer.1, quick.1), (30, 40, 30));
        assert!((quick.0 as f32 / bare.0 as f32 - 0.7).abs() < 0.04 && longer.0 == bare.0, "{bare:?} {longer:?} {quick:?}");
    }

    #[test]
    fn every_part_changes_the_climb_as_it_says() {
        let climbs = |gun: u8, parts: Parts| {
            let mut b = field();
            (b.fighters[0].gun, b.fighters[0].kit.parts) = (gun, parts);
            (0..8).for_each(|_| { b.step += 3; b.kicks(0); });
            [b.player().yaw.abs(), b.player().pitch]
        };
        let bare = climbs(0, Parts::default());
        for (slot, kind, up) in [(MUZZLE, COMPENSATOR, 0.6375), (MUZZLE, HIDER, 0.81), (MUZZLE, SILENCER, 1.0), (GRIP, UPRIGHT, 0.68), (GRIP, ANGLED, 0.8)] {
            let with = climbs(0, Parts::default().with(slot, kind));
            assert!((with[1] / bare[1] - up).abs() < 0.01, "{slot} {kind}: {} and not {up}", with[1] / bare[1]);
        }
        assert!((climbs(0, Parts::default().with(GRIP, ANGLED))[0] / bare[0] - 0.85).abs() < 0.01);
        let both = climbs(0, Parts([0, COMPENSATOR, UPRIGHT, 0, 0]));
        assert!(both[1] < bare[1] * 0.45);
    }

    #[test]
    fn what_is_worth_taking_up() {
        let part = |slot: usize, kind: u8| Find::Part { slot: slot as u8, kind };
        let m4 = piece(0);
        assert_eq!(holds(None, None).wants(&Find::Gun(piece(2))), Want::Take);
        assert_eq!(holds(None, None).wants(&part(SIGHT, DOT)), Want::Leave, "no gun to put it on");
        assert_eq!(holds(Some(m4), None).wants(&Find::Gun(piece(2))), Want::Take);
        assert_eq!(holds(Some(m4), Some(piece(1))).wants(&Find::Gun(m4)), Want::Leave, "it has that already");
        let full = Piece { parts: Parts([FOUR, COMPENSATOR, UPRIGHT, LONGER, LASER]), ..m4 };
        assert_eq!(holds(Some(m4), Some(m4)).wants(&Find::Gun(full)), Want::Take);
        assert_eq!(holds(Some(full), Some(piece(1))).wants(&Find::Gun(full)), Want::Change);
        for (slot, kinds) in KINDS.iter().enumerate() {
            for kind in 1..=*kinds {
                let bare = holds(Some(m4), None).wants(&part(slot, kind));
                assert_eq!(bare, Want::Take, "slot {slot} kind {kind} on a bare gun");
                let has = Piece { parts: Parts::default().with(slot, kind), ..m4 };
                assert_eq!(holds(Some(has), None).wants(&part(slot, kind)), Want::Leave, "slot {slot} kind {kind} twice");
            }
        }
        // Never back and forth between two things.
        for (slot, kinds) in KINDS.iter().enumerate() {
            for (a, b) in (1..=*kinds).flat_map(|a| (1..=*kinds).map(move |b| (a, b))) {
                let on = |k: u8| Piece { parts: Parts::default().with(slot, k), ..m4 };
                assert!(holds(Some(on(a)), None).wants(&part(slot, b)) == Want::Leave || holds(Some(on(b)), None).wants(&part(slot, a)) == Want::Leave);
            }
        }
        assert_eq!(holds(Some(piece(1)), Some(m4)).wants(&part(GRIP, UPRIGHT)), Want::Change);
    }

    #[test]
    fn the_better_gun_for_the_distance() {
        let far = Piece { parts: Parts([FOUR, COMPENSATOR, UPRIGHT, 0, 0]), ..piece(0) };
        let near = piece(1);
        assert!(changes(near, far, 120.0, false) && !changes(far, near, 120.0, false) && !changes(near, far, 12.0, false));
        assert!(changes(Piece { mag: 0, ..near }, far, 12.0, false) && !changes(Piece { mag: 0, ..near }, Piece { mag: 0, ..far }, 12.0, false));
        // A better sight is worth more the farther he is.
        let gain = |m: f32| worth(0, Parts::default().with(SIGHT, FOUR), m) / worth(0, Parts::default(), m);
        assert!(gain(100.0) > gain(40.0) && gain(12.0) < 1.0);
    }

    #[test]
    fn what_lay_about_before_lies_where_it_did() {
        let made = |parts: bool| Battle::new(11, BattleConfig { two_guns: parts, parts, lamps: parts, dim_rooms: parts, ..BattleConfig::official_close() });
        let (with, without) = (made(true), made(false));
        let all = |b: &Battle| b.loot.iter().map(|l| (l.kind, l.x.to_bits(), l.y.to_bits(), l.z.to_bits(), l.gun)).collect::<Vec<_>>();
        assert!(all(&with) == all(&without) && without.lying.is_empty() && with.blocks.len() == without.blocks.len());
        let each = with.lying.len() as f32 / with.houses.len() as f32;
        assert!((1.2..2.0).contains(&each), "{each} parts a house");
        assert!(with.fighters.iter().zip(&without.fighters).all(|(a, b)| (a.x, a.z, a.yaw) == (b.x, b.z, b.yaw)));
    }

    #[test]
    fn bots_take_parts_and_a_second_gun() {
        // One island alone says little: of 25 with a gun one or two more or less decide it.
        let count = |seed: u64, armour: bool| {
            let close = BattleConfig::official_close();
            let mut b = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 60, bots_play: Level::High, like: false, armour_levels: armour, open_faces: armour, kicks_doors: armour, ..close });
            b.goes_on = true;
            b.fighters[0].alive = false;
            (0..150 * 30).for_each(|_| b.advance(&StepInput::wait(1)));
            let armed: Vec<&Fighter> = b.fighters[1..].iter().filter(|f| f.armed).collect();
            [armed.len(), armed.iter().filter(|f| f.kit.other.is_some()).count(), armed.iter().filter(|f| f.kit.parts != Parts::default()).count()]
        };
        let all = |armour: bool| (985_211..985_219u64).into_par_iter().map(|seed| count(seed, armour)).reduce(|| [0; 3], |a, b| [a[0] + b[0], a[1] + b[1], a[2] + b[2]]);
        let ([armed, two, parts], [_, plain, _]) = (all(true), all(false));
        // Of eight islands 27 of 176 had two and 45 had parts after 150 s; without levels of armour 26 of 174 and 44.
        assert!(armed > 40 && two * 10 > armed && parts * 5 > armed && two.abs_diff(plain) * 10 < armed, "{armed} armed, {two} with two guns, {parts} with parts");
        println!("{armed} armed, {two} with two guns, {parts} with parts");
    }
}
