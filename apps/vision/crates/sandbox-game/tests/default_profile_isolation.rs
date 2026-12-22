//! The game layer is an isolated overlay: it must never mutate the default sandbox-world.

use sandbox_game::baseline::run_supported_ladder;
use sandbox_game::{GameProfile, GameState};
use sandbox_world::world::WorldConfig;
use sandbox_world::World;

#[test]
fn default_profile_is_the_default() {
    assert_eq!(GameProfile::default(), GameProfile::Default);
    assert_eq!(GameProfile::default().id(), "default");
}

#[test]
fn game_state_builds_from_the_world_without_changing_it() {
    let world = World::new(WorldConfig { seed: 7, ..WorldConfig::default() }).expect("world");
    let before = world.snapshot();
    let mut game = GameState::from_world(&world, 7);
    assert_eq!(game.dims, ((world.terrain.w / 2) as i32, (world.terrain.d / 2) as i32));
    assert_eq!(game.spawn, (world.agent.x, world.agent.z));
    assert_eq!(world.snapshot(), before, "building the game state must not mutate the default world");

    run_supported_ladder(&mut game).expect("ladder");
    assert_eq!(game.milestones.reached_count, 13);
    assert_eq!(world.snapshot(), before, "running game actions must not mutate the default world");
}

#[test]
fn the_game_world_is_seeded_from_the_world_seed() {
    let a = GameState::from_world(&World::new(WorldConfig { seed: 11, ..WorldConfig::default() }).unwrap(), 11);
    let b = GameState::from_world(&World::new(WorldConfig { seed: 11, ..WorldConfig::default() }).unwrap(), 11);
    let c = GameState::from_world(&World::new(WorldConfig { seed: 12, ..WorldConfig::default() }).unwrap(), 12);
    assert_eq!(a.blocks, b.blocks);
    assert_ne!(a.blocks, c.blocks);
}

#[test]
fn water_columns_are_not_used_for_resource_blocks() {
    use sandbox_world::Ground;
    let world = World::new(WorldConfig { seed: 7, ..WorldConfig::default() }).unwrap();
    let game = GameState::from_world(&world, 7);
    for (x, z) in game.blocks.keys() {
        let cx = (*x * 2) as usize;
        let cz = (*z * 2) as usize;
        assert_ne!(world.terrain.ground_at(cx, cz), Ground::Water, "block on a water column at ({x},{z})");
    }
}
