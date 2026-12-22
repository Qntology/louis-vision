//! Game events. Every state change is an append-only, tick-stamped record; this is
//! the audit trail a benchmark harness reads (commands, game-mode attempts, deaths).

use serde::{Deserialize, Serialize};

use crate::registry::{BlockId, ItemId, MilestoneId};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GameEvent {
    PlayerMoved { x: f32, z: f32 },
    BlockBroken { x: i32, z: i32, block: BlockId, tool: Option<ItemId> },
    BlockPlaced { x: i32, z: i32, block: BlockId },
    ItemCrafted { recipe: String, item: ItemId, count: u32 },
    SmeltStarted { item: ItemId, count: u32, finish_tick: u64 },
    ItemSmelted { item: ItemId, count: u32 },
    ItemEquipped { item: Option<ItemId> },
    ToolBroken { item: ItemId },
    MobHit { id: u32, damage: u32, hp_left: u32 },
    MobSlain { id: u32, kind: String },
    PortalIgnited { x: i32, z: i32 },
    EnteredNether,
    PlayerDied { cause: String },
    PlayerRespawned { x: f32, z: f32 },
    MilestoneReached { id: MilestoneId, tick: u64 },
    /// Every command attempt is audited. Benchmark rules allow none (`allowed: false`).
    CommandUsed { command: String, allowed: bool },
    /// `creative` and other non-survival modes are audited and rejected.
    GameModeChangeRequested { mode: String, allowed: bool },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameEventRecord {
    pub seq: u64,
    pub tick: u64,
    pub event: GameEvent,
}
