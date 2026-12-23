use sandbox_game::{GameAction, GameError, GameState, PLAYER_MAX_HEALTH};

fn game() -> GameState {
    let mut g = GameState::new(7, (32, 32), (16.0, 16.0));
    g.blocks.clear();
    g.mobs.truncate(1);
    (g.mobs[0].x, g.mobs[0].z) = (24, 16);
    (g.player.x, g.player.z) = (16.5, 16.5);
    g
}

#[test]
fn the_plain_clock_leaves_mobs_and_health_alone() {
    let mut g = game();
    g.advance(500);
    assert_eq!((g.mobs[0].x, g.mobs[0].z, g.player.health), (24, 16, PLAYER_MAX_HEALTH));
}

#[test]
fn a_live_mob_walks_up_and_kills_an_idle_player() {
    let mut g = game();
    g.advance_live(20); // four steps closer, not there yet
    assert!(g.mobs[0].x < 24 && g.player.health == PLAYER_MAX_HEALTH);
    g.advance_live(400);
    assert!(!g.player.alive);
    assert!(g.inventory.counts.is_empty());
}

#[test]
fn a_wall_stops_a_mob() {
    let mut g = game();
    for z in 0..32 {
        g.blocks.insert((20, z), sandbox_game::BlockId::Stone);
    }
    g.advance_live(400);
    assert!(g.mobs[0].x > 20 && g.player.health == PLAYER_MAX_HEALTH);
}

#[test]
fn actions_take_time() {
    let mut g = game();
    g.blocks.insert((17, 16), sandbox_game::BlockId::Stone);
    assert_eq!(g.action_ticks(&GameAction::MoveTo { x: 24.5, z: 16.5 }), 19);
    assert_eq!(g.action_ticks(&GameAction::MineBlock { x: 17, z: 16 }), 20);
}

#[test]
fn walking_away_gets_the_player_out_of_reach() {
    let mut g = game();
    (g.mobs[0].x, g.mobs[0].z) = (17, 16);
    g.apply_live(&GameAction::MoveTo { x: 8.5, z: 16.5 }).unwrap();
    assert_eq!((g.player.x, g.player.z), (8.5, 16.5));
    assert!(g.player.health >= PLAYER_MAX_HEALTH - 3.0, "health {}", g.player.health);
}

#[test]
fn a_refused_move_takes_no_time() {
    let mut g = game();
    g.blocks.insert((18, 16), sandbox_game::BlockId::Stone);
    assert!(g.apply_live(&GameAction::MoveTo { x: 18.5, z: 16.5 }).is_err());
    assert_eq!((g.tick, g.player.x), (0, 16.5));
}

#[test]
fn letting_go_costs_the_time_and_breaks_nothing() {
    let mut g = game();
    g.blocks.insert((17, 16), sandbox_game::BlockId::Log);
    let dig = GameAction::MineBlock { x: 17, z: 16 };
    let refused = g.apply_live_while(&dig, &mut |_, left| left > 10);
    assert!(matches!(refused, Err(GameError::GivenUp)));
    assert_eq!((g.tick, g.block_at(17, 16)), (5, Some(sandbox_game::BlockId::Log)));
    assert!(g.inventory.counts.is_empty());
    // Kept at it, the same action goes through.
    g.apply_live_while(&dig, &mut |_, _| true).unwrap();
    assert_eq!((g.tick, g.block_at(17, 16)), (20, None));
}

#[test]
fn watching_a_blow_changes_nothing_about_it() {
    let (mut plain, mut watched) = (game(), game());
    for g in [&mut plain, &mut watched] {
        (g.mobs[0].x, g.mobs[0].z) = (18, 16);
    }
    let blow = GameAction::Attack { mob: plain.mobs[0].id };
    plain.apply_live(&blow).unwrap();
    let mut left = Vec::new();
    watched.apply_live_watching(&blow, &mut |_, n| left.push(n)).unwrap();
    assert_eq!(left, [5, 4, 3, 2, 1, 0]);
    assert_eq!((plain.tick, plain.player.health, &plain.mobs), (watched.tick, watched.player.health, &watched.mobs));
}
