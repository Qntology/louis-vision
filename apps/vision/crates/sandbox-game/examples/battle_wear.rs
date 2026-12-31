//! What is worn before the eyes and on the ears, in numbers: `battle_wear eyes FIRST SEEDS`. Duels of two bots who are alike but for it, in every scene.

use sandbox_game::battleground::wear::{Before, EYES, SHADES};
use sandbox_game::battleground::wear_drills::{wins, Dress, Scene};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let (first, seeds): (u64, u64) = (args[2].parse()?, args[3].parse()?);
    let dresses: Vec<(&str, Dress)> = match args[1].as_str() {
        "eyes" => {
            let shades = Dress::with(EYES, SHADES, Before::Shades);
            vec![("nothing", Dress::default()), ("dark glasses", shades), ("dark glasses, kept on", shades.kept())]
        }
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
