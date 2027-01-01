//! Who else is in the works of a raid. Four who keep to their part, each as strong as it falls out, and some of them want no quarrel: they fire only when
//! somebody fires at one of them, and then all of them remember it. And later the boss comes in by a gate, better armed and armoured than anybody, with one
//! or two who stay with him; he goes everywhere, and wherever he hears something.
//!
//! On the island they are the same people: of all who are there some want no quarrel, and the boss and his hold the largest house until the zone takes it.

use sandbox_world::rng::Rng;
use serde::Serialize;

use super::armour::Kit;
use super::body::Body;
use super::foundry::{Area, GROUND};
use super::kit::{Piece, COMPENSATOR, LAMP, LONGER, MAGAZINE, MUZZLE, RAIL};
use super::raid::Lies;
use super::rounds::{HARD, PLAIN, SOFT};
use super::wares::{self, Use};
use super::world::{Battle, LootKind};
use super::{Level, SoundKind, STEPS_PER_S};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Player,
    /// Keeps to this part of the works.
    Part(usize),
    Boss,
    /// Stays with him.
    Mate,
}

#[derive(Clone, Debug, Default)]
pub struct Crew {
    pub roles: Vec<Role>,
    /// Who wanted no quarrel when it began.
    pub calm: Vec<bool>,
    /// One of them was shot at.
    pub wronged: bool,
    /// The step at which the boss comes, until he has.
    pub comes: Option<u64>,
    /// What he had with him has fallen to the ground.
    paid: bool,
    /// On the island: the house he holds.
    pub home: Option<usize>,
}

/// Beside the player: the four, the boss and at most two with him.
pub const OTHERS: u32 = 7;
/// Seconds after which the boss comes, at least and at most. Assumed, as is all of this.
const COMES_S: (u32, u32) = (120, 200);
/// The parts of his body hold so much more than those of others.
pub(super) const TOUGH: f32 = 1.4;
/// So near those who are with him keep.
const STAYS_M: f32 = 6.0;
/// Of a hundred of the four so many want no quarrel, so many are weak, and so many of middling strength; the rest are good.
const CALM: f32 = 0.30;
const WEAK: f32 = 0.45;
const MIDDLING: f32 = 0.20;

/// On the island: of a hundred so many want no quarrel. It is a place where most came to fight. Assumed.
const CALM_THERE: f32 = 0.12;
/// With fewer others than that there is no boss.
const ENOUGH: usize = 12;
/// The band of his people, so that they know each other and others them: of a colour that is hardly ever taken for another (armband.rs).
pub(super) const HIS_SIDE: u8 = 4;
/// So far about the house they go.
const ABOUT_M: f32 = 6.0;

impl Crew {
    /// A player sits down where one of the others was.
    pub(super) fn now_plays(&mut self, k: usize) {
        if let Some(r) = self.roles.get_mut(k) { *r = Role::Player }
        if let Some(c) = self.calm.get_mut(k) { *c = false }
    }
}

impl Battle {
    /// Who the others on the island are: see above. Everybody else there finds his gun as ever.
    pub(super) fn musters_the_island(&mut self, dice: &mut Rng) -> (Crew, Vec<u8>) {
        let n = self.fighters.len();
        let mut crew = Crew { roles: vec![Role::Part(0); n], calm: vec![false; n], paid: true, ..Crew::default() };
        crew.roles[0] = Role::Player;
        let mut kinds = vec![PLAIN; n];
        for i in self.players()..n {
            // Among so few, as in a drill, everybody is there to fight.
            crew.calm[i] = dice.next_f32() < CALM_THERE && n > ENOUGH;
            self.fighters[i].mind.peaceful |= crew.calm[i];
        }
        if n <= ENOUGH || super::survivor::on_trial("no-boss") {
            return (crew, kinds);
        }
        // Where the first zone will be: else they would have to leave before anybody comes.
        let size = |h: &super::rooms::House| h.storeys as f32 * (h.hi[0] - h.lo[0]) * (h.hi[1] - h.lo[1]);
        let middle = |h: &super::rooms::House| ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
        let there = (0..self.houses.len()).filter(|h| { let (x, z) = middle(&self.houses[*h]); self.next_zone.outside(x, z) == 0.0 && self.houses[*h].openings.iter().any(|o| !o.window) });
        let Some(home) = there.max_by(|a, b| size(&self.houses[*a]).total_cmp(&size(&self.houses[*b]))) else { return (crew, kinds) };
        let h = self.houses[home].clone();
        for k in 0..2 + dice.below(2) as usize {
            let i = n - 1 - k;
            let place = (0..60).map(|_| [dice.range_f32(h.lo[0] + 0.8, h.hi[0] - 0.8), h.floor + 0.02, dice.range_f32(h.lo[1] + 0.8, h.hi[1] - 0.8)]).find(|p| self.room_for(*p));
            let Some(at) = place else { continue };
            let (role, gun, helmet, vest, kind, level) = if k == 0 { (Role::Boss, 1, 3, 3, HARD, Level::High) } else { (Role::Mate, 0, 1, 2, PLAIN, Level::Middle) };
            (crew.roles[i], crew.calm[i], kinds[i]) = (role, false, kind);
            let parts = self.config.begins_with(gun).with(RAIL, LAMP);
            let parts = if k == 0 { parts.with(MUZZLE, COMPENSATOR).with(MAGAZINE, LONGER) } else { parts };
            let f = &mut self.fighters[i];
            (f.x, f.y, f.z, f.goal, f.goal_y, f.side) = (at[0], at[1], at[2], (at[0], at[2]), at[1], HIS_SIDE);
            f.stays_put();
            f.mind.level = level;
            f.mind.habits = level.habits();
            f.mind.peaceful = false;
            f.takes_in_hand(Piece { gun, mag: parts.holds(gun), parts });
            (f.spare, f.medkits, f.grenades) = (90, 2, if k == 0 { 2 } else { 0 });
            for (kind, level) in [(LootKind::Helmet, helmet), (LootKind::Vest, vest)] {
                f.puts(kind, Some(Kit::new(kind, level)));
            }
            crew.home = Some(home);
        }
        (crew, kinds)
    }

    /// Where one of the boss's people goes on the island: about their house, until it will lie outside.
    pub(super) fn holds_the_house(&mut self, i: usize) -> Option<[f32; 3]> {
        let crew = &self.raid.as_ref().filter(|_| !self.in_works())?.crew;
        let home = crew.home.filter(|_| matches!(crew.roles.get(i), Some(Role::Boss | Role::Mate)))?;
        let h = self.houses[home].clone();
        let (x, z) = ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
        if self.next_zone.outside(x, z) > 0.0 {
            return None;
        }
        (0..20).find_map(|_| {
            let p = (self.rng.range_f32(h.lo[0] - ABOUT_M, h.hi[0] + ABOUT_M), self.rng.range_f32(h.lo[1] - ABOUT_M, h.hi[1] + ABOUT_M));
            let inside = p.0 > h.lo[0] + 0.6 && p.0 < h.hi[0] - 0.6 && p.1 > h.lo[1] + 0.6 && p.1 < h.hi[1] - 0.6;
            let y = if inside { h.floor + 0.02 } else { self.land.surface(p.0, p.1) };
            self.room_for([p.0, y, p.1]).then_some([p.0, y, p.1])
        })
    }

    /// Who wants no quarrel leaves helmets and vests where they are: by that he is known.
    pub(super) fn is_known_as_calm(&self, i: usize) -> bool {
        !self.in_works() && self.raid.as_ref().is_some_and(|r| r.crew.calm.get(i) == Some(&true))
    }

    /// Says of each of the others who he is, and gives him what he has. `weak`: all four are the weak ones of before, and nobody comes.
    pub(super) fn musters(&mut self, dice: &mut Rng, weak: bool, boss: bool) -> (Crew, Vec<u8>) {
        let mut crew = Crew { roles: vec![Role::Player], calm: vec![false], ..Crew::default() };
        let mut kinds = vec![PLAIN; self.fighters.len()];
        let mates = 1 + dice.below(2) as usize;
        for i in 1..self.fighters.len() {
            let role = if i <= 4 { Role::Part(i - 1) } else if i == 5 { Role::Boss } else { Role::Mate };
            let (d, e) = (dice.next_f32(), dice.next_f32());
            let calm = !weak && role != Role::Boss && role != Role::Mate && d < CALM;
            let level = match role {
                Role::Boss => Level::High,
                Role::Mate => Level::Middle,
                _ if weak || d < CALM + WEAK => Level::Low,
                _ if d < CALM + WEAK + MIDDLING => Level::Middle,
                _ => Level::High,
            };
            // The gun, and the levels of helmet and vest. Who wants no quarrel wears neither: by that he is known.
            let (gun, helmet, vest, kind) = match (role, level) {
                (Role::Boss, _) => (1, 3, 3, HARD),
                (Role::Mate, _) => (0, 1, 2, PLAIN),
                (_, _) if calm || weak => (2, 0, 0, PLAIN),
                (_, Level::Low) => (2, 0, u8::from(e < 0.5), if e < 0.3 { SOFT } else { PLAIN }),
                (_, Level::Middle) => (u8::from(e < 0.4), 1, 1 + u8::from(e < 0.6), PLAIN),
                _ => (0, 2, 2, if e < 0.5 { HARD } else { PLAIN }),
            };
            kinds[i] = kind;
            let parts = self.config.begins_with(gun).with(RAIL, LAMP);
            let parts = if role == Role::Boss { parts.with(MUZZLE, COMPENSATOR).with(MAGAZINE, LONGER) } else { parts };
            let f = &mut self.fighters[i];
            f.mind.level = level;
            f.mind.habits = level.habits();
            f.mind.peaceful = calm;
            f.takes_in_hand(Piece { gun, mag: parts.holds(gun), parts });
            (f.spare, f.medkits, f.grenades) = (60, u32::from(level != Level::Low), if role == Role::Boss { 2 } else { 0 });
            for (kind, level) in [(LootKind::Helmet, helmet), (LootKind::Vest, vest)] {
                f.puts(kind, (level > 0).then(|| Kit::new(kind, level)));
            }
            if matches!(role, Role::Boss | Role::Mate) {
                // Not there yet.
                f.alive = false;
                if boss && !weak && i <= 5 + mates {
                    crew.comes = crew.comes.or(Some(u64::from((COMES_S.0 + dice.below(COMES_S.1 - COMES_S.0)) * STEPS_PER_S)));
                }
            }
            crew.roles.push(role);
            crew.calm.push(calm);
        }
        // Of three places for him and his the last may stay empty.
        crew.roles.truncate(self.fighters.len().min(6 + mates));
        (crew, kinds)
    }

    /// The player hurt somebody, with a round, a blast or a door. In a raid who was hurt knows it at once, and if he had wanted no quarrel all of them do.
    pub(super) fn is_wronged(&mut self, j: usize, by: usize) {
        if by != self.seat() || j == by || !self.in_works() {
            return;
        }
        self.fighters[j].mind.hit_at = Some(self.step);
        let crew = &mut self.raid.as_mut().expect("a raid").crew;
        crew.wronged |= crew.calm.get(j) == Some(&true);
    }

    /// Where somebody goes about.
    pub(super) fn area_of(&self, i: usize) -> Area {
        let r = self.raid.as_ref().expect("a raid");
        match r.crew.roles.get(i) {
            Some(Role::Part(k)) => r.stage.plan.parts[*k % r.stage.plan.parts.len()],
            _ => { let whole = r.stage.plan.houses.last().expect("the works"); Area { lo: whole.lo, hi: whole.hi, y: GROUND } }
        }
    }

    /// Whom somebody stays with, if he is too far from him.
    pub(super) fn follows(&self, i: usize) -> Option<[f32; 3]> {
        let crew = &self.raid.as_ref()?.crew;
        let boss = crew.roles.iter().position(|r| *r == Role::Boss).filter(|_| crew.roles.get(i) == Some(&Role::Mate))?;
        let (b, f) = (&self.fighters[boss], &self.fighters[i]);
        (b.alive && (b.x - f.x).hypot(b.z - f.z) > STAYS_M).then_some([b.x, b.y, b.z])
    }

    /// One step of those things: the boss comes when it is time, who was shot at tells the others, and what the boss had lies where he fell.
    pub(super) fn crew_goes_on(&mut self) {
        let Some(crew) = self.raid.as_ref().map(|r| r.crew.clone()).filter(|c| c.roles.len() > 1) else { return };
        if crew.comes.is_some_and(|at| self.step >= at) {
            self.boss_comes(&crew);
        }
        let seat = self.seat();
        if crew.wronged {
            self.fighters.iter_mut().for_each(|f| f.mind.peaceful = false);
        }
        let Some(boss) = crew.roles.iter().position(|r| *r == Role::Boss).filter(|b| !crew.paid && *b != seat && self.fighters[*b].fell.is_some()) else { return };
        let (x, y, z) = { let f = &self.fighters[boss]; (f.x, f.y, f.z) };
        let mut dice = Rng::new(self.seed ^ 0x626f_7373);
        for k in 0..3 {
            let (a, ware) = (k as f32 * 2.1, Use::Strongroom.deals(&mut dice));
            let (px, pz) = (x + 0.6 * a.sin(), z + 0.6 * a.cos());
            let at = if self.room_for([px, y, pz]) { [px, self.lies_at(px, pz, y + 0.1), pz] } else { [x, y, z] };
            self.raid.as_mut().expect("a raid").lying.push(Lies { ware, at, found: true, left: wares::whole(ware), taken: false });
        }
        self.raid.as_mut().expect("a raid").crew.paid = true;
    }

    /// He and his come in by the gate that is farthest from the player and out of his sight. The gate is heard.
    fn boss_comes(&mut self, crew: &Crew) {
        let me = self.player();
        let eye = me.eye();
        let r = self.raid.as_ref().expect("a raid");
        let mut gates: Vec<[f32; 3]> = r.stage.plan.exits.iter().map(|e| e.area.middle()).collect();
        gates.sort_by(|a, b| (b[0] - me.x).hypot(b[2] - me.z).total_cmp(&(a[0] - me.x).hypot(a[2] - me.z)));
        let gate = gates.iter().copied().find(|g| self.blocked(eye, [g[0], g[1] + 1.2, g[2]])).unwrap_or(gates[0]);
        let near = |p: &[f32; 3]| (p[0] - gate[0]).hypot(p[2] - gate[2]);
        let mut places: Vec<[f32; 3]> = r.stage.ways.places.iter().filter(|p| p[1] == gate[1] && near(p) < 2.5).copied().collect();
        places.sort_by(|a, b| near(a).total_cmp(&near(b)));
        let step = places.len().max(3) / 3;
        for (k, i) in (1..crew.roles.len()).filter(|i| matches!(crew.roles[*i], Role::Boss | Role::Mate)).enumerate() {
            let at = places.get(k * step).copied().unwrap_or(gate);
            let f = &mut self.fighters[i];
            (f.x, f.y, f.z, f.alive, f.health, f.goal, f.goal_y) = (at[0], at[1], at[2], true, 100.0, (at[0], at[2]), at[1]);
            f.stays_put();
            let tough = if crew.roles[i] == Role::Boss { TOUGH } else { 1.0 };
            if let Some(b) = self.raid.as_mut().expect("a raid").bodies.get_mut(i) {
                *b = Body::default();
                b.limbs.iter_mut().for_each(|l| (l.hp, l.most) = (l.hp * tough, l.most * tough));
            }
        }
        self.sound(SoundKind::Kick, usize::MAX, [gate[0], gate[1] + 1.0, gate[2]]);
        self.raid.as_mut().expect("a raid").crew.comes = None;
    }

    /// Whether somebody of the others fires at the player if he sees him, as things stand.
    pub fn means_harm(&self, i: usize) -> bool {
        self.is_foe(self.seat(), i) && !self.fighters[i].mind.peaceful
    }

    /// How many the player felled who had wanted no quarrel, and whether the boss is one of the fallen.
    pub fn felled_calm(&self) -> u32 {
        self.raid.as_ref().map_or(0, |r| (1..self.fighters.len()).filter(|i| r.crew.calm.get(*i) == Some(&true) && self.fighters[*i].fell.is_some()).count() as u32)
    }

    /// The boss or one of his is in the works and lives.
    pub fn boss_is_there(&self) -> bool {
        self.raid.as_ref().is_some_and(|r| r.crew.roles.iter().zip(&self.fighters).any(|(r, f)| matches!(r, Role::Boss | Role::Mate) && f.alive))
    }

    pub fn boss_fell(&self) -> bool {
        self.raid.as_ref().is_some_and(|r| r.crew.roles.iter().position(|r| *r == Role::Boss).is_some_and(|b| self.fighters[b].fell.is_some()))
    }

    /// Everybody of the roster of [`wares`] that is worth something, for whoever counts what lies about.
    pub fn worth_lying(&self) -> u32 {
        self.raid.as_ref().map_or(0, |r| r.lying.iter().filter(|l| !l.taken).map(|l| wares::of(l.ware).worth).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BattleConfig, StepInput};
    use super::*;

    fn raid(seed: u64) -> Battle {
        let mut b = Battle::new(seed, BattleConfig::raid(0.0));
        b.third = false;
        b
    }

    /// The player lies in the passage, where nobody has to go.
    fn hides(b: &mut Battle) {
        let mid = b.raid.as_ref().unwrap().stage.plan.rooms[0].1.middle();
        let f = &mut b.fighters[0];
        (f.x, f.y, f.z) = (mid[0], mid[1], mid[2]);
        f.stays_put();
    }

    fn crew(b: &Battle) -> &Crew {
        &b.raid.as_ref().unwrap().crew
    }

    fn seconds(b: &mut Battle, s: u32) {
        (0..s).for_each(|_| { b.act_unseen(&[StepInput::wait(30)]).unwrap(); });
    }

    #[test]
    fn the_four_are_of_several_strengths_and_who_wants_no_quarrel_can_be_told() {
        let mut count = std::collections::HashMap::new();
        let mut calm = 0;
        for seed in 0..60 {
            let b = raid(seed);
            for i in 1..5 {
                let f = &b.fighters[i];
                *count.entry(format!("{:?}", f.mind.level)).or_insert(0) += 1;
                calm += u32::from(f.mind.peaceful);
                assert!(!f.mind.peaceful || !f.vest && !f.helmet && !b.means_harm(i));
                assert!(f.mind.level != Level::High || f.vest && f.helmet);
            }
        }
        assert!(count["Low"] > 140 && count["Middle"] > 28 && count["High"] > 3 && (50..95).contains(&calm), "{count:?}, calm {calm}");
    }

    #[test]
    fn the_boss_comes_later_by_a_far_gate_with_his_mates_and_they_stay_together() {
        let mut together = 0;
        for seed in 0..5 {
            let mut b = raid(seed);
            hides(&mut b);
            // The four are not asked here.
            (1..5).for_each(|i| b.fighters[i].alive = false);
            let at = crew(&b).comes.expect("he comes");
            assert!((120..=200).contains(&(at / 30)) && !b.fighters[5].alive);
            while b.step + 1 < at {
                b.act_unseen(&[StepInput::wait(((at - 1 - b.step) as u32).min(300))]).unwrap();
            }
            assert!(b.alive() == 1);
            b.act_unseen(&[StepInput::wait(2)]).unwrap();
            let (boss, me) = (b.fighters[5].clone(), b.player().clone());
            assert!(boss.alive && b.fighters[6].alive && boss.worn.vest == 3 && boss.worn.helmet == 3 && boss.kit.parts.holds(1) == 40);
            assert!(b.raid.as_ref().unwrap().bodies[5].sum() > 600.0 && b.blocked(me.eye(), boss.chest()));
            // Of the gates he cannot see from here it is the farthest.
            let exits = &b.raid.as_ref().unwrap().stage.plan.exits;
            let far = |p: [f32; 3]| (p[0] - me.x).hypot(p[2] - me.z);
            let gate = exits.iter().position(|e| e.area.holds([boss.x, boss.y, boss.z])).expect("a gate");
            let most = exits.iter().map(|e| e.area.middle()).filter(|g| b.blocked(me.eye(), [g[0], g[1] + 1.2, g[2]])).map(far).fold(0.0, f32::max);
            assert_eq!(far(exits[gate].area.middle()), most, "seed {seed}");
            let (mut went, mut was) = (0.0, (boss.x, boss.z));
            for _ in 0..60 {
                seconds(&mut b, 1);
                let (p, q) = (&b.fighters[5], &b.fighters[6]);
                went += (p.x - was.0).hypot(p.z - was.1);
                was = (p.x, p.z);
                together += u32::from((p.x - q.x).hypot(p.z - q.z) < 12.0);
            }
            assert!(went > 40.0, "seed {seed}: he goes about: {went}");
        }
        assert!(together > 5 * 60 * 3 / 4, "{together}");
    }

    #[test]
    fn what_the_boss_had_lies_where_he_fell() {
        let mut b = raid(3);
        hides(&mut b);
        b.raid.as_mut().unwrap().crew.comes = Some(5);
        b.act_unseen(&[StepInput::wait(6)]).unwrap();
        let before = b.worth_lying();
        b.hurt(5, 0, 500.0);
        b.act_unseen(&[StepInput::wait(3)]).unwrap();
        assert!(b.boss_fell() && b.worth_lying() > before + 300, "{} after {before}", b.worth_lying());
        let after = b.worth_lying();
        b.act_unseen(&[StepInput::wait(30)]).unwrap();
        assert_eq!(b.worth_lying(), after, "once");
    }

    #[test]
    fn who_wants_no_quarrel_fires_at_nobody_till_one_of_them_is_shot_at() {
        let mut b = raid(1);
        b.raid.as_mut().unwrap().crew.comes = None;
        // Two of them, one before the player and one elsewhere; no others.
        for i in 1..b.fighters.len() {
            b.fighters[i].alive = i < 3;
            b.fighters[i].mind.peaceful = i < 3;
            b.raid.as_mut().unwrap().crew.calm.resize(8, false);
            b.raid.as_mut().unwrap().crew.calm[i] = i < 3;
        }
        let part = b.raid.as_ref().unwrap().stage.plan.parts[0];
        let there: Vec<[f32; 3]> = b.raid.as_ref().unwrap().stage.ways.places.iter().filter(|p| part.holds(**p)).copied().collect();
        let at = there[there.len() / 2];
        let f = &mut b.fighters[0];
        (f.x, f.y, f.z) = (at[0], at[1], at[2]);
        f.stays_put();
        for _ in 0..40 {
            seconds(&mut b, 1);
            assert!(b.fighters[1..3].iter().all(|f| f.fired_at.is_none()));
        }
        assert!(b.player().health == 100.0 && !b.means_harm(1) && !b.means_harm(2));
        // A stray round of another of the crew is no quarrel with the player.
        b.is_wronged(2, 1);
        assert!(!crew(&b).wronged);
        // A grenade of his that hurts only one of them is.
        b.hurt(2, 0, 5.0);
        seconds(&mut b, 1);
        assert!(crew(&b).wronged && b.means_harm(1) && b.means_harm(2));
        (0..60).for_each(|_| if !b.over() { seconds(&mut b, 1) });
        assert!(!b.player().alive || b.fighters[1..3].iter().any(|f| f.fired_at.is_some()), "now they do");
    }
}
