//! Looks at the `battleground` to teach and ask the eyes: what the first layers of EmbeddingGemma 2 say of every patch
//! of a picture, and what is really there: `battle_sights MODEL_FOLDER LAYERS SEED PICTURES LIGHT OUT [RULES]`.
//! RULES: `green` for the island where bushes and grass grow, `low` for more people who crouch or lie; both as `green,low`.
//! LIGHT 1 changes the colours and adds noise, to ask whether the colours were learned by heart.
//!
//! `OUT.rgb`: the pictures, 1024x576. `OUT.vec`: 28x64 vectors, from the ninth row on, of 768 numbers each. `OUT.jsonl`: people, things and open ways.

use std::io::Write;
use std::path::Path;

use sandbox_game::battleground::island_eyes::{patch_vectors, tower};
use sandbox_game::battleground::senses::{in_picture, told_ways, SightKind};
use sandbox_game::battleground::world::LootKind;
use sandbox_game::battleground::{Battle, BattleConfig, Repeat, StepInput};
use sandbox_world::rng::Rng;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let number = |i: usize| args[i].parse::<u64>().expect("MODEL_FOLDER LAYERS SEED PICTURES LIGHT OUT");
    let (layers, seed, pictures, light, out) = (number(2) as usize, number(3), number(4), number(5), &args[6]);
    let rules = args.get(7).cloned().unwrap_or_default();
    let (green, low) = (rules.contains("green"), rules.contains("low"));
    let config = BattleConfig { green, ..BattleConfig::default() };
    let tower = tower(Path::new(&args[1]), layers, &lv_core::device::select_device()?)?;
    let make = |end: &str| std::fs::File::create(format!("{out}.{end}")).map(std::io::BufWriter::new);
    let (mut rgb, mut vec, mut told) = (make("rgb")?, make("vec")?, make("jsonl")?);
    let mut rng = Rng::new(seed);
    let (mut done, mut round) = (0, 0u64);
    let mut game = Battle::new(seed, config);
    while done < pictures {
        if done % 12 == 0 {
            round += 1;
            game = Battle::new(seed * 10_007 + round, config);
            game.act(&[StepInput { repeat: Repeat(30 + rng.below(240)), ..Default::default() }]).map_err(anyhow::Error::msg)?;
            game.fighters[0].health = 100.0;
        }
        // Half of the looks are from inside or beside a house, where most of a match is spent.
        let homes: Vec<(f32, f32)> = game.blocks.iter().filter(|b| b.solid == sandbox_game::battleground::world::Solid::Roof).map(|b| ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0)).collect();
        let size = game.config.size_m;
        let spot = (0..200).find_map(|_| {
            let (x, z) = if rng.below(2) == 0 {
                let h = homes[rng.below(homes.len() as u32) as usize];
                (h.0 + rng.range_f32(-9.0, 9.0), h.1 + rng.range_f32(-9.0, 9.0))
            } else {
                (rng.range_f32(20.0, size - 20.0), rng.range_f32(20.0, size - 20.0))
            };
            (game.free(x, z) && game.land.height(x, z) > 0.3).then_some((x, z))
        });
        let Some((x, z)) = spot else { continue };
        let me = &mut game.fighters[0];
        (me.x, me.y, me.z, me.swims) = (x, game.land.height(x, z), z, false);
        me.yaw = rng.range_f32(-3.14, 3.14);
        me.pitch = if rng.below(4) == 0 { rng.range_f32(-0.25, 0.2) } else { 0.0 };
        me.stance = [0, 0, 0, 2][rng.below(4) as usize];
        // Someone stands in most pictures: brought there from elsewhere on the island.
        for k in 1..=2usize {
            let i = 1 + (rng.below(98) as usize + k) % 99;
            if rng.below(4) > 0 {
                let (way, far) = (game.fighters[0].yaw + rng.range_f32(-0.6, 0.6), 3.0 + rng.next_f32().powi(2) * 80.0);
                let (a, b) = (x + way.sin() * far, z + way.cos() * far);
                if game.free(a, b) && game.land.height(a, b) > 0.3 {
                    let y = game.land.height(a, b);
                    let f = &mut game.fighters[i];
                    (f.x, f.y, f.z, f.yaw, f.alive, f.swims) = (a, y, b, rng.range_f32(-3.0, 3.0), true, false);
                    f.stance = if low { [0, 0, 1, 2, 2] } else { [0, 0, 0, 1, 2] }[rng.below(5) as usize];
                    f.armed = rng.below(3) > 0;
                    f.moving = rng.below(2) == 0;
                }
            }
        }
        // And things to take lie on the ground before the player.
        for k in 0..rng.below(4) as usize {
            let (way, far) = (game.fighters[0].yaw + rng.range_f32(-0.6, 0.6), 1.2 + rng.next_f32().powi(2) * 20.0);
            let (a, b) = (x + way.sin() * far, z + way.cos() * far);
            if game.free(a, b) {
                let n = game.loot.len();
                let one = &mut game.loot[(done as usize * 7 + k) % n];
                (one.x, one.z, one.taken, one.kind) = (a, b, false, LootKind::ALL[rng.below(5) as usize]);
            }
        }
        let mut frame = game.frame();
        if light > 0 {
            let gain: Vec<f32> = (0..3).map(|_| rng.range_f32(0.55, 1.35)).collect();
            let lift = rng.range_f32(-25.0, 25.0);
            for (i, v) in frame.rgb.iter_mut().enumerate() {
                *v = (f32::from(*v) * gain[i % 3] + lift + rng.range_f32(-14.0, 14.0)).clamp(0.0, 255.0) as u8;
            }
        }
        let there = in_picture(&game);
        let of = |kind: SightKind| there.iter().filter(|s| s.0 == kind).map(|s| [s.1, s.2, s.3]).collect::<Vec<_>>();
        rgb.write_all(&frame.rgb)?;
        // Halves are enough to teach from and need half the room.
        vec.write_all(&patch_vectors(&tower, &frame)?.iter().flat_map(|x| half::f16::from_f32(*x).to_le_bytes()).collect::<Vec<u8>>())?;
        writeln!(told, "{}", serde_json::json!({"people": of(SightKind::Person), "things": of(SightKind::Thing), "ways": told_ways(&game), "stance": game.fighters[0].stance}))?;
        done += 1;
    }
    Ok(())
}
