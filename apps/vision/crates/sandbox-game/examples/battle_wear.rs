//! What is worn before the eyes and on the ears, in numbers: `battle_wear eyes FIRST SEEDS`, `ears`, and `hears` for what the
//! learned ears of the player make of it. Duels of two bots who are alike but for it, in every scene.

use sandbox_game::battleground::ear_wear_drills::{table, Case};
use sandbox_game::battleground::earwear::{CHEAP, HEADSET, WIRELESS};
use sandbox_game::battleground::wear::{Before, EARS, EYES, SHADES};
use sandbox_game::battleground::wear_drills::{wins, Dress, Scene};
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
