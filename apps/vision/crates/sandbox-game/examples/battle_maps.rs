//! A map of the raids to look at, on the processor alone: `battle_maps MAP SEED DIR [night] [SHOTS]`.
//! Writes the plan of every level from above (`plan_0`, the lowest, and up), the sign of the map, and pictures: from every start, from the middle of every kind of
//! room and part towards where it is open farthest, and from the highest places down. Says what the map has in it and how long a picture takes.

use sandbox_game::battleground::maps::Map;
use sandbox_game::battleground::{Battle, BattleConfig};
use sandbox_game::render::GameFrame;

fn save(dir: &str, name: &str, (w, h): (usize, usize), rgb: &[u8]) {
    std::fs::write(format!("{dir}/{name}.ppm"), [format!("P6 {w} {h} 255\n").into_bytes(), rgb.to_vec()].concat()).expect("the folder is there");
}

/// What stands between knee and head over a floor is dark, what one stands on light; starts are blue, things to search orange, gates green.
fn plan(b: &Battle, level: f32) -> (usize, Vec<u8>) {
    let px = 4.0;
    let n = (b.config.size_m * px) as usize;
    let mut out = vec![24u8; n * n * 3];
    let mut fill = |lo: [f32; 2], hi: [f32; 2], c: [u8; 3]| {
        let cell = |v: f32| ((v * px).round().max(0.0) as usize).min(n);
        for z in cell(lo[1])..cell(hi[1]).max(cell(lo[1]) + 1).min(n) {
            for x in cell(lo[0])..cell(hi[0]).max(cell(lo[0]) + 1).min(n) {
                let i = ((n - 1 - z) * n + x) * 3;
                out[i..i + 3].copy_from_slice(&c);
            }
        }
    };
    let raid = b.raid.as_ref().expect("a raid");
    let (plan, ways) = (&raid.stage.plan, &raid.stage.ways);
    for p in ways.places.iter().filter(|p| p[1] > level - 0.6 && p[1] < level + 2.0) {
        let stairs = (p[1] - level).abs() > 0.05;
        fill([p[0] - 0.25, p[2] - 0.25], [p[0] + 0.25, p[2] + 0.25], if stairs { [150, 120, 170] } else { [188, 184, 172] });
    }
    for k in b.blocks.iter().filter(|k| k.y[0] < level + 1.3 && k.y[1] > level + 0.9) {
        fill(k.lo, k.hi, if format!("{:?}", k.solid) == "Door" { [196, 92, 60] } else if k.y[1] > level + 1.8 { [52, 54, 60] } else { [104, 106, 112] });
    }
    for c in plan.chests.iter().filter(|c| (c.at[1] - level).abs() < 0.5) { fill([c.at[0] - 0.5, c.at[2] - 0.5], [c.at[0] + 0.5, c.at[2] + 0.5], [236, 150, 40]); }
    for s in plan.starts.iter().filter(|s| (s[1] - level).abs() < 0.5) { fill([s[0] - 1.0, s[2] - 1.0], [s[0] + 1.0, s[2] + 1.0], [60, 110, 230]); }
    for e in plan.exits.iter().filter(|e| (e.area.y - level).abs() < 0.5) { fill(e.area.lo, e.area.hi, if e.asks.is_some() { [226, 180, 40] } else { [58, 176, 92] }); }
    (n, out)
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let map = Map::from_id(&a[1]).expect("the name of a map");
    let (seed, dir, dark) = (a[2].parse::<u64>().expect("a seed"), &a[3], if a.iter().any(|w| w == "night") { 1.0 } else { 0.0 });
    let most = a.iter().skip(4).find_map(|w| w.parse::<usize>().ok()).unwrap_or(18);
    std::fs::create_dir_all(dir).expect("a folder");
    let since = std::time::Instant::now();
    let mut b = Battle::new(seed, BattleConfig::raid_on(map, dark));
    b.third = false;
    let stage = b.raid.as_ref().expect("a raid").stage.clone();
    println!("{map:?} seed {seed}: begun in {:.1} s, {} blocks, {} houses, {} places, {} rooms, {} things to search, {} gates, cut off: {:?}", since.elapsed().as_secs_f32(), b.blocks.len(), b.houses.len(), stage.ways.places.len(), stage.plan.rooms.len(), stage.plan.chests.len(), stage.plan.exits.len(), b.cut_off());
    let mut levels: Vec<f32> = stage.plan.rooms.iter().map(|r| r.1.y).collect();
    levels.sort_by(f32::total_cmp);
    levels.dedup_by(|p, q| (*p - *q).abs() < 0.3);
    for (n, level) in levels.iter().enumerate() {
        let (w, rgb) = plan(&b, *level);
        save(dir, &format!("plan_{n}"), (w, w), &rgb);
    }
    // Where it is open farthest from there, at the height of the eyes.
    let farthest = |b: &Battle, p: [f32; 3]| (0..48).map(|k| k as f32 * 0.131).map(|w| (b.first_solid([p[0], p[1] + 1.6, p[2]], [w.sin(), 0.0, w.cos()], 90.0), w)).max_by(|x, y| x.0.total_cmp(&y.0)).expect("a way").1;
    let mut from: Vec<(String, [f32; 3], f32)> = stage.plan.starts.iter().enumerate().map(|(n, s)| (format!("start{n}"), *s, 0.0)).collect();
    from.push(("gate".into(), stage.plan.gate().middle(), 0.0));
    from.extend(stage.plan.parts.iter().enumerate().map(|(n, p)| (format!("part{n}"), p.middle(), 0.0)));
    let mut kinds = Vec::new();
    for (what, area) in &stage.plan.rooms {
        let name = format!("{what:?}_{:.0}", area.y).to_lowercase();
        if !kinds.contains(&name) { kinds.push(name.clone()); from.push((name, area.middle(), 0.0)); }
    }
    let top = stage.ways.places.iter().copied().max_by(|p, q| p[1].total_cmp(&q[1])).expect("places");
    from.push(("highest".into(), top, -0.25));
    let (mut took, mut many) = (0.0, 0);
    for (name, at, pitch) in from.into_iter().take(most) {
        // The nearest place somebody can stand on.
        let Some(n) = stage.ways.near(at) else { println!("nobody can stand at {name} {at:?}"); continue };
        let p = stage.ways.places[n as usize];
        let yaw = farthest(&b, p);
        let f = &mut b.fighters[0];
        (f.x, f.y, f.z, f.yaw, f.pitch) = (p[0], p[1], p[2], yaw, pitch);
        f.kit.lamp_on = dark > 0.0;
        let since = std::time::Instant::now();
        let GameFrame { rgb, width, height } = b.frame();
        took += since.elapsed().as_secs_f32();
        many += 1;
        save(dir, &name, (width as usize, height as usize), &rgb);
    }
    println!("{many} pictures, {:.0} ms each", 1000.0 * took / many.max(1) as f32);
    b.map_open = true;
    let f = b.frame();
    save(dir, "sign", (f.width as usize, f.height as usize), &f.rgb);
}
