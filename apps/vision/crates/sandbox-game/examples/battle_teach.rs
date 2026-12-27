//! The teacher from above: `battle_teach FIRST TIMES FUTURES OUT.jsonl [ADVICE.json]`.
//! Plays duels of every level, stops at choices of the player, copies the whole island and tries every order in the
//! copies with other dice. A line for every choice: what the PLAYER knew, and the mean worth of every order.

use std::io::Write;

use sandbox_game::battleground::advice::{Advice, Order};
use sandbox_game::battleground::drills::duel;
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::{Battle, Level};

const TOLD: Told = Told { people: true, things: true, ways: true, sounds: true };
/// Steps a copy is played on.
const AHEAD: u64 = 30 * 12;

fn over(game: &Battle) -> bool {
    !game.player().alive || !game.fighters[1].alive
}

fn worth(game: &Battle) -> f32 {
    let (me, he) = (game.player(), &game.fighters[1]);
    let mine = if me.alive { 0.7 + 0.3 * me.health / 100.0 } else { 0.0 };
    let his = if he.alive { 0.7 + 0.3 * he.health / 100.0 } else { 0.0 };
    mine - his
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (first, times, futures) = (args[1].parse::<u64>()?, args[2].parse::<u64>()?, args[3].parse::<u64>()?);
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[4])?);
    let advice: Option<std::sync::Arc<Advice>> = args.get(5).map(|p| anyhow::Ok(std::sync::Arc::new(serde_json::from_slice(&std::fs::read(p)?)?))).transpose()?;
    let mut dice = first.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut roll = |n: u64| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice >> 20) % n
    };
    for seed in first..first + times {
        for level in [Level::Low, Level::Middle, Level::High] {
            let Ok(mut game) = duel(seed, level) else { continue };
            let mut player = Survivor::advised(advice.clone());
            while game.step < 30 * 60 && !over(&game) {
                let step = |game: &mut Battle, player: &mut Survivor| play_on(game, player, &mut Numb, game.step + 1, TOLD, false).map_err(anyhow::Error::msg);
                // Would this look end in a choice? One of four is looked into.
                if roll(4) == 0 {
                    let (mut g, mut p) = (game.clone(), player.clone());
                    step(&mut g, &mut p)?;
                    if let Some(knew) = p.knew {
                        let (mut worths, mut each) = (Vec::new(), Vec::new());
                        for order in Order::ALL {
                            let mut ends = Vec::new();
                            for future in 0..futures {
                                let (mut g, mut p) = (game.clone(), player.clone());
                                g.other_dice(seed * 1000 + game.step * 7 + future);
                                p.told_to = Some(order);
                                step(&mut g, &mut p)?;
                                while g.step < game.step + AHEAD && !over(&g) {
                                    step(&mut g, &mut p)?;
                                }
                                ends.push(worth(&g));
                            }
                            worths.push(ends.iter().sum::<f32>() / futures as f32);
                            each.push(ends);
                        }
                        writeln!(out, "{}", serde_json::json!({ "seed": seed, "level": level, "step": game.step, "knew": knew.to_vec(), "worth": worths, "each": each }))?;
                    }
                }
                // Now and then something else is done, so that the pupil also learns from where that leads.
                player.told_to = (roll(5) == 0).then(|| Order::ALL[roll(9) as usize]);
                step(&mut game, &mut player)?;
                player.told_to = None;
            }
        }
        out.flush()?;
    }
    Ok(())
}
