//! Doors that open and shut, with `close`. In a house people live in hangs mostly one leaf, in sheds, stores and larger houses two, and each of them is
//! moved by itself. All are shut when the match begins. A shut one stops feet, looks, rounds and sounds. While it swings it stops looks and rounds where it
//! is drawn; feet pass from half of the way on. Open it lies flat on the wall outside, as houses.rs draws it, or stands out where the wall has no room
//! beside it.

use super::houses::{side_of, HALF_WALL};
use super::rooms::{House, Opening, Works, HIGH};
use super::sound::SoundKind;
use super::world::{turn_between, Battle, Block, Fighter, Solid, BODY_R};

/// Half of a doorway with two leaves, and of one with a single leaf.
pub(super) const HALF_GAP: f32 = 1.1;
pub(super) const HALF_SINGLE: f32 = 0.575;
/// Two leaves just meet, and no round goes between them.
const MEETS: f32 = 0.002;
pub(super) const HALF_THICK: f32 = 0.025;
/// How high a leaf is, and how far below the floor it goes on: the land outside may lie lower.
pub(super) const TALL: f32 = 2.2;
pub(super) const BELOW: f32 = -1.0;
/// Steps until it stands open or is shut. Assumed: about as long as the hand is out in public videos.
const SWINGS: u32 = 14;
/// From so near the key moves it.
const REACH: f32 = 1.9;
/// How far a leaf turns that is kicked into the room: it stands in line with the side of the gap.
const INWARD: f32 = 1.53;
/// How far from its hinge a leaf may come to be, for whoever looks for it on the grid.
pub(super) const SWEEPS: f32 = 1.35;
/// How far from the middle of a gap somebody has to keep who goes through it.
const SHOULDERS: f32 = BODY_R + 0.05;

/// One leaf where it hangs. It never changes.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    /// The house, and which of its sides: 0 to z, 1 to x, 2 and 3 the other way.
    pub house: u32,
    pub side: usize,
    /// The middle of what it shuts, on the floor, half of how wide that is, and the way out through it.
    pub at: [f32; 3],
    pub half: f32,
    pub out: f32,
    /// Its number among the blocks.
    pub leaf: u32,
    /// Whether its hinge is at the far end of what it shuts, counted along the wall; and the other leaf of the same doorway.
    far_hinge: bool,
    pub twin: Option<u32>,
    /// Whether the wall has room for it beside the doorway.
    pub(super) room: bool,
    /// How far below its floor it goes: [`BELOW`], or not at all where the floor is a slab with something under it.
    pub(super) below: f32,
}

/// How a door stands: 0 shut, 1 open, and which way it moves.
#[derive(Clone, Copy, Debug, Default)]
pub struct Swing {
    pub part: f32,
    pub opens: bool,
    /// Kicked in (kicks.rs): it flies fast, or stands in the room and not outside; and its lock has had a kick.
    pub hard: bool,
    pub inward: bool,
    pub struck: bool,
    /// It withstood a kick and only shakes: whoever stands behind it does not open it by that.
    pub shakes: bool,
}

/// A leaf where it is just now: its hinge, the way from there to its free edge, how broad it is, and the way its outer face looks.
#[derive(Clone, Copy, Debug)]
pub(super) struct Leaf {
    pub hinge: [f32; 2],
    pub along: [f32; 2],
    pub wide: f32,
    pub face: [f32; 2],
    pub floor: f32,
    pub below: f32,
}

/// Where a look meets a leaf: how far, how far from the hinge, and the way the side it meets looks, over the ground.
#[derive(Clone, Copy, Debug)]
pub(super) struct Met {
    pub near: f32,
    pub far: f32,
    pub s: f32,
    pub n: [f32; 2],
}

impl Door {
    /// Its block: where it is when it is shut.
    pub(super) fn block(&self) -> Block {
        let l = self.stands(0.0);
        let end = [l.hinge[0] + l.along[0] * l.wide, l.hinge[1] + l.along[1] * l.wide];
        let wide = [0, 1].map(|a| HALF_THICK * l.face[a].abs());
        Block { lo: [0, 1].map(|a| l.hinge[a].min(end[a]) - wide[a]), hi: [0, 1].map(|a| l.hinge[a].max(end[a]) + wide[a]), y: [self.at[1] + self.below, self.at[1] + TALL], solid: Solid::Door }
    }

    /// Where it is when it is `part` of the way open. Below 0: so far into the room, where only a kick brings it.
    pub(super) fn stands(&self, part: f32) -> Leaf {
        let (inward, part) = (part < 0.0, part.abs());
        let out = [self.out.sin(), self.out.cos()].map(|v: f32| v.round());
        // Along the wall, from the hinge to its free edge.
        let to_edge = if self.far_hinge { -1.0 } else { 1.0 };
        let wall = [out[1].abs() * to_edge, out[0].abs() * to_edge];
        let turned = part * part * (3.0 - 2.0 * part);
        // Flat on the wall it lies beside the frame, a hand's breadth from where it hung.
        let (angle, aside) = if inward { (-turned * INWARD, 0.0) } else if self.room { (turned * std::f32::consts::PI, 0.13 * turned) } else { (turned * std::f32::consts::FRAC_PI_2, 0.0) };
        let deep = HALF_WALL - 0.045 + 0.08 * turned;
        let (sin, cos) = angle.sin_cos();
        Leaf {
            hinge: [0, 1].map(|a| self.at[a * 2] - wall[a] * (self.half + aside) + out[a] * deep),
            along: [0, 1].map(|a| wall[a] * cos + out[a] * sin),
            wide: 2.0 * self.half + MEETS,
            face: [0, 1].map(|a| out[a] * cos - wall[a] * sin),
            floor: self.at[1],
            below: self.below,
        }
    }

    /// A place as its doorway has it: how far out of it, and how far along the wall from the middle of what it shuts.
    pub(super) fn sees(&self, x: f32, z: f32) -> (f32, f32) {
        let (dx, dz) = (x - self.at[0], z - self.at[2]);
        (dx * self.out.sin() + dz * self.out.cos(), if self.side % 2 == 0 { dx } else { dz })
    }
}

impl Leaf {
    /// Where a line over the ground goes through it, whatever the height.
    pub fn crossed(&self, o: [f32; 2], d: [f32; 2]) -> Option<Met> {
        let dot = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
        let from = [o[0] - self.hinge[0], o[1] - self.hinge[1]];
        let (p, q) = ([dot(from, self.along), dot(from, self.face)], [dot(d, self.along), dot(d, self.face)]);
        let (mut near, mut far, mut n) = (0.0f32, f32::INFINITY, [0.0; 2]);
        for (o, d, lo, hi, way) in [(p[0], q[0], 0.0, self.wide, self.along), (p[1], q[1], -HALF_THICK, HALF_THICK, self.face)] {
            if d.abs() < 1e-7 {
                if o < lo || o > hi {
                    return None;
                }
                continue;
            }
            let (a, b) = ((lo - o) / d, (hi - o) / d);
            if a.min(b) > near {
                (near, n) = (a.min(b), way.map(|v| -v * d.signum()));
            }
            far = far.min(a.max(b));
        }
        (near <= far && n != [0.0; 2]).then(|| Met { near, far, s: p[0] + q[0] * near, n })
    }

    /// Where a ray meets it, in lengths of `d`.
    fn meets(&self, o: [f32; 3], d: [f32; 3]) -> Option<f32> {
        let met = self.crossed([o[0], o[2]], [d[0], d[2]])?;
        let up = |t: f32| o[1] + d[1] * t - self.floor;
        let inside = |v: f32| (self.below..TALL).contains(&v);
        // Over its upper edge a ray may come in between its two faces: as thin as it is, that is the edge.
        (inside(up(met.near)) || inside(up(met.far))).then_some(met.near)
    }
}

impl Battle {
    /// The door that a block is.
    fn leaf_of(&self, block: u32) -> Option<usize> {
        let d = block.checked_sub(self.homes.as_ref()?.first_leaf)? as usize;
        (d < self.doors.len()).then_some(d)
    }

    pub(super) fn door(&self, d: usize) -> &Door {
        &self.homes.as_ref().expect("doors hang in houses").doors[d]
    }

    /// Over the ground, from its hinge to its free edge as it stands now.
    pub(super) fn leaf_over_the_ground(&self, d: usize) -> Option<([f32; 2], [f32; 2])> {
        let l = self.leaf_as_it_stands(self.door(d).leaf)?;
        Some((l.hinge, [0, 1].map(|k| l.hinge[k] + l.along[k] * l.wide)))
    }

    /// Whether feet do not pass: from half of its way on they do.
    pub fn is_shut(&self, d: usize) -> bool {
        self.doors[d].part < 0.5
    }

    /// The same by its number among the blocks.
    pub(super) fn leaf_is_shut(&self, block: u32) -> bool {
        self.leaf_of(block).is_some_and(|d| self.is_shut(d))
    }

    /// Whether the whole doorway is shut of which this is a leaf.
    pub(super) fn doorway_is_shut(&self, block: u32) -> bool {
        self.leaf_of(block).is_some_and(|d| self.is_shut(d) && self.door(d).twin.is_none_or(|t| self.is_shut(t as usize)))
    }

    /// The leaf of a block as it stands, unless it lies on the wall: then it is a part of that.
    pub(super) fn leaf_as_it_stands(&self, block: u32) -> Option<Leaf> {
        let d = self.leaf_of(block)?;
        let (door, Swing { part, inward, .. }) = (self.door(d), self.doors[d]);
        (part < 1.0 || !door.room || inward).then(|| door.stands(if inward { -part } else { part }))
    }

    /// Where a look or a round is stopped by a leaf. `feet`: only by one that is shut.
    pub(super) fn meets_a_leaf(&self, block: u32, o: [f32; 3], d: [f32; 3], feet: bool) -> Option<f32> {
        if feet && !self.leaf_is_shut(block) {
            return None;
        }
        self.leaf_as_it_stands(block)?.meets(o, d)
    }

    /// The doors about a place.
    fn doors_about(&self, x: f32, z: f32, reach: f32) -> Vec<usize> {
        if self.doors.is_empty() {
            return Vec::new();
        }
        let mut all: Vec<usize> = self.ids_around(x, z, reach).filter(|i| self.blocks[*i as usize].solid == Solid::Door).filter_map(|i| self.leaf_of(i)).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// How far somebody is from the nearest place of what a door shuts, and the way to its middle.
    fn doorway(&self, d: usize, x: f32, z: f32) -> (f32, f32) {
        let door = self.door(d);
        let (out, aside) = door.sees(x, z);
        (out.hypot((aside.abs() - door.half).max(0.0)), (door.at[0] - x).atan2(door.at[2] - z))
    }

    /// Whether a doorway of the ground floor is shut just now, both leaves of it if there are two.
    pub fn door_shut(&self, o: &Opening) -> bool {
        !o.window && o.pane.is_some_and(|leaf| self.doorway_is_shut(leaf))
    }

    /// Of every side of a house, by its number: how its door stands at the lower and at the upper half along the wall. None: there hangs none.
    fn doors_of(&self, house: u32) -> [[Option<usize>; 2]; 4] {
        let mut all = [[None; 2]; 4];
        if let Some(from) = self.homes.as_ref().map(|h| h.doors_from[house as usize] as usize) {
            for d in (from..self.doors.len()).take_while(|d| self.door(*d).house == house) {
                let door = self.door(d);
                if door.twin.is_none() { all[door.side] = [Some(d); 2] } else { all[door.side][usize::from(door.far_hinge)] = Some(d) }
            }
        }
        all
    }

    /// Which halves of the doorways of a house are shut, by its sides.
    pub(super) fn shut_sides(&self, house: u32) -> [[bool; 2]; 4] {
        self.doors_of(house).map(|side| side.map(|d| d.is_some_and(|d| self.is_shut(d))))
    }

    /// Which doors of a side lie open on the wall: the one with its hinge at the lower end, and that at the upper.
    pub(super) fn open_sides(&self, house: u32, side: usize) -> [bool; 2] {
        let mut flat = [false; 2];
        for d in self.doors_of(house)[side].into_iter().flatten().filter(|d| self.doors[*d].part >= 1.0 && self.door(*d).room && !self.doors[*d].inward) {
            flat[usize::from(self.door(d).far_hinge)] = true;
        }
        flat
    }

    /// The door that the key would move: near, and of those the one nearest to the middle of his view. Who stands in what it shuts has none.
    pub fn door_before(&self, i: usize) -> Option<usize> {
        let f = &self.fighters[i];
        if self.doors.is_empty() || f.swims || !f.alive {
            return None;
        }
        let near = self.doors_about(f.x, f.z, REACH).into_iter().filter(|d| (self.door(*d).at[1] - f.y).abs() < 1.2).map(|d| (d, self.doorway(d, f.x, f.z)));
        let before = near.filter(|(d, (far, middle))| (0.3..REACH).contains(far) && self.door(*d).sees(f.x, f.z).0.abs() > 0.25 && turn_between(f.yaw, *middle).abs() < 0.95);
        before.min_by(|a, b| turn_between(f.yaw, a.1 .1).abs().total_cmp(&turn_between(f.yaw, b.1 .1).abs())).map(|(d, _)| d)
    }

    /// Opens a shut door and shuts an open one, the other leaf stays. It is heard.
    pub(super) fn turns_door(&mut self, i: usize, d: usize) {
        if self.stays_locked(i, d) {
            return;
        }
        self.doors[d].opens ^= true;
        (self.doors[d].hard, self.doors[d].shakes) = (false, false);
        if !self.swinging.contains(&(d as u32)) {
            self.swinging.push(d as u32);
        }
        let at = self.door(d).at;
        if i == self.me && self.doors[d].opens {
            self.tally.doors += 1;
        }
        self.sound(SoundKind::Door, i, [at[0], at[1] + 1.1, at[2]]);
    }

    /// For tests and pictures: a door that stands open so far from the beginning, 0 to 1.
    pub fn sets_door(&mut self, d: usize, part: f32) {
        self.doors[d] = Swing { part, opens: part > 0.0, ..Swing::default() };
    }

    /// The leaves that hang in a doorway, by their numbers among the doors.
    pub fn leaves(&self, o: &Opening) -> Vec<usize> {
        let first = o.pane.filter(|_| !o.window).and_then(|p| self.leaf_of(p));
        first.into_iter().flat_map(|d| [Some(d), self.door(d).twin.map(|t| t as usize)]).flatten().collect()
    }

    /// Every door that moves goes on. It does not shut on somebody: then it opens again.
    pub(super) fn swing_doors(&mut self) {
        let mut moving = std::mem::take(&mut self.swinging);
        moving.retain(|d| {
            let d = *d as usize;
            if !self.doors[d].opens {
                let floor = self.door(d).at[1];
                let stands_in_it = |f: &Fighter| f.alive && (f.y - floor).abs() < 1.5 && self.doorway(d, f.x, f.z).0 < BODY_R + 0.15;
                let held = self.fighters.iter().any(stands_in_it);
                self.doors[d].opens = held && !self.doors[d].shakes;
            }
            let door = &mut self.doors[d];
            door.part = (door.part + if door.opens { 1.0 } else { -1.0 } / if door.hard { super::kicks::FLIES_OPEN } else { SWINGS } as f32).clamp(0.0, 1.0);
            if door.part == 0.0 {
                (door.hard, door.inward, door.shakes) = (false, false, false);
            }
            door.part > 0.0 && door.part < 1.0
        });
        self.swinging = moving;
    }

    /// A bot that wants through a wall where there is a doorway, or close beside one, goes through the middle of a leaf of it: of the open one if one is, else it
    /// opens the nearer and waits until it can pass. The way it has to go now; None while it waits.
    pub(super) fn goes_through_a_door(&mut self, i: usize, way: f32) -> Option<f32> {
        if self.doors.is_empty() {
            return Some(way);
        }
        let f = &self.fighters[i];
        let (x, y, z) = (f.x, f.y, f.z);
        // Where its line comes to the wall, and how far that is beside what the door shuts.
        let crosses = |d: usize| {
            let door = self.door(d);
            if (door.at[1] - y).abs() > 1.2 {
                return None;
            }
            let ((out, aside), (dout, daside)) = (door.sees(x, z), { let (s, c) = way.sin_cos(); (s * door.out.sin() + c * door.out.cos(), if door.side % 2 == 0 { s } else { c }) });
            // Towards the wall, or in it.
            let t = if out.abs() < 0.42 { 0.0 } else if out * dout < 0.0 { out.abs() / dout.abs().max(0.05) } else { return None };
            let beside = (aside + daside * t).clamp(aside - 2.0, aside + 2.0);
            (out.abs() < 1.8 && beside.abs() < door.half + 0.75 && aside.abs() < door.half + 1.8).then_some((d, beside.abs(), out, aside, beside, dout))
        };
        let near: Vec<_> = self.doors_about(x, z, 1.9).into_iter().filter_map(crosses).collect();
        // An open one is worth a step aside.
        let cost = |c: &(usize, f32, f32, f32, f32, f32)| c.1 + if self.is_shut(c.0) { 0.9 } else { 0.0 };
        let Some(&(d, _, out, aside, beside, dout)) = near.iter().min_by(|a, b| cost(a).total_cmp(&cost(b))) else { return Some(way) };
        let door = *self.door(d);
        let may = (door.half - SHOULDERS).max(0.0);
        if self.is_shut(d) {
            if out.abs() < 1.5 && aside.abs() < door.half + 0.5 && self.wants_to_kick(i, d) && self.kicks_in(i, d) {
                return None;
            }
            if out.abs() < 0.9 && aside.abs() < door.half + 0.2 {
                if !self.doors[d].opens {
                    self.turns_door(i, d);
                }
                self.fighters[i].moving = false;
                return None;
            }
        } else if out.abs() > 0.42 && aside.abs() <= may && beside.abs() <= may {
            return Some(way);
        }
        // To the place in the gap nearest to its line; before it stands square to the gap it keeps before the wall, in it it goes straight on.
        let to = beside.clamp(-may, may);
        let ahead = if out.abs() < 0.42 { dout.signum() * 0.6 } else if aside.abs() > may && out.abs() < 0.75 && (aside - to).abs() > 0.12 { 0.0 } else { -out };
        let along = to - aside;
        let (s, c) = door.out.sin_cos();
        let (wx, wz) = if door.side % 2 == 0 { (1.0, 0.0) } else { (0.0, 1.0) };
        Some((s * ahead + wx * along).atan2(c * ahead + wz * along))
    }
}

/// The doors of all houses. `first`: the number that the first of them gets among the blocks. `half`: of a house, half of how wide its doorways are.
pub(super) fn hang(houses: &[House], half: impl Fn(usize) -> f32, first: u32, hinge: impl Fn(usize, usize) -> bool) -> Vec<Door> {
    let mut doors: Vec<Door> = Vec::new();
    for (i, h) in houses.iter().enumerate() {
        for o in h.openings.iter().filter(|o| !o.window) {
            let (side, half) = (side_of(o.out), half(i));
            let k = side % 2;
            let s = o.at[k * 2] - h.lo[k];
            let floor = [o.at[0], o.at[1] - 1.2, o.at[2]];
            let long = h.hi[k] - h.lo[k];
            let n = doors.len() as u32;
            let one = |far_hinge: bool, middle: f32, half: f32, leaf: u32, twin: Option<u32>| {
                let mut at = floor;
                at[k * 2] += middle;
                Door { house: i as u32, side, below: if h.works == Works::No { BELOW } else { 0.0 }, at, half, out: o.out, leaf: first + leaf, far_hinge, twin, room: if far_hinge { s + middle + half + 0.13 + 2.0 * half < long - 0.1 } else { s + middle - half - 0.13 - 2.0 * half > 0.1 } }
            };
            if half < 0.8 {
                doors.push(one(hinge(i, side), 0.0, half, n, None));
            } else {
                doors.extend([one(false, -half / 2.0, half / 2.0, n, Some(n + 1)), one(true, half / 2.0, half / 2.0, n + 1, Some(n))]);
            }
        }
    }
    doors
}

const _: () = assert!(TALL < HIGH);

#[cfg(test)]
mod tests {
    use super::super::player::read_signs;
    use super::super::{BattleConfig, Level, StepInput};
    use super::*;

    fn island(seed: u64, bots: u32) -> Battle {
        let mut b = Battle::new(seed, BattleConfig { bots, size_m: 800.0, bots_play: Level::High, ..BattleConfig::official_close() });
        b.air = None;
        b.set_down(400.0, 400.0, 0.0);
        b
    }

    /// The player so far before a door, outside, looking at it: a shut one with level ground before it.
    fn before(b: &mut Battle, far: f32) -> usize {
        let place = |b: &Battle, d: usize, far: f32| { let door = b.door(d); [door.at[0] + door.out.sin() * far, door.at[1], door.at[2] + door.out.cos() * far] };
        let good = |b: &Battle, d: usize| [0.6, 1.0, far, -0.8, -1.5].iter().all(|f| { let p = place(b, d, *f); b.room_for([p[0], b.land.height(p[0], p[2]), p[2]]) && (b.land.height(p[0], p[2]) - p[1]).abs() < 0.4 });
        let near_loot = |b: &Battle, d: usize| { let p = place(b, d, 0.0); b.loot.iter().any(|l| (l.x - p[0]).hypot(l.z - p[2]) < 5.0) };
        let d = (0..b.doors.len()).find(|d| b.is_shut(*d) && good(b, *d) && !near_loot(b, *d)).expect("a shut door");
        let p = place(b, d, far);
        b.set_down(p[0], p[2], b.door(d).out + std::f32::consts::PI);
        b.third = false;
        d
    }

    #[test]
    fn all_doors_begin_shut_and_a_shut_one_stops_feet_looks_rounds_and_sound() {
        let mut b = island(3, 1);
        assert!(b.doors.len() > 40 && (0..b.doors.len()).all(|d| b.is_shut(d)), "somebody has been there before the match");
        // Every third is opened, whichever leaf that is.
        (0..b.doors.len()).step_by(3).for_each(|d| b.sets_door(d, 1.0));
        for d in 0..b.doors.len() {
            let door = *b.door(d);
            let at = |far: f32| [door.at[0] + door.out.sin() * far, door.at[1] + 1.2, door.at[2] + door.out.cos() * far];
            let ray = |b: &Battle| b.first_solid(at(-0.6), [door.out.sin(), 0.0, door.out.cos()], 0.9) < 0.9;
            assert_eq!(ray(&b), b.is_shut(d), "{door:?}");
            assert_eq!(b.is_free_at(door.at[0], door.at[2], door.at[1]), !b.is_shut(d), "{door:?}");
            let o = b.houses[door.house as usize].openings.iter().find(|o| !o.window && side_of(o.out) == door.side).unwrap();
            assert_eq!(b.door_shut(o), b.is_shut(d) && door.twin.is_none_or(|t| b.is_shut(t as usize)));
        }
        // By every other rule doorways stand open.
        assert!(Battle::new(3, BattleConfig { bots: 1, green: true, ..BattleConfig::official_like() }).doors.is_empty());
        let d = before(&mut b, 1.4);
        b.act_unseen(&[StepInput::hold(&["w"], 40)]).unwrap();
        assert!(b.doorway(d, b.player().x, b.player().z).0 > 0.2, "feet pass a shut door");
    }

    #[test]
    fn the_key_opens_it_and_shuts_it_and_the_screen_says_which() {
        let mut b = island(3, 1);
        let d = before(&mut b, 1.4);
        assert_eq!(read_signs(&b.frame()).door, Some(true));
        assert_eq!(read_signs(&super::super::video::streamed(&b.frame(), 10.0)).door, Some(true));
        b.act_unseen(&[StepInput::hold(&["f"], 1)]).unwrap();
        assert!(b.is_shut(d) && b.noises.iter().any(|n| n.kind == SoundKind::Door), "it takes a moment, and is heard");
        b.act_unseen(&[StepInput::wait(16)]).unwrap();
        assert!(b.doors[d].part == 1.0 && b.swinging.is_empty() && b.truth().doors_opened == 1);
        assert_eq!(read_signs(&b.frame()).door, Some(false));
        assert_eq!(read_signs(&super::super::video::streamed(&b.frame(), 10.0)).door, Some(false));
        // Through it, and shut behind him.
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(20)]).unwrap();
        assert!(b.is_shut(d) && b.truth().doors_opened == 1);
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(10), StepInput::hold(&["w"], 26)]).unwrap();
        let (me, door) = (b.player(), *b.door(d));
        assert!((me.x - door.at[0]) * door.out.sin() + (me.z - door.at[2]) * door.out.cos() < -0.3, "he stands before it still");
        // Nobody is squeezed: with somebody in the doorway it opens again.
        (b.fighters[0].x, b.fighters[0].z) = (door.at[0], door.at[2]);
        b.turns_door(1, d);
        b.act_unseen(&[StepInput::wait(30)]).unwrap();
        assert!(!b.is_shut(d));
        // Over the open map there is no sign.
        let d = before(&mut b, 1.4);
        assert!(b.door_before(0) == Some(d));
        b.map_open = true;
        assert_eq!(read_signs(&b.frame()).door, None);
    }

    #[test]
    fn what_lies_at_his_feet_comes_before_the_door() {
        let mut b = island(3, 1);
        let d = before(&mut b, 1.4);
        let at = (b.player().x, b.player().z);
        b.lay(super::super::world::LootKind::Vest, at);
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(2)]).unwrap();
        assert!(b.player().vest && !b.doors[d].opens);
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(2)]).unwrap();
        assert!(b.doors[d].opens);
    }

    #[test]
    fn a_leaf_is_drawn_where_it_stops_a_round_while_it_swings() {
        let mut b = island(3, 1);
        let d = before(&mut b, 2.6);
        let mut met = 0;
        for part in [0.0f32, 0.3, 0.5, 0.7, 0.95] {
            b.doors[d] = Swing { part, opens: true, ..Swing::default() };
            {
                let leaf = b.door(d).stands(part);
                let block = b.door(d).leaf;
                // From above the middle of the doorway to a place on the leaf.
                let door = b.door(d).at;
                let to = [leaf.hinge[0] + leaf.along[0] * 0.8, door[1] + 1.0, leaf.hinge[1] + leaf.along[1] * 0.8];
                let from = [to[0] + leaf.face[0] * 0.5, to[1] + 0.1, to[2] + leaf.face[1] * 0.5];
                let v = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
                let long = v.iter().map(|v| v * v).sum::<f32>().sqrt();
                let t = b.meets_a_leaf(block, from, v.map(|v| v / long), false).expect("it stands there");
                assert!((t - long).abs() < 0.06, "{part}: {t} for {long}");
                // Its block lies on the squares about it.
                assert!(b.ids_around(to[0], to[2], 0.0).any(|i| i == block));
                met += 1;
            }
        }
        assert_eq!(met, 5);
        b.third = false;
        let looks: Vec<_> = [0.0, 0.5, 1.0].iter().map(|part| { b.doors[d].part = *part; b.clear_frame().rgb }).collect();
        let apart = |a: usize, c: usize| looks[a].chunks(3).zip(looks[c].chunks(3)).filter(|(p, q)| p.iter().zip(q.iter()).any(|(a, b)| a.abs_diff(*b) > 12)).count();
        assert!(apart(0, 1) > 3000 && apart(1, 2) > 3000 && apart(0, 2) > 3000, "{} {} {}", apart(0, 1), apart(1, 2), apart(0, 2));
    }

    #[test]
    fn every_leaf_is_moved_by_itself_and_leaves_a_gap_for_one() {
        let mut b = island(3, 1);
        let d = (0..b.doors.len()).filter(|d| b.door(*d).twin.is_some()).find(|d| {
            let door = b.door(*d);
            let p = |far: f32| [door.at[0] + door.out.sin() * far, door.at[1], door.at[2] + door.out.cos() * far];
            [-1.2, 0.8, 1.2, 1.6].iter().all(|f| { let q = p(*f); let y = b.land.height(q[0], q[2]); (y - q[1]).abs() < 0.4 && b.room_for([q[0], y, q[2]]) }) && !b.loot.iter().any(|l| (l.x - door.at[0]).hypot(l.z - door.at[2]) < 4.0)
        }).expect("a double door");
        let (door, twin) = (*b.door(d), b.door(d).twin.unwrap() as usize);
        let at = |d: usize, far: f32, b: &Battle| { let door = b.door(d); [door.at[0] + door.out.sin() * far, door.at[1] + 1.2, door.at[2] + door.out.cos() * far] };
        // He looks at one of them, from before the middle of both.
        let middle = [(door.at[0] + b.door(twin).at[0]) / 2.0 + door.out.sin() * 1.5, (door.at[2] + b.door(twin).at[2]) / 2.0 + door.out.cos() * 1.5];
        b.set_down(middle[0], middle[1], (door.at[0] - middle[0]).atan2(door.at[2] - middle[1]));
        assert_eq!(b.door_before(0), Some(d));
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(20)]).unwrap();
        assert!(!b.is_shut(d) && b.is_shut(twin) && b.truth().doors_opened == 1);
        let ray = |b: &Battle, d: usize| b.first_solid(at(d, -0.6, b), [door.out.sin(), 0.0, door.out.cos()], 0.9) < 0.9;
        assert!(!ray(&b, d) && ray(&b, twin), "looks and rounds pass by the open leaf only");
        let feet = |b: &Battle, d: usize| { let p = b.door(d).at; b.room_for(p) };
        assert!(feet(&b, d) && !feet(&b, twin));
        assert!(!b.doorway_is_shut(door.leaf) && !b.doorway_is_shut(b.door(twin).leaf), "a sound comes out of it");
        // He goes through the open half.
        let p = at(d, 1.5, &b);
        b.set_down(p[0], p[2], door.out + std::f32::consts::PI);
        b.act_unseen(&[StepInput::hold(&["w"], 20)]).unwrap();
        assert!(b.door(d).sees(b.player().x, b.player().z).0 < -0.4);
        b.set_down(middle[0], middle[1], (b.door(twin).at[0] - middle[0]).atan2(b.door(twin).at[2] - middle[1]));
        assert_eq!(b.door_before(0), Some(twin));
    }

    #[test]
    fn where_people_live_a_door_has_one_leaf_and_the_wall_beside_it_is_whole() {
        let (mut single, mut all, mut doubles, mut kinds) = (0, 0, [0, 0], [0, 0]);
        for seed in 0..4 {
            let b = island(seed, 1);
            for (i, h) in b.houses.iter().enumerate() {
                let blind = usize::from(h.openings.iter().all(|o| !o.window));
                let mut mine: Vec<usize> = (0..b.doors.len()).filter(|d| b.door(*d).house == i as u32).collect();
                mine.dedup_by_key(|d| b.door(*d).side);
                assert_eq!(mine.len(), 2);
                for d in mine {
                    let door = b.door(d);
                    let one = door.twin.is_none();
                    (single, all) = (single + u32::from(one), all + 1);
                    (doubles[blind], kinds[blind]) = (doubles[blind] + u32::from(!one), kinds[blind] + 1);
                    let o = h.openings.iter().find(|o| !o.window && side_of(o.out) == door.side).unwrap();
                    // From the room straight at the wall, beside the middle of the doorway: past the leaf there is wall for looks and for feet.
                    let wall = |aside: f32| { let (s, c) = o.out.sin_cos(); let from = [o.at[0] - s * 0.6 + c * aside, o.at[1], o.at[2] - c * 0.6 - s * aside]; b.first_solid(from, [s, 0.0, c], 0.75) < 0.52 };
                    if one {
                        assert!([0.64, 0.9, 1.05].iter().all(|a| wall(*a) && wall(-*a)), "a hole beside {door:?}");
                    }
                }
            }
        }
        let part = single as f32 / all as f32;
        assert!((0.62..0.8).contains(&part), "{part} of the doorways have a single leaf");
        assert!(doubles[1] * kinds[0] > 2 * doubles[0] * kinds[1], "double doors {doubles:?} of {kinds:?} where people live and where they do not");
    }

    #[test]
    fn a_bot_opens_the_door_on_its_way_and_goes_in_through_the_gap() {
        let mut b = island(3, 1);
        b.loot.clear();
        let (mut came, mut asked) = ([0; 2], [0; 2]);
        let mut late = Vec::new();
        for d in 0..b.doors.len() {
            let door = *b.door(d);
            let kind = usize::from(door.twin.is_some());
            // Not straight at it: from a metre and more beside its middle.
            let aside = [-1.4, -0.6, 0.0, 0.7, 1.5][d % 5];
            let (s, c) = door.out.sin_cos();
            let at = |far: f32, by: f32| [door.at[0] + s * far + c * by, door.at[1], door.at[2] + c * far - s * by];
            let level = |f: f32, by: f32| { let p = at(f, by); let y = b.land.height(p[0], p[2]); (y - p[1]).abs() < 0.4 && b.room_for([p[0], y, p[2]]) };
            if asked[kind] == 14 || ![-2.0, -1.5, -1.0].iter().all(|f| level(*f, 0.0)) || ![1.0, 2.0, 3.0].iter().all(|f| level(*f, aside) && level(*f, 0.0)) {
                continue;
            }
            asked[kind] += 1;
            let (from, to) = (at(3.0, aside), at(-2.0, 0.0));
            b.stand(1, (from[0], from[2]), 0);
            (b.fighters[1].goal, b.fighters[1].goal_y) = ((to[0], to[2]), door.at[1]);
            let mut steps = 0;
            while steps < 120 && door.sees(b.fighters[1].x, b.fighters[1].z).0 > -1.0 {
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
                steps += 1;
            }
            if steps < 120 { came[kind] += 1 } else { late.push((d, aside, door.sees(b.fighters[1].x, b.fighters[1].z))) }
            assert!(b.truth().doors_opened == 0);
        }
        assert!(asked[0] > 8 && asked[1] > 5 && came == asked, "{came:?} of {asked:?} came in within four seconds, not {late:?}");
    }
}
