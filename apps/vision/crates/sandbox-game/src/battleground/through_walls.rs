//! Rounds go through walls, doors and furniture, or do not: by what stands there, how much of it lies in their way, and what round it is. What comes out on the
//! other side is slower, does less harm and goes a little aside. With `pierces`. (The user's wish, 2027-01-02.)
//!
//! A round has a power. That of a plain 5.56 at the muzzle is 1; it falls with the square of its speed on the way. Everything in its way takes some of it: a sheet of iron
//! hardly any, a door a little, a wall of hollow blocks more than that round has, bricks nearly twice as much, rock and ground all of it. What is published are tests in which
//! people shot at such walls with such rounds: 5.56 and 7.62 go through doors, cars, sheet iron, planks and plaster boards, 7.62 through one hollow block, neither through
//! bricks of a hand's length, pistol rounds through doors and boards and not much else. The numbers between are assumed, and so is that harm goes with what is left.

use sandbox_world::rng::hash2;

use super::houses::Within;
use super::real::Bullet;
use super::rounds::{HARD, SOFT};
use super::world::{ray_box, Battle, Solid};

/// Of the four guns: 5.56, 7.62 short, .45 and 7.62 long.
const POWER: [f32; 4] = [1.0, 1.45, 0.35, 2.3];
/// Hard rounds are made for steel, soft ones burst on what they meet.
const OF_KIND: [f32; 3] = [1.0, 0.65, 1.6];
/// With less than this left a round stays in what it has met.
const LEAST: f32 = 0.06;
/// Through more walls than this nobody follows a round.
const MOST: u8 = 6;

/// What something is made of, for a round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Matter {
    /// Nothing but a skin on both sides, whatever its size: so much for the whole of it.
    Hollow(f32),
    /// So much for each metre.
    Full(f32),
    /// No round gets through.
    Stops,
}

pub const SHEET: Matter = Matter::Hollow(0.1);
pub const BOARDS: Matter = Matter::Hollow(0.22);
pub const BLOCKS: Matter = Matter::Hollow(1.2);
pub const BRICKS: Matter = Matter::Hollow(1.9);
pub const DOOR: Matter = Matter::Hollow(0.16);
pub const TIMBER: Matter = Matter::Full(3.6);
pub const CONCRETE: Matter = Matter::Full(13.0);
/// Machines, beams, what has an engine in it.
pub const STEEL: Matter = Matter::Full(9.0);

impl Battle {
    /// The power of a round that somebody fires now.
    pub(super) fn power_of(&self, i: usize) -> f32 {
        let kind = self.kind_of(i);
        POWER[self.fighters[i].gun as usize % 4] * OF_KIND[usize::from(kind).min(2)]
    }

    fn kind_of(&self, i: usize) -> u8 {
        match self.round_of(i) {
            Some(r) if r.made_for >= 3 => HARD,
            Some(r) if r.made_for <= 1 => SOFT,
            _ => 0,
        }
    }

    /// What a block is made of.
    pub fn matter(&self, i: u32) -> Matter {
        let b = &self.blocks[i as usize];
        let homes = self.homes.as_ref();
        if let Some(m) = homes.and_then(|h| h.matter.get(&i)) {
            return *m;
        }
        if let Some(p) = homes.and_then(|h| h.pieces.get(&i)) {
            return p.matter();
        }
        match b.solid {
            Solid::Glass => Matter::Hollow(0.02),
            Solid::Leaves => Matter::Hollow(0.03),
            Solid::Door => DOOR,
            Solid::Trunk => TIMBER,
            Solid::Rock => Matter::Stops,
            Solid::Slope => BOARDS,
            Solid::Roof | Solid::Floor => CONCRETE,
            Solid::Wall => {
                if let Some(c) = homes.and_then(|h| h.paint.get(&i)).filter(|_| homes.is_some_and(|h| h.design(i).is_none())) {
                    // Loose in a works: known by its paint, and by how thick it is.
                    let thick = (b.hi[0] - b.lo[0]).min(b.hi[1] - b.lo[1]).min(b.y[1] - b.y[0]);
                    return super::foundry::matter_of(c, thick);
                }
                match homes.and_then(|h| h.made_of(i)) {
                    Some(Within::Sheets) => SHEET,
                    Some(Within::Boards) => BOARDS,
                    Some(Within::Blocks) => BLOCKS,
                    _ => BRICKS,
                }
            }
        }
    }

    /// A round has met something after `wall` metres. Where it comes out, how much power that cost it; none: it stays there.
    fn bored(&self, o: [f32; 3], d: [f32; 3], wall: f32) -> Option<(f32, f32)> {
        let at = [0, 1, 2].map(|k| o[k] + d[k] * (wall + 0.004));
        let id = self.ids_around(at[0], at[2], 0.05).find(|i| {
            let b = &self.blocks[*i as usize];
            match b.solid {
                Solid::Door => self.meets_a_leaf(*i, o, d, false).is_some_and(|t| (t - wall).abs() < 0.02),
                Solid::Leaves => ray_box(at, d, &super::green::as_far_as_it_hangs(b)).is_some_and(|t| t <= 0.0),
                // A trunk is thinner than its box over the head of a man.
                Solid::Trunk => ray_box(o, d, b).is_some_and(|t| t < wall + 0.02) && ray_box(at, d, b).is_some(),
                _ => ray_box(o, d, b).is_some_and(|t| (t - wall).abs() < 0.02),
            }
        })?;
        let b = &self.blocks[id as usize];
        // From behind, to know how far it goes through it.
        let back = d.map(|v| -v);
        let beyond = [0, 1, 2].map(|k| at[k] + d[k] * 40.0);
        let deep = match b.solid {
            Solid::Door => 0.06,
            Solid::Leaves => 0.5,
            _ => (40.0 - ray_box(beyond, back, b)?).max(0.01),
        };
        let cost = match self.matter(id) {
            Matter::Stops => return None,
            // Aslant there is more of a wall in its way; through a large thing only its two skins are.
            Matter::Hollow(much) => {
                let wide = (b.hi[0] - b.lo[0]).min(b.hi[1] - b.lo[1]);
                much * if b.solid == Solid::Wall && wide < 0.5 { (deep / wide.max(0.02)).clamp(1.0, 3.0) } else { 1.0 }
            }
            Matter::Full(each) => each * deep,
        };
        Some((wall + deep + 0.008, cost))
    }

    /// Lets a round through what it has met, if it is strong enough: it goes on behind it.
    pub(super) fn bores(&mut self, b: &mut Bullet, d: [f32; 3], wall: f32) -> bool {
        if !self.config.pierces || b.bored >= MOST {
            return false;
        }
        let Some((out, cost)) = self.bored(b.at(), d, wall) else { return false };
        let left = b.power_left() - cost;
        if left < LEAST {
            return false;
        }
        let aside = |k: i32| ((hash2(self.seed ^ self.step, b.by() as i32 * 8 + i32::from(b.bored), k) & 1023) as f32 / 511.5 - 1.0) * 0.05 * (cost / (left + cost)).min(1.0);
        b.comes_out(out, d, left, [aside(0), aside(1)]);
        self.tally.pierced += u32::from(b.by() == self.me && cost > 0.05);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::rooms::HIGH;
    use super::super::world::Block;
    use super::super::{BattleConfig, Level};
    use super::*;
    use std::sync::Arc;

    /// Somebody behind a wall 20 cm thick, and somebody who fires at him through it: what health is left after one round.
    fn through(gun: u8, matter: Option<Matter>, pierces: bool) -> f32 {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, bots_play: Level::Low, pierces, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.stand(0, (200.0, 100.0), 0);
        b.stand(1, (200.0, 112.0), 0);
        if let Some(m) = matter {
            let y = b.fighters[1].y;
            b.adds_block(Block { lo: [197.0, 109.9], hi: [203.0, 110.1], y: [y - 1.0, y + HIGH], solid: Solid::Wall });
            let last = b.blocks.len() as u32 - 1;
            let mut homes = super::super::houses::Homes::build(3, &mut [], &mut Vec::new(), 100);
            homes.matter.insert(last, m);
            b.homes = Some(Arc::new(homes));
        }
        let (eye, chest) = (b.fighters[0].eye(), b.fighters[1].chest());
        let f = &mut b.fighters[0];
        (f.armed, f.gun, f.mag, f.yaw) = (true, gun, 5, 0.0);
        f.pitch = ((chest[1] - eye[1]) / (chest[2] - eye[2])).atan();
        (b.fighters[1].vest, b.fighters[1].helmet) = (false, false);
        b.fire(0, 0.0);
        (0..10).for_each(|_| b.fly_bullets());
        b.fighters[1].health
    }

    #[test]
    fn a_round_goes_through_what_it_can_and_does_less_behind_it() {
        let free = 100.0 - through(0, None, true);
        assert!(free > 5.0, "{free}");
        for (gun, matter, goes) in [
            (0, SHEET, true), (0, DOOR, true), (0, BOARDS, true), (0, BLOCKS, false), (0, BRICKS, false), (0, CONCRETE, false),
            (1, BLOCKS, true), (1, BRICKS, false), (2, SHEET, true), (2, DOOR, true), (2, BLOCKS, false), (3, BRICKS, true), (3, CONCRETE, false), (3, Matter::Stops, false),
        ] {
            let (all, harm) = (100.0 - through(gun, None, true), 100.0 - through(gun, Some(matter), true));
            assert!(if goes { harm > 0.3 && harm < all } else { harm == 0.0 }, "gun {gun} at {matter:?}: {harm} of {all}");
        }
        // The more stood in its way the less it does.
        let behind = |m| 100.0 - through(0, Some(m), true);
        assert!(behind(SHEET) > behind(BOARDS) + 0.3);
        // By the rules of every other match a wall is a wall.
        assert_eq!(through(3, Some(SHEET), false), 100.0);
    }

    #[test]
    fn every_block_of_a_house_is_made_of_something_and_rock_stops_all() {
        let b = Battle::new(7, BattleConfig { size_m: 600.0, bots: 1, ..BattleConfig::field() });
        let mut kinds = std::collections::HashSet::new();
        for i in 0..b.blocks.len() as u32 {
            let m = b.matter(i);
            kinds.insert(format!("{m:?}"));
            assert!(b.blocks[i as usize].solid != Solid::Rock || m == Matter::Stops);
        }
        assert!(kinds.len() >= 7, "{kinds:?}");
    }
}
