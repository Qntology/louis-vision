//! What becomes of bots on the way up and down: `battle_stairs SEED LEVEL`.
use sandbox_game::battleground::{Battle, BattleConfig, Level, StepInput};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut b = Battle::new(a[1].parse().unwrap(), BattleConfig { size_m: 800.0, bots: 99, first_wait_s: 120.0, bots_play: Level::from_id(&a[2]).unwrap(), ..BattleConfig::default() });
    println!("houses {} two storeys {} things above {} of {}", b.houses.len(), b.houses.iter().filter(|h| h.storeys == 2).count(), b.loot.iter().filter(|l| b.room_of([l.x, l.y + 0.1, l.z]).is_some_and(|r| r.1 == 1)).count(), b.loot.len());
    // For every bot: the stretches it was off the ground floor, in seconds, and what it did there.
    let mut since = vec![None; b.fighters.len()];
    let (mut stays, mut last) = (Vec::new(), vec![(0.0f32, 0.0f32); b.fighters.len()]);
    let mut still = vec![0u32; b.fighters.len()];
    let (mut t, mut guard) = (0u32, [(0u32, 0u32); 2]);
    while t < 3000 && !b.act(&[StepInput::wait(5)]).unwrap().over {
        b.fighters[0].health = 100.0;
        for (i, f) in b.fighters.iter().enumerate().skip(1) {
            let up = b.room_of([f.x, f.y + 0.1, f.z]).map_or(0.0, |(h, _)| f.y - b.houses[h].floor);
            if f.alive && f.armed { let k = usize::from(up > 2.9); guard[k].1 += 1; guard[k].0 += u32::from((f.x - last[i].0).hypot(f.z - last[i].1) < 0.05); }
            still[i] = if up > 0.25 && f.alive && (f.x - last[i].0).hypot(f.z - last[i].1) < 0.05 { still[i] + 1 } else { 0 };
            last[i] = (f.x, f.z);
            if still[i] == 120 { println!("t{} bot {i} stands for 20 s at up {up:.2}, {:.1},{:.1} goal {} house {:?} armed {}", t * 5, f.x, f.z, f.goal_text(), b.room_of([f.x, f.y + 0.1, f.z]).map(|r| b.houses[r.0].stairs), f.armed); }
            match (since[i], up > 2.9 && f.alive) {
                (None, true) => since[i] = Some(t),
                (Some(s), false) => { stays.push(((t - s) as f32 / 6.0, f.alive)); since[i] = None; }
                _ => {}
            }
        }
        t += 1;
    }
    stays.sort_by(|a, b| a.0.total_cmp(&b.0));
    println!("{} s, alive {}, went up {} times, left alive {}, half stayed {:.0} s, longest {:?}, still there {}", t / 6, b.alive(), stays.len(), stays.iter().filter(|s| s.1).count(), stays.get(stays.len() / 2).map_or(0.0, |s| s.0), stays.last(), since.iter().flatten().count());
    println!("armed ones stand still: on the ground {:.2}, above {:.2} of the time", guard[0].0 as f32 / guard[0].1 as f32, guard[1].0 as f32 / guard[1].1.max(1) as f32);
    println!("things above taken {}", b.loot.iter().filter(|l| l.taken && b.room_of([l.x, l.y + 0.1, l.z]).is_some_and(|r| r.1 == 1)).count());
}
