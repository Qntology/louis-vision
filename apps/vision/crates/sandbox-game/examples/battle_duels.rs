//! Who wins when bots of two levels meet: `battle_duels DUELS`. Every pair starts at the same distances and places.

use sandbox_game::battleground::{Battle, BattleConfig, Level};

fn main() {
    let duels: u64 = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(100);
    let levels = [Level::Low, Level::Middle, Level::High];
    for (n, a) in levels.iter().enumerate() {
        for b in &levels[n..] {
            let mut line = format!("{a:?} against {b:?}:");
            for (near, wide) in [(12.0f32, 13.0f32), (25.0, 20.0), (45.0, 35.0)] {
                let ends: Vec<_> = (0..duels)
                    .map(|seed| Battle::new(seed, BattleConfig { size_m: 220.0, bots: 2, first_wait_s: 600.0, ..BattleConfig::default() }).duel(*a, *b, near + wide * (seed % 7) as f32 / 7.0))
                    .collect();
                let won = |who: usize| ends.iter().filter(|e| **e == Some(who)).count();
                line += &format!("  {near:.0}-{:.0} m: {} to {}, {} open", near + wide, won(1), won(2), ends.iter().filter(|e| e.is_none()).count());
            }
            println!("{line}");
        }
    }
}
