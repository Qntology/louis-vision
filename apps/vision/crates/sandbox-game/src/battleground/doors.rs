//! Doors that open and shut, with `close`. Two leaves hang in most doorways of the ground floor, and most of them are shut when the match begins.
//! A shut one stops feet, looks, rounds and sounds. While it swings it stops looks and rounds where it is drawn; feet pass from half of the way on.
//! Open it lies flat on the wall outside, as houses.rs draws it, or stands out where the wall has no room beside it.

use super::houses::{side_of, HALF_WALL};
use super::rooms::{House, Opening, HIGH};
use super::sound::SoundKind;
use super::world::{ray_box, turn_between, Battle, Block, Solid, BODY_R};

/// Half of a doorway, and a leaf: the two just meet, and no round goes between them.
pub(super) const HALF_GAP: f32 = 1.1;
pub(super) const LEAF: f32 = HALF_GAP + 0.002;
const HALF_THICK: f32 = 0.025;
/// How high a leaf is, and how far below the floor it goes on: the land outside may lie lower.
pub(super) const TALL: f32 = 2.2;
pub(super) const BELOW: f32 = -1.0;
/// Steps until it stands open or is shut. Assumed: about as long as the hand is out in public videos.
const SWINGS: u32 = 14;
/// From so near the key moves it.
const REACH: f32 = 1.9;
/// How far from its hinge a leaf may come to be, for whoever looks for it on the grid.
pub(super) const SWEEPS: f32 = 1.3;

/// Where a door hangs. It never changes.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    /// The house, and which of its sides: 0 to z, 1 to x, 2 and 3 the other way.
    pub house: u32,
    pub side: usize,
    /// The middle of the doorway on the floor, and the way out through it.
    pub at: [f32; 3],
    pub out: f32,
    /// The number of its first leaf among the blocks; the other one is next.
    pub leaf: u32,
    /// Whether the wall has room for each leaf beside the doorway.
    pub(super) room: [bool; 2],
    pub(super) shut: bool,
}

/// How a door stands: 0 shut, 1 open, and which way it moves.
#[derive(Clone, Copy, Debug)]
pub struct Swing {
    pub part: f32,
    pub opens: bool,
}

/// One leaf where it is just now: its hinge, the way from there to its free edge, and the way its outer face looks.
#[derive(Clone, Copy, Debug)]
pub(super) struct Leaf {
    pub hinge: [f32; 2],
    pub along: [f32; 2],
    pub face: [f32; 2],
    pub floor: f32,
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
    /// The block of a leaf: where it is when the door is shut.
    pub(super) fn block(&self, k: usize) -> Block {
        let l = self.stands(k, 0.0);
        let end = [l.hinge[0] + l.along[0] * LEAF, l.hinge[1] + l.along[1] * LEAF];
        let wide = [0, 1].map(|a| HALF_THICK * l.face[a].abs());
        Block { lo: [0, 1].map(|a| l.hinge[a].min(end[a]) - wide[a]), hi: [0, 1].map(|a| l.hinge[a].max(end[a]) + wide[a]), y: [self.at[1] + BELOW, self.at[1] + TALL], solid: Solid::Door }
    }

    /// Leaf `k` when the door is `part` of the way open.
    pub(super) fn stands(&self, k: usize, part: f32) -> Leaf {
        let out = [self.out.sin(), self.out.cos()].map(|v: f32| v.round());
        // Along the wall, from the hinge to the middle of the doorway.
        let to_middle = if k == 0 { 1.0 } else { -1.0 };
        let wall = [out[1].abs() * to_middle, out[0].abs() * to_middle];
        let turned = part * part * (3.0 - 2.0 * part);
        // Flat on the wall it lies beside the frame, a hand's breadth from where it hung.
        let (angle, aside) = if self.room[k] { (turned * std::f32::consts::PI, 0.13 * turned) } else { (turned * std::f32::consts::FRAC_PI_2, 0.0) };
        let deep = HALF_WALL - 0.045 + 0.08 * turned;
        let (sin, cos) = angle.sin_cos();
        Leaf {
            hinge: [0, 1].map(|a| self.at[a * 2] - wall[a] * (HALF_GAP + aside) + out[a] * deep),
            along: [0, 1].map(|a| wall[a] * cos + out[a] * sin),
            face: [0, 1].map(|a| out[a] * cos - wall[a] * sin),
            floor: self.at[1],
        }
    }
}

impl Leaf {
    /// Where a line over the ground goes through it, whatever the height.
    pub fn crossed(&self, o: [f32; 2], d: [f32; 2]) -> Option<Met> {
        let dot = |a: [f32; 2], b: [f32; 2]| a[0] * b[0] + a[1] * b[1];
        let from = [o[0] - self.hinge[0], o[1] - self.hinge[1]];
        let (p, q) = ([dot(from, self.along), dot(from, self.face)], [dot(d, self.along), dot(d, self.face)]);
        let (mut near, mut far, mut n) = (0.0f32, f32::INFINITY, [0.0; 2]);
        for (o, d, lo, hi, way) in [(p[0], q[0], 0.0, LEAF, self.along), (p[1], q[1], -HALF_THICK, HALF_THICK, self.face)] {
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
        let inside = |v: f32| (BELOW..TALL).contains(&v);
        // Over its upper edge a ray may come in between its two faces: as thin as it is, that is the edge.
        (inside(up(met.near)) || inside(up(met.far))).then_some(met.near)
    }
}

impl Battle {
    /// The door and the leaf of it that a block is.
    fn leaf_of(&self, block: u32) -> Option<(usize, usize)> {
        let k = block.checked_sub(self.homes.as_ref()?.first_leaf)? as usize;
        (k / 2 < self.doors.len()).then_some((k / 2, k % 2))
    }

    pub(super) fn door(&self, d: usize) -> &Door {
        &self.homes.as_ref().expect("doors hang in houses").doors[d]
    }

    /// Whether feet do not pass: from half of its way on they do.
    pub fn is_shut(&self, d: usize) -> bool {
        self.doors[d].part < 0.5
    }

    /// The same by the number of a leaf among the blocks.
    pub(super) fn leaf_is_shut(&self, block: u32) -> bool {
        self.leaf_of(block).is_some_and(|(d, _)| self.is_shut(d))
    }

    /// The leaf of a block as it stands, unless it lies on the wall: then it is a part of that.
    pub(super) fn leaf_as_it_stands(&self, block: u32) -> Option<Leaf> {
        let (d, k) = self.leaf_of(block)?;
        let (door, part) = (self.door(d), self.doors[d].part);
        (part < 1.0 || !door.room[k]).then(|| door.stands(k, part))
    }

    /// Where a look or a round is stopped by a leaf. `feet`: only by one that is shut.
    pub(super) fn meets_a_leaf(&self, block: u32, o: [f32; 3], d: [f32; 3], feet: bool) -> Option<f32> {
        if feet && !self.leaf_is_shut(block) {
            return None;
        }
        self.leaf_as_it_stands(block)?.meets(o, d)
    }

    /// The first leaves of the doors about a place.
    fn doors_about(&self, x: f32, z: f32, reach: f32) -> Vec<usize> {
        if self.doors.is_empty() {
            return Vec::new();
        }
        let mut all: Vec<usize> = self.ids_around(x, z, reach).filter(|i| self.blocks[*i as usize].solid == Solid::Door).filter_map(|i| self.leaf_of(i)).map(|l| l.0).collect();
        all.sort_unstable();
        all.dedup();
        all
    }

    /// Where in the doorway the nearest place to somebody is: how far he is from it, and the way to it and to the middle of the doorway.
    fn doorway(&self, d: usize, x: f32, z: f32) -> (f32, f32, f32) {
        let at = self.door(d).at;
        let across = self.door(d).out.sin().abs() < 0.5;
        let (px, pz) = if across { (x.clamp(at[0] - HALF_GAP, at[0] + HALF_GAP), at[2]) } else { (at[0], z.clamp(at[2] - HALF_GAP, at[2] + HALF_GAP)) };
        ((px - x).hypot(pz - z), (px - x).atan2(pz - z), (at[0] - x).atan2(at[2] - z))
    }

    /// Whether a doorway of the ground floor is shut just now.
    pub fn door_shut(&self, o: &Opening) -> bool {
        !o.window && o.pane.is_some_and(|leaf| self.leaf_is_shut(leaf))
    }

    /// Which sides of a house have a shut door, by its number.
    pub(super) fn shut_sides(&self, house: u32) -> [bool; 4] {
        let mut shut = [false; 4];
        if let Some(from) = self.homes.as_ref().map(|h| h.doors_from[house as usize] as usize) {
            for d in from..self.doors.len() {
                let door = self.door(d);
                if door.house != house {
                    break;
                }
                shut[door.side] = self.is_shut(d);
            }
        }
        shut
    }

    /// Which sides of a house have a door that stands open, flat on the wall where that has room for it.
    pub(super) fn open_sides(&self, house: u32) -> [bool; 4] {
        let mut open = [false; 4];
        if let Some(from) = self.homes.as_ref().map(|h| h.doors_from[house as usize] as usize) {
            for d in from..self.doors.len() {
                let door = self.door(d);
                if door.house != house {
                    break;
                }
                open[door.side] = self.doors[d].part >= 1.0;
            }
        }
        open
    }

    /// The door that the key would move: near, and he looks at it. Who stands in the doorway has none.
    pub fn door_before(&self, i: usize) -> Option<usize> {
        let f = &self.fighters[i];
        if self.doors.is_empty() || f.swims || !f.alive {
            return None;
        }
        let near = self.doors_about(f.x, f.z, REACH).into_iter().filter(|d| (self.door(*d).at[1] - f.y).abs() < 1.2).map(|d| (d, self.doorway(d, f.x, f.z)));
        let before = near.filter(|(_, (far, nearest, middle))| (0.35..REACH).contains(far) && turn_between(f.yaw, *nearest).abs().min(turn_between(f.yaw, *middle).abs()) < 0.9);
        before.min_by(|a, b| a.1 .0.total_cmp(&b.1 .0)).map(|(d, _)| d)
    }

    /// Opens a shut door and shuts an open one. It is heard.
    pub(super) fn turns_door(&mut self, i: usize, d: usize) {
        self.doors[d].opens ^= true;
        if !self.swinging.contains(&(d as u32)) {
            self.swinging.push(d as u32);
        }
        let at = self.door(d).at;
        if i == 0 && self.doors[d].opens {
            self.tally.doors += 1;
        }
        self.sound(SoundKind::Door, i, [at[0], at[1] + 1.1, at[2]]);
    }

    /// Every door that moves goes on. It does not shut on somebody: then it opens again.
    pub(super) fn swing_doors(&mut self) {
        let mut moving = std::mem::take(&mut self.swinging);
        moving.retain(|d| {
            let d = *d as usize;
            if !self.doors[d].opens {
                let door = self.door(d);
                let stands_in_it = |f: &super::world::Fighter| f.alive && (f.y - door.at[1]).abs() < 1.5 && (f.x - door.at[0]).abs() < 2.0 && (f.z - door.at[2]).abs() < 2.0 && self.doorway(d, f.x, f.z).0 < BODY_R + 0.15;
                let held = self.fighters.iter().any(stands_in_it);
                self.doors[d].opens = held;
            }
            let door = &mut self.doors[d];
            door.part = (door.part + if door.opens { 1.0 } else { -1.0 } / SWINGS as f32).clamp(0.0, 1.0);
            door.part > 0.0 && door.part < 1.0
        });
        self.swinging = moving;
    }

    /// A bot opens what is shut before it and waits until it can pass. True while it waits.
    pub(super) fn opens_on_its_way(&mut self, i: usize, way: f32) -> bool {
        if self.doors.is_empty() {
            return false;
        }
        let f = &self.fighters[i];
        let (o, d) = ([f.x, f.y + 1.0, f.z], [way.sin(), 0.0, way.cos()]);
        let shut = self.doors_about(f.x, f.z, 1.0).into_iter().filter(|d| self.is_shut(*d));
        let ahead = shut.filter(|k| [0, 1].iter().any(|leaf| ray_box(o, d, &self.blocks[self.door(*k).leaf as usize + leaf]).is_some_and(|t| t < 0.9))).next();
        let Some(k) = ahead else { return false };
        if !self.doors[k].opens {
            self.turns_door(i, k);
        }
        self.fighters[i].moving = false;
        true
    }
}

/// The doors of all houses, and how each stands when the match begins: three of four are shut. `dice`: 0 to 1, by the house and one of its sides.
pub(super) fn hang(houses: &[House], dice: impl Fn(usize, usize) -> f32, mut first: u32) -> Vec<Door> {
    let mut doors = Vec::new();
    for (i, h) in houses.iter().enumerate() {
        for o in h.openings.iter().filter(|o| !o.window) {
            let side = side_of(o.out);
            let k = side % 2;
            let s = if k == 0 { o.at[0] - h.lo[0] } else { o.at[2] - h.lo[1] };
            doors.push(Door { house: i as u32, side, at: [o.at[0], o.at[1] - 1.2, o.at[2]], out: o.out, leaf: first, room: room_beside(s - HALF_GAP, s + HALF_GAP, h.hi[k] - h.lo[k]), shut: dice(i, side) < 0.75 });
            first += 2;
        }
    }
    doors
}

/// Whether the wall of a house from corner to corner, `long` metres, has room for a leaf beside a doorway from `a` to `b`. As houses.rs draws it.
pub(super) fn room_beside(a: f32, b: f32, long: f32) -> [bool; 2] {
    [a - 0.11 - 1.12 > 0.1, b + 0.11 + 1.12 < long - 0.1]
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
    fn most_doors_are_shut_and_a_shut_one_stops_feet_looks_rounds_and_sound() {
        let mut b = island(3, 1);
        let shut = (0..b.doors.len()).filter(|d| b.is_shut(*d)).count();
        assert!((0.6..0.9).contains(&(shut as f32 / b.doors.len() as f32)), "{shut} of {}", b.doors.len());
        for d in 0..b.doors.len() {
            let door = *b.door(d);
            let at = |far: f32| [door.at[0] + door.out.sin() * far, door.at[1] + 1.2, door.at[2] + door.out.cos() * far];
            let ray = |b: &Battle| b.first_solid(at(-0.6), [door.out.sin(), 0.0, door.out.cos()], 0.9) < 0.9;
            assert_eq!(ray(&b), b.is_shut(d), "{door:?}");
            assert_eq!(b.is_free_at(door.at[0], door.at[2], door.at[1]), !b.is_shut(d));
            let o = b.houses[door.house as usize].openings.iter().find(|o| !o.window && side_of(o.out) == door.side).unwrap();
            assert_eq!(b.door_shut(o), b.is_shut(d));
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
            b.doors[d] = Swing { part, opens: true };
            for k in 0..2 {
                let leaf = b.door(d).stands(k, part);
                let block = b.door(d).leaf + k as u32;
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
        assert_eq!(met, 10);
        b.third = false;
        let looks: Vec<_> = [0.0, 0.5, 1.0].iter().map(|part| { b.doors[d].part = *part; b.clear_frame().rgb }).collect();
        let apart = |a: usize, c: usize| looks[a].chunks(3).zip(looks[c].chunks(3)).filter(|(p, q)| p.iter().zip(q.iter()).any(|(a, b)| a.abs_diff(*b) > 12)).count();
        assert!(apart(0, 1) > 4000 && apart(1, 2) > 4000 && apart(0, 2) > 4000, "{} {} {}", apart(0, 1), apart(1, 2), apart(0, 2));
    }

    #[test]
    fn a_bot_opens_the_door_on_its_way_and_goes_in() {
        let mut b = island(3, 1);
        b.loot.clear();
        let (mut came, mut asked) = (0, 0);
        for d in (0..b.doors.len()).filter(|d| b.is_shut(*d)).collect::<Vec<_>>() {
            let door = *b.door(d);
            let at = |far: f32| [door.at[0] + door.out.sin() * far, door.at[1], door.at[2] + door.out.cos() * far];
            let level = |f: f32| { let p = at(f); let y = b.land.height(p[0], p[2]); (y - p[1]).abs() < 0.4 && b.room_for([p[0], y, p[2]]) };
            if asked == 12 || ![-2.0, -1.5, -1.0, 1.0, 2.0, 3.0].iter().all(|f| level(*f)) {
                continue;
            }
            asked += 1;
            let (from, to) = (at(3.0), at(-2.0));
            b.stand(1, (from[0], from[2]), 0);
            (b.fighters[1].goal, b.fighters[1].goal_y) = ((to[0], to[2]), door.at[1]);
            for _ in 0..90 {
                b.act_unseen(&[StepInput::wait(1)]).unwrap();
                let f = &b.fighters[1];
                if (f.x - door.at[0]) * door.out.sin() + (f.z - door.at[2]) * door.out.cos() < -1.0 {
                    came += 1;
                    break;
                }
            }
            assert!(b.doors[d].opens && b.truth().doors_opened == 0);
        }
        assert!(asked > 6 && came == asked, "{came} of {asked} came in within three seconds");
    }
}
