//! The plainest player that lives long: it reads the map and the numbers off the picture, runs into the next zone,
//! lies down there and heals. It neither looks for people nor listens. Better players are measured against it.

use std::f32::consts::TAU;

use super::view::{read_number, HEADING_AT, HEALTH_BAR, MAG_AT, MAP_AT, MAP_PX, MEDKITS_AT, PICK_AT, SPARE_AT};
use super::world::turn_between;
use super::{Repeat, StepInput, MAX_DX, RAD_PER_COUNT};
use crate::render::GameFrame;

/// What the signs on the screen say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signs {
    pub heading: Option<f32>,
    /// Pixels of the small map, x to the right and y to the far side.
    pub place: Option<(f32, f32)>,
    /// Middle and radius of the next zone on the map.
    pub next_zone: Option<(f32, f32, f32)>,
    pub health: f32,
    pub medkits: u32,
    pub can_pick: bool,
    /// Rounds in the rifle; none without a rifle.
    pub mag: Option<u32>,
    pub spare: u32,
}

const WHITE: [u8; 3] = [240; 3];

pub fn read_signs(frame: &GameFrame) -> Signs {
    let (mut dot, mut ring) = (Vec::new(), Vec::new());
    for y in 0..MAP_PX {
        for x in 0..MAP_PX {
            match frame.pixel((MAP_AT.0 + x) as u32, (MAP_AT.1 + y) as u32) {
                [250, 220, 40] => dot.push((x as f32 + 0.5, (MAP_PX - y) as f32 - 0.5)),
                [255, 255, 255] => ring.push((x as f32 + 0.5, (MAP_PX - y) as f32 - 0.5)),
                _ => {}
            }
        }
    }
    let heading = read_number(frame, HEADING_AT, WHITE).map(|d| (d as f32).to_radians());
    // The thick end of the mark is the player; the thin line points where it looks.
    let place = heading.filter(|_| !dot.is_empty()).map(|h| {
        let ahead = |p: &(f32, f32)| p.0 * h.sin() + p.1 * h.cos();
        let back = dot.iter().map(ahead).fold(f32::INFINITY, f32::min);
        let end: Vec<_> = dot.iter().filter(|p| ahead(p) < back + 2.0).collect();
        let n = end.len() as f32;
        (end.iter().map(|p| p.0).sum::<f32>() / n, end.iter().map(|p| p.1).sum::<f32>() / n)
    });
    let next_zone = (!ring.is_empty()).then(|| {
        let span = |v: &dyn Fn(&(f32, f32)) -> f32| ring.iter().map(v).fold((f32::INFINITY, f32::NEG_INFINITY), |a, b| (a.0.min(b), a.1.max(b)));
        let ((x0, x1), (y0, y1)) = (span(&|p| p.0), span(&|p| p.1));
        ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0).max(y1 - y0) / 2.0)
    });
    let (x, y, w, h) = HEALTH_BAR;
    let full = (0..w).take_while(|i| frame.pixel((x + i) as u32, (y + h / 2) as u32)[0] > 200).count();
    Signs {
        heading,
        place,
        next_zone,
        health: full as f32 / w as f32 * 100.0,
        medkits: read_number(frame, MEDKITS_AT, [230, 90, 90]).unwrap_or(0),
        can_pick: frame.pixel(PICK_AT.0 as u32 + 1, PICK_AT.1 as u32 + 1) == WHITE && frame.pixel(PICK_AT.0 as u32 + 9, PICK_AT.1 as u32 + 6) == [20; 3],
        mag: read_number(frame, MAG_AT, WHITE).or_else(|| read_number(frame, MAG_AT, [230, 60, 50])),
        spare: read_number(frame, SPARE_AT, [190; 3]).unwrap_or(0),
    }
}

/// Houses on the small map, and places where the player came no further.
#[derive(Clone, Debug, Default)]
pub struct Chart {
    walls: Vec<bool>,
    bumps: Vec<u8>,
}

impl Chart {
    /// Reads the houses once: they do not move. The blue over the map outside the zone is allowed for.
    pub fn read(&mut self, frame: &GameFrame) {
        if self.walls.is_empty() {
            let close = |p: [u8; 3], c: [i32; 3]| (0..3).all(|k| (i32::from(p[k]) - c[k]).abs() < 10);
            let house = |x: usize, y: usize| {
                let p = frame.pixel((MAP_AT.0 + x) as u32, (MAP_AT.1 + MAP_PX - 1 - y) as u32);
                close(p, [212, 204, 190]) || close(p, [134, 152, 210])
            };
            self.walls = (0..MAP_PX * MAP_PX).map(|i| house(i % MAP_PX, i / MAP_PX)).collect();
            self.bumps = vec![0; MAP_PX * MAP_PX];
        }
    }

    pub fn bump(&mut self, x: f32, y: f32) {
        if x >= 0.0 && y >= 0.0 && (x as usize) < MAP_PX && (y as usize) < MAP_PX && !self.bumps.is_empty() {
            let b = &mut self.bumps[y as usize * MAP_PX + x as usize];
            *b = b.saturating_add(1);
        }
    }

    /// The cheapest way round houses and bumps: the place on it a few map pixels ahead.
    pub fn ahead(&self, from: (f32, f32), to: (f32, f32)) -> (f32, f32) {
        let cell = |p: (f32, f32)| ((p.0.max(0.0) as usize).min(MAP_PX - 1), (p.1.max(0.0) as usize).min(MAP_PX - 1));
        let ((x0, y0), goal) = (cell(from), cell(to));
        if self.walls.is_empty() || (x0, y0) == goal {
            return to;
        }
        // From the goal outwards, so that every cell knows its next one.
        let mut cost = vec![u32::MAX; MAP_PX * MAP_PX];
        let mut next = vec![0usize; MAP_PX * MAP_PX];
        let mut open = std::collections::BinaryHeap::new();
        let id = |x: usize, y: usize| y * MAP_PX + x;
        cost[id(goal.0, goal.1)] = 0;
        open.push(std::cmp::Reverse((0u32, id(goal.0, goal.1))));
        while let Some(std::cmp::Reverse((c, i))) = open.pop() {
            if i == id(x0, y0) {
                break;
            }
            if c > cost[i] {
                continue;
            }
            let (x, y) = ((i % MAP_PX) as i32, (i / MAP_PX) as i32);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (a, b) = (x + dx, y + dy);
                if a < 0 || b < 0 || a >= MAP_PX as i32 || b >= MAP_PX as i32 {
                    continue;
                }
                let j = id(a as usize, b as usize);
                let step = if dx != 0 && dy != 0 { 14 } else { 10 };
                let c = c + step * (1 + if self.walls[i] { 12 } else { 0 } + 6 * u32::from(self.bumps[i]));
                if c < cost[j] {
                    (cost[j], next[j]) = (c, i);
                    open.push(std::cmp::Reverse((c, j)));
                }
            }
        }
        let mut at = id(x0, y0);
        for _ in 0..3 {
            if at == id(goal.0, goal.1) {
                return to;
            }
            at = next[at];
        }
        ((at % MAP_PX) as f32 + 0.5, (at / MAP_PX) as f32 + 0.5)
    }
}

/// Turns of any size, as many steps as the mouse needs.
pub fn turn(by: f32, keys: &[&str]) -> Vec<StepInput> {
    let counts = (by / RAD_PER_COUNT).round() as i32;
    let steps = (counts.abs() / MAX_DX + i32::from(counts % MAX_DX != 0)).max(1);
    (0..steps).map(|i| StepInput { dx: counts * (i + 1) / steps - counts * i / steps, ..StepInput::hold(keys, 1) }).collect()
}

#[derive(Clone, Debug, Default)]
pub struct Walker {
    lies: bool,
    ran_from: Option<(f32, f32)>,
    side: f32,
    stuck: u32,
}

impl Walker {
    pub fn decide(&mut self, frame: &GameFrame) -> Vec<StepInput> {
        let signs = read_signs(frame);
        let press = |key: &str| vec![StepInput::hold(&[key], 1), StepInput::wait(2)];
        if signs.can_pick {
            self.ran_from = None;
            return press("f");
        }
        let (Some(heading), Some(at), Some((zx, zy, r))) = (signs.heading, signs.place, signs.next_zone) else { return vec![StepInput::wait(30)] };
        let (dx, dy) = (zx - at.0, zy - at.1);
        let far = dx.hypot(dy);
        if far < (r * 0.35).max(1.5) {
            self.ran_from = None;
            if signs.health < 75.0 && signs.medkits > 0 {
                return vec![StepInput::hold(&["7"], 1), StepInput::wait(125)];
            }
            if !self.lies {
                self.lies = true;
                return press("z");
            }
            return vec![StepInput::wait(60)];
        }
        let mut act = Vec::new();
        if self.lies {
            self.lies = false;
            act.extend(press("z"));
        }
        let stuck = self.ran_from.is_some_and(|from| (from.0 - at.0).hypot(from.1 - at.1) < 0.6);
        self.stuck = if stuck { self.stuck + 1 } else { 0 };
        if self.stuck % 4 == 1 {
            self.side = if self.side > 0.0 { -1.0 } else { 1.0 };
        }
        let way = dx.atan2(dy) + if stuck { self.side * (1.2 + 0.25 * self.stuck.min(6) as f32) } else { 0.0 };
        act.extend(turn(turn_between(heading.rem_euclid(TAU), way), &[]));
        act.push(StepInput { repeat: Repeat(if stuck { 30 } else { 40 }), ..StepInput::hold(&["w", "LeftShift"], 1) });
        self.ran_from = Some(at);
        act
    }
}

#[cfg(test)]
mod tests {
    use super::super::{check_act, Battle, BattleConfig};
    use super::*;

    #[test]
    fn the_signs_say_what_is() {
        for seed in 0..12 {
            let mut game = Battle::new(seed, BattleConfig::default());
            game.fighters[0].health = 40.0 + seed as f32 * 5.0;
            game.fighters[0].medkits = seed as u32;
            let signs = read_signs(&game.frame());
            let (me, scale) = (game.player(), game.config.size_m / MAP_PX as f32);
            assert!(turn_between(signs.heading.unwrap(), me.yaw).abs() < 0.01, "seed {seed}");
            let (x, y) = signs.place.unwrap();
            assert!((x * scale - me.x).hypot(y * scale - me.z) < 2.5 * scale, "seed {seed}: {x} {y}");
            let (zx, zy, r) = signs.next_zone.unwrap();
            assert!((zx * scale - game.next_zone.x).hypot(zy * scale - game.next_zone.z) < 2.0 * scale, "seed {seed}");
            assert!((r * scale - game.next_zone.r).abs() < 2.0 * scale);
            assert!((signs.health - me.health).abs() < 1.0);
            assert_eq!(signs.medkits, seed as u32);
        }
    }

    #[test]
    fn the_way_goes_round_houses_and_places_where_it_was_stuck() {
        let mut chart = Chart { walls: vec![false; MAP_PX * MAP_PX], bumps: vec![0; MAP_PX * MAP_PX] };
        assert_eq!(chart.ahead((50.5, 50.5), (60.5, 50.5)), (53.5, 50.5));
        for y in 45..=53 {
            chart.walls[y * MAP_PX + 52] = true;
        }
        let walk = |chart: &Chart| {
            let (mut at, mut through) = ((50.5, 50.5), false);
            for _ in 0..12 {
                at = chart.ahead(at, (60.5, 50.5));
                through |= at.0 as usize == 52 && (45..=53).contains(&(at.1 as usize));
            }
            (at, through)
        };
        assert_eq!(walk(&chart), ((60.5, 50.5), false));
        chart.walls.fill(false);
        chart.bump(51.5, 50.5);
        assert_ne!(chart.ahead((50.5, 50.5), (60.5, 50.5)).1, 0.0);
    }

    #[test]
    fn every_act_of_the_walker_is_lawful_and_it_comes_into_the_zone() {
        let mut inside = 0;
        for seed in 0..10 {
            let mut game = Battle::new(seed, BattleConfig { bots: 1, ..BattleConfig::default() });
            game.fighters[1].armed = false;
            let mut walker = Walker::default();
            while game.step < 60 * 30 && !game.over() {
                let act = walker.decide(&game.frame());
                check_act(&act).unwrap();
                game.act(&act).unwrap();
            }
            inside += u32::from(game.next_zone.outside(game.player().x, game.player().z) == 0.0);
        }
        assert!(inside >= 9, "{inside} of 10");
    }
}
