//! What a small camera in the air sees, level or steep or straight down. view.rs paints upright lines and tilts them, which holds for eyes that look
//! ahead; here every point of the picture has a line of sight of its own. What it meets is painted with the same ground, walls, roofs, rocks, leaves,
//! people, light, darkness and tubes as there, so that whoever has learned the one picture knows the other.
//!
//! The picture is made in small squares, each with a list of what can be in it. First the ground and what is built, by lines of sight; then the shadows
//! of people and things on it, themselves, what grows over them as cards that face the camera, and smoke; at last the hour of the day.
//!
//! Nothing in it says where somebody is: whoever is hidden by a roof or a crown is not drawn. How the camera itself flies, sounds and falls is not here.

use std::f32::consts::PI;
use std::sync::OnceLock;

use rayon::prelude::*;

use super::bodycam::{self, Lens};
use super::figure::solid::{add, cross, dot, mul, sub, unit, Hit, V};
use super::figure::{Look, Model};
use super::green::{crown_of, fronds, heart, Dice, HANGS};
use super::house_lamps::{self, HouseLamp};
use super::houses::{Canvas, LAYER};
use super::lamp::{self, outside, Lamp, Reaches};
use super::lamplight::{self, LAMP_INK, TORN};
use super::look::Style;
use super::night_sights::{self, made_lighter, tube, Held, THERMAL};
use super::outdoors::{self, Tone};
use super::plants::{self, Eye, Grown, Sod, Tilted, Turf};
use super::view::{ink, mix, Card as Standing, Line, View, What, BLUE, FRAME_H, FRAME_W};
use super::world::{heading, Battle, Block, Solid, CELL};
use crate::render::GameFrame;

const W: usize = FRAME_W as usize;
const H: usize = FRAME_H as usize;
/// Side of the squares the picture is made in, and how many there are.
const PART: usize = 32;
const PARTS: (usize, usize) = (W / PART, H / PART);
/// As far as anything stands or grows in the picture; behind it there is only land.
const FAR: f32 = 320.0;
/// Houses and rocks go on as far as the ground has shadows on it, or from high up one sees the shadow of a house and no house.
const BUILT_M: f32 = 450.0;
/// Nearer than this nothing is drawn.
const NEAR: f32 = 0.1;
/// The grass is asked about at one point in so many, and between them it is something between.
const EVERY: usize = 8;
/// Shadows of people and things are drawn as for somebody who stands this near, however high the camera is: from above they show more than the bodies do.
const AS_NEAR_M: f32 = 20.0;
/// A tube behind the wide lens of the camera shows so many times as much of the picture as one before an eye. Assumed.
const WIDER: f32 = 1.7;
/// As many lamps on guns at once throw light.
const MOST: usize = lamplight::MOST;
/// Whose a point is that shows the sky.
const SKY: u16 = u16::MAX;

/// Where the camera is and what it is like.
#[derive(Clone, Copy, Debug)]
pub struct AirCam {
    pub at: [f32; 3],
    pub yaw: f32,
    /// 0 level, a quarter turn below that straight down.
    pub tilt: f32,
    /// Points to a unit of tangent: 512 is 90 degrees across.
    pub focal: f32,
    /// 0 a bare camera, else a kind of night_sights.rs, 1 to 6.
    pub tube: u8,
}

/// The ways of a camera, each one long.
#[derive(Clone, Copy)]
struct Frame {
    at: V,
    right: V,
    up: V,
    ahead: V,
    focal: f32,
    /// How far it is rolled to its right behind the bent glass of bodycam.rs. None: a pinhole.
    bent: Option<f32>,
}

/// The same camera behind the glass that the one on his chest has, hung in its gimbal: what somebody sees who flies it by rules with a body camera. Nothing
/// is bent afterwards: the lines of sight themselves go through the glass.
#[derive(Clone, Copy, Debug)]
pub struct Hung {
    /// Its focal length says how large things are in the middle.
    pub cam: AirCam,
    pub roll: f32,
}

type Rect = [f32; 4];
/// Farther round than this the bent picture shows nothing; and never more points to a radian than this.
const SEES: f32 = 1.22;
const MOST_TO_A_RADIAN: f32 = 740.0;

impl AirCam {
    /// That of the drone he flies, if the picture is its.
    pub fn of(game: &Battle) -> Option<Self> {
        let (at, yaw, tilt, tube) = game.eye_in_the_air()?;
        Some(AirCam { at, yaw, tilt, focal: super::view::OFFICIAL_FOCAL, tube })
    }

    fn frame(&self) -> Frame {
        let ahead = heading(self.yaw, self.tilt);
        let right = [self.yaw.cos(), 0.0, -self.yaw.sin()];
        Frame { at: self.at, right, up: cross(ahead, right), ahead, focal: self.focal.max(1.0), bent: None }
    }
}

/// How far it leans at most when it gathers speed or flies aside, and by how much for a metre a second; and what its screws shake it by (radians: a point).
const LEANS: f32 = 0.07;
const LEANS_BY: f32 = 0.0052;
const SHAKES: f32 = 0.0016;

impl Hung {
    /// That of the drone he flies, by rules with a body camera. The gimbal holds it nearly level: of how the drone hangs in the wind of its own way only a
    /// little comes through, and a fine shake.
    pub fn of(game: &Battle) -> Option<Self> {
        if !game.config.body_camera {
            return None;
        }
        let (cam, d) = (AirCam::of(game)?, game.sees_from_above()?);
        let (s, c) = cam.yaw.sin_cos();
        let (aside, ahead) = (d.speed[0] * c - d.speed[2] * s, d.speed[0] * s + d.speed[2] * c);
        let t = (game.step % 100_000) as f32;
        let shake = [(t * 2.31).sin() + 0.6 * (t * 5.17).sin(), (t * 2.83).sin() + 0.6 * (t * 4.39).cos()].map(|v| v * SHAKES * 0.6);
        let tilt = (cam.tilt - (ahead * LEANS_BY * 0.5).clamp(-LEANS, LEANS) * 0.5 + shake[1]).clamp(-std::f32::consts::FRAC_PI_2, 0.4);
        Some(Hung { cam: AirCam { yaw: cam.yaw + shake[0], tilt, focal: Lens::WORN.focal(), ..cam }, roll: (aside * LEANS_BY).clamp(-LEANS, LEANS) + 0.3 * shake[0] })
    }

    fn frame(&self) -> Frame {
        Frame { bent: Some(self.roll), ..self.cam.frame() }
    }

    /// Where a place of the world is in its picture, and how many metres off; None where no glass shows it or a corner is black.
    pub fn point_of(&self, place: [f32; 3]) -> Option<(f32, f32, f32)> {
        let f = self.frame();
        let d = sub(place, f.at);
        let (x, y) = Lens::WORN.ray_to_pixel([dot(d, f.right), dot(d, f.up), dot(d, f.ahead)], self.roll)?;
        bodycam::is_glass(x, y).then(|| (x, y, dot(d, d).sqrt()))
    }

    /// The way from it through a place of its picture, one long.
    pub fn ray(&self, x: f32, y: f32) -> [f32; 3] {
        self.frame().ray(x, y)
    }
}

impl Frame {
    /// The line of sight of a place of the picture, one long.
    fn ray(&self, x: f32, y: f32) -> V {
        if let Some(roll) = self.bent {
            let [a, b, c] = Lens::WORN.pixel_to_ray(x, y, roll);
            return add(mul(self.ahead, c), add(mul(self.right, a), mul(self.up, b)));
        }
        let (a, b) = ((x - W as f32 / 2.0) / self.focal, (H as f32 / 2.0 - y) / self.focal);
        unit(add(self.ahead, add(mul(self.right, a), mul(self.up, b))))
    }

    /// Where a place is in the picture, and how deep.
    fn place(&self, p: V) -> V {
        let d = sub(p, self.at);
        let z = dot(d, self.ahead);
        if let Some(roll) = self.bent {
            let (x, y) = Lens::WORN.falls_beside([dot(d, self.right), dot(d, self.up), z], roll);
            return [x, y, z];
        }
        let by = self.focal / z.max(NEAR);
        [W as f32 / 2.0 + dot(d, self.right) * by, H as f32 / 2.0 - dot(d, self.up) * by, z]
    }

    /// Points to a metre at a place, for what faces the camera.
    fn points_to_a_metre(&self, p: V) -> f32 {
        let d = sub(p, self.at);
        let (far, z) = (dot(d, d).sqrt().max(0.05), dot(d, self.ahead));
        if self.bent.is_some() { Lens::WORN.grows((z / far).clamp(-1.0, 1.0).acos()) / far } else { self.focal / z.max(NEAR) }
    }

    /// How large the fire before a muzzle is there.
    fn flash(&self, p: V) -> f32 {
        if self.bent.is_some() { self.points_to_a_metre(p) * 0.3 } else { self.focal * 0.3 / self.place(p)[2].max(0.2) }.max(2.2)
    }

    /// The part of a bent picture that holds a box, if any. Its edges are bows: some places of each are asked for, and as far as a bow may go beyond them.
    fn holds_bent(&self, lo: V, hi: V, roll: f32) -> Option<Rect> {
        let here = |p: V| { let d = sub(p, self.at); [dot(d, self.right), dot(d, self.up), dot(d, self.ahead)] };
        let (mid, half) = (mul(add(lo, hi), 0.5), mul(sub(hi, lo), 0.5));
        let (m, r) = (here(mid), dot(half, half).sqrt());
        let far = dot(m, m).sqrt();
        if (0..3).all(|k| self.at[k] > lo[k] - NEAR && self.at[k] < hi[k] + NEAR) {
            return Some([-1.0, -1.0, W as f32 + 1.0, H as f32 + 1.0]);
        }
        let angle = m[0].hypot(m[1]).atan2(m[2]);
        let wide = if far > r { (r / far).asin() } else { std::f32::consts::PI };
        if angle - wide > SEES {
            return None;
        }
        let ends = |x0: f32, y0: f32, x1: f32, y1: f32| (x0 < W as f32 && y0 < H as f32 && x1 > 0.0 && y1 > 0.0).then_some([x0, y0, x1, y1]);
        if wide < 0.04 {
            // So small that it is round.
            let ((x, y), by) = (Lens::WORN.falls_beside(m, roll), wide * MOST_TO_A_RADIAN + 1.5);
            return ends(x - by, y - by, x + by, y + by);
        }
        let corner = |k: usize| here([[lo, hi][k & 1][0], [lo, hi][k >> 1 & 1][1], [lo, hi][k >> 2][2]]);
        let corners: [V; 8] = std::array::from_fn(corner);
        let n = (wide * 7.0).ceil().clamp(1.0, 8.0) as usize;
        let (mut r, mut seen, mut long) = ([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], false, 0.0f32);
        for (k, e) in (0..8usize).flat_map(|k| [1, 2, 4].map(|bit| (k, k ^ bit))).filter(|(k, e)| e > k) {
            let mut was: Option<(f32, f32)> = None;
            for t in 0..=n {
                let t = t as f32 / n as f32;
                let p = [0, 1, 2].map(|i| corners[k][i] + (corners[e][i] - corners[k][i]) * t);
                seen |= p[0].hypot(p[1]).atan2(p[2]) < SEES;
                let (x, y) = Lens::WORN.falls_beside(p, roll);
                r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
                if let Some((a, b)) = was {
                    long = long.max((x - a).hypot(y - b));
                }
                was = Some((x, y));
            }
        }
        // Where no edge of it is seen it is seen only if it stands before the very middle.
        if !seen {
            let by = self.ahead.map(|v| 1.0 / if v.abs() < 1e-9 { 1e-9f32.copysign(v) } else { v });
            let (mut near, mut out) = (0.0f32, f32::INFINITY);
            for k in 0..3 {
                let (a, b) = ((lo[k] - self.at[k]) * by[k], (hi[k] - self.at[k]) * by[k]);
                (near, out) = (near.max(a.min(b)), out.min(a.max(b)));
            }
            return (near < out).then_some([-1.0, -1.0, W as f32 + 1.0, H as f32 + 1.0]);
        }
        let more = 2.0 + long * long / 2400.0;
        ends(r[0] - more, r[1] - more, r[2] + more, r[3] + more)
    }

    /// The part of the picture that holds a box, if any.
    fn holds(&self, lo: V, hi: V) -> Option<Rect> {
        if let Some(roll) = self.bent {
            return self.holds_bent(lo, hi, roll);
        }
        // To the right of the camera, above it and before it.
        let corners: [V; 8] = std::array::from_fn(|k| { let d = sub([[lo, hi][k & 1][0], [lo, hi][k >> 1 & 1][1], [lo, hi][k >> 2][2]], self.at); [dot(d, self.right), dot(d, self.up), dot(d, self.ahead)] });
        let mut r = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        let mut takes = |[a, b, z]: V| {
            let (x, y) = (W as f32 / 2.0 + a * self.focal / z, H as f32 / 2.0 - b * self.focal / z);
            r = [r[0].min(x), r[1].min(y), r[2].max(x), r[3].max(y)];
        };
        let before = corners.iter().any(|c| c[2] > NEAR);
        for (k, c) in corners.iter().enumerate() {
            if c[2] > NEAR {
                takes(*c);
            }
            // Where an edge of it goes behind the camera only what is before that counts: else every house behind it would be looked for in every point.
            for e in [1, 2, 4].map(|bit| k ^ bit).into_iter().filter(|e| *e > k).map(|e| corners[e]) {
                if (c[2] > NEAR) != (e[2] > NEAR) {
                    let t = (NEAR - c[2]) / (e[2] - c[2]);
                    takes([c[0] + (e[0] - c[0]) * t, c[1] + (e[1] - c[1]) * t, NEAR]);
                }
            }
        }
        let r = [r[0] - 1.0, r[1] - 1.0, r[2] + 1.0, r[3] + 1.0];
        (before && r[0] < W as f32 && r[1] < H as f32 && r[2] > 0.0 && r[3] > 0.0).then_some(r)
    }

    fn holds_ball(&self, p: V, r: f32) -> Option<Rect> {
        self.holds(p.map(|v| v - r), p.map(|v| v + r))
    }
}

/// Where a place of the world is in the picture, and how many metres off; None behind the camera. It may lie beside the picture.
pub fn point_of(cam: &AirCam, place: [f32; 3]) -> Option<(f32, f32, f32)> {
    let f = cam.frame();
    let [x, y, z] = f.place(place);
    let d = sub(place, f.at);
    (z > NEAR).then(|| (x, y, dot(d, d).sqrt()))
}

/// The way from the camera through a place of the picture, one long.
pub fn ray(cam: &AirCam, x: f32, y: f32) -> [f32; 3] {
    cam.frame().ray(x, y)
}

/// The world as the camera shows it, without signs.
pub fn picture(game: &Battle, cam: &AirCam) -> GameFrame {
    drawn(game, cam, cam.frame(), None)
}

/// What the screen of the box shows by rules with a body camera: through the bent glass and on the same film. Its tubes keep their own look.
pub fn filmed(game: &Battle, hung: &Hung, turns: [f32; 2]) -> GameFrame {
    drawn(game, &hung.cam, hung.frame(), Some(turns))
}

/// `film`: it comes onto the film of a body camera that turns so fast.
fn drawn(game: &Battle, cam: &AirCam, frame: Frame, film: Option<[f32; 2]>) -> GameFrame {
    let style = Style::in_match(game);
    let warm = cam.tube == THERMAL;
    let part = if warm { night_sights::SMOKE_HIDES } else { 1.0 };
    if game.clouds.iter().any(|c| dot(sub(c.at, cam.at), sub(c.at, cam.at)).sqrt() < c.radius() * 0.85 * part) {
        let shade = (196.0 * if warm { 1.0 } else { outside(game.config.dark) }) as u8;
        return GameFrame { width: FRAME_W, height: FRAME_H, rgb: vec![shade; W * H * 3] };
    }
    let scene = Scene::of(game, cam, frame, &style, false);
    let done = scene.parts();
    let (mut rgb, mut whose) = (vec![0u8; W * H * 3], vec![0u16; W * H]);
    rgb.par_chunks_mut(W * PART * 3).zip(whose.par_chunks_mut(W * PART)).enumerate().for_each(|(row, (rgb, whose))| {
        for (column, part) in done[row * PARTS.0..][..PARTS.0].iter().enumerate() {
            let Some(part) = part else { continue };
            for y in 0..PART {
                let to = y * W + column * PART;
                for x in 0..PART {
                    rgb[(to + x) * 3..][..3].copy_from_slice(&part.rgb[y * PART + x]);
                }
                whose[to..to + PART].copy_from_slice(&part.whose[y * PART..][..PART]);
            }
        }
    });
    if game.config.faces_blurred && game.watched {
        let skin: Vec<super::mosaic::Skin> = done.iter().enumerate().filter_map(|(k, part)| part.as_ref().map(|p| (k, p))).flat_map(|(k, part)| part.faces.iter().enumerate().filter(|(_, f)| **f > 0).map(move |(i, f)| ((k % PARTS.0 * PART + i % PART) as u32, (k / PARTS.0 * PART + i / PART) as u32, f - 1))).collect();
        let heads = |f: u32| {
            let face = scene.figures[f as usize].m.shows_face_to(frame.at)?;
            let [x, y, z] = frame.place(face);
            (z > 0.2).then(|| super::mosaic::Head { at: (x, y), wide: if frame.bent.is_some() { frame.points_to_a_metre(face) * super::mosaic::WIDE_M } else { frame.focal * super::mosaic::WIDE_M / z } })
        };
        let over = super::mosaic::covered(&skin, &heads, &|x, y| { let i = (y as usize * W + x as usize) * 3; [rgb[i], rgb[i + 1], rgb[i + 2]] }, (W, H));
        over.into_iter().for_each(|(x, y, c)| rgb[(y as usize * W + x as usize) * 3..][..3].copy_from_slice(&c));
    }
    let at = |p: V| { let [x, y, z] = frame.place(p); (z > 0.2).then_some((x, y, z)) };
    let glass = |p: V| frame.bent.map(|_| frame.points_to_a_metre(p));
    let film = film.filter(|_| cam.tube == 0);
    let set = film.map(|_| bodycam::exposes(game, &mut rgb, &|i| whose[i] == SKY));
    if game.homes.is_some() && !warm {
        house_lamps::hung(game, cam.at, frame.focal, (false, set.is_some()), &at, &glass, &mut rgb);
    }
    if warm {
        lukewarm(&mut rgb, &whose);
    } else if game.config.graded && frame.bent.is_none() {
        let grade = super::grade::Grade::of(game.seed);
        if game.config.detailed && game.config.dark == 0.0 { grade.on_detail(&mut rgb) } else if game.config.detailed { grade.on_people(&mut rgb, &|x, y| { let who = whose[y * W + x]; who > 0 && who != SKY }) } else { grade.on(&mut rgb) }
    }
    if game.config.lamps || game.config.parts {
        lamplight::shines(game, cam.at, frame.focal, None, &at, &glass, &mut rgb);
    }
    if cam.tube > 0 {
        through_the_tube(game, cam, &frame, &at, &whose, &mut rgb);
    }
    if let Some((set, turns)) = set.zip(film) {
        rgb = bodycam::developed(game, rgb, &set, turns, cam.tilt);
    } else if frame.bent.is_some() {
        bodycam::rims(&mut rgb);
    }
    GameFrame { width: FRAME_W, height: FRAME_H, rgb }
}

/// Everybody who lives and of whom something is to be seen: who, how many points are his, their middle across and down, and his highest and lowest row.
/// By the painter itself: what covers him in the picture covers him here. Only the squares he may be in are painted.
pub fn shown(game: &Battle, cam: &AirCam) -> Vec<(usize, u32, f32, f32, usize, usize)> {
    shown_by(game, cam, cam.frame())
}

/// The same through the bent glass, but for its black corners.
pub fn shown_through(game: &Battle, hung: &Hung) -> Vec<(usize, u32, f32, f32, usize, usize)> {
    shown_by(game, &hung.cam, hung.frame())
}

fn shown_by(game: &Battle, cam: &AirCam, frame: Frame) -> Vec<(usize, u32, f32, f32, usize, usize)> {
    let style = Style::in_match(game);
    let part = if cam.tube == THERMAL { night_sights::SMOKE_HIDES } else { 1.0 };
    if game.clouds.iter().any(|c| dot(sub(c.at, cam.at), sub(c.at, cam.at)).sqrt() < c.radius() * 0.85 * part) {
        return Vec::new();
    }
    let scene = Scene::of(game, cam, frame, &style, true);
    if !scene.lists.iter().any(|l| l.wanted) {
        return Vec::new();
    }
    let mut found: std::collections::BTreeMap<u16, (u32, f32, f32, usize, usize)> = Default::default();
    for (k, part) in scene.parts().iter().enumerate() {
        let Some(part) = part else { continue };
        for (i, who) in part.whose.iter().enumerate().filter(|(_, who)| **who > 0 && **who != SKY) {
            let (x, y) = (k % PARTS.0 * PART + i % PART, k / PARTS.0 * PART + i / PART);
            if frame.bent.is_some() && !bodycam::is_glass(x as f32, y as f32) {
                continue;
            }
            let f = found.entry(*who).or_insert((0, 0.0, 0.0, H, 0));
            *f = (f.0 + 1, f.1 + x as f32, f.2 + y as f32, f.3.min(y), f.4.max(y));
        }
    }
    found.into_iter().map(|(who, (n, x, y, top, low))| (who as usize - 1, n, x / n as f32 + 0.5, y / n as f32 + 0.5, top, low)).collect()
}

/// How far from the middle of the picture a tube reaches, in tangents for a lens of 90 degrees.
pub(super) fn half_of_a_tube(t: &night_sights::Tube) -> f32 {
    t.wide.tan() * WIDER
}

/// The light of day says little of how warm a thing is, and from above somebody is a few dark points on light ground: for the sight for warmth the
/// world is made flatter, and whoever lives is set apart from it by nothing but his folds and where he is bare.
fn lukewarm(rgb: &mut [u8], whose: &[u16]) {
    rgb.par_chunks_mut(3).zip(whose.par_iter()).for_each(|(p, who)| {
        let light = (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / 8.0;
        let to = match *who { SKY => return, 0 => 110.0 + (light - 110.0) * 0.4, _ => 112.0 + 0.5 * (light - 60.0) };
        p.iter_mut().for_each(|v| *v = (to + f32::from(*v) - light).clamp(0.0, 255.0) as u8);
    });
}

/// Truth: how many metres of its line of sight go by until something stands in the way of every second point of every second row, 512 to a row; not finite
/// where that is the sky. For measuring, and for drills that are to go faster than pictures can be painted.
pub fn metres_to_all(game: &Battle, cam: &AirCam) -> Vec<f32> {
    let style = Style::in_match(game);
    let scene = Scene::made(game, cam, cam.frame(), &style, For::Metres);
    let done = scene.parts();
    (0..W / 2 * (H / 2)).map(|i| (i % (W / 2) * 2 + 1, i / (W / 2) * 2 + 1)).map(|(x, y)| done[y / PART * PARTS.0 + x / PART].as_ref().map_or(f32::INFINITY, |p| p.far[y % PART * PART + x % PART])).collect()
}

fn through_the_tube(game: &Battle, cam: &AirCam, frame: &Frame, at: &dyn Fn(V) -> Option<(f32, f32, f32)>, whose: &[u16], rgb: &mut [u8]) {
    let t = tube(cam.tube);
    // By daylight nothing has made it lighter yet.
    let by_day = if game.config.dark <= 0.0 && t.floods { t.gain } else { 1.0 };
    let warm = game.fighters.iter().map(|f| f.alive && game.warmth_shows(t, frame.at, f.chest())).collect();
    let lamps = if t.gain <= 1.0 { Vec::new() } else { (0..game.fighters.len()).filter_map(|j| game.own_lamp(j)).filter(|l| night_sights::shows(l, frame.at) && !game.blocked(frame.at, l.at) && !game.smoked(frame.at, l.at)).filter_map(|l| at(l.at)).filter(|p| p.2 < night_sights::OWN_LAMP_SEEN_M).collect() };
    let round = 512.0 * half_of_a_tube(t);
    let sky = |x: usize, y: usize| whose[y * W + x] == SKY;
    // Two cameras beside each other have each a grain of its own.
    let salt = frame.at.iter().fold(0u64, |s, v| s.rotate_left(21) ^ u64::from(v.to_bits()));
    Held { game, eye: frame.at, t, salt, by_day, round, worn: false, lamps, warm, whose: &|x, y| if sky(x, y) { 0 } else { whose[y * W + x] }, sky: &|x, y, _| sky(x, y) }.shows(rgb);
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// What stands and grows about the camera.

/// Something built, in the box that holds all that is drawn of it.
struct Stood {
    i: u32,
    lo: V,
    hi: V,
    kind: Solid,
    rect: Rect,
    /// How far its nearest corner is.
    near: f32,
}

/// Which side of it a look meets.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    /// Its top or its underside; an upright one, by the axis it looks along; a slope of its roof; the skin of a rock.
    Level,
    Upright(u8),
    Slope(u8),
    Stone,
}

#[derive(Clone, Copy)]
struct Met {
    t: f32,
    i: u32,
    side: Side,
}

impl Met {
    fn key(&self) -> u32 {
        2 + self.i * 16 + match self.side { Side::Level => 0, Side::Upright(k) => 1 + u32::from(k), Side::Slope(k) => 4 + u32::from(k), Side::Stone => 3 }
    }
}

/// Somebody or something as a true shape.
struct Figure<'s> {
    /// A thing of a room (props.rs).
    thing: bool,
    m: Model,
    look: Look<'s>,
    /// His number and one, 0 if it is nobody who lives.
    who: u16,
    given: bool,
    /// How far away its middle is, and for its own eye.
    far: f32,
    as_near: f32,
    rect: Rect,
    /// Every solid of it.
    rects: Vec<Rect>,
    /// Where the ground may be dark because of it.
    dark: Option<Rect>,
    /// The camera as the model has it, and from how far on its lines of sight begin: the rounding of numbers grows with the way.
    eye: V,
    begin: f32,
}

/// A frond of a palm from above: a rib with leaflets to both sides, bent as it hangs.
struct Plume {
    z: f32,
    /// Along its rib, in the picture, and half its width there.
    at: [[f32; 2]; 4],
    half: [f32; 4],
    size: usize,
    paint: [[f32; 3]; 3],
    haze: [f32; 3],
}

enum Thing {
    Grown(Grown),
    Plume(Plume),
}

struct Smoke {
    at: V,
    r: f32,
    rect: Rect,
}

/// What may be in one square of the picture.
#[derive(Clone, Default)]
struct List {
    wanted: bool,
    solids: Vec<u32>,
    figures: Vec<u32>,
    darkens: Vec<u32>,
    grown: Vec<(f32, u32)>,
}

/// The light of a dark hour and of dark rooms, as in lamplight.rs.
struct Night {
    lamps: Vec<Reaches>,
    burn: Vec<HouseLamp>,
    gain: Option<f32>,
    outside: V,
    sky: V,
    dark: f32,
}

/// The ground at one point in [`EVERY`].
#[derive(Clone, Copy)]
struct Node {
    t: f32,
    turf: Turf,
    sod: Sod,
}

struct Scene<'a> {
    game: &'a Battle,
    style: &'a Style,
    frame: Frame,
    yaw: f32,
    solids: Vec<Stood>,
    figures: Vec<Figure<'a>>,
    things: Vec<Thing>,
    smoke: Vec<Smoke>,
    lists: Vec<List>,
    net: Vec<Option<Node>>,
    night: Option<Night>,
    tone: Tone,
    /// The highest the land rises about the camera.
    high: f32,
    /// Whether the wall of the zone may be in the picture.
    walled: bool,
    /// Only who is seen matters, or how far everything is: no point has to be smooth, and for the second none has a colour.
    truth: bool,
    blind: bool,
}

/// What a scene is made for.
#[derive(Clone, Copy, PartialEq)]
enum For {
    Picture,
    Who,
    Metres,
}

/// One finished square.
struct Done {
    rgb: Vec<[u8; 3]>,
    whose: Vec<u16>,
    far: Vec<f32>,
    /// Of the points of faces whose they are, by the number of the figure and one; empty where there are none.
    faces: Vec<u32>,
}

/// A point of the ground, of something built or of the sky.
#[derive(Clone, Copy)]
struct Point {
    c: [u8; 3],
    t: f32,
    /// What it belongs to: points of another one beside it make an edge. 0 the land, 1 the sky.
    key: u32,
}

/// The key of a point that is not painted yet.
const NONE: u32 = u32::MAX;
/// So much (of 255) the points about one may differ and still say what it is.
const ALIKE: u8 = 12;

/// The corner above and to the left of a point, among those the grass is asked about at, and how far on the way to the next it lies.
fn corner(x: f32, y: f32) -> (usize, f32, f32) {
    let (u, v) = (x / EVERY as f32, y / EVERY as f32);
    let (i, j) = ((u as usize).min(W / EVERY - 1), (v as usize).min(H / EVERY - 1));
    (j * (W / EVERY + 1) + i, u - i as f32, v - j as f32)
}

/// What a point is by the four about it, if all are ground and look nearly alike. What is built has lines as thin as a point, and is painted whole.
/// `corners`: those at its corners are known, not those at its sides.
fn between(all: &[Point], i: usize, corners: bool) -> Option<Point> {
    let (x, y) = (i % PART, i / PART);
    if x == 0 || y == 0 || x + 1 == PART || y + 1 == PART {
        return None;
    }
    let four = if corners { [i - PART - 1, i - PART + 1, i + PART - 1, i + PART + 1] } else { [i - PART, i - 1, i + 1, i + PART] }.map(|i| &all[i]);
    let (mut lo, mut hi, mut sum, mut t) = ([255u8; 3], [0u8; 3], [0u16; 3], [f32::INFINITY, 0.0, 0.0]);
    for p in four {
        if p.key != 0 {
            return None;
        }
        (0..3).for_each(|k| (lo[k], hi[k], sum[k]) = (lo[k].min(p.c[k]), hi[k].max(p.c[k]), sum[k] + u16::from(p.c[k])));
        t = [t[0].min(p.t), t[1].max(p.t), t[2] + p.t];
    }
    ((0..3).all(|k| hi[k] - lo[k] <= ALIKE) && t[1] < t[0] * 1.03).then(|| Point { c: sum.map(|v| (v / 4) as u8), t: t[2] / 4.0, key: 0 })
}

fn squares(r: &Rect) -> impl Iterator<Item = usize> {
    let part = |v: f32, most: usize| ((v.max(0.0) / PART as f32) as usize).min(most - 1);
    let (a, b, c, d) = (part(r[0], PARTS.0), part(r[1], PARTS.1), part(r[2], PARTS.0), part(r[3], PARTS.1));
    (b..=d).flat_map(move |y| (a..=c).map(move |x| y * PARTS.0 + x))
}

impl<'a> Scene<'a> {
    fn of(game: &'a Battle, cam: &AirCam, frame: Frame, style: &'a Style, truth: bool) -> Self {
        Scene::made(game, cam, frame, style, if truth { For::Who } else { For::Picture })
    }

    fn made(game: &'a Battle, cam: &AirCam, frame: Frame, style: &'a Style, what: For) -> Self {
        let (truth, people) = (what != For::Picture, what == For::Who);
        game.outdoors.prepare(style, game.config.detailed);
        let mut s = Scene { game, style, frame, yaw: cam.yaw, solids: Vec::new(), figures: Vec::new(), things: Vec::new(), smoke: Vec::new(), lists: vec![List { wanted: !people, ..List::default() }; PARTS.0 * PARTS.1], net: Vec::new(), night: None, tone: Tone::new(), high: 0.0, walled: false, truth, blind: what == For::Metres };
        s.figures = s.people_and_things(people);
        if people {
            for f in &s.figures {
                squares(&f.rect).for_each(|k| s.lists[k].wanted = true);
            }
            if s.figures.is_empty() {
                return s;
            }
        }
        let (blocks, plants) = s.about();
        s.solids = blocks.par_iter().filter_map(|i| s.stood(*i)).collect();
        s.things = s.grows(&blocks, &plants);
        let part = if cam.tube == THERMAL { night_sights::SMOKE_HIDES } else { 1.0 };
        s.smoke = game.clouds.iter().map(|c| (c.at, c.radius() * part)).filter(|(at, r)| *r > 0.05 && dot(sub(*at, frame.at), sub(*at, frame.at)) < FAR * FAR).filter_map(|(at, r)| Some(Smoke { at, r, rect: frame.holds_ball(at, r * TORN * 1.1)? })).collect();
        s.lay_out();
        s.high = s.highest();
        s.walled = game.zone.r - (frame.at[0] - game.zone.x).hypot(frame.at[2] - game.zone.z) < outdoors::LAND_ENDS_M;
        s.net = s.asks_the_grass();
        s.night = if cam.tube == THERMAL || truth { None } else { s.darkness(cam) };
        s
    }

    fn eye(&self) -> View<'a> {
        View { game: self.game, eye: self.frame.at, yaw: self.yaw, focal: self.frame.focal, horizon: H as f32 / 2.0, rgb: Vec::new(), fars: None, wants: None, worn: None, style: Some(*self.style), gloom: None }
    }

    /// The numbers of the blocks and of the bushes in the squares of the island that may be in the picture.
    fn about(&self) -> (Vec<u32>, Vec<u32>) {
        let (game, n) = (self.game, self.game.cells_across() as i32);
        let reach = (BUILT_M / CELL) as i32 + 1;
        let (mx, mz) = ((self.frame.at[0] / CELL).floor() as i32, (self.frame.at[2] / CELL).floor() as i32);
        let rows: Vec<(Vec<u32>, Vec<u32>)> = ((mz - reach).max(0)..(mz + reach + 1).min(n)).into_par_iter().map(|cz| {
            let (mut blocks, mut plants) = (Vec::new(), Vec::new());
            for cx in (mx - reach).max(0)..=(mx + reach).min(n - 1) {
                let (x, z) = ((cx as f32 + 0.5) * CELL, (cz as f32 + 0.5) * CELL);
                if (x - self.frame.at[0]).hypot(z - self.frame.at[2]) > BUILT_M {
                    continue;
                }
                // Whatever stands there is no higher than this; a works has storeys below its ground.
                let y = game.land.surface(x, z);
                let low = if game.in_works() { 30.0 } else { 6.0 };
                if self.frame.holds([x - CELL, y - low, z - CELL], [x + CELL, y + 24.0, z + CELL]).is_none() {
                    continue;
                }
                blocks.extend_from_slice(game.grid_at(cx as usize, cz as usize));
                if let Some(g) = &game.green {
                    plants.extend_from_slice(&g.grid[(cz * n + cx) as usize]);
                }
            }
            (blocks, plants)
        }).collect();
        let (mut blocks, mut plants) = (Vec::new(), Vec::new());
        for (b, p) in rows {
            blocks.extend(b);
            plants.extend(p);
        }
        for all in [&mut blocks, &mut plants] {
            all.sort_unstable();
            all.dedup();
        }
        (blocks, plants)
    }

    fn stood(&self, i: u32) -> Option<Stood> {
        let (game, b) = (self.game, &self.game.blocks[i as usize]);
        let (mut lo, mut hi) = ([b.lo[0], b.y[0], b.lo[1]], [b.hi[0], b.y[1], b.hi[1]]);
        match b.solid {
            Solid::Leaves | Solid::Trunk if game.green.is_some() => return None,
            // The slabs of a pitched roof are drawn with the one it stands on.
            Solid::Slope => return None,
            Solid::Glass if game.homes.is_none() && game.broken.contains(&i) => return None,
            Solid::Roof => if let Some(h) = game.homes.as_ref().and_then(|h| h.design(i)) { hi[1] = hi[1].max(h.top) },
            Solid::Door => {
                let l = game.leaf_as_it_stands(i)?;
                let end = [l.hinge[0] + l.along[0] * l.wide, l.hinge[1] + l.along[1] * l.wide];
                let edge = |k: usize| (l.hinge[k].min(end[k]) - 0.05, l.hinge[k].max(end[k]) + 0.05);
                ((lo[0], hi[0]), (lo[2], hi[2])) = (edge(0), edge(1));
            }
            _ => {}
        }
        let rect = self.frame.holds(lo, hi)?;
        let off = [0, 1, 2].map(|k| (lo[k] - self.frame.at[k]).max(self.frame.at[k] - hi[k]).max(0.0));
        Some(Stood { i, lo, hi, kind: b.solid, rect, near: dot(off, off).sqrt() })
    }

    /// Everybody and everything with a shape of its own, the farthest first. `people`: only who lives.
    fn people_and_things(&self, people: bool) -> Vec<Figure<'a>> {
        let eye = self.eye();
        let cards: Vec<Standing> = eye.cards();
        let mut all: Vec<Figure> = cards.par_iter().enumerate().filter(|(_, c)| !people || matches!(c.what, What::Person(..))).filter_map(|(n, c)| self.figure(&eye, n, c)).collect();
        all.sort_by(|a, b| b.far.total_cmp(&a.far));
        all
    }

    fn figure(&self, eye: &View, n: usize, c: &Standing) -> Option<Figure<'a>> {
        let f = &self.frame;
        let reach = match c.what { What::Plane(_) => 24.0, What::Canopy(..) => 14.0, _ => c.half.max(0.6) + 2.0 };
        f.holds_ball([c.x, c.y + 0.8, c.z], reach + 6.0)?;
        let d = sub([c.x, c.y + 0.8, c.z], f.at);
        let far = dot(d, d).sqrt().max(0.3);
        let mut m = eye.model_of(n, c, far / f.focal)?;
        // It asks for a level eye before it. One as far off as shadows are drawn from, through which a point is as large as it really is.
        let as_near = far.clamp(1.5, AS_NEAR_M);
        let yaw = if d[0].hypot(d[2]) < 0.05 { self.yaw } else { d[0].atan2(d[2]) };
        let look = Look { eye: [c.x - as_near * yaw.sin(), c.y + 1.0, c.z - as_near * yaw.cos()], yaw, focal: f.focal * as_near / far, horizon: H as f32 / 2.0, style: self.style };
        m.seen_from(&look, &|p| eye.sunny(p));
        if let What::Prop(p) = c.what {
            eye.dresses_prop(p, &mut m);
        }
        let rects: Vec<Rect> = m.all.iter().map(|s| {
            let [a, b] = s.ends.map(|(p, r)| (m.world(p), r));
            let at = |k: usize| ((a.0[k] - a.1).min(b.0[k] - b.1), (a.0[k] + a.1).max(b.0[k] + b.1));
            let k = [at(0), at(1), at(2)];
            f.holds(k.map(|v| v.0), k.map(|v| v.1)).unwrap_or([0.0, 0.0, -1.0, -1.0])
        }).collect();
        let seen = |r: &&Rect| r[2] > 0.0;
        let rect = rects.iter().filter(seen).copied().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]);
        // Its shadow lies away from the sun.
        let s = self.style.sun;
        let long = (m.tall / s[1].max(0.05)).min(6.0);
        let (from, to) = (m.at, [m.at[0] - s[0] * long, m.at[1], m.at[2] - s[2] * long]);
        // Of a thing only the patches under it darken the ground: as far as they reach, and nowhere if it has none.
        let dark = if matches!(c.what, What::Prop(_)) {
            let patches = m.dark.iter().map(|d| ([d.from[0].min(d.to[0]) - d.wide, d.from[1].min(d.to[1]) - d.wide], [d.from[0].max(d.to[0]) + d.wide, d.from[1].max(d.to[1]) + d.wide]));
            patches.reduce(|a, b| ([a.0[0].min(b.0[0]), a.0[1].min(b.0[1])], [a.1[0].max(b.1[0]), a.1[1].max(b.1[1])])).and_then(|(lo, hi)| f.holds([m.at[0] + lo[0], m.at[1] - 0.5, m.at[2] + lo[1]], [m.at[0] + hi[0], m.at[1] + 0.5, m.at[2] + hi[1]]))
        } else {
            f.holds([from[0].min(to[0]) - 2.2, from[1] - 0.6, from[2].min(to[2]) - 2.2], [from[0].max(to[0]) + 2.2, from[1] + 0.6, from[2].max(to[2]) + 2.2])
        };
        if rect.is_none() && dark.is_none() {
            return None;
        }
        let (who, given) = match c.what { What::Person(f, i) => (i as u16 + 1, self.game.given_away(f)), _ => (0, false) };
        let eye_there = m.turn(sub(f.at, m.at));
        let round = m.all.iter().flat_map(|s| s.ends).map(|(p, r)| dot(p, p).sqrt() + r).fold(0.0, f32::max);
        Some(Figure { thing: matches!(c.what, What::Prop(_)), look, who, given, far, as_near, rect: rect.unwrap_or([0.0, 0.0, -1.0, -1.0]), rects, dark, eye: eye_there, begin: (dot(eye_there, eye_there).sqrt() - round - 0.5).max(0.0), m })
    }

    /// Trees and bushes as the small pictures they are made of, turned to the camera.
    fn grows(&self, blocks: &[u32], plants: &[u32]) -> Vec<Thing> {
        let (game, f) = (self.game, &self.frame);
        let Some(green) = &game.green else { return Vec::new() };
        let view = self.eye();
        let (sunny, hazy) = (|at: [f32; 3]| view.sunny(at), |c: [f32; 3], far: f32| view.lit(c, far, f32::INFINITY));
        let lines: Vec<u32> = (0..=W as u32).collect();
        let over = (f.at[1] - game.land.surface(f.at[0], f.at[2])).max(0.0);
        let eye = Eye { at: f.at, yaw: self.yaw, focal: f.focal, horizon: H as f32 / 2.0, wide: W, high: H, style: *self.style, sunny: &sunny, hazy: &hazy, lines: &lines, reach: f32::INFINITY, tilted: Some(Tilted { right: f.right, up: f.up, ahead: f.ahead, over, bent: f.bent }), detailed: game.config.detailed && !self.truth, wind: game.step as f32 * super::STEP_S };
        let sun = eye.sun();
        let wanted = |r: Option<Rect>| r.is_some_and(|r| !self.truth || squares(&r).any(|k| self.lists[k].wanted));
        let trees = blocks.par_iter().filter(|i| game.blocks[**i as usize].solid == Solid::Leaves).flat_map_iter(|i| {
            let b = &game.blocks[*i as usize];
            let trunk = (*i > 0).then(|| &game.blocks[*i as usize - 1]).filter(|t| t.solid == Solid::Trunk);
            let low = trunk.map_or(b.y[0], |t| t.y[0]);
            let mut out: Vec<Grown> = Vec::new();
            let mut all: Vec<Thing> = Vec::new();
            if wanted(f.holds([b.lo[0] - 1.5, low.min(b.y[0] - 2.6), b.lo[1] - 1.5], [b.hi[0] + 1.5, b.y[1] + 1.5, b.hi[1] + 1.5])) {
                eye.tree(&sun, &game.land, trunk, b, &mut out);
                if crown_of(&game.land, b, true) == 2 {
                    self.palm(&eye, sun.to, b, &mut all);
                }
            }
            all.extend(out.into_iter().map(Thing::Grown));
            all
        });
        let bushes = plants.par_iter().flat_map_iter(|i| {
            let p = &green.plants[*i as usize];
            let mut out: Vec<Grown> = Vec::new();
            if wanted(f.holds_ball([p.x, p.y + p.high * 0.5, p.z], p.r.max(p.high) * 1.5)) {
                eye.bush(&sun, &game.land, p, game.land.cover(p.x, p.z) == super::land::Cover::Forest, &mut out);
            }
            out.into_iter().map(Thing::Grown)
        });
        let grass = if self.truth || !game.config.close { Vec::new() } else { eye.grass_from_the_air(green, &game.land) };
        trees.chain(bushes).chain(grass.into_par_iter().map(Thing::Grown)).collect()
    }

    /// The fronds of a palm, coloured by the same dice as from the side.
    fn palm(&self, eye: &Eye, sun: V, b: &Block, out: &mut Vec<Thing>) {
        let (style, f) = (self.style, &self.frame);
        let (cx, cz, middle) = ((b.lo[0] + b.hi[0]) / 2.0, (b.lo[1] + b.hi[1]) / 2.0, (b.y[0] + b.y[1]) / 2.0);
        let mut dice = Dice::at(style.seed ^ 27, cx, cz);
        let tone = [dice.next(), dice.next()];
        let base = mix([88.0, 110.0, 54.0], [106.0, 120.0, 62.0], tone[0]);
        let base = if tone[1] > 0.93 { mix(base, [140.0, 112.0, 56.0], 0.45) } else { base };
        let (open, h) = ((eye.sunny)([cx, middle, cz]), heart(b));
        for frond in fronds(b) {
            let old = frond.hangs == 2;
            let base = if old { mix(base, [146.0, 116.0, 66.0], dice.within(0.3, 0.95)) } else { let by = dice.within(0.88, 1.12); base.map(|v| v * by) };
            let [far_out, lift, drop] = HANGS[frond.hangs];
            let there = [0.0f32, 0.34, 0.68, 1.0].map(|s| f.place([h[0] + frond.way[0] * s * far_out * frond.long, h[1] + (lift * s - drop * s * s) * frond.long, h[2] + frond.way[1] * s * far_out * frond.long]));
            if there.iter().any(|p| p[2] < 0.4) {
                continue;
            }
            let half = there.map(|p| 0.30 * frond.long * if f.bent.is_some() { f.points_to_a_metre([h[0], h[1], h[2]]) } else { f.focal / p[2] });
            let long: f32 = there.windows(2).map(|p| (p[1][0] - p[0][0]).hypot(p[1][1] - p[0][1])).sum();
            let z = there.iter().map(|p| p[2]).sum::<f32>() / 4.0;
            let (k, haze) = eye.haze(z);
            let base = [0, 1, 2].map(|c| base[c] * style.leaf[c] * k[c]);
            let falls = frond.way[0] * style.sun[0] + frond.way[1] * style.sun[2];
            let (sunlight, sky) = (open * (if old { 0.45 } else { 0.8 } + 0.3 * falls), if old { 0.75 } else { 1.0 });
            // The leaflets of one side look to the sun and those of the other away from it.
            let (dx, dy) = (there[3][0] - there[0][0], there[3][1] - there[0][1]);
            let across = (sun[0] * dy + sun[1] * dx) / dx.hypot(dy).max(1e-3) * 0.62;
            let face = 0.42 + 0.3 * sun[2].max(0.0) + 0.3 * (-sun[2]).max(0.0);
            let paint = [
                [0, 1, 2].map(|c| base[c] * (style.skylight[c] * sky * 0.86 + style.sunlight[c] * sunlight * (face - across + 0.3)) * 1.8),
                [0, 1, 2].map(|c| base[c] * style.sunlight[c] * sunlight * across * 2.0 * 1.8),
                [0, 1, 2].map(|c| base[c] * style.skylight[c] * sky * 0.5 * 1.8),
            ];
            let points = (plume().sizes[0].h as f32 / long.max(1.0)).max(plume().sizes[0].w as f32 / (2.0 * half[1]).max(1.0));
            out.push(Thing::Plume(Plume { z, at: there.map(|p| [p[0], p[1]]), half, size: ((points.max(1.0).log2() + 0.35) as usize).min(plume().sizes.len() - 1), paint, haze }));
        }
    }

    /// Says for every square what may be in it.
    fn lay_out(&mut self) {
        let mut lists = std::mem::take(&mut self.lists);
        let mut near: Vec<u32> = (0..self.solids.len() as u32).collect();
        near.sort_unstable_by(|a, b| self.solids[*a as usize].near.total_cmp(&self.solids[*b as usize].near).then(a.cmp(b)));
        for i in near {
            squares(&self.solids[i as usize].rect).filter(|k| lists[*k].wanted).collect::<Vec<_>>().into_iter().for_each(|k| lists[k].solids.push(i));
        }
        for (i, f) in self.figures.iter().enumerate() {
            if f.rect[2] > 0.0 {
                squares(&f.rect).for_each(|k| lists[k].figures.push(i as u32));
            }
            if let Some(dark) = &f.dark {
                squares(dark).for_each(|k| lists[k].darkens.push(i as u32));
            }
        }
        for (i, t) in self.things.iter().enumerate() {
            let rect = t.rect();
            if rect[0] < W as f32 && rect[1] < H as f32 && rect[2] > 0.0 && rect[3] > 0.0 {
                squares(&rect).for_each(|k| lists[k].grown.push((t.z(), i as u32)));
            }
        }
        self.lists = lists;
    }

    fn highest(&self) -> f32 {
        // Its slopes are gentle: a look every 16 m misses little, and that is added.
        let n = (FAR / 16.0) as i32;
        let at = self.frame.at;
        (0..(2 * n + 1).pow(2)).map(|k| (at[0] + (k % (2 * n + 1) - n) as f32 * 16.0, at[2] + (k / (2 * n + 1) - n) as f32 * 16.0)).map(|(x, z)| self.game.land.surface(x, z)).fold(0.0, f32::max) + 6.0
    }

    /// Where a line of sight meets the land or the water, if that is nearer than `most`.
    fn on_land(&self, d: V, most: f32) -> Option<f32> {
        let (o, land) = (self.frame.at, &self.game.land);
        let flat = d[0].hypot(d[2]);
        let over = |t: f32| {
            let (x, y, z) = (o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t);
            let bed = land.surface(x, z);
            let high = y - bed;
            // Far woods are one dark skin over the land.
            if t * flat > 290.0 && high < outdoors::CANOPY_HIGH_M { high - outdoors::canopy(self.game, x, z, bed, t * flat) } else { high }
        };
        // Above the highest land about nothing has to be asked.
        let mut t = if d[1] < 0.0 { ((self.high - o[1]) / d[1]).clamp(0.0, (FAR - 20.0) / flat.max(1e-3)) } else { 0.0 };
        let (mut before, mut was) = (0.0f32, o[1]);
        let falls = 1.0 / ((-d[1]).max(0.0) + 0.75 * flat + 0.02);
        loop {
            if t * flat > outdoors::LAND_ENDS_M || before > most {
                return None;
            }
            let high = over(t);
            if high <= 0.0 {
                if t <= 0.0 {
                    return Some(NEAR);
                }
                // Between the last two places, ever nearer.
                let (mut a, mut b, mut ha, mut hb) = (before, t, was.max(1e-3), high.min(-1e-6));
                for _ in 0..5 {
                    let m = a + (b - a) * (ha / (ha - hb)).clamp(0.05, 0.95);
                    let h = over(m);
                    if h > 0.0 { (a, ha) = (m, h) } else { (b, hb) = (m, h.min(-1e-6)) }
                    if b - a < 0.004 * (1.0 + 0.02 * b) {
                        break;
                    }
                }
                let t = a + (b - a) * ha / (ha - hb);
                return (t < most).then_some(t.max(NEAR));
            }
            if d[1] >= 0.0 && o[1] + d[1] * t > 130.0 {
                return None;
            }
            (before, was) = (t, high);
            // The tops of a far wood are steep: no step goes over one of them.
            let step = if t * flat > 270.0 && high < 40.0 { (high * 0.2).max(1.0) } else { high * falls };
            t += step.max(0.04 + 0.004 * t);
        }
    }

    /// The same by what was met at the four corners about a point, if they lie on one piece of land: then only a little has to be corrected.
    fn on_this_land(&self, d: V, x: f32, y: f32) -> Option<f32> {
        if d[1] > -0.2 {
            return None;
        }
        let (k, u, v) = corner(x, y);
        let wide = W / EVERY + 1;
        let [a, b, c, e] = [k, k + 1, k + wide, k + wide + 1].map(|k| self.net[k].as_ref().map_or(0.0, |n| n.t));
        let (lo, hi) = (a.min(b).min(c).min(e), a.max(b).max(c).max(e));
        if lo <= NEAR || hi > lo * 1.25 + 0.5 || hi > FAR * 0.8 {
            return None;
        }
        // On a plane it is the distance turned over that goes evenly across the picture.
        let between = |a: f32, b: f32, t: f32| a + (b - a) * t;
        let mut t = 1.0 / between(between(1.0 / a, 1.0 / b, u), between(1.0 / c, 1.0 / e, u), v);
        let (o, land) = (self.frame.at, &self.game.land);
        let (mut falls, mut last) = (-d[1], None::<(f32, f32)>);
        for _ in 0..4 {
            let high = o[1] + d[1] * t - land.surface(o[0] + d[0] * t, o[2] + d[2] * t);
            if high.abs() < 0.003 + 0.0002 * t {
                return Some(t);
            }
            if let Some((was, at)) = last {
                let by = (was - high) / (t - at);
                if by > 0.1 { falls = by }
            }
            last = Some((high, t));
            t += high / falls;
        }
        None
    }

    /// What grows on the ground at one point in [`EVERY`], with the colours the painter in view.rs gives it.
    fn asks_the_grass(&self) -> Vec<Option<Node>> {
        let wide = W / EVERY + 1;
        (0..wide * (H / EVERY + 1)).into_par_iter().map_init(|| self.eye(), |view, k| {
            let (x, y) = (k % wide * EVERY, k / wide * EVERY);
            let near = |v: usize, most: usize| [(v.max(1) - 1) / PART, (v / PART).min(most - 1)];
            if !near(y, PARTS.1).iter().any(|b| near(x, PARTS.0).iter().any(|a| self.lists[b * PARTS.0 + a].wanted)) {
                return None;
            }
            let d = self.frame.ray(x as f32, y as f32);
            let t = self.on_land(d, f32::INFINITY)?;
            Some(self.node(view, d, t))
        }).collect()
    }

    fn node(&self, view: &View, d: V, t: f32) -> Node {
        let p = add(self.frame.at, mul(d, t));
        let Some(green) = self.game.green.as_ref().filter(|_| !self.blind) else { return Node { t, turf: Turf::default(), sod: Sod::default() } };
        let turf = Turf::at(green, &self.game.land, self.style, p[0], p[2], t);
        Node { t, turf, sod: view.sod(&turf, p[0], p[2], t, f32::INFINITY) }
    }

    fn darkness(&self, cam: &AirCam) -> Option<Night> {
        let (game, at) = (self.game, self.frame.at);
        if !game.knows_the_dark() {
            return None;
        }
        let dark = game.config.dark.clamp(0.0, 1.0);
        let far = |l: &Lamp| dot(sub(l.at, at), sub(l.at, at));
        let mut lamps: Vec<Lamp> = game.lamps().into_iter().filter(|l| far(l) < 150.0 * 150.0).collect();
        // In full daylight a lamp shows only what is in a dim room.
        lamps.retain(|l| dark > 0.0 || game.homes.as_ref().is_some_and(|h| h.house_at(l.at).is_some()));
        lamps.sort_by(|a, b| far(a).total_cmp(&far(b)));
        lamps.truncate(MOST);
        let light = outside(dark);
        Some(Night {
            lamps: lamps.into_iter().map(|l| Reaches::of(game, l, false)).collect(),
            burn: if dark > 0.0 { game.house_lamps.outside_near(at, 150.0, game.step) } else { Vec::new() },
            gain: (cam.tube > 0 && tube(cam.tube).gain > 1.0 && dark > 0.0).then(|| tube(cam.tube).gain),
            outside: [0.78f32, 0.92, 1.24].map(|v| (1.0 + (v - 1.0) * dark) * light),
            sky: if game.config.graded { [0.16f32, 0.19, 0.27] } else { [0.05f32, 0.065, 0.11] }.map(|v| v.powf(dark)),
            dark,
        })
    }

    /// All squares, each for itself.
    fn parts(&self) -> Vec<Option<Done>> {
        let first: Vec<Option<Vec<Point>>> = self.lists.par_iter().enumerate().map(|(k, l)| l.wanted.then(|| self.stands_in(k))).collect();
        first.par_iter().enumerate().map(|(k, own)| own.as_ref().map(|own| self.finishes(k, own, &first))).collect()
    }

    /// The ground, the sky and all that is built in one square.
    fn stands_in(&self, k: usize) -> Vec<Point> {
        let mut brush = Brush::new(self.eye());
        let (x0, y0) = ((k % PARTS.0 * PART) as f32, (k / PARTS.0 * PART) as f32);
        let mut all = vec![Point { c: [0; 3], t: 0.0, key: NONE }; PART * PART];
        // First every second point of every second row, then those in the middle of four of them, then the rest: where those about one say nearly the same,
        // it is that. Smooth ground is asked about at a quarter of its points.
        for (right, down) in [(0, 0), (1, 1), (1, 0), (0, 1)] {
            for i in (down..PART).step_by(2).flat_map(|y| (right..PART).step_by(2).map(move |x| y * PART + x)) {
                let known = if right + down == 0 { None } else { between(&all, i, right == down) };
                all[i] = self.point(&mut brush, &self.lists[k], x0 + (i % PART) as f32 + 0.5, y0 + (i / PART) as f32 + 0.5, known, &[]);
            }
        }
        all
    }

    /// `between`: what this point is if it belongs to the same as those about it. `beside`: points so near that whatever belongs to the same as one of them
    /// has its colour.
    fn point(&self, brush: &mut Brush, list: &List, x: f32, y: f32, between: Option<Point>, beside: &[Point]) -> Point {
        let d = self.frame.ray(x, y);
        let by = d.map(|v| 1.0 / if v.abs() < 1e-9 { 1e-9f32.copysign(v) } else { v });
        let (mut best, mut panes, mut n): (Option<Met>, [Option<Met>; 4], usize) = (None, [None; 4], 0);
        for i in &list.solids {
            let s = &self.solids[*i as usize];
            let most = best.map_or(f32::INFINITY, |b| b.t);
            if s.near > most {
                break;
            }
            if x < s.rect[0] || x > s.rect[2] || y < s.rect[1] || y > s.rect[3] {
                continue;
            }
            let Some(met) = self.meets(s, d, by, most) else { continue };
            if s.kind != Solid::Glass {
                best = Some(met);
            } else if n < 4 {
                panes[n] = Some(met);
                n += 1;
            }
        }
        if let Some(b) = between.filter(|b| n == 0 && best.as_ref().is_none_or(|met| b.t < met.t * 0.98)) {
            return b;
        }
        let land = if self.game.in_works() && best.is_some() {
            None
        } else {
            let most = best.map_or(f32::INFINITY, |b| b.t);
            match self.on_this_land(d, x, y) { Some(t) => (t < most).then_some(t), None => self.on_land(d, most) }
        };
        if let Some(p) = beside.iter().find(|p| n == 0 && p.key == match (land, &best) { (Some(_), _) => 0, (None, Some(met)) => met.key(), _ => 1 }) {
            return *p;
        }
        let mut point = match (land, best) {
            (Some(t), _) => Point { c: if self.blind { [0; 3] } else { self.ground(brush, d, t, x, y, !list.solids.is_empty()) }, t, key: 0 },
            (None, Some(met)) => Point { c: if self.blind { [0; 3] } else { self.built(brush, &met, d, [0; 3]) }, t: met.t, key: met.key() },
            _ => Point { c: if self.blind { [0; 3] } else { ink(self.game.outdoors.sky(self.style, d, self.game.config.detailed)) }, t: f32::INFINITY, key: 1 },
        };
        panes[..n].sort_by(|a, b| b.map_or(0.0, |m| m.t).total_cmp(&a.map_or(0.0, |m| m.t)));
        for met in panes[..n].iter().flatten().filter(|m| !self.blind && m.t < point.t) {
            point.c = self.built(brush, met, d, point.c);
            point.key ^= met.i << 5;
        }
        point
    }

    /// Where a line of sight meets something built, nearer than `most`.
    fn meets(&self, s: &Stood, d: V, by: V, most: f32) -> Option<Met> {
        let o = self.frame.at;
        let within = |lo: V, hi: V| {
            let (mut near, mut far, mut axis) = (f32::NEG_INFINITY, f32::INFINITY, 0);
            for k in 0..3 {
                let (a, b) = ((lo[k] - o[k]) * by[k], (hi[k] - o[k]) * by[k]);
                if a.min(b) > near {
                    (near, axis) = (a.min(b), k);
                }
                far = far.min(a.max(b));
            }
            (near <= far && far > 0.0).then_some((near, axis))
        };
        let (near, axis) = within(s.lo, s.hi)?;
        if near > most {
            return None;
        }
        let boxed = |(near, axis): (f32, usize)| (near > 0.0 && near < most).then_some(Met { t: near, i: s.i, side: if axis == 1 { Side::Level } else { Side::Upright((axis / 2) as u8) } });
        let homes = self.game.homes.as_ref();
        match s.kind {
            Solid::Rock => match homes.and_then(|h| h.rock(s.i)) {
                Some(rock) => rock.meets(o, d).filter(|m| m.t < most).map(|m| Met { t: m.t, i: s.i, side: Side::Stone }),
                None => boxed((near, axis)),
            },
            Solid::Door => self.game.meets_a_leaf(s.i, o, d, false).filter(|t| *t > 0.0 && *t < most).map(|t| Met { t, i: s.i, side: Side::Upright(0) }),
            Solid::Roof => {
                let Some(home) = homes.and_then(|h| h.design(s.i)).filter(|h| !h.planes.is_empty()) else { return boxed((near, axis)) };
                // Down through its sides, and not from below: there the slab is seen.
                let (mut t, mut out, mut which) = (0.0f32, f32::INFINITY, None);
                for (k, p) in home.planes.iter().enumerate() {
                    let (down, room) = (dot(p.n, d), p.c - dot(p.n, o));
                    if down.abs() < 1e-7 {
                        if room < 0.0 { out = -1.0 }
                    } else if down > 0.0 {
                        out = out.min(room / down);
                    } else if room / down >= t - 1e-3 {
                        (t, which) = (room / down, Some(k));
                    }
                }
                let b = &self.game.blocks[s.i as usize];
                let slab = within([b.lo[0], b.y[0], b.lo[1]], [b.hi[0], b.y[1], b.hi[1]]);
                let eaves = home.eaves - 0.01;
                let slope = which.filter(|_| t < out && t < most && o[1] + d[1] * t > eaves).map(|k| Met { t, i: s.i, side: Side::Slope(k as u8) });
                match (slope, slab.and_then(boxed)) {
                    // Its top is under the slopes: where numbers are rounded one meets it first.
                    (None, Some(m)) if m.side == Side::Level && d[1] < 0.0 => (0..home.planes.len()).filter(|k| home.planes[*k].slope).max_by(|a, b| { let off = |k: &usize| dot(home.planes[*k].n, add(o, mul(d, m.t))) - home.planes[*k].c; off(a).total_cmp(&off(b)) }).map(|k| Met { side: Side::Slope(k as u8), ..m }),
                    (Some(a), Some(b)) => Some(if a.t <= b.t + 0.02 { a } else { b }),
                    (a, b) => a.or(b),
                }
            }
            _ => boxed((near, axis)),
        }
    }

    /// The painter of view.rs paints upright lines; here it is given one that is a single point high and lies along this line of sight. `under`: what is
    /// seen where it lets something through.
    fn built(&self, brush: &mut Brush, met: &Met, d: V, under: [u8; 3]) -> [u8; 3] {
        let (style, b) = (self.style, &self.game.blocks[met.i as usize]);
        let flat = d[0].hypot(d[2]);
        let line = if flat < 1e-5 { Line { dx: self.yaw.sin(), dz: self.yaw.cos(), square: 1.0 } } else { Line { dx: d[0] / flat, dz: d[2] / flat, square: 1.0 } };
        let flat = flat.max(1e-5);
        // A point is as wide as it is on something so far away, whichever way one looks.
        (brush.view.focal, brush.view.horizon) = (self.frame.focal * flat, 0.5 + d[1] * self.frame.focal);
        let near = met.t * flat;
        let p = add(self.frame.at, mul(d, met.t));
        let homes = self.game.homes.as_ref();
        match met.side {
            Side::Slope(k) => {
                let Some(home) = homes.and_then(|h| h.design(met.i)) else { return under };
                let k = k as usize;
                // The slabs under it are steps: asked a step higher, they throw no stripes on it.
                let sun = brush.view.sun_on(style, None, false, [p[0], p[1] + if home.planes[k].slope { LAYER } else { 0.0 }, p[2]], home.planes[k].n);
                return ink(brush.view.lit(brush.view.roof_at(style, line, home, k, p, (near, d[1] / flat), sun), met.t, f32::INFINITY));
            }
            Side::Stone => {
                let Some(rock) = homes.and_then(|h| h.rock(met.i)) else { return under };
                let Some(m) = rock.meets(self.frame.at, d) else { return under };
                let sun = brush.view.sun_on(style, None, false, p, m.n);
                return ink(brush.view.lit(brush.view.stone_at(style, rock, m.face, m.edge, m.n, p, near, sun), met.t, f32::INFINITY));
            }
            _ => {}
        }
        (brush.out[0], brush.depth[0], brush.front[0]) = (under, f32::INFINITY, f32::INFINITY);
        let mut to = Canvas { out: &mut brush.out, whose: &mut brush.whose, depth: &mut brush.depth, front: &brush.front, wants: None };
        if met.side == Side::Level && b.solid != Solid::Glass {
            brush.view.built_flat(&mut to, line, near * 0.97, near * 1.03 + 1e-4, met.i, f32::INFINITY);
        } else {
            brush.view.built(&mut to, line, near, near + 1.0, met.i, f32::INFINITY);
        }
        brush.out[0]
    }

    /// Land, water, or the floor of a house on the land.
    fn ground(&self, brush: &mut Brush, d: V, t: f32, x: f32, y: f32, houses: bool) -> [u8; 3] {
        let (game, style, p) = (self.game, self.style, add(self.frame.at, mul(d, t)));
        let flat = (d[0].hypot(d[2]) * t).max(1e-3);
        if houses && game.homes.is_some() {
            let far = d[0].hypot(d[2]).max(1e-5);
            (brush.view.focal, brush.view.horizon) = (self.frame.focal * far, 0.5 + d[1] * self.frame.focal);
            let (mut over, front) = ([0.0f32; H], &brush.front);
            let line = if far < 2e-5 { Line { dx: self.yaw.sin(), dz: self.yaw.cos(), square: 1.0 } } else { Line { dx: d[0] / far, dz: d[2] / far, square: 1.0 } };
            brush.view.floor_on_earth(&mut brush.out, &mut over, line, p[1], t * far, 0..1, front, f32::INFINITY, &super::houses::Lately::new());
            if over[0] > 0.0 {
                return brush.out[0];
            }
        }
        (brush.view.focal, brush.view.horizon) = (self.frame.focal, H as f32 / 2.0);
        let node = self.node_at(&brush.view, d, t, x, y);
        let closed = node.as_ref().map_or(0.0, |n| if p[1] < 0.25 { 0.0 } else { (plants::step(0.08, 0.26, n.turf.grown) * (1.0 - plants::step(0.34, 0.5, n.turf.slope)) * 1.7).min(1.0) });
        let grass = node.as_ref().filter(|_| closed > 0.05).map(|n| self.grass(&n.sod, p, t, flat, -d[1]));
        if let Some(c) = grass.filter(|_| closed > 0.95) {
            return ink(c);
        }
        let rise = if flat > 288.0 { (p[1] - game.land.surface(p[0], p[2])).max(0.0) } else { 0.0 };
        // The cloth of bare rock hangs along its height: seen whole from above it would show as stripes, so there it is taken from farther off.
        let steep = node.as_ref().map_or(0.0, |n| plants::step(0.28, 0.5, n.turf.slope));
        brush.view.focal *= 1.0 - 0.75 * steep;
        let [c, light] = brush.view.earth(style, p[0], p[2], rise, true, &mut brush.kept);
        // What is rough on it is told by hills of its own instead.
        let c = if steep > 0.0 {
            let wide = t / self.frame.focal;
            let rough = [(0.3f32, 0.16f32), (1.1, 0.13), (3.7, 0.11)].iter().map(|(w, by)| (plants::hills(48, p[0] / w + 0.3 * p[1], p[2] / w) - 0.5) * 2.0 * by * plants::part_of(wide, *w)).sum::<f32>();
            c.map(|v| v * (1.0 + steep * rough))
        } else {
            c
        };
        let c = brush.view.lit([0, 1, 2].map(|k| c[k] * light[k]), t, f32::INFINITY);
        ink(grass.map_or(c, |g| mix(c, g, closed)))
    }

    /// What grows about a point of the picture, from the four asked about around it. Over the edge of a hill it is asked for itself.
    fn node_at(&self, view: &View, d: V, t: f32, x: f32, y: f32) -> Option<Node> {
        let wide = W / EVERY + 1;
        let (k, u, v) = corner(x, y);
        if let (Some(a), Some(b), Some(c), Some(e)) = (&self.net[k], &self.net[k + 1], &self.net[k + wide], &self.net[k + wide + 1]) {
            let (lo, hi) = (a.t.min(b.t).min(c.t).min(e.t), a.t.max(b.t).max(c.t).max(e.t));
            if hi < lo * 1.3 + 1.0 && t < hi * 1.05 && t > lo * 0.95 {
                return Some(Node { t, turf: a.turf.between(&b.turf, u).between(&c.turf.between(&e.turf, u), v), sod: a.sod.between(&b.sod, u).between(&c.sod.between(&e.sod, u), v) });
            }
        }
        Some(self.node(view, d, t))
    }

    /// A meadow from above: blades and what lies between them, tufts that stand out, and hollows where it is dark. `falls`: how steep one looks.
    fn grass(&self, sod: &Sod, p: V, t: f32, flat: f32, falls: f32) -> V {
        let [b0, b1, b2, r0, r1, r2, k0, k1, k2, h0, h1, h2, closed, _, tone, _] = sod.is;
        let (blades, mut root) = ([b0, b1, b2], [r0, r1, r2]);
        let [open, above, east, north] = self.game.outdoors.carpet(self.game, self.style, usize::from(flat > 38.0), p[0], p[2]);
        let game_detailed = self.game.config.detailed;
        // Metres of ground in a point of the picture.
        let wide = t / self.frame.focal / falls.max(0.05).sqrt();
        let (x, z) = (p[0], p[2]);
        let rough = |seed: u64, w: f32| { let part = plants::part_of(wide, w); if part > 0.0 { (plants::hills(seed, x / w, z / w) - 0.5) * 2.0 * part } else { 0.0 } };
        let (tiny, small) = (rough(38, 0.24), rough(39, 0.8));
        // Blades as the cloth of a lawn has them, and over it tufts whose tops catch the light; between them it is dark.
        let point = super::soils::Point { across: wide, along: wide, way: [1.0, 0.0] };
        let cloth = super::soils::cloth(super::soils::Soil::Turf).feel(x * 0.8 + z * 0.6, z * 0.8 - x * 0.6, point);
        let tuft = self.tuft(x, z, wide);
        let gaps = plants::step(0.1, 0.9, -0.5 * tiny - 0.6 * small) * (1.0 - tuft[0]);
        // With more detail a meadow is no lawn: it stands high in one place and is trodden in the next, by patches as wide as a man and as a room.
        let patchy = if game_detailed { 0.34 * rough(51, 0.5) + 0.34 * rough(52, 1.9) + 0.26 * rough(53, 6.3) } else { 0.0 };
        let light = (tone + 0.12 * tiny + 0.12 * small - 0.22 * gaps + patchy * 0.8).max(0.35) * (1.0 + (cloth.tone - 1.0) * 1.1);
        let blades = if patchy != 0.0 { let t = (0.9 * (rough(54, 3.1) + patchy)).clamp(0.0, 0.7); [0, 1, 2].map(|k| blades[k] + (sod.earth[1][k] * 0.72 - blades[k]) * t) } else { blades };
        let litter = &plants::tiles()[plants::LITTER].sizes;
        let points = (wide * litter[0].w as f32 / plants::LITTER_M).max(1.0) as u32;
        let size = &litter[(points.ilog2() as usize).min(litter.len() - 1)];
        let at = |v: f32, n: usize| outdoors::below(v * (n as f32 / plants::LITTER_M)) as i32 as usize & (n - 1);
        let [_, l, dry, green] = size.points[at(x, size.w) * size.h + at(z, size.h)].map(|v| f32::from(v) / 255.0);
        let (l, rest) = (l * tone * 1.55, (1.0 - dry - green).max(0.0));
        root = [0, 1, 2].map(|k| root[k] * 0.3 + 0.7 * l * (sod.earth[0][k] * rest + sod.earth[1][k] * dry + blades[k] * 1.5 * green));
        // One looks down between the blades: the steeper, the more of the ground one sees.
        let closed = if game_detailed { closed * (1.0 - 0.45 * plants::step(0.1, 0.5, -patchy)) } else { closed };
        let closed = closed.min(0.88) * (1.0 - 0.3 * falls.max(0.0) - 0.25 * gaps);
        // Slopes towards the sun are lighter.
        let s = self.style.sun;
        let leans = ((s[1] - s[0] * east - s[2] * north) / (1.0 + east * east + north * north).sqrt() / s[1]).clamp(0.4, 1.5);
        let kept = (sod.dark + (1.0 - sod.dark) * open * leans) * (0.45 + 0.55 * above);
        let [much, tip, dry, _] = tuft;
        let straw = sod.earth[1];
        let c = [0, 1, 2].map(|k| {
            let between = root[k] * (1.0 - closed) + blades[k] * light * closed;
            let blade = (blades[k] + (straw[k] * 0.8 - blades[k]) * dry) * tip * tone;
            (between * (1.0 - much) * (1.0 - 0.15 * much) + blade * much) * kept
        });
        [c[0] * k0 + h0, c[1] * k1 + h1, c[2] * k2 + h2]
    }
}

/// Tufts stand about so far apart.
const TUFT_M: f32 = 0.58;

impl Scene<'_> {
    /// The tuft about a place, looked at from above: how much of the place it covers, how light it is there, and how dry.
    fn tuft(&self, x: f32, z: f32, wide: f32) -> [f32; 4] {
        // So far off they are not told apart.
        let there = plants::part_of(wide, 0.5);
        if there <= 0.0 {
            return [0.0; 4];
        }
        let (i, j) = (outdoors::below(x / TUFT_M), outdoors::below(z / TUFT_M));
        let (a, b) = (if x / TUFT_M - i < 0.5 { -1.0 } else { 0.0 }, if z / TUFT_M - j < 0.5 { -1.0 } else { 0.0 });
        let (mut best, mut first) = ([0.0f32; 4], 0.0);
        for (i, j) in [(i + a, j + b), (i + a + 1.0, j + b), (i + a, j + b + 1.0), (i + a + 1.0, j + b + 1.0)] {
            let dice = sandbox_world::rng::hash2(self.style.seed ^ 46, i as i32, j as i32);
            let of = |shift: u32| (dice >> shift & 255) as f32 / 255.0;
            let (cx, cz, r, rank) = ((i + 0.2 + 0.6 * of(0)) * TUFT_M, (j + 0.2 + 0.6 * of(8)) * TUFT_M, TUFT_M * (0.45 + 0.55 * of(16)), of(24));
            let (u, v) = ((x - cx) / r, (z - cz) / r);
            if u.abs() >= 1.0 || v.abs() >= 1.0 || rank < first || of(56) < 0.1 + 0.9 * (plants::hills(47, cx / 2.9, cz / 2.9) - 0.3).clamp(0.0, 0.6) {
                continue;
            }
            let tile = rosette();
            let points = wide * tile.sizes[0].w as f32 / (2.0 * r);
            let size = &tile.sizes[((points.max(1.0).log2() + 0.35) as usize).min(tile.sizes.len() - 1)];
            // Turned by quarters and mirrored, no two beside each other look alike.
            let (u, v) = if dice >> 32 & 1 == 1 { (v, u) } else { (u, v) };
            let (u, v) = (if dice >> 33 & 1 == 1 { -u } else { u }, if dice >> 34 & 1 == 1 { -v } else { v });
            let at = |v: f32, n: usize| (((v + 1.0) / 2.0 * n as f32) as usize).min(n - 1);
            let m = size.points[at(u, size.w) * size.h + at(v, size.h)].map(|v| f32::from(v) / 255.0);
            if m[0] > 0.02 {
                (best, first) = ([(m[0] * 1.25).min(1.0) * there * (0.45 + 0.4 * of(56)), m[1] / m[0] * (1.24 + 0.28 * of(40)), (m[2] / m[0] * 0.5 * of(48)).min(0.4), 0.0], rank);
            }
        }
        best
    }
}

/// A tuft from straight above: blades to all sides from one foot, dark in the middle and light where they bend over.
fn rosette() -> &'static plants::Tile {
    static TILE: OnceLock<plants::Tile> = OnceLock::new();
    TILE.get_or_init(|| {
        const N: usize = 128;
        let (mut c, mut dice, half) = (plants::Canvas::new(N, N), Dice::at(151, 12.0, 1.0), N as f32 / 2.0);
        for k in 0..210 {
            // Not from one place: a tuft is a handful of them.
            let (way, off) = (dice.within(0.0, std::f32::consts::TAU), dice.next() * 0.45);
            let (long, bent) = (dice.within(0.25, 0.64), dice.within(-1.0, 1.0));
            let at = |t: f32| { let w = way + bent * t; (half * (1.0 + (off + long * t) * w.cos()), half * (1.0 + (off + long * t) * w.sin())) };
            let (light, dry) = (dice.within(0.72, 1.0) * (0.85 + 0.15 * k as f32 / 210.0), if dice.next() < 0.25 { 0.8 } else { 0.1 });
            for i in 0..6 {
                let (a, b) = (i as f32 / 6.0, (i + 1) as f32 / 6.0);
                let shade = |t: f32| [light * (0.8 + 0.2 * (t * 1.25).min(1.0).sqrt()), dry, 0.0];
                c.stroke(at(a), at(b), [1.5 - 1.1 * a, 1.5 - 1.1 * b], shade(a), shade(b));
            }
        }
        c.done()
    })
}

/// What one square needs to have painted what is built.
struct Brush<'a> {
    view: View<'a>,
    out: [[u8; 3]; H],
    whose: [u16; H],
    /// Only the first row is ever painted: whatever is asked for the others lies behind something.
    depth: [f32; H],
    front: [f32; H],
    /// What of the ground changes slowly, from one point to the next.
    kept: outdoors::Wide,
}

impl<'a> Brush<'a> {
    fn new(view: View<'a>) -> Self {
        let mut front = [-1.0; H];
        front[0] = f32::INFINITY;
        Brush { view, out: [[0; 3]; H], whose: [0; H], depth: [-1.0; H], front, kept: Default::default() }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------------
// What comes over it.

/// What of a figure is in a point.
#[derive(Clone, Copy)]
struct Dot {
    c: V,
    fills: f32,
    t: f32,
    /// All of it is somebody's face.
    face: bool,
}

impl Figure<'_> {
    /// Four lines of sight through one point.
    fn dot(&self, frame: &Frame, x: f32, y: f32, some: &[u32]) -> Option<Dot> {
        let mut near = [0u32; 72];
        // The plainer ones were asked for so many and no more.
        let most = if self.m.is_detailed() { 72 } else { 24 };
        let mut n = 0;
        for i in some {
            let r = &self.rects[*i as usize];
            if x > r[0] - 1.0 && x < r[2] + 1.0 && y > r[1] - 1.0 && y < r[3] + 1.0 && n < most {
                near[n] = *i;
                n += 1;
            }
        }
        if n == 0 {
            return None;
        }
        let (mut c, mut t, mut hits) = ([0.0; 3], 0.0, 0.0f32);
        let mut last: Option<(u32, V, V)> = None;
        let mut face = self.m.face.is_some();
        for (a, b) in [(-0.375, -0.125), (0.125, -0.375), (0.375, 0.125), (-0.125, 0.375)] {
            let d = frame.ray(x + a, y + b);
            let way = self.m.turn(d);
            let o = add(self.eye, mul(way, self.begin));
            let mut best: Option<(u32, Hit)> = None;
            for i in &near[..n] {
                let s = &self.m.all[*i as usize];
                if let Some(h) = s.meets(o, way).filter(|h| best.is_none_or(|b| if (h.t - b.1.t).abs() < 0.001 { *i < b.0 } else { h.t < b.1.t })) {
                    best = Some((*i, h));
                }
            }
            let Some((i, h)) = best else { continue };
            let at = add(o, mul(way, h.t));
            if self.m.world(at)[1] < self.m.from_y {
                continue;
            }
            let bare = self.m.all[i as usize].normal(&h);
            let own = match last.filter(|l| l.0 == i && dot(l.1, bare) > 0.9) {
                Some(l) => l.2,
                None => self.m.colour(&self.look, i, &h, at, d, self.as_near, bare),
            };
            face = face && self.m.is_face(i, at);
            last = Some((i, bare, own));
            (c, t, hits) = (add(c, own), t + self.begin + h.t, hits + 1.0);
        }
        (hits > 0.0).then(|| Dot { c: mul(c, 1.0 / hits), fills: hits / 4.0, t: t / hits, face: face && hits == 4.0 })
    }
}

impl Thing {
    fn z(&self) -> f32 {
        match self { Thing::Grown(g) => g.z(), Thing::Plume(p) => p.z }
    }

    fn rect(&self) -> Rect {
        match self {
            Thing::Grown(g) => {
                let [a, b] = g.across();
                match g {
                    Grown::Card(c) => [a, c.y[0], b, c.y[1]],
                    Grown::Limb(l) => [a, (l.y[0] - l.half[0]).min(l.y[1] - l.half[1]) - 1.0, b, (l.y[0] + l.half[0]).max(l.y[1] + l.half[1]) + 1.0],
                }
            }
            Thing::Plume(p) => (0..4).fold([f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY], |r, k| [r[0].min(p.at[k][0] - p.half[k]), r[1].min(p.at[k][1] - p.half[k]), r[2].max(p.at[k][0] + p.half[k]), r[3].max(p.at[k][1] + p.half[k])]),
        }
    }
}

/// A frond laid flat: from its foot, above, to its end, with its leaflets to both sides.
fn plume() -> &'static plants::Tile {
    static TILE: OnceLock<plants::Tile> = OnceLock::new();
    TILE.get_or_init(|| {
        const N: (usize, usize) = (96, 256);
        let mut c = plants::Canvas::new(N.0, N.1);
        let mut dice = Dice::at(150, 11.0, 1.0);
        for k in 0..92 {
            let s = 0.07 + 0.91 * k as f32 / 92.0;
            for side in [-1.0f32, 1.0] {
                let way = PI / 2.0 - side * dice.within(0.62, 1.0);
                let long = 0.62 * N.0 as f32 * (PI * (0.10 + 0.84 * s)).sin().powf(0.6) * dice.within(0.8, 1.05);
                c.leaf((N.0 as f32 / 2.0, s * N.1 as f32), way, long, 1.9, [0.6 + dice.within(-0.15, 0.15), 0.5 + 0.34 * side, 0.6]);
            }
        }
        for k in 0..24 {
            let at = |s: f32| (N.0 as f32 / 2.0, s * N.1 as f32 / 24.0);
            c.stroke(at(k as f32), at((k + 1) as f32), [1.6 - 0.05 * k as f32, 1.55 - 0.05 * k as f32], [0.82, 0.5, 0.7], [0.82, 0.5, 0.7]);
        }
        c.done()
    })
}

/// One upright line of a square through a frond, behind what is there. `top`: the first row of the square.
fn paint_plume(p: &Plume, x: f32, top: f32, over: &mut [[f32; 4]; PART], depth: &[f32; PART]) -> (usize, usize) {
    let size = &plume().sizes[p.size];
    let (lo, hi) = (0..4).fold((f32::INFINITY, f32::NEG_INFINITY), |r, k| (r.0.min(p.at[k][1] - p.half[k]), r.1.max(p.at[k][1] + p.half[k])));
    let (from, to) = ((lo - top).clamp(0.0, PART as f32) as usize, (hi - top + 1.0).clamp(0.0, PART as f32) as usize);
    for y in from..to {
        if depth[y] < p.z || over[y][3] > 0.91 {
            continue;
        }
        let at = [x, top + y as f32 + 0.5];
        // The nearest place of its rib.
        let mut best = (f32::INFINITY, 0.0f32, 0.0f32, 1.0f32);
        for k in 0..3 {
            let (a, b) = (p.at[k], p.at[k + 1]);
            let (d, v) = ([b[0] - a[0], b[1] - a[1]], [at[0] - a[0], at[1] - a[1]]);
            let long = (d[0] * d[0] + d[1] * d[1]).max(1e-3);
            let s = ((v[0] * d[0] + v[1] * d[1]) / long).clamp(0.0, 1.0);
            let off = (v[0] - d[0] * s).hypot(v[1] - d[1] * s);
            if off < best.0 {
                best = (off, (k as f32 + s) / 3.0, (v[1] * d[0] - v[0] * d[1]).signum(), p.half[k] + (p.half[k + 1] - p.half[k]) * s);
            }
        }
        let (off, s, side, half) = best;
        if off >= half {
            continue;
        }
        let u = ((0.5 - side * off / half * 0.5) * size.w as f32).clamp(0.0, size.w as f32 - 1.0) as usize;
        let v = (s * size.h as f32).min(size.h as f32 - 1.0) as usize;
        let m = size.points[u * size.h + v].map(|v| f32::from(v) / 255.0);
        if m[0] < 0.01 {
            continue;
        }
        let (first, second) = (m[2] / m[0], m[3] / m[0]);
        plants::behind(&mut over[y], m[0], std::array::from_fn(|i| m[1] * (p.paint[0][i] + p.paint[1][i] * first + p.paint[2][i] * second).max(0.0) + m[0] * p.haze[i]), None);
    }
    (from, to)
}

/// The four lines of sight through a point on an edge, but the one through its middle.
const BESIDE: [(f32, f32); 3] = [(-0.3, -0.3), (0.35, -0.05), (-0.05, 0.35)];

impl Scene<'_> {
    /// Of a point on the edge of something, beside which is something else or the same much farther off: itself and the four about it.
    fn edge(&self, all: &[Option<Vec<Point>>], own: &Point, x: usize, y: usize) -> Option<[Point; 5]> {
        let mut beside = [*own; 5];
        for (k, (a, b)) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)].into_iter().enumerate() {
            let (x, y) = (x as i32 + a, y as i32 + b);
            if x < 0 || y < 0 || x >= W as i32 || y >= H as i32 {
                continue;
            }
            let (x, y) = (x as usize, y as usize);
            if let Some(part) = &all[y / PART * PARTS.0 + x / PART] {
                beside[k + 1] = part[y % PART * PART + x % PART];
            }
        }
        beside.iter().any(|p| p.key != own.key || own.key > 1 && (p.t - own.t).abs() > 0.04 * own.t).then_some(beside)
    }

    /// One square with all that comes over the ground and what is built.
    fn finishes(&self, k: usize, own: &[Point], all: &[Option<Vec<Point>>]) -> Done {
        let list = &self.lists[k];
        let (x0, y0) = (k % PARTS.0 * PART, k / PARTS.0 * PART);
        let mut brush = Brush::new(self.eye());
        let mut rgb: Vec<V> = own.iter().map(|p| p.c.map(f32::from)).collect();
        let mut far: Vec<f32> = own.iter().map(|p| p.t).collect();
        // The lines of sight through the middle of every point.
        let rays: Vec<V> = (0..PART * PART).map(|i| self.frame.ray((x0 + i % PART) as f32 + 0.5, (y0 + i / PART) as f32 + 0.5)).collect();
        let mut whose: Vec<u16> = own.iter().map(|p| if p.key == 1 { SKY } else { 0 }).collect();
        if !self.truth {
            for (i, p) in own.iter().enumerate() {
                let (x, y) = (x0 + i % PART, y0 + i / PART);
                if let Some(beside) = self.edge(all, p, x, y) {
                    let c = BESIDE.iter().fold(rgb[i], |c, (a, b)| add(c, self.point(&mut brush, list, x as f32 + 0.5 + a, y as f32 + 0.5 + b, None, &beside).c.map(f32::from)));
                    rgb[i] = c.map(|v| v / 4.0);
                }
            }
            self.shadows(list, own, (x0, y0), &rays, &mut rgb);
        }
        let mut faces: Vec<(u32, V)> = Vec::new();
        let given = self.stand_there(list, own, (x0, y0), &mut rgb, &mut far, &mut whose, &mut faces);
        self.grow_there(list, (x0, y0), &rays, &given, &mut rgb, &mut far, &mut whose);
        self.smoke_there((x0, y0), &rays, &mut rgb, &mut far, &mut whose);
        // What leaves or smoke have covered since is no face any more.
        let faces = faces.iter().enumerate().map(|(i, f)| if f.0 > 0 && rgb[i] == f.1 { f.0 } else { 0 }).collect();
        let rgb = if self.truth { Vec::new() } else { self.in_its_light(list, (x0, y0), &rays, rgb, &far) };
        Done { rgb, whose, far, faces }
    }

    /// The dark at the feet of everybody and everything, and their shadows.
    fn shadows(&self, list: &List, own: &[Point], (x0, y0): (usize, usize), rays: &[V], rgb: &mut [V]) {
        if list.darkens.is_empty() {
            return;
        }
        let places: Vec<V> = own.iter().zip(rays).map(|(p, d)| add(self.frame.at, mul(*d, p.t.min(1e6)))).collect();
        for f in list.darkens.iter().map(|i| &self.figures[*i as usize]) {
            let Some(r) = f.dark else { continue };
            for i in (0..own.len()).filter(|i| own[*i].key != 1) {
                let (x, y) = ((x0 + i % PART) as f32 + 0.5, (y0 + i / PART) as f32 + 0.5);
                if x < r[0] || x > r[2] || y < r[1] || y > r[3] {
                    continue;
                }
                let at = places[i];
                if f.m.may_darken(at[0], at[2], 0.05) {
                    let by = f.m.darkens(at, 5.0);
                    rgb[i] = [0, 1, 2].map(|k| rgb[i][k] * by[k]);
                }
            }
        }
    }

    /// People and things over the ground. Says of whom leaves hide nothing: who has just fired is seen through them, here as everywhere.
    fn stand_there(&self, list: &List, own: &[Point], (x0, y0): (usize, usize), rgb: &mut [V], far: &mut [f32], whose: &mut [u16], faces: &mut Vec<(u32, V)>) -> Vec<bool> {
        let mut given = Vec::new();
        // Where a thing of a room has been painted, what comes after has to be nearer than it.
        let mut things = Vec::new();
        let blurs = self.game.config.faces_blurred && self.game.watched && !self.truth;
        for (n, f) in list.figures.iter().map(|i| (*i, &self.figures[*i as usize])) {
            let (a, b) = ([x0 as f32, y0 as f32], [(x0 + PART) as f32, (y0 + PART) as f32]);
            let some: Vec<u32> = (0..f.rects.len() as u32).filter(|i| { let r = &f.rects[*i as usize]; r[0] < b[0] + 1.0 && r[2] > a[0] - 1.0 && r[1] < b[1] + 1.0 && r[3] > a[1] - 1.0 }).collect();
            if some.is_empty() {
                continue;
            }
            for i in 0..PART * PART {
                let (x, y) = ((x0 + i % PART) as f32 + 0.5, (y0 + i / PART) as f32 + 0.5);
                if x < f.rect[0] || x > f.rect[2] || y < f.rect[1] || y > f.rect[3] {
                    continue;
                }
                // A thing of a room stands close to walls and other things: it hides behind whatever is nearer, by a finger.
                let behind = if f.thing { far[i].min(own[i].t) + 0.04 } else if !things.is_empty() && things[i] { far[i] + 0.05 } else { own[i].t + 0.12 };
                let Some(dot) = f.dot(&self.frame, x, y, &some).filter(|dot| dot.t < behind) else { continue };
                let hidden = if own[i].key == 0 && !f.given { self.in_grass(x, y, dot.t) } else { 0.0 };
                let fills = dot.fills * (1.0 - hidden) * f.m.fade;
                rgb[i] = mix(rgb[i], self.hazy(dot.c, dot.t), fills);
                if fills >= 0.5 {
                    (whose[i], far[i]) = (f.who, dot.t);
                    if f.thing {
                        things.resize(PART * PART, false);
                    }
                    if !things.is_empty() {
                        things[i] = f.thing;
                    }
                    if blurs && (dot.face || !faces.is_empty()) {
                        faces.resize(PART * PART, (0, [0.0; 3]));
                        faces[i] = (if dot.face && fills >= 0.999 { n + 1 } else { 0 }, rgb[i]);
                    }
                    if f.given {
                        given.resize(PART * PART, false);
                    }
                    if !given.is_empty() {
                        given[i] = f.given;
                    }
                }
            }
        }
        given
    }

    /// How much of somebody in the grass its blades hide: the way through them is long only for a flat look.
    fn in_grass(&self, x: f32, y: f32, t: f32) -> f32 {
        let Some(green) = &self.game.green else { return 0.0 };
        let d = self.frame.ray(x, y);
        let p = add(self.frame.at, mul(d, t));
        let up = p[1] - self.game.land.height(p[0], p[2]);
        if t > super::green::GRASS_FAR || up > 0.85 {
            return 0.0;
        }
        let over = 0.95 * green.grass(&self.game.land, p[0], p[2]) - up.max(0.0);
        if over <= 0.0 { 0.0 } else { plants::step(0.7, 1.7, over / (-d[1]).max(0.02) * d[0].hypot(d[2])) }
    }

    fn hazy(&self, c: V, far: f32) -> V {
        mix(c, self.style.haze, 1.0 - 0.5f32.powf(far / self.style.half_gone_m))
    }

    /// What grows, over the ground and over whoever stands behind it.
    fn grow_there(&self, list: &List, (x0, y0): (usize, usize), rays: &[V], given: &[bool], rgb: &mut [V], far: &mut [f32], whose: &mut [u16]) {
        if list.grown.is_empty() {
            return;
        }
        let mut order = list.grown.clone();
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        // How deep the middle of every point lies for a metre of its way.
        let deeps: Vec<f32> = rays.iter().map(|d| dot(*d, self.frame.ahead).max(0.05)).collect();
        let most = far.iter().zip(&deeps).map(|(t, z)| t * z).fold(0.0, f32::max);
        let mut depth = [[f32::INFINITY; PART]; PART];
        let mut over = [[[0.0f32; 4]; PART]; PART];
        let mut leaf = [[f32::INFINITY; PART]; PART];
        for i in 0..PART * PART {
            // Leaves neither hide him who has just fired nor go behind him.
            depth[i % PART][i / PART] = if given.get(i) == Some(&true) { 0.0 } else { far[i] * deeps[i] };
        }
        for (z, i) in order.iter().take_while(|o| o.0 < most) {
            let thing = &self.things[*i as usize];
            let r = thing.rect();
            let columns = (r[0] - x0 as f32).clamp(0.0, PART as f32) as usize..((r[2] - x0 as f32).ceil().clamp(0.0, PART as f32)) as usize;
            // The same, with its rows counted from the top of this square.
            let here = match thing {
                Thing::Grown(Grown::Card(c)) => { let mut c = c.clone(); c.y = c.y.map(|y| y - y0 as f32); Some(Grown::Card(c)) }
                Thing::Grown(Grown::Limb(l)) => { let mut l = l.clone(); l.y = l.y.map(|y| y - y0 as f32); Some(Grown::Limb(l)) }
                Thing::Plume(_) => None,
            };
            for x in columns {
                let at = (x0 + x) as f32 + 0.5;
                // Wood goes from one depth to another: where it goes into the ground that has to hide it. So what is behind is brought nearer there instead.
                let mut behind = depth[x];
                if let Some(Grown::Limb(l)) = &here {
                    let across = (l.x[1] - l.x[0]).abs() > (l.y[1] - l.y[0]).abs();
                    // Its skin is so much nearer than its middle line, less so at its edges and where one looks along it.
                    let (long, deep) = ((l.x[1] - l.x[0]).hypot(l.y[1] - l.y[0]) / l.per_m, l.ends[1] - l.ends[0]);
                    let out = long / long.hypot(deep).max(1e-3) / l.per_m;
                    for (y, b) in behind.iter_mut().enumerate() {
                        let row = y as f32 + 0.5;
                        let s = if across { (at - l.x[0]) / (l.x[1] - l.x[0]) } else { (row - l.y[0]) / if l.y[1] == l.y[0] { 1.0 } else { l.y[1] - l.y[0] } }.clamp(0.0, 1.0);
                        let of = |v: [f32; 2]| v[0] + (v[1] - v[0]) * s;
                        let half = of(l.half);
                        let aside = if across { row - of(l.y) } else { at - of(l.x) } / half.max(0.5);
                        *b -= of(l.ends) - z - out * half * (1.0 - aside * aside).max(0.0).sqrt();
                    }
                }
                let (from, to) = match (&here, thing) {
                    (Some(Grown::Card(c)), _) => plants::paint_card(c, at, &mut over[x], *z, &depth[x], None, (PART, PART)),
                    (Some(Grown::Limb(l)), _) => plants::paint_limb(l, at, &mut over[x], *z, &behind, None),
                    (None, Thing::Plume(p)) => paint_plume(p, at, y0 as f32, &mut over[x], &depth[x]),
                    _ => continue,
                };
                for y in from..to {
                    if over[x][y][3] > 0.4 && leaf[x][y] > *z {
                        leaf[x][y] = leaf[x][y].min(*z);
                    }
                }
            }
        }
        for i in 0..PART * PART {
            let ([r, g, b, a], z) = (over[i % PART][i / PART], leaf[i % PART][i / PART]);
            if a <= 0.0 {
                continue;
            }
            rgb[i] = add(mul(rgb[i], 1.0 - a), [r, g, b]);
            if a >= 0.5 {
                whose[i] = 0;
            }
            if z.is_finite() {
                far[i] = z / deeps[i];
            }
        }
    }

    /// Smoke as in lamplight.rs, at every hour: from above one looks into the round of it.
    fn smoke_there(&self, (x0, y0): (usize, usize), rays: &[V], rgb: &mut [V], far: &mut [f32], whose: &mut [u16]) {
        let mut clouds: Vec<(f32, &Smoke)> = self.smoke.iter().filter(|c| c.rect[0] < (x0 + PART) as f32 && c.rect[2] > x0 as f32 && c.rect[1] < (y0 + PART) as f32 && c.rect[3] > y0 as f32).map(|c| (dot(sub(c.at, self.frame.at), sub(c.at, self.frame.at)), c)).collect();
        clouds.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, c) in clouds {
            for i in 0..PART * PART {
                let d = rays[i];
                let to = sub(c.at, self.frame.at);
                let middle = dot(to, d);
                let aside = sub(mul(d, middle), to);
                let off = dot(aside, aside).sqrt();
                if off > c.r * TORN || middle <= 0.0 {
                    continue;
                }
                let (u, h) = (dot(aside, self.frame.right), dot(aside, self.frame.up) + c.r);
                let Some((hides, before)) = lamplight::puff(c.r, off, u, h) else { continue };
                // Only what of it lies before the ground or a wall.
                let part = hides * ((far[i] - (middle - before)) / before.max(0.2)).clamp(0.0, 1.0);
                if part <= 0.01 {
                    continue;
                }
                let lies = add(aside, mul(d, -before));
                let sun = dot(lies, self.style.sun) / c.r;
                let shade = 206.0 * (0.8 + 0.2 * sandbox_world::rng::fbm(92, u * 1.6 + 40.0, h * 1.6 + 40.0, 3)) * (0.92 + 0.14 * sun);
                rgb[i] = mix(rgb[i], self.hazy([shade; 3], middle), part);
                if part > 0.5 {
                    whose[i] = 0;
                }
                if part > 0.35 {
                    far[i] = far[i].min((middle - before).max(0.3));
                }
            }
        }
    }

    /// The wall of the zone, the hour, the fire before a muzzle, and the tone of a photograph.
    fn in_its_light(&self, list: &List, (x0, y0): (usize, usize), rays: &[V], rgb: Vec<V>, far: &[f32]) -> Vec<[u8; 3]> {
        let flashes: Vec<(&Figure, V, f32)> = list.figures.iter().map(|i| &self.figures[*i as usize]).filter_map(|f| f.m.flash.map(|at| f.m.world(at)).map(|p| (f, self.frame.place(p), self.frame.flash(p)))).collect();
        let mut room: Option<(u32, f32, V)> = None;
        rgb.into_iter().enumerate().map(|(i, mut c)| {
            let (x, y, t) = ((x0 + i % PART) as f32 + 0.5, (y0 + i / PART) as f32 + 0.5, far[i]);
            let d = rays[i];
            // A little before it: the top of a wall is as high as the room under it, and the rounding of numbers must not put it in there.
            let p = add(self.frame.at, mul(d, (t - 0.03).clamp(0.0, 1e6)));
            if self.walled {
                c = self.behind_the_wall(c, d, p, t);
            }
            if let Some(night) = self.night.as_ref().filter(|n| n.dark > 0.0 || !list.solids.is_empty()) {
                let by = if t.is_finite() { self.light(night, p, &mut room) } else { night.sky.map(|k| k * night.gain.unwrap_or(1.0)) };
                c = [0, 1, 2].map(|k| c[k] * by[k]);
            }
            for (f, at, size) in &flashes {
                c = star(c, &f.m, *at, *size, x, y, t * dot(d, self.frame.ahead));
            }
            self.tone.of(ink(c))
        }).collect()
    }

    /// The blue of the zone's wall over what lies beyond it.
    fn behind_the_wall(&self, c: V, d: V, p: V, t: f32) -> V {
        let (z, o) = (&self.game.zone, self.frame.at);
        let flat = d[0].hypot(d[2]).max(1e-6);
        let (px, pz) = (o[0] - z.x, o[2] - z.z);
        if t.is_finite() && (p[0] - z.x).powi(2) + (p[2] - z.z).powi(2) < z.r * z.r && px * px + pz * pz < z.r * z.r {
            return c;
        }
        let (b, inner) = ((px * d[0] + pz * d[2]) / flat, px * px + pz * pz - z.r * z.r);
        let curtain = if inner > 0.0 { 0.0 } else { -b + (b * b - inner).max(0.0).sqrt() };
        if t.is_finite() {
            return if (p[0] - z.x).hypot(p[2] - z.z) > z.r || inner > 0.0 { mix(c, BLUE, outdoors::wall(self.style, curtain)) } else { c };
        }
        let up = d[1] / flat;
        if up * curtain > 75.0 {
            return c;
        }
        let round = (o[0] + d[0] / flat * curtain - z.x).atan2(o[2] + d[2] / flat * curtain - z.z) * z.r;
        mix(c, BLUE, outdoors::wall_in_the_sky(self.style, curtain, up.max(0.0) * curtain, round))
    }

    /// What the light of day is multiplied by at a place: the law of lamplight.rs. `last`: the room asked about before, how light it is, and where.
    fn light(&self, night: &Night, p: V, last: &mut Option<(u32, f32, V)>) -> V {
        let (game, homes) = (self.game, self.game.homes.as_ref());
        let room = homes.and_then(|h| h.house_at(p));
        let dim = match room {
            None if night.dark <= 0.0 => return [1.0; 3],
            None => 1.0,
            Some(i) => match last {
                Some((was, dim, at)) if *was == i && dot(sub(*at, p), sub(*at, p)) < 0.03 => *dim,
                _ => {
                    let (shut, glow) = homes.expect("a room is in a house").light_in(i, p, game.shut_sides(i));
                    let dim = lamp::room(night.dark, shut, game.config.dim_rooms, glow, game.config.graded);
                    *last = Some((i, dim, p));
                    dim
                }
            },
        };
        let lit: f32 = night.lamps.iter().map(|l| l.on(p)).sum::<f32>().min(1.25);
        let burns = match room {
            Some(i) if game.config.lamps_break => game.houses[i as usize].storey_at(p).map_or([0.0; 3], |s| game.house_lamps.in_room(i as usize, s, p, game.step).0),
            None if !night.burn.is_empty() => house_lamps::sum(night.burn.iter(), p, game.step).0,
            _ => [0.0; 3],
        };
        [0, 1, 2].map(|k| {
            let day = if burns[k] > 0.0 { (night.outside[k] * dim + burns[k]).min(1.05) } else { night.outside[k] * dim };
            made_lighter(day + (1.0 - day.min(1.0)) * lit * LAMP_INK[k], night.gain)
        })
    }
}

/// The fire before a muzzle as figure/mod.rs draws it. `z`: how deep what is in this point lies.
fn star(c: V, m: &Model, at: V, size: f32, x: f32, y: f32, z: f32) -> V {
    let (u, v) = ((x - at[0]) / size, (y - at[1]) / size);
    let r = u.hypot(v);
    if r > 1.6 || at[2] < 0.2 || z < at[2] - 0.4 {
        return c;
    }
    let ray = (v.atan2(u) * 2.5 + m.at[0] * 7.0 + m.at[2] * 5.0).cos().abs().powi(6);
    let core = (1.0 - r / (0.32 + 0.68 * ray)).clamp(0.0, 1.0);
    let fills = (core * 2.2).min(1.0).max((1.0 - r / 1.6).clamp(0.0, 1.0).powi(2) * 0.45);
    mix(c, mix([255.0, 170.0, 70.0], [255.0, 246.0, 206.0], (core * 2.0).min(1.0)), fills)
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use super::super::wear::tests::field;
    use super::super::world::Cloud;
    use super::super::BattleConfig;
    use super::*;

    fn cam(at: V, yaw: f32, tilt: f32) -> AirCam {
        AirCam { at, yaw, tilt, focal: 512.0, tube: 0 }
    }

    /// Somebody on a plain, and a camera so high above him, tilted so far and with him in the middle.
    fn over_him(dark: f32, high: f32, tilt: f32) -> (Battle, AirCam) {
        let mut b = field(dark);
        b.fighters[0].alive = false;
        b.fighters[1].alive = true;
        let c = b.fighters[1].chest();
        let back = if tilt < -1.5 { 0.0 } else { high / (-tilt).tan() };
        (b, cam([c[0], c[1] + high, c[2] - back], 0.0, tilt))
    }

    /// An island with one other, who can be put anywhere.
    fn island(seed: u64) -> Battle {
        let mut b = Battle::new(seed, BattleConfig { size_m: 400.0, bots: 1, like: false, ..BattleConfig::official_close() });
        b.fighters[0].alive = false;
        b.loot.clear();
        b.lying.clear();
        b
    }

    fn his(b: &Battle, c: &AirCam) -> u32 {
        shown(b, c).iter().find(|s| s.0 == 1).map_or(0, |s| s.1)
    }

    fn light(f: &GameFrame, x: usize, y: usize) -> f32 {
        f.pixel(x as u32, y as u32).iter().map(|v| f32::from(*v)).sum::<f32>() / 3.0
    }

    #[test]
    fn behind_the_glass_a_line_of_sight_and_a_place_find_each_other_and_a_box_is_where_its_points_are() {
        let mut dice = sandbox_world::rng::Rng::new(5);
        for (tilt, roll) in [(-0.1f32, 0.0f32), (-0.8, 0.05), (-1.5, -0.04), (-1.5707, 0.02)] {
            let hung = Hung { cam: AirCam { at: [10.0, 30.0, -4.0], yaw: 2.3, tilt, focal: Lens::WORN.focal(), tube: 0 }, roll };
            for (x, y) in (1..16).flat_map(|i| (1..9).map(move |j| (i as f32 * 64.0, j as f32 * 64.0))).filter(|p| bodycam::is_glass(p.0, p.1)) {
                let d = hung.ray(x, y);
                let (a, b, far) = hung.point_of(add(hung.cam.at, mul(d, 17.0))).unwrap();
                assert!((a - x).abs() < 0.05 && (b - y).abs() < 0.05 && (far - 17.0).abs() < 0.01, "{x} {y}: {a} {b} {far}");
            }
            let frame = hung.frame();
            let (mut some, mut wide) = (0, 0.0f32);
            for _ in 0..3000 {
                let big = dice.range_f32(0.2, 25.0);
                let mid = [0, 1, 2].map(|k| hung.cam.at[k] + dice.range_f32(-60.0, 60.0));
                let half = [0, 1, 2].map(|_| big * dice.range_f32(0.05, 1.0));
                let (lo, hi) = ([0, 1, 2].map(|k| mid[k] - half[k]), [0, 1, 2].map(|k| mid[k] + half[k]));
                let rect = frame.holds(lo, hi);
                for _ in 0..60 {
                    // On its skin, where it is seen.
                    let k = dice.below(3) as usize;
                    let mut p = [0, 1, 2].map(|k| dice.range_f32(lo[k], hi[k]));
                    p[k] = if dice.below(2) == 0 { lo[k] } else { hi[k] };
                    if let Some((x, y, _)) = hung.point_of(p) {
                        let r = rect.unwrap_or_else(|| panic!("nothing is said of {lo:?} {hi:?}, and {x} {y} shows it"));
                        assert!(x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3], "{x} {y} is not in {r:?}");
                        some += 1;
                    }
                }
                if let Some(r) = rect { wide += (r[2].min(1024.0) - r[0].max(0.0)) * (r[3].min(576.0) - r[1].max(0.0)) / 589_824.0 }
            }
            assert!(some > 3000 && wide < 700.0, "{some} {wide}");
        }
    }

    #[test]
    fn beside_the_middle_of_the_bent_picture_a_head_and_a_flash_are_as_large_as_the_glass_shows_them() {
        let f = Hung { cam: cam([0.0; 3], 0.0, 0.0), roll: 0.0 }.frame();
        for beside in [0.0f32, 0.5, 1.01] {
            let (s, c) = beside.sin_cos();
            // A metre of something twelve metres off that faces the camera: the mean of across and down.
            let at = |a: f32, u: f32| f.place([12.0 * s + c * a, u, 12.0 * c - s * a]);
            let goes = |p: V, q: V| (p[0] - q[0]).hypot(p[1] - q[1]) * 10.0;
            let truly = (goes(at(-0.05, 0.0), at(0.05, 0.0)) * goes(at(0.0, -0.05), at(0.0, 0.05))).sqrt();
            let said = f.flash([12.0 * s, 0.0, 12.0 * c]) / 0.3;
            assert!((said / truly - 1.0).abs() < 0.02, "{beside}: {said} and truly {truly}");
        }
    }

    #[test]
    fn a_place_is_where_its_line_of_sight_goes_and_the_other_way_round() {
        for (i, tilt) in [0.3f32, 0.0, -0.6, -1.05, -1.5, -FRAC_PI_2].into_iter().enumerate() {
            let c = AirCam { at: [100.0, 40.0, 70.0], yaw: i as f32 * 1.1 - 2.0, tilt, focal: 400.0 + 100.0 * i as f32, tube: 0 };
            for (x, y) in [(512.0, 288.0), (0.0, 0.0), (1024.0, 576.0), (30.5, 500.5), (900.0, 11.0)] {
                for far in [0.5f32, 12.0, 300.0] {
                    let d = ray(&c, x, y);
                    assert!((dot(d, d) - 1.0).abs() < 1e-4);
                    let (u, v, metres) = point_of(&c, add(c.at, mul(d, far))).expect("it lies before the camera");
                    assert!((u - x).abs() < 0.05 && (v - y).abs() < 0.05 && (metres - far).abs() < 0.001 * far, "{tilt} {x} {y} {far}: {u} {v} {metres}");
                }
            }
            assert!(point_of(&c, sub(c.at, mul(ray(&c, 512.0, 288.0), 5.0))).is_none(), "nothing behind it");
        }
        // Straight down, what lies the way it is turned is above the middle, and what lies to the right is right.
        let c = cam([0.0, 10.0, 0.0], 0.0, -FRAC_PI_2);
        let (ahead, right) = (point_of(&c, [0.0, 0.0, 3.0]).unwrap(), point_of(&c, [3.0, 0.0, 0.0]).unwrap());
        assert!(ahead.1 < 200.0 && (ahead.0 - 512.0).abs() < 0.1 && right.0 > 600.0 && (right.1 - 288.0).abs() < 0.1);
    }

    #[test]
    fn who_stands_in_the_open_is_in_the_middle_from_straight_above_and_fewer_points_from_higher_up() {
        let mut before = u32::MAX;
        for high in [12.0, 25.0, 50.0] {
            let (b, c) = over_him(0.0, high, -FRAC_PI_2);
            let all = shown(&b, &c);
            let s = all.first().expect("nothing hides him");
            assert!(all.len() == 1 && s.0 == 1 && s.1 > 15 && s.1 < before && (s.2 - 512.0).abs() < 12.0 && (s.3 - 288.0).abs() < 12.0 && s.4 <= 288 && s.5 >= 286, "{high}: {all:?}");
            before = s.1;
        }
    }

    #[test]
    fn the_points_that_are_his_are_those_that_change_when_he_goes() {
        let (mut b, c) = over_him(0.0, 15.0, -1.0);
        let (with, said) = (picture(&b, &c), shown(&b, &c));
        let s = said[0];
        b.fighters[1].alive = false;
        let without = picture(&b, &c);
        let changed = (s.4..=s.5).flat_map(|y| (s.2 as usize - 60..s.2 as usize + 60).map(move |x| (x, y))).filter(|(x, y)| (light(&with, *x, *y) - light(&without, *x, *y)).abs() > 4.0).count() as u32;
        // His shadow changes some more.
        assert!(changed * 10 > s.1 * 9 && shown(&b, &c).is_empty(), "{changed} {s:?}");
    }

    #[test]
    fn a_roof_hides_whoever_is_under_it() {
        let mut b = island(7003);
        let homes = b.houses.clone();
        for h in homes.iter().take(6) {
            let (x, z) = ((h.lo[0] + h.hi[0]) / 2.0, (h.lo[1] + h.hi[1]) / 2.0);
            b.stand(1, (x, z), 0);
            b.fighters[1].y = h.floor;
            for (high, tilt) in [(20.0, -FRAC_PI_2), (45.0, -FRAC_PI_2), (30.0, -1.2)] {
                let back = high / (-tilt as f32).tan();
                assert_eq!(his(&b, &cam([x, h.floor + high, z - back.max(0.0)], 0.0, tilt)), 0, "{x} {z} {high} {tilt}");
            }
        }
    }

    #[test]
    fn a_dense_crown_hides_most_of_whoever_stands_under_it() {
        let mut b = island(7003);
        let (_, open) = (0, { let (o, c) = over_him(0.0, 25.0, -FRAC_PI_2); his(&o, &c) });
        let crowns: Vec<Block> = b.blocks.iter().filter(|c| c.solid == Solid::Leaves && crown_of(&b.land, c, true) == 0 && c.hi[0] - c.lo[0] > 5.5).copied().take(12).collect();
        assert!(crowns.len() > 8);
        let hidden = crowns.iter().filter(|c| {
            let (x, z) = ((c.lo[0] + c.hi[0]) / 2.0 + 0.9, (c.lo[1] + c.hi[1]) / 2.0);
            b.stand(1, (x, z), 0);
            his(&b, &cam([x, b.land.height(x, z) + 26.0, z], 0.0, -FRAC_PI_2)) * 4 < open
        }).count();
        assert!(hidden * 4 >= crowns.len() * 3, "{hidden} of {}", crowns.len());
    }

    #[test]
    fn warmth_shows_at_night_whom_a_bare_camera_leaves_in_the_dark() {
        let (b, c) = over_him(1.0, 20.0, -FRAC_PI_2);
        let s = shown(&b, &c)[0];
        let (x, y) = (s.2 as usize, s.3 as usize);
        let brightest = |tube: u8| { let f = picture(&b, &AirCam { tube, ..c }); (y - 8..y + 8).flat_map(|y| (x - 8..x + 8).map(move |x| (x, y))).map(|(x, y)| light(&f, x, y)).fold(0.0, f32::max) };
        let (bare, warm) = (brightest(0), brightest(THERMAL));
        assert!(bare < 75.0 && warm > 150.0, "{bare} {warm}");
        // And every kind shows a picture of its own.
        let all: Vec<Vec<u8>> = (0..=6).map(|tube| picture(&b, &AirCam { tube, ..c }).rgb).collect();
        assert!((0..7).all(|i| (0..i).all(|j| all[i] != all[j])));
    }

    #[test]
    fn smoke_hides_and_from_inside_of_it_nothing_is_seen() {
        let (mut b, c) = over_him(0.0, 25.0, -FRAC_PI_2);
        let at = b.fighters[1].chest();
        b.clouds = vec![Cloud { at, age: 300 }];
        assert!(shown(&b, &c).is_empty());
        let f = picture(&b, &AirCam { at, ..c });
        assert!(f.rgb.iter().all(|v| *v == f.rgb[0]));
    }

    #[test]
    fn grass_hides_who_lies_in_it_from_a_flat_look_and_not_from_above() {
        let mut b = island(7004);
        let green = b.green.clone().expect("it is green");
        let spot = (0..4000).map(|k| (40.0 + (k * 37 % 320) as f32, 40.0 + (k * 91 % 320) as f32)).find(|(x, z)| {
            let free = |r: f32| b.blocks.iter().all(|c| c.lo[0] > x + r || c.hi[0] < x - r || c.lo[1] > z + r || c.hi[1] < z - r);
            green.grass(&b.land, *x, *z) > 0.6 && green.near(*x, *z, 5.0).is_empty() && free(4.0)
        }).expect("high grass somewhere");
        b.stand(1, spot, 2);
        let y = b.land.height(spot.0, spot.1);
        let from = |tilt: f32| cam([spot.0, y - 14.0 * tilt.sin(), spot.1 - 14.0 * tilt.cos()], 0.0, tilt);
        let (above, flat) = (his(&b, &from(-FRAC_PI_2)), his(&b, &from(-0.16)));
        assert!(above > 300 && flat * 6 < above, "{above} {flat}");
    }

    #[test]
    fn the_same_place_gives_the_same_picture_twice() {
        let b = island(7003);
        let v = b.land.villages[0];
        let c = cam([v.x, b.land.height(v.x, v.z) + 20.0, v.z], 0.4, -0.9);
        let (one, two) = (picture(&b, &c), picture(&b.clone(), &c));
        assert!(one.rgb == two.rgb && (one.width, one.height) == (FRAME_W, FRAME_H));
        assert!(one.rgb.iter().any(|v| *v != one.rgb[0]));
    }

    #[test]
    fn it_can_be_anywhere_and_look_any_way() {
        let b = island(7003);
        let crown = *b.blocks.iter().find(|c| c.solid == Solid::Leaves).expect("a tree");
        let house = b.houses[0].clone();
        let water = (0..1600).map(|k| ((k % 40) as f32 * 10.0, (k / 40) as f32 * 10.0)).find(|(x, z)| b.land.height(*x, *z) < -0.5).expect("water");
        let places = [
            [0.0, 9.0, 0.0], [-60.0, 30.0, 200.0], [399.9, 2.0, 399.9], [water.0, 0.3, water.1], [water.0, 20.0, water.1],
            [(crown.lo[0] + crown.hi[0]) / 2.0, (crown.y[0] + crown.y[1]) / 2.0, (crown.lo[1] + crown.hi[1]) / 2.0],
            [(house.lo[0] + house.hi[0]) / 2.0, house.floor + 1.5, (house.lo[1] + house.hi[1]) / 2.0], [200.0, -4.0, 200.0], [200.0, 400.0, 200.0],
        ];
        for (i, at) in places.into_iter().enumerate() {
            for (k, tilt) in [0.3f32, 0.0, -0.7, -FRAC_PI_2].into_iter().enumerate() {
                let c = AirCam { tube: ((i + k) % 7) as u8, ..cam(at, i as f32, tilt) };
                picture(&b, &c);
                shown(&b, &c);
            }
        }
        // And in a works, where there is no land to see and a roof over everything.
        let b = Battle::new(3, BattleConfig::raid(0.0));
        let p = b.player().eye();
        for (high, tilt) in [(0.5, -0.4), (0.5, -FRAC_PI_2), (40.0, -FRAC_PI_2)] {
            picture(&b, &cam([p[0], p[1] + high, p[2]], 0.3, tilt));
        }
    }
}
