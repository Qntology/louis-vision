//! Fights to be followed by ear: somebody fires a magazine in bursts and loads again, others shoot far away:
//! `battle_rounds SEED FIGHTS OUT` writes `OUT.pcm` (8 seconds of 32 kHz stereo each) and `OUT.jsonl`.

use std::io::Write;

use sandbox_game::battleground::sound::Mixer;
use sandbox_game::battleground::SoundKind;
use sandbox_world::rng::Rng;

const STEPS: u64 = 240;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (seed, fights, out) = (args[1].parse::<u64>().unwrap(), args[2].parse::<u64>().unwrap(), &args[3]);
    let mut sound = std::io::BufWriter::new(std::fs::File::create(format!("{out}.pcm"))?);
    let mut told = std::io::BufWriter::new(std::fs::File::create(format!("{out}.jsonl"))?);
    let mut rng = Rng::new(seed);
    for fight in 0..fights {
        let (bearing, far) = (rng.range_f32(-3.14, 3.14), if fight % 2 == 0 { rng.range_f32(6.0, 24.0) } else { rng.range_f32(24.0, 120.0) });
        let at = |b: f32, d: f32| [b.sin() * d, 1.5, b.cos() * d];
        let (mut plan, mut shots, mut step, mut left) = (Vec::new(), Vec::new(), 2 + u64::from(rng.below(10)), 30u32);
        // Bursts as the bots fire them, ten rounds a second, until the magazine is empty; then the rifle is loaded.
        while left > 0 && step < STEPS - 75 {
            let burst = (3 + rng.below(10)).min(left);
            for _ in 0..burst {
                plan.push((step, SoundKind::Shot, at(bearing, far)));
                shots.push(step);
                step += 3;
            }
            left -= burst;
            step += 4 + u64::from(rng.below(14));
        }
        let reload = (left == 0 && rng.below(4) > 0).then(|| step + 2);
        if let Some(step) = reload {
            plan.push((step, SoundKind::Reload, at(bearing, far)));
        }
        let others = rng.below(3);
        for _ in 0..others {
            let (b, d, from) = (rng.range_f32(-3.14, 3.14), rng.range_f32(150.0, 400.0), u64::from(rng.below(180)));
            (0..3 + u64::from(rng.below(6))).for_each(|i| plan.push((from + 1 + i * 3, SoundKind::Shot, at(b, d))));
        }
        let mut mixer = Mixer::new(seed * 7919 + fight, 0);
        let mut audio = Vec::new();
        for step in 1..=STEPS {
            for (_, kind, at) in plan.iter().filter(|p| p.0 == step) {
                mixer.make(*kind, 1, *at, step);
            }
            mixer.step(step, [0.0, 1.6, 0.0], 0.0, &|_| false, &mut audio);
        }
        sound.write_all(&audio.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
        writeln!(told, "{}", serde_json::json!({"far": far, "bearing": bearing, "shots": shots, "reload": reload, "others": others}))?;
    }
    Ok(())
}
