//! What lamps, dark rooms and dark hours make of a picture. The picture is painted as by day; then every point is given the light that really comes to its place
//! (lamp.rs). By day, with nothing dim in sight, nothing of this is asked and it costs nothing.

use rayon::prelude::*;

use super::kit::{LASER, RAIL};
use super::house_lamps::{self, HouseLamp};
use super::lamp::{self, outside, soft, Reaches};
use super::night_sights::made_lighter;
use super::view::{View, FRAME_H, FRAME_W};
use super::world::{heading, turn_between, Battle};

const W: usize = FRAME_W as usize;
const H: usize = FRAME_H as usize;
/// Rooms farther than this are too small in the picture for their light to matter.
const ROOMS_M: f32 = 90.0;
/// So many lamps at once throw light in a picture, the nearest first.
pub(super) const MOST: usize = 5;
pub(super) const LAMP_INK: [f32; 3] = [1.06, 1.02, 0.92];

/// The smoke of dusk and night is torn as far as this beyond its radius.
pub const TORN: f32 = 1.2;
/// The colour of a muzzle's fire, how much of the point it fills, and what the point was after it: if it is that still, nothing came before it.
pub type Flare = Option<([f32; 3], f32, [u8; 3])>;

/// What one line of the picture keeps while it is painted, for the light at its end. Empty by day.
pub struct Dusk<'l> {
    /// How far away the smoke is that covers a point, the walls and the leaves that are painted already.
    pub smoky: &'l mut [f32],
    pub built: &'l [f32],
    pub leaves: &'l [f32],
    pub flares: &'l mut [Flare],
}

/// The darkness of one picture.
#[derive(Clone)]
pub struct Gloom<'a> {
    game: &'a Battle,
    eye: [f32; 3],
    lamps: Vec<Reaches>,
    /// By how much a sight for the night makes all of it lighter, and its own weak lamp.
    gain: Option<f32>,
    own: Option<(lamp::Lamp, f32)>,
    /// Lamps of houses that burn outside and near enough to matter.
    burn: Vec<HouseLamp>,
    rooms: Vec<u32>,
    dark: f32,
    /// The light outside, and what it leaves of the sky.
    outside: [f32; 3],
    sky: [f32; 3],
}


impl<'a> Gloom<'a> {
    pub fn of(game: &'a Battle, eye: [f32; 3], yaw: f32) -> Option<Self> {
        let dark = game.config.dark.clamp(0.0, 1.0);
        let rooms = if game.knows_the_dark() { game.homes.as_ref().map_or(Vec::new(), |h| h.dim_near(eye, yaw, ROOMS_M, dark > 0.0 || game.in_works() && game.config.map.lamps_show_by_day())) } else { Vec::new() };
        if dark <= 0.0 && rooms.is_empty() {
            return None;
        }
        let far = |l: &lamp::Lamp| (l.at[0] - eye[0]).hypot(l.at[2] - eye[2]);
        let mut lamps: Vec<lamp::Lamp> = game.lamps().into_iter().filter(|l| far(l) < 130.0).collect();
        lamps.sort_by(|a, b| far(a).total_cmp(&far(b)));
        lamps.truncate(MOST);
        let own = eye == game.player().eye();
        let lamps = lamps.into_iter().map(|l| Reaches::of(game, l, l.who == game.me && own)).collect();
        let blue = [0.78, 0.92, 1.24].map(|v: f32| 1.0 + (v - 1.0) * dark);
        let light = outside(dark);
        let burn = if dark > 0.0 { game.house_lamps.outside_near(eye, 130.0, game.step) } else { Vec::new() };
        let (gain, own) = View::tube_light(game);
        Some(Gloom { game, eye, lamps, gain, own, burn, rooms, dark, outside: blue.map(|b| b * light), // Clouds under a moon are lighter than the ground: roofs, trees and people stand black before them.
            sky: if game.config.graded { [0.16f32, 0.19, 0.27] } else { [0.05f32, 0.065, 0.11] }.map(|v| v.powf(dark)) })
    }

    /// Inside of smoke, where nothing but the smoke is seen.
    pub fn in_smoke(&self) -> f32 {
        let own = self.lamps.iter().any(|l| l.lamp.who == self.game.me);
        made_lighter(self.outside[1] + if own { 0.35 } else { 0.0 }, self.gain).min(1.0)
    }

    /// One upright line of the picture, `far`: how far away each of its points is, over the ground.
    pub fn darkens(&self, line: &mut [[u8; 3]; H], far: &[f32], (dx, dz): (f32, f32), square: f32, horizon: f32, focal: f32) {
        // The rooms this line of sight goes through, and between which distances.
        let homes = self.game.homes.as_ref();
        let through: Vec<(u32, [f32; 2])> = homes.map_or(Vec::new(), |h| self.rooms.iter().filter_map(|i| Some((*i, h.crossed(*i, [self.eye[0], self.eye[2]], [dx, dz])?))).collect());
        if self.dark <= 0.0 && through.is_empty() {
            return;
        }
        // The light of a room changes slowly: it is asked for once in some rows, unless what is seen lies elsewhere.
        let mut last: Option<(u32, f32, usize, f32)> = None;
        for (y, c) in line.iter_mut().enumerate() {
            let at = far[y];
            if !at.is_finite() {
                if self.dark > 0.0 {
                    *c = std::array::from_fn(|k| (f32::from(c[k]) * self.sky[k] * self.gain.unwrap_or(1.0)).min(255.0) as u8);
                }
                continue;
            }
            let p = [self.eye[0] + dx * at, self.eye[1] + (horizon - y as f32 - 0.5) * at * square / focal, self.eye[2] + dz * at];
            let room = through.iter().find(|(i, [a, b])| at > if *a > 0.0 { *a + 0.12 } else { 0.0 } && at < *b + 0.08 && homes.is_some_and(|h| h.holds(*i, p[1]))).map(|r| r.0);
            let dim = match room {
                None if self.dark <= 0.0 => continue,
                None => 1.0,
                Some(i) => match last {
                    Some((was, dim, row, away)) if was == i && y < row + 6 && (away - at).abs() < 0.12 + 0.02 * at => dim,
                    _ => {
                        let (shut, glow) = homes.expect("a room is in a house").light_in(i, p, self.game.shut_sides(i));
                        let dim = lamp::room(self.dark, shut, self.game.config.dim_rooms, glow, self.game.config.graded);
                        last = Some((i, dim, y, at));
                        dim
                    }
                },
            };
            let lit: f32 = self.lamps.iter().map(|l| l.on(p)).sum::<f32>().min(1.25);
            let lit = self.own.as_ref().map_or(lit, |(l, much)| (lit + l.on(p) * much).min(1.25));
            let burns = match room {
                Some(i) if self.game.config.lamps_break => self.game.houses[i as usize].storey_at(p).map_or([0.0; 3], |s| self.game.house_lamps.in_room(i as usize, s, p, self.game.step).0),
                None if !self.burn.is_empty() => house_lamps::sum(self.burn.iter(), p, self.game.step).0,
                _ => [0.0; 3],
            };
            *c = std::array::from_fn(|k| {
                let day = if burns[k] > 0.0 { (self.outside[k] * dim + burns[k]).min(1.05) } else { self.outside[k] * dim };
                (f32::from(c[k]) * made_lighter(day + (1.0 - day.min(1.0)) * lit * LAMP_INK[k], self.gain)).min(255.0) as u8
            });
        }
    }
}

/// Smoke as light shows it: how much of what is behind it a line hides that passes `off` from the middle of a cloud of radius `r`, and how far before the middle
/// it begins there. Thin at the rim, torn by a noise of its own.
pub(super) fn puff(r: f32, off: f32, u: f32, h: f32) -> Option<(f32, f32)> {
    let torn = sandbox_world::rng::fbm(91, u * 0.9 + 40.0, h * 0.9 + 40.0, 3) - 0.5;
    let deep = 1.0 - (off / (r * (1.0 + 0.3 * torn))).powi(2);
    (deep > 0.0).then(|| ((1.0 - (-5.0 * deep * (1.0 + 0.8 * torn)).exp()).clamp(0.0, 1.0), r * deep.sqrt()))
}

pub(super) fn over(p: &mut [u8], c: [f32; 3], part: f32) {
    for (v, c) in p.iter_mut().zip(c) {
        *v = (f32::from(*v) + (c - f32::from(*v)) * part.clamp(0.0, 1.0)) as u8;
    }
}

/// How light it is so far from the middle of a lamp that shines into the eyes: read off such a picture ring by ring, the middle 1, half of it at 1.1.
fn glow(far: f32) -> f32 {
    const RINGS: [f32; 13] = [1.0, 0.98, 0.955, 0.91, 0.85, 0.72, 0.56, 0.43, 0.33, 0.25, 0.17, 0.10, 0.05];
    let at = far / 0.2;
    let (i, part) = (at as usize, at.fract());
    if i + 1 < RINGS.len() { RINGS[i] + (RINGS[i + 1] - RINGS[i]) * part } else { RINGS[12] * (1.0 - (at - 12.0) / 5.0).max(0.0) }
}

/// Lamps that look to an eye, all but its `own`, and the points of lasers. `point_of`: where a place is in the picture, and how far before the eye. `bent`:
/// behind a bent glass, how many points a metre has there.
pub(super) fn shines(game: &Battle, eye: [f32; 3], focal: f32, own: Option<usize>, point_of: &dyn Fn([f32; 3]) -> Option<(f32, f32, f32)>, bent: &dyn Fn([f32; 3]) -> Option<f32>, rgb: &mut [u8]) {
    let used = soft(0.1, 0.8, game.light_at(eye));
    for l in game.lamps() {
        if Some(l.who) == own {
            continue;
        }
        let Some((x, y, _)) = point_of(l.at) else { continue };
        let to = [eye[0] - l.at[0], eye[1] - l.at[1], eye[2] - l.at[2]];
        let far = to.iter().map(|v| v * v).sum::<f32>().sqrt().max(0.2);
        let faces = (to[0] * l.way[0] + to[1] * l.way[1] + to[2] * l.way[2]) / far;
        if faces < 0.15 || far > 260.0 || game.blocked(eye, l.at) || game.smoked(eye, l.at) {
            continue;
        }
        // Full in its beam, a small point from the side.
        let much = 0.12 + 0.88 * lamp::beam(faces);
        let day = 1.0 - 0.72 * used;
        let near = focal / 512.0;
        let (core, halo) = ((0.9 + 26.0 * much / (far + 4.0)) * near, (3.0 + 420.0 * much * day / (far + 7.0)) * near);
        let reach = (halo * 2.6).min(420.0);
        let rows = (y - reach).max(0.0) as usize..((y + reach).max(0.0) as usize).min(H);
        for row in rows {
            for column in (x - reach).max(0.0) as usize..((x + reach).max(0.0) as usize).min(W) {
                let off = (column as f32 + 0.5 - x).hypot(row as f32 + 0.5 - y);
                let part = (1.35 - off / core).clamp(0.0, 1.0).max(0.85 * day * much.sqrt() * (-(off / halo).powi(2) * 1.6).exp());
                if part > 0.01 {
                    over(&mut rgb[(row * W + column) * 3..][..3], [255.0, 250.0, 232.0], part);
                }
            }
        }
    }
    for (i, f) in game.fighters.iter().enumerate() {
        let aims = game.holds_it_up(i).unwrap_or(f.raised > 0.8);
        if !f.alive || !f.armed || f.kit.parts.0[RAIL] != LASER || !aims || (f.x - eye[0]).hypot(f.z - eye[2]) > 60.0 {
            continue;
        }
        let (from, way) = (f.eye(), heading(f.yaw, f.pitch));
        let wall = game.first_block(from, way, 80.0);
        let far = game.fighters.iter().enumerate().filter(|(j, o)| *j != i && o.alive).filter_map(|(_, o)| super::world::hits(from, way, o)).map(|(t, _)| t).fold(wall, f32::min);
        let spot = [0, 1, 2].map(|k| from[k] + way[k] * (far - 0.05));
        if far > 79.0 || game.blocked(eye, spot) || game.smoked(eye, spot) || game.smoked(from, spot) {
            continue;
        }
        if let Some((x, y, ahead)) = point_of(spot) {
            let r = bent(spot).map_or(focal * 0.018 / ahead, |one| one * 0.018).max(1.1);
            for row in (y - 3.0 * r).max(0.0) as usize..((y + 3.0 * r + 1.0).max(0.0) as usize).min(H) {
                for column in (x - 3.0 * r).max(0.0) as usize..((x + 3.0 * r + 1.0).max(0.0) as usize).min(W) {
                    let off = (column as f32 + 0.5 - x).hypot(row as f32 + 0.5 - y) / r;
                    over(&mut rgb[(row * W + column) * 3..][..3], if off < 0.6 { [255.0, 120.0, 100.0] } else { [240.0, 20.0, 16.0] }, (1.3 - off).clamp(0.0, 1.0).max(0.35 * (-off * off * 0.5).exp()));
                }
            }
        }
    }
}

impl View<'_> {
    /// One line of a cloud at dusk or at night, where flat grey would show as a cut-out in the light of a lamp. By day smoke is drawn as ever.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn soft_smoke(&self, out: &mut [[u8; 3]; H], whose: &mut [u16; H], dusk: &mut Dusk, nearest: &[f32; H], (u, foot, r): (f32, f32, f32), ahead: f32, far: f32, curtain: f32, depth: &[f32; H]) {
        // The sky gets darker than the ground by the night: a rim before it has to go over into that.
        let sky: [f32; 3] = self.gloom.as_ref().map_or([1.0; 3], |g| std::array::from_fn(|k| g.sky[k] / g.outside[k]));
        for y in 0..H {
            let h = self.eye[1] - foot + (self.horizon - y as f32 - 0.5) * ahead / self.focal;
            let off = u.hypot(h - r);
            if off > r * TORN || depth[y] < far - r {
                continue;
            }
            let Some((hides, before)) = puff(r, off, u, h) else { continue };
            // Only what of it lies before the ground or a wall.
            let shade = 206.0 * (0.8 + 0.2 * sandbox_world::rng::fbm(92, u * 1.6 + 40.0, h * 1.6 + 40.0, 3));
            let c = self.lit([shade; 3], far, curtain);
            let open = [depth[y], dusk.built[y], dusk.smoky[y], nearest[y], dusk.leaves.get(y).copied().unwrap_or(f32::INFINITY)].iter().all(|far| far.is_infinite());
            if open {
                out[y] = std::array::from_fn(|k| (f32::from(out[y][k]) * sky[k]) as u8);
            }
            over(&mut out[y], c, hides);
            if hides > 0.5 {
                whose[y] = 0;
            }
            if open || hides > 0.35 {
                dusk.smoky[y] = dusk.smoky[y].min((far - before).max(0.3));
            }
        }
    }

    /// Where something is in the picture, and how far before the eye.
    pub(super) fn point_of(&self, p: [f32; 3]) -> Option<(f32, f32, f32)> {
        if let Some(pose) = &self.worn {
            return pose.pixel_of(p).filter(|p| p.2 > 0.2);
        }
        let (dx, dz) = (p[0] - self.eye[0], p[2] - self.eye[2]);
        let off = turn_between(self.yaw, dx.atan2(dz));
        let ahead = dx.hypot(dz) * off.cos();
        (off.abs() < 1.3 && ahead > 0.2).then(|| (W as f32 / 2.0 + self.focal * off.tan(), self.horizon - self.focal * (p[1] - self.eye[1]) / ahead, ahead))
    }

    /// Points to a metre at a place behind the glass of the camera on his chest. None: the picture is a pinhole's, where the depth says it.
    pub(super) fn points_behind_glass(&self, p: [f32; 3]) -> Option<f32> {
        self.worn.as_ref().map(|pose| pose.points_to_a_metre(p))
    }

    /// Where on the picture a way is that is said from the middle of his view.
    fn in_his_view(&self, at: [f32; 2]) -> (f32, f32) {
        let game = self.game;
        let bent = self.worn.and_then(|pose| pose.falls_on(heading(game.looks() + at[0].clamp(-1.2, 1.2), (game.looks_up() + at[1]).clamp(-1.4, 1.4))));
        bent.unwrap_or_else(|| (W as f32 / 2.0 + self.focal * at[0].clamp(-1.2, 1.2).tan(), H as f32 / 2.0 - self.focal * at[1].clamp(-1.2, 1.2).tan()))
    }

    /// Lamps straight into the eyes, as public pictures of such moments show it (read in numbers, no picture kept; docs/battleground_field_rules.md of the
    /// benchmark repository). One lamp is a star: a white heart that bursts into rays, cooler outwards, down to a half at a ninth of the width of the picture
    /// and to nothing at a quarter. Of several the light adds up: where their stars run into one another all is burnt out to white, with a thin warm rim. And
    /// the rest of the picture does not get lighter but much darker, for the eye shuts itself against the light.
    fn burns_the_eyes(&self, rgb: &mut [u8], all: f32) {
        let wide = (self.focal / self.game.focal()).max(1.0);
        // What his eyes have taken in by now, of what shines.
        let into = self.game.lamps_into(self.game.me);
        let taken = (all / (1.0 - into.iter().map(|l| 1.0 - l.0).product::<f32>()).max(0.05)).min(1.0);
        let stars: Vec<[f32; 5]> = into.iter().map(|(much, at, lamp)| {
            // Through the bent lens it stands where that shows the lamp.
            let bent = self.worn.and_then(|pose| pose.falls_on([0, 1, 2].map(|k| lamp[k] - pose.at[k])));
            let (x, y) = bent.unwrap_or_else(|| self.in_his_view(*at));
            let much = much * taken;
            [x, y, (30.0 + 190.0 * much.powf(1.15)) * wide, 0.72 + 0.5 * much, x * 0.07]
        }).collect();
        let dimmed = 1.0 - 0.78 * soft(0.05, 0.7, all);
        let odd = (self.game.step / 3) as f32;
        rgb.par_chunks_mut(W * 3).enumerate().for_each(|(row, line)| {
            for (column, p) in line.chunks_exact_mut(3).enumerate() {
                let (mut shine, mut whose) = (0.0f32, 0.0f32);
                for [x, y, r, burns, turned] in &stars {
                    let (dx, dy) = (column as f32 + 0.5 - x, row as f32 + 0.5 - y);
                    let far = dx.hypot(dy) / r;
                    if far > 4.0 {
                        continue;
                    }
                    // Its rays stand where they stood a step ago, and tremble a little.
                    let a = dy.atan2(dx) + turned;
                    let ray = 0.42 * (a * 7.0 + 0.7).cos() + 0.34 * (a * 11.0 + 2.1).cos() + 0.24 * (a * 17.0 + 0.5 * (odd * 1.7).sin()).cos();
                    let of_it = burns * glow(far / (1.0 + 0.19 * soft(0.25, 1.1, far) * ray).max(0.3));
                    shine += of_it;
                    whose = whose.max(of_it);
                }
                // Where more than one lights it the film is burnt: the sum climbs to white at once, and its rim is warm.
                let burnt = soft(0.04, 0.42, shine - whose);
                let (light, edge) = ((shine * (1.0 + 1.6 * burnt)).min(1.6), 1.0 - soft(0.5, 1.05, shine));
                let (cool, warm) = ([0.84, 0.94, 1.06], [1.04, 0.90, 0.46]);
                for k in 0..3 {
                    let tint = 1.0 + (cool[k] - 1.0 + (warm[k] - cool[k]) * burnt) * edge;
                    p[k] = (f32::from(p[k]) * dimmed * (1.0 - 0.9 * shine.min(1.0)) + 255.0 * light * tint).min(255.0) as u8;
                }
            }
        });
    }

    /// Lamps that look this way, the points of lasers, and what a lamp in the eyes leaves of the picture. After the picture has its tone.
    pub(super) fn glares(&self, rgb: &mut [u8]) {
        let game = self.game;
        if !game.config.lamps && !game.config.parts {
            return;
        }
        shines(game, self.eye, self.focal, Some(game.me), &|p| self.point_of(p), &|p| self.points_behind_glass(p), rgb);
        // Of the camera on his chest that comes after its film: the light is in the eyes behind it as well.
        if self.worn.is_none() {
            self.dazzles(rgb);
        }
    }

    /// What a lamp in the eyes leaves of the picture.
    pub(super) fn dazzles(&self, rgb: &mut [u8]) {
        let game = self.game;
        let kit = game.player().kit;
        if kit.dazzled > 0.04 && kit.glares && game.config.lamps_draw_fire {
            self.burns_the_eyes(rgb, kit.dazzled);
        } else if kit.dazzled > 0.04 {
            let (x, y) = self.in_his_view(kit.glare_at);
            let much = kit.dazzled;
            // While it shines all is washed out about it. After that a pale spot stays before the eye, wherever that looks.
            let (wide, ink, all, middle) = if kit.glares { (300.0 + 420.0 * much, [252.0, 250.0, 240.0], 0.45 * much, 1.25 * much) } else { (150.0 + 260.0 * much, [150.0, 164.0, 132.0], 0.18 * much, 1.1 * much) };
            // Through a scope it is as wide in degrees, and so wider in points.
            let wide = wide * (self.focal / game.focal()).max(1.0);
            rgb.par_chunks_mut(W * 3).enumerate().for_each(|(row, line)| {
                for (column, p) in line.chunks_exact_mut(3).enumerate() {
                    let off = (column as f32 - x).hypot(row as f32 - y) / wide;
                    over(p, ink, (all + middle * (-off * off).exp()).min(0.94));
                }
            });
        }
    }
}
