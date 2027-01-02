//! Somebody near a blast has not the full command of his body for some seconds, also when a wall kept every splinter from him: the pressure goes round corners and
//! through what stands there. And a stun grenade that goes off in a room takes hold of everybody in it, wherever he looks: the bang, the pressure and the light from all walls
//! come to him from behind as well. Who has turned away sees again sooner, and that is all it gives him. With `shakes`. (The user's wish, 2027-01-02.)
//!
//! Shaken, his gun and his head sway, his hands answer late, he walks slowly and not quite where he wants to, he sees double and hears little. It passes by itself.
//! How long and how much is assumed: the blast after what is published of such games and of ears after a bang, 1 to 5 s; nobody publishes numbers for bodies.

use super::world::{turn_between, Battle, Fighter};
use super::STEPS_PER_S;

/// Metres within which a blast shakes somebody it sees, and one behind something.
const SEEN_M: f32 = 10.0;
const BEHIND_M: f32 = 6.5;
/// In a hall the far end of it has less of a stun grenade.
const ROOM_M: f32 = 18.0;
/// Turned away somebody is blind for so much of the time.
const AWAY: f32 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shaken {
    /// Steps until it is over, how many there were, and how bad it was at first, 0 to 1.
    left: u32,
    of: u32,
    much: f32,
}

impl Shaken {
    /// How much of his command is gone just now, 0 to 1.
    pub fn hold(&self) -> f32 {
        if self.left == 0 { return 0.0 }
        let t = self.left as f32 / self.of as f32;
        // Nearly all of it for the first half, and then less and less.
        self.much * (t * 1.7).min(1.0)
    }
}

impl Fighter {
    /// How fast he still gets on, and by how much he goes aside of where he wants to.
    pub(super) fn staggers(&self, step: u64) -> (f32, f32) {
        let hold = self.shaken.hold();
        if hold == 0.0 { return (1.0, 0.0) }
        (1.0 - 0.65 * hold, 0.5 * hold * (step as f32 * 0.17).sin())
    }

    /// How much wider his rounds spread, as an angle.
    pub(super) fn shoots_wide(&self) -> f32 {
        0.07 * self.shaken.hold()
    }

    /// What is left of a movement of the mouse.
    pub(super) fn answers(&self) -> f32 {
        1.0 - 0.5 * self.shaken.hold()
    }
}

impl Battle {
    /// Somebody is shaken for so many seconds. The worse of two holds.
    pub(super) fn shakes(&mut self, j: usize, seconds: f32, much: f32) {
        let s = &mut self.fighters[j].shaken;
        let (left, much) = ((seconds * STEPS_PER_S as f32) as u32, much.clamp(0.0, 1.0));
        if left > 0 && much > 0.05 && left as f32 * much > s.left as f32 * s.hold() {
            *s = Shaken { left, of: left, much };
        }
    }

    /// One step of it: head and gun sway by themselves, and it wears off.
    pub(super) fn sways(&mut self, i: usize) {
        let (step, deaf) = (self.step as f32, self.fighters[i].shaken.hold());
        if self.is_a_player(i) {
            self.in_his_seat(i, |b| b.mixer.deaf = deaf);
        }
        if deaf == 0.0 {
            return;
        }
        let f = &mut self.fighters[i];
        let own = i as f32 * 1.7;
        f.yaw += deaf * (0.020 * (step * 0.21 + own).sin() + 0.010 * (step * 0.53 + own).sin());
        f.pitch = (f.pitch + deaf * 0.012 * (step * 0.31 + 2.0 * own).sin()).clamp(-1.3, 1.3);
        f.shaken.left -= 1;
    }

    /// A grenade has gone off: who is shaken by it.
    pub(super) fn blast_shakes(&mut self, at: [f32; 3]) {
        if !self.config.shakes {
            return;
        }
        for j in 0..self.fighters.len() {
            let v = &self.fighters[j];
            let far = (v.x - at[0]).hypot(v.z - at[2]).hypot(v.chest()[1] - at[1]);
            if !v.alive || far > SEEN_M {
                continue;
            }
            let (much, seconds) = if !self.blocked(at, v.chest()) { (1.15 - far / SEEN_M, 5.0 * (1.1 - far / SEEN_M)) } else if far < BEHIND_M { (0.9 - 0.75 * far / BEHIND_M, 3.8 * (1.05 - far / BEHIND_M)) } else { continue };
            self.shakes(j, seconds, much);
        }
    }

    /// For how long a stun grenade blinds somebody, who may be in the room with it. None: the rule of every other match.
    pub(super) fn stun_in_a_room(&mut self, j: usize, at: [f32; 3]) -> Option<f32> {
        if !self.config.shakes {
            return None;
        }
        let v = &self.fighters[j];
        // Floors between count as metres do.
        let (far, sees) = ((v.x - at[0]).hypot(v.z - at[2]).hypot(v.chest()[1] - at[1]), !self.blocked(at, v.eye()));
        let room = self.room_of(at);
        // One storey of a house may hold many rooms: above the furniture and under the lintels no wall is between the two.
        let level = v.y + 2.05;
        let together = room.is_some() && room == self.room_of([v.x, v.y + 0.3, v.z]) && !self.blocked([at[0], level, at[2]], [v.x, level, v.z]);
        let before = turn_between(v.yaw, (at[0] - v.x).atan2(at[2] - v.z)).abs() < 0.873;
        if together {
            let part = (1.0 - far / ROOM_M).max(0.0);
            self.shakes(j, 1.0 + 4.5 * part, 0.35 + 0.65 * part);
            return Some((1.2 + 4.3 * part) * if before && sees { 1.0 } else { AWAY });
        }
        if sees && far < 9.0 {
            self.shakes(j, 3.0 * (1.1 - far / 9.0), 0.8 - 0.6 * far / 9.0);
        } else if far < 4.5 {
            // Through the wall he has only the bang.
            self.shakes(j, 1.6 * (1.1 - far / 4.5), 0.5 * (1.1 - far / 4.5));
        }
        None
    }
}

/// What he sees of it: everything twice, and the two swim about each other.
pub(super) fn doubles(rgb: &mut [u8], hold: f32, step: u64) {
    use rayon::prelude::*;
    const W: usize = super::FRAME_W as usize;
    if hold < 0.03 {
        return;
    }
    let off = (22.0 * hold * (0.7 + 0.3 * (step as f32 * 0.23).sin())) as usize;
    let down = (6.0 * hold * (step as f32 * 0.17).sin()).abs() as usize;
    let was = rgb.to_vec();
    rgb.par_chunks_mut(3 * W).enumerate().for_each(|(y, row)| {
        let from = &was[((y + down) * W * 3).min(was.len() - W * 3)..];
        for x in 0..W {
            let other = (x + off).min(W - 1) * 3;
            // Dark at the rim: one sees as through a tube.
            let rim = 1.0 - 0.5 * hold * ((x as f32 / W as f32 - 0.5).powi(2) * 4.0);
            for k in 0..3 {
                row[x * 3 + k] = ((f32::from(row[x * 3 + k]) * (1.0 - 0.45 * hold) + f32::from(from[other + k]) * 0.45 * hold) * rim) as u8;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::world::Block;
    use super::super::{BattleConfig, Level, StepInput};
    use super::*;
    use super::super::world::Solid;

    fn field() -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 1, bots_play: Level::Low, ..BattleConfig::field() });
        (b.config.like, b.goes_on, b.green, b.air, b.descent) = (true, true, None, None, Default::default());
        b.clear_field();
        b.stand(0, (200.0, 100.0), 0);
        b.stand(1, (300.0, 300.0), 0);
        b
    }

    #[test]
    fn a_blast_behind_a_wall_harms_nobody_and_shakes_him() {
        let mut b = field();
        let y = b.fighters[0].y;
        b.adds_block(Block { lo: [195.0, 101.0], hi: [205.0, 101.2], y: [y - 1.0, y + 3.0], solid: Solid::Wall });
        for (far, shaken) in [(2.5, true), (5.5, true), (12.0, false)] {
            b.fighters[0].shaken = Shaken::default();
            let health = b.fighters[0].health;
            b.blast_shakes([200.0, y + 0.3, 100.0 + far]);
            assert_eq!(b.fighters[0].shaken.hold() > 0.1, shaken, "{far} m: {:?}", b.fighters[0].shaken);
            assert_eq!(b.fighters[0].health, health);
        }
        // Nearer is worse, and it passes.
        let after = |b: &mut Battle, far: f32| { b.fighters[0].shaken = Shaken::default(); b.blast_shakes([200.0, y + 0.3, 100.0 + far]); b.fighters[0].shaken.hold() };
        assert!(after(&mut b, 1.5) > after(&mut b, 5.0) + 0.2);
        // Somewhere without a wall: how far he comes in two thirds of a second, and where he looks after it.
        let goes = |b: &mut Battle, shaken: bool| {
            b.stand(0, (200.0, 60.0), 0);
            let f = &mut b.fighters[0];
            (f.yaw, f.shaken, f.momentum) = (0.0, Shaken::default(), Default::default());
            let (x, y, z) = (f.x, f.y, f.z);
            if shaken {
                b.blast_shakes([x, y + 0.3, z - 2.0]);
            }
            b.act_unseen(&[StepInput::hold(&["w"], 20)]).unwrap();
            let f = &b.fighters[0];
            ((f.x - x).hypot(f.z - z), f.yaw)
        };
        let (well, ill) = (goes(&mut b, false), goes(&mut b, true));
        assert!(ill.0 < well.0 * 0.85 && ill.1.abs() > 0.02 && well.1 == 0.0, "{well:?} {ill:?}");
        (0..14).for_each(|_| { b.act_unseen(&[StepInput::wait(15)]).unwrap(); });
        assert_eq!(b.fighters[0].shaken.hold(), 0.0);
    }

    #[test]
    fn in_a_room_a_stun_grenade_takes_hold_of_who_has_turned_away_too() {
        let mut b = Battle::new(7, BattleConfig { size_m: 800.0, bots: 1, ..BattleConfig::field() });
        (b.config.like, b.goes_on) = (true, true);
        let h = b.houses.iter().find(|h| h.storeys == 1 && h.hi[0] - h.lo[0] > 6.0).unwrap().clone();
        let mid = [(h.lo[0] + h.hi[0]) / 2.0, h.floor, (h.lo[1] + h.hi[1]) / 2.0];
        let f = &mut b.fighters[0];
        (f.x, f.y, f.z, f.yaw) = (mid[0] + 1.5, mid[1], mid[2], std::f32::consts::FRAC_PI_2);
        // He looks away from it.
        let away = b.stun_in_a_room(0, [mid[0] - 0.5, mid[1] + 0.3, mid[2]]).expect("they are in one room");
        let held = b.fighters[0].shaken.hold();
        assert!(away > 1.5 && held > 0.7, "blind {away} s, held {held}");
        b.fighters[0].yaw = -std::f32::consts::FRAC_PI_2;
        let towards = b.stun_in_a_room(0, [mid[0] - 0.5, mid[1] + 0.3, mid[2]]).unwrap();
        assert!(towards > away * 1.5, "{towards} {away}");
        // By the other rules nothing of this is.
        b.config.shakes = false;
        assert!(b.stun_in_a_room(0, mid).is_none());
    }
}
