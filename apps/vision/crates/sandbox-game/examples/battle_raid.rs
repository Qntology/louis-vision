//! Raids through our own works, on the processor alone: `battle_raid FIRST MATCHES [night] [straight] [empty]`.
//! The plain player that is told the truth plays every seed; `straight`: it goes for the gate and takes nothing; `empty`: nobody else is there. One line for
//! each seed, then all together. MAP=undercroft: on that map; MAP=all: on all six, each by itself. `BATTLE_TRY=no-locks,one-round,one-health,no-boss,all-weak,quiet-floors,no-hunger` takes out what the name says.
//!  `battle_raid works FIRST MATCHES`: whether everything of each seed can be come to. `battle_raid look SEED DIR [night]`: pictures of the works and of the signs instead.

use rayon::prelude::*;
use sandbox_game::battleground::raid::{End, RaidTruth};
use sandbox_game::battleground::raid_player::{plays, Runner};
use sandbox_game::battleground::{Battle, BattleConfig, DeathCause};

fn save(dir: &str, name: &str, frame: &sandbox_game::render::GameFrame) {
    let mut out = format!("P6\n{} {}\n255\n", frame.width, frame.height).into_bytes();
    out.extend(&frame.rgb);
    std::fs::write(format!("{dir}/{name}.ppm"), out).expect("the folder is there");
}

fn look(seed: u64, dir: &str, dark: f32) {
    let mut b = Battle::new(seed, BattleConfig::raid(dark));
    b.third = false;
    let raid = b.raid.as_ref().expect("a raid");
    let plan = raid.stage.plan.clone();
    let turned = (plan.gate().middle()[2] > 64.0, plan.parts[2].middle()[0] > 64.0);
    // As the plan is laid out, turned as this seed turns it.
    let at = |x: f32, y: f32, z: f32| [if turned.1 { 116.0 - x } else { 12.0 + x }, y, if turned.0 { 100.0 - z } else { 28.0 + z }];
    use sandbox_game::battleground::foundry::{ABOVE, GROUND, UNDER};
    let places = [
        ("start", None, None), ("hall_west", Some(at(24.5, GROUND, 38.0)), Some(at(60.0, GROUND, 38.0))), ("hall_corner", Some(at(83.0, GROUND, 55.0)), Some(at(40.0, GROUND, 25.0))),
        ("catwalk", Some(at(24.0, ABOVE, 41.0)), Some(at(70.0, GROUND, 40.0))), ("catwalk_end", Some(at(83.0, ABOVE, 39.0)), Some(at(40.0, GROUND, 30.0))), ("office_above", Some(at(17.0, ABOVE, 33.0)), Some(at(60.0, GROUND, 33.0))),
        ("office_stairs", Some(at(14.0, GROUND, 38.0)), Some(at(10.8, GROUND + 1.0, 42.0))), ("well", Some(at(29.0, GROUND, 35.5)), Some(at(35.0, UNDER, 35.5))), ("passage", Some(at(38.0, UNDER, 35.5)), Some(at(70.0, UNDER, 35.5))),
        ("under_catwalk", Some(at(60.0, GROUND, 39.0)), Some(at(23.0, ABOVE, 41.0))), ("steps", Some(at(80.0, GROUND, 14.5)), Some(at(83.0, ABOVE, 21.0))),
    ];
    let mut shots: Vec<(String, Option<[f32; 3]>, Option<[f32; 3]>)> = places.into_iter().map(|(n, a, b)| (n.to_string(), a, b)).collect();
    let gate = plan.gate().middle();
    let inward = if turned.0 { -1.0 } else { 1.0 };
    shots.push(("gate".into(), Some([gate[0] + 2.0, GROUND, gate[2] + 8.0 * inward]), Some(gate)));
    for (n, c) in plan.chests.iter().enumerate().step_by(4) {
        let d = [c.before[0] - c.at[0], c.before[2] - c.at[2]];
        shots.push((format!("chest{n}"), Some([c.before[0] + d[0] * 0.4, c.before[1], c.before[2] + d[1] * 0.4]), Some(c.at)));
    }
    let (mut took, many) = (0.0, shots.len());
    for (name, from, to) in shots {
        if let (Some(from), Some(to)) = (from, to) {
            let f = &mut b.fighters[0];
            (f.x, f.y, f.z, f.yaw) = (from[0], from[1], from[2], (to[0] - from[0]).atan2(to[2] - from[2]));
            f.pitch = ((to[1] + 0.6 - from[1] - 1.6) / (to[0] - from[0]).hypot(to[2] - from[2])).atan().clamp(-0.6, 0.6);
            f.kit.lamp_on = dark > 0.0 || name == "passage";
        }
        let since = std::time::Instant::now();
        let frame = b.frame();
        took += since.elapsed().as_secs_f32();
        save(dir, &name, &frame);
    }
    println!("{many} pictures, {:.0} ms each on {} threads", 1000.0 * took / many as f32, rayon::current_num_threads());
    b.map_open = true;
    save(dir, "map", &b.frame());
    b.map_open = false;
    let mut player = Runner::default();
    while !b.over() && b.raid.as_ref().is_some_and(|r| r.bag.all.len() < 9) {
        let act = player.act(&b);
        b.act_unseen(&act).expect("a lawful act");
    }
    b.raid.as_mut().expect("a raid").open = true;
    save(dir, "bag", &b.frame());
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let said = |w: &str| a.iter().any(|b| b == w);
    let dark = if said("night") { 1.0 } else { 0.0 };
    if a[0] == "look" {
        return look(a[1].parse().expect("SEED"), &a[2], dark);
    }
    if a[0] == "works" {
        let (first, n): (u64, u64) = (a[1].parse().expect("FIRST"), a[2].parse().expect("MATCHES"));
        let bad: Vec<_> = (first..first + n).into_par_iter().filter_map(|seed| Some(Battle::new(seed, BattleConfig::raid(dark)).cut_off()).filter(|c| !c.is_empty()).map(|c| (seed, c))).collect();
        bad.iter().for_each(|(seed, c)| println!("WORKS {seed}: {c:?}"));
        return println!("ALL {n}: {} with something nobody can come to", bad.len());
    }
    use sandbox_game::battleground::maps::Map;
    let maps = match std::env::var("MAP") { Ok(m) if m == "all" => Map::ALL.to_vec(), Ok(m) => vec![Map::from_id(&m).expect("the name of a map")], Err(_) => vec![Map::Foundry] };
    maps.into_iter().for_each(|map| plays_on(map, &a, dark));
}

fn plays_on(map: sandbox_game::battleground::maps::Map, a: &[String], dark: f32) {
    let said = |w: &str| a.iter().any(|b| b == w);
    let (first, n): (u64, u64) = (a[0].parse().expect("FIRST"), a[1].parse().expect("MATCHES"));
    println!("MAP {}", map.about().id);
    let ends: Vec<(u64, RaidTruth, u32, Option<DeathCause>, f32)> = (first..first + n).into_par_iter().map(|seed| {
        let mut b = Battle::new(seed, BattleConfig { bots: if said("empty") { 0 } else { map.about().bots }, ..BattleConfig::raid_on(map, dark) });
        let mut player = if said("straight") { Runner::straight() } else { Runner::default() };
        if said("trace") {
            while !b.over() {
                let act = player.act(&b);
                let me = b.player();
                println!("{:.1} at {:.1},{:.1},{:.1} looks {:.2} health {:.0}: {:?} by {:?}", b.step as f32 / 30.0, me.x, me.y, me.z, me.yaw, me.health, player, act.iter().map(|a| (&a.keys, a.dx, a.repeat.0)).collect::<Vec<_>>());
                b.act_unseen(&act).expect("a lawful act");
            }
        }
        plays(&mut b, &mut player);
        let t = b.truth();
        (seed, b.raid_truth().expect("a raid"), t.kills, t.died_of, t.walked_m)
    }).collect();
    for (seed, r, kills, died, walked) in &ends {
        println!("RAID {seed}: {} after {:.0} s, carried out {}, had {} ({:.1} kg), searched {}, let go {}, gate {}, locks {}, treated {}, boss {}, calm {}, felled {kills}, walked {walked:.0} m{}", match r.end { Some(End::Out) => "out", Some(End::Dead) => "dead", Some(End::Late) => "late", None => "?" }, r.s, r.carried_out, r.had, r.kg, r.searched, r.dropped, r.gate.map_or("-".into(), |g| g.to_string()), r.unlocked, r.treated, r.boss, r.calm, died.map_or(String::new(), |d| format!(", {d:?}")));
    }
    let count = |e: End| ends.iter().filter(|r| r.1.end == Some(e)).count();
    let mean = |f: &dyn Fn(&RaidTruth) -> f32| ends.iter().map(|r| f(&r.1)).sum::<f32>() / ends.len().max(1) as f32;
    let mut worth: Vec<u32> = ends.iter().map(|r| r.1.carried_out).collect();
    worth.sort_unstable();
    println!("GATES {:?}, strongroom opened in {}, boss felled in {}, calm ones felled {}, treated {:.1} a raid", [0, 1, 2].map(|g| ends.iter().filter(|r| r.1.gate == Some(g)).count()), ends.iter().filter(|r| r.1.unlocked > 0).count(), ends.iter().filter(|r| r.1.boss).count(), ends.iter().map(|r| r.1.calm).sum::<u32>(), mean(&|r| r.treated as f32));
    println!("ALL {n}: out {}, dead {}, late {}; carried out {:.0} on the mean, {} in the middle; {:.0} s, {:.1} searched, {:.2} felled", count(End::Out), count(End::Dead), count(End::Late), mean(&|r| r.carried_out as f32), worth[worth.len() / 2], mean(&|r| r.s), mean(&|r| r.searched as f32), ends.iter().map(|r| r.2 as f32).sum::<f32>() / n as f32);
}
