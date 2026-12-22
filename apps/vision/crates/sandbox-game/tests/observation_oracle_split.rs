//! The agent-visible observation and the scoring oracle are separate types.

use sandbox_game::observation::ORACLE_ONLY_FIELDS;
use sandbox_game::{GameState, VIEW_RADIUS_BLOCKS};

#[test]
fn observation_json_has_no_oracle_only_field() {
    let state = GameState::new(20261222, (32, 32), (16.0, 16.0));
    let obs = serde_json::to_value(state.observation()).unwrap();
    let obj = obs.as_object().unwrap();
    for field in ORACLE_ONLY_FIELDS {
        assert!(!obj.contains_key(field), "observation leaked oracle field '{field}'");
    }
    assert_eq!(obj["profile"], "minecraft_like");
    assert_eq!(obj["view_radius"], VIEW_RADIUS_BLOCKS);
    // The oracle does carry the scoring state.
    let oracle = serde_json::to_value(state.oracle_snapshot()).unwrap();
    assert!(oracle.get("milestones").is_some());
    assert!(oracle.get("blocks").is_some());
    assert!(oracle.get("events").is_some());
    assert!(oracle.get("state_hash").is_some());
}

#[test]
fn observation_only_shows_blocks_inside_the_view_radius() {
    let state = GameState::new(20261222, (32, 32), (16.0, 16.0));
    let obs = state.observation();
    let oracle = state.oracle_snapshot();
    assert!(!obs.visible_blocks.is_empty());
    assert!(obs.visible_blocks.len() < oracle.blocks.len(), "some blocks must stay out of the view");
    for b in &obs.visible_blocks {
        assert!(b.distance_m <= obs.view_radius as f32, "visible block at {:.2} m exceeds the view radius", b.distance_m);
        assert_eq!(state.block_at(b.x, b.z), Some(b.block));
    }
    assert!(obs.visible_blocks.windows(2).all(|w| w[0].distance_m <= w[1].distance_m), "visible blocks are sorted by distance");
}

#[test]
fn observation_does_not_reveal_the_milestone_or_event_state() {
    let mut state = GameState::new(20261222, (32, 32), (16.0, 16.0));
    sandbox_game::baseline::run_supported_ladder(&mut state).unwrap();
    let obs_json = serde_json::to_string(&state.observation()).unwrap();
    for needle in ["milestones", "reached", "state_hash", "command_used", "smelted"] {
        assert!(!obs_json.contains(needle), "observation JSON must not contain '{needle}'");
    }
    assert!(!state.observation().inventory.is_empty());
    assert_eq!(state.milestones.reached_count, 13);
}

#[test]
fn observation_is_read_only_and_does_not_change_the_state_hash() {
    let state = GameState::new(7, (32, 32), (16.0, 16.0));
    let before = state.oracle_snapshot().state_hash;
    let _ = state.observation();
    let _ = serde_json::to_string(&state.observation()).unwrap();
    assert_eq!(before, state.oracle_snapshot().state_hash);
}
