//! Going into rooms: `battle_rooms FIRST SEEDS [SCENES]` plays every scene with the rules for rooms and without on the same seeds and prints means with their
//! standard errors. SCENES: letters of a (one against one), e (one, and nobody inside), b (two against two), c (four against three), d (the same with a drone),
//! f (one with a drone), g (two with a drone against two), s (one below, one above him); capitals: at night. None: all. `battle_rooms watch SEED SCENE [old]` writes out what happens.
//! ONLY=1: with the rules alone.
//! The players are told people, ways and sounds: no score of anybody's eyes. OLD_BOTS=1: the bots do as before.

use rayon::prelude::*;
use sandbox_game::battleground::room_drills::{play, play_and, set, Came, Scene};
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::Told;

fn mean(v: &[f32]) -> (f32, f32) {
    let n = v.len().max(1) as f32;
    let m = v.iter().sum::<f32>() / n;
    (m, (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / (n - 1.0).max(1.0) / n).sqrt())
}

fn scene(c: char) -> Scene {
    let (players, inside, drone) = match c.to_ascii_lowercase() { 'a' => (1, 1, false), 'e' => (1, 0, false), 'f' => (1, 1, true), 'b' => (2, 2, false), 'g' => (2, 2, true), 's' => (1, 1, false), 'h' => (1, 1, false), 'k' => (2, 2, false), 'c' => (4, 3, false), _ => (4, 3, true) };
    let number = |name: &str| std::env::var(name).ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
    Scene { players, inside, dark: if c.is_ascii_uppercase() { 1.0 } else { 0.0 }, drone, old_bots: std::env::var_os("OLD_BOTS").is_some(), above: c.eq_ignore_ascii_case(&'s'), holds: matches!(c.to_ascii_lowercase(), 'h' | 'k'), late: number("LATE"), gives: number("GIVES") as u8 }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().collect();
    let told = Told { people: true, things: true, ways: true, sounds: true };
    if args[1] == "watch" {
        let s = scene(args[3].chars().next().unwrap_or('a'));
        let (b, house) = set(args[2].parse()?, s).ok_or("no such scene")?;
        let h = b.houses[house].clone();
        println!("house {:.1?} to {:.1?}, {} storeys, floor {:.1}", h.lo, h.hi, h.storeys, h.floor);
        h.openings.iter().for_each(|o| println!("  {} at {:.1?} out {:.0} storey {} half {:?}", if o.window { "window" } else { "door" }, o.at, o.out.to_degrees(), o.storey, b.leaves(o).iter().map(|d| b.door_way(*d).1).collect::<Vec<_>>()));
        let every: u64 = std::env::var("EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
        let came = play_and(s, b, house, args.get(4).is_none_or(|w| w != "old"), &mut Numb, told, false, &mut |b, all| {
            if b.step % every == 0 {
                for (i, f) in b.fighters.iter().enumerate().filter(|(_, f)| f.alive) {
                    let in_ = b.room_of([f.x, f.y + 0.1, f.z]).is_some();
                    let says = all.get(i).map_or(f.bot_says(), |p| p.rooms.says());
                    println!("t{} {i} at {:.1},{:.1} yaw {:.0} pitch {:.2} lean {:.1} health {:.0} mag {} {}{} {says}", b.step, f.x, f.z, f.yaw.to_degrees().rem_euclid(360.0), f.pitch, f.lean, f.health, f.mag, if in_ { "in" } else { "out" }, if f.blind > 0 { format!(" blind {}", f.blind) } else { String::new() });
                }
                b.drones.iter().for_each(|d| println!("t{} drone of {} at {:.1?} {:?}", b.step, d.by, d.at, d.goes));
            }
        })?;
        println!("{came:?}");
        return Ok(());
    }
    let only = std::env::var_os("ONLY").is_some();
    let (first, seeds) = (args[1].parse::<u64>()?, args[2].parse::<u64>()?);
    for c in args.get(3).map_or("aefbcdAEFBCD", String::as_str).chars() {
        let s = scene(c);
        let all: Vec<[Came; 2]> = (first..first + seeds).into_par_iter().filter_map(|seed| { let (b, h) = set(seed, s)?; Some([true, false].map(|rules| if !rules && only { Came::default() } else { Came { seed, ..play(s, b.clone(), h, rules, &mut Numb, told, false).expect("lawful acts") } })) }).collect();
        println!("scene {c}: {} against {}{}{}, {} seeds", s.players, s.inside, if s.drone { ", a drone" } else { "" }, if s.dark > 0.5 { ", night" } else { "" }, all.len());
        for (k, name) in ["rules", "without"].iter().enumerate() {
            let of = |f: &dyn Fn(&Came) -> f32| { let (m, e) = mean(&all.iter().map(|a| f(&a[k])).collect::<Vec<_>>()); format!("{m:5.2} +- {e:.2}") };
            let sum = |f: &dyn Fn(&Came) -> u32| all.iter().map(|a| f(&a[k])).sum::<u32>();
            println!("  {name:8} won {} lived {} seconds {} first hit {} shown {} | mates hit {} passed {} swept {} | in {} too soon {} | stuns {} flown {} given up {} cleared {} | thrown at them {} blasts {} harm {} blinded {} planned {} off walls {} bursts {} shaken {}", of(&|c| f32::from(u8::from(c.won))), of(&|c| c.lived), of(&|c| c.seconds), of(&|c| c.first as f32), of(&|c| c.shown_s), sum(&|c| c.mates_hit), sum(&|c| c.mates_passed), sum(&|c| c.swept), sum(&|c| c.went_in), sum(&|c| c.alone_in), sum(&|c| c.stuns), sum(&|c| c.flown), sum(&|c| c.given_up), sum(&|c| u32::from(c.cleared)), sum(&|c| c.thrown_at), sum(&|c| c.blasts), sum(&|c| c.blast_harm as u32), sum(&|c| c.blinded), sum(&|c| c.planned), sum(&|c| c.off_walls), sum(&|c| c.bursts), sum(&|c| c.shaken));
        }
        let more = mean(&all.iter().map(|a| f32::from(u8::from(a[0].won)) - f32::from(u8::from(a[1].won))).collect::<Vec<_>>());
        let lives = mean(&all.iter().map(|a| a[0].lived - a[1].lived).collect::<Vec<_>>());
        println!("  rules - without: won {:+.3} +- {:.3}, lived {:+.3} +- {:.3}", more.0, more.1, lives.0, lives.1);
        if std::env::var_os("EACH").is_some() {
            all.iter().for_each(|a| println!("    {} rules won {} first {} {:.0} s shown {:.1} gave up {} went in {} mates hit {} swept {} | without won {} first {} {:.0} s in {}", a[0].seed, a[0].won, a[0].first, a[0].seconds, a[0].shown_s, a[0].given_up, a[0].went_in, a[0].mates_hit, a[0].swept, a[1].won, a[1].first, a[1].seconds, a[1].went_in));
        }
    }
    Ok(())
}
