//! What a player makes of a picture and of a second of sound, apart from how it plays: so that every sense can be
//! counted by itself, and can be exchanged for the truth to learn how much of the score it holds.

use super::hearing::{Noise, NoiseKind};
use super::sound::{Heard, SoundKind};
use super::view::{focal, under_map, under_signs, FRAME_H, FRAME_W};
use super::world::{turn_between, Battle};
use crate::render::GameFrame;

/// People and things farther than this are not asked for.
pub const PEOPLE_M: f32 = 100.0;
pub const THINGS_M: f32 = 25.0;
/// So far apart a sense and the truth still mean the same place.
pub const SAME_PLACE: f32 = 0.045;
pub const SAME_SIDE: f32 = 0.5;
/// Shots farther than this concern somebody else.
pub const SHOTS_M: f32 = 150.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SightKind {
    Person,
    Thing,
}

/// Something in the picture: how far to the right and how far up the player would have to turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sight {
    pub kind: SightKind,
    pub right: f32,
    pub up: f32,
}

/// Directions across the picture in which it is asked how far one can walk.
pub const WAYS: usize = 32;
/// Farther than this is far enough.
pub const WAY_M: f32 = 10.0;

/// How far to the right the middle of a way lies.
pub fn way_at(i: usize) -> f32 {
    way_by(i, focal())
}

/// The same in a picture of another width of view.
pub fn way_by(i: usize, focal: f32) -> f32 {
    (((i as f32 + 0.5) / WAYS as f32 - 0.5) * FRAME_W as f32 / focal).atan()
}

/// What one look at the picture gave.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Look {
    pub sights: Vec<Sight>,
    /// Metres one can walk in each of the [`WAYS`]; empty when not sensed.
    pub ways: Vec<f32>,
    /// Places where there may be somebody: too little to shoot at, too much to pass over.
    pub maybe: Vec<Sight>,
}

/// How the pictures of a match are drawn. An eye finds little in pictures of another kind than it was taught on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Drawn {
    #[default]
    Flat,
    /// With `close`.
    Close,
    /// With `close` and `graded`: with the shadows and colours of real play.
    Graded,
}

pub trait Senses {
    fn name(&self) -> &str;
    /// How the pictures that come now are drawn: some look at each kind with another eye.
    fn painted(&mut self, _drawn: Drawn) {}
    fn look_at_picture(&mut self, frame: &GameFrame) -> Look;
    /// The same of the picture of a drone he flies, straightened (bodycam_eyes.rs): how far right and up of the middle of that picture, as if its camera looked
    /// level. Nothing until an eye is taught for it; the eye for what the chest sees is not asked instead, for it has never seen anybody from above.
    fn look_from_above(&mut self, _frame: &GameFrame) -> Look {
        Look::default()
    }
    /// `audio`: at most a second, left and right in turn, heard with a still head.
    fn listen_to_piece(&mut self, audio: &[i16]) -> Vec<Noise>;
}

/// Neither sees people and things nor hears.
pub struct Numb;

impl Senses for Numb {
    fn name(&self) -> &str {
        "none"
    }
    fn look_at_picture(&mut self, _: &GameFrame) -> Look {
        Look::default()
    }
    fn listen_to_piece(&mut self, _: &[i16]) -> Vec<Noise> {
        Vec::new()
    }
}

/// The turn that brings a pixel to the middle of the picture.
pub fn turn_to_pixel(x: f32, y: f32, pitch: f32) -> (f32, f32) {
    turn_by(x, y, pitch, focal())
}

/// The same in a picture of another width of view.
pub fn turn_by(x: f32, y: f32, pitch: f32, focal: f32) -> (f32, f32) {
    let (a, b) = ((x - FRAME_W as f32 / 2.0) / focal, (FRAME_H as f32 / 2.0 - y) / focal + pitch.tan());
    (a.atan(), (b / (1.0 + a * a).sqrt()).atan() - pitch)
}

/// How far to the right and up of where he aims a point of the picture lies, whatever took the picture.
pub fn turn_to(game: &Battle, x: f32, y: f32) -> (f32, f32) {
    match game.worn_camera() {
        Some(pose) => pose.turn_to(x, y, game.looks(), game.looks_up()),
        None => turn_by(x, y, game.looks_up(), game.focal()),
    }
}

/// From where the picture is taken: the camera on his chest, if it is that.
fn seen_from(game: &Battle) -> [f32; 3] {
    game.worn_camera().map_or_else(|| game.camera(), |pose| pose.at)
}

/// Where in the picture a place is, and how far; none when it is outside.
pub fn pixel_of(game: &Battle, at: [f32; 3]) -> Option<(f32, f32, f32)> {
    if let Some(hung) = super::from_air::Hung::of(game) {
        return hung.point_of(at);
    }
    if let Some(cam) = super::from_air::AirCam::of(game) {
        return super::from_air::point_of(&cam, at).filter(|p| (0.0..FRAME_W as f32).contains(&p.0) && (0.0..FRAME_H as f32).contains(&p.1));
    }
    if let Some(pose) = game.worn_camera() {
        return pose.pixel_of(at).filter(|p| p.2 >= 0.3);
    }
    let eye = game.camera();
    let (dx, dz) = (at[0] - eye[0], at[2] - eye[2]);
    let (far, off) = (dx.hypot(dz), turn_between(game.looks(), dx.atan2(dz)));
    let focal = game.focal();
    if off.abs() > if game.config.official_screen { 0.78 } else { 0.69 } || far < 0.3 {
        return None;
    }
    let depth = far * off.cos();
    let x = FRAME_W as f32 / 2.0 + focal * off.tan();
    let y = FRAME_H as f32 / 2.0 + focal * game.looks_up().tan() - focal * (at[1] - eye[1]) / depth;
    ((0.0..FRAME_W as f32).contains(&x) && (0.0..FRAME_H as f32).contains(&y)).then_some((x, y, far))
}

/// Truth, for teaching and scoring: who and what is in the picture and not hidden.
pub fn in_picture(game: &Battle) -> Vec<(SightKind, f32, f32, f32)> {
    let eye = seen_from(game);
    let mut there: Vec<(SightKind, f32, f32, f32)> = people_shown(game).into_iter().map(|p| (SightKind::Person, p.x, p.y, p.metres)).collect();
    let things = game.loot.iter().filter(|l| !l.taken).map(|l| (SightKind::Thing, [l.x, l.y + 0.12, l.z], THINGS_M));
    // What goes into a bag (raid.rs) is drawn no farther than that.
    let wares = game.raid.iter().flat_map(|r| &r.lying).filter(|l| !l.taken).map(|l| (SightKind::Thing, [l.at[0], l.at[1] + 0.05, l.at[2]], THINGS_M.min(40.0)));
    // What can be searched and has not been is something to go to.
    let chests = game.raid.iter().flat_map(|r| &r.chests).filter(|c| !c.searched).map(|c| (SightKind::Thing, [c.stand.at[0] + 0.45 * (c.stand.before[0] - c.stand.at[0]), c.stand.at[1] + 0.5 * c.stand.chest.size()[2], c.stand.at[2] + 0.45 * (c.stand.before[2] - c.stand.at[2])], THINGS_M.min(40.0)));
    let things = things.chain(wares).chain(chests).chain(game.lying.iter().filter(|l| !l.taken).map(|l| (SightKind::Thing, [l.at[0], l.at[1] + 0.05, l.at[2]], THINGS_M)));
    let near = |at: &[f32; 3], reach: f32| (at[0] - eye[0]).hypot(at[2] - eye[2]) < reach;
    let things = things.filter(|(_, at, reach)| near(at, *reach)).filter_map(|(kind, at, _)| pixel_of(game, at).filter(|_| game.player().blind == 0 && !game.blocked(eye, at) && !game.smoked(eye, at) && !game.green.as_ref().is_some_and(|g| g.hides(&game.land, eye, at))).filter(|(x, y, _)| !under_map(*x, *y) && !(game.player().armed && game.config.like && under_signs(*x, *y))).map(|(x, y, far)| (kind, x, y, far)));
    // What the player's own back or somebody else stands before cannot be seen either. The old rules look from the eye, and keep their counts.
    let covered = |x: f32, y: f32, far: f32| {
        let (right, up) = turn_to(game, x, y);
        let (yaw, pitch) = (game.looks() + right, game.looks_up() + up);
        let d = [yaw.sin() * pitch.cos(), pitch.sin(), yaw.cos() * pitch.cos()];
        let own = usize::from(game.worn_camera().is_some() || eye == game.player().eye() || game.config.close && game.player().is_not_drawn_from(eye));
        game.fighters.iter().enumerate().filter(|(i, _)| own == 0 || *i != game.me).map(|(_, f)| f).filter(|f| f.alive && (f.x - eye[0]).hypot(f.z - eye[2]) < far + 1.5).any(|f| super::world::hits(eye, d, f).is_some_and(|(t, _)| t * pitch.cos() < far - 0.1))
    };
    let arms = game.worn_camera().and_then(|pose| game.arms_before(&pose));
    there.extend(things.filter(|(_, x, y, far)| !(game.config.official_screen && covered(*x, *y, *far) || arms.as_ref().is_some_and(|a| a.covers(*x, *y)))));
    there
}

/// Somebody of whom something can be seen, if only a head over a wall.
#[derive(Clone, Copy, Debug)]
pub struct Shown {
    pub who: usize,
    /// Where to aim: the chest when all of him is there, else the upper part of what is.
    pub x: f32,
    pub y: f32,
    pub metres: f32,
    pub points: u32,
    /// How much of him is seen of what would be with nothing before him.
    pub part: f32,
}

/// So few points of the picture nobody could tell from the grass.
const LEAST_POINTS: u32 = 10;

/// Truth: who can be seen in the picture, by the points that are really his. A chest behind a wall hides nobody whose head looks over it.
pub fn people_shown(game: &Battle) -> Vec<Shown> {
    if let Some(cam) = super::from_air::AirCam::of(game).filter(|_| !game.map_open) {
        if !game.sees_his_screen() {
            return Vec::new();
        }
        // Himself as well: from there he is one of those on the ground.
        let hung = super::from_air::Hung::of(game);
        return hung.map_or_else(|| super::from_air::shown(game, &cam), |h| super::from_air::shown_through(game, &h)).into_iter().filter(|s| s.1 >= LEAST_POINTS).map(|(who, points, x, y, _, _)| {
            let f = &game.fighters[who];
            let metres = (0..3).map(|k| ([f.x, f.y + 0.9, f.z][k] - cam.at[k]).powi(2)).sum::<f32>().sqrt();
            Shown { who, x, y, metres, points, part: 1.0 }
        }).filter(|s| !under_map(s.x, s.y)).collect();
    }
    let eye = seen_from(game);
    let me = game.player();
    if me.blind > 0 || game.map_open || game.config.official_screen && game.smoke_hides(game.me, eye, eye) {
        return Vec::new();
    }
    let near = |f: &super::world::Fighter| f.alive && (f.x - eye[0]).hypot(f.z - eye[2]) < PEOPLE_M;
    if !game.others().any(|f| near(f) && turn_between(game.looks(), (f.x - eye[0]).atan2(f.z - eye[2])).abs() < if game.worn_camera().is_some() { 1.35 } else if game.config.official_screen { 0.9 } else { 0.8 }) {
        return Vec::new();
    }
    if game.config.rooms && game.signs_only {
        return super::room_drills::shown_by_lines(game, eye);
    }
    let found = super::view::View::of(game).shown();
    let of = |(who, points, x, top, low): (usize, u32, f32, usize, usize)| {
        let f = &game.fighters[who];
        let metres = (f.x - eye[0]).hypot(f.z - eye[2]);
        let y = top as f32 + 0.33 * (low - top) as f32 + 0.5;
        let focal = if game.worn_camera().is_some() { super::bodycam::Lens::WORN.focal() } else { game.focal() };
        let whole = (1.1 * [1.7f32, 1.2, 0.5][f.stance] * 0.36 * (focal / metres.max(0.5)).powi(2)).max(1.0);
        Shown { who, x, y, metres, points, part: (points as f32 / whole).min(1.0) }
    };
    found.into_iter().filter(|s| !game.is_lost_in_the_dark(game.me, s.0)).map(of).filter(|s| s.points >= LEAST_POINTS && s.metres < PEOPLE_M && !under_map(s.x, s.y)).collect()
}

/// Truth, for teaching and counting: bodies and boxes in the picture, which are nobody to shoot at.
pub fn dead_in_picture(game: &Battle) -> Vec<(f32, f32, f32)> {
    let eye = seen_from(game);
    let lies = game.bodies().map(|(_, at)| at);
    let boxes = game.others().filter(|f| f.fell.is_some()).map(|f| {
        let (x, z) = (f.x + 0.9 * f.yaw.cos(), f.z - 0.9 * f.yaw.sin());
        [x, game.lies_at(x, z, f.y + 0.1) + 0.23, z]
    });
    lies.chain(boxes).filter(|at| (at[0] - eye[0]).hypot(at[2] - eye[2]) < PEOPLE_M && !game.blocked(eye, *at) && !game.smoked(eye, *at) && !game.green.as_ref().is_some_and(|g| g.hides(&game.land, eye, *at))).filter_map(|at| pixel_of(game, at)).filter(|(x, y, _)| !under_map(*x, *y) && !(game.player().armed && game.config.like && under_signs(*x, *y))).collect()
}

/// Diagnosis only: told what is there instead of sensing it. Never a score.
pub fn told_sights(game: &Battle, kind: SightKind) -> Vec<Sight> {
    in_picture(game).into_iter().filter(|s| s.0 == kind).map(|(kind, x, y, _)| { let (right, up) = turn_to(game, x, y); Sight { kind, right, up } }).collect()
}

/// Truth: how far a body as wide as the player can go in each of the ways.
pub fn told_ways(game: &Battle) -> Vec<f32> {
    let me = game.player();
    let free = |i: usize| {
        let way = game.looks() + way_by(i, game.focal());
        let (sx, sz) = (way.sin(), way.cos());
        let from = |aside: f32| [me.x + sz * aside, me.y + 0.6, me.z - sx * aside];
        [-0.34, 0.0, 0.34].into_iter().map(|a| game.first_for_feet(from(a), [sx, 0.0, sz], WAY_M)).fold(WAY_M, f32::min)
    };
    (0..WAYS).map(free).collect()
}

/// A way counts as right when it is known to be open far enough to matter, or closed.
pub fn same_way(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.8 + 0.2 * a.min(b)
}

pub fn kind_of(kind: SoundKind) -> Option<NoiseKind> {
    match kind {
        SoundKind::Shot => Some(NoiseKind::Shot),
        SoundKind::Run | SoundKind::Walk => Some(NoiseKind::Steps),
        SoundKind::Reload => Some(NoiseKind::Reload),
        SoundKind::Pin => Some(NoiseKind::Pin),
        SoundKind::Blast | SoundKind::Glass | SoundKind::Door | SoundKind::Kick | SoundKind::Crack | SoundKind::Search | SoundKind::Rotor | SoundKind::Wire | SoundKind::Press | SoundKind::Call | SoundKind::Answer => None,
    }
}

/// Truth: everybody whose sound of a kind arrived in these samples, the loudest first, seen from a head that looks to `yaw`.
pub fn told_noises(heard: &[Heard], samples: std::ops::Range<u64>, yaw: f32) -> Vec<Noise> {
    let mut there: Vec<&Heard> = heard.iter().filter(|h| !h.own && samples.contains(&h.sample)).collect();
    there.sort_by(|a, b| b.level.total_cmp(&a.level));
    let mut said: Vec<(NoiseKind, usize)> = Vec::new();
    let mut noises = Vec::new();
    for h in there {
        let Some(kind) = kind_of(h.kind) else { continue };
        if !said.contains(&(kind, h.by)) && said.iter().filter(|s| s.0 == kind).count() < 4 {
            said.push((kind, h.by));
            let mut on = [0.0; super::ground_sense::FLOORS];
            if kind == NoiseKind::Steps && h.floor != super::Floor::Soil {
                on = [-6.0; super::ground_sense::FLOORS];
                on[h.floor as usize] = 0.0;
            }
            noises.push(Noise { on, up: if h.up.abs() < 1.8 { 0.0 } else { h.up.signum() }, ..Noise::known(kind, turn_between(yaw, h.world), h.distance_m) });
        }
    }
    noises
}

/// Right answers among those to be given and those invented: what was there and was sensed in its place, over that
/// and everything sensed where nothing was.
pub fn matched<T: Copy>(there: &[T], sensed: &[T], same: impl Fn(T, T) -> bool) -> (u32, u32) {
    let mut left: Vec<T> = sensed.to_vec();
    let mut right = 0;
    for t in there {
        if let Some(i) = left.iter().position(|s| same(*t, *s)) {
            left.swap_remove(i);
            right += 1;
        }
    }
    (right, there.len() as u32 + left.len() as u32)
}

pub fn same_sight(a: Sight, b: Sight) -> bool {
    a.kind == b.kind && (a.right - b.right).hypot(a.up - b.up) < SAME_PLACE
}

#[cfg(test)]
mod tests {
    use super::super::{Battle, BattleConfig, Repeat, StepInput};
    use super::*;

    #[test]
    fn turning_to_a_pixel_brings_it_to_the_middle() {
        let mut game = Battle::new(3, BattleConfig::default());
        (game.fighters[0].yaw, game.fighters[0].pitch) = (0.4, 0.12);
        let eye = game.player().eye();
        let at = [eye[0] + 12.0, eye[1] + 3.0, eye[2] + 15.0];
        let (x, y, _) = pixel_of(&game, at).unwrap();
        let (right, up) = turn_to_pixel(x, y, 0.12);
        game.fighters[0].yaw += right;
        game.fighters[0].pitch += up;
        let (x, y, _) = pixel_of(&game, at).unwrap();
        assert!((x - 512.0).abs() < 1.0 && (y - 288.0).abs() < 1.0, "{x} {y}");
    }

    #[test]
    fn who_is_said_to_be_in_the_picture_is_drawn_there() {
        let mut seen = 0;
        for seed in 0..30 {
            let mut game = Battle::new(seed, BattleConfig { size_m: 200.0, bots: 40, ..BattleConfig::default() });
            game.act(&[StepInput { repeat: Repeat(30), ..Default::default() }]).unwrap();
            let there = in_picture(&game);
            let with = game.frame();
            game.fighters.iter_mut().skip(1).for_each(|f| f.alive = false);
            let without = game.frame();
            for (_, x, y, far) in there.into_iter().filter(|s| s.0 == SightKind::Person && s.3 < 60.0) {
                let differs = (-3i32..=3).flat_map(|a| (-3i32..=3).map(move |b| (a, b))).any(|(a, b)| {
                    let (x, y) = ((x as i32 + a).clamp(0, 1023) as u32, (y as i32 + b).clamp(0, 575) as u32);
                    with.pixel(x, y) != without.pixel(x, y)
                });
                assert!(differs, "seed {seed}: nobody at {x} {y}, {far} m away");
                seen += 1;
            }
        }
        assert!(seen > 15, "{seen}");
    }

    #[test]
    fn who_fell_lies_there_with_his_box_and_is_nobody_to_shoot_at() {
        let mut game = Battle::new(3, BattleConfig { bots: 1, ..BattleConfig::default() });
        let (me, yaw) = ((game.fighters[0].x, game.fighters[0].z), game.fighters[0].yaw);
        let far = (4..14).rev().map(|m| m as f32).find(|m| {
            // Room for the body and for the box beside it.
            let (x, z) = (me.0 + yaw.sin() * m, me.1 + yaw.cos() * m);
            [(x, z), (x + 0.9 * (yaw + 1.4).cos(), z - 0.9 * (yaw + 1.4).sin())].iter().all(|(x, z)| !game.blocked(game.player().eye(), [*x, game.land.surface(*x, *z) + 0.15, *z]))
        });
        let Some(far) = far else { panic!("no open place") };
        (game.fighters[1].x, game.fighters[1].z) = (me.0 + yaw.sin() * far, me.1 + yaw.cos() * far);
        game.fighters[1].y = game.land.surface(game.fighters[1].x, game.fighters[1].z);
        game.fighters[1].yaw = yaw + 1.4;
        game.fighters[1].alive = false;
        let empty = game.frame();
        game.fighters[1].alive = true;
        game.fall(1, super::super::world::DeathCause::Shot);
        assert!(dead_in_picture(&game).len() == 2, "{:?}, {far} m", dead_in_picture(&game));
        assert!( in_picture(&game).iter().all(|s| s.0 != SightKind::Person));
        let changed = |game: &Battle| game.frame().rgb.iter().zip(&empty.rgb).filter(|(a, b)| a != b).count();
        let with_body = changed(&game);
        game.step += super::super::world::BODY_LIES_STEPS;
        assert_eq!(dead_in_picture(&game).len(), 1);
        assert!(with_body > changed(&game) && changed(&game) > 100, "{with_body}");
    }

    #[test]
    fn what_is_missed_and_what_is_invented_both_count() {
        let same = |a: i32, b: i32| a == b;
        assert_eq!(matched(&[1, 2, 3], &[2, 3, 9], same), (2, 4));
        assert_eq!(matched::<i32>(&[], &[], same), (0, 0));
        assert_eq!(matched(&[1], &[1, 1], same), (1, 2));
    }
}
