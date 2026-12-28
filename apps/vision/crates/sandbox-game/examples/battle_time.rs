//! Where the time of one look goes: `battle_time MODEL_FOLDER [LOOKS]`. The game that does not wait goes on for as long.

use std::time::Instant;

use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::player::read_signs;
use sandbox_game::battleground::senses::Senses;
use sandbox_game::battleground::{Battle, BattleConfig, StepInput};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let looks: usize = args.get(2).and_then(|n| n.parse().ok()).unwrap_or(40);
    let device = lv_core::device::select_device()?;
    let mut all = [("the quick eye on the card", Learned::own(&device)?), ("the quick eye on the processor", Learned::own(&candle_core::Device::Cpu)?), ("the eyes over EmbeddingGemma 2", Learned::patient(args[1].as_ref(), &device)?)];
    let mut game = Battle::new(7000, BattleConfig::default());
    let mut spent: Vec<(&str, Vec<f32>)> = Vec::new();
    let since = |begun: Instant| begun.elapsed().as_secs_f32() * 1000.0;
    let mut add = |name, ms: f32| {
        match spent.iter_mut().find(|(n, _)| *n == name) {
            Some((_, all)) => all.push(ms),
            None => spent.push((name, vec![ms])),
        }
    };
    for look in 0..looks + 5 {
        let shown = game.act(&[StepInput { dx: 40, ..StepInput::hold(&["w"], 15) }]).map_err(anyhow::Error::msg)?;
        game.fighters[0].health = 100.0;
        let begun = Instant::now();
        std::hint::black_box(game.frame());
        if look >= 5 {
            add("drawing (the official benchmark draws by itself)", since(begun));
        }
        let begun = Instant::now();
        std::hint::black_box(read_signs(&shown.frame));
        if look >= 5 {
            add("signs", since(begun));
        }
        for (name, senses) in &mut all {
            let begun = Instant::now();
            std::hint::black_box(senses.look_at_picture(&shown.frame));
            if look >= 5 {
                add(name, since(begun));
            }
        }
        let begun = Instant::now();
        std::hint::black_box(all[0].1.listen_to_piece(&shown.audio));
        if look >= 5 {
            add("a piece of sound", since(begun));
        }
    }
    for (name, mut all) in spent {
        all.sort_by(f32::total_cmp);
        println!("{name}: middle {:.1} ms, 95% {:.1} ms", all[all.len() / 2], all[all.len() * 95 / 100]);
    }
    Ok(())
}
