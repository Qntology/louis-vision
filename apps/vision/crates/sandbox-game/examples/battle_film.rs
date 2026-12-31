//! Plays a match of our own island as the app does and hands out every step of it: `battle_film SEED RULES [LEVEL]`, RULES `official_like`, `official_screen` or `official_close`.
//! To the standard output for every step of 1/30 s: the picture (1024x576, 3 bytes a point), the number of samples as four bytes, the samples
//! (32 kHz, left and right in turn, 16 bits). To the error output how it ended. scripts/film_match.py of the benchmark harness makes a film of it.
//! BATTLE_TRUTH=FILE: beside it, a line for every step with who and what is in the picture and how it stands with the player.
//! BATTLE_DEPTH=FILE: beside it, for every third step of BATTLE_DEPTH_STEPS (`600-900,4000-4300`), how far everything is by SGBM from two pictures
//! 0.57 m apart: the step, width and height as four bytes each, then metres as f32, not a number where it cannot tell. It is made for the film: the
//! player has one eye and does not use it.
//! The player has its own eyes and ears and does not wait, as in the matches that are counted; watching changes nothing.

use std::io::Write;

use lv_spatial::frame::Rgb;
use lv_spatial::stereo::{sgbm, SgbmCfg, StereoRig};
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::senses::{people_shown, told_sights, SightKind};
use sandbox_game::battleground::survivor::{play_on, Pace, Survivor, Told};
use sandbox_game::battleground::view::View;
use sandbox_game::battleground::world::films;
use sandbox_game::battleground::{Battle, BattleConfig, Level};

const BASE_M: f32 = 0.57;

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
    let mut depth = std::env::var_os("BATTLE_DEPTH").map(|file| std::fs::File::create(file).map(std::io::BufWriter::new)).transpose()?;
    let spans: Vec<(u64, u64)> = std::env::var("BATTLE_DEPTH_STEPS").unwrap_or_default().split(',').filter_map(|s| s.split_once('-')).map(|(a, b)| Ok::<_, std::num::ParseIntError>((a.parse()?, b.parse()?))).collect::<Result<_, _>>()?;
    films(Box::new(move |game, sound| {
        if let Some(depth) = depth.as_mut().filter(|_| game.step % 3 == 0 && spans.iter().any(|s| (s.0..s.1).contains(&game.step))) {
            let (both, focal_px) = View::by_two_eyes(game, BASE_M);
            let [a, b] = both.map(|f| Rgb::new(f.width, f.height, f.rgb));
            let cfg = SgbmCfg { min_depth_m: 1.2, max_depth_m: 60.0, min_texture: 0.5, max_rel_sigma: 0.5, ..SgbmCfg::default() };
            let d = sgbm(&a, &b, &StereoRig { focal_px, baseline_m: BASE_M, subpixel_px: 0.25 }, &cfg, None).expect("two pictures of one size").depth;
            let head = [game.step as u32, d.width as u32, d.height as u32].into_iter().flat_map(u32::to_le_bytes);
            let metres = (0..d.height).flat_map(|y| (0..d.width).map(move |x| (x, y))).flat_map(|(x, y)| d.at(x, y).to_le_bytes());
            depth.write_all(&head.chain(metres).collect::<Vec<u8>>()).and_then(|()| depth.flush()).expect("the depth can be written");
        }
        if let Some(truth) = &mut truth {
            let of = |kind: SightKind| told_sights(game, kind).iter().map(|s| [s.right, s.up]).collect::<Vec<_>>();
            let (me, near) = (game.player(), people_shown(game).iter().map(|s| (s.metres, s.part)).collect::<Vec<_>>());
            // From where the picture is taken, and whether anything solid stands within thirty metres of him to stop a round, in sixteen directions.
            let (eye, cam) = (me.eye(), game.camera());
            let cover = (0..16).map(|k| k as f32 * std::f32::consts::TAU / 16.0).map(|w| game.first_solid([me.x, me.y + 0.6, me.z], [w.sin(), 0.0, w.cos()], 30.0)).collect::<Vec<_>>();
            let said = serde_json::json!({"third": game.third, "behind": (cam[0] - eye[0]).hypot(cam[2] - eye[2]), "stance": me.stance, "at": [me.x, me.z], "yaw": me.yaw, "cover": cover, "outside": game.next_zone.outside(me.x, me.z), "step": game.step, "people": of(SightKind::Person), "things": of(SightKind::Thing), "shown": near, "armed": me.armed, "mag": me.mag, "health": me.health, "map_open": game.map_open, "aiming": game.aiming, "aloft": game.aloft()});
            writeln!(truth, "{said}").and_then(|()| if game.over() { truth.flush() } else { Ok(()) }).expect("the truth can be written");
        }
        // Only the truth is asked for: nothing is drawn for a film nobody makes.
        if std::env::var_os("BATTLE_NO_FILM").is_some() {
            return;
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
