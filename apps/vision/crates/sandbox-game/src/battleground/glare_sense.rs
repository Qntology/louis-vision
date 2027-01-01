//! Somebody's lamp in the dark, off the picture alone: a small round white spot that shines out into what is about it. He who holds it cannot be made out behind
//! it, but he stands there; the eye, which was taught on people, says nothing of it. Asked only in pictures of dark places: by day so much is as light as that.

use super::own_kit::lightness;
use super::senses::{Look, Sight, SightKind};
use super::survivor::{on_trial, Survivor};
use super::view::{under_map, under_signs, H};
use super::{FRAME_H, FRAME_W};
use crate::render::GameFrame;

/// The sides of a picture as dark as this, of 255, are those of a place where a lamp stands out.
const DARK: f32 = 62.0;
/// A lamp that looks this way makes all of it pale: the place was dark so many steps ago. Paler than this nothing stands out of it.
const SINCE: u64 = 90;
const WASHED: f32 = 185.0;
/// Every so many points one is looked at.
const EACH: usize = 1;
/// The white of a lamp that looks this way, and how much darker it has to be round about it.
const WHITE: [u8; 3] = [243, 237, 214];
const FALLS: f32 = 38.0;
/// At least so many points of it, and no wider than so: what its light falls on is large, and has an edge.
const FEW: usize = 4;
const WIDE: f32 = 70.0;
/// He stands under it: so much lower it aims than at the middle of the light.
const UNDER: f32 = 0.018;

fn light(p: [u8; 3]) -> f32 {
    (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / 8.0
}

/// Where a lamp shines out of the dark, in points of the picture. Where all is washed out by it no place of it can be told.
pub fn shines(frame: &GameFrame) -> Option<(f32, f32)> {
    if lightness(frame) > WASHED {
        return None;
    }
    let (w, h) = (FRAME_W as usize, H);
    let white = |x: usize, y: usize| { let p = frame.pixel(x as u32, y as u32); p.iter().zip(WHITE).all(|(p, c)| *p >= c) };
    let free = |x: usize, y: usize| !under_map(x as f32, y as f32) && !under_signs(x as f32, y as f32);
    // By squares of sixteen points, which of them has most of it.
    let mut squares = std::collections::BTreeMap::<(usize, usize), usize>::new();
    for y in (48..h - 90).step_by(EACH) {
        for x in (16..w - 16).step_by(EACH).filter(|x| free(*x, y)) {
            if white(x, y) {
                *squares.entry((y / 16, x / 16)).or_default() += 1;
            }
        }
    }
    let ((row, col), _) = squares.into_iter().filter(|s| s.1 >= FEW).max_by_key(|s| s.1)?;
    // Its middle: the mean of what is white about that square, asked twice.
    let (mut cx, mut cy, mut r) = (col as f32 * 16.0 + 8.0, row as f32 * 16.0 + 8.0, 0.0f32);
    for _ in 0..2 {
        let (mut n, mut sx, mut sy, mut far) = (0f32, 0f32, 0f32, 0f32);
        let (x0, x1, y0, y1) = ((cx - WIDE).max(0.0) as usize, (cx + WIDE).min(w as f32) as usize, (cy - WIDE).max(40.0) as usize, (cy + WIDE).min((h - 80) as f32) as usize);
        for y in (y0..y1).step_by(EACH) {
            for x in (x0..x1).step_by(EACH).filter(|x| white(*x, y)) {
                (n, sx, sy, far) = (n + 1.0, sx + x as f32, sy + y as f32, far + (x as f32 - cx).powi(2) + (y as f32 - cy).powi(2));
            }
        }
        if n < 1.0 {
            return None;
        }
        (cx, cy, r) = (sx / n, sy / n, (far / n).sqrt().max(1.5));
    }
    // Round: white all about its middle; and a light: on every side it is darker a little way off, and not at one edge.
    let ring = |by: f32| (0..12).map(move |k| k as f32 * std::f32::consts::TAU / 12.0).map(move |a| (cx + a.cos() * by, cy + a.sin() * by)).filter(|p| p.0 > 1.0 && p.1 > 1.0 && p.0 < (w - 2) as f32 && p.1 < (h - 2) as f32).map(|p| light(frame.pixel(p.0 as u32, p.1 as u32))).collect::<Vec<f32>>();
    let (near, away) = (ring(r * 0.6), ring(r * 3.2 + 8.0));
    let round = near.iter().filter(|v| **v > 228.0).count() * 10 >= near.len() * 8;
    let falls = away.iter().filter(|v| **v < 250.0 - FALLS).count() * 10 >= away.len() * 9;
    (r < WIDE * 0.72 && round && falls && away.len() > 6).then_some((cx, cy))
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
        let Some((x, y)) = shines(frame) else { return };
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
                right += u32::from(shines(&b.frame()).zip(at).is_some_and(|(s, p)| (s.0 - p.0).hypot(s.1 - p.1) < 24.0));
            }
            // Nobody shines but it itself, before walls and grass.
            if let Some(b) = place(seed, far, false, true) {
                dark += 1;
                wrong += u32::from(shines(&b.frame()).is_some());
            }
        }
        println!("lamps found {right} of {all}, and {wrong} in {dark} pictures without one");
        assert!(all > 20 && right * 10 >= all * 8 && wrong * 20 <= dark);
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
