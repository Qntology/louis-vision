//! How many of the bots are left after 1, 3, 5, 10, 14 and 20 minutes when no player is there: `battle_curve FIRST TIMES [LEVEL]`, rules like the official game's.

use rayon::prelude::*;
use sandbox_game::battleground::{Battle, BattleConfig, Level};

const AT: [u32; 6] = [60, 180, 300, 600, 840, 1200];

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (first, times) = (args[1].parse::<u64>().unwrap(), args[2].parse::<u64>().unwrap());
    let mut config = BattleConfig::official_like();
    if let Some(level) = args.get(3) {
        config.bots_play = Level::from_id(level).expect("a level");
    }
    if let Some(wait) = args.get(4) {
        config.first_wait_s = wait.parse().expect("seconds");
    }
    let all: Vec<Vec<u32>> = (first..first + times).into_par_iter().map(|seed| Battle::left_after(seed, config, &AT)).collect();
    for (k, s) in AT.iter().enumerate() {
        let left: Vec<u32> = all.iter().map(|one| one[k]).collect();
        println!("after {s} s: {:.0} of 99 left ({} to {})", left.iter().sum::<u32>() as f32 / left.len() as f32, left.iter().min().unwrap(), left.iter().max().unwrap());
    }
}
