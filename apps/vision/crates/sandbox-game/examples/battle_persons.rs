//! What does the picture from behind the shoulder show that the eye does not? `battle_persons FIRST_SEED MATCHES LEVEL`: at every look of
//! matches (the player is told everything) both pictures are taken, and it is counted who can be seen in either, by where the player stands.

use rayon::prelude::*;
use sandbox_game::battleground::senses::{people_shown, Numb};
use sandbox_game::battleground::survivor::{Survivor, Told};
use sandbox_game::battleground::world::Solid;
use sandbox_game::battleground::{Battle, BattleConfig, Level};

const PLACES: [&str; 5] = ["in a house", "before a door or window", "behind cover", "beside a wall", "in the open"];

fn place(b: &Battle) -> usize {
    let me = b.player();
    let at = [me.x, me.y + 0.2, me.z];
    if b.room_of(at).is_some() {
        return 0;
    }
    if b.houses.iter().flat_map(|h| &h.openings).any(|o| o.storey == 0 && (o.at[0] - me.x).hypot(o.at[2] - me.z) < 3.0) {
        return 1;
    }
    let ahead = b.first_solid([me.x, me.y + 0.9, me.z], [me.yaw.sin(), 0.0, me.yaw.cos()], 2.0);
    if ahead < 2.0 {
        return 2;
    }
    let beside = b.blocks.iter().any(|k| matches!(k.solid, Solid::Wall | Solid::Rock) && me.x > k.lo[0] - 1.2 && me.x < k.hi[0] + 1.2 && me.z > k.lo[1] - 1.2 && me.z < k.hi[1] + 1.2);
    if beside { 3 } else { 4 }
}

fn picture(b: &Battle, name: &str) {
    let f = b.frame();
    std::fs::write(format!("{name}.rgb"), f.rgb).unwrap();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (first, count) = (args[1].parse::<u64>().unwrap(), args[2].parse::<u64>().unwrap());
    let level = Level::from_id(&args[3]).unwrap();
    // looks, by the eye, from the shoulder, only the eye, only the shoulder, only the shoulder and he cannot see the player, seen by the eye and he cannot
    let all = (first..first + count)
        .into_par_iter()
        .map(|seed| {
            let mut sum = [[0u32; 7]; 5];
            let mut b = Battle::new(seed, BattleConfig { bots_play: level, ..BattleConfig::default() });
            let mut player = Survivor::of(&b.config);
            let (mut frame, mut audio, mut known) = (b.frame(), Vec::new(), 0);
            while !b.over() {
                if !b.map_open {
                    let own: Vec<usize> = people_shown(&b).iter().map(|s| s.who).collect();
                    if std::env::var_os("SHOW").is_some() && seed == first && b.step % 900 < 20 { picture(&b, &format!("eye_{}", b.step)); }
                    b.third = true;
                    if std::env::var_os("SHOW").is_some() && seed == first && b.step % 900 < 20 { picture(&b, &format!("shoulder_{}", b.step)); }
                    let behind: Vec<usize> = people_shown(&b).iter().map(|s| s.who).collect();
                    b.third = false;
                    let me = b.player();
                    // The chest and the head: whoever sees neither does not see it.
                    let hidden = |i: &usize| { let e = b.fighters[*i].eye(); b.blocked(e, me.chest()) && b.blocked(e, me.eye()) };
                    let s = &mut sum[place(&b)];
                    s[0] += 1;
                    s[1] += own.len() as u32;
                    s[2] += behind.len() as u32;
                    s[3] += own.iter().filter(|i| !behind.contains(i)).count() as u32;
                    s[4] += behind.iter().filter(|i| !own.contains(i)).count() as u32;
                    s[5] += behind.iter().filter(|i| !own.contains(i) && hidden(i)).count() as u32;
                    s[6] += own.iter().filter(|i| hidden(i)).count() as u32;
                }
                let now = b.mixer.heard.len();
                let Ok(shown) = player.turn_of(&mut b, &mut Numb, &frame, &audio, known, Told { people: true, things: true, ways: true, sounds: true }, false) else { break };
                (frame, audio, known) = (shown.frame, shown.audio, now);
            }
            sum
        })
        .reduce(|| [[0; 7]; 5], |a, b| std::array::from_fn(|i| std::array::from_fn(|k| a[i][k] + b[i][k])));
    for (name, s) in PLACES.iter().zip(all) {
        println!("{name:24} {:6} looks: the eye {:5}, the shoulder {:5} | only the eye {:4}, only the shoulder {:4} | sees and is not seen: the eye {:4}, the shoulder more {:4}", s[0], s[1], s[2], s[3], s[4], s[6], s[5]);
    }
}
