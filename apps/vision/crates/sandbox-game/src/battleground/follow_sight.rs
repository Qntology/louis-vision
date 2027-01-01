//! The drone that follows him sees what he sees, from behind and from higher up, and how far off it is. Here its depth is laid into his own picture, point by
//! point, and set beside what he knows by a step aside; and all of it is measured against the truth.
//!
//! Three things know how far anything is: his own two looks, the twin cameras of the drone, and two pictures of its weaving. Each says its own error, for
//! that is known from before; where two agree they are put together by it, and where they do not the worse one is thrown out, or both if neither is much
//! better. Where the drone is and how it looks, seen from him, comes from its own instruments and his beacon and is as wrong as those are (assumed: some
//! centimetres, and a third of a degree). What it sees behind his cover is hidden from him, and is no contradiction: it is kept apart.

use rayon::prelude::*;

use super::cover_sense::{reads_a_depth, two_looks, Moved, Seen, Stood, Upright, DEPTH_H as H, DEPTH_W as W};
use super::drone_depth::{by_twins, matched, ways_of, Depth};
use super::from_air::{self, picture, AirCam};
use super::world::Battle;
use super::{real, StepInput, STEPS_PER_S};
use crate::render::GameFrame;

/// By how much the drone may be wrong about where it is beside him, metres to each side, and how it looks, in radians; and about a move of its own.
const BESIDE_M: f32 = 0.05;
const TURNED: f32 = 0.006;
const MOVED_M: f32 = 0.01;
/// Two that differ by more than so many times their errors do not speak of one thing.
const APART: f32 = 3.0;
/// His own two looks: how far beside a shift of theirs is in the middle, in points, and that the step was not as long as he thinks.
const OWN_PX: f32 = 0.35;
const OWN_STEP: f32 = 0.06;

/// Its camera, if it follows him.
pub fn its_camera(game: &Battle) -> Option<AirCam> {
    let d = game.follower()?;
    let (yaw, tilt) = d.gaze();
    Some(AirCam { at: d.at, yaw, tilt, focal: 512.0, tube: if d.camera > 0 && game.config.dark > 0.5 { d.camera } else { 0 } })
}

/// How his own picture, made straight, looks at the world.
fn his_camera(game: &Battle) -> AirCam {
    let at = game.worn_camera().map_or_else(|| game.camera(), |p| p.at);
    AirCam { at, yaw: game.player().yaw, tilt: 0.0, focal: 512.0, tube: 0 }
}

struct Dice(u64, i32);
impl Dice {
    fn bell(&mut self, much: f32) -> f32 {
        let mut one = || { self.1 += 1; sandbox_world::rng::hash2(self.0, self.1, 7) as u32 as f32 / u32::MAX as f32 - 0.5 };
        // Three together have a spread of a half.
        (one() + one() + one()) * 2.0 * much
    }
    fn beside(&mut self, cam: &AirCam, metres: f32, turned: f32) -> AirCam {
        AirCam { at: cam.at.map(|v| v + self.bell(metres)), yaw: cam.yaw + self.bell(turned), tilt: cam.tilt + self.bell(turned), ..*cam }
    }
}

/// What the twins know puts a pair of the weaving right. A hundredth of a radian's tenth between its two looks shifts everything by a quarter of a point, and a
/// centimetre more or less between them makes everything nearer or farther by a fortieth: both are the same for all points, and the twins have neither. So the
/// shifts of the one are laid on those of the other by a straight line, drawn through thousands of points, and what does not lie near it is not asked.
pub fn set_right(pair: &mut Depth, twins: &Depth) {
    let shift = |z: f32| 1.0 / z;
    let mut points: Vec<(f32, f32)> = (0..W * H).filter(|i| pair.ahead[*i].is_finite() && twins.ahead[*i].is_finite() && twins.ahead[*i] < 30.0).step_by(5).map(|i| (shift(pair.ahead[i]), shift(twins.ahead[i]))).collect();
    if points.len() < 400 {
        return;
    }
    let (mut a, mut b) = (0.0f32, 1.0f32);
    for round in 0..6 {
        if round > 0 {
            let mut off: Vec<f32> = points.iter().map(|p| (p.1 - a - b * p.0).abs()).collect();
            off.sort_by(f32::total_cmp);
            let most = off[off.len() * 7 / 10].max(1e-4);
            points.retain(|p| (p.1 - a - b * p.0).abs() <= most * 1.5);
        }
        let n = points.len() as f32;
        let (x, y) = points.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
        let (xx, xy) = points.iter().fold((0.0, 0.0), |s, p| (s.0 + (p.0 - x).powi(2), s.1 + (p.0 - x) * (p.1 - y)));
        // With everything at one distance only the offset can be told.
        b = if xx / n > 1e-4 { (xy / xx).clamp(0.9, 1.1) } else { 1.0 };
        a = y - b * x;
    }
    pair.ahead.iter_mut().for_each(|z| { let s = a + b / *z; *z = if s > 1.0 / 150.0 { 1.0 / s } else { f32::NAN } });
}

/// A depth in his picture: metres straight ahead, and by how much they may be wrong.
pub type Known = Vec<Option<(f32, f32)>>;

/// The depth of the drone as he would see it, its nearest point in each of his. `beside`: how well it is known where it is.
pub fn into_his_picture(d: &Depth, him: &AirCam, beside: f32) -> Known {
    let (w, f) = (ways_of(him), him.focal / 2.0);
    let mut out: Known = vec![None; W * H];
    for y in 0..H {
        for x in 0..W {
            let Some(p) = d.place(x, y) else { continue };
            let v = [0, 1, 2].map(|k| p[k] - him.at[k]);
            let [a, b, z] = w.map(|w| w[0] * v[0] + w[1] * v[1] + w[2] * v[2]);
            if z < 0.4 {
                continue;
            }
            let far = d.ahead[y * W + x];
            let wrong = d.wrong_at(far).hypot(beside).hypot(TURNED * far);
            // What is nearer to him than to the drone is larger in his picture, and its points lie apart there.
            let r = ((far / z * 0.5 + 0.2).ceil() as i32 - 1).clamp(0, 4);
            let (px, py) = ((W as f32 / 2.0 + a / z * f - 0.5).round() as i32, (H as f32 / 2.0 - b / z * f - 0.5).round() as i32);
            for (i, j) in (-r..=r).flat_map(|j| (-r..=r).map(move |i| (px + i, py + j))) {
                if i >= 0 && j >= 0 && i < W as i32 && j < H as i32 {
                    let k = &mut out[j as usize * W + i as usize];
                    if k.is_none_or(|k| z < k.0) {
                        *k = Some((z, wrong));
                    }
                }
            }
        }
    }
    // Between points that lie together something goes on.
    let filled: Known = (0..W * H).into_par_iter().map(|i| {
        let (x, y) = (i % W, i / W);
        if out[i].is_some() || x == 0 || y == 0 || x == W - 1 || y == H - 1 {
            return out[i];
        }
        let about: Vec<(f32, f32)> = [i - 1, i + 1, i - W, i + W, i - W - 1, i - W + 1, i + W - 1, i + W + 1].iter().filter_map(|k| out[*k]).collect();
        let (lo, hi) = about.iter().fold((f32::INFINITY, 0.0f32), |r, k| (r.0.min(k.0), r.1.max(k.0)));
        let n = about.len() as f32;
        (n > 2.5 && hi < lo * 1.15 + 0.1).then(|| (about.iter().map(|k| k.0).sum::<f32>() / n, about.iter().map(|k| k.1).sum::<f32>() / n))
    }).collect();
    filled
}

/// His own, with the error that two looks a step apart have.
pub fn his_own(seen: &Seen, step: f32) -> Known {
    seen.depth.iter().map(|z| Some(*z).filter(|z| z.is_finite()).map(|z| (z, (z * z * OWN_PX / (256.0 * step.abs().max(0.2))).hypot(OWN_STEP * z)))).collect()
}

/// Several put together, point by point.
pub fn together(all: &[&Known]) -> Known {
    (0..W * H).into_par_iter().map(|i| {
        let mut said: Vec<(f32, f32)> = all.iter().filter_map(|k| k[i]).collect();
        said.sort_by(|a, b| a.1.total_cmp(&b.1));
        let best = *said.first()?;
        let agree = |s: &(f32, f32)| (s.0 - best.0).abs() < APART * s.1.hypot(best.1);
        // What lies much nearer than the best one says, by one nearly as good: nobody knows.
        if said[1..].iter().any(|s| !agree(s) && s.0 < best.0 && s.1 < 2.0 * best.1) {
            return None;
        }
        let (sum, n) = said.iter().filter(|s| agree(s)).fold((0.0, 0.0), |(a, n), s| { let w = 1.0 / (s.1 * s.1); (a + s.0 * w, n + w) });
        Some((sum / n, (1.0f32 / n).sqrt()))
    }).collect()
}

pub fn plain(k: &Known) -> Vec<f32> {
    k.iter().map(|k| k.map_or(f32::NAN, |k| k.0)).collect()
}

/// What one moment of a glance shows: its picture and where it was, beside his feet as its instruments and his beacon have it; of the second moment also the
/// picture of its other camera.
#[derive(Clone, Debug)]
pub struct Shown {
    /// As its own instruments have it, which know a small move well; and the same beside him, which is known less well.
    cam: AirCam,
    believes: AirCam,
    picture: GameFrame,
    other: Option<GameFrame>,
}

/// The pictures of the drone that follows him, if they are on his screen now.
pub fn glances(game: &Battle, both: bool) -> Option<Shown> {
    // And he has to have eyes for his screen just now.
    game.sees_from_above().filter(|_| game.sees_his_screen())?;
    let cam = its_camera(game)?;
    let me = game.player();
    let mut rolls = Dice(game.seed ^ game.step.wrapping_mul(0x9e37_79b9_7f4a_7c15), 0);
    let picture = picture(game, &cam);
    let other = both.then(|| from_air::picture(game, &super::drone_depth::twins(&cam)[1]));
    // From his feet, his own way being ahead: his compass and its are as good as one.
    let beside = AirCam { at: [cam.at[0] - me.x, cam.at[1] - me.y, cam.at[2] - me.z], yaw: cam.yaw - me.yaw, ..cam };
    let (s, c) = me.yaw.sin_cos();
    let at = [beside.at[0] * c - beside.at[2] * s, beside.at[1], beside.at[0] * s + beside.at[2] * c];
    let cam = rolls.beside(&AirCam { at, ..beside }, MOVED_M, 0.001);
    Some(Shown { cam, believes: rolls.beside(&cam, BESIDE_M, TURNED), picture, other })
}

/// What a whole glance says of how far everything is, and the picture that is of.
pub struct Glanced<'a> {
    last: &'a Shown,
    depths: Vec<Depth>,
}

pub fn of_a_glance(shown: &[Shown]) -> Option<Glanced<'_>> {
    let last = shown.iter().rev().find(|s| s.other.is_some())?;
    let twins = matched(&last.picture, last.other.as_ref()?, &last.cam, &super::drone_depth::twins(&last.cam)[1], false)?;
    let pair = shown.iter().filter(|s| s.other.is_none()).find_map(|s| {
        let base = [0, 1, 2].map(|k| s.cam.at[k] - last.cam.at[k]).iter().map(|v| v * v).sum::<f32>().sqrt();
        (base > 0.25).then(|| matched(&last.picture, &s.picture, &last.cam, &s.cam, true)).flatten()
    });
    let pair = pair.map(|mut p| { set_right(&mut p, &twins); p });
    let depths = std::iter::once(twins).chain(pair).map(|d| without_him(&Depth { cam: last.believes, ..d })).collect();
    Some(Glanced { last, depths })
}

/// The same as he would see it if he stood so and looked so far to the right of where he does: how far everything is, and a picture of it in the colours the
/// drone has.
pub fn his_view(all: &Glanced, stance: usize, right: f32) -> (Vec<f32>, GameFrame) {
    let last = all.last;
    let him = AirCam { at: [right.sin() * super::bodycam::BEFORE, super::bodycam::HIGH[stance.min(2)], right.cos() * super::bodycam::BEFORE], yaw: right, tilt: 0.0, focal: 512.0, tube: 0 };
    let known: Vec<Known> = all.depths.iter().map(|d| into_his_picture(d, &him, BESIDE_M)).collect();
    let depth = plain(&together(&known.iter().collect::<Vec<_>>()));
    // The colours: every point asks the picture of the drone where it lies there.
    let to_him = ways_of(&him);
    let mut frame = GameFrame { width: super::FRAME_W, height: super::FRAME_H, rgb: vec![0; 2 * W * 2 * H * 3] };
    let colours: Vec<[u8; 3]> = (0..W * H).into_par_iter().map(|i| {
        let z = depth[i];
        if !z.is_finite() {
            return [0; 3];
        }
        let (a, b) = (((i % W) as f32 + 0.5 - W as f32 / 2.0) / 256.0 * z, (H as f32 / 2.0 - (i / W) as f32 - 0.5) / 256.0 * z);
        let p = [0, 1, 2].map(|k| him.at[k] + to_him[2][k] * z + to_him[0][k] * a + to_him[1][k] * b);
        match from_air::point_of(&last.believes, p) {
            Some((x, y, _)) if x >= 0.0 && y >= 0.0 && x < 2.0 * W as f32 && y < 2.0 * H as f32 => last.picture.pixel(x as u32, y as u32),
            _ => [0; 3],
        }
    }).collect();
    let mut was = [96u8, 100, 84];
    for i in 0..W * H {
        // Where nothing is known it goes on as beside it.
        if colours[i] != [0; 3] { was = colours[i] }
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let at = ((i / W * 2 + dy) * 2 * W + i % W * 2 + dx) * 3;
            frame.rgb[at..at + 3].copy_from_slice(&was);
        }
    }
    (depth, frame)
}

/// He stands in its picture himself, and is nothing that stands before him.
fn without_him(d: &Depth) -> Depth {
    let mut d = d.clone();
    for y in 0..H {
        for x in 0..W {
            if d.place(x, y).is_some_and(|p| p[0].hypot(p[2]) < 0.75 && p[1] > 0.05) {
                d.ahead[y * W + x] = f32::NAN;
            }
        }
    }
    d
}

/// What he does meanwhile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Does {
    Stands,
    Walks,
    Runs,
}

/// All that is known of one moment, in his picture; `truth` the same way.
pub struct Moment {
    pub truth: Vec<f32>,
    pub own: Option<Known>,
    pub twins: Known,
    pub weave: Option<Known>,
    pub fused: Known,
    pub frame: GameFrame,
    pub stood: Stood,
    /// The part of the ground in the shadow of what is before him that the drone has seen, up to ten metres behind it; and how high that is.
    pub behind: Option<(f32, f32)>,
}

/// A place for it by the rules of the field: right behind something that stops rounds, or where something stands about. The drone is up. None: no such place.
pub fn sets(seed: u64, cover: bool, dark: f32) -> Option<Battle> {
    use super::cover_drills::{place, set_at_cover, Begins};
    let config = super::BattleConfig { dark, like: false, bots: 1, ..super::BattleConfig::field() };
    let mut b = if cover { set_at_cover(seed, config, super::Level::High, Begins { beside: 0.0, told: false, after_s: 0.0 }).ok()?.0 } else { place(seed, config) };
    (b.config.like, b.goes_on, b.third) = (true, true, false);
    if cover {
        // A little before the spot, as he comes to it: right at it he sees no more than a piece of it.
        let (f, back) = (b.player().clone(), 0.8 + 0.7 * (seed % 4) as f32);
        let p = (f.x - f.yaw.sin() * back, f.z - f.yaw.cos() * back);
        if !b.free(p.0, p.1) || !b.straight(p, (f.x, f.z)) {
            return None;
        }
        b.stand(0, p, 0);
        b.fighters[0].yaw = f.yaw;
        b.fighters[0].stays_put();
    }
    b.fighters[1].lets_him_stand();
    (b.fighters[0].kit.pack.drone, b.fighters[0].kit.pack.left) = (1, super::drone::LASTS);
    b.act_unseen(&[StepInput::hold(&[super::drone_follow::KEY], 1), StepInput::wait(90)]).ok()?;
    b.follower().map(|_| ())?;
    Some(b)
}

/// The drone is up behind him already. He does something for a second, and the drone weaves; then all is asked.
pub fn moment(b: &mut Battle, does: Does, dice: u64) -> Option<Moment> {
    let keys: &[&str] = match does { Does::Stands => &[], Does::Walks => &["w", "LeftControl"], Does::Runs => &["w"] };
    let mut rolls = Dice(dice, 0);
    // For finding out which error does what: EXACT=beside,move has none of these.
    let exact = std::env::var("EXACT").unwrap_or_default();
    let much = |name: &str, v: f32| if exact.contains(name) { 0.0 } else { v };
    // From one end of its weaving to the other.
    const ENDS: u64 = STEPS_PER_S as u64;
    while b.step % (2 * ENDS) != 15 {
        b.act_unseen(&[StepInput::hold(keys, 1)]).ok()?;
    }
    let mut looks: Vec<(AirCam, GameFrame)> = vec![];
    let keep = |b: &Battle, looks: &mut Vec<(AirCam, GameFrame)>| { if let Some(c) = its_camera(b) { looks.push((c, picture(b, &c))) } };
    keep(b, &mut looks);
    const ASIDE: u32 = 4;
    // One more on the way: who walks is ahead of the first by more than it weaves.
    b.act_unseen(&[StepInput::hold(keys, 18)]).ok()?;
    keep(b, &mut looks);
    b.act_unseen(&[StepInput::hold(keys, ENDS as u32 - 18 - ASIDE)]).ok()?;
    let own = if does == Does::Stands {
        let before = super::cover_drills::looks_at(b);
        b.act_unseen(&[StepInput::hold(&["d"], ASIDE)]).ok()?;
        Some(before)
    } else {
        b.act_unseen(&[StepInput::hold(keys, ASIDE)]).ok()?;
        None
    };
    let frame = super::cover_drills::looks_at(b);
    let (him, stood) = (his_camera(b), super::cover_drills::stood(b));
    let step = real::SPEED[b.player().stance] * ASIDE as f32 / STEPS_PER_S as f32;
    let own = own.and_then(|before| two_looks(&before, &frame, Moved::Aside(step), &stood).ok()).map(|s| his_own(&s, step));
    let cam = its_camera(b)?;
    let now = picture(b, &cam);
    // Where it believes to be beside him.
    let believes = rolls.beside(&cam, much("beside", BESIDE_M), much("beside", TURNED));
    let as_it_believes = |mut d: Depth| { d.cam = believes; d };
    let twins = by_twins(b, &cam, Some(&now)).map(as_it_believes)?;
    let pair = looks.iter().filter_map(|(c, f)| {
        let d = [0, 1, 2].map(|k| c.at[k] - cam.at[k]);
        let base = d.iter().map(|v| v * v).sum::<f32>().sqrt();
        let ahead = ways_of(&cam)[2];
        let along = (d[0] * ahead[0] + d[1] * ahead[1] + d[2] * ahead[2]).abs();
        (base > 0.3 && along < 0.7 * base).then_some((base * (1.0 - along / base), c, f))
    }).max_by(|a, b| a.0.total_cmp(&b.0));
    let weave = pair.and_then(|(_, c, f)| matched(&now, f, &cam, &rolls.beside(c, much("move", MOVED_M), much("move", 0.001)), true));
    let weave = weave.map(|mut w| { if !exact.contains("as it is") { set_right(&mut w, &twins) } w }).map(as_it_believes);
    if std::env::var_os("SAY").is_some() {
        println!("  {does:?}: pairs {:?}", looks.iter().map(|(c, _)| { let d = [0, 1, 2].map(|k| c.at[k] - cam.at[k]); (ways_of(&cam).map(|w| w[0] * d[0] + w[1] * d[1] + w[2] * d[2]), c.yaw - cam.yaw, c.tilt - cam.tilt) }).collect::<Vec<_>>());
    }
    let truth: Vec<f32> = { let t = from_air::metres_to_all(b, &him); let d = Depth { cam: him, base: 1.0, ahead: Vec::new(), flown: false }; (0..W * H).map(|i| t[i] * d.along((i % W) as f32, (i / W) as f32)).collect() };
    let behind = sees_behind(b, &him, &truth, &stood, &frame, [Some(&twins), weave.as_ref()].into_iter().flatten());
    let (twins, weave) = (into_his_picture(&twins, &him, BESIDE_M), weave.map(|w| into_his_picture(&w, &him, BESIDE_M)));
    let fused = together(&[own.as_ref(), Some(&twins), weave.as_ref()].into_iter().flatten().collect::<Vec<_>>());
    Some(Moment { truth, own, twins, weave, fused, frame, stood, behind })
}

/// What stands right before him by a depth: the nearest thing that stops rounds, not far beside the middle.
pub fn before_him(depth: &[f32], m: &Moment) -> Option<Upright> {
    let seen = reads_a_depth(depth.to_vec(), &m.frame, &m.stood)?;
    seen.uprights.iter().filter(|u| u.high > 0.7 && u.way().1 < 6.0 && u.ends[0][0] < 0.8 && u.ends[1][0] > -0.8).min_by(|a, b| a.way().1.total_cmp(&b.way().1)).copied()
}

fn sees_behind<'a>(b: &Battle, him: &AirCam, truth: &[f32], stood: &Stood, frame: &GameFrame, all: impl Iterator<Item = &'a Depth>) -> Option<(f32, f32)> {
    let seen = reads_a_depth(truth.to_vec(), frame, stood)?;
    let u = seen.uprights.iter().filter(|u| u.way().1 < 6.0 && u.ends[0][0] < 0.8 && u.ends[1][0] > -0.8).min_by(|a, b| a.way().1.total_cmp(&b.way().1))?;
    let (way, far) = u.way();
    let half = (u.wide() / 2.0 / far).atan().min(0.5);
    let (s, c) = him.yaw.sin_cos();
    let mut cells = std::collections::HashSet::new();
    for d in all {
        for (x, y) in (0..H).step_by(2).flat_map(|y| (0..W).step_by(2).map(move |x| (x, y))) {
            if let Some(p) = d.place(x, y) {
                let (dx, dz) = (p[0] - him.at[0], p[2] - him.at[2]);
                cells.insert((((dx * c - dz * s) * 2.0).floor() as i32, ((dx * s + dz * c) * 2.0).floor() as i32));
            }
        }
    }
    let (mut n, mut known) = (0, 0);
    for (i, j) in (-20..20).flat_map(|i| (0..40).map(move |j| (i, j))) {
        let (x, z) = ((i as f32 + 0.5) / 2.0, (j as f32 + 0.5) / 2.0);
        let (a, r) = (x.atan2(z), x.hypot(z));
        if (a - way).abs() > half || r < far + 1.0 || r > far + 10.0 {
            continue;
        }
        let p = [him.at[0] + x * c + z * s, him.at[2] - x * s + z * c];
        // Only what he himself cannot see: the ground there.
        let to = [p[0], b.land.height(p[0], p[1]) + 0.3, p[1]];
        if b.blocked(him.at, to) {
            n += 1;
            known += i32::from(cells.contains(&(i, j)));
        }
    }
    (n > 4).then(|| (known as f32 / n as f32, u.high))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(z: f32, wrong: f32) -> Known {
        vec![Some((z, wrong)); W * H]
    }

    #[test]
    fn what_agrees_is_put_together_by_its_errors_and_what_does_not_is_left_out() {
        let of = |all: &[&Known]| together(all)[0];
        let (z, wrong) = of(&[&flat(10.0, 1.0), &flat(10.6, 0.5)]).unwrap();
        assert!((z - 10.48).abs() < 0.01 && wrong < 0.5);
        assert_eq!(of(&[&flat(10.0, 0.1), &flat(20.0, 1.0)]).unwrap().0, 10.0, "a worse one far behind it");
        assert!(of(&[&flat(10.0, 0.1), &flat(6.0, 0.15)]).is_none(), "two as good that do not agree");
        let none: Known = vec![None; W * H];
        assert!(of(&[&none]).is_none() && of(&[&none, &flat(4.0, 0.1)]).is_some());
    }

    #[test]
    fn a_pair_that_is_turned_a_little_and_too_long_is_put_right_by_the_twins() {
        let cam = AirCam { at: [0.0; 3], yaw: 0.0, tilt: 0.0, focal: 512.0, tube: 0 };
        let truly: Vec<f32> = (0..W * H).map(|i| 2.0 + (i % W) as f32 * 0.05).collect();
        let twins = Depth { cam, base: 0.28, ahead: truly.iter().enumerate().map(|(i, z)| 1.0 / (1.0 / z + if i % 2 == 0 { 0.002 } else { -0.002 })).collect(), flown: false };
        let mut pair = Depth { cam, base: 0.8, ahead: truly.iter().map(|z| 1.0 / (1.03 / z + 0.004)).collect(), flown: true };
        // One in eleven is quite wrong.
        pair.ahead.iter_mut().step_by(11).for_each(|z| *z *= 0.5);
        set_right(&mut pair, &twins);
        let mut off: Vec<f32> = pair.ahead.iter().zip(&truly).map(|(z, t)| (z - t).abs() / t).collect();
        off.sort_by(f32::total_cmp);
        assert!(off[off.len() / 2] < 0.01, "{}", off[off.len() / 2]);
    }

    /// From one place right beside a rock, by all rules, with nothing but the two moments of a glance: he has it before him as the truth has it.
    #[test]
    fn a_glance_shows_him_what_stands_before_him() {
        let (mut asked, mut found) = (0, 0);
        for seed in 981_401..981_411 {
            let Some(mut b) = sets(seed, true, 0.0) else { continue };
            let him = his_camera(&b);
            let t = from_air::metres_to_all(&b, &him);
            let d = Depth { cam: him, base: 1.0, ahead: Vec::new(), flown: false };
            let truth: Vec<f32> = (0..W * H).map(|i| t[i] * d.along((i % W) as f32, (i / W) as f32)).collect();
            let stood = super::super::cover_drills::stood(&b);
            let near = |depth: Vec<f32>, f: &GameFrame| reads_a_depth(depth, f, &stood).and_then(|s| s.uprights.iter().filter(|u| u.high > 0.7 && u.way().1 < 4.0 && u.ends[0][0] < 0.8 && u.ends[1][0] > -0.8).min_by(|a, b| a.way().1.total_cmp(&b.way().1)).copied());
            let Some(there) = near(truth, &super::super::cover_drills::looks_at(&b)) else { continue };
            b.act_unseen(&[StepInput::hold(&[super::super::drone_follow::SHOWS], 1)]).unwrap();
            let mut shown = vec![glances(&b, false).unwrap()];
            b.act_unseen(&[StepInput::wait(9)]).unwrap();
            shown.push(glances(&b, true).unwrap());
            let (depth, frame) = his_view(&of_a_glance(&shown).unwrap(), 0, 0.0);
            asked += 1;
            found += usize::from(near(depth, &frame).is_some_and(|u| (u.way().1 - there.way().1).abs() < 0.35 && (u.high - there.high).abs() < 0.45));
        }
        assert!(asked >= 6 && found * 4 >= asked * 3, "{found} of {asked}");
    }

    #[test]
    fn a_depth_from_behind_him_lies_where_it_belongs_in_his_picture() {
        let drone = AirCam { at: [1.0, 2.5, -4.0], yaw: 0.0, tilt: 0.0, focal: 512.0, tube: 0 };
        let him = AirCam { at: [0.0, 1.35, 0.0], yaw: 0.0, tilt: 0.0, focal: 512.0, tube: 0 };
        // A wall six metres before him.
        let d = Depth { cam: drone, base: 0.8, ahead: vec![10.0; W * H], flown: true };
        let k = into_his_picture(&d, &him, 0.05);
        let (z, _) = k[H / 2 * W + W / 2].unwrap();
        assert!((z - 6.0).abs() < 0.01);
        let filled = k.iter().filter(|k| k.is_some()).count() as f32 / k.len() as f32;
        assert!(filled > 0.95, "{filled}");
    }
}
