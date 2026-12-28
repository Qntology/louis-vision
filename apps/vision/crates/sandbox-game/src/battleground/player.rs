//! Reading the signs and the map off the picture, finding a way on the map, and the plainest player that does so.

use std::f32::consts::TAU;

use super::view::{read_number, BIG_AT, BIG_PX, CLOCK_AT, GRENADES_AT, HEADING_AT, HEALTH_BAR, MAG_AT, MEDKITS_AT, PICK_AT, SMOKES_AT, SPARE_AT, STUNS_AT};
use super::world::turn_between;
use super::{Repeat, StepInput, MAX_DX, RAD_PER_COUNT};
use crate::render::GameFrame;

/// What the signs on the screen say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Signs {
    pub heading: Option<f32>,
    pub health: f32,
    pub medkits: u32,
    pub grenades: u32,
    pub smokes: u32,
    pub stuns: u32,
    pub can_pick: bool,
    /// Rounds in the rifle; none without a rifle.
    pub mag: Option<u32>,
    pub spare: u32,
    /// Seconds on the clock of the zone, and whether it shrinks now.
    pub clock: Option<(u32, bool)>,
    /// The whole island lies open.
    pub map_open: bool,
    /// The edges are red: a shot has just told.
    pub hurt: bool,
}

const WHITE: [u8; 3] = [240; 3];

pub fn read_signs(frame: &GameFrame) -> Signs {
    let (x, y, w, h) = HEALTH_BAR;
    let full = (0..w).take_while(|i| frame.pixel((x + i) as u32, (y + h / 2) as u32)[0] > 200).count();
    let clock = |ink: [u8; 3], shrinks: bool| read_number(frame, CLOCK_AT, ink).map(|n| (n, shrinks));
    Signs {
        heading: read_number(frame, HEADING_AT, WHITE).map(|d| (d as f32).to_radians()),
        health: full as f32 / w as f32 * 100.0,
        medkits: read_number(frame, MEDKITS_AT, [230, 90, 90]).unwrap_or(0),
        grenades: read_number(frame, GRENADES_AT, [150, 180, 90]).unwrap_or(0),
        smokes: read_number(frame, SMOKES_AT, [200; 3]).unwrap_or(0),
        stuns: read_number(frame, STUNS_AT, [110, 150, 220]).unwrap_or(0),
        can_pick: frame.pixel(PICK_AT.0 as u32 + 1, PICK_AT.1 as u32 + 1) == WHITE && frame.pixel(PICK_AT.0 as u32 + 9, PICK_AT.1 as u32 + 6) == [20; 3],
        mag: read_number(frame, MAG_AT, WHITE).or_else(|| read_number(frame, MAG_AT, [230, 60, 50])),
        spare: read_number(frame, SPARE_AT, [190; 3]).unwrap_or(0),
        clock: clock(WHITE, false).or_else(|| clock([90, 140, 255], true)),
        map_open: [(2, 2), (BIG_PX + 5, 2), (2, BIG_PX + 5)].iter().all(|(a, b)| frame.pixel((BIG_AT.0 - 4 + a) as u32, (BIG_AT.1 - 4 + b) as u32) == [252; 3]),
        hurt: frame.pixel(5, 300) == [190, 20, 20] && frame.pixel(1018, 300) == [190, 20, 20],
    }
}

/// Side of the grid ways are looked for on.
pub const GRID: usize = BIG_PX / 2;

/// The open map: where the player and the next zone are, in cells of [`GRID`], x to the right and y to the far side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whole {
    pub place: (f32, f32),
    pub next_zone: (f32, f32, f32),
}

/// Reads the open map. `heading` tells the thick end of the player's mark from the thin one.
pub fn read_map(frame: &GameFrame, heading: f32) -> Option<Whole> {
    let (mut dot, mut ring) = (Vec::new(), Vec::new());
    for y in 0..BIG_PX {
        for x in 0..BIG_PX {
            let at = ((x as f32 + 0.5) / 2.0, ((BIG_PX - y) as f32 - 0.5) / 2.0);
            match frame.pixel((BIG_AT.0 + x) as u32, (BIG_AT.1 + y) as u32) {
                [250, 220, 40] => dot.push(at),
                [255, 255, 255] => ring.push(at),
                _ => {}
            }
        }
    }
    if dot.is_empty() || ring.is_empty() {
        return None;
    }
    let ahead = |p: &(f32, f32)| p.0 * heading.sin() + p.1 * heading.cos();
    let back = dot.iter().map(ahead).fold(f32::INFINITY, f32::min);
    let end: Vec<_> = dot.iter().filter(|p| ahead(p) < back + 0.9).collect();
    let n = end.len() as f32;
    let span = |v: &dyn Fn(&(f32, f32)) -> f32| ring.iter().map(v).fold((f32::INFINITY, f32::NEG_INFINITY), |a, b| (a.0.min(b), a.1.max(b)));
    let ((x0, x1), (y0, y1)) = (span(&|p| p.0), span(&|p| p.1));
    Some(Whole {
        place: (end.iter().map(|p| p.0).sum::<f32>() / n, end.iter().map(|p| p.1).sum::<f32>() / n),
        next_zone: ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0).max(y1 - y0) / 2.0),
    })
}

/// Houses on the map, and places where the player came no further.
#[derive(Clone, Debug, Default)]
pub struct Chart {
    walls: Vec<bool>,
    bumps: Vec<u8>,
    /// Middles of the houses.
    pub houses: Vec<(f32, f32)>,
}

impl Chart {
    /// Reads the houses once: they do not move. The blue over the map outside the zone is allowed for.
    pub fn read(&mut self, frame: &GameFrame) {
        if !self.walls.is_empty() {
            return;
        }
        let close = |p: [u8; 3], c: [i32; 3]| (0..3).all(|k| (i32::from(p[k]) - c[k]).abs() < 10);
        let roof = |x: usize, y: usize| {
            let p = frame.pixel((BIG_AT.0 + 2 * x) as u32, (BIG_AT.1 + BIG_PX - 1 - 2 * y) as u32);
            close(p, [212, 204, 190]) || close(p, [134, 152, 210])
        };
        self.walls = (0..GRID * GRID).map(|i| roof(i % GRID, i / GRID)).collect();
        self.bumps = vec![0; GRID * GRID];
        let mut seen = vec![false; GRID * GRID];
        for start in 0..GRID * GRID {
            if !self.walls[start] || seen[start] {
                continue;
            }
            let (mut open, mut n, mut sum) = (vec![start], 0.0, (0.0, 0.0));
            seen[start] = true;
            while let Some(i) = open.pop() {
                n += 1.0;
                sum = (sum.0 + (i % GRID) as f32 + 0.5, sum.1 + (i / GRID) as f32 + 0.5);
                for j in [i.wrapping_sub(1), i + 1, i.wrapping_sub(GRID), i + GRID] {
                    if j < GRID * GRID && self.walls[j] && !seen[j] {
                        seen[j] = true;
                        open.push(j);
                    }
                }
            }
            if n >= 3.0 {
                self.houses.push((sum.0 / n, sum.1 / n));
            }
        }
    }

    pub fn known(&self) -> bool {
        !self.walls.is_empty()
    }

    pub fn in_house(&self, at: (f32, f32)) -> bool {
        self.known() && at.0 >= 0.0 && at.1 >= 0.0 && (at.0 as usize) < GRID && (at.1 as usize) < GRID && self.walls[at.1 as usize * GRID + at.0 as usize]
    }

    pub fn bump(&mut self, x: f32, y: f32) {
        if x >= 0.0 && y >= 0.0 && (x as usize) < GRID && (y as usize) < GRID && self.known() {
            let b = &mut self.bumps[y as usize * GRID + x as usize];
            *b = b.saturating_add(1);
        }
    }

    /// The cheapest way round houses and bumps: the place on it a few cells ahead.
    pub fn ahead(&self, from: (f32, f32), to: (f32, f32)) -> (f32, f32) {
        let cell = |p: (f32, f32)| ((p.0.max(0.0) as usize).min(GRID - 1), (p.1.max(0.0) as usize).min(GRID - 1));
        let ((x0, y0), goal) = (cell(from), cell(to));
        if !self.known() || (x0, y0) == goal {
            return to;
        }
        // From the goal outwards, so that every cell knows its next one.
        let mut cost = vec![u32::MAX; GRID * GRID];
        let mut next = vec![0usize; GRID * GRID];
        let mut open = std::collections::BinaryHeap::new();
        let id = |x: usize, y: usize| y * GRID + x;
        cost[id(goal.0, goal.1)] = 0;
        open.push(std::cmp::Reverse((0u32, id(goal.0, goal.1))));
        while let Some(std::cmp::Reverse((c, i))) = open.pop() {
            if i == id(x0, y0) {
                break;
            }
            if c > cost[i] {
                continue;
            }
            let (x, y) = ((i % GRID) as i32, (i / GRID) as i32);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (a, b) = (x + dx, y + dy);
                if a < 0 || b < 0 || a >= GRID as i32 || b >= GRID as i32 {
                    continue;
                }
                let j = id(a as usize, b as usize);
                let step = if dx != 0 && dy != 0 { 14 } else { 10 };
                let c = c + step * (1 + if self.walls[i] { 8 } else { 0 } + 6 * u32::from(self.bumps[i]));
                if c < cost[j] {
                    (cost[j], next[j]) = (c, i);
                    open.push(std::cmp::Reverse((c, j)));
                }
            }
        }
        let mut at = id(x0, y0);
        for _ in 0..4 {
            if at == id(goal.0, goal.1) {
                return to;
            }
            at = next[at];
        }
        ((at % GRID) as f32 + 0.5, (at / GRID) as f32 + 0.5)
    }
}

/// Turns of any size, as many steps as the mouse needs.
pub fn turn(by: f32, keys: &[&str]) -> Vec<StepInput> {
    let counts = (by / RAD_PER_COUNT).round() as i32;
    let steps = (counts.abs() / MAX_DX + i32::from(counts % MAX_DX != 0)).max(1);
    (0..steps).map(|i| StepInput { dx: counts * (i + 1) / steps - counts * i / steps, ..StepInput::hold(keys, 1) }).collect()
}

/// The plainest player that lives long: it runs to the middle of the next zone as the map shows it and lies down there.
/// It neither looks for people nor listens nor goes into houses. Better players are measured against it.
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
        let press = |key: &str| vec![StepInput::hold(&[key], 1), StepInput::wait(1)];
        let Some(whole) = signs.heading.filter(|_| signs.map_open).and_then(|h| read_map(frame, h)) else { return press("m") };
        let (heading, at, (zx, zy, r)) = (signs.heading.unwrap_or(0.0), whole.place, whole.next_zone);
        let (dx, dy) = (zx - at.0, zy - at.1);
        if dx.hypot(dy) < (r * 0.35).max(2.0) {
            self.ran_from = None;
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
        let stuck = self.ran_from.is_some_and(|from| (from.0 - at.0).hypot(from.1 - at.1) < 1.0);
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
    fn the_signs_and_the_map_say_what_is() {
        for seed in 0..12 {
            let mut game = Battle::new(seed, BattleConfig::default());
            game.fighters[0].health = 40.0 + seed as f32 * 5.0;
            game.fighters[0].medkits = seed as u32;
            let signs = read_signs(&game.frame());
            assert!(!signs.map_open);
            game.map_open = true;
            let frame = game.frame();
            assert!(read_signs(&frame).map_open);
            assert_eq!(Signs { map_open: false, ..read_signs(&frame) }, signs, "the open map hides no sign");
            let (me, scale) = (game.player(), game.config.size_m / GRID as f32);
            assert!(turn_between(signs.heading.unwrap(), me.yaw).abs() < 0.01, "seed {seed}");
            let whole = read_map(&frame, signs.heading.unwrap()).unwrap();
            assert!((whole.place.0 * scale - me.x).hypot(whole.place.1 * scale - me.z) < 1.5 * scale, "seed {seed}");
            let (zx, zy, r) = whole.next_zone;
            assert!((zx * scale - game.next_zone.x).hypot(zy * scale - game.next_zone.z) < scale && (r * scale - game.next_zone.r).abs() < scale, "seed {seed}");
            assert!((signs.health - me.health).abs() < 1.0);
            assert_eq!((signs.medkits, signs.mag, signs.clock), (seed as u32, None, Some((60, false))));
            let mut chart = Chart::default();
            chart.read(&frame);
            let roofs: Vec<_> = game.blocks.iter().filter(|b| b.solid == super::super::world::Solid::Roof).collect();
            let found = roofs.iter().filter(|b| chart.houses.iter().any(|h| (h.0 * scale - (b.lo[0] + b.hi[0]) / 2.0).hypot(h.1 * scale - (b.lo[1] + b.hi[1]) / 2.0) < 2.5 * scale)).count();
            assert!(found * 10 > roofs.len() * 8, "seed {seed}: {found} of {} houses", roofs.len());
        }
    }

    #[test]
    fn the_way_goes_round_houses_and_places_where_it_was_stuck() {
        let mut chart = Chart { walls: vec![false; GRID * GRID], bumps: vec![0; GRID * GRID], houses: Vec::new() };
        assert_eq!(chart.ahead((50.5, 50.5), (60.5, 50.5)), (54.5, 50.5));
        for y in 47..=52 {
            chart.walls[y * GRID + 52] = true;
        }
        let (mut at, mut through) = ((50.5, 50.5), false);
        for _ in 0..12 {
            at = chart.ahead(at, (60.5, 50.5));
            through |= chart.in_house(at);
        }
        assert_eq!((at, through), ((60.5, 50.5), false));
    }

    #[test]
    fn every_act_of_the_walker_is_lawful_and_it_comes_into_the_zone() {
        let mut inside = 0;
        for seed in 0..10 {
            let mut game = Battle::new(seed, BattleConfig { bots: 1, ..BattleConfig::default() });
            game.fighters[1].armed = false;
            let mut walker = Walker::default();
            while game.step < 80 * 30 && !game.over() {
                let act = walker.decide(&game.frame());
                check_act(&act).unwrap();
                game.act(&act).unwrap();
            }
            inside += u32::from(game.next_zone.outside(game.player().x, game.player().z) == 0.0);
        }
        assert!(inside >= 8, "{inside} of 10");
    }
}
