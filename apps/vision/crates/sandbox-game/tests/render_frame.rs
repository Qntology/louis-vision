//! Observation-only top-down frame: deterministic pixels, block colour round-trip,
//! and no oracle state in the render path.

use sandbox_game::render::{
    block_for_rgb, block_rgb, decode_blocks, render_observation, GameFrame, BACKGROUND_RGB, MOB_RGB, PLAYER_RGB, TILE_PX,
};
use sandbox_game::{BlockId, GameState, HostileMob, HOSTILE_MOB_HP};

fn player_block(obs: &sandbox_game::GameObservation) -> (i32, i32) {
    (obs.player.x.floor() as i32, obs.player.z.floor() as i32)
}

#[test]
fn frame_is_deterministic_and_has_the_expected_size() {
    let state = GameState::new(20261222, (32, 32), (16.0, 16.0));
    let obs = state.observation();
    let a = render_observation(&obs);
    let b = render_observation(&obs);
    assert_eq!(a, b);
    assert_eq!(a, state.observation_frame());
    let side = ((2 * obs.view_radius + 1) as u32) * TILE_PX;
    assert_eq!(a.width, side);
    assert_eq!(a.height, side);
    assert_eq!(a.rgb.len(), (side * side * 3) as usize);
}

#[test]
fn block_colours_are_unique_and_round_trip() {
    let mut seen = std::collections::HashSet::new();
    for block in BlockId::ALL {
        let rgb = block_rgb(block);
        assert!(seen.insert(rgb), "duplicate colour for {}", block.id());
        assert_eq!(block_for_rgb(rgb), Some(block));
        assert_ne!(rgb, BACKGROUND_RGB);
        assert_ne!(rgb, PLAYER_RGB);
        assert_ne!(rgb, MOB_RGB);
    }
    assert_eq!(block_for_rgb(BACKGROUND_RGB), None);
}

#[test]
fn decode_blocks_reads_back_the_visible_blocks_from_pixels() {
    let state = GameState::new(20261222, (32, 32), (16.0, 16.0));
    let obs = state.observation();
    let frame = render_observation(&obs);
    let decoded = decode_blocks(&frame, player_block(&obs), obs.view_radius);
    let mut expected: Vec<(i32, i32, BlockId)> = obs.visible_blocks.iter().map(|b| (b.x, b.z, b.block)).collect();
    expected.sort();
    let mut got = decoded.clone();
    got.sort();
    assert_eq!(got, expected);
}

#[test]
fn player_centre_tile_and_visible_mob_tile_are_drawn() {
    let mut state = GameState::new(20261222, (32, 32), (16.0, 16.0));
    let (px, pz) = player_block(&state.observation());
    state.mobs.push(HostileMob { id: 999, kind: "zombie".into(), x: px + 1, z: pz, hp: HOSTILE_MOB_HP, max_hp: HOSTILE_MOB_HP });
    let obs = state.observation();
    assert!(obs.visible_mobs.iter().any(|m| m.id == 999));
    let frame = render_observation(&obs);
    let mid = (frame.width / TILE_PX) / 2;
    assert_eq!(frame.pixel(mid * TILE_PX + TILE_PX / 2, mid * TILE_PX + TILE_PX / 2), PLAYER_RGB);
    assert_eq!(frame.pixel((mid + 1) * TILE_PX + TILE_PX / 2, mid * TILE_PX + TILE_PX / 2), MOB_RGB);
}

#[test]
fn the_frame_does_not_read_the_oracle() {
    // Same observation -> same frame even after the oracle block map is mutated.
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    let obs = state.observation();
    let before = render_observation(&obs);
    state.blocks.clear();
    let after = render_observation(&obs);
    assert_eq!(before, after);
    // A fresh observation after clearing differs (it is built from the block map the agent sees).
    assert_ne!(render_observation(&state.observation()), before);
}

#[test]
fn empty_frame_is_background_only_except_the_player() {
    let obs = sandbox_game::GameObservation {
        profile: "minecraft_like".into(),
        tick: 0,
        player: sandbox_game::PlayerView { x: 0.5, z: 0.5, health: 20.0, alive: true },
        equipped: None,
        inventory: vec![],
        visible_blocks: vec![],
        visible_mobs: vec![],
        view_radius: 1,
    };
    let frame = render_observation(&obs);
    assert_eq!(frame.width, 3 * TILE_PX);
    let mid = (frame.width / TILE_PX) / 2;
    assert_eq!(frame.pixel(mid * TILE_PX, mid * TILE_PX), PLAYER_RGB);
    assert_eq!(frame.pixel(0, 0), BACKGROUND_RGB);
    assert_eq!(decode_blocks(&frame, (0, 0), 1), vec![]);
    let _: GameFrame = frame;
}
