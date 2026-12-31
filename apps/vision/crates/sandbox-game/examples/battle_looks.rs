//! Looks at the `battleground` as they come in matches, to teach and ask the eyes: `battle_looks FIRST_SEED MATCHES LEVEL MOST OUT`.
//! The player is told everything, so that it lives long and fights; the pictures are those its eyes would have got, with the rifle,
//! the marks and the fights in them. The posed looks of `battle_sights` have none of that. Of looks with nobody in them every
//! fourth is kept, at most MOST a match, spread over it.
//!
//! POSED: some of the bots crouch or lie while the picture is taken; by themselves they always stand.
//! SHOULDER: every other look is taken from behind the shoulder, as the player will see it.
//! LIKE plays by the rules like the official ones. GREEN: where bushes and grass grow. OFFICIAL: the wide picture of the official screen.
//! CLOSE: drawn with the closer look, STRANGE: in a light and in colours that the eyes were never taught, to ask them and not to teach them.
//!
//! NOW: the island as matches are played on it today, with armour, lamps and dim rooms; CROWD: in three looks of four people are put into the picture.
//!
//! GRADED: with the shadows and colours of a player who set them to his taste (grade.rs). DARKS: three matches of ten at night and two at dusk.
//! TUBES: by night two looks of three through a sight for the night or dark glasses, by day one of eight through the glasses.
//!
//! THINGS: looks with things in them, and a few without: of looks with people put into them few show what lies on a floor.
//!
//! `OUT.rgb`: the rows below the sky, 1024x448. `OUT.jsonl`: people and things (x, y of the whole picture, metres), open ways, seed, step.

use std::io::Write;

use sandbox_game::battleground::island_eyes::{PATCH, SKY_ROWS};
use sandbox_game::battleground::senses::{dead_in_picture, in_picture, people_shown, told_ways, Numb, SightKind};
use sandbox_game::battleground::survivor::{Survivor, Told};
use sandbox_game::battleground::night_sights::{self, DIGITAL, FUSED};
use sandbox_game::battleground::video::streamed;
use sandbox_game::battleground::wear::{Before, EYES, NIGHT, SHADES};
use sandbox_game::battleground::{Battle, BattleConfig, Level, FRAME_W};
use sandbox_world::rng::Rng;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let (first, matches, most, out) = (args[1].parse::<u64>()?, args[2].parse::<u64>()?, args[4].parse::<usize>()?, &args[5]);
    let level = Level::from_id(&args[3]).expect("old, low, middle, high, mixed");
    let make = |end: &str| std::fs::File::create(format!("{out}.{end}")).map(std::io::BufWriter::new);
    let (mut rgb, mut told) = (make("rgb")?, make("jsonl")?);
    // STREAMED: the pictures as a stream leaves them, and beside them in OUT.clean.rgb as they were; not those with STREAMED=alone.
    let through_a_stream = std::env::var_os("STREAMED").is_some();
    let mut clean = std::env::var_os("STREAMED").filter(|v| v != "alone").map(|_| make("clean.rgb")).transpose()?;
    let below = SKY_ROWS * PATCH * FRAME_W as usize * 3;
    let all = Told { people: true, things: true, ways: true, sounds: true };
    for seed in first..first + matches {
        let mut rng = Rng::new(seed ^ 0x5eed);
        let like = std::env::var_os("LIKE").is_some();
        let on = |name: &str| std::env::var_os(name).is_some();
        let config = if on("NOW") { BattleConfig::official_close() } else if like { BattleConfig::official_like() } else { BattleConfig::default() };
        let mut game = Battle::new(seed, BattleConfig { bots_play: level, green: on("GREEN") || on("NOW"), close: on("CLOSE") || on("NOW"), strange: on("STRANGE"), graded: on("GRADED"), dark: if on("DARKS") { [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.7, 1.0, 1.0, 1.0][(seed % 10) as usize] } else { 0.0 }, official_screen: on("OFFICIAL") || on("NOW"), ..config });
        let mut player = Survivor::of(&game.config);
        game.signs_only = true;
        let (mut frame, mut audio, mut known, mut kept, mut last) = (game.frame(), Vec::new(), 0, 0, 0);
        let shoulder = std::env::var_os("SHOULDER").is_some();
        while !game.over() && kept < most {
            // The picture that is kept may be another than the one the player goes by: it is told everything anyway.
            let turn = shoulder && rng.below(2) == 0 && !game.map_open;
            let own = std::mem::replace(&mut game.third, turn);
            // For the picture alone: afterwards they stand as they stood.
            let stood: Vec<usize> = game.fighters.iter().map(|f| f.stance).collect();
            let posed = std::env::var_os("POSED").is_some() && !game.map_open;
            if posed {
                game.fighters.iter_mut().skip(1).for_each(|f| f.stance = [0, 0, 0, 1, 1, 2][rng.below(6) as usize]);
            }
            let before = (on("CROWD") && !game.map_open && game.aloft().is_none() && rng.below(4) != 0).then(|| {
                let many = 1 + rng.below(4) as usize;
                game.crowd(many, &mut rng)
            });
            // What he wears for this picture alone: who is seen in it is asked with it on.
            let bare = game.fighters[0].kit.gear;
            if on("TUBES") && !game.map_open {
                let gear = &mut game.fighters[0].kit.gear;
                let night = game.config.dark > 0.0;
                if night && rng.below(3) > 0 && rng.below(8) > 0 {
                    let kind = DIGITAL + rng.below(u32::from(FUSED)) as u8;
                    (gear.has[NIGHT], gear.before, gear.charge) = (kind, Before::Night, night_sights::lasts(kind));
                } else if rng.below(8) == 0 {
                    (gear.has[EYES], gear.before) = (SHADES, Before::Shades);
                }
            }
            let wears = game.fighters[0].kit.gear;
            let wears = match wears.before { Before::Night => i32::from(wears.has[NIGHT]), Before::Shades => 10, Before::Nothing => 0 };
            let hidden = people_shown(&game).iter().any(|s| s.part < 0.5);
            // Whoever puts people there himself need not wait for them: he takes his looks from the whole of a match.
            let gap = if on("CROWD") { 260 } else if on("THINGS") { 40 } else if hidden { 6 } else { 20 };
            let there = in_picture(&game);
            let dead = dead_in_picture(&game);
            let lies = there.iter().any(|s| s.0 == SightKind::Thing);
            let someone = !dead.is_empty() || there.iter().any(|s| s.0 == SightKind::Person);
            // Looks that follow each other show nearly the same.
            if !game.map_open && game.aloft().is_none() && (game.step >= last + gap || last == 0) && (if on("THINGS") { lies || rng.below(400) == 0 } else { someone || hidden || rng.below(4) == 0 }) {
                // Only now the scenery is drawn: who is told everything needs no more of a picture than its signs.
                game.signs_only = false;
                let taken = game.frame();
                game.signs_only = true;
                if let Some(clean) = &mut clean {
                    clean.write_all(&taken.rgb[below..])?;
                }
                let seen = if through_a_stream { streamed(&taken, 10.0) } else { taken };
                rgb.write_all(&seen.rgb[below..])?;
                let of = |kind: SightKind| there.iter().filter(|s| s.0 == kind).map(|s| [s.1, s.2, s.3]).collect::<Vec<_>>();
                writeln!(told, "{}", serde_json::json!({"wears": wears, "dark": game.config.dark, "people": of(SightKind::Person), "things": of(SightKind::Thing), "dead": dead, "shown": people_shown(&game).iter().map(|s| serde_json::json!([s.x, s.y, s.metres, s.points, s.part, game.fighters[s.who].stance])).collect::<Vec<_>>(), "third": game.third, "ways": told_ways(&game), "seed": seed, "step": game.step}))?;
                (kept, last) = (kept + 1, game.step);
            }
            game.third = own;
            game.fighters[0].kit.gear = bare;
            if let Some(before) = before {
                game.as_before(before);
            }
            game.fighters.iter_mut().zip(stood).for_each(|(f, s)| f.stance = s);
            let now = game.mixer.heard.len();
            let shown = player.turn_of(&mut game, &mut Numb, &frame, &audio, known, all, false)?;
            (frame, audio, known) = (shown.frame, shown.audio, now);
        }
        eprintln!("match {seed}: {kept} looks in {} steps", game.step);
    }
    Ok(())
}
