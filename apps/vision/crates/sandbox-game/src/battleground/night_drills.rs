//! What a lamp on a gun is good for at night, and what it costs. Two questions: how often somebody is hit who shows a lamp, by how far off he is and where it
//! shines, beside one who shows none; and who wins, one against one at night, by when the player puts his lamp on.
//!
//! The user's rule (2027-01-01): a lamp gives him away who holds it, and who has it in his face hits less.

use super::kit::{Parts, LAMP, RAIL};
use super::own_kit::LampBy;
use super::senses::Senses;
use super::survivor::{play_on, Survivor, Told};
#[cfg(test)]
use super::world::turn_between;
use super::world::{Battle, LootKind, Zone};
use super::{BattleConfig, Level, StepInput, STEPS_PER_S};

/// What he who is shot at does with his lamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shines {
    Off,
    /// Into the face of him who shoots.
    AtHim,
    /// Forty degrees past him, as one who searches elsewhere.
    Past,
}

pub fn rules(dark: f32) -> BattleConfig {
    BattleConfig { size_m: 800.0, bots: 1, bots_play: Level::High, like: false, streamed: false, dark, graded: true, lamps_draw_fire: true, lamps: true, ..BattleConfig::official_close() }
}

fn begins(seed: u64, dark: f32) -> Battle {
    let mut b = Battle::new(seed ^ 0x6e69_6768, rules(dark));
    (b.config.like, b.goes_on, b.air) = (true, true, None);
    let whole = Zone { x: 400.0, z: 400.0, r: 500.0 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    b.loot.clear();
    b.lying.clear();
    b
}

fn arms(b: &mut Battle, i: usize, lamp: bool) {
    let f = &mut b.fighters[i];
    (f.armed, f.gun, f.mag, f.spare, f.medkits, f.pitch) = (true, 0, 30, 90, 1, 0.0);
    f.kit.parts = if lamp { Parts::default().with(RAIL, LAMP) } else { Parts::default() };
    f.puts(LootKind::Helmet, Some(super::armour::Kit::new(LootKind::Helmet, 2)));
    f.stays_put();
}

/// What came of ten seconds in which somebody stood there.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shot {
    pub rounds: u32,
    pub hits: u32,
    /// Seconds until he was hit first; ten if he never was.
    pub first: f32,
}

/// A bot of the best level looks his way for ten seconds on a bare plain, `far` metres off. He stands, and is hit without falling.
pub fn shot_at(seed: u64, dark: f32, far: f32, shines: Shines) -> Shot {
    let mut b = begins(seed, dark);
    b.green = None;
    b.clear_field();
    b.stand(0, (400.0, 400.0), 0);
    b.stand(1, (400.0, 400.0 + far), 0);
    arms(&mut b, 0, true);
    arms(&mut b, 1, false);
    b.fighters[1].yaw = std::f32::consts::PI;
    b.fighters[1].goal = (400.0, 400.0);
    let mut out = Shot { first: 10.0, ..Shot::default() };
    for _ in 0..10 * STEPS_PER_S {
        let to = (b.fighters[1].x - 400.0).atan2(b.fighters[1].z - 400.0);
        let me = &mut b.fighters[0];
        (me.health, me.raised, me.yaw, me.kit.lamp_on) = (100.0, 1.0, to + if shines == Shines::Past { 0.7 } else { 0.0 }, shines != Shines::Off);
        me.puts(LootKind::Helmet, Some(super::armour::Kit::new(LootKind::Helmet, 2)));
        let mag = b.fighters[1].mag;
        b.advance(&StepInput::wait(1));
        b.mixer.forget();
        out.rounds += u32::from(b.fighters[1].mag < mag);
        if b.fighters[0].health < 100.0 || !b.fighters[0].alive {
            out.hits += 1;
            out.first = out.first.min(b.step as f32 / STEPS_PER_S as f32);
        }
        if !b.fighters[0].alive {
            (b.fighters[0].alive, b.fighters[0].fell) = (true, None);
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fought {
    pub alive: bool,
    pub won: bool,
    pub seconds: f32,
    /// Seconds his lamp was on.
    pub lit_s: f32,
    /// Seconds the other one was so blind that he could not see him.
    pub blinded_s: f32,
}

/// The two of a duel at night, 12 to 45 m apart where the island has houses, trees and hills, or `near` 6 to 17 m; both with a lamp on the rail. None: no
/// place for them.
/// `facing`: each has the other before him from the first step, as round a corner or through a door.
pub fn set(seed: u64, near: bool, facing: bool) -> Option<Battle> {
    let mut b = begins(seed, 1.0);
    let far = if near { 6.0 + (seed % 12) as f32 } else { 12.0 + 3.0 * (seed % 12) as f32 };
    let (one, other) = (0..4000).find_map(|_| {
        let (x, z, way) = (b.dice(60.0, 740.0), b.dice(60.0, 740.0), b.dice(-3.1, 3.1));
        let (p, q) = ((x, z), (x + way.sin() * far, z + way.cos() * far));
        (b.free(p.0, p.1) && b.free(q.0, q.1) && b.land.height(p.0, p.1) > 0.8 && b.land.height(q.0, q.1) > 0.8 && (!facing || !b.blocked([p.0, b.land.height(p.0, p.1) + 1.6, p.1], [q.0, b.land.height(q.0, q.1) + 1.3, q.1]))).then_some((p, q))
    })?;
    let to = (other.0 - one.0).atan2(other.1 - one.1);
    let (mine, his) = if facing { (0.05, 0.05) } else { [(0.2, 3.0), (3.0, 0.2), (1.6, 1.6)][(seed % 3) as usize] };
    b.set_down(one.0, one.1, to + mine);
    b.stand(1, other, 0);
    arms(&mut b, 0, true);
    arms(&mut b, 1, true);
    (b.fighters[1].yaw, b.fighters[1].goal) = (to + std::f32::consts::PI + his, one);
    b.fighters[1].mind.habits = Level::High.habits();
    Some(b)
}

/// One against one at night, a minute at most. Told everything it needs no picture, only how light it is where it stands.
pub fn duel(mut b: Battle, by: LampBy, senses: &mut dyn Senses, told: Told) -> Result<Fought, String> {
    let mut player = Survivor::of(&b.config);
    player.lights_by(by);
    let mut out = Fought::default();
    let blind = told.people && told.ways && told.sounds;
    let each = 1.0 / STEPS_PER_S as f32;
    while b.step < 60 * u64::from(STEPS_PER_S) && b.player().alive && b.fighters[1].alive {
        let (was, until) = (b.step, b.step + 1);
        if blind {
            b.signs_only = true;
            player.knows_the_light(b.light_at(b.player().eye()));
        }
        play_on(&mut b, &mut player, senses, until, told, false)?;
        let went = (b.step - was) as f32 * each;
        out.lit_s += if b.lamp_of(b.me).is_some() { went } else { 0.0 };
        out.blinded_s += if b.fighters[1].kit.dazzled > super::lamp::BLIND_THERE { went } else { 0.0 };
        if b.step / 240 != was / 240 {
            b.fighters[1].goal = (b.player().x, b.player().z);
        }
    }
    (out.alive, out.won, out.seconds) = (b.player().alive, !b.fighters[1].alive, b.step as f32 * each);
    Ok(out)
}

/// Where somebody has to look to have the other before him, for tests.
#[cfg(test)]
fn off(b: &Battle, i: usize, j: usize) -> f32 {
    let (a, c) = (&b.fighters[i], &b.fighters[j]);
    turn_between(a.yaw, (c.x - a.x).atan2(c.z - a.z))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(far: f32, shines: Shines) -> (f32, f32) {
        let all: Vec<Shot> = (0..10).map(|s| shot_at(990_800 + s, 1.0, far, shines)).collect();
        let sum = |f: &dyn Fn(&Shot) -> f32| all.iter().map(f).sum::<f32>();
        (sum(&|s| s.hits as f32) / 10.0, sum(&|s| s.hits as f32) / sum(&|s| s.rounds as f32).max(1.0))
    }

    #[test]
    fn a_lamp_gives_him_away_from_afar_and_shields_him_near_by() {
        // From where nobody would be seen in the dark a lamp draws rounds, also when it looks past.
        let first = |far: f32, shines: Shines| (0..10).map(|s| shot_at(990_800 + s, 1.0, far, shines).first).sum::<f32>() / 10.0;
        for far in [50.0, 70.0] {
            let (off, on) = (first(far, Shines::Off), first(far, Shines::AtHim));
            println!("{far} m: hit first after {off:.1} s with it off, {on:.1} s with it on");
            assert!(on < off * 0.6, "{far} m: {off} {on}");
        }
        // Near by who has it in his face fires on, and hits less often.
        for far in [8.0, 14.0] {
            let (off, on) = (of(far, Shines::Off), of(far, Shines::AtHim));
            println!("{far} m: hit {} times, {:.2} of the rounds, with it off; {} times, {:.2} with it in his face", off.0, off.1, on.0, on.1);
            assert!(on.1 < off.1 * 0.7 && on.0 < off.0 * 0.7 && on.0 > 0.0, "{far} m: {off:?} {on:?}");
        }
    }

    #[test]
    fn nobody_fires_at_a_light_by_the_rules_of_before() {
        let fired = |draws: bool| {
            let mut b = begins(5, 1.0);
            (b.green, b.config.lamps_draw_fire) = (None, draws);
            b.clear_field();
            b.stand(0, (400.0, 400.0), 0);
            b.stand(1, (400.0, 470.0), 0);
            arms(&mut b, 0, true);
            arms(&mut b, 1, false);
            (b.fighters[1].yaw, b.fighters[0].kit.lamp_on, b.fighters[0].raised) = (std::f32::consts::PI, true, 1.0);
            (b.fighters[1].goal, b.fighters[0].yaw) = ((400.0, 400.0), 0.0);
            (0..150).for_each(|_| b.advance(&StepInput::wait(1)));
            (b.fighters[1].fired_at.is_some(), off(&b, 1, 0).abs() < 0.2)
        };
        assert_eq!((fired(true), fired(false)), ((true, true), (false, true)), "it turns to it by both");
    }
}
