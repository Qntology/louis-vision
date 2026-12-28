//! What the ears in the program say of whole seconds, to be set beside the place where they were taught: `battle_ears_say SOUND.pcm PIECES`.
//! With a third word: everybody who shot (0) or walked (1), as kind, side and metres.

use sandbox_game::battleground::ears::Ears;
use sandbox_game::battleground::hearing::{middle_of, Noise, NoiseKind, WAYS_ROUND};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let sound: Vec<i16> = std::fs::read(&args[1])?.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    let ears = Ears::own()?;
    if args.len() > 3 {
        let onsets = sandbox_game::battleground::onsets::Onsets::own()?;
        let begun = std::time::Instant::now();
        let pieces: Vec<&[i16]> = sound.chunks_exact(64_000).take(args[2].parse()?).collect();
        for piece in &pieces {
            let side = |n: &Noise| { let best = (0..WAYS_ROUND).max_by(|a, b| n.chances[*a].total_cmp(&n.chances[*b])).unwrap_or(0); let near = |i: &usize| (middle_of(*i).sin() - middle_of(best).sin()).abs() < 0.3; let all: f32 = (0..WAYS_ROUND).filter(near).map(|i| n.chances[i].exp()).sum(); ((0..WAYS_ROUND).filter(near).map(|i| n.chances[i].exp() * middle_of(i).sin()).sum::<f32>() / all).clamp(-1.0, 1.0).asin() };
            let said: Vec<_> = onsets.hear_piece(piece)?.iter().map(|n| (u8::from(n.kind == NoiseKind::Steps), side(n), n.metres)).collect();
            println!("{}", serde_json::to_string(&said)?);
        }
        eprintln!("{:.2} ms a piece", begun.elapsed().as_secs_f64() * 1000.0 / pieces.len() as f64);
        return Ok(());
    }
    for piece in sound.chunks_exact(64_000).take(args[2].parse()?) {
        println!("{}", serde_json::to_string(&ears.answer(piece)?)?);
    }
    Ok(())
}
