//! Seven parts of a body, in raids: each has its own health, bleeds a little or much, and arms and legs break. What hurts takes the calm from the hands and
//! the haste from the feet, and every wound has a thing that answers it. In every other match there is one health and nothing of this is asked.
//!
//! **Published** (read 2026-12-30, docs of the benchmark harness, chapter 5 of the research on items and survival): the seven healths, 440 together; that head
//! and chest are deadly at once when a round takes the last of them; how much of what a dead limb gets goes on to the others (belly 1.05, arms 0.49, legs
//! 0.70); how much light and heavy bleeding takes; how long a tourniquet, a dressing, a splint, a painkiller, a kit and surgery take and what the kit's 300
//! points are spent on; that a broken leg goes 45 of a hundred slower; when hunger and thirst begin to hurt and how much. **Assumed:** how often a round makes
//! what bleed or break, by how much pain and broken arms unsettle, how fast one gets hungry, and that what goes on to the others is shared by their size.

use super::armour::HeadPart;
use super::raid::Raid;
use super::rounds::Round;
use super::wares::{self, of, Cure, Sort};
use super::world::{Battle, DeathCause, Fighter, TALL};
use super::{STEPS_PER_S, STEP_S};

pub const HEAD: usize = 0;
pub const CHEST: usize = 1;
pub const BELLY: usize = 2;
pub const ARMS: [usize; 2] = [3, 4];
pub const LEGS: [usize; 2] = [5, 6];
pub const FULL: [f32; 7] = [35.0, 85.0, 70.0, 60.0, 60.0, 65.0, 65.0];
const ALL: f32 = 440.0;
/// What goes on to the others of what a part gets that has nothing left.
const GOES_ON: [f32; 7] = [1.0, 1.0, 1.05, 0.49, 0.49, 0.70, 0.70];
/// Points a second: light and heavy.
const BLEEDS: [f32; 3] = [0.0, 1.36 / 6.0, 1.53 / 4.0];
/// Of a hundred wounds so many bleed much, and so many a little; and of those of arms and legs so many break them. Assumed.
const HEAVY: f32 = 0.16;
const LIGHT: f32 = 0.36;
const BREAKS: f32 = 0.22;
/// A wound of so many points hurts for so long, and a painkiller stills it for so long.
const HURTS: f32 = 22.0;
const HURTS_FOR: u32 = 60 * STEPS_PER_S;
const STILLS_FOR: u32 = 95 * STEPS_PER_S;
/// How much of his speed a broken leg and one without any health leave him.
const BROKEN_LEG: f32 = 0.55;
const DEAD_LEG: f32 = 0.75;
/// How much farther rounds go astray with pain, and with every arm that is broken or has nothing left; and how much longer loading takes with it.
const PAIN_STRAYS: f32 = 1.5;
const ARM_STRAYS: f32 = 1.45;
const ARM_LOADS: f32 = 1.35;
/// Steps that each thing takes.
const DRESSES: u32 = 60;
const CURES: u32 = 90;
const OPERATES: u32 = 480;
const EATS: u32 = 120;
/// The points of a medkit: all, what stopping a little and much blood costs, and the most it gives back at once.
const KIT: f32 = 300.0;
const KIT_LIGHT: f32 = 30.0;
const KIT_HEAVY: f32 = 210.0;
const KIT_GIVES: f32 = 50.0;
/// Of a hundred: with what he begins, and what a minute takes; and what blood that is lost takes besides. Assumed but for the last.
const BEGINS: [f32; 2] = [62.0, 50.0];
const A_MINUTE: [f32; 2] = [2.4, 3.6];
const FOOD_BLED: [f32; 3] = [0.0, 5.0, 6.0];
/// Steps with nothing left before it hurts, and steps from one point of every part to the next: food, drink.
const HOLDS_OUT: [u32; 2] = [30 * STEPS_PER_S, 50 * STEPS_PER_S];
const TAKES_EVERY: [u32; 2] = [5 * STEPS_PER_S, 15 * STEPS_PER_S];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb {
    pub hp: f32,
    /// What it can come back to: surgery leaves less.
    pub most: f32,
    /// 0 not, 1 a little, 2 much.
    pub bleeds: u8,
    pub broken: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub limbs: [Limb; 7],
    /// Steps for which it still hurts, and for which a painkiller stills that.
    pub pain: u32,
    pub stilled: u32,
    /// Food and drink, of a hundred, and steps without any.
    pub meters: [f32; 2],
    without: [u32; 2],
    /// What he is doing about it, and with which thing.
    pub cure: Option<Treat>,
}

/// Something is used on himself: which thing, and on which part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Treat {
    pub ware: u8,
    pub limb: usize,
    pub steps: u32,
}

impl Default for Body {
    fn default() -> Self {
        Body { limbs: FULL.map(|hp| Limb { hp, most: hp, bleeds: 0, broken: false }), pain: 0, stilled: 0, meters: BEGINS, without: [0; 2], cure: None }
    }
}

impl Body {
    pub fn sum(&self) -> f32 {
        self.limbs.iter().map(|l| l.hp).sum()
    }

    /// It hurts, and nothing stills it.
    pub fn suffers(&self) -> bool {
        self.pain > 0 && self.stilled == 0
    }

    pub fn bleeds(&self) -> u8 {
        self.limbs.iter().map(|l| l.bleeds).max().unwrap_or(0)
    }

    /// Takes points from a part. What it does not have any more the others lose. True: he is dead.
    fn loses(&mut self, part: usize, harm: f32, by_a_round: bool) -> bool {
        let deadly = part == HEAD || part == CHEST;
        let had = self.limbs[part].hp;
        self.limbs[part].hp = (had - harm).max(0.0);
        if by_a_round && deadly && self.limbs[part].hp <= 0.0 {
            return true;
        }
        let over = (harm - had).max(0.0) * GOES_ON[part];
        if over > 0.0 {
            let share: f32 = (0..7).filter(|k| self.limbs[*k].hp > 0.0).map(|k| FULL[k]).sum();
            for k in (0..7).filter(|k| self.limbs[*k].hp > 0.0).collect::<Vec<_>>() {
                self.limbs[k].hp = (self.limbs[k].hp - over * FULL[k] / share.max(1.0)).max(0.0);
                if by_a_round && k <= CHEST && self.limbs[k].hp <= 0.0 {
                    return true;
                }
            }
        }
        self.sum() <= 0.0
    }

    /// How fast he goes, of what he would whole.
    pub fn pace(&self) -> f32 {
        let of_one = |l: &Limb| if l.broken { BROKEN_LEG } else if l.hp <= 0.0 { DEAD_LEG } else { 1.0 };
        // The worse leg sets the pace. Without pain a break is half as bad.
        let worst = LEGS.iter().map(|k| of_one(&self.limbs[*k])).fold(1.0, f32::min);
        if self.stilled > 0 { (1.0 + worst) / 2.0 } else { worst }
    }

    fn bad_arms(&self) -> i32 {
        ARMS.iter().filter(|k| self.limbs[**k].broken || self.limbs[**k].hp <= 0.0).count() as i32
    }

    pub fn strays(&self) -> f32 {
        let thirst = if self.meters[1] <= 0.0 { 1.2 } else { 1.0 };
        ARM_STRAYS.powi(self.bad_arms()) * thirst * if self.suffers() { PAIN_STRAYS } else { 1.0 }
    }

    pub fn loads(&self) -> f32 {
        ARM_LOADS.powi(self.bad_arms())
    }

    /// Whether he can hold his breath, and how much of the strength of his legs his lungs allow.
    pub fn has_breath(&self) -> bool {
        !self.suffers() && self.limbs[CHEST].hp > 0.5 * FULL[CHEST]
    }

    pub fn wind(&self) -> f32 {
        0.3 + 0.7 * (self.limbs[CHEST].hp / FULL[CHEST]).min(1.0)
    }

    /// He sprints only on two sound legs, or if he does not feel it.
    pub fn can_sprint(&self) -> bool {
        self.stilled > 0 || !LEGS.iter().any(|k| self.limbs[*k].broken)
    }

    /// Which part a thing would be used on now, and for how many steps; none if it is of no use.
    pub fn treats(&self, sort: Sort) -> Option<(usize, u32)> {
        let first = |may: &dyn Fn(&Limb) -> bool| (0..7).filter(|k| may(&self.limbs[*k])).min_by(|a, b| (self.limbs[*a].hp / FULL[*a]).total_cmp(&(self.limbs[*b].hp / FULL[*b])));
        match sort {
            Sort::Cure(Cure::Tourniquet) => first(&|l| l.bleeds == 2).map(|k| (k, CURES)),
            Sort::Medical { heals: false } => first(&|l| l.bleeds == 1).map(|k| (k, DRESSES)),
            Sort::Cure(Cure::Splint) => first(&|l| l.broken).map(|k| (k, CURES)),
            Sort::Cure(Cure::Painkillers) => self.suffers().then_some((HEAD, CURES)),
            Sort::Cure(Cure::Surgery) => (BELLY..7).find(|k| self.limbs[*k].hp <= 0.0).map(|k| (k, OPERATES)),
            Sort::Medical { heals: true } => first(&|l| l.bleeds == 2).or_else(|| first(&|l| l.bleeds == 1)).or_else(|| first(&|l| l.hp > 0.0 && l.hp < l.most - 4.0)).map(|k| (k, CURES)),
            Sort::Meal { food, drink } => [food, drink].iter().zip(self.meters).any(|(gives, has)| *gives > 0 && has < 100.0 - f32::from(*gives) * 0.5).then_some((BELLY, EATS)),
            _ => None,
        }
    }

    /// What the thing did when he is done. How much of a kit that took, of a hundred; everything else is used up.
    fn is_treated(&mut self, sort: Sort, part: usize) -> f32 {
        let l = &mut self.limbs[part];
        match sort {
            Sort::Cure(Cure::Tourniquet) | Sort::Medical { heals: false } => l.bleeds = 0,
            Sort::Cure(Cure::Splint) => l.broken = false,
            Sort::Cure(Cure::Painkillers) => self.stilled = STILLS_FOR,
            Sort::Cure(Cure::Surgery) => (l.hp, l.most) = (1.0, l.most * 0.65),
            Sort::Medical { heals: true } => {
                let cost = match l.bleeds {
                    2 => KIT_HEAVY,
                    1 => KIT_LIGHT,
                    _ => (l.most - l.hp).min(KIT_GIVES),
                };
                if l.bleeds > 0 { l.bleeds = 0 } else { l.hp += cost }
                return cost / KIT * 100.0;
            }
            Sort::Meal { food, drink } => (0..2).for_each(|k| self.meters[k] = (self.meters[k] + f32::from([food, drink][k])).clamp(0.0, 100.0)),
            _ => {}
        }
        100.0
    }
}

/// Which part a round meets, from where on him it strikes: so high of his height, and so far to his right.
pub fn part_at(f: &Fighter, at: [f32; 3], head: bool) -> usize {
    if head {
        return HEAD;
    }
    let (dx, dz) = (at[0] - f.x, at[2] - f.z);
    let (right, ahead) = (dx * f.yaw.cos() - dz * f.yaw.sin(), dx * f.yaw.sin() + dz * f.yaw.cos());
    let side = usize::from(right > 0.0);
    if f.stance == 2 {
        return if ahead < -0.65 { LEGS[side] } else if right.abs() > 0.2 { ARMS[side] } else if ahead < -0.3 { BELLY } else { CHEST };
    }
    let high = (at[1] - f.y) / TALL[f.stance];
    if high < 0.47 { LEGS[side] } else if right.abs() > 0.235 && high < 0.8 { ARMS[side] } else if high < 0.6 { BELLY } else { CHEST }
}

impl Battle {
    fn body(&self, i: usize) -> Option<&Body> {
        self.raid.as_ref()?.bodies.get(i)
    }

    fn body_mut(&mut self, i: usize) -> Option<&mut Body> {
        self.raid.as_mut()?.bodies.get_mut(i)
    }

    pub(super) fn has_bodies(&self) -> bool {
        self.raid.as_ref().is_some_and(|r| !r.bodies.is_empty())
    }

    /// How much farther than usual his rounds go astray by what hurts, how much longer he loads, how fast he goes, whether he can hold his breath.
    pub(super) fn wounds_stray(&self, i: usize) -> f32 {
        self.body(i).map_or(1.0, Body::strays)
    }

    pub(super) fn wounds_load(&self, i: usize) -> f32 {
        self.body(i).map_or(1.0, Body::loads)
    }

    pub(super) fn wounds_slow(&self, i: usize, speed: f32) -> f32 {
        self.body(i).map_or(speed, |b| if b.can_sprint() { speed } else { speed.min(super::real::SPEED[0]) } * b.pace())
    }

    pub(super) fn has_breath(&self, i: usize) -> bool {
        self.body(i).is_none_or(Body::has_breath)
    }

    /// What a round does to the parts of somebody: how much of his whole health, of a hundred, that is. All of it if he dies.
    pub(super) fn body_takes(&mut self, j: usize, at: [f32; 3], head: Option<HeadPart>, harm: f32, round: Option<&Round>) -> f32 {
        let part = part_at(&self.fighters[j], at, head.is_some());
        let dice = [self.rng.next_f32(), self.rng.next_f32()];
        let has = self.fighters[j].health;
        let Some(b) = self.body_mut(j) else { return harm };
        // Soft ones tear, hard ones go through.
        let tears = round.map_or(1.0, |r| r.harm);
        if harm > 4.0 {
            let heavy = HEAVY * tears;
            let bleeds = if dice[0] < heavy { 2 } else { u8::from(dice[0] < heavy + LIGHT * tears) };
            b.limbs[part].bleeds = b.limbs[part].bleeds.max(bleeds);
            b.limbs[part].broken |= part > BELLY && dice[1] < BREAKS;
        }
        if harm > HURTS || b.limbs[part].broken {
            b.pain = HURTS_FOR;
        }
        if b.loses(part, harm, true) { has } else { has - b.sum() / ALL * 100.0 }
    }

    /// Something sharp cuts one of his limbs: so much of a hundred, and whether it bleeds. What that costs of his health.
    pub(super) fn is_cut(&mut self, j: usize, limb: usize, harm: f32, bleeds: bool) -> f32 {
        let has = self.fighters[j].health;
        let Some(b) = self.body_mut(j) else { return harm };
        if bleeds {
            b.limbs[limb].bleeds = b.limbs[limb].bleeds.max(1);
        }
        if b.loses(limb, harm, true) { has } else { (has - b.sum() / ALL * 100.0).max(0.0) }
    }

    /// The health that wire took from somebody: nobody did it to him.
    pub(super) fn hurt_by_wire(&mut self, j: usize, harm: f32) {
        let f = &mut self.fighters[j];
        // It tears at him, and kills nobody.
        f.health = (f.health - harm).max(1.0_f32.min(f.health));
        f.heal_left = 0;
        if self.is_a_player(j) {
            self.in_his_seat(j, |b| b.hurt_mark = 0);
        }
    }

    /// What strikes all of him at once: a blast, a door. `harm` of a hundred.
    pub(super) fn body_shakes(&mut self, j: usize, harm: f32) -> f32 {
        let has = self.fighters[j].health;
        let Some(b) = self.body_mut(j) else { return harm };
        let mut dead = false;
        for (k, full) in FULL.iter().enumerate() {
            dead |= b.loses(k, harm / 100.0 * full * 1.15, true);
        }
        if harm > 15.0 {
            b.pain = HURTS_FOR;
            let k = BELLY + (harm as usize) % 5;
            b.limbs[k].bleeds = b.limbs[k].bleeds.max(1);
        }
        if dead { has } else { has - b.sum() / ALL * 100.0 }
    }

    /// He came down too hard: his legs take it, and one breaks.
    pub(super) fn body_falls(&mut self, i: usize, harm: f32) -> f32 {
        let has = self.fighters[i].health;
        let Some(b) = self.body_mut(i) else { return harm };
        let dead = LEGS.iter().any(|k| b.loses(*k, harm * 1.1, false));
        b.limbs[LEGS[usize::from(harm as u32 % 2 == 0)]].broken = true;
        b.pain = HURTS_FOR;
        if dead { has } else { has - b.sum() / ALL * 100.0 }
    }

    /// What the key for healing does in a raid: the chosen thing of the open bag, else what is most urgent and he has something for. A step, a shot or a hit
    /// breaks it off, as ever. False: there are no such bodies here.
    pub(super) fn treats_himself(&mut self) -> bool {
        let me = self.seat();
        let Some(raid) = self.raid.as_ref().filter(|r| !r.bodies.is_empty()) else { return false };
        let b = &raid.bodies[me];
        if self.fighters[me].heal_left > 0 || b.cure.is_some() {
            return true;
        }
        let of_ware = |ware: u8| b.treats(of(ware).sort).map(|(limb, steps)| Treat { ware, limb, steps });
        let chosen = raid.bag.all.get(raid.chosen).filter(|_| raid.open).and_then(|p| of_ware(p.ware));
        if let Some(t) = chosen.or_else(|| raid.answers(me)) {
            self.body_mut(me).expect("a body").cure = Some(t);
            let f = self.player_mut();
            (f.heal_left, f.moving) = (t.steps, false);
        }
        true
    }

    /// A bot or the player is done with it: `heal_left` has just run out.
    pub(super) fn is_treated(&mut self, i: usize) {
        let me = self.seat();
        if i == me {
            let Some(t) = self.body_mut(i).and_then(|b| b.cure.take()).filter(|t| self.raid.as_ref().is_some_and(|r| r.bag.count(t.ware) > 0)) else { return };
            let sort = of(t.ware).sort;
            let cost = self.body_mut(i).expect("a body").is_treated(sort, t.limb);
            let r = self.raid.as_mut().expect("a raid");
            r.treated += 1;
            // The one that is opened already.
            let Some(n) = (0..r.bag.all.len()).filter(|n| r.bag.all[*n].ware == t.ware).min_by_key(|n| r.bag.all[*n].left) else { return };
            let left = f32::from(r.bag.all[n].left) - cost;
            if left < 1.0 {
                r.bag.gives(n);
                if sort == (Sort::Medical { heals: true }) {
                    self.player_mut().medkits -= 1;
                }
            } else {
                r.bag.all[n].left = left.ceil() as u8;
            }
        } else if self.fighters[i].medkits > 0 {
            self.fighters[i].medkits -= 1;
            if let Some(b) = self.body_mut(i) {
                b.limbs.iter_mut().for_each(|l| (l.bleeds, l.broken, l.hp) = (0, false, (l.hp + 0.5 * l.most).min(l.most)));
            }
        }
        self.tells_health(i);
    }

    /// The one health that all other rules ask for is the sum of the parts.
    fn tells_health(&mut self, i: usize) {
        if let Some(sum) = self.body(i).map(Body::sum).filter(|_| self.fighters[i].alive) {
            self.fighters[i].health = (sum / ALL * 100.0).max(0.1);
        }
    }

    /// One step of all bodies: blood, pain, hunger and thirst.
    pub(super) fn bodies_go_on(&mut self) {
        let (me, players) = (self.seat(), self.players());
        let hungers = self.raid.as_ref().is_some_and(|r| !r.fed);
        let pace = if self.in_works() { 1.0 } else { super::raid::SLOWER };
        for i in 0..self.fighters.len() {
            let (alive, heals) = (self.fighters[i].alive, self.fighters[i].heal_left > 0);
            let Some(b) = self.body_mut(i).filter(|_| alive) else { continue };
            let mut dead = false;
            for k in 0..7 {
                let harm = BLEEDS[b.limbs[k].bleeds as usize] * STEP_S;
                dead |= harm > 0.0 && b.loses(k, harm, false);
            }
            (b.pain, b.stilled) = (b.pain.saturating_sub(1), b.stilled.saturating_sub(1));
            // What is broken or has nothing left goes on hurting.
            if b.limbs.iter().any(|l| l.broken || l.hp <= 0.0) {
                b.pain = b.pain.max(STEPS_PER_S);
            }
            if i == me || i < players {
                let slow = f32::from(u8::from(hungers)) * pace;
                let bled = FOOD_BLED[b.bleeds() as usize];
                for (k, more) in [(0, bled), (1, 0.0)] {
                    b.meters[k] = (b.meters[k] - slow * (A_MINUTE[k] + more) / 60.0 * STEP_S).max(0.0);
                    b.without[k] = if b.meters[k] > 0.0 { 0 } else { b.without[k] + 1 };
                    if b.without[k] > HOLDS_OUT[k] && (b.without[k] - HOLDS_OUT[k]) % TAKES_EVERY[k] == 0 {
                        dead |= (0..7).fold(false, |d, part| b.loses(part, 1.0, false) | d);
                    }
                }
                if !heals {
                    b.cure = None;
                }
            }
            let wind = b.wind();
            let f = &mut self.fighters[i];
            f.arms.legs = f.arms.legs.min(wind);
            self.tells_health(i);
            if dead {
                self.fall(i, DeathCause::Wasted);
            }
        }
    }
}

impl Raid {
    /// What is most urgent for somebody and what he has for it in the bag.
    pub fn answers(&self, i: usize) -> Option<Treat> {
        let b = self.bodies.get(i)?;
        let has = |ware: u8| self.bag.count(ware) > 0;
        let of_ware = |ware: u8| Some(ware).filter(|w| has(*w)).and_then(|w| b.treats(of(w).sort)).map(|(limb, steps)| Treat { ware, limb, steps });
        let cure = |c: Cure| wares::WARES.iter().position(|w| w.sort == Sort::Cure(c)).map_or(0, |n| n as u8);
        let meals = || (0..wares::WARES.len() as u8).filter(|w| matches!(of(*w).sort, Sort::Meal { food, drink } if food > 0 && b.meters[0] < 30.0 || drink > 0 && b.meters[1] < 30.0)).find_map(of_ware);
        let kit = || of_ware(wares::MEDKIT);
        let bleeds = b.bleeds();
        of_ware(cure(Cure::Tourniquet))
            .or_else(|| kit().filter(|_| bleeds == 2))
            .or_else(|| of_ware(wares::DRESSING))
            .or_else(|| kit().filter(|_| bleeds == 1))
            .or_else(|| of_ware(cure(Cure::Splint)))
            .or_else(|| kit().filter(|t| b.limbs[t.limb].hp < 0.7 * b.limbs[t.limb].most))
            .or_else(|| of_ware(cure(Cure::Painkillers)))
            .or_else(|| of_ware(cure(Cure::Surgery)))
            .or_else(meals)
    }
}

#[cfg(test)]
mod tests {
    use super::super::real::{Bullet, GUNS};
    use super::super::wares::{MEDKIT, WARES};
    use super::super::{BattleConfig, StepInput};
    use super::*;

    fn cure(c: Cure) -> u8 {
        WARES.iter().position(|w| w.sort == Sort::Cure(c)).unwrap() as u8
    }

    /// The player in the hall, and one before him who looks at him or is turned.
    fn two(turned: f32) -> Battle {
        let mut b = Battle::new(2, BattleConfig { bots: 1, ..BattleConfig::raid(0.0) });
        b.third = false;
        b.raid.as_mut().unwrap().lying.clear();
        b.raid.as_mut().unwrap().chests.clear();
        let mid = b.raid.as_ref().unwrap().stage.plan.starts[4];
        for (i, z, yaw) in [(0, 0.0, std::f32::consts::FRAC_PI_2), (1, 4.0, -std::f32::consts::FRAC_PI_2 + turned)] {
            let f = &mut b.fighters[i];
            (f.x, f.y, f.z, f.yaw) = (mid[0] + z, mid[1], mid[2], yaw);
            (f.vest, f.helmet) = (false, false);
            f.stays_put();
        }
        b.fighters[1].alive = i32::from(turned > -9.0) == 1;
        b
    }

    /// One round from the first at the second: so high, and so far beside his middle.
    fn shot(b: &mut Battle, up: f32, aside: f32) -> [f32; 7] {
        let was = b.raid.as_ref().unwrap().bodies[1].limbs.map(|l| l.hp);
        let (x, y, z) = (b.fighters[0].x, b.fighters[1].y + up, b.fighters[0].z + aside);
        b.bullets.push(Bullet::leaves(0, [x, y, z], [1.0, 0.0, 0.0], GUNS[0]));
        (0..4).for_each(|_| b.fly_bullets());
        let now = b.raid.as_ref().unwrap().bodies[1].limbs.map(|l| l.hp);
        std::array::from_fn(|k| was[k] - now[k])
    }

    fn mine(b: &mut Battle) -> &mut Body {
        &mut b.raid.as_mut().unwrap().bodies[0]
    }

    fn waits(b: &mut Battle, mut steps: u32) {
        while steps > 0 {
            b.act_unseen(&[StepInput::wait(steps.min(300))]).unwrap();
            steps -= steps.min(300);
        }
    }

    #[test]
    fn a_round_hurts_the_part_it_strikes() {
        for (up, aside, part) in [(1.7, 0.0, HEAD), (1.25, 0.0, CHEST), (0.95, 0.0, BELLY), (0.4, 0.15, LEGS[1]), (0.4, -0.15, LEGS[0]), (1.2, 0.27, ARMS[1]), (1.2, -0.27, ARMS[0])] {
            let mut b = two(0.0);
            let lost = shot(&mut b, up, aside);
            assert!((0..7).all(|k| (lost[k] > 0.0) == (k == part || part == HEAD && !b.fighters[1].alive && k == HEAD)), "{up} {aside}: {lost:?}");
        }
        // From the side it is the arm on that side.
        let mut b = two(std::f32::consts::FRAC_PI_2);
        let lost = shot(&mut b, 1.2, 0.0);
        assert!(lost[ARMS[0]] + lost[ARMS[1]] > 30.0 && lost[CHEST] == 0.0, "{lost:?}");
        assert_eq!(FULL.iter().sum::<f32>(), 440.0);
    }

    #[test]
    fn head_and_chest_are_deadly_and_a_dead_limb_hands_on_what_it_gets() {
        let mut b = two(0.0);
        shot(&mut b, 1.7, 0.0);
        assert!(!b.fighters[1].alive, "a bare head");
        let mut b = two(0.0);
        shot(&mut b, 1.25, 0.0);
        shot(&mut b, 1.25, 0.0);
        assert!(b.fighters[1].alive && b.fighters[1].health > 70.0);
        shot(&mut b, 1.25, 0.0);
        assert!(!b.fighters[1].alive, "the third in the chest");
        // Legs alone do not kill at once: what is over goes to the others, seven tenths of it.
        let mut body = Body::default();
        assert!(!body.loses(LEGS[0], 65.0, true) && body.sum() == 440.0 - 65.0);
        body.loses(LEGS[0], 40.0, true);
        assert!((body.sum() - (375.0 - 28.0)).abs() < 0.01 && body.limbs[CHEST].hp < 85.0, "{}", body.sum());
        let mut body = Body::default();
        body.loses(ARMS[0], 100.0, true);
        assert!((body.sum() - (380.0 - 40.0 * 0.49)).abs() < 0.01);
    }

    #[test]
    fn blood_runs_as_fast_as_published_and_does_not_kill_by_the_head_alone() {
        let mut b = two(-10.0);
        mine(&mut b).limbs[HEAD].bleeds = 2;
        mine(&mut b).limbs[LEGS[0]].bleeds = 1;
        waits(&mut b, 60 * 30);
        let l = mine(&mut b).limbs;
        assert!((35.0 - l[HEAD].hp - 60.0 * 1.53 / 4.0).abs() < 0.2 && (65.0 - l[LEGS[0]].hp - 60.0 * 1.36 / 6.0).abs() < 0.2, "{l:?}");
        waits(&mut b, 40 * 30);
        assert!(mine(&mut b).limbs[HEAD].hp == 0.0 && b.player().alive, "91.5 s");
        assert!(b.player().health < 90.0, "all other rules are told");
        b.hurt(0, 1, 2.0);
        assert!(!b.player().alive, "the next wound");
    }

    #[test]
    fn every_wound_has_what_answers_it_and_that_takes_its_time() {
        let cases: [(u8, fn(&mut Body), fn(&Body) -> bool, u32, u8); 7] = [
            (cure(Cure::Tourniquet), |b| b.limbs[5].bleeds = 2, |b| b.limbs[5].bleeds == 0, 90, 0),
            (wares::DRESSING, |b| b.limbs[3].bleeds = 1, |b| b.limbs[3].bleeds == 0, 60, 0),
            (cure(Cure::Splint), |b| b.limbs[6].broken = true, |b| !b.limbs[6].broken, 90, 0),
            (cure(Cure::Surgery), |b| b.limbs[4].hp = 0.0, |b| b.limbs[4].hp == 1.0 && b.limbs[4].most < 40.0, 480, 0),
            (MEDKIT, |b| b.limbs[5].bleeds = 2, |b| b.limbs[5].bleeds == 0, 90, 30),
            (MEDKIT, |b| b.limbs[5].bleeds = 1, |b| b.limbs[5].bleeds == 0, 90, 90),
            (MEDKIT, |b| b.limbs[1].hp = 20.0, |b| b.limbs[1].hp == 70.0, 90, 84),
        ];
        for (ware, wounds, whole, steps, left) in cases {
            let name = of(ware).name;
            let mut b = two(-10.0);
            b.raid.as_mut().unwrap().bag.all.clear();
            b.fighters[0].medkits = u32::from(ware == MEDKIT);
            wounds(mine(&mut b));
            // Nothing for it: the key does nothing.
            b.fighters[0].medkits = 0;
            b.act_unseen(&[StepInput::hold(&["7"], 1), StepInput::wait(1)]).unwrap();
            assert!(mine(&mut b).cure.is_none(), "{name}");
            b.fighters[0].medkits = u32::from(ware == MEDKIT);
            b.raid.as_mut().unwrap().bag.takes(ware, true, 0.0);
            // A step breaks it off, and nothing is used up.
            b.act_unseen(&[StepInput::hold(&["7"], 1), StepInput::wait(20), StepInput::hold(&["w"], 1), StepInput::wait(steps)]).unwrap_or_else(|_| b.act_unseen(&[StepInput::hold(&["7"], 1), StepInput::wait(20), StepInput::hold(&["w"], 1), StepInput::wait(200)]).unwrap());
            assert!(!whole(mine(&mut b)) && b.raid.as_ref().unwrap().bag.count(ware) == 1, "{name}");
            b.act_unseen(&[StepInput::hold(&["7"], 1)]).unwrap();
            waits(&mut b, steps - 3);
            assert!(!whole(mine(&mut b)), "{name}: too soon");
            waits(&mut b, 4);
            assert!(whole(mine(&mut b)), "{name}: {:?}", mine(&mut b).limbs);
            let bag = &b.raid.as_ref().unwrap().bag;
            assert_eq!(bag.all.iter().map(|p| p.left).sum::<u8>(), left, "{name}");
        }
        // The kit is spent after two that bled much would need it, and then he has none.
        let mut b = two(-10.0);
        mine(&mut b).limbs[5].bleeds = 2;
        b.act_unseen(&[StepInput::hold(&["7"], 1), StepInput::wait(95)]).unwrap();
        mine(&mut b).limbs[5].bleeds = 2;
        b.act_unseen(&[StepInput::hold(&["7"], 1), StepInput::wait(95)]).unwrap();
        assert!(b.player().medkits == 0 && b.raid.as_ref().unwrap().bag.count(MEDKIT) == 0);
    }

    #[test]
    fn what_is_hurt_slows_unsettles_and_takes_the_breath() {
        let mut b = two(-10.0);
        // Each time from the same place, and the way on which the least stands.
        let from = [b.player().x, b.player().y, b.player().z];
        let free = |b: &Battle, yaw: f32| [0.5, 1.2].map(|up| b.first_solid([from[0], from[1] + up, from[2]], [yaw.sin(), 0.0, yaw.cos()], 40.0)).into_iter().fold(40.0, f32::min);
        let yaw = (0..32).map(|k| k as f32 * std::f32::consts::TAU / 32.0).max_by(|p, q| free(&b, *p).total_cmp(&free(&b, *q))).unwrap();
        assert!(free(&b, yaw) > 15.0, "no room to run in: {}", free(&b, yaw));
        let goes = |b: &mut Battle, keys: &[&str]| { // Once he is under way.
            let f = &mut b.fighters[0];
            (f.x, f.y, f.z, f.yaw) = (from[0], from[1], from[2], yaw);
            f.stays_put();
            b.act_unseen(&[StepInput::hold(keys, 45)]).unwrap(); let was = b.truth().walked_m; b.act_unseen(&[StepInput::hold(keys, 20)]).unwrap(); b.truth().walked_m - was };
        let (walk, run) = (goes(&mut b, &["w"]), goes(&mut b, &["w", "LeftShift"]));
        assert!(run > walk * 1.2 && b.has_breath(0) && b.wounds_stray(0) == 1.0 && b.wounds_load(0) == 1.0);
        mine(&mut b).limbs[LEGS[0]].broken = true;
        let (lame, hops) = (goes(&mut b, &["w"]), goes(&mut b, &["w", "LeftShift"]));
        assert!(lame < walk * 0.62 && hops < lame * 1.05, "{walk} {lame} {hops}");
        assert!(!b.has_breath(0) && (b.wounds_stray(0) - PAIN_STRAYS).abs() < 1e-5);
        // A painkiller: it still limps, but less, and the hands are calm.
        b.raid.as_mut().unwrap().bag.takes(cure(Cure::Painkillers), true, 0.0);
        mine(&mut b).cure = Some(Treat { ware: cure(Cure::Painkillers), limb: 0, steps: 90 });
        b.is_treated(0);
        assert!(b.has_breath(0) && b.wounds_stray(0) == 1.0);
        let stilled = goes(&mut b, &["w"]);
        assert!(stilled > lame * 1.2 && stilled < walk * 0.9, "{lame} {stilled} {walk}");
        let mut b = two(-10.0);
        mine(&mut b).limbs[ARMS[0]].hp = 0.0;
        assert!((b.wounds_stray(0) - ARM_STRAYS).abs() < 1e-5);
        b.fighters[0].mag = 3;
        b.act_unseen(&[StepInput::hold(&["r"], 1)]).unwrap();
        let slow = b.player().reload_left;
        let mut c = two(-10.0);
        c.fighters[0].mag = 3;
        c.act_unseen(&[StepInput::hold(&["r"], 1)]).unwrap();
        assert!(slow as f32 > c.player().reload_left as f32 * 1.3);
        mine(&mut c).limbs[CHEST].hp = 30.0;
        c.act_unseen(&[StepInput::wait(1)]).unwrap();
        assert!(!c.has_breath(0) && c.player().arms.legs < 0.6);
    }

    #[test]
    fn a_fall_breaks_a_leg_and_a_blast_hurts_all_of_him() {
        let mut b = two(-10.0);
        // From the catwalk through the hall into the passage below.
        let well = b.raid.as_ref().unwrap().stage.plan.rooms[0].1.middle();
        let f = &mut b.fighters[0];
        (f.x, f.y, f.z) = (well[0], well[1] + 1.0, well[2]);
        f.falls = 13.0;
        b.act_unseen(&[StepInput::wait(20)]).unwrap();
        let l = mine(&mut b).limbs;
        assert!(LEGS.iter().any(|k| l[*k].broken) && l[HEAD].hp == 35.0 && l[LEGS[0]].hp < 65.0 && b.player().health < 100.0, "{l:?}");
        let mut b = two(-10.0);
        b.hurt(0, 1, 40.0);
        let l = mine(&mut b).limbs;
        assert!(b.player().alive && (0..7).all(|k| l[k].hp < FULL[k] * 0.6) && (b.player().health - 54.0).abs() < 1.0, "{l:?}");
    }

    #[test]
    fn hunger_and_thirst_come_slowly_and_hurt_late() {
        let mut b = two(-10.0);
        let begins = mine(&mut b).meters;
        waits(&mut b, 60 * 30);
        let m = mine(&mut b).meters;
        assert!((begins[0] - m[0] - A_MINUTE[0]).abs() < 0.1 && (begins[1] - m[1] - A_MINUTE[1]).abs() < 0.1);
        assert!(begins.iter().zip(A_MINUTE).all(|(b, a)| b - 7.0 * a > 10.0), "one raid empties neither");
        mine(&mut b).meters = [80.0, 0.0];
        waits(&mut b, 48 * 30);
        assert_eq!(b.player().health, 100.0);
        waits(&mut b, 20 * 30);
        let health = b.player().health;
        assert!(health < 99.0 && health > 96.0 && b.wounds_stray(0) > 1.1, "{health}");
        let water = WARES.iter().position(|w| w.sort == Sort::Meal { food: 0, drink: 60 }).unwrap() as u8;
        b.raid.as_mut().unwrap().bag.takes(water, true, 0.0);
        b.raid.as_mut().unwrap().bag.all.retain(|p| p.ware == water);
        b.fighters[0].medkits = 0;
        b.act_unseen(&[StepInput::hold(&["7"], 1), StepInput::wait(122)]).unwrap();
        assert!(mine(&mut b).meters[1] > 59.0 && b.raid.as_ref().unwrap().bag.all.is_empty());
    }

    #[test]
    fn every_other_match_keeps_its_one_health() {
        let mut b = Battle::new(3, BattleConfig { bots: 1, size_m: 400.0, like: false, ..BattleConfig::official_close() });
        b.hurt(0, 1, 30.0);
        assert!((b.player().health - 70.0).abs() < 1e-4 && b.wounds_stray(0) == 1.0 && b.wounds_load(0) == 1.0 && b.wounds_slow(0, 6.0) == 6.0);
    }
}
