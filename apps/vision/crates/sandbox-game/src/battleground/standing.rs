//! How well somebody stands with his own: it falls when he strikes one of them, and more when one falls by him, and when he is the first to fire at people who want no
//! quarrel. It belongs to him alone, is written down with his match and changes nothing else in it. (The user's wish, 2027-01-02: that a player is aware of it.)

use super::world::Battle;

const BEGINS: f32 = 100.0;
/// A hit, every point of harm, one who fell by it, and the first round at who wanted no quarrel.
const A_HIT: f32 = 4.0;
const A_POINT: f32 = 0.2;
const ONE_FELL: f32 = 30.0;
const NO_QUARREL: f32 = 10.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Standing {
    lost: f32,
    pub hits: u32,
    pub fell: u32,
    pub wronged: u32,
}

impl Standing {
    /// 100 for who never did, and not below nothing.
    pub fn score(&self) -> f32 {
        (BEGINS - self.lost).max(0.0)
    }
}

impl Battle {
    /// Somebody has been struck by another for so much, and had so much before.
    pub(super) fn costs_standing(&mut self, j: usize, by: usize, harm: f32, falls: bool) {
        if j == by || by >= self.fighters.len() || !self.is_a_player(by) {
            return;
        }
        if self.is_a_player(j) {
            let s = &mut self.fighters[by].standing;
            (s.hits, s.fell) = (s.hits + 1, s.fell + u32::from(falls));
            s.lost += A_HIT + A_POINT * harm + if falls { ONE_FELL } else { 0.0 };
        } else if self.raid.as_ref().is_some_and(|r| !r.crew.wronged && r.crew.calm.get(j) == Some(&true)) {
            let s = &mut self.fighters[by].standing;
            (s.wronged, s.lost) = (s.wronged + 1, s.lost + NO_QUARREL);
        }
    }
}
