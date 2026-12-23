//! Synthetic training looks for a learned reader: pictures plus what really stood there.
//!   export_looks FROM COUNT OUT_DIR [--packs] [--middle|--anywhere] [--fight [--uneven] [--dips]] [--rules]
//!
//! One look is four 320x240 pictures (as the agent takes them) from one place on a hilly
//! map. `--packs` draws every map with its own texture pack instead of the usual one.
//! `--fight` puts one to five mobs around the player, most of them within arm's reach, where
//! they fill the picture: rare on a random map, and the moment a wrong reading hurts.
//! `--uneven` prefers places above or below the player for them and for loose blocks: from
//! above, a cube in a dip is only a coloured square level with the grass. `--dips` stands the
//! player beside lower ground and puts most mobs there, within two or three columns: the
//! reader missed one in three of those, and an unseen mob next to the player is deadly.
//!
//! Writes, all little-endian:
//!   frames.rgb   u8   [looks * 4, 240, 320, 3]
//!   cells.i8     i8   [looks, 19, 19, 4]  kind (-1 outside, 0 empty, 1.. block, 100 mob),
//!                                         level against the player's, pixels seen (sqrt), pad
//!   patches.u8   u8   [looks * 4, 30, 40, 2]  kind at the middle of each 8x8 px tile, and
//!                                         distance in 0.125 m steps
//!   looks.f32    f32  [looks, 4]          x, z, hills, seed
//!   rules.i8     i8   [looks, 19, 19, 4]  only with --rules: what the flat-ground colour rule
//!                                         and SGBM stereo read there: kind, kind, level, pad
//!                                         (-1 not read)

use std::io::Write;

use sandbox_game::fps::{look_up, read_view, render, render_from, Hit, Light, Pose, Seen, HEIGHT, WIDTH};
use sandbox_game::stereo_view::{read_stereo, StereoReader, BASELINE_M};
use sandbox_game::GameState;
use sandbox_world::rng::Rng;

const REACH: i32 = 9;

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (from, count): (u64, u64) = (args[0].parse().unwrap(), args[1].parse().unwrap());
    let packs = args.iter().any(|a| a == "--packs");
    let middle = args.iter().any(|a| a == "--middle");
    let anywhere = args.iter().any(|a| a == "--anywhere");
    let uneven = args.iter().any(|a| a == "--uneven");
    let fight = args.iter().any(|a| a == "--fight");
    let dips = args.iter().any(|a| a == "--dips");
    let with_rules = args.iter().any(|a| a == "--rules");
    let dir = std::path::Path::new(&args[2]);
    std::fs::create_dir_all(dir)?;
    let open = |name: &str| std::fs::File::create(dir.join(name)).map(std::io::BufWriter::new);
    let (mut frames, mut cells, mut patches, mut looks) = (open("frames.rgb")?, open("cells.i8")?, open("patches.u8")?, open("looks.f32")?);
    let mut rules = with_rules.then(|| open("rules.i8")).transpose()?;
    for seed in from..from + count {
        let mut rng = Rng::new(seed ^ 0x4C4F_4F4B);
        let mut g = GameState::new(seed, (48, 48), (24.0, 24.0));
        let hills = if uneven || dips { 2 + rng.below(3) } else { rng.below(5) } as i32;
        g.raise_hills(hills);
        if packs {
            g.pack = seed;
        }
        // Mostly the middle of the map, sometimes its edge; never inside a block.
        let lower = |g: &GameState, c: (i32, i32), far: i32| -> Vec<(i32, i32)> {
            (-far..=far).flat_map(|dx| (-far..=far).map(move |dz| (c.0 + dx, c.1 + dz)))
                .filter(|p| g.in_bounds(p.0, p.1) && g.block_at(p.0, p.1).is_none() && g.height_at(p.0, p.1) < g.height_at(c.0, c.1)).collect()
        };
        let mut tries = 0;
        let (cx, cz) = loop {
            let c = (rng.below(48) as i32, rng.below(48) as i32);
            tries += 1;
            if g.block_at(c.0, c.1).is_none() && (!dips || tries > 2000 || lower(&g, c, 1).len() >= 2) {
                break c;
            }
        };
        // Things the player puts down, and mobs close by, are rare on a fresh map.
        let level = |g: &GameState, c: (i32, i32)| g.height_at(c.0, c.1) - g.height_at(cx, cz);
        for _ in 0..if uneven { 3 + rng.below(6) } else { rng.below(4) } {
            let mut c = (cx + rng.below(13) as i32 - 6, cz + rng.below(13) as i32 - 6);
            for _ in 0..if uneven { 8 } else { 0 } {
                if g.in_bounds(c.0, c.1) && level(&g, c) != 0 {
                    break;
                }
                c = (cx + rng.below(9) as i32 - 4, cz + rng.below(9) as i32 - 4);
            }
            if c != (cx, cz) && g.in_bounds(c.0, c.1) && g.block_at(c.0, c.1).is_none() {
                use sandbox_game::BlockId::*;
                let kinds: &[sandbox_game::BlockId] = if uneven { &[Log, Stone, CoalOre, IronOre, Gravel, Obsidian, Stone, Log] } else { &[CraftingTable, Furnace, Obsidian, Portal, Log] };
                g.blocks.insert(c, kinds[rng.below(kinds.len() as u32) as usize]);
            }
        }
        let count = g.mobs.len() as u32;
        for i in 0..rng.below(4).min(count) {
            let c = (cx + rng.below(13) as i32 - 6, cz + rng.below(13) as i32 - 6);
            if c != (cx, cz) && g.in_bounds(c.0, c.1) && g.block_at(c.0, c.1).is_none() && !g.mobs.iter().any(|m| (m.x, m.z) == c) {
                (g.mobs[i as usize].x, g.mobs[i as usize].z) = c;
            }
        }
        if fight {
            let mut mobs = Vec::new();
            for id in 0..1 + rng.below(5) {
                let below = if dips && rng.below(10) < 7 { lower(&g, (cx, cz), 1 + rng.below(2) as i32) } else { Vec::new() };
                let below = (!below.is_empty()).then(|| below[rng.below(below.len() as u32) as usize]);
                let mut place = || {
                    let (far, angle) = (1.0 + rng.below(4) as f32 + rng.range_f32(0.0, 0.6), rng.range_f32(0.0, std::f32::consts::TAU));
                    (cx + (far * angle.cos()).round() as i32, cz + (far * angle.sin()).round() as i32)
                };
                let mut c = below.unwrap_or_else(&mut place);
                for _ in 0..if uneven { 8 } else { 0 } {
                    if g.in_bounds(c.0, c.1) && level(&g, c) != 0 && g.block_at(c.0, c.1).is_none() {
                        break;
                    }
                    c = place();
                }
                if c != (cx, cz) && g.in_bounds(c.0, c.1) && g.block_at(c.0, c.1).is_none() && !mobs.iter().any(|m: &sandbox_game::HostileMob| (m.x, m.z) == c) {
                    mobs.push(sandbox_game::HostileMob { id: 100 + id, x: c.0, z: c.1, ..g.mobs[0].clone() });
                }
            }
            g.mobs.retain(|m| !mobs.iter().any(|n| (n.x, n.z) == (m.x, m.z)));
            g.mobs.extend(mobs);
        }
        g.mobs.retain(|m| (m.x, m.z) != (cx, cz));
        // The agent stops in the middle of a column; `--middle` keeps nine looks in ten there.
        // On the way somewhere it can be `--anywhere`.
        let off = !middle || rng.below(10) == 0;
        let mut at = |c: i32| c as f32 + if anywhere { rng.range_f32(0.01, 0.99) } else if off { rng.range_f32(0.2, 0.8) } else { 0.5 };
        let (x, z) = (at(cx), at(cz));
        let light = Light { seed, min_level: 0.5, noise: if hills > 0 { 8 } else { 20 } };
        let own = g.height_at(cx, cz);
        let mut seen = std::collections::BTreeMap::new();
        let mut shots = Vec::new();
        for i in 0..4u64 {
            let pose = Pose { x, z, yaw: i as f32 * std::f32::consts::FRAC_PI_2, pitch: -0.45 };
            let frame = render(&g, &pose, &light, rng.below(1 << 20) as u64);
            frames.write_all(&frame.rgb)?;
            shots.push((frame, pose));
            let kind_of = |hit: Hit| match hit {
                Hit::Mob(_) => 100u8,
                Hit::Block(x, z) => 1 + g.block_at(x, z).map_or(0, |b| b as u8),
                Hit::Ground(..) => 0,
            };
            for py in 0..HEIGHT / 2 {
                for px in 0..WIDTH / 2 {
                    if let Some((hit, _, face)) = look_up(&g, &pose, px as f32 * 2.0 + 1.0, py as f32 * 2.0 + 1.0) {
                        let cell = match hit {
                            Hit::Mob(id) => g.mobs.iter().find(|m| m.id == id).map(|m| (m.x, m.z)).unwrap(),
                            Hit::Block(x, z) => (x, z),
                            Hit::Ground(x, z) if face == 0 => (x, z),
                            Hit::Ground(..) => continue,
                        };
                        *seen.entry(cell).or_insert(0u32) += 4;
                    }
                }
            }
            for ty in 0..HEIGHT / 8 {
                for tx in 0..WIDTH / 8 {
                    let (kind, far) = match look_up(&g, &pose, tx as f32 * 8.0 + 4.0, ty as f32 * 8.0 + 4.0) {
                        None => (255, 255),
                        Some((Hit::Ground(..), d, 0)) => (0, (d * 8.0).min(254.0) as u8),
                        Some((Hit::Ground(..), d, _)) => (99, (d * 8.0).min(254.0) as u8),
                        Some((hit, d, _)) => (kind_of(hit), (d * 8.0).min(254.0) as u8),
                    };
                    patches.write_all(&[kind, far])?;
                }
            }
        }
        for dz in -REACH..=REACH {
            for dx in -REACH..=REACH {
                let c = (cx + dx, cz + dz);
                let kind = if !g.in_bounds(c.0, c.1) {
                    -1
                } else if g.mobs.iter().any(|m| (m.x, m.z) == c) {
                    100
                } else {
                    g.block_at(c.0, c.1).map_or(0, |b| 1 + b as i8)
                };
                let pixels = (*seen.get(&c).unwrap_or(&0) as f32).sqrt().min(127.0) as i8;
                cells.write_all(&[kind as u8, (g.height_at(c.0, c.1) - own) as i8 as u8, pixels as u8, 0])?;
            }
        }
        if let Some(file) = &mut rules {
            let name = |seen: Option<Seen>| match seen {
                None => 0i8,
                Some(Seen::Mob) => 100,
                Some(Seen::Block(b)) => 1 + b as i8,
            };
            let mut table = std::collections::BTreeMap::new();
            for (cell, seen) in read_view(&shots, 8.6) {
                table.entry(cell).or_insert([-1i8, -1, 0, 0])[0] = name(seen);
            }
            let pairs: Vec<_> = shots.iter().enumerate().map(|(i, (frame, pose))| (frame.clone(), render_from(&g, pose, BASELINE_M, &light, 1 << 21 | i as u64), *pose)).collect();
            for c in read_stereo(&pairs, 8.6, StereoReader::default()).unwrap_or_default() {
                let row = table.entry(c.cell).or_insert([-1i8, -1, 0, 0]);
                (row[1], row[2]) = (name(c.seen), c.level as i8);
            }
            for dz in -REACH..=REACH {
                for dx in -REACH..=REACH {
                    let row = table.get(&(cx + dx, cz + dz)).copied().unwrap_or([-1, -1, 0, 0]);
                    file.write_all(&row.map(|v| v as u8))?;
                }
            }
        }
        for v in [x, z, hills as f32, seed as f32] {
            looks.write_all(&v.to_le_bytes())?;
        }
    }
    println!("{count} looks");
    Ok(())
}
