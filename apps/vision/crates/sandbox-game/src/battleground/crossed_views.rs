//! The view from the ground and the view from the air, set beside each other.
//!
//! They cannot be matched point by point: one sees the front of a wall and the underside of leaves, the other roofs and tops, and hardly a point is in both;
//! a matcher would only find what is not there. What crosses are things and not points. Three are made of it: two lines of sight to somebody meet at one place
//! ([`where_they_meet`]), and then it is one man and his distance is known as neither view knows it; what stands about the player by his own depth lies on the
//! map of the drone at one place only, and that says where he is himself ([`lies_best`]), for his own reckoning strays; and the map says of everybody what
//! the ground does not show ([`regards`]): whether he can be seen from here, what he is behind and how far beside its edge.
//!
//! Nothing here knows the island. All limits are our own.

use super::cover_sense::Seen;
use super::map_from_above::{far, Above, Kind, What, CHEST, EYE, P};

/// A line of sight: from where, the way (one long), and by how much of a radian it may be wrong.
#[derive(Clone, Copy, Debug)]
pub struct Ray {
    pub from: [f32; 3],
    pub way: [f32; 3],
    pub wrong: f32,
}

impl Ray {
    pub fn along(from: [f32; 3], yaw: f32, up: f32, wrong: f32) -> Self {
        Ray { from, way: super::world::heading(yaw, up), wrong }
    }
}

/// Where two lines of sight meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Meeting {
    pub at: [f32; 3],
    /// How far from the first of the two, by how many metres the place may be wrong, and how far past each other they go.
    pub metres: f32,
    pub wrong: f32,
    pub gap: f32,
}

/// Lines that go the same way but for this say nothing of how far off anything is.
const ASLANT: f32 = 0.07;
const MAN_M: f32 = 0.6;

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn on(r: &Ray, t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| r.from[k] + r.way[k] * t)
}

/// The place at which both are nearest, if they pass so near to each other there that both may look at one man. None: they look nearly the same way, one of
/// them would have to look back, or they go too far past each other: those are two men, or one of the two is no man.
pub fn where_they_meet(a: &Ray, b: &Ray) -> Option<Meeting> {
    let (cos, w) = (dot(a.way, b.way), sub(b.from, a.from));
    let sin2 = 1.0 - cos * cos;
    if sin2 < ASLANT * ASLANT {
        return None;
    }
    let (p, q) = (dot(a.way, w), dot(b.way, w));
    let (t, u) = ((p - cos * q) / sin2, (cos * p - q) / sin2);
    if t < 1.0 || u < 1.0 {
        return None;
    }
    let (m, n) = (on(a, t), on(b, u));
    let gap = dot(sub(m, n), sub(m, n)).sqrt();
    let (ea, eb) = (a.wrong * t + 0.1, b.wrong * u + 0.1);
    if gap > MAN_M + 2.0 * (ea + eb) {
        return None;
    }
    // Who knows his own line better says more.
    let part = ea * ea / (ea * ea + eb * eb);
    let at = [0, 1, 2].map(|k| m[k] + (n[k] - m[k]) * part);
    // Along the one line the other may be off by its own error, the more the flatter they cross.
    let sin = sin2.sqrt();
    Some(Meeting { at, metres: t, wrong: (ea.hypot(eb) / sin).max(0.2), gap })
}

/// What the player's own depth says to stand about him, as places in his own reckoning: along its face, half a metre apart. `stem`: a narrow thing.
pub fn stands_about(seen: &Seen, at: P, yaw: f32) -> Vec<(P, bool)> {
    let (s, c) = yaw.sin_cos();
    let world = |p: P| [at[0] + c * p[0] + s * p[1], at[1] - s * p[0] + c * p[1]];
    let mut out = Vec::new();
    for u in seen.uprights.iter().filter(|u| u.stops && u.way().1 < 24.0 && u.high > 1.0) {
        let n = (u.wide() / 0.5).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            out.push((world([u.ends[0][0] + (u.ends[1][0] - u.ends[0][0]) * t, u.ends[0][1] + (u.ends[1][1] - u.ends[0][1]) * t]), u.wide() < 1.2));
        }
    }
    out
}

/// How far the player's own reckoning has to be moved to lie on the map.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Shift {
    pub by: P,
    /// How much of what he saw lies on something there, and how much would without the move, 0 to 1.
    pub fits: f32,
    pub before: f32,
}

/// Farther than this nobody strays between two looks.
const STRAYS_M: f32 = 6.0;
const STEP_M: f32 = 0.25;
/// How much has to be seen, how well it has to lie, and how much worse everywhere else. Much of what he sees is not on the map at all, so a low fit says little
/// against a place; few points and a second place nearly as good do. Set by five places, looked at on ten others (2027-01-01).
const ENOUGH_POINTS: usize = 10;
const FITS: f32 = 0.18;
const ELSEWHERE: f32 = 0.72;

/// The move by which what he saw lies best on what the drone has there, if that is plain: most of it fits, it fits better than where he believes to be, and
/// nowhere else as well. A row of trunks fits at every second trunk: then nothing is said.
pub fn lies_best(map: &Above, saw: &[(P, bool)], from: P) -> Option<Shift> {
    lies(map, saw, from).filter(|(s, other)| saw.len() >= ENOUGH_POINTS && s.fits > FITS && *other < s.fits * ELSEWHERE).map(|l| l.0)
}

/// The best move and how well the best one elsewhere fits, however little either says.
pub fn lies(map: &Above, saw: &[(P, bool)], from: P) -> Option<(Shift, f32)> {
    if saw.len() < 4 {
        return None;
    }
    // The faces of houses and rocks, and the stems.
    let mut faces: Vec<P> = Vec::new();
    let mut stems: Vec<P> = Vec::new();
    for t in map.things.iter().filter(|t| far(t.middle, from) < 34.0 + t.half[0]) {
        let across = [t.along[1], -t.along[0]];
        match t.kind {
            Kind::Tree => stems.push(t.middle),
            Kind::House | Kind::Rock => {
                let less = if t.kind == Kind::House { 0.35 } else { 0.0 };
                let (a, b) = ((t.half[0] - less).max(0.3), (t.half[1] - less).max(0.3));
                let n = (2.0 * a / 0.5) as i32 + 1;
                let m = (2.0 * b / 0.5) as i32 + 1;
                let of = |u: f32, v: f32| [t.middle[0] + t.along[0] * u + across[0] * v, t.middle[1] + t.along[1] * u + across[1] * v];
                for k in 0..=n {
                    let u = -a + 2.0 * a * k as f32 / n as f32;
                    faces.extend([of(u, b), of(u, -b)]);
                }
                for k in 0..=m {
                    let v = -b + 2.0 * b * k as f32 / m as f32;
                    faces.extend([of(a, v), of(-a, v)]);
                }
            }
            _ => {}
        }
    }
    if faces.len() + stems.len() < 2 {
        return None;
    }
    // Kept in squares, to be looked up quickly.
    const SIDE: f32 = 2.0;
    let key = |p: P| ((p[0] / SIDE).floor() as i32, (p[1] / SIDE).floor() as i32);
    let mut kept: std::collections::HashMap<(i32, i32), Vec<(P, bool)>> = Default::default();
    for (p, stem) in faces.iter().map(|p| (*p, false)).chain(stems.iter().map(|p| (*p, true))) {
        kept.entry(key(p)).or_default().push((p, stem));
    }
    let near = |p: P, stem: bool| {
        let (i, j) = key(p);
        (-1..=1).flat_map(|a| (-1..=1).map(move |b| (i + a, j + b))).filter_map(|k| kept.get(&k)).flatten().map(|(q, is)| {
            // Where its stem stands under a crown is a guess; and a stem is no wall.
            let wide = if *is { 0.9 } else { 0.45 };
            (-(far(p, *q) / wide).powi(2)).exp() * if *is != stem { 0.45 } else { 1.0 }
        }).fold(0.0f32, f32::max)
    };
    let fits = |by: P| {
        let (mut sum, mut n) = (0.0, 0.0f32);
        for (p, stem) in saw {
            let q = [p[0] + by[0], p[1] + by[1]];
            // Nothing solid stands between him and what he sees.
            let eye = [from[0] + by[0], from[1] + by[1]];
            let through = [0.35, 0.7].iter().any(|t| map.what_at([eye[0] + (q[0] - eye[0]) * t, eye[1] + (q[1] - eye[1]) * t]) == What::Hard);
            (sum, n) = (sum + near(q, *stem) - if through { 0.5 } else { 0.0 }, n + 1.0);
        }
        sum / n
    };
    let k = (STRAYS_M / STEP_M) as i32;
    let all: Vec<(f32, P)> = { use rayon::prelude::*; (-k..=k).into_par_iter().flat_map_iter(|a| (-k..=k).map(move |b| [a as f32 * STEP_M, b as f32 * STEP_M])).filter(|d| d[0].hypot(d[1]) <= STRAYS_M).map(|d| (fits(d) - 0.012 * d[0].hypot(d[1]), d)).collect() };
    let best = all.iter().max_by(|a, b| a.0.total_cmp(&b.0))?;
    let other = all.iter().filter(|o| far(o.1, best.1) > 1.5).map(|o| o.0).fold(0.0, f32::max);
    let before = fits([0.0; 2]);
    Some((Shift { by: best.1, fits: best.0, before }, other))
}

/// What the map says of somebody, for one who stands at `me`.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)]
pub struct Regard {
    pub metres: f32,
    /// What stands between the two; None: he can be seen from here.
    pub behind: Option<What>,
    /// So many metres to the right he would have to step to be seen; less than nothing: to the left.
    pub edge: Option<f32>,
    /// Where within fifteen metres he could be seen from.
    pub from: Option<P>,
    /// How far over me he stands.
    pub higher: f32,
    /// The part of the line between us that nobody has looked at.
    pub unknown: f32,
}

pub const ROUND_M: f32 = 15.0;

pub fn regards(map: &Above, me: P, him: P) -> Regard {
    let line = map.sees(me, him);
    let behind = line.by.map(|b| b.0);
    let ground = |p: P| map.ground_at(p).unwrap_or(0.0);
    Regard {
        metres: far(me, him),
        behind,
        edge: if behind.is_some() { map.beside_its_edge(me, him, 8.0) } else { Some(0.0) },
        from: if behind.is_some() { map.from_where(me, him, ROUND_M) } else { Some(me) },
        higher: ground(him) - ground(me),
        unknown: line.unknown,
    }
}

/// Whether a shot would only strike what stands between: by the map something hard does, and plainly so.
pub fn into_a_wall(map: &Above, me: P, him: P) -> bool {
    let of = |high: f32, to: f32| map.line([me[0], map.ground_at(me).unwrap_or(0.0) + high, me[1]], [him[0], map.ground_at(him).unwrap_or(0.0) + to, him[1]]).by;
    [(EYE, CHEST), (EYE, EYE)].iter().all(|(a, b)| of(*a, *b).is_some_and(|(what, _, over)| what == What::Hard && over > 0.4))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn towards(from: [f32; 3], to: [f32; 3], wrong: f32) -> Ray {
        let d = sub(to, from);
        let long = dot(d, d).sqrt();
        Ray { from, way: d.map(|v| v / long), wrong }
    }

    #[test]
    fn two_lines_to_one_man_say_how_far_he_is() {
        let him = [10.0, 1.2, 50.0];
        let m = where_they_meet(&towards([0.0, 1.6, 0.0], him, 0.01), &towards([30.0, 20.0, 30.0], him, 0.01)).unwrap();
        assert!((m.metres - 51.0).abs() < 0.3 && m.gap < 0.01 && m.wrong < 1.5, "{m:?}");
    }

    #[test]
    fn two_men_and_lines_nearly_alike_and_one_behind_say_nothing() {
        let me = [0.0, 1.6, 0.0];
        let a = towards(me, [0.0, 1.2, 50.0], 0.005);
        // Another man ten metres beside, seen from the side: the lines pass over each other.
        assert!(where_they_meet(&a, &towards([40.0, 25.0, 50.0], [10.0, 1.2, 50.0], 0.005)).is_none());
        assert!(where_they_meet(&a, &towards([0.0, 3.0, -10.0], [0.0, 1.2, 50.0], 0.005)).is_none(), "nearly the same way");
        assert!(where_they_meet(&a, &towards([20.0, 15.0, -40.0], [0.0, 1.2, -20.0], 0.005)).is_none(), "behind him");
    }

    #[test]
    fn what_he_saw_of_a_house_says_by_how_much_he_has_strayed() {
        let map = super::super::map_from_above::tests_house();
        // The near wall and the western one as he sees them, if he takes himself to be a metre and a half east and one south of where he is.
        let off = [1.5, -1.0];
        let mut saw: Vec<(P, bool)> = (0..14).map(|k| ([-3.6 + k as f32 * 0.5 + off[0], 17.4 + off[1]], false)).collect();
        saw.extend((0..9).map(|k| ([-3.6 + off[0], 17.4 + k as f32 * 0.5 + off[1]], false)));
        let s = lies_best(&map, &saw, [-8.0 + off[0], 5.0 + off[1]]).expect("a corner lies at one place only");
        assert!((s.by[0] + off[0]).hypot(s.by[1] + off[1]) < 0.6, "{s:?}");
    }

    #[test]
    fn nothing_seen_moves_nobody() {
        let map = super::super::map_from_above::tests_house();
        assert!(lies_best(&map, &[], [0.0; 2]).is_none());
        // One bare wall and nothing else lies as well a metre along itself.
        let wall: Vec<(P, bool)> = (0..5).map(|k| ([-1.0 + k as f32 * 0.5, 17.4], false)).collect();
        assert!(lies_best(&map, &wall, [0.0, 5.0]).is_none_or(|s| s.by[1].abs() < 0.6));
    }

    #[test]
    fn a_shot_at_one_behind_the_house_strikes_the_wall() {
        let map = super::super::map_from_above::tests_house();
        assert!(into_a_wall(&map, [0.0, 0.0], [0.0, 30.0]));
        assert!(!into_a_wall(&map, [0.0, 0.0], [0.0, 12.0]) && !into_a_wall(&map, [20.0, 0.0], [20.0, 30.0]));
        let r = regards(&map, [0.0, 0.0], [0.0, 30.0]);
        assert!(r.behind == Some(What::Hard) && r.from.is_some() && r.edge.is_some() && r.higher.abs() < 0.1, "{r:?}");
    }
}
