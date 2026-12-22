//! The agent-visible observation for the `minecraft_like` profile.
//!
//! This is the only view the control/vision path may read. It contains the player,
//! the inventory, and blocks within the player's own view radius. It deliberately
//! does NOT contain the milestone state, the full block map, the event log or the
//! smelting schedule — those live in [`crate::oracle::GameOracleSnapshot`] and are
//! for scoring only.

use serde::{Deserialize, Serialize};

use crate::registry::{BlockId, ItemId};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct InventorySlot {
    pub item: ItemId,
    pub count: u32,
    /// Remaining uses for a tool stack; `None` for non-tools.
    pub durability: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisibleBlock {
    pub x: i32,
    pub z: i32,
    pub block: BlockId,
    pub distance_m: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlayerView {
    pub x: f32,
    pub z: f32,
    pub health: f32,
    pub alive: bool,
}

/// A hostile mob the player can see (within the view radius). The mob's hp is
/// part of what a player sees (health bar), so it is in the observation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisibleMob {
    pub id: u32,
    pub kind: String,
    pub x: i32,
    pub z: i32,
    pub hp: u32,
    pub distance_m: f32,
}

/// Agent-visible observation. There is intentionally no oracle field here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameObservation {
    pub profile: String,
    pub tick: u64,
    pub player: PlayerView,
    pub equipped: Option<ItemId>,
    pub inventory: Vec<InventorySlot>,
    pub visible_blocks: Vec<VisibleBlock>,
    pub visible_mobs: Vec<VisibleMob>,
    pub view_radius: i32,
}

/// Field names the scoring-only snapshot may have that the observation must never have.
pub const ORACLE_ONLY_FIELDS: [&str; 7] = [
    "milestones",
    "blocks",
    "events",
    "smelts",
    "state_hash",
    "seen",
    "smelted",
];
