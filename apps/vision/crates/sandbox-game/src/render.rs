//! Deterministic observation-only frame for the `minecraft_like` profile.
//!
//! A top-down tile frame built from the agent-visible [`GameObservation`]
//! (`visible_blocks`, `visible_mobs`, `player`) — it reads no oracle state.
//! This is the first pixel surface for the profile; a first-person voxel renderer
//! (and a pixel-only agent) is a later step.

use crate::observation::GameObservation;
use crate::registry::BlockId;
use crate::state::GameState;

/// One logical block is drawn as an 8x8 pixel tile.
pub const TILE_PX: u32 = 8;
/// Background colour (empty column).
pub const BACKGROUND_RGB: [u8; 3] = [16, 16, 20];
pub const PLAYER_RGB: [u8; 3] = [255, 255, 255];
pub const MOB_RGB: [u8; 3] = [220, 60, 60];

#[derive(Clone, Debug, PartialEq)]
pub struct GameFrame {
    pub width: u32,
    pub height: u32,
    /// row-major RGB8 pixels: `width * height * 3` bytes.
    pub rgb: Vec<u8>,
}

impl GameFrame {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * self.width + x) * 3) as usize;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }
}

pub fn block_rgb(block: BlockId) -> [u8; 3] {
    match block {
        BlockId::Grass => [96, 156, 72],
        BlockId::Dirt => [128, 96, 64],
        BlockId::Stone => [140, 140, 146],
        BlockId::Cobblestone => [118, 118, 122],
        BlockId::Log => [104, 74, 42],
        BlockId::Planks => [196, 158, 108],
        BlockId::CraftingTable => [160, 110, 60],
        BlockId::Furnace => [100, 100, 110],
        BlockId::CoalOre => [60, 60, 64],
        BlockId::IronOre => [186, 140, 112],
        BlockId::Obsidian => [36, 28, 60],
        BlockId::Bedrock => [30, 30, 30],
        BlockId::Gravel => [176, 168, 152],
        BlockId::Portal => [120, 40, 180],
    }
}

/// Inverse of [`block_rgb`] (the frame decoder a pixel-only agent would use).
pub fn block_for_rgb(rgb: [u8; 3]) -> Option<BlockId> {
    BlockId::ALL.into_iter().find(|b| block_rgb(*b) == rgb)
}

fn fill_tile(rgb: &mut [u8], width: u32, tile_x: i32, tile_z: i32, color: [u8; 3]) {
    if tile_x < 0 || tile_z < 0 {
        return;
    }
    let x0 = tile_x as u32 * TILE_PX;
    let z0 = tile_z as u32 * TILE_PX;
    if x0 + TILE_PX > width {
        return;
    }
    let height = rgb.len() as u32 / 3 / width;
    if z0 + TILE_PX > height {
        return;
    }
    for py in z0..z0 + TILE_PX {
        for px in x0..x0 + TILE_PX {
            let i = ((py * width + px) * 3) as usize;
            rgb[i..i + 3].copy_from_slice(&color);
        }
    }
}

/// Render the agent-visible observation to a top-down RGB tile frame.
/// The player's block is the centre tile; one tile per block within `view_radius`.
pub fn render_observation(obs: &GameObservation) -> GameFrame {
    let radius = obs.view_radius.max(1);
    let side = (2 * radius + 1) as u32;
    let width = side * TILE_PX;
    let height = side * TILE_PX;
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    for chunk in rgb.chunks_exact_mut(3) {
        chunk.copy_from_slice(&BACKGROUND_RGB);
    }

    let pcx = obs.player.x.floor() as i32;
    let pcz = obs.player.z.floor() as i32;
    for block in &obs.visible_blocks {
        let tx = block.x - pcx + radius;
        let tz = block.z - pcz + radius;
        fill_tile(&mut rgb, width, tx, tz, block_rgb(block.block));
    }
    for mob in &obs.visible_mobs {
        let tx = mob.x - pcx + radius;
        let tz = mob.z - pcz + radius;
        fill_tile(&mut rgb, width, tx, tz, MOB_RGB);
    }
    fill_tile(&mut rgb, width, radius, radius, PLAYER_RGB);
    GameFrame { width, height, rgb }
}

/// Decode block tiles back from a frame (a pixel-only agent's view of the world).
/// The centre tile is the player and is skipped.
pub fn decode_blocks(frame: &GameFrame, player_block: (i32, i32), view_radius: i32) -> Vec<(i32, i32, BlockId)> {
    let radius = view_radius.max(1);
    let mut out = Vec::new();
    for tz in -radius..=radius {
        for tx in -radius..=radius {
            if tx == 0 && tz == 0 {
                continue;
            }
            let px = ((tx + radius) as u32 * TILE_PX + TILE_PX / 2) as u32;
            let pz = ((tz + radius) as u32 * TILE_PX + TILE_PX / 2) as u32;
            if let Some(block) = block_for_rgb(frame.pixel(px, pz)) {
                out.push((player_block.0 + tx, player_block.1 + tz, block));
            }
        }
    }
    out
}

impl GameState {
    /// Render the agent-visible observation (not the oracle) to a top-down frame.
    pub fn observation_frame(&self) -> GameFrame {
        render_observation(&self.observation())
    }
}
