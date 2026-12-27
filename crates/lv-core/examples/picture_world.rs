//! The same pictures as vectors, by every setting that an app of the three projects opens the encoder with, one by one and in batches.
//!
//!   picture_world MODEL_DIR DENSE_HEAD.safetensors PICTURES OUT_DIR SETTING…
//!
//! PICTURES is a folder of PNG files, taken in the order of their names. For each setting, little-endian, [pictures, 768]:
//! OUT_DIR/SETTING.one.f32 and .many.f32 (the vector of the picture), .pieces.f32 (the mean of the encoder's own pieces, `embed_image_tokens`)
//! and .dense.f32 (the mean of the pieces that the dense head gives, `embed_dense_grid`).
//! Settings: `whole` (weights as published: the robot app), `pyramid` (logis-center on a graphics card), `packed` (logis-center on the processor),
//! `plain` (weights as published on the processor: what `packed` has to be faster than). Every result is written and timed as soon as it is there.

use std::path::Path;
use std::time::Instant;

use anyhow::{anyhow, Result};
use candle_core::Device;
use lv_core::gemma_embed::{EmbedMode, GemmaEmbedder, GemmaLoadOptions, GemmaPart, SwitchingPolicy};
use lv_core::gemma_vision::RgbImage;
use lv_core::quant::{Kernel, QuantEncoder, QuantRecipe, TowerQuantPlan};
use premium_discount_distill::heads::{DensePatchHeadConfig, GemmaDensePatchHead};

/// Small and large, wide and tall pictures stand beside each other in a batch, as the figures of one document do.
const MANY: usize = 8;
/// The budgets that the apps ask with: soft tokens of a picture, patches of the dense grid.
const TOKENS: usize = 280;
const PATCHES: usize = 1024;

fn mean(rows: impl Iterator<Item = Vec<f32>>) -> Vec<f32> {
    let mut sum = vec![0.0f64; 768];
    for row in rows {
        let length = row.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>().sqrt().max(1e-12);
        sum.iter_mut().zip(row).for_each(|(s, x)| *s += f64::from(x) / length);
    }
    let length = sum.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
    sum.iter().map(|x| (x / length) as f32).collect()
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, head, folder, out, settings @ ..] = &args[..] else { return Err(anyhow!("picture_world MODEL_DIR DENSE_HEAD PICTURES OUT_DIR SETTING…")) };
    let mut files: Vec<_> = std::fs::read_dir(folder)?.map(|entry| Ok(entry?.path())).collect::<Result<_>>()?;
    files.retain(|file| file.extension().is_some_and(|ending| ending == "png"));
    files.sort();
    let pictures = files.iter().map(|file| -> Result<RgbImage> {
        let picture = image::open(file)?.to_rgb8();
        Ok(RgbImage::new(picture.width() as usize, picture.height() as usize, picture.into_raw())?)
    }).collect::<Result<Vec<_>>>()?;
    for setting in settings {
        let device = if matches!(setting.as_str(), "packed" | "plain") { Device::Cpu } else { lv_core::device::select_device()? };
        let options = match setting.as_str() {
            "whole" | "plain" => GemmaLoadOptions::default(),
            "pyramid" => GemmaLoadOptions { quant: QuantRecipe::tiered_text_pyramid(), kernel: Kernel::Dequant, encoder: QuantEncoder::CandleFast, vision_quant: Some(TowerQuantPlan::vision_tiered()), ..Default::default() },
            "packed" => GemmaLoadOptions { vision_quant: Some(TowerQuantPlan::vision_q8_0()), ..GemmaLoadOptions::cpu_packed() },
            other => return Err(anyhow!("unknown setting {other}")),
        };
        std::fs::create_dir_all(out)?;
        let options = GemmaLoadOptions { load_vision_on_init: false, load_audio_on_init: false, switching: SwitchingPolicy::StrictThreeWay, ..options };
        let started = Instant::now();
        let model = GemmaEmbedder::load_with_on(Path::new(dir), options, device.clone())?;
        println!("PICTURES {setting}: opened in {} ms on {}, space {}, kept copy {:?}", started.elapsed().as_millis(), lv_core::device::device_label(&device), model.space_tag(), model.quant_cache());
        let timed = |name: &str, work: &mut dyn FnMut() -> Result<Vec<Vec<f32>>>| -> Result<()> {
            let started = Instant::now();
            let found = work()?;
            let each = started.elapsed().as_secs_f64() * 1000.0 / pictures.len() as f64;
            std::fs::write(Path::new(out).join(format!("{setting}.{name}.f32")), found.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?;
            println!("PICTURES {setting} {name}: {} pictures, {each:.0} ms each", found.len());
            Ok(())
        };
        // The pieces need only the picture model. One by one the two models take turns for every picture, as in the app; a batch loads each once.
        timed("pieces", &mut || pictures.iter().map(|picture| Ok(mean(model.embed_image_tokens(picture, TOKENS)?.1.into_iter()))).collect())?;
        let head = GemmaDensePatchHead::from_safetensors(Path::new(head), DensePatchHeadConfig::default(), &device)?;
        timed("dense", &mut || pictures.iter().map(|picture| Ok(mean(model.embed_dense_grid(picture, PATCHES, Some(&head), None)?.patch_embeds.chunks_exact(768).map(<[f32]>::to_vec)))).collect())?;
        timed("many", &mut || {
            let mut many = Vec::new();
            for batch in pictures.chunks(MANY) {
                let parts: Vec<[GemmaPart<'_>; 1]> = batch.iter().map(|picture| [GemmaPart::Image(picture)]).collect();
                many.extend(model.embed_batch_parts(&parts.iter().map(|part| part.as_slice()).collect::<Vec<_>>(), EmbedMode::CanonicalFull, None)?);
            }
            Ok(many)
        })?;
        timed("one", &mut || pictures.iter().map(|picture| model.embed_image(picture)).collect())?;
    }
    println!("PICTURE_WORLD_END");
    lv_core::device::rocm_exit_now_if_used(0);
    Ok(())
}
