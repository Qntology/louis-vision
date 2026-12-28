//! The same foreign sound heard for four seconds by a listener who keeps still and by one who turns the head:
//! `battle_turns SEED EPISODES VOICES OUT` writes `OUT.pcm` (seconds of 32 kHz stereo: four still ones, then four turned
//! ones of every episode) and `OUT.jsonl` (kind, bearing in the world, distance, the heading of every second).

use std::io::Write;

use sandbox_game::battleground::sound::Mixer;
use sandbox_game::battleground::{SoundKind, StepInput};
use sandbox_world::rng::Rng;

fn main() -> std::io::Result<()> {
    let _ = StepInput::default();
    let args: Vec<String> = std::env::args().collect();
    let number = |i: usize| args[i].parse::<u64>().expect("SEED EPISODES VOICES OUT");
    let (seed, episodes, voices, out) = (number(1), number(2), number(3) as u32, &args[4]);
    let mut sound = std::io::BufWriter::new(std::fs::File::create(format!("{out}.pcm"))?);
    let mut told = std::io::BufWriter::new(std::fs::File::create(format!("{out}.jsonl"))?);
    let mut rng = Rng::new(seed);
    for episode in 0..episodes {
        let shot = episode % 2 == 0;
        let (bearing, first) = (rng.range_f32(-3.14, 3.14), rng.range_f32(-3.14, 3.14));
        let far = if shot { 20.0 + rng.next_f32() * 330.0 } else { 3.0 + rng.next_f32() * 14.0 };
        let wall = rng.below(3) == 0;
        // Somebody shoots now and then, or walks round about there; now and then another shot sounds elsewhere.
        let kind = if shot { SoundKind::Shot } else if rng.below(2) == 0 { SoundKind::Run } else { SoundKind::Walk };
        let every = if shot { 12 + rng.below(16) } else { 10 };
        let other = (rng.range_f32(-3.14, 3.14), 250.0 + rng.next_f32() * 150.0);
        let plan: Vec<(u64, SoundKind, [f32; 3])> = (0..150u64).filter_map(|step| {
            let at = |b: f32, d: f32| [b.sin() * d, 1.5, b.cos() * d];
            if step % u64::from(every) == 3 {
                Some((step + 1, kind, at(bearing, far)))
            } else {
                (step % 47 == 11).then(|| (step + 1, SoundKind::Shot, at(other.0, other.1)))
            }
        }).collect();
        let (mut headings, small) = (Vec::new(), rng.range_f32(0.6, 0.95));
        for turns in [false, true] {
            let mut mixer = Mixer::new(seed * 7919 + episode, voices);
            let mut audio = Vec::new();
            // One second goes by before, so that far sounds are on their way.
            for step in 1..=150u64 {
                let second = (step as i64 - 31).div_euclid(30);
                let yaw = first + if turns { [0.0, small, -small, 0.0][second.clamp(0, 3) as usize] } else { 0.0 };
                for (_, kind, at) in plan.iter().filter(|p| p.0 == step) {
                    mixer.make(*kind, 1, *at, step);
                }
                if step > 30 && (step - 31) % 30 == 0 {
                    headings.push(yaw);
                }
                let mut now = Vec::new();
                mixer.step(step, [0.0, 1.6, 0.0], yaw, &|_| wall, &mut now);
                if step > 30 {
                    audio.extend(now);
                }
            }
            sound.write_all(&audio.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
        }
        writeln!(told, "{}", serde_json::json!({"shot": shot, "bearing": bearing, "far": far, "wall": wall, "headings": headings}))?;
    }
    Ok(())
}
