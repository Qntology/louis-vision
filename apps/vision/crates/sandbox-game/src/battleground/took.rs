//! Where the time of a picture goes: every stage of the painter adds the ticks of the clock it took, over all threads, and who measures reads them
//! (examples/battle_gunsmith.rs, COST=2). A few reads of a counter for every upright line; nothing of it is known to the rules or to the picture.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub const NAMES: [&str; 18] = ["cards and their shapes", "plants set out", "walls met", "ground: where it is", "ground: its paint", "sky", "floors and roofs", "shadows of people", "walls and doors", "leaves and grass", "people and things", "rest of a line", "light of every place", "gathered by the lens", "arms: their solids", "arms: painted", "film and signs", "how the film is set"];

static ALL: [AtomicU64; NAMES.len()] = [const { AtomicU64::new(0) }; NAMES.len()];

#[inline]
pub fn now() -> u64 {
    #[cfg(target_arch = "x86_64")]
    // SAFETY: reading the counter of ticks touches no memory and every such processor has it.
    return unsafe { std::arch::x86_64::_rdtsc() };
    #[cfg(not(target_arch = "x86_64"))]
    0
}

/// Adds what has gone by since `from` to a stage. Gives the time now, where the next one begins.
#[inline]
pub(super) fn add(stage: usize, from: u64) -> u64 {
    let now = now();
    ALL[stage].fetch_add(now.saturating_sub(from), Relaxed);
    now
}

/// What was added since the last time somebody asked.
pub fn taken() -> [u64; NAMES.len()] {
    std::array::from_fn(|k| ALL[k].swap(0, Relaxed))
}
