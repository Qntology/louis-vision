//! A plain player of raids who is told the truth: where everything lies, where the four are if nothing stands between, and the ways. It shows that a raid can be
//! won and what it is worth, and is the measure for those who get only pictures and sounds. It presses the same keys as they do.

use super::raid::{ware_of, Stow, End, LASTS, LEAVES_S};
use super::rounds::{HARD, PLAIN, SOFT};
use super::wares::{of, Sort, Use, HELMET, STRONG_KEY, VEST};
use super::world::{turn_between, Battle, LootKind};
use super::{StepInput, MAX_DX, MAX_DY, RAD_PER_COUNT, STEPS_PER_S};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Goal {
    Thing(usize),
    /// A gun or a part, a helmet or a vest, by its number among those of every match.
    Find(usize),
    Armour(usize),
    Chest(usize),
    Out,
}

/// It comes to the gate so many seconds before it has to.
const SPARE_S: f32 = 25.0;
/// What it thinks is in something it has not searched, and that less a second is not worth staying for.
const HOPES: f32 = 210.0;
const WORTH_A_S: f32 = 3.0;
/// Farther off than this it leaves somebody alone.
const FIGHTS_M: f32 = 45.0;
/// Out of what it does in one act.
const ACT: u32 = 6;

#[derive(Clone)]
pub struct Runner {
    /// False: it goes straight for the gate and takes nothing. What a raid is worth is measured against that.
    pub searches: bool,
    goal: Option<Goal>,
    way: Vec<[f32; 3]>,
    decided: u64,
    /// What it could not come to.
    left: Vec<Goal>,
    was: [f32; 3],
    stuck: u32,
    /// Metres from every place to the nearest gate it can use, for the gates and the locked doors it was reckoned for; and to which it goes.
    to_gate: Vec<f32>,
    known: (Vec<usize>, Vec<u32>),
    gate: usize,
}

impl Default for Runner {
    fn default() -> Self {
        Runner { searches: true, goal: None, way: Vec::new(), decided: 0, left: Vec::new(), was: [0.0; 3], stuck: 0, to_gate: Vec::new(), known: Default::default(), gate: 0 }
    }
}

impl std::fmt::Debug for Runner {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:?}, {} steps to go, next {:?}, stuck {}", self.goal, self.way.len(), self.way.last(), self.stuck)
    }
}

fn counts(off: f32, most: i32) -> i32 {
    ((off / RAD_PER_COUNT).round() as i32).clamp(-most, most)
}

fn flat(a: [f32; 3], b: [f32; 3]) -> f32 {
    (a[0] - b[0]).hypot(a[2] - b[2])
}

fn press(key: &str) -> Vec<StepInput> {
    vec![StepInput::hold(&[key], 1), StepInput::wait(1)]
}

impl Runner {
    pub fn straight() -> Self {
        Runner { searches: false, ..Runner::default() }
    }

    /// What it does next.
    pub fn act(&mut self, b: &Battle) -> Vec<StepInput> {
        let me = b.player();
        let here = [me.x, me.y, me.z];
        if b.third {
            return press("v");
        }
        if let Some(act) = self.fights(b) {
            return act;
        }
        if me.heal_left > 0 || me.reload_left > 0 {
            return vec![StepInput::wait(ACT)];
        }
        if b.raid.as_ref().is_some_and(|r| if r.bodies.is_empty() { me.health < 65.0 && me.medkits > 0 } else { r.answers(b.seat()).is_some() }) {
            return press("7");
        }
        let raid = b.raid.as_ref().expect("it plays raids");
        // The hard ones first: whoever is worth fearing wears something.
        let loaded = raid.pouch.loaded[usize::from(me.kit.second)];
        let kinds = [HARD, PLAIN, SOFT].map(|k| b.code_of(k, me.gun));
        let best = kinds.into_iter().find(|k| b.rounds_of(*k) + if loaded == *k { me.mag } else { 0 } >= 15).unwrap_or(raid.pouch.chosen);
        // While the best is in the gun there is nothing to do till it runs low; then whatever there is comes next.
        let next = if best == loaded && b.rounds_of(best) == 0 { kinds.into_iter().find(|k| b.rounds_of(*k) > 0).unwrap_or(best) } else { best };
        if raid.pouch.chosen != next && b.rounds_of(next) > 0 {
            return press("b");
        }
        if (me.mag < 12 || loaded != best) && me.spare > 0 {
            return press("r");
        }
        if raid.search.is_some() {
            return vec![StepInput::wait(ACT)];
        }
        let done = match self.goal {
            None => true,
            Some(Goal::Thing(n)) => raid.lying[n].taken,
            Some(Goal::Find(n)) => b.lying[n].taken,
            Some(Goal::Armour(n)) => b.loot[n].taken,
            Some(Goal::Chest(n)) => raid.chests[n].searched,
            Some(Goal::Out) => false,
        };
        if done || self.goal != Some(Goal::Out) && b.step > self.decided + 90 {
            self.decides(b, here);
        }
        let goal = self.goal.expect("there is always the gate");
        if let Some(act) = self.is_there(b, goal, here) {
            return act;
        }
        self.goes(b, here)
    }

    fn fights(&mut self, b: &Battle) -> Option<Vec<StepInput>> {
        let me = b.player();
        let eye = me.eye();
        let seen = b.fighters.iter().enumerate().filter(|(i, _)| b.means_harm(*i)).map(|f| f.1).filter(|f| f.alive && flat([f.x, f.y, f.z], eye) < FIGHTS_M && !b.blocked(eye, f.chest()));
        let him = seen.min_by(|p, q| flat(p.eye(), eye).total_cmp(&flat(q.eye(), eye)))?;
        if !me.armed || me.mag == 0 && me.spare == 0 {
            return None;
        }
        let to = him.chest();
        let far = flat(to, eye).max(0.3);
        let off = turn_between(me.yaw, (to[0] - eye[0]).atan2(to[2] - eye[2]));
        let up = ((to[1] - eye[1]) / far).atan() - me.pitch;
        // The rifle stays at the shoulder while somebody is before it, and there the hand is half as fast.
        let turn = StepInput { dx: counts(off * 2.0, MAX_DX), dy: -counts(up * 2.0, MAX_DY), buttons: vec!["1".into()], ..StepInput::default() };
        if me.reload_left > 0 {
            return Some(vec![turn]);
        }
        if me.mag == 0 {
            return Some(vec![StepInput { keys: vec!["r".into()], ..turn }]);
        }
        let aims = off.abs() < 0.2 && up.abs() < 0.1;
        Some(if aims { vec![turn, StepInput { buttons: vec!["0".into(), "1".into()], repeat: super::Repeat(3), ..StepInput::default() }] } else { vec![turn] })
    }

    fn decides(&mut self, b: &Battle, here: [f32; 3]) {
        self.decided = b.step;
        let raid = b.raid.as_ref().expect("it plays raids");
        let ways = &raid.stage.ways;
        let locked = b.locked_for(true);
        // The gates it has what it takes for, and how far it is from everywhere to the nearest of them.
        let gates: Vec<usize> = (0..raid.stage.plan.exits.len()).filter(|g| raid.stage.plan.exits[*g].asks.is_none_or(|key| raid.bag.count(key) > 0)).collect();
        if self.known != (gates.clone(), locked.clone()) {
            let each: Vec<Vec<f32>> = gates.iter().filter_map(|g| ways.reach(raid.stage.plan.exits[*g].area.middle(), &locked)).collect();
            self.to_gate = (0..ways.places.len()).map(|n| each.iter().map(|r| r[n]).fold(f32::INFINITY, f32::min)).collect();
            self.known = (gates.clone(), locked.clone());
        }
        let before = self.goal;
        self.goal = Some(Goal::Out);
        let reach = ways.reach(here, &locked);
        if let Some(reach) = &reach {
            let far = |g: usize| ways.near(raid.stage.plan.exits[g].area.middle()).map_or(f32::INFINITY, |n| reach[n as usize]);
            self.gate = gates.into_iter().min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(0);
        }
        let gate = raid.stage.plan.exits[self.gate].area.middle();
        if let Some(reach) = reach.filter(|_| self.searches) {
            let pace = 4.0 * b.burden(b.seat());
            // With the boss in the works it stays only for what is at hand.
            let worth_a_s = if b.boss_is_there() && raid.bag.worth() > 800 { 60.0 } else { WORTH_A_S };
            let left = (LASTS.saturating_sub(b.step)) as f32 / STEPS_PER_S as f32 - LEAVES_S as f32 - SPARE_S;
            let worn = b.worn_kg();
            // What a key opens is worth more than the key.
            let needs = |ware: u8| raid.bag.count(ware) == 0 && raid.bodies.get(b.seat()).is_some_and(|b| b.treats(of(ware).sort).is_some());
            let opens = |ware: u8| if needs(ware) { 150.0 } else if raid.bag.count(ware) > 0 { 0.0 } else if ware == STRONG_KEY { 500.0 } else if of(ware).sort == Sort::Key { 60.0 } else { 0.0 };
            let gains = |ware: u8| raid.bag.leaves_for(ware, worn).map(|out| (of(ware).worth - out.iter().map(|n| of(raid.bag.all[*n].ware).worth).sum::<u32>()) as f32);
            let things = raid.lying.iter().enumerate().filter(|(_, l)| !l.taken).filter_map(|(n, l)| Some((Goal::Thing(n), l.at, gains(l.ware)? + opens(l.ware), 0.7)));
            // What others left: worth something in the bag, and what is better than his own he puts on.
            let has_room = |ware: u8| raid.bag.has_room(ware, worn).then(|| of(ware).worth as f32);
            let finds = b.lying.iter().enumerate().filter(|(_, l)| !l.taken).filter_map(|(n, l)| Some((Goal::Find(n), l.at, has_room(ware_of(&l.what)?)?, 0.7)));
            let armour = b.loot.iter().enumerate().filter(|(_, l)| !l.taken).filter_map(|(n, l)| {
                let first = if l.kind == LootKind::Helmet { HELMET } else { VEST };
                let kit = b.kit_of(l)?;
                Some((Goal::Armour(n), [l.x, l.y, l.z], has_room(first + kit.level.clamp(1, 3) - 1)? * kit.part(l.kind), 0.7))
            });
            let room = (raid.bag.free() as f32 / 6.0).min(1.0).max(0.35);
            let chests = raid.chests.iter().enumerate().filter(|(_, c)| !c.searched).map(|(n, c)| { let t = c.stand.chest.takes(); (Goal::Chest(n), c.stand.before, HOPES * room * if c.stand.room == Use::Strongroom { 2.0 } else { 1.0 }, (t.0 + 2 * t.1) as f32 / STEPS_PER_S as f32) });
            let best = things.chain(finds).chain(armour).chain(chests).filter(|c| !self.left.contains(&c.0)).filter_map(|(goal, at, gain, takes)| {
                let n = ways.near(at)? as usize;
                let (there, back) = (reach[n] / pace, self.to_gate[n] / pace);
                (there + takes + back < left).then(|| (goal, gain / (there + takes + 1.0)))
            }).max_by(|p, q| p.1.total_cmp(&q.1));
            if let Some((goal, _)) = best.filter(|g| g.1 > worth_a_s) {
                self.goal = Some(goal);
            }
        }
        if self.goal != before || self.way.is_empty() {
            let to = match self.goal { Some(Goal::Thing(n)) => raid.lying[n].at, Some(Goal::Find(n)) => b.lying[n].at, Some(Goal::Armour(n)) => [b.loot[n].x, b.loot[n].y, b.loot[n].z], Some(Goal::Chest(n)) => raid.chests[n].stand.before, _ => gate };
            self.way = ways.way(here, to, &locked).unwrap_or_default();
        }
    }

    /// What it does where it wanted to come to; nothing while it is not there.
    fn is_there(&mut self, b: &Battle, goal: Goal, here: [f32; 3]) -> Option<Vec<StepInput>> {
        let (raid, me) = (b.raid.as_ref().expect("it plays raids"), b.player());
        match goal {
            Goal::Out => Some(raid.stage.plan.exits[self.gate].area).is_some_and(|e| e.holds(here) && flat(e.middle(), here) < 1.5).then(|| vec![StepInput::wait(ACT)]),
            Goal::Find(_) | Goal::Armour(_) => {
                let to = if let Goal::Find(n) = goal { b.lying[n].at } else if let Goal::Armour(n) = goal { [b.loot[n].x, b.loot[n].y, b.loot[n].z] } else { here };
                if flat(to, here) > 1.0 || (to[1] - here[1]).abs() > 1.0 {
                    return None;
                }
                // Once: whatever the key did, it does not try the same again.
                self.left.push(goal);
                self.goal = None;
                Some(press("f"))
            }
            Goal::Thing(n) => {
                let l = raid.lying[n];
                if flat(l.at, here) > 1.3 || (l.at[1] - here[1]).abs() > 1.0 {
                    return None;
                }
                if raid.bag.has_room(l.ware, b.worn_kg()) {
                    // The key takes the nearest: not what it has just let go.
                    let nearest = b.ware_at_his_feet().and_then(|w| match w.stow { Stow::Lies(n) => Some(Goal::Thing(n)), _ => None });
                    if nearest == Some(goal) || nearest.is_some_and(|g| !self.left.contains(&g)) {
                        return Some(press("f"));
                    }
                    let off = turn_between(me.yaw, (l.at[0] - here[0]).atan2(l.at[2] - here[2]));
                    if flat(l.at, here) < 0.3 {
                        self.left.push(goal);
                        self.goal = None;
                    }
                    return Some(vec![StepInput { dx: counts(off, MAX_DX), ..StepInput::default() }, StepInput::hold(&["w"], 1)]);
                }
                // The poorest first, till there is room.
                let Some(out) = raid.bag.leaves_for(l.ware, b.worn_kg()).and_then(|out| out.first().copied()) else {
                    self.goal = None;
                    return Some(vec![StepInput::wait(1)]);
                };
                Some(if !raid.open {
                    press("Tab")
                } else if raid.chosen != out {
                    vec![StepInput { scroll: if raid.chosen > out { 1 } else { -1 }, ..StepInput::default() }]
                } else {
                    // It does not come back for that.
                    self.left.push(match of(raid.bag.all[out].ware).sort {
                        Sort::Gun(_) | Sort::Part { .. } => Goal::Find(b.lying.len()),
                        Sort::Armour { .. } => Goal::Armour(b.loot.len()),
                        _ => Goal::Thing(raid.lying.len()),
                    });
                    press("g")
                })
            }
            Goal::Chest(n) => {
                let s = raid.chests[n].stand;
                if flat(s.before, here) > 0.7 || (s.before[1] - here[1]).abs() > 1.0 {
                    return None;
                }
                let off = turn_between(me.yaw, (s.at[0] - here[0]).atan2(s.at[2] - here[2]));
                if off.abs() > 0.2 {
                    return Some(vec![StepInput { dx: counts(off, MAX_DX), ..StepInput::default() }]);
                }
                // Something that has room lies there too: the key takes that first.
                if b.chest_before() != Some(n) && b.ware_at_his_feet().is_none_or(|w| !w.room) {
                    self.left.push(goal);
                    self.goal = None;
                }
                Some(press("f"))
            }
        }
    }

    fn goes(&mut self, b: &Battle, here: [f32; 3]) -> Vec<StepInput> {
        let raid = b.raid.as_ref().expect("it plays raids");
        if raid.open {
            return press("Tab");
        }
        self.stuck = if flat(here, self.was) < 0.15 { self.stuck + 1 } else { 0 };
        self.was = here;
        let to = raid.stage.ways.next(&mut self.way, here);
        if self.stuck > 12 || to.is_none() {
            // It does not get there: another way, a step back, and at last something else.
            if self.stuck > 40 || to.is_none() {
                if let Some(goal) = self.goal.filter(|g| *g != Goal::Out) {
                    self.left.push(goal);
                }
                self.stuck = 0;
            }
            (self.goal, self.way) = (None, Vec::new());
            let back = ["s", "a", "d"][(b.step / 7 % 3) as usize];
            return vec![StepInput::hold(&[back], 8)];
        }
        let to = to.expect("asked above");
        let me = b.player();
        // A door that is shut on the way.
        if let Some(d) = b.door_before(b.seat()).filter(|d| b.is_shut(*d) && !b.doors[*d].opens) {
            let at = b.door(d).at;
            let (dx, dz) = (to[0] - here[0], to[2] - here[2]);
            let long = dx.hypot(dz).max(0.1);
            let on_it = (0..8).map(|k| k as f32 * 0.25).any(|m| flat(at, [here[0] + dx / long * m, 0.0, here[2] + dz / long * m]) < 0.55);
            if on_it {
                return vec![StepInput::hold(&["f"], 1), StepInput::wait(10)];
            }
        }
        let off = turn_between(me.yaw, (to[0] - here[0]).atan2(to[2] - here[2]));
        let turn = StepInput { dx: counts(off, MAX_DX), dy: counts(me.pitch, MAX_DY), ..StepInput::default() };
        if off.abs() > 0.6 {
            return vec![turn];
        }
        // Not past the next corner.
        let far = flat(to, here);
        let steps = ((far / 0.16) as u32).clamp(1, ACT);
        vec![StepInput { keys: vec!["w".into()], ..turn }, StepInput::hold(&["w"], steps)]
    }
}

/// Plays a raid to its end.
pub fn plays(b: &mut Battle, player: &mut Runner) -> Option<End> {
    while !b.over() {
        let act = player.act(b);
        b.act_unseen(&act).expect("a lawful act");
    }
    b.raid.as_ref().and_then(|r| r.end)
}

#[cfg(test)]
mod tests {
    use super::super::raid::BOTS;
    use super::super::BattleConfig;
    use super::*;
    use rayon::prelude::*;

    fn raids(bots: u32, many: u64, player: fn() -> Runner) -> Vec<(End, u32)> {
        (900..900 + many).into_par_iter().map(|seed| {
            let mut b = Battle::new(seed, BattleConfig { bots, ..BattleConfig::raid(0.0) });
            let end = plays(&mut b, &mut player()).expect("it comes to an end");
            (end, b.raid_truth().unwrap().carried_out)
        }).collect()
    }

    #[test]
    fn a_raid_can_be_won_and_searching_pays() {
        let ends = raids(BOTS, 60, Runner::default);
        let out = ends.iter().filter(|e| e.0 == End::Out).count();
        // About four of ten come out (140 seeds of the drill, 52 with the guns fitted by their class and 52 without): fewer than fourteen of sixty would be
        // another game. Of the first thirty alone 6 come out with them and 8 without: too few to say anything.
        println!("{out} of 60 come out, {} with more than 1500", ends.iter().filter(|e| e.1 > 1500).count());
        assert!(out >= 14 && ends.iter().filter(|e| e.1 > 1500).count() >= 10, "{ends:?}");
        // Three of four (200 seeds, 151 and 150). Of the first twelve alone it was 7 and is 5 since rounds fly by their class.
        // One of a hundred has a carton with him that lay before a door: the same key takes it.
        let straight = raids(BOTS, 40, Runner::straight);
        assert!(straight.iter().filter(|e| e.0 == End::Out).count() >= 24 && straight.iter().filter(|e| e.1 > 0).count() <= 1, "{straight:?}");
    }

    #[test]
    fn it_opens_the_strongroom_when_it_finds_the_key_and_leaves_by_the_gate_that_is_near() {
        let ends: Vec<(u32, Option<usize>, bool)> = (900..924u64).into_par_iter().map(|seed| {
            let mut b = Battle::new(seed, BattleConfig { bots: 0, ..BattleConfig::raid(0.0) });
            plays(&mut b, &mut Runner::default());
            let r = b.raid.as_ref().unwrap();
            (b.raid_truth().unwrap().unlocked, b.raid_truth().unwrap().gate, r.chests.iter().any(|c| c.searched && c.stand.room == Use::Strongroom))
        }).collect();
        assert!(ends.iter().filter(|e| e.0 > 0 && e.2).count() >= 5, "{ends:?}");
        assert!(ends.iter().filter(|e| e.1.is_some_and(|g| g > 0)).count() >= 3 && ends.iter().any(|e| e.1 == Some(0)), "{ends:?}");
    }

    #[test]
    fn with_nobody_there_it_is_always_out_in_time() {
        if let Some(seed) = std::env::var("TRACE").ok().and_then(|s| s.parse::<u64>().ok()) {
            let mut b = Battle::new(seed, BattleConfig { bots: 0, ..BattleConfig::raid(0.0) });
            let mut p = Runner::default();
            while !b.over() {
                let act = p.act(&b);
                if b.step % 300 < 15 {
                    let me = b.player();
                    println!("TRACE {} at {:.1},{:.1},{:.1} mag {} spare {} {:?} loose {} goal {:?} by {:?}", b.step / 30, me.x, me.y, me.z, me.mag, me.spare, me.mags, b.loose(0), p, act.iter().map(|a| (&a.keys, a.dx, a.repeat.0)).collect::<Vec<_>>());
                }
                b.act_unseen(&act).unwrap();
            }
            return;
        }
        let ends = raids(0, 12, Runner::default);
        assert!(ends.iter().all(|e| e.0 == End::Out && e.1 > 1000), "{ends:?}");
        // Also when little time is left.
        let late: Vec<(End, u64)> = (900..912u64).into_par_iter().map(|seed| {
            let mut b = Battle::new(seed, BattleConfig { bots: 0, ..BattleConfig::raid(0.0) });
            b.step = LASTS - 90 * u64::from(STEPS_PER_S);
            (plays(&mut b, &mut Runner::default()).expect("it comes to an end"), b.step)
        }).collect();
        assert!(late.iter().all(|e| e.0 == End::Out), "{late:?}");
    }
}
