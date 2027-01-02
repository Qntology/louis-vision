//! Lamps of houses: a bulb or a tube under the ceiling of every storey, and over some doors one on the wall outside. Some burn and some do not, by the seed.
//! A round that strikes one puts it out for the rest of the match, and so does a grenade near by: glass sounds and falls, it flares up, and the place is as
//! dark as it would be without it. Who fired is given away: whoever saw the light go looks along the round, whoever only heard the glass looks to the lamp.
//!
//! One law for all: what they add is a part of [`Battle::light_at`], by which the picture is lit, the bots see and gun lamps blind. By day in a room with
//! windows, and outside, they add nothing. Our own, and every number is assumed. Their light throws no shadows and stays in its room.

use sandbox_world::rng::{hash2, Rng};

use super::armour::{Bits, Piece};
use super::bots::Known;
use super::rooms::{HIGH, STOREY};
use super::sound::SoundKind;
use super::view::{View, FRAME_H, FRAME_W};
use super::world::{hits, turn_between, Battle};
use super::{Level, STEPS_PER_S};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fixture {
    Bulb,
    Tube,
    /// Outside over a door.
    Wall,
}

#[derive(Clone, Copy, Debug)]
pub struct HouseLamp {
    pub house: u32,
    pub storey: u32,
    pub kind: Fixture,
    pub at: [f32; 3],
    /// A tube hangs along x; a lamp on the wall looks out this way.
    along_x: bool,
    out: f32,
    /// Whether it burns, if nobody has struck it.
    pub burns: bool,
    /// When it was struck, and for how many steps it still flickers.
    pub broke: Option<u64>,
    flickers: u64,
    /// Farther than this it adds nothing: for the many of a hall. None: it lights all of its room.
    ends: Option<f32>,
    /// It hangs in a hall that is open from its floor to its roof.
    tall: bool,
}

/// All lamps of an island, those of a house one after the other.
#[derive(Clone, Debug, Default)]
pub struct HouseLamps {
    pub all: Vec<HouseLamp>,
    /// Where those of each house begin.
    first: Vec<u32>,
    /// Those outside.
    outside: Vec<u32>,
}

/// How much of the daylight there is right at one, by kind, and at how many metres half of it is left.
const STRONG: [(f32, f32); 3] = [(0.80, 5.0), (0.95, 6.5), (0.85, 4.5)];
/// Outside one adds nothing farther off than this.
const REACH_M: f32 = 18.0;
/// What they colour a picture.
const INKS: [[f32; 3]; 3] = [[1.08, 0.98, 0.78], [0.96, 1.0, 1.04], [1.10, 0.95, 0.70]];
/// So many burn, by kind; and over so many doors there is one.
const BURN: [f32; 3] = [0.6, 0.6, 0.5];
const OVER_DOORS: f32 = 0.3;
/// Struck, it flares up for so many steps, and of ten tubes three flicker on for a second and a half.
const FLARES: u64 = 3;
const FLICKERS: u64 = 45;
/// A grenade this near puts it out.
const BLAST_M: f32 = 6.0;
/// Glass that falls is heard so far by somebody who listens.
const HEARD_M: f32 = 30.0;
/// Bots shoot at one only from as near as this.
const SHOOTS_FROM_M: f32 = 9.0;

impl HouseLamp {
    /// How brightly it burns in this step: 0 not at all, 1 as ever.
    pub fn glows(&self, step: u64) -> f32 {
        let Some(at) = self.broke else { return f32::from(u8::from(self.burns)) };
        let since = step.saturating_sub(at);
        if !self.burns {
            0.0
        } else if since < FLARES {
            1.5
        } else if since < self.flickers && hash2(at, self.house as i32, (step / 3) as i32) & 3 == 0 {
            0.7
        } else {
            0.0
        }
    }

    fn falls(&self, far: f32) -> f32 {
        let (strong, half) = STRONG[self.kind as usize];
        strong / (1.0 + (far / half).powi(2)) * if self.kind == Fixture::Wall { (1.0 - far / REACH_M).max(0.0) } else { self.ends.map_or(1.0, |ends| (1.0 - far / ends).max(0.0)) }
    }

    /// What it adds at a place it can shine to.
    fn on(&self, p: [f32; 3], step: u64) -> f32 {
        let much = self.glows(step);
        if much == 0.0 {
            return 0.0;
        }
        let d = [p[0] - self.at[0], p[1] - self.at[1], p[2] - self.at[2]];
        if self.kind == Fixture::Wall && d[0] * self.out.sin() + d[2] * self.out.cos() < -0.05 {
            return 0.0;
        }
        much * self.falls((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt())
    }

    /// Where a round that flies along `d` from `o` strikes its glass.
    fn meets(&self, o: [f32; 3], d: [f32; 3]) -> Option<f32> {
        let (long, thick) = if self.kind == Fixture::Tube { (0.6f32, 0.07f32) } else { (0.12, 0.12) };
        let (x, z) = if self.along_x { (long, thick) } else { (thick, long) };
        let b = super::world::Block { lo: [self.at[0] - x, self.at[2] - z], hi: [self.at[0] + x, self.at[2] + z], y: [self.at[1] - thick, self.at[1] + thick], solid: super::world::Solid::Glass };
        super::world::ray_box(o, d, &b)
    }
}

impl HouseLamps {
    fn of_house(&self, house: usize) -> &[HouseLamp] {
        let Some(from) = self.first.get(house) else { return &[] };
        let to = self.first.get(house + 1).map_or(self.all.len(), |n| *n as usize);
        &self.all[*from as usize..to]
    }

    /// The light of the lamps in one room, at a place in it.
    pub(super) fn in_room(&self, house: usize, storey: u32, p: [f32; 3], step: u64) -> ([f32; 3], f32) {
        sum(self.of_house(house).iter().filter(|l| l.kind != Fixture::Wall && (l.storey == storey || l.tall) && l.ends.is_none_or(|ends| (l.at[0] - p[0]).abs() < ends && (l.at[2] - p[2]).abs() < ends)), p, step)
    }

    /// Those outside that burn within so many metres of a place.
    pub(super) fn outside_near(&self, at: [f32; 3], reach: f32, step: u64) -> Vec<HouseLamp> {
        self.outside.iter().map(|k| self.all[*k as usize]).filter(|l| (l.at[0] - at[0]).hypot(l.at[2] - at[2]) < reach && l.glows(step) > 0.0).collect()
    }
}

/// Coloured, and as one number.
pub(super) fn sum<'a>(lamps: impl Iterator<Item = &'a HouseLamp>, p: [f32; 3], step: u64) -> ([f32; 3], f32) {
    lamps.fold(([0.0; 3], 0.0), |(c, all), l| {
        let much = l.on(p, step);
        (std::array::from_fn(|k| c[k] + much * INKS[l.kind as usize][k]), all + much)
    })
}

impl Battle {
    /// Hangs them all, with dice of their own: nothing else on the island moves.
    ///
    /// `given`: a map may say itself where they are. Then none hangs but those, each in the house it is in, and they end after some metres: so a hall is made of
    /// pools of light.
    pub(super) fn hangs_lamps(&mut self, given: &[super::foundry::Hangs]) {
        if !self.config.lamps_break || !self.config.close {
            return;
        }
        let mut dice = Rng::new(self.seed ^ 0x6c61_6d70_73);
        let mut hung = HouseLamps::default();
        for (n, h) in self.houses.iter().enumerate() {
            hung.first.push(hung.all.len() as u32);
            if !given.is_empty() {
                let of = |p: [f32; 3]| self.houses.iter().position(|h| (0..2).all(|k| p[k * 2] > h.lo[k] && p[k * 2] < h.hi[k]) && p[1] > h.floor && p[1] < h.floor + h.storeys as f32 * STOREY);
                for l in given.iter().filter(|l| of(l.at) == Some(n)) {
                    let flickers = if l.tube && dice.next_f32() < 0.3 { FLICKERS } else { 0 };
                    let kind = if l.tube { Fixture::Tube } else { Fixture::Bulb };
                    let storey = ((l.at[1] - h.floor) / STOREY) as u32;
                    hung.all.push(HouseLamp { house: n as u32, storey, kind, at: l.at, along_x: l.along_x, out: 0.0, burns: l.burns, broke: None, flickers, ends: Some(13.0), tall: h.works == super::rooms::Works::Hall });
                }
                continue;
            }
            // The passage under the works has none: whoever goes there takes a lamp along.
            if !self.config.mode.is_zone() && h.floor < super::foundry::GROUND - 0.5 {
                continue;
            }
            let mut hangs = |storey: u32, kind: Fixture, at: [f32; 3], out: f32, dice: &mut Rng| {
                let (burns, flickers) = (dice.next_f32() < BURN[kind as usize], dice.next_f32() < 0.3);
                hung.all.push(HouseLamp { house: n as u32, storey, kind, at, along_x: h.hi[0] - h.lo[0] > h.hi[1] - h.lo[1], out, burns, broke: None, flickers: if flickers && kind == Fixture::Tube { FLICKERS } else { 0 }, ends: None, tall: false });
            };
            for storey in 0..h.storeys {
                let kind = if dice.next_f32() < 0.6 { Fixture::Bulb } else { Fixture::Tube };
                let low = if kind == Fixture::Bulb { 0.45 } else { 0.18 };
                hangs(storey, kind, [(h.lo[0] + h.hi[0]) / 2.0, h.floor + storey as f32 * STOREY + HIGH - low, (h.lo[1] + h.hi[1]) / 2.0], 0.0, &mut dice);
            }
            for o in h.openings.iter().filter(|o| !o.window) {
                if dice.next_f32() < OVER_DOORS {
                    hangs(0, Fixture::Wall, [o.at[0] + 0.24 * o.out.sin(), h.floor + 2.5, o.at[2] + 0.24 * o.out.cos()], o.out, &mut dice);
                }
            }
        }
        hung.outside = (0..hung.all.len() as u32).filter(|k| hung.all[*k as usize].kind == Fixture::Wall).collect();
        self.house_lamps = hung;
    }

    /// What the lamps of houses add to the light at a place.
    pub(super) fn house_light(&self, p: [f32; 3]) -> f32 {
        // On a bare field hang none, whatever was there before.
        let Some(homes) = self.homes.as_ref() else { return 0.0 };
        match homes.house_at(p) {
            Some(house) => self.houses[house as usize].storey_at(p).map_or(0.0, |s| self.house_lamps.in_room(house as usize, s, p, self.step).1),
            None => self.house_lamps.outside.iter().map(|k| &self.house_lamps.all[*k as usize]).filter(|l| (l.at[0] - p[0]).abs() < REACH_M && (l.at[2] - p[2]).abs() < REACH_M).map(|l| l.on(p, self.step)).sum(),
        }
    }

    /// Every lamp along the way of a round goes out.
    pub(super) fn strikes_lamps(&mut self, o: [f32; 3], d: [f32; 3], reach: f32, by: usize) {
        if self.homes.is_none() {
            return;
        }
        let struck: Vec<usize> = self.house_lamps.all.iter().enumerate().filter(|(_, l)| l.broke.is_none() && (l.at[0] - o[0]).abs() < reach + 1.0 && (l.at[2] - o[2]).abs() < reach + 1.0 && l.meets(o, d).is_some_and(|t| t < reach)).map(|(k, _)| k).collect();
        for k in struck {
            self.puts_out(k, by, Some(d));
        }
    }

    /// A grenade puts out what hangs near it and sees it.
    pub(super) fn blast_puts_out(&mut self, at: [f32; 3], by: usize) {
        let near: Vec<usize> = self.house_lamps.all.iter().enumerate().filter(|(_, l)| l.broke.is_none() && (0..3).map(|k| (l.at[k] - at[k]).powi(2)).sum::<f32>() < BLAST_M * BLAST_M && !self.blocked(at, l.at)).map(|(k, _)| k).collect();
        for k in near {
            self.puts_out(k, by, None);
        }
    }

    fn puts_out(&mut self, k: usize, by: usize, way: Option<[f32; 3]>) {
        let step = self.step;
        let l = &mut self.house_lamps.all[k];
        l.broke = Some(step);
        let l = *l;
        self.sound(SoundKind::Glass, by, l.at);
        self.bits.retain(|b| step - b.step < super::armour::BITS_LIE);
        self.bits.push(Bits { at: l.at, step, way: way.map_or([0.0; 2], |d| [d[0], d[2]]), piece: Piece::Visor, c: [214.0, 218.0, 214.0] });
        if let Some(d) = way {
            self.lamp_gives_away(&l, by, d);
        }
    }

    /// The light goes, and glass falls: a bot that knows of nobody better now believes somebody there.
    fn lamp_gives_away(&mut self, l: &HouseLamp, by: usize, d: [f32; 3]) {
        for j in (0..self.fighters.len()).filter(|j| *j != by && !self.is_a_player(*j) && self.is_foe(*j, by)).collect::<Vec<_>>() {
            let f = &self.fighters[j];
            let far = (f.x - l.at[0]).hypot(f.z - l.at[2]);
            if !f.alive || f.mind.level == Level::Old || far > 60.0 || f.mind.known.is_some_and(|k| k.seen || self.step < k.step + 20) {
                continue;
            }
            let before = turn_between(f.yaw, (l.at[0] - f.x).atan2(l.at[2] - f.z)).abs() < 0.96;
            let saw = l.burns && f.blind == 0 && !self.is_veiled(j, far) && before && !self.blocked(f.eye(), l.at) && !self.smoked(f.eye(), l.at);
            let at = if saw {
                // Back along the round, as far as it can have come through the open.
                let back = self.first_block(l.at, d.map(|v| -v), 40.0);
                let (way, reach) = ((-d[0]).atan2(-d[2]) + self.rng.range_f32(-0.25, 0.25), back * self.rng.range_f32(0.5, 1.0) * d[0].hypot(d[2]));
                (l.at[0] + way.sin() * reach, l.at[2] + way.cos() * reach)
            } else if far < HEARD_M {
                (l.at[0], l.at[2])
            } else {
                continue;
            };
            self.fighters[j].mind.known = Some(Known { who: by, at, step: self.step, seen: false });
        }
    }

    /// A bot of the best level that has a lamp on its gun or a sight for the night, stands in a lit room which would be dark without that light, and knows that somebody is about whom
    /// it does not see, shoots the lamp out; half of them do. True: that is what it does in this step.
    pub(super) fn bot_puts_a_lamp_out(&mut self, i: usize) -> bool {
        let f = &self.fighters[i];
        if self.house_lamps.all.is_empty() || f.mind.level != Level::High || !f.armed || f.mag < 6 || f.reload_left > 0 || f.kit.change > 0 || f.heal_left > 0 || f.throw_left > 0 || !self.sees_without_it(i) {
            return false;
        }
        let Some(known) = f.mind.known.filter(|k| !k.seen && self.step < k.step + 5 * u64::from(STEPS_PER_S)) else { return false };
        if (known.at.0 - f.x).hypot(known.at.1 - f.z) < 6.0 || hash2(self.seed ^ 0x6f75_74, i as i32, 0) & 1 == 0 {
            return false;
        }
        let eye = f.eye();
        let Some(house) = self.homes.as_ref().and_then(|h| h.house_at(eye)) else { return false };
        // Blind he hits nothing, and from a grenade he runs.
        if f.veil() > 0.5 || f.kit.dazzled > 0.8 || self.flying.iter().any(|g| (g.at[0] - f.x).hypot(g.at[2] - f.z) < 10.0) {
            return false;
        }
        let storey = self.houses[house as usize].storey_at(eye);
        let lamps = self.house_lamps.of_house(house as usize);
        let Some(l) = lamps.iter().find(|l| Some(l.storey) == storey && l.kind != Fixture::Wall && l.broke.is_none() && l.burns).copied() else { return false };
        let to = [l.at[0] - eye[0], l.at[1] - eye[1], l.at[2] - eye[2]];
        let flat = to[0].hypot(to[2]);
        if flat > SHOOTS_FROM_M || flat < 1.0 || self.light_without_lamps(eye) > super::lamp::DIM || self.blocked(eye, l.at) {
            return false;
        }
        if self.looks_about(i) {
            // Somebody has come: from the next step on he is what counts.
            return true;
        }
        let (way, up) = (to[0].atan2(to[2]), (to[1] / flat).atan());
        let f = &mut self.fighters[i];
        f.yaw += turn_between(f.yaw, way).clamp(-0.2, 0.2);
        f.pitch += (up - f.pitch).clamp(-0.12, 0.12);
        f.moving = false;
        if turn_between(f.yaw, way).abs() < 0.01 && (f.pitch - up).abs() < 0.01 {
            let spread = self.strays_of(i, flat);
            self.fire(i, spread);
        }
        true
    }

    /// Whether the dark is no worse for him than for the other.
    fn sees_without_it(&self, i: usize) -> bool {
        let f = &self.fighters[i];
        self.config.lamps && f.kit.has_lamp() || f.has_a_tube()
    }
}

/// The lamps of houses over a picture. `worn`: it is that of the camera on his chest. `film`: it holds the light that comes onto a film and not paint
/// (bodycam.rs); there one sees what hangs there, a bulb in its shade. `point_of`: where a place is in it, and how far before the eye. `bent`: behind a bent
/// glass, how many points a metre has there.
pub(super) fn hung(game: &Battle, eye: [f32; 3], focal: f32, (worn, film): (bool, bool), point_of: &dyn Fn([f32; 3]) -> Option<(f32, f32, f32)>, bent: &dyn Fn([f32; 3]) -> Option<f32>, rgb: &mut [u8]) {
    const W: usize = FRAME_W as usize;
    const H: usize = FRAME_H as usize;
    let dark = 1.0 - super::lamp::soft(0.1, 0.8, game.light_at(eye));
    for l in game.house_lamps.all.iter().filter(|l| (l.at[0] - eye[0]).hypot(l.at[2] - eye[2]) < if l.glows(game.step) > 0.0 { 120.0 } else { 30.0 }) {
        let Some((x, y, ahead)) = point_of(l.at) else { continue };
        let to = [l.at[0] - eye[0], l.at[1] - eye[1], l.at[2] - eye[2]];
        let far = to.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.1);
        let d = to.map(|v| v / far);
        if game.blocked(eye, l.at) || game.smoked(eye, l.at) || game.fighters.iter().enumerate().any(|(i, f)| (i != game.me || !worn && eye != game.player().eye()) && f.alive && hits(eye, d, f).is_some_and(|(t, _)| t < far)) {
            continue;
        }
        let much = l.glows(game.step);
        // Half as long as it is seen: a tube from its end is short.
        let half = if l.kind != Fixture::Tube { 0.0 } else if l.along_x { 0.6 * d[2].abs() } else { 0.6 * d[0].abs() };
        let one = bent(l.at).unwrap_or(focal / ahead);
        let (long, r) = (half * one, (if l.kind == Fixture::Tube { 0.03 } else if l.broke.is_some() { 0.035 } else { 0.08 }) * one);
        // Where a map hangs them in rows each has a small glow: many large ones would run together into white clouds.
        let (halo, full) = if much <= 0.0 { (0.0, 0.0) } else if l.ends.is_some() { ((5.0 + 0.13 * one * dark).min(26.0) * much, 0.42) } else { ((10.0 + 0.5 * one * dark) * much, 0.55) };
        let ink = if much > 0.0 { INKS[l.kind as usize].map(|k| 250.0 * k) } else if l.broke.is_some() { [38.0, 36.0, 34.0] } else { [176.0, 176.0, 170.0] };
        let light = game.light_at(l.at);
        let ink = if much > 0.0 { ink } else { ink.map(|v| v * light) };
        let onto = |c: [f32; 3]| if film { c.map(super::bodycam::kept) } else { c };
        let ink = if film && much > 0.0 { onto(ink.map(|v| v * 4.0)) } else { onto(ink) };
        let shaded = film && l.kind != Fixture::Tube && l.broke.is_none() && r > 2.0;
        let reach = (r + 2.4 * halo + 1.5).min(200.0);
        for row in (y - reach).max(0.0) as usize..((y + reach + 1.0).max(0.0) as usize).min(H) {
            for column in (x - long - reach).max(0.0) as usize..((x + long + reach + 1.0).max(0.0) as usize).min(W) {
                let off = ((column as f32 + 0.5 - x).abs() - long).max(0.0).hypot(row as f32 + 0.5 - y);
                let glow = if halo > 0.0 { full * dark * (-(off / halo).powi(2) * 1.4).exp() } else { 0.0 };
                let part = (r.max(0.6) + 0.5 - off).clamp(0.0, 1.0).max(glow);
                if part > 0.01 {
                    let s = off / r;
                    // Its shade is enamel, lighter inside by what burns there, and dark at its rim.
                    let ink = if !shaded || s < 0.4 || s > 1.0 { ink } else {
                        let enamel = (if s > 0.86 { 30.0 } else { 104.0 - 52.0 * s }) * light + 420.0 * much * (1.05 - s).powi(2);
                        onto([0.98, 1.0, 0.94].map(|k| k * enamel))
                    };
                    super::lamplight::over(&mut rgb[(row * W + column) * 3..][..3], ink, part);
                }
            }
        }
    }
}

impl View<'_> {
    /// The lamps themselves, over the picture: bright with a glow about them, pale when they do not burn, and a dark stump when they are broken.
    pub(super) fn house_lamps(&self, rgb: &mut [u8]) {
        hung(self.game, self.eye, self.focal, (self.worn.is_some(), self.worn.is_some() && self.game.player().looks_through().is_none()), &|p| self.point_of(p), &|p| self.points_behind_glass(p), rgb);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::kit::{Parts, LAMP, RAIL};
    use super::super::{BattleConfig, StepInput};
    use super::*;

    fn rules(on: bool, dark: f32) -> BattleConfig {
        BattleConfig { size_m: 800.0, bots: 1, like: false, two_guns: true, parts: true, lamps: true, dim_rooms: true, dark, lamps_break: on, ..BattleConfig::official_close() }
    }

    /// The player in the middle of a house of one storey, beside its lamp, which burns; and the number of that lamp. `windows`: whether it has any.
    pub fn in_a_lit_room(seed: u64, dark: f32, windows: bool) -> (Battle, usize) {
        let mut b = Battle::new(seed, rules(true, dark));
        (b.config.like, b.goes_on, b.third) = (true, true, false);
        b.loot.clear();
        b.lying.clear();
        let n = (0..b.houses.len()).find(|n| { let h = &b.houses[*n]; h.storeys == 1 && h.openings.iter().any(|o| o.window) == windows && h.hi[0] - h.lo[0] > 8.0 }).expect("such a house");
        let k = b.house_lamps.all.iter().position(|l| l.house as usize == n && l.kind != Fixture::Wall).expect("every room has one");
        b.house_lamps.all[k].burns = true;
        let (at, floor) = (b.house_lamps.all[k].at, b.houses[n].floor);
        b.set_down(at[0] - 2.5, at[2], std::f32::consts::FRAC_PI_2);
        let f = &mut b.fighters[0];
        (f.y, f.armed, f.mag, f.spare) = (floor, true, 30, 90);
        f.stays_put();
        b.fighters[1].alive = false;
        (b, k)
    }

    /// The player looks at the lamp and fires once.
    fn shoots(b: &mut Battle, k: usize) {
        let (eye, at) = (b.player().eye(), b.house_lamps.all[k].at);
        let (dx, dy, dz) = (at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]);
        (b.fighters[0].yaw, b.fighters[0].pitch) = (dx.atan2(dz), (dy / dx.hypot(dz)).atan());
        b.fire(0, 0.0);
        b.act_unseen(&[StepInput::wait(2)]).unwrap();
    }

    #[test]
    fn they_hang_by_dice_of_their_own_and_some_burn() {
        let made = |on: bool| Battle::new(11, BattleConfig { bots: 8, ..rules(on, 0.0) });
        let (with, without) = (made(true), made(false));
        assert!(without.house_lamps.all.is_empty() && with.blocks.len() == without.blocks.len());
        assert!(with.loot.iter().zip(&without.loot).all(|(a, b)| (a.kind, a.x, a.z, a.gun) == (b.kind, b.x, b.z, b.gun)) && with.lying.len() == without.lying.len());
        assert!(with.fighters.iter().zip(&without.fighters).all(|(a, b)| (a.x, a.z, a.yaw) == (b.x, b.z, b.yaw)));
        let (all, rooms) = (&with.house_lamps.all, with.houses.iter().map(|h| h.storeys as usize).sum::<usize>());
        assert_eq!(all.iter().filter(|l| l.kind != Fixture::Wall).count(), rooms);
        let burn = all.iter().filter(|l| l.burns).count() as f32 / all.len() as f32;
        assert!((0.45..0.7).contains(&burn) && all.iter().any(|l| l.kind == Fixture::Wall) && all.iter().any(|l| l.kind == Fixture::Tube), "{burn}");
    }

    #[test]
    fn right_under_a_bulb_it_is_as_large_as_it_is_far() {
        let (mut b, k) = in_a_lit_room(7003, 0.0, false);
        let l = b.house_lamps.all[k];
        b.house_lamps.all[k] = HouseLamp { kind: Fixture::Bulb, burns: false, broke: None, ..l };
        let eye = [l.at[0], l.at[1] - 1.35, l.at[2] - 0.5];
        let pose = super::super::bodycam::Pose { at: eye, yaw: 0.0, pitch: 0.9, roll: 0.0, skew: 0.0 };
        b.fighters[0].alive = false;
        let mut rgb = vec![0u8; (FRAME_W * FRAME_H * 3) as usize];
        hung(&b, eye, 400.0, (true, false), &|p| pose.pixel_of(p), &|p| Some(pose.points_to_a_metre(p)), &mut rgb);
        let n = rgb.chunks_exact(3).filter(|p| p[1] > 6).count() as f32;
        // A bulb of eight centimetres 1.44 m off, where the glass has some 420 points to a radian.
        let r = (n / std::f32::consts::PI).sqrt();
        assert!((17.0..36.0).contains(&r), "{r} points");
    }

    #[test]
    fn a_round_puts_a_lamp_out_for_good_and_the_room_is_dark() {
        for dark in [0.0, 1.0] {
            let (mut b, k) = in_a_lit_room(7003, dark, false);
            let eye = b.player().eye();
            let lit = b.light_at(eye);
            let whole = b.house_lamps.all.iter().filter(|l| l.broke.is_some()).count();
            shoots(&mut b, k);
            assert!(whole == 0 && b.house_lamps.all[k].broke.is_some() && b.house_lamps.all.iter().filter(|l| l.broke.is_some()).count() == 1);
            assert!(b.bits.iter().any(|p| p.at == b.house_lamps.all[k].at), "pieces of it fall");
            b.act_unseen(&[StepInput::wait(90)]).unwrap();
            assert!(b.mixer.heard.iter().any(|h| h.kind == SoundKind::Glass), "and are heard");
            let out = b.light_at(eye);
            assert!(lit > 0.6 && out < super::super::lamp::DIM && lit > out + 0.4, "dark {dark}: {lit} and {out}");
            b.act_unseen(&[StepInput::wait(300), StepInput::wait(300)].map(|s| StepInput { repeat: super::super::Repeat(150), ..s })).unwrap();
            assert_eq!(b.light_at(eye), out);
        }
    }

    #[test]
    fn a_grenade_puts_out_what_hangs_near_it() {
        let (mut b, k) = in_a_lit_room(7003, 1.0, false);
        let at = b.player().eye();
        let me = b.player().clone();
        b.fighters[0].health = 1e6;
        let f = &mut b.fighters[1];
        (f.alive, f.health, f.x, f.y, f.z, f.grenades, f.pitch, f.throw_hard) = (true, 1e6, me.x + 0.8, me.y, me.z, 1, -1.2, 0.05);
        b.pull_pin(1, super::super::world::LootKind::Grenade);
        b.act_unseen(&[StepInput::wait(200)]).unwrap();
        assert!(b.house_lamps.all[k].broke.is_some() && b.house_lamps.all.iter().filter(|l| l.broke.is_some()).all(|l| (l.at[0] - at[0]).hypot(l.at[2] - at[2]) < 7.0));
    }

    #[test]
    fn by_day_a_room_with_windows_is_no_darker_without_it() {
        let (mut b, k) = in_a_lit_room(7003, 0.0, true);
        let (eye, before) = (b.player().eye(), b.frame());
        let lit = b.light_at(eye);
        shoots(&mut b, k);
        b.act_unseen(&[StepInput::wait(60)]).unwrap();
        assert!(b.house_lamps.all[k].broke.is_some() && lit == b.light_at(eye) && lit == 1.0);
        assert!(super::super::own_kit::lightness(&before) > 60.0);
    }

    #[test]
    fn the_picture_is_darker_when_it_is_out() {
        let (mut b, k) = in_a_lit_room(7003, 1.0, false);
        let light = |b: &Battle| super::super::own_kit::lightness(&b.frame());
        let lit = light(&b);
        b.house_lamps.all[k].broke = Some(0);
        b.step = 100;
        assert!(light(&b) < lit * 0.5, "{lit} {}", light(&b));
    }

    #[test]
    fn it_flares_up_and_a_tube_may_flicker_before_it_dies() {
        let l = HouseLamp { house: 3, storey: 0, kind: Fixture::Tube, at: [0.0; 3], along_x: true, out: 0.0, burns: true, broke: Some(100), flickers: FLICKERS, ends: None, tall: false };
        assert!(l.glows(100) > 1.0 && l.glows(100 + FLICKERS) == 0.0);
        let on = (100 + FLARES..100 + FLICKERS).filter(|s| l.glows(*s) > 0.0).count();
        assert!((3..30).contains(&on), "{on}");
        assert!((103..200).all(|s| HouseLamp { flickers: 0, ..l }.glows(s) == 0.0) && HouseLamp { burns: false, ..l }.glows(100) == 0.0);
    }

    #[test]
    fn who_sees_it_go_looks_along_the_round_and_who_only_hears_it_to_the_lamp() {
        let knows = |sees: bool| {
            let (mut b, k) = in_a_lit_room(7003, 1.0, false);
            let (at, floor) = (b.house_lamps.all[k].at, b.player().y);
            let f = &mut b.fighters[1];
            (f.alive, f.mind.level) = (true, Level::High);
            (f.x, f.y, f.z, f.yaw) = (at[0] + 2.0, floor, at[2] + if sees { 1.0 } else { 14.0 }, if sees { -std::f32::consts::FRAC_PI_2 } else { 0.0 });
            assert!(b.fighters[1].mind.known.is_none());
            b.strikes_lamps([at[0] - 4.0, at[1] - 0.8, at[2]], { let l = 16.64f32.sqrt(); [4.0 / l, 0.8 / l, 0.0] }, 6.0, 0);
            let known = b.fighters[1].mind.known.expect("it is told");
            (known.at.0 - at[0], known.at.1 - at[2])
        };
        let (saw, heard) = (knows(true), knows(false));
        assert!(saw.0 < -1.0 && heard == (0.0, 0.0), "{saw:?} {heard:?}");
    }

    /// A bot of the best level with a lamp on its gun in a lit room, that knows of somebody outside: one of those that shoot lamps out.
    fn about_to(dark: f32) -> (Battle, usize) {
        let n = (0..40u64).find(|n| hash2((7003 + n) ^ 0x6f75_74, 1, 0) & 1 == 1).unwrap();
        let (mut b, k) = in_a_lit_room(7003 + n, dark, false);
        let (at, me) = (b.house_lamps.all[k].at, b.player().clone());
        b.fighters[0].alive = false;
        let f = &mut b.fighters[1];
        (f.alive, f.mind.level, f.x, f.y, f.z, f.armed, f.mag, f.spare, f.yaw) = (true, Level::High, me.x, me.y, me.z, true, 30, 60, 0.0);
        f.kit.parts = Parts::default().with(RAIL, LAMP);
        b.step = 600;
        f_knows(&mut b, (at[0] + 20.0, at[2]));
        (b, k)
    }

    fn f_knows(b: &mut Battle, at: (f32, f32)) {
        b.fighters[1].mind.known = Some(Known { who: 0, at, step: b.step, seen: false });
    }

    #[test]
    fn it_does_not_shoot_lamps_while_it_is_blind_or_a_grenade_lies_near() {
        assert!(about_to(1.0).0.bot_puts_a_lamp_out(1));
        let mut b = about_to(1.0).0;
        b.config.eyes_come_back = true;
        b.stuns(1, 3.0);
        assert!(!b.bot_puts_a_lamp_out(1));
        // The white is over, and most of the veil is still there.
        b.fighters[1].blind = 0;
        assert!(b.fighters[1].veil() > 0.5 && !b.bot_puts_a_lamp_out(1));
        let mut b = about_to(1.0).0;
        b.fighters[1].kit.dazzled = 0.9;
        assert!(!b.bot_puts_a_lamp_out(1));
        let mut b = about_to(1.0).0;
        (b.fighters[1].grenades, b.fighters[1].pitch, b.fighters[1].throw_hard) = (1, -1.2, 0.05);
        b.pull_pin(1, super::super::world::LootKind::Grenade);
        while b.flying.is_empty() {
            b.advance(&StepInput::wait(1));
        }
        let at = b.house_lamps.all[0].at;
        let there = (b.fighters[1].x + 20.0, at[2]);
        f_knows(&mut b, there);
        assert!(!b.bot_puts_a_lamp_out(1));
    }

    #[test]
    fn it_goes_on_looking_meanwhile_and_gives_up_for_somebody_it_sees() {
        let (mut b, _) = about_to(1.0);
        let f = b.fighters[1].clone();
        let he = &mut b.fighters[0];
        (he.alive, he.x, he.y, he.z) = (true, f.x + 1.0, f.y, f.z + 2.5);
        he.stays_put();
        for _ in 0..6 {
            b.step += 1;
            b.fighters[1].yaw = 0.3;
            b.bot_puts_a_lamp_out(1);
        }
        assert!(b.fighters[1].mind.known.is_some_and(|k| k.seen) && !b.bot_puts_a_lamp_out(1));
    }

    #[test]
    fn whether_the_room_would_be_dark_is_asked_without_its_lamp() {
        let (b, k) = about_to(0.0);
        // Close under a lamp by day the two together are more than one sees.
        let at = b.house_lamps.all[k].at;
        let p = [at[0], at[1] - 0.3, at[2]];
        let mut out = b.clone();
        out.house_lamps.all.iter_mut().for_each(|l| l.burns = false);
        assert!(b.light_without_lamps(p) == out.light_at(p) && b.light_at(p) > out.light_at(p));
        // With a little more light let in, what is cut off at the top would make a room of daylight a dark one.
        let mut b = b;
        b.doors.iter_mut().for_each(|d| d.part = 1.0);
        let h = &b.houses[b.house_lamps.all[k].house as usize];
        let spots: Vec<[f32; 3]> = (1..20).flat_map(|i| (1..20).map(move |j| (i as f32 / 20.0, j as f32 / 20.0))).map(|(u, v)| [h.lo[0] + (h.hi[0] - h.lo[0]) * u, h.floor + 1.6, h.lo[1] + (h.hi[1] - h.lo[1]) * v]).collect();
        let wrong = spots.iter().filter(|p| b.light_without_lamps(**p) > super::super::lamp::DIM && b.light_at(**p) - b.house_light(**p) <= super::super::lamp::DIM).count();
        assert!(wrong > 0, "nowhere does it matter");
        let p = *spots.iter().find(|p| b.light_without_lamps(**p) > super::super::lamp::DIM && b.light_at(**p) - b.house_light(**p) <= super::super::lamp::DIM && (p[0] - at[0]).hypot(p[2] - at[2]) > 1.1 && !b.blocked(**p, at)).expect("one from where it could shoot");
        (b.fighters[1].x, b.fighters[1].z) = (p[0], p[2]);
        assert!(!b.bot_puts_a_lamp_out(1));
    }

    #[test]
    fn through_the_veil_of_a_stun_grenade_no_lamp_is_seen_to_go() {
        let (mut b, k) = in_a_lit_room(7003, 1.0, false);
        b.config.eyes_come_back = true;
        let (at, floor) = (b.house_lamps.all[k].at, b.player().y);
        let f = &mut b.fighters[1];
        (f.alive, f.mind.level, f.x, f.y, f.z, f.yaw) = (true, Level::High, at[0] + 2.0, floor, at[2] + 1.0, -std::f32::consts::FRAC_PI_2);
        b.stuns(1, 3.0);
        b.fighters[1].blind = 0;
        b.strikes_lamps([at[0] - 4.0, at[1] - 0.8, at[2]], { let l = 16.64f32.sqrt(); [4.0 / l, 0.8 / l, 0.0] }, 6.0, 0);
        assert_eq!(b.fighters[1].mind.known.map(|k| k.at), Some((at[0], at[2])), "it only heard the glass");
    }

    #[test]
    fn who_sees_somebody_else_is_not_told() {
        let (mut b, k) = in_a_lit_room(7003, 1.0, false);
        let (at, floor) = (b.house_lamps.all[k].at, b.player().y);
        let f = &mut b.fighters[1];
        (f.alive, f.mind.level, f.x, f.y, f.z) = (true, Level::High, at[0] + 2.0, floor, at[2] + 1.0);
        f.mind.known = Some(Known { who: 0, at: (7.0, 7.0), step: 0, seen: true });
        b.strikes_lamps([at[0], at[1] - 1.0, at[2]], [0.0, 1.0, 0.0], 2.0, 0);
        assert!(b.house_lamps.all[k].broke.is_some() && b.fighters[1].mind.known.unwrap().at == (7.0, 7.0));
    }

    #[test]
    fn a_bot_with_a_lamp_of_its_own_shoots_it_out_and_one_without_does_not() {
        let out = |lamp: bool| (0..12u64).filter(|n| {
            let (mut b, k) = in_a_lit_room(7003 + n, 1.0, false);
            let at = b.house_lamps.all[k].at;
            let me = b.player().clone();
            b.fighters[0].alive = false;
            let f = &mut b.fighters[1];
            (f.alive, f.mind.level, f.x, f.y, f.z, f.armed, f.mag, f.spare, f.yaw) = (true, Level::High, me.x, me.y, me.z, true, 30, 60, 0.0);
            f.kit.parts = if lamp { Parts::default().with(RAIL, LAMP) } else { Parts::default() };
            f.mind.known = Some(Known { who: 0, at: (at[0] + 20.0, at[2]), step: 0, seen: false });
            (0..120).for_each(|_| { b.fighters[1].mind.known.as_mut().map(|k| k.step = b.step); b.advance(&StepInput::wait(1)) });
            b.house_lamps.all[k].broke.is_some()
        }).count();
        let (with, without) = (out(true), out(false));
        assert!((3..=9).contains(&with) && without == 0, "{with} and {without} of 12");
    }
}
