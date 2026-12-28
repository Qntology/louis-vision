//! What the official-like match shows, to look at: `battle_views SEED FOLDER` writes the near map from the parachute, a street with a car, the wheel,
//! and the scope, clean and as a stream leaves it.

use std::io::Write;

use sandbox_game::battleground::video::streamed;
use sandbox_game::battleground::{Battle, BattleConfig, Repeat, StepInput};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let folder = std::path::PathBuf::from(&args[2]);
    std::fs::create_dir_all(&folder)?;
    let save = |name: &str, f: &sandbox_game::render::GameFrame| -> std::io::Result<()> {
        let mut out = std::fs::File::create(folder.join(format!("{name}.ppm")))?;
        write!(out, "P6\n{} {}\n255\n", f.width, f.height)?;
        out.write_all(&f.rgb)
    };
    let mut game = Battle::new(args[1].parse()?, BattleConfig::official_like());
    let near = game.act(&[StepInput::wait(290), StepInput::hold(&["f"], 1), StepInput::hold(&["m"], 1), StepInput { scroll: 1, ..StepInput::wait(1) }])?;
    save("near_map", &near.frame)?;
    game.act(&[StepInput::hold(&["m"], 1), StepInput::wait(200)])?;
    while game.aloft().is_some() {
        game.act(&[StepInput::hold(&["LeftShift"], 60)])?;
    }
    let car = game.cars[0];
    let me = &mut game.fighters[0];
    (me.x, me.z, me.yaw, me.health) = (car.x - 7.0 * car.yaw.cos(), car.z + 7.0 * car.yaw.sin(), car.yaw + 1.57, 100.0);
    (me.y, me.armed, me.mag, me.spare, me.scope) = (game.land.height(car.x, car.z), true, 30, 60, true);
    save("street", &game.frame())?;
    save("street_streamed", &streamed(&game.frame(), 10.0))?;
    let aim = StepInput { buttons: vec!["1".into()], repeat: Repeat(15), ..Default::default() };
    save("scope", &game.act(&[aim])?.frame)?;
    game.drives = Some(0);
    save("wheel", &game.act(&[StepInput::hold(&["w"], 90)])?.frame)?;
    Ok(())
}
