//! How long a picture takes and whether it is the same picture as before: `battle_draw [LOOKS] [island|like|green|close] [FOLDER|villages]`.
//! `villages`: every look from among the houses of one.
//! The number at the end is made of every point of every picture: two programs that print the same one draw the same.

use std::time::Instant;

use sandbox_game::battleground::{Battle, BattleConfig, StepInput};

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let looks: usize = args.get(1).and_then(|n| n.parse().ok()).unwrap_or(60);
    let rules = args.get(2).map_or("island", String::as_str);
    let config = match rules {
        "island" => BattleConfig::default(),
        "close" => BattleConfig { green: true, close: true, ..BattleConfig::official_like() },
        "green" => BattleConfig { green: true, ..BattleConfig::official_like() },
        _ => BattleConfig::official_like(),
    };
    let (mut spent, mut again, mut sum) = (Vec::new(), Vec::new(), 0xcbf2_9ce4_8422_2325u64);
    for seed in 7000..7004u64 {
        let mut game = Battle::new(seed, config.clone());
        // Over every kind of ground: the player is set down somewhere else before every look.
        for look in 0..looks / 4 {
            let size = game.config.size_m;
            let at = |k: u64| (sandbox_core_hash(seed * 977 + look as u64 * 31 + k) % 10_000) as f32 / 10_000.0 * size * 0.8 + size * 0.1;
            game.set_down(at(1), at(2), (look as f32) * 0.7);
            if args.get(3).is_some_and(|a| a == "villages") {
                let v = game.land.villages[look % game.land.villages.len()];
                game.set_down(v.x + (at(1) / size - 0.5) * v.r, v.z + (at(2) / size - 0.5) * v.r, (look as f32) * 0.7);
            }
            game.act(&[StepInput::wait(1)]).map_err(anyhow::Error::msg)?;
            let begun = Instant::now();
            let frame = game.frame();
            spent.push(begun.elapsed().as_secs_f32() * 1000.0);
            // From the same place once more: what is kept about it is there now, as for somebody who walks.
            let begun = Instant::now();
            let _ = game.frame();
            again.push(begun.elapsed().as_secs_f32() * 1000.0);
            for v in &frame.rgb {
                sum = (sum ^ u64::from(*v)).wrapping_mul(0x0100_0000_01b3);
            }
            if let Some(folder) = args.get(3).filter(|a| look % 5 == 0 && *a != "villages") {
                std::fs::write(format!("{folder}/{rules}_{seed}_{look}.ppm"), [format!("P6 {} {} 255\n", frame.width, frame.height).into_bytes(), frame.rgb.clone()].concat())?;
            }
        }
    }
    spent.sort_by(f32::total_cmp);
    again.sort_by(f32::total_cmp);
    println!("{rules}: {} pictures, middle {:.1} ms, 95% {:.1} ms, from the same place again {:.1} and {:.1} ms, sum {sum:016x}", spent.len(), spent[spent.len() / 2], spent[spent.len() * 95 / 100], again[again.len() / 2], again[again.len() * 95 / 100]);
    Ok(())
}

fn sandbox_core_hash(v: u64) -> u64 {
    let v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    v ^ (v >> 31)
}
