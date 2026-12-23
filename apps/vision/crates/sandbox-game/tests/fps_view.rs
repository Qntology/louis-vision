use std::collections::BTreeMap;

use sandbox_game::fps::{crosshair, far_blocks, read_view, render, Hit, Light, Pose, Seen, HEIGHT, WIDTH};
use sandbox_game::GameState;

const LIGHT: Light = Light { seed: 5, min_level: 0.5, noise: 20 };

fn look_around(g: &GameState, x: f32, z: f32, from: u64) -> Vec<(sandbox_game::GameFrame, Pose)> {
    (0..4)
        .map(|i| {
            let pose = Pose { x, z, yaw: i as f32 * std::f32::consts::FRAC_PI_2, pitch: -0.45 };
            (render(g, &pose, &LIGHT, from + i), pose)
        })
        .collect()
}

#[test]
fn the_crosshair_hits_what_it_is_aimed_at() {
    let g = GameState::new(7, (32, 32), (16.0, 16.0));
    let mut aimed = 0;
    for (&(x, z), _) in g.blocks.iter() {
        let (dx, dz) = (x as f32 + 0.5 - 16.5, z as f32 + 0.5 - 16.5);
        if dx * dx + dz * dz <= 16.0 {
            let pose = Pose::aim(16.5, 16.5, (x as f32 + 0.5, 1.0, z as f32 + 0.5));
            assert_eq!(crosshair(&g, &pose), Some(Hit::Block(x, z)));
            aimed += 1;
        }
    }
    assert!(aimed > 0);
}

#[test]
fn frames_are_deterministic_and_change_with_the_light() {
    let g = GameState::new(7, (32, 32), (16.0, 16.0));
    let pose = Pose { x: 16.5, z: 16.5, yaw: 0.3, pitch: -0.4 };
    let a = render(&g, &pose, &LIGHT, 1);
    assert_eq!((a.width, a.height, a.rgb.len()), (WIDTH, HEIGHT, (WIDTH * HEIGHT * 3) as usize));
    assert_eq!(a, render(&g, &pose, &LIGHT, 1));
    assert_ne!(a, render(&g, &pose, &LIGHT, 2));
}

#[test]
fn nearby_blocks_are_read_from_pixels() {
    let (mut right, mut wrong, mut total) = (0, Vec::new(), 0);
    for seed in 0..12 {
        let g = GameState::new(seed, (32, 32), (16.0, 16.0));
        let mobs: BTreeMap<_, _> = g.mobs.iter().map(|m| ((m.x, m.z), ())).collect();
        for (cell, seen) in read_view(&look_around(&g, 16.5, 16.5, seed * 4), 6.0) {
            let truth = if mobs.contains_key(&cell) { Some(Seen::Mob) } else { g.blocks.get(&cell).map(|b| Seen::Block(*b)) };
            let (dx, dz) = (cell.0 as f32 - 16.0, cell.1 as f32 - 16.0);
            if dx * dx + dz * dz > 36.0 || cell == (16, 16) {
                continue;
            }
            total += 1;
            if seen == truth { right += 1 } else { wrong.push((seed, cell, truth, seen)) }
        }
    }
    println!("{right}/{total} columns right; wrong: {:?}", &wrong[..wrong.len().min(12)]);
    assert!(total > 1000);
    assert!(right as f32 / total as f32 > 0.98, "{right}/{total}");
}

#[test]
fn far_blocks_are_good_hints() {
    let (mut hit, mut near, mut told, mut there) = (0, 0, 0, 0);
    let mut kinds = BTreeMap::new();
    for seed in 0..12 {
        let g = GameState::new(seed, (96, 96), (48.0, 48.0));
        let hints = far_blocks(&look_around(&g, 48.5, 48.5, seed * 4), 8.0, 18.0);
        there += g.blocks.keys().filter(|(x, z)| (8.0..18.0).contains(&((*x as f32 - 48.0).hypot(*z as f32 - 48.0)))).count();
        for ((x, z), block) in hints {
            told += 1;
            hit += usize::from(g.blocks.get(&(x, z)) == Some(&block));
            let close = (-1..=1).any(|dx| (-1..=1).any(|dz| g.blocks.get(&(x + dx, z + dz)) == Some(&block)));
            near += usize::from(close);
            let kind = kinds.entry(block).or_insert((0, 0));
            kind.0 += 1;
            kind.1 += usize::from(close);
        }
    }
    println!("{kinds:?}");
    println!("far: {told} hints for {there} blocks, {hit} exact, {near} within one column");
    assert!(told > 30);
    assert!(near as f32 / told as f32 > 0.6, "{near}/{told}");
}
