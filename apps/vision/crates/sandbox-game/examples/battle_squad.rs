//! Several players on one side against the island: `battle_squad PLAYERS FIRST_SEED MATCHES [radio|marks]`, one line of JSON for each match.
//! With `marks` they see each other's marks and say nothing. EYES=1 gives them their own eyes and ears; without it they are told what is to be seen and
//! heard, which is a diagnosis and no score. STEPS ends a match early. BANDS=1: they wear the bands of their side and go by them (armband.rs).
//! FIELD=1: by our own rules for a field and not by those nearest to the official game; BANDS then says alone whether there are bands.

use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::senses::{Numb, Senses};
use sandbox_game::battleground::squad::Radio;
use sandbox_game::battleground::survivor::{with_others::play_together, Survivor, Told};
use sandbox_game::battleground::{Battle, BattleConfig, Level};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let of = |n: usize| args[n].parse::<u64>().expect("a number");
    let (players, first, matches, talks) = (of(1) as usize, of(2), of(3), args.get(4).is_none_or(|w| w == "radio"));
    let own = std::env::var_os("EYES").is_some();
    let until = std::env::var("STEPS").ok().and_then(|v| v.parse().ok()).unwrap_or(u64::MAX);
    let mut senses: Box<dyn Senses> = if own { Box::new(Learned::own(&lv_core::device::select_device().expect("a device")).expect("eyes and ears")) } else { Box::new(Numb) };
    let told = if own { Told::default() } else { Told { people: true, things: true, ways: true, sounds: true } };
    for seed in first..first + matches {
        let rules = if std::env::var_os("FIELD").is_some() { BattleConfig::field() } else { BattleConfig::official_close() };
        let mut game = Battle::new(seed, BattleConfig { bots_play: Level::High, armbands: std::env::var_os("BANDS").is_some(), ..rules });
        game.seats_for(players);
        let mut all: Vec<Survivor> = (0..players).map(|_| Survivor::of(&game.config)).collect();
        let mut radio = Radio::new(seed, talks);
        play_together(&mut game, &mut all, senses.as_mut(), &mut radio, until, told, false).expect("lawful acts");
        let each: Vec<_> = (0..players).map(|k| {
            game.sits(k);
            let t = game.truth();
            let by_mates = t.under_fire.iter().filter(|u| u.who < players && u.who != k && u.what == "hit").count();
            if std::env::var_os("SAY").is_some() {
                t.under_fire.iter().filter(|u| u.who < players && u.who != k).for_each(|u| eprintln!("[BATTLE MATES] seed {seed} {} at {k}: {u:?}", u.who));
            }
            serde_json::json!({"survived_s": t.survival_s, "kills": t.kills, "damage": t.damage, "place": t.place, "by_mates": by_mates, "at_mates": t.under_fire.iter().filter(|u| u.who < players && u.who != k).count(), "by_bands": all[k].others.as_ref().map(|o| o.by_bands), "did": all[k].others.as_ref().map(|o| o.did), "by_turns": all[k].behind.did.by_turns})
        }).collect();
        let sum = |key: &str| each.iter().filter_map(|e| e[key].as_f64()).sum::<f64>();
        let best = |key: &str| each.iter().filter_map(|e| e[key].as_f64()).fold(0.0, f64::max);
        println!("{}", serde_json::json!({"seed": seed, "players": players, "radio": talks, "kills": sum("kills"), "last_s": best("survived_s"), "mean_s": sum("survived_s") / players as f64, "place": each.iter().filter_map(|e| e["place"].as_u64()).min(), "words": radio.said, "each": each}));
    }
}
