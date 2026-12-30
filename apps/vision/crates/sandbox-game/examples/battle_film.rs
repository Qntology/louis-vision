//! Plays a match of our own island as the app does and hands out every step of it: `battle_film SEED RULES [LEVEL]`, RULES `official_like`, `official_screen` or `official_close`.
//! To the standard output for every step of 1/30 s: the picture (1024x576, 3 bytes a point), the number of samples as four bytes, the samples
//! (32 kHz, left and right in turn, 16 bits). To the error output how it ended. scripts/film_match.py of the benchmark harness makes a film of it.
//! BATTLE_TRUTH=FILE: beside it, a line for every step with who and what is in the picture and how it stands with the player.
//! The player has its own eyes and ears and does not wait, as in the matches that are counted; watching changes nothing.

use std::io::Write;

use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::senses::{people_shown, told_sights, SightKind};
use sandbox_game::battleground::survivor::{play_on, Pace, Survivor, Told};
use sandbox_game::battleground::world::films;
use sandbox_game::battleground::{Battle, BattleConfig, Level};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (seed, rules) = (args[1].parse::<u64>()?, args[2].as_str());
    anyhow::ensure!(matches!(rules, "official_like" | "official_screen" | "official_close"), "RULES is official_like, official_screen or official_close, not {rules}");
    let level = Level::from_id(args.get(3).map_or("high", String::as_str)).expect("low, middle, high");
    let kind = match rules { "official_close" => BattleConfig::official_close(), _ => BattleConfig { official_screen: rules == "official_screen", ..BattleConfig::official_like() } };
    let config = BattleConfig { bots_play: level, streamed: true, ..kind };
    let mut senses = Learned::own(&lv_core::device::select_device()?)?;
    let (mut game, mut player) = (Battle::new(seed, config), Survivor::of(&config));
    player.pace = Some(Pace { always: 33, eyes: 40, ear: 37 });
    let mut out = std::io::BufWriter::with_capacity(1 << 22, std::io::stdout());
    let mut truth = std::env::var_os("BATTLE_TRUTH").map(|file| std::fs::File::create(file).map(std::io::BufWriter::new)).transpose()?;
    films(Box::new(move |game, sound| {
        if let Some(truth) = &mut truth {
            let of = |kind: SightKind| told_sights(game, kind).iter().map(|s| [s.right, s.up]).collect::<Vec<_>>();
            let (me, near) = (game.player(), people_shown(game).iter().map(|s| (s.metres, s.part)).collect::<Vec<_>>());
            let said = serde_json::json!({"step": game.step, "people": of(SightKind::Person), "things": of(SightKind::Thing), "shown": near, "armed": me.armed, "mag": me.mag, "health": me.health, "map_open": game.map_open, "aiming": game.aiming, "aloft": game.aloft()});
            writeln!(truth, "{said}").and_then(|()| if game.over() { truth.flush() } else { Ok(()) }).expect("the truth can be written");
        }
        let sound: Vec<u8> = sound.iter().flat_map(|v| v.to_le_bytes()).collect();
        let ok = out.write_all(&game.clear_frame().rgb).and_then(|()| out.write_all(&(sound.len() as u32 / 2).to_le_bytes())).and_then(|()| out.write_all(&sound)).and_then(|()| if game.over() { out.flush() } else { Ok(()) });
        ok.expect("somebody reads what is filmed");
    }));
    play_on(&mut game, &mut player, &mut senses, u64::MAX, Told::default(), false).map_err(anyhow::Error::msg)?;
    let t = game.truth();
    eprintln!("[FILM] seed {seed} {rules} {level:?}: place {}, kills {}, points {}, {:.1} s, step {}", t.place, t.kills, t.points, t.survival_s, t.step);
    Ok(())
}
