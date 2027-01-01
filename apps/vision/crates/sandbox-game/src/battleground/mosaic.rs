//! Faces under a mosaic, with `faces_blurred`. Of everybody, also of who fell and of who is on one's own side, the skin between helmet and collar is laid in
//! squares, each the mean of those points of the face that it covers. So no colour comes into the picture that was not there, the edge of the head stays where
//! it was, and no point that is not a face is touched: whoever looks for people finds them by the same outline and the same light as without it.
//!
//! It is done on the painted picture, when the light has fallen on it and before the film or the grade has had it.

use std::collections::HashMap;

/// A sixth of the head is one square, and no square is smaller than two points.
const SQUARES: f32 = 6.0;
const LEAST: f32 = 2.0;
/// Of a head that is not so wide nothing is to be known anyway.
const FROM: f32 = 8.0;
/// How wide a head is, in metres.
pub(super) const WIDE_M: f32 = 0.17;

/// Where in the picture the middle of a head is, and how many points it is wide.
#[derive(Clone, Copy, Debug)]
pub(super) struct Head {
    pub at: (f32, f32),
    pub wide: f32,
}

/// A point of a face: across, down, and whose head by its number in the list of them.
pub(super) type Skin = (u32, u32, u32);

/// What the points of these faces become.
pub(super) fn blurred(skin: &[Skin], heads: &dyn Fn(u32) -> Option<Head>, of: &dyn Fn(u32, u32) -> [u8; 3]) -> Vec<(u32, u32, [u8; 3])> {
    let mut known: HashMap<u32, Option<Head>> = HashMap::new();
    let mut squares: HashMap<(u32, i32, i32), ([u32; 3], u32)> = HashMap::new();
    let mut lies = Vec::with_capacity(skin.len());
    for &(x, y, who) in skin {
        let Some(head) = known.entry(who).or_insert_with(|| heads(who)).filter(|h| h.wide >= FROM) else { continue };
        let each = (head.wide / SQUARES).round().max(LEAST);
        let at = |v: u32, mid: f32| ((v as f32 + 0.5 - mid.round()) / each + 0.5).floor() as i32;
        let key = (who, at(x, head.at.0), at(y, head.at.1));
        let c = of(x, y);
        let s = squares.entry(key).or_insert(([0; 3], 0));
        (0..3).for_each(|k| s.0[k] += u32::from(c[k]));
        s.1 += 1;
        lies.push((x, y, key));
    }
    lies.into_iter().map(|(x, y, key)| { let (sum, n) = squares[&key]; (x, y, sum.map(|v| ((v + n / 2) / n) as u8)) }).collect()
}

#[cfg(test)]
mod tests {
    use super::super::view::{FRAME_H, FRAME_W};
    use super::super::bodycam::tests::{plain, shows};
    use super::*;
    use crate::render::GameFrame;

    /// Somebody who looks at the player from so far, with or without a helmet; the picture as it is before any film.
    fn face_to_face(far: f32, blurred: bool, helmet: bool) -> GameFrame {
        let mut b = plain(0.0);
        (b.config.body_camera, b.config.graded, b.config.detailed, b.config.faces_blurred, b.fighters[0].armed) = (false, false, true, blurred, false);
        shows(&mut b, far, 0.0);
        let him = &mut b.fighters[1];
        (him.yaw, him.armed, him.helmet) = (std::f32::consts::PI, false, helmet);
        b.clear_frame()
    }

    #[test]
    fn only_the_face_is_changed_and_its_mean_colour_is_not() {
        for (far, helmet) in [(1.5f32, false), (2.5, true), (5.0, false), (9.0, true)] {
            let (plain, over) = (face_to_face(far, false, helmet), face_to_face(far, true, helmet));
            let differs: Vec<usize> = (0..plain.rgb.len() / 3).filter(|i| plain.rgb[i * 3..i * 3 + 3] != over.rgb[i * 3..i * 3 + 3]).collect();
            let wide = FRAME_W as f32 / 2.0 * WIDE_M / far;
            assert!(differs.len() as f32 > 0.25 * wide * wide, "{far} m: {} points", differs.len());
            // All of them lie in one head, as large as a head is there.
            let (xs, ys): (Vec<usize>, Vec<usize>) = (differs.iter().map(|i| i % FRAME_W as usize).collect(), differs.iter().map(|i| i / FRAME_W as usize).collect());
            let across = xs.iter().max().unwrap() - xs.iter().min().unwrap();
            let down = ys.iter().max().unwrap() - ys.iter().min().unwrap();
            assert!(across as f32 <= wide * 1.25 + 2.0 && down as f32 <= wide * 2.0 + 2.0 && *ys.iter().max().unwrap() < FRAME_H as usize, "{far} m: {across} by {down}, a head is {wide} wide");
            for k in 0..3 {
                let mean = |f: &GameFrame| differs.iter().map(|i| f64::from(f.rgb[i * 3 + k])).sum::<f64>() / differs.len() as f64;
                assert!((mean(&plain) - mean(&over)).abs() < 1.0, "{far} m, colour {k}: {} and {}", mean(&plain), mean(&over));
            }
        }
    }

    #[test]
    fn from_afar_nothing_is_done() {
        assert!(face_to_face(14.0, false, false).rgb == face_to_face(14.0, true, false).rgb);
    }

    #[test]
    fn there_are_no_more_than_so_many_colours_in_a_face() {
        let skin: Vec<Skin> = (0..3600).map(|i| (i % 60 + 100, i / 60 + 50, 7)).collect();
        let heads = |_: u32| Some(Head { at: (130.0, 80.0), wide: 60.0 });
        let out = blurred(&skin, &heads, &|x, y| [(x * 7 % 256) as u8, (y * 13 % 256) as u8, 90]);
        let mut all: Vec<[u8; 3]> = out.iter().map(|p| p.2).collect();
        all.sort_unstable();
        all.dedup();
        assert!(out.len() == 3600 && all.len() <= 49 && all.len() > 12, "{}", all.len());
    }
}
