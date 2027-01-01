//! Matches by our rules for a field with guns fitted out by their class and rounds by their gun (fitting.rs), and the same ones by the parts of the official
//! game: `battle_fittings FIRST_SEED MATCHES [STEPS]`, two lines of JSON for each seed. The player is told what is to be seen and heard: a diagnosis and no score.
//! It asks whether matches still go through: how long he stands at one place, and how long he or the others have a gun and no round for any they carry.

use rayon::prelude::*;
use sandbox_game::battleground::kit::Parts;
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::world::Fighter;
use sandbox_game::battleground::{Battle, BattleConfig, Level};

/// Nothing in any of his guns, and nothing beside them that goes into one.
fn has_none(b: &Battle, f: &Fighter) -> bool {
    let beside = |gun: u8| if b.config.calibres() { f.rounds_by_calibre()[gun as usize] } else { f.spare };
    f.mag + beside(f.gun) == 0 && f.kit.other.is_none_or(|p| p.mag + beside(p.gun) == 0)
}

fn main() {
    let a: Vec<u64> = std::env::args().skip(1).map(|a| a.parse().expect("FIRST_SEED MATCHES [STEPS]")).collect();
    let until = a.get(2).copied().unwrap_or(u64::MAX);
    let each: Vec<(u64, bool)> = (a[0]..a[0] + a[1]).flat_map(|s| [(s, false), (s, true)]).collect();
    each.into_par_iter().for_each(|(seed, parts_fit)| {
        let mut b = Battle::new(seed, BattleConfig { bots_play: Level::High, parts_fit, ..BattleConfig::field() });
        let mut player = Survivor::of(&b.config);
        let (mut armed, mut none, mut bots, mut bots_none) = (0u32, 0u32, 0u32, 0u32);
        let (mut at, mut since, mut stood, mut stood_at) = ((0.0f32, 0.0f32), 0, 0, (0.0, 0.0));
        // Of each gun: how long it was in somebody's hands, and how long with a sight of more than one power.
        let (mut held, mut strong) = ([0u32; 4], [0u32; 4]);
        while !b.over() && b.step < until {
            let next = b.step + 30;
            play_on(&mut b, &mut player, &mut Numb, next, Told { people: true, things: true, ways: true, sounds: true }, std::env::var_os("TRACE").is_some()).expect("lawful acts");
            let me = b.player();
            if me.alive && b.aloft().is_none() {
                (armed, none) = (armed + u32::from(me.armed), none + u32::from(me.armed && has_none(&b, me)));
                if (me.x - at.0).hypot(me.z - at.1) > 3.0 {
                    (at, since) = ((me.x, me.z), b.step);
                } else if b.step - since > stood {
                    (stood, stood_at) = (b.step - since, at);
                }
            }
            for (i, f) in b.fighters.iter().enumerate().filter(|(_, f)| f.alive && f.armed) {
                if i > 0 {
                    (bots, bots_none) = (bots + 1, bots_none + u32::from(has_none(&b, f)));
                }
                held[f.gun as usize] += 1;
                strong[f.gun as usize] += u32::from(f.kit.parts.times() > 1.0);
            }
        }
        let t = b.truth();
        let fitted = b.fighters.iter().filter(|f| f.armed && f.kit.parts != Parts::default()).count();
        println!("{}", serde_json::json!({"seed": seed, "fit": parts_fit, "survived_s": t.survival_s, "place": t.place, "kills": t.kills, "rifle_s": t.rifle_s, "picked_up": t.picked_up, "over": b.over(), "armed_s": armed, "armed_without_a_round_s": none, "bots_armed_s": bots, "bots_without_a_round_s": bots_none, "stood_s": stood as f32 / 30.0, "stood_at": [stood_at.0, stood_at.1], "fitted_at_the_end": fitted, "held_s": held, "with_a_power_s": strong}));
    });
}
