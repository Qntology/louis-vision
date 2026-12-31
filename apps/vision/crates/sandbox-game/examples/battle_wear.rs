//! What is worn before the eyes and on the ears, in numbers: `battle_wear eyes FIRST SEEDS`, `ears`, `lamps` for what it does to
//! put the lamp of a room out, and `hears` for what the
//! learned ears of the player make of it. Duels of two bots who are alike but for it, in every scene.

use sandbox_game::battleground::ear_wear_drills::{table, Case};
use sandbox_game::battleground::earwear::{CHEAP, HEADSET, WIRELESS};
use sandbox_game::battleground::wear::{Before, EARS, EYES, SHADES};
use sandbox_game::battleground::wear_drills::{lamp_out, wins, Dress, Scene};
use sandbox_game::battleground::SoundKind;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let (first, seeds): (u64, u64) = (args[2].parse()?, args[3].parse()?);
    let on_ears = [("bare ears", 0), ("cheap earpieces", CHEAP), ("wireless", WIRELESS), ("headset", HEADSET)];
    if args[1] == "hears" {
        let cases = [(SoundKind::Run, vec![8.0, 20.0, 35.0, 50.0, 62.0]), (SoundKind::Walk, vec![6.0, 14.0, 26.0]), (SoundKind::Reload, vec![6.0, 14.0, 26.0]), (SoundKind::Shot, vec![20.0, 60.0, 150.0])];
        for fires in [false, true] {
            for (kind, far) in &cases {
                for metres in far.iter().filter(|m| !fires || *kind == SoundKind::Run && **m < 40.0) {
                    for (name, worn) in on_ears {
                        let (knows, wrong, off, times) = table(first, seeds, worn, Case { kind: *kind, metres: *metres, fires });
                        let part = knows as f32 / seeds as f32;
                        println!("{:8} {metres:4} m{} {name:16} knows {knows:3} of {seeds} (+- {:.1}), elsewhere {wrong:3}, off {off:4.0} degrees, {times:.2} times as far", format!("{kind:?}"), if fires { ", firing" } else { "" }, (part * (1.0 - part) * seeds as f32).sqrt());
                    }
                }
            }
        }
        return Ok(());
    }
    if args[1] == "lamps" {
        let all: Vec<_> = (first..first + seeds).filter_map(lamp_out).collect();
        let sum = |f: &dyn Fn(&sandbox_game::battleground::wear_drills::LampOut) -> f32| all.iter().map(f).sum::<f32>();
        // By houses, for the lines into one of them are not apart from each other.
        let off = |f: &dyn Fn(&sandbox_game::battleground::wear_drills::LampOut) -> (f32, f32)| {
            let (n, of) = (sum(&|a| f(a).0), sum(&|a| f(a).1));
            let part = n / of.max(1.0);
            (part * 100.0, all.iter().map(|a| (f(a).0 - part * f(a).1).powi(2)).sum::<f32>().sqrt() / of.max(1.0) * 100.0)
        };
        println!("{} houses at night, {} lines from outside into a room", all.len(), sum(&|a| a.lines as f32));
        let say = |name: &str, (part, off): (f32, f32)| println!("{name:60} {part:5.1} +- {off:.1} of a hundred");
        say("seen from outside while the lamp burns", off(&|a| (a.lit as f32, a.lines as f32)));
        say("seen from outside when it is out", off(&|a| (a.out as f32, a.lines as f32)));
        say("bots told by a silenced round into the lamp", off(&|a| (a.told[0] as f32, a.bots as f32)));
        say("bots told by the same round without a lamp there", off(&|a| (a.told[1] as f32, a.bots as f32)));
        println!("time to know him, of that by day: {:.2} lit, {:.2} dark", sum(&|a| a.slow[0]) / all.len() as f32, sum(&|a| a.slow[1]) / all.len() as f32);
        return Ok(());
    }
    let dresses: Vec<(&str, Dress)> = match args[1].as_str() {
        "eyes" => {
            let shades = Dress::with(EYES, SHADES, Before::Shades);
            vec![("nothing", Dress::default()), ("dark glasses", shades), ("dark glasses, kept on", shades.kept())]
        }
        "ears" => on_ears.iter().map(|(name, kind)| (*name, Dress::with(EARS, *kind, Before::Nothing)))
            .chain([("headset, other helmet 3", Dress { others_helmet: 3, ..Dress::with(EARS, HEADSET, Before::Nothing) }), ("nothing, other helmet 3", Dress { others_helmet: 3, ..Dress::default() })]).collect(),
        other => return Err(format!("{other}?").into()),
    };
    for (name, dress) in dresses {
        for scene in Scene::ALL {
            let (part, off, ended) = wins(first, seeds, scene, dress);
            println!("{name:24} {:28} wins {:5.1} +- {:.1} of {ended}", format!("{scene:?}"), part * 100.0, off * 100.0);
        }
    }
    Ok(())
}
