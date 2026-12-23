//! Diagnosis: the mistakes of the learned reader as odds, so that tactics can be tried on
//! hundreds of games a minute without reading a picture (`Tactics::slips`). Never a score.
//!
//! Counted on 650 looks (39 000 blocks, mobs and empty columns close by) that the reader was
//! not trained on, for the reader without a distilled head; see `docs/research/ml-dense-head.md`.

use crate::fps::Seen;
use crate::registry::BlockId;

/// Upper ends of the distance bins, in metres. Beyond the last one nothing is read.
pub const FAR: [f32; 5] = [2.2, 3.5, 5.0, 6.5, 8.05];

/// Per cent of the mobs in sight: called empty, called hidden, read one column off, read twice.
const MOB: [[f32; 4]; 5] = [[2.2, 0.2, 0.4, 4.9], [1.3, 1.5, 0.5, 2.0], [1.3, 2.7, 0.6, 2.7], [1.0, 4.5, 0.7, 5.7], [0.8, 11.5, 1.1, 8.0]];
/// Per cent of the blocks in sight: another kind, called empty, taken for a mob, called hidden.
const BLOCK: [[f32; 4]; 5] = [[4.0, 4.4, 0.6, 0.0], [2.9, 2.2, 0.3, 2.8], [2.3, 1.3, 0.5, 4.8], [3.4, 1.8, 0.3, 9.1], [3.4, 1.8, 0.3, 18.0]];
/// Per cent of the empty columns in sight: a block, a mob, called hidden.
const EMPTY: [[f32; 3]; 5] = [[0.1, 0.1, 0.3], [0.1, 0.03, 1.6], [0.1, 0.03, 2.5], [0.1, 0.02, 3.0], [0.1, 0.02, 3.2]];
/// Per cent of the columns behind something: called empty, a block.
const HIDDEN: [[f32; 2]; 5] = [[11.2, 0.2], [12.4, 0.5], [7.6, 0.5], [5.4, 0.8], [4.7, 1.1]];
/// What a block is taken for, or what is seen where nothing is.
const KINDS: [BlockId; 5] = [BlockId::Stone, BlockId::Log, BlockId::Gravel, BlockId::CoalOre, BlockId::IronOre];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Truth {
    Hidden,
    Empty,
    Is(Seen),
}

/// What the reader says about one column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Said {
    /// `None`: hidden, neither empty nor taken.
    pub column: Option<Option<Seen>>,
    /// There is a mob in the column next to it, too (or instead).
    pub mob_beside: bool,
}

/// A number from 0 to 1 that depends on nothing but its inputs.
pub fn draw(parts: &[u64]) -> f32 {
    let mut h = 0x9e37_79b9_7f4a_7c15u64;
    for p in parts {
        h = (h ^ p).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h ^= h >> 29;
        h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^= h >> 32;
    }
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// `u`: which of the possible answers, `kind`: which wrong block; both from [`draw`].
pub fn say(truth: Truth, distance: f32, u: f32, kind: f32) -> Said {
    let plain = |column| Said { column, mob_beside: false };
    let Some(bin) = FAR.iter().position(|far| distance <= *far) else { return plain(None) };
    let wrong = Some(Seen::Block(KINDS[((kind * KINDS.len() as f32) as usize).min(KINDS.len() - 1)]));
    let u = u * 100.0;
    // The first answer whose share `u` falls into.
    let pick = |odds: &[f32]| {
        let mut sum = 0.0;
        odds.iter().position(|o| {
            sum += o;
            u < sum
        })
    };
    match truth {
        Truth::Is(Seen::Mob) => match pick(&MOB[bin]) {
            Some(0) => plain(Some(None)),
            Some(1) => plain(None),
            Some(2) => Said { column: Some(None), mob_beside: true },
            Some(_) => Said { column: Some(Some(Seen::Mob)), mob_beside: true },
            None => plain(Some(Some(Seen::Mob))),
        },
        Truth::Is(block) => plain(match pick(&BLOCK[bin]) {
            Some(0) => Some(wrong),
            Some(1) => Some(None),
            Some(2) => Some(Some(Seen::Mob)),
            Some(_) => None,
            None => Some(Some(block)),
        }),
        Truth::Empty => plain(match pick(&EMPTY[bin]) {
            Some(0) => Some(wrong),
            Some(1) => Some(Some(Seen::Mob)),
            Some(_) => None,
            None => Some(None),
        }),
        Truth::Hidden => plain(match pick(&HIDDEN[bin]) {
            Some(0) => Some(None),
            Some(_) => Some(wrong),
            None => None,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mistakes_come_as_often_as_they_were_counted() {
        let mut found = [0u32; 4]; // right, empty, hidden, beside
        for i in 0..100_000u64 {
            let said = say(Truth::Is(Seen::Mob), 3.0, draw(&[7, i]), 0.0);
            found[0] += u32::from(said.column == Some(Some(Seen::Mob)));
            found[1] += u32::from(said.column == Some(None) && !said.mob_beside);
            found[2] += u32::from(said.column.is_none());
            found[3] += u32::from(said.mob_beside);
        }
        for (n, percent) in found.into_iter().zip([96.7f32, 1.3, 1.5, 2.5]) {
            assert!((n as f32 / 1000.0 - percent).abs() < 0.2, "{found:?}");
        }
    }

    #[test]
    fn nothing_is_said_about_what_is_too_far_away() {
        assert_eq!(say(Truth::Empty, 8.2, 0.99, 0.0), Said { column: None, mob_beside: false });
    }
}
