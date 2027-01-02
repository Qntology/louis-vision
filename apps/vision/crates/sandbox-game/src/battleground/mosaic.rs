//! Heads under a mosaic, with `faces_blurred`, as in a film on television: coarse squares over the whole head, hair and helmet and a hand's breadth about it. Of
//! everybody whose face shows, also of who fell and of who is on one's own side.
//!
//! It is for people who look on and for nobody else. [`Battle::frame`], out of which the player's eye and every teacher of it get their pictures, never has it:
//! there the face is as it is. Only [`Battle::for_people`], for a screen or a film, lays it over the same picture.
//!
//! It is done when the light has fallen on the painted picture and before the film or the grade has had it, so that it lies under the signs.

use std::collections::HashMap;

use super::world::Battle;
use crate::render::GameFrame;

/// Four squares are as wide as a head, and no square is smaller than two points.
const SQUARES: f32 = 4.0;
const LEAST: f32 = 2.0;
/// Of a head that is not so wide nothing is to be known anyway.
const FROM: f32 = 6.0;
/// How wide a head is, in metres.
pub(super) const WIDE_M: f32 = 0.17;
/// How far the squares reach from its middle to the sides, and up and down, in widths of a head: hair, ears, helmet and some of what is behind them.
const ACROSS: f32 = 1.0;
const DOWN: f32 = 1.2;
/// So much of a face has to show, of a square as wide as the head.
const SHOWS: f32 = 0.05;

/// Where in the picture the middle of a head is, and how many points it is wide.
#[derive(Clone, Copy, Debug)]
pub(super) struct Head {
    pub at: (f32, f32),
    pub wide: f32,
}

/// A point of a face: across, down, and whose head by its number in the list of them.
pub(super) type Skin = (u32, u32, u32);

/// What becomes of the points about the heads whose faces these are, in a picture so wide and high.
pub(super) fn covered(skin: &[Skin], heads: &dyn Fn(u32) -> Option<Head>, of: &dyn Fn(u32, u32) -> [u8; 3], (w, h): (usize, usize)) -> Vec<(u32, u32, [u8; 3])> {
    let mut shows: HashMap<u32, u32> = HashMap::new();
    skin.iter().for_each(|s| *shows.entry(s.2).or_default() += 1);
    let mut all: Vec<(u32, Head)> = shows.into_iter().filter_map(|(who, n)| heads(who).filter(|h| h.wide >= FROM && n as f32 >= (SHOWS * h.wide * h.wide).max(3.0)).map(|h| (who, h))).collect();
    // The nearest is laid last.
    all.sort_by(|a, b| a.1.wide.total_cmp(&b.1.wide).then(a.0.cmp(&b.0)));
    let mut lies = Vec::new();
    for (_, head) in all {
        let each = (head.wide / SQUARES).round().max(LEAST) as i32;
        let (mx, my) = (head.at.0.round() as i32, head.at.1.round() as i32);
        let (a, b) = (ACROSS * head.wide, DOWN * head.wide);
        for j in -(b as i32 / each + 1)..=b as i32 / each + 1 {
            for i in -(a as i32 / each + 1)..=a as i32 / each + 1 {
                // Round as a whole, and made of whole squares.
                if ((i * each) as f32 / a).powi(2) + ((j * each) as f32 / b).powi(2) > 1.0 {
                    continue;
                }
                let side = |mid: i32, k: i32, most: usize| { let from = mid + k * each - each / 2; from.clamp(0, most as i32) as u32..(from + each).clamp(0, most as i32) as u32 };
                let (xs, ys) = (side(mx, i, w), side(my, j, h));
                let n = (xs.len() * ys.len()) as u32;
                if n == 0 {
                    continue;
                }
                let sum = ys.clone().flat_map(|y| xs.clone().map(move |x| (x, y))).fold([0u32; 3], |s, (x, y)| { let c = of(x, y); [0, 1, 2].map(|k| s[k] + u32::from(c[k])) });
                let c = sum.map(|v| ((v + n / 2) / n) as u8);
                lies.extend(ys.clone().flat_map(|y| xs.clone().map(move |x| (x, y, c))));
            }
        }
    }
    lies
}

impl Battle {
    /// The picture for those who look on, on a screen or in a film: where the rules want it, heads lie under a mosaic. The player's eye never gets this one.
    pub fn for_people(&self) -> GameFrame {
        if !self.config.faces_blurred {
            return self.clear_frame();
        }
        let mut seen = self.clone();
        seen.watched = true;
        seen.clear_frame()
    }
}

#[cfg(test)]
mod tests {
    use super::super::view::FRAME_W;
    use super::super::bodycam::tests::{plain, shows};
    use super::*;

    /// Somebody who stands so far before the player and is turned from him by so much; the camera is his eye, or hangs on his chest.
    fn before_him(far: f32, turned: f32, chest: bool) -> Battle {
        let mut b = plain(0.0);
        (b.config.body_camera, b.config.graded, b.config.detailed, b.config.faces_blurred, b.fighters[0].armed) = (chest, false, true, true, false);
        shows(&mut b, far, 0.0);
        let him = &mut b.fighters[1];
        (him.yaw, him.armed, him.helmet) = (std::f32::consts::PI + turned, false, false);
        b
    }

    fn differs(a: &GameFrame, b: &GameFrame) -> Vec<(usize, usize)> {
        (0..a.rgb.len() / 3).filter(|i| a.rgb[i * 3..i * 3 + 3] != b.rgb[i * 3..i * 3 + 3]).map(|i| (i % FRAME_W as usize, i / FRAME_W as usize)).collect()
    }

    #[test]
    fn the_whole_head_is_covered_for_people_and_nothing_else() {
        for far in [1.5f32, 3.0, 5.0, 9.0] {
            let b = before_him(far, 0.0, false);
            let all = differs(&b.frame(), &b.for_people());
            let wide = FRAME_W as f32 / 2.0 * WIDE_M / far;
            let span = |of: &dyn Fn(&(usize, usize)) -> usize| (all.iter().map(of).max().unwrap() - all.iter().map(of).min().unwrap()) as f32;
            let (across, down) = (span(&|p| p.0), span(&|p| p.1));
            // Wider than a head by half at the least, and no lower than his collar.
            assert!((1.3..2.7).contains(&(across / wide)) && (1.5..3.1).contains(&(down / wide)), "{far} m: {across} by {down}, a head is {wide} wide");
        }
    }

    #[test]
    fn the_eye_gets_his_face_as_it_is_and_of_a_turned_back_nothing_is_covered() {
        for chest in [false, true] {
            let mut b = before_him(2.5, 0.0, chest);
            let (eye, people) = (b.frame(), b.for_people());
            assert!(!differs(&eye, &people).is_empty(), "camera on the chest {chest}");
            b.config.faces_blurred = false;
            assert!(b.frame().rgb == eye.rgb && b.for_people().rgb == eye.rgb, "the rule changes nothing for the eye");
            for turned in [std::f32::consts::PI, 2.6, -2.6] {
                let back = before_him(2.5, turned, chest);
                assert!(back.frame().rgb == back.for_people().rgb, "turned away by {turned}, camera on the chest {chest}");
            }
            let side = before_him(2.5, 1.5, chest);
            assert!(side.frame().rgb != side.for_people().rgb, "from the side, camera on the chest {chest}");
        }
    }

    #[test]
    fn from_afar_nothing_is_done() {
        let b = before_him(18.0, 0.0, false);
        assert!(b.frame().rgb == b.for_people().rgb);
    }

    #[test]
    fn a_head_is_made_of_few_squares_and_keeps_its_light() {
        let skin: Vec<Skin> = (0..900).map(|i| (i % 30 + 115, i / 30 + 65, 7)).collect();
        let heads = |_: u32| Some(Head { at: (130.0, 80.0), wide: 60.0 });
        let of = |x: u32, y: u32| [(x * 7 % 256) as u8, (y * 13 % 256) as u8, 90];
        let out = covered(&skin, &heads, &of, (400, 300));
        let mut all: Vec<[u8; 3]> = out.iter().map(|p| p.2).collect();
        all.sort_unstable();
        all.dedup();
        assert!((30..90).contains(&all.len()), "{}", all.len());
        for k in 0..3 {
            let mean = |c: &dyn Fn(&(u32, u32, [u8; 3])) -> u8| out.iter().map(|p| f64::from(c(p))).sum::<f64>() / out.len() as f64;
            assert!((mean(&|p| p.2[k]) - mean(&|p| of(p.0, p.1)[k])).abs() < 1.0);
        }
        // Somebody at the very edge, and somebody of whom an ear shows.
        assert!(covered(&skin, &|_| Some(Head { at: (2.0, 1.0), wide: 60.0 }), &of, (400, 300)).iter().all(|p| p.0 < 400 && p.1 < 300));
        assert!(covered(&skin[..40], &heads, &of, (400, 300)).is_empty());
    }
}
