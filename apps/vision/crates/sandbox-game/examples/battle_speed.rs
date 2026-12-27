//! How long a step, a picture and a second of sound of the `battleground` take.

use std::time::Instant;

use sandbox_game::battleground::{Battle, BattleConfig, StepInput};

fn main() {
    let mut game = Battle::new(7000, BattleConfig::default());
    let begun = Instant::now();
    for _ in 0..20 {
        game.act(&[StepInput::wait(60)]).expect("a lawful act");
        game.fighters[0].health = 100.0;
    }
    let acts = begun.elapsed().as_secs_f64() * 1000.0;
    let begun = Instant::now();
    for _ in 0..20 {
        std::hint::black_box(game.frame());
    }
    let frame = begun.elapsed().as_secs_f64() * 1000.0 / 20.0;
    game.map_open = true;
    let begun = Instant::now();
    for _ in 0..20 {
        std::hint::black_box(game.frame());
    }
    let map = begun.elapsed().as_secs_f64() * 1000.0 / 20.0;
    print!("the open map {map:.1} ms, ");
    println!("a picture {frame:.1} ms, a step {:.3} ms", (acts - 20.0 * frame) / 1200.0);
}
