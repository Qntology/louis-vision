//! What the screen says of drones and wires: what lies at the feet, what he has with him, and, while the box is in his hands, what the box says.

use super::drone::{Says, CAMERAS};
use super::kit::Find;
use super::view::{read_number, View};
use crate::render::GameFrame;

/// How such things are written on the sign for what lies at the feet: numbers that nothing else has (kit_signs.rs, wear.rs).
const DRONE: u32 = 89;
const WIRE: u32 = DRONE + CAMERAS as u32;

pub(super) fn code(what: &Find) -> u32 {
    match what { Find::Drone { camera, .. } => DRONE + u32::from(*camera), _ => WIRE }
}

pub(super) fn of_code(n: u32) -> Option<Find> {
    match n {
        n if (DRONE..WIRE).contains(&n) => Some(Find::Drone { camera: (n - DRONE) as u8, left: 100 }),
        WIRE => Some(Find::Wire),
        _ => None,
    }
}

const DOT_PX: usize = 3;
const PLATE: [f32; 3] = [30.0; 3];
const INK: [u8; 3] = [240; 3];
/// Over the plate of what is worn: his drone by its camera, his wires, and whether something hangs under it, each one more than it is.
pub(super) const PACK_AT: (usize, usize, usize, usize) = (112, 482, 50, 22);
/// Of the box, under the plate of what is in the bag: battery, metres to him, metres over the ground, one over the other.
pub(super) const BOX_AT: (usize, usize, usize, usize) = (20, 84, 66, 80);
/// And a mark while something hangs there.
const LOAD_AT: (usize, usize, usize, usize) = (72, 142, 10, 14);

/// What the plate over the guns says he has with him.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Has {
    /// Its camera and one; 0: none.
    pub drone: u8,
    pub wires: u8,
    pub load: bool,
}

impl View<'_> {
    pub(super) fn pack_signs(&mut self) {
        let pack = self.game.player().kit.pack;
        if self.game.config.drones && (pack.drone > 0 || pack.wires > 0) {
            let (left, top, wide, high) = PACK_AT;
            self.fill(left, top, wide, high, PLATE);
            let n = (u32::from(pack.drone) + 1) * 100 + (u32::from(pack.wires) + 1) * 10 + 1 + u32::from(pack.load.is_some());
            self.number(left + 44, top + 4, n, DOT_PX, INK.map(f32::from));
        }
        let Some(says) = self.game.box_says() else { return };
        let (left, top, wide, high) = BOX_AT;
        self.fill(left, top, wide, high, PLATE);
        for (k, n) in [says.left, says.away, says.high].into_iter().enumerate() {
            self.number(left + 46, top + 6 + 25 * k, n, DOT_PX, INK.map(f32::from));
        }
        if says.load {
            let (x, y, w, h) = LOAD_AT;
            self.fill(x, y, w, h, [230.0, 170.0, 60.0]);
        }
    }
}

fn plate(frame: &GameFrame, (left, top, wide, high): (usize, usize, usize, usize)) -> bool {
    [(1, 1), (wide - 2, 1), (1, high - 2), (wide - 2, high - 2)].into_iter().all(|(x, y)| frame.pixel((left + x) as u32, (top + y) as u32).iter().all(|c| c.abs_diff(30) <= 34))
}

/// Read off the picture; None: no such plate is there.
pub fn read_pack(frame: &GameFrame) -> Option<Has> {
    if !plate(frame, PACK_AT) {
        return None;
    }
    let n = read_number(frame, (PACK_AT.0 + 44, PACK_AT.1 + 4, DOT_PX), INK)?;
    let (drone, wires, load) = (n / 100, n / 10 % 10, n % 10);
    ((1..=u32::from(CAMERAS) + 1).contains(&drone) && wires > 0 && (1..=2).contains(&load)).then(|| Has { drone: drone as u8 - 1, wires: wires as u8 - 1, load: load == 2 })
}

pub fn read_box(frame: &GameFrame) -> Option<Says> {
    if !plate(frame, BOX_AT) {
        return None;
    }
    let at = |k: usize| read_number(frame, (BOX_AT.0 + 46, BOX_AT.1 + 6 + 25 * k, DOT_PX), INK);
    let p = frame.pixel(LOAD_AT.0 as u32 + 5, LOAD_AT.1 as u32 + 7);
    Some(Says { left: at(0)?, away: at(1)?, high: at(2)?, load: p[0] > 150 && p[2] < 130 })
}

/// A small drawing for the sign that it lies at the feet: `u` to the right of its middle and `h` up, as those of the parts.
pub(super) fn icon(what: &Find, u: f32, h: f32) -> Option<[f32; 3]> {
    let (dark, grey) = ([26.0, 27.0, 30.0], [120.0, 124.0, 130.0]);
    match what {
        Find::Drone { camera, .. } => {
            // From before: the body, its eye in the colour of its camera, two arms and the screws on them.
            let eye = [[70.0, 90.0, 150.0], [150.0, 60.0, 60.0], [60.0, 160.0, 70.0], [230.0, 234.0, 238.0], [90.0, 190.0, 210.0], [230.0, 120.0, 50.0], [245.0, 200.0, 60.0]][*camera as usize % CAMERAS as usize];
            if u.hypot(h - 0.15) < 0.055 { Some(eye) } else if u.abs() < 0.12 && (0.09..0.26).contains(&h) || u.abs() < 0.32 && (h - 0.25).abs() < 0.018 { Some(dark) } else { ((u.abs() - 0.29).abs() < 0.11 && (h - 0.31).abs() < 0.014).then_some(grey) }
        }
        _ => {
            // A spool from the side, and its loose end.
            if u.abs() > 0.13 && u.abs() < 0.17 && (0.05..0.35).contains(&h) { Some(dark) } else { (u.abs() <= 0.13 && (0.1..0.3).contains(&h) || (h - 0.07).abs() < 0.012 && (0.17..0.38).contains(&u)).then_some(grey) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::drone::{Drone, Goes, LASTS};
    use super::super::video::streamed;
    use super::super::world::LootKind;
    use super::super::{Battle, BattleConfig};
    use super::*;

    fn island() -> Battle {
        let mut b = Battle::new(985_410, BattleConfig { size_m: 400.0, bots: 1, like: false, ..BattleConfig::field() });
        (b.config.like, b.air) = (true, None);
        b.set_down(200.0, 200.0, 0.4);
        (b.fighters[0].armed, b.fighters[0].mag) = (true, 30);
        b
    }

    #[test]
    fn what_he_has_with_him_is_read_clean_and_through_a_stream() {
        for (drone, wires, load) in [(1u8, 0u8, None), (0, 2, None), (7, 1, Some(LootKind::Grenade)), (4, 3, None)] {
            let mut b = island();
            (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.wires, b.fighters[0].kit.pack.load) = (drone, wires, load);
            let frame = b.frame();
            for frame in [streamed(&frame, 10.0), frame] {
                assert_eq!(read_pack(&frame), Some(Has { drone, wires, load: load.is_some() }));
            }
        }
        assert_eq!(read_pack(&island().frame()), None);
    }

    #[test]
    fn the_box_says_battery_and_ways() {
        let mut b = island();
        assert_eq!(read_box(&b.frame()), None);
        b.fighters[0].kit.pack.flies = true;
        b.drones.push(Drone { pulls: [0.0; 3], follow: Default::default(), by: 0, camera: 0, at: [230.0, b.land.surface(230.0, 200.0) + 21.0, 200.0], speed: [0.0; 3], about: [230.0, 0.0, 210.0], round: 0.0, steep: 1.0, far: 20.0, left: LASTS / 2, health: 30.0, goes: Goes::Flies, load: Some(LootKind::Grenade) });
        assert_eq!(read_box(&b.frame()), Some(Says { left: 50, away: 30, high: 21, load: true }));
    }
}
