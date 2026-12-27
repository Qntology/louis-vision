//! The same texts as vectors, by every setting that an app of the three projects opens the encoder with, one by one and in batches.
//!
//!   vector_world MODEL_DIR TEXTS.json OUT_DIR SETTING…
//!
//! TEXTS holds a JSON list of strings. For each setting: OUT_DIR/SETTING.one.f32 and OUT_DIR/SETTING.many.f32, little-endian, [texts, 768].
//! Settings: `whole` (weights as published: the robot app, the desktop of premium-discount), `pyramid` (logis-center on a graphics card),
//! `packed` (Q8_0 on the processor: phones, logis-center without a graphics card).

use std::path::Path;
use std::time::Instant;

use anyhow::{anyhow, Result};
use candle_core::Device;
use lv_core::gemma_embed::{with_prompt, EmbedMode, GemmaEmbedder, GemmaLoadOptions, GemmaPart, Role, SwitchingPolicy};
use lv_core::quant::{Kernel, QuantEncoder, QuantRecipe};

/// Short and long texts stand beside each other in a batch, as in an app that takes what comes.
const MANY: usize = 32;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, texts, out, settings @ ..] = &args[..] else { return Err(anyhow!("vector_world MODEL_DIR TEXTS.json OUT_DIR SETTING…")) };
    let texts: Vec<String> = serde_json::from_str(&std::fs::read_to_string(texts)?)?;
    let texts: Vec<String> = texts.iter().map(|text| with_prompt(Role::Similarity, text)).collect();
    for setting in settings {
        let device = if setting == "packed" { Device::Cpu } else { lv_core::device::select_device()? };
        let options = match setting.as_str() {
            "whole" => GemmaLoadOptions { switching: SwitchingPolicy::StrictThreeWay, ..Default::default() },
            "pyramid" => GemmaLoadOptions { quant: QuantRecipe::tiered_text_pyramid(), kernel: Kernel::Dequant, encoder: QuantEncoder::CandleFast, switching: SwitchingPolicy::StrictThreeWay, ..Default::default() },
            "packed" => GemmaLoadOptions::cpu_packed(),
            other => return Err(anyhow!("unknown setting {other}")),
        };
        let options = GemmaLoadOptions { load_vision_on_init: false, load_audio_on_init: false, ..options };
        let model = GemmaEmbedder::load_with_on(Path::new(dir), options, device.clone())?;
        println!("VECTORS {setting}: opened on {}, space {}, kept copy {:?}", lv_core::device::device_label(&device), model.space_tag(), model.quant_cache());
        let started = Instant::now();
        let one = texts.iter().map(|text| model.embed_text(text)).collect::<Result<Vec<_>>>()?;
        let alone = started.elapsed();
        let parts: Vec<[GemmaPart<'_>; 1]> = texts.iter().map(|text| [GemmaPart::Text(text)]).collect();
        let mut many: Vec<Vec<f32>> = Vec::new();
        for batch in parts.chunks(MANY) {
            many.extend(model.embed_batch_parts(&batch.iter().map(|part| part.as_slice()).collect::<Vec<_>>(), EmbedMode::CanonicalFull, None)?);
        }
        for (how, rows) in [("one", &one), ("many", &many)] {
            std::fs::write(Path::new(out).join(format!("{setting}.{how}.f32")), rows.iter().flatten().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?;
        }
        println!("VECTORS {setting}: {} texts, {:.1} ms each one by one, {:.1} in batches of {MANY}", texts.len(), alone.as_secs_f64() * 1000.0 / texts.len() as f64, (started.elapsed() - alone).as_secs_f64() * 1000.0 / texts.len() as f64);
    }
    println!("VECTOR_WORLD_END");
    lv_core::device::rocm_exit_now_if_used(0);
    Ok(())
}
