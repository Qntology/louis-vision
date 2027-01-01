//! What a drone is good for to one who plays from the ground. `battle_scout depth FIRST PLACES`: how far off its own depth is, by height, tilt, hour and tube.
//! `map FIRST PLACES [ruler]`: of the houses, rocks and trees that stand there how many its map has, how far off, and where somebody is by it. `strays FIRST PLACES
//! [ruler]`: how far somebody is from where he takes himself to be before and after his own look is laid on that map. `fights FIRST TIMES OTHERS
//! [without,ruler,stays,anywhere,pictures,pictures-stays,blind]`: who wins, one against so many (0: one who waits before the next zone), with and without a drone; `blind` has one that knows no distance.

use sandbox_game::battleground::drone_depth::{by_flight, by_twins, errs, ways_of, Erred};
use sandbox_game::battleground::from_air::{picture, AirCam};
use sandbox_game::battleground::air_drills::{fights_on, stands_there, waits, waits_there, scouts, set, strays, Scouted, With};
use sandbox_game::battleground::drone_depth::{by_a_ruler, TWINS_M};
use sandbox_game::battleground::map_from_above::{far, whom_it_sees, Above, Kind};
use sandbox_game::battleground::survivor::from_above::{Eyes, Rules};
use sandbox_game::battleground::world::Solid;
use sandbox_game::battleground::{Battle, BattleConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    match args[1].as_str() {
        "depth" => depth(args[2].parse()?, args[3].parse()?),
        "map" => map(args[2].parse()?, args[3].parse()?, args.get(4).is_some_and(|a| a == "ruler")),
        "over" => over(args[2].parse()?, args[3].parse()?)?,
        "strays" => strayed(args[2].parse()?, args[3].parse()?, args.get(4).is_some_and(|a| a == "ruler")),
        "fights" => fights(args[2].parse()?, args[3].parse()?, args[4].parse()?, args.get(5).map_or("without,ruler,blind", |s| s))?,
        other => return Err(format!("no such question: {other}").into()),
    }
    Ok(())
}

/// A round of six pictures, as it flies: from eighteen metres, half sideways.
fn flies_over(g: &Battle, at: (f32, f32), yaw: f32, ruler: bool) -> (Above, AirCam) {
    let (mut map, y) = (Above::about([at.0, at.1]), g.land.surface(at.0, at.1));
    let mut last: Option<(sandbox_game::render::GameFrame, AirCam)> = None;
    let mut cam = AirCam { at: [at.0, y + 18.0, at.1], yaw, tilt: -0.62, focal: 512.0, tube: 0 };
    for k in 0..6u64 {
        let (aside, back) = ((k as f32 - 2.5) * 2.4, 22.0);
        cam.at = [at.0 - yaw.sin() * back + yaw.cos() * aside, y + 18.0, at.1 - yaw.cos() * back - yaw.sin() * aside];
        if ruler {
            map.learns(&by_a_ruler(g, &cam, if k == 0 { TWINS_M } else { 2.4 }, k), None, &[], [0.0; 2], k + 1);
            continue;
        }
        let frame = picture(g, &cam);
        if let Some(d) = by_twins(g, &cam, Some(&frame)) { map.learns(&d, Some(&frame), &[], [0.0; 2], k + 1); }
        if let Some(d) = last.as_ref().and_then(|(f, c)| by_flight((&frame, &cam), (f, c), 18.0)) { map.learns(&d, Some(&frame), &[], [0.0; 2], k + 1); }
        last = Some((frame, cam));
    }
    (map, cam)
}

fn map(first: u64, places: u64, ruler: bool) {
    // Of every kind: how many stand within 24 m, how many of them it has, by how far beside; and how many it has that are not there.
    let mut counts = [[0u32; 3]; 3];
    let mut off: [Vec<f32>; 3] = Default::default();
    let mut instead = std::collections::BTreeMap::new();
    let (mut ground, mut stands, mut said) = (Vec::new(), Vec::new(), Vec::new());
    for k in 0..places {
        let mut g = Battle::new(first + k / 2, BattleConfig { size_m: 500.0, bots: 6, like: false, ..BattleConfig::field() });
        g.config.like = true;
        let v = g.land.villages[(k / 2) as usize % g.land.villages.len()];
        let at = if k % 2 == 0 { (v.x, v.z) } else { (v.x + (v.r + 30.0) * (k as f32).sin(), v.z + (v.r + 30.0) * (k as f32).cos()) };
        if g.land.height(at.0, at.1) < 1.0 { continue; }
        // Some people about, to be found by the map.
        for i in 1..=6 {
            let w = i as f32 * 1.9 + k as f32;
            let p = (at.0 + w.sin() * (4.0 + 2.5 * i as f32), at.1 + w.cos() * (4.0 + 2.5 * i as f32));
            let y = g.land.height(p.0, p.1);
            let free = g.free(p.0, p.1);
            let f = &mut g.fighters[i];
            (f.x, f.y, f.z, f.alive) = (p.0, y, p.1, free);
        }
        let (map, cam) = flies_over(&g, at, k as f32 * 1.3, ruler);
        if let Some(folder) = std::env::var_os("SHOW") {
            // The map as a picture, ten points to a metre: brown ground by its height, grey what is hard, green crowns, light green bushes; red the boxes it names.
            use sandbox_game::battleground::map_from_above::What;
            let mut out = format!("P6\n600 600\n255\n").into_bytes();
            for i in 0..360_000usize {
                let p = [at.0 + (i % 600) as f32 / 10.0 - 30.0, at.1 + 30.0 - (i / 600) as f32 / 10.0];
                let over = (map.over_at(p) * 25.0).clamp(0.0, 120.0) as u8;
                let mut c = match map.what_at(p) { What::Unknown => [0, 0, 0], What::Ground => [90 + over, 70 + over, 50], What::Hard => [110 + over, 110 + over, 120 + over], What::Crown => [20, 90 + over, 30], What::Bush => [90, 200, 80] };
                for t in &map.things {
                    let (d, across) = ([p[0] - t.middle[0], p[1] - t.middle[1]], [t.along[1], -t.along[0]]);
                    let (u, v) = ((d[0] * t.along[0] + d[1] * t.along[1]).abs() - t.half[0], (d[0] * across[0] + d[1] * across[1]).abs() - t.half[1]);
                    if u.max(v).abs() < 0.07 { c = match t.kind { Kind::House => [255, 40, 40], Kind::Rock => [255, 200, 0], Kind::Tree => [0, 255, 255], _ => [200, 0, 255] }; }
                }
                if g.blocks.iter().any(|b| matches!(b.solid, Solid::Roof | Solid::Rock) && p[0] > b.lo[0] && p[0] < b.hi[0] && p[1] > b.lo[1] && p[1] < b.hi[1]) && (i + i / 600) % 4 == 0 { c = [60, 60, 255]; }
                out.extend(c);
            }
            std::fs::write(std::path::Path::new(&folder).join(format!("map{k}.ppm")), out).expect("the folder is there");
        }
        let truly: Vec<(usize, [f32; 2])> = g.blocks.iter().filter_map(|b| { let m = [(b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0]; let kind = match b.solid { Solid::Roof => 0, Solid::Rock if b.y[1] - g.land.height(m[0], m[1]) > 1.0 => 1, Solid::Trunk => 2, _ => return None }; (far(m, [at.0, at.1]) < 24.0).then_some((kind, m)) }).collect();
        let has: Vec<(usize, [f32; 2])> = map.things.iter().filter_map(|t| Some((match t.kind { Kind::House => 0, Kind::Rock if t.high > 1.0 => 1, Kind::Tree => 2, _ => return None }, t.middle))).collect();
        for (kind, m) in &truly {
            counts[*kind][0] += 1;
            if let Some(d) = has.iter().filter(|h| h.0 == *kind).map(|h| far(h.1, *m)).min_by(f32::total_cmp).filter(|d| *d < 2.5) {
                counts[*kind][1] += 1;
                off[*kind].push(d);
            }
        }
        for (kind, m) in has.iter().filter(|h| far(h.1, [at.0, at.1]) < 22.0) {
            if !truly.iter().any(|t| t.0 == *kind && far(t.1, *m) < 3.0) {
                counts[*kind][2] += 1;
                // What does stand there, if anything solid does that rises a metre.
                let ground = g.land.height(m[0], m[1]);
                let what = g.blocks.iter().filter(|b| b.y[1] > ground + 0.9 && b.y[0] < ground + 1.5 && b.solid != Solid::Leaves).find(|b| m[0] > b.lo[0] - 0.8 && m[0] < b.hi[0] + 0.8 && m[1] > b.lo[1] - 0.8 && m[1] < b.hi[1] + 0.8).map_or("nothing".to_string(), |b| format!("{:?}", b.solid));
                *instead.entry(format!("{} where there is {what}", ["house", "rock", "tree"][*kind])).or_insert(0u32) += 1;
            }
        }
        for n in 0..200 {
            let p = [at.0 + ((n * 37) % 41) as f32 - 20.0, at.1 + ((n * 53) % 41) as f32 - 20.0];
            if map.what_at(p) == sandbox_game::battleground::map_from_above::What::Ground { ground.extend(map.ground_at(p).map(|h| (h - g.land.height(p[0], p[1])).abs())); }
        }
        let twins = if ruler { Some(by_a_ruler(&g, &cam, TWINS_M, 99)) } else { by_twins(&g, &cam, None) };
        for s in whom_it_sees(&g, &cam) {
            if let Some(f) = map.stands(&cam, &s, twins.as_ref(), None, [0.0; 2], g.land.height(at.0, at.1)) {
                let d = g.fighters[1..].iter().filter(|f| f.alive).map(|o| far([o.x, o.z], f.at)).min_by(f32::total_cmp).unwrap_or(99.0);
                stands.push(d);
                said.push(f.wrong);
            }
        }
    }
    for (k, name) in ["houses", "rocks", "trees"].iter().enumerate() {
        println!("{name:7} {} stand there, it has {} of them, {:.2} m beside in the middle; {} it has are not there", counts[k][0], counts[k][1], middle(off[k].clone()), counts[k][2]);
    }
    println!("instead: {instead:?}");
    let mut g = ground.clone();
    g.sort_by(f32::total_cmp);
    println!("ground: off by {:.2} m in the middle, nine of ten within {:.2}", middle(ground), g.get(g.len() * 9 / 10).copied().unwrap_or(f32::NAN));
    let mut s = stands.clone();
    s.sort_by(f32::total_cmp);
    println!("people: {} placed, off by {:.2} m in the middle, nine of ten within {:.2}; it says {:.2}", s.len(), middle(stands), s.get(s.len() * 9 / 10).copied().unwrap_or(f32::NAN), middle(said));
}

/// `over FIRST PLACES`: one stands behind something, and he has grenades, or one hangs under his drone: whether he uses it, and how near it bursts.
fn over(first: u64, places: u64) -> Result<(), Box<dyn std::error::Error>> {
    for hangs in [true, false] {
        use rayon::prelude::*;
        (first..first + places).into_par_iter().for_each(|seed| {
            let Some(mut b) = stands_there(seed) else { return };
            if hangs { b.fighters[0].kit.pack.load = Some(sandbox_game::battleground::world::LootKind::Grenade) } else { b.fighters[0].grenades = 3 }
            let him = (b.fighters[1].x, b.fighters[1].z);
            let (mut near, mut flying) = (f32::INFINITY, None::<[f32; 3]>);
            let s = fights_on(b, With::Drone(Eyes::Ruler, Rules::Anywhere), false, |b, _| {
                // Where the last one was before it burst.
                if let Some(at) = b.flying.first().map(|f| f.at) { flying = Some(at) } else if let Some(at) = flying.take() { near = near.min((at[0] - him.0).hypot(at[2] - him.1)) }
            }).expect("it runs through");
            println!("{} {seed} won {} in {:.0} s, threw {} dropped {}, nearest {near:.1} m, flights {}, ways {}", if hangs { "hangs " } else { "throws" }, s.won, s.seconds, s.did.throws, s.did.dropped, s.did.flights, s.did.ways);
        });
    }
    Ok(())
}

fn strayed(first: u64, places: u64, ruler: bool) {
    for off in [1.0f32, 2.0, 4.0] {
        let all: Vec<_> = (0..places).filter_map(|k| strays(first + k, off, ruler)).collect();
        let said: Vec<f32> = all.iter().filter_map(|s| s.after).collect();
        let mut s = said.clone();
        s.sort_by(f32::total_cmp);
        println!("{off:.0} m beside: of {} looks {} say where he is, then {:.2} m in the middle, {:.2} for nine of ten; better in {}", all.len(), s.len(), middle(said.clone()), s.get(s.len() * 9 / 10).copied().unwrap_or(f32::NAN), said.iter().filter(|a| **a < off).count());
    }
}

fn fights(first: u64, times: u64, others: u32, with: &str) -> Result<(), Box<dyn std::error::Error>> {
    println!("one against {others}; seeds {first} to {}", first + times - 1);
    for name in with.split(',') {
        let with = match name {
            "without" => With::Nothing,
            "ruler" => With::Drone(Eyes::Ruler, Rules::Hidden),
            "stays" => With::Drone(Eyes::Ruler, Rules::Stays),
            "anywhere" => With::Drone(Eyes::Ruler, Rules::Anywhere),
            "pictures" => With::Drone(Eyes::Pictures, Rules::Hidden),
            "pictures-stays" => With::Drone(Eyes::Pictures, Rules::Stays),
            "blind" => With::Drone(Eyes::None, Rules::Hidden),
            other => return Err(format!("no such way to play: {other}").into()),
        };
        use rayon::prelude::*;
        // One seed beside the other: each is its own island, so the count is the same.
        let mut all: Vec<(u64, Scouted)> = (first..first + times).into_par_iter().filter_map(|seed| {
            let begun = std::time::Instant::now();
            let s = if others == 0 { waits(waits_there(seed)?, with) } else { scouts(set(seed, others)?, with, |_, _| {}) }.expect("a fight runs through");
            if std::env::var_os("SAY").is_some() { println!("  {name} {seed} {:.0} s {s:?}", begun.elapsed().as_secs_f32()); }
            Some((seed, s))
        }).collect();
        all.sort_by_key(|a| a.0);
        let n = all.len() as f32;
        let of = |f: &dyn Fn(&Scouted) -> f32| { let m = all.iter().map(|s| f(&s.1)).sum::<f32>() / n; let v = all.iter().map(|s| (f(&s.1) - m).powi(2)).sum::<f32>() / (n - 1.0).max(1.0); format!("{m:.2} +- {:.2}", (v / n).sqrt()) };
        let mut by: Vec<f32> = all.iter().filter_map(|s| s.1.beside).collect();
        by.sort_by(f32::total_cmp);
        println!("{name:8} when the first round came near him he looked beside who fired: {} times, within 10 degrees {}, within 45 {}, farther {}; the middle {:.0}", by.len(), by.iter().filter(|b| **b < 10.0).count(), by.iter().filter(|b| (10.0..45.0).contains(*b)).count(), by.iter().filter(|b| **b >= 45.0).count(), middle(by.clone()));
        let placed: Vec<f32> = all.iter().filter_map(|s| s.1.placed).collect();
        println!("{name:8} whom the drone saw it had {:.1} m beside where he stood, in the middle of {} fights; pairs of its flight {}", middle(placed.clone()), placed.len(), of(&|s| s.did.pairs as f32));
        let yes = |f: fn(&Scouted) -> bool| of(&|s| f32::from(u8::from(f(s))));
        println!("{name:8} {n:3} fights: won {}, lived {}, fired first {}, {} s, hit {} times; drone lost {}, flights {}, {} s with the box, showed somebody {}, ways round {}, throws {}, went behind {}, looked for cover {}, bare {} s, moved itself {}; strayed {} m", yes(|s| s.won), yes(|s| s.alive), yes(|s| s.first), of(&|s| s.seconds), of(&|s| s.taken as f32), yes(|s| s.lost_drone), of(&|s| s.did.flights as f32), of(&|s| s.did.s), of(&|s| s.did.found as f32), of(&|s| s.did.ways as f32), of(&|s| s.did.throws as f32), of(&|s| s.did.hides as f32), of(&|s| s.did.covers as f32), of(&|s| s.bare_s), of(&|s| s.did.shifts as f32), of(&|s| s.strayed));
    }
    Ok(())
}

fn middle(mut all: Vec<f32>) -> f32 {
    all.sort_by(f32::total_cmp);
    all.get(all.len() / 2).copied().unwrap_or(f32::NAN)
}

/// Half of the places lie in a village and half outside.
fn depth(first: u64, places: u64) {
    let hours = [("day", 0.0, 0u8), ("dusk", 0.5, 0), ("night", 1.0, 0), ("digital", 1.0, 1), ("green", 1.0, 2), ("white", 1.0, 3), ("four", 1.0, 4), ("warmth", 1.0, 5), ("fused", 1.0, 6)];
    println!("{:8} {:>5} {:>5} | twins 0.28 m: middle %, nine of ten %, metres, filled | flown 2 m: the same | flown 4 m", "hour", "high", "tilt");
    for (name, dark, tube) in hours {
        for high in [8.0f32, 15.0, 25.0, 40.0] {
            for tilt in [-35.0f32, -60.0, -85.0] {
                if dark > 0.0 && tilt != -60.0 {
                    continue;
                }
                let mut all: [Vec<Erred>; 3] = Default::default();
                for k in 0..places {
                    let mut g = Battle::new(first + k / 2, BattleConfig { size_m: 800.0, bots: 3, like: false, dark, ..BattleConfig::field() });
                    g.config.like = true;
                    let v = g.land.villages[(k / 2) as usize % g.land.villages.len()];
                    let at = if k % 2 == 0 { (v.x, v.z) } else { (v.x + (v.r + 45.0) * (k as f32).sin(), v.z + (v.r + 45.0) * (k as f32).cos()) };
                    let (yaw, tilt) = (k as f32 * 1.7, tilt.to_radians());
                    let cam = AirCam { at: [at.0, g.land.surface(at.0, at.1) + high, at.1], yaw, tilt, focal: 512.0, tube };
                    let one = picture(&g, &cam);
                    all[0].extend(by_twins(&g, &cam, Some(&one)).map(|d| errs(&g, &d)));
                    let right = ways_of(&cam)[0];
                    for (n, by) in [(1, 2.0f32), (2, 3.9)] {
                        let other = AirCam { at: [0, 1, 2].map(|k| cam.at[k] + right[k] * by), ..cam };
                        all[n].extend(by_flight((&one, &cam), (&picture(&g, &other), &other), high).map(|d| errs(&g, &d)));
                    }
                }
                let says = |e: &Vec<Erred>| { let of = |f: fn(&Erred) -> f32| middle(e.iter().map(f).collect()); format!("{:5.1} {:5.1} {:5.2} {:4.2}", of(|e| e.middle), of(|e| e.most), of(|e| e.metres), of(|e| e.filled)) };
                println!("{name:8} {high:5.0} {tilt:5.0} | {} | {} | {}", says(&all[0]), says(&all[1]), says(&all[2]));
            }
        }
    }
}
