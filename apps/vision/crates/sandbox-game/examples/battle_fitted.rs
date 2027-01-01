//! What guns carry by the rules of fitting.rs and by those of the official game.
//! `battle_fitted count FIRST_SEED MATCHES SECONDS`: who has what on which gun, bots and a player who is told what there is; and of those with a short gun and no
//! sight on it how far the nearest is that they could use. `battle_fitted marks FOLDER`: the mark beside the sign and the cartons of every calibre.
//! `battle_fitted sheet FOLDER OLD0 .. OLD3 NEW0 .. NEW3`: the four guns with parts as five figures each, one row for each of the two rules.

use rayon::prelude::*;
use sandbox_game::battleground::figure::rifles::{self, Cycle};
use sandbox_game::battleground::figure::solid::{add, cross, dot, lights, mul, skin, sub, unit, Heap, Hit, Solid, V};
use sandbox_game::battleground::fitting::RAILED;
use sandbox_game::battleground::kit::{Find, Parts, KINDS, MAGAZINE, MUZZLE, SIGHT, SLOTS};
use sandbox_game::battleground::look::Style;
use sandbox_game::battleground::senses::Numb;
use sandbox_game::battleground::survivor::{play_on, Survivor, Told};
use sandbox_game::battleground::world::{Loot, LootKind};
use sandbox_game::battleground::{Battle, BattleConfig, Level};

fn ppm(folder: &str, name: &str, [w, h]: [usize; 2], rgb: &[u8]) {
    std::fs::write(format!("{folder}/{name}.ppm"), [format!("P6 {w} {h} 255\n").as_bytes(), rgb].concat()).expect("the folder is there");
}

fn count(first: u64, matches: u64, seconds: u64) {
    for parts_fit in [false, true] {
        // Of each gun: how many, and how many with each kind in each slot. Of short guns without a sight: within so many metres of one they could use.
        let all: Vec<([[u32; 8]; 4 * SLOTS], [u32; 4], [u32; 4])> = (first..first + matches).into_par_iter().map(|seed| {
            let mut b = Battle::new(seed, BattleConfig { size_m: 800.0, bots: 40, bots_play: Level::High, parts_fit, ..BattleConfig::field() });
            let mut player = Survivor::of(&b.config);
            play_on(&mut b, &mut player, &mut Numb, 30 * seconds, Told { people: true, things: true, ways: true, sounds: true }, false).expect("lawful acts");
            let (mut has, mut guns, mut near) = ([[0u32; 8]; 4 * SLOTS], [0u32; 4], [0u32; 4]);
            for (i, f) in b.fighters.iter().enumerate().filter(|(_, f)| f.alive && f.armed) {
                let g = f.gun as usize;
                guns[g] += 1;
                (0..SLOTS).for_each(|s| has[g * SLOTS + s][f.kit.parts.0[s] as usize] += 1);
                if g == 2 && f.kit.parts.0[SIGHT] == 0 {
                    let sights = b.lying.iter().enumerate().filter(|(n, l)| !l.taken && matches!(l.what, Find::Part { slot, .. } if slot as usize == SIGHT) && b.has_use_for(i, *n));
                    let m = sights.map(|(_, l)| (l.at[0] - f.x).hypot(l.at[2] - f.z)).fold(f32::INFINITY, f32::min);
                    near[if m < 5.0 { 0 } else if m < 40.0 { 1 } else if m < 120.0 { 2 } else { 3 }] += 1;
                }
            }
            (has, guns, near)
        }).collect();
        println!("== {}", if parts_fit { "by class" } else { "official" });
        for g in 0..4 {
            let n: u32 = all.iter().map(|a| a.1[g]).sum();
            let of = |s: usize, k: usize| all.iter().map(|a| a.0[g * SLOTS + s][k]).sum::<u32>();
            let rows: Vec<String> = (0..SLOTS).map(|s| format!("{:?}", (1..=KINDS[s] as usize).map(|k| of(s, k)).collect::<Vec<_>>())).collect();
            println!("gun {g}: {n} of them; sights {} muzzles {} grips {} magazines {} rails {}", rows[0], rows[1], rows[2], rows[3], rows[4]);
        }
        println!("short guns without a sight, by how far the nearest is that would be taken: under 5 m, 40 m, 120 m, farther: {:?}", (0..4).map(|k| all.iter().map(|a| a.2[k]).sum::<u32>()).collect::<Vec<_>>());
    }
}

fn stage() -> Battle {
    let mut b = Battle::new(7, BattleConfig { bots: 12, size_m: 400.0, body_camera: false, ..BattleConfig::field() });
    b.sets_up(Vec::new());
    b.lying.clear();
    b.loot.clear();
    b.set_down(200.0, 200.0, 0.0);
    b.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
    (b.config.like, b.third) = (false, false);
    b
}

fn marks(folder: &str) {
    let things: [(&str, Option<LootKind>, u8, u8, u8); 8] = [
        ("rounds_0", Some(LootKind::Ammo), 0, 0, 0), ("rounds_1", Some(LootKind::Ammo), 0, 0, 1), ("rounds_2", Some(LootKind::Ammo), 0, 0, 2), ("rounds_3", Some(LootKind::Ammo), 0, 0, 3),
        ("silencer_2", None, MUZZLE as u8, 3, 2), ("magazine_3", None, MAGAZINE as u8, 1, 3), ("dot_ak", None, SIGHT as u8, 1, 1), ("holo_rail", None, SIGHT as u8, 2, RAILED),
    ];
    for (name, loot, slot, kind, make) in things {
        let mut b = stage();
        let me = &mut b.fighters[0];
        (me.armed, me.mag, me.spare, me.pitch) = (true, 30, 60, -0.75);
        let (x, z) = (200.1, 201.25);
        let at = [x, b.land.height(x, z), z];
        match loot {
            Some(kind) => b.loot.push(Loot { kind, x, y: at[1], z, taken: false, gun: make }),
            None => b.lays(Find::Part { slot, kind }, Some(make), at),
        }
        ppm(folder, name, [1024, 576], &b.frame().rgb);
    }
    // The four beside each other, as somebody sees them who stands over them, and from four metres.
    for (name, far, apart, pitch) in [("cartons", 1.0f32, 0.42f32, -0.85f32), ("cartons_4m", 4.0, 0.7, -0.33)] {
        let mut b = stage();
        for g in 0..4u8 {
            let (x, z) = (200.0 + (f32::from(g) - 1.5) * apart, 200.0 + far);
            b.loot.push(Loot { kind: LootKind::Ammo, x, y: b.land.height(x, z), z, taken: false, gun: g });
        }
        (b.fighters[0].pitch, b.fighters[0].armed) = (pitch, false);
        ppm(folder, name, [1024, 576], &b.frame().rgb);
    }
}

fn first(all: &[Solid], o: V, d: V, fine: bool) -> Option<(usize, Hit)> {
    all.iter().enumerate().filter(|(_, s)| (fine || !s.fine) && s.may_meet(o, d)).filter_map(|(i, s)| s.meets(o, d).map(|h| (i, h))).min_by(|a, b| a.1.t.total_cmp(&b.1.t))
}

/// A gun from its left before a pale wall, four lines of sight to a point.
fn from_the_left(gun: u8, parts: Parts, [w, h]: [usize; 2]) -> Vec<u8> {
    let style = Style { sun: unit([-0.55, 0.72, -0.20]), ..Style::of(7, false) };
    let mut heap = Heap::default();
    rifles::rifle(&mut heap, [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], gun, parts, parts.times() > 1.0, 3 + u64::from(gun), 0.0006, Cycle::default(), false);
    rifles::fit(&mut heap, [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], gun, parts, false, 0.0006);
    let all = heap.all;
    let mid = [0.17, 0.17, 0.09, 0.245][gun as usize];
    let (eye, at, wide): (V, V, f32) = ([-1.6, 0.10, mid], [0.0, -0.03, mid], 1.24);
    let ahead = unit(sub(at, eye));
    let right = unit(cross([0.0, 1.0, 0.0], ahead));
    let (up, far) = (cross(ahead, right), { let d = sub(at, eye); dot(d, d).sqrt() });
    let each = wide / w as f32;
    (0..h).into_par_iter().flat_map_iter(|y| { let all = &all; let style = &style; (0..w).flat_map(move |x| {
        let mut sum = [0.0f32; 3];
        for k in 0..4 {
            let (u, v) = ((x as f32 + (k % 2) as f32 / 2.0 + 0.25 - w as f32 / 2.0) * each, (h as f32 / 2.0 - y as f32 - (k / 2) as f32 / 2.0 - 0.25) * each);
            let d = unit(add(mul(ahead, far), add(mul(right, u), mul(up, v))));
            let c = first(all, eye, d, true).map_or([186.0, 188.0, 190.0], |(i, hit)| {
                let s = &all[i];
                let p = add(eye, mul(d, hit.t));
                let bare = s.normal(&hit);
                let (c, n, gloss) = skin(s, &hit, add(p, [0.0, 1.2, 0.0]), hit.t * each / far, dot(bare, d).abs());
                let open = if dot(bare, style.sun) > 0.0 && first(all, add(p, mul(bare, 0.0015)), style.sun, false).is_none() { 1.0 } else { 0.0 };
                lights(style, s.paint.kind, c, n, gloss, open, 1.0, mul(d, -1.0))
            });
            sum = add(sum, c.map(|v| v.clamp(0.0, 255.0)));
        }
        sum.map(|v| (v / 4.0) as u8)
    }) }).collect()
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |k: usize| a[k].parse::<u64>().expect("a number");
    match a[0].as_str() {
        "count" => count(n(1), n(2), n(3)),
        "marks" => marks(&a[1]),
        "sheet" => for (k, digits) in a[2..10].iter().enumerate() {
            let parts = Parts(std::array::from_fn(|s| digits.as_bytes()[s] - b'0'));
            ppm(&a[1], &format!("fitted_{}_{}", ["old", "new"][k / 4], k % 4), [760, 300], &from_the_left((k % 4) as u8, parts, [760, 300]));
        },
        _ => panic!("count, marks or sheet"),
    }
}
