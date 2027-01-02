//! Where somebody is who was heard walking, from what he walks on: the ear says it was planks, or gravel, or water, and the open map shows where there are
//! houses, roads, woods, sand and water. Of the directions and the distances that the ear holds possible those count more where the map has such ground. What
//! lies on which ground was counted once on islands of our own; the player knows nothing but its map and its ears.

use super::hearing::{middle_of, Noise, NoiseKind, WAYS_ROUND};
use super::player::GRID;
use super::view::{BIG_AT, BIG_PX};
use super::world::turn_between;
use super::GameFrame;

/// As many as there are kinds of [`super::Floor`], in their order.
pub const FLOORS: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Land {
    House,
    Road,
    Village,
    Field,
    Forest,
    Sand,
    Water,
}

const LANDS: [(Land, [f32; 3]); 8] = [
    (Land::House, [212.0, 204.0, 190.0]),
    (Land::Road, [133.0, 119.0, 96.0]),
    (Land::Village, [121.0, 115.0, 88.0]),
    (Land::Field, [97.0, 107.0, 63.0]),
    (Land::Forest, [71.0, 86.0, 48.0]),
    (Land::Sand, [182.0, 169.0, 132.0]),
    (Land::Water, [85.0, 138.0, 147.0]),
    (Land::Water, [37.0, 79.0, 112.0]),
];

/// How often one steps on what where the map shows what: soil, wood, steel, concrete, tiles, tar, grass, leaves, gravel, sand, mud, water. Counted on twelve
/// islands (`what_lies_where_the_map_shows_what`), a little of everything added.
const LIES: [[f32; FLOORS]; 7] = [
    [0.173, 0.224, 0.002, 0.151, 0.193, 0.011, 0.104, 0.056, 0.030, 0.006, 0.015, 0.035], // house
    [0.490, 0.003, 0.003, 0.003, 0.003, 0.151, 0.200, 0.027, 0.047, 0.050, 0.009, 0.013], // road
    [0.579, 0.012, 0.002, 0.011, 0.016, 0.035, 0.158, 0.010, 0.080, 0.015, 0.052, 0.032], // village
    [0.381, 0.002, 0.002, 0.002, 0.002, 0.002, 0.368, 0.052, 0.105, 0.011, 0.016, 0.065], // field
    [0.161, 0.002, 0.002, 0.002, 0.002, 0.002, 0.333, 0.437, 0.021, 0.007, 0.002, 0.037], // forest
    [0.088, 0.002, 0.002, 0.002, 0.002, 0.007, 0.042, 0.020, 0.009, 0.716, 0.002, 0.106], // sand
    [0.002, 0.002, 0.002, 0.002, 0.002, 0.002, 0.002, 0.002, 0.002, 0.017, 0.002, 0.979], // water
];

/// By how much the ear is off in the logarithm of a distance.
const SPREAD: f32 = 0.32;
/// A map is read two points at a time, and his place on it is known to some metres: no ground is ruled out.
const DOUBT: f32 = 0.10;

/// What the map shows at a point of it. A slope makes ground lighter or darker, and outside of the zone blue lies over all.
fn land_of(p: [u8; 3]) -> Land {
    let p = p.map(f32::from);
    let lay = |c: [f32; 3]| [0, 1, 2].map(|k| c[k] * 0.55 + [40.0, 90.0, 235.0][k] * 0.45);
    let off = |c: [f32; 3], sloping: bool| {
        // The best light on it, and how far it is off then.
        let light = if sloping { ((0..3).map(|k| p[k] * c[k]).sum::<f32>() / c.iter().map(|v| v * v).sum::<f32>()).clamp(0.72, 1.28) } else { 1.0 };
        (0..3).map(|k| (p[k] - c[k] * light).powi(2)).sum::<f32>() + 900.0 * (light - 1.0).powi(2)
    };
    LANDS.iter().flat_map(|(l, c)| [(*l, off(*c, !matches!(l, Land::House | Land::Water))), (*l, off(lay(*c), !matches!(l, Land::House | Land::Water)) + 150.0)]).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(Land::Field, |l| l.0)
}

/// What the open map shows, cell by cell of the player's own map.
pub fn read(frame: &GameFrame) -> Vec<Land> {
    (0..GRID * GRID).map(|i| land_of(frame.pixel((BIG_AT.0 + 2 * (i % GRID)) as u32, (BIG_AT.1 + BIG_PX - 1 - 2 * (i / GRID)) as u32))).collect()
}

/// What was heard, with what the map knows. `at`: what lies at a place given in cells, `here` where the player is, `cell_m` how large a cell is.
pub fn narrowed(noise: &Noise, yaw: f32, here: (f32, f32), cell_m: f32, at: &dyn Fn((f32, f32)) -> Option<Land>) -> Noise {
    if noise.kind != NoiseKind::Steps || noise.on.iter().all(|c| *c == 0.0) {
        return *noise;
    }
    let top = noise.on.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let all: f32 = noise.on.iter().map(|c| (c - top).exp()).sum();
    let on = noise.on.map(|c| (c - top).exp() / all);
    // How much better this floor goes with that land than with any.
    let fits = LIES.map(|lies| (0..FLOORS).map(|f| on[f] * lies[f] / (LIES.iter().map(|l| l[f]).sum::<f32>() / LIES.len() as f32)).sum::<f32>() * (1.0 - DOUBT) + DOUBT);
    const FARS: usize = 13;
    let off = |k: usize| (k as f32 - 6.0) * 0.14;
    let weight = |k: usize| (-(off(k) / SPREAD).powi(2) / 2.0).exp();
    let even: f32 = (0..FARS).map(weight).sum();
    let mut out = *noise;
    let (mut best, mut metres, mut within) = (f32::NEG_INFINITY, noise.metres, 0.0);
    for i in 0..WAYS_ROUND {
        let way = yaw + middle_of(i);
        let (mut sum, mut far, mut house) = (0.0f32, 0.0f32, 0.0f32);
        for k in 0..FARS {
            let d = noise.metres * off(k).exp() / cell_m;
            let land = at((here.0 + way.sin() * d, here.1 + way.cos() * d));
            let mut w = weight(k) * land.map_or(1.0, |l| fits[l as usize]);
            // Nobody walks over one's head but in a house.
            if noise.up > 0.5 && land.is_some_and(|l| l != Land::House) {
                w *= 0.2;
            }
            (sum, far) = (sum + w, far + w * off(k));
            house += if land == Some(Land::House) { w } else { 0.0 };
        }
        out.chances[i] = noise.chances[i] + (sum / even).ln();
        if out.chances[i] > best {
            (best, metres, within) = (out.chances[i], noise.metres * (far / sum).exp(), house / sum);
        }
    }
    (out.metres, out.within) = (metres, within);
    out
}

/// For a drill: how far the believed place is from the true one, without the map and with it, in metres.
#[derive(Clone, Copy, Debug)]
pub struct Off {
    pub plain: f32,
    pub narrowed: f32,
    /// The floor he was on, and whether the ear named it.
    pub floor: super::Floor,
    pub named: bool,
}

/// Somebody runs past at `metres`, and the player, who knows where it is on its map, listens for a second with a still head.
pub fn hears_on(seed: u64, metres: f32, ears: &super::onsets::Onsets) -> Option<Off> {
    use super::{Battle, BattleConfig, SoundKind, StepInput};
    let mut b = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 1, first_wait_s: 3000.0, drones: false, like: false, ..BattleConfig::field() });
    b.goes_on = true;
    b.fighters[1].alive = false;
    let mut dice = sandbox_world::rng::Rng::new(seed ^ 0x9e37);
    let (x, z) = (0..400).map(|_| (dice.range_f32(120.0, 680.0), dice.range_f32(120.0, 680.0))).find(|p| b.land.height(p.0, p.1) > 0.5 && b.free(p.0, p.1))?;
    b.stand(0, (x, z), 0);
    b.fighters[0].yaw = dice.range_f32(-3.1, 3.1);
    b.fighters[0].stays_put();
    let map = b.act(&[StepInput::hold(&["m"], 1), StepInput::wait(2)]).ok()?.frame;
    b.act(&[StepInput::hold(&["m"], 1), StepInput::wait(2)]).ok()?;
    let lands = read(&map);
    let cell_m = 800.0 / GRID as f32;
    let (way, me) = (dice.range_f32(-3.1, 3.1), b.player().clone());
    let run = way + dice.range_f32(-1.5, 1.5);
    let from = (me.x + way.sin() * metres, me.z + way.cos() * metres);
    if !(5.0..795.0).contains(&from.0) || !(5.0..795.0).contains(&from.1) {
        return None;
    }
    let (mut audio, mut last, mut floor) = (Vec::new(), from, None);
    for k in 0..30 {
        if k % 10 == 1 {
            last = (from.0 + run.sin() * 0.2 * k as f32, from.1 + run.cos() * 0.2 * k as f32);
            let at = [last.0, b.land.surface(last.0, last.1) + 0.05, last.1];
            floor = Some(b.floor_for(SoundKind::Run, at));
            b.sound(SoundKind::Run, 1, at);
        }
        audio.extend(b.act_unseen(&[StepInput::wait(1)]).ok()?.1);
    }
    let noise = ears.hear_piece(&audio).ok()?.into_iter().filter(|n| n.kind == NoiseKind::Steps).max_by(|a, b| a.sure.total_cmp(&b.sure))?;
    let yaw = me.yaw;
    let at = |p: (f32, f32)| (p.0 >= 0.0 && p.1 >= 0.0 && p.0 < GRID as f32 && p.1 < GRID as f32).then(|| lands[p.1 as usize * GRID + p.0 as usize]);
    let here = (me.x / cell_m, me.z / cell_m);
    let off = |n: &Noise| {
        let best = (0..WAYS_ROUND).max_by(|a, b| n.chances[*a].total_cmp(&n.chances[*b])).unwrap_or(0);
        // Front and back are often open: what is asked here is how good the rest is.
        let way = yaw + middle_of(best);
        (me.x + way.sin() * n.metres - last.0).hypot(me.z + way.cos() * n.metres - last.1)
    };
    let _ = turn_between(0.0, 0.0);
    let floor = floor?;
    let named = (0..FLOORS).max_by(|a, b| noise.on[*a].total_cmp(&noise.on[*b])) == Some(floor as usize);
    Some(Off { plain: off(&noise), narrowed: off(&narrowed(&noise, yaw, here, cell_m, &at)), floor, named })
}

#[cfg(test)]
mod tests {
    use rayon::prelude::*;

    use super::super::{Battle, BattleConfig, Floor, SoundKind, StepInput};
    use super::*;

    /// COUNT=1 prints [`LIES`] anew.
    #[test]
    fn what_lies_where_the_map_shows_what() {
        let many = if std::env::var_os("COUNT").is_some() { 12 } else { 2 };
        let counts = (0..many as u64).into_par_iter().map(|k| {
            let mut b = Battle::new(985_001 + k, BattleConfig { size_m: 800.0, bots: 1, first_wait_s: 3000.0, like: false, ..BattleConfig::field() });
            b.goes_on = true;
            b.stand(0, (400.0, 400.0), 0);
            let map = read(&b.act(&[StepInput::hold(&["m"], 1), StepInput::wait(2)]).unwrap().frame);
            let mut dice = sandbox_world::rng::Rng::new(k);
            let (mut n, mut right) = ([[0u32; FLOORS]; 7], [0u32; 4]);
            for _ in 0..12_000 {
                let (x, z) = (dice.range_f32(1.0, 799.0), dice.range_f32(1.0, 799.0));
                let land = map[(z / 800.0 * GRID as f32) as usize * GRID + (x / 800.0 * GRID as f32) as usize];
                let house = b.houses.iter().find(|h| x > h.lo[0] && x < h.hi[0] && z > h.lo[1] && z < h.hi[1]);
                let y = house.map_or(b.land.surface(x, z), |h| h.floor);
                n[land as usize][b.floor_for(SoundKind::Run, [x, y + 0.02, z]) as usize] += 1;
                let truly = if house.is_some() { Land::House } else if b.land.height(x, z) < 0.0 { Land::Water } else { continue };
                right[2 * usize::from(truly == Land::Water) + usize::from(land == truly)] += 1;
            }
            (n, right)
        }).reduce(|| ([[0; FLOORS]; 7], [0; 4]), |a, b| (std::array::from_fn(|l| std::array::from_fn(|f| a.0[l][f] + b.0[l][f])), std::array::from_fn(|k| a.1[k] + b.1[k])));
        for (l, row) in counts.0.iter().enumerate() {
            let all = row.iter().sum::<u32>() as f32 + 12.0 * 8.0;
            println!("    {:?}, // {:?} {}", row.map(|c| ((c as f32 + 8.0) / all * 1000.0).round() / 1000.0), LANDS[l].0, all);
        }
        println!("of houses and of water not and told by the map {:?}", counts.1);
        assert!(counts.1[1] > 4 * counts.1[0] && counts.1[3] > 3 * counts.1[2], "{:?}", counts.1);
    }

    #[test]
    fn planks_are_heard_in_the_house_and_not_in_the_field_before_it() {
        // A house from ten to eighteen metres before it, field all about.
        let at = |p: (f32, f32)| Some(if (-4.0..4.0).contains(&p.0) && (10.0..18.0).contains(&p.1) { Land::House } else { Land::Field });
        let mut heard = Noise::known(NoiseKind::Steps, 0.0, 9.0);
        heard.on = std::array::from_fn(|f| if f == Floor::Wood as usize { 0.0 } else { -4.0 });
        let n = narrowed(&heard, 0.0, (0.0, 0.0), 1.0, &at);
        assert!(n.metres > 10.0 && n.within > 0.8, "{} {}", n.metres, n.within);
        heard.on = std::array::from_fn(|f| if f == Floor::Grass as usize { 0.0 } else { -4.0 });
        heard.metres = 12.0;
        let n = narrowed(&heard, 0.0, (0.0, 0.0), 1.0, &at);
        assert!(n.within < 0.5, "{} {}", n.metres, n.within);
        // Front or back is open to the ear; only behind there is a road.
        let road = |p: (f32, f32)| Some(if p.1 < -5.0 { Land::Road } else { Land::Forest });
        heard.chances = std::array::from_fn(|i| { let m = middle_of(i); if m.abs() < 0.2 || m.abs() > 2.94 { 0.0 } else { -9.0 } });
        heard.on = std::array::from_fn(|f| if f == Floor::Asphalt as usize || f == Floor::Gravel as usize { 0.0 } else { -5.0 });
        let n = narrowed(&heard, 0.0, (0.0, 0.0), 1.0, &road);
        let best = (0..WAYS_ROUND).max_by(|a, b| n.chances[*a].total_cmp(&n.chances[*b])).unwrap();
        assert!(middle_of(best).abs() > 2.9, "{}", middle_of(best));
        // Who does not know the floor changes nothing.
        heard.on = [0.0; FLOORS];
        assert_eq!(narrowed(&heard, 0.0, (0.0, 0.0), 1.0, &road).metres, heard.metres);
    }

    /// SEEDS=FROM..TO for a count that says something.
    #[test]
    fn with_the_map_it_knows_better_where_somebody_walks() {
        let (from, to) = std::env::var("SEEDS").ok().and_then(|s| s.split_once("..").and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?)))).unwrap_or((985_101u64, 985_125));
        for metres in [10.0f32, 20.0, 35.0] {
            let all: Vec<Off> = (from..to).into_par_iter().map_init(|| super::super::onsets::Onsets::field().unwrap(), |ears, seed| hears_on(seed, metres, ears)).flatten().collect();
            let n = all.len() as f32;
            let mid = |f: &dyn Fn(&Off) -> f32| { let mut v: Vec<f32> = all.iter().map(f).collect(); v.sort_by(f32::total_cmp); v[v.len() / 2] };
            let mean = all.iter().map(|o| o.plain - o.narrowed).sum::<f32>() / n;
            let sd = (all.iter().map(|o| (o.plain - o.narrowed - mean).powi(2)).sum::<f32>() / n / n).sqrt();
            println!("{metres} m: heard {} of {}, floor named {:.2}, off {:.1} -> {:.1} m in the middle, mean gain {mean:.2} +- {sd:.2}, nearer {} farther {}", all.len(), to - from, all.iter().filter(|o| o.named).count() as f32 / n, mid(&|o| o.plain), mid(&|o| o.narrowed), all.iter().filter(|o| o.narrowed < o.plain - 0.3).count(), all.iter().filter(|o| o.narrowed > o.plain + 0.3).count());
            // So few islands say only that it is not clearly worse.
            assert!(mean > -2.0 * sd.max(0.25), "{metres} m: {mean} +- {sd}");
        }
    }
}
