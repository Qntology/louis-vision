//! What the player sees: walls, trees, people and things in the right size and place, the blue wall of the zone, and
//! the signs a screen shows (health, rounds, map, how many are left).

use rayon::prelude::*;
use sandbox_world::rng::hash2;

use super::houses::Canvas;
use super::figure::{self, Look, Model};
use super::took;
use super::land::Cover;
use super::look::Style;
use super::outdoors;
use super::plants::{self, Growth};
use super::world::{turn_between, Battle, Fighter, LootKind, Solid, HEAD_H, MAP_NEAR_M, TALL};
use crate::render::GameFrame;

pub const FRAME_W: u32 = 1024;
pub const FRAME_H: u32 = 576;
const W: usize = FRAME_W as usize;
pub(super) const H: usize = FRAME_H as usize;
const FAR: f32 = 320.0;
/// Farther than this the grain of leaves, planks and grass is not drawn: it would be smaller than a point.
const FINE_M: f32 = 70.0;
/// Marks a hit of a bush among the hits of blocks.
const PLANT: u32 = 1 << 31;
const SKY: [f32; 3] = [150.0, 186.0, 220.0];
pub(super) const BLUE: [f32; 3] = [40.0, 90.0, 235.0];
const SHIRTS: [[f32; 3]; 8] = [
    [92.0, 74.0, 58.0], [70.0, 84.0, 60.0], [120.0, 52.0, 48.0], [54.0, 62.0, 92.0], [150.0, 140.0, 120.0], [44.0, 44.0, 48.0], [128.0, 108.0, 60.0], [86.0, 96.0, 104.0],
];
/// Side of the small map and where it stands.
pub const MAP_PX: usize = 144;
pub const MAP_AT: (usize, usize) = (W - MAP_PX - 12, H - MAP_PX - 12);
/// Whether the small map lies over this place of the picture: nobody can be seen there, only the player's own mark, which looks like somebody.
pub fn under_map(x: f32, y: f32) -> bool {
    let inside = |v: f32, from: usize| v >= from as f32 - 4.0 && v < (from + MAP_PX) as f32 + 4.0;
    inside(x, MAP_AT.0) && inside(y, MAP_AT.1)
}

/// Whether the plate with the firing mode and the rounds would lie over this place. The three white marks of the mode look like something to pick up;
/// without a rifle they are not drawn, and then a rifle may lie there.
pub fn under_signs(x: f32, y: f32) -> bool {
    let (from, to) = (MODE_AT.0 as f32 - 8.0, (MAG_AT.0 + 76) as f32);
    x >= from && x < to && y >= MODE_AT.1 as f32 - 8.0 && y < HEALTH_BAR.1 as f32
}

/// How many metres of the ground around the player the small map shows from side to side.
pub const MAP_SHOWS_M: f32 = 300.0;
/// The whole island, when the player opens it.
pub const BIG_PX: usize = 480;
pub const BIG_AT: (usize, usize) = ((W - BIG_PX) / 2, (H - BIG_PX) / 2);
pub const ROOF_INK: [f32; 3] = [212.0, 204.0, 190.0];
/// Seconds until the zone stops or begins to shrink.
pub const CLOCK_AT: (usize, usize, usize) = (MAP_AT.0 + MAP_PX, MAP_AT.1 - 24, 3);
/// The health bar: left, top, width, height.
pub const HEALTH_BAR: (usize, usize, usize, usize) = (392, 544, 240, 10);

/// Three by five dots each, the first row in the highest bits.
pub(super) const DIGITS: [u16; 10] = [0x7b6f, 0x2c97, 0x73e7, 0x73cf, 0x5bc9, 0x79cf, 0x79ef, 0x7249, 0x7bef, 0x7bcf];
/// Where a number ends on the right, its top and the size of its dots.
pub const HEADING_AT: (usize, usize, usize) = (W / 2 + 24, 12, 4);
pub const ALIVE_AT: (usize, usize, usize) = (W - 14, 14, 4);
pub const SMOKES_AT: (usize, usize, usize) = (HEALTH_BAR.0 - 88, HEALTH_BAR.1 - 4, 3);
pub const STUNS_AT: (usize, usize, usize) = (HEALTH_BAR.0 - 112, HEALTH_BAR.1 - 4, 3);
pub const MEDKITS_AT: (usize, usize, usize) = (HEALTH_BAR.0 - 40, HEALTH_BAR.1 - 4, 3);
pub const GRENADES_AT: (usize, usize, usize) = (HEALTH_BAR.0 - 64, HEALTH_BAR.1 - 4, 3);
/// Rounds in the rifle and rounds carried. Nothing stands there without a rifle.
pub const MAG_AT: (usize, usize, usize) = (W / 2 - 8, HEALTH_BAR.1 - 30, 4);
pub const SPARE_AT: (usize, usize, usize) = (W / 2 + 60, HEALTH_BAR.1 - 26, 3);
/// Metres above the ground, while the player is in the air.
pub const ALOFT_AT: (usize, usize, usize) = (90, H / 2, 4);
pub const ALOFT_INK: [u8; 3] = [255, 210, 90];
/// Beside the rounds: one mark for a gun that fires once for every press, three for one that goes on.
pub const MODE_AT: (usize, usize) = (W / 2 - 84, HEALTH_BAR.1 - 24);
/// Kilometres an hour, while driving; and the sign that one can get in.
pub const SPEED_AT: (usize, usize, usize) = (100, H - 40, 4);
pub const DRIVE_AT: (usize, usize) = (W / 2 + 40, H / 2 + 80);
/// Which square the near map shows, [`Battle::tile`]: across, then up.
pub const TILE_AT: [(usize, usize, usize); 2] = [(BIG_AT.0 + 34, BIG_AT.1 + 6, 4), (BIG_AT.0 + 84, BIG_AT.1 + 6, 4)];
/// Pixels per unit of tangent when not aiming.
pub fn focal() -> f32 {
    W as f32 / 2.0 / 40f32.to_radians().tan()
}
/// The same in the third person of the official benchmark. The organiser's own text to a player (client 0.1.6, prompt.py, 2026-12-28) says that
/// the edge of the picture is about 45 degrees away, 2.5 counts of the mouse to a point and 22 to a degree, and a standing person 18 points
/// high at 50 m: all three make it 90 degrees across.
pub const OFFICIAL_FOCAL: f32 = W as f32 / 2.0;
/// Where the organiser's own reader (client 0.1.6, look.py) looks for the health bar: its left, top, width and height.
pub const OFFICIAL_BAR: (usize, usize, usize, usize) = (402, 551, 220, 8);
/// Its colours by the same reader: at most health, about half and when little is left. At which part they change is not said.
pub const OFFICIAL_FILLS: [(f32, [f32; 3]); 3] = [(0.6, [236.0; 3]), (0.25, [248.0, 228.0, 168.0]), (0.0, [228.0, 88.0, 76.0])];
/// The sign that a door can be opened or shut: beside the letter the door as it stands. Not over the open map.
pub const DOOR_AT: (usize, usize) = (W / 2 + 40, H / 2 + 120);
/// The sign that something can be picked up.
pub const PICK_AT: (usize, usize) = (W / 2 + 40, H / 2 + 40);

/// So far from its ink a dot of a number is still taken for one, and so much farther has to be every dot that is not lit.
const NEAR_INK: i32 = 52;
const APART: i32 = 14;

/// Reads a number off the picture by its ink, as [`View::signs`] writes it: by the very colour, or else by its shape, as a stream leaves it.
pub fn read_number(frame: &GameFrame, at: (usize, usize, usize), ink: [u8; 3]) -> Option<u32> {
    let px = at.2;
    let exact = |x: usize, y: usize| if frame.pixel((x + px / 2) as u32, (y + px / 2) as u32) == ink { 0 } else { 255 };
    // The middle of a dot, two points wide: a stream blurs its edges and its colour, less its middle.
    let like = |x: usize, y: usize| {
        let middle = [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(a, b)| frame.pixel((x + px / 2 - 1 + a + px % 2 * a) as u32, (y + px / 2 - 1 + b + px % 2 * b) as u32));
        (0..3).map(|c| (middle.iter().map(|p| i32::from(p[c])).sum::<i32>() / 4 - i32::from(ink[c])).abs()).max().unwrap_or(255)
    };
    number_of(at, &exact).or_else(|| number_of(at, &like))
}

/// The same where no plate is behind the figures: only when nothing beside the last one read could be one more. Before bright clouds the first
/// figure is lost and the rest is a number as well.
pub fn read_number_whole(frame: &GameFrame, at: (usize, usize, usize), ink: [u8; 3]) -> Option<u32> {
    let n = read_number(frame, at, ink)?;
    let (px, digits) = (at.2, n.to_string().len());
    let left = at.0.checked_sub((digits + 1) * 4 * px)?;
    let far = |x: usize, y: usize| (0..3).map(|c| (i32::from(frame.pixel(x as u32, y as u32)[c]) - i32::from(ink[c])).abs()).max().unwrap_or(255);
    let lit = (0..15).filter(|bit| far(left + bit % 3 * px + px / 2, at.1 + bit / 3 * px + px / 2) < NEAR_INK).count();
    (lit < 3).then_some(n)
}

/// The same by how light it is: a stream keeps the light of every point and the colour of four together, and dots of three points in a colour
/// lose it to what is around them. Only for numbers on a dark plate; the colour of the whole has to lean to that of the ink.
pub fn read_number_by_light(frame: &GameFrame, at: (usize, usize, usize), ink: [u8; 3]) -> Option<u32> {
    let light = |p: [u8; 3]| (i32::from(p[0]) * 77 + i32::from(p[1]) * 150 + i32::from(p[2]) * 29) / 256;
    let px = at.2;
    let n = number_of(at, &|x, y| (light(frame.pixel((x + px / 2) as u32, (y + px / 2) as u32)) - light(ink)).abs())?;
    let last = at.0 - 4 * px;
    let lean = |p: [u8; 3]| i32::from(p[2]) - i32::from(p[0]);
    let all: Vec<i32> = (0..15 * px * px).map(|i| (i % (3 * px), i / (3 * px))).map(|(x, y)| lean(frame.pixel((last + x) as u32, (at.1 + y) as u32))).collect();
    (all.iter().sum::<i32>() * lean(ink).signum() >= all.len() as i32 * lean(ink).abs() / 6).then_some(n)
}

/// `off`: how far a dot is from the ink.
fn number_of((right, top, px): (usize, usize, usize), off: &dyn Fn(usize, usize) -> i32) -> Option<u32> {
    let (mut n, mut digits) = (0, 0);
    for k in 0..4 {
        let left = right.checked_sub((k + 1) * 4 * px)?;
        let far: [i32; 15] = std::array::from_fn(|bit| off(left + bit % 3 * px, top + bit / 3 * px));
        let dots = far.iter().fold(0u16, |a, d| a << 1 | u16::from(*d < NEAR_INK));
        let Some(d) = DIGITS.iter().position(|w| *w == dots) else { break };
        let (lit, dark): (Vec<i32>, Vec<i32>) = far.iter().partition(|d| **d < NEAR_INK);
        if lit.iter().max() > dark.iter().min().map(|d| d - APART).as_ref() {
            break;
        }
        n += d as u32 * 10u32.pow(k as u32);
        digits += 1;
    }
    (digits > 0).then_some(n)
}

/// A person or thing drawn facing the eye.
pub(super) struct Card<'a> {
    pub x: f32,
    /// Height of its foot.
    pub y: f32,
    pub z: f32,
    pub half: f32,
    pub what: What<'a>,
    /// The same as true solids, with `close`.
    model: Option<Model>,
}

pub(super) enum What<'a> {
    Person(&'a Fighter, usize),
    /// Somebody who fell, and the box with what he had.
    Body(&'a Fighter, usize),
    Box,
    Thing(LootKind),
    /// Pieces of a helmet or a vest that broke; and his own leg at a door, seen by himself.
    Bits(&'a super::armour::Bits),
    Kicks(&'a Fighter),
    /// A dropped gun or a part (kit.rs).
    Find(super::kit::Find),
    /// Something of a raid (wares.rs).
    Ware(u8),
    /// Of this radius.
    Smoke(f32),
    /// Of a pane that broke, falling or on the ground.
    Shards(&'a super::world::Shards),
    /// The way it flies.
    Plane(f32),
    /// How far it has filled, and how far it has sunk after he landed.
    /// How far open, how far down, and the way he looks who hangs under it.
    Canopy(f32, f32, f32),
    Car(&'a super::cars::Car),
    /// One in the air or where it came down: its camera, its way, and whether its screws turn.
    Drone(u8, f32, bool),
    /// A wire over the ground, and what hangs at its end.
    Trip(&'a super::tripwire::Trip),
    /// What of a house is only drawn (props.rs).
    Prop(&'a super::props::Prop),
}

/// The points of faces in a line, each with the number of its card and its paint; and the number of the card that is being drawn.
type Faces<'f> = (&'f mut [(u32, [u8; 3]); H], u32);

pub struct View<'a> {
    pub(super) game: &'a Battle,
    pub(super) eye: [f32; 3],
    pub(super) yaw: f32,
    /// Pixels per unit of tangent, and the row of the horizon.
    pub(super) focal: f32,
    pub(super) horizon: f32,
    pub(super) rgb: Vec<u8>,
    /// The paint of this match, with `close`.
    pub(super) style: Option<Style>,
    /// The darkness of this picture, if there is any (lamplight.rs).
    pub(super) gloom: Option<super::lamplight::Gloom<'a>>,
    /// The picture is that of the camera on his chest, or a part it is put together from (bodycam.rs).
    pub(super) worn: Option<super::bodycam::Pose>,
    /// Where somebody asks how far away every point is, line by line (bodycam.rs).
    pub(super) fars: Option<std::sync::Arc<Vec<std::sync::OnceLock<Box<[f32; H]>>>>>,
    /// Where only a part of it is ever looked at, which rows of every line: what nobody sees is not painted, only filled with what is beside it (bodycam.rs).
    pub(super) wants: Option<Wanted>,
}

/// A bit for every row, line by line.
pub(super) type Wanted = Vec<[u64; H.div_ceil(64)]>;
/// Of a painting wider than this, which is seen only where the glass is out of focus, the ground is painted in every second row.
const SHARP_FOCAL: f32 = 300.0;

/// Whether a row of a line is wanted. None: all are.
#[inline]
pub(super) fn wanted(line: Option<&[u64; H.div_ceil(64)]>, y: usize) -> bool {
    line.is_none_or(|l| l[y / 64] >> (y % 64) & 1 == 1)
}

/// A line of sight over the ground, one long, and the cosine between it and the middle of the picture.
#[derive(Clone, Copy)]
pub(super) struct Line {
    pub dx: f32,
    pub dz: f32,
    pub square: f32,
}

pub(super) fn ink(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| v.clamp(0.0, 255.0) as u8)
}

pub(super) fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn grain(seed: u64, x: f32, z: f32) -> f32 {
    (hash2(seed, x.floor() as i32, z.floor() as i32) & 255) as f32 / 255.0
}

/// A picture that comes by a weak signal: rows of noise, and rows that have slipped aside. `much`: 0 none, 1 nothing but that.
fn tears(rgb: &mut [u8], much: f32, step: u64) {
    if much <= 0.0 {
        return;
    }
    rgb.par_chunks_mut(W * 3).enumerate().for_each(|(row, line)| {
        let dice = hash2(step ^ 0x746f_726e, (row / 6) as i32, 0);
        if (dice & 255) as f32 / 255.0 > much {
            return;
        }
        line.rotate_right((dice >> 8 & 63) as usize * 3);
        for (x, p) in line.chunks_exact_mut(3).enumerate() {
            let v = (hash2(step ^ 0x6e6f_6973, x as i32 / 2, row as i32) & 255) as f32;
            p.iter_mut().for_each(|c| *c = (f32::from(*c) * (1.0 - 0.7 * much) + v * 0.7 * much) as u8);
        }
    });
}

impl<'a> View<'a> {
    pub fn of(game: &'a Battle) -> Self {
        let me = game.player();
        let half_view = if game.aiming { 22.0f32 } else { 40.0 };
        let focal = if game.config.official_screen && !game.aiming { OFFICIAL_FOCAL } else { W as f32 / 2.0 / half_view.to_radians().tan() };
        View { game, eye: game.camera(), yaw: me.yaw + game.looks_aside, focal, horizon: H as f32 / 2.0 + focal * game.looks_up().tan(), rgb: vec![0; W * H * 3], style: game.config.close.then(|| Style::in_match(game)), gloom: None, worn: None, fars: None, wants: None }
    }

    /// What the camera on his chest looks at, as a pinhole of this focal length would have it, or for what is laid over its picture. `dark`: whether it is
    /// asked how dark it is.
    pub(super) fn from_the_chest(game: &'a Battle, pose: super::bodycam::Pose, dark: bool, focal: f32, horizon: f32) -> Self {
        let mut view = View { eye: pose.at, yaw: pose.yaw, focal, horizon, rgb: Vec::new(), worn: Some(pose), ..View::of(game) };
        if let Some(style) = &view.style {
            game.outdoors.prepare(style, game.config.detailed);
            view.gloom = if !dark || view.is_of_warmth() { None } else { super::lamplight::Gloom::of(game, view.eye, view.yaw) };
        }
        view
    }

    /// The signs of the screen over a finished picture.
    pub(super) fn signs_over(&mut self, rgb: Vec<u8>) -> Vec<u8> {
        self.rgb = rgb;
        self.signs();
        std::mem::take(&mut self.rgb)
    }

    fn put(&mut self, x: usize, y: usize, c: [f32; 3]) {
        let i = (y * W + x) * 3;
        self.rgb[i..i + 3].copy_from_slice(&ink(c));
    }

    pub(super) fn fill(&mut self, x: usize, y: usize, w: usize, h: usize, c: [f32; 3]) {
        for yy in y..(y + h).min(H) {
            for xx in x..(x + w).min(W) {
                self.put(xx, yy, c);
            }
        }
    }

    /// Haze, the light, and the blue of the zone's wall for what lies beyond it.
    pub(super) fn lit(&self, c: [f32; 3], far: f32, curtain: f32) -> [f32; 3] {
        let c = match &self.style {
            Some(s) => mix(c, s.haze, 1.0 - 0.5f32.powf(far / s.half_gone_m)),
            None => mix(c, SKY, (far / FAR).min(1.0).powi(2) * 0.75),
        };
        if far > curtain { mix(c, BLUE, self.style.as_ref().map_or(0.4, |s| outdoors::wall(s, curtain))) } else { c }
    }

    /// 1 where the sun reaches a place, 0 in the shadow of something. With `close` only.
    pub(super) fn sunny(&self, at: [f32; 3]) -> f32 {
        self.style.as_ref().map_or(1.0, |s| self.game.outdoors.sunny(self.game, s, at))
    }

    /// Land or water at a place and the light on it, with `close`. `rise`: how far over the ground, among the tops of a far wood.
    pub(super) fn earth(&self, style: &Style, x: f32, z: f32, rise: f32, bare: bool, kept: &mut outdoors::Wide) -> [[f32; 3]; 2] {
        self.game.outdoors.earth(self.game, style, self.eye, self.focal, x, z, rise, bare, kept)
    }

    /// Through a scope: the picture as before, and in the lens in the middle what lies far.
    fn through_scope(self, black: bool) -> GameFrame {
        let game = self.game;
        let (eye, yaw, pitch) = (self.eye, self.yaw, game.player().pitch);
        let style = self.style;
        let near = View { focal: game.focal() * 1.2, horizon: H as f32 / 2.0 + game.focal() * 1.2 * pitch.tan(), ..View::of(game) };
        let mut out = near.scene();
        let (times, wide) = game.scope_view();
        let far = game.focal() * times;
        let lens = View { game, eye, yaw, focal: far, horizon: H as f32 / 2.0 + far * pitch.tan(), rgb: vec![0; W * H * 3], style, gloom: None, worn: None, fars: None, wants: None }.scene();
        let r = H as f32 * wide;
        for y in 0..H {
            for x in 0..W {
                let off = (x as f32 - W as f32 / 2.0).hypot(y as f32 - H as f32 / 2.0);
                if off > r * 1.45 {
                    continue;
                }
                let cross = game.reticle(x as i32 - (W / 2) as i32, y as i32 - (H / 2) as i32, r);
                let c = if off > r || black { [22, 22, 24] } else if let Some(c) = cross { c } else { [0, 1, 2].map(|c| lens.rgb[(y * W + x) * 3 + c]) };
                out.rgb[(y * W + x) * 3..][..3].copy_from_slice(&c);
            }
        }
        let mut over = View { game, eye, yaw, focal: far, horizon: 0.0, rgb: out.rgb, style, gloom: None, worn: None, fars: None, wants: None };
        over.signs();
        GameFrame { width: FRAME_W, height: FRAME_H, rgb: over.rgb }
    }

    pub fn draw(self) -> GameFrame {
        let game = self.game;
        if let Some(cam) = super::from_air::AirCam::of(game).filter(|_| !game.signs_only) {
            // What the drone sees, torn where it is almost out of reach, and the signs of his own screen over it.
            let hung = super::from_air::Hung::of(game);
            let mut view = View { game, eye: self.eye, yaw: self.yaw, focal: self.focal, horizon: self.horizon, style: self.style, gloom: None, worn: None, fars: None, wants: None, rgb: Vec::new() };
            // His eyes are the same that see everything else: white after a stun grenade, behind dark glasses, with a lamp in them.
            let mut rgb = if game.player().blind > 0 { vec![250; W * H * 3] } else {
                let mut rgb = hung.map_or_else(|| super::from_air::picture(game, &cam), |h| super::from_air::filmed(game, &h, super::bodycam::air_turns(game))).rgb;
                let torn = game.sees_from_above().map_or(0.0, |d| game.picture_tears(d));
                tears(&mut rgb, torn, game.step);
                game.through_glasses(&mut rgb);
                if view.style.is_some() {
                    view.dazzles(&mut rgb);
                }
                rgb
            };
            super::shaken::doubles(&mut rgb, game.player().shaken.hold(), game.step);
            super::dazed::veils(&mut rgb, game.player().kit.dazed.veil());
            if let Some(h) = &hung {
                super::bodycam::air_signs(&mut rgb, game, h);
            }
            view.rgb = rgb;
            view.signs();
            return GameFrame { width: FRAME_W, height: FRAME_H, rgb: view.rgb };
        }
        if game.aiming && game.player().scope && !game.signs_only && game.player().blind == 0 {
            return self.through_scope(game.aims_for <= super::real::SCOPE_BLACK || game.player().looks_through().is_some());
        }
        if let Some(pose) = game.worn_camera() {
            return super::bodycam::draw(game, pose);
        }
        let mut view = View { game, eye: self.eye, yaw: self.yaw, focal: self.focal, horizon: self.horizon, style: self.style, gloom: None, worn: None, fars: None, wants: None, rgb: self.scene().rgb };
        view.open_sight();
        view.signs();
        GameFrame { width: FRAME_W, height: FRAME_H, rgb: view.rgb }
    }

    /// The world without signs as two eyes see it, the second so far to the right of the first: for a depth by stereo; and the focal length. The player has one eye only.
    pub fn by_two_eyes(game: &Battle, base: f32) -> ([GameFrame; 2], f32) {
        let both = [0.0, base].map(|b| {
            let mut view = View::of(game);
            let (s, c) = view.yaw.sin_cos();
            (view.eye[0], view.eye[2]) = (view.eye[0] + c * b, view.eye[2] - s * b);
            view.scene()
        });
        (both, View::of(game).focal)
    }

    /// The world without the signs over it.
    fn scene(mut self) -> GameFrame {
        if self.game.signs_only {
            return GameFrame { width: FRAME_W, height: FRAME_H, rgb: self.rgb };
        }
        if self.game.player().blind > 0 || self.game.clouds.iter().any(|c| (c.at[0] - self.eye[0]).hypot(c.at[2] - self.eye[2]).hypot(c.at[1] - self.eye[1]) < c.radius() * 0.85 * self.game.smoke_part(self.game.me)) {
            // White after a stun grenade, grey inside of smoke.
            let shade = if self.game.player().blind > 0 { 250 } else { 196 };
            let shade = if shade == 196 && self.game.config.dark > 0.0 { (196.0 * super::lamplight::Gloom::of(self.game, self.eye, self.yaw).map_or(1.0, |g| g.in_smoke())) as u8 } else { shade };
            self.rgb.fill(shade);
            return GameFrame { width: FRAME_W, height: FRAME_H, rgb: self.rgb };
        }
        if let Some(style) = &self.style {
            self.game.outdoors.prepare(style, self.game.config.detailed);
            self.gloom = if self.is_of_warmth() { None } else { super::lamplight::Gloom::of(self.game, self.eye, self.yaw) };
        }
        let (columns, whose) = self.columns(false, &|_| true);
        let tone = self.style.map(|_| outdoors::Tone::new());
        // A few rows at a time, so that the lines stay near at hand; it took a quarter of the drawing one point after the other.
        const BAND: usize = 16;
        self.rgb.par_chunks_mut(W * 3 * BAND).enumerate().for_each(|(band, rows)| {
            let (high, first) = (rows.len() / (W * 3), band * BAND);
            for (x, column) in columns.iter().enumerate() {
                for (k, c) in column[first..first + high].iter().enumerate() {
                    rows[(k * W + x) * 3..][..3].copy_from_slice(&tone.as_ref().map_or(*c, |t| t.of(*c)));
                }
            }
        });
        let mut rgb = std::mem::take(&mut self.rgb);
        if self.style.is_some() && self.game.homes.is_some() {
            self.house_lamps(&mut rgb);
        }
        if self.game.config.graded && self.style.is_some() {
            let grade = super::grade::Grade::of(self.game.seed);
            if self.game.config.detailed && self.game.config.dark == 0.0 { grade.on_detail(&mut rgb) } else if self.game.config.detailed { grade.on_people(&mut rgb, &|x, y| whose[x][y] > 0) } else { grade.on(&mut rgb) }
        }
        self.game.through_glasses(&mut rgb);
        if self.style.is_some() {
            self.glares(&mut rgb);
        }
        self.through_the_tube(&mut rgb, &whose);
        super::shaken::doubles(&mut rgb, self.game.player().shaken.hold(), self.game.step);
        super::dazed::veils(&mut rgb, self.game.player().kit.dazed.veil());
        GameFrame { width: FRAME_W, height: FRAME_H, rgb }
    }

    /// Every other fighter of whom something can be seen: who, how many points, the middle of them across, and the highest and lowest row.
    pub fn shown(&self) -> Vec<(usize, u32, f32, usize, usize)> {
        if let Some(pose) = self.game.worn_camera() {
            return super::bodycam::shown(self.game, pose);
        }
        let (_, owners) = self.columns(true, &|_| true);
        let mut found: std::collections::BTreeMap<u16, (u32, f32, usize, usize)> = Default::default();
        for (x, owner) in owners.iter().enumerate() {
            for (y, who) in owner.iter().enumerate().filter(|(_, who)| **who > 1) {
                let f = found.entry(*who).or_insert((0, 0.0, H, 0));
                *f = (f.0 + 1, f.1 + x as f32, f.2.min(y), f.3.max(y));
            }
        }
        found.into_iter().map(|(who, (n, x, top, low))| (who as usize - 1, n, x / n as f32 + 0.5, top, low)).collect()
    }

    /// Every upright line of the picture, and to whom each of its points belongs: 0 to nobody, else his number and one.
    /// `people`: only the lines somebody else could stand in; the others stay black and belong to nobody, and so do those that are not `asked` for.
    pub(super) fn columns(&self, people: bool, asked: &(dyn Fn(usize) -> bool + Sync)) -> (Vec<[[u8; 3]; H]>, Vec<[u16; H]>) {
        let blurs = self.game.config.faces_blurred && self.game.watched && !people;
        let t = took::now();
        let mut cards = self.cards();
        self.shapes(&mut cards);
        let t = took::add(0, t);
        let mut by_column: Vec<Vec<(f32, u32)>> = vec![Vec::new(); W];
        for (i, card) in cards.iter().enumerate() {
            let (dx, dz) = (card.x - self.eye[0], card.z - self.eye[2]);
            let far = dx.hypot(dz).max(0.05);
            if let Some(m) = &card.model {
                if let Some((a, b)) = m.columns {
                    // A thing of a room stands against walls and furniture: along every line it lies where its box begins, not where its middle is.
                    for (x, column) in (a as usize..).zip(&mut by_column[a as usize..=b as usize]) {
                        let far = match card.what {
                            What::Prop(p) => {
                                let way = self.yaw + ((x as f32 + 0.5 - W as f32 / 2.0) / self.focal).atan();
                                p.begins([self.eye[0], self.eye[2]], [way.sin(), way.cos()]).map_or(far, |near| near.max(0.05))
                            }
                            _ => far,
                        };
                        column.push((far, i as u32));
                    }
                }
                continue;
            }
            let off = turn_between(self.yaw, dx.atan2(dz));
            if off.abs() > 1.2 || card.half < 0.0 {
                continue;
            }
            let depth = far * off.cos();
            let (mid, half) = (W as f32 / 2.0 + self.focal * off.tan(), self.focal * card.half / depth.max(0.05));
            let (a, b) = ((mid - half).max(0.0), (mid + half).min(W as f32 - 1.0));
            if a <= b {
                for column in &mut by_column[a as usize..=b as usize] {
                    column.push((far, i as u32));
                }
            }
        }
        let others = |seen: &[(f32, u32)]| seen.iter().any(|(far, c)| *far < 110.0 && matches!(cards[*c as usize].what, What::Person(_, i) if i != self.game.me));
        // For who is seen nothing that grows behind the last of them matters.
        let last = cards.iter().filter(|c| matches!(c.what, What::Person(_, i) if i != self.game.me)).map(|c| (c.x - self.eye[0]).hypot(c.z - self.eye[2])).filter(|far| *far < 110.0).fold(0.0, f32::max);
        let grows = self.growth(&|x| asked(x) && (!people || others(&by_column[x])), if people { last + 1.0 } else { f32::INFINITY });
        took::add(1, t);
        let beams = if people { Vec::new() } else { self.beams() };
        if !blurs {
            return by_column.par_iter().enumerate().map(|(x, seen)| if !asked(x) || people && !others(seen) { ([[0u8; 3]; H], [0u16; H]) } else { self.column(x, &cards, seen, grows.as_ref(), &beams, None) }).unzip();
        }
        let (mut lines, skin): ((Vec<_>, Vec<_>), Vec<Vec<super::mosaic::Skin>>) = by_column.par_iter().enumerate().map(|(x, seen)| {
            if !asked(x) {
                return (([[0u8; 3]; H], [0u16; H]), Vec::new());
            }
            let mut skin = Vec::new();
            (self.column(x, &cards, seen, grows.as_ref(), &beams, Some(&mut skin)), skin)
        }).unzip();
        let skin = skin.concat();
        let heads = |c: u32| {
            let p = cards[c as usize].model.as_ref()?.shows_face_to(self.eye)?;
            let d = [0, 1, 2].map(|k| p[k] - self.eye[k]);
            let (s, c) = self.yaw.sin_cos();
            let (ahead, aside) = (d[0] * s + d[2] * c, d[0] * c - d[2] * s);
            (ahead > 0.1).then(|| super::mosaic::Head { at: (W as f32 / 2.0 + self.focal * aside / ahead, self.horizon - self.focal * d[1] / ahead), wide: self.focal * super::mosaic::WIDE_M / ahead })
        };
        let over = super::mosaic::covered(&skin, &heads, &|x, y| lines.0[x as usize][y as usize], (W, H));
        over.into_iter().for_each(|(x, y, c)| lines.0[x as usize][y as usize] = c);
        lines
    }

    /// The sun in the dust of the room he is in, by day and with more detail.
    fn beams(&self) -> Vec<super::houses::Beam> {
        let game = self.game;
        let (Some(style), Some(homes)) = (&self.style, game.homes.as_ref().filter(|_| game.config.detailed && game.config.dark < 0.3 && (!game.in_works() || game.is_open()))) else { return Vec::new() };
        game.room_of(self.eye).map_or(Vec::new(), |(house, storey)| homes.beams(house, storey as usize, style.sun, &|at| self.sunny(at)))
    }

    /// Trees, bushes and tufts of this picture, with `close`.
    fn growth(&self, lines: &(dyn Fn(usize) -> bool + Sync), reach: f32) -> Option<Growth> {
        let (style, green) = (self.style?, self.game.green.as_ref()?);
        if !(0..W).any(lines) {
            return None;
        }
        let (sunny, hazy) = (|at: [f32; 3]| self.sunny(at), |c: [f32; 3], far: f32| self.lit(c, far, f32::INFINITY));
        let before: Vec<u32> = std::iter::once(0).chain((0..W).scan(0, |n, x| { *n += u32::from(lines(x)); Some(*n) })).collect();
        let eye = super::plants::Eye { at: self.eye, yaw: self.yaw, focal: self.focal, horizon: self.horizon, wide: W, high: H, style, sunny: &sunny, hazy: &hazy, lines: &before, reach, tilted: None, detailed: self.game.config.detailed && reach.is_infinite(), wind: self.game.step as f32 * super::STEP_S };
        let mut grows = Growth::around(self.game, green, &eye, lines);
        // For who is seen only few lines are looked at.
        if reach.is_infinite() {
            let game = self.game;
            let from = (self.eye[0], self.eye[2]);
            let within = game.zone.outside(from.0, from.1) <= 0.0;
            grows.fan = Some(plants::Fan::of(W, |x, far| {
                let way = self.yaw + ((x - W as f32 / 2.0) / self.focal).atan();
                let (x, z) = (from.0 + way.sin() * far, from.1 + way.cos() * far);
                let turf = plants::Turf::at(green, &game.land, &style, x, z, far);
                let curtain = if within && game.zone.outside(x, z) <= 0.0 { f32::INFINITY } else { 0.0 };
                (turf, self.sod(&turf, x, z, far, curtain))
            }));
        }
        Some(grows)
    }

    pub(super) fn cards(&self) -> Vec<Card<'a>> {
        let near = |x: f32, z: f32, reach: f32| (x - self.eye[0]).hypot(z - self.eye[2]) < reach;
        let game = self.game;
        // Behind its own shoulder it sees itself.
        let own = usize::from(self.worn.is_some() || self.eye == game.player().eye() || game.is_in_the_plane(game.me));
        let people = game.fighters.iter().enumerate().filter(|(i, f)| (own == 0 || *i != game.me) && !game.is_in_the_plane(*i) && f.alive && near(f.x, f.z, FAR));
        let people = people.map(|(i, f)| Card { x: f.x, y: f.y, z: f.z, half: if f.stance == 2 && f.stretched { 1.55 } else if f.stance == 2 { 0.85 } else if f.lean != 0.0 { 1.0 } else { 0.55 }, what: What::Person(f, i), model: None });
        let things = game.loot.iter().filter(|l| !l.taken && near(l.x, l.z, 60.0));
        let flying = game.flying.iter().filter(|g| near(g.at[0], g.at[2], 60.0)).map(|g| Card { x: g.at[0], y: g.at[1] - 0.05, z: g.at[2], half: 0.12, what: What::Thing(g.kind), model: None });
        let clouds = game.clouds.iter().filter(|c| near(c.at[0], c.at[2], FAR)).map(|c| (c, c.radius() * game.smoke_part(self.game.me))).map(|(c, r)| Card { x: c.at[0], y: c.at[1] - r, z: c.at[2], half: r * if game.config.dark > 0.0 { super::lamplight::TORN } else { 1.0 }, what: What::Smoke(r), model: None });
        let cars = game.cars.iter().enumerate().filter(|(i, c)| game.drives != Some(*i) && near(c.x, c.z, FAR)).map(|(_, c)| Card { x: c.x, y: game.land.height(c.x, c.z), z: c.z, half: 2.2, what: What::Car(c), model: None });
        let bodies = game.bodies().filter(|(_, at)| near(at[0], at[2], FAR)).map(|(i, _)| Card { x: game.fighters[i].x, y: game.fighters[i].y, z: game.fighters[i].z, half: 1.0, what: What::Body(&game.fighters[i], i), model: None });
        let boxes = game.others().filter(|f| f.fell.is_some() && near(f.x, f.z, FAR)).map(|f| {
            let (x, z) = (f.x + 0.9 * f.yaw.cos(), f.z - 0.9 * f.yaw.sin());
            Card { x, y: game.lies_at(x, z, f.y + 0.1), z, half: 0.4, what: What::Box, model: None }
        });
        let shards = game.shards.iter().map(|s| (s, &game.blocks[s.pane as usize])).map(|(s, b)| (s, [(b.lo[0] + b.hi[0]) / 2.0 + s.way[0] * 0.5, (b.lo[1] + b.hi[1]) / 2.0 + s.way[1] * 0.5], b.y[0]));
        let shards = shards.filter(|(_, at, _)| near(at[0], at[1], 30.0)).map(|(s, at, y)| Card { x: at[0], y: game.lies_at(at[0], at[1], y), z: at[1], half: 2.0, what: What::Shards(s), model: None });
        let me = game.player();
        let bits = game.bits.iter().filter(|b| game.step < b.step + super::armour::BITS_LIE && near(b.at[0], b.at[2], 40.0)).map(|b| Card { x: b.at[0], y: b.at[1], z: b.at[2], half: 2.0, what: What::Bits(b), model: None });
        let kicks = (own == 1 && self.style.is_some() && me.alive && me.is_kicking() && (self.worn.is_some() || self.eye == me.eye())).then(|| Card { x: me.x, y: me.y, z: me.z, half: 1.2, what: What::Kicks(me), model: None });
        let plane = game.flies_there().filter(|(at, _)| near(at[0], at[2], 900.0) && !(self.worn.is_some() && game.is_in_the_plane(game.me))).map(|(at, way)| Card { x: at[0], y: at[1], z: at[2], half: 20.0, what: What::Plane(way), model: None });
        let canopy = (0..game.players()).filter_map(|k| game.canopy(k).map(|c| (&game.fighters[k], c))).map(|(f, (open, down))| Card { x: f.x, y: f.y, z: f.z, half: 7.0, what: What::Canopy(open, down, f.yaw), model: None });
        let lying = game.lying.iter().filter(|l| !l.taken && near(l.at[0], l.at[2], 60.0)).map(|l| Card { x: l.at[0], y: l.at[1], z: l.at[2], half: 0.45, what: What::Find(l.what), model: None });
        let wares = game.raid.iter().flat_map(|r| r.lying.iter()).filter(|l| !l.taken && near(l.at[0], l.at[2], 40.0)).map(|l| Card { x: l.at[0], y: l.at[1], z: l.at[2], half: 0.45, what: What::Ware(l.ware), model: None });
        let drones = game.drones.iter().filter(|d| d.at != self.eye && near(d.at[0], d.at[2], 160.0)).map(|d| Card { x: d.at[0], y: d.at[1] - 0.07, z: d.at[2], half: 0.3, what: What::Drone(d.camera, d.round, d.is_whole()), model: None });
        let wrecks = game.wrecks.iter().filter(|at| near(at[0], at[2], 60.0)).map(|at| Card { x: at[0], y: at[1] - 0.05, z: at[2], half: 0.3, what: What::Drone(0, at[0] * 7.0, false), model: None });
        let trips = game.trips.iter().filter(|t| near(t.ends[0][0], t.ends[0][2], 30.0)).map(|t| Card { x: t.ends[0][0], y: t.ends[0][1], z: t.ends[0][2], half: 5.0, what: What::Trip(t), model: None });
        // What of the houses is only drawn, as far as each is worth it. One storey is hidden from another, and from outside one sees little.
        let home = (!game.props().is_empty()).then(|| game.room_of(self.eye)).flatten();
        let seen = move |p: &&super::props::Prop| {
            let ([x, z], half) = p.middle();
            let far = (x - self.eye[0]).hypot(z - self.eye[2]);
            if p.house == super::outdoor_things::NOWHERE {
                return far < p.reach + half;
            }
            let inside = home.is_some_and(|(h, _)| h == p.house as usize);
            let same = home.is_some_and(|(_, s)| s == p.storey || p.climbs && s == p.storey + 1);
            far < p.reach + half && if inside { same } else { far < 30.0 + half && self.eye[1] < p.at[1] + 3.5 + 0.7 * far }
        };
        let props = game.props().iter().filter(seen).map(|p| { let ([x, z], half) = p.middle(); Card { x, y: p.at[1], z, half: half + 0.3, what: What::Prop(p), model: None } });
        props.chain(people).chain(drones).chain(wrecks).chain(trips).chain(wares).chain(lying).chain(bits).chain(kicks).chain(plane).chain(canopy).chain(shards).chain(bodies).chain(boxes).chain(flying).chain(clouds).chain(cars).chain(things.map(|l| Card { x: l.x, y: l.y, z: l.z, half: 0.45, what: What::Thing(l.kind), model: None })).collect()
    }

    fn look(&self) -> Option<Look<'_>> {
        self.style.as_ref().map(|style| Look { eye: self.eye, yaw: self.yaw, focal: self.focal, horizon: self.horizon, style })
    }

    /// Gives everybody and everything that may be in the picture its true shape.
    fn shapes(&self, cards: &mut Vec<Card<'a>>) {
        let Some(look) = self.look() else { return };
        let (sy, cy) = self.yaw.sin_cos();
        cards.retain(|c| {
            let (dx, dz) = (c.x - self.eye[0], c.z - self.eye[2]);
            let (ahead, aside) = (dx * sy + dz * cy, dx * cy - dz * sy);
            ahead > -c.half - 4.0 && aside.abs() < (ahead + 6.0) * (W as f32 / 2.0 / self.focal) + 6.0
        });
        cards.par_iter_mut().enumerate().for_each(|(n, c)| {
            let far = (c.x - self.eye[0]).hypot(c.z - self.eye[2]);
            let Some(mut model) = self.model_of(n, c, far / self.focal) else {
                if matches!(c.what, What::Person(..)) {
                    c.half = -1.0;
                }
                return;
            };
            model.seen_from(&look, &|p| self.sunny(p));
            if let What::Prop(p) = c.what {
                self.dresses_prop(p, &mut model);
            }
            c.model = Some(model);
        });
    }

    /// What a thing gets before it is looked at: the light of its room, and over the last quarter of the way to where it is no more drawn it thins out.
    pub(super) fn dresses_prop(&self, p: &super::props::Prop, m: &mut Model) {
        self.lights_indoors(p, m);
        let ([x, z], half) = p.middle();
        let far = (x - self.eye[0]).hypot(z - self.eye[2]) - half;
        m.fade = ((p.reach - far) / (0.25 * p.reach)).clamp(0.0, 1.0);
        if m.fade < 1.0 {
            m.dark.iter_mut().for_each(|d| d.deep *= m.fade);
        }
    }

    /// A thing of a room gets the light of the room, not that of the open shade: its paints are made so much lighter or darker.
    pub(super) fn lights_indoors(&self, p: &super::props::Prop, m: &mut Model) {
        let (Some(style), Some(homes)) = (&self.style, &self.game.homes) else { return };
        let Some(by) = homes.indoors(style, self.game, p.house as usize, p.at) else { return };
        m.open = [0.0; 3];
        for s in &mut m.all {
            for c in [&mut s.paint.c, &mut s.paint.c2, &mut s.paint.c3] {
                *c = std::array::from_fn(|k| c[k] * by[k]);
            }
        }
    }

    /// The true shape of the `n`th of them, where a point of the picture is `point` metres wide. Smoke has none, nor has he into whose neck the eye was pushed.
    pub(super) fn model_of(&self, n: usize, c: &Card, point: f32) -> Option<Model> {
        let game = self.game;
        // How the ground rises to the right and before what lies there; a floor of a house does not.
        let lean = |c: &Card, yaw: f32| game.rise_under(c.x, c.y, c.z, yaw);
        let at = [c.x, c.y, c.z];
        Some(match c.what {
            What::Smoke(_) => return None,
            What::Prop(p) => p.model(point)?,
            // The eye behind his shoulder is pushed into his neck by a wall: then he is not drawn.
            What::Person(f, i) if i == game.me && f.is_not_drawn_from(self.eye) => return None,
            // What a hurt arm adds to a reload is not for the figure to know: it does all of it, only slower.
            What::Person(f, i) if game.config.detailed && f.reload_left > 0 && game.wounds_load(i) > 1.0 => {
                let mut as_if = f.clone();
                as_if.reload_left = figure::reloads::left_when_sound(f, game.wounds_load(i));
                figure::people::somebody(game.seed, &as_if, i, game.doing(i), lean(c, f.yaw), point)
            }
            What::Person(f, i) => figure::people::somebody(game.seed, f, i, game.doing(i), lean(c, f.yaw), point),
            What::Body(f, i) if game.config.detailed => figure::persons::fallen(game.seed, f, i, game.band_of(i), lean(c, f.yaw), point),
            What::Body(f, i) => figure::people::fallen(game.seed, f, i, lean(c, f.yaw), point),
            What::Plane(way) => figure::flight::plane(at, way, point),
            What::Canopy(open, down, yaw) => figure::flight::canopy(at, yaw, game.seed, open, down, point),
            What::Shards(s) => figure::goods::shards(at, &game.blocks[s.pane as usize], s.way, (game.step.saturating_sub(s.step)) as f32 * super::STEP_S, &|x, z, from| game.lies_at(x, z, from), point),
            What::Bits(b) => figure::armour::bits(b, (game.step.saturating_sub(b.step)) as f32 * super::STEP_S, &|x, z, from| game.lies_at(x, z, from), point),
            What::Kicks(f) => figure::people::own_leg(game.seed, f, game.doing(game.me), point),
            What::Drone(camera, way, turns) if game.config.detailed => figure::things::drone(at, camera, way, turns, point),
            What::Drone(camera, way, turns) => figure::goods::drone(at, camera, way, turns, point),
            What::Trip(t) if game.config.detailed => figure::things::trip(t.ends, point),
            What::Trip(t) => figure::goods::trip(t.ends, point),
            What::Box if game.config.detailed => figure::things::crate_of(at, c.x * 3.0 + c.z, game.seed, (c.x * 10.0) as usize, point),
            What::Box => figure::goods::crate_of(at, c.x * 3.0 + c.z, game.seed, (c.x * 10.0) as usize, point),
            What::Find(what) if game.config.detailed => figure::things::find(&what, at, game.seed, point),
            What::Find(what) => figure::goods::find(&what, at, game.seed, point),
            What::Ware(ware) if game.config.detailed => figure::things::ware(ware, at, game.seed, point),
            What::Ware(ware) => figure::wares::ware(ware, at, game.seed, point),
            What::Thing(kind) => {
                let lies = game.loot.iter().rev().find(|l| l.x == c.x && l.z == c.z && l.kind == kind);
                if game.config.detailed {
                    return Some(figure::things::thing(kind, lies.map_or(0, |l| if l.kind == LootKind::Ammo { game.make_of_loot(l).map_or(0, |g| g + 1) } else { l.gun }), lies.and_then(|l| game.kit_of(l)), at, game.seed, point));
                }
                match lies.and_then(|l| game.kit_of(l)) {
                    Some(kit) => figure::armour::thing(kind, kit, at, game.seed, point),
                    None => figure::goods::thing(kind, lies.map_or(0, |l| l.gun), at, game.seed, point),
                }
            }
            What::Car(car) => {
                let number = game.cars.iter().position(|other| std::ptr::eq(other, car)).unwrap_or(n);
                figure::goods::car(at, car.yaw, game.seed, number, 0.0, lean(c, car.yaw).map(|v| v.clamp(-0.4, 0.4)), point)
            }
        })
    }

    /// One upright line of the picture, from the top.
    /// `skin`: where its points of faces are to be written down.
    fn column(&self, x: usize, cards: &[Card], seen: &[(f32, u32)], grows: Option<&Growth>, beams: &[super::houses::Beam], skin: Option<&mut Vec<super::mosaic::Skin>>) -> ([[u8; 3]; H], [u16; H]) {
        // Of each point of a face: whose card it is of and what was painted there.
        let mut faces: Option<Box<[(u32, [u8; 3]); H]>> = skin.is_some().then(|| Box::new([(u32::MAX, [0; 3]); H]));
        let t = took::now();
        let (mut out, mut whose) = ([[0u8; 3]; H], [0u16; H]);
        let mut hits: Vec<(f32, f32, u32)> = Vec::new();
        let slope = (x as f32 + 0.5 - W as f32 / 2.0) / self.focal;
        let aside = slope.atan();
        let (dx, dz) = ((self.yaw + aside).sin(), (self.yaw + aside).cos());
        let square = aside.cos();
        let line = Line { dx, dz, square };
        let game = self.game;
        let (ex, ey, ez) = (self.eye[0], self.eye[1], self.eye[2]);
        // Where the way leaves the zone, or enters it when the player stands outside.
        let curtain = {
            let (px, pz) = (ex - game.zone.x, ez - game.zone.z);
            let (b, c) = (px * dx + pz * dz, px * px + pz * pz - game.zone.r * game.zone.r);
            let d = b * b - c;
            if c > 0.0 { 0.0 } else { -b + d.max(0.0).sqrt() }
        };
        let wants = self.wants.as_ref().map(|w| &w[x]);
        let (horizon, focal) = (self.horizon, self.focal);
        let row_of = |h: f32, far: f32| horizon - focal * (h - ey) / (far * square);
        // What this line of sight meets, from near to far. A wall that stands on the ground and rises out of the picture shuts off
        // everything behind it: neither ground nor things nor people are looked at there.
        let mut shut = f32::INFINITY;
        game.along(ex, ez, dx, dz, FAR, |ids, leaves| {
            for &i in ids {
                let b = &game.blocks[i as usize];
                if b.solid == Solid::Slope {
                    continue;
                }
                if b.solid == Solid::Door {
                    // Where it stands just now, not where it is when it is shut.
                    if let Some(met) = game.leaf_as_it_stands(i).and_then(|l| l.crossed([ex, ez], [dx, dz])).filter(|m| m.near <= shut) {
                        hits.push((met.near.max(0.02), met.far.max(0.02), i));
                    }
                    continue;
                }
                let (mut near, mut far) = (0.0f32, f32::INFINITY);
                for (o, d, lo, hi) in [(ex, dx, b.lo[0], b.hi[0]), (ez, dz, b.lo[1], b.hi[1])] {
                    if d.abs() < 1e-7 {
                        if o < lo || o > hi {
                            far = -1.0;
                        }
                        continue;
                    }
                    let (p, q) = ((lo - o) / d, (hi - o) / d);
                    near = near.max(p.min(q));
                    far = far.min(p.max(q));
                }
                let there = near <= far;
                let near = near.max(0.02);
                let far = far.max(near); // the eye may stand at its very face
                // With `close` splinters stay in the frame.
                if there && near <= shut && !(b.solid == Solid::Glass && game.homes.is_none() && game.broken.contains(&i)) {
                    hits.push((near, far, i));
                    if b.solid == Solid::Wall && row_of(b.y[1], near) <= -1.0 && b.y[0] <= game.land.height(ex + dx * near, ez + dz * near) - 0.02 {
                        shut = near;
                    }
                }
            }
            shut <= leaves
        });
        if let Some(green) = game.green.as_ref().filter(|_| grows.is_none()) {
            super::world::walk_cells(&green.grid, game.cells_across(), ex, ez, dx, dz, FAR.min(shut), |ids, leaves| {
                for &i in ids {
                    let p = &green.plants[i as usize];
                    let (px, pz) = (p.x - ex, p.z - ez);
                    let (along, aside) = (px * dx + pz * dz, px * dz - pz * dx);
                    if aside.abs() < p.r && along > 0.0 && !p.holds(self.eye) {
                        let half = (p.r * p.r - aside * aside).sqrt();
                        hits.push(((along - half * 0.7).max(0.05), along + half, i | PLANT));
                    }
                }
                shut <= leaves
            });
        }
        hits.retain(|h| h.0 <= shut);
        let front = self.nearest_walls(&hits, line);
        let t = took::add(2, t);
        // The ground from the feet to the horizon: every step fills the rows it rises above the ones before.
        let mut depth = [f32::INFINITY; H];
        let mut grassy = [false; H];
        // How much of the earth the bed of a meadow or the floor of a house hides.
        let mut over = [0.0f32; H];
        let (mut filled, mut far) = (H, 0.35f32);
        // With `close` the grass is asked about at a few places along the line, and between two of them it is something between.
        let mut rungs = plants::Rungs::of(grows.and_then(|g| g.fan.as_ref()), x as f32 + 0.5);
        let mut before = far;
        // Where the step began that filled a row.
        let mut since = [0.35f32; H];
        // The highest the ground rises in the picture, to a part of a row.
        let mut crest = H as f32;
        let lately = super::houses::Lately::new();
        // In a works one stands on slabs everywhere: neither land nor sky is ever seen, and nobody has to paint them. Some maps have a sky, and land beyond their walls.
        let ends = if game.in_works() && !game.is_open() { 0.0 } else if self.style.is_some() { outdoors::LAND_ENDS_M } else { FAR * 1.4 };
        let turf_at = |green: &super::green::Green, far: f32| plants::Turf::at(green, &game.land, self.style.as_ref().expect("with `close`"), ex + dx * far, ez + dz * far, far);
        // Every row of a step gets the look of its own place, else the steps would show as bands.
        let sod_at = |at: f32, turf: &plants::Turf| self.sod(turf, ex + dx * at, ez + dz * at, at, curtain);
        let meadow = |out: &mut [[u8; 3]; H], over: &mut [f32; H], rungs: &mut plants::Rungs, g: &Growth, rows: std::ops::Range<usize>, before: f32, far: f32| {
            let part = (far - before) / rows.len() as f32;
            let grain = rungs.grain(far, (far / focal * part).sqrt(), game.config.detailed);
            rungs.paint(sod_at);
            let mut last: Option<[u8; 3]> = None;
            for y in rows.clone().step_by(grain.every) {
                let to = (y + grain.every).min(rows.end);
                if let Some(c) = last.filter(|_| !(y..to).any(|y| wanted(wants, y))) {
                    (over[y..to].fill(1.0), out[y..to].fill(c));
                    continue;
                }
                let at = before + part * ((rows.end - y) as f32 - 0.5);
                let (x, z) = (ex + dx * at, ez + dz * at);
                // Towards a border and on steep ground the earth takes over, and that is painted after.
                let closed = rungs.closed(at) * if game.config.detailed { rungs.whole(at) } else { 1.0 };
                if closed < 0.05 {
                    continue;
                }
                over[y..(y + grain.every).min(rows.end)].fill(if closed > 0.95 { 1.0 } else { closed });
                let c = ink(rungs.at(&grain, at, x, z, game.outdoors.open(game, self.style.as_ref().expect("with `close`"), x, z, at), g.shade(x, z)));
                out[y..(y + grain.every).min(rows.end)].fill(c);
                last = wants.map(|_| c);
            }
        };
        // With `close` every row finds its own place between two steps, so they may be longer.
        let longer = if grows.is_some() { 1.4 } else { 1.0 };
        while far < ends && filled > 0 && far < shut + 1.0 {
            let (gx, gz) = (ex + dx * far, ez + dz * far);
            let mut bed = game.land.height(gx, gz);
            if self.style.is_some() {
                if row_of(bed + outdoors::CANOPY_HIGH_M, far) < filled as f32 + 1.0 {
                    bed += outdoors::canopy(game, gx, gz, bed, far);
                }
                crest = crest.min(row_of(bed.max(0.0), far));
            }
            let on = far * if far > FAR * 1.4 { 0.02 } else { 0.011 };
            // Not even the highest grass there would rise over what is before it.
            if grows.is_some() && row_of(bed.max(0.0) + 1.0, far) >= filled as f32 {
                before = far;
                far += (0.03 + on) * longer;
                continue;
            }
            // Blades that stand up from the ground, near by.
            let grass = match &game.green {
                Some(green) if grows.is_some() => {
                    rungs.reach(far, |at| turf_at(green, at));
                    if bed > 0.3 { rungs.skin(gx, gz, far) } else { 0.0 }
                }
                Some(green) if bed > 0.3 && far > 1.2 && far < super::green::GRASS_FAR => {
                    let blade = grain(11, gx * 9.0, gz * 9.0);
                    green.grass(&game.land, gx, gz) * (0.3 + 0.7 * blade)
                }
                _ => 0.0,
            };
            if grass > 0.06 {
                let row = (row_of(bed + grass, far) + 0.5).clamp(0.0, H as f32) as usize;
                if row < filled {
                    if let Some(g) = grows {
                        meadow(&mut out, &mut over, &mut rungs, g, row..filled, before, far);
                        depth[row..filled].fill(far);
                        since[row..filled].fill(before);
                        grassy[row..filled].fill(true);
                        filled = row;
                        before = far;
                        far += (0.03 + on) * longer;
                        continue;
                    }
                    let root = ground(game, gx, gz, bed, far);
                    let blade = mix(root, [96.0, 128.0, 52.0], 0.55).map(|v| v * (0.72 + 0.5 * grain(12, gx * 14.0, gz * 14.0)));
                    let foot = row_of(bed, far);
                    for y in row..filled {
                        // Dark at the root and light at the tip.
                        let up = ((foot - y as f32) / (foot - row as f32).max(1.0)).clamp(0.0, 1.0);
                        out[y] = ink(self.lit(blade.map(|v| v * (0.7 + 0.35 * up)), far, curtain));
                        depth[y] = far;
                    }
                    grassy[row..filled].fill(true);
                    filled = row;
                }
            }
            let row = (row_of(bed.max(0.0), far) + 0.5).clamp(0.0, H as f32) as usize;
            if row < filled {
                if self.style.is_none() {
                    out[row..filled].fill(ink(self.lit(ground(game, gx, gz, bed, far), far, curtain)));
                }
                depth[row..filled].fill(far);
                since[row..filled].fill(before);
                // Where grass grows, what lies between its tufts; far off the earth says it all.
                if let Some(g) = grows.filter(|_| bed > 0.0 && far < FAR * 0.9 && !rungs.bare()) {
                    meadow(&mut out, &mut over, &mut rungs, g, row..filled, before, far);
                }
                self.floor_on_earth(&mut out, &mut over, line, bed, far, row..filled, &front, curtain, &lately);
                filled = row;
            }
            before = far;
            far += (0.03 + on) * longer;
        }
        let t = took::add(3, t);
        // The steps only say what hides. Every point of the ground is painted where its own look meets it, or the steps would show as bands.
        if let Some(style) = &self.style {
            let mut kept = outdoors::Wide::default();
            let mut last = [0u8; 3];
            let loose = wants.is_some() && focal < SHARP_FOCAL;
            for y in (filled..H).filter(|y| over[*y] < 1.0) {
                if loose && y % 2 == 1 && y > filled + 1 && y + 1 < H && over[y - 1] == 0.0 && over[y] == 0.0 && over[y + 1] == 0.0 {
                    continue;
                }
                // Neither what nobody looks at, nor what a wall stands before.
                if y > filled && (!wanted(wants, y) || game.config.detailed && front[y] < since[y] - 0.05) {
                    out[y] = last;
                    continue;
                }
                let (before, after, falls) = (since[y], depth[y], (horizon - y as f32 - 0.5) * square / focal);
                let above = |t: f32| ey + falls * t - game.land.surface(ex + dx * t, ez + dz * t);
                let (a, b) = (above(before).max(0.0), above(after));
                let at = if b < a { (before + (after - before) * a / (a - b)).clamp(before, after) } else { after };
                let (x, z) = (ex + dx * at, ez + dz * at);
                let rise = if at > FAR * 0.9 { (ey + falls * at - game.land.surface(x, z)).max(0.0) } else { 0.0 };
                let [c, light] = self.earth(style, x, z, rise, true, &mut kept);
                // With more detail the ground near by is seen between the blades, and it is dark under what stands there.
                let light = if let Some(g) = grows.filter(|_| game.config.detailed) { let by = plants::kept(g.shade(x, z)); light.map(|v| v * by) } else { light };
                let c = self.lit([0, 1, 2].map(|k| c[k] * light[k]), at, curtain);
                out[y] = ink(if over[y] > 0.0 { mix(c, out[y].map(f32::from), over[y]) } else { c });
                last = out[y];
            }
        }
        if wants.is_some() && focal < SHARP_FOCAL && self.style.is_some() {
            for y in (filled + 2..H.saturating_sub(1)).filter(|y| y % 2 == 1 && over[*y - 1] == 0.0 && over[*y] == 0.0 && over[*y + 1] == 0.0) {
                out[y] = std::array::from_fn(|k| ((u16::from(out[y - 1][k]) + u16::from(out[y + 1][k])) / 2) as u8);
            }
        }
        let t = took::add(4, t);
        for y in 0..if game.in_works() && !game.is_open() { 0 } else { filled } {
            if let Some(style) = &self.style {
                if y > 0 && y + 1 < filled && !wanted(wants, y) {
                    out[y] = out[y - 1];
                    continue;
                }
                let up = (horizon - y as f32 - 0.5) * square / focal;
                let long = (1.0 + up * up).sqrt();
                let mut sky = game.outdoors.sky(style, [dx / long, up / long, dz / long], game.config.detailed);
                if up * curtain < 75.0 {
                    let round = (ex + dx * curtain - game.zone.x).atan2(ez + dz * curtain - game.zone.z) * game.zone.r;
                    sky = mix(sky, BLUE, outdoors::wall_in_the_sky(style, curtain, up.max(0.0) * curtain, round));
                }
                // The edge of a hill against the sky, no harder than a point.
                let part = if y + 1 == filled && filled < H { (filled as f32 - crest).clamp(0.0, 0.5) } else { 0.0 };
                out[y] = ink(if part > 0.0 { mix(sky, out[filled].map(f32::from), part) } else { sky });
                continue;
            }
            let below = y as f32 + 0.5 - horizon;
            let sky = mix(SKY, [96.0, 140.0, 200.0], (-below / H as f32).clamp(0.0, 1.0));
            out[y] = ink(if (y as f32) > row_of(ey + 60.0, curtain.max(1.0)) { mix(sky, BLUE, 0.4) } else { sky });
        }
        let t = took::add(5, t);
        hits.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then(a.2.cmp(&b.2)));
        hits.dedup_by_key(|h| h.2);
        // First what lies flat, seen from above or from below, by how far every point of it is: on a floor stand walls and people.
        let base = |b: &super::world::Block| match b.solid {
            Solid::Wall => mix([176.0, 160.0, 132.0], [140.0, 120.0, 98.0], grain(3, b.lo[0], b.lo[1])),
            Solid::Roof | Solid::Slope => mix([150.0, 78.0, 58.0], [96.0, 98.0, 104.0], grain(5, b.lo[0], b.lo[1])),
            Solid::Leaves => mix([52.0, 88.0, 40.0], [78.0, 112.0, 50.0], grain(6, b.lo[0], b.lo[1])),
            Solid::Floor => mix([134.0, 104.0, 72.0], [112.0, 84.0, 58.0], grain(5, b.lo[0], b.lo[1])),
            Solid::Rock => [128.0, 128.0, 132.0],
            Solid::Trunk => [92.0, 68.0, 44.0],
            Solid::Glass => [190.0, 214.0, 224.0],
            Solid::Door => [120.0, 96.0, 72.0],
        };
        let rich = game.green.is_some();
        // A shape between two distances is looked for from the highest to the lowest row it can have.
        let upper = |h: f32, a: f32, b: f32| row_of(h, a).min(row_of(h, b));
        let lower = |h: f32, a: f32, b: f32| row_of(h, a).max(row_of(h, b));
        for &(near, far, i) in hits.iter().filter(|h| h.2 & PLANT == 0) {
            let b = &game.blocks[i as usize];
            if rich && b.solid == Solid::Leaves || grows.is_some() && b.solid == Solid::Trunk {
                continue;
            }
            if self.style.is_some() && b.solid != Solid::Trunk {
                self.built_flat(&mut Canvas { out: &mut out, whose: &mut whose, depth: &mut depth, front: &front, wants }, line, near, far, i, curtain);
                continue;
            }
            let flat = if b.solid == Solid::Glass { None } else if ey > b.y[1] { Some((row_of(b.y[1], far), row_of(b.y[1], near), b.y[1], 1.08)) } else if ey < b.y[0] { Some((row_of(b.y[0], near), row_of(b.y[0], far), b.y[0], 0.55)) } else { None };
            if let Some((a, z, high, light)) = flat {
                for y in rows(a, z) {
                    let at = (focal * (ey - high) / ((y as f32 + 0.5 - horizon) * square)).clamp(near, far);
                    if depth[y] >= at {
                        let ridge = if rich && at < FINE_M { flat_grain(b, ex + dx * at, ez + dz * at) } else { 1.0 };
                        out[y] = ink(self.lit(base(b).map(|v| v * light * ridge), at, curtain));
                        depth[y] = at + 0.02;
                    }
                }
            }
        }
        let t = took::add(6, t);
        self.shadows(&mut out, &depth, &grassy, x, cards, seen);
        let mut t = took::add(7, t);
        let mut nearest = [f32::INFINITY; H];
        // At dusk and at night how far away the smoke is that covers a point.
        let mut smoky = if game.config.dark > 0.0 && self.gloom.is_some() { vec![f32::INFINITY; H] } else { Vec::new() };
        let mut flares: Vec<super::lamplight::Flare> = if self.gloom.is_some() { vec![None; H] } else { Vec::new() };
        let mut cards_left: Vec<&(f32, u32)> = seen.iter().filter(|c| c.0 <= shut + 0.5).collect();
        cards_left.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        let mut cards_left = cards_left.into_iter().peekable();
        // What grows is painted between the walls and the people, as far as the next of them.
        let mut leafy = grows.map_or_else(plants::Line::default, |g| g.line(x, shut, square));
        // Where lamps and dark rooms are asked for, how far away everything is that is drawn.
        let mut built = if self.gloom.is_some() || self.fars.is_some() { leafy.far = vec![f32::INFINITY; H]; vec![f32::INFINITY; H] } else { Vec::new() };
        let blue = self.style.as_ref().map_or(0.4, |s| outdoors::wall(s, curtain));
        let beyond = |far: f32| (far > curtain).then_some((BLUE, blue));
        for &(near, far, i) in hits.iter() {
            while let Some((at, c)) = cards_left.next_if(|(at, _)| *at >= near) {
                if let Some(g) = grows {
                    g.paint(x, *at, &mut leafy, &mut out, &mut whose, &depth, square, &beyond);
                    t = took::add(9, t);
                }
                self.card(&mut out, &mut whose, &mut nearest, &mut super::lamplight::Dusk { smoky: &mut smoky, built: &built, leaves: &leafy.far, flares: &mut flares }, x, slope, &cards[*c as usize], *at, curtain, &depth, &grassy, faces.as_deref_mut().map(|f| (f, *c)));
            t = took::add(10, t);
            }
            if i & PLANT != 0 {
                let p = &game.green.as_ref().expect("a bush grows on a green island").plants[(i & !PLANT) as usize];
                let aside = (p.x - ex) * dz - (p.z - ez) * dx;
                let (middle, half) = p.egg();
                let at = (p.x - ex) * dx + (p.z - ez) * dz;
                let crown = Crown { seed: 31 + u64::from(i & !PLANT), aside: aside / p.r, r: p.r, middle, half, shape: 0 };
                self.leaves(&mut out, &mut whose, &depth, &crown, near, at.max(near), upper(middle + half, near, at.max(near)), lower(p.y - 0.05, near, at.max(near)), curtain, square);
                continue;
            }
            let b = &game.blocks[i as usize];
            if let Some(g) = grows {
                if matches!(b.solid, Solid::Leaves | Solid::Trunk) {
                    continue;
                }
                g.paint(x, near, &mut leafy, &mut out, &mut whose, &depth, square, &beyond);
                t = took::add(9, t);
            }
            if rich && b.solid == Solid::Leaves {
                let r = (b.hi[0] - b.lo[0]) / 2.0;
                let (cx, cz) = ((b.lo[0] + b.hi[0]) / 2.0 - ex, (b.lo[1] + b.hi[1]) / 2.0 - ez);
                let (at, aside) = (cx * dx + cz * dz, cx * dz - cz * dx);
                if aside.abs() < r && at > 0.0 {
                    let near = (at - (r * r - aside * aside).sqrt() * 0.7).max(0.05);
                    let (kind, shape) = (hash2(17, b.lo[0] as i32, b.lo[1] as i32), super::green::crown_of(&game.land, b, false));
                    let crown = Crown { seed: kind >> 8, aside: aside / r, r, middle: (b.y[0] + b.y[1]) / 2.0, half: (b.y[1] - b.y[0]) / 2.0, shape };
                    self.leaves(&mut out, &mut whose, &depth, &crown, near, at, upper(b.y[1], near, at), lower(b.y[0], near, at), curtain, square);
                }
                continue;
            }
            if self.style.is_some() && b.solid != Solid::Trunk {
                let before = ((self.gloom.is_some() || self.fars.is_some()) && b.solid != Solid::Glass).then(|| Box::new(out));
                self.built(&mut Canvas { out: &mut out, whose: &mut whose, depth: &mut depth, front: &front, wants }, line, near, far, i, curtain);
                if let Some(before) = before {
                    (0..H).filter(|y| before[*y] != out[*y]).for_each(|y| built[y] = near);
                }
                t = took::add(8, t);
                continue;
            }
            let (hx, hz) = (ex + dx * near, ez + dz * near);
            let facing_x = (hx - b.lo[0]).abs().min((hx - b.hi[0]).abs()) < (hz - b.lo[1]).abs().min((hz - b.hi[1]).abs());
            let shade = if facing_x { 0.78 } else { 1.0 };
            let along = if facing_x { hz } else { hx };
            let base = base(b);
            let (top, bottom) = (row_of(b.y[1], near), row_of(b.y[0], near));
            if b.solid == Solid::Glass {
                // What is behind it is seen through it, paler, with a streak of light.
                for y in rows(top, bottom).filter(|y| depth[*y] >= near) {
                    let streak = ((along * 2.0 + y as f32 * 0.01).fract() < 0.12) as u32 as f32;
                    let c = self.lit(base, near, curtain);
                    out[y] = std::array::from_fn(|k| (f32::from(out[y][k]) * (0.78 - 0.2 * streak) + c[k] * (0.22 + 0.2 * streak)).clamp(0.0, 255.0) as u8);
                }
                continue;
            }
            // How far from the middle of a trunk, and where the ground is under a wall.
            let round = ((b.lo[0] + b.hi[0]) / 2.0 - ex) * dz - ((b.lo[1] + b.hi[1]) / 2.0 - ez) * dx;
            let rises = if rich && b.solid == Solid::Wall { game.land.height(hx, hz) } else { 0.0 };
            for y in rows(top, bottom).filter(|y| depth[*y] >= near) {
                let h = ey + (horizon - y as f32 - 0.5) * near * square / focal;
                let mark = if rich { side_grain(b, i, along, h, near, round, rises) } else { 0.86 + 0.14 * grain(4 + i as u64, along * 3.0, h * 4.0) };
                out[y] = ink(self.lit(base.map(|v| v * shade * mark), near, curtain));
                whose[y] = 0;
            }
        }
        for (at, c) in cards_left {
            if let Some(g) = grows {
                g.paint(x, *at, &mut leafy, &mut out, &mut whose, &depth, square, &beyond);
                t = took::add(9, t);
            }
            self.card(&mut out, &mut whose, &mut nearest, &mut super::lamplight::Dusk { smoky: &mut smoky, built: &built, leaves: &leafy.far, flares: &mut flares }, x, slope, &cards[*c as usize], *at, curtain, &depth, &grassy, faces.as_deref_mut().map(|f| (f, *c)));
            t = took::add(10, t);
        }
        if let Some(g) = grows {
            g.paint(x, 0.0, &mut leafy, &mut out, &mut whose, &depth, square, &beyond);
            t = took::add(9, t);
        }
        if let (Some(skin), Some(faces)) = (skin, faces.as_deref()) {
            // What grass, leaves or a wall have covered since is no face any more. Of who fell nobody keeps count, so there the paint has to be untouched.
            skin.extend(faces.iter().enumerate().filter(|(y, f)| f.0 != u32::MAX && match cards[f.0 as usize].what { What::Person(_, i) => whose[*y] == i as u16 + 1, _ => whose[*y] == 0 && out[*y] == f.1 }).map(|(y, f)| (x as u32, y as u32, f.0)));
        }
        if let Some(style) = self.style.as_ref().filter(|_| !beams.is_empty()) {
            for (y, c) in out.iter_mut().enumerate() {
                let d = [dx, (horizon - y as f32 - 0.5) * square / focal, dz];
                let dust: f32 = beams.iter().map(|b| b.crossed([ex, ey, ez], d)).sum();
                if dust > 0.0 {
                    *c = std::array::from_fn(|k| (f32::from(c[k]) + (255.0 - f32::from(c[k])) * (1.0 - (-0.055 * dust * style.sunlight[k] * 1.4).exp())) as u8);
                }
            }
        }
        if !built.is_empty() {
            (0..H).for_each(|y| built[y] = built[y].min(depth[y]).min(nearest[y]).min(leafy.far.get(y).copied().unwrap_or(f32::INFINITY)).min(smoky.get(y).copied().unwrap_or(f32::INFINITY)));
        }
        if let Some(fars) = &self.fars {
            let _ = fars[x].set(Box::new(std::array::from_fn(|y| built[y])));
        }
        if let Some(gloom) = &self.gloom {
            // The fire before a muzzle shines by itself, wherever nothing was painted over it.
            let shines: Vec<_> = flares.iter().enumerate().filter_map(|(y, f)| f.filter(|f| f.2 == out[y]).map(|f| (y, f))).collect();
            gloom.darkens(&mut out, &built, (dx, dz), square, horizon, focal);
            // By day the fire is in the picture already: only what was darkened gets it again.
            for (y, (c, fills, was)) in shines {
                if out[y] != was {
                    out[y] = ink(mix(out[y].map(f32::from), c, fills));
                }
            }
        }
        took::add(11, t);
        (out, whose)
    }

    /// Ground with grass on it, with `close`.
    pub(super) fn sod(&self, turf: &plants::Turf, x: f32, z: f32, far: f32, curtain: f32) -> plants::Sod {
        let style = self.style.as_ref().expect("grass of its own is there only with `close`");
        let (none, some) = (self.lit([0.0; 3], far, curtain), self.lit([100.0; 3], far, curtain));
        let haze = [[0, 1, 2].map(|k| (some[k] - none[k]) / 100.0), none];
        let ([c, _], light) = (self.earth(style, x, z, 0.0, false, &mut Default::default()), style.light([0.0, 1.0, 0.0], 1.0));
        turf.sod(style, [0, 1, 2].map(|k| c[k] * light[k]), x, z, far, haze)
    }

    /// A line of leaves: a bush or the crown of a tree, ragged at its edge, lighter above than below.
    #[allow(clippy::too_many_arguments)]
    fn leaves(&self, out: &mut [[u8; 3]; H], whose: &mut [u16; H], depth_of: &[f32; H], crown: &Crown, near: f32, at: f32, top: f32, bottom: f32, curtain: f32, square: f32) {
        let fine = at < FINE_M;
        let tint = (hash2(crown.seed, 5, 5) & 255) as f32 / 255.0;
        let base = match crown.shape { 1 => mix([38.0, 70.0, 42.0], [54.0, 84.0, 44.0], tint), 2 => mix([84.0, 118.0, 52.0], [104.0, 130.0, 60.0], tint), _ => mix([54.0, 92.0, 38.0], [86.0, 118.0, 50.0], tint) };
        for y in rows(top, bottom).filter(|y| depth_of[*y] >= near) {
            let h = self.eye[1] + (self.horizon - y as f32 - 0.5) * at * square / self.focal;
            let up = (h - crown.middle) / crown.half;
            let u = crown.aside;
            let clump = grain(crown.seed, u * crown.r * 3.0 + 40.0, h * 3.0);
            let inside = super::green::leaves_at(crown.shape, u, up, clump);
            if !inside || whose[y] > 1 && self.game.given_away(&self.game.fighters[whose[y] as usize - 1]) {
                continue;
            }
            let leaf = if fine { 0.82 + 0.36 * grain(crown.seed ^ 3, u * crown.r * 11.0 + 90.0, h * 11.0) } else { 1.0 };
            let light = (0.78 + 0.26 * up + 0.1 * u) * (0.84 + 0.24 * clump) * leaf;
            out[y] = ink(self.lit(base.map(|v| v * light), at, curtain));
            whose[y] = 0;
        }
    }

    /// Dark ground at the feet of everybody and under everything, before anybody is drawn on it.
    fn shadows(&self, out: &mut [[u8; 3]; H], depth_of: &[f32; H], grassy: &[bool; H], x: usize, cards: &[Card], seen: &[(f32, u32)]) {
        if self.style.is_none() {
            return;
        }
        let slope = (x as f32 + 0.5 - W as f32 / 2.0) / self.focal;
        let (square, (sy, cy)) = ((1.0 + slope * slope).sqrt(), self.yaw.sin_cos());
        // Where a point meets the land: looked for once, whoever throws a shadow there.
        let mut land = [Err(f32::NAN); H];
        for (far, c) in seen {
            let card = &cards[*c as usize];
            let Some(m) = &card.model else { continue };
            // Who lies in the grass is not given away by what is dark about him.
            let hides = matches!(card.what, What::Person(f, _) if f.stance == 2);
            for y in m.rows.0..m.rows.1 {
                let t = depth_of[y] / square;
                if !m.may_darken(self.eye[0] + (sy + cy * slope) * t, self.eye[2] + (cy - sy * slope) * t, 0.05 + 0.015 * t) || grassy[y] && hides {
                    continue;
                }
                let d = [sy + cy * slope, (self.horizon - y as f32 - 0.5) / self.focal, cy - sy * slope];
                if matches!(land[y], Err(t) if t.is_nan()) {
                    land[y] = if grassy[y] { Ok(t) } else { self.on_land(d, t) };
                }
                // On a floor the plane on which it stands is known everywhere.
                let t = land[y].unwrap_or_else(|t| { let even = m.on_ground(self.eye, d); if (even - t).abs() < 0.3 + 0.03 * t { even } else { t } });
                let by = m.darkens([self.eye[0] + d[0] * t, self.eye[1] + d[1] * t, self.eye[2] + d[2] * t], *far);
                if by != [1.0; 3] {
                    out[y] = std::array::from_fn(|k| (f32::from(out[y][k]) * by[k]) as u8);
                }
            }
        }
    }

    /// Where a line from the eye along `d` meets the land near `t`, which the picture knows only in steps. Err with `t` where it meets something else.
    fn on_land(&self, d: [f32; 3], t: f32) -> Result<f32, f32> {
        let over = |t: f32| self.eye[1] + d[1] * t - self.game.land.height(self.eye[0] + d[0] * t, self.eye[2] + d[2] * t);
        let high = over(t);
        if high.abs() > 0.1 + 0.03 * t {
            return Err(t);
        }
        let falls = (over(t + 0.05) - high) / 0.05;
        if falls > -1e-3 {
            return Ok(t);
        }
        Ok((t - high / falls).clamp(t - 0.2 - 0.03 * t, t + 0.2 + 0.03 * t))
    }

    /// One upright line of a true shape.
    #[allow(clippy::too_many_arguments)]
    fn shape(&self, out: &mut [[u8; 3]; H], whose: &mut [u16; H], nearest: &mut [f32; H], flares: &mut [super::lamplight::Flare], x: usize, card: &Card, m: &Model, far: f32, curtain: f32, depth_of: &[f32; H], grassy: &[bool; H], mut faces: Option<Faces>) {
        let Some(look) = self.look() else { return };
        let (who, seen_through) = match card.what { What::Person(f, i) => (i as u16 + 1, self.game.given_away(f)), _ => (0, false) };
        // Grass hides him as a whole, as it does for the bots; the ground hides what is behind it. His legs are hidden by every blade that stands
        // before them, so that no boot floats among the leaves.
        let square = (1.0 + ((x as f32 + 0.5 - W as f32 / 2.0) / self.focal).powi(2)).sqrt();
        let high = |y: usize, at: f32| self.eye[1] + (self.horizon - y as f32 - 0.5) / self.focal * at / square - card.y;
        let legs = match card.what { What::Person(f, _) => [0.8, 0.45, 0.25][f.stance], _ => 0.0 };
        // A floor or a table top hides what of a room lies a finger under it.
        let under = if matches!(card.what, What::Prop(_)) { 0.06 } else { 0.4 };
        let hidden = |y: usize, at: f32| if grassy[y] { !seen_through && (depth_of[y] < far.min(at.max(far - 0.6)) - 0.4 || depth_of[y] < at - 0.05 && high(y, at) < legs) } else { depth_of[y] < at - under };
        m.draw(&look, x, &hidden, &mut |y, dot| {
            if dot.far >= nearest[y] {
                return;
            }
            let glows = dot.far.is_nan();
            // Between the blades the lowest part of him goes over into the grass.
            let fills = if !glows && legs > 0.0 && grassy[y] && !seen_through { dot.fills * (0.25 + high(y, dot.far) / 0.2).clamp(0.0, 1.0) } else { dot.fills } * m.fade;
            let c = if glows { dot.c } else { self.lit(dot.c, dot.far, curtain) };
            out[y] = ink(mix(out[y].map(f32::from), c, fills));
            if glows && !flares.is_empty() {
                flares[y] = Some((c, fills, out[y]));
            }
            if !glows && dot.fills >= 0.5 {
                (whose[y], nearest[y]) = (who, dot.far);
                if let Some((faces, n)) = &mut faces {
                    faces[y] = (if dot.face && fills >= 0.999 { *n } else { u32::MAX }, out[y]);
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn card(&self, out: &mut [[u8; 3]; H], whose: &mut [u16; H], nearest: &mut [f32; H], dusk: &mut super::lamplight::Dusk, x: usize, slope: f32, card: &Card, far: f32, curtain: f32, depth_of: &[f32; H], grassy: &[bool; H], faces: Option<Faces>) {
        if let Some(m) = &card.model {
            return self.shape(out, whose, nearest, dusk.flares, x, card, m, far, curtain, depth_of, grassy, faces);
        }
        let off = turn_between(self.yaw, (card.x - self.eye[0]).atan2(card.z - self.eye[2]));
        let depth = far * off.cos();
        // Metres to the right of the middle of the card.
        let u = (slope - off.tan()) * depth;
        if let What::Smoke(r) = card.what {
            if !dusk.smoky.is_empty() {
                return self.soft_smoke(out, whose, dusk, nearest, (u, card.y, r), depth, far, curtain, depth_of);
            }
        }
        let tall = match card.what {
            What::Person(f, _) => TALL[f.stance] + 0.1,
            What::Body(..) => 0.4,
            What::Box => 0.5,
            What::Thing(_) => 0.4,
            What::Smoke(r) => 2.0 * r,
            What::Shards(_) | What::Plane(_) | What::Canopy(..) | What::Find(_) | What::Ware(_) | What::Bits(_) | What::Kicks(_) | What::Drone(..) | What::Trip(_) | What::Prop(_) => return,
            What::Car(_) => 1.45,
        };
        let row = |h: f32| self.horizon - self.focal * (card.y + h - self.eye[1]) / depth;
        for y in rows(row(tall), row(0.0)) {
            // Who has just fired is seen through grass.
            if depth_of[y] < far - 0.4 && !(grassy[y] && matches!(card.what, What::Person(f, _) if self.game.given_away(f))) {
                continue;
            }
            let h = self.eye[1] - card.y + (self.horizon - y as f32 - 0.5) * depth / self.focal;
            let c = match card.what {
                What::Person(f, i) => person(f, i, u, h, turn_between(self.yaw + off, f.yaw), self.game.green.is_some()),
                What::Body(f, i) => body(f, i, u, h, turn_between(self.yaw + off, f.yaw)),
                What::Box => death_box(u, h),
                What::Thing(kind) => thing(kind, u, h),
                What::Shards(_) | What::Plane(_) | What::Canopy(..) | What::Find(_) | What::Ware(_) | What::Bits(_) | What::Kicks(_) | What::Drone(..) | What::Trip(_) | What::Prop(_) => None,
                What::Car(c) => car(c, u, h, turn_between(self.yaw + off, c.yaw)),
                What::Smoke(r) => (u.hypot(h - r) < r * (0.9 + 0.1 * grain(9, u * 1.5, h * 1.5))).then(|| ([206.0; 3].map(|v| v * (0.86 + 0.14 * grain(8, u, h))), false)),
            };
            if let Some((c, glows)) = c {
                out[y] = ink(if glows { c } else { self.lit(c, far, curtain) });
                whose[y] = if let What::Person(_, i) = card.what { i as u16 + 1 } else { 0 };
            }
        }
    }

    pub(super) fn number(&mut self, right: usize, top: usize, n: u32, px: usize, c: [f32; 3]) {
        for (k, d) in n.to_string().bytes().rev().enumerate() {
            let left = right.saturating_sub((k + 1) * 4 * px);
            for bit in 0..15 {
                if DIGITS[(d - b'0') as usize] >> (14 - bit) & 1 == 1 {
                    self.fill(left + bit % 3 * px, top + bit / 3 * px, px, px, c);
                }
            }
        }
    }

    fn signs(&mut self) {
        let game = self.game;
        let me = game.player();
        let white = [240.0; 3];
        let bare = self.worn.is_none();
        // The cross in the middle, a red one over it when a shot told, red edges when hurt.
        for k in 5..13 {
            // On the camera on his chest nothing says where he aims but his rifle.
            for (x, y) in [(W / 2 + k, H / 2), (W / 2 - k, H / 2), (W / 2, H / 2 + k), (W / 2, H / 2 - k)].into_iter().filter(|_| bare) {
                self.put(x, y, white);
            }
            if game.hit_mark < 6 && !game.config.body_camera {
                for (sx, sy) in [(1i32, 1i32), (1, -1), (-1, 1), (-1, -1)] {
                    self.put((W as i32 / 2 + sx * k as i32) as usize, (H as i32 / 2 + sy * k as i32) as usize, [255.0, 40.0, 40.0]);
                }
            }
        }
        if game.hit_mark < 6 && game.config.body_camera {
            // At the rim, where it covers nobody and no sign is read.
            self.fill(22, H / 2 + 34, 3, 16, [226.0, 52.0, 44.0]);
        }
        if game.hurt_mark < 15 {
            for (x, y, w, h) in [(0, 0, W, 14), (0, H - 14, W, 14), (0, 0, 14, H), (W - 14, 0, 14, H)] {
                self.fill(x, y, w, h, [190.0, 20.0, 20.0]);
            }
        }
        if let Some(metres) = game.aloft() {
            self.number(ALOFT_AT.0, ALOFT_AT.1, metres.round() as u32, ALOFT_AT.2, ALOFT_INK.map(f32::from));
        }
        if let Some(car) = game.drives {
            self.fill(SPEED_AT.0 - 52, SPEED_AT.1 - 4, 56, 28, [30.0; 3]);
            self.number(SPEED_AT.0, SPEED_AT.1, (game.cars[car].speed.abs() * 3.6).round() as u32, SPEED_AT.2, white);
        }
        self.map();
        // Over the map, as the sign for a thing.
        if game.drives.is_none() && game.car_near().is_some() {
            self.fill(DRIVE_AT.0, DRIVE_AT.1, 26, 26, white);
            for (a, b, c, d) in [(8, 5, 3, 16), (8, 5, 11, 3), (8, 12, 8, 3)] {
                self.fill(DRIVE_AT.0 + a, DRIVE_AT.1 + b, c, d, [20.0; 3]);
            }
        }
        if let Some(door) = game.door_before(game.me).filter(|_| game.drives.is_none() && game.aloft().is_none() && !game.map_open) {
            self.fill(DOOR_AT.0, DOOR_AT.1, 26, 26, white);
            for (a, b, c, d) in [(8, 5, 3, 16), (8, 5, 11, 3), (8, 12, 8, 3)] {
                self.fill(DOOR_AT.0 + a, DOOR_AT.1 + b, c, d, [20.0; 3]);
            }
            // A frame, and in it the leaf: before the dark opening, or folded aside.
            self.fill(DOOR_AT.0 + 32, DOOR_AT.1, 26, 26, white);
            self.fill(DOOR_AT.0 + 35, DOOR_AT.1 + 3, 20, 23, [20.0; 3]);
            let shut = game.is_shut(door);
            self.fill(DOOR_AT.0 + 35, DOOR_AT.1 + 3, if shut { 20 } else { 5 }, 23, [186.0, 132.0, 74.0]);
            self.lock_sign(door);
        }
        let (x, y, w, h) = HEALTH_BAR;
        if game.config.official_screen {
            // No frame about it: what is empty lets the ground through, darker.
            let (x, y, w, h) = OFFICIAL_BAR;
            let part = me.health / 100.0;
            let fill = OFFICIAL_FILLS.iter().find(|f| part > f.0).map_or(OFFICIAL_FILLS[2].1, |f| f.1);
            for at in 0..w {
                let full = (at as f32 + 0.5) < part * w as f32;
                for row in y..y + h {
                    let i = (row * W + x + at) * 3;
                    let under = [0, 1, 2].map(|c| f32::from(self.rgb[i + c]) * 0.45);
                    self.put(x + at, row, if full { fill } else { under });
                }
            }
        } else {
            self.fill(x - 2, y - 2, w + 4, h + 4, [30.0; 3]);
            let part = (me.health / 100.0 * w as f32).round() as usize;
            self.fill(x, y, part, h, if me.health < 35.0 { [220.0, 60.0, 50.0] } else { white });
        }
        for ([x, y, w, h], c) in game.strength_bars().into_iter().chain(game.armour_plates()) {
            self.fill(x, y, w, h, c);
        }
        if me.armed {
            if game.config.like || game.config.streamed {
                self.fill(MAG_AT.0 - 50, MAG_AT.1 - 4, 122, 28, [30.0; 3]);
            }
            self.number(MAG_AT.0, MAG_AT.1, me.mag, MAG_AT.2, if me.mag == 0 { [230.0, 60.0, 50.0] } else { white });
            self.number(SPARE_AT.0, SPARE_AT.1, me.spare, SPARE_AT.2, [190.0; 3]);
        }
        self.magazine_signs();
        if me.armed && game.config.like {
            self.fill(MODE_AT.0 - 4, MODE_AT.1 - 4, 40, 16, [30.0; 3]);
            for k in 0..if super::real::GUNS[me.gun as usize].auto { 3 } else { 1 } {
                self.fill(MODE_AT.0 + k * 12, MODE_AT.1, 8, 8, white);
            }
        }
        for (n, on, c) in [(0, me.vest, [90.0, 110.0, 140.0]), (1, me.helmet, [80.0, 120.0, 70.0])] {
            if on {
                self.fill(x - 26, y - 14 + n * 14, 12, 12, c);
            }
        }
        // Coloured dots of three points do not live through a stream: there the counts are white on a dark plate, as in the published pictures.
        let plain = game.config.like || game.config.streamed;
        let paint = |c: [f32; 3]| if plain { white } else { c };
        if plain {
            self.fill(STUNS_AT.0 - 26, STUNS_AT.1 - 4, MEDKITS_AT.0 - STUNS_AT.0 + 28, 23, [30.0; 3]);
        }
        self.number(GRENADES_AT.0, GRENADES_AT.1, me.grenades, GRENADES_AT.2, paint([150.0, 180.0, 90.0]));
        if game.config.throwables {
            self.number(SMOKES_AT.0, SMOKES_AT.1, me.smokes, SMOKES_AT.2, paint([200.0; 3]));
            self.number(STUNS_AT.0, STUNS_AT.1, me.stuns, STUNS_AT.2, paint([110.0, 150.0, 220.0]));
        }
        self.number(MEDKITS_AT.0, MEDKITS_AT.1, me.medkits, MEDKITS_AT.2, paint([230.0, 90.0, 90.0]));
        self.fill(W - 84, 10, 74, 28, [30.0; 3]);
        self.number(ALIVE_AT.0, ALIVE_AT.1, game.alive(), ALIVE_AT.2, white);
        self.number(W - 100, 14, me.kills, 4, [230.0, 90.0, 70.0]);
        let degrees = me.yaw.to_degrees().rem_euclid(360.0).round() as u32 % 360;
        self.number(HEADING_AT.0, HEADING_AT.1, degrees, HEADING_AT.2, white);
        self.kit_signs();
        if self.raid_signs() {
            return;
        }
        let first = game.has_kits().then(|| game.nearest_find()).flatten();
        if let Some((super::kit::Near::Lying(_), Some(what))) = first {
            self.finds_sign(&what);
            return;
        }
        // Something to pick up lies at the feet: not a floor above or below, where the key does nothing.
        let near = game.loot.iter().filter(|l| l.in_reach_of(me) && game.wants(game.me, l)).map(|l| (l, (l.x - me.x).hypot(l.z - me.z)));
        let shown = match first { Some((super::kit::Near::Loot(n), _)) => Some(&game.loot[n]), _ => near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|l| l.0) };
        if let Some(loot) = shown {
            self.fill(PICK_AT.0, PICK_AT.1, 26, 26, white);
            for (a, b, c, d) in [(8, 5, 3, 16), (8, 5, 11, 3), (8, 12, 8, 3)] {
                self.fill(PICK_AT.0 + a, PICK_AT.1 + b, c, d, [20.0; 3]);
            }
            for yy in 0..26 {
                for xx in 0..52 {
                    if let Some((c, _)) = thing(loot.kind, (xx as f32 - 26.0) / 60.0, (26.0 - yy as f32) / 60.0) {
                        self.put(PICK_AT.0 + 32 + xx, PICK_AT.1 + yy, c);
                    }
                }
            }
        }
        for ([x, y, w, h], c) in game.armour_sign(shown) {
            self.fill(x, y, w, h, c);
        }
    }

    /// The ground around the player, or the whole island when the map is open.
    fn map(&mut self) {
        let game = self.game;
        let me = game.player();
        let size = game.config.size_m;
        let shows = if game.in_works() { super::raid_signs::MAP_M } else { MAP_SHOWS_M };
        self.chart(MAP_AT, MAP_PX, (me.x, me.z), shows / MAP_PX as f32);
        let (shrinking, left) = game.zone_clock_s();
        if game.config.like || game.config.streamed {
            // Over open ground a stream left nothing of its blue: 60 of 300 pictures could not be read (2026-12-29).
            self.fill(CLOCK_AT.0 - 50, CLOCK_AT.1 - 4, 52, 23, [30.0; 3]);
        }
        self.number(CLOCK_AT.0, CLOCK_AT.1, left.ceil() as u32, CLOCK_AT.2, if shrinking { [90.0, 140.0, 255.0] } else { [240.0; 3] });
        if game.map_open {
            self.fill(BIG_AT.0 - 4, BIG_AT.1 - 4, BIG_PX + 8, BIG_PX + 8, [252.0; 3]);
            if game.map_near {
                let (a, b) = game.tile();
                let middle = |n: u32| (n + 1) as f32 * MAP_NEAR_M / 2.0;
                self.chart(BIG_AT, BIG_PX, (middle(a), middle(b)), MAP_NEAR_M / BIG_PX as f32);
                for (at, n) in TILE_AT.into_iter().zip([a, b]) {
                    self.fill(at.0 - 30, at.1 - 4, 32, 28, [20.0; 3]);
                    self.number(at.0, at.1, n, at.2, white_ink());
                }
            } else {
                self.chart(BIG_AT, BIG_PX, (size / 2.0, size / 2.0), size / BIG_PX as f32);
            }
        }
    }

    /// Land, roofs, zones and the player on a square of `px` pixels at `corner`; north is up.
    fn chart(&mut self, corner: (usize, usize), px: usize, middle: (f32, f32), scale: f32) {
        let game = self.game;
        let me = game.player();
        let half = px as f32 / 2.0;
        let at = |x: f32, z: f32| ((x - middle.0) / scale + half, half - (z - middle.1) / scale);
        let place = |x: usize, y: usize| (middle.0 + (x as f32 + 0.5 - half) * scale, middle.1 + (half - y as f32 - 0.5) * scale);
        let land = game.from_above.get_or_init(|| from_above(game));
        let across = plan_px(game.config.size_m);
        let whole = game.config.size_m / across as f32;
        let mut plan: Vec<[f32; 3]> = (0..px * px)
            .map(|i| place(i % px, i / px))
            .map(|(x, z)| ((x / whole).floor(), across as f32 - 1.0 - (z / whole).floor()))
            .map(|(a, b)| if a >= 0.0 && b >= 0.0 && a < across as f32 && b < across as f32 { land[b as usize * across + a as usize] } else { DEEP })
            .collect();
        for (i, c) in plan.iter_mut().enumerate() {
            let (wx, wz) = place(i % px, i / px);
            let edge = |z: &super::world::Zone| ((wx - z.x).hypot(wz - z.z) - z.r).abs() < scale * 0.8;
            if game.zone.outside(wx, wz) > 0.0 {
                *c = mix(*c, BLUE, 0.45);
            }
            if edge(&game.zone) {
                *c = BLUE;
            }
            if edge(&game.next_zone) {
                *c = [255.0; 3];
            }
        }
        for (i, c) in plan.into_iter().enumerate() {
            self.put(corner.0 + i % px, corner.1 + i / px, c);
        }
        // The player: a dot and a short line the way it looks.
        let (x0, y0) = at(me.x, me.z);
        for k in 0..24 {
            let far = k as f32 * 0.5;
            let (x, y) = (x0 + me.yaw.sin() * far, y0 - me.yaw.cos() * far);
            let wide = if k < 6 { 2 } else { 1 };
            for (ox, oy) in (0..wide).flat_map(|a| (0..wide).map(move |b| (a, b))) {
                let (x, y) = (x as i32 + ox, y as i32 + oy);
                if (0..px as i32).contains(&x) && (0..px as i32).contains(&y) {
                    self.put(corner.0 + x as usize, corner.1 + y as usize, [250.0, 220.0, 40.0]);
                }
            }
        }
    }
}

/// The sea beyond the island on the map.
const DEEP: [f32; 3] = [38.0, 80.0, 114.0];

fn white_ink() -> [f32; 3] {
    [240.0; 3]
}

/// Points from side to side of the island drawn from above: enough for the near map.
fn plan_px(size: f32) -> usize {
    if size > MAP_NEAR_M { (size / MAP_NEAR_M * BIG_PX as f32).round() as usize } else { BIG_PX }
}

/// The whole island on [`plan_px`] by as many points, the far side first.
fn from_above(game: &Battle) -> Vec<[f32; 3]> {
    let across = plan_px(game.config.size_m);
    if game.in_works() {
        return super::raid_signs::floor_plan(game, across);
    }
    let scale = game.config.size_m / across as f32;
    let place = |i: usize| (((i % across) as f32 + 0.5) * scale, ((across - 1 - i / across) as f32 + 0.5) * scale);
    let mut plan: Vec<[f32; 3]> = (0..across * across).into_par_iter().map(place).map(|(x, z)| ground(game, x, z, game.land.height(x, z), FAR).map(|v| v * 0.92)).collect();
    let cell = |v: f32| ((v / scale).round().max(0.0) as usize).min(across);
    for b in game.blocks.iter().filter(|b| b.solid == Solid::Roof) {
        for z in cell(b.lo[1])..cell(b.hi[1]) {
            for x in cell(b.lo[0])..cell(b.hi[0]) {
                plan[(across - 1 - z) * across + x] = ROOF_INK;
            }
        }
    }
    plan
}

/// The colour of the ground at a place, with the light from one side.
fn ground(game: &Battle, x: f32, z: f32, bed: f32, far: f32) -> [f32; 3] {
    if bed < 0.0 {
        return mix([92.0, 150.0, 160.0], [40.0, 86.0, 122.0], (-bed / 2.5).min(1.0)).map(|v| v * (0.94 + 0.12 * grain(7, x * 0.7, z * 0.7)));
    }
    let fine = if far < 25.0 { grain(1, x * 6.0, z * 6.0) } else { 0.5 };
    let (a, b) = match game.land.cover(x, z) {
        Cover::Field => ([84.0, 108.0, 58.0], [126.0, 124.0, 78.0]),
        Cover::Forest => ([62.0, 86.0, 44.0], [92.0, 100.0, 60.0]),
        Cover::Sand => ([190.0, 176.0, 136.0], [206.0, 192.0, 152.0]),
        Cover::Road => ([138.0, 122.0, 98.0], [152.0, 136.0, 110.0]),
        Cover::Village => ([120.0, 116.0, 88.0], [142.0, 134.0, 104.0]),
    };
    let slope = game.land.height(x + 1.5, z) - game.land.height(x - 1.5, z) + 0.5 * (game.land.height(x, z + 1.5) - game.land.height(x, z - 1.5));
    mix(a, b, 0.6 * grain(2, x / 3.0, z / 3.0) + 0.4 * fine).map(|v| v * (1.0 - slope * 0.16).clamp(0.6, 1.3))
}

/// The leaves of a bush or a tree as one line of sight meets them: `aside` from -1 to 1 over its width.
struct Crown {
    seed: u64,
    aside: f32,
    r: f32,
    middle: f32,
    half: f32,
    /// 0 round, 1 pointed, 2 fronds.
    shape: u32,
}

/// Ridges of a roof and boards of a floor.
fn flat_grain(b: &super::world::Block, x: f32, z: f32) -> f32 {
    let long_x = b.hi[0] - b.lo[0] > b.hi[1] - b.lo[1];
    let (across, along) = if long_x { (z, x) } else { (x, z) };
    match b.solid {
        Solid::Roof => (if (across * 2.6).fract().abs() < 0.2 { 0.78 } else { 1.0 }) * (0.9 + 0.14 * grain(13, across * 2.6, along * 1.4)),
        Solid::Floor => (if (across * 5.0).fract().abs() < 0.1 { 0.72 } else { 1.0 }) * (0.9 + 0.16 * grain(14, across * 5.0, along * 0.6)),
        Solid::Rock => 0.86 + 0.22 * grain(15, x * 3.0, z * 3.0),
        _ => 1.0,
    }
}

/// Bricks or boards of a wall, its dark foot and the shadow under the eaves; a trunk that is round, with bark; the cracks of a rock.
fn side_grain(b: &super::world::Block, i: u32, along: f32, h: f32, far: f32, round: f32, ground: f32) -> f32 {
    let fine = far < FINE_M / 2.0;
    match b.solid {
        Solid::Trunk => {
            let u = (round / ((b.hi[0] - b.lo[0]) * 0.6)).clamp(-1.0, 1.0);
            (1.08 - 0.5 * u * u + 0.12 * u) * if fine { 0.78 + 0.34 * grain(16 + u64::from(i), u * 7.0 + 20.0, h * 1.6) } else { 1.0 }
        }
        Solid::Wall => {
            let foot = if h < ground + 0.35 { 0.74 } else if h < ground + 0.9 { 0.93 } else { 1.0 };
            let eaves = if b.y[1] - b.y[0] > 1.2 && h > b.y[1] - 0.14 { 0.8 } else { 1.0 };
            let boards = hash2(18, (b.lo[0] / 24.0) as i32, (b.lo[1] / 24.0) as i32) & 1 == 0;
            let marks = if !fine {
                0.96
            } else if boards {
                let k = along * 5.5;
                (if k.rem_euclid(1.0) < 0.1 { 0.72 } else { 1.0 }) * (0.88 + 0.16 * grain(19, k, h * 0.8))
            } else {
                let row = (h * 6.5).floor();
                let k = along * 3.2 + 0.5 * row.rem_euclid(2.0);
                if (h * 6.5).rem_euclid(1.0) < 0.12 || k.rem_euclid(1.0) < 0.06 { 0.8 } else { 0.88 + 0.16 * grain(20, k, row) }
            };
            foot * eaves * marks
        }
        Solid::Rock => {
            let up = ((h - b.y[0]) / (b.y[1] - b.y[0])).clamp(0.0, 1.0);
            (0.72 + 0.34 * up) * (0.84 + 0.2 * grain(4 + u64::from(i), along * 2.2, h * 2.2)) * if fine { 0.9 + 0.16 * grain(22, along * 9.0, h * 9.0) } else { 1.0 }
        }
        _ => 0.86 + 0.14 * grain(4 + u64::from(i), along * 3.0, h * 4.0),
    }
}

pub(super) fn rows(top: f32, bottom: f32) -> std::ops::Range<usize> {
    let clip = |v: f32| (v + 0.5).clamp(0.0, H as f32) as usize;
    clip(top)..clip(bottom)
}

/// The colour of a person `u` metres aside and `h` metres up, seen from an angle, and whether it shines by itself.
pub(super) fn person(f: &Fighter, i: usize, u: f32, h: f32, turned: f32, rich: bool) -> Option<([f32; 3], bool)> {
    let tall = TALL[f.stance];
    let shirt = SHIRTS[i % SHIRTS.len()];
    let trousers = SHIRTS[(i / SHIRTS.len() + 3) % SHIRTS.len()].map(|v| v * 0.7);
    // A rifle points where its owner looks: along the picture when seen from the side.
    let gun_y = if f.stance == 2 { 0.3 } else { tall - 0.42 };
    let reach = turned.sin() * 0.75;
    if f.flash_left > 0 && (u - reach).hypot(h - gun_y) < 0.16 {
        return Some(([255.0, 226.0, 120.0], true));
    }
    if f.armed && (h - gun_y).abs() < 0.045 && u * reach > 0.0 && u.abs() < reach.abs().max(0.1) {
        return Some(([34.0, 34.0, 36.0], false));
    }
    if f.stance == 2 && rich {
        return lies(f, u, h, turned, shirt, trousers);
    }
    if f.stance == 2 {
        let long = 0.25 + 0.6 * turned.sin().abs();
        return (h < 0.42 && u.abs() < long).then(|| (if h > 0.2 { shirt } else { trousers }, false));
    }
    let head = tall - HEAD_H;
    if h > head {
        let round = (u / 0.12).hypot((h - head - 0.13) / 0.15);
        return (round < 1.0).then(|| (if f.helmet && h > head + 0.1 { [66.0, 78.0, 58.0] } else { [206.0, 164.0, 132.0] }, false));
    }
    let hip = head * 0.52;
    if h > hip {
        let wide = 0.17 + 0.08 * turned.cos().abs();
        return (u.abs() < wide).then(|| (if f.vest && h < head - 0.1 { [58.0, 66.0, 78.0] } else { shirt }, false));
    }
    let swing = if f.moving { ((f.x + f.z) * 3.0).sin() * 0.14 } else { 0.03 };
    let spread = 0.07 + swing.abs() * (1.0 - h / hip);
    ((u - spread).abs() < 0.075 || (u + spread).abs() < 0.075).then_some((trousers, false))
}

/// Somebody who lies on his front: head up at one end, shoulders and arms, the back, and legs a little apart. From before or behind it is all
/// one behind the other.
fn lies(f: &Fighter, u: f32, h: f32, turned: f32, shirt: [f32; 3], trousers: [f32; 3]) -> Option<([f32; 3], bool)> {
    let skin = [206.0, 164.0, 132.0];
    let hat = if f.helmet { [66.0, 78.0, 58.0] } else { [74.0, 54.0, 38.0] };
    let side = turned.sin();
    // The head, seen from every side.
    let head = side * 0.72;
    if (u - head).hypot(h - 0.3) < 0.135 {
        return Some((if h > 0.31 || turned.cos() > 0.3 { hat } else { skin }, false));
    }
    let back = if f.vest { [58.0, 66.0, 78.0] } else { shirt };
    // Along the body from the feet (-0.95) to the neck (0.6), as wide across the picture as it is turned.
    let along = if side.abs() > 0.2 { u / side } else { 0.3 };
    let broad = 0.26 * turned.cos().abs();
    if side.abs() > 0.2 {
        if (-0.05..0.62).contains(&along) && h < 0.3 - 0.06 * (0.4 - along).abs() {
            return Some((if along > 0.4 && h < 0.14 { shirt.map(|v| v * 0.8) } else { back }, false));
        }
        return ((-0.95..-0.05).contains(&along) && h < 0.24 + 0.1 * along.max(-0.8) && !(along < -0.4 && (h - 0.1).abs() < 0.012)).then_some((if along < -0.85 { [40.0, 34.0, 30.0] } else { trousers }, false));
    }
    // End on: shoulders with the arms before them, or the soles of his boots.
    if u.abs() < broad && h < 0.28 {
        return Some((if turned.cos() > 0.0 && h < 0.16 { [40.0, 34.0, 30.0] } else { back }, false));
    }
    (u.abs() < broad + 0.12 && h < 0.13).then_some((shirt.map(|v| v * 0.8), false))
}

/// Somebody who fell: flat on the ground as he fell, arms and legs apart, without a rifle.
fn body(f: &Fighter, i: usize, u: f32, h: f32, turned: f32) -> Option<([f32; 3], bool)> {
    let shirt = SHIRTS[i % SHIRTS.len()];
    let trousers = SHIRTS[(i / SHIRTS.len() + 3) % SHIRTS.len()].map(|v| v * 0.7);
    // Along the body from the feet (-0.9) to the head (0.9), as it is seen from this side; from its end it is a low heap.
    let (side, end) = (turned.sin(), turned.cos().abs());
    let long = 0.9 * side.abs() + 0.28 * end;
    if h < 0.0 || u.abs() > long {
        return None;
    }
    let along = if side.abs() > 0.3 { u / long * side.signum() } else { -0.2 + h * 4.0 };
    let (top, c) = if along > 0.76 {
        (0.24, if f.helmet { [66.0, 78.0, 58.0] } else { [206.0, 164.0, 132.0] })
    } else if along > 0.05 {
        (0.27, if f.vest { [58.0, 66.0, 78.0] } else { shirt })
    } else {
        (0.17, trousers)
    };
    let lies = h < top * (0.8 + 0.4 * grain(6, along * 5.0, i as f32));
    // One arm lies away from him.
    let arm = side.abs() > 0.3 && (0.3..0.5).contains(&along) && h < 0.1;
    (lies || arm).then_some((c, false))
}

/// The box with what he had.
fn death_box(u: f32, h: f32) -> Option<([f32; 3], bool)> {
    if !(0.0..0.46).contains(&h) || u.abs() > 0.38 {
        return None;
    }
    let edge = u.abs() > 0.33 || !(0.05..0.41).contains(&h) || (h - 0.3).abs() < 0.02;
    Some((if edge { [84.0, 72.0, 52.0] } else { [138.0, 120.0, 84.0] }, false))
}

/// A car as long and wide as it is from this side: wheels, body, windows, roof.
fn car(c: &super::cars::Car, u: f32, h: f32, turned: f32) -> Option<([f32; 3], bool)> {
    let half = 2.1 * turned.sin().abs() + 0.85 * turned.cos().abs();
    let paint = SHIRTS[(c.yaw.abs() * 100.0) as usize % SHIRTS.len()].map(|v| (v * 1.5).min(230.0));
    let c = if h < 0.0 || u.abs() > half {
        return None;
    } else if h < 0.35 {
        if (u.abs() - half * 0.62).abs() > 0.34 { return None }
        [28.0; 3]
    } else if h < 0.85 {
        paint
    } else if h < 1.3 && u.abs() < half * 0.62 {
        if (u.abs() - half * 0.3).abs() < 0.05 { paint } else { [70.0, 92.0, 104.0] }
    } else if h < 1.42 && u.abs() < half * 0.56 {
        paint
    } else {
        return None;
    };
    Some((c, false))
}

fn thing(kind: LootKind, u: f32, h: f32) -> Option<([f32; 3], bool)> {
    let inside = |w: f32, t: f32| u.abs() < w && (0.0..t).contains(&h);
    let c = match kind {
        LootKind::Rifle if inside(0.42, 0.1) || (inside(0.42, 0.2) && u < -0.2) => [40.0, 40.0, 44.0],
        LootKind::Ammo if inside(0.14, 0.16) => if h > 0.1 { [214.0, 176.0, 70.0] } else { [96.0, 100.0, 52.0] },
        LootKind::Vest if inside(0.2, 0.34) && (h < 0.26 || u.abs() > 0.08) => [70.0, 84.0, 110.0],
        LootKind::Helmet if (u / 0.17).hypot(h / 0.22) < 1.0 && h >= 0.0 => [74.0, 104.0, 60.0],
        LootKind::Grenade if (u / 0.09).hypot((h - 0.1) / 0.11) < 1.0 => [58.0, 70.0, 40.0],
        LootKind::Grenade if inside(0.03, 0.27) => [180.0, 180.0, 170.0],
        LootKind::Smoke if inside(0.07, 0.27) => if h > 0.18 { [214.0, 214.0, 206.0] } else { [92.0, 112.0, 96.0] },
        LootKind::Stun if inside(0.07, 0.27) => if h > 0.18 { [60.0, 92.0, 150.0] } else { [70.0, 74.0, 80.0] },
        LootKind::Scope if (u / 0.12).hypot((h - 0.1) / 0.1) < 1.0 => if (u / 0.08).hypot((h - 0.1) / 0.065) < 1.0 { [90.0, 120.0, 170.0] } else { [30.0; 3] },
        LootKind::Medkit if inside(0.19, 0.24) => if u.abs() < 0.03 || (h - 0.12).abs() < 0.03 { [210.0, 40.0, 40.0] } else { [236.0; 3] },
        _ => return None,
    };
    Some((c, false))
}
