//! What stands in the houses of the island to be searched, and which of them are locked, where the whole game is played (raid.rs). A chest stands with its
//! back to a wall of the ground floor, clear of doors, windows and stairs. Some houses of two storeys are locked: with the key, which lies in a chest
//! somewhere else, one comes in quietly; who has none kicks the door in, and everybody hears it. In those there is something worth it.

use std::collections::HashMap;

use sandbox_world::rng::Rng;

use super::foundry::Stand;
use super::rooms::House;
use super::houses::cloud;
use super::wares::{self, Chest, Use};
use super::world::{Block, Solid};

/// Of a hundred houses so many have one, and of those with two storeys.
const OFTEN: [u32; 2] = [40, 75];
/// Of a hundred houses of two storeys with a chest so many are locked.
pub const LOCKED: u32 = 35;
/// From the line of a wall to what stands before it, and so far an opening has to be from it.
const OFF_M: f32 = 0.26;
const CLEAR_M: f32 = 0.9;

/// Puts chests into the houses, after all else that has a number among the blocks. Gives them with the house of each, and the colour of the new blocks.
pub(super) fn furnishes(seed: u64, houses: &[House], blocks: &mut Vec<Block>) -> (Vec<(Stand, usize)>, HashMap<u32, [f32; 3]>) {
    // With dice of their own: nothing else of the island stands elsewhere for it.
    let mut dice = Rng::new(seed ^ 0x6368_6573_74);
    let (mut all, mut paint) = (Vec::new(), HashMap::new());
    for (n, h) in houses.iter().enumerate() {
        let (chance, room) = (dice.below(100), [Use::Canteen, Use::FirstAid, Use::Lockers, Use::Lockers][dice.below(4) as usize]);
        if chance >= OFTEN[usize::from(h.storeys > 1)] {
            continue;
        }
        let chest = room.furniture();
        let [wide, deep, high] = chest.size();
        let place = (0..24).find_map(|_| {
            // 0 and 1: the low and the high wall across x; 2 and 3: across z.
            let (side, t) = (dice.below(4) as usize, dice.next_f32());
            let (k, far) = (side / 2, side % 2 == 1);
            let along = 1 - k;
            let (from, to) = (h.lo[along] + 0.5 + wide / 2.0, h.hi[along] - 0.5 - wide / 2.0);
            if from >= to {
                return None;
            }
            let way = if far { -1.0 } else { 1.0 };
            let mut mid = [0.0f32; 2];
            mid[along] = from + (to - from) * t;
            mid[k] = (if far { h.hi[k] } else { h.lo[k] }) + way * (OFF_M + deep / 2.0);
            let mut before = mid;
            before[k] += way * (deep / 2.0 + 0.63);
            let near = |p: [f32; 3], reach: f32| (p[0] - mid[0]).hypot(p[2] - mid[1]) < reach || (p[0] - before[0]).hypot(p[2] - before[1]) < reach;
            let shut = h.openings.iter().filter(|o| o.storey == 0).any(|o| near(o.at, wide / 2.0 + CLEAR_M)) || h.stairs.is_some_and(|(foot, head)| {
                // Nothing under the stairs or before them.
                (0..=6).any(|s| { let u = s as f32 / 6.0; near([foot[0] + (head[0] - foot[0]) * u, 0.0, foot[2] + (head[2] - foot[2]) * u], 1.5) })
            });
            let mut half = [wide / 2.0; 2];
            half[k] = deep / 2.0;
            let (lo, hi) = ([mid[0] - half[0], mid[1] - half[1]], [mid[0] + half[0], mid[1] + half[1]]);
            let taken = || blocks.iter().filter(|b| !matches!(b.solid, Solid::Floor | Solid::Roof)).any(|b| b.lo[0] < hi[0] + 0.05 && b.hi[0] > lo[0] - 0.05 && b.lo[1] < hi[1] + 0.05 && b.hi[1] > lo[1] - 0.05 && b.y[0] < h.floor + high && b.y[1] > h.floor + 0.1);
            (!shut && !taken()).then_some((lo, hi, mid, before))
        });
        let Some((lo, hi, mid, before)) = place else { continue };
        paint.insert(blocks.len() as u32, chest.paint());
        blocks.push(Block { lo, hi, y: [h.floor, h.floor + high], solid: Solid::Wall });
        all.push((Stand { chest, at: [mid[0], h.floor, mid[1]], before: [before[0], h.floor, before[1]], room }, n));
    }
    (all, paint)
}

/// What is in a chest: in a house that is locked what is hard to find elsewhere.
pub(super) fn fills(stand: &Stand, locked: bool, dice: &mut Rng) -> Vec<u8> {
    let (least, most) = stand.chest.holds();
    let gun = |dice: &mut Rng| [0u8, 0, 0, 1, 1, 2, 2, 3][dice.below(8) as usize];
    let many = least + dice.below(most - least + 1);
    (0..if locked { 3 } else { many }).map(|k| match (locked, k) {
        (true, 0) => if dice.below(2) == 0 { wares::VEST + 2 } else { wares::HELMET + 2 },
        (true, 1) => wares::carton(super::rounds::HARD, gun(dice)),
        (true, 2) => wares::MEDKIT,
        _ => {
            let ware = stand.room.deals(dice);
            if let wares::Sort::Rounds(kind) = wares::of(ware).sort { wares::carton(kind, gun(dice)) } else { ware }
        }
    }).collect()
}

/// The side of something that is searched: sheet steel with doors, slots and handles, or boards with a frame about them. `c`: its paint there.
/// `across` and `up`: how far along it and over its foot, and how long and high it is. `p`: how large a point of the picture is there.
pub(super) fn side_of_a_chest(kind: Chest, front: bool, c: [f32; 3], [s, long]: [f32; 2], [v, high]: [f32; 2], [ps, pv]: [f32; 2], number: u32) -> [f32; 3] {
    let times = |c: [f32; 3], k: f32| c.map(|v| v * k);
    let mix = |a: [f32; 3], b: [f32; 3], k: f32| [0, 1, 2].map(|i| a[i] + (b[i] - a[i]) * k.clamp(0.0, 1.0));
    let cut = |lo: f32, hi: f32| s >= lo && s < hi;
    // Half a bright edge beside every dark seam, as of something with a thickness.
    let seam = |c: [f32; 3], off: f32, wide: f32, p: f32| {
        let soft = |k: f32| (1.0 - (off.abs() - k).max(0.0) / p.max(0.002)).clamp(0.0, 1.0);
        let dark = times(c, 1.0 - 0.72 * soft(wide));
        if off > 0.0 { times(dark, 1.0 + 0.35 * (soft(wide * 3.0) - soft(wide)).max(0.0)) } else { dark }
    };
    let wear = cloud(s / 0.23 + number as f32, v / 0.31, ps.max(pv) / 0.23);
    let rim = s.min(long - s).min(v).min(high - v);
    let steel = |c: [f32; 3]| {
        // Scratched to the primer at the edges, rust that came up from the floor, and dents that catch the light.
        let c = mix(c, [150.0, 142.0, 130.0], (1.0 - rim / 0.02).clamp(0.0, 1.0) * (wear * 2.2 - 0.9));
        let c = mix(c, [104.0, 62.0, 38.0], (1.0 - v / (0.06 + 0.22 * wear)).clamp(0.0, 1.0) * 0.7);
        times(c, 0.9 + 0.2 * cloud(s / 0.5, v / 0.4 + number as f32, ps.max(pv) / 0.4))
    };
    let handle = |c: [f32; 3], x: f32, y: f32, wide: f32, tall: f32| {
        let (a, b) = ((s - x).abs(), (v - y).abs());
        if a < wide && b < tall { mix([176.0, 176.0, 172.0], [96.0, 96.0, 94.0], ((y - v) / tall * 0.5 + 0.5).clamp(0.0, 1.0)) } else if a < wide + 0.006 && v < y && y - v < tall + 0.02 { times(c, 0.55) } else { c }
    };
    match kind {
        Chest::Crate => {
            // Boards across, a frame about them and a brace aslant.
            let board = (v / 0.135).floor();
            let grain = cloud(s / 0.55 + board * 3.7, v / 0.018, (ps / 0.55).max(pv / 0.018));
            let wood = times(c, (0.72 + 0.34 * grain) * (0.9 + 0.2 * ((board * 0.618 + number as f32 * 0.37).fract())));
            let wood = seam(wood, v - (v / 0.135).round() * 0.135, 0.003, pv);
            let brace = (v / high - s / long).abs() * long.min(high);
            let framed = rim < 0.085 || front && brace < 0.05;
            if !framed {
                return wood;
            }
            let near = (rim - 0.085).abs().min(if front { (brace - 0.05).abs() } else { 1.0 });
            let frame = times(c, 0.98 + 0.28 * cloud(s / 0.03, v / 0.5, ps.max(pv) / 0.03));
            let nail = [s, long - s].iter().any(|a| (a - 0.042).abs() < 0.007) && [v, high - v].iter().any(|b| (b - 0.042).abs() < 0.007 || (b - 0.2).abs() < 0.007);
            if nail { [70.0, 64.0, 58.0] } else { times(frame, 1.0 - 0.45 * (1.0 - near / 0.008).clamp(0.0, 1.0)) }
        }
        _ if !front => steel(c),
        Chest::Locker => {
            // Two narrow doors with slots above and below, each with its handle and its number.
            let half = long / 2.0;
            let x = if s < half { s } else { s - half };
            let mut c = steel(c);
            let slot = [high - 0.16, high - 0.20, high - 0.24, 0.22, 0.18].iter().map(|y| (v - y).abs()).fold(1.0, f32::min);
            if x > 0.09 && x < half - 0.09 && slot < 0.016 {
                c = times(c, if slot < 0.009 { 0.22 } else { 1.18 });
            }
            c = seam(c, s - half, 0.004, ps);
            c = seam(c, rim - 0.022, 0.003, ps.max(pv));
            c = handle(c, if s < half { half - 0.055 } else { long - 0.055 }, high * 0.52, 0.012, 0.055);
            if (x - half / 2.0).abs() < 0.035 && (v - (high - 0.34)).abs() < 0.018 { mix(c, [206.0, 200.0, 184.0], 0.85) } else { c }
        }
        Chest::Cabinet => {
            // Two doors over two drawers.
            let mut c = steel(c);
            let split = high * 0.34;
            if v > split {
                c = seam(c, s - long / 2.0, 0.004, ps);
                c = handle(c, long / 2.0 - 0.05, split + (high - split) * 0.45, 0.010, 0.07);
                c = handle(c, long / 2.0 + 0.05, split + (high - split) * 0.45, 0.010, 0.07);
            } else {
                c = seam(c, v - split / 2.0, 0.004, pv);
                c = handle(c, long / 2.0, if v > split / 2.0 { split * 0.76 } else { split * 0.28 }, 0.09, 0.011);
            }
            seam(seam(c, v - split, 0.005, pv), rim - 0.02, 0.003, ps.max(pv))
        }
        Chest::Tools => {
            // Five drawers on a frame, each with a long handle.
            let each = (high - 0.1) / 5.0;
            let k = ((v - 0.05) / each).floor().clamp(0.0, 4.0);
            let mut c = steel(c);
            c = handle(c, long / 2.0, 0.05 + (k + 0.72) * each, long * 0.36, 0.010);
            c = seam(c, v - 0.05 - ((v - 0.05) / each).round() * each, 0.004, pv);
            if cut(0.0, 0.03) || cut(long - 0.03, long) { times(c, 0.6) } else { c }
        }
    }
}

impl super::world::Battle {
    /// Whether a block is something to be searched, and whether it is its front that one sees: the side before which one stands.
    pub(super) fn chest_drawn(&self, block: u32, facing_x: bool) -> Option<(Chest, bool)> {
        let r = self.raid.as_ref()?;
        let b = self.blocks.get(block as usize)?;
        let mid = [(b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0];
        let c = r.chests.iter().find(|c| (c.stand.at[0] - mid[0]).abs() < 0.02 && (c.stand.at[2] - mid[1]).abs() < 0.02 && (c.stand.at[1] - b.y[0]).abs() < 0.05)?;
        let (dx, dz) = (c.stand.before[0] - c.stand.at[0], c.stand.before[2] - c.stand.at[2]);
        Some((c.stand.chest, facing_x == (dx.abs() > dz.abs())))
    }
}

#[cfg(test)]
mod tests {
    use super::super::raid::tests::on_an_island;
    use super::super::wares::{of, Chest, Sort};
    use super::super::{Battle, BattleConfig, StepInput};

    fn before(b: &mut Battle, n: usize) {
        let s = b.raid.as_ref().unwrap().chests[n].stand;
        b.stand(0, (s.before[0], s.before[2]), 0);
        let f = &mut b.fighters[0];
        (f.y, f.yaw) = (s.before[1], (s.at[0] - s.before[0]).atan2(s.at[2] - s.before[2]));
        f.stays_put();
    }

    #[test]
    fn chests_stand_free_in_the_houses_and_give_what_is_in_them() {
        let mut b = on_an_island(3, 800.0, 0);
        let all = b.raid.as_ref().unwrap().chests.len();
        assert!(all > 20 && all < b.houses.len(), "{all} in {} houses", b.houses.len());
        for c in b.raid.as_ref().unwrap().chests.clone() {
            assert!(b.room_for([c.stand.before[0], c.stand.before[1] + 0.02, c.stand.before[2]]), "nobody can stand before {:?}", c.stand);
        }
        let n = b.raid.as_ref().unwrap().chests.iter().position(|c| c.left.len() >= 2).unwrap();
        b.loot.clear();
        b.lying.clear();
        b.raid.as_mut().unwrap().lying.clear();
        before(&mut b, n);
        let has = b.raid.as_ref().unwrap().chests[n].left.len();
        b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(200)]).unwrap();
        let r = b.raid.as_ref().unwrap();
        assert!(r.chests[n].searched && r.lying.len() + b.lying.len() + b.loot.len() == has, "{} things of {has}", r.lying.len() + b.lying.len() + b.loot.len());
        // The same island without the whole game has none of it, and all else as it was.
        let plain = Battle::new(3, BattleConfig { whole: false, ..b.config });
        assert!(plain.raid.is_none() && plain.homes.as_ref().unwrap().paint.is_empty() && plain.houses.iter().all(|h| h.storeys < 3));
    }

    #[test]
    fn a_locked_house_opens_to_its_key_or_to_a_boot() {
        let (mut seen, mut houses) = (0, 0);
        for seed in 0..4 {
            let mut b = on_an_island(seed, 800.0, 0);
            let locks = b.raid.as_ref().unwrap().locks.clone();
            let locked = b.locked_houses();
            houses += locked.len();
            for (_, key) in &locks {
                let free = |p: [f32; 3]| !locked.iter().any(|h| { let h = &b.houses[*h]; p[0] > h.lo[0] && p[0] < h.hi[0] && p[2] > h.lo[1] && p[2] < h.hi[1] });
                assert!(b.raid.as_ref().unwrap().chests.iter().any(|c| c.left.contains(key) && free(c.stand.at)), "no key for it outside");
            }
            let Some(&(d, key)) = locks.first() else { continue };
            seen += 1;
            let d = d as usize;
            let door = b.door(d).clone();
            let out = [door.at[0] + 0.9 * door.out.sin(), door.at[2] + 0.9 * door.out.cos()];
            let stands = |b: &mut Battle| {
                b.stand(0, (out[0], out[1]), 0);
                b.fighters[0].yaw = door.out + std::f32::consts::PI;
                b.fighters[0].stays_put();
            };
            b.loot.clear();
            b.lying.clear();
            b.raid.as_mut().unwrap().lying.clear();
            stands(&mut b);
            let was = b.clone();
            b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(40)]).unwrap();
            assert!(b.is_shut(d) && b.wants_key(d) == Some(key), "seed {seed}: it stays shut");
            let mut b = was.clone();
            b.raid.as_mut().unwrap().bag.takes(key, true, 0.0);
            b.act_unseen(&[StepInput::hold(&["f"], 1), StepInput::wait(40)]).unwrap();
            assert!(!b.is_shut(d) && b.wants_key(d).is_none(), "seed {seed}: the key");
            let mut b = was;
            // Not every door gives at once.
            for _ in 0..6 {
                if b.is_shut(d) {
                    assert_eq!(b.wants_key(d), Some(key), "seed {seed}: as long as it holds so does its lock");
                    stands(&mut b);
                    b.act_unseen(&[StepInput::hold(&["LeftShift", "f"], 1), StepInput::wait(60)]).unwrap();
                }
            }
            assert!(!b.is_shut(d) && b.wants_key(d).is_none(), "seed {seed}: the boot");
        }
        assert!(seen >= 3 && houses >= 8, "{houses} locked houses on {seen} islands");
        // What is behind a lock is worth it.
        let b = on_an_island(0, 800.0, 0);
        let locked = b.locked_houses();
        let c = b.raid.as_ref().unwrap().chests.iter().find(|c| locked.iter().any(|h| { let h = &b.houses[*h]; c.stand.at[0] > h.lo[0] && c.stand.at[0] < h.hi[0] && c.stand.at[2] > h.lo[1] && c.stand.at[2] < h.hi[1] })).unwrap();
        assert!(c.left.iter().any(|w| matches!(of(*w).sort, Sort::Armour { level: 3, .. })));
    }

    /// For the eye: SHOW=FOLDER writes what stands in some houses, by day.
    #[test]
    fn a_chest_is_drawn_where_it_stands() {
        // One of each kind, on the island and in the works: both have them.
        let games = [on_an_island(3, 800.0, 0), Battle::new(3, BattleConfig { bots: 0, ..BattleConfig::raid(0.0) })];
        let each: Vec<(usize, usize)> = [(0, Chest::Locker), (0, Chest::Cabinet), (1, Chest::Crate), (1, Chest::Tools), (1, Chest::Locker), (1, Chest::Cabinet)].iter().filter_map(|(g, kind)| Some((*g, games[*g].raid.as_ref()?.chests.iter().position(|c| c.stand.chest == *kind)?))).collect();
        assert!(each.len() >= 5, "{each:?}");
        for (g, k) in each {
            let mut b = games[g].clone();
            (b.third, b.config.body_camera) = (false, false);
            before(&mut b, k);
            let s = b.raid.as_ref().unwrap().chests[k].stand;
            // Two steps back, if there is room.
            let (dx, dz) = (s.before[0] - s.at[0], s.before[2] - s.at[2]);
            let far = [s.before[0] + 1.6 * dx, s.before[1] + 0.02, s.before[2] + 1.6 * dz];
            if b.room_for(far) {
                (b.fighters[0].x, b.fighters[0].z) = (far[0], far[2]);
            }
            b.fighters[0].pitch = -0.25;
            let with = b.frame();
            if let Some(folder) = std::env::var_os("SHOW") {
                std::fs::write(std::path::Path::new(&folder).join(format!("chest{g}_{k}.ppm")), [format!("P6 {} {} 255\n", with.width, with.height).into_bytes(), with.rgb.clone()].concat()).unwrap();
            }
            let blocks = b.blocks.clone();
            let mut fewer = (*blocks).clone();
            let own = fewer.iter().position(|o| (o.lo[0] + o.hi[0] - 2.0 * s.at[0]).abs() < 0.01 && (o.lo[1] + o.hi[1] - 2.0 * s.at[2]).abs() < 0.01).unwrap();
            (fewer[own].y[0], fewer[own].y[1]) = (-50.0, -49.0);
            b.blocks = std::sync::Arc::new(fewer);
            let without = b.frame();
            b.blocks = blocks;
            let differs = with.rgb.chunks(3).zip(without.rgb.chunks(3)).filter(|(a, b)| (0..3).any(|k| a[k].abs_diff(b[k]) > 12)).count();
            assert!(differs > 8000, "chest {k}: {differs} points");
        }
    }
}
