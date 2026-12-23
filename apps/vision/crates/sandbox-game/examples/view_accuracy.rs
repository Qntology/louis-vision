//! How well each way of seeing names the blocks around the player, by hill height.
//!   cargo run --release -p sandbox-game --example view_accuracy -- FROM COUNT

use sandbox_game::fps::{crosshair, read_view, render, render_from, Hit, Light, Pose, Seen};
use sandbox_game::stereo_view::{read_stereo, steady, StereoReader, BASELINE_M};
use sandbox_game::GameState;

/// Pictures averaged per view.
const SHOTS: u64 = 6;

fn main() {
    let args: Vec<u64> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    for hills in [0, 2, 4] {
        let mut table = vec![("flat-ground rule".to_string(), [0u32; 3])]; // right, claimed, visible
        let mut ways = Vec::new();
        for block in [1, 2] {
            for margin in [0.0, 150.0, 400.0, 800.0] {
                for min_pixels in [8, 25] {
                    ways.push(StereoReader { min_pixels, margin, block });
                    table.push((format!("sgbm b{block} m{margin} n{min_pixels}"), [0; 3]));
                }
            }
        }
        for seed in args[0]..args[0] + args[1] {
            let mut g = GameState::new(seed, (48, 48), (24.0, 24.0));
            g.raise_hills(hills);
            let light = Light { seed, min_level: 0.5, noise: 20 };
            let (x, z) = (24.5, 24.5);
            let poses: Vec<Pose> = (0..4).map(|i| Pose { x, z, yaw: i as f32 * std::f32::consts::FRAC_PI_2, pitch: -0.45 }).collect();
            let mono: Vec<_> = poses.iter().enumerate().map(|(i, p)| (steady(&(0..SHOTS).map(|k| render(&g, p, &light, i as u64 + 100 * k)).collect::<Vec<_>>(), p), *p)).collect();
            let pairs: Vec<_> = poses
                .iter()
                .enumerate()
                .map(|(i, p)| (mono[i].0.clone(), steady(&(0..SHOTS).map(|k| render_from(&g, p, BASELINE_M, &light, 10 + i as u64 + 100 * k)).collect::<Vec<_>>(), p), *p))
                .collect();
            let near = |c: (i32, i32)| c != (24, 24) && (c.0 as f32 + 0.5 - x).hypot(c.1 as f32 + 0.5 - z) <= 8.0;
            // Only blocks with some part in view can be asked for.
            let level = |c: (i32, i32)| (g.height_at(c.0, c.1) - g.height_at(24, 24)) as f32;
            let visible = g
                .blocks
                .keys()
                .filter(|c| near(**c))
                .filter(|c| [0.15, 0.5, 0.85, 0.98].iter().any(|y| crosshair(&g, &Pose::aim(x, z, (c.0 as f32 + 0.5, level(**c) + y, c.1 as f32 + 0.5))) == Some(Hit::Block(c.0, c.1))))
                .count() as u32;
            let mut reads = vec![read_view(&mono, 8.0)];
            reads.extend(ways.iter().map(|w| read_stereo(&pairs, 8.0, *w).expect("stereo").into_iter().map(|c| (c.cell, c.seen)).collect()));
            for (row, read) in table.iter_mut().zip(reads) {
                for (cell, seen) in read {
                    if let (true, Some(Seen::Block(b))) = (near(cell), seen) {
                        row.1[1] += 1;
                        row.1[0] += u32::from(g.blocks.get(&cell) == Some(&b));
                    }
                }
                row.1[2] += visible;
            }
        }
        for (name, [right, claimed, visible]) in table {
            let (p, r) = (right as f32 / claimed.max(1) as f32, right as f32 / visible.max(1) as f32);
            println!("hills {hills}  {name:18} precision {:.1}%  recall {:.1}%  F1 {:.1}%  ({right}/{claimed}, {visible} visible)", p * 100.0, r * 100.0, 200.0 * p * r / (p + r).max(1e-6));
        }
    }
}
