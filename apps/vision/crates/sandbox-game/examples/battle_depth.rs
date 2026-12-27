//! How far is it open? The learned reader, SGBM stereo from a step aside, and both, on the same looks:
//! `battle_depth MODEL_FOLDER|none SEED PICTURES LIGHT`. One camera only: the second picture is taken after a step to the right.
//! LIGHT 1 changes the colours of both pictures alike and adds noise to each. One line of JSON for every look and baseline.

use lv_spatial::frame::Rgb;
use lv_spatial::stereo::{sgbm, SgbmCfg, StereoRig};
use sandbox_game::battleground::battle_eyes::Learned;
use sandbox_game::battleground::senses::{told_ways, way_at, Senses, WAYS, WAY_M};
use sandbox_game::battleground::view::focal;
use sandbox_game::battleground::world::Solid;
use sandbox_game::battleground::{Battle, BattleConfig};
use sandbox_game::render::GameFrame;
use sandbox_world::rng::Rng;

fn put(game: &mut Battle, x: f32, z: f32) {
    let y = game.land.height(x, z);
    let me = &mut game.fighters[0];
    (me.x, me.y, me.z, me.swims, me.stance, me.pitch) = (x, y, z, false, 0, 0.0);
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (seed, pictures, light) = (args[2].parse::<u64>()?, args[3].parse::<u32>()?, args[4] == "1");
    let mut eyes = if args[1] == "none" { None } else { Some(Learned::own(args[1].as_ref(), &candle_core::Device::Cpu)?) };
    let mut rng = Rng::new(seed);
    let mut game = Battle::new(seed * 10_007, BattleConfig::default());
    let homes: Vec<(f32, f32)> = game.blocks.iter().filter(|b| b.solid == Solid::Roof).map(|b| ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0)).collect();
    let (size, mut done) = (game.config.size_m, 0);
    while done < pictures {
        // Half of the looks are from inside or beside a house, as where the reader was taught.
        let (x, z) = if rng.below(2) == 0 {
            let h = homes[rng.below(homes.len() as u32) as usize];
            (h.0 + rng.range_f32(-9.0, 9.0), h.1 + rng.range_f32(-9.0, 9.0))
        } else {
            (rng.range_f32(20.0, size - 20.0), rng.range_f32(20.0, size - 20.0))
        };
        let yaw = rng.range_f32(-3.14, 3.14);
        let aside = |b: f32| (x + yaw.cos() * b, z - yaw.sin() * b);
        if !game.free(x, z) || game.land.height(x, z) < 0.3 || [0.29, 0.57].into_iter().any(|b| !game.free(aside(b).0, aside(b).1)) {
            continue;
        }
        done += 1;
        game.fighters[0].yaw = yaw;
        put(&mut game, x, z);
        let truth = told_ways(&game);
        let (gain, lift): (Vec<f32>, f32) = ((0..3).map(|_| rng.range_f32(0.55, 1.35)).collect(), rng.range_f32(-25.0, 25.0));
        let mut shine = |mut f: GameFrame| {
            if light {
                for (i, v) in f.rgb.iter_mut().enumerate() {
                    *v = (f32::from(*v) * gain[i % 3] + lift + rng.range_f32(-14.0, 14.0)).clamp(0.0, 255.0) as u8;
                }
            }
            f
        };
        let first = shine(game.frame());
        let learned = eyes.as_mut().map(|e| e.look_at_picture(&first).ways);
        let left = Rgb::new(first.width, first.height, first.rgb.clone());
        for base in [0.29f32, 0.57] {
            let (a, b) = aside(base);
            put(&mut game, a, b);
            let second = shine(game.frame());
            let cfg = SgbmCfg { min_depth_m: 1.2, max_depth_m: 18.0, min_texture: 0.5, max_rel_sigma: 0.5, ..SgbmCfg::default() };
            let rig = StereoRig { focal_px: focal(), baseline_m: base, subpixel_px: 0.25 };
            let out = sgbm(&left, &Rgb::new(second.width, second.height, second.rgb), &rig, &cfg, None)?;
            let d = &out.depth;
            let (sx, sy) = (first.width as f32 / d.width as f32, first.height as f32 / d.height as f32);
            // A way ends where something stands a metre below the eye as near as the look at that height would reach it.
            let (mut ways, mut known) = (Vec::new(), Vec::new());
            for i in 0..WAYS {
                let (way, mut seen, mut asked, mut end) = (way_at(i), 0, 0, WAY_M);
                let mut m = 1.2f32;
                while m < WAY_M {
                    let depth = m * way.cos();
                    let v = first.height as f32 / 2.0 + focal() / depth;
                    if v < first.height as f32 {
                        asked += 1;
                        let hit = [-0.3f32, 0.0, 0.3].into_iter().filter_map(|w| {
                            let u = first.width as f32 / 2.0 + focal() * (way.tan() + w / depth);
                            (u >= 0.0 && u < first.width as f32).then(|| d.at((u / sx) as u32 as _, (v / sy) as u32 as _)).filter(|z| z.is_finite())
                        });
                        let near = hit.fold(f32::INFINITY, f32::min);
                        seen += u32::from(near.is_finite());
                        if near < depth * 1.12 {
                            end = (near / way.cos()).min(m);
                            break;
                        }
                    }
                    m += 0.25;
                }
                ways.push(end);
                known.push(end < WAY_M || seen as f32 > asked as f32 * 0.6);
            }
            put(&mut game, x, z);
            println!("{}", serde_json::json!({"look": done, "base": base, "truth": truth, "learned": learned, "stereo": ways, "known": known, "valid": out.stats.valid_frac(), "ms": out.stats.elapsed_ms}));
        }
    }
    Ok(())
}
