//! The islands that matches were judged on stay what they are. One row of dice makes the land, the houses, the things and the people one after the other,
//! so one throw more, or in another order, turns every seed into another world, and no judgement of before could be set beside a new one. Whoever means
//! to change an island gives the new one another name; these numbers are not to be written anew for it.

use super::{Battle, BattleConfig, StepInput};

/// What a world is made of, in numbers: 1024 heights together, places of each ground, houses, blocks, things and people with where they are.
fn made(b: &Battle) -> [f64; 12] {
    let s = b.config.size_m;
    let spots: Vec<(f32, f32)> = (0..1024).map(|k| ((k % 32) as f32 + 0.5, (k / 32) as f32 + 0.5)).map(|(x, z)| (x * s / 32.0, z * s / 32.0)).collect();
    let ground = |kinds: &[super::land::Cover]| spots.iter().filter(|(x, z)| kinds.contains(&b.land.cover(*x, *z))).count() as f64;
    let sum = |v: &mut dyn Iterator<Item = f32>| v.map(f64::from).sum::<f64>();
    use super::land::Cover::{Forest, Road, Village};
    [
        sum(&mut spots.iter().map(|(x, z)| b.land.height(*x, *z))), ground(&[Forest]), ground(&[Road, Village]),
        b.houses.len() as f64, sum(&mut b.houses.iter().map(|h| h.lo[0] + h.hi[1])), b.blocks.len() as f64,
        b.loot.len() as f64, sum(&mut b.loot.iter().map(|l| l.x + l.kind as u32 as f32)), sum(&mut b.loot.iter().map(|l| l.z)),
        sum(&mut b.fighters.iter().map(|f| f.x)), sum(&mut b.fighters.iter().map(|f| f.z)), b.cars.len() as f64,
    ]
}

/// How a match went that nobody played: who is left, what was taken, where they are.
fn went(b: &mut Battle, seconds: u32) -> [f64; 3] {
    for _ in 0..seconds {
        b.act_unseen(&[StepInput::wait(30)]).unwrap();
    }
    [b.alive() as f64, b.loot.iter().filter(|l| l.taken).count() as f64, b.fighters.iter().filter(|f| f.alive).map(|f| f64::from(f.x + f.z)).sum()]
}

fn rules() -> [(&'static str, BattleConfig); 3] {
    [("island", BattleConfig::default()), ("official_like", BattleConfig::official_like()), ("official_close", BattleConfig::official_close())]
}

const MADE: [[f64; 12]; 6] = [
    [6681.54, 338.0, 102.0, 102.0, 83897.78, 7617.0, 560.0, 238338.78, 220984.68, 38023.12, 37797.73, 0.0],
    [9610.12, 299.0, 109.0, 101.0, 87661.85, 7148.0, 554.0, 236979.23, 246451.76, 40289.25, 38334.44, 0.0],
    [9682.17, 361.0, 27.0, 550.0, 2302948.18, 132880.0, 3633.0, 7647382.95, 7595238.69, 200646.96, 185757.22, 48.0],
    [9159.67, 321.0, 27.0, 541.0, 2192579.0, 126109.0, 3636.0, 7489228.24, 7302266.99, 201256.63, 217713.98, 48.0],
    [9682.17, 361.0, 27.0, 550.0, 2302948.18, 142983.0, 3633.0, 7647382.95, 7595238.69, 200646.96, 185757.22, 48.0],
    [9159.67, 321.0, 27.0, 541.0, 2192579.0, 136176.0, 3636.0, 7489228.24, 7302266.99, 201256.63, 217713.98, 48.0],
];
const WENT: [[f64; 3]; 2] = [[91.0, 71.0, 77648.94921875], [98.0, 37.0, 400896.681640625]];

#[test]
fn the_islands_of_before_are_made_as_they_were() {
    let now: Vec<[f64; 12]> = rules().iter().flat_map(|(_, c)| [7u64, 995_001].map(|seed| made(&Battle::new(seed, *c)))).collect();
    for (i, (now, was)) in now.iter().zip(MADE).enumerate() {
        // Sines differ in their last figures from one machine to another.
        assert!(now.iter().zip(was).all(|(a, b)| (a - b).abs() <= 1e-4 * b.abs().max(1.0)), "{} seed {}: {now:?} and not {was:?}", rules()[i / 2].0, [7, 995_001][i % 2]);
    }
    assert_eq!(now.len(), MADE.len());
}

/// Step for step the last figures grow, so only where these numbers were written down.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn and_the_bots_go_the_same_ways_on_them() {
    let now: Vec<[f64; 3]> = rules()[..2].iter().map(|(_, c)| went(&mut Battle::new(995_001, *c), 60)).collect();
    assert_eq!(now, WENT, "somebody goes another way");
}

/// All that a player is given by the closest rules, and what is really there, as one number: every sample of the sound, every point of two pictures, and
/// where everybody is to the last bit.
#[cfg(all(windows, target_arch = "x86_64"))]
fn played(seed: u64) -> u64 {
    let mut b = Battle::new(seed, BattleConfig { bots: 40, ..BattleConfig::official_close() });
    let home = b.houses[7].clone();
    let door = *home.openings.iter().find(|o| !o.window).expect("a door");
    (b.phase_left, b.fighters[0].health) = (90, 100.0);
    b.set_down(door.at[0] + door.out.sin() * 2.5, door.at[2] + door.out.cos() * 2.5, door.out + std::f32::consts::PI);
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    let mut takes = |v: u64| sum = (sum ^ v).wrapping_mul(0x100_0000_01b3);
    for act in [StepInput::hold(&["w"], 20), StepInput::hold(&["f"], 1), StepInput::hold(&["w", "LeftShift"], 50), StepInput { dx: 60, ..StepInput::hold(&["f", "w"], 12) }, StepInput::hold(&["q", "c"], 40), StepInput::hold(&["Tab", "g", "i"], 9), StepInput { scroll: 1, ..StepInput::hold(&["m"], 1) }, StepInput::wait(90)] {
        let shown = b.act(&[act]).unwrap();
        shown.audio.iter().for_each(|s| takes(*s as u64));
        if b.step > 200 {
            shown.frame.rgb.iter().for_each(|p| takes(u64::from(*p)));
        }
    }
    b.fighters.iter().for_each(|f| [f.x, f.y, f.z, f.yaw, f.health].iter().for_each(|v| takes(u64::from(v.to_bits()))));
    sum
}

/// Written down on the island as it was before there was another kind of match (d1385b9, 2026-12-30).
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn a_match_by_the_closest_rules_is_the_same_to_the_last_point() {
    assert_eq!([played(7), played(995_001)], [11_724_361_546_866_066_536, 13_473_956_614_451_015_673], "it is played, drawn or heard otherwise");
}

/// Everything of some matches in one number: where everybody is in every step, what the player hears, and pictures on the way.
fn all_of(seed: u64, dark: f32) -> u64 {
    let mut b = Battle::new(seed, BattleConfig { size_m: 400.0, bots: 24, bots_play: super::Level::High, like: false, two_guns: true, parts: true, lamps: true, dim_rooms: true, dark, lamps_draw_fire: false, ..BattleConfig::official_close() });
    (b.config.like, b.goes_on) = (true, true);
    for (i, f) in b.fighters.iter_mut().enumerate() {
        (f.armed, f.mag, f.spare, f.stuns, f.smokes, f.medkits) = (i % 3 > 0, 30, 90, 2, 1, 1);
        f.kit.parts = super::kit::Parts::default().with(super::kit::RAIL, super::kit::LAMP);
    }
    let mut sum = 0xcbf2_9ce4_8422_2325u64;
    let mut eats = |v: u64| sum = (sum ^ v).wrapping_mul(0x0100_0000_01b3);
    for k in 0..90u32 {
        // He looks about, and throws what blinds before his own feet now and then.
        let act = if k % 30 == 9 { StepInput::hold(&["8"], 10) } else { StepInput { dx: 40, ..StepInput::hold(if k % 4 == 0 { &["w"] } else { &[] }, 10) } };
        if k % 30 == 9 {
            b.fighters[0].blind = b.fighters[0].blind.max(75);
        }
        let Ok((_, audio, over)) = b.act_unseen(&[act]) else { break };
        audio.iter().for_each(|v| eats(*v as u16 as u64));
        for f in &b.fighters {
            [f.x, f.y, f.z, f.yaw, f.pitch, f.health, f.kit.dazzled].iter().for_each(|v| eats(u64::from(v.to_bits())));
            eats(u64::from(f.blind) << 32 | u64::from(f.mag));
        }
        if k % 30 == 10 || k % 30 == 29 {
            b.frame().rgb.iter().for_each(|v| eats(u64::from(*v)));
        }
        if over {
            break;
        }
    }
    sum
}

/// Written down before eyes and ears could wear anything and before the lamps of houses: with all of that off nothing is another match.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn with_nothing_new_switched_on_a_match_goes_step_for_step_as_before() {
    let now: Vec<u64> = [(985_900, 0.0), (985_901, 1.0), (985_902, 0.5)].map(|(seed, dark)| all_of(seed, dark)).to_vec();
    assert_eq!(now, [4776038886572675998, 12157441974939688569, 6946922280945594023]);
}
