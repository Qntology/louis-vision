//! How guns and their magazines are handled, as the hands do it. One account of it for what he sees of himself and for what others see of him: at so much of
//! the time gone, where each hand is, where the gun and the magazine are, and whether the bolt stands open. Places are said in the frame of the gun (x to its
//! right, y up, z the way it points) or of the chest (origin between the shoulders), so that it holds in every stance.
//!
//! The four guns are of four handlings (gun_bodies.rs): a carbine whose straight magazine drops at a button by the right first finger and whose bolt a catch
//! on the left lets go; a rifle whose curved magazine is rocked out and in and whose handle on the right is pulled, for its bolt shuts on the last round; a
//! submachine gun that drops its magazine and has a catch on the left; and a long rifle whose magazine is rocked in and whose knob on the left is pulled.
//! There is no pistol and no shotgun among them.
//!
//! What whoever keeps the rules of magazines has to say, he says in [`now`], [`carried`] and nowhere else.

use std::f32::consts::{PI, TAU};

use super::super::magazines::{Magazines, FROM_BAG, PRESS};
use super::super::moves::soft;
use super::super::real;
use super::super::world::Fighter;
use super::gun_bodies::MAGS;
use super::solid::{add, cross, dot, frame, len, lerp, mul, sub, unit, V};

/// What is done with a gun or a magazine just now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Another magazine from the vest. `quick`: the old one is let fall, else it goes back into a pouch.
    FromVest { quick: bool },
    /// The gun hangs on its sling, the bag is swung round to the front, a magazine taken out of it. `quick` as above.
    FromBag { quick: bool },
    /// A cartridge is pressed into a magazine he holds before him; `part` is that of one cartridge.
    LoadsRounds,
    /// The thumb pushes one out.
    Unloads,
    /// Out, a look at it and a weighing in the hand, back.
    ChecksMagazine,
}

#[derive(Clone, Copy, Debug)]
pub struct Handled {
    pub act: Act,
    /// 0 to 1: how much of it is done. Of `LoadsRounds` and `Unloads`: of this one cartridge.
    pub part: f32,
    /// What the magazine of the gun holds and what is in it; of `LoadsRounds` and `Unloads` those of the one in his hand, before the cartridge that is just
    /// going in or out.
    pub size: u32,
    pub rounds: u32,
    /// What the one that goes into the gun holds and has in it.
    pub next: (u32, u32),
    /// The gun was shot empty: its bolt or handle has to be worked.
    pub empty: bool,
    /// How long all of it takes, for what falls.
    pub seconds: f32,
    /// 0 to 1, only for the pressing of cartridges: how far he has settled into it. The others go there and back by themselves.
    pub settled: f32,
}

/// The magazines he has on him.
#[derive(Clone, Copy, Debug)]
pub struct Carried {
    /// What the one for the gun in his hands holds and has in it.
    pub size: u32,
    pub rounds: u32,
    /// How many stand in the pouches of his vest.
    pub pouches: u32,
}

/// What somebody does just now with his gun or its magazines.
pub fn now(f: &Fighter) -> Option<Handled> {
    #[cfg(test)]
    if let Some(h) = SHOWN.with(std::cell::Cell::get) {
        return Some(h);
    }
    if !f.armed {
        return None;
    }
    let c = carried(f);
    if f.reload_left > 0 {
        let steps = steps(f);
        let part = 1.0 - (f.reload_left as f32 / steps as f32).min(1.0);
        // By the rules of magazines he takes one out of a pouch or out of the bag, and drops the old one only in haste. Who has none of that (a bot) drops
        // an empty one and loads out of his vest.
        let (act, next) = match f.mags.taking {
            Some((slot, _, hastes)) => {
                let next = f.mags.all.get(slot).map_or((c.size, c.size), |m| (u32::from(m.size), u32::from(m.rounds)));
                let bag = slot >= Magazines::pouches(f.vest);
                (if bag { Act::FromBag { quick: hastes } } else { Act::FromVest { quick: hastes } }, next)
            }
            None => (Act::FromVest { quick: f.mag == 0 }, (c.size, c.size)),
        };
        return Some(Handled { act, part, size: c.size, rounds: c.rounds, next, empty: f.mag == 0, seconds: steps as f32 / real_steps(), settled: 1.0 });
    }
    let p = f.mags.pressing?;
    let m = f.mags.all.get(p.slot)?;
    // Before the first one the magazine and the carton come into his hands.
    let part = 1.0 - (p.left as f32 / PRESS as f32).min(1.0);
    let settled = 1.0 - (p.left.saturating_sub(PRESS) as f32 / (2 * PRESS) as f32).min(1.0);
    let (size, rounds) = (u32::from(m.size), u32::from(m.rounds));
    Some(Handled { act: Act::LoadsRounds, part, size, rounds, next: (size, rounds), empty: false, seconds: PRESS as f32 / real_steps(), settled })
}

// For pictures and tests of what nobody's rules ask for yet.
#[cfg(test)]
thread_local! {
    pub static SHOWN: std::cell::Cell<Option<Handled>> = const { std::cell::Cell::new(None) };
}

pub fn carried(f: &Fighter) -> Carried {
    let size = f.mags.size_in(f.gun, f.kit.parts.holds(f.gun));
    // Who has no magazines by the rules has three pouches full of them.
    let pouches = if f.mags.all.is_empty() { Magazines::pouches(true) } else { f.mags.all.len().min(Magazines::pouches(f.vest)) };
    Carried { size, rounds: f.mag, pouches: pouches as u32 }
}

fn real_steps() -> f32 {
    1.0 / super::super::STEP_S
}

/// So much less it takes when the old magazine is thrown away (magazines.rs).
const HASTE: f32 = 0.72;

/// Steps this reload takes, without what a hurt arm adds to it.
pub fn steps(f: &Fighter) -> u32 {
    let gun = real::GUNS[f.gun as usize % 4];
    let of = if f.mag == 0 { gun.reload_empty } else { gun.reload };
    let plain = (of as f32 * f.does().loads).round();
    let taken = match f.mags.taking {
        Some((slot, _, hastes)) => (plain * if hastes { HASTE } else { 1.0 }) as u32 + if slot >= Magazines::pouches(f.vest) { FROM_BAG } else { 0 },
        None => plain as u32,
    };
    taken.max(1)
}

/// What is left of it for somebody who is not hurt but as far on: a hurt arm only makes it slower, by so much of what the gun takes.
pub fn left_when_sound(f: &Fighter, hurts: f32) -> u32 {
    let gun = real::GUNS[f.gun as usize % 4];
    let of = if f.mag == 0 { gun.reload_empty } else { gun.reload };
    let plain = steps(f) as f32;
    let hurt = plain + of as f32 * f.does().loads * (hurts - 1.0).max(0.0) * f.mags.taking.map_or(1.0, |t| if t.2 { HASTE } else { 1.0 });
    (f.reload_left as f32 * plain / hurt).ceil() as u32
}

/// How long a magazine that holds so many is, of the common one of this gun.
pub fn length(gun: usize, size: u32) -> f32 {
    let of = size as f32 / real::GUNS[gun % 4].mag as f32;
    (if of < 1.0 { 0.28 + 0.72 * of } else { 1.0 + 0.62 * (of - 1.0) }).clamp(0.52, 1.75)
}

/// The length of the magazine in his gun if it is not the one its parts say, else 0.
pub fn own_length(f: &Fighter) -> f32 {
    let c = carried(f);
    if c.size == f.kit.parts.holds(f.gun) { 0.0 } else { length(usize::from(f.gun), c.size) }
}

/// A frame to say places in: where its middle is and which way its right, up and fore go.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub o: V,
    pub a: [V; 3],
}

impl Frame {
    pub fn way(&self, v: V) -> V {
        add(add(mul(self.a[0], v[0]), mul(self.a[1], v[1])), mul(self.a[2], v[2]))
    }

    pub fn at(&self, p: V) -> V {
        add(self.o, self.way(p))
    }

    pub fn of(&self, p: V) -> V {
        let d = sub(p, self.o);
        [dot(d, self.a[0]), dot(d, self.a[1]), dot(d, self.a[2])]
    }
}

/// A hand that holds no part of the gun as it is made for it: its palm, the way from the wrist to the fingers, and out of its back.
#[derive(Clone, Copy, Debug)]
pub struct Palm {
    pub at: V,
    pub ahead: V,
    pub back: V,
}

impl Palm {
    pub fn new(at: V, ahead: V, back: V) -> Self {
        let ahead = unit(ahead);
        let back = unit(sub(back, mul(ahead, dot(back, ahead))));
        Palm { at, ahead, back }
    }

    pub fn wrist(&self) -> V {
        sub(self.at, mul(self.ahead, 0.056))
    }

    fn between(a: Palm, b: Palm, t: f32) -> Palm {
        Palm::new(lerp(a.at, b.at, t), lerp(a.ahead, b.ahead, t), lerp(a.back, b.back, t))
    }

    /// With the tip of the thumb of a closed right hand at `tip`, the fingers going `ahead`, the back of the hand to `back`.
    fn thumb_at(tip: V, ahead: V, back: V) -> Self {
        let p = Palm::new(tip, ahead, back);
        let across = unit(cross(p.ahead, p.back));
        Palm { at: add(sub(sub(tip, mul(across, 0.018)), mul(p.ahead, 0.048)), mul(p.back, 0.042)), ..p }
    }
}

/// A magazine by its upper end, the way down along it and its front.
#[derive(Clone, Copy, Debug)]
pub struct Mag {
    pub top: V,
    pub down: V,
    pub fore: V,
    /// How many can be seen at its lips: none in an empty one.
    pub rounds: u32,
    /// How long it is, of the common one of this gun.
    pub length: f32,
}

/// Where the supporting hand is.
#[derive(Clone, Copy, Debug)]
pub enum Left {
    /// Under the fore end, so far before the grip.
    Fore(f32),
    Free(Palm, bool),
}

/// Where the firing hand is.
#[derive(Clone, Copy, Debug)]
pub enum Right {
    Grip,
    Free(Palm, bool),
}

/// What a moment of it looks like.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    /// Grip, the way the gun points, and what is up for it.
    pub gun: (V, V, V),
    pub left: Left,
    pub right: Right,
    /// The magazine in the supporting hand.
    pub held: Option<Mag>,
    /// One that was let fall, on its way down or on the ground.
    pub fallen: Option<Mag>,
    /// One is in the gun.
    pub in_gun: bool,
    /// How long the magazine is, of the common one of this gun.
    pub length: f32,
    /// How far the bolt is back, and the handle that does not go with it: 0 shut, 1 all the way.
    pub bolt: f32,
    pub handle: f32,
    /// What he looks at, and how much he bends to it.
    pub looks: V,
    pub bends: f32,
    /// How far his bag has come round to the front, and how far its flap is open.
    pub bag: f32,
    pub open: f32,
    /// One cartridge between his fingers or on its way down: its middle and the way of its bullet.
    pub cartridge: Option<(V, V)>,
    /// The open carton or pouch he takes them from.
    pub carton: Option<V>,
}

/// Where the hand of a moment goes to, before it is turned into places of the world.
#[derive(Clone, Copy, Debug)]
enum Goal {
    Fore,
    /// On the magazine: so far out of the well, and rocked by so much about its front lip.
    Mag(f32, f32),
    /// At the pouch on the front of the vest.
    Pouch,
    /// Under the floor of the magazine, so far below it, open.
    Under(f32),
    /// Beside the catch on the left, so far from it.
    Catch(f32),
    /// At the handle, so far back.
    Handle(f32),
    /// A way point beside the gun, so that a hand does not go through it.
    By(V),
    /// At the strap of his bag with the bag so far round.
    Strap(f32),
    /// Over the open bag, or so deep in it.
    Bag(f32),
    /// Before his eyes with the magazine, weighed so much up or down.
    Looks(f32),
}

/// What the goals of a reload say about its magazine, as parts of its time.
#[derive(Default)]
struct Score {
    goals: Vec<(f32, Goal)>,
    /// The magazine moves with the hand from here.
    takes: f32,
    /// It is let fall here, or else goes into a pouch here.
    falls: Option<f32>,
    stows: f32,
    /// A new one is in the hand from here (the first time, out of the bag), in the gun from here.
    draws: f32,
    seats: f32,
    /// The bolt or the handle lets go here.
    shuts: f32,
    /// A magazine out of the bag is in the hand from here until it is in the pouch.
    bag: [f32; 2],
    /// The bag comes round, its flap opens, closes, and it goes back.
    swings: [f32; 4],
    /// Goals so far, in parts that are shared out at the end.
    time: f32,
}

use Goal::*;

impl Score {
    /// So long after the last one it is there.
    fn then(&mut self, long: f32, goal: Goal) -> f32 {
        self.time += long;
        self.goals.push((self.time, goal));
        self.time
    }

    /// The old magazine out of the gun: kept, or let fall.
    fn takes_out(&mut self, gun: usize, quick: bool) {
        let rocked = gun % 2 == 1;
        match (quick, rocked) {
            (false, false) => {
                self.takes = self.then(0.12, Mag(0.0, 0.0));
                self.then(0.05, Mag(0.0, 0.0));
                self.then(0.08, Mag(0.075, 0.0));
                self.stows = self.then(0.14, Pouch);
                self.then(0.05, Pouch);
            }
            (false, true) => {
                self.takes = self.then(0.12, Mag(0.0, 0.0));
                self.then(0.04, Mag(0.0, 0.0));
                self.then(0.07, Mag(0.012, 0.42));
                self.then(0.05, Mag(0.075, 0.42));
                self.stows = self.then(0.13, Pouch);
                self.then(0.05, Pouch);
            }
            (true, false) => {
                // The first finger presses, the magazine falls out by its weight, and the other hand is already on its way.
                self.takes = f32::MAX;
                self.falls = Some(self.time + 0.08);
                self.then(0.24, Pouch);
                self.then(0.04, Pouch);
            }
            (true, true) => {
                self.takes = self.then(0.11, Mag(0.0, 0.0));
                self.then(0.05, Mag(0.014, 0.42));
                self.falls = Some(self.then(0.05, Mag(0.060, 0.50)));
                self.then(0.14, Pouch);
                self.then(0.04, Pouch);
            }
        }
    }

    /// The new one out of the pouch and into the gun, and a push from below.
    fn puts_in(&mut self, gun: usize) {
        self.draws = self.time - 0.02;
        if gun % 2 == 1 {
            self.then(0.13, Mag(0.014, 0.45));
            self.then(0.04, Mag(0.0, 0.40));
            self.seats = self.then(0.07, Mag(0.0, 0.0));
        } else {
            self.then(0.14, Mag(0.065, 0.0));
            self.seats = self.then(0.07, Mag(0.0, 0.0));
        }
        self.then(0.04, Under(0.032));
        self.then(0.035, Under(0.002));
        self.then(0.03, Under(0.014));
    }

    /// The bolt or the handle, if the gun was shot empty, and the hand back to the fore end.
    fn ends(&mut self, gun: usize, empty: bool) {
        match (empty, gun % 4) {
            (false, _) => {}
            (true, 0 | 2) => {
                self.then(0.08, Catch(0.035));
                self.shuts = self.then(0.04, Catch(0.0));
                self.then(0.035, Catch(0.020));
            }
            (true, 1) => {
                self.then(0.06, By([0.005, -0.135, 0.085]));
                self.then(0.07, Handle(0.0));
                self.then(0.07, Handle(1.0));
                self.shuts = self.time + 0.004;
                self.then(0.06, By([0.085, -0.035, 0.030]));
                self.then(0.05, By([0.020, -0.130, 0.130]));
            }
            (true, _) => {
                self.then(0.09, Handle(0.0));
                self.then(0.07, Handle(1.0));
                self.shuts = self.time + 0.004;
                self.then(0.05, By([-0.090, 0.000, 0.105]));
            }
        }
        self.then(0.13, Fore);
    }

    fn shared(mut self) -> Self {
        self.then(0.04, Fore);
        let all = self.time;
        self.goals.iter_mut().for_each(|g| g.0 /= all);
        let part = |v: f32| if v < f32::MAX { v / all } else { v };
        (self.takes, self.falls, self.stows, self.draws, self.seats, self.shuts) = (part(self.takes), self.falls.map(part), part(self.stows), part(self.draws), part(self.seats), part(self.shuts));
        self.bag = self.bag.map(part);
        self.swings = self.swings.map(part);
        self
    }

    fn of(gun: usize, act: Act, empty: bool) -> Score {
        let mut s = Score { time: 0.04, ..Score::default() };
        s.goals.push((0.04, Fore));
        match act {
            Act::FromVest { quick } => {
                s.takes_out(gun, quick);
                s.puts_in(gun);
            }
            Act::FromBag { quick } => {
                s.takes_out(gun, quick);
                s.swings[0] = s.then(0.09, Strap(0.0));
                s.swings[1] = s.then(0.17, Strap(1.0));
                s.then(0.07, Bag(0.0));
                s.bag[0] = s.then(0.09, Bag(1.0));
                s.then(0.04, Bag(1.0));
                s.then(0.08, Bag(0.0));
                s.bag[1] = s.then(0.10, Pouch);
                s.swings[2] = s.then(0.07, Strap(1.0));
                s.swings[3] = s.then(0.16, Strap(0.0));
                s.then(0.09, Pouch);
                s.then(0.03, Pouch);
                s.puts_in(gun);
            }
            _ => {}
        }
        s.ends(gun, empty);
        s.shared()
    }
}

/// How far below its upper end a magazine is held.
fn held_below(gun: usize, length: f32) -> f32 {
    [0.105, 0.115, 0.135, 0.062][gun % 4] * length.clamp(0.6, 1.15)
}

/// The magazine in the gun, moved so far out of its well and rocked about its front lip, in the frame of the gun.
pub fn in_well(gun: usize, out: f32, rock: f32) -> Mag {
    let m = &MAGS[gun % 4];
    let top = [0.0, m.from.1, m.from.0];
    // Out is against the way it goes into the gun.
    let well = unit([0.0, -1.0, ((m.to.0 - m.from.0) / (m.from.1 - m.to.1)).clamp(0.0, 0.25)]);
    // Rocked: its floor goes forward about the front of its upper end.
    let (s, c) = rock.sin_cos();
    let lip = [0.0, top[1], top[2] + m.half.1];
    let turned = [0.0, lip[1] + s * m.half.1, lip[2] - c * m.half.1];
    Mag { top: add(turned, mul(well, out)), down: [0.0, -c, s], fore: [0.0, s, c], rounds: 2, length: 1.0 }
}

/// The left hand that holds a magazine: its palm against the left side of it, the fingers round its front, the thumb up.
fn on_mag(gun: usize, length: f32, m: Mag) -> Palm {
    let up = mul(m.down, -1.0);
    let right = cross(up, m.fore);
    let at = add(add(m.top, mul(m.down, held_below(gun, length))), add(mul(right, -0.028), mul(m.fore, -0.022)));
    Palm::new(at, add(m.fore, mul(right, 0.12)), mul(right, -1.0))
}

/// The magazine such a hand holds.
fn in_hand(gun: usize, length: f32, p: Palm) -> Mag {
    let right = mul(p.back, -1.0);
    let down = unit(cross(p.ahead, p.back));
    let fore = unit(cross(right, mul(down, -1.0)));
    let top = sub(sub(p.at, mul(down, held_below(gun, length))), add(mul(right, -0.028), mul(fore, -0.022)));
    Mag { top, down, fore, rounds: 2, length }
}

fn world(m: Mag, g: &Frame) -> Mag {
    Mag { top: g.at(m.top), down: g.way(m.down), fore: g.way(m.fore), rounds: m.rounds, length: m.length }
}

/// So far round his bag comes (radians).
pub const BAG_ROUND: f32 = 2.30;

/// Where the middle of his bag is in the frame of the chest, so far on its way round under his left arm: 0 on his back, 1 before him on his left.
pub fn bag_at(swung: f32) -> V {
    let a = swung.clamp(0.0, 1.0) * BAG_ROUND;
    let r = 0.235 + 0.065 * swung;
    [-a.sin() * (r + 0.05 * a.sin()), -0.205 - 0.150 * swung, -a.cos() * r]
}

/// The palm of a goal in the world. `g`: the gun. `b`: the chest.
fn palm_of(goal: Goal, gun: usize, length: f32, fore: f32, g: &Frame, b: &Frame) -> Palm {
    let on_gun = |at: V, ahead: V, back: V| Palm::new(g.at(at), g.way(ahead), g.way(back));
    let on_chest = |at: V, ahead: V, back: V| Palm::new(b.at(at), b.way(ahead), b.way(back));
    match goal {
        Fore => on_gun([-0.014, -0.052, fore - 0.022], [0.55, 0.22, 0.80], [-0.45, -0.89, 0.0]),
        Mag(out, rock) => {
            let p = on_mag(gun, length, in_well(gun, out, rock));
            on_gun(p.at, p.ahead, p.back)
        }
        // Upright before the ribs, the fingers towards the middle of him.
        Pouch => on_chest([-0.095, -0.265, 0.200], [0.86, 0.10, 0.50], [-0.50, 0.0, 0.86]),
        Under(low) => {
            let m = &MAGS[gun % 4];
            let floor = [0.0, m.from.1 + (m.to.1 - m.from.1) * length, m.from.0 + (m.to.0 - m.from.0) * length];
            on_gun(add(floor, [-0.014, -0.022 - low, -0.012]), [0.55, 0.0, 0.83], [-0.15, -0.99, 0.0])
        }
        Catch(off) => on_gun([-0.032 - off, -0.046, 0.046], [0.20, 0.55, 0.81], [-1.0, 0.0, 0.0]),
        Handle(back) => match gun % 4 {
            1 => on_gun([0.050, -0.006, 0.090 - 0.052 * back], [-0.25, 0.72, 0.62], [0.90, -0.30, 0.20]),
            _ => on_gun([-0.052, -0.002, 0.148 - 0.052 * back], [0.22, 0.60, 0.77], [-0.95, -0.25, 0.10]),
        },
        By(at) => on_gun(at, [0.35, 0.50, 0.79], [-0.40, -0.91, 0.0]),
        Strap(swung) => {
            // From the strap at his left shoulder down to the side of the bag as it comes round.
            let bag = bag_at(swung);
            let at = lerp([-0.160, -0.150, 0.165], add(bag, [-0.090, 0.085, 0.000]), soft(0.0, 0.5, swung));
            on_chest(at, [0.25, 0.55, 0.80], [-0.95, 0.0, 0.25])
        }
        Bag(deep) => on_chest(add(bag_at(1.0), [0.010, 0.185 - 0.135 * deep, -0.015]), [0.72, -0.45, 0.52], [-0.30, 0.55, 0.78]),
        Looks(up) => on_chest([-0.070, -0.085 + up, 0.340], [0.75, 0.15, 0.64], [-0.55, -0.10, 0.83]),
    }
}

/// The supporting hand between the goals of a score, eased, and the goals it is between with how far it is.
fn follow(goals: &[(f32, Goal)], t: f32, gun: usize, length: f32, fore: f32, g: &Frame, b: &Frame) -> (Palm, Goal, Goal, f32) {
    let n = goals.iter().position(|(at, _)| *at > t).unwrap_or(goals.len());
    let (from, to) = (goals[n.saturating_sub(1)], goals[n.min(goals.len() - 1)]);
    let u = soft(0.0, 1.0, ((t - from.0) / (to.0 - from.0).max(1e-3)).clamp(0.0, 1.0));
    let (a, z) = (palm_of(from.1, gun, length, fore, g, b), palm_of(to.1, gun, length, fore, g, b));
    let mut palm = Palm::between(a, z, u);
    // Between the gun and his chest it goes a little round before him, not through what is there.
    let chest = |g: Goal| matches!(g, Pouch | Bag(_) | Strap(_) | Looks(_));
    if chest(from.1) != chest(to.1) {
        palm.at = add(palm.at, mul(b.way([-0.20, -0.25, 1.0]), 0.14 * len(sub(a.at, z.at)) * (u * PI).sin()));
    }
    (palm, from.1, to.1, u)
}

/// The grip, the way and the up of a gun between two ways of holding it.
fn between(a: (V, V, V), b: (V, V, V), t: f32) -> (V, V, V) {
    (lerp(a.0, b.0, t), unit(lerp(a.1, b.1, t)), unit(lerp(a.2, b.2, t)))
}

fn said_in(b: &Frame, grip: V, dir: V, up: V) -> (V, V, V) {
    (b.at(grip), unit(b.way(dir)), unit(b.way(up)))
}

/// The moment of it. `holds`: how the gun is held when nothing is done. `fore`: how far before the grip the supporting hand holds it. `b`: his chest.
/// `ground`: how high the ground is (y). `lies`: 0 upright, 1 on his front.
#[allow(clippy::too_many_arguments)]
pub fn moment(h: &Handled, gun: usize, fore: f32, holds: (V, V, V), b: &Frame, ground: f32, lies: f32) -> Moment {
    let gun = gun % 4;
    let t = h.part.clamp(0.0, 1.0);
    let (old, new) = (length(gun, h.size), length(gun, h.next.0));
    // The one in the gun and in the hand: the old one until it is put away, the new one after.
    let mut length = old;
    // Brought in before him and canted, the mouth of the well turned to him: on his front it stays low and rolls more.
    let carried = said_in(b, lerp([0.095, -0.120, 0.275], [0.100, 0.010, 0.255], lies), lerp([-0.30, 0.42, 0.86], [-0.50, 0.24, 0.83], lies), lerp([0.36, 0.93, 0.0], [0.75, 0.66, 0.0], lies));
    // Hanging on its sling, muzzle down across him.
    let hangs = said_in(b, lerp([0.150, -0.300, 0.190], [0.150, -0.020, 0.280], lies), lerp([-0.42, -0.62, 0.66], [-0.85, 0.0, 0.52], lies), [0.10, 0.85, 0.50]);
    let mut m = Moment { gun: holds, left: Left::Fore(fore), right: Right::Grip, held: None, fallen: None, in_gun: true, length, bolt: 0.0, handle: 0.0, looks: holds.0, bends: 0.0, bag: 0.0, open: 0.0, cartridge: None, carton: None };
    match h.act {
        Act::FromVest { .. } | Act::FromBag { .. } => {
            let s = Score::of(gun, h.act, h.empty);
            let bag = matches!(h.act, Act::FromBag { .. });
            if t >= s.draws.min(if bag { s.bag[0] } else { f32::MAX }) {
                length = new;
                m.length = new;
            }
            let w = soft(0.0, 0.15, t) * (1.0 - soft(0.85, 1.0, t));
            m.gun = if bag {
                // Down while he is in his bag, up again to load.
                let low = soft(s.swings[0] - 0.05, s.swings[0] + 0.08, t) * (1.0 - soft(s.swings[3] - 0.06, s.swings[3] + 0.08, t));
                between(between(holds, carried, w), hangs, low)
            } else {
                between(holds, carried, w)
            };
            let g = Frame { o: m.gun.0, a: frame(m.gun.1, m.gun.2) };
            let (palm, from, to, u) = follow(&s.goals, t, gun, length, fore, &g, b);
            let still = matches!(from, Fore) && matches!(to, Fore);
            let open = matches!(from, Under(_) | Catch(_) | Strap(_)) && matches!(to, Under(_) | Catch(_) | Strap(_));
            m.left = if still { Left::Fore(fore) } else { Left::Free(palm, !open) };
            let first_out = s.takes < 1.0 && t >= s.takes && t < s.falls.unwrap_or(s.stows);
            let second = t >= s.draws && t < s.seats;
            let from_bag = bag && t >= s.bag[0] && t < s.bag[1];
            m.in_gun = t < s.takes.min(s.falls.unwrap_or(f32::MAX)) || t >= s.seats;
            m.held = (first_out || second || from_bag).then(|| {
                let mut mag = in_hand(gun, length, palm);
                mag.rounds = if first_out { h.rounds.min(2) } else { h.next.1.min(2) };
                mag
            });
            if let Some(k) = s.falls.filter(|k| t >= *k) {
                // It leaves the well as the gun was held at that time.
                let start = world(if s.takes < 1.0 { in_well(gun, 0.060, 0.5) } else { in_well(gun, 0.004, 0.0) }, &Frame { o: carried.0, a: frame(carried.1, carried.2) });
                let mut lies = fall(start, (t - k) * h.seconds, ground);
                (lies.rounds, lies.length) = (h.rounds.min(2), old);
                m.fallen = Some(lies);
            }
            // The bolt stands open after the last round, but for the gun whose bolt shuts on an empty magazine.
            let pulled = match (from, to) {
                (Handle(x), Handle(y)) => x + (y - x) * u,
                _ => 0.0,
            };
            let open_still = h.empty && gun != 1 && t < s.shuts;
            let rack = if t < s.shuts { pulled } else { 0.0 };
            (m.bolt, m.handle) = match gun {
                1 => (rack, 0.0),
                3 => (f32::from(u8::from(open_still)), rack),
                _ => (f32::from(u8::from(open_still)), 0.0),
            };
            if bag {
                m.bag = soft(s.swings[0], s.swings[1], t) * (1.0 - soft(s.swings[2], s.swings[3], t));
                m.open = soft(s.swings[1] - 0.01, s.swings[1] + 0.05, t) * (1.0 - soft(s.swings[2] - 0.05, s.swings[2], t));
            }
            let well = g.at([0.0, -0.06, 0.10]);
            m.looks = if m.bag > 0.5 { lerp(well, b.at(bag_at(1.0)), soft(0.5, 1.0, m.bag)) } else { well };
            m.bends = w;
        }
        Act::ChecksMagazine => {
            let low = said_in(b, lerp([0.130, -0.200, 0.255], [0.110, 0.000, 0.260], lies), lerp([-0.36, -0.10, 0.93], [-0.45, 0.10, 0.89], lies), [0.30, 0.95, 0.0]);
            let w = soft(0.0, 0.18, t) * (1.0 - soft(0.82, 1.0, t));
            m.gun = between(holds, low, w);
            let g = Frame { o: m.gun.0, a: frame(m.gun.1, m.gun.2) };
            let goals = [(0.04, Fore), (0.16, Mag(0.0, 0.0)), (0.22, Mag(0.0, 0.0)), (0.30, Mag(0.08, if gun % 2 == 1 { 0.42 } else { 0.0 })), (0.44, Looks(0.0)), (0.52, Looks(-0.035)), (0.59, Looks(0.012)), (0.66, Looks(0.0)), (0.76, Mag(0.07, if gun % 2 == 1 { 0.42 } else { 0.0 })), (0.82, Mag(0.0, 0.0)), (0.86, Mag(0.0, 0.0)), (0.96, Fore)];
            let (palm, from, to, _) = follow(&goals, t, gun, length, fore, &g, b);
            m.left = if matches!(from, Fore) && matches!(to, Fore) { Left::Fore(fore) } else { Left::Free(palm, true) };
            m.in_gun = !(0.20..0.82).contains(&t);
            m.held = (!m.in_gun).then(|| Mag { rounds: h.rounds.min(2), ..in_hand(gun, length, palm) });
            m.looks = m.held.map_or(g.at([0.0, -0.06, 0.10]), |k| k.top);
            m.bends = w;
        }
        Act::LoadsRounds | Act::Unloads => {
            let w = soft(0.0, 1.0, h.settled);
            m.gun = between(holds, said_in(b, lerp([0.170, -0.355, 0.150], [0.230, -0.060, 0.240], lies), lerp([-0.72, -0.58, 0.38], [-0.90, 0.0, 0.44], lies), [0.10, 0.70, 0.70]), w);
            // The magazine before his chest, its open end up and a little towards him, the noses of its rounds to the side the other hand comes from.
            let down = unit(b.way([0.06, -0.92, 0.38]));
            let fore_way = b.way([0.86, 0.0, 0.50]);
            let mouth = b.at(lerp([-0.020, -0.135, 0.275], [-0.020, -0.020, 0.250], lies));
            let mag = Mag { top: mouth, down, fore: unit(sub(fore_way, mul(down, dot(fore_way, down)))), rounds: h.rounds.min(2), length };
            let holding = on_mag(gun, length, mag);
            let g = Frame { o: holds.0, a: frame(holds.1, holds.2) };
            let on_fore = palm_of(Fore, gun, length, fore, &g, b);
            let lp = Palm::between(on_fore, holding, w);
            m.left = if w <= 0.0 { Left::Fore(fore) } else { Left::Free(lp, true) };
            m.held = (w > 0.25).then(|| in_hand(gun, length, lp)).map(|k| Mag { rounds: mag.rounds, ..k });
            // The gun keeps its own while another is filled.
            m.in_gun = true;
            // The firing hand: between the carton at his right and the lips of the magazine.
            let carton = b.at(lerp([0.100, -0.240, 0.245], [0.150, -0.060, 0.270], lies));
            m.carton = (w > 0.9).then_some(carton);
            let up = mul(down, -1.0);
            let nose = mag.fore;
            let lip = |along: f32, high: f32| add(mouth, add(mul(nose, along), mul(up, high)));
            let (ahead, back) = (b.way([-0.80, 0.12, 0.34]), b.way([0.30, 0.75, 0.25]));
            let over = |tip: V| Palm::thumb_at(tip, ahead, back);
            let takes = Palm::new(add(carton, b.way([0.030, 0.062, -0.012])), b.way([-0.45, -0.80, 0.38]), b.way([0.80, -0.20, 0.55]));
            let (keys, there): (&[(f32, u8)], [Palm; 5]) = if h.act == Act::LoadsRounds {
                // Lifted off, down for one, up, laid on the lips, pressed down and back, lifted.
                (&[(0.0, 0), (0.30, 1), (0.42, 1), (0.64, 2), (0.73, 3), (0.85, 4), (0.93, 4), (1.0, 0)], [over(lip(-0.005, 0.045)), takes, over(lip(0.030, 0.040)), over(lip(0.026, 0.016)), over(lip(-0.004, 0.006))])
            } else {
                // The thumb behind the top one, and forward with it.
                (&[(0.0, 0), (0.25, 1), (0.55, 2), (0.70, 3), (1.0, 0)], [over(lip(-0.018, 0.035)), over(lip(-0.024, 0.008)), over(lip(0.022, 0.012)), over(lip(0.030, 0.032)), over(lip(-0.018, 0.035))])
            };
            let n = keys.iter().position(|(at, _)| *at > t).unwrap_or(keys.len() - 1).max(1);
            let (from, to) = (keys[n - 1], keys[n]);
            let u = soft(0.0, 1.0, ((t - from.0) / (to.0 - from.0).max(1e-3)).clamp(0.0, 1.0));
            let mut rp = Palm::between(there[from.1 as usize], there[to.1 as usize], u);
            if w < 1.0 {
                let on_grip = Palm::new(g.at([0.022, -0.052, -0.068]), g.way([0.0, 0.25, 0.97]), g.way([1.0, 0.0, 0.0]));
                rp = Palm::between(on_grip, rp, w);
            }
            m.right = if w <= 0.0 { Right::Grip } else { Right::Free(rp, true) };
            let thumb = |p: &Palm| { let across = unit(cross(p.ahead, p.back)); add(add(add(p.at, mul(across, 0.018)), mul(p.ahead, 0.048)), mul(p.back, -0.042)) };
            if w >= 1.0 {
                m.cartridge = if h.act == Act::LoadsRounds {
                    // Between thumb and finger from the carton until the lips have it.
                    (0.40..0.86).contains(&t).then(|| (add(thumb(&rp), mul(up, -0.008)), unit(lerp(b.way([0.0, -1.0, 0.0]), nose, soft(0.40, 0.66, t)))))
                } else {
                    // Out over the front of the lips, then down into the carton's hand.
                    (t >= 0.28).then(|| {
                        let out = soft(0.28, 0.55, t);
                        let falls = (t - 0.55).max(0.0) / 0.45;
                        let at = add(lip(-0.006 + 0.060 * out, 0.004), mul(sub(add(carton, [0.0, 0.05, 0.0]), lip(0.054, 0.004)), falls * falls));
                        (at, unit(add(nose, mul(up, -1.6 * falls))))
                    })
                };
            }
            m.looks = mouth;
            m.bends = w;
        }
    }
    m
}

/// A magazine that was let go so many seconds ago: it drops, turns over and lies.
fn fall(from: Mag, seconds: f32, ground: f32) -> Mag {
    let mut top = add(from.top, [0.0, -0.6 * seconds - 4.9 * seconds * seconds, 0.0]);
    let lies = ground + 0.016;
    let high = (from.top[1] - lies).max(0.05);
    let part = ((from.top[1] - top[1]) / high).clamp(0.0, 1.0);
    top[1] = top[1].max(lies);
    // On the ground it lies on its side.
    let flat = unit([from.down[0] + 0.5, 0.0, from.down[2] + 0.35]);
    let down = unit(lerp(from.down, flat, part * part));
    let fore = unit(sub(from.fore, mul(down, dot(from.fore, down))));
    Mag { top, down, fore, rounds: from.rounds, length: from.length }
}

/// The wrists of the hand that throws, from taking the grenade off his vest until it has left it. `t`: how much of the throw is done.
pub fn throwing(t: f32, b: &Frame, lies: f32) -> (Palm, V) {
    let keys: [(f32, V, V, V); 7] = [
        (0.0, [0.075, -0.250, 0.200], [-0.40, -0.20, 0.90], [0.80, 0.0, 0.40]),
        (0.10, [0.100, -0.230, 0.220], [-0.40, -0.20, 0.90], [0.80, 0.0, 0.40]),
        // Out to the side, so that the arm is not folded up on the way back.
        (0.37, [0.370, -0.110, 0.090], [0.25, 0.20, 0.95], [0.75, 0.55, -0.30]),
        // Drawn back beside the head, the elbow high.
        (0.55, [0.420, 0.100, -0.200], [0.20, 0.90, -0.35], [0.30, 0.20, 0.93]),
        (0.70, [0.300, 0.290, 0.020], [0.0, 0.98, 0.20], [0.30, 0.20, -0.93]),
        // Let go, and on down to the gun again.
        (0.86, [0.150, 0.120, 0.390], [-0.15, 0.20, 0.97], [0.20, 0.97, -0.20]),
        (1.0, [0.110, -0.120, 0.300], [-0.25, -0.10, 0.96], [0.95, 0.20, 0.23]),
    ];
    let n = keys.iter().position(|k| k.0 > t).unwrap_or(keys.len() - 1).max(1);
    let (a, z) = (keys[n - 1], keys[n]);
    let u = soft(0.0, 1.0, ((t - a.0) / (z.0 - a.0)).clamp(0.0, 1.0));
    // The way the elbow goes, said for each of these moments: never along the arm, or it would not know its side.
    let elbows: [V; 7] = [[1.0, -0.3, -0.5], [0.05, -0.84, -0.92], [0.05, -1.0, -0.52], [0.05, -0.79, 0.19], [0.88, 0.14, 0.09], [0.29, -0.05, 0.3], [0.27, 0.01, -0.03]];
    // On his front they are others: none may go into the ground.
    let lying: [V; 7] = [[0.43, 0.62, 1.0], [0.85, 0.77, -0.6], [0.78, 0.05, -1.0], [0.0, -0.15, -0.94], [1.0, 0.25, -0.92], [1.0, 0.96, 1.0], [0.07, -0.24, 0.66]];
    let elbows = if lies > 0.5 { lying } else { elbows };
    let elbow = unit(lerp(unit(elbows[n - 1]), unit(elbows[n]), u));
    (Palm::new(b.at(lerp(a.1, z.1, u)), b.way(lerp(a.2, z.2, u)), b.way(lerp(a.3, z.3, u))), b.way(elbow))
}

/// Where trembling hands are off by: `hold` is how much of his command is gone (shaken.rs).
pub fn trembles(hold: f32, seconds: f32) -> V {
    mul([(seconds * 47.0).sin() + (seconds * 29.0).sin(), (seconds * 53.0).sin() + (seconds * 31.0).cos(), (seconds * 37.0).sin()], 0.0035 * hold)
}

/// A small round of the hand that winds a bandage.
pub fn winds(seconds: f32) -> V {
    let a = seconds * TAU * 0.9;
    [0.0, 0.045 * a.sin(), 0.040 * a.cos()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b() -> Frame {
        Frame { o: [0.0, 1.43, 0.0], a: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] }
    }

    pub const HOLDS: (V, V, V) = ([0.12, 1.25, 0.24], [-0.35, -0.4, 0.85], [0.0, 1.0, 0.0]);

    fn every() -> Vec<(usize, Act, bool)> {
        let acts = [Act::FromVest { quick: false }, Act::FromVest { quick: true }, Act::FromBag { quick: false }, Act::FromBag { quick: true }, Act::ChecksMagazine, Act::LoadsRounds, Act::Unloads];
        (0..4).flat_map(|g| acts.into_iter().flat_map(move |a| [(g, a, false), (g, a, true)])).collect()
    }

    fn steps_of(gun: usize, act: Act) -> u32 {
        let own = real::GUNS[gun].reload;
        match act {
            Act::FromVest { .. } => own,
            Act::FromBag { .. } => own + 75,
            Act::ChecksMagazine => 75,
            Act::LoadsRounds => 10,
            Act::Unloads => 12,
        }
    }

    #[test]
    fn a_magazine_is_always_somewhere_and_no_hand_leaps() {
        for (gun, act, empty) in every() {
            let n = steps_of(gun, act);
            let size = real::GUNS[gun].mag;
            let at = |k: u32| moment(&Handled { act, part: k as f32 / n as f32, size, rounds: 7, next: (size, 30), empty, seconds: n as f32 / 30.0, settled: 1.0 }, gun, 0.22, HOLDS, &b(), 0.0, 0.0);
            let hand = |m: &Moment| match m.left {
                Left::Fore(z) => Frame { o: m.gun.0, a: frame(m.gun.1, m.gun.2) }.at([-0.014, -0.052, z - 0.022]),
                Left::Free(p, _) => p.at,
            };
            let other = |m: &Moment| match m.right {
                Right::Grip => Frame { o: m.gun.0, a: frame(m.gun.1, m.gun.2) }.at([0.022, -0.052, -0.068]),
                Right::Free(p, _) => p.at,
            };
            let mut last = at(0);
            for k in 1..=n {
                let m = at(k);
                // In the gun, in the hand, on the ground, or for a moment in the pouch or the bag.
                assert!(!(m.in_gun && m.held.is_some() && matches!(act, Act::FromVest { .. })), "{gun} {act:?} {empty}: two at {k}");
                for (what, a, z) in [("supporting hand", hand(&last), hand(&m)), ("firing hand", other(&last), other(&m))] {
                    let step = len(sub(a, z));
                    assert!(step <= 0.12, "{gun} {act:?} {empty}: the {what} goes {step} m at {k} of {n}");
                }
                last = m;
            }
            if !matches!(act, Act::LoadsRounds | Act::Unloads) {
                let end = at(n);
                assert!(end.in_gun && end.held.is_none() && matches!(end.left, Left::Fore(_)) && end.bolt == 0.0 && end.handle == 0.0, "{gun} {act:?} {empty}: {end:?}");
                assert!(len(sub(end.gun.0, HOLDS.0)) < 1e-4, "{gun} {act:?}: the gun is not where it was");
            }
        }
    }

    #[test]
    fn the_bolt_stands_open_until_it_is_let_go() {
        for gun in [0, 2, 3] {
            let m = |part: f32, empty| moment(&Handled { act: Act::FromVest { quick: true }, part, size: 30, rounds: 0, next: (30, 30), empty, seconds: 3.0, settled: 1.0 }, gun, 0.22, HOLDS, &b(), 0.0, 0.0);
            assert!(m(0.0, true).bolt == 1.0 && m(0.5, true).bolt == 1.0 && m(0.97, true).bolt == 0.0);
            assert!(m(0.5, false).bolt == 0.0);
        }
    }

    #[test]
    fn a_larger_magazine_is_longer() {
        for gun in 0..4 {
            let own = real::GUNS[gun].mag;
            assert!((length(gun, own) - 1.0).abs() < 1e-6);
            assert!(length(gun, own / 3) < length(gun, own) && length(gun, own * 2) > 1.4);
        }
    }
}
