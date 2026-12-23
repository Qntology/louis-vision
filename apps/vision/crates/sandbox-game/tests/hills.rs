use sandbox_game::fps::{crosshair, render, Hit, Light, Pose};
use sandbox_game::GameState;

#[test]
fn slopes_can_be_walked_and_are_really_there() {
    let mut g = GameState::new(9, (48, 48), (24.0, 24.0));
    g.raise_hills(4);
    let mut levels = std::collections::BTreeSet::new();
    for x in 0..47 {
        for z in 0..47 {
            levels.insert(g.height_at(x, z));
            assert!((g.height_at(x, z) - g.height_at(x + 1, z)).abs() <= 1);
            assert!((g.height_at(x, z) - g.height_at(x, z + 1)).abs() <= 1);
        }
    }
    assert!(levels.len() >= 3, "{levels:?}");
}

#[test]
fn hills_of_height_zero_change_no_pixel() {
    let flat = GameState::new(9, (32, 32), (16.0, 16.0));
    let mut zero = flat.clone();
    zero.raise_hills(0);
    let pose = Pose { x: 16.5, z: 16.5, yaw: 0.7, pitch: -0.3 };
    let light = Light { seed: 1, min_level: 0.5, noise: 20 };
    assert_eq!(render(&flat, &pose, &light, 3), render(&zero, &pose, &light, 3));
}

#[test]
fn a_hill_hides_what_is_behind_it() {
    let mut g = GameState::new(9, (32, 32), (4.0, 16.0));
    g.blocks.clear();
    g.mobs.clear();
    g.blocks.insert((12, 16), sandbox_game::BlockId::Log);
    let pose = Pose::aim(4.5, 16.5, (12.5, 0.5, 16.5));
    assert_eq!(crosshair(&g, &pose), Some(Hit::Block(12, 16)));
    for z in 0..32 {
        g.heights.insert((8, z), 2);
    }
    assert_eq!(crosshair(&g, &pose), Some(Hit::Ground(8, 16)));
}
