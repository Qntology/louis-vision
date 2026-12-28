//! What the first layers of EmbeddingGemma 2 say of pictures kept by `battle_looks`: `battle_vectors MODEL_FOLDER LAYERS BASIS IN.rgb OUT.vec [LIGHT SEED]`.
//! BASIS: 768 x N little-endian f32, the columns to put the vectors on; `-` keeps all 768 numbers. OUT: halves, 28x64xN for every look.
//! LIGHT 1 changes the colours and adds noise.

use std::io::{Read, Write};
use std::path::Path;

use sandbox_game::battleground::island_eyes::{patch_vectors, tower, PATCH, ROWS, SKY_ROWS, WIDE};
use sandbox_game::battleground::{FRAME_H, FRAME_W};
use sandbox_game::render::GameFrame;
use sandbox_world::rng::Rng;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let tower = tower(Path::new(&args[1]), args[2].parse()?, &lv_core::device::select_device()?)?;
    let basis: Option<Vec<f32>> = if args[3] == "-" { None } else { Some(std::fs::read(&args[3])?.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect()) };
    let light = args.get(6).is_some_and(|l| l == "1");
    let mut rng = Rng::new(args.get(7).and_then(|s| s.parse().ok()).unwrap_or(1));
    let mut pictures = std::io::BufReader::new(std::fs::File::open(&args[4])?);
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[5])?);
    let sky = SKY_ROWS * PATCH * FRAME_W as usize * 3;
    let mut frame = GameFrame { width: FRAME_W, height: FRAME_H, rgb: vec![0; FRAME_W as usize * FRAME_H as usize * 3] };
    assert_eq!(frame.rgb.len() - sky, ROWS * PATCH * FRAME_W as usize * 3);
    while pictures.read_exact(&mut frame.rgb[sky..]).is_ok() {
        if light {
            let gain: Vec<f32> = (0..3).map(|_| rng.range_f32(0.55, 1.35)).collect();
            let lift = rng.range_f32(-25.0, 25.0);
            for (i, v) in frame.rgb[sky..].iter_mut().enumerate() {
                *v = (f32::from(*v) * gain[i % 3] + lift + rng.range_f32(-14.0, 14.0)).clamp(0.0, 255.0) as u8;
            }
        }
        let mut vectors = patch_vectors(&tower, &frame)?;
        if let Some(basis) = &basis {
            let wide = basis.len() / WIDE;
            let mut small = vec![0.0f32; vectors.len() / WIDE * wide];
            for (patch, short) in vectors.chunks_exact(WIDE).zip(small.chunks_exact_mut(wide)) {
                for (x, row) in patch.iter().zip(basis.chunks_exact(wide)) {
                    short.iter_mut().zip(row).for_each(|(s, b)| *s += x * b);
                }
            }
            vectors = small;
        }
        out.write_all(&vectors.iter().flat_map(|x| half::f16::from_f32(*x).to_le_bytes()).collect::<Vec<u8>>())?;
    }
    Ok(())
}
