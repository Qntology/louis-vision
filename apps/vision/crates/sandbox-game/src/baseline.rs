//! `api_assisted` scripted baseline for the full 13-rung public ladder.
//!
//! This is a harness-side driver, not a scorer: it reads the oracle block map
//! (hence `api_assisted`, not `vision_only`) and issues ordinary [`GameAction`]s
//! through the same public API a real agent would use. It proves the rules and the
//! milestone state oracle are executable; it is NOT an official CUA-bench score.
//!
//! The script is deliberately plain: find the nearest needed block, walk to a free
//! neighbour column, mine, craft at a placed crafting table, place a furnace, smelt,
//! kill a hostile mob, craft flint and steel, mine obsidian with an iron pickaxe,
//! build a 3x3 obsidian portal frame, light it and enter the Nether.

use serde::{Deserialize, Serialize};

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

/// One step of a recorded ladder run: a game action or an explicit clock wait
/// (the runtime replays a wait as `sim_step(ticks)` so world and game ticks stay in sync).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LadderOp {
    Action { action: GameAction },
    Wait { ticks: u64 },
}

fn neighbors(x: i32, z: i32) -> [(i32, i32); 8] {
    [(x + 1, z), (x - 1, z), (x, z + 1), (x, z - 1), (x + 1, z + 1), (x - 1, z - 1), (x + 1, z - 1), (x - 1, z + 1)]
}

struct Driver<'a> {
    state: &'a mut GameState,
    actions: u32,
    record: Option<Vec<LadderOp>>,
}

impl<'a> Driver<'a> {
    fn act(&mut self, action: GameAction) -> Result<Vec<GameEventRecord>, GameError> {
        self.actions += 1;
        if let Some(record) = self.record.as_mut() {
            record.push(LadderOp::Action { action: action.clone() });
        }
        self.state.apply(&action)
    }

    /// Advance the game clock (the runtime replays this as `sim_step(ticks)`).
    fn wait(&mut self, ticks: u64) {
        if ticks == 0 {
            return;
        }
        if let Some(record) = self.record.as_mut() {
            record.push(LadderOp::Wait { ticks });
        }
        self.state.advance(ticks);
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

    /// Walk up to the nearest hostile mob and hit it until it dies.
    fn kill_nearest_mob(&mut self) -> Result<(), GameError> {
        let target = self
            .state
            .mobs
            .iter()
            .map(|m| (m.id, (m.x, m.z)))
            .min_by(|a, b| {
                self.state.distance_to_block(a.1 .0, a.1 .1).total_cmp(&self.state.distance_to_block(b.1 .0, b.1 .1)).then(a.0.cmp(&b.0))
            })
            .ok_or(GameError::UnknownMob { mob: u32::MAX })?;
        self.approach(target.1)?;
        loop {
            let hp = self.state.mobs.iter().find(|m| m.id == target.0).map(|m| m.hp).unwrap_or(0);
            if hp == 0 {
                break;
            }
            self.act(GameAction::Attack { mob: target.0 })?;
        }
        Ok(())
    }

    /// Nearest empty 3x3 site (all nine columns free) for the obsidian portal ring.
    fn find_portal_site(&self) -> Option<(i32, i32)> {
        let (w, d) = self.state.dims;
        let mut best: Option<(f32, (i32, i32))> = None;
        for z in 1..d - 1 {
            for x in 1..w - 1 {
                let clear = (-1..=1).all(|dx| (-1..=1).all(|dz| !self.state.blocks.contains_key(&(x + dx, z + dz))));
                if !clear {
                    continue;
                }
                let dist = self.state.distance_to_block(x, z);
                if best.map_or(true, |(b, _)| dist < b) {
                    best = Some((dist, (x, z)));
                }
            }
        }
        best.map(|(_, site)| site)
    }

    /// Stand at the centre of an empty 3x3 site, ring it with 8 obsidian and light it.
    fn build_portal(&mut self) -> Result<(), GameError> {
        let site = self.find_portal_site().ok_or(GameError::NotPortalFrame { x: -1, z: -1 })?;
        self.act(GameAction::MoveTo { x: site.0 as f32 + 0.5, z: site.1 as f32 + 0.5 })?;
        for (x, z) in neighbors(site.0, site.1) {
            self.act(GameAction::PlaceBlock { x, z, block: BlockId::Obsidian })?;
        }
        self.act(GameAction::UseOn { item: ItemId::FlintAndSteel, x: site.0, z: site.1 })?;
        Ok(())
    }
}

/// The ordered script shared by the in-process baseline and the action recorder.
fn drive(driver: &mut Driver) -> Result<Vec<String>, GameError> {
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
    driver.wait(due);

    // 4. Rung 9: kill a hostile mob with the stone pickaxe (damage 1 + tier 2 = 3).
    driver.kill_nearest_mob()?;

    // 5. Rung 10: gravel drops flint -> flint and steel (1 iron ingot + 1 flint).
    driver.mine_nearest(BlockId::Gravel)?;
    driver.craft("flint_and_steel")?;

    // 6. Rung 11: 3 more iron ore + 3 coal -> 3 iron ingots -> iron pickaxe (tier 3),
    //    then mine 8 obsidian for the portal frame.
    for _ in 0..3 {
        driver.mine_nearest(BlockId::IronOre)?;
    }
    for _ in 0..3 {
        driver.mine_nearest(BlockId::CoalOre)?;
    }
    driver.stand_near(BlockId::Furnace)?;
    driver.act(GameAction::Smelt { count: Some(3) })?;
    let due = driver.state.smelts.first().map(|j| j.finish_tick.saturating_sub(driver.state.tick)).unwrap_or(0);
    driver.wait(due);
    driver.craft("sticks")?;
    driver.stand_near(BlockId::CraftingTable)?;
    driver.craft("iron_pickaxe")?;
    driver.act(GameAction::Equip { item: Some(ItemId::IronPickaxe) })?;
    for _ in 0..8 {
        driver.mine_nearest(BlockId::Obsidian)?;
    }

    // 7. Rung 12: 3x3 obsidian ring + flint and steel on the centre -> portal.
    driver.build_portal()?;

    // 8. Rung 13: enter the Nether.
    driver.act(GameAction::EnterPortal)?;

    Ok(rejected)
}

/// Drive all 13 rungs of the public ladder.
/// Returns the milestone state after the run; the caller records `score_pct`
/// against the leaderboard target and always marks it `official: false`.
pub fn run_supported_ladder(state: &mut GameState) -> Result<BaselineReport, GameError> {
    let mut driver = Driver { state, actions: 0, record: None };
    let rejected = drive(&mut driver)?;
    let state = driver.state;
    Ok(BaselineReport {
        actions: driver.actions,
        rejected,
        tick: state.tick,
        milestones: state.milestones.clone(),
        state_hash: state.oracle_snapshot().state_hash,
    })
}

/// Record the same ladder as a flat op list (actions and waits), without mutating `state`.
/// The runtime test replays actions through `api_call("game_action")` and waits
/// through `api_call("sim_step", {ticks})` so world and game ticks stay in sync.
pub fn supported_ladder_actions(state: &GameState) -> Result<Vec<LadderOp>, GameError> {
    let mut simulated = state.clone();
    let mut driver = Driver { state: &mut simulated, actions: 0, record: Some(Vec::new()) };
    let _ = drive(&mut driver)?;
    Ok(driver.record.unwrap_or_default())
}
