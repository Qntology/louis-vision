//! Pictures and sound of a few moments of the `battleground`, to look at: `battle_shots SEED FOLDER`.

use std::io::Write;

use sandbox_game::battleground::{Battle, BattleConfig, Repeat, StepInput, AUDIO_RATE};

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let seed = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let folder = std::path::PathBuf::from(args.get(2).map_or(".", String::as_str));
    std::fs::create_dir_all(&folder)?;
    let mut game = Battle::new(seed, BattleConfig::default());
    let mut sound = Vec::new();
    let begun = std::time::Instant::now();
    for shot in 0..8 {
        let act = [StepInput { dx: 60, repeat: Repeat(30), ..StepInput::hold(&["w", "LeftShift"], 1) }, StepInput::hold(&["w", "LeftShift"], 60)];
        let shown = game.act(&act).expect("a lawful act");
        sound.extend(shown.audio);
        let mut out = std::fs::File::create(folder.join(format!("shot_{seed}_{shot}.ppm")))?;
        write!(out, "P6\n{} {}\n255\n", shown.frame.width, shown.frame.height)?;
        out.write_all(&shown.frame.rgb)?;
        if shown.over {
            break;
        }
    }
    let bytes: Vec<u8> = sound.iter().flat_map(|v| v.to_le_bytes()).collect();
    let mut out = std::fs::File::create(folder.join(format!("sound_{seed}.wav")))?;
    let n = bytes.len() as u32;
    for part in [&b"RIFF"[..], &(36 + n).to_le_bytes(), b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &2u16.to_le_bytes(), &AUDIO_RATE.to_le_bytes(), &(AUDIO_RATE * 4).to_le_bytes(), &4u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &n.to_le_bytes(), &bytes] {
        out.write_all(part)?;
    }
    println!("{} ms\n{}", begun.elapsed().as_millis(), serde_json::to_string(&game.truth()).unwrap());
    Ok(())
}
