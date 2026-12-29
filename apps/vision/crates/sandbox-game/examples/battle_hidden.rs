//! Who is seen from how far, standing, crouched and prone: by a bot, in the picture, and by the player's own eyes.
//! `battle_hidden FIRST PLACES [MODEL_FOLDER]`, with the folder by the eyes a match is played with, on the graphics card; `blind` asks
//! no eyes and is quick; a fourth word, as `Field`, takes only people on such ground: the same places and the same people on the bare island and where grass and bushes grow.
//! A person counts as found when the eyes name one within two and a half degrees of where he is.

use rayon::prelude::*;
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::senses::{SightKind, Senses};
use sandbox_game::battleground::view::{focal, View};
use sandbox_game::battleground::{Battle, BattleConfig};
use sandbox_world::rng::Rng;

const FAR: [f32; 8] = [10.0, 20.0, 30.0, 45.0, 60.0, 80.0, 100.0, 150.0];
const REACH: f32 = 95.0;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (first, places) = (args[1].parse::<u64>().unwrap(), args[2].parse::<u64>().unwrap());
    for green in [false, true] {
        // Distance, stance -> looked at, seen by a bot, in the picture, found by the eyes, and seen by exactly one of bot and picture.
        let eyes_of = || match args.get(3) {
            Some(folder) if folder != "blind" => Learned::patient(folder.as_ref(), &lv_core::device::select_device().unwrap()).unwrap(),
            _ => Learned::own(&candle_core::Device::Cpu).unwrap(),
        };
        // One after the other on the card.
        let threads = if args.get(3).is_some_and(|a| a != "blind") { 1 } else { 6 };
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        let counts = pool.install(|| (first..first + 24)
            .into_par_iter()
            .map_init(eyes_of, |eyes, seed| {
                let mut sum = [[[0u32; 5]; 3]; 8];
                let mut dice = Rng::new(seed ^ 0x6869_6465);
                let mut game = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 8, real: true, green, ..BattleConfig::default() });
                let mut done = 0;
                for _ in 0..places * 60 {
                    if done == places {
                        break;
                    }
                    let (x, z, way) = (dice.range_f32(40.0, 760.0), dice.range_f32(40.0, 760.0), dice.range_f32(-3.1, 3.1));
                    let k = (dice.next_u64() % 8) as usize;
                    let (tx, tz) = (x + way.sin() * FAR[k], z + way.cos() * FAR[k]);
                    if !(20.0..780.0).contains(&tx) || !(20.0..780.0).contains(&tz) || !game.free(x, z) || !game.free(tx, tz) || game.land.height(x, z) < 0.7 || game.land.height(tx, tz) < 0.7 {
                        continue;
                    }
                    game.set_down(x, z, way + dice.range_f32(-0.2, 0.2));
                    let y = game.land.height(tx, tz);
                    // Every one of them in clothes of another colour.
                    let who = 1 + done as usize % 8;
                    game.fighters.iter_mut().skip(1).enumerate().for_each(|(i, f)| f.alive = i + 1 == who);
                    let him = &mut game.fighters[who];
                    (him.x, him.y, him.z, him.yaw, him.stance, him.swims) = (tx, y, tz, dice.range_f32(-3.1, 3.1), 0, false);
                    // Open ground between them, as far as earth, walls and trunks go.
                    if game.blocked(game.player().eye(), game.fighters[who].chest()) {
                        continue;
                    }
                    let cover = game.land.cover(tx, tz);
                    if args.get(4).is_some_and(|only| *only != format!("{cover:?}")) {
                        continue;
                    }
                    done += 1;
                    for stance in 0..3 {
                        game.fighters[who].stance = stance;
                        if game.blocked(game.player().eye(), game.fighters[who].chest()) {
                            continue;
                        }
                        let bot = game.sees(0, who, REACH);
                        let points = View::of(&game).shown().iter().find(|s| s.0 == who).map_or(0, |s| s.1);
                        // As much as a head and shoulders of him: a sixth of his standing size.
                        let shown = points as f32 > (focal() / FAR[k]).powi(2) * 0.75 / 6.0 && points >= 4;
                        let look = if args.get(3).is_some_and(|a| a == "blind") { Default::default() } else { eyes.look_at_picture(&game.frame()) };
                        let me = game.player();
                        let at = sandbox_game::battleground::world::turn_between(me.yaw, (tx - x).atan2(tz - z));
                        let found = look.sights.iter().any(|s| s.kind == SightKind::Person && (s.right - at).abs() < 0.044);
                        let c = &mut sum[k][stance];
                        for (n, yes) in c.iter_mut().zip([true, bot, shown, found, bot != shown]) {
                            *n += u32::from(yes);
                        }
                    }
                }
                sum
            })
            .reduce(|| [[[0u32; 5]; 3]; 8], |mut a, b| {
                a.iter_mut().flatten().flatten().zip(b.iter().flatten().flatten()).for_each(|(p, q)| *p += q);
                a
            }));
        println!("{}: seen by a bot / shown in the picture / found by the eyes, not both: by exactly one of bot and picture, in percent (places)", if green { "GREEN" } else { "BARE" });
        for (k, far) in FAR.iter().enumerate() {
            let cell = |c: &[u32; 5]| { let p = |i: usize| c[i] * 100 / c[0].max(1); format!("{:>3} /{:>3} /{:>3} not both {:>3} ({:>3})", p(1), p(2), p(3), p(4), c[0]) };
            println!("{far:>4} m   stands {}   crouches {}   lies {}", cell(&counts[k][0]), cell(&counts[k][1]), cell(&counts[k][2]));
        }
    }
}
