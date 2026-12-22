//! The scoring-only state oracle for the `minecraft_like` profile.
//!
//! `GameOracleSnapshot` is the full ground truth: every block, the inventory, the
//! milestone state, the event log and a canonical state hash. A control path that
//! reads this snapshot has violated `truth_reads == 0`; the agent-visible view is
//! [`crate::observation::GameObservation`].

use serde::{Deserialize, Serialize};

use crate::observation::{InventorySlot, PlayerView};
use crate::registry::{MilestoneId, LADDER_LEN, SUPPORTED_RUNG_COUNT};
use crate::state::{GameState, HostileMob, SmeltJob};
use crate::event::GameEventRecord;
use crate::registry::BlockId;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BlockEntry {
    pub x: i32,
    pub z: i32,
    pub block: BlockId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MilestoneRung {
    pub index: u32,
    pub id: MilestoneId,
    pub label: String,
    /// Whether this cut has an executable predicate for the rung.
    pub supported: bool,
    pub reached: bool,
    pub reached_tick: Option<u64>,
}

/// Ordered milestone state. A later rung never pays before the rungs under it:
/// `reached` is only set when every earlier rung is already reached.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MilestoneState {
    pub rungs: Vec<MilestoneRung>,
    /// Contiguous reached prefix (the ladder is ordered).
    pub reached_count: u32,
    pub ladder_len: u32,
    pub supported_count: u32,
    /// `reached_count / ladder_len * 100`.
    pub score_pct: f64,
    pub next: Option<MilestoneId>,
}

impl Default for MilestoneState {
    fn default() -> Self {
        MilestoneState::new()
    }
}

impl MilestoneState {
    pub fn new() -> Self {
        let rungs: Vec<MilestoneRung> = MilestoneId::ALL
            .iter()
            .map(|m| MilestoneRung {
                index: m.index() as u32,
                id: *m,
                label: m.label().to_string(),
                supported: m.supported(),
                reached: false,
                reached_tick: None,
            })
            .collect();
        let mut state = MilestoneState { rungs, reached_count: 0, ladder_len: LADDER_LEN as u32, supported_count: SUPPORTED_RUNG_COUNT as u32, score_pct: 0.0, next: Some(MilestoneId::Log) };
        state.recount();
        state
    }

    fn recount(&mut self) {
        let reached = self.rungs.iter().take_while(|r| r.reached).count() as u32;
        self.reached_count = reached;
        self.score_pct = reached as f64 * 100.0 / self.ladder_len.max(1) as f64;
        self.next = self.rungs.iter().find(|r| !r.reached).map(|r| r.id);
    }

    /// Apply new evidence (indexed like [`MilestoneId::ALL`]). Returns newly reached rungs.
    pub fn refresh(&mut self, evidence: &[bool], tick: u64) -> Vec<MilestoneId> {
        let mut newly = Vec::new();
        let mut previous_reached = true;
        for (index, rung) in self.rungs.iter_mut().enumerate() {
            if !rung.reached && rung.supported && previous_reached && evidence.get(index).copied().unwrap_or(false) {
                rung.reached = true;
                rung.reached_tick = Some(tick);
                newly.push(rung.id);
            }
            previous_reached = rung.reached;
        }
        self.recount();
        newly
    }

    pub fn reached_ids(&self) -> Vec<MilestoneId> {
        self.rungs.iter().filter(|r| r.reached).map(|r| r.id).collect()
    }
}

/// Scoring-only ground-truth snapshot. Do not feed this to the agent.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GameOracleSnapshot {
    pub profile: String,
    pub tick: u64,
    pub seed: u64,
    pub dims: (i32, i32),
    pub blocks: Vec<BlockEntry>,
    pub inventory: Vec<InventorySlot>,
    pub equipped: Option<ItemId>,
    pub player: PlayerView,
    pub milestones: MilestoneState,
    pub smelts: Vec<SmeltJob>,
    pub mobs: Vec<HostileMob>,
    pub mobs_slain: u32,
    pub entered_nether: bool,
    pub events: Vec<GameEventRecord>,
    pub state_hash: String,
}

impl GameState {
    /// The full oracle view. Never give this to the control/vision path.
    pub fn oracle_snapshot(&self) -> GameOracleSnapshot {
        let blocks: Vec<BlockEntry> = self.blocks.iter().map(|((x, z), block)| BlockEntry { x: *x, z: *z, block: *block }).collect();
        let mut snapshot = GameOracleSnapshot {
            profile: "minecraft_like".to_string(),
            tick: self.tick,
            seed: self.seed,
            dims: self.dims,
            blocks,
            inventory: self.inventory.slots(),
            equipped: self.inventory.equipped,
            player: PlayerView { x: self.player.x, z: self.player.z, health: self.player.health, alive: self.player.alive },
            milestones: self.milestones.clone(),
            smelts: self.smelts.clone(),
            mobs: self.mobs.clone(),
            mobs_slain: self.mobs_slain,
            entered_nether: self.entered_nether,
            events: self.events.clone(),
            state_hash: String::new(),
        };
        snapshot.state_hash = snapshot.compute_hash();
        snapshot
    }
}

impl GameOracleSnapshot {
    /// Canonical sha256 of everything except the hash field itself.
    pub fn compute_hash(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut copy = self.clone();
        copy.state_hash.clear();
        let bytes = serde_json::to_vec(&copy).expect("oracle snapshot is serialisable");
        let digest = Sha256::digest(&bytes);
        digest.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn verify_hash(&self) -> bool {
        self.compute_hash() == self.state_hash
    }
}

use crate::registry::ItemId;
