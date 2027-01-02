//! The maps of the raids. All are laid out by ourselves with the tools of foundry.rs, and share its levels: what lies deepest at [`super::foundry::UNDER`], the ground at
//! [`super::foundry::GROUND`], and each storey above it one [`super::rooms::STOREY`] higher. What belongs to one map alone stands in its own file.
//!
//! Under every map lies flat land as low as the deepest floor. What one walks on are slabs over it, also out of doors: their paint says what they are ([`floor_of`]).

use sandbox_world::rng::{hash2, value_noise};

use super::foundry::{self, Plan};
use super::soils::{cloth, Point, Soil};
use super::sound::Floor;

type C = [f32; 3];
/// What lies on the ground out of doors, by its paint: the painter gives it its grain and the ear its sound.
pub const ASPHALT: C = [74.0, 75.0, 78.0];
pub const CONCRETE: C = [142.0, 139.0, 131.0];
pub const PAVING: C = [124.0, 120.0, 112.0];
pub const GRASS: C = [92.0, 104.0, 58.0];
pub const SOIL: C = [112.0, 92.0, 68.0];
pub const GRAVEL: C = [128.0, 122.0, 110.0];
pub const WATER: C = [58.0, 74.0, 78.0];
pub const PLANKS: C = [128.0, 98.0, 66.0];
/// Within houses: tiles of a hand and a half on a floor, and plates under a ceiling, some of them stained or gone.
pub const TILES: C = [168.0, 172.0, 170.0];
pub const PLATES: C = [158.0, 159.0, 156.0];

/// The ground out of doors as a picture shows it: its colour and which way it leans there. `point`: how wide a point of the picture is on it. None: no ground.
/// Cracks in tar and edges of slabs are drawn only where a point is narrower than they are, so that nothing sparkles far off.
pub(super) fn laid(paint: &C, x: f32, z: f32, point: Point) -> Option<(C, [f32; 2])> {
    let wide = point.across.max(point.along.min(point.across * 6.0));
    let hill = |wave: f32, lies: f32| value_noise((lies * 131.0) as u64, x / wave, z / wave) - 0.5;
    let seen = |broad: f32| ((broad / wide - 0.6) / 1.4).clamp(0.0, 1.0);
    let (broad, patch) = (hill(23.0, 1.0), if wide < 2.0 { hill(4.3, 2.0) } else { 0.0 });
    let mix = |a: C, b: C, t: f32| -> C { std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t.clamp(0.0, 1.0)) };
    let step = |a: f32, b: f32, v: f32| { let t = ((v - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    // Nobody sees a cloth repeat if it is taken from two places by patches.
    let feel = |soil: Soil| { let off = if hill(6.1, 7.0) > 0.0 { [1.13, 0.71] } else { [0.0; 2] }; cloth(soil).feel(x + off[0], z + off[1], point) };
    // A joint every so often, both ways: how much of it is in this point, and which slab it is.
    let joints = |side: f32, broad: f32| {
        let to = |v: f32| { let d = (v / side - (v / side).round()).abs() * side; step(broad + wide * 0.5, broad * 0.3, d) * (broad / wide).min(1.0) };
        (to(x).max(to(z)), hash2(77, (x / side - 0.5).round() as i32, (z / side - 0.5).round() as i32))
    };
    let (c, lean, deep) = match *paint {
        ASPHALT => {
            let f = feel(Soil::Asphalt);
            // The cloth has worn places of its own, and under a dark day they would stand out like a pattern.
            let f = super::soils::Feel { tone: 1.0 + (f.tone - 1.0) * 0.4, ..f };
            let c = mix([122.0, 120.0, 118.0], [150.0, 145.0, 137.0], 0.5 + 0.9 * broad + 0.5 * patch);
            // Mended squares, oil where cars stood, and cracks that wander.
            let (i, j) = ((x / 6.1).floor(), (z / 4.7).floor());
            let (u, v) = (x / 6.1 - i, z / 4.7 - j);
            let mended = hash2(92, i as i32, j as i32) % 7 == 0 && u > 0.2 && u < 0.73 && v > 0.25 && v < 0.8;
            let c = if mended { c.map(|v| v * 0.84) } else { c };
            let crack = if wide < 0.08 { let d = (hill(3.1, 11.0) + 0.35 * hill(0.8, 12.0)).abs(); step(0.012, 0.003, d) * seen(0.03) * step(-0.05, 0.12, patch) } else { 0.0 };
            let oil = step(0.38, 0.5, hill(1.3, 14.0)) * 0.22;
            (mix(c, [46.0, 45.0, 44.0], crack.max(oil)).map(|v| v * f.tone), f.lean, 0.6)
        }
        CONCRETE | PAVING => {
            let f = feel(Soil::Concrete);
            let (side, broad_joint) = if *paint == PAVING { (0.5, 0.012) } else { (3.0, 0.02) };
            let (joint, one) = joints(side, broad_joint);
            let own = 1.0 + ((one & 255) as f32 / 255.0 - 0.5) * if *paint == PAVING { 0.16 * seen(0.4) } else { 0.07 };
            let c = mix([150.0, 147.0, 139.0], [128.0, 124.0, 114.0], 0.45 + 1.2 * broad + 1.1 * patch).map(|v| v * own * f.tone);
            // Weeds and dirt sit in the joints, and water has left dark clouds.
            let damp = step(0.1, 0.34, hill(2.9, 15.0)) * 0.22;
            (mix(mix(c, [84.0, 82.0, 76.0], damp), if hill(1.3, 16.0) > 0.12 { [84.0, 96.0, 54.0] } else { [72.0, 69.0, 63.0] }, joint * 0.8), f.lean, 0.5)
        }
        GRASS => {
            let (f, bare) = (feel(Soil::Turf), step(0.16, 0.34, patch + 0.45 * hill(1.2, 17.0)));
            let c = mix(mix([92.0, 110.0, 52.0], [118.0, 124.0, 64.0], 0.5 + broad + 0.6 * patch), [164.0, 148.0, 98.0], step(-0.1, 0.14, 0.34 + 0.8 * broad + 0.7 * patch - f.kind) * 0.7);
            let g = feel(Soil::Grit);
            (mix(c.map(|v| v * f.tone), [138.0, 116.0, 86.0].map(|v| v * g.tone), bare), if bare > 0.5 { g.lean } else { f.lean }, 0.6)
        }
        SOIL => {
            let f = feel(Soil::Grit);
            (mix([124.0, 101.0, 75.0], [158.0, 135.0, 104.0], 0.5 + broad + 0.9 * patch).map(|v| v * f.tone), f.lean, 0.6)
        }
        GRAVEL => {
            let f = feel(Soil::Gravel);
            (mix([144.0, 134.0, 118.0], [166.0, 160.0, 150.0], f.kind).map(|v| v * (0.5 + 0.5 * f.tone) * (1.0 + 0.3 * patch)), f.lean, 0.6)
        }
        WATER => (mix([66.0, 78.0, 78.0], [92.0, 104.0, 104.0], 0.5 + 0.7 * hill(0.9, 18.0) + 0.5 * hill(0.3, 19.0) * seen(0.15)), [0.08 * hill(0.7, 20.0), 0.08 * hill(0.7, 21.0)], 1.0),
        PLANKS => {
            let (f, n) = (feel(Soil::Wood), (x / 0.14).floor());
            let gap = step(0.012, 0.004, (x / 0.14 - (x / 0.14).round()).abs() * 0.14) * (0.01 / wide).min(1.0);
            let own = 0.84 + 0.3 * (hash2(78, n as i32, 0) & 255) as f32 / 255.0;
            (mix([142.0, 118.0, 88.0].map(|v| v * f.tone * if wide < 0.1 { own } else { 1.0 }), [40.0, 33.0, 26.0], gap), f.lean, 0.4)
        }
        TILES => {
            let f = feel(Soil::Plaster);
            let (joint, one) = joints(0.3, 0.006);
            let own = 1.0 + ((one & 255) as f32 / 255.0 - 0.5) * 0.10 * seen(0.25);
            // Some are broken or gone, and where many walk they are worn and grey.
            let gone = if one % 47 == 0 { 0.7 } else { 0.0 };
            let worn = step(-0.05, 0.3, patch + 0.5 * hill(1.7, 22.0));
            let c = mix([178.0, 182.0, 180.0], [134.0, 134.0, 128.0], worn * 0.6).map(|v| v * own * (0.6 + 0.4 * f.tone));
            (mix(mix(c, [104.0, 99.0, 90.0], gone), [70.0, 68.0, 64.0], joint), f.lean, 0.15)
        }
        PLATES => {
            let (joint, one) = joints(0.6, 0.014);
            let c = [166.0, 167.0, 163.0].map(|v| v * (1.0 + ((one & 255) as f32 / 255.0 - 0.5) * 0.08));
            // Water has come through above some, and some have fallen down: there one looks into the dark.
            let wet = step(0.16, 0.34, hill(1.9, 23.0));
            let gone = one % 23 == 0;
            (if gone { [26.0, 26.0, 27.0] } else { mix(mix(c, [122.0, 100.0, 70.0], wet * 0.6), [60.0, 60.0, 60.0], joint) }, [0.0; 2], 0.0)
        }
        _ => return None,
    };
    Some((c, lean.map(|l| l * deep)))
}

/// How light a painted wall within a house is at a place: the grain of plaster, scuffs and dirt at its foot, runs from above. As [`stood`].
pub(super) fn plastered(s: f32, up: f32, high: f32, p: f32) -> f32 {
    let step = |a: f32, b: f32, v: f32| { let t = ((v - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    let seen = |broad: f32| ((broad / p - 0.5) / 1.5).clamp(0.0, 1.0);
    let f = cloth(Soil::Plaster).feel(s, up, Point { across: p, along: p, way: [1.0, 0.0] }).tone;
    let runs = (value_noise(83, s / 0.16, 0.5) - 0.62).max(0.0) * seen(0.16) * step(0.3, 1.0, up / high);
    let scuffs = step(0.62, 0.78, value_noise(84, s / 0.35, up / 0.06)) * step(0.5, 0.1, up) * seen(0.06);
    (0.55 + 0.45 * f) * (1.0 - 0.8 * runs) * (1.0 - 0.3 * scuffs) * (0.72 + 0.28 * step(0.0, 0.35, up + 0.2 * value_noise(85, s / 0.6, 1.0)))
}

/// A wall of concrete panels or blocks that stands out of doors: its joints, what rain has drawn down from its top, and dirt at its foot. `s` along it, `up` from
/// its foot, `high`: how high it is; `p`: how wide a point is on it.
pub(super) fn stood(s: f32, up: f32, high: f32, p: f32) -> f32 {
    let seen = |broad: f32| ((broad / p - 0.5) / 1.5).clamp(0.0, 1.0);
    let step = |a: f32, b: f32, v: f32| { let t = ((v - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    let joint = |v: f32, side: f32| { let d = (v / side - (v / side).round()).abs() * side; step(0.02 + p * 0.5, 0.005, d) * (0.03 / p).min(1.0) };
    let f = cloth(Soil::Concrete).feel(s, up, Point { across: p, along: p, way: [1.0, 0.0] }).tone;
    let panel = 1.0 + ((hash2(79, (s / 2.5 - 0.5).round() as i32, 0) & 255) as f32 / 255.0 - 0.5) * 0.14;
    let runs = (value_noise(80, s / 0.13, 0.5) - 0.45).max(0.0) * seen(0.13) * step(0.0, 1.0, up / high + 0.35 * value_noise(81, s / 0.5, 0.0) - 0.45);
    f * panel * (1.0 - 0.5 * joint(s, 2.5).max(0.7 * joint(up, 1.25))) * (1.0 - 0.55 * runs) * (0.78 + 0.22 * step(0.0, 0.55, up + 0.25 * value_noise(82, s / 0.7, 1.0)))
}

/// What steps on a slab of this paint sound like; none: as a floor of a room does.
pub fn floor_of(paint: &C) -> Option<Floor> {
    let all = [(foundry::STEEL, Floor::Steel), (ASPHALT, Floor::Asphalt), (CONCRETE, Floor::Concrete), (PAVING, Floor::Concrete), (GRASS, Floor::Grass), (SOIL, Floor::Soil), (GRAVEL, Floor::Gravel), (WATER, Floor::Puddle), (PLANKS, Floor::Wood)];
    all.into_iter().find(|a| a.0 == *paint).map(|a| a.1)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Map {
    #[default]
    Foundry,
    Undercroft,
    Galleria,
    Garrison,
    BorderCorridor,
    CivicGrid,
}

/// What a map says of itself: is it laid out yet; the side of its land; does one stand under the sky in it; how many there are against the player; and how it is built.
pub struct About {
    pub id: &'static str,
    pub built: bool,
    pub size_m: f32,
    pub open: bool,
    pub bots: u32,
    pub build: fn(u64) -> Plan,
}

impl Map {
    pub const ALL: [Map; 6] = [Map::Foundry, Map::Undercroft, Map::Galleria, Map::Garrison, Map::BorderCorridor, Map::CivicGrid];

    pub fn about(self) -> About {
        match self {
            Map::Foundry => About { id: "foundry", built: true, size_m: foundry::SIZE, open: false, bots: super::raid::BOTS, build: super::foundry_works::build },
            Map::Undercroft => super::undercroft::ABOUT,
            Map::Galleria => super::galleria::ABOUT,
            Map::Garrison => super::garrison::ABOUT,
            Map::BorderCorridor => super::border_corridor::ABOUT,
            Map::CivicGrid => super::civic_grid::ABOUT,
        }
    }

    /// All of it lies under the ground: it is as dark there by day as by night, and its lamps burn.
    pub fn is_sunless(self) -> bool {
        self == Map::Undercroft
    }

    /// All of it lies under one roof and its day comes in dim: a picture shows the pools of its lamps at every hour, as [`super::Battle::light_at`] has them by
    /// the rules already. How light it is by the rules is not changed by this.
    pub fn lamps_show_by_day(self) -> bool {
        self == Map::Foundry
    }

    pub fn from_id(id: &str) -> Option<Map> {
        Map::ALL.into_iter().find(|m| m.about().id == id)
    }

    /// Those that can be played.
    pub fn built() -> impl Iterator<Item = Map> {
        Map::ALL.into_iter().filter(|m| m.about().built)
    }
}

impl super::Battle {
    /// A raid some of which goes on under the sky.
    pub(super) fn is_open(&self) -> bool {
        self.in_works() && self.config.map.about().open
    }
}

#[cfg(test)]
mod tests {
    use super::super::foundry::GROUND;
    use super::super::{Battle, BattleConfig};
    use super::*;

    /// `MAP=galleria` asks that one alone, also before it says that it is built.
    fn asked() -> Vec<Map> {
        std::env::var("MAP").ok().and_then(|id| Map::from_id(&id)).map_or_else(|| Map::built().collect(), |m| vec![m])
    }

    #[test]
    fn every_place_of_every_map_can_be_come_to_and_nobody_gets_out() {
        for map in asked() {
            for seed in 0..4 {
                let b = Battle::new(seed, BattleConfig::raid_on(map, 0.0));
                let stage = b.raid.as_ref().unwrap().stage.clone();
                assert_eq!(b.cut_off(), Vec::<String>::new(), "{map:?} seed {seed}");
                let plan = &stage.plan;
                assert!(plan.size == map.about().size_m && plan.exits.len() >= 2 && plan.starts.len() >= 3 && plan.parts.len() >= 3 && plan.chests.len() >= 12, "{map:?} seed {seed}");
                for (n, part) in plan.parts.iter().enumerate() {
                    assert!(stage.ways.places.iter().filter(|p| part.holds(**p)).count() > 150, "{map:?} seed {seed}: part {n}");
                }
                // Without the keys as well the first gate is come to from every start.
                let shut: Vec<u32> = b.locked_for(true);
                let reach = stage.ways.reach(plan.gate().middle(), &shut).expect("the gate is on the net");
                assert!(plan.starts.iter().all(|s| stage.ways.near(*s).is_some_and(|n| reach[n as usize].is_finite())), "{map:?} seed {seed}: a start behind a lock");
            }
        }
    }

    #[test]
    fn what_has_a_sky_has_it_over_much_of_its_ground_and_what_has_none_nowhere() {
        for map in asked() {
            let b = Battle::new(1, BattleConfig::raid_on(map, 0.0));
            let places: Vec<[f32; 3]> = b.raid.as_ref().unwrap().stage.ways.places.iter().filter(|p| p[1] == GROUND).copied().collect();
            let free = places.iter().step_by(7).filter(|p| b.first_solid([p[0], p[1] + 1.6, p[2]], [0.0, 1.0, 0.0], 60.0) >= 59.9).count() * 7;
            let part = free as f32 / places.len() as f32;
            assert!(if map.about().open { part > 0.25 } else { part < 0.001 }, "{map:?}: {part:.2} under the sky");
        }
    }

    #[test]
    fn where_rooms_are_furnished_nothing_hangs_in_the_air_or_bars_what_is_to_be_searched() {
        for map in asked() {
            let b = Battle::new(3, BattleConfig::raid_on(map, 0.0));
            let plan = &b.raid.as_ref().unwrap().stage.plan;
            let Some(pieces) = b.furniture().filter(|_| plan.furnished) else { continue };
            for c in &plan.chests {
                let barred = pieces.keys().map(|i| &b.blocks[*i as usize]).find(|k| (0..2).all(|i| c.before[i * 2] > k.lo[i] - 0.15 && c.before[i * 2] < k.hi[i] + 0.15) && k.y[0] < c.before[1] + 1.6 && k.y[1] > c.before[1] + 0.3);
                assert!(barred.is_none(), "{map:?}: {c:?} behind {barred:?}");
            }
            let own: Vec<_> = plan.paint.iter().filter(|(_, c)| **c == super::super::foundry::TABLE).map(|(i, _)| b.blocks[*i as usize]).collect();
            for (i, p) in pieces {
                let (k, h) = (&b.blocks[*i as usize], &b.houses[p.house as usize]);
                // A desk the plan itself has put there, on a floor of its own.
                if own.iter().any(|o| (0..2).all(|k_| k.lo[k_] < o.hi[k_] + 0.01 && k.hi[k_] > o.lo[k_] - 0.01) && (k.y[0] - o.y[0]).abs() < 1.2) {
                    continue;
                }
                let storey = ((k.y[0] - h.floor + 0.05) / super::super::rooms::STOREY) as u32;
                assert!(plan.use_of(p.house as usize, storey).is_some(), "{map:?}: {k:?} stands where no room is, on storey {storey}");
            }
        }
    }

    #[test]
    fn every_window_of_a_wall_has_its_own_glass_and_no_door_has_any() {
        for map in asked() {
            let b = Battle::new(2, BattleConfig::raid_on(map, 0.0));
            for h in b.houses.iter() {
                for o in h.openings.iter().filter(|o| o.pane.is_some()) {
                    let p = &b.blocks[o.pane.unwrap() as usize];
                    let k = if (o.out / std::f32::consts::FRAC_PI_2).round() as i32 % 2 == 0 { 0 } else { 1 };
                    assert!(o.window != (p.solid == super::super::world::Solid::Door) && (!o.window || ((p.lo[k] + p.hi[k]) / 2.0 - o.at[k * 2]).abs() < 0.05), "{map:?}: {o:?} {p:?}");
                }
            }
        }
    }

    #[test]
    fn a_match_on_it_begins_in_time_and_goes_on() {
        for map in asked() {
            let since = std::time::Instant::now();
            let mut b = Battle::new(2, BattleConfig::raid_on(map, 0.0));
            let took = since.elapsed().as_secs_f32();
            (0..90).for_each(|_| { b.act_unseen(&[super::super::StepInput::wait(1)]).unwrap(); });
            println!("{map:?}: {took:.1} s to begin, {} blocks, {} places, {} houses", b.blocks.len(), b.raid.as_ref().unwrap().stage.ways.places.len(), b.houses.len());
            assert!(!b.over() && took < 30.0 && b.fighters.len() as u32 == map.about().bots + 1);
        }
    }

    #[test]
    fn a_name_is_that_of_one_map() {
        assert!(Map::ALL.iter().all(|m| Map::from_id(m.about().id) == Some(*m)) && Map::from_id("nowhere").is_none());
    }
}
