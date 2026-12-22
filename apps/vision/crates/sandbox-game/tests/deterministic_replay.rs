//! Same profile + seed + action sequence must replay bit-identically.

use sandbox_game::baseline::run_supported_ladder;
use sandbox_game::{GameState, LADDER_LEN};

#[test]
fn same_seed_same_actions_same_oracle_snapshot_and_hash() {
    let mut a = GameState::new(20261222, (32, 32), (16.0, 16.0));
    let mut b = GameState::new(20261222, (32, 32), (16.0, 16.0));
    let ra = run_supported_ladder(&mut a).expect("ladder on a");
    let rb = run_supported_ladder(&mut b).expect("ladder on b");

    assert_eq!(ra.state_hash, rb.state_hash);
    assert_eq!(a.events, b.events, "event stream must be identical");
    assert_eq!(a.oracle_snapshot(), b.oracle_snapshot());
    assert_eq!(a.oracle_snapshot().state_hash, ra.state_hash);
    assert!(a.oracle_snapshot().verify_hash());

    // The same action sequence is deterministic across serialization round-trips.
    let json = serde_json::to_string(&a.oracle_snapshot()).unwrap();
    let back: sandbox_game::GameOracleSnapshot = serde_json::from_str(&json).unwrap();
    assert_eq!(back, a.oracle_snapshot());
}

#[test]
fn different_seed_gives_a_different_world_and_state_hash() {
    let a = GameState::new(1, (32, 32), (16.0, 16.0));
    let b = GameState::new(2, (32, 32), (16.0, 16.0));
    assert_ne!(a.blocks, b.blocks);
    assert_ne!(a.oracle_snapshot().state_hash, b.oracle_snapshot().state_hash);
}

#[test]
fn tampering_with_the_oracle_breaks_its_hash() {
    let state = GameState::new(7, (32, 32), (16.0, 16.0));
    let mut snap = state.oracle_snapshot();
    assert!(snap.verify_hash());
    snap.tick += 1;
    assert!(!snap.verify_hash());
}

#[test]
fn ladder_is_ordered_and_only_the_supported_eight_pay() {
    let mut state = GameState::new(20261222, (32, 32), (16.0, 16.0));
    let report = run_supported_ladder(&mut state).unwrap();
    assert_eq!(report.milestones.rungs.len(), LADDER_LEN);
    assert_eq!(report.milestones.reached_count, 8);
    assert_eq!(report.milestones.reached_ids().len(), 8);
    assert!((report.milestones.score_pct - 8.0 * 100.0 / 13.0).abs() < 1e-9);
    assert_eq!(report.milestones.next, Some(sandbox_game::MilestoneId::KillHostileMob));
    // The five unsupported rungs must never claim success.
    for rung in report.milestones.rungs.iter().skip(8) {
        assert!(!rung.supported);
        assert!(!rung.reached);
        assert!(rung.reached_tick.is_none());
    }
    // The ladder is ordered: reached ticks never decrease.
    let ticks: Vec<u64> = report.milestones.rungs.iter().filter_map(|r| r.reached_tick).collect();
    assert!(ticks.windows(2).all(|w| w[0] <= w[1]), "reached ticks must be ordered: {ticks:?}");
}
