//! Deterministic `minecraft_like` world generation.
//!
//! The world is a 2.5D block column map on the sandbox terrain: one logical block
//! is 2 x 2 terrain cells (1 m). Every seed places a reproducible mix of logs,
//! stone, coal ore and iron ore, with the 3x3 blocks around the spawn kept clear.
//! This is our own generated layout; it does not copy Minecraft world data.

use std::collections::{BTreeMap, HashSet};

use sandbox_world::rng::Rng;

use crate::registry::BlockId;

/// Seed used by the default local ladder baseline. Deterministic across platforms.
pub const BASELINE_SEED: u64 = 20261222;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldgenCounts {
    pub logs: u32,
    pub stone: u32,
    pub coal_ore: u32,
    pub iron_ore: u32,
    pub gravel: u32,
    pub obsidian: u32,
}

/// Resource counts scale with the block-grid area so every supported seed has
/// enough for the full 13-rung ladder: 11 stone (3 stone pickaxe + 8 furnace),
/// 4 iron ore (1 flint and steel + 3 iron pickaxe), 4 coal, 1 gravel (flint),
/// 8 obsidian for the portal frame, logs.
pub fn counts(dims: (i32, i32)) -> WorldgenCounts {
    let area = (dims.0.max(1) as u64) * (dims.1.max(1) as u64);
    let scale = |div: u64, min: u32, max: u32| ((area / div) as u32).clamp(min, max);
    WorldgenCounts {
        logs: scale(64, 8, 24),
        stone: scale(24, 16, 64),
        coal_ore: scale(128, 4, 16),
        iron_ore: scale(192, 4, 8),
        gravel: scale(128, 2, 16),
        obsidian: scale(64, 8, 24),
    }
}

fn scatter(
    blocks: &mut BTreeMap<(i32, i32), BlockId>,
    used: &mut HashSet<(i32, i32)>,
    rng: &mut Rng,
    dims: (i32, i32),
    spawn_block: (i32, i32),
    kind: BlockId,
    count: u32,
    allow: &dyn Fn(i32, i32) -> bool,
) -> u32 {
    let (bw, bd) = dims;
    let mut placed = 0;
    let mut attempts = 0u32;
    while placed < count && attempts < count * 400 + 4000 {
        attempts += 1;
        let x = rng.below(bw.max(1) as u32) as i32;
        let z = rng.below(bd.max(1) as u32) as i32;
        let near_spawn = (x - spawn_block.0).abs() <= 1 && (z - spawn_block.1).abs() <= 1;
        if near_spawn || used.contains(&(x, z)) || !allow(x, z) {
            continue;
        }
        used.insert((x, z));
        blocks.insert((x, z), kind);
        placed += 1;
    }
    placed
}

/// Generate the block map from the seed. `allow` lets a caller veto a column
/// (for example a terrain cell that is water).
pub fn generate_with(
    seed: u64,
    dims: (i32, i32),
    spawn: (f32, f32),
    allow: &dyn Fn(i32, i32) -> bool,
) -> BTreeMap<(i32, i32), BlockId> {
    let (bw, bd) = (dims.0.max(1), dims.1.max(1));
    let mut blocks = BTreeMap::new();
    let mut used: HashSet<(i32, i32)> = HashSet::new();
    let mut rng = Rng::new(seed ^ 0x4D43_4C49_4B45_4C49);
    let spawn_block = (spawn.0.floor() as i32, spawn.1.floor() as i32);
    let c = counts((bw, bd));
    scatter(&mut blocks, &mut used, &mut rng, (bw, bd), spawn_block, BlockId::Log, c.logs, allow);
    scatter(&mut blocks, &mut used, &mut rng, (bw, bd), spawn_block, BlockId::Stone, c.stone, allow);
    scatter(&mut blocks, &mut used, &mut rng, (bw, bd), spawn_block, BlockId::CoalOre, c.coal_ore, allow);
    scatter(&mut blocks, &mut used, &mut rng, (bw, bd), spawn_block, BlockId::IronOre, c.iron_ore, allow);
    scatter(&mut blocks, &mut used, &mut rng, (bw, bd), spawn_block, BlockId::Gravel, c.gravel, allow);
    scatter(&mut blocks, &mut used, &mut rng, (bw, bd), spawn_block, BlockId::Obsidian, c.obsidian, allow);
    blocks
}

/// Deterministic hostile-mob positions: one per 256 block columns (clamped 2..8),
/// on empty columns away from the spawn. A mob has 4 hp; an attack deals
/// `1 + pickaxe tier` damage, so a stone pickaxe kills it in two hits.
pub fn spawn_mob_positions(
    seed: u64,
    dims: (i32, i32),
    spawn: (f32, f32),
    blocks: &BTreeMap<(i32, i32), BlockId>,
) -> Vec<(i32, i32)> {
    let (bw, bd) = (dims.0.max(1), dims.1.max(1));
    let count = (((bw as u64 * bd as u64) / 256).clamp(2, 8)) as u32;
    let mut rng = Rng::new(seed ^ 0x4D4F_4253_5F31); // "MOBS_1"
    let mut out = Vec::new();
    let mut used: HashSet<(i32, i32)> = HashSet::new();
    let sx = spawn.0.floor() as i32;
    let sz = spawn.1.floor() as i32;
    let mut attempts = 0u32;
    while (out.len() as u32) < count && attempts < count * 500 + 2000 {
        attempts += 1;
        let x = rng.below(bw as u32) as i32;
        let z = rng.below(bd as u32) as i32;
        if blocks.contains_key(&(x, z)) || used.contains(&(x, z)) {
            continue;
        }
        if (x - sx).abs() <= 3 && (z - sz).abs() <= 3 {
            continue;
        }
        used.insert((x, z));
        out.push((x, z));
    }
    out
}

/// Generate the block map with every column allowed.
pub fn generate(seed: u64, dims: (i32, i32), spawn: (f32, f32)) -> BTreeMap<(i32, i32), BlockId> {
    generate_with(seed, dims, spawn, &|_, _| true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_world_and_other_seed_differs() {
        let a = generate(7, (32, 32), (8.0, 8.0));
        let b = generate(7, (32, 32), (8.0, 8.0));
        let c = generate(8, (32, 32), (8.0, 8.0));
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn baseline_has_enough_resources_for_the_supported_ladder() {
        for seed in [1u64, 7, 42, 99, 20261222] {
            let dims = (32, 32);
            let blocks = generate(seed, dims, (16.0, 16.0));
            let count = |k: BlockId| blocks.values().filter(|b| **b == k).count();
            assert!(count(BlockId::Log) >= 8, "seed {seed}: logs {}", count(BlockId::Log));
            assert!(count(BlockId::Stone) >= 11, "seed {seed}: stone {}", count(BlockId::Stone));
            assert!(count(BlockId::CoalOre) >= 4, "seed {seed}: coal {}", count(BlockId::CoalOre));
            assert!(count(BlockId::IronOre) >= 4, "seed {seed}: iron {}", count(BlockId::IronOre));
            assert!(count(BlockId::Gravel) >= 1, "seed {seed}: gravel {}", count(BlockId::Gravel));
            assert!(count(BlockId::Obsidian) >= 8, "seed {seed}: obsidian {}", count(BlockId::Obsidian));
        }
    }

    #[test]
    fn mobs_are_deterministic_and_not_inside_blocks_or_at_spawn() {
        let dims = (32, 32);
        let blocks = generate(7, dims, (16.0, 16.0));
        let a = spawn_mob_positions(7, dims, (16.0, 16.0), &blocks);
        let b = spawn_mob_positions(7, dims, (16.0, 16.0), &blocks);
        assert_eq!(a, b);
        assert!(a.len() >= 2);
        for (x, z) in &a {
            assert!(!blocks.contains_key(&(*x, *z)));
            assert!((*x - 16).abs() > 3 || (*z - 16).abs() > 3);
        }
        assert_ne!(a, spawn_mob_positions(8, dims, (16.0, 16.0), &blocks));
    }

    #[test]
    fn spawn_is_kept_clear() {
        let blocks = generate(7, (32, 32), (16.3, 16.7));
        for (x, z) in [(16, 16), (15, 16), (16, 15), (15, 15)] {
            assert!(!blocks.contains_key(&(x, z)), "spawn block ({x},{z}) must be free");
        }
    }

    #[test]
    fn allow_veto_is_respected() {
        let blocks = generate_with(7, (32, 32), (16.0, 16.0), &|x, _| x % 2 == 0);
        assert!(blocks.keys().all(|(x, _)| x % 2 == 0));
    }
}
