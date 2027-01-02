//! How a player looks at the picture of the camera on his chest. The eye was taught on straight pictures that look where he aims; this picture is bent,
//! rolled, and looks where the camera has got to. Such cameras write on their picture how they hang: three thin lines under the time say how far it is
//! tilted, and how far beside and over the way he aims it looks (his rifle carries the other half of that gauge; our own idea). With that, his lens and his own pitch he
//! makes the picture straight again, and nothing else is needed: not the island, only the frame.

use rayon::prelude::*;

use super::bodycam::{between, Lens, Pose, H, MIDDLE, RECORDS_AT, W};
use super::kit_signs;
use super::view::{BIG_AT, CLOCK_AT, DOOR_AT, DRIVE_AT, HEADING_AT, MAP_AT, MAP_PX, PICK_AT, ALOFT_AT, SPEED_AT, MAG_AT, STUNS_AT};
use super::world::turn_between;
use crate::render::GameFrame;

/// How the camera hangs, as its gauge says.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    /// Tilted to its right.
    pub roll: f32,
    /// It looks so far to the right of where he aims, and so far over it.
    pub aside: f32,
    pub over: f32,
}

/// The gauge: left end, top, how long a line is and how far one lies under the other. Its ends are this many radians from its middle: a chest does not bend as
/// far as the eye, and the camera comes after him, so that it may look 0.72 beside where he aims.
const GAUGE: (usize, usize, usize, usize) = (RECORDS_AT.0 - 137, RECORDS_AT.1 + 14, 137, 4);
const ENDS: f32 = 0.85;
const DIM: f32 = 74.0;
const LIT: f32 = 240.0;
const PLATE: f32 = 18.0;

/// What the plate under the time and the gauge takes: left, top, width, height.
pub(super) const RECORD: [usize; 4] = [RECORDS_AT.0 - 141, RECORDS_AT.1 - 3, 146, 30];

impl Level {
    pub fn of(pose: &Pose, yaw: f32, pitch: f32) -> Self {
        Level { roll: pose.roll, aside: turn_between(yaw, pose.yaw), over: pose.pitch - pitch }
    }

    /// Writes it on the picture, three lines one under the other.
    pub(super) fn write(&self, rgb: &mut [u8]) {
        let (left, top, long, each) = GAUGE;
        for (k, v) in [self.roll, self.aside, self.over].into_iter().enumerate() {
            let at = ((v / ENDS).clamp(-1.0, 1.0) + 1.0) / 2.0 * (long - 7) as f32 + 3.0;
            for (row, x) in (0..3).flat_map(|row| (0..long).map(move |x| (row, x))) {
                // A mark four points wide whose slopes say where between two of them its middle is.
                let mark = (2.5 - (x as f32 - at).abs()).clamp(0.0, 1.0);
                let line = if row == 1 && (x % 4 == 0 || x == long / 2) { DIM } else { PLATE };
                let v = line + (LIT - line) * mark;
                rgb[((top + each * k + row) * W + left + x) * 3..][..3].iter_mut().for_each(|p| *p = v.round() as u8);
            }
        }
    }
}

/// Reads the gauge off a picture. None: the picture is none of a camera on a chest.
pub fn level_on(frame: &GameFrame) -> Option<Level> {
    let (left, top, long, each) = GAUGE;
    let read = |k: usize| {
        let of = |x: usize| (0..3).filter(|row| row % 2 == 0).map(|row| f32::from(frame.pixel((left + x) as u32, (top + each * k + row) as u32)[1])).sum::<f32>() / 2.0;
        let all: Vec<f32> = (0..long).map(|x| ((of(x) - PLATE - 14.0) / (LIT - PLATE)).max(0.0)).collect();
        let most = (0..long).max_by(|a, b| all[*a].total_cmp(&all[*b]))?;
        // All the rest is dark: else it is a piece of something else.
        let dark = (0..long).filter(|x| x.abs_diff(most) > 5).all(|x| all[x] < 0.25);
        let near = most.saturating_sub(4)..(most + 5).min(long);
        let sum: f32 = all[near.clone()].iter().sum();
        let at = near.map(|x| x as f32 * all[x]).sum::<f32>() / sum.max(1e-3);
        (dark && all[most] > 0.6).then(|| ((at - 3.0) / (long - 7) as f32 * 2.0 - 1.0) * ENDS)
    };
    Some(Level { roll: read(0)?, aside: read(1)?, over: read(2)? })
}

/// A dark plate stands there and something bright on it. Dark ground has the one and not the other.
pub(super) fn written_on(frame: &GameFrame, (x, y, w, h): (usize, usize, usize, usize)) -> bool {
    let at = |a: usize, b: usize| frame.pixel((x + a) as u32, (y + b) as u32);
    let corners = [(1, 1), (w - 2, 1), (1, h - 2), (w - 2, h - 2)];
    corners.iter().all(|(a, b)| at(*a, *b).iter().all(|c| c.abs_diff(30) <= 34)) && (1..h - 1).step_by(2).any(|b| (1..w - 1).step_by(2).any(|a| at(a, b).iter().any(|c| *c >= 150)))
}

/// Where signs are written, and may be: left, top, width, height.
fn signs(frame: &GameFrame) -> Vec<[usize; 4]> {
    let (right, top, px) = HEADING_AT;
    let mut all = vec![
        [right - 16 * px - 4, top - 5, 16 * px + 6, 5 * px + 10], [W - 142, 8, 134, 32], RECORD, [MAP_AT.0 - 4, CLOCK_AT.1 - 6, MAP_PX + 10, MAP_PX + 42],
        [STUNS_AT.0 - 28, STUNS_AT.1 - 6, 118, 40], [390, 538, 246, 36], [MAG_AT.0 - 82, MAG_AT.1 - 6, 156, 34],
    ];
    // Some are there only now and then: a white plate says so. Out of a stream its corners are a little darker than they were written.
    let white = |x: usize, y: usize| [(1, 1), (24, 1), (1, 24), (24, 24)].iter().all(|(a, b)| frame.pixel((x + a) as u32, (y + b) as u32).iter().all(|v| *v >= 205));
    for (at, wide) in [(PICK_AT, 250), (DRIVE_AT, 28), (DOOR_AT, 96)] {
        if white(at.0, at.1) {
            all.push([at.0 - 1, at.1 - 1, wide, 28]);
        }
    }
    // And dark ones only where he has what they tell of. A piece left as it was where nothing is written hides what stands there from the eye.
    for (at, around) in [(super::drone_signs::BOX_AT, [18, 82, 70, 84]), (kit_signs::PLATE_AT, [kit_signs::PLATE_AT.0 - 2, kit_signs::PLATE_AT.1 - 2, 138, 44]), (super::drone_signs::PACK_AT, [super::drone_signs::PACK_AT.0 - 2, super::drone_signs::PACK_AT.1 - 2, 54, 26]), (super::wear::PLATE_AT, [super::wear::PLATE_AT.0 - 2, super::wear::PLATE_AT.1 - 2, 90, 26])] {
        if written_on(frame, at) {
            all.push(around);
        }
    }
    all.extend(super::magazines::place(frame));
    all.extend(super::raid_signs::places(frame));
    let [x, y] = [BIG_AT.0 - 3, BIG_AT.1 - 3];
    if frame.pixel(x as u32, y as u32).iter().all(|v| *v >= 250) && frame.pixel(x as u32 + 200, y as u32).iter().all(|v| *v >= 250) {
        return vec![[0, 0, W, H]];
    }
    // Numbers of who flies or drives.
    let lit = |x: usize, y: usize, w: usize, h: usize| (y..y + h).step_by(2).flat_map(|b| (x..x + w).step_by(2).map(move |a| (a, b))).filter(|(a, b)| { let p = frame.pixel(*a as u32, *b as u32); p == [255, 210, 90] || p == [240; 3] }).count() > 6;
    for [x, y, w, h] in [[ALOFT_AT.0 - 66, ALOFT_AT.1 - 2, 68, 24], [SPEED_AT.0 - 54, SPEED_AT.1 - 6, 60, 32]] {
        if lit(x, y, w, h) {
            all.push([x, y, w, h]);
        }
    }
    all
}

/// The picture as the eye wants it: as a pinhole 90 degrees wide (focal length 512) would have it that looks where he aims and is held level, its
/// uprights upright. The signs stand where they stood and are not bent; where they hid a piece of the picture it is filled from beside them. `pitch`: how
/// far up he aims, as he knows it from his own hand.
pub fn for_the_eye(frame: &GameFrame, level: &Level, pitch: f32) -> GameFrame {
    let signs = signs(frame);
    let (ps, pc) = (pitch + level.over).sin_cos();
    let (ys, yc) = level.aside.sin_cos();
    let free = |x: f32, y: f32| {
        // Out of the sign by the nearest way, up or down.
        let mut y = y;
        for [a, b, w, h] in &signs {
            let (a, b, w, h) = (*a as f32, *b as f32, *w as f32, *h as f32);
            if x > a - 1.0 && x < a + w + 1.0 && y > b - 1.0 && y < b + h + 1.0 {
                let above = if b < 60.0 { false } else { b + h > H as f32 - 60.0 || y - b < h / 2.0 };
                y = if above { b - 2.0 } else { b + h + 2.0 };
            }
        }
        (x, y)
    };
    let mut rgb = vec![0u8; W * H * 3];
    rgb.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| {
        let up = (MIDDLE.1 - y as f32 - 0.5) / 512.0 + pitch.tan();
        for (x, out) in row.chunks_exact_mut(3).enumerate() {
            let right = (x as f32 + 0.5 - MIDDLE.0) / 512.0;
            // About the upright to where the camera looks, then up with it.
            let (a, c) = (right * yc - ys, yc + right * ys);
            let ray = [a, up * pc - c * ps, c * pc + up * ps];
            if let Some((px, py)) = Lens::WORN.falls_on(ray, level.roll) {
                let (px, py) = free(px, py);
                out.copy_from_slice(&between(&frame.rgb, px, py).map(|v| (v + 0.5) as u8));
            }
        }
    });
    for [x, y, w, h] in signs {
        for row in y..(y + h).min(H) {
            let (from, to) = ((row * W + x) * 3, (row * W + (x + w).min(W)) * 3);
            rgb[from..to].copy_from_slice(&frame.rgb[from..to]);
        }
    }
    GameFrame { width: frame.width, height: frame.height, rgb }
}

/// The same for the picture of a drone he flies: as a pinhole of focal length 512 would have it that looks where its camera does and is held level. Of its
/// gauge only the roll is asked; nobody aims by it.
pub fn for_the_eye_in_the_air(frame: &GameFrame, level: &Level) -> GameFrame {
    for_the_eye(frame, &Level { roll: level.roll, ..Level::default() }, 0.0)
}

/// How far a place of that picture lies to the right of the way its camera looks, turned about the upright, and how far over level, if the camera itself
/// looks so far over level (less than 0: down). Straight below it every way is as good as any other.
pub fn turn_in_the_air(x: f32, y: f32, tilt: f32) -> (f32, f32) {
    let (a, b) = ((x - MIDDLE.0) / 512.0, (MIDDLE.1 - y) / 512.0);
    let (s, c) = tilt.sin_cos();
    let (ahead, up) = (c - b * s, s + b * c);
    (a.atan2(ahead), up.atan2(a.hypot(ahead)))
}

/// How far to turn from where he aims, to the right and up, to bring a place of that straight picture before his muzzle.
pub fn turn_in_it(x: f32, y: f32, pitch: f32) -> (f32, f32) {
    super::senses::turn_by(x, y, pitch, 512.0)
}

#[cfg(test)]
mod tests {
    use super::super::bodycam::tests::{does, plain, shows};
    use super::super::player::read_signs;
    use super::super::senses::people_shown;
    use super::*;

    #[test]
    fn the_gauge_is_read_as_it_was_written_also_through_a_stream() {
        for (roll, aside, over) in [(0.0, 0.0, 0.0), (0.21, -0.17, 0.05), (-0.33, 0.2, -0.5), (0.1, 0.0, -0.71)] {
            let mut frame = GameFrame { width: W as u32, height: H as u32, rgb: vec![180; W * H * 3] };
            let level = Level { roll, aside, over };
            assert!(level_on(&frame).is_none());
            level.write(&mut frame.rgb);
            for (f, off) in [(frame.clone(), 0.002), (super::super::video::streamed(&frame, 10.0), 0.02)] {
                let read = level_on(&f).expect("it is there");
                assert!((read.roll - roll).abs() < off && (read.aside - aside).abs() < off && (read.over - over).abs() < off, "{read:?} and not {level:?}");
            }
        }
    }

    #[test]
    fn a_place_in_the_straight_picture_is_the_turn_from_where_he_aims() {
        for (pitch, dx, keys, aside) in [(0.0f32, 0, &[][..], 0.3f32), (-0.22, 0, &[], -0.4), (0.18, 70, &["w", "LeftShift"], 0.1), (-0.1, -60, &["w"], -0.2), (-0.62, 20, &[], 0.15)] {
            let mut b = plain(0.0);
            does(&mut b, keys, &[], 0, 12);
            does(&mut b, keys, &[], dx, 5);
            b.fighters[0].pitch = pitch;
            let without = b.frame();
            shows(&mut b, 7.0, aside);
            let him = people_shown(&b)[0];
            let (with, level) = (b.frame(), level_on(&without).expect("a camera on his chest"));
            let pose = b.worn_camera().unwrap();
            let true_level = Level::of(&pose, b.player().yaw, pitch);
            assert!((level.roll - true_level.roll).abs() < 0.003 && (level.aside - true_level.aside).abs() < 0.003);
            let (one, two) = (for_the_eye(&without, &level, pitch), for_the_eye(&with, &level, pitch));
            // Where he stands in the straight picture two pictures differ: the middle of that, across.
            let feet = MIDDLE.1 + 512.0 * pitch.tan();
            let all: Vec<f32> = (0..W * H).filter(|i| (i / W) as f32 > feet - 90.0 && (i / W) < 470 && (i % W) < 850).filter(|i| (0..3).map(|k| one.rgb[i * 3 + k].abs_diff(two.rgb[i * 3 + k]) as i32).sum::<i32>() > 70).map(|i| (i % W) as f32 + 0.5).collect();
            assert!(all.len() > 300, "pitch {pitch}: {} points", all.len());
            let mut all = all;
            all.sort_by(f32::total_cmp);
            let chest = b.fighters[1].chest();
            let d = [0, 1, 2].map(|k| chest[k] - pose.at[k]);
            let (right, up) = (turn_between(b.player().yaw, d[0].atan2(d[2])), d[1].atan2(d[0].hypot(d[2])) - pitch);
            let (said, _) = turn_in_it(all[all.len() / 2], 288.0, pitch);
            assert!((said - right).abs() < 0.05, "pitch {pitch}: he stands {right} to the right, and the picture says {said}");
            // And the two ways to say where he is agree: off the bent picture with what the island knows, and off the straight one.
            let (r, u) = super::super::senses::turn_to(&b, him.x, him.y);
            let (x, y) = (MIDDLE.0 + 512.0 * r.tan(), MIDDLE.1 + 512.0 * pitch.tan() - 512.0 * (u + pitch).tan() / r.cos());
            let (a, c) = turn_in_it(x, y, pitch);
            assert!((a - r).abs() < 1e-3 && (c - u).abs() < 1e-3 && (u - up).abs() < 0.09);
        }
    }

    #[test]
    fn the_signs_stand_in_the_straight_picture_where_they_stood() {
        let mut b = plain(0.0);
        does(&mut b, &["w"], &[], 30, 6);
        let frame = b.frame();
        let straight = for_the_eye(&frame, &level_on(&frame).unwrap(), 0.0);
        let (a, c) = (read_signs(&frame), read_signs(&straight));
        assert!(a.heading.is_some() && (a.heading, a.mag, a.spare, a.clock, a.health) == (c.heading, c.mag, c.spare, c.clock, c.health));
        assert!(level_on(&straight) == level_on(&frame));
        b.third = false;
        b.config.body_camera = false;
        assert!(level_on(&b.frame()).is_none());
    }

    #[test]
    fn on_dark_ground_nothing_is_cut_out_where_nothing_is_written() {
        let mut dark = GameFrame { width: W as u32, height: H as u32, rgb: vec![24; W * H * 3] };
        let always = signs(&dark).len();
        assert_eq!(super::super::raid_signs::read(&dark), Default::default());
        let (x, y, w, h) = kit_signs::PLATE_AT;
        assert!(!signs(&dark).iter().any(|s| s[0] <= x && s[0] + s[2] >= x + w && s[1] <= y && s[1] + s[3] >= y + h));
        // One point of a number on it, and it is a plate.
        let k = ((y + 11) * W + x + 41) * 3;
        dark.rgb[k..k + 3].fill(240);
        assert_eq!(signs(&dark).len(), always + 1);
    }
}
