//! What the ears in the program say of whole seconds, to be set beside the place where they were taught: `battle_ears_say SOUND.pcm PIECES`.

use sandbox_game::battleground::ears::Ears;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let sound: Vec<i16> = std::fs::read(&args[1])?.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    let ears = Ears::own()?;
    for piece in sound.chunks_exact(64_000).take(args[2].parse()?) {
        println!("{}", serde_json::to_string(&ears.answer(piece)?)?);
    }
    Ok(())
}
