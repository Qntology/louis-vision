//! Houses as rooms: one storey or two, with doors, windows and stairs. A walker needs to know where the stairs are, and a
//! sound comes out of a room through its openings: outside it seems to come from the door, not from the wall.

use super::world::{Block, Solid};

pub const HIGH: f32 = 3.0;
pub const SLAB: f32 = 0.25;
/// From one floor to the next.
pub const STOREY: f32 = HIGH + SLAB;
const THICK: f32 = 0.2;
pub(super) const STEPS: usize = 11;
pub(super) const TREAD: f32 = 0.32;
pub(super) const STAIR_WIDE: f32 = 1.2;
/// Of the houses with two storeys so many have a third, where the whole game is played.
const TALL: f32 = 0.4;

/// A house of the island, or a part of a works (foundry.rs), where one stands within another and over it: a room that is dim, as it has no windows; one that is
/// light; and what is about all of them, where a sound is as free as outside.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Works {
    #[default]
    No,
    Dim,
    Lit,
    Hall,
}

#[derive(Clone, Debug)]
pub struct House {
    pub lo: [f32; 2],
    pub hi: [f32; 2],
    pub floor: f32,
    pub storeys: u32,
    pub openings: Vec<Opening>,
    /// The foot and the head of the stairs, a step before and a step after them.
    pub stairs: Option<([f32; 3], [f32; 3])>,
    /// The same of the flight from the second storey to the third, if there is one.
    pub upper: Option<([f32; 3], [f32; 3])>,
    pub works: Works,
}

/// A door or a window: its middle, the storey it belongs to, the way out through it, and the number of the pane in it, if there was one.
#[derive(Clone, Copy, Debug)]
pub struct Opening {
    pub storey: u32,
    pub at: [f32; 3],
    pub out: f32,
    pub window: bool,
    pub pane: Option<u32>,
}

impl Opening {
    /// A hole over one's head, where stairs go up. `floor`: of its house.
    pub fn is_well(&self, floor: f32) -> bool {
        self.window && self.at[1] - floor - self.storey as f32 * STOREY > 2.5
    }
}

/// A house and one of its storeys.
pub type Room = (usize, u32);

impl House {
    /// The flight that begins on a storey: its foot there and its head on the next.
    pub fn flight(&self, from: u32) -> Option<([f32; 3], [f32; 3])> {
        match from { 0 => self.stairs, 1 => self.upper, _ => None }
    }

    /// From one storey to another: where one leaves the first, where one comes onto the other, and how far it is between the two.
    fn between(&self, a: u32, b: u32) -> Option<([f32; 3], [f32; 3], f32)> {
        let up = b > a;
        let (mut far, mut first, mut last): (f32, Option<[f32; 3]>, Option<[f32; 3]>) = (0.0, None, None);
        for k in 0..a.abs_diff(b) {
            let (foot, head) = self.flight(if up { a + k } else { a - 1 - k })?;
            let (here, there) = if up { (foot, head) } else { (head, foot) };
            far += last.map_or(0.0, |l| apart(l, here)) + apart(here, there);
            first = first.or(Some(here));
            last = Some(there);
        }
        Some((first?, last?, far))
    }

    pub fn storey_at(&self, at: [f32; 3]) -> Option<u32> {
        let inside = (0..2).all(|k| { let v = at[k * 2]; v > self.lo[k] && v < self.hi[k] });
        let up = at[1] - self.floor;
        (inside && up > -0.8 && up < self.storeys as f32 * STOREY).then(|| ((up + 0.3) / STOREY).max(0.0) as u32)
    }
}

/// Four walls with doors and windows, a roof, and sometimes a second storey with stairs along a wall that has no door.
/// `rng` lays the ground floor as it always did; whether there is a storey above has dice of its own.
pub(super) fn build(blocks: &mut Vec<Block>, rng: &mut sandbox_world::rng::Rng, at: [f32; 2], floor: f32, size: [f32; 2], floors: bool, tall: bool) -> House {
    let ([x, z], [w, d]) = (at, size);
    let first_door = rng.below(4);
    let places: Vec<f32> = (0..4u32)
        .map(|side| {
            let (long, gap) = (if side % 2 == 0 { w } else { d }, if has_door(side, first_door) { 2.2 } else { 1.8 });
            rng.range_f32(-long / 2.0 + 1.0, long / 2.0 - 1.0 - gap)
        })
        .collect();
    let mut dice = sandbox_world::rng::Rng::new(((x * 64.0) as u64) << 32 ^ (z * 64.0) as u64 ^ 0x7374_6f72_6579);
    let storeys = if floors && dice.next_f32() < 0.4 { 2 } else { 1 };
    // Whether there is one more has dice of its own again, and is asked only where there may be.
    let more = tall && storeys == 2 && w.min(d) > 8.5 && sandbox_world::rng::Rng::new(((z * 64.0) as u64) << 32 ^ (x * 64.0) as u64 ^ 0x7468_6972_64).next_f32() < TALL;
    let storeys = storeys + u32::from(more);
    let mut home = House { lo: [x - w / 2.0, z - d / 2.0], hi: [x + w / 2.0, z + d / 2.0], floor, storeys, openings: Vec::new(), stairs: None, upper: None, works: Works::No };
    let mut panes: Vec<(usize, Block)> = Vec::new();
    for storey in 0..storeys {
        let base = floor + storey as f32 * STOREY;
        let mut wall = |lo: [f32; 2], hi: [f32; 2], y: [f32; 2]| blocks.push(Block { lo, hi, y: [base + y[0], base + y[1]], solid: Solid::Wall });
        let low = if storey == 0 { -1.0 } else { 0.0 };
        for side in 0..4u32 {
            let alongx = side % 2 == 0;
            let (long, off) = if alongx { (w, d / 2.0) } else { (d, w / 2.0) };
            let off = if side < 2 { off } else { -off };
            // From end to end along the wall: solid, a door or a window, solid.
            let door = storey == 0 && has_door(side, first_door);
            let gap = if has_door(side, first_door) { 2.2 } else { 1.8 };
            let at = if storey == 0 { places[side as usize] } else { dice.range_f32(-long / 2.0 + 1.0, long / 2.0 - 1.0 - gap) };
            let mut piece = |a: f32, b: f32, y: [f32; 2]| {
                let (lo, hi) = if alongx { ([x + a, z + off - THICK / 2.0], [x + b, z + off + THICK / 2.0]) } else { ([x + off - THICK / 2.0, z + a], [x + off + THICK / 2.0, z + b]) };
                wall(lo, hi, y);
            };
            piece(-long / 2.0, at, [low, HIGH]);
            piece(at + gap, long / 2.0, [low, HIGH]);
            piece(at, at + gap, [2.2, HIGH]);
            if !door {
                piece(at, at + gap, [low, 1.0]);
            }
            let middle = at + gap / 2.0;
            let (ox, oz) = if alongx { (x + middle, z + off) } else { (x + off, z + middle) };
            let out = if alongx { if off > 0.0 { 0.0 } else { std::f32::consts::PI } } else if off > 0.0 { std::f32::consts::FRAC_PI_2 } else { -std::f32::consts::FRAC_PI_2 };
            // Every other window of a house with two storeys has glass, and few of the others.
            let glass = floors && !door && dice.next_f32() < if storeys > 1 { 0.5 } else { 0.2 };
            home.openings.push(Opening { storey, at: [ox, base + if door { 1.2 } else { 1.6 }, oz], out, window: !door, pane: None });
            if glass {
                let (lo, hi) = if alongx { ([x + at, z + off - 0.02], [x + at + gap, z + off + 0.02]) } else { ([x + off - 0.02, z + at], [x + off + 0.02, z + at + gap]) };
                panes.push((home.openings.len() - 1, Block { lo, hi, y: [base + 1.0, base + 2.2], solid: Solid::Glass }));
            }
        }
    }
    // Along a wall with a window, so that no door is shut by them; the second flight along the wall across from the first.
    let wall = if storeys > 1 { (first_door + 1 + 2 * dice.below(2)) % 4 } else { 0 };
    for from in 0..storeys - 1 {
        let side = (wall + 2 * from) % 4;
        let floor = floor + from as f32 * STOREY;
        // Under the first there is earth, under the second the ceiling of a room.
        let under = if from == 0 { -0.5 } else { -SLAB };
        let alongx = side % 2 == 0;
        let (long, off) = if alongx { (w, d / 2.0) } else { (d, w / 2.0) };
        let inner = off - THICK / 2.0;
        let (near, far) = if side < 2 { (inner - STAIR_WIDE, inner) } else { (-inner, -inner + STAIR_WIDE) };
        let run = STEPS as f32 * TREAD;
        let begin = dice.range_f32(-long / 2.0 + 1.5, long / 2.0 - 1.5 - run);
        let up = dice.below(2) == 0;
        let mut put = |a: f32, b: f32, c: f32, e: f32, y: [f32; 2]| {
            let (lo, hi) = if alongx { ([x + a, z + c], [x + b, z + e]) } else { ([x + c, z + a], [x + e, z + b]) };
            blocks.push(Block { lo, hi, y: [floor + y[0], floor + y[1]], solid: Solid::Floor });
        };
        for k in 0..STEPS {
            let k_at = if up { k } else { STEPS - 1 - k } as f32;
            put(begin + k_at * TREAD, begin + (k_at + 1.0) * TREAD, near, far, [under, (k + 1) as f32 * STOREY / STEPS as f32]);
        }
        // The floor above, but for the hole over the stairs.
        let (l, o) = (long / 2.0, off);
        let y = [HIGH, STOREY];
        put(-l, begin, -o, o, y);
        put(begin + run, l, -o, o, y);
        if side < 2 { put(begin, begin + run, -o, near, y) } else { put(begin, begin + run, far, o, y) }
        let across = (near + far) / 2.0;
        let place = |a: f32, up: f32| if alongx { [x + a, floor + up, z + across] } else { [x + across, floor + up, z + a] };
        let (foot, head) = if up { (begin - 0.6, begin + run + 0.6) } else { (begin + run + 0.6, begin - 0.6) };
        *(if from == 0 { &mut home.stairs } else { &mut home.upper }) = Some((place(foot, 0.0), place(head, STOREY)));
    }
    for (opening, pane) in panes {
        home.openings[opening].pane = Some(blocks.len() as u32);
        blocks.push(pane);
    }
    let top = floor + storeys as f32 * STOREY - SLAB;
    blocks.push(Block { lo: [x - w / 2.0 - 0.3, z - d / 2.0 - 0.3], hi: [x + w / 2.0 + 0.3, z + d / 2.0 + 0.3], y: [top, top + SLAB], solid: Solid::Roof });
    home
}

fn has_door(side: u32, first: u32) -> bool {
    side == first || side == (first + 2) % 4
}

/// How a sound comes to an ear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Way {
    /// The place it seems to come from: itself, or the opening it comes out of.
    pub from: [f32; 3],
    pub metres: f32,
    /// What is left of it, and how dull it is, 0 to 1.
    pub left: f32,
    pub dull: f32,
    /// How much of a room is in it, 0 to 1.
    pub room: f32,
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The ways out of a room: the last opening, and how far it is to there and through how many. Whole panes keep their openings shut.
fn exits(home: &House, storey: u32, at: [f32; 3], whole: &dyn Fn(u32) -> bool) -> Vec<([f32; 3], f32, u32)> {
    let open = |o: &&Opening| !o.pane.is_some_and(whole);
    let mut out: Vec<_> = home.openings.iter().filter(open).filter(|o| o.storey == storey).map(|o| (o.at, apart(at, o.at), 1)).collect();
    for other in (0..home.storeys).filter(|s| *s != storey) {
        let Some((here, there, long)) = home.between(storey, other) else { continue };
        let far = apart(at, here) + long;
        out.extend(home.openings.iter().filter(open).filter(|o| o.storey == other).map(|o| (o.at, far + apart(there, o.at), 1 + storey.abs_diff(other))));
    }
    out
}

/// The way a sound takes. `free`: nothing solid between two places. Straight if it can; else round through doors, windows and stairs or
/// through the wall, whichever is louder at the ear.
pub fn way(houses: &[House], source: Option<Room>, ear_room: Option<Room>, at: [f32; 3], ear: [f32; 3], half: f32, free: &dyn Fn([f32; 3], [f32; 3]) -> bool, whole: &dyn Fn(u32) -> bool) -> Way {
    let straight = apart(at, ear);
    let in_a_room = |r: &Room| houses[r.0].works != Works::Hall;
    let (source, ear_room) = (source.filter(in_a_room), ear_room.filter(in_a_room));
    let room = match (source, ear_room) {
        (Some(a), Some(b)) if a == b => 1.0,
        (Some(_), Some(_)) => 0.6,
        (Some(_), None) => 0.35,
        (None, Some(_)) => 0.3,
        _ => 0.0,
    };
    if free(at, ear) {
        return Way { from: at, metres: straight, left: 1.0, dull: 0.0, room };
    }
    // Through what stands there. A wooden floor lets more through than walls.
    let above = matches!((source, ear_room), (Some(a), Some(b)) if a.0 == b.0 && a.1 != b.1);
    let through = Way { from: at, metres: straight, left: if above { 0.6 } else { 0.4 }, dull: if above { 0.45 } else { 0.6 }, room };
    let mut best: Option<([f32; 3], f32, u32)> = None;
    let mut may = |from: [f32; 3], metres: f32, turns: u32| {
        if best.is_none_or(|b| metres + turns as f32 * 2.0 < b.1 + b.2 as f32 * 2.0) {
            best = Some((from, metres, turns));
        }
    };
    let out = |r: Room, p: [f32; 3]| exits(&houses[r.0], r.1, p, whole);
    // An opening lies in the wall: a hand before it, towards the other side, it is open.
    let clear = |a: [f32; 3], b: [f32; 3]| { let far = apart(a, b).max(0.1); let t = (0.35 / far).min(0.5); free(std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t), std::array::from_fn(|k| b[k] + (a[k] - b[k]) * t)) };
    match (source, ear_room) {
        (Some(a), Some(b)) if a.0 == b.0 => {
            if let Some((here, there, long)) = houses[a.0].between(a.1, b.1).filter(|_| a.1 != b.1) {
                may(there, apart(at, here) + long + apart(there, ear), a.1.abs_diff(b.1));
            }
        }
        (Some(a), None) => out(a, at).into_iter().filter(|o| clear(o.0, ear)).for_each(|(o, far, n)| may(o, far + apart(o, ear), n)),
        (None, Some(b)) => out(b, ear).into_iter().filter(|o| clear(o.0, at)).for_each(|(o, far, n)| {
            // It comes in through the opening of this room, or up and down the stairs.
            let seems = if n == 1 { o } else { houses[b.0].flight(b.1.saturating_sub(1)).map_or(o, |(foot, head)| if b.1 == 0 { foot } else { head }) };
            may(seems, far + apart(o, at), n);
        }),
        (Some(a), Some(b)) => {
            let (from, to) = (out(a, at), out(b, ear));
            for (o, far, n) in &from {
                for (p, more, m) in to.iter().filter(|p| p.2 == 1 && clear(*o, p.0)) {
                    may(*p, far + apart(*o, *p) + more, n + m);
                }
            }
        }
        (None, None) => {}
    }
    let louder = |w: &Way| w.left * half / (half + w.metres) * (1.0 - 0.5 * w.dull);
    let around = best.map(|(from, metres, turns)| Way { from, metres, left: 0.8f32.powi(turns as i32), dull: 0.12 * turns as f32, room });
    around.filter(|w| louder(w) > louder(&through)).unwrap_or(through)
}

#[cfg(test)]
mod tests {
    use super::super::sound::SoundKind;
    use super::super::world::turn_between;
    use super::super::{Battle, BattleConfig, Repeat, StepInput};
    use super::*;

    fn island(seed: u64) -> Battle {
        Battle::new(seed, BattleConfig { bots: 1, first_wait_s: 600.0, ..BattleConfig::default() })
    }

    fn put(b: &mut Battle, i: usize, at: [f32; 3]) {
        (b.fighters[i].x, b.fighters[i].y, b.fighters[i].z) = (at[0], at[1], at[2]);
        b.fighters[i].stays_put();
    }

    #[test]
    fn one_can_climb_every_stair_and_come_down_again() {
        let (mut climbed, mut all) = (0, 0);
        for seed in 0..3 {
            let mut b = island(seed);
            let homes = b.houses.clone();
            for (foot, head) in homes.iter().filter_map(|h| h.stairs) {
                all += 1;
                put(&mut b, 0, foot);
                let way = (head[0] - foot[0]).atan2(head[2] - foot[2]);
                (0..90).for_each(|_| { b.walk(0, way, 3.0); });
                let up = b.fighters[0].y - foot[1];
                (0..90).for_each(|_| { b.walk(0, way + std::f32::consts::PI, 3.0); });
                climbed += u32::from((up - STOREY).abs() < 0.05 && b.fighters[0].y - foot[1] < 0.6);
            }
        }
        assert!(all > 30 && climbed * 100 >= all * 95, "{climbed} of {all}");
    }

    fn tall(seed: u64, bots: u32) -> Battle {
        let mut b = super::super::raid::tests::on_an_island(seed, 800.0, bots);
        (b.goes_on, b.third, b.config.body_camera) = (true, false, false);
        b
    }

    #[test]
    fn some_houses_have_a_third_storey_and_one_gets_there_and_back() {
        let (mut climbed, mut all, mut two) = (0u32, 0u32, 0u32);
        for seed in 0..4 {
            let mut b = tall(seed, 1);
            let homes = b.houses.clone();
            two += homes.iter().filter(|h| h.storeys == 2).count() as u32;
            for h in homes.iter().filter(|h| h.storeys == 3) {
                all += 1;
                let (foot, head) = h.upper.expect("the second flight");
                assert!((foot[1] - h.floor - STOREY).abs() < 0.01 && (head[1] - h.floor - 2.0 * STOREY).abs() < 0.01 && h.storey_at(head) == Some(2));
                put(&mut b, 0, foot);
                let way = (head[0] - foot[0]).atan2(head[2] - foot[2]);
                (0..140).for_each(|_| { b.walk(0, way, 3.0); });
                let up = b.fighters[0].y - foot[1];
                (0..140).for_each(|_| { b.walk(0, way + std::f32::consts::PI, 3.0); });
                climbed += u32::from((up - STOREY).abs() < 0.05 && b.fighters[0].y - foot[1] < 0.6);
            }
        }
        assert!(all >= 10 && two > all && climbed * 100 >= all * 95, "{climbed} of {all}, {two} with two");
        // The other rules know nothing of it.
        assert!(island(1).houses.iter().all(|h| h.storeys < 3 && h.upper.is_none()));
    }

    #[test]
    fn a_bot_finds_its_way_from_the_door_to_the_third_storey_and_down_again() {
        let (mut up, mut down, mut all) = (0, 0, 0);
        for seed in 0..3 {
            let mut b = tall(seed, 1);
            b.loot.clear();
            b.lying.clear();
            let homes = b.houses.clone();
            let locked = b.locked_houses();
            for (_, h) in homes.iter().enumerate().filter(|(n, h)| h.storeys == 3 && !locked.contains(n)).take(4) {
                let door = h.openings.iter().find(|o| !o.window).unwrap();
                // Just within the door: to find a door from outside is another matter than stairs.
                let out = [door.at[0] - 1.2 * door.out.sin(), h.floor, door.at[2] - 1.2 * door.out.cos()];
                // A free place up there, away from the hole.
                let top = h.floor + 2.0 * STOREY;
                let Some(goal) = (0..40).map(|k| { let (a, c) = ((k % 8) as f32 / 8.0, (k / 8) as f32 / 5.0); [h.lo[0] + 1.0 + a * (h.hi[0] - h.lo[0] - 2.0), top, h.lo[1] + 1.0 + c * (h.hi[1] - h.lo[1] - 2.0)] }).find(|p| (b.support(p[0], p[2], top + 0.1) - top).abs() < 0.02) else { continue };
                all += 1;
                put(&mut b, 1, out);
                b.stand(0, (2.0, 2.0), 0);
                let comes = |b: &mut Battle, to: [f32; 3], there: &dyn Fn(&Battle) -> bool| (0..1500).any(|k| {
                    if k % 100 == 0 && std::env::var_os("TRACE").is_some() {
                        let f = &b.fighters[1];
                        eprintln!("seed {seed} k {k} at {:.1},{:.2},{:.1} up {:.2} to {:.1},{:.1},{:.1} via {:?} stairs {:.1?} upper {:.1?} house {:.1?} {:.1?}", f.x, f.y, f.z, f.y - h.floor, to[0], to[1], to[2], b.next_on_the_way(1, to), h.stairs, h.upper, h.lo, h.hi);
                    }
                    (b.fighters[1].goal, b.fighters[1].goal_y, b.fighters[1].mind.known) = ((to[0], to[2]), to[1], None);
                    b.wander(1);
                    b.swing_doors();
                    there(b)
                });
                let there = comes(&mut b, goal, &|b| b.fighters[1].y > top - 0.1);
                up += u32::from(there);
                down += u32::from(there && comes(&mut b, out, &|b| b.fighters[1].y < h.floor + 0.1));
            }
        }
        assert!(all >= 6 && up * 10 >= all * 8 && down * 10 >= up * 8, "{up} up and {down} down of {all}");
    }

    /// For the eye: SHOW=FOLDER writes one from outside and its stairs from within.
    #[test]
    fn a_house_with_three_storeys_is_drawn_with_three_rows_of_windows() {
        let mut b = tall(1, 0);
        let (n, h) = b.houses.iter().enumerate().find(|(_, h)| h.storeys == 3).map(|(n, h)| (n, h.clone())).unwrap();
        let mid = [(h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0];
        let mut views = Vec::new();
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4 + 0.3;
            let p = [mid[0] + 17.0 * a.sin(), 0.0, mid[1] + 17.0 * a.cos()];
            let y = b.land.height(p[0], p[2]);
            if b.room_for([p[0], y + 0.02, p[2]]) && !b.blocked([p[0], y + 1.6, p[2]], [mid[0] + 8.0 * a.sin(), h.floor + 5.0, mid[1] + 8.0 * a.cos()]) { views.push(([p[0], y, p[2]], a + std::f32::consts::PI, 0.12)); }
        }
        let (foot, head) = h.upper.unwrap();
        let way = (head[0] - foot[0]).atan2(head[2] - foot[2]);
        views.truncate(3);
        views.push(([foot[0] - 0.3 * way.sin(), foot[1], foot[2] - 0.3 * way.cos()], way, 0.25));
        views.push((head, way + std::f32::consts::PI, -0.4));
        for (k, (at, yaw, pitch)) in views.iter().enumerate() {
            put(&mut b, 0, *at);
            (b.fighters[0].yaw, b.fighters[0].pitch) = (*yaw, *pitch);
            b.fighters[0].stays_put();
            let f = b.frame();
            if let Some(folder) = std::env::var_os("SHOW") {
                std::fs::write(std::path::Path::new(&folder).join(format!("tall{k}.ppm")), [format!("P6 {} {} 255\n", f.width, f.height).into_bytes(), f.rgb.clone()].concat()).unwrap();
            }
        }
        assert!(views.len() >= 3 && h.openings.iter().filter(|o| o.storey == 2 && o.window).count() == 4, "house {n}, {} views", views.len());
    }

    #[test]
    fn who_steps_over_the_edge_falls_to_the_floor_below() {
        let mut b = island(0);
        let home = b.houses.iter().find(|h| h.storeys == 2).unwrap().clone();
        let (foot, head) = home.stairs.unwrap();
        // Above the middle of the stairs there is only the hole.
        put(&mut b, 0, [(foot[0] + head[0]) / 2.0, head[1], (foot[2] + head[2]) / 2.0]);
        b.act(&[StepInput { repeat: Repeat(60), ..Default::default() }]).unwrap();
        let fell = head[1] - b.fighters[0].y;
        assert!((1.2..2.2).contains(&fell), "{fell}");
    }

    #[test]
    fn bots_go_up_for_what_lies_there_and_come_down_again() {
        let mut b = Battle::new(2, BattleConfig { bots: 99, first_wait_s: 120.0, bots_play: super::super::Level::Low, ..BattleConfig::default() });
        let (mut above, mut taken) = (std::collections::HashSet::new(), 0);
        let mut down = std::collections::HashSet::new();
        for _ in 0..500 {
            if b.act(&[StepInput::wait(15)]).unwrap().over {
                break;
            }
            b.fighters[0].health = 100.0;
            for i in 1..b.fighters.len() {
                if b.fighters[i].alive {
                    if b.upstairs(i).is_some() { above.insert(i); } else if above.contains(&i) { down.insert(i); }
                }
            }
            taken = b.loot.iter().filter(|l| l.taken && b.room_of([l.x, l.y + 0.1, l.z]).is_some_and(|r| r.1 == 1)).count();
        }
        assert!(above.len() >= 8 && down.len() * 10 >= above.len() * 6 && taken >= 6, "{} went up, {} came down, {taken} things taken there", above.len(), down.len());
    }

    #[test]
    fn a_sound_in_a_house_comes_out_of_its_door_and_rings() {
        let b = island(1);
        let mut around = 0;
        for home in b.houses.iter().take(40) {
            let at = [(home.lo[0] + home.hi[0]) / 2.0, home.floor + 1.5, (home.lo[1] + home.hi[1]) / 2.0];
            let source = b.room_of(at);
            assert_eq!(source.map(|s| s.1), Some(0));
            for k in 0..8 {
                let a = k as f32 * 0.785;
                let ear = [at[0] + a.sin() * 22.0, at[1], at[2] + a.cos() * 22.0];
                if b.room_of(ear).is_some() {
                    continue;
                }
                let free = |a: [f32; 3], c: [f32; 3]| !b.blocked(a, c);
                let w = way(&b.houses, source, b.room_of(ear), at, ear, 22.0, &free, &|_| false);
                assert!(w.room > 0.2 && w.metres >= apart(at, ear) - 0.01);
                if w.from != at {
                    around += 1;
                    assert!(home.openings.iter().any(|o| o.at == w.from), "{w:?}");
                    assert!(w.left > 0.5);
                }
            }
        }
        assert!(around > 40, "{around}");
    }

    #[test]
    fn steps_above_are_heard_through_the_floor_or_from_the_stairs_and_are_known_to_be_above() {
        let mut b = island(0);
        let i = b.houses.iter().position(|h| h.storeys == 2).unwrap();
        let home = b.houses[i].clone();
        let (foot, _) = home.stairs.unwrap();
        put(&mut b, 0, foot);
        let at = [home.lo[0] + 1.5, home.floor + STOREY + 0.05, home.lo[1] + 1.5];
        b.make_sound(SoundKind::Run, 77, at, 1);
        b.act(&[StepInput { repeat: Repeat(20), ..Default::default() }]).unwrap();
        let heard = b.mixer.heard.iter().find(|h| h.by == 77).expect("heard");
        assert!(heard.up > 1.0 && heard.distance_m < 16.0, "{heard:?}");
        assert!(turn_between(heard.bearing, (at[0] - foot[0]).atan2(at[2] - foot[2]) - b.fighters[0].yaw).abs() < 0.05);
    }

    /// A window with a sill of a storey, somebody a step before it, and where he looks.
    fn before_a_window(b: &mut Battle, storey: u32, glass: bool) -> Option<(Opening, f32)> {
        let found = b.houses.iter().flat_map(|h| h.openings.iter().map(move |o| (o, h.floor))).filter(|(o, _)| o.window && o.storey == storey && o.pane.is_some() == glass).map(|(o, f)| (*o, f)).collect::<Vec<_>>();
        found.into_iter().find(|(o, floor)| {
            let stand = |far: f32| (o.at[0] + o.out.sin() * far, o.at[2] + o.out.cos() * far);
            let (x, z) = stand(-0.7);
            let feet = floor + storey as f32 * STOREY;
            put(b, 0, [x, feet, z]);
            (b.fighters[0].yaw, b.fighters[0].pitch) = (o.out, 0.0);
            let (a, c) = stand(1.5);
            b.is_free_at(a, c, b.support(a, c, feet)) && b.support(x, z, feet) > feet - 0.1
        })
    }

    #[test]
    fn one_vaults_through_a_window_and_the_glass_breaks_and_is_heard() {
        for (storey, glass) in [(0, false), (0, true), (1, false), (1, true)] {
            let mut b = island(3);
            let (o, floor) = before_a_window(&mut b, storey, glass).expect("a window");
            b.act(&[StepInput::hold(&["Space"], 1), StepInput { repeat: Repeat(75), ..Default::default() }]).unwrap();
            let me = b.player();
            let out = (me.x - o.at[0]) * o.out.sin() + (me.z - o.at[2]) * o.out.cos();
            assert!(out > 0.3 && (me.y - floor).abs() < 1.6, "storey {storey}, glass {glass}: {out} m out, {} m up", me.y - floor);
            assert_eq!(b.broken.len(), usize::from(glass));
            assert_eq!(b.mixer.heard.iter().any(|h| h.kind == SoundKind::Glass), glass);
        }
    }

    #[test]
    fn a_round_breaks_a_pane_and_flies_on_and_nobody_walks_through_a_window() {
        let mut b = island(3);
        let (o, _) = before_a_window(&mut b, 0, true).expect("a window");
        b.act(&[StepInput::hold(&["w"], 40)]).unwrap();
        let me = b.player();
        assert!((me.x - o.at[0]) * o.out.sin() + (me.z - o.at[2]) * o.out.cos() < 0.0);
        (b.fighters[0].armed, b.fighters[0].mag) = (true, 5);
        b.act(&[StepInput { buttons: vec!["0".into()], ..Default::default() }]).unwrap();
        assert!(o.pane.is_some_and(|p| b.broken.contains(&p)));
    }

    #[test]
    fn a_deep_fall_hurts_and_one_from_the_upper_floor_does_not() {
        for (high, hurts) in [(STOREY, false), (7.0, true), (30.0, true)] {
            let mut b = island(0);
            b.clear_field();
            let ground = b.land.height(100.0, 100.0);
            put(&mut b, 0, [100.0, ground + high, 100.0]);
            b.act(&[StepInput { repeat: Repeat(120), ..Default::default() }]).unwrap();
            assert_eq!(b.player().health < 100.0, hurts, "{high} m: {}", b.player().health);
            assert_eq!(b.player().alive, high < 20.0);
        }
    }

    #[test]
    fn the_island_of_a_seed_is_laid_out_as_before_with_or_without_storeys() {
        let of = |floors: bool| Battle::new(5, BattleConfig { floors, bots: 3, ..BattleConfig::default() });
        let (flat, high) = (of(false), of(true));
        assert!(flat.houses.iter().all(|h| h.storeys == 1) && high.houses.iter().filter(|h| h.storeys == 2).count() * 10 > high.houses.len() * 2);
        assert!(flat.houses.iter().zip(high.houses.iter()).all(|(a, b)| a.lo == b.lo && a.hi == b.hi && a.floor == b.floor));
        assert!(flat.loot.iter().zip(&high.loot).all(|(a, b)| (a.x, a.z, a.kind) == (b.x, b.z, b.kind)));
        assert_eq!(flat.fighters[2].x, high.fighters[2].x);
    }
}
