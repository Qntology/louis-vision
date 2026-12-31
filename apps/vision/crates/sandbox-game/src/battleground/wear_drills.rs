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
    /// Six metres apart at night in a house whose lamp burns.
    LitRoom,
    /// Outside at night, twenty metres apart, with a cloud of smoke beside the line between them that hides each from bare eyes.
    Smoke,
}

impl Scene {
    pub const ALL: [Scene; 8] = [Scene::Open { night: false }, Scene::Open { night: true }, Scene::Room { night: false }, Scene::Room { night: true }, Scene::Stunned, Scene::Lamps, Scene::LitRoom, Scene::Smoke];

    fn is_dark(self) -> bool {
        matches!(self, Scene::Open { night: true } | Scene::Room { night: true } | Scene::Lamps | Scene::LitRoom | Scene::Smoke)
    }
}

/// What the one has beyond the other.
#[derive(Clone, Copy, Debug, Default)]
pub struct Dress {
    pub gear: Gear,
    /// He never takes it off or puts it on, whatever he would do himself. Else he begins with what he wants before his eyes in that light.
    pub keeps: bool,
    /// The level of the other one's helmet; 0: the second, as his own.
    pub others_helmet: u8,
}

impl Dress {
    pub fn with(place: usize, kind: u8, before: Before) -> Self {
        let mut has = [0; PLACES];
        has[place] = kind;
        Dress { gear: Gear { has, before, charge: super::night_sights::lasts(has[super::wear::NIGHT]), ..Gear::default() }, ..Dress::default() }
    }

    pub fn kept(self) -> Self {
        Dress { keeps: true, ..self }
    }
}

/// The rules of the closest look with everything that is worn.
pub fn rules(dark: f32) -> BattleConfig {
    BattleConfig { size_m: 800.0, bots: 2, bots_play: Level::High, like: false, streamed: false, dark, eyes_come_back: true, eyewear: true, earwear: true, night_sights: true, ..BattleConfig::official_close() }
}

/// Whether he who wears it wins; None: nobody within a minute and a half, or both. `who`: 1 or 2 wears it.
pub fn duel(seed: u64, scene: Scene, dress: Dress, who: usize) -> Option<bool> {
    let mut b = Battle::new(seed ^ 0x7765_6172, BattleConfig { lamps_break: scene == Scene::LitRoom, ..rules(if scene.is_dark() { 1.0 } else { 0.0 }) });
    (b.config.like, b.goes_on, b.fighters[0].alive) = (true, true, false);
    let whole = Zone { x: 400.0, z: 400.0, r: 500.0 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    b.loot.clear();
    b.lying.clear();
    let (mine, his) = [(0.2, 3.0), (3.0, 0.2), (1.6, 1.6)][(seed % 3) as usize];
    let room = matches!(scene, Scene::Room { .. } | Scene::LitRoom);
    let (one, other, floor, turns) = if room {
        let homes: Vec<_> = b.houses.iter().filter(|h| h.openings.iter().all(|o| !o.window) && h.hi[0] - h.lo[0] > 8.4).map(|h| (h.lo, h.hi, h.floor)).collect();
        let (lo, hi, floor) = *homes.get(seed as usize / 3 % homes.len().max(1))?;
        let (x, z) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
        ((x - 3.0, z), (x + 3.0, z), Some(floor), (mine, his))
    } else {
        let far = match scene { Scene::Stunned => 12.0, Scene::Lamps => 8.0, Scene::Smoke => 20.0, _ => 25.0 + 4.0 * (seed % 10) as f32 };
        let near = matches!(scene, Scene::Stunned | Scene::Lamps | Scene::Smoke);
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
            if !dress.keeps {
                // As he would have come there.
                let light = match scene { Scene::Room { night: true } => super::wear::Light::Black, Scene::Room { .. } => super::wear::Light::Dark, Scene::LitRoom => super::wear::Light::Day, s if s.is_dark() => super::wear::Light::Dark, _ => super::wear::Light::Day };
                f.kit.gear.before = dress.gear.wishes(light, f.has_a_tube() && (room || dress.gear.has[super::wear::NIGHT] != super::night_sights::DIGITAL));
            }
        }
    }
    if scene == Scene::LitRoom {
        // Every one of them: they stand in one of these houses.
        b.house_lamps.all.iter_mut().for_each(|l| l.burns = true);
    }
    if scene == Scene::Smoke {
        // Three metres beside the middle, to one side or the other.
        let side = if seed % 2 == 0 { 3.0 } else { -3.0 };
        let (x, z) = ((one.0 + other.0) / 2.0 + side * to.cos(), (one.1 + other.1) / 2.0 - side * to.sin());
        let y = b.land.height(x, z);
        b.clouds.push(super::world::Cloud { at: [x, y + 1.5, z], age: 200 });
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

/// Somebody 8 to 45 m before the player in the open, in its picture, to ask its learned eye about: what the player wears is put on by whoever asks.
pub fn before_it(seed: u64, dark: f32) -> Option<Battle> {
    let mut b = super::cover_drills::place(seed, rules(dark));
    let me = b.player().clone();
    for _ in 0..60 {
        let (off, far) = (b.dice(-0.28, 0.28), b.dice(8.0, 45.0));
        let (x, z) = (me.x + (me.yaw + off).sin() * far, me.z + (me.yaw + off).cos() * far);
        if !b.free(x, z) || b.land.height(x, z) < 0.5 {
            continue;
        }
        b.stand(1, (x, z), 0);
        b.fighters[1].alive = true;
        b.fighters[1].yaw = b.dice(-3.1, 3.1);
        b.fighters[0].puts(super::world::LootKind::Helmet, Some(super::armour::Kit::new(super::world::LootKind::Helmet, 2)));
        // By day and with bare eyes he is seen: then only the light is asked about.
        b.config.dark = 0.0;
        let there = !super::senses::told_sights(&b, super::senses::SightKind::Person).is_empty();
        b.config.dark = dark;
        if there {
            return Some(b);
        }
    }
    None
}

/// What putting the lamp of a room out does, for one house with windows at night.
#[derive(Clone, Copy, Debug, Default)]
pub struct LampOut {
    /// Places outside from where a bare eye has a clear line to somebody in the room; from how many it makes him out while the lamp burns, and when it is out.
    pub lines: u32,
    pub lit: u32,
    pub out: u32,
    /// Seconds a bot of the best level needs to know him for what he is, of what it needs by day, with the lamp and without.
    pub slow: [f32; 2],
    /// Bots of the lower levels 10 to 58 m away who learn of somebody by a silenced round into the lamp, and by the same round when no glass is there.
    pub bots: u32,
    pub told: [u32; 2],
}

pub fn lamp_out(seed: u64) -> Option<LampOut> {
    use super::house_lamps::Fixture;
    let mut b = Battle::new(seed ^ 0x6c61_6d70, BattleConfig { lamps_break: true, bots: 1, ..rules(1.0) });
    (b.config.like, b.goes_on, b.third) = (true, true, false);
    b.loot.clear();
    b.lying.clear();
    let whole = Zone { x: 400.0, z: 400.0, r: 500.0 };
    (b.zone, b.next_zone, b.phase_left) = (whole, whole, 30 * 600);
    let homes: Vec<usize> = (0..b.houses.len()).filter(|n| { let h = &b.houses[*n]; h.storeys == 1 && h.openings.iter().any(|o| o.window) }).collect();
    let n = *homes.get(seed as usize % homes.len().max(1))?;
    let k = b.house_lamps.all.iter().position(|l| l.house as usize == n && l.kind != Fixture::Wall)?;
    let (at, floor, openings) = (b.house_lamps.all[k].at, b.houses[n].floor, b.houses[n].openings.clone());
    b.set_down(at[0] + 1.6, at[2] + 0.4, 0.0);
    b.fighters[0].y = floor;
    let mut ends = LampOut::default();
    for lit in [true, false] {
        b.house_lamps.all[k].burns = lit;
        ends.slow[usize::from(!lit)] = b.slower_in_the_dark(1, 0);
        for o in openings.iter().filter(|o| o.window) {
            for far in [8.0f32, 15.0, 25.0, 40.0] {
                for aside in [-0.2f32, 0.0, 0.2] {
                    let (x, z) = (o.at[0] + (o.out + aside).sin() * far, o.at[2] + (o.out + aside).cos() * far);
                    if !b.free(x, z) || b.land.height(x, z) < 0.5 {
                        continue;
                    }
                    b.stand(1, (x, z), 0);
                    b.fighters[1].yaw = (b.fighters[0].x - x).atan2(b.fighters[0].z - z);
                    if b.blocked(b.fighters[1].eye(), b.fighters[0].chest()) {
                        continue;
                    }
                    ends.lines += u32::from(lit);
                    *(if lit { &mut ends.lit } else { &mut ends.out }) += u32::from(b.sees(1, 0, 95.0));
                }
            }
        }
    }
    for glass in [true, false] {
        for turn in 0..4 {
            let mut b = b.clone();
            b.house_lamps.all[k].burns = true;
            if !glass {
                b.house_lamps.all[k].broke = Some(0);
            }
            b.step = 500;
            let far = b.dice(10.0, 58.0);
            let way = b.dice(-3.1, 3.1);
            let (x, z) = (at[0] + way.sin() * far, at[2] + way.cos() * far);
            if !b.free(x, z) || b.room_of([x, b.land.surface(x, z) + 0.3, z]).is_some() {
                continue;
            }
            b.stand(1, (x, z), 0);
            // Two of four look to the house.
            b.fighters[1].yaw = if turn < 2 { way + std::f32::consts::PI } else { way };
            b.fighters[1].armed = true;
            // Those of the best level hear a silenced rifle from everywhere here; these do not.
            b.fighters[1].mind.level = if turn % 2 == 0 { Level::Low } else { Level::Middle };
            let eye = b.player().eye();
            let (dx, dy, dz) = (at[0] - eye[0], at[1] - eye[1], at[2] - eye[2]);
            let me = &mut b.fighters[0];
            (me.armed, me.mag, me.yaw, me.pitch) = (true, 30, dx.atan2(dz), (dy / dx.hypot(dz)).atan());
            me.kit.parts = Parts::default().with(super::kit::MUZZLE, super::kit::SILENCER);
            b.fire(0, 0.0);
            // What it knows after a third of a second, and not of what it comes to see.
            (0..10).for_each(|_| b.advance(&StepInput::wait(1)));
            ends.bots += u32::from(glass);
            ends.told[usize::from(!glass)] += u32::from(b.fighters[1].mind.known.is_some());
        }
    }
    Some(ends)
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
    fn a_lamp_shot_out_hides_a_room_from_outside_and_tells_who_is_near() {
        let all: Vec<LampOut> = (0..12).filter_map(lamp_out).collect();
        let sum = |f: &dyn Fn(&LampOut) -> u32| all.iter().map(f).sum::<u32>();
        let (lines, lit, out) = (sum(&|a| a.lines), sum(&|a| a.lit), sum(&|a| a.out));
        println!("{lines} lines into a room, seen lit {lit}, dark {out}; of {} bots told {} and {}", sum(&|a| a.bots), sum(&|a| a.told[0]), sum(&|a| a.told[1]));
        assert!(lines > 60 && lit * 10 > lines * 9 && out * 3 < lit * 2 && all.iter().all(|a| a.slow[0] < a.slow[1]));
        assert!(sum(&|a| a.told[0]) > sum(&|a| a.told[1]));
    }

    #[test]
    fn dark_glasses_win_after_a_stun_grenade_and_not_when_kept_on_in_the_dark() {
        let shades = Dress::with(EYES, SHADES, Before::Shades);
        let (stunned, dark) = (wins(500, 40, Scene::Stunned, shades), wins(500, 40, Scene::Open { night: true }, shades.kept()));
        println!("stunned {stunned:?}, kept on at night {dark:?}");
        assert!(stunned.0 - stunned.1 > 0.5 && dark.0 + dark.1 < 0.5, "{stunned:?} {dark:?}");
    }
}
