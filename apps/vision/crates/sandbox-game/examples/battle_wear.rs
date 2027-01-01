//! What is worn before the eyes and on the ears, in numbers: `battle_wear eyes FIRST SEEDS`, `ears`, `lamps` for what it does to
//! put the lamp of a room out, `night`, `looks FIRST SEEDS
//! [FOLDER]` for what its learned eye makes of the pictures, `hears` for what the
//! learned ears of the player make of it, and `matches` for whole matches by the rules `BATTLE_TRY` asks for, told player and all: who wears what in them. Duels of two bots who are alike but for it, in every scene.

use sandbox_game::battleground::ear_wear_drills::{table, Case};
use sandbox_game::battleground::earwear::{CHEAP, HEADSET, WIRELESS};
use sandbox_game::battleground::night_sights::{self, DIGITAL, FUSED, GREEN, QUAD, THERMAL, WHITE};
use sandbox_game::battleground::senses::{told_sights, Senses, Sight, SightKind};
use sandbox_game::battleground::wear::{Before, EARS, EYES, NIGHT, SHADES};
use sandbox_game::battleground::wear_drills::{before_it, lamp_out, wins, Dress, Scene};
use sandbox_game::battleground::SoundKind;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let (first, seeds): (u64, u64) = (args[2].parse()?, args[3].parse()?);
    let on_ears = [("bare ears", 0), ("cheap earpieces", CHEAP), ("wireless", WIRELESS), ("headset", HEADSET)];
    if args[1] == "hears" {
        let cases = [(SoundKind::Run, vec![8.0, 20.0, 35.0, 50.0, 62.0]), (SoundKind::Walk, vec![6.0, 14.0, 26.0]), (SoundKind::Reload, vec![6.0, 14.0, 26.0]), (SoundKind::Shot, vec![20.0, 60.0, 150.0])];
        for fires in [false, true] {
            for (kind, far) in &cases {
                for metres in far.iter().filter(|m| !fires || *kind == SoundKind::Run && **m < 40.0) {
                    for (name, worn) in on_ears {
                        let (knows, wrong, off, times) = table(first, seeds, worn, Case { kind: *kind, metres: *metres, fires });
                        let part = knows as f32 / seeds as f32;
                        println!("{:8} {metres:4} m{} {name:16} knows {knows:3} of {seeds} (+- {:.1}), elsewhere {wrong:3}, off {off:4.0} degrees, {times:.2} times as far", format!("{kind:?}"), if fires { ", firing" } else { "" }, (part * (1.0 - part) * seeds as f32).sqrt());
                    }
                }
            }
        }
        return Ok(());
    }
    let tubes = [("digital", DIGITAL), ("green", GREEN), ("white", WHITE), ("four tubes", QUAD), ("warmth", THERMAL), ("fused", FUSED)];
    if args[1] == "looks" {
        let mut eyes = sandbox_game::battleground::island_eyes::Learned::own(&candle_core::Device::Cpu)?;
        eyes.painted(sandbox_game::battleground::BattleConfig::official_close().drawn());
        let mut all: Vec<(&str, f32, usize, u8, Before)> = vec![("bare, day", 0.0, EYES, 0, Before::Nothing), ("dark glasses, day", 0.0, EYES, SHADES, Before::Shades), ("bare, night", 1.0, EYES, 0, Before::Nothing), ("dark glasses, night", 1.0, EYES, SHADES, Before::Shades)];
        all.extend(tubes.iter().map(|(name, kind)| (*name, 1.0, NIGHT, *kind, Before::Night)));
        for (name, dark, place, kind, before) in all {
            let (mut there, mut found, mut invented, mut asked) = (0, 0, 0, 0);
            for seed in first..first + seeds {
                let Some(mut b) = before_it(seed, dark) else { continue };
                let gear = &mut b.fighters[0].kit.gear;
                (gear.has[place], gear.before) = (kind, before);
                gear.charge = night_sights::lasts(gear.has[NIGHT]);
                let f = b.frame();
                if let Some(folder) = args.get(4).filter(|_| seed < first + 3) {
                    std::fs::write(format!("{folder}/{}_{seed}.ppm", name.replace([' ', ','], "_")), [format!("P6\n{} {}\n255\n", f.width, f.height).into_bytes(), f.rgb.clone()].concat())?;
                }
                asked += 1;
                let truly = told_sights(&b, SightKind::Person);
                // Of the eye's own width of view into that of the picture.
                let part = sandbox_game::battleground::view::focal() / b.focal();
                let said: Vec<Sight> = eyes.look_at_picture(&f).sights.iter().filter(|s| s.kind == SightKind::Person).map(|s| Sight { right: (s.right.tan() * part).atan(), up: (s.up.tan() * part).atan(), ..*s }).collect();
                let hit = |a: &Sight, b: &Sight| (a.right - b.right).abs() < 0.06 && (a.up - b.up).abs() < 0.09;
                there += truly.len();
                found += truly.iter().filter(|t| said.iter().any(|s| hit(s, t))).count();
                invented += said.iter().filter(|s| !truly.iter().any(|t| hit(s, t))).count();
            }
            let p = found as f32 / there.max(1) as f32;
            println!("{name:22} of {asked} pictures by the law somebody is made out in {there:3}; the learned eye finds {found:3} ({:.2} +- {:.2}) and invents {invented}", p, (p * (1.0 - p) / there.max(1) as f32).sqrt());
        }
        return Ok(());
    }
    if args[1] == "matches" {
        use sandbox_game::battleground::senses::Numb;
        use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
        use sandbox_game::battleground::{Battle, BattleConfig};
        for seed in first..first + seeds {
            let mut b = Battle::new(seed, BattleConfig { size_m: 1500.0, bots: 50, ..BattleConfig::official_close() });
            let mut player = Survivor::of(&b.config);
            let (mut most, mut before, mut keys) = ([0usize; 3], [0usize; 2], 0);
            while !b.over() && b.step < 30 * 1200 {
                let until = b.step + 300;
                play_on(&mut b, &mut player, &mut Numb, until, Told { people: true, things: true, ways: true, sounds: true }, false)?;
                let bots = || b.fighters.iter().skip(1).filter(|f| f.alive);
                most = std::array::from_fn(|p| most[p].max(bots().filter(|f| f.kit.gear.has[p] > 0).count()));
                before = [Before::Shades, Before::Night].map(|w| bots().filter(|f| f.kit.gear.before == w).count()).iter().zip(before).map(|(a, b)| b.max(*a)).collect::<Vec<_>>().try_into().expect("two");
                keys = player.hands.eyes.times;
            }
            let t = b.truth();
            println!("seed {seed}: place {} kills {} after {:.0} s; bots at once with glasses, ears, night sights {most:?}, before their eyes {before:?}; the player has {:?} and changed it {keys} times; lamps out {} of {}", t.place, t.kills, b.step as f32 / 30.0, b.player().kit.gear.has, b.house_lamps.all.iter().filter(|l| l.broke.is_some()).count(), b.house_lamps.all.len());
        }
        return Ok(());
    }
    if args[1] == "lamps" {
        let all: Vec<_> = (first..first + seeds).filter_map(lamp_out).collect();
        let sum = |f: &dyn Fn(&sandbox_game::battleground::wear_drills::LampOut) -> f32| all.iter().map(f).sum::<f32>();
        // By houses, for the lines into one of them are not apart from each other.
        let off = |f: &dyn Fn(&sandbox_game::battleground::wear_drills::LampOut) -> (f32, f32)| {
            let (n, of) = (sum(&|a| f(a).0), sum(&|a| f(a).1));
            let part = n / of.max(1.0);
            (part * 100.0, all.iter().map(|a| (f(a).0 - part * f(a).1).powi(2)).sum::<f32>().sqrt() / of.max(1.0) * 100.0)
        };
        println!("{} houses at night, {} lines from outside into a room", all.len(), sum(&|a| a.lines as f32));
        let say = |name: &str, (part, off): (f32, f32)| println!("{name:60} {part:5.1} +- {off:.1} of a hundred");
        say("seen from outside while the lamp burns", off(&|a| (a.lit as f32, a.lines as f32)));
        say("seen from outside when it is out", off(&|a| (a.out as f32, a.lines as f32)));
        say("bots told by a silenced round into the lamp", off(&|a| (a.told[0] as f32, a.bots as f32)));
        say("bots told by the same round without a lamp there", off(&|a| (a.told[1] as f32, a.bots as f32)));
        println!("time to know him, of that by day: {:.2} lit, {:.2} dark", sum(&|a| a.slow[0]) / all.len() as f32, sum(&|a| a.slow[1]) / all.len() as f32);
        return Ok(());
    }
    let dresses: Vec<(&str, Dress)> = match args[1].as_str() {
        "eyes" => {
            let shades = Dress::with(EYES, SHADES, Before::Shades);
            vec![("nothing", Dress::default()), ("dark glasses", shades), ("dark glasses, kept on", shades.kept())]
        }
        "ears" => on_ears.iter().map(|(name, kind)| (*name, Dress::with(EARS, *kind, Before::Nothing)))
            .chain([("headset, other helmet 3", Dress { others_helmet: 3, ..Dress::with(EARS, HEADSET, Before::Nothing) }), ("nothing, other helmet 3", Dress { others_helmet: 3, ..Dress::default() })]).collect(),
        "night" => std::iter::once(("bare eyes".to_string(), Dress::default())).chain(tubes.iter().flat_map(|(name, kind)| {
            let on = Dress::with(NIGHT, *kind, Before::Night);
            [(name.to_string(), on), (format!("{name}, kept on"), on.kept())]
        })).map(|(name, dress)| (&*name.leak(), dress)).collect(),
        other => return Err(format!("{other}?").into()),
    };
    for (name, dress) in dresses {
        for scene in Scene::ALL {
            let (part, off, ended) = wins(first, seeds, scene, dress);
            println!("{name:24} {:28} wins {:5.1} +- {:.1} of {ended}", format!("{scene:?}"), part * 100.0, off * 100.0);
        }
    }
    Ok(())
}
