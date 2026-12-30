//! Windows and shut doors in a picture taken by the eye, with nothing taught: how far the wall is in every direction the eyes say already, and
//! everybody knows how high a sill lies. A window is a piece of wall that looks like the rest of it below the sill and unlike it above; a shut
//! door is unlike it from top to bottom.

use super::senses::WAYS;
use super::view::{FRAME_H, FRAME_W};
use crate::render::GameFrame;

/// A place one may get through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WayIn {
    /// Else it is a shut door.
    pub window: bool,
    /// How far to the right its middle is, and how far away.
    pub right: f32,
    pub metres: f32,
    /// How far to the right one has to look to face its wall squarely.
    pub square: f32,
    /// How wide it is. Behind a wide door there are two leaves, and each is opened by itself.
    pub wide: f32,
}

impl WayIn {
    /// The middle of one leaf of it, as this one lies in the picture: how far to the right and away. Of two the one nearer to the middle of the view.
    pub fn leaf(&self) -> (f32, f32) {
        if self.window || self.wide < 1.7 {
            return (self.right, self.metres);
        }
        let of = |side: f32| {
            let at = [self.right.sin() * self.metres + self.square.cos() * side, self.right.cos() * self.metres - self.square.sin() * side];
            (at[0].atan2(at[1]), at[0].hypot(at[1]))
        };
        let (a, b) = (of(-0.52), of(0.52));
        if a.0.abs() < b.0.abs() { a } else { b }
    }
}

/// So wide is an upright strip of the picture that is looked at as one.
const STRIP: usize = 8;
const STRIPS: usize = FRAME_W as usize / STRIP;
/// Metres above the feet between which a pane is surely glass, and between which there is only wall under a window.
const GLASS: (f32, f32) = (1.25, 2.0);
const UNDER: (f32, f32) = (0.35, 0.8);
const EYE_M: f32 = 1.62;
/// Farther than this too few points of the picture are left of it.
const FAR_M: f32 = 9.5;
/// So much another colour, of 255.
const UNLIKE: f32 = 20.0;

#[derive(Clone, Copy)]
struct Strip {
    /// Where the wall is there: to the right and ahead.
    at: [f32; 2],
    glass: [f32; 3],
    under: [f32; 3],
}

fn unlike(a: [f32; 3], b: [f32; 3]) -> f32 {
    (0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max)
}

fn middle(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// `ways`: how far one can walk in each direction, by the eyes. The picture has to be level.
pub fn ways_in(frame: &GameFrame, ways: &[f32], focal: f32) -> Vec<WayIn> {
    if ways.len() != WAYS || frame.width != FRAME_W || frame.height != FRAME_H {
        return Vec::new();
    }
    let strip = |k: usize| -> Option<Strip> {
        let x = k * STRIP + STRIP / 2;
        // Between the middles of two ways the wall runs on.
        let w = x as f32 / FRAME_W as f32 * WAYS as f32 - 0.5;
        let (i, part) = ((w.max(0.0) as usize).min(WAYS - 2), (w - w.floor()).clamp(0.0, 1.0));
        let part = if w < 0.0 { 0.0 } else { part };
        let (a, b) = (ways[i], ways[i + 1]);
        let far = if (a - b).abs() < 0.35 * a.min(b) + 0.2 { a + (b - a) * part } else if part < 0.5 { a } else { b };
        if far > FAR_M || far < 0.5 {
            return None;
        }
        let angle = ((x as f32 - FRAME_W as f32 / 2.0) / focal).atan();
        let ahead = far * angle.cos();
        let mean = |(low, high): (f32, f32)| -> Option<[f32; 3]> {
            let row = |h: f32| FRAME_H as f32 / 2.0 - focal * (h - EYE_M) / ahead;
            let (top, bottom) = (row(high).max(60.0), row(low).min(FRAME_H as f32 - 60.0));
            if bottom - top < 3.0 {
                return None;
            }
            let mut sum = [0.0f32; 3];
            let mut n = 0.0;
            for j in 0..12 {
                let y = (top + (bottom - top) * (j as f32 + 0.5) / 12.0) as u32;
                for dx in [1, 3, 5, 7] {
                    let p = frame.pixel((k * STRIP + dx) as u32, y);
                    (0..3).for_each(|c| sum[c] += f32::from(p[c]));
                    n += 1.0;
                }
            }
            Some(sum.map(|v| v / n))
        };
        Some(Strip { at: [far * angle.sin(), ahead], glass: mean(GLASS)?, under: mean(UNDER)? })
    };
    let strips: Vec<Option<Strip>> = (0..STRIPS).map(strip).collect();
    let mut found = Vec::new();
    // Wall by wall: where the distance leaps or the wall turns a corner another one begins.
    let mut from = 0;
    while from < STRIPS {
        let Some(first) = strips[from] else { from += 1; continue };
        let mut to = from + 1;
        let mut last = first;
        while to < STRIPS {
            let Some(next) = strips[to] else { break };
            if (next.at[1] - last.at[1]).hypot(next.at[0] - last.at[0]) > 0.45 + 0.05 * last.at[1] {
                break;
            }
            last = next;
            to += 1;
        }
        let wall: Vec<Strip> = strips[from..to].iter().flatten().copied().collect();
        if wall.len() >= 12 {
            of_a_wall(&wall, &mut found);
        }
        from = to.max(from + 1);
    }
    found
}

fn of_a_wall(wall: &[Strip], found: &mut Vec<WayIn>) {
    let usual = |of: &dyn Fn(&Strip) -> [f32; 3]| -> [f32; 3] { std::array::from_fn(|k| middle(wall.iter().map(|s| of(s)[k]).collect())) };
    let (glass, under) = (usual(&|s| s.glass), usual(&|s| s.under));
    // 0: wall. 1: another colour only above the sill. 2: another colour from top to bottom.
    let kinds: Vec<u8> = wall.iter().map(|s| match (unlike(s.glass, glass) > UNLIKE, unlike(s.under, under) > UNLIKE) { (true, false) => 1, (true, true) => 2, _ => 0 }).collect();
    let mut i = 0;
    while i < kinds.len() {
        let kind = kinds[i];
        if kind == 0 {
            i += 1;
            continue;
        }
        // A leaf that is like the wall above its lower half or below it, by its shadow or by a slope that shifts the heights: too narrow for a window, and
        // unlike the wall all across.
        let mut e = i;
        while let Some(n) = (e + 1..(e + 4).min(kinds.len())).find(|k| kinds[*k] > 0) {
            e = n;
        }
        let (one, other) = (wall[i].at, wall[e].at);
        let leaf = (other[0] - one[0]).hypot(other[1] - one[1]);
        let part = kinds[i..=e].iter().filter(|k| **k > 0).count() * 10 > (e - i + 1) * 8 && kinds[i..=e].contains(&2);
        let kind = if part && (0.9..1.45).contains(&leaf) { 2 } else { kind };
        let mixed = kind == 2 && part && (0.9..1.45).contains(&leaf);
        // A bar of the frame or a stain does not end it. Of a pane that throws back a sky as light as the wall only its frame and the bar in its middle
        // are to be seen.
        let (mut end, mut j) = (i, i);
        let far = |a: usize, b: usize| (wall[b].at[0] - wall[a].at[0]).hypot(wall[b].at[1] - wall[a].at[1]);
        while j < kinds.len() && (j <= end + 3 || kind == 1 && far(end, j) < 0.95 && kinds[end..j].iter().all(|k| *k < 2)) {
            if kinds[j] == kind {
                end = j;
            }
            j += 1;
        }
        if mixed {
            end = e;
        }
        let (a, b) = (wall[i].at, wall[end].at);
        let wide = (b[0] - a[0]).hypot(b[1] - a[1]);
        let same = mixed || kinds[i..=end].iter().filter(|k| **k == kind).count() * 10 > (end - i + 1) * if kind == 1 { 2 } else { 7 };
        // Of what runs out of the wall or the picture nobody knows what it is.
        // And there is wall on both sides of it: what is another colour all the way to the corner of the house lies behind the house.
        let walls = |k: std::ops::Range<usize>| kinds[k].iter().filter(|k| **k == 0).count();
        let need = if kind == 1 { 2 } else { 1 };
        let whole = i > 0 && end + 1 < kinds.len() && walls(i.saturating_sub(4)..i) >= need.min(i) && walls(end + 1..(end + 5).min(kinds.len())) >= need.min(kinds.len() - end - 1);
        let fits = if kind == 1 { (1.5..2.5).contains(&wide) || (3.1..4.3).contains(&wide) } else { (0.85..1.6).contains(&wide) || (1.7..3.0).contains(&wide) };
        if same && whole && fits {
            let at = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            // The wall runs from left to right; what looks at it squarely looks across it.
            let (left, right) = (wall[0].at, wall[wall.len() - 1].at);
            let along = [right[0] - left[0], right[1] - left[1]];
            found.push(WayIn { window: kind == 1, right: at[0].atan2(at[1]), metres: at[0].hypot(at[1]), square: (-along[1]).atan2(along[0]), wide });
        }
        i = end + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::senses::told_ways;
    use super::super::world::turn_between;
    use super::super::{Battle, BattleConfig};
    use super::*;
    use sandbox_world::rng::Rng;

    #[test]
    fn windows_and_shut_doors_are_found_in_the_picture_and_seldom_where_there_are_none() {
        let mut game = Battle::new(11, BattleConfig { bots: 1, size_m: 800.0, ..BattleConfig::official_close() });
        let mut rng = Rng::new(5);
        // Of windows and of doors: right, said, there, found.
        let mut n = [[0u32; 4]; 2];
        let houses = game.houses.clone();
        for k in 0..160 {
            let h = &houses[rng.below(houses.len() as u32) as usize];
            let o = h.openings[rng.below(h.openings.len() as u32) as usize];
            // Before a wall with an opening, outside or in the room, and not quite straight on.
            let side = if k % 2 == 0 { 1.0 } else { -1.0 };
            let (far, along) = (rng.range_f32(2.5, 5.5) * side, rng.range_f32(-2.0, 2.0));
            let (x, z) = (o.at[0] + o.out.sin() * far + o.out.cos() * along, o.at[2] + o.out.cos() * far - o.out.sin() * along);
            if o.storey > 0 || !game.free(x, z) {
                continue;
            }
            let yaw = (o.at[0] - x).atan2(o.at[2] - z) + rng.range_f32(-0.2, 0.2);
            game.set_down(x, z, yaw);
            game.third = false;
            let found = ways_in(&game.clear_frame(), &told_ways(&game), game.focal());
            let eye = game.player().eye();
            let near = |w: &WayIn, o: &super::super::rooms::Opening| { let (dx, dz) = (o.at[0] - eye[0], o.at[2] - eye[2]); o.window == w.window && (dx - w.metres * (yaw + w.right).sin()).hypot(dz - w.metres * (yaw + w.right).cos()) < 1.0 };
            for w in &found {
                let c = &mut n[usize::from(!w.window)];
                c[1] += 1;
                c[0] += u32::from(houses.iter().flat_map(|h| &h.openings).any(|o| near(w, o)));
            }
            let (dx, dz) = (o.at[0] - eye[0], o.at[2] - eye[2]);
            let before = game.first_solid(eye, [dx / dx.hypot(dz), 0.0, dz / dx.hypot(dz)], 9.0) > dx.hypot(dz) - 0.3;
            if (o.window || game.door_shut(&o)) && before && turn_between(yaw, dx.atan2(dz)).abs() < 0.3 {
                let c = &mut n[usize::from(!o.window)];
                c[2] += 1;
                c[3] += u32::from(found.iter().any(|w| near(w, &o)));
            }
        }
        let [windows, doors] = n;
        println!("right, said, there, found: {n:?}");
        assert!(windows[2] > 25 && doors[2] > 15, "{n:?}");
        assert!(windows[0] * 10 > windows[1] * 6 && doors[0] * 10 > doors[1] * 7, "too often where there is none: {n:?}");
        assert!(windows[3] * 10 > windows[2] * 5 && doors[3] * 10 > doors[2] * 6, "too seldom where there is one: {n:?}");
    }
}
