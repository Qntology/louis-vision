//! A lamp on a rifle, dark rooms and dark hours: one law of light for the picture, for the eyes of the bots and for the rounds they fire.
//!
//! How light a place is goes from 1, day, to [`NIGHT`]. A room without a window is dim by day, and lighter near its open door. What a lamp adds falls off with
//! the way and to the side; by day in the open it adds nothing one could see. Who looks into it from near by in the dark is blind for a moment.
//! None of this is in the original as far as is known; every number here is assumed.

use super::kit::{Find, LAMP, RAIL};
use super::world::{heading, hits, turn_between, Battle, Fighter};

/// How light it is outside at night, of the day: a moon and a camera that is wide open. Darker, and people could not be seen at all.
pub const NIGHT: f32 = 0.20;
/// What is left of the day in a room without windows whose doors are shut, and what its open doors and the like add.
const SHUT_ROOM: f32 = 0.19;
const LET_IN: f32 = 0.55;
/// At night a room is so much darker again than what is outside.
const ROOM_AT_NIGHT: f32 = 0.45;
/// Nowhere is it darker than this, of the day outside: in a shut room at night somebody 4.5 m away differed from the wall by 2.6 of 255, which is nothing.
const LEAST: f32 = 0.08;
/// Half the opening of the beam where it is full, where it ends, and the weak light about it (radians).
const BEAM: [f32; 3] = [0.10, 0.34, 0.50];
const ABOUT: f32 = 0.10;
/// How strong it is right before the lens, of daylight; no place gets more than [`MOST`]. At the first distance half of it is left; beyond the second it is
/// not asked for.
const STRONG: f32 = 2.4;
const MOST: f32 = 1.2;
const HALF_M: f32 = 9.0;
pub const REACH_M: f32 = 55.0;
/// Below so much of the daylight people are seen less far than by day.
const SEEN_WELL: f32 = 0.35;
/// A lamp that looks at somebody is seen from so far at night.
const SEEN_FROM_M: f32 = 160.0;
/// The spot it throws on a wall is seen from so far in a dim place, and at night.
const SPOT_M: [f32; 2] = [30.0, 70.0];
/// What is left of being blind after a step, while no lamp shines into the eyes: half after 0.55 s, a tenth after 1.8.
const COMES_BACK: f32 = 0.959;
/// So blind he sees nobody about the lamp; and so blind nobody at all.
pub(super) const BLIND_THERE: f32 = 0.30;
const BLIND_ALL: f32 = 0.80;
const HIDDEN_BEHIND_IT: f32 = 0.14;
/// How far the rounds of somebody blind go astray, at most so many times as far.
const BLIND_STRAYS: f32 = 4.0;
/// One lamp alone blinds at most so much, right before the eyes.
const ONE_LAMP: f32 = 0.76;
/// Bots put it on for somebody closer than this, and for rooms.
const LIGHTS_UP_M: f32 = 14.0;
/// From here on a place is dark enough to want a lamp.
pub const DIM: f32 = 0.45;

/// 0 up to `a`, 1 from `b`, softly between.
pub fn soft(a: f32, b: f32, v: f32) -> f32 {
    let t = ((v - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A lamp that is on.
#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    pub who: usize,
    pub at: [f32; 3],
    pub way: [f32; 3],
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// How much of a lamp goes to somewhere so far off its axis, by the cosine.
pub fn beam(cos: f32) -> f32 {
    // Asked for every point of a picture: the angle from the cosine, right to a hundredth where it matters.
    if cos < 0.877 {
        return 0.0;
    }
    let off = (2.0 * (1.0 - cos) * (1.0 + (1.0 - cos) / 6.0)).max(0.0).sqrt();
    let full = 1.0 - soft(BEAM[0], BEAM[1], off);
    full + (1.0 - full) * ABOUT * (1.0 - soft(BEAM[1], BEAM[2], off))
}

pub fn falls(far: f32) -> f32 {
    (STRONG * (1.0 - far / REACH_M).max(0.0) / (1.0 + (far / HALF_M).powi(2))).min(MOST)
}

impl Lamp {
    /// What it adds at a place if nothing stands between, 0 to 1.
    pub fn on(&self, p: [f32; 3]) -> f32 {
        let to = [p[0] - self.at[0], p[1] - self.at[1], p[2] - self.at[2]];
        let far = dot(to, to).sqrt().max(0.05);
        if far > REACH_M { 0.0 } else { beam(dot(to, self.way) / far) * falls(far) }
    }
}

/// What a room with windows has of the day in its middle, in a graded picture.
const HALF_LIT: f32 = 0.42;

/// How light it is outside, by the setting: 0 day, 1 night.
pub fn outside(dark: f32) -> f32 {
    if dark <= 0.0 { 1.0 } else { NIGHT.powf(dark.min(1.0)) }
}

/// What a room leaves of the light outside. `shut`: it has no windows; `glow`: what its openings give at this place.
pub fn room(dark: f32, shut: bool, dims: bool, glow: f32, graded: bool) -> f32 {
    // By the pictures of real play a room with windows is less than half as light as the day before its door.
    let day = if shut && dims { (SHUT_ROOM + LET_IN * glow).min(1.0) } else if graded && dims { (HALF_LIT + LET_IN * glow).min(1.0) } else { 1.0 };
    day.min(1.0 - (1.0 - (ROOM_AT_NIGHT + LET_IN * glow).min(1.0)) * dark.clamp(0.0, 1.0)).max((LEAST / outside(dark)).min(1.0))
}

impl Battle {
    /// Whether it can be dark anywhere at all: if not nobody asks.
    pub fn knows_the_dark(&self) -> bool {
        self.config.dark > 0.0 || self.config.dim_rooms && self.homes.is_some()
    }

    /// How much of the daylight there is at a place, with the lamps of houses and without those on guns.
    pub fn light_at(&self, p: [f32; 3]) -> f32 {
        let without = self.light_without_lamps(p);
        // By the light of day no lamp of a house is seen to burn.
        if without < 1.0 && self.config.lamps_break { (without + self.house_light(p)).min(1.0) } else { without }
    }

    /// The same as it would be if every lamp were out.
    pub(super) fn light_without_lamps(&self, p: [f32; 3]) -> f32 {
        if !self.knows_the_dark() {
            return 1.0;
        }
        let within = self.homes.as_ref().and_then(|h| h.lets_in(p, &|house| self.shut_sides(house)));
        outside(self.config.dark) * within.map_or(1.0, |(shut, glow)| room(self.config.dark, shut, self.config.dim_rooms, glow, self.config.graded))
    }

    /// The lamp of somebody, if it is on. It looks where his rifle does, and a little down while he carries it low.
    pub fn lamp_of(&self, i: usize) -> Option<Lamp> {
        let f = &self.fighters[i];
        if !self.config.lamps || !f.alive || !f.armed || f.swims || !f.kit.lamp_on || !f.kit.has_lamp() || f.kit.change > 0 || self.is_in_the_air(i) || self.drives_of(i).is_some() {
            return None;
        }
        let up = f.pitch - 0.14 * (1.0 - f.raised);
        let (eye, way, (s, c)) = (f.eye(), heading(f.yaw, up), f.yaw.sin_cos());
        let out = if f.stance == 2 { 0.3 } else { 0.45 };
        // Not through the wall he stands at.
        let out = (self.first_solid(eye, way, out + 0.1) - 0.1).clamp(0.0, out);
        Some(Lamp { who: i, at: [eye[0] + way[0] * out + 0.08 * c, eye[1] - 0.12 + way[1] * out, eye[2] + way[2] * out - 0.08 * s], way })
    }

    pub fn lamps(&self) -> Vec<Lamp> {
        if !self.config.lamps { Vec::new() } else { (0..self.fighters.len()).filter_map(|i| self.lamp_of(i)).collect() }
    }

    /// Where the eyes of somebody look, to the side and up: those of the player with his head, which the key for free look turns by itself.
    pub(super) fn gaze(&self, j: usize) -> (f32, f32) {
        if j == self.me { (self.looks(), self.looks_up()) } else { (self.fighters[j].yaw, self.fighters[j].pitch) }
    }

    /// How much a lamp hurts the eyes of somebody: near, in the middle of its beam and of his view, and in the dark.
    fn glares_at(&self, l: &Lamp, j: usize) -> f32 {
        let (eye, gaze) = (self.fighters[j].eye(), self.gaze(j));
        let to = [l.at[0] - eye[0], l.at[1] - eye[1], l.at[2] - eye[2]];
        let far = dot(to, to).sqrt().max(0.1);
        if far > 45.0 {
            return 0.0;
        }
        let into = beam(-dot(to, l.way) / far);
        let seen = dot(to, heading(gaze.0, gaze.1)) / far;
        if into < 0.02 || seen < 0.5 || self.blocked(eye, l.at) || self.smoked(eye, l.at) {
            return 0.0;
        }
        let near = 1.0 / (1.0 + (far / 11.0).powi(2));
        // An eye that is used to the day is hardly troubled.
        let used = 1.0 - 0.9 * soft(0.12, 0.8, self.light_at(eye));
        (1.5 * into * near * soft(0.5, 0.94, seen) * used).min(1.0) * self.fighters[j].lets_glare() * self.fighters[j].tube_glares().0
    }

    /// One step of all lamps: who looks into one is blinded, and eyes come back.
    pub(super) fn lamps_shine(&mut self) {
        self.eyes_come_back();
        self.ears_go_on();
        self.tubes_go_on();
        if !self.config.lamps {
            return;
        }
        for f in self.fighters.iter_mut().filter(|f| f.kit.dazzled > 0.0) {
            f.kit.dazzled = if f.kit.dazzled < 0.01 { 0.0 } else { f.kit.dazzled * f.keeps_glare(COMES_BACK) };
            f.kit.glares = false;
        }
        if self.config.lamps_draw_fire {
            return self.lamps_burn();
        }
        for l in self.lamps() {
            for j in (0..self.fighters.len()).filter(|j| *j != l.who) {
                let f = &self.fighters[j];
                if !f.alive || (f.x - l.at[0]).abs() > 45.0 || (f.z - l.at[2]).abs() > 45.0 || j == self.me && self.air.is_some() {
                    continue;
                }
                let much = self.glares_at(&l, j);
                if much > 0.05 {
                    let (eye, gaze) = (f.eye(), self.gaze(j));
                    let f = &mut self.fighters[j];
                    let (dx, dy, dz) = (l.at[0] - eye[0], l.at[1] - eye[1], l.at[2] - eye[2]);
                    let at = [turn_between(gaze.0, dx.atan2(dz)), (dy / dx.hypot(dz).max(0.05)).atan() - gaze.1];
                    // It takes a moment to be blind.
                    if much >= f.kit.dazzled {
                        f.kit.dazzled += (much - f.kit.dazzled) * 0.5;
                        (f.kit.glares, f.kit.glare_at) = (true, at);
                    } else {
                        f.kit.glares |= much > 0.3 * f.kit.dazzled;
                    }
                }
            }
        }
    }

    /// Every lamp that shines into the eyes of somebody: how much, where in his view, and where on the island.
    pub(super) fn lamps_into(&self, j: usize) -> Vec<(f32, [f32; 2], [f32; 3])> {
        let (eye, gaze) = (self.fighters[j].eye(), self.gaze(j));
        self.lamps().iter().filter(|l| l.who != j && (eye[0] - l.at[0]).abs() < 45.0 && (eye[2] - l.at[2]).abs() < 45.0).map(|l| {
            let (dx, dy, dz) = (l.at[0] - eye[0], l.at[1] - eye[1], l.at[2] - eye[2]);
            (ONE_LAMP * self.glares_at(l, j), [turn_between(gaze.0, dx.atan2(dz)), (dy / dx.hypot(dz).max(0.05)).atan() - gaze.1], l.at)
        }).filter(|(much, _, _)| *much > 0.04).collect()
    }

    /// Where lamps are fired at, each counts: one leaves him what is beside it, and only several together take all from him. (The user's, 2027-01-01, by what
    /// public pictures of one and of many show.)
    fn lamps_burn(&mut self) {
        for j in 0..self.fighters.len() {
            if !self.fighters[j].alive || j == self.me && self.air.is_some() {
                continue;
            }
            let into = self.lamps_into(j);
            if into.is_empty() {
                continue;
            }
            let all = 1.0 - into.iter().map(|(much, _, _)| 1.0 - much).product::<f32>();
            let sum = into.iter().map(|l| l.0).sum::<f32>();
            let at = [0, 1].map(|k| into.iter().map(|(much, at, _)| much * at[k]).sum::<f32>() / sum);
            let kit = &mut self.fighters[j].kit;
            if all >= kit.dazzled {
                kit.dazzled += (all - kit.dazzled) * 0.5;
                (kit.glares, kit.glare_at) = (true, at);
            } else {
                kit.glares |= all > 0.3 * kit.dazzled;
            }
        }
    }

    /// For pictures: only the lamps go on for so many steps.
    pub fn blinds_for(&mut self, steps: u32) {
        (0..steps).for_each(|_| self.lamps_shine());
    }

    /// Light on somebody, his own lamp not counted.
    pub(super) fn light_on(&self, j: usize) -> f32 {
        let at = self.fighters[j].chest();
        let day = self.light_at(at);
        if day > SEEN_WELL {
            return day;
        }
        self.lamps().iter().filter(|l| l.who != j).map(|l| (l, l.on(at))).filter(|(l, much)| *much > 0.03 && !self.blocked(l.at, at)).fold(day, |sum, (_, much)| sum + much)
    }

    /// The same as it comes to the eyes of `i`, through what he has before them.
    pub(super) fn light_for(&self, i: usize, j: usize) -> f32 {
        self.light_on(j) * super::shades::leaves(self.fighters[i].kit.gear.before)
    }

    /// Whether `j` is there and `i` cannot make him out: too dark for so far, or a lamp has blinded him.
    pub fn is_lost_in_the_dark(&self, i: usize, j: usize) -> bool {
        if self.is_veiled(i, (self.fighters[j].x - self.fighters[i].x).hypot(self.fighters[j].z - self.fighters[i].z)) {
            return true;
        }
        let tube = self.through_a_tube(i, j);
        if tube == Some(false) {
            return true;
        }
        if !self.config.lamps && !self.knows_the_dark() {
            return false;
        }
        let (a, b) = (&self.fighters[i], &self.fighters[j]);
        let blind = a.kit.dazzled;
        if blind > BLIND_ALL {
            return true;
        }
        let far = (b.x - a.x).hypot(b.z - a.z);
        // Where it shines from straight into his eyes a lamp hides its holder from farther off than an old blindness does.
        if blind > if self.config.lamps_draw_fire && a.kit.glares { HIDDEN_BEHIND_IT } else { BLIND_THERE } {
            let off = turn_between(self.gaze(i).0, (b.x - a.x).atan2(b.z - a.z)) - a.kit.glare_at[0];
            if off.abs() < 0.15 + 0.6 * blind {
                return true;
            }
        }
        if tube.is_some() || !self.knows_the_dark() || b.kit.flashes(b.flash_left) {
            return false;
        }
        far > 5.0 && far > 100.0 * (self.light_for(i, j) / SEEN_WELL).min(1.0).powf(1.6)
    }

    /// So many times as long it takes to know somebody for what he is, by the light on him.
    pub(super) fn slower_in_the_dark(&self, i: usize, j: usize) -> f32 {
        // Who has mates of his own has to be sure that it is none of them: where the band cannot be made out that takes half as long again.
        let unsure = if self.config.armbands && self.fighters[i].side > 0 && !self.tells_the_side(i, j) { super::armband::UNSURE } else { 1.0 };
        unsure * self.slower_by_light(i, j)
    }

    fn slower_by_light(&self, i: usize, j: usize) -> f32 {
        if let Some(slower) = self.slower_through_a_tube(i, j) {
            return slower;
        }
        if self.knows_the_dark() { 2.0 - (self.light_for(i, j) / SEEN_WELL).min(1.0) } else { 1.0 }
    }

    /// How much farther than usual the rounds of somebody go astray because he is blind.
    pub(super) fn blind_strays(&self, i: usize) -> f32 {
        (1.0 + (BLIND_STRAYS - 1.0) * self.fighters[i].kit.dazzled.max(self.fighters[i].kit.dazed.veil())) * self.fighters[i].tube_strays() * self.wounds_stray(i)
    }

    /// The nearest lamp whose lens somebody has in view: whose it is and where. From farther than one is lit by it, and less far from beside its beam.
    pub(super) fn lens_seen_by(&self, i: usize) -> Option<(usize, [f32; 3])> {
        let f = &self.fighters[i];
        if !self.config.lamps || f.blind > 0 {
            return None;
        }
        let eye = f.eye();
        self.lamps().iter().filter(|l| l.who != i && self.is_foe(i, l.who)).filter_map(|l| self.shows_its_lens(l, i, eye).map(|far| (far, l.who, l.at))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, who, at)| (who, at))
    }

    /// How far off a lamp is whose lens `i` sees, if he does.
    fn shows_its_lens(&self, l: &Lamp, i: usize, eye: [f32; 3]) -> Option<f32> {
        let f = &self.fighters[i];
        let to = [eye[0] - l.at[0], eye[1] - l.at[1], eye[2] - l.at[2]];
        let far = dot(to, to).sqrt().max(0.1);
        let (dark, faces) = (1.0 - self.light_at(l.at), dot(to, l.way) / far);
        let before = turn_between(f.yaw, (l.at[0] - f.x).atan2(l.at[2] - f.z)).abs() < 0.96;
        (!self.is_veiled(i, far) && faces > 0.2 && far < SEEN_FROM_M * (0.2 + 0.8 * dark) * (0.25 + 0.75 * beam(faces)) && before && !self.blocked(eye, l.at) && !self.smoked(eye, l.at)).then_some(far)
    }

    /// Whose lamp a bot sees when it sees nobody: the lamp itself, or in the dark the spot it throws on a wall, also round a corner.
    pub(super) fn sees_a_lamp(&self, i: usize) -> Option<(usize, (f32, f32))> {
        // White after a stun grenade there is nothing to see.
        if !self.config.lamps || self.fighters[i].blind > 0 {
            return None;
        }
        let f = &self.fighters[i];
        let (eye, blind) = (f.eye(), f.kit.dazzled > BLIND_ALL);
        let before = |p: [f32; 3]| turn_between(f.yaw, (p[0] - f.x).atan2(p[2] - f.z)).abs() < 0.96;
        self.lamps().iter().filter(|l| l.who != i && self.is_foe(i, l.who)).filter_map(|l| {
            if let Some(far) = self.shows_its_lens(l, i, eye) {
                return Some((far, l.who, (l.at[0], l.at[2])));
            }
            let dark = 1.0 - self.light_at(l.at);
            if dark < 1.0 - DIM || blind {
                return None;
            }
            let reach = self.first_block(l.at, l.way, 25.0);
            let spot = [0, 1, 2].map(|k| l.at[k] + l.way[k] * (reach - 0.15));
            let off = (spot[0] - f.x).hypot(spot[2] - f.z);
            // At night a lit wall is seen across a field.
            let from = if self.config.lamps_draw_fire { SPOT_M[0] + (SPOT_M[1] - SPOT_M[0]) * soft(0.5, 0.8, dark) } else { SPOT_M[0] };
            (reach < 24.9 && off < from && !self.is_veiled(i, off) && before(spot) && !self.blocked(eye, spot) && !self.smoked(eye, spot) && !self.smoked(l.at, spot)).then_some((off + 5.0, l.who, (spot[0], spot[2])))
        }).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(_, who, at)| (who, at))
    }

    /// On where it is dark and he is in a room or about to go into one, or has somebody close before him; else off, for it gives him away.
    pub(super) fn bot_uses_lamp(&mut self, i: usize) {
        let f = &self.fighters[i];
        if !f.kit.has_lamp() {
            return;
        }
        let here = f.eye();
        let near = f.mind.known.is_some_and(|k| (k.at.0 - f.x).hypot(k.at.1 - f.z) < LIGHTS_UP_M && self.step < k.step + 45);
        let ahead = [here[0] + 2.5 * f.yaw.sin(), here[1], here[2] + 2.5 * f.yaw.cos()];
        let rooms = [here, ahead].into_iter().any(|p| self.room_of([p[0], f.y + 0.3, p[2]]).is_some() && self.light_at(p) < DIM);
        let on = rooms || near && self.light_at(here) < DIM;
        // Through a tube his own lamp would only flood him.
        self.fighters[i].kit.lamp_on = on && f.looks_through().is_none();
    }
}

/// Where the middle of somebody is on a line, if he throws a shadow there: round, and with a head; the box a round meets has corners.
fn stands_in(o: [f32; 3], d: [f32; 3], f: &Fighter) -> Option<f32> {
    if f.stance == 2 {
        return hits(o, d, f).map(|(t, _)| t + 0.3);
    }
    let flat = d[0].hypot(d[2]).max(1e-3);
    let line = |x: f32, z: f32| ((x * d[0] + z * d[2]) / (flat * flat), (x * d[2] - z * d[0]).abs() / flat);
    let (mut t, mut off) = line(f.x - o[0], f.z - o[2]);
    let (mut high, tall) = (o[1] + d[1] * t - f.y, f.tall() - f.dips());
    if f.leaning() != 0.0 {
        // By where his middle comes to lie at that height; and there it is a little lower than when he stands upright.
        let up = high + (f.y + tall - f.on_him(tall)[1]) * ((high - f.hips()) / (tall - f.hips())).clamp(0.0, 1.0);
        let at = f.on_him(up);
        (t, off) = line(at[0] - o[0], at[2] - o[2]);
        high = up;
    }
    // Legs apart, a chest, a neck and a head.
    let wide = if high > tall - 0.27 { (0.13f32.powi(2) - (high - tall + 0.14).powi(2)).max(0.0).sqrt() } else if high > tall - 0.34 { 0.07 } else if high > tall * 0.5 { 0.21 } else { 0.17 };
    (t > 0.1 && high > 0.0 && off < wide).then_some(t + 0.12)
}

/// How far a lamp reaches in every direction about its axis: what stands in its way throws a shadow. As the picture asks for it.
#[derive(Clone)]
pub struct Reaches {
    pub lamp: Lamp,
    /// To the right of its axis and up, as the rows of the net go.
    right: [f32; 3],
    up: [f32; 3],
    /// None: the eye is where the lamp is, and whatever it sees is lit.
    far: Option<Vec<f32>>,
}

const NET: (usize, usize) = (84, 84);
/// Tangents at the edges of the net.
const WIDE: (f32, f32) = (0.55, 0.55);

impl Reaches {
    pub fn of(game: &Battle, lamp: Lamp, own: bool) -> Self {
        use rayon::prelude::*;
        let flat = lamp.way[0].hypot(lamp.way[2]).max(1e-3);
        let right = [lamp.way[2] / flat, 0.0, -lamp.way[0] / flat];
        let up = [lamp.way[1] * right[2] - lamp.way[2] * right[1], lamp.way[2] * right[0] - lamp.way[0] * right[2], lamp.way[0] * right[1] - lamp.way[1] * right[0]];
        let near: Vec<&Fighter> = game.fighters.iter().enumerate().filter(|(i, f)| *i != lamp.who && f.alive && (f.x - lamp.at[0]).hypot(f.z - lamp.at[2]) < 30.0).map(|(_, f)| f).collect();
        let far = (!own).then(|| {
            (0..NET.0 * NET.1).into_par_iter().map(|k| {
                let (a, b) = (((k % NET.0) as f32 / (NET.0 - 1) as f32 * 2.0 - 1.0) * WIDE.0, ((k / NET.0) as f32 / (NET.1 - 1) as f32 * 2.0 - 1.0) * WIDE.1);
                let long = (1.0 + a * a + b * b).sqrt();
                let d = [0, 1, 2].map(|k| (lamp.way[k] + right[k] * a + up[k] * b) / long);
                let wall = game.first_block(lamp.at, d, REACH_M);
                near.iter().filter_map(|f| stands_in(lamp.at, d, f)).fold(wall, f32::min)
            }).collect()
        });
        Reaches { lamp, right, up, far }
    }

    /// What of the lamp comes to a place, shadows counted.
    #[inline]
    pub fn on(&self, p: [f32; 3]) -> f32 {
        let much = self.lamp.on(p);
        let Some(net) = self.far.as_ref().filter(|_| much > 0.004) else { return much };
        let to = [p[0] - self.lamp.at[0], p[1] - self.lamp.at[1], p[2] - self.lamp.at[2]];
        let (z, r) = (dot(to, self.lamp.way).max(1e-3), dot(to, to).sqrt());
        let (u, v) = ((dot(to, self.right) / z / WIDE.0 + 1.0) / 2.0 * (NET.0 - 1) as f32, (dot(to, self.up) / z / WIDE.1 + 1.0) / 2.0 * (NET.1 - 1) as f32);
        if u < 0.0 || v < 0.0 || u >= (NET.0 - 1) as f32 || v >= (NET.1 - 1) as f32 {
            return 0.0;
        }
        let (i, j) = (u as usize, v as usize);
        let (a, b) = (u - i as f32, v - j as f32);
        // Of a wall the light only brushes the next knot may lie much nearer or farther.
        let open = |i: usize, j: usize| 1.0 - soft(0.25 + 0.05 * r, 0.6 + 0.12 * r, r - net[j * NET.0 + i]);
        much * ((open(i, j) * (1.0 - a) + open(i + 1, j) * a) * (1.0 - b) + (open(i, j + 1) * (1.0 - a) + open(i + 1, j + 1) * a) * b)
    }
}

/// Whether something found is a lamp.
pub fn is_lamp(what: &Find) -> bool {
    *what == Find::Part { slot: RAIL as u8, kind: LAMP }
}

#[cfg(test)]
mod tests {
    use super::super::kit::Parts;
    use super::super::{BattleConfig, StepInput};
    use super::*;

    #[test]
    fn who_leans_throws_his_shadow_where_his_head_is() {
        let mut f = night(1.0, 20.0).fighters[1].clone();
        let from = [f.x, f.y + 1.6, f.z - 6.0];
        let meets = |f: &Fighter, to: [f32; 3]| { let d = [to[0] - from[0], to[1] - from[1], to[2] - from[2]]; let l = d.iter().map(|v| v * v).sum::<f32>().sqrt(); stands_in(from, d.map(|v| v / l), f).is_some() };
        let upright = [f.x, f.y + f.tall() - f.dips() - 0.13, f.z];
        assert!(meets(&f, upright));
        for lean in [1.0, -1.0] {
            f.lean = lean;
            let head = f.on_him(f.tall() - f.dips() - 0.13);
            assert!(meets(&f, head) && !meets(&f, upright) && meets(&f, [f.x, f.y + 0.4, f.z]), "{lean}");
        }
    }

    /// Two on a plain at night, the second looking at the first, with a lamp that is off.
    fn night(dark: f32, far: f32) -> Battle {
        let mut b = Battle::new(5, BattleConfig { size_m: 400.0, bots: 2, like: false, two_guns: true, parts: true, lamps: true, dim_rooms: true, dark, ..BattleConfig::official_close() });
        (b.config.like, b.goes_on, b.green) = (true, true, None);
        b.clear_field();
        b.loot.clear();
        b.lying.clear();
        for (i, z, yaw) in [(0, 100.0, 0.0), (1, 100.0 + far, std::f32::consts::PI), (2, 390.0, 0.0)] {
            b.stand(i, (200.0, z), 0);
            let f = &mut b.fighters[i];
            (f.armed, f.mag, f.spare, f.yaw, f.pitch, f.raised) = (true, 30, 90, yaw, 0.0, 1.0);
            f.kit.parts = Parts::default().with(RAIL, LAMP);
            f.stays_put();
        }
        b.fighters[2].alive = false;
        b
    }

    fn blinded(b: &mut Battle) -> f32 {
        b.fighters[1].kit.lamp_on = true;
        b.blinds_for(12);
        b.player().kit.dazzled
    }

    #[test]
    fn a_beam_falls_off_with_the_way_and_to_the_side_without_a_step() {
        for k in 1..400 {
            let (a, b) = (k as f32 * 0.002, (k + 1) as f32 * 0.002);
            assert!(beam(b.cos()) <= beam(a.cos()) + 1e-4 && beam(a.cos()) - beam(b.cos()) < 0.02, "{a}");
            let (a, b) = (k as f32 * 0.2, (k + 1) as f32 * 0.2);
            assert!(falls(b) <= falls(a) && falls(a) - falls(b) < 0.06, "{a}");
        }
        assert!(beam(1.0) > 0.99 && beam(0.6f32.cos()) < 0.001 && falls(3.0) > 1.0 && falls(20.0) < 0.35 && falls(60.0) == 0.0);
    }

    #[test]
    fn near_and_in_the_dark_a_lamp_blinds_and_by_day_or_from_the_side_hardly() {
        let at = |dark: f32, far: f32| blinded(&mut night(dark, far));
        let (near, middle, away) = (at(1.0, 6.0), at(1.0, 15.0), at(1.0, 40.0));
        assert!(near > 0.7 && middle < near * 0.75 && away < 0.15, "{near} {middle} {away}");
        assert!(at(0.0, 6.0) < 0.15 && at(0.5, 6.0) < near, "{} {}", at(0.0, 6.0), at(0.5, 6.0));
        // Who looks aside, and who stands beside the beam.
        let mut aside = night(1.0, 6.0);
        aside.fighters[0].yaw = 0.9;
        let mut beside = night(1.0, 6.0);
        beside.fighters[1].yaw += 0.45;
        assert!(blinded(&mut aside) < near * 0.6 && blinded(&mut beside) < near * 0.2);
        // It passes.
        let mut b = night(1.0, 6.0);
        blinded(&mut b);
        b.fighters[1].kit.lamp_on = false;
        b.blinds_for(30);
        let after = b.player().kit.dazzled;
        assert!(after < near * 0.45 && after > 0.1 && !b.player().kit.glares);
        b.blinds_for(90);
        assert!(b.player().kit.dazzled < 0.02);
    }

    #[test]
    fn one_lamp_leaves_him_what_is_beside_it_and_three_take_all() {
        let blind = |lamps: usize| {
            let mut b = night(1.0, 7.0);
            b.config.lamps_draw_fire = true;
            for k in 1..lamps {
                let mut f = b.fighters[1].clone();
                f.x += 1.2 * k as f32;
                f.yaw = (200.0f32 - f.x).atan2(-7.0);
                b.fighters.push(f);
            }
            b.fighters.iter_mut().skip(1).for_each(|f| f.kit.lamp_on = f.z > 100.0 && f.z < 120.0);
            // Somebody else to the side, lit by nobody's fault.
            b.fighters[2].alive = true;
            b.stand(2, (206.0, 106.0), 0);
            b.fighters[2].kit.lamp_on = false;
            b.blinds_for(12);
            (b.player().kit.dazzled, b.sees(0, 1, 90.0), b.sees(0, 2, 90.0))
        };
        let (one, three) = (blind(1), blind(3));
        assert!(one.0 > 0.5 && one.0 < 0.8 && !one.1 && one.2, "{one:?}");
        assert!(three.0 > 0.85 && !three.1 && !three.2, "{three:?}");
    }

    #[test]
    fn a_bot_is_blind_by_the_same_law() {
        let mut b = night(1.0, 7.0);
        assert!(b.sees(1, 0, 90.0) && b.blind_strays(1) == 1.0);
        b.fighters[0].kit.lamp_on = true;
        b.blinds_for(12);
        assert!(!b.sees(1, 0, 90.0) && b.blind_strays(1) > 2.0, "{:?}", b.fighters[1].kit);
        assert!(b.sees(0, 1, 90.0), "and he who blinds him sees him");
        // By day he sees whoever has a lamp on.
        let mut b = night(0.0, 7.0);
        b.fighters[0].kit.lamp_on = true;
        b.blinds_for(12);
        assert!(b.sees(1, 0, 90.0));
    }

    #[test]
    fn in_the_dark_people_are_seen_less_far_and_a_lamp_shows_them() {
        let sees = |dark: f32, far: f32, lit: bool| {
            let mut b = night(dark, far);
            b.fighters[1].yaw = 0.0;
            b.fighters[0].kit.lamp_on = lit;
            b.sees(0, 1, 95.0)
        };
        assert!(sees(0.0, 90.0, false) && !sees(1.0, 90.0, false) && sees(1.0, 25.0, false), "faint and not invisible");
        // His lamp gives him away from afar, and what it throws on a wall round a corner too.
        let mut b = night(1.0, 120.0);
        assert!(b.sees_a_lamp(1).is_none());
        b.fighters[0].kit.lamp_on = true;
        assert_eq!(b.sees_a_lamp(1).map(|l| l.0), Some(0));
        let mut day = night(0.0, 120.0);
        day.fighters[0].kit.lamp_on = true;
        assert!(day.sees_a_lamp(1).is_none());
        // And it takes longer to know him, but not with a lamp on him.
        let slow = |lit: bool| { let mut b = night(1.0, 8.0); b.fighters[0].kit.lamp_on = lit; b.slower_in_the_dark(0, 1) };
        assert!(slow(false) > 1.3 && slow(true) == 1.0);
    }

    /// The first house without windows of an island, and somebody put into its middle before one of its doors.
    fn in_a_shed(dark: f32) -> (Battle, [f32; 3]) {
        let mut b = Battle::new(7003, BattleConfig { size_m: 800.0, bots: 1, like: false, two_guns: true, parts: true, lamps: true, dim_rooms: true, dark, ..BattleConfig::official_close() });
        b.config.like = true;
        b.goes_on = true;
        let h = b.houses.iter().find(|h| h.openings.iter().all(|o| !o.window)).expect("a third of the houses").clone();
        let at = [(h.lo[0] + h.hi[0]) / 2.0, h.floor, (h.lo[1] + h.hi[1]) / 2.0];
        b.set_down(at[0], at[2], 0.0);
        let f = &mut b.fighters[0];
        (f.y, f.armed, f.mag, f.kit.parts) = (at[1], true, 30, Parts::default().with(RAIL, LAMP));
        b.fighters[1].alive = false;
        (b, at)
    }

    #[test]
    fn a_room_without_windows_is_dim_by_day_and_light_with_an_open_door() {
        let (mut b, at) = in_a_shed(0.0);
        let eye = [at[0], at[1] + 1.6, at[2]];
        let shut = b.light_at(eye);
        assert!(shut < 0.3 && b.light_at([eye[0], eye[1] + 40.0, eye[2]]) == 1.0, "{shut}");
        b.doors.iter_mut().for_each(|d| d.part = 1.0);
        let open = b.light_at(eye);
        assert!(open > shut + 0.1, "{shut} {open}");
        b.config.dim_rooms = false;
        assert_eq!(b.light_at(eye), 1.0);
    }

    #[test]
    fn the_player_has_its_lamp_on_in_a_dim_shed_and_off_when_it_is_outside() {
        use super::super::senses::Numb;
        use super::super::survivor::{play_on, Survivor, Told};
        let (mut b, _) = in_a_shed(0.0);
        b.loot.clear();
        b.lying.clear();
        let mut player = Survivor::of(&b.config);
        // It came from outside, by day.
        let mut out = b.clone();
        out.config.dim_rooms = false;
        let frame = out.frame();
        player.hands.looks(&frame, &super::super::player::read_signs(&frame));
        let all = Told { people: true, things: true, ways: true, sounds: true };
        let (mut inside, mut lit) = (0, 0);
        for k in 1..=40u64 {
            play_on(&mut b, &mut player, &mut Numb, k * 20, all, false).unwrap();
            if b.light_at(b.player().eye()) < 0.35 {
                (inside, lit) = (inside + 1, lit + u32::from(b.player().kit.lamp_on));
            }
        }
        println!("in the shed {inside} looks, lit {lit}");
        assert!(inside > 10 && lit * 3 >= inside * 2, "in the shed {inside} looks, lit {lit}");
        // Out in the open, and what it saw of a wide field.
        b.clear_field();
        (b.green, b.fighters[0].kit.lamp_on) = (None, true);
        b.set_down(400.0, 400.0, 0.0);
        let (until, mut off) = (b.step + 300, false);
        while b.step < until && !off {
            let next = b.step + 20;
            play_on(&mut b, &mut player, &mut Numb, next, all, false).unwrap();
            off = !b.player().kit.lamp_on;
        }
        assert!(off, "light {}", player.hands.light);
    }

    fn mean(f: &crate::render::GameFrame, xs: std::ops::Range<usize>, ys: std::ops::Range<usize>) -> f32 {
        let n = (xs.len() * ys.len()) as f32;
        ys.flat_map(|y| xs.clone().map(move |x| (x, y))).map(|(x, y)| f32::from(f.pixel(x as u32, y as u32)[1])).sum::<f32>() / n
    }

    #[test]
    fn the_picture_is_dark_there_and_the_lamp_lights_its_middle() {
        let (mut b, _) = in_a_shed(0.0);
        b.third = false;
        let dim = b.frame();
        b.fighters[0].kit.lamp_on = true;
        let lit = b.frame();
        b.config.dim_rooms = false;
        let bright = b.frame();
        let middle = |f| mean(f, 472..552, 310..400);
        let side = |f| mean(f, 20..160, 310..400);
        assert!(middle(&bright) > middle(&dim) * 2.0 && middle(&lit) > middle(&dim) * 1.7, "{} {} {}", middle(&bright), middle(&dim), middle(&lit));
        assert!(side(&lit) < side(&dim) * 1.25);
        // The player's own measure tells the one from the other.
        assert!(super::super::own_kit::lightness(&dim) < super::super::own_kit::lightness(&bright) * 0.6);
    }

    #[test]
    fn by_day_in_the_open_nothing_of_the_picture_changes() {
        for seed in 0..4u64 {
            let mut b = Battle::new(985_600 + seed, BattleConfig { size_m: 400.0, bots: 4, like: false, ..BattleConfig::official_close() });
            b.lying.clear();
            let with = b.frame();
            (b.config.lamps, b.config.parts, b.config.two_guns, b.config.dim_rooms) = (false, false, false, false);
            // Nobody has a gun yet, so no sign of them is there; a dim room may be seen into.
            let differs = with.rgb.iter().zip(&b.frame().rgb).filter(|(a, b)| a != b).count();
            assert!(differs < with.rgb.len() / 50, "seed {seed}: {differs}");
        }
    }

    #[test]
    fn bots_put_it_on_for_dark_rooms_and_off_in_the_open() {
        let (mut b, at) = in_a_shed(0.0);
        b.fighters[1].alive = true;
        let f = &mut b.fighters[1];
        (f.x, f.y, f.z, f.armed, f.kit.parts) = (at[0] + 1.0, at[1], at[2], true, Parts::default().with(RAIL, LAMP));
        b.bot_uses_lamp(1);
        assert!(b.fighters[1].kit.lamp_on);
        (b.fighters[1].x, b.fighters[1].z) = (at[0] + 40.0, at[2]);
        b.fighters[1].y = b.land.surface(at[0] + 40.0, at[2]);
        b.bot_uses_lamp(1);
        assert!(!b.fighters[1].kit.lamp_on);
    }

    #[test]
    fn the_key_puts_it_on_and_off() {
        let mut b = night(1.0, 100.0);
        for on in [true, false, true] {
            b.act_unseen(&[StepInput::hold(&["t"], 2), StepInput::wait(1)]).unwrap();
            assert_eq!(b.player().kit.lamp_on, on);
        }
        b.fighters[0].kit.parts = Parts::default();
        assert!(b.lamp_of(0).is_none());
    }

    fn light(f: &crate::render::GameFrame, x: usize, y: usize) -> f32 {
        f32::from(f.pixel(x as u32, y as u32)[1])
    }

    const EVERY: std::ops::Range<usize> = 0..1024 * 500;

    #[test]
    fn the_fire_before_a_muzzle_shines_at_night_and_a_silenced_one_shows_nobody() {
        let mut b = night(1.0, 12.0);
        b.third = false;
        let dark = b.frame();
        b.fighters[1].flash_left = 2;
        let fires = b.frame();
        let brightest = EVERY.filter(|i| fires.rgb[i * 3] != dark.rgb[i * 3]).map(|i| light(&fires, i % 1024, i / 1024)).fold(0.0, f32::max);
        assert!(brightest > 180.0, "{brightest}");
        // Too far to be seen but for his fire.
        for (kind, steps) in [(0u8, [true, true]), (super::super::kit::HIDER, [false, false]), (super::super::kit::SILENCER, [false, false])] {
            let mut b = night(1.0, 80.0);
            b.fighters[1].kit.parts = Parts::default().with(super::super::kit::MUZZLE, kind);
            for (left, seen) in [2, 1].into_iter().zip(steps) {
                b.fighters[1].flash_left = left;
                assert_eq!(b.sees(0, 1, 95.0), seen, "muzzle {kind}, {left} steps left");
            }
        }
    }

    #[test]
    fn by_day_the_fire_before_a_muzzle_is_the_same_beside_a_house_without_windows() {
        let (mut b, at) = in_a_shed(0.0);
        b.third = false;
        // From twelve places about the shed, somebody eight metres before him who fires in the open.
        let mut shown = 0;
        for k in 0..12 {
            let way = k as f32 * std::f32::consts::TAU / 12.0;
            let place = |far: f32| (at[0] - way.sin() * far, at[2] - way.cos() * far);
            b.set_down(place(34.0).0, place(34.0).1, way);
            b.fighters[1].alive = true;
            b.stand(1, place(26.0), 0);
            (b.fighters[1].armed, b.fighters[1].yaw, b.fighters[1].raised) = (true, way + std::f32::consts::PI, 1.0);
            let mut frame = |dim: bool, left: u32| {
                (b.config.dim_rooms, b.fighters[1].flash_left) = (dim, left);
                b.frame().rgb
            };
            shown += u32::from(frame(false, 2) != frame(false, 0));
            let (with, without) = (frame(true, 2), frame(false, 2));
            // Whatever dim rooms change of a picture, the fire changes it by as much.
            let (plain, dim) = (frame(false, 0), frame(true, 0));
            let odd = (0..with.len()).filter(|i| plain[*i] == dim[*i] && with[*i] != without[*i]).count();
            assert_eq!(odd, 0, "from {k}");
        }
        assert!(shown > 3, "{shown}");
    }

    fn cloud(b: &mut Battle, x: f32, z: f32) {
        let y = b.land.height(x, z);
        b.clouds = vec![super::super::world::Cloud { at: [x, y + 1.5, z], age: 300 }];
    }

    #[test]
    fn nobody_sees_a_lamp_blinded_by_a_grenade_or_its_spot_through_smoke() {
        let mut b = night(1.0, 60.0);
        b.fighters[0].kit.lamp_on = true;
        assert!(b.sees_a_lamp(1).is_some());
        b.fighters[1].blind = 30;
        assert!(b.sees_a_lamp(1).is_none());
        // Only the spot on a wall between them is to be seen, from the side.
        let mut b = night(1.0, 60.0);
        b.sets_up(vec![super::super::world::Block { lo: [196.0, 112.0], hi: [204.0, 112.4], y: [-2.0, 6.0], solid: super::super::world::Solid::Wall }]);
        b.fighters[0].kit.lamp_on = true;
        b.stand(1, (214.0, 98.0), 0);
        b.fighters[1].yaw = (200.0f32 - 214.0).atan2(111.8 - 98.0);
        assert!(b.sees_a_lamp(1).is_some_and(|l| l.1.1 > 108.0), "{:?}", b.sees_a_lamp(1));
        cloud(&mut b, 207.0, 105.0);
        assert!(b.sees_a_lamp(1).is_none());
    }

    #[test]
    fn a_laser_ends_in_smoke() {
        let mut b = night(0.0, 30.0);
        b.third = false;
        b.fighters[1].kit.parts = Parts::default().with(RAIL, super::super::kit::LASER);
        b.sets_up(vec![super::super::world::Block { lo: [190.0, 118.0], hi: [199.4, 118.4], y: [-2.0, 6.0], solid: super::super::world::Solid::Wall }]);
        // He aims past the player's shoulder at the near side of a wall.
        b.stand(1, (196.0, 108.0), 0);
        (b.fighters[1].yaw, b.fighters[1].raised) = (0.0, 1.0);
        // Points that are redder than without it.
        let red = |b: &Battle| {
            let (with, mut other) = (b.frame(), b.clone());
            other.fighters[1].kit.parts = Parts::default();
            let without = other.frame();
            EVERY.filter(|i| [i % 1024, i / 1024] != [512, 288] && with.rgb[i * 3] > with.rgb[i * 3 + 1].saturating_add(60) && with.rgb[i * 3 + 1] < without.rgb[i * 3 + 1]).count()
        };
        assert!(red(&b) > 0);
        cloud(&mut b, 198.0, 106.0);
        assert_eq!(red(&b), 0);
    }

    #[test]
    fn through_a_scope_one_is_as_blind_as_without() {
        let veil = |scoped: bool| {
            let look = |dazzled: f32| {
                let mut b = night(1.0, 100.0);
                (b.fighters[0].kit.dazzled, b.fighters[0].kit.glare_at) = (dazzled, [0.2, 0.0]);
                b.third = false;
                if scoped {
                    b.fighters[0].takes_in_hand(super::super::kit::Piece { gun: 0, mag: 30, parts: Parts::default().with(super::super::kit::SIGHT, super::super::kit::FOUR) });
                    (b.aiming, b.aims_for) = (true, 60);
                }
                let f = b.frame();
                mean(&f, 440..500, 300..340)
            };
            look(0.5) - look(0.0)
        };
        let (bare, scoped) = (veil(false), veil(true));
        assert!(bare > 20.0 && scoped > bare * 0.6, "{bare} {scoped}");
    }

    #[test]
    fn a_lamp_dazzles_where_the_head_looks_and_not_where_the_body_does() {
        let dazzled = |body: f32, aside: f32| {
            let mut b = night(1.0, 6.0);
            (b.fighters[0].yaw, b.looks_aside) = (body, aside);
            let much = blinded(&mut b);
            (much, b.player().kit.glare_at[0])
        };
        let (straight, away, towards) = (dazzled(0.0, 0.0), dazzled(0.0, 1.2), dazzled(-1.2, 1.2));
        assert!(away.0 < 0.05 && (towards.0 - straight.0).abs() < 0.05 && towards.1.abs() < 0.05, "{straight:?} {away:?} {towards:?}");
    }

    #[test]
    fn the_rim_of_smoke_darkens_nobody_and_has_no_upright_edge() {
        let mut b = night(1.0, 26.0);
        b.third = false;
        b.fighters[1].y += 6.0;
        let clear = b.frame();
        let mut thin = 0;
        for k in 0..24 {
            cloud(&mut b, 195.0 + 0.45 * k as f32, 112.0);
            b.clouds[0].at[1] += 1.0;
            let f = b.frame();
            for i in EVERY.filter(|i| i / 1024 > 40 && i / 1024 < 280) {
                let (was, now) = (light(&clear, i % 1024, i / 1024), light(&f, i % 1024, i / 1024));
                thin += u32::from(now != was);
                assert!(now >= was * 0.8 - 3.0, "cloud {k}, {} {}: {was} -> {now}", i % 1024, i / 1024);
            }
            // What the smoke does begins with nothing on both sides.
            let much = |x: usize| (60..500).filter(|y| !(500..525).contains(&x) || *y < 270).map(|y| (light(&f, x, y) - light(&clear, x, y)).abs()).fold(0.0, f32::max);
            let shown: Vec<usize> = (4..1020).filter(|x| much(*x) > 0.0).collect();
            for x in [shown[0], shown[shown.len() - 1]] {
                assert!((5..1019).contains(&x) && much(x) < 12.0, "cloud {k} is cut at {x} by {}", much(x));
            }
        }
        assert!(thin > 10_000);
    }
}
