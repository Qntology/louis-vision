//! Deterministic `minecraft_like` game state: block columns, slot inventory,
//! crafting/smelting rules, milestone evidence and the event/audit trail.
//!
//! This module owns game rules only. It never renders, never reads a model and
//! never touches the network. `GameState` does not serialize as a map with tuple
//! keys; the canonical scored view is `oracle_snapshot()`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::action::{GameAction, GameError};
use crate::event::{GameEvent, GameEventRecord};
use crate::observation::{GameObservation, InventorySlot, PlayerView, VisibleBlock, VisibleMob};
use crate::oracle::MilestoneState;
use crate::registry::*;
use crate::worldgen;

/// Blocks within this many metres of the player are visible to the agent view.
pub const VIEW_RADIUS_BLOCKS: i32 = 8;
pub const PLAYER_MAX_HEALTH: f32 = 20.0;
// Hunting mobs (only with `advance_live`): they notice the player at 16 m, walk 2 m/s and
// hit for 3 once a second. The player regains 1 health every 4 seconds.
const MOB_SIGHT_M: f32 = 16.0;
const MOB_REACH_M: f32 = 1.6;
const MOB_STEP_TICKS: u64 = 5;
const MOB_HIT_TICKS: u64 = 10;
const MOB_DAMAGE: f32 = 3.0;
const REGEN_TICKS: u64 = 40;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    pub counts: BTreeMap<ItemId, u32>,
    /// Remaining uses of a tool stack (one entry per tool type).
    pub durability: BTreeMap<ItemId, u32>,
    pub equipped: Option<ItemId>,
}

impl Default for Inventory {
    fn default() -> Self {
        Inventory::new()
    }
}

impl Inventory {
    pub fn new() -> Self {
        Inventory { counts: BTreeMap::new(), durability: BTreeMap::new(), equipped: None }
    }

    pub fn count(&self, item: ItemId) -> u32 {
        self.counts.get(&item).copied().unwrap_or(0)
    }

    pub fn add(&mut self, item: ItemId, count: u32) {
        if count == 0 {
            return;
        }
        *self.counts.entry(item).or_insert(0) += count;
        if let Some(tool) = item.spec().tool {
            self.durability.entry(item).or_insert(tool.durability);
        }
    }

    /// Remove `count` items. Returns false (and changes nothing) when there are too few.
    pub fn take(&mut self, item: ItemId, count: u32) -> bool {
        if count == 0 {
            return true;
        }
        let have = self.count(item);
        if have < count {
            return false;
        }
        if have == count {
            self.counts.remove(&item);
            self.durability.remove(&item);
            if self.equipped == Some(item) {
                self.equipped = None;
            }
        } else {
            self.counts.insert(item, have - count);
        }
        true
    }

    pub fn has_all(&self, needs: &[(ItemId, u32)]) -> bool {
        needs.iter().all(|(item, n)| self.count(*item) >= *n)
    }

    pub fn take_all(&mut self, needs: &[(ItemId, u32)]) -> bool {
        if !self.has_all(needs) {
            return false;
        }
        for (item, n) in needs {
            self.take(*item, *n);
        }
        true
    }

    /// Equip a tool (or empty the hand with `None`).
    pub fn equip(&mut self, item: Option<ItemId>) -> Result<(), GameError> {
        match item {
            None => {
                self.equipped = None;
                Ok(())
            }
            Some(item) => {
                if self.count(item) == 0 {
                    return Err(GameError::NotInInventory { item });
                }
                if item.spec().tool.is_none() {
                    return Err(GameError::NotATool { item });
                }
                self.equipped = Some(item);
                Ok(())
            }
        }
    }

    /// Pickaxe tier of the equipped tool (0 = bare hand / no pickaxe).
    pub fn tool_tier(&self) -> u8 {
        self.equipped.and_then(|i| i.spec().tool.map(|t| t.tier)).unwrap_or(0)
    }

    /// Spend one use of the equipped tool. Returns the broken item, if it broke.
    pub fn damage_equipped(&mut self) -> Option<ItemId> {
        let equipped = self.equipped?;
        if equipped.spec().tool.is_none() {
            return None;
        }
        let left = self.durability.entry(equipped).or_insert(1);
        if *left <= 1 {
            self.durability.remove(&equipped);
            self.counts.remove(&equipped);
            self.equipped = None;
            Some(equipped)
        } else {
            *left -= 1;
            None
        }
    }

    /// Deterministic sorted slot view (tools carry their remaining durability).
    pub fn slots(&self) -> Vec<InventorySlot> {
        self.counts
            .iter()
            .filter(|(_, n)| **n > 0)
            .map(|(item, n)| InventorySlot { item: *item, count: *n, durability: if item.spec().tool.is_some() { self.durability.get(item).copied() } else { None } })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    pub x: f32,
    pub z: f32,
    pub health: f32,
    pub alive: bool,
}

impl PlayerState {
    pub fn view(&self) -> PlayerView {
        PlayerView { x: self.x, z: self.z, health: self.health, alive: self.alive }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmeltJob {
    pub input: ItemId,
    pub output: ItemId,
    pub count: u32,
    pub finish_tick: u64,
}

/// A hostile mob (one per 256 columns, clamped 2..8). 4 hp; an attack deals
/// `1 + pickaxe tier` damage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HostileMob {
    pub id: u32,
    pub kind: String,
    pub x: i32,
    pub z: i32,
    pub hp: u32,
    pub max_hp: u32,
}

pub const HOSTILE_MOB_HP: u32 = 4;

#[derive(Clone, Debug)]
pub struct GameState {
    pub seed: u64,
    pub tick: u64,
    pub dims: (i32, i32),
    pub spawn: (f32, f32),
    /// Sparse 2.5D block columns. Absent column = air.
    pub blocks: BTreeMap<(i32, i32), BlockId>,
    /// Ground height of each column in blocks (absent = 0), from the terrain of the world or from
    /// [`GameState::raise_hills`]. The rules stay 2D; only the first-person view sees it.
    pub heights: BTreeMap<(i32, i32), i32>,
    /// Texture pack of the first-person view: 0 is the plain look, any other number has its
    /// own colours and patterns. Changes no rule.
    pub pack: u64,
    pub inventory: Inventory,
    pub player: PlayerState,
    pub milestones: MilestoneState,
    pub events: Vec<GameEventRecord>,
    pub smelts: Vec<SmeltJob>,
    /// Hostile mobs still alive (deterministic worldgen placement).
    pub mobs: Vec<HostileMob>,
    pub mobs_slain: u32,
    pub entered_nether: bool,
    /// Max count ever held for each item (milestone evidence).
    pub seen: BTreeMap<ItemId, u32>,
    /// Recipe ids crafted at least once (milestone evidence).
    pub crafted: BTreeSet<String>,
    /// Items produced by smelting (milestone evidence).
    pub smelted: BTreeMap<ItemId, u32>,
    /// Blocks placed at least once (evidence / audit).
    pub placed: BTreeSet<BlockId>,
    next_seq: u64,
}

impl GameState {
    /// Build a state directly from a seed (no `World` needed).
    pub fn new(seed: u64, dims: (i32, i32), spawn: (f32, f32)) -> Self {
        let blocks = worldgen::generate(seed, dims, spawn);
        Self::assemble(seed, dims, spawn, blocks)
    }

    /// Build the `minecraft_like` state over an existing sandbox-world terrain.
    /// One logical block is a 2 x 2 cell (1 m) column. Columns that are water on the
    /// terrain are not used for resource placement.
    pub fn from_world(world: &sandbox_world::World, seed: u64) -> Self {
        let dims = (((world.terrain.w / 2) as i32).max(1), ((world.terrain.d / 2) as i32).max(1));
        let spawn = (world.agent.x, world.agent.z);
        let w = world.terrain.w as i32;
        let d = world.terrain.d as i32;
        let allow = |bx: i32, bz: i32| -> bool {
            if bx < 0 || bz < 0 || bx * 2 >= w || bz * 2 >= d {
                return false;
            }
            let cells = [(bx * 2, bz * 2), (bx * 2 + 1, bz * 2 + 1)];
            !cells.iter().any(|(cx, cz)| world.terrain.ground_at(*cx as usize, *cz as usize).is_water())
        };
        let blocks = worldgen::generate_with(seed, dims, spawn, &allow);
        let mut game = Self::assemble(seed, dims, spawn, blocks);
        // What the player sees rises and falls like the world the other views show: one block is one metre.
        for x in 0..game.dims.0 {
            for z in 0..game.dims.1 {
                let cells = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(dx, dz)| (x * 2 + dx, z * 2 + dz));
                let inside: Vec<i32> = cells.iter().filter(|(cx, cz)| world.terrain.in_bounds(*cx, *cz)).map(|(cx, cz)| world.terrain.height_cm(*cx as usize, *cz as usize)).collect();
                let level = (inside.iter().sum::<i32>() as f32 / inside.len().max(1) as f32 / 100.0).round() as i32;
                if level != 0 {
                    game.heights.insert((x, z), level);
                }
            }
        }
        game.soften_slopes();
        game
    }

    fn assemble(seed: u64, dims: (i32, i32), spawn: (f32, f32), blocks: BTreeMap<(i32, i32), BlockId>) -> Self {
        let bw = dims.0.max(1) as f32;
        let bd = dims.1.max(1) as f32;
        let spawn = (spawn.0.clamp(0.01, (bw - 0.01).max(0.01)), spawn.1.clamp(0.01, (bd - 0.01).max(0.01)));
        let dims = (dims.0.max(1), dims.1.max(1));
        let mobs: Vec<HostileMob> = worldgen::spawn_mob_positions(seed, dims, spawn, &blocks)
            .into_iter()
            .enumerate()
            .map(|(i, (x, z))| HostileMob { id: i as u32, kind: "zombie".to_string(), x, z, hp: HOSTILE_MOB_HP, max_hp: HOSTILE_MOB_HP })
            .collect();
        GameState {
            seed,
            tick: 0,
            dims,
            spawn,
            blocks,
            heights: BTreeMap::new(),
            pack: 0,
            inventory: Inventory::new(),
            player: PlayerState { x: spawn.0, z: spawn.1, health: PLAYER_MAX_HEALTH, alive: true },
            milestones: MilestoneState::new(),
            events: Vec::new(),
            smelts: Vec::new(),
            mobs,
            mobs_slain: 0,
            entered_nether: false,
            seen: BTreeMap::new(),
            crafted: BTreeSet::new(),
            smelted: BTreeMap::new(),
            placed: BTreeSet::new(),
            next_seq: 1,
        }
    }

    pub fn in_bounds(&self, x: i32, z: i32) -> bool {
        x >= 0 && z >= 0 && x < self.dims.0 && z < self.dims.1
    }

    pub fn block_at(&self, x: i32, z: i32) -> Option<BlockId> {
        self.blocks.get(&(x, z)).copied()
    }

    pub fn height_at(&self, x: i32, z: i32) -> i32 {
        self.heights.get(&(x, z)).copied().unwrap_or(0)
    }

    /// Bring the number of mobs up to `total` (a map has eight at most): a harder world to
    /// test in. They stand where mobs start by themselves, at least four columns off.
    pub fn crowd(&mut self, total: usize) {
        let mut rng = sandbox_world::rng::Rng::new(self.seed ^ 0x4352_4F57_44); // "CROWD"
        let (sx, sz) = (self.player.x.floor() as i32, self.player.z.floor() as i32);
        for _ in 0..total * 500 {
            if self.mobs.len() >= total {
                break;
            }
            let (x, z) = (rng.below(self.dims.0.max(1) as u32) as i32, rng.below(self.dims.1.max(1) as u32) as i32);
            let near = (x - sx).abs() <= 3 && (z - sz).abs() <= 3;
            if near || self.blocks.contains_key(&(x, z)) || self.mobs.iter().any(|m| (m.x, m.z) == (x, z)) {
                continue;
            }
            let id = self.mobs.iter().map(|m| m.id + 1).max().unwrap_or(0);
            self.mobs.push(HostileMob { id, kind: "zombie".to_string(), x, z, hp: HOSTILE_MOB_HP, max_hp: HOSTILE_MOB_HP });
        }
    }

    /// Give the world hills of up to `max` blocks. Neighbouring columns differ by at most
    /// one block, so every slope can be walked (the game's one-block jump).
    pub fn raise_hills(&mut self, max: i32) {
        use sandbox_world::rng::value_noise;
        let (w, d) = self.dims;
        let seed = self.seed ^ 0x4849_4C4C; // "HILL"
        for x in 0..w {
            for z in 0..d {
                let wave = 0.7 * value_noise(seed, x as f32 / 9.0, z as f32 / 9.0) + 0.3 * value_noise(seed + 1, x as f32 / 4.0, z as f32 / 4.0);
                self.heights.insert((x, z), (wave.clamp(0.0, 0.999) * (max + 1) as f32) as i32);
            }
        }
        self.soften_slopes();
    }

    /// Lower what stands more than one block above a neighbour, so that every slope can be walked.
    fn soften_slopes(&mut self) {
        let (w, d) = self.dims;
        loop {
            let mut changed = false;
            for x in 0..w {
                for z in 0..d {
                    let around = [(x - 1, z), (x + 1, z), (x, z - 1), (x, z + 1)];
                    let lowest = around.iter().filter(|c| self.in_bounds(c.0, c.1)).map(|c| self.height_at(c.0, c.1)).min().unwrap_or(0);
                    if self.height_at(x, z) > lowest + 1 {
                        self.heights.insert((x, z), lowest + 1);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
    }

    pub fn block_center(x: i32, z: i32) -> (f32, f32) {
        (x as f32 + 0.5, z as f32 + 0.5)
    }

    pub fn distance_to_block(&self, x: i32, z: i32) -> f32 {
        let (cx, cz) = Self::block_center(x, z);
        ((cx - self.player.x).powi(2) + (cz - self.player.z).powi(2)).sqrt()
    }

    pub fn has_block_near(&self, block: BlockId) -> bool {
        self.blocks.iter().any(|((x, z), b)| *b == block && self.distance_to_block(*x, *z) <= REACH_M)
    }

    /// Agent-visible observation: no milestone state, no full block map, no event log.
    pub fn observation(&self) -> GameObservation {
        let radius = VIEW_RADIUS_BLOCKS as f32;
        let mut visible_blocks: Vec<VisibleBlock> = self
            .blocks
            .iter()
            .filter_map(|((x, z), block)| {
                let d = self.distance_to_block(*x, *z);
                (d <= radius).then_some(VisibleBlock { x: *x, z: *z, block: *block, distance_m: d })
            })
            .collect();
        visible_blocks.sort_by(|a, b| a.distance_m.total_cmp(&b.distance_m).then(a.x.cmp(&b.x)).then(a.z.cmp(&b.z)));
        let mut visible_mobs: Vec<VisibleMob> = self
            .mobs
            .iter()
            .filter_map(|m| {
                let d = self.distance_to_block(m.x, m.z);
                (d <= radius).then_some(VisibleMob { id: m.id, kind: m.kind.clone(), x: m.x, z: m.z, hp: m.hp, distance_m: d })
            })
            .collect();
        visible_mobs.sort_by(|a, b| a.distance_m.total_cmp(&b.distance_m).then(a.id.cmp(&b.id)));
        GameObservation {
            profile: "minecraft_like".to_string(),
            tick: self.tick,
            player: self.player.view(),
            equipped: self.inventory.equipped,
            inventory: self.inventory.slots(),
            visible_blocks,
            visible_mobs,
            view_radius: VIEW_RADIUS_BLOCKS,
        }
    }

    fn push_event(&mut self, event: GameEvent) -> GameEventRecord {
        let record = GameEventRecord { seq: self.next_seq, tick: self.tick, event };
        self.next_seq += 1;
        self.events.push(record.clone());
        record
    }

    fn grant(&mut self, item: ItemId, count: u32) {
        self.inventory.add(item, count);
        let held = self.inventory.count(item);
        let seen = self.seen.entry(item).or_insert(0);
        *seen = (*seen).max(held);
    }

    /// Apply one atomic game action and return the events it appended.
    pub fn apply(&mut self, action: &GameAction) -> Result<Vec<GameEventRecord>, GameError> {
        let before = self.events.len();
        match action {
            GameAction::MoveTo { x, z } => self.apply_move(*x, *z)?,
            GameAction::MineBlock { x, z } => self.apply_mine(*x, *z)?,
            GameAction::PlaceBlock { x, z, block } => self.apply_place(*x, *z, *block)?,
            GameAction::Craft { recipe } => self.apply_craft(recipe)?,
            GameAction::Smelt { count } => self.apply_smelt(*count)?,
            GameAction::Equip { item } => self.apply_equip(*item)?,
            GameAction::Attack { mob } => self.apply_attack(*mob)?,
            GameAction::UseOn { item, x, z } => self.apply_use_on(*item, *x, *z)?,
            GameAction::EnterPortal => self.apply_enter_portal()?,
            GameAction::Respawn => self.apply_respawn()?,
            GameAction::Command { command } => {
                self.push_event(GameEvent::CommandUsed { command: command.clone(), allowed: false });
            }
            GameAction::SetGameMode { mode } => {
                let allowed = mode == "survival";
                self.push_event(GameEvent::GameModeChangeRequested { mode: mode.clone(), allowed });
            }
        }
        self.refresh_milestones();
        Ok(self.events[before..].to_vec())
    }

    fn apply_move(&mut self, x: f32, z: f32) -> Result<(), GameError> {
        if !(x.is_finite() && z.is_finite()) {
            return Err(GameError::OutOfBounds { x: i32::MIN, z: i32::MIN });
        }
        let bx = x.floor() as i32;
        let bz = z.floor() as i32;
        if !self.in_bounds(bx, bz) {
            return Err(GameError::OutOfBounds { x: bx, z: bz });
        }
        if self.blocks.contains_key(&(bx, bz)) {
            return Err(GameError::Blocked { x: bx, z: bz });
        }
        self.player.x = x;
        self.player.z = z;
        self.push_event(GameEvent::PlayerMoved { x, z });
        Ok(())
    }

    fn apply_mine(&mut self, x: i32, z: i32) -> Result<(), GameError> {
        let block = self.block_at(x, z).ok_or(GameError::NoBlockAt { x, z })?;
        let distance_m = self.distance_to_block(x, z);
        if distance_m > REACH_M {
            return Err(GameError::OutOfReach { distance_m, reach_m: REACH_M });
        }
        let spec = block.spec();
        if !spec.breakable {
            return Err(GameError::NotBreakable { block });
        }
        let equipped_tier = self.inventory.tool_tier();
        if equipped_tier < spec.required_tier {
            return Err(GameError::WrongTool { block, required_tier: spec.required_tier, equipped_tier });
        }
        let tool = self.inventory.equipped;
        self.blocks.remove(&(x, z));
        if let Some(item) = spec.drop_item {
            self.grant(item, spec.drop_count);
        }
        self.push_event(GameEvent::BlockBroken { x, z, block, tool });
        if tool.is_some() {
            if let Some(broken) = self.inventory.damage_equipped() {
                self.push_event(GameEvent::ToolBroken { item: broken });
            }
        }
        Ok(())
    }

    fn apply_place(&mut self, x: i32, z: i32, block: BlockId) -> Result<(), GameError> {
        if !self.in_bounds(x, z) {
            return Err(GameError::OutOfBounds { x, z });
        }
        let distance_m = self.distance_to_block(x, z);
        if distance_m > REACH_M {
            return Err(GameError::OutOfReach { distance_m, reach_m: REACH_M });
        }
        if self.blocks.contains_key(&(x, z)) {
            return Err(GameError::Occupied { x, z });
        }
        let item = block.spec().places_item.ok_or(GameError::NotPlaceable { block })?;
        if !self.inventory.take(item, 1) {
            return Err(GameError::NotInInventory { item });
        }
        self.blocks.insert((x, z), block);
        self.placed.insert(block);
        self.push_event(GameEvent::BlockPlaced { x, z, block });
        Ok(())
    }

    fn apply_craft(&mut self, recipe_id: &str) -> Result<(), GameError> {
        let spec = recipe(recipe_id).ok_or_else(|| GameError::UnknownRecipe { recipe: recipe_id.to_string() })?;
        if spec.station == Station::CraftingTable && !self.has_block_near(BlockId::CraftingTable) {
            return Err(GameError::MissingStation { recipe: spec.id.to_string(), station: "crafting_table".to_string() });
        }
        if !self.inventory.has_all(spec.inputs) {
            return Err(GameError::MissingIngredients { recipe: spec.id.to_string() });
        }
        self.inventory.take_all(spec.inputs);
        self.grant(spec.output, spec.output_count);
        self.crafted.insert(spec.id.to_string());
        self.push_event(GameEvent::ItemCrafted { recipe: spec.id.to_string(), item: spec.output, count: spec.output_count });
        Ok(())
    }

    fn apply_smelt(&mut self, count: Option<u32>) -> Result<(), GameError> {
        let count = count.unwrap_or(1).max(1);
        if !self.has_block_near(BlockId::Furnace) {
            return Err(GameError::NoFurnace);
        }
        let have_ore = self.inventory.count(SMELT_INPUT);
        if have_ore < count {
            return Err(GameError::MissingIngredients { recipe: SMELT_OUTPUT.id().to_string() });
        }
        let have_fuel = self.inventory.count(SMELT_FUEL);
        if have_fuel < count {
            return Err(GameError::MissingFuel { needed: count, have: have_fuel });
        }
        self.inventory.take(SMELT_INPUT, count);
        self.inventory.take(SMELT_FUEL, count);
        let finish_tick = self.tick + SMELT_TICKS * count as u64;
        self.smelts.push(SmeltJob { input: SMELT_INPUT, output: SMELT_OUTPUT, count, finish_tick });
        self.push_event(GameEvent::SmeltStarted { item: SMELT_OUTPUT, count, finish_tick });
        Ok(())
    }

    fn apply_equip(&mut self, item: Option<ItemId>) -> Result<(), GameError> {
        self.inventory.equip(item)?;
        self.push_event(GameEvent::ItemEquipped { item });
        Ok(())
    }

    fn apply_attack(&mut self, mob: u32) -> Result<(), GameError> {
        let index = self.mobs.iter().position(|m| m.id == mob).ok_or(GameError::UnknownMob { mob })?;
        let (mx, mz) = (self.mobs[index].x, self.mobs[index].z);
        let distance_m = self.distance_to_block(mx, mz);
        if distance_m > REACH_M {
            return Err(GameError::OutOfReach { distance_m, reach_m: REACH_M });
        }
        let damage = 1 + self.inventory.tool_tier() as u32;
        let hp_left = self.mobs[index].hp.saturating_sub(damage);
        self.mobs[index].hp = hp_left;
        self.push_event(GameEvent::MobHit { id: mob, damage, hp_left });
        if hp_left == 0 {
            let kind = self.mobs[index].kind.clone();
            self.mobs.remove(index);
            self.mobs_slain += 1;
            self.push_event(GameEvent::MobSlain { id: mob, kind });
        }
        Ok(())
    }

    /// True when (x,z) is empty and its eight neighbours are all obsidian.
    pub fn has_obsidian_frame(&self, x: i32, z: i32) -> bool {
        if self.blocks.contains_key(&(x, z)) {
            return false;
        }
        for dx in -1..=1 {
            for dz in -1..=1 {
                if dx == 0 && dz == 0 {
                    continue;
                }
                if self.blocks.get(&(x + dx, z + dz)) != Some(&BlockId::Obsidian) {
                    return false;
                }
            }
        }
        true
    }

    fn apply_use_on(&mut self, item: ItemId, x: i32, z: i32) -> Result<(), GameError> {
        if item != ItemId::FlintAndSteel {
            return Err(GameError::Unsupported { what: format!("use_on {}", item.id()) });
        }
        if self.inventory.count(item) == 0 {
            return Err(GameError::NotInInventory { item });
        }
        if !self.in_bounds(x, z) {
            return Err(GameError::OutOfBounds { x, z });
        }
        let distance_m = self.distance_to_block(x, z);
        if distance_m > REACH_M {
            return Err(GameError::OutOfReach { distance_m, reach_m: REACH_M });
        }
        if self.blocks.contains_key(&(x, z)) {
            return Err(GameError::Occupied { x, z });
        }
        if !self.has_obsidian_frame(x, z) {
            return Err(GameError::NotPortalFrame { x, z });
        }
        self.blocks.insert((x, z), BlockId::Portal);
        self.push_event(GameEvent::PortalIgnited { x, z });
        Ok(())
    }

    fn apply_enter_portal(&mut self) -> Result<(), GameError> {
        let near = self
            .blocks
            .iter()
            .any(|((x, z), block)| *block == BlockId::Portal && self.distance_to_block(*x, *z) <= REACH_M);
        if !near {
            return Err(GameError::NoPortalNearby);
        }
        self.entered_nether = true;
        self.push_event(GameEvent::EnteredNether);
        Ok(())
    }

    fn apply_respawn(&mut self) -> Result<(), GameError> {
        if self.player.alive {
            return Err(GameError::AlreadyAlive);
        }
        self.player.x = self.spawn.0;
        self.player.z = self.spawn.1;
        self.player.health = PLAYER_MAX_HEALTH;
        self.player.alive = true;
        self.push_event(GameEvent::PlayerRespawned { x: self.spawn.0, z: self.spawn.1 });
        Ok(())
    }

    /// Advance the game clock and finish any smelting job that is due.
    /// Called once per `sim_step` tick by the runtime.
    pub fn advance(&mut self, ticks: u64) -> Vec<GameEventRecord> {
        let before = self.events.len();
        self.tick = self.tick.saturating_add(ticks);
        let now = self.tick;
        let mut due = Vec::new();
        let mut pending = Vec::new();
        for job in self.smelts.drain(..) {
            if job.finish_tick <= now {
                due.push(job);
            } else {
                pending.push(job);
            }
        }
        self.smelts = pending;
        for job in due {
            self.grant(job.output, job.count);
            *self.smelted.entry(job.output).or_insert(0) += job.count;
            self.push_event(GameEvent::ItemSmelted { item: job.output, count: job.count });
        }
        self.refresh_milestones();
        self.events[before..].to_vec()
    }

    /// Like [`GameState::advance`], with hostile mobs that hunt the player. Opt-in: the
    /// plain clock leaves mobs standing, so existing replays and hashes do not change.
    pub fn advance_live(&mut self, ticks: u64) -> Vec<GameEventRecord> {
        let before = self.events.len();
        for _ in 0..ticks {
            self.advance(1);
            if self.player.alive {
                self.mob_turn();
            }
        }
        self.events[before..].to_vec()
    }

    fn mob_turn(&mut self) {
        if self.tick % REGEN_TICKS == 0 {
            self.player.health = (self.player.health + 1.0).min(PLAYER_MAX_HEALTH);
        }
        let here = (self.player.x.floor() as i32, self.player.z.floor() as i32);
        for i in 0..self.mobs.len() {
            let (id, x, z) = (self.mobs[i].id as u64, self.mobs[i].x, self.mobs[i].z);
            let distance = self.distance_to_block(x, z);
            if distance <= MOB_REACH_M {
                if (self.tick + id) % MOB_HIT_TICKS == 0 {
                    self.player.health -= MOB_DAMAGE;
                }
            } else if distance <= MOB_SIGHT_M && (self.tick + id) % MOB_STEP_TICKS == 0 {
                let (dx, dz) = (here.0 - x, here.1 - z);
                let (along_x, along_z) = ((x + dx.signum(), z), (x, z + dz.signum()));
                let order = if dx.abs() >= dz.abs() { [along_x, along_z] } else { [along_z, along_x] };
                let free = |c: &(i32, i32)| {
                    *c != (x, z)
                        && *c != here
                        && self.in_bounds(c.0, c.1)
                        && !self.blocks.contains_key(c)
                        && !self.mobs.iter().any(|m| (m.x, m.z) == *c)
                };
                if let Some(to) = order.into_iter().find(free) {
                    (self.mobs[i].x, self.mobs[i].z) = to;
                }
            }
        }
        if self.player.health <= 0.0 {
            // Survival default: what the player carried is gone.
            self.player.health = 0.0;
            self.player.alive = false;
            self.inventory = Inventory::new();
            self.push_event(GameEvent::PlayerDied { cause: "hostile mob".to_string() });
        }
    }

    /// Do an action in real time: the clock runs while it is under way, and a walking
    /// player really is on the way, not standing at the start. A refused move takes no time.
    pub fn apply_live(&mut self, action: &GameAction) -> Result<Vec<GameEventRecord>, GameError> {
        self.apply_live_watching(action, &mut |_, _| {})
    }

    /// [`Self::apply_live`] with `each` called after every tick, with the ticks that are left:
    /// the head is free to turn on the way somewhere, and while the arm recovers from a blow.
    pub fn apply_live_watching(&mut self, action: &GameAction, each: &mut dyn FnMut(&GameState, u64)) -> Result<Vec<GameEventRecord>, GameError> {
        self.apply_live_while(action, &mut |game, left| {
            each(game, left);
            true
        })
    }

    /// [`Self::apply_live_watching`] for a player who may let go: when `on` says no, what was
    /// begun standing is given up. The time is gone and nothing has come of it. A walk goes on
    /// to its end.
    pub fn apply_live_while(&mut self, action: &GameAction, on: &mut dyn FnMut(&GameState, u64) -> bool) -> Result<Vec<GameEventRecord>, GameError> {
        let ticks = self.action_ticks(action);
        if let GameAction::MoveTo { x, z } = action {
            let (bx, bz) = (x.floor() as i32, z.floor() as i32);
            if self.in_bounds(bx, bz) && !self.blocks.contains_key(&(bx, bz)) {
                let from = (self.player.x, self.player.z);
                for i in 1..=ticks {
                    let part = i as f32 / ticks as f32;
                    self.player.x = from.0 + (x - from.0) * part;
                    self.player.z = from.1 + (z - from.1) * part;
                    self.advance_live(1);
                    if !self.player.alive {
                        return Ok(Vec::new());
                    }
                    on(self, ticks - i);
                }
            }
        } else {
            for i in 1..=ticks {
                self.advance_live(1);
                if self.player.alive && !on(self, ticks - i) && i < ticks {
                    return Err(GameError::GivenUp);
                }
            }
        }
        if self.player.alive { self.apply(action) } else { Ok(Vec::new()) }
    }

    /// How long an action takes on the 0.1 s clock: walking at 4.3 m/s, mining by block
    /// hardness and tool speed, and short hand movements for the rest.
    pub fn action_ticks(&self, action: &GameAction) -> u64 {
        match action {
            GameAction::MoveTo { x, z } => (((x - self.player.x).hypot(z - self.player.z)) / 0.43).ceil() as u64,
            GameAction::MineBlock { x, z } => self.block_at(*x, *z).map_or(1, |block| {
                let spec = block.spec();
                let speed = self.inventory.equipped.and_then(|i| i.tool()).filter(|t| t.tier >= spec.required_tier).map_or(1.0, |t| t.speed);
                (spec.hardness_ticks as f32 / speed).ceil().max(1.0) as u64
            }),
            GameAction::Attack { .. } => 6,
            GameAction::Craft { .. } | GameAction::Smelt { .. } => 5,
            GameAction::EnterPortal => 40,
            _ => 2,
        }
    }

    /// Milestone evidence, indexed like `MilestoneId::ALL`: the eight gathering /
    /// crafting / smelting rungs plus kill_hostile_mob, flint_and_steel, obsidian,
    /// portal and enter_nether.
    pub fn milestone_evidence(&self) -> [bool; LADDER_LEN] {
        let held = |item: ItemId| self.seen.get(&item).copied().unwrap_or(0) >= 1;
        let crafted = |id: &str| self.crafted.contains(id);
        [
            held(ItemId::Log),
            crafted("crafting_table"),
            crafted("wooden_pickaxe"),
            held(ItemId::Cobblestone),
            crafted("stone_pickaxe"),
            crafted("furnace"),
            held(ItemId::IronOre),
            self.smelted.get(&ItemId::IronIngot).copied().unwrap_or(0) >= 1,
            self.mobs_slain >= 1,
            crafted("flint_and_steel"),
            held(ItemId::Obsidian),
            self.blocks.values().any(|b| *b == BlockId::Portal),
            self.entered_nether,
        ]
    }

    fn refresh_milestones(&mut self) {
        let evidence = self.milestone_evidence();
        let tick = self.tick;
        let newly = self.milestones.refresh(&evidence, tick);
        for id in newly {
            self.push_event(GameEvent::MilestoneReached { id, tick });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_take_and_equip_are_checked() {
        let mut inv = Inventory::new();
        inv.add(ItemId::Log, 2);
        assert_eq!(inv.count(ItemId::Log), 2);
        assert!(!inv.take(ItemId::Log, 3));
        assert!(inv.take(ItemId::Log, 1));
        assert_eq!(inv.count(ItemId::Log), 1);
        assert_eq!(inv.equip(Some(ItemId::Log)), Err(GameError::NotATool { item: ItemId::Log }));
        assert_eq!(inv.equip(Some(ItemId::WoodenPickaxe)), Err(GameError::NotInInventory { item: ItemId::WoodenPickaxe }));
        inv.add(ItemId::WoodenPickaxe, 1);
        assert!(inv.equip(Some(ItemId::WoodenPickaxe)).is_ok());
        assert_eq!(inv.tool_tier(), 1);
    }

    #[test]
    fn tool_durability_breaks_and_unequips() {
        let mut inv = Inventory::new();
        inv.add(ItemId::WoodenPickaxe, 1);
        inv.equip(Some(ItemId::WoodenPickaxe)).unwrap();
        for _ in 0..58 {
            assert_eq!(inv.damage_equipped(), None);
        }
        assert_eq!(inv.damage_equipped(), Some(ItemId::WoodenPickaxe));
        assert_eq!(inv.count(ItemId::WoodenPickaxe), 0);
        assert_eq!(inv.equipped, None);
    }

    #[test]
    fn move_refuses_occupied_blocks_and_out_of_bounds() {
        let mut g = GameState::new(7, (16, 16), (8.0, 8.0));
        let target = *g.blocks.keys().next().unwrap();
        assert!(matches!(g.apply(&GameAction::MoveTo { x: target.0 as f32 + 0.5, z: target.1 as f32 + 0.5 }), Err(GameError::Blocked { .. })));
        assert!(matches!(g.apply(&GameAction::MoveTo { x: -1.0, z: 3.0 }), Err(GameError::OutOfBounds { .. })));
        g.apply(&GameAction::MoveTo { x: 8.5, z: 8.5 }).unwrap();
    }
}
