//! Reading the signs and the map off the picture, finding a way on the map, and the plainest player that does so.

use std::f32::consts::TAU;

use super::view::{read_number, read_number_by_light, read_number_whole, ALOFT_AT, ALOFT_INK, BIG_AT, BIG_PX, CLOCK_AT, DOOR_AT, DRIVE_AT, GRENADES_AT, HEADING_AT, HEALTH_BAR, MAG_AT, MEDKITS_AT, MODE_AT, OFFICIAL_BAR, OFFICIAL_FILLS, PICK_AT, SMOKES_AT, SPARE_AT, SPEED_AT, STUNS_AT, TILE_AT};
use super::survivor::on_trial;
use super::world::turn_between;
use super::{Repeat, StepInput, MAX_DX, RAD_PER_COUNT};
use crate::render::GameFrame;

/// What the signs on the screen say.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize)]
pub struct Signs {
    pub heading: Option<f32>,
    /// Of a hundred; a hundred too when no bar could be read, and then `health_read` says so. A bar that cannot be found is no empty bar.
    pub health: f32,
    pub health_read: bool,
    pub medkits: u32,
    /// A number of them was found on the screen.
    pub medkits_read: bool,
    pub grenades: u32,
    pub smokes: u32,
    pub stuns: u32,
    pub can_pick: bool,
    /// Rounds in the rifle; none without a rifle.
    pub mag: Option<u32>,
    pub spare: u32,
    /// Seconds on the clock of the zone, and whether it shrinks now.
    pub clock: Option<(u32, bool)>,
    /// The whole island lies open.
    pub map_open: bool,
    /// The edges are red: a shot has just told.
    pub hurt: bool,
    /// Metres above the ground: not down from the plane yet.
    pub aloft: Option<u32>,
    /// The open map is drawn near, and which square of it this is.
    pub tile: Option<(u32, u32)>,
    /// The gun fires once for every press.
    pub single: bool,
    /// A car stands near enough to get in; and how fast the one it drives goes, in km/h.
    pub can_drive: bool,
    /// The key would open the door it stands before; false: it would shut it.
    pub door: Option<bool>,
    pub speed: Option<u32>,
    /// What it wears, its level and how much of it is left; and that what lies at its feet is worth less than that (armour.rs).
    pub helmet: Option<super::armour::Plate>,
    pub vest: Option<super::armour::Plate>,
    pub worse: bool,
}

const WHITE: [u8; 3] = [240; 3];

/// The same colour but for what a stream does to it.
fn close(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
    a.iter().zip(&b).all(|(p, q)| p.abs_diff(*q) <= by)
}

/// The picture came without loss: the frame of the open map has its very colour. Then everything on it is read by its very colour too.
fn is_clean(frame: &GameFrame) -> bool {
    [(2, 2), (BIG_PX + 5, 2), (2, BIG_PX + 5)].iter().all(|(a, b)| frame.pixel((BIG_AT.0 - 4 + a) as u32, (BIG_AT.1 - 4 + b) as u32) == [252; 3])
}

/// The yellow of the player's mark and the white of the next zone, on the open map.
fn is_mark(p: [u8; 3], clean: bool) -> bool {
    if clean {
        return p == [250, 220, 40];
    }
    p[0] > 190 && p[1] > 160 && p[0].saturating_sub(p[2]) > 90 && p[1].saturating_sub(p[2]) > 70
}

fn is_ring(p: [u8; 3], clean: bool) -> bool {
    if clean {
        return p == [255; 3];
    }
    p.iter().all(|v| *v > 196) && p[0].abs_diff(p[2]) < 40
}

/// Whether the sign that something can be done stands at this place.
fn signs_say(frame: &GameFrame, at: (usize, usize)) -> bool {
    close(frame.pixel(at.0 as u32 + 3, at.1 as u32 + 22), WHITE, 30) && close(frame.pixel(at.0 as u32 + 9, at.1 as u32 + 14), [20; 3], 45)
}

/// The bar of our own island: white or red on a dark frame. None when the frame is not there.
fn own_bar(frame: &GameFrame) -> Option<f32> {
    let (x, y, w, h) = HEALTH_BAR;
    // The frame itself, along both of its long sides. Two dark points were asked before: dark ground has them too, and on the official screen, where
    // no frame is drawn, somebody in a wood took it for an empty bar.
    let along = (0..16).flat_map(|k| { let at = x + (2 * k + 1) * w / 32; [(at, y - 1), (at, y + h)] });
    if along.filter(|(a, b)| close(frame.pixel(*a as u32, *b as u32), [30; 3], 40)).count() < 28 {
        return None;
    }
    let full = (0..w).take_while(|i| frame.pixel((x + i) as u32, (y + h / 2) as u32)[0] > 200).count();
    Some(full as f32 / w as f32 * 100.0)
}

/// The bar of the official screen, as the organiser's own reader reads it (client 0.1.6, look.py): white, cream or salmon from the left, with no
/// frame about it. What follows the filled part can look like it, so a coloured bar is read only as far as its own colour goes.
/// None when there is no bar.
fn official_bar(frame: &GameFrame) -> Option<f32> {
    let (x, y, w, h) = OFFICIAL_BAR;
    let columns: Vec<[f32; 3]> = (0..w).map(|i| [0, 1, 2].map(|c| (y..y + h).map(|row| f32::from(frame.pixel((x + i) as u32, row as u32)[c])).sum::<f32>() / h as f32)).collect();
    let filled = |c: &[f32; 3]| {
        let [r, g, b] = *c;
        let light = r.min(g).min(b) > 120.0;
        light || r > 190.0 && g > 160.0 && b > 90.0 || r > 180.0 && g > 70.0 && g < 150.0 && b > 50.0 && b < 140.0
    };
    if !columns[..4].iter().all(filled) {
        // Less than four points of it are left.
        let low = columns.iter().take_while(|c| c.iter().zip(&OFFICIAL_FILLS[2].1).all(|(p, q)| (p - q).abs() <= 16.0)).count();
        if low > 0 {
            return Some(low as f32 / w as f32 * 100.0);
        }
        // All of it just lost, or no bar.
        let red = columns.iter().filter(|[r, g, _]| *r > 110.0 && *g < 75.0 && r - g > 60.0).count();
        return (red * 5 > w).then_some(0.0);
    }
    let middle = |c: usize| { let mut v: Vec<f32> = columns[2..6].iter().map(|p| p[c]).collect(); v.sort_by(f32::total_cmp); (v[1] + v[2]) / 2.0 };
    let start = [middle(0), middle(1), middle(2)];
    let apart = |a: &[f32; 3], b: &[f32; 3]| a.iter().zip(b).map(|(p, q)| (p - q).abs()).fold(0.0, f32::max);
    let coloured = OFFICIAL_FILLS[1..].iter().any(|f| apart(&start, &f.1) <= 16.0);
    let whole = columns.iter().all(filled);
    let own = coloured || start.iter().all(|c| *c >= 200.0) && !whole;
    let full = columns.iter().enumerate().take_while(|(i, c)| filled(c) && (!own || *i < 2 || apart(c, &start) <= 30.0)).count();
    Some(full as f32 / w as f32 * 100.0)
}

pub fn read_signs(frame: &GameFrame) -> Signs {
    let health = own_bar(frame).or_else(|| official_bar(frame));
    let medkits = read_number(frame, MEDKITS_AT, WHITE).or_else(|| read_number(frame, MEDKITS_AT, [230, 90, 90]));
    // The white frame, at sixteen places of every side. Three corners were asked before: behind a stream the ground outside runs into them, and a
    // player that did not see its map pressed the key for minutes (14 of 288 matches, 3,491 s, 2026-12-29).
    let far = BIG_PX + 5;
    let sides = (0..16).flat_map(|k| { let along = 2 + (2 * k + 1) * (BIG_PX + 3) / 32; [(along, 2), (along, far), (2, along), (far, along)] });
    let map_open = sides.filter(|(a, b)| close(frame.pixel((BIG_AT.0 - 4 + a) as u32, (BIG_AT.1 - 4 + b) as u32), [252; 3], 40)).count() >= 48;
    let clock = |ink: [u8; 3], shrinks: bool| read_number(frame, CLOCK_AT, ink).or_else(|| read_number_by_light(frame, CLOCK_AT, ink).filter(|_| shrinks)).map(|n| (n, shrinks));
    Signs {
        helmet: super::armour::read_plate(frame, 0),
        vest: super::armour::read_plate(frame, 1),
        worse: super::armour::reads_worse(frame),
        heading: read_number_whole(frame, HEADING_AT, WHITE).filter(|d| *d < 360).map(|d| (d as f32).to_radians()),
        health: health.unwrap_or(100.0),
        health_read: health.is_some(),
        medkits: medkits.unwrap_or(0),
        medkits_read: medkits.is_some(),
        grenades: read_number(frame, GRENADES_AT, WHITE).or_else(|| read_number(frame, GRENADES_AT, [150, 180, 90])).unwrap_or(0),
        smokes: read_number(frame, SMOKES_AT, WHITE).or_else(|| read_number(frame, SMOKES_AT, [200; 3])).unwrap_or(0),
        stuns: read_number(frame, STUNS_AT, WHITE).or_else(|| read_number(frame, STUNS_AT, [110, 150, 220])).unwrap_or(0),
        can_pick: signs_say(frame, PICK_AT),
        mag: read_number(frame, MAG_AT, WHITE).or_else(|| read_number(frame, MAG_AT, [230, 60, 50])),
        spare: read_number(frame, SPARE_AT, [190; 3]).unwrap_or(0),
        clock: clock(WHITE, false).or_else(|| clock([90, 140, 255], true)),
        map_open,
        hurt: close(frame.pixel(5, 300), [190, 20, 20], 40) && close(frame.pixel(1018, 300), [190, 20, 20], 40),
        aloft: read_number(frame, ALOFT_AT, ALOFT_INK),
        can_drive: signs_say(frame, DRIVE_AT),
        door: (!map_open && signs_say(frame, DOOR_AT)).then(|| {
            let p = frame.pixel(DOOR_AT.0 as u32 + 48, DOOR_AT.1 as u32 + 14);
            p[0] > 110 && p[0] > p[2].saturating_add(40)
        }),
        speed: read_number(frame, SPEED_AT, WHITE).filter(|_| close(frame.pixel(SPEED_AT.0 as u32 + 2, SPEED_AT.1 as u32 + 10), [30; 3], 45)),
        single: close(frame.pixel(MODE_AT.0 as u32 + 3, MODE_AT.1 as u32 + 3), WHITE, 50) && close(frame.pixel(MODE_AT.0 as u32 + 15, MODE_AT.1 as u32 + 3), [30; 3], 60) && close(frame.pixel(MODE_AT.0 as u32 + 27, MODE_AT.1 as u32 + 3), [30; 3], 60),
        tile: read_number(frame, TILE_AT[0], WHITE).zip(read_number(frame, TILE_AT[1], WHITE)).filter(|_| map_open),
    }
}

/// Side of the grid ways are looked for on.
pub const GRID: usize = BIG_PX / 2;

/// The open map: where the player and the next zone are, in cells of [`GRID`], x to the right and y to the far side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whole {
    pub place: (f32, f32),
    pub next_zone: (f32, f32, f32),
}

/// Where the player stands on the open map, also when no zone is on it.
pub fn read_place(frame: &GameFrame, heading: f32) -> Option<(f32, f32)> {
    read_place_by(frame, heading, None)
}

/// The same for one who knows about where he is: that place and how far he may be from it, in cells. What looks like the mark elsewhere is believed only
/// if it looks far more like it.
pub fn read_place_by(frame: &GameFrame, heading: f32, about: Option<(f32, f32, f32)>) -> Option<(f32, f32)> {
    let clean = is_clean(frame);
    if !clean && !on_trial("mark-by-colour") {
        return mark_by_its_shape(frame, heading, about);
    }
    let ink = |x: usize, y: usize| is_mark(frame.pixel((BIG_AT.0 + x) as u32, (BIG_AT.1 + y) as u32), clean);
    let dot: Vec<(f32, f32)> = (0..BIG_PX * BIG_PX).map(|i| (i % BIG_PX, i / BIG_PX)).filter(|(x, y)| ink(*x, *y)).map(|(x, y)| ((x as f32 + 0.5) / 2.0, ((BIG_PX - y) as f32 - 0.5) / 2.0)).collect();
    thick_end(&dot, heading)
}

/// So much yellower than its surroundings the mark is at least, of the 180 it was drawn with.
const YELLOW: f32 = 30.0;

/// The mark is a dot of two points and a thin line of twelve to where he looks. Among roofs a stream leaves hardly a point of its colour, and read by its
/// colour alone the place was off by ten metres one time in ten. So the whole of it is laid over the map: where is most yellow along the line and in the
/// dot, and none behind and beside it?
fn mark_by_its_shape(frame: &GameFrame, heading: f32, about: Option<(f32, f32, f32)>) -> Option<(f32, f32)> {
    let yellow: Vec<f32> = (0..BIG_PX * BIG_PX).map(|i| {
        let p = frame.pixel((BIG_AT.0 + i % BIG_PX) as u32, (BIG_AT.1 + i / BIG_PX) as u32);
        (f32::from(p[0].min(p[1])) - f32::from(p[2])).clamp(0.0, 180.0)
    }).collect();
    let (sin, cos) = heading.sin_cos();
    // How far along the line and to its side, and what a yellow point there says. Behind the dot and beside the line there is none.
    let mut shape: Vec<(f32, f32, f32)> = (0..24).map(|k| (k as f32 * 0.5, 0.0, 1.0 / 24.0)).collect();
    shape.extend([(0.0, 1.0), (1.0, 1.0), (2.0, 1.0), (0.5, 0.5)].map(|(a, s)| (a, s, 0.12)));
    shape.extend([-2.0, -3.0, -4.0].map(|a| (a, 0.0, -0.16)));
    shape.extend((1..6).flat_map(|k| [(k as f32 * 2.0, -2.5, -0.1), (k as f32 * 2.0, 3.0, -0.1)]));
    let at = |x: f32, y: f32| -> f32 {
        let (x, y) = (x.floor(), y.floor());
        if x < 0.0 || y < 0.0 || x >= BIG_PX as f32 || y >= BIG_PX as f32 { 0.0 } else { yellow[y as usize * BIG_PX + x as usize] }
    };
    // The dot is drawn to the right of the place and below it, whichever way he looks.
    let says = |x: f32, y: f32| shape.iter().map(|(along, aside, much)| {
        let dot = *aside == 1.0 || *aside == 0.5;
        let (px, py) = if dot { (x + sin * along + aside, y - cos * along + aside) } else { (x + sin * along + cos * aside, y - cos * along + sin * aside) };
        at(px, py) * much
    }).sum::<f32>();
    let starts = (0..BIG_PX * BIG_PX).filter(|i| yellow[*i] > YELLOW).map(|i| ((i % BIG_PX) as f32, (i / BIG_PX) as f32));
    let near = |x: f32, y: f32| about.is_none_or(|(a, b, reach)| (x / 2.0 - a).hypot((BIG_PX as f32 - y) / 2.0 - b) < reach);
    let (_, much, x, y) = starts.flat_map(|(x, y)| [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)].map(|(a, b)| (x + a, y + b))).map(|(x, y)| { let much = says(x, y); (if near(x, y) { much } else { much * 0.2 }, much, x, y) }).max_by(|a, b| a.0.total_cmp(&b.0))?;
    (much > YELLOW).then_some((x / 2.0, (BIG_PX as f32 - y) / 2.0))
}

/// Where the player's mark begins among all points of its colour. A stream gives that colour to a point here and there; one of them was taken for the
/// mark whenever it lay behind him, every other look at the map, 490 m off, and one ran to and fro for minutes without a rifle (977509, our own island,
/// 2026-12-31). The mark is where most of them stand together.
fn thick_end(dot: &[(f32, f32)], heading: f32) -> Option<(f32, f32)> {
    const TOGETHER: f32 = 3.5;
    let near = |a: &(f32, f32), b: &(f32, f32)| (a.0 - b.0).hypot(a.1 - b.1) < TOGETHER;
    // So many are no mark but sand or a roof; then a part of them tells as much.
    let some: Vec<_> = dot.iter().step_by((dot.len() / 400).max(1)).collect();
    let middle = *some.iter().max_by_key(|a| some.iter().filter(|b| near(a, b)).count())?;
    let ahead = |p: &&(f32, f32)| p.0 * heading.sin() + p.1 * heading.cos();
    let mark: Vec<_> = dot.iter().filter(|p| near(p, middle)).collect();
    let back = mark.iter().map(ahead).fold(f32::INFINITY, f32::min);
    let end: Vec<_> = mark.into_iter().filter(|p| ahead(p) < back + 0.9).collect();
    let n = end.len() as f32;
    Some((end.iter().map(|p| p.0).sum::<f32>() / n, end.iter().map(|p| p.1).sum::<f32>() / n))
}

/// Two pictures nearer to each other than this were taken from the same place.
pub const SAME_PICTURE: f32 = 3.0;

/// How light the middle of a picture is, every fourth point: enough to see whether a run changed anything.
#[derive(Clone, Debug)]
pub struct Glance(Vec<u8>);

const GLANCE: (usize, usize) = (WIDE / 4, 76);
const WIDE: usize = 1024;

impl Glance {
    pub fn at(frame: &GameFrame) -> Self {
        let light = |x: usize, y: usize| { let p = frame.pixel(x as u32, y as u32); ((u32::from(p[0]) * 2 + u32::from(p[1]) * 5 + u32::from(p[2])) / 8) as u8 };
        Glance((0..GLANCE.1).flat_map(|j| (0..GLANCE.0).map(move |i| (i, j))).map(|(i, j)| light(i * 4, 140 + j * 4)).collect())
    }

    /// How much this picture differs from one taken after a turn of the head to the right by ``turned``: 0 for the same.
    pub fn differs(&self, after: &Glance, turned: f32, focal: f32) -> f32 {
        let shift = (focal * turned / 4.0).round() as i32;
        let (from, to) = (GLANCE.0 as i32 / 5, GLANCE.0 as i32 * 4 / 5);
        let row = |g: &Glance, i: i32, j: usize| f32::from(g.0[j * GLANCE.0 + i.clamp(0, GLANCE.0 as i32 - 1) as usize]);
        // A turn is not a whole number of points: the best of three.
        (-1..=1).map(|more| {
            let sum: f32 = (0..GLANCE.1).flat_map(|j| (from..to).map(move |i| (i, j))).map(|(i, j)| (row(self, i + shift + more, j) - row(after, i, j)).abs()).sum();
            sum / ((to - from) as f32 * GLANCE.1 as f32)
        }).fold(f32::INFINITY, f32::min)
    }
}

/// The next zone on the open map, also where the player's own mark is washed out: a stream leaves little of its two points.
/// `within`: the zone before it, in the same cells. The next one always lies inside that; what is white elsewhere is a sign drawn over the map: the
/// rounds beside a small zone were taken for it, and players in the second and fourth place ran out of the last zones.
pub fn read_zone(frame: &GameFrame, within: Option<(f32, f32, f32)>) -> Option<(f32, f32, f32)> {
    let clean = is_clean(frame);
    let (pick, drive) = (signs_say(frame, PICK_AT), signs_say(frame, DRIVE_AT));
    let sign = |x: usize, y: usize| {
        let over = |at: (usize, usize), wide: usize| (at.0..at.0 + wide).contains(&(BIG_AT.0 + x + 4)) && (at.1..at.1 + 38).contains(&(BIG_AT.1 + y + 4));
        pick && over(PICK_AT, 96) || drive && over(DRIVE_AT, 40)
    };
    let inner = 4..BIG_PX - 4;
    let ring: Vec<(f32, f32)> = inner.clone().flat_map(|y| inner.clone().map(move |x| (x, y))).filter(|(x, y)| !sign(*x, *y)).filter(|(x, y)| is_ring(frame.pixel((BIG_AT.0 + x) as u32, (BIG_AT.1 + y) as u32), clean)).map(|(x, y)| ((x as f32 + 0.5) / 2.0, ((BIG_PX - y) as f32 - 0.5) / 2.0)).collect();
    let inside: Vec<_> = within.map_or(Vec::new(), |(x, y, r)| ring.iter().filter(|p| (p.0 - x).hypot(p.1 - y) < r + 2.0).copied().collect());
    // So few that nothing can be read from them: then the zone before was read wrongly, and all count again.
    let ring = if inside.len() >= 8 { inside } else { ring };
    ring_of(&ring, clean)
}

/// What hangs together of a square map `wide` points on a side.
fn roofs(is: &[bool], wide: usize) -> Vec<Vec<(usize, usize)>> {
    let (mut seen, mut out) = (vec![false; is.len()], Vec::new());
    for start in 0..is.len() {
        if !is[start] || seen[start] {
            continue;
        }
        let (mut open, mut all) = (vec![start], Vec::new());
        seen[start] = true;
        while let Some(i) = open.pop() {
            let (x, y) = (i % wide, i / wide);
            all.push((x, y));
            for (near, j) in [(x > 0, i.wrapping_sub(1)), (x + 1 < wide, i + 1), (y > 0, i.wrapping_sub(wide)), (y + 1 < wide, i + wide)] {
                if near && is[j] && !seen[j] {
                    seen[j] = true;
                    open.push(j);
                }
            }
        }
        out.push(all);
    }
    out
}

fn middle_of(points: &[(usize, usize)]) -> (f32, f32) {
    let n = points.len() as f32;
    (points.iter().map(|p| p.0 as f32 + 0.5).sum::<f32>() / n, points.iter().map(|p| p.1 as f32 + 0.5).sum::<f32>() / n)
}

/// No house is longer than so many points of the near map (14 m, and its rim), and none is shorter.
const HOUSE_PX: (usize, usize) = (8, 3);

/// Of roofs that touch on the map each by itself: cut where the two parts fill their own rectangles best, until what is left is no more than a house and
/// a rectangle. Taken for one, their middle is the yard between them: three of four that a player had searched it stood before the wall of, six metres
/// from the middle of any house, and went round it for minutes (977807, our own island, 2026-12-31).
fn each_house(points: Vec<(usize, usize)>, homes: &mut Vec<(f32, f32)>) {
    let sides = |p: &[(usize, usize)]| {
        let of = |v: &dyn Fn(&(usize, usize)) -> usize| p.iter().map(v).fold((usize::MAX, 0), |a, b| (a.0.min(b), a.1.max(b)));
        (of(&|p| p.0), of(&|p| p.1))
    };
    let area = |p: &[(usize, usize)]| { let ((a, b), (c, d)) = sides(p); (b - a + 1) * (d - c + 1) };
    let ((x0, x1), (y0, y1)) = sides(&points);
    let (w, h) = (x1 - x0 + 1, y1 - y0 + 1);
    let whole = w <= HOUSE_PX.0 && h <= HOUSE_PX.0 && points.len() * 10 >= w * h * 8;
    if !whole {
        let part = |along: bool, at: usize| -> (Vec<_>, Vec<_>) { points.iter().copied().partition(|p| if along { p.0 < at } else { p.1 < at }) };
        let cuts = (x0 + HOUSE_PX.1..(x1 + 2).saturating_sub(HOUSE_PX.1)).map(|at| (true, at)).chain((y0 + HOUSE_PX.1..(y1 + 2).saturating_sub(HOUSE_PX.1)).map(|at| (false, at)));
        let best = cuts.map(|(along, at)| { let (a, b) = part(along, at); (if a.is_empty() || b.is_empty() { usize::MAX } else { area(&a) + area(&b) }, along, at) }).min();
        // A cut that saves nothing is made only through what is longer than any house, and there in the middle.
        if let Some((left, along, at)) = best.filter(|b| b.0 < usize::MAX) {
            let long = w.max(h) > HOUSE_PX.0;
            if left * 10 < w * h * 9 || long {
                let (along, at) = if left * 10 < w * h * 9 { (along, at) } else if w >= h { (true, x0 + w / 2) } else { (false, y0 + h / 2) };
                let (a, b) = part(along, at);
                each_house(a, homes);
                each_house(b, homes);
                return;
            }
        }
    }
    if points.len() >= 8 {
        homes.push(middle_of(&points));
    }
}

/// Reads the open map. `heading` tells the thick end of the player's mark from the thin one.
pub fn read_map(frame: &GameFrame, heading: f32) -> Option<Whole> {
    let clean = is_clean(frame);
    let (mut dot, mut ring) = (Vec::new(), Vec::new());
    for y in 0..BIG_PX {
        for x in 0..BIG_PX {
            let at = ((x as f32 + 0.5) / 2.0, ((BIG_PX - y) as f32 - 0.5) / 2.0);
            match frame.pixel((BIG_AT.0 + x) as u32, (BIG_AT.1 + y) as u32) {
                p if is_mark(p, clean) => dot.push(at),
                p if is_ring(p, clean) && (clean || x > 3 && y > 3 && x + 4 < BIG_PX && y + 4 < BIG_PX) => ring.push(at),
                _ => {}
            }
        }
    }
    if dot.is_empty() && clean || ring.is_empty() {
        return None;
    }
    let place = if clean { thick_end(&dot, heading) } else { read_place(frame, heading) };
    Some(Whole { place: place?, next_zone: ring_of(&ring, clean)? })
}

/// The zone these places are the edge of. In a clear picture a whole circle is read by its ends; of one that runs off the map only an arc is there,
/// and its ends are not those of the circle (a near map, 2026-12-29: the middle of the zone 280 cells beside its place).
fn ring_of(ring: &[(f32, f32)], clean: bool) -> Option<(f32, f32, f32)> {
    let off = |v: f32| v < 2.6 || v > GRID as f32 - 2.6;
    if ring.is_empty() {
        None
    } else if clean && !ring.iter().any(|p| off(p.0) || off(p.1)) {
        Some(span(ring))
    } else {
        circle(ring)
    }
}

/// The middle and radius of a whole circle.
fn span(ring: &[(f32, f32)]) -> (f32, f32, f32) {
    let of = |v: &dyn Fn(&(f32, f32)) -> f32| ring.iter().map(v).fold((f32::INFINITY, f32::NEG_INFINITY), |a, b| (a.0.min(b), a.1.max(b)));
    let ((x0, x1), (y0, y1)) = (of(&|p| p.0), of(&|p| p.1));
    ((x0 + x1) / 2.0, (y0 + y1) / 2.0, (x1 - x0).max(y1 - y0) / 2.0)
}

/// The circle most of these places lie on: its middle and radius. A part of a circle is enough, and roofs among the places do no harm.
fn circle(ring: &[(f32, f32)]) -> Option<(f32, f32, f32)> {
    let n = ring.len();
    if n < 3 {
        return None;
    }
    let through = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| {
        let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
        let s = |p: (f32, f32)| p.0 * p.0 + p.1 * p.1;
        (d.abs() > 0.5).then(|| {
            let (x, y) = ((s(a) * (b.1 - c.1) + s(b) * (c.1 - a.1) + s(c) * (a.1 - b.1)) / d, (s(a) * (c.0 - b.0) + s(b) * (a.0 - c.0) + s(c) * (b.0 - a.0)) / d);
            (x, y, (a.0 - x).hypot(a.1 - y))
        })
    };
    let some: Vec<_> = ring.iter().step_by((n / 500).max(1)).copied().collect();
    let on = |c: &(f32, f32, f32), by: f32| some.iter().filter(|p| ((p.0 - c.0).hypot(p.1 - c.1) - c.2).abs() < by).count();
    let mut rng = sandbox_world::rng::Rng::new(n as u64);
    let mut pick = || ring[rng.below(n as u32) as usize];
    // As good as a full circle would be: many places for its length.
    let worth = |c: &(f32, f32, f32)| on(c, 0.8) as f32 / (c.2 + 8.0).sqrt();
    let best = (0..400).filter_map(|_| through(pick(), pick(), pick())).filter(|c| c.2 < GRID as f32 * 1.5).max_by(|a, b| worth(a).total_cmp(&worth(b)))?;
    // Then the middle of all that lie on it.
    let mut c = best;
    for _ in 0..6 {
        let near: Vec<_> = ring.iter().filter(|p| ((p.0 - c.0).hypot(p.1 - c.1) - c.2).abs() < 1.2).collect();
        let m = near.len().max(1) as f32;
        let off: Vec<_> = near.iter().map(|p| { let r = (p.0 - c.0).hypot(p.1 - c.1).max(0.1); (r - c.2, (p.0 - c.0) / r, (p.1 - c.1) / r) }).collect();
        c.0 += off.iter().map(|o| o.0 * o.1).sum::<f32>() / m * 1.6;
        c.1 += off.iter().map(|o| o.0 * o.2).sum::<f32>() / m * 1.6;
        c.2 += off.iter().map(|o| o.0).sum::<f32>() / m;
    }
    Some(c)
}

/// Houses on the map, and places where the player came no further.
#[derive(Clone, Debug, Default)]
pub struct Chart {
    walls: Vec<bool>,
    bumps: Vec<u8>,
    /// Middles of the houses.
    pub houses: Vec<(f32, f32)>,
    /// Where its corner lies on the island, in cells. Everything asked and answered counts from the corner of the island.
    origin: (f32, f32),
}

impl Chart {
    pub fn at(origin: (f32, f32)) -> Self {
        Chart { origin, ..Chart::default() }
    }

    /// Reads the houses once: they do not move. The blue over the map outside the zone is allowed for.
    pub fn read(&mut self, frame: &GameFrame) {
        if !self.walls.is_empty() {
            return;
        }
        let wide = if is_clean(frame) { 10 } else { 24 };
        let like = |p: [u8; 3], c: [i32; 3]| (0..3).all(|k| (i32::from(p[k]) - c[k]).abs() < wide);
        let roof = |x: usize, y: usize| {
            let p = frame.pixel((BIG_AT.0 + 2 * x) as u32, (BIG_AT.1 + BIG_PX - 1 - 2 * y) as u32);
            like(p, [212, 204, 190]) || like(p, [134, 152, 210])
        };
        self.walls = (0..GRID * GRID).map(|i| roof(i % GRID, i / GRID)).collect();
        self.bumps = vec![0; GRID * GRID];
        if on_trial("one-roof") {
            self.houses = roofs(&self.walls, GRID).into_iter().filter(|b| b.len() >= 3).map(|b| middle_of(&b)).map(|m| (m.0 + self.origin.0, m.1 + self.origin.1)).collect();
            return;
        }
        // Every point of the map, not every other one: a house is five points long and stands two metres from the next.
        let all: Vec<bool> = (0..BIG_PX * BIG_PX).map(|i| {
            let p = frame.pixel((BIG_AT.0 + i % BIG_PX) as u32, (BIG_AT.1 + BIG_PX - 1 - i / BIG_PX) as u32);
            like(p, [212, 204, 190]) || like(p, [134, 152, 210])
        }).collect();
        let mut homes = Vec::new();
        roofs(&all, BIG_PX).into_iter().filter(|b| b.len() >= 8).for_each(|b| each_house(b, &mut homes));
        self.houses = homes.into_iter().map(|m| (m.0 / 2.0 + self.origin.0, m.1 / 2.0 + self.origin.1)).collect();
    }

    /// Whether the open map shows water around this place, close to it. The player's own mark lies over the middle.
    pub fn in_water(&self, frame: &GameFrame, at: (f32, f32)) -> bool {
        const RING: f32 = 3.5;
        let blue = (0..12).filter(|k| {
            let way = *k as f32 * TAU / 12.0;
            let (x, y) = (at.0 - self.origin.0 + RING * way.sin(), at.1 - self.origin.1 + RING * way.cos());
            x >= 0.0 && y >= 0.0 && x < GRID as f32 && y < GRID as f32 && {
                let p = frame.pixel((BIG_AT.0 + (2.0 * x) as usize) as u32, (BIG_AT.1 + BIG_PX - 1 - (2.0 * y) as usize) as u32);
                i32::from(p[2]) > i32::from(p[0]) + 25
            }
        }).count();
        // A river is hardly wider than the ring: a third of it is enough.
        blue >= 5
    }

    pub fn known(&self) -> bool {
        !self.walls.is_empty()
    }

    pub fn in_house(&self, at: (f32, f32)) -> bool {
        let at = (at.0 - self.origin.0, at.1 - self.origin.1);
        self.known() && at.0 >= 0.0 && at.1 >= 0.0 && (at.0 as usize) < GRID && (at.1 as usize) < GRID && self.walls[at.1 as usize * GRID + at.0 as usize]
    }

    pub fn bump(&mut self, x: f32, y: f32) {
        let (x, y) = (x - self.origin.0, y - self.origin.1);
        if x >= 0.0 && y >= 0.0 && (x as usize) < GRID && (y as usize) < GRID && self.known() {
            let b = &mut self.bumps[y as usize * GRID + x as usize];
            *b = b.saturating_add(1);
        }
    }

    /// Whether one can go straight there, with a little room to both sides.
    fn clear(&self, from: (f32, f32), to: (f32, f32)) -> bool {
        let far = (to.0 - from.0).hypot(to.1 - from.1);
        let (dx, dy) = ((to.0 - from.0) / far.max(1e-3), (to.1 - from.1) / far.max(1e-3));
        (0..=(far * 3.0) as usize).all(|k| {
            let at = (from.0 + dx * k as f32 / 3.0, from.1 + dy * k as f32 / 3.0);
            [-0.45, 0.0, 0.45].iter().all(|side| {
                let (x, y) = (at.0 - dy * side - self.origin.0, at.1 + dx * side - self.origin.1);
                let own = (x - from.0 + self.origin.0).abs() < 1.0 && (y - from.1 + self.origin.1).abs() < 1.0;
                own || x >= 0.0 && y >= 0.0 && (x as usize) < GRID && (y as usize) < GRID && { let i = y as usize * GRID + x as usize; !self.walls[i] && self.bumps[i] == 0 }
            })
        })
    }

    /// The place on the straight line to ``to`` where the chart ends. It knows one tile of a big island only.
    fn on_chart(&self, from: (f32, f32), to: (f32, f32)) -> (f32, f32) {
        let part = |a: f32, b: f32, low: f32| if b < low + 0.5 { (low + 0.5 - a) / (b - a) } else if b > low + GRID as f32 - 0.5 { (low + GRID as f32 - 0.5 - a) / (b - a) } else { 1.0 };
        let k = part(from.0, to.0, self.origin.0).min(part(from.1, to.1, self.origin.1));
        if (1e-3..1.0).contains(&k) { (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k) } else { to }
    }

    /// The cheapest way round houses and bumps: a place a few cells ahead, straight towards the farthest cell of the way that can be reached in a line.
    /// Cell by cell it went slantwise first and straight afterwards, and held each for fifty metres: 8 to 23 % longer than need be (2026-12-28).
    pub fn ahead(&self, from: (f32, f32), to: (f32, f32)) -> (f32, f32) {
        let to = if self.known() { self.on_chart(from, to) } else { to };
        let cell = |p: (f32, f32)| (((p.0 - self.origin.0).max(0.0) as usize).min(GRID - 1), ((p.1 - self.origin.1).max(0.0) as usize).min(GRID - 1));
        let ((x0, y0), goal) = (cell(from), cell(to));
        if !self.known() || (x0, y0) == goal {
            return to;
        }
        // From the goal outwards, so that every cell knows its next one.
        let mut cost = vec![u32::MAX; GRID * GRID];
        let mut next = vec![0usize; GRID * GRID];
        let mut open = std::collections::BinaryHeap::new();
        let id = |x: usize, y: usize| y * GRID + x;
        cost[id(goal.0, goal.1)] = 0;
        open.push(std::cmp::Reverse((0u32, id(goal.0, goal.1))));
        while let Some(std::cmp::Reverse((c, i))) = open.pop() {
            if i == id(x0, y0) {
                break;
            }
            if c > cost[i] {
                continue;
            }
            let (x, y) = ((i % GRID) as i32, (i / GRID) as i32);
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let (a, b) = (x + dx, y + dy);
                if a < 0 || b < 0 || a >= GRID as i32 || b >= GRID as i32 {
                    continue;
                }
                let j = id(a as usize, b as usize);
                let step = if dx != 0 && dy != 0 { 14 } else { 10 };
                let c = c + step * (1 + if self.walls[i] { 8 } else { 0 } + 6 * u32::from(self.bumps[i]));
                if c < cost[j] {
                    (cost[j], next[j]) = (c, i);
                    open.push(std::cmp::Reverse((c, j)));
                }
            }
        }
        let middle = |i: usize| ((i % GRID) as f32 + 0.5 + self.origin.0, (i / GRID) as f32 + 0.5 + self.origin.1);
        let (mut at, mut seen, mut steps) = (id(x0, y0), None, 0);
        while at != id(goal.0, goal.1) {
            at = next[at];
            steps += 1;
            let there = if at == id(goal.0, goal.1) { to } else { middle(at) };
            if self.clear(from, there) {
                seen = Some((there, steps));
            } else if steps > 8 && seen.is_none() {
                break;
            }
        }
        if let Some((there, _)) = seen.filter(|(_, steps)| *steps >= 4) {
            let far = (there.0 - from.0).hypot(there.1 - from.1);
            let k = (4.0 / far.max(1e-3)).min(1.0);
            return (from.0 + (there.0 - from.0) * k, from.1 + (there.1 - from.1) * k);
        }
        let mut at = id(x0, y0);
        for _ in 0..4 {
            if at == id(goal.0, goal.1) {
                return to;
            }
            at = next[at];
        }
        ((at % GRID) as f32 + 0.5 + self.origin.0, (at / GRID) as f32 + 0.5 + self.origin.1)
    }
}

/// Turns of any size, as many steps as the mouse needs.
pub fn turn(by: f32, keys: &[&str]) -> Vec<StepInput> {
    let counts = (by / RAD_PER_COUNT).round() as i32;
    let steps = (counts.abs() / MAX_DX + i32::from(counts % MAX_DX != 0)).max(1);
    (0..steps).map(|i| StepInput { dx: counts * (i + 1) / steps - counts * i / steps, ..StepInput::hold(keys, 1) }).collect()
}

/// The plainest player that lives long: it runs to the middle of the next zone as the map shows it and lies down there.
/// It neither looks for people nor listens nor goes into houses. Better players are measured against it.
#[derive(Clone, Debug, Default)]
pub struct Walker {
    lies: bool,
    ran_from: Option<(f32, f32)>,
    side: f32,
    stuck: u32,
}

impl Walker {
    pub fn decide(&mut self, frame: &GameFrame) -> Vec<StepInput> {
        let signs = read_signs(frame);
        let press = |key: &str| vec![StepInput::hold(&[key], 1), StepInput::wait(1)];
        let Some(whole) = signs.heading.filter(|_| signs.map_open).and_then(|h| read_map(frame, h)) else { return press("m") };
        let (heading, at, (zx, zy, r)) = (signs.heading.unwrap_or(0.0), whole.place, whole.next_zone);
        let (dx, dy) = (zx - at.0, zy - at.1);
        if dx.hypot(dy) < (r * 0.35).max(2.0) {
            self.ran_from = None;
            if !self.lies {
                self.lies = true;
                return press("z");
            }
            return vec![StepInput::wait(60)];
        }
        let mut act = Vec::new();
        if self.lies {
            self.lies = false;
            act.extend(press("z"));
        }
        let stuck = self.ran_from.is_some_and(|from| (from.0 - at.0).hypot(from.1 - at.1) < 1.0);
        self.stuck = if stuck { self.stuck + 1 } else { 0 };
        if self.stuck % 4 == 1 {
            self.side = if self.side > 0.0 { -1.0 } else { 1.0 };
        }
        let way = dx.atan2(dy) + if stuck { self.side * (1.2 + 0.25 * self.stuck.min(6) as f32) } else { 0.0 };
        act.extend(turn(turn_between(heading.rem_euclid(TAU), way), &[]));
        act.push(StepInput { repeat: Repeat(if stuck { 30 } else { 40 }), ..StepInput::hold(&["w", "LeftShift"], 1) });
        self.ran_from = Some(at);
        act
    }
}

#[cfg(test)]
mod tests {
    use super::super::{check_act, Battle, BattleConfig};
    use super::*;

    #[test]
    fn dark_ground_beside_the_official_bar_is_no_frame_of_an_empty_one() {
        let mut game = Battle::new(3, BattleConfig { bots: 1, official_screen: true, ..BattleConfig::official_like() });
        let mut dark = 0;
        for i in 0..60 {
            game.set_down(900.0 + (i % 10) as f32 * 260.0, 900.0 + (i / 10) as f32 * 400.0, i as f32);
            for health in [100.0f32, 30.0, 1.0] {
                game.fighters[0].health = health;
                let frame = game.frame();
                dark += usize::from([391, 632].iter().all(|x| frame.pixel(*x, 549).iter().all(|c| *c < 95)));
                let signs = read_signs(&frame);
                assert!(signs.health_read && (signs.health - health).abs() < 5.0, "place {i}: {health} read as {} ({})", signs.health, signs.health_read);
            }
        }
        assert!(dark > 5, "only {dark} dark places");
    }

    #[test]
    fn both_health_bars_are_read_and_a_missing_one_is_not_an_empty_one() {
        for official_screen in [false, true] {
            let mut game = Battle::new(3, BattleConfig { bots: 1, official_screen, ..BattleConfig::official_like() });
            game.set_down(2040.0, 2040.0, 0.7);
            for health in [100.0f32, 88.0, 71.0, 55.0, 40.0, 27.0, 14.0, 5.0] {
                game.fighters[0].health = health;
                for streamed in [false, true] {
                    let frame = if streamed { super::super::video::streamed(&game.frame(), 10.0) } else { game.frame() };
                    let signs = read_signs(&frame);
                    assert!(signs.health_read && (signs.health - health).abs() < 5.0, "official {official_screen}, streamed {streamed}: {health} read as {} ({})", signs.health, signs.health_read);
                }
            }
            // Painted over with the ground beside it.
            let mut frame = game.frame();
            for y in 538..566usize {
                for x in 270..640usize {
                    let i = (y * 1024 + x) * 3;
                    frame.rgb[i..i + 3].copy_from_slice(&[96, 112, 62]);
                }
            }
            let signs = read_signs(&frame);
            assert!(!signs.health_read && signs.health == 100.0 && !signs.medkits_read);
        }
    }

    #[test]
    fn the_signs_and_the_map_say_what_is() {
        for seed in 0..12 {
            let mut game = Battle::new(seed, BattleConfig::default());
            game.fighters[0].health = 40.0 + seed as f32 * 5.0;
            game.fighters[0].medkits = seed as u32;
            let signs = read_signs(&game.frame());
            assert!(!signs.map_open);
            game.map_open = true;
            let frame = game.frame();
            assert!(read_signs(&frame).map_open);
            assert_eq!(Signs { map_open: false, ..read_signs(&frame) }, signs, "the open map hides no sign");
            let (me, scale) = (game.player(), game.config.size_m / GRID as f32);
            assert!(turn_between(signs.heading.unwrap(), me.yaw).abs() < 0.01, "seed {seed}");
            let whole = read_map(&frame, signs.heading.unwrap()).unwrap();
            assert!((whole.place.0 * scale - me.x).hypot(whole.place.1 * scale - me.z) < 1.5 * scale, "seed {seed}");
            let (zx, zy, r) = whole.next_zone;
            assert!((zx * scale - game.next_zone.x).hypot(zy * scale - game.next_zone.z) < scale && (r * scale - game.next_zone.r).abs() < scale, "seed {seed}");
            assert!((signs.health - me.health).abs() < 1.0);
            assert_eq!((signs.medkits, signs.mag, signs.clock), (seed as u32, None, Some((60, false))));
            let mut chart = Chart::default();
            chart.read(&frame);
            let roofs: Vec<_> = game.blocks.iter().filter(|b| b.solid == super::super::world::Solid::Roof).collect();
            let found = roofs.iter().filter(|b| chart.houses.iter().any(|h| (h.0 * scale - (b.lo[0] + b.hi[0]) / 2.0).hypot(h.1 * scale - (b.lo[1] + b.hi[1]) / 2.0) < 2.5 * scale)).count();
            assert!(found * 10 > roofs.len() * 8, "seed {seed}: {found} of {} houses", roofs.len());
        }
    }

    #[test]
    fn the_way_goes_round_houses_and_places_where_it_was_stuck() {
        let mut chart = Chart { walls: vec![false; GRID * GRID], bumps: vec![0; GRID * GRID], ..Chart::default() };
        assert_eq!(chart.ahead((50.5, 50.5), (60.5, 50.5)), (54.5, 50.5));
        for y in 47..=52 {
            chart.walls[y * GRID + 52] = true;
        }
        let (mut at, mut through) = ((50.5, 50.5), false);
        for _ in 0..12 {
            at = chart.ahead(at, (60.5, 50.5));
            through |= chart.in_house(at);
        }
        assert_eq!((at, through), ((60.5, 50.5), false));
    }

    #[test]
    fn the_open_map_is_known_before_any_ground() {
        let mut rng = 7u32;
        let mut dice = || { rng = rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223); (rng >> 24) as u8 };
        for round in 0..60 {
            // Ground in blocks of its own colours, and the frame drawn over it as the screen does.
            let blocks: Vec<[u8; 3]> = (0..(1024 / 4) * (576 / 4)).map(|_| if round < 2 { [82, 68, 225] } else { [dice(), dice(), dice()] }).collect();
            let picture = |frame: bool| {
                let mut rgb = Vec::with_capacity(1024 * 576 * 3);
                for (y, x) in (0..576).flat_map(|y| (0..1024).map(move |x| (y, x))) {
                    let in_box = |more: usize| x + more >= BIG_AT.0 && y + more >= BIG_AT.1 && x < BIG_AT.0 + BIG_PX + more && y < BIG_AT.1 + BIG_PX + more;
                    rgb.extend(if frame && in_box(0) { [90, 115, 70] } else if frame && in_box(4) { [252; 3] } else { blocks[y / 4 * 256 + x / 4] });
                }
                super::super::video::streamed(&GameFrame { width: 1024, height: 576, rgb }, 10.0)
            };
            assert!(read_signs(&picture(true)).map_open, "round {round}");
            assert!(!read_signs(&picture(false)).map_open, "round {round}");
        }
    }

    #[test]
    fn a_run_that_did_not_get_on_is_seen_in_the_picture() {
        let (mut stood, mut went) = (Vec::new(), Vec::new());
        for seed in 0..40 {
            let mut game = Battle::new(seed, BattleConfig { bots: 2, streamed: true, like: true, ..BattleConfig::default() });
            game.air = None;
            let (x, z) = (game.fighters[1 + seed as usize % 2].x, game.fighters[1 + seed as usize % 2].z);
            for f in 1..3 {
                game.fighters[f].alive = false;
            }
            let yaw = seed as f32 * 0.7;
            let put = |game: &mut Battle, by: f32, turned: f32| {
                let (x, z) = (x + yaw.sin() * by, z + yaw.cos() * by);
                let y = game.land.height(x, z);
                let me = &mut game.fighters[0];
                (me.x, me.y, me.z, me.yaw, me.armed, me.mag) = (x, y, z, yaw + turned, true, 30);
                Glance::at(&game.frame())
            };
            let turned = [0.0, 0.03, -0.05][seed as usize % 3];
            let before = put(&mut game, 0.0, 0.0);
            stood.push(before.differs(&put(&mut game, 0.0, turned), turned, game.focal()));
            went.push(before.differs(&put(&mut game, 3.0, turned), turned, game.focal()));
        }
        stood.sort_by(f32::total_cmp);
        went.sort_by(f32::total_cmp);
        println!("GLANCE stood {stood:.1?}\nGLANCE went {went:.1?}");
        let (seen, wrong) = (stood.iter().filter(|d| **d < SAME_PICTURE).count(), went.iter().filter(|d| **d < SAME_PICTURE).count());
        assert!(seen >= 34 && wrong <= 1, "{seen} of 40 that stood still are seen, {wrong} of 40 that went on are taken for it: stood {stood:.1?} went {went:.1?}");
    }

    #[test]
    fn it_sees_on_the_map_whether_it_stands_in_the_water() {
        let (mut wet, mut found, mut dry, mut wrong) = (0, 0, 0, 0);
        for seed in 0..8 {
            let mut game = Battle::new(seed, BattleConfig { bots: 1, ..BattleConfig::default() });
            game.map_open = true;
            let (frame, cell) = (game.frame(), game.config.size_m / GRID as f32);
            for (i, j) in (8..112).flat_map(|i| (8..112).map(move |j| (i, j))) {
                let at = (i as f32 * 2.0 + 0.5, j as f32 * 2.0 + 0.5);
                let said = Chart::default().in_water(&frame, at);
                if game.land.swims(at.0 * cell, at.1 * cell) {
                    (wet, found) = (wet + 1, found + u32::from(said));
                } else if (0..12).all(|k| { let way = k as f32 * TAU / 12.0; game.land.height((at.0 + 5.0 * way.sin()) * cell, (at.1 + 5.0 * way.cos()) * cell) > 0.6 }) {
                    (dry, wrong) = (dry + 1, wrong + u32::from(said));
                }
            }
        }
        assert!(wet > 100 && dry > 1000 && found * 10 >= wet * 8 && wrong * 50 <= dry, "{found} of {wet} places to swim, {wrong} of {dry} dry ones");
    }

    #[test]
    fn over_open_ground_it_goes_straight() {
        let open = |origin: (f32, f32)| Chart { walls: vec![false; GRID * GRID], bumps: vec![0; GRID * GRID], origin, ..Chart::default() };
        let way = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0).atan2(b.1 - a.1);
        // To the middle of a house, as every goal of the player is.
        for degrees in [5.0f32, 20.0, 33.0, 50.0, 71.0] {
            let mut chart = open((0.0, 0.0));
            let (from, turned) = ((20.5, 20.5), degrees.to_radians());
            let goal = (from.0 + 60.0 * turned.sin(), from.1 + 60.0 * turned.cos());
            for (dx, dy) in (0..9).map(|k| (k % 3, k / 3)) {
                chart.walls[(goal.1 as usize - 1 + dy) * GRID + goal.0 as usize - 1 + dx] = true;
            }
            assert!((way(from, chart.ahead(from, goal)) - turned).abs() < 0.05, "{degrees}: {:?}", chart.ahead(from, goal));
        }
        // From the very rim of what the chart knows.
        let (from, goal) = ((239.5, 140.5), (300.0, 20.0));
        assert_ne!(open((0.0, 0.0)).ahead(from, goal), from);
        // Beyond the tile that the chart knows.
        let (from, goal) = ((300.5, 310.5), (300.5 + 400.0, 310.5 + 150.0));
        let chart = open((240.0, 240.0));
        assert!((way(from, chart.ahead(from, goal)) - way(from, goal)).abs() < 0.05, "{:?}", chart.ahead(from, goal));
    }

    #[test]
    fn every_house_of_a_village_is_known_by_its_own_middle() {
        let (mut asked, mut found, mut said, mut yards) = (0, 0, 0, 0);
        for seed in 5300..5306 {
            let mut game = Battle::new(seed, BattleConfig { bots: 1, streamed: true, ..BattleConfig::official_close() });
            game.air = None;
            // In the middle of where most houses stand.
            let middle = |h: &super::super::rooms::House| ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
            let homes: Vec<_> = game.houses.iter().map(middle).collect();
            let far = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).hypot(a.1 - b.1);
            let at = *homes.iter().max_by_key(|a| homes.iter().filter(|b| far(**a, **b) < 60.0).count()).unwrap();
            game.set_down(at.0, at.1, 0.0);
            game.map_open = true;
            game.map_near = true;
            let frame = game.frame();
            let (a, b) = read_signs(&frame).tile.expect("a part of the map");
            let mut chart = Chart::at((a as f32 * GRID as f32 / 2.0, b as f32 * GRID as f32 / 2.0));
            chart.read(&frame);
            let cell = super::super::world::MAP_NEAR_M / GRID as f32;
            let known: Vec<_> = chart.houses.iter().map(|h| (h.0 * cell, h.1 * cell)).filter(|h| far(*h, at) < 200.0).collect();
            asked += homes.iter().filter(|h| far(**h, at) < 200.0).count();
            found += homes.iter().filter(|h| far(**h, at) < 200.0 && known.iter().any(|k| far(*k, **h) < 3.5)).count();
            said += known.len();
            yards += known.iter().filter(|k| !homes.iter().any(|h| far(**k, *h) < 4.5)).count();
        }
        println!("{found} of {asked} houses known by their middle; of {said} it speaks of {yards} are none");
        assert!(found * 100 > asked * 85 && yards * 100 < said * 12);
    }

    #[test]
    fn it_knows_where_it_stands_through_a_stream_among_houses_too() {
        let (mut off, mut ahead, mut unknown) = (Vec::new(), 0, 0);
        for seed in 5300..5304 {
            let mut game = Battle::new(seed, BattleConfig { bots: 1, streamed: true, ..BattleConfig::official_close() });
            game.air = None;
            for k in 0..16usize {
                let h = game.houses[k * 7 % game.houses.len()].clone();
                let (x, z) = if k % 2 == 0 { ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0) } else { (h.lo[0] - 1.0, h.lo[1] - 1.0) };
                let yaw = k as f32 * 1.7;
                game.set_down(x, z, yaw);
                (game.map_open, game.map_near) = (true, true);
                let frame = game.frame();
                let Some((a, b)) = read_signs(&frame).tile else { continue };
                let cell = super::super::world::MAP_NEAR_M / GRID as f32;
                let half = super::super::world::MAP_NEAR_M / 2.0;
                // It knew fifteen metres off, a few seconds ago.
                let about = ((x + 15.0 - a as f32 * half) / cell, (z - b as f32 * half) / cell, 40.0 / cell);
                let Some(p) = read_place_by(&frame, yaw, Some(about)) else { unknown += 1; continue };
                let (dx, dz) = (p.0 * cell + a as f32 * half - x, p.1 * cell + b as f32 * half - z);
                off.push(dx.hypot(dz));
                ahead += u32::from(dx * yaw.sin() + dz * yaw.cos() > 4.0);
            }
        }
        off.sort_by(f32::total_cmp);
        println!("off by {:.1} m in the middle, {:.1} m of ten the worst, {:.1} m at worst; {ahead} of {} too far ahead, {unknown} not known", off[off.len() / 2], off[off.len() * 9 / 10], off[off.len() - 1], off.len());
        assert!(off[off.len() / 2] < 2.5 && off[off.len() * 9 / 10] < 6.0 && off[off.len() - 1] < 12.0 && unknown < 4);
    }

    #[test]
    fn a_point_of_the_marks_colour_elsewhere_on_the_map_is_not_the_player() {
        // His mark, thin end ahead, and one point far off that a stream has coloured: behind him it was read as his place.
        let mark: Vec<(f32, f32)> = (0..12).map(|i| (100.0 + (i % 3) as f32 * 0.5, 80.0 + (i / 3) as f32 * 0.5)).collect();
        for heading in (0..12).map(|k| k as f32 * 0.52) {
            let alone = thick_end(&mark, heading).unwrap();
            for stray in [(20.0, 30.0), (200.0, 190.0), (30.0, 210.0), (180.0, 12.0)] {
                let with: Vec<_> = mark.iter().copied().chain([stray, (stray.0 + 0.5, stray.1)]).collect();
                assert_eq!(thick_end(&with, heading), Some(alone), "{stray:?} looking to {heading}");
            }
        }
        assert_eq!(thick_end(&[], 0.0), None);
    }

    #[test]
    fn a_zone_that_runs_off_the_map_is_read_from_its_arc() {
        // Middle and radius in cells, seen on a map that ends before the circle does.
        let (x, y, r) = (-60.0f32, 160.0f32, 150.0f32);
        let on = |p: &(f32, f32)| (0.0..GRID as f32).contains(&p.0) && (0.0..GRID as f32).contains(&p.1);
        let arc: Vec<(f32, f32)> = (0..2000).map(|i| i as f32 / 2000.0 * std::f32::consts::TAU).map(|a| (x + r * a.cos(), y + r * a.sin())).filter(on).collect();
        for clean in [true, false] {
            let (a, b, c) = ring_of(&arc, clean).unwrap();
            assert!((a - x).abs() < 2.0 && (b - y).abs() < 2.0 && (c - r).abs() < 2.0, "{clean}: {a} {b} {c}");
        }
        assert_eq!(ring_of(&[], true), None);
    }

    #[test]
    fn the_sign_for_a_thing_stands_only_where_the_key_takes_it() {
        let mut game = Battle::new(3, BattleConfig { bots: 1, ..Default::default() });
        let me = (game.fighters[0].x, game.fighters[0].y, game.fighters[0].z);
        game.loot.truncate(1);
        for (up, there) in [(0.0, true), (1.5, true), (2.8, false), (-2.8, false)] {
            (game.loot[0].x, game.loot[0].y, game.loot[0].z, game.loot[0].taken) = (me.0, me.1 + up, me.2, false);
            assert_eq!(read_signs(&game.frame()).can_pick, there, "{up} m above");
            assert_eq!(game.loot[0].in_reach_of(game.player()), there);
        }
    }

    #[test]
    fn every_act_of_the_walker_is_lawful_and_it_comes_into_the_zone() {
        let mut inside = 0;
        for seed in 0..10 {
            let mut game = Battle::new(seed, BattleConfig { bots: 1, ..BattleConfig::default() });
            game.fighters[1].armed = false;
            let mut walker = Walker::default();
            while game.step < 80 * 30 && !game.over() {
                let act = walker.decide(&game.frame());
                check_act(&act).unwrap();
                game.act(&act).unwrap();
            }
            inside += u32::from(game.next_zone.outside(game.player().x, game.player().z) == 0.0);
        }
        assert!(inside >= 8, "{inside} of 10");
    }
}
