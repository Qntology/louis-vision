//! Published numbers, as far as they are known: one rifle (an M416), a level 2 vest and helmet. Where every number
//! comes from, and which nobody publishes, stands in docs/battleground_real.md of the benchmark repository.

use super::world::{hits, Battle, DeathCause, TALL};
use super::STEPS_PER_S;

/// Metres a second standing, crouched, prone without running; then running, with a rifle in the hands, slowly, in the water.
pub const SPEED: [f32; 3] = [4.7, 3.4, 1.2];
pub const SPRINT: f32 = 6.3;
pub const SPRINT_ARMED: f32 = 6.01;
pub const WALK: f32 = 1.7;
pub const SWIM: f32 = 3.6;
/// A magazine that is not empty, and an empty one: 2.4 and 3.1 s. A med kit: 6 s.
pub const RELOAD: u32 = 72;
pub const RELOAD_EMPTY: u32 = 93;
pub const HEAL_STEPS: u32 = 180;
/// From the pin to the burst of a grenade that is held back with the fuse burning.
pub const FUSE_STEPS: u32 = 150;
/// What a level 2 vest and helmet stand, and what they take off until then. A broken vest still takes a fifth.
pub const VEST: f32 = 220.0;
pub const HELMET: f32 = 150.0;
const ARMOUR: f32 = 0.4;
/// Health a second by phase, as it was before June 2026. Since then it grows with the time spent there; how fast nobody says.
pub const ZONE_HARM: [f32; 9] = [0.4, 0.6, 0.8, 1.0, 3.0, 5.0, 7.0, 9.0, 16.0];

/// Sanhok: seconds the zone waits and shrinks, and the part of its radius that is left. Read off the clock of a match second by second, and the
/// same in the game's data (2026-12-16); the first wait has the 90 s before the first circle in it. docs/battleground_frames.md
pub const ZONES: [(u32, u32, f32); 9] = [(210, 240, 0.5), (120, 120, 0.7), (90, 120, 0.6), (60, 120, 0.5), (45, 60, 0.5), (45, 60, 0.5), (45, 40, 0.5), (45, 40, 0.5), (30, 60, 0.0)];

/// A gun as the tables of late 2026 give it (docs/battleground_frames.md); steps are thirtieths of a second.
#[derive(Clone, Copy, Debug)]
pub struct Gun {
    pub name: &'static str,
    pub damage: f32,
    /// Metres a second at the muzzle.
    pub speed: f32,
    /// Steps from shot to shot.
    pub every: f32,
    pub mag: u32,
    pub reload: u32,
    pub reload_empty: u32,
    /// Fires on while the button is held.
    pub auto: bool,
}

/// The first is the one rifle of the old rules.
pub const GUNS: [Gun; 4] = [
    Gun { name: "M416", damage: 40.0, speed: 880.0, every: 2.57, mag: 30, reload: RELOAD, reload_empty: RELOAD_EMPTY, auto: true },
    Gun { name: "AKM", damage: 48.0, speed: 715.0, every: 3.0, mag: 30, reload: 68, reload_empty: 87, auto: true },
    Gun { name: "UMP45", damage: 42.0, speed: 400.0, every: 2.69, mag: 25, reload: 60, reload_empty: 87, auto: true },
    Gun { name: "SLR", damage: 49.0, speed: 870.0, every: 5.46, mag: 10, reload: 78, reload_empty: 108, auto: false },
];

/// A four power scope: the lens is black for the first steps, then shows a tenth of what the bare eye sees across, in a circle in the
/// middle. Read off a match frame by frame: 0.23 s black, 56 % of the height.
pub const SCOPE_TIMES: f32 = 4.21;
pub const SCOPE_BLACK: u32 = 7;
pub const LENS: f32 = 0.28;

/// Speed of the bullet after every hundred metres.
const FLIES: [f32; 6] = [880.0, 780.0, 686.0, 599.0, 519.0, 443.0];
const GRAVITY: f32 = 9.81;
const HEAD: f32 = 2.35;
const LEGS: f32 = 0.54;
/// So much higher than it looks the rifle shoots, to be right at a hundred metres.
const ZEROED: f32 = 0.0007;
const PARTS: u32 = 4;

pub fn speed_at(gone: f32) -> f32 {
    let (i, part) = ((gone / 100.0) as usize, (gone / 100.0).fract());
    if i + 1 >= FLIES.len() { FLIES[FLIES.len() - 1] } else { FLIES[i] + (FLIES[i + 1] - FLIES[i]) * part }
}

/// Seconds to a place so far away.
pub fn flight_s(far: f32) -> f32 {
    let n = (far / 10.0).ceil().max(1.0);
    (0..n as u32).map(|k| far / n / speed_at((k as f32 + 0.5) * far / n)).sum()
}

/// Metres to aim above a place so far away, with the rifle right at a hundred.
pub fn hold_over(far: f32) -> f32 {
    GRAVITY / 2.0 * flight_s(far).powi(2) - ZEROED * far
}

/// The part of the damage that is left.
pub fn falls_off(far: f32) -> f32 {
    1.0 - 0.25 * ((far - 60.0) / 290.0).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, Debug)]
pub struct Bullet {
    by: usize,
    at: [f32; 3],
    /// Direction over the ground, and how fast it rises.
    pub(super) level: [f32; 2],
    rises: f32,
    gone: f32,
    gun: Gun,
    /// How rounds of its class fly (fly.rs); none: as all of them do here.
    flies: Option<&'static super::fly::Flies>,
    /// What it can go through (through_walls.rs), as it left the gun, the part of that which is left apart from what the air takes, and through how many things it went.
    power: f32,
    left: f32,
    pub(super) bored: u8,
}

impl Bullet {
    pub fn leaves(by: usize, at: [f32; 3], d: [f32; 3], gun: Gun) -> Self {
        let flat = d[0].hypot(d[2]).max(1e-4);
        Bullet { by, at, level: [d[0], d[2]], rises: (d[1] + ZEROED * flat) * gun.speed, gone: 0.0, gun, flies: None, power: 1.0, left: 1.0, bored: 0 }
    }

    /// The same by the class of the gun, if there is one.
    pub(super) fn of_its_class(self, flies: Option<&'static super::fly::Flies>, d: [f32; 3]) -> Self {
        let Some(f) = flies else { return self };
        Bullet { rises: (d[1] + f.zeroed() * d[0].hypot(d[2]).max(1e-4)) * f.speed(0.0), flies, ..self }
    }

    pub(super) fn of_power(self, power: f32) -> Self {
        Bullet { power, ..self }
    }

    /// What it can still go through: it falls with the square of its speed.
    pub(super) fn power_left(&self) -> f32 {
        self.power * self.left * (self.by_air(self.gone) / self.by_air(0.0)).powi(2)
    }

    /// It comes out of something so many metres on, with so much power, and a little aside.
    pub(super) fn comes_out(&mut self, out: f32, d: [f32; 3], left: f32, aside: [f32; 2]) {
        let was = self.power_left();
        self.at = [0, 1, 2].map(|k| self.at[k] + d[k] * out);
        self.gone += out;
        let part = (left / was).clamp(0.0, 1.0);
        self.left *= part;
        // It is slower behind it, as its speed goes with the root of that, and turned a little.
        self.rises = self.rises * part.sqrt() + aside[1] * self.speed(self.gone);
        let (s, c) = aside[0].sin_cos();
        self.level = [self.level[0] * c + self.level[1] * s, self.level[1] * c - self.level[0] * s];
        self.bored += 1;
    }

    pub(super) fn at(&self) -> [f32; 3] {
        self.at
    }

    pub(super) fn by(&self) -> usize {
        self.by
    }

    fn speed(&self, gone: f32) -> f32 {
        if self.left < 1.0 { self.by_air(gone) * self.left.sqrt() } else { self.by_air(gone) }
    }

    fn by_air(&self, gone: f32) -> f32 {
        self.flies.map_or_else(|| speed_at(gone) * (self.gun.speed / FLIES[0]), |f| f.speed(gone))
    }

    fn harm_left(&self, gone: f32) -> f32 {
        let far = self.flies.map_or_else(|| falls_off(gone), |f| f.harm_left(gone));
        if self.left < 1.0 { far * self.left.powf(0.75) } else { far }
    }

    #[cfg(test)]
    pub(super) fn where_it_is(&self) -> [f32; 3] {
        self.at
    }
}

impl Battle {
    pub(super) fn fly_bullets(&mut self) {
        let mut bullets = std::mem::take(&mut self.bullets);
        bullets.retain_mut(|b| (0..PARTS).all(|_| self.fly_on(b)));
        self.bullets = bullets;
    }

    /// A part of a step. False when it hit something or is out of the world.
    fn fly_on(&mut self, b: &mut Bullet) -> bool {
        let time = 1.0 / (STEPS_PER_S as f32 * PARTS as f32);
        let speed = b.speed(b.gone);
        let to = [b.level[0] * speed * time, b.rises * time - GRAVITY / 2.0 * time * time, b.level[1] * speed * time];
        let long = (to[0] * to[0] + to[1] * to[1] + to[2] * to[2]).sqrt();
        let d = to.map(|v| v / long);
        let wall = self.first_for_rounds(b.at, d, long);
        self.breaks_panes(b.at, d, long.min(wall), b.by);
        let struck = (0..self.fighters.len()).filter(|&j| j != b.by && self.fighters[j].alive).filter_map(|j| hits(b.at, d, &self.fighters[j]).filter(|(t, _)| *t < long && *t < wall).map(|(t, head)| (t, j, head)));
        let struck = struck.min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((k, _)) = self.drone_in_the_way(b.at, d, long.min(wall)).filter(|(_, t)| struck.is_none_or(|s| *t < s.0)) {
            self.strikes_drone(k, b.by, b.gun.damage * b.harm_left(b.gone));
            return false;
        }
        if let Some((t, j, head)) = struck {
            let high = b.at[1] + d[1] * t - self.fighters[j].y;
            let legs = !head && self.fighters[j].stance < 2 && high < TALL[self.fighters[j].stance] * 0.47;
            let part = head.then(|| super::armour::HeadPart::of(&self.fighters[j], [0, 1, 2].map(|k| b.at[k] + d[k] * t), d));
            self.wounds(b.by, j, b.harm_left(b.gone + t), part, legs, b.gun.damage, b.level, [0, 1, 2].map(|k| b.at[k] + d[k] * t));
            return false;
        }
        self.goes_past(b, d, long.min(wall), wall < long);
        if wall < long && self.bores(b, d, wall) {
            return true;
        }
        if wall < long || b.gone > 1000.0 {
            return false;
        }
        b.at = [b.at[0] + to[0], b.at[1] + to[1], b.at[2] + to[2]];
        // The air slows it along its whole way, not only over the ground.
        b.rises = b.rises * b.speed(b.gone + long) / speed - GRAVITY * time;
        b.gone += long;
        b.at[1] > self.land.height(b.at[0], b.at[2]) - 0.05
    }

    /// For the scorer: a bullet that did not hit the player and went by, or struck something, within two metres of its chest.
    fn goes_past(&mut self, b: &Bullet, d: [f32; 3], long: f32, strikes: bool) {
        for k in 0..self.players() {
            if b.by != k && self.fighters[k].alive {
                self.goes_past_him(k, b, d, long, strikes);
            }
        }
    }

    fn goes_past_him(&mut self, k: usize, b: &Bullet, d: [f32; 3], long: f32, strikes: bool) {
        let chest = self.fighters[k].chest();
        let to = [chest[0] - b.at[0], chest[1] - b.at[1], chest[2] - b.at[2]];
        let along = to[0] * d[0] + to[1] * d[1] + to[2] * d[2];
        let off = |t: f32| (0..3).map(|k| (to[k] - d[k] * t).powi(2)).sum::<f32>().sqrt();
        if strikes && off(long) < 2.0 {
            self.in_his_seat(k, |g| g.notes("strikes", b.by, off(long), 0.0));
        } else if (0.0..long).contains(&along) && off(along) < 2.0 {
            self.in_his_seat(k, |g| g.notes("by", b.by, off(along), 0.0));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn wounds(&mut self, by: usize, j: usize, left: f32, part: Option<super::armour::HeadPart>, legs: bool, damage: f32, way: [f32; 2], at: [f32; 3]) {
        let head = part.is_some();
        let round = self.round_of(by);
        let raw = damage * round.map_or(1.0, |r| r.harm) * left * if self.has_bodies() { 1.0 } else if head { HEAD } else if legs { LEGS } else { 1.0 };
        let through = self.config.armour_levels.then(|| self.through_armour(j, raw, part, legs, way, round));
        let through = if self.has_bodies() { Some(self.body_takes(j, at, part, through.unwrap_or(raw), round)) } else { through };
        let v = &mut self.fighters[j];
        let mut harm = through.unwrap_or(raw);
        if through.is_some() {
        } else if head && v.helmet {
            harm *= 1.0 - ARMOUR;
            v.helmet_left -= raw;
            v.helmet = v.helmet_left > 0.0;
        } else if !head && !legs && v.vest {
            harm *= if v.vest_left > 0.0 { 1.0 - ARMOUR } else { 0.8 };
            v.vest_left -= raw;
        }
        let harm = harm.min(v.health);
        v.health -= harm;
        v.heal_left = 0;
        let dead = v.health <= 0.0;
        self.feels_hit(j, by);
        self.costs_standing(j, by, harm, dead);
        self.is_wronged(j, by);
        self.in_his_seat(by, |b| {
            b.tally.hits += 1;
            b.tally.damage += harm;
            b.hit_mark = 0;
        });
        self.is_hit(j, by);
        self.in_his_seat(j, |b| b.notes("hit", by, 0.0, harm));
        if dead {
            self.fighters[by].kills += 1;
            self.fall(j, DeathCause::Shot);
        }
    }
}

/// One case of the shooting range: how far, how he goes across, how he stands, what he wears, and whether the shooter
/// aims before and above him as he should.
#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Lane {
    pub far: f32,
    pub goes: f32,
    pub stance: usize,
    pub armour: bool,
    pub leads: bool,
}

#[derive(Clone, Copy, Debug, serde::Serialize)]
pub struct Shot {
    pub shots: u32,
    pub hits: u32,
    /// Seconds from the first round to the first hit and to his end; none within one magazine.
    pub first_s: Option<f32>,
    pub dead_s: Option<f32>,
}

/// A whole magazine from a rifle that does not shake, at the middle of the chest: what is left is the flight itself.
pub fn shooting_range(lane: Lane) -> Shot {
    let mut b = Battle::new(7, super::BattleConfig { size_m: 1000.0, bots: 1, real: true, ..Default::default() });
    b.clear_field();
    let from = (500.0, 200.0);
    b.stand(0, from, 0);
    b.stand(1, (from.0 - lane.goes * 0.5, from.1 + lane.far), lane.stance);
    let v = &mut b.fighters[1];
    (v.vest, v.helmet, v.vest_left, v.helmet_left) = (lane.armour, lane.armour, VEST, HELMET);
    (b.fighters[0].armed, b.fighters[0].mag) = (true, 30);
    let mut end = Shot { shots: 0, hits: 0, first_s: None, dead_s: None };
    for step in 0..30 * 6 {
        b.fighters[1].x += lane.goes / STEPS_PER_S as f32;
        let (eye, at) = (b.fighters[0].eye(), b.fighters[1].chest());
        let (lead, over) = if lane.leads { (lane.goes * flight_s(lane.far), hold_over(lane.far)) } else { (0.0, 0.0) };
        let (dx, dz) = (at[0] + lead - eye[0], at[2] - eye[2]);
        (b.fighters[0].yaw, b.fighters[0].pitch) = (dx.atan2(dz), ((at[1] + over - eye[1]) / dx.hypot(dz)).atan());
        b.fire(0, 0.0);
        b.cools(0);
        b.fly_bullets();
        let now = step as f32 / STEPS_PER_S as f32;
        end.shots = 30 - b.fighters[0].mag;
        end.hits = b.tally.hits;
        end.first_s = end.first_s.or((end.hits > 0).then_some(now));
        if !b.fighters[1].alive {
            end.dead_s = Some(now);
            break;
        }
    }
    end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_flight_is_that_of_the_tables() {
        // From the velocity curve: 0.121, 0.257, 0.413 s and 7, 32, 84 cm below the bore line at 100, 200, 300 m.
        for (far, time, drop) in [(100.0, 0.121, 0.07), (200.0, 0.257, 0.32), (300.0, 0.413, 0.84)] {
            assert!((flight_s(far) - time).abs() < 0.003, "{far}: {}", flight_s(far));
            assert!((hold_over(far) + ZEROED * far - drop).abs() < 0.02, "{far}: {}", hold_over(far) + ZEROED * far);
        }
    }

    #[test]
    fn who_does_not_lead_a_runner_misses_him() {
        let lane = |far, goes, leads| shooting_range(Lane { far, goes, stance: 0, armour: false, leads });
        assert_eq!(lane(50.0, 0.0, false).hits, 3);
        assert!(lane(200.0, 6.01, false).hits == 0, "{:?}", lane(200.0, 6.01, false));
        assert!(lane(200.0, 6.01, true).dead_s.is_some());
        // The first bullet needs as long as the table says.
        let first = lane(300.0, 0.0, true).first_s.unwrap();
        assert!((first - 0.413).abs() < 0.05, "{first}");
    }

    #[test]
    fn a_vest_costs_rounds_and_breaks() {
        let with = shooting_range(Lane { far: 20.0, goes: 0.0, stance: 0, armour: true, leads: true });
        let without = shooting_range(Lane { far: 20.0, goes: 0.0, stance: 0, armour: false, leads: true });
        assert_eq!((without.hits, with.hits), (3, 5));
    }
}
