//! Rooms: one to four players stand ten to eighteen metres from a house and have too few rounds not to go in; somebody inside has heard them, or nobody is there.
//! Who wins, who is hit first, how long they stand where somebody inside could see them, and whether one of them ever fires at another. The same scene is played
//! with the rules for rooms (survivor/rooms_in.rs, rooms_together.rs) and without; the bots have theirs (bots_rooms.rs) in both, unless it is asked otherwise.
//!
//! The players are told people, ways and sounds. That is a diagnosis of the rules and no score of anybody's eyes.

use super::armour::Kit;
use super::bots::Known;
use super::kit::{Parts, LAMP, RAIL};
use super::senses::Senses;
use super::squad::Radio;
use super::survivor::with_others::play_together_and;
use super::survivor::{Survivor, Told};
use super::world::{heading, hits, Battle, LootKind, Zone};
use super::{BattleConfig, Level, STEPS_PER_S};

/// Near by a muzzle that goes across somebody is counted.
const SWEPT_M: f32 = 8.0;
/// So far from the door one is not there yet.
const READY_M: f32 = 6.5;
const SECONDS: u64 = 75;

#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub players: usize,
    /// How many wait inside; 0: the house is empty.
    pub inside: u32,
    pub dark: f32,
    /// The last of them has a drone with him.
    pub drone: bool,
    /// The bots do as they did before there were rules for rooms.
    pub old_bots: bool,
}

/// What came of it. Counts of all players together.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Came {
    pub seed: u64,
    pub won: bool,
    /// Part of them that lived.
    pub lived: f32,
    pub seconds: f32,
    /// Who was hit first: 1 somebody inside, -1 one of them, 0 nobody.
    pub first: i32,
    /// Seconds outside before an opening with a clear line to somebody inside.
    pub shown_s: f32,
    pub mates_hit: u32,
    pub mates_passed: u32,
    /// Times a muzzle went across one of them nearer than eight metres.
    pub swept: u32,
    /// Went in while another was not near the door yet.
    pub alone_in: u32,
    pub went_in: u32,
    pub stuns: u32,
    pub flown: u32,
    pub given_up: u32,
    /// Everybody went from corner to corner, of an empty house.
    pub cleared: bool,
}

pub fn rules(scene: Scene) -> BattleConfig {
    BattleConfig { size_m: 400.0, bots: scene.players as u32 - 1 + scene.inside.max(1), bots_play: Level::High, like: false, streamed: false, dark: scene.dark, rooms: !scene.old_bots, ..BattleConfig::field() }
}

fn arms(b: &mut Battle, i: usize, spare: u32) {
    let f = &mut b.fighters[i];
    (f.armed, f.gun, f.mag, f.spare, f.medkits, f.pitch, f.health) = (true, 0, 30, spare, 1, 0.0, 100.0);
    f.kit.parts = Parts::default().with(RAIL, LAMP);
    for kind in [LootKind::Helmet, LootKind::Vest] {
        f.puts(kind, Some(Kit::new(kind, 2)));
    }
    f.stays_put();
}

/// The scene of a seed. None: its island has no house with room before it.
pub fn set(seed: u64, scene: Scene) -> Option<(Battle, usize)> {
    let mut b = Battle::new(seed ^ 0x726f_6f6d, rules(scene));
    (b.config.like, b.goes_on, b.air) = (true, true, None);
    let whole = Zone { x: 200.0, z: 200.0, r: 260.0 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    b.loot.clear();
    b.lying.clear();
    b.cars.clear();
    let n = scene.players;
    let middle = |h: &super::rooms::House| ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
    let found = (0..3000).find_map(|_| {
        let which = b.dice(0.0, b.houses.len() as f32 - 0.01) as usize;
        let home = b.houses[which].clone();
        if !home.openings.iter().any(|o| !o.window) {
            return None;
        }
        let m = middle(&home);
        let (a, off) = (b.dice(-3.1, 3.1), b.dice(10.0, 18.0));
        // So far from its wall.
        let d = (a.sin(), a.cos());
        let wall = ((home.hi[0] - home.lo[0]) / 2.0 / d.0.abs().max(1e-3)).min((home.hi[1] - home.lo[1]) / 2.0 / d.1.abs().max(1e-3));
        let me = (m.0 + d.0 * (off + wall), m.1 + d.1 * (off + wall));
        let on = |p: (f32, f32)| (12.0..388.0).contains(&p.0) && (12.0..388.0).contains(&p.1) && b.land.height(p.0, p.1) > 0.8 && b.free(p.0, p.1);
        let nearest = b.houses.iter().enumerate().min_by(|x, y| { let far = |h: &super::rooms::House| (middle(h).0 - me.0).hypot(middle(h).1 - me.1); far(x.1).total_cmp(&far(y.1)) })?.0;
        (on(me) && nearest == which).then_some((which, me, a))
    });
    let (which, me, a) = found?;
    let home = b.houses[which].clone();
    b.set_down(me.0, me.1, a + std::f32::consts::PI);
    arms(&mut b, 0, 50);
    b.seats_for(n);
    for i in 0..n {
        (b.fighters[i].stuns, b.fighters[i].side) = (u32::from(seed % 2 == 0 && i == 0), u8::from(n > 1));
    }
    if scene.drone {
        // By day a bare camera, by night one for the night.
        (b.fighters[n - 1].kit.pack.drone, b.fighters[n - 1].kit.pack.left) = (if scene.dark > 0.5 { 4 } else { 1 }, super::drone::LASTS);
    }
    let mut at: Vec<(f32, f32)> = Vec::new();
    for i in n..b.fighters.len() {
        if scene.inside == 0 {
            b.fighters[i].alive = false;
            continue;
        }
        let places: Vec<(f32, f32)> = (0..300).map(|_| (b.dice(home.lo[0] + 0.8, home.hi[0] - 0.8), b.dice(home.lo[1] + 0.8, home.hi[1] - 0.8))).collect();
        let spot = places.into_iter().find(|p| at.iter().all(|q| (p.0 - q.0).hypot(p.1 - q.1) > 1.5) && b.room_for([p.0, home.floor, p.1]) && (b.support(p.0, p.1, home.floor + 0.1) - home.floor).abs() < 0.3)?;
        at.push(spot);
        b.stand(i, spot, 0);
        b.fighters[i].y = b.support(spot.0, spot.1, home.floor + 0.1);
        arms(&mut b, i, 90);
        // They have heard him come.
        let wrong = (b.dice(-3.0, 3.0), b.dice(-3.0, 3.0));
        let f = &mut b.fighters[i];
        (f.yaw, f.goal, f.goal_y) = ((me.0 - spot.0).atan2(me.1 - spot.1), spot, home.floor);
        f.side = 9;
        f.mind.habits = Level::High.habits();
        f.mind.known = Some(Known { who: 0, at: (me.0 + wrong.0, me.1 + wrong.1), step: 0, seen: false });
    }
    Some((b, which))
}

/// Everything of one step that is counted.
struct Counter {
    which: usize,
    players: usize,
    came: Came,
    health: Vec<f32>,
    inside: Vec<bool>,
    was_over: Vec<bool>,
    in_for: u32,
    goals: Vec<(f32, f32)>,
}

impl Counter {
    fn counts(&mut self, b: &mut Battle, blind: bool, all: &mut [Survivor]) {
        let each = 1.0 / STEPS_PER_S as f32;
        let n = self.players;
        let home = b.houses[self.which].clone();
        if self.came.first == 0 {
            let hurt = |r: std::ops::Range<usize>| r.into_iter().any(|i| b.fighters[i].health < self.health[i]);
            self.came.first = if hurt(0..n) { -1 } else { i32::from(hurt(n..b.fighters.len())) };
        }
        for i in 0..b.fighters.len() {
            self.health[i] = b.fighters[i].health;
        }
        // Who waits in a house has his reason to stay there.
        for i in n..b.fighters.len() {
            if b.fighters[i].mind.known.is_none() {
                b.fighters[i].goal = self.goals[i - n];
            }
        }
        for k in 0..n {
            let f = &b.fighters[k];
            if !f.alive {
                continue;
            }
            let (eye, chest) = (f.eye(), f.chest());
            let room = b.room_of([f.x, f.y + 0.1, f.z]);
            let out = room.is_none_or(|r| r.0 != self.which);
            let near = (f.x - (home.lo[0] + home.hi[0]) / 2.0).hypot(f.z - (home.lo[1] + home.hi[1]) / 2.0) < 22.0;
            let sees = |j: usize| b.fighters[j].alive && b.room_of([b.fighters[j].x, b.fighters[j].y + 0.1, b.fighters[j].z]).is_some_and(|r| r.0 == self.which) && !b.blocked(b.fighters[j].eye(), chest);
            if out && near && (n..b.fighters.len()).any(sees) {
                self.came.shown_s += each;
            }
            let others: Vec<usize> = (0..n).filter(|j| *j != k && b.fighters[*j].alive).collect();
            if !out && !self.inside[k] {
                self.came.went_in += 1;
                let late = |j: usize| !self.inside[j] && home.openings.iter().filter(|o| !o.window).all(|o| (o.at[0] - b.fighters[j].x).hypot(o.at[2] - b.fighters[j].z) > READY_M);
                self.came.alone_in += u32::from(others.iter().any(|j| late(*j)));
            }
            self.inside[k] |= !out;
            // Where his rifle points, unless he has the box in his hands.
            let d = heading(f.yaw, f.pitch);
            let over = !f.kit.pack.flies && others.iter().any(|j| hits(eye, d, &b.fighters[*j]).is_some_and(|(t, _)| t < SWEPT_M && b.first_solid(eye, d, t) >= t - 0.01));
            self.came.swept += u32::from(over && !self.was_over[k]);
            self.was_over[k] = over;
            if blind {
                let light = b.light_at(eye);
                all[k].knows_the_light(light);
            }
        }
        // Of an empty house: somebody has been in it for a while.
        self.in_for += u32::from((0..n).any(|k| b.fighters[k].alive && self.inside[k]));
    }
}

/// Plays it until one side is down, or, where nobody is, until they have been in there; 75 s at most.
pub fn play(scene: Scene, b: Battle, which: usize, by_rules: bool, senses: &mut dyn Senses, told: Told, trace: bool) -> Result<Came, String> {
    play_and(scene, b, which, by_rules, senses, told, trace, &mut |_, _| {})
}

#[allow(clippy::too_many_arguments)]
pub fn play_and(scene: Scene, mut b: Battle, which: usize, by_rules: bool, senses: &mut dyn Senses, told: Told, trace: bool, each: super::survivor::with_others::Each) -> Result<Came, String> {
    let n = scene.players;
    let mut all: Vec<Survivor> = (0..n).map(|_| Survivor::of(&b.config)).collect();
    all.iter_mut().for_each(|p| p.rooms.on = by_rules);
    let count = b.fighters.len();
    let mut c = Counter { which, players: n, came: Came { seed: b.seed, ..Came::default() }, health: b.fighters.iter().map(|f| f.health).collect(), inside: vec![false; n], was_over: vec![false; n], in_for: 0, goals: (n..count).map(|i| (b.fighters[i].x, b.fighters[i].z)).collect() };
    let mut radio = Radio::new(b.seed, true);
    let blind = told.people && told.ways && told.things;
    let mut over_at = None;
    play_together_and(&mut b, &mut all, senses, &mut radio, SECONDS * u64::from(STEPS_PER_S), told, trace, &mut |b, all| {
        each(b, all);
        if over_at.is_some() {
            return;
        }
        c.counts(b, blind, all);
        let (here, there) = ((0..n).any(|i| b.fighters[i].alive), (n..count).any(|i| b.fighters[i].alive));
        let done = scene.inside == 0 && if by_rules { all.iter().any(|p| p.rooms.clear_at.is_some()) } else { c.in_for > 4 * STEPS_PER_S };
        if !here || scene.inside > 0 && !there || done {
            over_at = Some(b.step);
            c.came.cleared = done;
            c.came.lived = (0..n).filter(|i| b.fighters[*i].alive).count() as f32 / n as f32;
            // Nothing more is to come: the match ends with the step.
            b.ends_here();
        }
    })?;
    let mut came = c.came;
    came.seconds = over_at.unwrap_or(b.step) as f32 / STEPS_PER_S as f32;
    if over_at.is_none() {
        came.lived = (0..n).filter(|i| b.fighters[*i].alive).count() as f32 / n as f32;
    }
    came.won = scene.inside > 0 && came.lived > 0.0 && (n..count).all(|i| !b.fighters[i].alive);
    for k in 0..n {
        b.sits(k);
        let by_mates: Vec<_> = b.truth().under_fire.into_iter().filter(|u| u.who < n && u.who != k).collect();
        came.mates_hit += by_mates.iter().filter(|u| u.what == "hit").count() as u32;
        came.mates_passed += by_mates.iter().filter(|u| u.what == "by" && u.misses < 0.5).count() as u32;
        let did = all[k].rooms.did;
        (came.stuns, came.flown, came.given_up) = (came.stuns + did.stuns, came.flown + did.flown, came.given_up + did.given_up);
    }
    Ok(came)
}

#[cfg(test)]
mod tests {
    use super::super::senses::Numb;
    use super::*;

    const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };

    fn came(scene: Scene, seeds: std::ops::Range<u64>, by_rules: bool) -> Vec<Came> {
        seeds.filter_map(|s| set(s, scene)).map(|(b, h)| play(scene, b, h, by_rules, &mut Numb, ALL, false).unwrap()).collect()
    }

    #[test]
    fn an_empty_house_is_seen_through_and_takes_no_minute() {
        let all = came(Scene { players: 1, inside: 0, dark: 0.0, drone: false, old_bots: false }, 980_501..980_507, true);
        println!("{all:?}");
        assert!(all.len() >= 4 && all.iter().filter(|c| c.cleared && c.seconds < 45.0).count() * 4 >= all.len() * 3);
    }

    #[test]
    fn in_a_squad_nobody_hits_another() {
        let all = came(Scene { players: 4, inside: 3, dark: 0.0, drone: false, old_bots: false }, 980_501..980_507, true);
        println!("{all:?}");
        assert!(all.iter().map(|c| c.mates_hit).sum::<u32>() == 0);
    }
}
