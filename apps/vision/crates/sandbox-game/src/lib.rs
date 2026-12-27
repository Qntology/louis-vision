//! `sandbox-game` — the isolated game-rule layer for the Sim Sandbox.
//!
//! First profile: **`minecraft_like`**. It is a deterministic, headless, 2.5D
//! (heightmap + logical block overlay) layer over `sandbox-world`:
//!
//! * block / item / recipe / tool registry ([`registry`])
//! * slot inventory, mining, placing, crafting, smelting ([`state`])
//! * an ordered 13-rung milestone ladder with an executable predicate for every rung
//!   ([`oracle::MilestoneState`]): gathering, crafting, smelting, a hostile mob,
//!   flint and steel, obsidian, a 3x3 obsidian portal frame and entering the Nether
//! * an agent-visible [`observation::GameObservation`] and a scoring-only
//!   [`oracle::GameOracleSnapshot`] — the two types are separate on purpose so the
//!   control path never needs the ground truth
//! * an append-only, tick-stamped [`event::GameEvent`] audit trail (commands and
//!   game-mode switches included)
//!
//! Second profile: **`battleground`** ([`battleground`]): one player against bots on an island with a shrinking
//! zone. The player gets a picture and stereo sound and answers with keys and the mouse.
//!
//! Boundaries:
//! * `default` profile behaviour is untouched: the runtime only creates a
//!   `GameState` when the profile is explicitly `minecraft_like`.
//! * no benchmark scoring lives here: `GameState` produces facts and events; the
//!   benchmark repo owns the scoring and the ledger.
//! * this is our own lightweight game, not Minecraft. It does not read Minecraft
//!   assets, protocol, world files or extracted data.

pub mod action;
pub mod baseline;
pub mod battleground;
pub mod event;
pub mod fps;
pub mod learned_view;
pub mod observation;
pub mod observer;
pub mod oracle;
pub mod registry;
pub mod render;
pub mod slips;
pub mod state;
pub mod stereo_view;
pub mod worldgen;

pub use action::{GameAction, GameError};
pub use event::{GameEvent, GameEventRecord};
pub use observation::{GameObservation, InventorySlot, PlayerView, VisibleBlock, VisibleMob};
pub use oracle::{BlockEntry, GameOracleSnapshot, MilestoneRung, MilestoneState};
pub use render::{decode_blocks, render_observation, GameFrame};
pub use registry::{BlockId, BlockSpec, ItemId, ItemSpec, MilestoneId, RecipeSpec, Station, ToolSpec, LADDER_LEN, REACH_M, RECIPES, SMELT_FUEL, SMELT_INPUT, SMELT_OUTPUT, SMELT_TICKS, SUPPORTED_RUNG_COUNT};
pub use baseline::LadderOp;
pub use state::{GameState, HostileMob, Inventory, PlayerState, SmeltJob, HOSTILE_MOB_HP, PLAYER_MAX_HEALTH, VIEW_RADIUS_BLOCKS};

use serde::{Deserialize, Serialize};

/// Which world session a runtime runs. `Default` is the existing sandbox-world
/// robot simulator; `MinecraftLike` and `Battleground` add a sandbox-game rule layer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameProfile {
    #[default]
    Default,
    MinecraftLike,
    Battleground,
}

impl GameProfile {
    pub fn id(self) -> &'static str {
        match self {
            GameProfile::Default => "default",
            GameProfile::MinecraftLike => "minecraft_like",
            GameProfile::Battleground => "battleground",
        }
    }

    pub fn from_id(id: &str) -> Option<GameProfile> {
        match id {
            "default" | "" => Some(GameProfile::Default),
            "minecraft_like" => Some(GameProfile::MinecraftLike),
            "battleground" => Some(GameProfile::Battleground),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_ids_round_trip_and_default_serializes_as_default() {
        for p in [GameProfile::Default, GameProfile::MinecraftLike, GameProfile::Battleground] {
            assert_eq!(GameProfile::from_id(p.id()), Some(p));
        }
        assert_eq!(GameProfile::default(), GameProfile::Default);
        assert_eq!(serde_json::to_string(&GameProfile::Default).unwrap(), "\"default\"");
        assert_eq!(serde_json::to_string(&GameProfile::MinecraftLike).unwrap(), "\"minecraft_like\"");
        assert_eq!(GameProfile::from_id("nope"), None);
    }
}
