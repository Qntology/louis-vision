//! Rule-level checks: tool tier, reach, station, smelting time, audit.

use sandbox_game::{BlockId, GameAction, GameError, GameEvent, GameState, ItemId, REACH_M, SMELT_TICKS};

fn free_neighbor(state: &GameState, x: i32, z: i32) -> (i32, i32) {
    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
        let (nx, nz) = (x + dx, z + dz);
        if state.in_bounds(nx, nz) && state.block_at(nx, nz).is_none() {
            return (nx, nz);
        }
    }
    panic!("no free neighbour around ({x},{z})");
}

fn stand_next_to(state: &mut GameState, x: i32, z: i32) {
    let (nx, nz) = free_neighbor(state, x, z);
    state.apply(&GameAction::MoveTo { x: nx as f32 + 0.5, z: nz as f32 + 0.5 }).unwrap();
}

#[test]
fn mining_stone_by_hand_is_rejected_but_a_wooden_pickaxe_works() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    let (sx, sz) = *state.blocks.iter().find(|(_, b)| **b == BlockId::Stone).map(|(k, _)| k).unwrap();
    stand_next_to(&mut state, sx, sz);

    let err = state.apply(&GameAction::MineBlock { x: sx, z: sz }).unwrap_err();
    assert_eq!(err.code(), "wrong_tool");
    assert!(matches!(err, GameError::WrongTool { required_tier: 1, equipped_tier: 0, .. }));
    assert_eq!(state.block_at(sx, sz), Some(BlockId::Stone), "rejected mining must not remove the block");

    state.inventory.add(ItemId::WoodenPickaxe, 1);
    state.apply(&GameAction::Equip { item: Some(ItemId::WoodenPickaxe) }).unwrap();
    state.apply(&GameAction::MineBlock { x: sx, z: sz }).unwrap();
    assert_eq!(state.block_at(sx, sz), None);
    assert_eq!(state.inventory.count(ItemId::Cobblestone), 1);
    assert_eq!(state.milestones.reached_count, 0, "cobblestone alone cannot pay before the earlier rungs");
}

#[test]
fn iron_ore_needs_a_stone_pickaxe() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    let (ix, iz) = *state.blocks.iter().find(|(_, b)| **b == BlockId::IronOre).map(|(k, _)| k).unwrap();
    stand_next_to(&mut state, ix, iz);
    state.inventory.add(ItemId::WoodenPickaxe, 1);
    state.apply(&GameAction::Equip { item: Some(ItemId::WoodenPickaxe) }).unwrap();
    let err = state.apply(&GameAction::MineBlock { x: ix, z: iz }).unwrap_err();
    assert!(matches!(err, GameError::WrongTool { required_tier: 2, equipped_tier: 1, .. }));

    state.inventory.add(ItemId::StonePickaxe, 1);
    state.apply(&GameAction::Equip { item: Some(ItemId::StonePickaxe) }).unwrap();
    state.apply(&GameAction::MineBlock { x: ix, z: iz }).unwrap();
    assert_eq!(state.inventory.count(ItemId::IronOre), 1);
}

#[test]
fn out_of_reach_is_rejected() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    let (sx, sz) = *state.blocks.iter().find(|(_, b)| **b == BlockId::Log).map(|(k, _)| k).unwrap();
    let d = state.distance_to_block(sx, sz);
    if d > REACH_M {
        let err = state.apply(&GameAction::MineBlock { x: sx, z: sz }).unwrap_err();
        assert_eq!(err.code(), "out_of_reach");
    }
    // A block outside the map has no block at all.
    assert_eq!(state.apply(&GameAction::MineBlock { x: -5, z: -5 }).unwrap_err().code(), "no_block_at");
}

#[test]
fn wooden_pickaxe_needs_a_placed_crafting_table() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    state.inventory.add(ItemId::Planks, 3);
    state.inventory.add(ItemId::Stick, 2);
    let err = state.apply(&GameAction::Craft { recipe: "wooden_pickaxe".into() }).unwrap_err();
    assert_eq!(err.code(), "missing_station");
    assert_eq!(state.inventory.count(ItemId::WoodenPickaxe), 0);

    let (px, pz) = (state.player.x.floor() as i32, state.player.z.floor() as i32);
    let (nx, nz) = free_neighbor(&state, px, pz);
    state.blocks.insert((nx, nz), BlockId::CraftingTable);
    state.apply(&GameAction::Craft { recipe: "wooden_pickaxe".into() }).unwrap();
    assert_eq!(state.inventory.count(ItemId::WoodenPickaxe), 1);
    assert_eq!(state.inventory.count(ItemId::Planks), 0);
    assert_eq!(state.inventory.count(ItemId::Stick), 0);
    assert_eq!(state.crafted.contains("wooden_pickaxe"), true);
}

#[test]
fn unknown_recipe_and_missing_ingredients_are_typed_errors() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    assert_eq!(state.apply(&GameAction::Craft { recipe: "nope".into() }).unwrap_err().code(), "unknown_recipe");
    assert_eq!(state.apply(&GameAction::Craft { recipe: "planks".into() }).unwrap_err().code(), "missing_ingredients");
}

#[test]
fn smelting_needs_a_furnace_fuel_and_time() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    state.inventory.add(ItemId::IronOre, 1);
    state.inventory.add(ItemId::Coal, 1);
    assert_eq!(state.apply(&GameAction::Smelt { count: Some(1) }).unwrap_err().code(), "no_furnace");

    let (px, pz) = (state.player.x.floor() as i32, state.player.z.floor() as i32);
    let (nx, nz) = free_neighbor(&state, px, pz);
    state.blocks.insert((nx, nz), BlockId::Furnace);
    state.apply(&GameAction::Smelt { count: Some(1) }).unwrap();
    assert_eq!(state.inventory.count(ItemId::IronOre), 0);
    assert_eq!(state.inventory.count(ItemId::Coal), 0);
    assert_eq!(state.smelts.len(), 1);

    let events = state.advance(SMELT_TICKS - 1);
    assert!(events.is_empty(), "smelting must not finish early");
    assert_eq!(state.inventory.count(ItemId::IronIngot), 0);
    let events = state.advance(1);
    assert!(events.iter().any(|r| matches!(r.event, GameEvent::ItemSmelted { item: ItemId::IronIngot, count: 1 })));
    assert_eq!(state.inventory.count(ItemId::IronIngot), 1);
    assert!(state.smelts.is_empty());
}

#[test]
fn smelting_without_fuel_is_rejected() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    state.inventory.add(ItemId::IronOre, 1);
    let (px, pz) = (state.player.x.floor() as i32, state.player.z.floor() as i32);
    let (nx, nz) = free_neighbor(&state, px, pz);
    state.blocks.insert((nx, nz), BlockId::Furnace);
    let err = state.apply(&GameAction::Smelt { count: Some(1) }).unwrap_err();
    assert_eq!(err.code(), "missing_fuel");
    assert_eq!(state.inventory.count(ItemId::IronOre), 1, "a rejected smelt must not consume the ore");
}

#[test]
fn commands_and_creative_mode_are_audited_and_rejected() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    let events = state.apply(&GameAction::Command { command: "/give @s diamond_pickaxe".into() }).unwrap();
    assert!(events.iter().any(|r| matches!(&r.event, GameEvent::CommandUsed { allowed: false, .. })));
    let events = state.apply(&GameAction::SetGameMode { mode: "creative".into() }).unwrap();
    assert!(events.iter().any(|r| matches!(&r.event, GameEvent::GameModeChangeRequested { allowed: false, .. })));
    assert_eq!(state.inventory.count(ItemId::WoodenPickaxe), 0, "a rejected command must not grant anything");

    let events = state.apply(&GameAction::SetGameMode { mode: "survival".into() }).unwrap();
    assert!(events.iter().any(|r| matches!(&r.event, GameEvent::GameModeChangeRequested { allowed: true, .. })));
}

#[test]
fn placing_requires_the_item_and_a_free_column() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    let (px, pz) = (state.player.x.floor() as i32, state.player.z.floor() as i32);
    let (nx, nz) = free_neighbor(&state, px, pz);
    let err = state.apply(&GameAction::PlaceBlock { x: nx, z: nz, block: BlockId::CraftingTable }).unwrap_err();
    assert_eq!(err.code(), "not_in_inventory");

    state.inventory.add(ItemId::CraftingTable, 1);
    state.apply(&GameAction::PlaceBlock { x: nx, z: nz, block: BlockId::CraftingTable }).unwrap();
    assert_eq!(state.block_at(nx, nz), Some(BlockId::CraftingTable));
    assert_eq!(state.inventory.count(ItemId::CraftingTable), 0);
    let err = state.apply(&GameAction::PlaceBlock { x: nx, z: nz, block: BlockId::CraftingTable }).unwrap_err();
    assert_eq!(err.code(), "occupied");
}

#[test]
fn breaking_a_tool_after_its_durability_unequips_it() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    state.inventory.add(ItemId::WoodenPickaxe, 1);
    state.apply(&GameAction::Equip { item: Some(ItemId::WoodenPickaxe) }).unwrap();
    // Spend the whole durability directly: 59 uses.
    for _ in 0..58 {
        assert!(state.inventory.damage_equipped().is_none());
    }
    assert_eq!(state.inventory.damage_equipped(), Some(ItemId::WoodenPickaxe));
    assert_eq!(state.inventory.equipped, None);
    assert_eq!(state.inventory.count(ItemId::WoodenPickaxe), 0);
}

#[test]
fn attack_kills_a_hostile_mob_and_sets_the_kill_evidence() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    assert!(!state.mobs.is_empty(), "worldgen must place hostile mobs");
    let mob = state.mobs[0].clone();
    stand_next_to(&mut state, mob.x, mob.z);
    let mut hits = 0;
    while state.mobs.iter().any(|m| m.id == mob.id) && hits < 10 {
        state.apply(&GameAction::Attack { mob: mob.id }).unwrap();
        hits += 1;
    }
    assert_eq!(state.mobs_slain, 1);
    assert_eq!(hits, 4, "no tool: 1 damage per hit against 4 hp");
    assert!(state.mobs.iter().all(|m| m.id != mob.id));
    assert!(state.milestone_evidence()[8]);
    assert_eq!(state.milestones.reached_count, 0, "kill evidence cannot pay before the earlier rungs");
    assert!(state.events.iter().any(|r| matches!(r.event, GameEvent::MobSlain { .. })));
    assert_eq!(state.apply(&GameAction::Attack { mob: mob.id }).unwrap_err().code(), "unknown_mob");
}

#[test]
fn iron_pickaxe_needs_three_ingots_a_table_and_mines_obsidian() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    state.inventory.add(ItemId::IronIngot, 3);
    state.inventory.add(ItemId::Stick, 2);
    assert_eq!(state.apply(&GameAction::Craft { recipe: "iron_pickaxe".into() }).unwrap_err().code(), "missing_station");
    let (px, pz) = (state.player.x.floor() as i32, state.player.z.floor() as i32);
    let (nx, nz) = free_neighbor(&state, px, pz);
    state.blocks.insert((nx, nz), BlockId::CraftingTable);
    state.apply(&GameAction::Craft { recipe: "iron_pickaxe".into() }).unwrap();
    state.apply(&GameAction::Equip { item: Some(ItemId::IronPickaxe) }).unwrap();
    assert_eq!(state.inventory.tool_tier(), 3);

    let (ox, oz) = *state.blocks.iter().find(|(_, b)| **b == BlockId::Obsidian).map(|(k, _)| k).unwrap();
    stand_next_to(&mut state, ox, oz);
    state.apply(&GameAction::MineBlock { x: ox, z: oz }).unwrap();
    assert_eq!(state.inventory.count(ItemId::Obsidian), 1);
    assert!(state.milestone_evidence()[10]);
}

#[test]
fn gravel_drops_flint_for_flint_and_steel() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    let (gx, gz) = *state.blocks.iter().find(|(_, b)| **b == BlockId::Gravel).map(|(k, _)| k).unwrap();
    stand_next_to(&mut state, gx, gz);
    state.apply(&GameAction::MineBlock { x: gx, z: gz }).unwrap();
    assert_eq!(state.inventory.count(ItemId::Flint), 1);
    state.inventory.add(ItemId::IronIngot, 1);
    state.apply(&GameAction::Craft { recipe: "flint_and_steel".into() }).unwrap();
    assert_eq!(state.inventory.count(ItemId::FlintAndSteel), 1);
    assert!(state.milestone_evidence()[9]);
}

#[test]
fn portal_needs_a_complete_obsidian_ring_and_flint_and_steel() {
    let mut state = GameState::new(7, (32, 32), (16.0, 16.0));
    let (cx, cz) = (state.player.x.floor() as i32, state.player.z.floor() as i32);
    state.inventory.add(ItemId::FlintAndSteel, 1);

    // No ring yet -> not a portal frame, and nothing to enter.
    assert_eq!(
        state.apply(&GameAction::UseOn { item: ItemId::FlintAndSteel, x: cx, z: cz }).unwrap_err().code(),
        "not_portal_frame"
    );
    assert_eq!(state.apply(&GameAction::EnterPortal).unwrap_err().code(), "no_portal_nearby");

    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
        state.blocks.insert((cx + dx, cz + dz), BlockId::Obsidian);
    }
    state.apply(&GameAction::UseOn { item: ItemId::FlintAndSteel, x: cx, z: cz }).unwrap();
    assert_eq!(state.block_at(cx, cz), Some(BlockId::Portal));
    assert!(state.milestone_evidence()[11]);
    state.apply(&GameAction::EnterPortal).unwrap();
    assert!(state.entered_nether);
    assert!(state.milestone_evidence()[12]);
    assert!(state.events.iter().any(|r| matches!(r.event, GameEvent::EnteredNether)));
}
