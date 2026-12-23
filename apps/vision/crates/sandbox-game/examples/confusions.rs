//! What each way of seeing gets wrong per look around on hills: claims by truth and kind.

use std::collections::BTreeMap;

use sandbox_game::fps::{read_view, render, render_from, Light, Pose, Seen};
use sandbox_game::stereo_view::{read_stereo, StereoReader, BASELINE_M};
use sandbox_game::GameState;

fn main() {
    let looks = 40u64;
    let mut wrong: [BTreeMap<String, u32>; 2] = Default::default();
    let (mut level_ok, mut level_n) = (0u32, 0u32);
    for seed in 1..=looks {
        let mut g = GameState::new(seed, (48, 48), (24.0, 24.0));
        g.raise_hills(3);
        let light = Light { seed, min_level: 0.5, noise: 8 };
        let shots: Vec<_> = (0..4)
            .map(|i| {
                let p = Pose { x: 24.5, z: 24.5, yaw: i as f32 * std::f32::consts::FRAC_PI_2, pitch: -0.45 };
                (render(&g, &p, &light, i), p)
            })
            .collect();
        let pairs: Vec<_> = shots.iter().enumerate().map(|(i, (f, p))| (f.clone(), render_from(&g, p, BASELINE_M, &light, 9 + i as u64), *p)).collect();
        let stereo = read_stereo(&pairs, 8.0, StereoReader::default()).expect("stereo");
        for c in &stereo {
            level_n += 1;
            level_ok += u32::from(c.level == g.height_at(c.cell.0, c.cell.1) - g.height_at(24, 24));
        }
        for (k, read) in [read_view(&shots, 8.0), stereo.into_iter().map(|c| (c.cell, c.seen)).collect()].into_iter().enumerate() {
            for (cell, seen) in read {
                let truth = if g.mobs.iter().any(|m| (m.x, m.z) == cell) { Some(Seen::Mob) } else { g.block_at(cell.0, cell.1).map(Seen::Block) };
                if seen != truth && (cell.0 as f32 - 24.0).hypot(cell.1 as f32 - 24.0) <= 8.0 {
                    let far = if (cell.0 as f32 - 24.0).hypot(cell.1 as f32 - 24.0) <= 4.0 { "near" } else { "far " };
                    *wrong[k].entry(format!("{far} saw {seen:?} was {truth:?}")).or_default() += 1;
                }
            }
        }
    }
    println!("sgbm ground level right: {level_ok}/{level_n}");
    for (name, table) in ["flat rule", "sgbm"].iter().zip(&wrong) {
        let mut rows: Vec<_> = table.iter().collect();
        rows.sort_by_key(|r| std::cmp::Reverse(*r.1));
        println!("{name}: {:.1} mistakes per look", table.values().sum::<u32>() as f32 / looks as f32);
        rows.iter().take(9).for_each(|(what, n)| println!("   {:.2}  {what}", **n as f32 / looks as f32));
    }
}
