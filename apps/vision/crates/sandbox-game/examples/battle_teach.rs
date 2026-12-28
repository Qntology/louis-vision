//! The teacher from above: `battle_teach FIRST TIMES FUTURES OUT.jsonl duels|crowds|matches [ADVICE.json]`.
//! Plays duels, or whole matches against 99, of every level, stops at choices of the player, copies the whole island and tries every order in the
//! copies with other dice. A line for every choice: what the PLAYER knew, and the mean worth of every order.

use std::io::Write;

use sandbox_game::battleground::advice::{Advice, Order};
use sandbox_game::battleground::drills::{among, duel};
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::{Battle, BattleConfig, Level};

const TOLD: Told = Told { people: true, things: true, ways: true, sounds: true };
/// Steps a copy is played on.
const AHEAD: [u64; 2] = [30 * 12, 30 * 25];

fn over(game: &Battle, whole: bool) -> bool {
    !game.player().alive || if whole { game.over() } else { game.fighters[1..].iter().all(|f| !f.alive) }
}

fn worth(game: &Battle, whole: bool) -> f32 {
    let (me, he) = (game.player(), &game.fighters[1]);
    let mine = if me.alive { 0.7 + 0.3 * me.health / 100.0 } else { 0.0 };
    if whole || game.fighters.len() > 2 {
        // A kill is a point; to be alive when others fall is worth more than one.
        return mine + 0.5 * me.kills as f32;
    }
    let his = if he.alive { 0.7 + 0.3 * he.health / 100.0 } else { 0.0 };
    mine - his
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let (first, times, futures) = (args[1].parse::<u64>()?, args[2].parse::<u64>()?, args[3].parse::<u64>()?);
    let mut out = std::io::BufWriter::new(std::fs::File::create(&args[4])?);
    let advice: Option<std::sync::Arc<Advice>> = args.get(6).map(|p| anyhow::Ok(std::sync::Arc::new(serde_json::from_slice(&std::fs::read(p)?)?))).transpose()?;
    let whole = args[5] == "matches";
    let ahead = AHEAD[usize::from(whole)];
    let (longest, one_of) = if whole { (30 * 1500, 12) } else { (30 * 60, 4) };
    let mut dice = first.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut roll = |n: u64| {
        dice ^= dice << 13;
        dice ^= dice >> 7;
        dice ^= dice << 17;
        (dice >> 20) % n
    };
    for seed in first..first + times {
        for level in [Level::Low, Level::Middle, Level::High] {
            let made = if whole { Ok(Battle::new(seed, BattleConfig { bots_play: level, ..BattleConfig::default() })) } else if args[5] == "crowds" { among(seed, level, 2 + (seed % 3) as u32) } else { duel(seed, level) };
            let Ok(mut game) = made else { continue };
            let mut player = Survivor::advised(advice.clone());
            while game.step < longest && !over(&game, whole) {
                let step = |game: &mut Battle, player: &mut Survivor| play_on(game, player, &mut Numb, game.step + 1, TOLD, false).map_err(anyhow::Error::msg);
                // Would this look end in a choice? One of some is looked into.
                if roll(one_of) == 0 {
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
                                while g.step < game.step + ahead && !over(&g, whole) {
                                    step(&mut g, &mut p)?;
                                }
                                ends.push(worth(&g, whole) - if whole || game.fighters.len() > 2 { 0.5 * game.player().kills as f32 } else { 0.0 });
                            }
                            worths.push(ends.iter().sum::<f32>() / futures as f32);
                            each.push(ends);
                        }
                        writeln!(out, "{}", serde_json::json!({ "seed": seed, "level": level, "step": game.step, "knew": knew.to_vec(), "worth": worths, "each": each }))?;
                    }
                }
                // Now and then something else is done, so that the pupil also learns from where that leads.
                player.told_to = (roll(5) == 0).then(|| Order::ALL[roll(12) as usize]);
                step(&mut game, &mut player)?;
                player.told_to = None;
            }
        }
        out.flush()?;
    }
    Ok(())
}
