//! A picture of a dark place made as light as one by day before the player looks at it, as somebody turns up his screen.
//!
//! Its eye was taught by day. In a room without windows it saw 2 of a hundred ways and none of 344 things, and one player stood in such a room for five
//! minutes with the door before it (2026-12-31, our own island). With every point so many times as light it sees 80 of a hundred ways, by day 85; out at
//! night it finds 50 people of 94 and not 0, at dusk 51 of 105 and not 19, by day 76. Raising dark points more than light ones, as a gamma does, gave 50 ways:
//! it takes away the difference that is left.

use std::borrow::Cow;

use super::survivor::on_trial;
use crate::render::GameFrame;

/// Half the points of a picture by day are lighter than this.
const DAY: f32 = 100.0;
/// Below it a picture is one of a dark place, and is left as it is above.
pub const DARK_BELOW: f32 = 80.0;
/// What is lighter than so many times the middle was lit by a lamp, and is lifted less.
const PALE: f32 = 1.4;
/// No picture is made lighter than so many times: then there is nothing in it but the grain.
const MOST: f32 = 10.0;

/// The light in the middle of all points of the scenery: below the sky, beside the small map, between the signs.
pub fn middle_light(frame: &GameFrame) -> f32 {
    let of = |x: u32, y: u32| { let p = frame.pixel(x, y); (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / 8.0 };
    let mut all: Vec<f32> = (120..480).step_by(12).flat_map(|y| (30..860).step_by(20).map(move |x| (x, y))).map(|(x, y)| of(x, y)).collect();
    let half = all.len() / 2;
    *all.select_nth_unstable_by(half, f32::total_cmp).1
}

/// The picture as it is by day, or by night as light as one.
pub fn lifted(frame: &GameFrame) -> Cow<'_, GameFrame> {
    lifted_by(frame, DARK_BELOW, PALE)
}

/// Squares of the picture that are asked how light they are.
const SQUARE: usize = 32;

/// `below`: from how dark a picture on; `pale`: what is lighter than so many times the middle gets less, or nothing: else what a lamp lights is one white
/// spot, and somebody in it is not found (1 of 160; with 1.4 it is 24, with the picture as it is 28, but then hardly a way).
pub fn lifted_by(frame: &GameFrame, below: f32, pale: f32) -> Cow<'_, GameFrame> {
    // A picture smaller than those of the island is none of its places.
    if frame.width < super::FRAME_W || frame.height < super::FRAME_H || on_trial("no-lift") {
        return Cow::Borrowed(frame);
    }
    let light = middle_light(frame).max(1.0);
    if light >= below {
        return Cow::Borrowed(frame);
    }
    let times = (DAY / light).min(MOST);
    let (wide, high) = (frame.width as usize, frame.height as usize);
    // How light each square is on the whole, with those about it; and by how much it may be lifted.
    let (cols, rows) = (wide.div_ceil(SQUARE), high.div_ceil(SQUARE));
    let mean: Vec<f32> = (0..rows * cols).map(|i| {
        let (x0, y0) = (i % cols * SQUARE, i / cols * SQUARE);
        let (mut sum, mut n) = (0u32, 0u32);
        for y in (y0..(y0 + SQUARE).min(high)).step_by(4) {
            for x in (x0..(x0 + SQUARE).min(wide)).step_by(4) {
                let p = &frame.rgb[(y * wide + x) * 3..][..3];
                (sum, n) = (sum + u32::from(p[0]) * 2 + u32::from(p[1]) * 5 + u32::from(p[2]), n + 8);
            }
        }
        sum as f32 / n.max(1) as f32
    }).collect();
    let gain: Vec<f32> = (0..rows * cols).map(|i| {
        let (c, r) = (i % cols, i / cols);
        let (mut sum, mut n) = (0.0, 0.0);
        for b in r.saturating_sub(1)..(r + 2).min(rows) {
            for a in c.saturating_sub(1)..(c + 2).min(cols) {
                (sum, n) = (sum + mean[b * cols + a], n + 1.0);
            }
        }
        (times * (pale * light / f32::max(sum / n, 1.0)).min(1.0)).max(1.0)
    }).collect();
    // Between the middles of the squares it goes over from one into the next.
    let at = |v: usize, most: usize| { let v = ((v as f32 + 0.5) / SQUARE as f32 - 0.5).clamp(0.0, (most - 1) as f32); let i = (v as usize).min(most.saturating_sub(2)); (i, v - i as f32) };
    let across: Vec<(usize, f32)> = (0..wide).map(|x| at(x, cols)).collect();
    let mut rgb = frame.rgb.clone();
    for (y, line) in rgb.chunks_exact_mut(wide * 3).enumerate() {
        let (r, down) = at(y, rows);
        let row: Vec<f32> = (0..cols).map(|c| gain[r * cols + c] * (1.0 - down) + gain[(r + 1) * cols + c] * down).collect();
        for (p, (c, right)) in line.chunks_exact_mut(3).zip(&across) {
            let g = row[*c] * (1.0 - right) + row[c + 1] * right;
            p.iter_mut().for_each(|v| *v = (f32::from(*v) * g).min(255.0) as u8);
        }
    }
    Cow::Owned(GameFrame { rgb, ..*frame })
}

#[cfg(test)]
mod tests {
    use candle_core::Device;

    use super::super::island_eyes::Learned;
    use super::super::senses::{same_way, told_ways, Senses};
    use super::super::{Battle, BattleConfig};
    use super::*;

    #[test]
    fn by_day_nothing_is_touched_and_in_a_dim_room_it_finds_its_ways() {
        let mut eyes = Learned::own(&Device::Cpu).unwrap();
        eyes.painted(super::super::senses::Drawn::Close);
        let mut b = Battle::new(977_301, BattleConfig { bots: 1, ..BattleConfig::official_close() });
        b.fighters[1].alive = false;
        let sheds: Vec<_> = b.houses.iter().filter(|h| h.openings.iter().all(|o| !o.window)).take(3).cloned().collect();
        let (mut right, mut asked) = ([0; 2], 0);
        for h in &sheds {
            for k in 0..4 {
                b.set_down((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0, k as f32 * std::f32::consts::FRAC_PI_2);
                b.fighters[0].y = h.floor;
                b.config.dim_rooms = false;
                let day = b.frame();
                assert!(middle_light(&lifted(&day)) < DAY * 1.3 && (middle_light(&day) < DARK_BELOW || matches!(lifted(&day), Cow::Borrowed(_))), "by day it is left alone");
                b.config.dim_rooms = true;
                let (dim, ways) = (b.frame(), told_ways(&b));
                let begun = std::time::Instant::now();
                let light = middle_light(&lifted(&dim));
                println!("lifted to {light:.0} in {:.1} ms", begun.elapsed().as_secs_f32() * 1000.0);
                assert!((light - DAY).abs() < 25.0, "{light}");
                let count = |said: &[f32]| said.iter().zip(&ways).filter(|(a, b)| same_way(**a, **b)).count();
                right[0] += count(&eyes.look_at_picture(&dim).ways);
                right[1] += count(&eyes.look_as_it_is(&dim).ways);
                asked += ways.len();
            }
        }
        assert!(sheds.len() == 3 && right[0] * 100 > asked * 60 && right[1] * 100 < asked * 20, "{right:?} of {asked}");
    }
}
