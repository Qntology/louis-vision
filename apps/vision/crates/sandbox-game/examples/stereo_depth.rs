//! Error of the measured depth against the true one, by distance, noise and baseline.

use lv_spatial::frame::Rgb;
use lv_spatial::stereo::{sgbm, SgbmCfg, StereoRig};
use sandbox_game::fps::{render_from, true_depth, Light, Pose};
use sandbox_game::GameState;

fn main() {
    for (noise, base, per_l2, block) in [(20, 0.4, 8, 1), (0, 0.4, 8, 1), (20, 0.8, 8, 1), (20, 0.4, 8, 2), (20, 0.8, 8, 2), (20, 0.8, 4, 1), (20, 0.8, 8, 3)] {
        let (mut n, mut valid) = (0u32, 0u32);
        let mut errors: [Vec<f32>; 3] = Default::default();
        let mut grid = (0, 0);
        for seed in 1..7 {
            let mut g = GameState::new(seed, (48, 48), (24.0, 24.0));
            g.raise_hills(2);
            let light = Light { seed, min_level: 0.5, noise };
            let pose = Pose { x: 24.5, z: 24.5, yaw: seed as f32, pitch: -0.45 };
            let pic = |aside: f32, i: u64| {
                let f = render_from(&g, &pose, aside, &light, i);
                Rgb::new(f.width, f.height, f.rgb)
            };
            let cfg = SgbmCfg { min_depth_m: 0.6, max_depth_m: 11.0, min_texture: 0.5, max_rel_sigma: 0.5, per_l2, block, ..SgbmCfg::default() };
            let rig = StereoRig { focal_px: 134.3, baseline_m: base, subpixel_px: 0.25 };
            let depth = sgbm(&pic(0.0, 1), &pic(base, 2), &rig, &cfg, None).expect("pair").depth;
            grid = (depth.width, depth.height);
            let (sx, sy) = (320.0 / depth.width as f32, 240.0 / depth.height as f32);
            for y in (0..depth.height).step_by(3) {
                for x in (0..depth.width).step_by(3) {
                    let Some(real) = true_depth(&g, &pose, (x as f32 + 0.5) * sx, (y as f32 + 0.5) * sy).filter(|d| *d < 9.0) else { continue };
                    n += 1;
                    let z = depth.at(x, y);
                    if z.is_finite() {
                        valid += 1;
                        errors[(real / 3.0) as usize].push((z - real).abs());
                    }
                }
            }
        }
        print!("noise {noise:2} baseline {base} per_l2 {per_l2} block {block} grid {grid:?}: measured {:.0}%, median error", 100.0 * valid as f32 / n as f32);
        for (i, e) in errors.iter_mut().enumerate() {
            e.sort_by(f32::total_cmp);
            let bad = e.iter().filter(|v| **v > 0.5).count() as f32 / e.len().max(1) as f32;
            print!("  {}-{} m {:.2} m (over 0.5 m: {:.0}%)", i * 3, i * 3 + 3, e.get(e.len() / 2).unwrap_or(&9.9), bad * 100.0);
        }
        println!();
    }
}
