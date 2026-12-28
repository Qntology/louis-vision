//! What the sound tower of EmbeddingGemma 2 says of pieces of stereo sound, for teaching small heads:
//!
//!   dump_sounds MODEL_DIR SOUND.pcm OUT.f16 [PIECES]
//!
//! SOUND holds seconds of 32 kHz, 16 bit, left and right in turn. OUT: f16 [pieces, 2 ears, 25 tokens, 512]; each ear is
//! brought to 16 kHz by averaging neighbours, as the tower takes one channel only.

use std::io::Write;
use std::path::Path;

use anyhow::Result;
use candle_core::DType;
use candle_nn::VarBuilder;
use lv_core::gemma_audio::AudioTower;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let device = lv_core::device::select_device()?;
    // SAFETY: the model file is not written while it is mapped.
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[Path::new(&args[1]).join("model.safetensors")], DType::F32, &device)? };
    let tower = AudioTower::load(&vb, &device)?;
    let sound = std::fs::read(&args[2])?;
    let second = 32_000 * 4;
    let pieces = (sound.len() / second).min(args.get(4).map_or(usize::MAX, |n| n.parse().expect("PIECES")));
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[3])?);
    let begun = std::time::Instant::now();
    for piece in sound.chunks_exact(second).take(pieces) {
        for ear in 0..2 {
            let at = |i: usize| f32::from(i16::from_le_bytes([piece[(i * 2 + ear) * 2], piece[(i * 2 + ear) * 2 + 1]])) / 32_768.0;
            let mono: Vec<f32> = (0..16_000).map(|i| (at(2 * i) + at(2 * i + 1)) / 2.0).collect();
            let said = tower.encode_pcm(&mono)?.flatten_all()?.to_dtype(DType::F32)?.to_vec1::<f32>()?;
            anyhow::ensure!(said.len() == 25 * 512, "{} numbers", said.len());
            out.write_all(&said.iter().flat_map(|v| half::f16::from_f32(*v).to_le_bytes()).collect::<Vec<u8>>())?;
        }
    }
    println!("{pieces} pieces, {:.0} ms each", begun.elapsed().as_secs_f64() * 1000.0 / pieces as f64);
    Ok(())
}
