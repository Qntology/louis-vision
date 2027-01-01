//! Does the mosaic over faces change what the learned eye finds? `battle_mosaic FIRST_SEED PAIRS`: of each look at people near by two pictures are made, with and
//! without it, and a third as a stream leaves the one without. The eye (Graded) says whom it finds in each and how sure it is at every head. What the stream
//! changes is the measure for what the mosaic changes.

use sandbox_game::battleground::bodycam_eyes::{for_the_eye, level_on};
use sandbox_game::battleground::island_eyes::Learned;
use sandbox_game::battleground::senses::{people_shown, turn_to, Drawn, Look, Senses, Sight, SightKind, SAME_PLACE};
use sandbox_game::battleground::video::streamed;
use sandbox_game::battleground::{Battle, BattleConfig};
use sandbox_game::render::GameFrame;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (first, pairs) = (args[1].parse::<u64>().expect("a seed"), args[2].parse::<usize>().expect("how many"));
    let mut eye = Learned::own(&candle_core::Device::Cpu).expect("its own eye");
    eye.painted(Drawn::Graded);
    let people = |l: &Look| -> Vec<Sight> { l.sights.iter().filter(|s| s.kind == SightKind::Person).copied().collect() };
    let same = |a: &Sight, b: &Sight| (a.right - b.right).hypot(a.up - b.up) < SAME_PLACE;
    // Found in one of the two alone.
    let apart = |a: &[Sight], b: &[Sight]| a.iter().filter(|s| !b.iter().any(|t| same(s, t))).count() + b.iter().filter(|s| !a.iter().any(|t| same(s, t))).count();
    let (mut looks, mut found, mut differ, mut differ_streamed) = (0usize, 0usize, [0usize; 2], [0usize; 2]);
    let (mut by_mosaic, mut by_stream) = (Vec::new(), Vec::new());
    let (mut there, mut hit) = (0usize, [0usize; 3]);
    let mut seed = first;
    while looks < pairs {
        seed += 1;
        let odd = |k: u32| (sandbox_world::rng::hash2(seed, k as i32, 9) & 0xffff) as f32 / 65535.0;
        let mut b = Battle::new(seed, BattleConfig { size_m: 400.0, bots: 4, like: false, body_camera: seed % 2 == 0, faces_blurred: false, ..BattleConfig::field() });
        b.third = false;
        b.loot.clear();
        let Some((x, z)) = (0..40u32).map(|n| (80.0 + 240.0 * odd(n * 2 + 50), 80.0 + 240.0 * odd(n * 2 + 51))).find(|(x, z)| b.free(*x, *z) && b.land.height(*x, *z) > 0.8) else { continue };
        b.set_down(x, z, odd(1) * 6.28);
        b.fighters[0].pitch = 0.0;
        let yaw = b.fighters[0].yaw;
        for k in 1..5usize {
            let (far, aside) = (2.0 + 8.0 * odd(k as u32 * 7), (odd(k as u32 * 7 + 1) - 0.5) * 1.2);
            let (tx, tz) = (x + (yaw + aside).sin() * far, z + (yaw + aside).cos() * far);
            let y = b.land.surface(tx, tz);
            let him = &mut b.fighters[k];
            // Two of three look towards him.
            (him.x, him.y, him.z, him.yaw, him.stance, him.helmet, him.vest, him.armed) = (tx, y, tz, if k % 3 > 0 { yaw + 3.14 + (odd(k as u32 * 7 + 2) - 0.5) } else { odd(k as u32 * 7 + 2) * 6.28 }, 0, k % 2 == 0, k % 3 == 0, k % 2 == 1);
        }
        let shown: Vec<_> = people_shown(&b).into_iter().filter(|s| s.part > 0.3).collect();
        if shown.is_empty() {
            continue;
        }
        let picture = |b: &Battle| { let f = b.clear_frame(); match level_on(&f).filter(|_| b.config.body_camera) { Some(l) => for_the_eye(&f, &l, 0.0), None => f } };
        let bare = picture(&b);
        b.config.faces_blurred = true;
        let over = picture(&b);
        if bare.rgb == over.rgb {
            continue;
        }
        looks += 1;
        let through = streamed(&bare, 10.0);
        let all: Vec<Vec<Sight>> = [&bare, &over, &through].map(|f: &GameFrame| people(&eye.look_at_picture(f))).to_vec();
        found += all[0].len();
        for (k, sum) in [(1, &mut differ), (2, &mut differ_streamed)] {
            let n = apart(&all[0], &all[k]);
            (sum[0], sum[1]) = (sum[0] + n, sum[1] + usize::from(n > 0));
        }
        for s in &shown {
            let (right, up) = turn_to(&b, s.x, s.y);
            there += 1;
            all.iter().zip(&mut hit).for_each(|(l, h)| *h += usize::from(l.iter().any(|t| (t.right - right).hypot(t.up - up) < 0.12)));
            let f = &b.fighters[s.who];
            let eye_at = if b.config.body_camera { b.worn_camera().map_or([0.0; 3], |p| p.at) } else { b.player().eye() };
            let d = [f.x - eye_at[0], f.y + 1.62 - eye_at[1], f.z - eye_at[2]];
            let aside = (d[0] * yaw.cos() - d[2] * yaw.sin()) / (d[0] * yaw.sin() + d[2] * yaw.cos()).max(0.2);
            let ahead = (d[0] * yaw.sin() + d[2] * yaw.cos()).max(0.2);
            let (px, py) = (512.0 + 512.0 * aside, 288.0 - 512.0 * d[1] / ahead);
            if !(8.0..1016.0).contains(&px) || !(136.0..568.0).contains(&py) {
                continue;
            }
            let sure = [&bare, &over, &through].map(|f| eye.sureness_at(f, px, py).unwrap_or(0.0));
            by_mosaic.push(sure[1] - sure[0]);
            by_stream.push(sure[2] - sure[0]);
        }
    }
    let says = |v: &[f32]| { let n = v.len().max(1) as f32; let mean = v.iter().sum::<f32>() / n; format!("mean {mean:+.3}, size {:.3}, largest {:.2}", v.iter().map(|x| x.abs()).sum::<f32>() / n, v.iter().fold(0.0f32, |a, x| a.max(x.abs()))) };
    println!("{looks} pairs, {found} people found without it; of {there} who are there found: without {}, with the mosaic {}, through a stream {}", hit[0], hit[1], hit[2]);
    println!("the mosaic: {} found in one alone, in {} looks; the stream: {} in {} looks", differ[0], differ[1], differ_streamed[0], differ_streamed[1]);
    println!("sureness at {} heads: by the mosaic {}; by the stream {}", by_mosaic.len(), says(&by_mosaic), says(&by_stream));
}
