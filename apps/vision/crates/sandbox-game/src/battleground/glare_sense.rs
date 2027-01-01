//! Somebody's lamp in the dark, off the picture alone: a small round white spot that shines out into what is about it. He who holds it cannot be made out behind
//! it, but he stands there; the eye, which was taught on people, says nothing of it. Asked only in pictures of dark places: by day so much is as light as that.

use super::own_kit::lightness;
use super::senses::{Look, Sight, SightKind};
use super::survivor::{on_trial, Survivor};
use super::view::H;
use super::{FRAME_H, FRAME_W};
use crate::render::GameFrame;

/// The sides of a picture as dark as this, of 255, are those of a place where a lamp stands out.
const DARK: f32 = 62.0;
/// A lamp may make all of it pale: the place was dark so many steps ago.
const SINCE: u64 = 90;
/// White in every colour. A pale wall in one's own light comes near to it: with the own lamp on it has to be whiter than that.
const WHITE: u8 = 232;
const WHITER: u8 = 246;
/// By squares of so many points.
const SQUARE: usize = 16;
/// Round about it, at some distance, three of four places are darker than this. So large a light needs no such proof: several shine at once.
const FALLS: f32 = 222.0;
const LARGE: f32 = 150.0;
/// A light that fills its round so much, or a mere point, is one; letters and edges are none.
const FULL: f32 = 0.8;
const POINT: f32 = 2.5;
/// He stands under it: so much lower it aims than at the middle of the light.
const UNDER: f32 = 0.018;

fn light(p: [u8; 3]) -> f32 {
    (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / 8.0
}

/// Where a lamp shines out of the dark, in points of the picture; of several that shine together the middle of their light.
pub fn shines(frame: &GameFrame, own: bool) -> Option<(f32, f32)> {
    let least = if own { WHITER } else { WHITE };
    let (w, h) = (FRAME_W as usize, H);
    // Not the signs: above, below, the small map with its clock, and the cross.
    let free = |x: usize, y: usize| !(x >= 856 && y >= 384) && !((496..528).contains(&x) && (272..304).contains(&y));
    let white: Vec<(f32, f32)> = (44..h - 90).flat_map(|y| (12..w - 12).map(move |x| (x, y))).filter(|(x, y)| { let i = (y * w + x) * 3; frame.rgb[i] >= least && frame.rgb[i + 1] >= least && frame.rgb[i + 2] >= least && free(*x, *y) }).map(|(x, y)| (x as f32, y as f32)).collect();
    let mut squares = vec![0u32; (w / SQUARE + 1) * (h / SQUARE + 1)];
    for (x, y) in &white {
        squares[*y as usize / SQUARE * (w / SQUARE + 1) + *x as usize / SQUARE] += 1;
    }
    let (most, _) = squares.iter().enumerate().max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(&a.0))).filter(|m| *m.1 > 0)?;
    let of = |v: usize| (v * SQUARE) as f32 + SQUARE as f32 / 2.0;
    let (mut x, mut y, mut reach, mut n) = (of(most % (w / SQUARE + 1)), of(most / (w / SQUARE + 1)), 40.0f32, 0.0f32);
    for _ in 0..6 {
        let near = white.iter().filter(|p| (p.0 - x).hypot(p.1 - y) < reach * 2.2);
        let (sx, sy, many) = near.fold((0.0, 0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1, s.2 + 1.0));
        if many < 1.0 {
            return None;
        }
        (x, y, n, reach) = (sx / many, sy / many, many, ((many / std::f32::consts::PI).sqrt() * 1.3).max(6.0));
    }
    let r = (n / std::f32::consts::PI).sqrt();
    if r > LARGE {
        return Some((x, y));
    }
    let core = (r * 0.7).max(1.5);
    let whole = (-(core as i32) - 1..=core as i32 + 1).flat_map(|a| (-(core as i32) - 1..=core as i32 + 1).map(move |b| (a as f32).hypot(b as f32))).filter(|d| *d < core).count();
    let full = white.iter().filter(|p| (p.0 - x).hypot(p.1 - y) < core).count() as f32 / whole.max(1) as f32;
    let far = r * 2.4 + 22.0;
    let mut ring: Vec<f32> = (0..16).map(|k| k as f32 * std::f32::consts::TAU / 16.0).map(|a| (x + far * a.cos(), y + far * a.sin())).filter(|p| p.0 > 2.0 && p.0 < w as f32 - 2.0 && p.1 > 2.0 && p.1 < h as f32 - 16.0).map(|p| light(frame.pixel(p.0 as u32, p.1 as u32))).collect();
    ring.sort_by(f32::total_cmp);
    ((full > FULL || r < POINT) && ring.len() > 5 && ring[ring.len() * 3 / 4] < FALLS).then_some((x, y))
}

impl Survivor {
    /// Who holds a lamp into its picture is somebody to shoot at, if it sees nobody there already.
    pub(super) fn sees_who_shines(&mut self, frame: &GameFrame, map_open: bool, look: &mut Look) {
        if !self.hands.minds_lamps() || map_open || self.hands.eyes.said.before == super::wear::Before::Night || on_trial("minds-no-lamp") {
            return;
        }
        if lightness(frame) < DARK {
            self.dark_at = self.now;
        }
        if self.dark_at == 0 || self.now > self.dark_at + SINCE {
            return;
        }
        let Some((x, y)) = shines(frame, self.hands.shines()) else { return };
        let right = ((x - FRAME_W as f32 / 2.0) / self.focal).atan();
        let up = ((FRAME_H as f32 / 2.0 - y) / self.focal * right.cos()).atan() - UNDER;
        self.lights_seen += 1;
        if !look.sights.iter().any(|s| s.kind == SightKind::Person && (s.right - right).abs() < 0.09) {
            look.sights.push(Sight { kind: SightKind::Person, right, up });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::kit::{Parts, LAMP, RAIL};
    use super::super::{Battle, BattleConfig};
    use super::*;

    /// Among the houses of an island at night, somebody who looks this way from `far`, or nobody.
    fn place(seed: u64, far: f32, lit: bool, own: bool) -> Option<Battle> {
        let mut b = Battle::new(985_700 + seed, BattleConfig { size_m: 800.0, bots: 1, like: false, dark: 1.0, graded: true, ..BattleConfig::official_close() });
        (b.config.like, b.air, b.third) = (true, None, seed % 2 == 0);
        let v = b.land.villages[seed as usize % b.land.villages.len()];
        let a = seed as f32 * 2.4;
        let (x, z, way) = (v.x + v.r * 0.7 * a.sin(), v.z + v.r * 0.7 * a.cos(), a * 1.7);
        let (ox, oz) = (x + (way + 0.16).sin() * far, z + (way + 0.16).cos() * far);
        if !b.free(x, z) || !b.free(ox, oz) {
            return None;
        }
        b.set_down(x, z, way);
        b.stand(1, (ox, oz), 0);
        for (i, on) in [(0, own), (1, lit)] {
            let f = &mut b.fighters[i];
            (f.armed, f.mag, f.raised, f.kit.parts, f.kit.lamp_on) = (true, 30, 1.0, Parts::default().with(RAIL, LAMP), on);
        }
        b.fighters[1].yaw = (x - ox).atan2(z - oz);
        if b.blocked(b.player().eye(), b.fighters[1].chest()) || b.blocked(b.camera(), b.fighters[1].eye()) {
            return None;
        }
        b.blinds_for(8);
        Some(b)
    }

    /// Writes the pictures out, to look at them: `LENS_OUT=folder`.
    #[test]
    fn pictures_of_lamps() {
        let Ok(folder) = std::env::var("LENS_OUT") else { return };
        for (seed, far) in (0..60u64).flat_map(|s| [(s, 9.0), (s, 22.0), (s, 45.0)]) {
            for lit in [true, false] {
                let Some(mut b) = place(seed, far, lit, !lit) else { continue };
                if lit && seed % 3 == 1 {
                    // Three of them side by side.
                    for k in [-1.0f32, 1.0] {
                        let mut f = b.fighters[1].clone();
                        let (s, c) = b.fighters[0].yaw.sin_cos();
                        (f.x, f.z) = (f.x + 1.6 * k * c, f.z - 1.6 * k * s);
                        f.yaw = (b.fighters[0].x - f.x).atan2(b.fighters[0].z - f.z);
                        b.fighters.push(f);
                    }
                    b.blinds_for(10);
                }
                let (x, y, _) = b.lamp_of(1).and_then(|l| super::super::senses::pixel_of(&b, l.at)).unwrap_or((-1.0, -1.0, 0.0));
                std::fs::write(format!("{folder}/{seed}_{far}_{x:.0}_{y:.0}.rgb"), b.frame().rgb).unwrap();
            }
        }
    }

    #[test]
    fn a_lamp_in_the_dark_is_found_where_it_is_and_its_own_light_on_a_wall_is_none() {
        let (mut right, mut all, mut wrong, mut dark) = (0, 0, 0, 0);
        for (seed, far) in (0..60u64).flat_map(|s| [(s, 9.0), (s, 22.0), (s, 45.0)]) {
            if let Some(b) = place(seed, far, true, false) {
                all += 1;
                let l = b.lamp_of(1).unwrap().at;
                let at = super::super::senses::pixel_of(&b, l);
                right += u32::from(shines(&b.frame(), false).zip(at).is_some_and(|(s, p)| (s.0 - p.0).hypot(s.1 - p.1) < 40.0));
            }
            // Nobody shines but it itself, before walls and grass.
            if let Some(b) = place(seed, far, false, true) {
                dark += 1;
                wrong += u32::from(shines(&b.frame(), true).is_some());
            }
        }
        println!("lamps found {right} of {all}, and {wrong} in {dark} pictures without one");
        assert!(all > 20 && right * 10 >= all * 8 && wrong * 20 <= dark);
    }

    #[test]
    fn its_own_lamp_on_the_walls_of_a_room_is_nobody() {
        let (mut wrong, mut rooms) = (0, 0);
        for seed in 0..40u64 {
            let mut b = Battle::new(985_900 + seed % 4, BattleConfig { size_m: 800.0, bots: 1, like: false, dark: (seed % 2) as f32, graded: seed % 3 > 0, ..BattleConfig::official_close() });
            (b.config.like, b.air, b.third) = (true, None, false);
            let Some(h) = b.houses.get((seed * 7) as usize % b.houses.len().max(1)).cloned() else { continue };
            b.set_down((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0, seed as f32 * 1.3);
            b.fighters[1].alive = false;
            let f = &mut b.fighters[0];
            (f.y, f.armed, f.mag, f.raised, f.kit.parts, f.kit.lamp_on) = (h.floor, true, 30, 1.0, Parts::default().with(RAIL, LAMP), true);
            rooms += 1;
            wrong += u32::from(shines(&b.frame(), true).is_some());
        }
        println!("its own lamp taken for one of another in {wrong} of {rooms} rooms");
        assert!(rooms > 20 && wrong == 0);
    }

    #[test]
    fn by_day_it_does_not_ask() {
        for seed in 0..12u64 {
            let Some(mut b) = place(seed, 20.0, false, false) else { continue };
            b.config.dark = 0.0;
            let (mut p, mut look) = (Survivor::of(&b.config), Look::default());
            p.sees_who_shines(&b.frame(), false, &mut look);
            assert!(look.sights.is_empty(), "seed {seed}");
        }
    }
}
