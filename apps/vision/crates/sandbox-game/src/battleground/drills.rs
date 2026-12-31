//! Short tasks that ask for one skill each, at three levels, on the same island matches are played on: a whole match says
//! that something was lost, a drill says what. The player is not told that it is a drill.

use serde::Serialize;

use super::bots::Level;
use super::senses::Senses;
use super::sound::SoundKind;
use super::survivor::{play_on, Survivor, Told};
use super::world::{turn_between, Battle, LootKind, Solid, Zone};
use super::BattleConfig;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Drill {
    /// Somebody out of sight shoots three times: does it look to him before eight seconds are over, and stay?
    Source,
    /// One against one, both armed.
    Duel,
    /// Into a house for a rifle, and away again when the zone calls.
    House,
    /// Outside the next zone when the clock runs: inside in time, alive.
    Zone,
}

impl Drill {
    pub const ALL: [Drill; 4] = [Drill::Source, Drill::Duel, Drill::House, Drill::Zone];

    pub fn from_id(id: &str) -> Option<Drill> {
        Drill::ALL.into_iter().find(|d| d.id() == id)
    }

    pub fn id(self) -> &'static str {
        match self {
            Drill::Source => "source",
            Drill::Duel => "duel",
            Drill::House => "house",
            Drill::Zone => "zone",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DrillEnd {
    pub drill: Drill,
    pub level: Level,
    pub seed: u64,
    pub passed: bool,
    pub seconds: f32,
    /// How far from passing, in the words of the drill.
    pub how: String,
}

/// 0, 1, 2 for low, middle, high.
fn rank(level: Level) -> usize {
    match level {
        Level::Middle | Level::Mixed => 1,
        Level::High => 2,
        _ => 0,
    }
}

impl Battle {
    /// A free dry place at `far` metres from another in some direction.
    fn spot(&mut self, from: (f32, f32), far: (f32, f32)) -> Option<(f32, f32)> {
        (0..300).find_map(|_| {
            let (way, d) = (self.rng.range_f32(-3.14, 3.14), self.rng.range_f32(far.0, far.1));
            let (x, z) = (from.0 + way.sin() * d, from.1 + way.cos() * d);
            (self.free(x, z) && self.land.height(x, z) > 0.6).then_some((x, z))
        })
    }

    fn put(&mut self, i: usize, at: (f32, f32), yaw: f32) {
        let y = self.land.height(at.0, at.1);
        let f = &mut self.fighters[i];
        (f.x, f.y, f.z, f.yaw, f.pitch, f.swims, f.alive, f.health) = (at.0, y, at.1, yaw, 0.0, false, true, 100.0);
        f.stays_put();
    }

    fn arm(&mut self, i: usize, spare: u32) {
        let f = &mut self.fighters[i];
        (f.armed, f.mag, f.spare) = (true, 30, spare);
    }
}

/// One against one, both armed, before the first step: a third of the time the player sees him first, a third he sees it first, else neither.
pub fn duel(seed: u64, level: Level) -> Result<Battle, String> {
    let mut game = empty_island(seed, level, 1);
    let at = place_player(&mut game)?;
    set_duel(&mut game, seed, at)?;
    Ok(game)
}

pub(super) fn set_duel(game: &mut Battle, seed: u64, at: (f32, f32)) -> Result<(), String> {
    game.loot.clear();
    game.lying.clear();
    game.arm(0, 60);
    let foe = game.spot(at, (25.0, 60.0)).ok_or("no place for the other")?;
    let to = (foe.0 - at.0).atan2(foe.1 - at.1);
    let (mine, his) = [(0.2, 3.0), (3.0, 0.2), (1.6, 1.6)][(seed % 3) as usize];
    game.fighters[game.me].yaw = to + mine;
    game.put(1, foe, to + 3.14 + his);
    game.arm(1, 60);
    game.fighters[1].goal = at;
    Ok(())
}

/// What happened to the player among several, who also fight each other.
#[derive(Clone, Debug, Default, Serialize)]
pub struct CrowdEnd {
    pub foes: u32,
    pub seed: u64,
    pub alive: bool,
    pub kills: u32,
    pub seconds: f32,
    /// Seconds in which an armed foe within 60 m had it in view, and of these: no shot, no step and no turn from it.
    pub in_view_s: f32,
    pub idle_s: f32,
    pub longest_idle_s: f32,
    /// Looks at which two or more could be shot at, and how often it then went for the one who had it in view while another did not,
    /// and how often for one who had not while another did.
    pub several: u32,
    pub right_one: u32,
    pub wrong_one: u32,
    /// When it fell: the one who had it in view was not in its picture.
    pub unseen_killer: bool,
}

/// `foes` round the player at 25 to 60 m, all armed, everybody against everybody.
pub fn among(seed: u64, level: Level, foes: u32) -> Result<Battle, String> {
    let mut game = empty_island(seed, level, foes);
    let at = place_player(&mut game)?;
    set_duel(&mut game, seed, at)?;
    for i in 2..=foes as usize {
        let spot = game.spot(at, (25.0, 60.0)).ok_or("no place for another")?;
        let yaw = game.rng.range_f32(-3.14, 3.14);
        game.put(i, spot, yaw);
        game.arm(i, 60);
        game.fighters[i].goal = at;
    }
    // Everybody has two of what CROWD_HAS names, to ask what each is good for.
    let has = std::env::var("CROWD_HAS").unwrap_or_default();
    for f in game.fighters.iter_mut() {
        (f.grenades, f.smokes, f.stuns) = (2 * u32::from(has.contains("frag")), 2 * u32::from(has.contains("smoke")), 2 * u32::from(has.contains("stun")));
        f.medkits = u32::from(has.contains("kit"));
    }
    game.config.throwables = true;
    game.config.real = std::env::var_os("REAL").is_some();
    // The wide picture from behind the shoulder, and the right button as the official benchmark has it.
    if std::env::var_os("OFFICIAL").is_some() {
        (game.config.real, game.config.official_screen, game.third) = (true, true, true);
    }
    Ok(game)
}

/// Ninety seconds at most of [`among`], and what happened.
pub fn crowd(seed: u64, level: Level, foes: u32, player: &mut Survivor, senses: &mut dyn Senses, told: Told) -> Result<CrowdEnd, String> {
    let mut game = among(seed, level, foes)?;
    let mut end = CrowdEnd { foes, seed, ..Default::default() };
    let mut idle = 0;
    while game.step < 30 * 90 && game.player().alive && game.fighters[1..].iter().any(|f| f.alive) {
        let watching = |g: &Battle| (1..=foes as usize).filter(|i| g.fighters[*i].alive && g.sees(*i, 0, 60.0)).collect::<Vec<_>>();
        let seen: Vec<usize> = (1..=foes as usize).filter(|i| game.fighters[*i].alive && game.sees(0, *i, 100.0)).collect();
        let before = watching(&game);
        let (step, place, yaw, shots) = (game.step, (game.player().x, game.player().z), game.player().yaw, game.truth().shots);
        let mag = game.player().mag;
        let until = game.step + 1;
        play_on(&mut game, player, senses, until, told, false)?;
        let me = game.player();
        let went = game.step - step;
        if seen.len() > 1 && game.truth().shots > shots && mag > 0 {
            end.several += 1;
            let aimed = seen.iter().copied().min_by(|a, b| {
                let off = |i: usize| turn_between(me.yaw, (game.fighters[i].x - me.x).atan2(game.fighters[i].z - me.z)).abs();
                off(*a).total_cmp(&off(*b))
            });
            let watched: Vec<_> = seen.iter().filter(|i| before.contains(i)).collect();
            if !watched.is_empty() && watched.len() < seen.len() {
                let right = aimed.is_some_and(|a| before.contains(&a));
                (end.right_one, end.wrong_one) = (end.right_one + u32::from(right), end.wrong_one + u32::from(!right));
            }
        }
        let acted = game.truth().shots > shots || (me.x - place.0).hypot(me.z - place.1) > 0.3 || turn_between(yaw, me.yaw).abs() > 0.1;
        if !before.is_empty() {
            end.in_view_s += went as f32 / 30.0;
            if !acted && std::env::var_os("BATTLE_IDLE").is_some() {
                let why = if me.reload_left > 0 { "loads" } else if me.heal_left > 0 { "heals" } else if game.map_open || went <= 3 { "map or a short look" } else { "waits and watches" };
                eprintln!("[IDLE] {why} {went} in its picture {}", before.iter().any(|i| seen.contains(i)));
            }
            idle = if acted { 0 } else { idle + went };
            end.idle_s += if acted { 0.0 } else { went as f32 / 30.0 };
            end.longest_idle_s = end.longest_idle_s.max(idle as f32 / 30.0);
        } else {
            idle = 0;
        }
        if !me.alive {
            end.unseen_killer = !before.iter().any(|i| seen.contains(i));
        }
    }
    (end.alive, end.kills, end.seconds) = (game.player().alive, game.player().kills, game.step as f32 / 30.0);
    Ok(end)
}

fn empty_island(seed: u64, level: Level, bots: u32) -> Battle {
    let mut game = Battle::new(seed ^ 0x6472_696c_6c00, BattleConfig { bots, bots_play: level, ..BattleConfig::default() });
    game.goes_on = true;
    let whole = Zone { x: game.config.size_m / 2.0, z: game.config.size_m / 2.0, r: game.config.size_m * 0.47 };
    // Only the zone drill has a zone that matters.
    (game.zone, game.next_zone, game.phase_left) = (whole, whole, 30 * 600);
    game
}

pub(super) fn place_player(game: &mut Battle) -> Result<(f32, f32), String> {
    let at = game.spot((game.config.size_m / 2.0, game.config.size_m / 2.0), (20.0, 260.0)).ok_or("no place on the island")?;
    let yaw = game.rng.range_f32(-3.14, 3.14);
    game.put(0, at, yaw);
    Ok(at)
}

pub fn run(drill: Drill, seed: u64, level: Level, player: &mut Survivor, senses: &mut dyn Senses, told: Told, trace: bool) -> Result<DrillEnd, String> {
    let bots = match drill {
        Drill::Source | Drill::House => 1,
        Drill::Duel => 1,
        Drill::Zone => [1, 6, 6][rank(level)],
    };
    let mut game = empty_island(seed, level, bots);
    let middle = (game.config.size_m / 2.0, game.config.size_m / 2.0);
    let at = place_player(&mut game)?;
    let yaw = game.player().yaw;
    let end = |passed: bool, game: &Battle, how: String| Ok(DrillEnd { drill, level, seed, passed, seconds: game.step as f32 / 30.0, how });
    match drill {
        Drill::Source => {
            // It asks the ears. Who settles where it stands looks round in turn and comes upon the place by chance (7 of 12 without ears).
            player.settles = false;
            game.fighters[1].alive = false;
            game.loot.clear();
            game.arm(0, 90);
            let (near, wide) = [(20.0, 30.0), (40.0, 40.0), (60.0, 70.0)][rank(level)];
            // From before it at the low level, from anywhere else at the others.
            let bearing = yaw + if rank(level) == 0 { game.rng.range_f32(-1.4, 1.4) } else { game.rng.range_f32(-3.14, 3.14) };
            let far = near + wide * game.rng.next_f32();
            let from = [at.0 + bearing.sin() * far, game.land.surface(at.0 + bearing.sin() * far, at.1 + bearing.cos() * far) + 1.4, at.1 + bearing.cos() * far];
            let shots = if rank(level) == 2 { 3 } else { 4 };
            game.script = (0..shots).flat_map(|n| (0..3).map(move |k| (20 + n * 45 + k * 3, SoundKind::Shot))).map(|(step, kind)| (step, kind, from)).collect();
            if rank(level) == 2 {
                // Somebody else shoots far away meanwhile.
                let other = bearing + 1.2;
                let away = [at.0 + other.sin() * 300.0, 3.0, at.1 + other.cos() * 300.0];
                game.script.extend((0..5).map(|n| (35 + n * 40, SoundKind::Shot, away)));
            }
            let (mut held, mut best) = (0, 3.2f32);
            for _ in 0..48 {
                if game.step >= 240 {
                    break;
                }
                let before = game.step;
                let until = game.step + 1;
                play_on(&mut game, player, senses, until, told, trace)?;
                let off = turn_between(game.player().yaw, (from[0] - game.player().x).atan2(from[2] - game.player().z)).abs();
                best = best.min(off);
                held = if off < 0.3 { held + (game.step - before) } else { 0 };
                if held >= 15 {
                    return end(true, &game, format!("within {:.0} degrees", off.to_degrees()));
                }
            }
            end(false, &game, format!("at best {:.0} degrees off", best.to_degrees()))
        }
        Drill::Duel => {
            set_duel(&mut game, seed, at)?;
            while game.step < 30 * 90 && game.fighters[1].alive && game.player().alive {
                let until = game.step + 30;
                play_on(&mut game, player, senses, until, told, trace)?;
            }
            let (me, he) = (game.player().health, game.fighters[1].health);
            end(!game.fighters[1].alive && game.player().alive, &game, format!("{me:.0} health against {he:.0}, {} of {} shots hit", game.truth().hits, game.truth().shots))
        }
        Drill::House => {
            game.fighters[1].alive = false;
            let homes: Vec<(f32, f32)> = game.blocks.iter().filter(|b| b.solid == Solid::Roof).map(|b| ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0)).collect();
            let near = |h: &(f32, f32)| (h.0 - at.0).hypot(h.1 - at.1);
            let home = *homes.iter().min_by(|a, b| near(a).total_cmp(&near(b))).ok_or("no house on the island")?;
            let start = game.spot(home, (16.0, 26.0)).ok_or("no place before the house")?;
            game.put(0, start, (home.0 - start.0).atan2(home.1 - start.1));
            // The more help, the lower the level: a rifle in every house about, in the nearest only, or nothing but what lies there anyway.
            let helped: Vec<(f32, f32)> = match rank(level) {
                0 => homes.iter().filter(|h| (h.0 - start.0).hypot(h.1 - start.1) < 45.0).copied().collect(),
                1 => vec![home],
                _ => Vec::new(),
            };
            for h in helped {
                let inside = (0..200).find_map(|_| {
                    let p = (h.0 + game.rng.range_f32(-2.5, 2.5), h.1 + game.rng.range_f32(-2.5, 2.5));
                    game.free(p.0, p.1).then_some(p)
                });
                game.lay(LootKind::Rifle, inside.unwrap_or(h));
            }
            let mut armed: Option<(u64, (f32, f32))> = None;
            while game.step < armed.map_or(30 * 60, |(at, _)| at + 30 * 35) {
                let until = game.step + 15;
                play_on(&mut game, player, senses, until, told, trace)?;
                let me = (game.player().x, game.player().z);
                match armed {
                    None if game.player().armed => {
                        armed = Some((game.step, me));
                        // Now the zone calls it away.
                        let away = game.spot(me, (190.0, 191.0)).unwrap_or(middle);
                        (game.next_zone, game.phase_left) = (Zone { x: away.0, z: away.1, r: 60.0 }, 30 * 10);
                    }
                    Some((when, from)) if (me.0 - from.0).hypot(me.1 - from.1) > 25.0 => return end(true, &game, format!("armed after {} s", when / 30)),
                    _ => {}
                }
            }
            end(false, &game, armed.map_or("never armed".into(), |(s, _)| format!("armed after {} s, never away", s / 30)))
        }
        Drill::Zone => {
            let out = 140.0 + 130.0 * game.rng.next_f32();
            let goal = game.spot(at, (out + 70.0, out + 71.0)).ok_or("no place for the zone")?;
            let next = Zone { x: goal.0, z: goal.1, r: 70.0 };
            game.loot.clear();
            // The straight run takes out / 6.2 s; the harder, the less there is to spare.
            let spare = [2.0, 1.6, 1.35][rank(level)];
            (game.next_zone, game.phase_left) = (next, ((out / 6.2 * spare - 48.0 * 0.6).max(4.0) * 30.0) as u32);
            for i in 1..game.fighters.len() {
                if rank(level) == 0 {
                    game.fighters[i].alive = false;
                    continue;
                }
                let part = game.rng.range_f32(0.3, 1.0);
                let way = (at.0 + (goal.0 - at.0) * part, at.1 + (goal.1 - at.1) * part);
                if let Some(p) = game.spot(way, (15.0, 60.0)) {
                    let yaw = game.rng.range_f32(-3.14, 3.14);
                    game.put(i, p, yaw);
                    game.arm(i, 60);
                }
            }
            if rank(level) > 0 {
                game.arm(0, 60);
            }
            let limit = game.phase_left as u64 + game.shrink_steps() as u64;
            while game.step < limit && game.player().alive {
                let until = (game.step + 30).min(limit);
                play_on(&mut game, player, senses, until, told, trace)?;
            }
            let me = game.player();
            let left = next.outside(me.x, me.z);
            end(me.alive && left == 0.0, &game, if me.alive { format!("{left:.0} m short") } else { "dead on the way".into() })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::senses::Numb;
    use super::*;

    const ALL: Told = Told { people: true, things: true, ways: true, sounds: true };

    fn passed(drill: Drill, level: Level, told: Told) -> usize {
        (0..12).filter(|seed| run(drill, *seed, level, &mut Survivor::default(), &mut Numb, told, false).unwrap().passed).count()
    }

    #[test]
    fn a_drill_is_done_by_who_has_the_sense_and_not_by_who_has_not() {
        for (drill, level) in [(Drill::Source, Level::Middle), (Drill::House, Level::Low)] {
            let (with, without) = (passed(drill, level, ALL), passed(drill, level, Told::default()));
            assert!(with >= 8 && without <= 4, "{drill:?}: {with} with and {without} without of 12");
        }
    }

    #[test]
    fn the_same_drill_goes_the_same_way() {
        let once = || format!("{:?}", run(Drill::Duel, 5, Level::Middle, &mut Survivor::default(), &mut Numb, ALL, false).unwrap());
        assert_eq!(once(), once());
    }
}
