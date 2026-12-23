//! Game actions for the `minecraft_like` profile and their typed errors.

use serde::{Deserialize, Serialize};

use crate::registry::{BlockId, ItemId};

/// A deterministic game-rule action. Actions are atomic: they do not advance the
/// tick clock by themselves. The caller advances the clock with
/// [`crate::GameState::advance`] (the runtime does this on every `sim_step`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GameAction {
    /// Move the player to a free logical block position (block coordinates, floats).
    MoveTo { x: f32, z: f32 },
    /// Break the block in column (x, z) if it is in reach and the equipped tool is good enough.
    MineBlock { x: i32, z: i32 },
    /// Place one block from the inventory in an empty column within reach.
    PlaceBlock { x: i32, z: i32, block: BlockId },
    /// Craft a recipe by id (see [`crate::registry::RECIPES`]).
    Craft { recipe: String },
    /// Smelt up to `count` (default 1) iron ore in a nearby furnace; needs coal fuel and time.
    Smelt {
        #[serde(default)]
        count: Option<u32>,
    },
    /// Equip a tool from the inventory, or `None` to empty the hand.
    Equip {
        #[serde(default)]
        item: Option<ItemId>,
    },
    /// Attack a hostile mob in reach. Damage is `1 + pickaxe tier` (4 hp mobs die in two hits).
    Attack { mob: u32 },
    /// Use an item on a block column. `flint_and_steel` on the empty centre of a
    /// 3x3 obsidian ring lights a portal block there.
    UseOn { item: ItemId, x: i32, z: i32 },
    /// Step into a portal block within reach: enter the Nether.
    EnterPortal,
    /// Respawn at the spawn point after a death. Only valid when the player is dead.
    Respawn,
    /// Record a command attempt in the audit trail. Benchmark commands are never allowed.
    Command { command: String },
    /// Record a game-mode switch attempt. Only `survival` is allowed; anything else is audited and rejected.
    SetGameMode { mode: String },
}

impl GameAction {
    /// Short name used in rejection records.
    pub fn name(&self) -> &'static str {
        match self {
            GameAction::MoveTo { .. } => "move_to",
            GameAction::MineBlock { .. } => "mine_block",
            GameAction::PlaceBlock { .. } => "place_block",
            GameAction::Craft { .. } => "craft",
            GameAction::Smelt { .. } => "smelt",
            GameAction::Equip { .. } => "equip",
            GameAction::Attack { .. } => "attack",
            GameAction::UseOn { .. } => "use_on",
            GameAction::EnterPortal => "enter_portal",
            GameAction::Respawn => "respawn",
            GameAction::Command { .. } => "command",
            GameAction::SetGameMode { .. } => "set_game_mode",
        }
    }
}

/// Typed rejection reasons. The `code` is the stable machine-readable part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum GameError {
    NoBlockAt { x: i32, z: i32 },
    OutOfReach { distance_m: f32, reach_m: f32 },
    OutOfBounds { x: i32, z: i32 },
    Blocked { x: i32, z: i32 },
    NotBreakable { block: BlockId },
    WrongTool { block: BlockId, required_tier: u8, equipped_tier: u8 },
    Occupied { x: i32, z: i32 },
    NotPlaceable { block: BlockId },
    NotInInventory { item: ItemId },
    NotATool { item: ItemId },
    UnknownRecipe { recipe: String },
    MissingStation { recipe: String, station: String },
    MissingIngredients { recipe: String },
    MissingFuel { needed: u32, have: u32 },
    NoFurnace,
    UnknownMob { mob: u32 },
    NotPortalFrame { x: i32, z: i32 },
    NoPortalNearby,
    AlreadyAlive,
    /// The player let go before it was done (`GameState::apply_live_while`).
    GivenUp,
    Unsupported { what: String },
}

impl GameError {
    pub fn code(&self) -> &'static str {
        match self {
            GameError::NoBlockAt { .. } => "no_block_at",
            GameError::OutOfReach { .. } => "out_of_reach",
            GameError::OutOfBounds { .. } => "out_of_bounds",
            GameError::Blocked { .. } => "blocked",
            GameError::NotBreakable { .. } => "not_breakable",
            GameError::WrongTool { .. } => "wrong_tool",
            GameError::Occupied { .. } => "occupied",
            GameError::NotPlaceable { .. } => "not_placeable",
            GameError::NotInInventory { .. } => "not_in_inventory",
            GameError::NotATool { .. } => "not_a_tool",
            GameError::UnknownRecipe { .. } => "unknown_recipe",
            GameError::MissingStation { .. } => "missing_station",
            GameError::MissingIngredients { .. } => "missing_ingredients",
            GameError::MissingFuel { .. } => "missing_fuel",
            GameError::NoFurnace => "no_furnace",
            GameError::UnknownMob { .. } => "unknown_mob",
            GameError::NotPortalFrame { .. } => "not_portal_frame",
            GameError::NoPortalNearby => "no_portal_nearby",
            GameError::AlreadyAlive => "already_alive",
            GameError::GivenUp => "given_up",
            GameError::Unsupported { .. } => "unsupported",
        }
    }
}

impl std::fmt::Display for GameError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GameError::NoBlockAt { x, z } => write!(f, "no block at ({x},{z})"),
            GameError::OutOfReach { distance_m, reach_m } => write!(f, "out of reach: {distance_m:.2} m > {reach_m:.2} m"),
            GameError::OutOfBounds { x, z } => write!(f, "out of bounds: ({x},{z})"),
            GameError::Blocked { x, z } => write!(f, "target block ({x},{z}) is occupied"),
            GameError::NotBreakable { block } => write!(f, "{} is not breakable", block.id()),
            GameError::WrongTool { block, required_tier, equipped_tier } => {
                write!(f, "{} needs pickaxe tier {required_tier} (equipped tier {equipped_tier})", block.id())
            }
            GameError::Occupied { x, z } => write!(f, "({x},{z}) already holds a block"),
            GameError::NotPlaceable { block } => write!(f, "{} cannot be placed", block.id()),
            GameError::NotInInventory { item } => write!(f, "no {} in the inventory", item.id()),
            GameError::NotATool { item } => write!(f, "{} is not a tool", item.id()),
            GameError::UnknownRecipe { recipe } => write!(f, "unknown recipe '{recipe}'"),
            GameError::MissingStation { recipe, station } => write!(f, "{recipe} needs a placed {station} within reach"),
            GameError::MissingIngredients { recipe } => write!(f, "missing ingredients for {recipe}"),
            GameError::MissingFuel { needed, have } => write!(f, "missing fuel: need {needed}, have {have}"),
            GameError::NoFurnace => write!(f, "no furnace within reach"),
            GameError::UnknownMob { mob } => write!(f, "no hostile mob with id {mob}"),
            GameError::NotPortalFrame { x, z } => write!(f, "({x},{z}) is not the empty centre of a 3x3 obsidian ring"),
            GameError::NoPortalNearby => write!(f, "no portal within reach"),
            GameError::AlreadyAlive => write!(f, "player is already alive"),
            GameError::GivenUp => write!(f, "given up before it was done"),
            GameError::Unsupported { what } => write!(f, "unsupported in this profile cut: {what}"),
        }
    }
}

impl std::error::Error for GameError {}
