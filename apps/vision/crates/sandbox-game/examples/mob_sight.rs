//! How often a mob at a given distance is seen on hills, by each way of seeing.

use sandbox_game::fps::{read_view, render, render_from, Light, Pose, Seen};
use sandbox_game::stereo_view::{read_stereo, spot_mobs, StereoReader, BASELINE_M};
use sandbox_game::{GameState, HostileMob};

fn main() {
    for hills in [3] {
        for distance in 1..=8 {
            let (mut n, mut exact, mut near) = (0, [0; 2], [0; 2]);
            let (mut spot, mut beside, mut extra) = (0, 0, 0);
            for seed in 1..=20u64 {
                let mut g = GameState::new(seed, (48, 48), (24.0, 24.0));
                g.raise_hills(hills);
                let a = seed as f32 * 0.7;
                let cell = ((24.5 + distance as f32 * a.cos()).floor() as i32, (24.5 + distance as f32 * a.sin()).floor() as i32);
                g.blocks.remove(&cell);
                g.mobs = vec![HostileMob { id: 1, kind: "zombie".into(), x: cell.0, z: cell.1, hp: 4, max_hp: 4 }];
                let light = Light { seed, min_level: 0.5, noise: 8 };
                let shots: Vec<_> = (0..4)
                    .map(|i| {
                        let p = Pose { x: 24.5, z: 24.5, yaw: i as f32 * std::f32::consts::FRAC_PI_2, pitch: -0.45 };
                        (render(&g, &p, &light, i), p)
                    })
                    .collect();
                let pairs: Vec<_> = shots.iter().enumerate().map(|(i, (f, p))| (f.clone(), render_from(&g, p, BASELINE_M, &light, 9 + i as u64), *p)).collect();
                n += 1;
                let found: Vec<_> = spot_mobs(&shots, 8.0).into_iter().map(|m| m.0).collect();
                spot += u32::from(found.contains(&cell));
                beside += u32::from(found.iter().any(|m| (m.0 - cell.0).abs() <= 1 && (m.1 - cell.1).abs() <= 1));
                extra += (found.len() as u32).saturating_sub(1);
                for (k, read) in [read_view(&shots, 8.0), read_stereo(&pairs, 8.0, StereoReader::default()).expect("stereo").into_iter().map(|c| (c.cell, c.seen)).collect()].into_iter().enumerate() {
                    let mobs: Vec<_> = read.into_iter().filter(|r| r.1 == Some(Seen::Mob)).map(|r| r.0).collect();
                    exact[k] += u32::from(mobs.contains(&cell));
                    near[k] += u32::from(mobs.iter().any(|m| (m.0 - cell.0).abs() <= 1 && (m.1 - cell.1).abs() <= 1));
                }
            }
            println!("hills {hills} mob at {distance} m: flat rule {}/{n} exact {} near | sgbm {}/{n} exact {} near | by height {spot}/{n} exact {beside} near {extra} extra", exact[0], near[0], exact[1], near[1]);
        }
    }
}
