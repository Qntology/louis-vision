use sandbox_game::observer::{run_observation_ladder, Stop};
use sandbox_game::GameState;

fn game(seed: u64) -> GameState {
    GameState::new(seed, (32, 32), (16.0, 16.0))
}

#[test]
fn it_never_moves_further_than_it_can_see() {
    use sandbox_game::GameEvent;
    let mut g = game(7);
    let mut at = (g.player.x, g.player.z);
    run_observation_ladder(&mut g, 2000);
    for record in &g.events {
        if let GameEvent::PlayerMoved { x, z } = record.event {
            let d = ((x - at.0).powi(2) + (z - at.1).powi(2)).sqrt();
            assert!(d <= g.observation().view_radius as f32 + 0.5, "jumped {d} m");
            at = (x, z);
        }
    }
}

#[test]
fn the_budget_is_a_hard_limit() {
    let mut g = game(7);
    let report = run_observation_ladder(&mut g, 10);
    assert_eq!(report.stop, Some(Stop::Budget));
    assert!(report.actions <= 10);
}

#[test]
fn the_same_seed_gives_the_same_run() {
    let (mut a, mut b) = (game(11), game(11));
    run_observation_ladder(&mut a, 2000);
    run_observation_ladder(&mut b, 2000);
    assert_eq!(a.oracle_snapshot().state_hash, b.oracle_snapshot().state_hash);
}
