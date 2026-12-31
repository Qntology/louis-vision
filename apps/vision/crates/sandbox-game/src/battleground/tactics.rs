//! Four situations that are rare in a match and decide it: somebody in a room, somebody behind a rock, a crossfire, somebody below.
//! Each is played with and without a plan on the same seeds, so that a plan is taken only when it wins. `Plan::Best` knows where the
//! others are and how a grenade flies: what it cannot win nobody can.
//!
//! What came of it on 2026-12-28 (200 scenes a level, bots low, middle, high; share that lived): a grenade into a room .90 to .84, .55 to
//! .68, .39 to .59, behind a rock .59 to .53, .28 to .51, .32 to .41. Thrown by its own ears alone it lost at every level (a room .94 to
//! .85, .65 to .47, .47 to .33), so the player does not throw. Smoke at its own feet: as many lived, fewer fell. Down through a window at
//! somebody below: .96 to .40.

use super::bots::{Known, Level};
use super::rooms::STOREY;
use super::senses::Senses;
use super::survivor::{Survivor, Told};
use super::world::{turn_between, Battle, Fighter, LootKind, Solid};
use super::{BattleConfig, Repeat, StepInput, MAX_DY, RAD_PER_COUNT};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Room,
    Cover,
    Crossfire,
    Above,
    /// Three about it where bushes and grass grow: fight, or not be found.
    Outnumbered,
    /// Three who do not know of it come its way over the same ground: shoot first, or let them pass.
    Passing,
}

impl Scene {
    pub const ALL: [Scene; 6] = [Scene::Room, Scene::Cover, Scene::Crossfire, Scene::Above, Scene::Outnumbered, Scene::Passing];
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// The player as it is.
    Usual,
    /// A plan of the scene, told everything; some scenes have several.
    Best(u8),
    /// The same for a room and a rock, with the official keys: thrown at the place, or held back with the fuse burning so that it bursts as it comes there.
    Throws { burns: bool },

}

#[derive(Clone, Copy, Debug)]
pub struct Outcome {
    pub alive: bool,
    pub kills: u32,
    pub seconds: f32,
    /// How often the plan was carried out.
    pub planned: u32,
}

/// One flight tried out: the turn and the pitch it is thrown with, and how far from the mark it bursts.
#[derive(Clone, Copy, Debug)]
pub struct Throw {
    pub yaw: f32,
    pub pitch: f32,
    pub misses: f32,
    /// Steps after which it is there: so long the fuse has to burn when it leaves the hand.
    pub after: u32,
}

fn told(all: bool) -> Told {
    Told { people: true, things: true, ways: true, sounds: all }
}

/// The scene of a seed, or none when its island has no place for it.
pub fn set(scene: Scene, seed: u64, level: Level) -> Option<Battle> {
    set_by(scene, seed, level, false)
}

/// `like`: with the keys of the official game.
pub fn set_by(scene: Scene, seed: u64, level: Level, like: bool) -> Option<Battle> {
    let around = matches!(scene, Scene::Crossfire | Scene::Outnumbered | Scene::Passing);
    let bots = if around { 3 } else { 1 };
    let mut b = Battle::new(seed, if like { BattleConfig { size_m: 300.0, bots, first_wait_s: 600.0, bots_play: level, like: false, streamed: false, ..BattleConfig::official_close() } } else { BattleConfig { size_m: 300.0, bots, first_wait_s: 600.0, bots_play: level, throwables: true, real: true, green: matches!(scene, Scene::Outnumbered | Scene::Passing), ..BattleConfig::default() } });
    b.loot.clear();
    // Only the keys and the clock: nobody comes by plane.
    b.config.like = like;
    b.goes_on = true;
    let dice = |b: &mut Battle, a: f32, c: f32| b.dice(a, c);
    let mut found = None;
    for _ in 0..600 {
        let place = match scene {
            Scene::Room | Scene::Above => {
                let homes: Vec<usize> = (0..b.houses.len()).filter(|i| scene == Scene::Room || b.houses[*i].storeys == 2).collect();
                if homes.is_empty() {
                    return None;
                }
                let which = homes[dice(&mut b, 0.0, homes.len() as f32 - 0.01) as usize];
                let home = b.houses[which].clone();
                let inside = |b: &mut Battle| (b.dice(home.lo[0] + 0.8, home.hi[0] - 0.8), b.dice(home.lo[1] + 0.8, home.hi[1] - 0.8));
                if scene == Scene::Room {
                    let him = inside(&mut b);
                    let (a, far) = (dice(&mut b, -3.1, 3.1), dice(&mut b, 9.0, 20.0));
                    let me = ((home.lo[0] + home.hi[0]) / 2.0 + a.sin() * far, (home.lo[1] + home.hi[1]) / 2.0 + a.cos() * far);
                    Some((me, None, vec![him]))
                } else {
                    let (_, head) = home.stairs?;
                    let him = if dice(&mut b, 0.0, 1.0) < 0.6 { inside(&mut b) } else { let a = dice(&mut b, -3.1, 3.1); ((home.lo[0] + home.hi[0]) / 2.0 + a.sin() * 12.0, (home.lo[1] + home.hi[1]) / 2.0 + a.cos() * 12.0) };
                    Some(((head[0], head[2]), Some(home.floor + STOREY), vec![him]))
                }
            }
            Scene::Cover => {
                let rocks: Vec<_> = b.blocks.iter().filter(|k| k.solid == Solid::Rock && k.y[1] - k.y[0] > 1.6 && k.hi[0] - k.lo[0] > 1.4).copied().collect();
                if rocks.is_empty() {
                    return None;
                }
                let rock = rocks[dice(&mut b, 0.0, rocks.len() as f32 - 0.01) as usize];
                let middle = ((rock.lo[0] + rock.hi[0]) / 2.0, (rock.lo[1] + rock.hi[1]) / 2.0);
                let (a, far) = (dice(&mut b, -3.1, 3.1), dice(&mut b, 12.0, 24.0));
                let deep = (rock.hi[0] - rock.lo[0]) / 2.0 + 0.7;
                Some(((middle.0 + a.sin() * far, middle.1 + a.cos() * far), None, vec![(middle.0 - a.sin() * deep, middle.1 - a.cos() * deep)]))
            }
            Scene::Passing => {
                let me = (dice(&mut b, 80.0, 220.0), dice(&mut b, 80.0, 220.0));
                let a = dice(&mut b, -3.1, 3.1);
                let them = (0..3).map(|_| { let (w, far) = (a + b.dice(-0.7, 0.7), b.dice(50.0, 95.0)); (me.0 + w.sin() * far, me.1 + w.cos() * far) }).collect();
                Some((me, None, them))
            }
            Scene::Crossfire | Scene::Outnumbered => {
                let me = (dice(&mut b, 80.0, 220.0), dice(&mut b, 80.0, 220.0));
                let a = dice(&mut b, -3.1, 3.1);
                let them = (0..3).map(|k| { let (w, far) = (a + k as f32 * 1.6 + b.dice(-0.3, 0.3), b.dice(30.0, 65.0)); (me.0 + w.sin() * far, me.1 + w.cos() * far) }).collect();
                Some((me, None, them))
            }
        };
        let Some((me, high, them)) = place else { continue };
        let on = |b: &Battle, p: (f32, f32)| p.0 > 5.0 && p.1 > 5.0 && p.0 < 295.0 && p.1 < 295.0 && b.land.height(p.0, p.1) > 0.5 && b.free(p.0, p.1);
        let mine = high.map_or(on(&b, me), |y| b.is_free_at(me.0, me.1, y) && b.support(me.0, me.1, y) > y - 0.1);
        let hidden = |b: &Battle, p: (f32, f32)| b.blocked([me.0, high.unwrap_or(b.land.height(me.0, me.1)) + 1.6, me.1], [p.0, b.land.height(p.0, p.1) + 1.2, p.1]);
        if mine && them.iter().all(|p| on(&b, *p)) && (scene == Scene::Passing || around && them.iter().filter(|p| !hidden(&b, **p)).count() >= 2 || !around && hidden(&b, them[0])) {
            found = Some((me, high, them));
            break;
        }
    }
    let (me, high, them) = found?;
    for i in 0..=them.len() {
        let (p, y) = if i == 0 { (me, high.unwrap_or(b.land.height(me.0, me.1))) } else { (them[i - 1], b.land.height(them[i - 1].0, them[i - 1].1)) };
        let to = if i == 0 { them[0] } else { me };
        let f: &mut Fighter = &mut b.fighters[i];
        (f.x, f.y, f.z, f.yaw, f.pitch, f.swims) = (p.0, y, p.1, (to.0 - p.0).atan2(to.1 - p.1), 0.0, false);
        (f.armed, f.mag, f.spare, f.medkits, f.grenades, f.smokes, f.health) = (true, 30, 90, 1, if i == 0 { 2 } else { 0 }, if i == 0 { 2 } else { 0 }, 100.0);
        f.stays_put();
        f.goal = p;
        f.goal_y = y;
        if i > 0 && scene == Scene::Passing {
            // To somewhere a little beside it, one after the other.
            let past = b.dice(-14.0, 14.0);
            let f = &mut b.fighters[i];
            f.goal = (me.0 + past, me.1 - past);
            f.goal_y = b.land.height(f.goal.0, f.goal.1);
        } else if i > 0 {
            // They know about it as it knows about them: from a shot a moment ago.
            f.mind.known = Some(Known { who: 0, at: me, step: 0, seen: false });
            b.script.push((4 + i as u64 * 9, super::SoundKind::Shot, [p.0, y + 1.3, p.1]));
        }
    }
    Some(b)
}

impl Battle {
    pub(super) fn dice(&mut self, a: f32, b: f32) -> f32 {
        self.rng.range_f32(a, b)
    }

    /// Of many throws the one that bursts nearest to a place with nothing between, as the flight of the game has it.
    pub fn best_throw(&self, i: usize, kind: LootKind, at: [f32; 3]) -> Option<Throw> {
        let f = &self.fighters[i];
        let towards = (at[0] - f.x).atan2(at[2] - f.z);
        let mut best: Option<Throw> = None;
        for a in -6i32..=6 {
            for p in 0..=16 {
                let (yaw, pitch) = (towards + a as f32 * 0.04, -0.75 + p as f32 * 0.075);
                let end = self.flies_to(i, kind, yaw, pitch);
                let far = ((end[0] - at[0]).powi(2) + (end[1] - at[1]).powi(2) + (end[2] - at[2]).powi(2)).sqrt();
                let own = (end[0] - f.x).hypot(end[2] - f.z);
                if best.is_none_or(|b| far < b.misses) && (kind != LootKind::Grenade || own > 7.0 || self.blocked([end[0], end[1] + 0.3, end[2]], f.chest())) && !self.blocked([end[0], end[1] + 0.3, end[2]], at) {
                    best = Some(Throw { yaw, pitch, misses: far, after: super::real::FUSE_STEPS });
                }
            }
        }
        best
    }
}

impl Battle {
    /// The throw that passes or lands nearest to a place, over whatever stands before it, and when: burst then, it leaves nobody time to walk off.
    pub fn best_timed_throw(&self, i: usize, at: [f32; 3]) -> Option<Throw> {
        let f = &self.fighters[i];
        let towards = (at[0] - f.x).atan2(at[2] - f.z);
        let mut best: Option<(f32, Throw)> = None;
        for a in -4i32..=4 {
            for p in 0..=24 {
                let (yaw, pitch) = (towards + a as f32 * 0.03, -0.75 + p as f32 * 0.075);
                let way = self.way_of_a_throw(i, LootKind::Grenade, yaw, pitch);
                // As long as the fuse is, less the time the arm needs.
                for (k, q) in way.iter().enumerate().take(way.len() - super::world::THROWN_IN as usize - 6).skip(4) {
                    let far = ((q[0] - at[0]).powi(2) + (q[1] - at[1]).powi(2) + (q[2] - at[2]).powi(2)).sqrt();
                    let own = (q[0] - f.x).hypot(q[2] - f.z);
                    // The sooner the better, a metre for a second.
                    let worth = far + k as f32 / 30.0;
                    if best.is_none_or(|b| worth < b.0) && own > 8.0 && !self.blocked([q[0], q[1] + 0.3, q[2]], at) {
                        best = Some((worth, Throw { yaw, pitch, misses: far, after: k as u32 + 1 }));
                    }
                }
            }
        }
        best.map(|b| b.1)
    }
}

/// `5`, the pin, `r` to let it burn, and the button let go when only the flight is left of the fuse.
fn burns_and_throws(after: u32) -> Vec<StepInput> {
    let holds = |keys: &[&str], steps: u32| StepInput { buttons: vec!["0".into()], ..StepInput::hold(keys, steps) };
    let burns = super::real::FUSE_STEPS.saturating_sub(after + super::world::THROWN_IN);
    let mut act = vec![StepInput::hold(&["5"], 1), StepInput::wait(3), holds(&[], 2), holds(&["r"], 1)];
    let mut left = burns.saturating_sub(1);
    while left > 0 {
        let n = left.min(60);
        act.push(holds(&[], n));
        left -= n;
    }
    act.push(StepInput::wait(super::world::THROWN_IN + 4));
    act
}

/// What turns the head by so much and leaves it there.
fn head_to(yaw: f32, pitch: f32) -> Vec<StepInput> {
    let (dx, dy) = ((yaw / RAD_PER_COUNT).round() as i32, -(pitch / RAD_PER_COUNT).round() as i32);
    let n = (dx.abs() / 500).max(dy.abs() / MAX_DY) + 1;
    (0..n).map(|k| StepInput { dx: dx * (k + 1) / n - dx * k / n, dy: dy * (k + 1) / n - dy * k / n, ..Default::default() }).collect()
}

/// What turns the head by so much and back again, with a key pressed in between.
fn with_the_head(yaw: f32, pitch: f32, between: Vec<StepInput>) -> Vec<StepInput> {
    let turn = |yaw: f32, pitch: f32| {
        let (dx, dy) = ((yaw / RAD_PER_COUNT).round() as i32, -(pitch / RAD_PER_COUNT).round() as i32);
        let n = (dx.abs() / 500).max(dy.abs() / MAX_DY).max(0) + 1;
        (0..n).map(move |k| StepInput { dx: dx * (k + 1) / n - dx * k / n, dy: dy * (k + 1) / n - dy * k / n, ..Default::default() }).collect::<Vec<_>>()
    };
    let mut act = turn(yaw, pitch);
    act.extend(between);
    act.extend(turn(0.0, -pitch));
    act
}

/// Where one is not found: 0 a bush to crouch in, 1 high grass to lie in, 2 behind a trunk, a rock or a wall as the nearest of them looks.
/// Told where everybody is: what this cannot win nobody can.
fn hiding_place(b: &Battle, kind: u8) -> Option<(f32, f32)> {
    let me = b.player();
    let here = (me.x, me.z);
    let foes: Vec<&Fighter> = b.fighters[1..].iter().filter(|f| f.alive).collect();
    let green = b.green.as_ref()?;
    let open = |p: (f32, f32), high: f32| {
        let at = [p.0, b.land.surface(p.0, p.1) + high, p.1];
        foes.iter().filter(|f| !b.blocked(f.eye(), at) && !green.hides(&b.land, f.eye(), at)).count()
    };
    // Never towards one of them.
    let away = |p: (f32, f32)| foes.iter().all(|f| (f.x - p.0).hypot(f.z - p.1) > ((f.x - here.0).hypot(f.z - here.1) * 0.8).max(10.0));
    match kind {
        0 => green.near(here.0, here.1, 30.0).into_iter().map(|p| (p.x, p.z)).find(|p| away(*p) && open(*p, 0.8) == 0 && b.straight(here, *p)),
        1 => (0..160).map(|k| { let (a, far) = (k as f32 * 2.4, 1.0 + k as f32 * 0.12); (here.0 + a.sin() * far, here.1 + a.cos() * far) }).find(|p| away(*p) && b.land.height(p.0, p.1) > 0.6 && open(*p, 0.2) == 0 && b.straight(here, *p)),
        _ => {
            let near = foes.iter().min_by(|p, q| (p.x - me.x).hypot(p.z - me.z).total_cmp(&(q.x - me.x).hypot(q.z - me.z)))?;
            b.nearest_cover(here, (near.x, near.z), 30.0)
        }
    }
}

/// The turn that brings the cross onto somebody seen from behind the shoulder: the camera goes round the head as the head turns, so it is not the
/// angle he is seen at. `far`: metres from the camera over the ground.
pub fn round_the_shoulder(right: f32, up: f32, pitch: f32, far: f32) -> (f32, f32) {
    const BACK: f32 = 2.7;
    const ASIDE: f32 = 0.3;
    const OVER: f32 = 0.4;
    // Where he is from the eye, as the head looks now.
    let (ahead, aside) = (far * right.cos() - BACK * pitch.cos(), far * right.sin() + ASIDE);
    let over = far * (pitch + up).tan() + OVER - BACK * -pitch.sin() * -1.0;
    let flat = ahead.hypot(aside).max(0.5);
    (aside.atan2(ahead) - (ASIDE / flat).clamp(-1.0, 1.0).asin(), (over / flat).atan() - (OVER / flat).clamp(-1.0, 1.0).asin() - pitch)
}

/// Where somebody lies in wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Bush,
    /// Behind a tree, a rock or a wall.
    Trunk,
    /// Where he happens to stand, with nothing about him.
    Open,
    /// Where he happens to stand, with a trunk, a rock or a wall within twelve metres.
    Near,
}

/// Somebody who waits and one or two who come by and do not know of him, on the island where things grow.
pub fn set_ambush(seed: u64, level: Level, at: Spot, many: u32, green: bool) -> Option<Battle> {
    let trunk = at == Spot::Trunk;
    let mut b = Battle::new(seed, BattleConfig { size_m: 300.0, bots: many, first_wait_s: 600.0, bots_play: level, real: true, green, ..BattleConfig::default() });
    b.loot.clear();
    b.goes_on = true;
    for _ in 0..400 {
        let me = (b.dice(60.0, 240.0), b.dice(60.0, 240.0));
        let way = b.dice(-3.1, 3.1);
        let them: Vec<(f32, f32)> = (0..many).map(|k| { let (w, far) = (way + b.dice(-0.25, 0.25), b.dice(28.0, 45.0) + 4.0 * k as f32); (me.0 + w.sin() * far, me.1 + w.cos() * far) }).collect();
        let on = |b: &Battle, p: (f32, f32)| b.land.height(p.0, p.1) > 0.6 && b.free(p.0, p.1);
        if !on(&b, me) || !them.iter().all(|p| on(&b, *p)) {
            continue;
        }
        let spot = if at == Spot::Open || at == Spot::Near && b.nearest_cover(me, them[0], 12.0).is_some() { Some(me) } else if at == Spot::Near { None } else if trunk { b.nearest_cover(me, them[0], 12.0) } else { b.green.as_ref()?.near(me.0, me.1, 12.0).first().map(|p| (p.x, p.z)) };
        let Some(spot) = spot.filter(|p| on(&b, *p)) else { continue };
        let beside = if b.dice(0.0, 1.0) < 0.5 { -1.0 } else { 1.0 } * b.dice(4.0, 12.0);
        for i in 0..=many as usize {
            let p = if i == 0 { spot } else { them[i - 1] };
            let y = b.land.height(p.0, p.1);
            let f: &mut Fighter = &mut b.fighters[i];
            f.y = y;
            (f.x, f.z, f.pitch, f.swims, f.health) = (p.0, p.1, 0.0, false, 100.0);
            (f.armed, f.mag, f.spare, f.vest) = (true, 30, 90, true);
            f.yaw = if i == 0 { way } else { way + std::f32::consts::PI };
            f.stance = if i == 0 && at == Spot::Bush { 1 } else { 0 };
            f.stays_put();
            // Past the hidden one and on.
            f.goal = (spot.0 - way.sin() * 25.0 + way.cos() * beside, spot.1 - way.cos() * 25.0 - way.sin() * beside);
            f.goal_y = b.land.height(f.goal.0, f.goal.1);
        }
        return Some(b);
    }
    None
}

/// The player as it is, or with the rule on trial to wait behind something, by its own ears and by its own eyes or told what it sees.
/// Says also how often it went behind something and how many looks it waited there.
///
/// `told_cover`: when it hears somebody it is told the nearest thing to stand behind and goes there, to know what the best such rule could win.
pub fn passes(mut b: Battle, waits: bool, told_cover: bool, own_eyes: bool, senses: &mut dyn Senses, seconds: u64) -> (Outcome, (u32, u32)) {
    let mut player = Survivor::of(&b.config);
    (player.thinks, player.waits) = (2, waits);
    let (mut frame, mut audio, mut known) = (b.frame(), Vec::new(), 0);
    let told = if own_eyes { Told::default() } else { told(false) };
    let mut not_before = 0;
    while !b.over() && b.player().alive && b.step < seconds * 30 && b.fighters[1..].iter().any(|f| f.alive) {
        let heard = b.mixer.heard.len();
        let Ok(shown) = player.turn_of(&mut b, senses, &frame, &audio, known, told, false) else { break };
        (frame, audio, known) = (shown.frame, shown.audio, heard);
        let me = b.player();
        let here = (me.x, me.z);
        let seen = |b: &Battle| super::senses::people_shown(b).iter().any(|p| p.part > 0.15);
        if !told_cover || !me.alive || me.mag < 8 || b.step < not_before || seen(&b) {
            continue;
        }
        let Some((at, metres)) = player.heard_near(60.0) else { continue };
        let from = (here.0 + at.sin() * metres, here.1 + at.cos() * metres);
        let Some(to) = b.nearest_cover(here, from, 10.0) else { continue };
        not_before = b.step + 240;
        player.lay_in_wait.0 += 1;
        let far = (to.0 - here.0).hypot(to.1 - here.1);
        let mut act = head_to(turn_between(me.yaw, (to.0 - here.0).atan2(to.1 - here.1)), -me.pitch);
        act.push(StepInput { repeat: Repeat(((far / 6.2 * 30.0) as u32).clamp(1, 60)), ..StepInput::hold(&["w", "LeftShift"], 1) });
        let _ = b.act_unseen(&act);
        let me = b.player();
        let _ = b.act_unseen(&head_to(turn_between(me.yaw, (from.0 - me.x).atan2(from.1 - me.z)), 0.0));
        while b.step < not_before && b.player().alive && !seen(&b) && b.hurt_mark > 20 {
            player.lay_in_wait.1 += 1;
            let _ = b.act_unseen(&[StepInput::wait(8)]);
        }
        let Ok(shown) = b.act(&[StepInput::wait(1)]) else { break };
        (frame, audio, known) = (shown.frame, shown.audio, b.mixer.heard.len());
    }
    let t = b.truth();
    (Outcome { alive: b.player().alive, kills: t.kills, seconds: b.step as f32 / 30.0, planned: player.lay_in_wait.0 }, player.lay_in_wait)
}

/// Lies in wait and fires at whom its own picture shows within `near` metres: by the eye through the sights, or from behind the shoulder with the
/// rifle at it. Told who is in the picture, and nothing of whom it does not show. Behind a trunk it steps out to fire and back again.
pub fn ambush(mut b: Battle, third: bool, trunk: bool, near: f32, seconds: u64) -> Outcome {
    if third {
        let _ = b.act(&[StepInput::hold(&["v"], 1), StepInput::wait(1)]);
    }
    let (mut planned, mut out) = (0, 0i32);
    while !b.over() && b.player().alive && b.step < seconds * 30 && b.fighters[1..].iter().any(|f| f.alive) {
        let seen = super::senses::people_shown(&b).into_iter().filter(|p| (b.fighters[p.who].x - b.player().x).hypot(b.fighters[p.who].z - b.player().z) < near && p.part > 0.15).min_by(|p, q| p.metres.total_cmp(&q.metres));
        let me = b.player();
        if me.mag < 5 && me.spare > 0 {
            if b.act_unseen(&[StepInput::hold(&["r"], 1), StepInput::wait(95)]).is_err() {
                break;
            }
            continue;
        }
        let act = match seen {
            Some(p) => {
                let (right, up) = super::senses::turn_to_pixel(p.x, p.y, me.pitch);
                let (right, up) = if b.camera() != me.eye() { round_the_shoulder(right, up, me.pitch, p.metres) } else { (right, up) };
                let him = &b.fighters[p.who];
                if trunk && b.blocked(me.eye(), him.chest()) && b.blocked(me.eye(), him.eye()) {
                    // Out on his side of the trunk, a step.
                    if out.abs() > 4 {
                        vec![StepInput::wait(4)]
                    } else {
                        let side = if right >= 0.0 { 1 } else { -1 };
                        out += side;
                        vec![StepInput { repeat: Repeat(5), ..StepInput::hold(&[if side > 0 { "d" } else { "a" }], 1) }]
                    }
                } else {
                    planned += 1;
                    let mut act = head_to(right, up);
                    act.push(StepInput { buttons: vec!["1".into()], repeat: Repeat(1), ..Default::default() });
                    act.push(StepInput { buttons: vec!["0".into(), "1".into()], dy: 4, repeat: Repeat(9), ..Default::default() });
                    act.push(StepInput::wait(3));
                    act
                }
            }
            // Back behind it.
            None if trunk && out != 0 => {
                let side = -out.signum();
                out += side;
                vec![StepInput { repeat: Repeat(5), ..StepInput::hold(&[if side > 0 { "d" } else { "a" }], 1) }]
            }
            None => {
                // Listens for them: the head goes to the nearest within thirty metres, as an ear would have it.
                let nearest = b.fighters[1..].iter().filter(|f| f.alive).map(|f| ((f.x - me.x).hypot(f.z - me.z), (f.x - me.x).atan2(f.z - me.z))).min_by(|p, q| p.0.total_cmp(&q.0));
                let off = nearest.filter(|n| n.0 < 30.0).map_or(0.0, |n| turn_between(me.yaw, n.1));
                let mut act = if off.abs() > 0.3 { head_to(off, -me.pitch) } else { Vec::new() };
                act.push(StepInput::wait(5));
                act
            }
        };
        if b.act_unseen(&act).is_err() {
            break;
        }
    }
    let t = b.truth();
    Outcome { alive: b.player().alive, kills: t.kills, seconds: b.step as f32 / 30.0, planned }
}

/// Runs to its hiding place, ducks and waits there. `None` when it is found, or has no such place: then it fights.
fn lies_low(b: &Battle, kind: u8, spot: &mut Option<(f32, f32)>) -> Option<Vec<StepInput>> {
    let me = b.player();
    let foes = b.fighters[1..].iter().filter(|f| f.alive);
    let near = foes.map(|f| (f.x - me.x).hypot(f.z - me.z)).fold(f32::INFINITY, f32::min);
    let to = match *spot { Some(to) => to, None => *spot.insert(hiding_place(b, kind)?) };
    let (dx, dz) = (to.0 - me.x, to.1 - me.z);
    let ducked = if kind == 1 { 2 } else { 1 };
    let key = if kind == 1 { "z" } else { "c" };
    if dx.hypot(dz) > 0.9 {
        if me.stance != 0 {
            return Some(vec![StepInput::hold(&[key], 1), StepInput::wait(1)]);
        }
        let mut act = with_the_head(turn_between(me.yaw, dx.atan2(dz)), -me.pitch, Vec::new());
        act.push(StepInput { repeat: Repeat(((dx.hypot(dz) / 6.2 * 30.0) as u32).clamp(2, 40)), ..StepInput::hold(&["w", "LeftShift"], 1) });
        return Some(act);
    }
    let found = b.hurt_mark < 45 || near < 6.0;
    match (found, me.stance == ducked) {
        (false, true) => Some(vec![StepInput::wait(12)]),
        (false, false) | (true, true) => Some(vec![StepInput::hold(&[key], 1), StepInput::wait(1)]),
        (true, false) => None,
    }
}

fn b_traces() -> bool {
    std::env::var_os("BATTLE_TRACE").is_some()
}

/// Plays a scene to its end, or for so many seconds.
pub fn play(mut b: Battle, scene: Scene, plan: Plan, senses: &mut dyn Senses, seconds: u64) -> Outcome {
    let mut player = Survivor::of(&b.config);
    player.thinks = 2;
    let (mut frame, mut audio, mut known) = (b.frame(), Vec::new(), 0);
    let (mut planned, mut thrown_at) = (0, None::<u64>);
    let mut spot = None;
    while !b.over() && b.player().alive && b.step < seconds * 30 && b.fighters[1..].iter().any(|f| f.alive) {
        let heard = b.mixer.heard.len();
        let ready = thrown_at.is_none_or(|at| b.step > at + 170);
        let me = b.player();
        let (here, eye) = ([me.x, me.y, me.z], me.eye());
        let sees = b.fighters[1..].iter().any(|f| f.alive && !b.blocked(eye, f.chest()));
        let act = if let (Plan::Best(way), Scene::Outnumbered, true) = (plan, if scene == Scene::Passing { Scene::Outnumbered } else { scene }, b.step > 20) {
            lies_low(&b, way, &mut spot)
        } else if let (Plan::Throws { burns }, true) = (plan, ready && b.step > 20 && !sees && me.grenades > 0 && me.reload_left == 0) {
            b.fighters[1..].iter().find(|f| f.alive).and_then(|f| {
                let at = [f.x, f.y + 0.5, f.z];
                let t = b.best_timed_throw(0, at).filter(|t| t.misses < 2.5)?;
                let mut act = head_to(turn_between(me.yaw, t.yaw), t.pitch - me.pitch);
                act.extend(burns_and_throws(if burns { t.after } else { super::real::FUSE_STEPS }));
                act.extend(head_to(0.0, -t.pitch));
                act.push(StepInput::hold(&["1"], 1));
                Some(act)
            })
        } else if let (Plan::Best(way), true) = (plan, ready && b.step > 20) {
            match scene {
                Scene::Room | Scene::Cover | Scene::Above if !sees && me.grenades > 0 && (scene != Scene::Above || way == 1) => b.fighters[1..].iter().find(|f| f.alive).and_then(|f| {
                    // Where he will be when it bursts, as far as he goes on as he goes now.
                    let (x, z) = f.taken_to_be(b.step, 0, 0.0);
                    let (was, wz) = f.taken_to_be(b.step, 15, 0.0);
                    let at = [x + (x - was).clamp(-1.0, 1.0) * 2.0, f.y + 0.8, z + (z - wz).clamp(-1.0, 1.0) * 2.0];
                    let at = if b.blocked(f.chest(), at) { f.chest() } else { at };
                    let t = b.best_throw(0, LootKind::Grenade, at).filter(|t| t.misses < 3.2)?;
                    Some(with_the_head(turn_between(me.yaw, t.yaw), t.pitch - me.pitch, vec![StepInput::hold(&["5"], 1), StepInput::wait(16)]))
                }),
                Scene::Crossfire if me.smokes > 0 && way > 0 => {
                    let nearest = b.fighters[1..].iter().filter(|f| f.alive).min_by(|p, q| (p.x - me.x).hypot(p.z - me.z).total_cmp(&(q.x - me.x).hypot(q.z - me.z)));
                    nearest.and_then(|f| {
                        let (dx, dz) = (f.x - me.x, f.z - me.z);
                        // A third of the way to him, and on with the fight; or at its own feet, and flat on the ground inside.
                        let part = if way == 1 { (10.0 / dx.hypot(dz)).min(0.4) } else { 0.02 };
                        let (x, z) = (me.x + dx * part, me.z + dz * part);
                        let t = b.best_throw(0, LootKind::Smoke, [x, b.land.surface(x, z) + 0.8, z])?;
                        let mut act = with_the_head(turn_between(me.yaw, t.yaw), t.pitch - me.pitch, vec![StepInput::hold(&["6"], 1), StepInput::wait(16)]);
                        if way == 2 {
                            act.extend([StepInput::hold(&["z"], 1), StepInput::wait(150), StepInput::hold(&["z"], 1)]);
                        }
                        Some(act)
                    })
                }
                Scene::Crossfire if me.smokes > 0 => {
                    let near: Vec<f32> = b.fighters[1..].iter().filter(|f| f.alive && (f.x - me.x).hypot(f.z - me.z) < 90.0).map(|f| (f.x - me.x).atan2(f.z - me.z)).collect();
                    (near.len() > 1).then(|| {
                        // Smoke towards the nearest of them, and away from all under it.
                        let first = b.fighters[1..].iter().filter(|f| f.alive).min_by(|p, q| (p.x - me.x).hypot(p.z - me.z).total_cmp(&(q.x - me.x).hypot(q.z - me.z))).map_or(0.0, |f| (f.x - me.x).atan2(f.z - me.z));
                        let away = (0..16).map(|k| k as f32 * 0.3927).max_by(|a, c| { let far = |w: f32| near.iter().map(|n| turn_between(w, *n).abs()).fold(f32::INFINITY, f32::min); far(*a).total_cmp(&far(*c)) }).unwrap_or(0.0);
                        let mut act = with_the_head(turn_between(me.yaw, first), -0.7 - me.pitch, vec![StepInput::hold(&["6"], 1), StepInput::wait(18)]);
                        act.extend(with_the_head(turn_between(first, away), 0.0, Vec::new()));
                        act.push(StepInput { repeat: Repeat(75), ..StepInput::hold(&["w", "LeftShift"], 1) });
                        act
                    })
                }
                // The third way: only when he looks elsewhere.
                Scene::Above if !sees && (way == 0 || way == 2 && b.fighters[1..].iter().all(|f| !f.alive || turn_between(f.yaw, (me.x - f.x).atan2(me.z - f.z)).abs() > 1.2)) => {
                    let house = b.room_of([here[0], here[1] + 0.2, here[2]]).filter(|r| r.1 == 1).map(|r| r.0);
                    let him = b.fighters[1..].iter().find(|f| f.alive).map(|f| [f.x, f.y, f.z]);
                    house.zip(him).filter(|(_, h)| h[1] < here[1] - 1.5).and_then(|(house, him)| {
                        // Out of the window farthest from him, to come at him from where he does not look.
                        let far = |o: &super::rooms::Opening| (o.at[0] - him[0]).hypot(o.at[2] - him[2]);
                        let o = b.houses[house].openings.iter().filter(|o| o.storey == 1).filter(|o| !b.blocked([here[0], here[1] + 0.6, here[2]], [o.at[0] - o.out.sin() * 0.7, here[1] + 0.6, o.at[2] - o.out.cos() * 0.7])).max_by(|p, q| far(p).total_cmp(&far(q)))?;
                        let (tx, tz) = (o.at[0] - o.out.sin() * 0.7 - here[0], o.at[2] - o.out.cos() * 0.7 - here[2]);
                        let way = tx.atan2(tz);
                        let mut act = with_the_head(turn_between(me.yaw, way), -me.pitch, Vec::new());
                        act.push(StepInput { repeat: Repeat(((tx.hypot(tz) / 4.7 * 30.0) as u32).clamp(1, 60)), ..StepInput::hold(&["w"], 1) });
                        act.extend(with_the_head(turn_between(way, o.out), 0.0, vec![StepInput::hold(&["Space"], 1), StepInput::wait(48)]));
                        // And round to him.
                        let lands = (o.at[0] + o.out.sin() * 0.9, o.at[2] + o.out.cos() * 0.9);
                        act.extend(with_the_head(turn_between(o.out, (him[0] - lands.0).atan2(him[2] - lands.1)), 0.0, vec![StepInput::wait(2)]));
                        Some(act)
                    })
                }
                _ => None,
            }
        } else {
            None
        };
        let shown = match act {
            Some(act) => {
                (planned, thrown_at) = (planned + 1, Some(b.step));
                b.act(&act)
            }
            None => player.turn_of(&mut b, senses, &frame, &audio, known, told(false), b_traces()),
        };
        let Ok(shown) = shown else { break };
        (frame, audio, known) = (shown.frame, shown.audio, heard);
    }
    // Who falls to a grenade that is still on its way has not won.
    if b.player().alive && !b.flying.is_empty() {
        let _ = b.act(&[StepInput::wait(170)]);
    }
    let t = b.truth();
    Outcome { alive: b.player().alive, kills: t.kills, seconds: b.step as f32 / 30.0, planned }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_grenade_held_back_bursts_as_it_comes_there_and_one_held_too_long_in_the_hand() {
        let ground = |seed: u64| -> Battle {
            let mut b = super::super::gun_drills::ground(seed, BattleConfig { throwables: true, real: true, like: true, ..BattleConfig::default() }, 300.0);
            let at = (0..400).map(|k| (40.0 + (k * 37 % 220) as f32, 40.0 + (k * 91 % 220) as f32)).find(|p| b.free(p.0, p.1) && b.free(p.0, p.1 + 26.0) && b.land.height(p.0, p.1) > 1.0 && b.land.height(p.0, p.1 + 26.0) > 1.0 && b.straight(*p, (p.0, p.1 + 26.0))).unwrap();
            b.set_down(at.0, at.1, 0.0);
            b.stand(1, (at.0, at.1 + 26.0), 0);
            b.fighters[1].stays_put();
            b.fighters[1].armed = false;
            (b.fighters[0].grenades, b.fighters[0].armed, b.fighters[0].mag, b.fighters[0].spare) = (2, true, 5, 90);
            // Set down somewhere he is taken to have run there, and a throw takes that along.
            b.act_unseen(&[StepInput::wait(20)]).unwrap();
            b
        };
        let mut hurt = 0;
        for seed in 0..6 {
            let mut b = ground(seed);
            let him = b.fighters[1].clone();
            let t = b.best_timed_throw(0, [him.x, him.y + 0.5, him.z]).unwrap();
            assert!(t.misses < 2.0 && (20..110).contains(&t.after), "{t:?}");
            let me = b.player().clone();
            b.act_unseen(&head_to(turn_between(me.yaw, t.yaw), t.pitch - me.pitch)).unwrap();
            let act = burns_and_throws(t.after);
            b.act_unseen(&act).unwrap();
            assert_eq!((b.player().grenades, b.player().mag, b.player().reload_left), (1, 5, 0), "`r` was for the fuse");
            assert_eq!(b.flying.len(), 1);
            let (mut waits, mut last) = (0, [0.0; 3]);
            while !b.flying.is_empty() {
                last = b.flying[0].at;
                // He is not to walk off from what is asked.
                (b.fighters[1].x, b.fighters[1].y, b.fighters[1].z) = (him.x, him.y, him.z);
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
                waits += 1;
            }
            assert!(waits + 4 <= t.after + 4 && waits + 12 > t.after, "{waits} steps in the air and not {}", t.after);
            assert!((last[0] - him.x).hypot(last[2] - him.z) < 3.0, "{last:?} and he at {} {}", him.x, him.z);
            hurt += u32::from(b.fighters[1].health < 60.0 || !b.fighters[1].alive);
            assert_eq!(b.player().health, 100.0);
        }
        assert!(hurt >= 5, "{hurt} of 6 hit");
        // Not let go.
        let mut b = ground(3);
        let holds = |keys: &[&str], steps: u32| StepInput { buttons: vec!["0".into()], ..StepInput::hold(keys, steps) };
        b.act_unseen(&[StepInput::hold(&["5"], 1), StepInput::wait(2), holds(&[], 2), holds(&["r"], 1)]).unwrap();
        for _ in 0..3 {
            b.act_unseen(&[holds(&[], 48)]).unwrap();
        }
        assert!(b.player().alive);
        b.act_unseen(&[holds(&[], 9)]).unwrap();
        assert!(!b.player().alive || b.player().health < 30.0, "{}", b.player().health);
        // With the pin out alone nothing burns.
        let mut b = ground(4);
        b.act_unseen(&[StepInput::hold(&["5"], 1), StepInput::wait(2), holds(&[], 60), holds(&[], 60), holds(&[], 60)]).unwrap();
        assert!(b.player().health == 100.0 && b.player().grenades == 2);
    }
}
