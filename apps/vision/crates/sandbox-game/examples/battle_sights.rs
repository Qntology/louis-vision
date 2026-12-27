//! Pictures of the `battleground` in which someone stands, what the first layers of EmbeddingGemma 2 say of every
//! patch, and on which patches people really are:
//! `battle_sights MODEL_FOLDER LAYERS SEED PICTURES LIGHT OUT`. LIGHT 1 changes the colours and adds noise, to ask
//! whether the colours were learned by heart.
//!
//! `OUT.rgb`: the middle band 1024x256. `OUT.vec`: 16x64 vectors of 768 numbers. `OUT.jsonl`: per picture the patches
//! with people (`people`), those of the one looked at (`one`) and how far that one is.

use std::io::Write;
use std::path::Path;

use candle_core::{DType, Device};
use candle_nn::VarBuilder;
use lv_core::gemma_vision::{preprocess_dense, RgbImage, VisionTower};
use sandbox_game::battleground::{Battle, BattleConfig, Repeat, StepInput};
use sandbox_world::rng::Rng;

const W: usize = 1024;
const TOP: usize = 160;
const H: usize = 256;

fn band(game: &Battle) -> Vec<u8> {
    game.frame().rgb[TOP * W * 3..(TOP + H) * W * 3].to_vec()
}

/// Patches of 16x16 in which at least `least` pixels differ.
fn patches(a: &[u8], b: &[u8], least: u32) -> Vec<usize> {
    let mut n = vec![0u32; (W / 16) * (H / 16)];
    for (i, (p, q)) in a.chunks_exact(3).zip(b.chunks_exact(3)).enumerate() {
        n[i / W / 16 * (W / 16) + i % W / 16] += u32::from(p != q);
    }
    n.iter().enumerate().filter(|(_, n)| **n >= least).map(|(i, _)| i).collect()
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let number = |i: usize| args[i].parse::<u64>().expect("MODEL_FOLDER LAYERS SEED PICTURES LIGHT OUT");
    let (layers, seed, pictures, light, out) = (number(2), number(3), number(4), number(5), &args[6]);
    let weights = Path::new(&args[1]).join("model.safetensors");
    let device = Device::Cpu;
    // SAFETY: the model file is not written while this runs.
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[&weights], DType::F32, &device)? };
    let mut tower = VisionTower::load(&vb, &device)?;
    if layers > 0 {
        tower.keep_layers(layers as usize)?;
    }
    let make = |end: &str| std::fs::File::create(format!("{out}.{end}")).map(std::io::BufWriter::new);
    let (mut rgb, mut vec, mut told) = (make("rgb")?, make("vec")?, make("jsonl")?);
    let mut rng = Rng::new(seed);
    let (mut done, mut round, mut ms) = (0, 0u64, 0.0);
    while done < pictures {
        round += 1;
        let mut game = Battle::new(seed * 10_007 + round, BattleConfig { size_m: 220.0, bots: 30, ..BattleConfig::default() });
        game.act(&[StepInput { repeat: Repeat(60 + rng.below(240)), ..Default::default() }]).map_err(anyhow::Error::msg)?;
        for f in &mut game.fighters {
            f.armed |= rng.below(2) == 0;
        }
        let (x, z) = (game.fighters[0].x, game.fighters[0].z);
        let far = |i: usize| (game.fighters[i].x - x).hypot(game.fighters[i].z - z);
        let near: Vec<usize> = (1..game.fighters.len()).filter(|&i| game.fighters[i].alive && (5.0..95.0).contains(&far(i))).collect();
        if near.is_empty() {
            continue;
        }
        let one = near[rng.below(near.len() as u32) as usize];
        let one_far = far(one);
        game.fighters[0].yaw = (game.fighters[one].x - x).atan2(game.fighters[one].z - z) + rng.range_f32(-0.55, 0.55);
        let mut full = band(&game);
        game.fighters[one].alive = false;
        let of_one = patches(&full, &band(&game), 6);
        if of_one.is_empty() {
            continue;
        }
        game.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
        let people = patches(&full, &band(&game), 6);
        if light > 0 {
            let gain: Vec<f32> = (0..3).map(|_| rng.range_f32(0.55, 1.35)).collect();
            let lift = rng.range_f32(-25.0, 25.0);
            for (i, v) in full.iter_mut().enumerate() {
                *v = (f32::from(*v) * gain[i % 3] + lift + rng.range_f32(-14.0, 14.0)).clamp(0.0, 255.0) as u8;
            }
        }
        let prep = preprocess_dense(&RgbImage::new(W, H, full.clone())?, W * H / 256)?;
        let begun = std::time::Instant::now();
        let mut v = tower.forward_dense_tap(&prep, false, None)?.h_tap.flatten_all()?.to_dtype(DType::F32)?.to_vec1::<f32>()?;
        ms += begun.elapsed().as_secs_f64() * 1000.0;
        for patch in v.chunks_exact_mut(768) {
            let n = patch.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-9);
            patch.iter_mut().for_each(|x| *x /= n);
        }
        rgb.write_all(&full)?;
        vec.write_all(&v.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?;
        writeln!(told, "{}", serde_json::json!({"people": people, "one": of_one, "far": one_far}))?;
        done += 1;
    }
    println!("{pictures} pictures, {:.0} ms each through {layers} layers", ms / pictures as f64);
    Ok(())
}
