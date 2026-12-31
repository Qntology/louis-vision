//! What the things of wear.rs are worth: two bots of the best level alone, alike but for what one of them wears, in the open and in a room without windows, by
//! day and at night. The same seed is played twice, each of the two wearing it once: without anything worn exactly half of all is won.

use super::kit::{Parts, LAMP, RAIL};
use super::wear::{Before, Gear, PLACES};
use super::world::{Battle, Zone};
use super::{BattleConfig, Level, StepInput, STEPS_PER_S};

/// Where the two meet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    /// 25 to 61 m apart outside, neither facing the other.
    Open { night: bool },
    /// Six metres apart in a house without windows. Without lamps on their guns: two of the bots who shine into each other's eyes there stand blind for ever.
    Room { night: bool },
    /// Twelve metres apart outside by day, and a stun grenade goes off between them.
    Stunned,
    /// Outside at night eight metres apart, face to face, each with his lamp on.
    Lamps,
}

impl Scene {
    pub const ALL: [Scene; 6] = [Scene::Open { night: false }, Scene::Open { night: true }, Scene::Room { night: false }, Scene::Room { night: true }, Scene::Stunned, Scene::Lamps];

    fn is_dark(self) -> bool {
        matches!(self, Scene::Open { night: true } | Scene::Room { night: true } | Scene::Lamps)
    }
}

/// What the one has beyond the other.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dress {
    pub gear: Gear,
    /// He never takes it off or puts it on, whatever he would do himself.
    pub keeps: bool,
    /// The level of the other one's helmet; 0: the second, as his own.
    pub others_helmet: u8,
}

impl Dress {
    pub fn with(place: usize, kind: u8, before: Before) -> Self {
        let mut has = [0; PLACES];
        has[place] = kind;
        Dress { gear: Gear { has, before, ..Gear::default() }, ..Dress::default() }
    }

    pub fn kept(self) -> Self {
        Dress { keeps: true, ..self }
    }
}

/// The rules of the closest look with everything that is worn.
pub fn rules(dark: f32) -> BattleConfig {
    BattleConfig { size_m: 800.0, bots: 2, bots_play: Level::High, like: false, streamed: false, dark, eyes_come_back: true, eyewear: true, earwear: true, ..BattleConfig::official_close() }
}

/// Whether he who wears it wins; None: nobody within a minute and a half, or both. `who`: 1 or 2 wears it.
pub fn duel(seed: u64, scene: Scene, dress: Dress, who: usize) -> Option<bool> {
    let mut b = Battle::new(seed ^ 0x7765_6172, rules(if scene.is_dark() { 1.0 } else { 0.0 }));
    (b.config.like, b.goes_on, b.fighters[0].alive) = (true, true, false);
    let whole = Zone { x: 400.0, z: 400.0, r: 500.0 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    b.loot.clear();
    b.lying.clear();
    let (mine, his) = [(0.2, 3.0), (3.0, 0.2), (1.6, 1.6)][(seed % 3) as usize];
    let room = matches!(scene, Scene::Room { .. });
    let (one, other, floor, turns) = if room {
        let homes: Vec<_> = b.houses.iter().filter(|h| h.openings.iter().all(|o| !o.window) && h.hi[0] - h.lo[0] > 8.4).map(|h| (h.lo, h.hi, h.floor)).collect();
        let (lo, hi, floor) = *homes.get(seed as usize / 3 % homes.len().max(1))?;
        let (x, z) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
        ((x - 3.0, z), (x + 3.0, z), Some(floor), (mine, his))
    } else {
        let far = match scene { Scene::Stunned => 12.0, Scene::Lamps => 8.0, _ => 25.0 + 4.0 * (seed % 10) as f32 };
        let near = matches!(scene, Scene::Stunned | Scene::Lamps);
        let (one, other) = (0..4000).find_map(|_| {
            let (x, z, way) = (b.dice(60.0, 740.0), b.dice(60.0, 740.0), b.dice(-3.1, 3.1));
            let (p, q) = ((x, z), (x + way.sin() * far, z + way.cos() * far));
            let y = |p: (f32, f32)| b.land.height(p.0, p.1);
            (b.free(p.0, p.1) && b.free(q.0, q.1) && y(p) > 0.8 && y(q) > 0.8 && (!near || !b.blocked([p.0, y(p) + 1.6, p.1], [q.0, y(q) + 1.2, q.1]))).then_some((p, q))
        })?;
        (one, other, None, if near { (0.0, 0.0) } else { (mine, his) })
    };
    let to = (other.0 - one.0).atan2(other.1 - one.1);
    for (i, at, goal, yaw) in [(1, one, other, to + turns.0), (2, other, one, to + std::f32::consts::PI + turns.1)] {
        b.stand(i, at, 0);
        let f = &mut b.fighters[i];
        (f.y, f.yaw, f.pitch, f.armed, f.gun, f.mag, f.spare, f.medkits, f.goal) = (floor.unwrap_or(f.y), yaw, 0.0, true, 0, 30, 90, 1, goal);
        f.mind.habits = Level::High.habits();
        f.kit.parts = if room { Parts::default() } else { Parts::default().with(RAIL, LAMP) };
        f.kit.lamp_on = scene == Scene::Lamps;
        f.puts(super::world::LootKind::Helmet, Some(super::armour::Kit::new(super::world::LootKind::Helmet, if i != who && dress.others_helmet > 0 { dress.others_helmet } else { 2 })));
        f.stays_put();
        if i == who {
            f.kit.gear = dress.gear;
        }
    }
    if scene == Scene::Stunned {
        // As it would be six metres before each.
        (1..=2).for_each(|i| b.stuns(i, 4.15));
    }
    while b.step < 90 * u64::from(STEPS_PER_S) {
        if dress.keeps {
            b.fighters[who].kit.gear.before = dress.gear.before;
        }
        b.advance(&StepInput::wait(1));
        b.mixer.forget();
        if b.step % 240 == 0 {
            let at = [1, 2].map(|i| (b.fighters[i].x, b.fighters[i].z));
            (b.fighters[1].goal, b.fighters[2].goal) = (at[1], at[0]);
        }
        match (b.fighters[who].alive, b.fighters[3 - who].alive) {
            (true, false) => return Some(true),
            (false, true) => return Some(false),
            (false, false) => return None,
            _ => {}
        }
    }
    None
}

/// Of so many seeds, each played both ways: the part he wins who wears it, how far that may be off, and of how many.
pub fn wins(first: u64, seeds: u64, scene: Scene, dress: Dress) -> (f32, f32, u32) {
    use rayon::prelude::*;
    let (won, ended) = (first..first + seeds).into_par_iter().map(|s| {
        let both = [1, 2].map(|who| duel(s, scene, dress, who));
        (both.iter().filter(|e| **e == Some(true)).count() as u32, both.iter().flatten().count() as u32)
    }).reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    let part = won as f32 / ended.max(1) as f32;
    (part, (part * (1.0 - part) / ended.max(1) as f32).sqrt(), ended)
}

#[cfg(test)]
mod tests {
    use super::super::wear::{EYES, SHADES};
    use super::*;

    #[test]
    fn without_anything_worn_half_is_won() {
        for scene in Scene::ALL {
            let (part, _, ended) = wins(40, 6, scene, Dress::default());
            assert!(part == 0.5 && ended % 2 == 0, "{scene:?}: {part} of {ended}");
        }
    }

    #[test]
    fn dark_glasses_win_after_a_stun_grenade_and_not_when_kept_on_in_the_dark() {
        let shades = Dress::with(EYES, SHADES, Before::Shades);
        let (stunned, dark) = (wins(500, 40, Scene::Stunned, shades), wins(500, 40, Scene::Open { night: true }, shades.kept()));
        println!("stunned {stunned:?}, kept on at night {dark:?}");
        assert!(stunned.0 - stunned.1 > 0.5 && dark.0 + dark.1 < 0.5, "{stunned:?} {dark:?}");
    }
}
