//! Six seconds of sound in which something goes on, to ask who understands time:
//! `battle_stories SEED CLIPS VOICES OUT` writes `OUT.pcm` (32 kHz, 16 bit, left and right in turn) and `OUT.jsonl`.
//!
//! Somebody walks or runs up, away or past; somebody shoots with pauses and loads; far away others shoot. What cannot be
//! told from a moment: whether he comes nearer, and how many rounds he fired since he loaded.

use std::io::Write;

use sandbox_game::battleground::drills::duel;
use sandbox_game::battleground::{Level, Repeat, SoundKind, StepInput, AUDIO_RATE};
use sandbox_world::rng::Rng;

const STEPS: u64 = 180;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (seed, clips, voices, out) = (args[1].parse::<u64>()?, args[2].parse::<u64>()?, args[3].parse::<u32>()?, &args[4]);
    let mut sound = std::io::BufWriter::new(std::fs::File::create(format!("{out}.pcm"))?);
    let mut told = std::io::BufWriter::new(std::fs::File::create(format!("{out}.jsonl"))?);
    let mut rng = Rng::new(seed);
    for clip in 0..clips {
        let mut game = duel(seed * 100_003 + clip, Level::Low).map_err(anyhow::Error::msg)?;
        game.fighters[1].alive = false;
        game.mixer = sandbox_game::battleground::sound::Mixer::new(seed * 100_003 + clip, voices);
        let me = (game.player().x, game.player().y + 1.0, game.player().z);
        let begun = game.step;
        let mut story = serde_json::json!({ "clip": clip });
        let place = |way: f32, far: f32| [me.0 + way.sin() * far, me.1, me.2 + way.cos() * far];
        if rng.below(4) > 0 {
            // Somebody on his feet: up to the player, away from him, or past at about the same distance.
            let runs = rng.below(2) == 0;
            let (speed, stride, reach): (f32, f32, f32) = if runs { (6.2, 2.1, 50.0) } else { (4.3, 1.5, 21.0) };
            let went = speed * 6.0;
            let trend = rng.below(3);
            let way = rng.range_f32(-3.14, 3.14);
            let (from, to) = match trend {
                0 => { let near = rng.range_f32(2.0, (reach - went).max(3.0)); (place(way, near + went.min(reach - near)), place(way, near)) }
                1 => { let near = rng.range_f32(2.0, (reach - went).max(3.0)); (place(way, near), place(way, near + went.min(reach - near))) }
                _ => { let far = rng.range_f32(went * 0.45, reach * 0.8); let half = (went / 2.0 / far).min(1.3); (place(way - half, far), place(way + half, far)) }
            };
            let long = ((to[0] - from[0]).hypot(to[2] - from[2])).max(0.1);
            let every = stride / speed * 30.0;
            let mut n = 0;
            loop {
                let step = (n as f32 * every + rng.range_f32(0.0, 1.0)) as u64;
                let part = (n as f32 * stride / long).min(1.0);
                if step >= STEPS {
                    break;
                }
                let at = [from[0] + (to[0] - from[0]) * part, from[1], from[2] + (to[2] - from[2]) * part];
                game.mixer.make(if runs { SoundKind::Run } else { SoundKind::Walk }, 1, at, begun + 1 + step);
                n += 1;
            }
            story["feet"] = serde_json::json!({ "runs": runs, "trend": trend });
        }
        if rng.below(3) > 0 {
            // Bursts with pauses out of one magazine; he may load in between, and then it counts from the start.
            let at = place(rng.range_f32(-3.14, 3.14), rng.range_f32(6.0, 85.0));
            let (mut step, mut since, mut mag) = (1 + u64::from(rng.below(40)), 0u32, 10 + rng.below(21));
            while step < STEPS - 4 {
                let burst = [1, 1, 2, 3, 3, 4, 5, 8, 12][rng.below(9) as usize].min(mag);
                for _ in 0..burst {
                    if step < STEPS - 4 {
                        game.mixer.make(SoundKind::Shot, 1, at, begun + step);
                        (since, mag, step) = (since + 1, mag - 1, step + 3);
                    }
                }
                step += 6 + u64::from(rng.below(30));
                if (mag == 0 || rng.below(7) == 0) && step + 70 < STEPS {
                    game.mixer.make(SoundKind::Reload, 1, at, begun + step);
                    (since, mag, step) = (0, 30, step + 66 + u64::from(rng.below(10)));
                } else if mag == 0 {
                    break;
                }
            }
            story["rounds"] = since.into();
        }
        if rng.below(4) == 0 {
            game.mixer.make(SoundKind::Pin, 1, place(rng.range_f32(-3.14, 3.14), rng.range_f32(3.0, 18.0)), begun + 1 + u64::from(rng.below(160)));
        }
        for _ in 0..rng.below(3) {
            let (at, first, n) = (place(rng.range_f32(-3.14, 3.14), rng.range_f32(170.0, 380.0)), u64::from(rng.below(150)), 1 + u64::from(rng.below(6)));
            (0..n).for_each(|i| game.mixer.make(SoundKind::Shot, 1, at, begun + 1 + first + i * 3));
        }
        for _ in 0..6 {
            let shown = game.act(&[StepInput { repeat: Repeat(30), ..Default::default() }]).map_err(anyhow::Error::msg)?;
            sound.write_all(&shown.audio.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>())?;
        }
        let first = begun * u64::from(AUDIO_RATE) / 30;
        story["heard"] = game.mixer.heard.iter().map(|h| serde_json::json!({ "kind": h.kind, "at": h.sample as i64 - first as i64, "far": h.distance_m })).collect::<Vec<_>>().into();
        writeln!(told, "{story}")?;
    }
    Ok(())
}
