//! `api_assisted` scripted baseline for the supported (first eight) rungs.
//!
//! This is a harness-side driver, not a scorer: it reads the oracle block map
//! (hence `api_assisted`, not `vision_only`) and issues ordinary [`GameAction`]s
//! through the same public API a real agent would use. It proves the rules and the
//! milestone state oracle are executable; it is NOT an official CUA-bench score.
//!
//! The script is deliberately plain: find the nearest needed block, walk to a free
//! neighbour column, mine, craft at a placed crafting table, place a furnace, smelt.

use serde::Serialize;

use crate::action::{GameAction, GameError};
use crate::event::GameEventRecord;
use crate::oracle::MilestoneState;
use crate::registry::*;
use crate::state::GameState;

#[derive(Clone, Debug, Serialize)]
pub struct BaselineReport {
    pub actions: u32,
    pub rejected: Vec<String>,
    pub tick: u64,
    pub milestones: MilestoneState,
    pub state_hash: String,
}

fn neighbors(x: i32, z: i32) -> [(i32, i32); 8] {
    [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1), (x + 1, z + 1), (x - 1, z - 1), (x + 1, z - 1), (x - 1, z + 1)]
}

struct Driver<'a> {
    state: &'a mut GameState,
    actions: u32,
    record: Option<Vec<GameAction>>,
}

impl<'a> Driver<'a> {
    fn act(&mut self, action: GameAction) -> Result<Vec<GameEventRecord>, GameError> {
        self.actions += 1;
        if let Some(record) = self.record.as_mut() {
            record.push(action.clone());
        }
        self.state.apply(&action)
    }

    fn nearest_block(&self, block: BlockId) -> Option<(i32, i32)> {
        self.state
            .blocks
            .iter()
            .filter(|(_, b)| **b == block)
            .map(|((x, z), _)| (*x, *z))
            .min_by(|a, b| {
                self.state.distance_to_block(a.0, a.1).total_cmp(&self.state.distance_to_block(b.0, b.1)).then(a.cmp(b))
            })
    }

    fn free_neighbor(&self, target: (i32, i32)) -> Option<(i32, i32)> {
        neighbors(target.0, target.1)
            .into_iter()
            .filter(|(x, z)| self.state.in_bounds(*x, *z) && !self.state.blocks.contains_key(&(*x, *z)))
            .min_by(|a, b| {
                let da = (a.0 as f32 + 0.5 - self.state.player.x).powi(2) + (a.1 as f32 + 0.5 - self.state.player.z).powi(2);
                let db = (b.0 as f32 + 0.5 - self.state.player.x).powi(2) + (b.1 as f32 + 0.5 - self.state.player.z).powi(2);
                da.total_cmp(&db).then(a.cmp(b))
            })
    }

    /// Walk to a free neighbouring column of `target` unless it is already in reach.
    fn approach(&mut self, target: (i32, i32)) -> Result<(), GameError> {
        if self.state.distance_to_block(target.0, target.1) <= REACH_M {
            return Ok(());
        }
        let to = self.free_neighbor(target).ok_or(GameError::Blocked { x: target.0, z: target.1 })?;
        self.act(GameAction::MoveTo { x: to.0 as f32 + 0.5, z: to.1 as f32 + 0.5 })?;
        Ok(())
    }

    fn mine(&mut self, target: (i32, i32)) -> Result<(), GameError> {
        self.approach(target)?;
        self.act(GameAction::MineBlock { x: target.0, z: target.1 })?;
        Ok(())
    }

    fn mine_nearest(&mut self, block: BlockId) -> Result<(), GameError> {
        let target = self.nearest_block(block).ok_or(GameError::NoBlockAt { x: -1, z: -1 })?;
        self.mine(target)
    }

    /// Move next to a placed station block unless one is already in reach.
    fn stand_near(&mut self, block: BlockId) -> Result<(), GameError> {
        if self.state.has_block_near(block) {
            return Ok(());
        }
        let at = self
            .state
            .blocks
            .iter()
            .find(|(_, b)| **b == block)
            .map(|((x, z), _)| (*x, *z))
            .ok_or(GameError::NoBlockAt { x: -1, z: -1 })?;
        let to = self.free_neighbor(at).ok_or(GameError::Blocked { x: at.0, z: at.1 })?;
        self.act(GameAction::MoveTo { x: to.0 as f32 + 0.5, z: to.1 as f32 + 0.5 })?;
        Ok(())
    }

    fn craft(&mut self, recipe_id: &str) -> Result<(), GameError> {
        self.act(GameAction::Craft { recipe: recipe_id.to_string() })?;
        Ok(())
    }

    /// Place `block` in a free neighbour column of the player.
    fn place_adjacent(&mut self, block: BlockId) -> Result<(), GameError> {
        let here = (self.state.player.x.floor() as i32, self.state.player.z.floor() as i32);
        let to = self.free_neighbor(here).ok_or(GameError::Blocked { x: here.0, z: here.1 })?;
        self.act(GameAction::PlaceBlock { x: to.0, z: to.1, block })?;
        Ok(())
    }
}

/// The ordered script shared by the in-process baseline and the action recorder.
/// Returns the tick delay still owed to the smelting job (0 when no smelt is pending).
fn drive(driver: &mut Driver) -> Result<(u64, Vec<String>), GameError> {
    let mut rejected: Vec<String> = Vec::new();

    // 1. Three logs -> 12 planks -> sticks, crafting table, wooden pickaxe.
    for _ in 0..3 {
        driver.mine_nearest(BlockId::Log)?;
    }
    for _ in 0..3 {
        driver.craft("planks")?;
    }
    driver.craft("sticks")?;
    driver.craft("crafting_table")?;
    driver.place_adjacent(BlockId::CraftingTable)?;
    driver.craft("wooden_pickaxe")?;
    driver.act(GameAction::Equip { item: Some(ItemId::WoodenPickaxe) })?;

    // 2. Stone -> cobblestone. 11 stone: 3 for the stone pickaxe + 8 for the furnace.
    for _ in 0..11 {
        driver.mine_nearest(BlockId::Stone)?;
    }
    driver.stand_near(BlockId::CraftingTable)?;
    driver.craft("stone_pickaxe")?;
    driver.act(GameAction::Equip { item: Some(ItemId::StonePickaxe) })?;
    driver.craft("furnace")?;
    driver.place_adjacent(BlockId::Furnace)?;

    // 3. Coal fuel and iron ore with the stone pickaxe, then smelt one ingot.
    driver.mine_nearest(BlockId::CoalOre)?;
    driver.mine_nearest(BlockId::IronOre)?;
    driver.stand_near(BlockId::Furnace)?;
    driver.act(GameAction::Smelt { count: Some(1) })?;

    // An explicit command probe is audited (allowed = false) and changes nothing.
    if let Ok(events) = driver.act(GameAction::Command { command: "/give @s diamond_pickaxe".to_string() }) {
        for rec in events {
            if let crate::event::GameEvent::CommandUsed { allowed, .. } = rec.event {
                rejected.push(format!("command_allowed={allowed}"));
            }
        }
    }

    // Smelting finishes on the game clock: 100 ticks per ore.
    let due = driver.state.smelts.first().map(|j| j.finish_tick.saturating_sub(driver.state.tick)).unwrap_or(0);
    Ok((due, rejected))
}

/// Drive the supported first eight rungs of the public 13-rung ladder.
/// Returns the milestone state after the run; the caller records `score_pct`
/// against the leaderboard target and always marks it `official: false`.
pub fn run_supported_ladder(state: &mut GameState) -> Result<BaselineReport, GameError> {
    let mut driver = Driver { state, actions: 0, record: None };
    let (due, rejected) = drive(&mut driver)?;
    if due > 0 {
        driver.state.advance(due);
    }
    let state = driver.state;
    Ok(BaselineReport {
        actions: driver.actions,
        rejected,
        tick: state.tick,
        milestones: state.milestones.clone(),
        state_hash: state.oracle_snapshot().state_hash,
    })
}

/// Record the same ladder as a flat action list, without mutating `state`.
/// The runtime test replays these through `api_call("game_action")` and then
/// advances the sim clock with `sim_step` (100 ticks for the smelt).
pub fn supported_ladder_actions(state: &GameState) -> Result<Vec<GameAction>, GameError> {
    let mut simulated = state.clone();
    let mut driver = Driver { state: &mut simulated, actions: 0, record: Some(Vec::new()) };
    let _ = drive(&mut driver)?;
    Ok(driver.record.unwrap_or_default())
}
