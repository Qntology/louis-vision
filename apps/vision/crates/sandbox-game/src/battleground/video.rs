//! What a video stream makes of a picture: brightness in 16 to 235, colour kept for every other point only, and blocks of eight by eight
//! rounded in their waves, the fine ones more. The official game that does not wait sends H.264 of about 4 Mbit/s that way. This is no
//! codec: it moves nothing from picture to picture and only takes away what such a stream takes away.

use rayon::prelude::*;

use crate::render::GameFrame;

const N: usize = 8;

/// The waves of a block, `WAVES[k][x]`.
fn waves() -> [[f32; N]; N] {
    std::array::from_fn(|k| std::array::from_fn(|x| (std::f32::consts::PI * (x as f32 + 0.5) * k as f32 / N as f32).cos() * if k == 0 { (1.0 / N as f32).sqrt() } else { (2.0 / N as f32).sqrt() }))
}

/// Rounds a plane of `w` points a row, block by block: `step` is the size of a stair for the coarsest wave.
fn round_blocks(plane: &mut [f32], w: usize, step: f32) {
    let waves = waves();
    plane.par_chunks_mut(w * N).for_each(|rows| {
        let high = rows.len() / w;
        for left in (0..w).step_by(N) {
            let at = |x: usize, y: usize| y.min(high - 1) * w + (left + x).min(w - 1);
            let mut half = [[0.0f32; N]; N];
            for (y, row) in half.iter_mut().enumerate() {
                for (k, v) in row.iter_mut().enumerate() {
                    *v = (0..N).map(|x| waves[k][x] * (rows[at(x, y)] - 128.0)).sum();
                }
            }
            let mut block = [[0.0f32; N]; N];
            for (m, row) in block.iter_mut().enumerate() {
                for (k, v) in row.iter_mut().enumerate() {
                    let wave: f32 = (0..N).map(|y| waves[m][y] * half[y][k]).sum();
                    let stair = step * (1.0 + 0.35 * (m + k) as f32);
                    *v = (wave / stair).round() * stair;
                }
            }
            for y in 0..N.min(high) {
                let row: [f32; N] = std::array::from_fn(|k| (0..N).map(|m| waves[m][y] * block[m][k]).sum());
                for x in 0..N.min(w - left) {
                    rows[at(x, y)] = 128.0 + (0..N).map(|k| waves[k][x] * row[k]).sum::<f32>();
                }
            }
        }
    });
}

/// `step`: how coarse; 10 is about what 4 Mbit/s leave of a moving picture of this size.
pub fn streamed(frame: &GameFrame, step: f32) -> GameFrame {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let of = |i: usize| [0, 1, 2].map(|c| f32::from(frame.rgb[i * 3 + c]));
    let mut light: Vec<f32> = (0..w * h).into_par_iter().map(|i| { let [r, g, b] = of(i); (16.0 + 0.257 * r + 0.504 * g + 0.098 * b).round() }).collect();
    let (cw, ch) = (w / 2, h / 2);
    let colour = |f: fn([f32; 3]) -> f32| -> Vec<f32> {
        (0..cw * ch).into_par_iter().map(|i| { let (x, y) = (i % cw * 2, i / cw * 2); [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(a, b)| f(of((y + b) * w + x + a))).sum::<f32>() / 4.0 }).collect()
    };
    let mut blue = colour(|[r, g, b]| 128.0 - 0.148 * r - 0.291 * g + 0.439 * b);
    let mut red = colour(|[r, g, b]| 128.0 + 0.439 * r - 0.368 * g - 0.071 * b);
    round_blocks(&mut light, w, step);
    round_blocks(&mut blue, cw, step * 1.2);
    round_blocks(&mut red, cw, step * 1.2);
    let mut rgb = vec![0u8; w * h * 3];
    rgb.par_chunks_exact_mut(3).enumerate().for_each(|(i, out)| {
        let k = i / w / 2 * cw + i % w / 2;
        let (y, u, v) = (1.164 * (light[i] - 16.0), blue[k] - 128.0, red[k] - 128.0);
        for (o, c) in out.iter_mut().zip([y + 1.596 * v, y - 0.392 * u - 0.813 * v, y + 2.017 * u]) {
            *o = c.round().clamp(0.0, 255.0) as u8;
        }
    });
    GameFrame { width: frame.width, height: frame.height, rgb }
}

#[cfg(test)]
mod tests {
    use super::super::player::{read_map, read_place, read_signs};
    use super::super::view::View;
    use super::super::{Battle, BattleConfig};
    use super::*;

    #[test]
    fn a_grey_picture_stays_and_a_fine_pattern_of_colour_goes() {
        let grey = GameFrame { width: 64, height: 64, rgb: vec![120; 64 * 64 * 3] };
        assert!(streamed(&grey, 10.0).rgb.iter().all(|v| v.abs_diff(120) <= 3));
        let stripes = GameFrame { width: 64, height: 64, rgb: (0..64 * 64).flat_map(|i| if i % 2 == 0 { [200, 60, 60] } else { [60, 120, 200] }).collect() };
        let out = streamed(&stripes, 10.0);
        let gap = |f: &GameFrame| (0..32).map(|x| i32::from(f.pixel(x * 2, 30)[0].abs_diff(f.pixel(x * 2 + 1, 30)[0]))).sum::<i32>() / 32;
        assert!(gap(&stripes) == 140 && gap(&out) < 70, "{}", gap(&out));
    }

    #[test]
    fn the_signs_and_the_maps_are_read_through_a_stream() {
        let (mut right, mut asked, mut wrong) = (0, 0, Vec::new());
        for seed in 0..10 {
            let mut game = Battle::new(seed, BattleConfig { throwables: true, streamed: true, ..BattleConfig::default() });
            let me = &mut game.fighters[0];
            (me.health, me.medkits, me.armed, me.mag, me.spare, me.yaw) = (35.0 + seed as f32 * 6.0, seed as u32 % 4, seed % 3 > 0, 30 - seed as u32 * 3, seed as u32 * 17, seed as f32 * 0.7);
            for open in [false, true] {
                game.map_open = open;
                let clean = View::of(&game).draw();
                let (a, b) = (read_signs(&clean), read_signs(&streamed(&clean, 10.0)));
                let mut check = |name: &str, ok: bool| {
                    asked += 1;
                    right += u32::from(ok);
                    if !ok {
                        wrong.push(format!("{seed} {open} {name}: {a:?} {b:?}"));
                    }
                };
                check("heading", a.heading == b.heading);
                check("health", (a.health - b.health).abs() < 2.5);
                check("rounds", (a.mag, a.spare) == (b.mag, b.spare));
                check("kits", (a.medkits, a.grenades, a.smokes, a.stuns) == (b.medkits, b.grenades, b.smokes, b.stuns));
                check("clock", a.clock == b.clock);
                check("open", (a.map_open, a.aloft, a.tile, a.hurt, a.can_pick) == (b.map_open, b.aloft, b.tile, b.hurt, b.can_pick));
                if open {
                    let h = a.heading.unwrap();
                    let (m, n) = (read_map(&clean, h).unwrap(), read_map(&streamed(&clean, 10.0), h));
                    let near = |p: (f32, f32), q: (f32, f32)| (p.0 - q.0).hypot(p.1 - q.1) < 1.6;
                    check("map", n.is_some_and(|n| near(n.place, m.place) && near((n.next_zone.0, n.next_zone.1), (m.next_zone.0, m.next_zone.1)) && (n.next_zone.2 - m.next_zone.2).abs() < 2.0));
                    check("place", read_place(&streamed(&clean, 10.0), h).is_some_and(|p| near(p, m.place)));
                }
            }
        }
        assert!(right * 100 >= asked * 97, "{right} of {asked}: {}", wrong[..wrong.len().min(4)].join("\n"));
    }

    #[test]
    fn the_clock_is_read_through_a_stream_while_the_zone_waits_and_while_it_shrinks() {
        // It was asked for at the beginning of a match only, when it is white. In matches a fifth of the clocks could not be read.
        let mut wrong = Vec::new();
        for seed in 0..60 {
            let mut game = Battle::new(seed, BattleConfig { bots: 1, streamed: true, ..BattleConfig::official_like() });
            let (x, y, z) = (game.fighters[1].x, game.fighters[1].y, game.fighters[1].z);
            (game.fighters[1].alive, game.air) = (false, None);
            (game.fighters[0].x, game.fighters[0].y, game.fighters[0].z, game.fighters[0].yaw) = (x, y, z, seed as f32);
            (game.shrinking, game.phase_left) = (seed % 3 > 0, 30 * (7 + seed as u32 * 5));
            let clean = View::of(&game).draw();
            let (there, read) = (read_signs(&clean).clock.unwrap(), read_signs(&streamed(&clean, 10.0)).clock);
            assert_eq!(there.1, seed % 3 > 0);
            assert!(there.0.abs_diff(7 + seed as u32 * 5) <= 1, "{there:?}");
            if read != Some(there) {
                wrong.push((seed, read));
            }
        }
        assert!(wrong.is_empty(), "{} of 60: {wrong:?}", wrong.len());
    }

    #[test]
    fn an_empty_magazine_is_read_through_a_stream() {
        // Its number is red. Asked were thirty to three rounds only, and two matches went by for ten minutes with an empty rifle and 130 rounds beside it.
        let mut wrong = Vec::new();
        for seed in 0..40 {
            let mut game = Battle::new(seed, BattleConfig { bots: 1, streamed: true, close: seed % 2 == 0, ..BattleConfig::official_like() });
            let (x, y, z) = (game.fighters[1].x, game.fighters[1].y, game.fighters[1].z);
            (game.fighters[1].alive, game.air) = (false, None);
            let me = &mut game.fighters[0];
            (me.x, me.y, me.z, me.yaw, me.armed, me.mag, me.spare) = (x, y, z, seed as f32, true, 0, 7 + seed as u32 * 4);
            game.third = seed % 4 < 2;
            let clean = View::of(&game).draw();
            let read = read_signs(&streamed(&clean, 10.0));
            if (read.mag, read.spare) != (Some(0), 7 + seed as u32 * 4) {
                wrong.push((seed, read_signs(&clean).mag, read.mag, read.spare));
            }
        }
        assert!(wrong.is_empty(), "{} of 40: {wrong:?}", wrong.len());
    }

    #[test]
    fn the_compass_is_read_right_or_not_at_all() {
        // White figures before the sky. Of 219 it read 19, turned two hundred degrees too far, and again: 1,100 steps on one spot (2026-12-30).
        let (mut read, mut wrong) = (0, Vec::new());
        for seed in 0..120 {
            let mut game = Battle::new(seed / 8, BattleConfig { bots: 1, streamed: true, ..BattleConfig::official_close() });
            let (x, y, z) = (game.fighters[1].x, game.fighters[1].y, game.fighters[1].z);
            (game.fighters[1].alive, game.air, game.third) = (false, None, true);
            let me = &mut game.fighters[0];
            (me.x, me.y, me.z, me.yaw) = (x, y, z, seed as f32 * 2.399);
            let there = game.player().yaw.rem_euclid(std::f32::consts::TAU).to_degrees();
            let Some(h) = read_signs(&streamed(&View::of(&game).draw(), 10.0)).heading else { continue };
            read += 1;
            if (h.to_degrees() - there + 180.0).rem_euclid(360.0) - 180.0 > 1.1 || (h.to_degrees() - there + 180.0).rem_euclid(360.0) - 180.0 < -1.1 {
                wrong.push((there.round(), h.to_degrees().round()));
            }
        }
        println!("compass: read {read} of 120, wrong {}: {wrong:?}", wrong.len());
        assert!(read >= 60 && wrong.is_empty(), "read {read} of 120, wrong {wrong:?}");
    }

    #[test]
    fn an_eye_at_the_very_face_of_a_wall_sees_a_picture() {
        // The near end of what a line of sight meets was moved to two centimetres and the far end was not: the app ended in 3 of 48 matches (2026-12-30).
        for close in [false, true] {
            let mut game = Battle::new(3, BattleConfig { bots: 1, ..if close { BattleConfig::official_close() } else { BattleConfig::official_like() } });
            game.air = None;
            let walls: Vec<_> = game.blocks.iter().filter(|b| b.solid == super::super::world::Solid::Wall).step_by(400).take(6).copied().collect();
            assert!(!walls.is_empty());
            for b in walls {
                for (x, yaw) in [(b.hi[0], 1.3), (b.lo[0], -1.3)] {
                    game.fighters[0].yaw = yaw;
                    for y in [b.y[0] - 0.4, b.y[1] + 0.4] {
                        let mut view = View::of(&game);
                        view.eye = [x, y, (b.lo[1] + b.hi[1]) * 0.5];
                        assert_eq!(view.draw().rgb.len(), 1024 * 576 * 3);
                    }
                }
            }
        }
    }
}
