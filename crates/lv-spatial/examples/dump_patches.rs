//! Patch vectors of raw RGB frames, for distilling TIPSv2 into EmbeddingGemma 2.
//!
//!   dump_patches gemma MODEL_DIR FRAMES.rgb W H COLS ROWS OUT.f16 [OPEN|-] [LAYERS]   (student input)
//!   dump_patches tips  MODEL_DIR FRAMES.rgb W H COLS ROWS OUT.f16   (teacher output, 768 per patch)
//!
//! Both write little-endian f16 `[frames, ROWS * COLS, 768]` on the same grid, so patch i
//! of one is patch i of the other. OPEN is a file of ROWS * COLS characters, `1` for the
//! patches to compute; the others are written as zeros (perforated pass). LAYERS stops the
//! tower early: the output of that layer is written. With OPEN and `--compact` only the open
//! patches are written, `[frames, open, 768]`; the teacher still sees the whole picture.
//! `--head HEAD.safetensors` writes what the distilled `GemmaDensePatchHead` answers instead
//! of its input, scaled to length sqrt(768).

use std::io::{Read, Write};
use std::path::Path;
use std::time::Instant;

use anyhow::{bail, Context, Result};
use candle_core::{DType, Tensor};
use candle_nn::VarBuilder;
use lv_core::gemma_vision::{preprocess_dense, resize_bicubic, RgbImage, VisionTower, PATCH_SIZE};
use lv_spatial::frame::Rgb;
use premium_discount_distill::heads::candle_runtime::GemmaDensePatchHead;
use premium_discount_distill::heads::DensePatchHeadConfig;
use lv_spatial::tips::{TipsConfig, TipsPatchEncoder};

fn main() -> Result<()> {
    let mut a: Vec<String> = std::env::args().skip(1).collect();
    let head = a.iter().position(|x| x == "--head").map(|i| { a.remove(i); a.remove(i) });
    let compact = a.iter().any(|x| x == "--compact");
    a.retain(|x| x != "--compact");
    if a.len() < 8 {
        bail!("usage: dump_patches gemma|tips MODEL_DIR FRAMES.rgb W H COLS ROWS OUT.f16");
    }
    let n = |i: usize| -> Result<usize> { a[i].parse().with_context(|| format!("argument {i}")) };
    let (w, h, cols, rows) = (n(3)?, n(4)?, n(5)?, n(6)?);
    let open: Vec<usize> = match a.get(8).filter(|f| *f != "-") {
        Some(file) => std::fs::read_to_string(file)?.chars().filter(|c| matches!(c, '0' | '1')).enumerate().filter(|(_, c)| *c == '1').map(|(i, _)| i).collect(),
        None => Vec::new(),
    };
    let written = if compact { open.clone() } else { (0..rows * cols).collect() };
    let device = lv_core::device::select_device()?;
    let weights = Path::new(&a[1]).join("model.safetensors");
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[&weights], DType::F32, &device)? };
    let encode: Box<dyn Fn(Vec<u8>) -> Result<Tensor>> = match a[0].as_str() {
        "gemma" => {
            let mut tower = VisionTower::load(&vb, &device)?;
            if let Some(layers) = a.get(9) {
                tower.keep_layers(layers.parse()?)?;
            }
            let head = head.map(|h| GemmaDensePatchHead::from_safetensors(Path::new(&h), DensePatchHeadConfig::default(), &device)).transpose()?;
            Box::new(move |rgb| {
                let image = resize_bicubic(&RgbImage::new(w, h, rgb)?, rows * PATCH_SIZE, cols * PATCH_SIZE);
                let prep = preprocess_dense(&image, rows * cols)?;
                if prep.grid != (rows, cols) {
                    bail!("grid {:?}, wanted {:?}", prep.grid, (rows, cols));
                }
                if open.is_empty() && head.is_none() {
                    return Ok(tower.forward_dense_tap(&prep, false, None)?.h_tap);
                }
                let every: Vec<usize> = (0..rows * cols).collect();
                let open = if open.is_empty() { &every } else { &open };
                let pass = tower.forward_dense_sparse(&prep, open, None)?;
                let some = match &head {
                    Some(head) => tower.encode_dense_grid_sparse(&pass, head)?.patch_embeds.iter().map(|v| v * 768f32.sqrt()).collect(),
                    None => pass.h_tap.to_device(&candle_core::Device::Cpu)?.flatten_all()?.to_vec1::<f32>()?,
                };
                let mut all = vec![0.0f32; rows * cols * 768];
                for (row, cell) in some.chunks_exact(768).zip(open) {
                    all[cell * 768..(cell + 1) * 768].copy_from_slice(row);
                }
                Ok(Tensor::from_vec(all, (rows * cols, 768), &candle_core::Device::Cpu)?)
            })
        }
        "tips" => {
            let enc = TipsPatchEncoder::from_var_builder(TipsConfig::default(), vb, &device)?;
            Box::new(move |rgb| Ok(enc.patch_vectors(&[&Rgb { width: w as u32, height: h as u32, data: rgb }], cols, rows)?.squeeze(0)?))
        }
        other => bail!("unknown model {other}"),
    };
    let mut frames = std::io::BufReader::new(std::fs::File::open(&a[2])?);
    let mut out = std::io::BufWriter::new(std::fs::File::create(&a[7])?);
    let (start, mut count, mut first) = (Instant::now(), 0u32, 0.0);
    loop {
        let mut rgb = vec![0u8; w * h * 3];
        if frames.read_exact(&mut rgb).is_err() {
            break;
        }
        let v = encode(rgb)?.to_device(&candle_core::Device::Cpu)?.to_dtype(DType::F32)?.flatten_all()?.to_vec1::<f32>()?;
        if v.len() != rows * cols * 768 {
            bail!("got {} numbers for {rows}x{cols} patches", v.len());
        }
        let bytes: Vec<u8> = written.iter().flat_map(|p| &v[p * 768..(p + 1) * 768]).flat_map(|x| half::f16::from_f32(*x).to_le_bytes()).collect();
        out.write_all(&bytes)?;
        count += 1;
        if count == 1 {
            first = start.elapsed().as_secs_f64();
        }
    }
    out.flush()?;
    let each = (start.elapsed().as_secs_f64() - first) / (count.max(2) - 1) as f64;
    println!("{} {count} frames on {}: first {first:.2} s, then {:.0} ms each", a[0], lv_core::device::device_label(&device), each * 1000.0);
    lv_core::device::rocm_exit_now_if_used(0);
    Ok(())
}
