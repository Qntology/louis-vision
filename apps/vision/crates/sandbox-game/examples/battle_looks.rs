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
//! FIELD: by the rules of the field: through the camera on his chest, made straight again as the player does it before its eye gets the picture. In every
//! other look they wear bands of some sides, so that the eye learns to go by neither.
//!
//! Through that camera much is there that leaves nothing in the picture: in a black corner, in a window burnt white, in the smear of a turn. The same look is
//! drawn once more without people and things, and where that changes nothing nobody is said to be (`unseen` counts them).
//!
//! THINGS: looks with things in them, and a few without: of looks with people put into them few show what lies on a floor.
//!
//! MAP: in a raid on this map instead of on the island, with FIELD; `MAP=all`: on each of them in turn. Somebody who is told the truth runs it.
//!
//! `OUT.rgb`: the rows below the sky, 1024x448. `OUT.jsonl`: people and things (x, y of the whole picture, metres), open ways, seed, step.

use std::io::Write;

use sandbox_game::battleground::island_eyes::{PATCH, SKY_ROWS};
use sandbox_game::battleground::bodycam_eyes::{for_the_eye, level_on};
use sandbox_game::battleground::senses::{turn_to, dead_in_picture, in_picture, people_shown, told_ways, Numb, SightKind};
use sandbox_game::battleground::survivor::{Survivor, Told};
use sandbox_game::battleground::maps::Map;
use sandbox_game::battleground::raid_player::Runner;
use sandbox_game::battleground::night_sights::{self, DIGITAL, FUSED};
use sandbox_game::battleground::video::streamed;
use sandbox_game::battleground::wear::{Before, EYES, NIGHT, SHADES};
use sandbox_game::battleground::{Battle, BattleConfig, Level, FRAME_W};
use sandbox_game::render::GameFrame;
use sandbox_world::rng::Rng;

/// Where a turn from the aim lies in the picture made straight.
fn in_the_straight((right, up): (f32, f32), pitch: f32) -> (f32, f32) {
    let a = right.tan();
    (512.0 + 512.0 * a, 288.0 - 512.0 * ((up + pitch).tan() * (1.0 + a * a).sqrt() - pitch.tan()))
}

/// Whether something as large as that at a place makes a difference between two pictures, more than there is all about it.
fn leaves_a_mark(with: &GameFrame, without: &GameFrame, (x, y): (f32, f32), (wide, high): (f32, f32)) -> bool {
    const BLOCK: i32 = 4;
    // Of the light in a square: blurred and squeezed, single points are nothing.
    let differs = |cx: i32, cy: i32| -> f32 {
        let mut sum = 0i32;
        for (dx, dy) in (0..BLOCK).flat_map(|a| (0..BLOCK).map(move |b| (a, b))) {
            let (px, py) = ((cx + dx).clamp(0, with.width as i32 - 1) as u32, (cy + dy).clamp(0, with.height as i32 - 1) as u32);
            let (a, b) = (with.pixel(px, py), without.pixel(px, py));
            sum += (0..3).map(|k| i32::from(a[k]) - i32::from(b[k])).sum::<i32>();
        }
        (sum as f32 / (3 * BLOCK * BLOCK) as f32).abs()
    };
    let (w, h) = (wide.clamp(4.0, 60.0) as i32, high.clamp(4.0, 90.0) as i32);
    let (x, y) = (x as i32, y as i32);
    let inside = (-w..w).step_by(BLOCK as usize).flat_map(|a| (-h..h).step_by(BLOCK as usize).map(move |b| (a, b)));
    let marks = inside.filter(|(a, b)| differs(x + a, y + b) > SEEN).count();
    // A far one is a square or two; of a near one a single square is nothing.
    marks as f32 >= (0.05 * (4 * w * h) as f32 / (BLOCK * BLOCK) as f32).max(1.0)
}

/// Steps of 255 by which a square of the picture must be lighter or darker. Less is lost in a stream.
const SEEN: f32 = 6.0;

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
        let config = if on("FIELD") { BattleConfig::field() } else if on("NOW") { BattleConfig::official_close() } else if like { BattleConfig::official_like() } else { BattleConfig::default() };
        let dark = if on("DARKS") { [0.0, 0.0, 0.0, 0.0, 0.0, 0.5, 0.7, 1.0, 1.0, 1.0][(seed % 10) as usize] } else { 0.0 };
        let map = std::env::var("MAP").ok().map(|m| if m == "all" { Map::ALL[(seed / 10 % 6) as usize] } else { Map::from_id(&m).expect("the name of a map") });
        let mut game = Battle::new(seed, if let Some(map) = map { BattleConfig::raid_on(map, dark) } else { BattleConfig { bots_play: level, green: on("GREEN") || on("NOW") || on("FIELD"), close: on("CLOSE") || on("NOW") || on("FIELD"), strange: on("STRANGE"), graded: on("GRADED") || on("FIELD"), dark, official_screen: on("OFFICIAL") || on("NOW") || on("FIELD"), ..config } });
        let mut runner = map.map(|_| Runner::default());
        game.third &= map.is_none();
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
            // Bands are for this picture alone as well. No mosaic: the eye never gets a picture with one (mosaic.rs).
            let bands = game.fighters.iter().map(|f| f.side).collect::<Vec<_>>();
            if on("FIELD") {
                let banded = rng.below(2) == 0;
                game.fighters.iter_mut().skip(1).for_each(|f| f.side = if banded { 1 + rng.below(6) as u8 } else { 0 });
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
                let seen = if through_a_stream { streamed(&taken, 10.0) } else { taken.clone() };
                // Made straight as the player makes it, by the gauge on the picture as it came.
                let level = game.worn_camera().and_then(|_| level_on(&seen).or_else(|| level_on(&taken)));
                let seen = level.map_or(seen.clone(), |level| for_the_eye(&seen, &level, game.looks_up()));
                rgb.write_all(&seen.rgb[below..])?;
                let marked: Vec<bool> = if on("FIELD") && !there.is_empty() {
                    let (alive, loot, lying) = (game.fighters.iter().map(|f| f.alive).collect::<Vec<_>>(), game.loot.iter().map(|l| l.taken).collect::<Vec<_>>(), game.lying.iter().map(|l| l.taken).collect::<Vec<_>>());
                    game.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
                    game.loot.iter_mut().for_each(|l| l.taken = true);
                    game.lying.iter_mut().for_each(|l| l.taken = true);
                    game.signs_only = false;
                    let bare = game.frame();
                    game.signs_only = true;
                    game.fighters.iter_mut().zip(alive).for_each(|(f, was)| f.alive = was);
                    game.loot.iter_mut().zip(loot).for_each(|(l, was)| l.taken = was);
                    game.lying.iter_mut().zip(lying).for_each(|(l, was)| l.taken = was);
                    there.iter().map(|s| { let a_metre = 400.0 / s.3.max(0.5); let size = if s.0 == SightKind::Person { (0.3 * a_metre, 0.5 * a_metre) } else { (0.2 * a_metre, 0.15 * a_metre) }; leaves_a_mark(&taken, &bare, (s.1, s.2), size) }).collect()
                } else {
                    vec![true; there.len()]
                };
                let unseen = marked.iter().filter(|m| !**m).count();
                let there: Vec<_> = there.iter().zip(&marked).filter(|(_, m)| **m).map(|(s, _)| *s).collect();
                let straight = |x: f32, y: f32| if level.is_some() { in_the_straight(turn_to(&game, x, y), game.looks_up()) } else { (x, y) };
                let of = |kind: SightKind| there.iter().filter(|s| s.0 == kind).map(|s| { let (x, y) = straight(s.1, s.2); [x, y, s.3] }).collect::<Vec<_>>();
                writeln!(told, "{}", serde_json::json!({"wears": wears, "unseen": unseen, "dark": game.config.dark, "people": of(SightKind::Person), "things": of(SightKind::Thing), "dead": dead.iter().map(|d| { let (x, y) = straight(d.0, d.1); (x, y, d.2) }).collect::<Vec<_>>(), "shown": people_shown(&game).iter().map(|s| { let (x, y) = straight(s.x, s.y); serde_json::json!([x, y, s.metres, s.points, s.part, game.fighters[s.who].stance]) }).collect::<Vec<_>>(), "third": game.third, "ways": told_ways(&game), "seed": seed, "step": game.step}))?;
                (kept, last) = (kept + 1, game.step);
            }
            game.third = own;
            game.fighters[0].kit.gear = bare;
            if let Some(before) = before {
                game.as_before(before);
            }
            game.fighters.iter_mut().zip(stood).for_each(|(f, s)| f.stance = s);
            game.fighters.iter_mut().zip(bands).for_each(|(f, s)| f.side = s);
            if let Some(runner) = &mut runner {
                let act = runner.act(&game);
                game.act_unseen(&act)?;
                continue;
            }
            let now = game.mixer.heard.len();
            let shown = player.turn_of(&mut game, &mut Numb, &frame, &audio, known, all, false)?;
            (frame, audio, known) = (shown.frame, shown.audio, now);
        }
        eprintln!("match {seed}: {kept} looks in {} steps", game.step);
    }
    Ok(())
}
