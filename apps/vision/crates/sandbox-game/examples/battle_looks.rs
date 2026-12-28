//! Looks at the `battleground` as they come in matches, to teach and ask the eyes: `battle_looks FIRST_SEED MATCHES LEVEL MOST OUT`.
//! The player is told everything, so that it lives long and fights; the pictures are those its eyes would have got, with the rifle,
//! the marks and the fights in them. The posed looks of `battle_sights` have none of that. Of looks with nobody in them every
//! fourth is kept, at most MOST a match, spread over it.
//!
//! LIKE plays by the rules like the official ones.
//!
//! `OUT.rgb`: the rows below the sky, 1024x448. `OUT.jsonl`: people and things (x, y of the whole picture, metres), open ways, seed, step.

use std::io::Write;

use sandbox_game::battleground::battle_eyes::{PATCH, SKY_ROWS};
use sandbox_game::battleground::player::read_signs;
use sandbox_game::battleground::senses::{dead_in_picture, in_picture, told_ways, Numb, SightKind};
use sandbox_game::battleground::survivor::{Survivor, Told};
use sandbox_game::battleground::video::streamed;
use sandbox_game::battleground::{Battle, BattleConfig, Level, FRAME_W};
use sandbox_world::rng::Rng;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let (first, matches, most, out) = (args[1].parse::<u64>()?, args[2].parse::<u64>()?, args[4].parse::<usize>()?, &args[5]);
    let level = Level::from_id(&args[3]).expect("old, low, middle, high, mixed");
    let make = |end: &str| std::fs::File::create(format!("{out}.{end}")).map(std::io::BufWriter::new);
    let (mut rgb, mut told) = (make("rgb")?, make("jsonl")?);
    // STREAMED: the pictures as a stream leaves them, and beside them in OUT.clean.rgb as they were.
    let mut clean = std::env::var_os("STREAMED").map(|_| make("clean.rgb")).transpose()?;
    let below = SKY_ROWS * PATCH * FRAME_W as usize * 3;
    let all = Told { people: true, things: true, ways: true, sounds: true };
    for seed in first..first + matches {
        let mut rng = Rng::new(seed ^ 0x5eed);
        let like = std::env::var_os("LIKE").is_some();
        let mut game = Battle::new(seed, BattleConfig { bots_play: level, ..if like { BattleConfig::official_like() } else { BattleConfig::default() } });
        let mut player = Survivor::of(&game.config);
        let (mut frame, mut audio, mut known, mut kept, mut last) = (game.frame(), Vec::new(), 0, 0, 0);
        while !game.over() && kept < most {
            let there = in_picture(&game);
            let dead = dead_in_picture(&game);
            let someone = !dead.is_empty() || there.iter().any(|s| s.0 == SightKind::Person);
            // Looks that follow each other show nearly the same.
            if !read_signs(&frame).map_open && game.aloft().is_none() && (game.step >= last + 20 || last == 0) && (someone || rng.below(4) == 0) {
                if let Some(clean) = &mut clean {
                    clean.write_all(&frame.rgb[below..])?;
                    rgb.write_all(&streamed(&frame, 10.0).rgb[below..])?;
                } else {
                    rgb.write_all(&frame.rgb[below..])?;
                }
                let of = |kind: SightKind| there.iter().filter(|s| s.0 == kind).map(|s| [s.1, s.2, s.3]).collect::<Vec<_>>();
                writeln!(told, "{}", serde_json::json!({"people": of(SightKind::Person), "things": of(SightKind::Thing), "dead": dead, "ways": told_ways(&game), "seed": seed, "step": game.step}))?;
                (kept, last) = (kept + 1, game.step);
            }
            let now = game.mixer.heard.len();
            let shown = player.turn_of(&mut game, &mut Numb, &frame, &audio, known, all, false)?;
            (frame, audio, known) = (shown.frame, shown.audio, now);
        }
        eprintln!("match {seed}: {kept} looks in {} steps", game.step);
    }
    Ok(())
}
