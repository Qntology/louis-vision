//! Sights for the night, worn before the eyes. The intensifiers make what light there is stronger: in them people are as faint as everything else, a lamp
//! floods them, and where there is no light there is nothing. The one for warmth shows people bright whatever the light, through thin smoke and not through
//! glass, and says of nobody who he is. What each costs stands in one table: how narrow it is, how far it sees, how a lamp and a stun grenade strike it, how
//! long it lasts. One law for the picture and for the bots; nothing is written on the picture that says where somebody is.
//!
//! Our own, and every number is assumed. Nowhere on our island is it wholly dark (lamp.rs), so a shut room at night stands for no light at all.

use sandbox_world::rng::hash2;

use super::lamp::Lamp;
use super::view::{View, FRAME_H, FRAME_W};
use super::wear::{Before, NIGHT};
use super::world::{heading, ray_box, turn_between, Battle, Fighter, Solid};
use super::STEPS_PER_S;

pub const DIGITAL: u8 = 1;
pub const GREEN: u8 = 2;
pub const WHITE: u8 = 3;
/// Four tubes side by side.
pub const QUAD: u8 = 4;
pub const THERMAL: u8 = 5;
/// An intensifier that draws the outline of what is warm and near.
pub const FUSED: u8 = 6;

/// What one kind does and what it costs.
#[derive(Clone, Copy, Debug)]
pub struct Tube {
    /// So many times as light; and by daylight it is flooded.
    pub(super) gain: f32,
    pub(super) floods: bool,
    /// Half of what it shows from side to side (radians), and how far.
    pub(super) wide: f32,
    reach_m: f32,
    /// How much harder a lamp and a stun grenade strike the eyes behind it.
    glares: f32,
    stuns: f32,
    /// What is warm is seen by its warmth as far as this.
    pub(super) warm_m: f32,
    /// With a tube before the eye the sights are not where the eye is: so many times as far his rounds go astray. Who aims at a bright spot aims worst.
    strays: f32,
    grain: f32,
    ink: [f32; 3],
    pub lasts_s: u32,
}

const TUBES: [Tube; 6] = [
    Tube { gain: 2.2, floods: false, wide: 0.62, reach_m: 36.0, glares: 1.2, stuns: 0.9, warm_m: 0.0, strays: 1.2, grain: 11.0, ink: [0.92, 0.94, 0.96], lasts_s: 300 },
    Tube { gain: 4.0, floods: true, wide: 0.40, reach_m: 95.0, glares: 1.9, stuns: 1.4, warm_m: 0.0, strays: 1.4, grain: 9.0, ink: [0.76, 1.0, 0.36], lasts_s: 480 },
    Tube { gain: 5.0, floods: true, wide: 0.40, reach_m: 95.0, glares: 1.5, stuns: 1.3, warm_m: 0.0, strays: 1.4, grain: 8.0, ink: [0.84, 0.97, 1.0], lasts_s: 480 },
    Tube { gain: 5.0, floods: true, wide: 0.86, reach_m: 95.0, glares: 1.5, stuns: 1.3, warm_m: 0.0, strays: 1.4, grain: 8.0, ink: [0.84, 0.97, 1.0], lasts_s: 360 },
    Tube { gain: 1.0, floods: false, wide: 0.40, reach_m: 65.0, glares: 0.1, stuns: 0.25, warm_m: 65.0, strays: 2.0, grain: 6.0, ink: [1.0; 3], lasts_s: 240 },
    Tube { gain: 3.5, floods: true, wide: 0.40, reach_m: 95.0, glares: 1.6, stuns: 1.3, warm_m: 22.0, strays: 1.4, grain: 8.0, ink: [0.20, 1.0, 0.96], lasts_s: 120 },
];

/// Of the light they lose so much and make stronger what is above it: from the first downwards, as in a shut room at night, that is as good as nothing.
pub(super) const NOTHING: f32 = 0.10;
const LOSES: f32 = 0.075;
/// Light on somebody, after the gain, by which he is seen as by day; and from where on a tube is flooded, so that only who stands near is made out.
const SEEN_WELL: f32 = 0.35;
const FLOODED: f32 = 2.6;
const NEAR_M: f32 = 3.5;
/// The weak lamp of the digital one, which no bare eye sees: it goes on by itself where it is as dark as this, is as strong as this of a lamp on a gun, and
/// whoever looks through an intensifier sees it from this far.
const OWN_LAMP_BELOW: f32 = 0.13;
const OWN_LAMP: f32 = 0.30;
pub(super) const OWN_LAMP_SEEN_M: f32 = 90.0;
/// Under the sun the ground is as warm as he who stands on it: then only so much is left of how far warmth shows somebody.
const IN_THE_SUN: f32 = 0.28;
/// Warmth comes through the thin of a cloud: of its radius so much still hides.
pub(super) const SMOKE_HIDES: f32 = 0.75;
/// Who stands out is known for what he is so much sooner.
const STANDS_OUT: f32 = 0.9;
/// And so far off so much longer.
const FAR_OFF: f32 = 1.6;
const FAR_OFF_M: f32 = 65.0;

pub fn tube(kind: u8) -> &'static Tube {
    &TUBES[(kind.clamp(1, 6) - 1) as usize]
}

/// Whether it shows anything where there is no light at all.
pub(super) fn works_without_light(kind: u8) -> bool {
    kind == DIGITAL || kind > 0 && tube(kind).warm_m > 0.0
}

pub fn lasts(kind: u8) -> u32 {
    if kind == 0 { 0 } else { tube(kind).lasts_s * STEPS_PER_S }
}

impl Tube {
    /// The colour of its screen on a film, if it makes light stronger: through a green one the mean is 80/134/86, measured on footage.
    pub(super) fn on_film(&self) -> Option<[f32; 3]> {
        (self.gain > 1.0).then(|| if self.ink[2] < 0.5 { [0.60, 1.0, 0.64] } else { self.ink })
    }
}

impl Fighter {
    /// What he looks through, if he does.
    pub fn looks_through(&self) -> Option<&'static Tube> {
        (self.kit.gear.before == Before::Night).then(|| tube(self.kit.gear.has[NIGHT]))
    }

    /// There is a helmet to hang it on; the four tubes have no room behind a visor.
    pub(super) fn can_hang(&self, kind: u8) -> bool {
        self.helmet && !(kind == QUAD && self.is_tight())
    }

    fn sees_warmth(&self) -> bool {
        self.looks_through().is_some_and(|t| t.warm_m > 0.0 && t.gain <= 1.0)
    }

    /// How a lamp and a stun grenade strike his eyes through it.
    pub(super) fn tube_glares(&self) -> (f32, f32) {
        self.looks_through().map_or((1.0, 1.0), |t| (t.glares, t.stuns))
    }

    /// How much farther his rounds go astray.
    pub(super) fn tube_strays(&self) -> f32 {
        self.looks_through().map_or(1.0, |t| t.strays)
    }
}

/// What a tube makes of the light: 0 nothing, 1 as light as day.
fn stronger(t: &Tube, light: f32) -> f32 {
    t.gain * (light - LOSES).max(0.0)
}

/// Whether it points about there.
pub(super) fn shows(l: &Lamp, p: [f32; 3]) -> bool {
    let to = [0, 1, 2].map(|k| p[k] - l.at[k]);
    (0..3).map(|k| to[k] * l.way[k]).sum::<f32>() > 0.6 * to.iter().map(|v| v * v).sum::<f32>().sqrt()
}

/// The light of a point of the picture behind a tube that makes it so many times as light.
pub(super) fn made_lighter(light: f32, gain: Option<f32>) -> f32 {
    gain.map_or(light, |g| g * (light - LOSES).max(0.0))
}

impl Battle {
    /// The weak lamp of somebody's digital sight, while it is on.
    pub(super) fn own_lamp(&self, i: usize) -> Option<Lamp> {
        let f = &self.fighters[i];
        (f.alive && f.kit.gear.before == Before::Night && f.kit.gear.has[NIGHT] == DIGITAL && self.light_at(f.eye()) < OWN_LAMP_BELOW).then(|| {
            let gaze = self.gaze(i);
            Lamp { who: i, at: f.eye(), way: heading(gaze.0, gaze.1) }
        })
    }

    /// A whole pane between two places: warmth does not come through it.
    fn glass_between(&self, a: [f32; 3], b: [f32; 3]) -> bool {
        let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let far = d.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-3);
        let (d, mut found) = (d.map(|v| v / far), false);
        self.along(a[0], a[2], d[0], d[2], far * d[0].hypot(d[2]).max(1e-6), |ids, _| {
            found |= ids.iter().any(|i| self.blocks[*i as usize].solid == Solid::Glass && !self.broken.contains(i) && ray_box(a, d, &self.blocks[*i as usize]).is_some_and(|t| t < far));
            found
        });
        found
    }

    /// Whether smoke hides one place from somebody at another: warmth comes through the thin of it.
    pub fn smoke_hides(&self, i: usize, a: [f32; 3], b: [f32; 3]) -> bool {
        self.smoked_by(a, b, self.smoke_part(i))
    }

    pub(super) fn smoke_part(&self, i: usize) -> f32 {
        if self.fighters[i].sees_warmth() { SMOKE_HIDES } else { 1.0 }
    }

    /// Whether warmth shows somebody at a place through this tube, by how far he is, what glass is between, and how warm the sun has made all about him.
    pub(super) fn warmth_shows(&self, t: &Tube, eye: [f32; 3], at: [f32; 3]) -> bool {
        let far = (at[0] - eye[0]).hypot(at[2] - eye[2]);
        let sun = if self.room_of(at).is_some() { 0.0 } else { super::lamp::soft(0.3, 0.9, super::lamp::outside(self.config.dark)) };
        far < t.warm_m * (1.0 - (1.0 - IN_THE_SUN) * sun) && !self.glass_between(eye, at)
    }

    /// Whether somebody who looks through a tube makes out another, with nothing solid between them. None: he looks with bare eyes.
    pub(super) fn through_a_tube(&self, i: usize, j: usize) -> Option<bool> {
        let t = self.fighters[i].looks_through()?;
        let (a, b) = (&self.fighters[i], &self.fighters[j]);
        let far = (b.x - a.x).hypot(b.z - a.z);
        if turn_between(self.gaze(i).0, (b.x - a.x).atan2(b.z - a.z)).abs() > t.wide || far > t.reach_m {
            return Some(false);
        }
        if self.warmth_shows(t, a.eye(), b.chest()) {
            return Some(true);
        }
        if t.gain <= 1.0 {
            return Some(false);
        }
        if self.own_lamp(j).is_some_and(|l| shows(&l, a.eye())) && far < OWN_LAMP_SEEN_M {
            return Some(true);
        }
        let own = self.own_lamp(i).map_or(0.0, |l| OWN_LAMP * l.on(b.chest()));
        let much = stronger(t, self.light_on(j) + own);
        Some(b.kit.flashes(b.flash_left) || if t.floods && much > FLOODED { far < NEAR_M } else { far < 3.0 || far < 100.0 * (much / SEEN_WELL).min(1.0).powf(1.6) })
    }

    /// So many times as long it takes to know him: who stands out by his warmth is known sooner than by day, everybody else as by the light there seems to be.
    pub(super) fn slower_through_a_tube(&self, i: usize, j: usize) -> Option<f32> {
        let t = self.fighters[i].looks_through()?;
        let (a, b) = (&self.fighters[i], &self.fighters[j]);
        let warm = self.warmth_shows(t, a.eye(), b.chest());
        // Near he stands out; far off he is a light point among the light edges of leaves (docs/battleground_graphics_gap.md of the benchmark repository).
        let away = (b.x - a.x).hypot(b.z - a.z) / FAR_OFF_M;
        Some(if warm { STANDS_OUT + FAR_OFF * away * away } else { 2.0 - (stronger(t, self.light_on(j)) / SEEN_WELL).min(1.0) })
    }

    /// One step of them all: the battery runs, and what has none or nothing to hang on comes off.
    pub(super) fn tubes_go_on(&mut self) {
        if !self.config.night_sights {
            return;
        }
        for i in 0..self.fighters.len() {
            if self.fighters[i].kit.gear.before != Before::Night {
                continue;
            }
            let costs = if self.own_lamp(i).is_some() { 2 } else { 1 };
            let f = &mut self.fighters[i];
            f.kit.gear.charge = f.kit.gear.charge.saturating_sub(costs);
            if f.kit.gear.charge == 0 || !f.can_hang(f.kit.gear.has[NIGHT]) {
                f.kit.gear.before = Before::Nothing;
            }
        }
    }
}

impl View<'_> {
    /// By how much the picture is lighter than the world, if a tube makes it lighter, and the weak lamp of that tube with its strength.
    pub(super) fn tube_light(game: &Battle) -> (Option<f32>, Option<(Lamp, f32)>) {
        match game.player().looks_through() {
            Some(t) if t.gain > 1.0 => (Some(t.gain), game.own_lamp(game.me).map(|l| (l, OWN_LAMP))),
            _ => (None, None),
        }
    }

    /// The picture is one of warmth: how light the world is does not matter to it.
    pub(super) fn is_of_warmth(&self) -> bool {
        self.game.player().sees_warmth()
    }

    /// The finished picture as the tube shows it. `whose`: line by line whose every point is, as the painter knows it; warmth is drawn by it.
    pub(super) fn through_the_tube(&self, rgb: &mut [u8], whose: &[[u16; FRAME_H as usize]]) {
        let game = self.game;
        let Some(t) = game.player().looks_through() else { return };
        // By daylight nothing has made it lighter yet.
        let by_day = if self.gloom.is_none() && t.floods { t.gain } else { 1.0 };
        let warm: Vec<bool> = game.fighters.iter().enumerate().map(|(i, f)| i == game.me && t.gain <= 1.0 || i != game.me && f.alive && game.warmth_shows(t, self.eye, f.chest())).collect();
        let lamps: Vec<(f32, f32, f32)> = if t.gain <= 1.0 { Vec::new() } else { (0..game.fighters.len()).filter(|j| *j != game.me).filter_map(|j| game.own_lamp(j)).filter(|l| shows(l, self.eye) && !game.blocked(self.eye, l.at) && !game.smoked(self.eye, l.at)).filter_map(|l| self.point_of(l.at)).filter(|p| p.2 < OWN_LAMP_SEEN_M).collect() };
        // Half of the light is left where the tube ends by its table; from well inside of that it fades, as at the edge of a lens (measured on the picture
        // of the game this is modelled on: whole to 0.5 of half the height, a fifth at 0.8, nothing at 0.95).
        let round = (self.focal.min(game.focal()) * t.wide.tan()).max(1.0);
        Held { game, eye: self.eye, t, salt: 0, by_day, round, worn: self.worn.is_some(), lamps, warm, whose: &|x, y| whose[x][y], sky: &|_, y, p| (y as f32) < self.horizon && i16::from(p[2]) + 2 >= i16::from(p[1]) }.shows(rgb);
    }
}

/// A finished picture before a tube, whoever painted it.
pub(super) struct Held<'h> {
    pub game: &'h Battle,
    pub eye: [f32; 3],
    pub t: &'h Tube,
    /// For its grain: other numbers, another grain.
    pub salt: u64,
    /// How much lighter the tube makes a picture that nothing has made lighter yet.
    pub by_day: f32,
    /// Points from the middle of the picture to the edge of the tube.
    pub round: f32,
    /// It is before a camera on the chest, whose own lens ends the picture.
    pub worn: bool,
    /// Weak lamps that shine into it: where in the picture, and how far.
    pub lamps: Vec<(f32, f32, f32)>,
    /// Whose warmth it shows, by his number.
    pub warm: Vec<bool>,
    /// To whom a point belongs: 0 to nobody, else his number and one.
    pub whose: &'h (dyn Fn(usize, usize) -> u16 + Sync),
    /// Whether a point of this colour is sky.
    pub sky: &'h (dyn Fn(usize, usize, &[u8]) -> bool + Sync),
}

impl Held<'_> {
    pub fn shows(&self, rgb: &mut [u8]) {
        use rayon::prelude::*;
        const W: usize = FRAME_W as usize;
        const H: usize = FRAME_H as usize;
        let Held { game, eye, t, salt, by_day, round, lamps, warm, whose, sky: is_sky, .. } = self;
        let (game, t, by_day, round) = (*game, *t, *by_day, *round);
        let is_warm = |x: usize, y: usize| { let who = whose(x, y); who > 0 && warm.get(who as usize - 1).copied().unwrap_or(false) };
        let sun = super::lamp::soft(0.3, 0.9, super::lamp::outside(game.config.dark));
        let light: Vec<f32> = rgb.par_chunks_exact(3).map(|p| (f32::from(p[0]) * 2.0 + f32::from(p[1]) * 5.0 + f32::from(p[2])) / 8.0 * by_day).collect();
        // Every eighth point, smoothed: what is round about a point.
        let about = Coarse::of(&light, |v| v);
        let warmth = t.gain <= 1.0;
        let bands = game.config.armbands;
        // It makes a dim place as light as it can bear, and a lit one not lighter; but out of nothing it makes nothing.
        let mut some: Vec<f32> = light.iter().skip(W / 4).step_by(37).copied().collect();
        some.sort_by(f32::total_cmp);
        let usual = some[some.len() * 6 / 10].max(1.0);
        let exposed = if t.floods { (118.0 / usual).clamp(1.0, 2.3) } else { (90.0 / usual).clamp(1.0, 1.6) };
        // What is much lighter than the rest runs over into what is about it.
        let glow = Coarse::of(&light, |v| (v * exposed - 170.0).max(0.0));
        let far_off: Vec<f32> = game.fighters.iter().map(|f| ((f.x - eye[0]).hypot(f.z - eye[2]) / t.warm_m.max(1.0)).min(1.0)).collect();
        rgb.par_chunks_mut(W * 3).enumerate().for_each(|(y, row)| {
            for (x, p) in row.chunks_exact_mut(3).enumerate() {
                // Wider than high when there are four of them.
                let off = (x as f32 - W as f32 / 2.0).hypot((y as f32 - H as f32 / 2.0) * (round / (H as f32 * 0.5)).max(1.0)) / round;
                // A camera that looks through it has nothing but its picture.
                let opens = if self.worn { 1.0 } else { 1.0 - super::lamp::soft(0.70, 1.28, off) };
                if opens <= 0.004 {
                    p.fill(2);
                    continue;
                }
                let dice = hash2(game.step ^ 0x6772_6169 ^ salt, x as i32, y as i32);
                let noise = ((dice & 255) as f32 / 127.5 - 1.0) * t.grain;
                let here = light[y * W + x];
                let detail = here - about.at(x, y);
                let ink = if warmth {
                    // The world is lukewarm: only its edges and its grain are seen, the sky is colder. What lives is bright where it is bare and less so where it is
                    // clothed, rounded and not flat, and sinks into the rest far off.
                    let sky = is_sky(x, y, p);
                    let edges = if sky { -20.0 } else { (detail * 1.3).clamp(-24.0, 42.0) };
                    let world = 80.0 + 34.0 * sun + edges;
                    let sparkles = if dice >> 8 & 1023 < 2 { 60.0 } else { 0.0 };
                    let who = whose(x, y);
                    let lives = if is_warm(x, y) {
                        let reds = f32::from(p[0]) - f32::from(p[2]);
                        // A band is a piece of cloth that hangs loose: cooler than all that is about it, whatever its colour.
                        let band = bands && super::armband::looks_like(game.band_of(who as usize - 1), [p[0], p[1], p[2]]);
                        let bare = if band { -46.0 } else { super::lamp::soft(18.0, 60.0, reds) * 34.0 };
                        let left = 1.0 - 0.55 * far_off.get(who as usize - 1).map_or(0.0, |v| v * v);
                        Some(world + (176.0 + bare + (detail * 1.2).clamp(-46.0, 30.0) - world) * left)
                    } else {
                        None
                    };
                    let v = lives.unwrap_or(world + sparkles) + noise;
                    // The tint of its screen.
                    [v, v * 0.97, v * 0.90]
                } else {
                    // The strip of a band throws back what light there is.
                    let here = if bands && { let who = whose(x, y); who > 0 && (who as usize) <= game.fighters.len() && super::armband::looks_like(game.band_of(who as usize - 1), [p[0], p[1], p[2]]) } { here * 1.7 + 6.0 } else { here };
                    let near = lamps.iter().map(|(a, b, ahead)| 235.0 * (-((x as f32 - a).hypot(y as f32 - b) / (4.0 + 120.0 / ahead)).powi(2)).exp()).fold(0.0, f32::max);
                    // Less grain where there is light enough.
                    let much = (here * exposed + detail * 0.8 * exposed + noise * (1.3 - here * exposed / 160.0).clamp(0.35, 1.3)).max(near) + glow.at(x, y) * 1.4;
                    let v = 255.0 * (1.0 - (-much.max(0.0) / 150.0).exp());
                    let rim = t.warm_m > 0.0 && is_warm(x, y) && [(1, 0), (W - 1, 0), (0, 1), (0, H - 1), (2, 0), (0, 2)].iter().any(|(a, b)| !is_warm((x + a) % W, (y + b) % H));
                    // The lighter, the paler: a lamp is nearly white in it.
                    let pale = super::lamp::soft(150.0, 250.0, v) * 0.75;
                    if rim { [255.0, 170.0, 70.0] } else { t.ink.map(|k| (k + (1.0 - k) * pale) * v) }
                };
                (0..3).for_each(|k| p[k] = (ink[k] * opens).clamp(0.0, 255.0) as u8);
            }
        });
    }
}

/// A picture with an eighth of the points, each the mean of what is about it, and read as if it had them all.
pub(super) struct Coarse {
    wide: usize,
    all: Vec<f32>,
}

impl Coarse {
    const EACH: usize = 8;

    pub(super) fn of(light: &[f32], how: impl Fn(f32) -> f32 + Sync) -> Coarse {
        use rayon::prelude::*;
        let (w, h) = (FRAME_W as usize / Self::EACH, FRAME_H as usize / Self::EACH);
        let mut all: Vec<f32> = (0..w * h).into_par_iter().map(|i| {
            let (x, y) = (i % w * Self::EACH, i / w * Self::EACH);
            (0..16).map(|k| how(light[(y + k / 4 * 2) * FRAME_W as usize + x + k % 4 * 2])).sum::<f32>() / 16.0
        }).collect();
        // Twice a mean of three by three is nearly round.
        for _ in 0..2 {
            let before = all;
            all = (0..w * h).map(|i| {
                let (x, y) = ((i % w) as i32, (i / w) as i32);
                (0..9).map(|k| before[(y + k / 3 - 1).clamp(0, h as i32 - 1) as usize * w + (x + k % 3 - 1).clamp(0, w as i32 - 1) as usize]).sum::<f32>() / 9.0
            }).collect();
        }
        Coarse { wide: w, all }
    }

    pub(super) fn at(&self, x: usize, y: usize) -> f32 {
        let high = self.all.len() / self.wide;
        let (fx, fy) = (((x as f32 + 0.5) / Self::EACH as f32 - 0.5).max(0.0), ((y as f32 + 0.5) / Self::EACH as f32 - 0.5).max(0.0));
        let (a, b) = (fx as usize, fy as usize);
        let (u, v) = (fx - a as f32, fy - b as f32);
        let get = |x: usize, y: usize| self.all[y.min(high - 1) * self.wide + x.min(self.wide - 1)];
        (get(a, b) * (1.0 - u) + get(a + 1, b) * u) * (1.0 - v) + (get(a, b + 1) * (1.0 - u) + get(a + 1, b + 1) * u) * v
    }
}

#[cfg(test)]
mod tests {
    use super::super::armour::Kit;
    use super::super::kit::{Find, Parts, Want, LAMP, RAIL};
    use super::super::player::read_signs;
    use super::super::wear::{self, tests::field, Item};
    use super::super::world::{Block, Cloud, LootKind};
    use super::super::StepInput;
    use super::*;

    /// The player and a bot before it on a plain, one of them with this sight before his eyes; 0: none.
    fn two(dark: f32, far: f32, who: usize, kind: u8) -> Battle {
        let mut b = field(dark);
        b.fighters[1].alive = true;
        b.stand(1, (200.0, 100.0 + far), 0);
        b.fighters[1].stays_put();
        (0..2).for_each(|i| b.fighters[i].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, 2))));
        puts(&mut b, who, kind);
        b.third = false;
        b
    }

    fn puts(b: &mut Battle, who: usize, kind: u8) {
        let gear = &mut b.fighters[who].kit.gear;
        (gear.has[NIGHT], gear.charge, gear.before) = (kind, lasts(kind), if kind > 0 { Before::Night } else { Before::Nothing });
    }

    fn sees_as_far(dark: f32, who: usize, kind: u8) -> i32 {
        (4..95).filter(|far| two(dark, *far as f32, who, kind).sees(who, 1 - who, 95.0)).max().unwrap_or(0)
    }

    #[test]
    fn at_night_every_tube_but_the_cheap_one_sees_farther_than_an_eye() {
        for who in [0, 1] {
            let all: Vec<i32> = (0..=6).map(|k| sees_as_far(1.0, who, k)).collect();
            let bare = all[0];
            assert!((GREEN..=FUSED).all(|k| all[k as usize] > bare + 20) && all[DIGITAL as usize] < bare && all[DIGITAL as usize] > 20, "{all:?}");
        }
    }

    #[test]
    fn by_day_what_makes_light_stronger_is_flooded_and_warmth_is_everywhere() {
        let all: Vec<i32> = (0..=6).map(|k| sees_as_far(0.0, 0, k)).collect();
        assert!([GREEN, WHITE, QUAD].iter().all(|k| all[*k as usize] < 10) && all[FUSED as usize] < 25 && (15..30).contains(&all[THERMAL as usize]) && all[DIGITAL as usize] > 20 && all[0] == 94, "{all:?}");
    }

    #[test]
    fn they_show_a_narrow_part_and_four_tubes_a_wider_one() {
        let aside = |kind: u8, off: f32| { let mut b = two(1.0, 20.0, 1, kind); b.fighters[1].yaw += off; b.sees(1, 0, 95.0) };
        assert!(aside(0, 0.6) && aside(QUAD, 0.6) && ![GREEN, WHITE, THERMAL, FUSED].iter().any(|k| aside(*k, 0.6)) && !aside(DIGITAL, 0.7));
        assert!((1..=6).all(|k| aside(k, 0.2)));
    }

    /// Both in a shut room without light, as far apart as it lets them stand.
    fn in_the_black(kind: u8) -> bool {
        let (mut b, k) = super::super::house_lamps::tests::in_a_lit_room(7003, 1.0, false);
        b.house_lamps.all[k].burns = false;
        let (at, y) = (b.house_lamps.all[k].at, b.player().y);
        let f = &mut b.fighters[1];
        (f.alive, f.x, f.y, f.z, f.yaw) = (true, at[0] + 3.0, y, at[2], -std::f32::consts::FRAC_PI_2);
        f.puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, 2)));
        puts(&mut b, 1, kind);
        assert!(b.light_at(b.fighters[1].eye()) < NOTHING && !b.blocked(b.fighters[1].eye(), b.player().chest()));
        b.sees(1, 0, 95.0)
    }

    #[test]
    fn where_there_is_no_light_an_intensifier_shows_nothing_and_warmth_and_an_own_lamp_do() {
        assert!(![GREEN, WHITE, QUAD].iter().any(|k| in_the_black(*k)));
        assert!([DIGITAL, THERMAL, FUSED].iter().all(|k| in_the_black(*k)));
    }

    #[test]
    fn warmth_comes_through_thin_smoke_and_not_through_glass() {
        let sees = |kind: u8, what: u8| {
            let mut b = two(1.0, 20.0, 1, kind);
            if what == 1 {
                // Beside the line between them.
                let y = b.land.height(200.0, 110.0);
                let cloud = Cloud { at: [200.0, y + 1.5, 110.0], age: 300 };
                // The thin of it: so far beside its middle that only the last of it lies between them.
                b.clouds = vec![Cloud { at: [200.0 + cloud.radius() * 0.82, y + 1.5, 110.0], age: 300 }];
                assert!(b.smoked(b.fighters[1].eye(), b.player().chest()));
            }
            if what == 2 {
                b.sets_up(vec![Block { lo: [190.0, 110.0], hi: [210.0, 110.04], y: [-2.0, 6.0], solid: Solid::Glass }]);
            }
            b.sees(1, 0, 95.0)
        };
        assert!(sees(THERMAL, 0) && sees(THERMAL, 1) && !sees(THERMAL, 2));
        assert!(sees(WHITE, 0) && !sees(WHITE, 1) && sees(WHITE, 2) && !sees(0, 1) && sees(0, 2));
        // And in the picture: as many points as warm as he is.
        let warm = |what: u8| {
            let mut b = two(1.0, 14.0, 0, THERMAL);
            if what == 1 {
                let y = b.land.height(200.0, 107.0);
                let cloud = Cloud { at: [200.0, y + 1.5, 107.0], age: 300 };
                // The thin of it: so far beside its middle that only the last of it lies between them.
                b.clouds = vec![Cloud { at: [200.0 + cloud.radius() * 0.82, y + 1.5, 107.0], age: 300 }];
            }
            if what == 2 {
                b.sets_up(vec![Block { lo: [190.0, 107.0], hi: [210.0, 107.04], y: [-2.0, 6.0], solid: Solid::Glass }]);
            }
            bright(&b.frame())
        };
        let (clear, smoke, glass) = (warm(0), warm(1), warm(2));
        assert!(clear > 300 && smoke * 2 > clear && glass < clear / 20, "{clear} {smoke} {glass}");
    }

    /// Points in the middle of a picture that are as bright as somebody warm, the cross not counted.
    fn bright(f: &crate::render::GameFrame) -> usize {
        (180..400).flat_map(|y| (440..584).map(move |x| (x, y))).filter(|(x, y)| !((*x as i32 - 512).abs() < 14 && (*y as i32 - 288).abs() < 3 || (*x as i32 - 512).abs() < 3 && (*y as i32 - 288).abs() < 14)).filter(|(x, y)| f.pixel(*x, *y).iter().any(|v| *v > 142)).count()
    }

    #[test]
    fn people_stand_out_by_their_warmth_and_not_in_what_only_makes_light_stronger() {
        // By how much he is lighter than the ground about him, or darker.
        let stands_out = |kind: u8| {
            let mut b = two(1.0, 14.0, 0, kind);
            let with = b.frame();
            b.fighters[1].alive = false;
            let without = b.frame();
            let light = |f: &crate::render::GameFrame, i: usize| (0..3).map(|k| f32::from(f.rgb[i * 3 + k])).sum::<f32>() / 3.0;
            // Grain is in both. The thousand points that differ most are he: what lies about him is a little lighter or darker by him as well.
            let mut his: Vec<f32> = (0..1024 * 500).map(|i| light(&with, i) - light(&without, i)).collect();
            his.sort_by(|a, b| b.abs().total_cmp(&a.abs()));
            his[..1000].iter().sum::<f32>() / 1000.0
        };
        let (white, warm) = (stands_out(WHITE), stands_out(THERMAL));
        // Lightest of all by his warmth; and where light is only made stronger a dark shape, as his clothes are.
        assert!(warm > 60.0 && white.abs() > 5.0 && white < 0.0, "{white} {warm}");
        // A bot knows him sooner by it, and never sooner than by day through the others.
        let slow = |kind: u8| two(1.0, 14.0, 0, kind).slower_in_the_dark(0, 1);
        assert!(slow(THERMAL) < 1.0 && slow(FUSED) < 1.0 && [GREEN, WHITE, QUAD, DIGITAL].iter().all(|k| slow(*k) >= 1.0) && slow(0) > slow(WHITE));
    }

    #[test]
    fn a_lamp_floods_an_intensifier_and_hardly_reaches_who_sees_warmth() {
        for who in [0, 1] {
            let after = |kind: u8| {
                let mut b = two(1.0, 14.0, who, kind);
                let other = 1 - who;
                (b.fighters[other].kit.parts, b.fighters[other].kit.lamp_on, b.fighters[other].raised) = (Parts::default().with(RAIL, LAMP), true, 1.0);
                b.blinds_for(20);
                let lamp = b.fighters[who].kit.dazzled;
                let mut b = two(1.0, 14.0, who, kind);
                b.stuns(who, 3.0);
                (lamp, b.fighters[who].blind)
            };
            let (bare, green, warm) = (after(0), after(GREEN), after(THERMAL));
            assert!(green.0 > 1.4 * bare.0 && warm.0 < 0.2 * bare.0 && green.1 > bare.1 && warm.1 * 3 < bare.1, "{bare:?} {green:?} {warm:?}");
        }
    }

    #[test]
    fn the_battery_runs_and_a_sight_needs_a_helmet_with_room() {
        let mut b = two(1.0, 20.0, 1, GREEN);
        b.fighters[1].kit.gear.charge = 20;
        (0..19).for_each(|_| b.tubes_go_on());
        assert_eq!(b.fighters[1].kit.gear.before, Before::Night);
        b.tubes_go_on();
        assert!(b.fighters[1].kit.gear.before == Before::Nothing && !b.puts_before(1, Before::Night), "it is empty");
        // Another one that is not is worth taking, the same is not.
        assert_eq!(b.holds(1).wants(&Find::Wear(Item::new(NIGHT, GREEN))), Want::Take);
        let mut b = two(1.0, 20.0, 1, WHITE);
        assert_eq!(b.holds(1).wants(&Find::Wear(Item::new(NIGHT, GREEN))), Want::Leave);
        b.fighters[1].puts(LootKind::Helmet, None);
        b.tubes_go_on();
        assert!(b.fighters[1].kit.gear.before == Before::Nothing && !b.puts_before(1, Before::Night));
        for (level, hangs) in [(2, true), (3, false)] {
            let mut b = two(1.0, 20.0, 1, QUAD);
            b.fighters[1].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, level)));
            b.tubes_go_on();
            assert_eq!(b.fighters[1].kit.gear.before == Before::Night, hangs);
        }
        // What it falls with is what the next one finds in it.
        let mut b = two(1.0, 20.0, 1, WHITE);
        b.fighters[1].kit.gear.charge = lasts(WHITE) / 2;
        b.fall(1, super::super::DeathCause::Shot);
        assert!(b.lying.iter().any(|l| matches!(l.what, Find::Wear(w) if w.kind == WHITE && w.left == 50)));
    }

    #[test]
    fn the_weak_lamp_of_the_cheap_one_is_seen_through_an_intensifier_alone() {
        // In the open at night it is off; where it is on, it is given away.
        let mut b = two(1.0, 20.0, 1, DIGITAL);
        assert!(b.own_lamp(1).is_none());
        b.config.dark = 1.0;
        let l = Lamp { who: 1, at: b.fighters[1].eye(), way: heading(std::f32::consts::PI, 0.0) };
        assert!(shows(&l, b.player().eye()) && !shows(&Lamp { way: heading(0.0, 0.0), ..l }, b.player().eye()));
        let (mut b, k) = super::super::house_lamps::tests::in_a_lit_room(7003, 1.0, false);
        b.house_lamps.all[k].burns = false;
        b.fighters[1].alive = true;
        let (at, y) = (b.house_lamps.all[k].at, b.player().y);
        (0..2).for_each(|i| b.fighters[i].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, 2))));
        (b.fighters[1].x, b.fighters[1].y, b.fighters[1].z, b.fighters[1].yaw) = (at[0] + 3.0, y, at[2], -std::f32::consts::FRAC_PI_2);
        puts(&mut b, 1, DIGITAL);
        puts(&mut b, 0, GREEN);
        assert!(b.own_lamp(1).is_some() && b.sees(0, 1, 95.0), "it shines into the tube");
        let shining = bright(&b.frame());
        b.fighters[1].yaw += std::f32::consts::PI;
        assert!(!b.sees(0, 1, 95.0) && bright(&b.frame()) < shining, "{shining}");
    }

    #[test]
    fn every_player_has_the_light_of_his_own_weak_lamp_and_the_glare_of_the_others() {
        // Two players face each other in a shut room without light: the second looks through the cheap one, which needs its lamp.
        let seats = |first: u8| {
            let (mut b, k) = super::super::house_lamps::tests::in_a_lit_room(7003, 1.0, false);
            b.house_lamps.all[k].burns = false;
            b.seats_for(2);
            let (at, y) = (b.house_lamps.all[k].at, b.fighters[0].y);
            let f = &mut b.fighters[1];
            (f.alive, f.x, f.y, f.z, f.yaw, f.pitch) = (true, at[0] + 3.0, y, at[2], -std::f32::consts::FRAC_PI_2, 0.0);
            (0..2).for_each(|i| b.fighters[i].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, 2))));
            puts(&mut b, 1, DIGITAL);
            if first > 0 { puts(&mut b, 0, first); }
            b.sits(1);
            b
        };
        let mut b = seats(0);
        assert!(View::tube_light(&b).1.is_some_and(|(l, _)| l.who == 1));
        b.sits(0);
        assert!(View::tube_light(&b).1.is_none());
        let mut b = seats(DIGITAL);
        assert!(View::tube_light(&b).1.is_some_and(|(l, _)| l.who == 1));
        // The lamp of the first player shines into his picture, and no more when he turns away.
        let shining = bright(&b.frame());
        b.fighters[0].yaw += std::f32::consts::PI;
        let turned = bright(&b.frame());
        assert!(shining > turned, "{shining} {turned}");
    }

    #[test]
    fn rounds_stray_farther_and_no_scope_is_seen_through() {
        assert!(two(1.0, 20.0, 1, GREEN).blind_strays(1) > 1.3 && two(1.0, 20.0, 1, 0).blind_strays(1) == 1.0);
        let lens = |kind: u8| {
            let mut b = two(1.0, 20.0, 0, kind);
            b.fighters[0].takes_in_hand(super::super::kit::Piece { gun: 0, mag: 30, parts: Parts::default().with(super::super::kit::SIGHT, super::super::kit::FOUR) });
            (b.aiming, b.aims_for) = (true, 60);
            let f = b.frame();
            (0..40).filter(|k| f.pixel(440 + k, 240) == [22, 22, 24]).count()
        };
        assert!(lens(GREEN) == 40 && lens(0) < 40);
    }

    #[test]
    fn the_player_reads_its_sight_and_battery_and_takes_it_off_in_the_light() {
        for (kind, dark, before, key) in [(GREEN, 1.0, Before::Night, None), (THERMAL, 0.0, Before::Night, Some("i")), (WHITE, 1.0, Before::Nothing, Some("i")), (WHITE, 0.0, Before::Nothing, None), (FUSED, 0.0, Before::Night, Some("i"))] {
            let mut b = two(dark, 60.0, 0, kind);
            b.fighters[0].kit.gear.before = before;
            b.fighters[0].kit.gear.charge = lasts(kind) / 2;
            let f = b.frame();
            let says = wear::read(&f).expect("the plate is there");
            assert_eq!((says.has[NIGHT], says.before, says.power, says.light), (kind, before, 5, (before == Before::Night).then_some(if dark > 0.0 { wear::Light::Dark } else { wear::Light::Day })));
            let mut hands = super::super::own_kit::Hands::of(&b.config);
            hands.looks(&f, &read_signs(&f));
            assert_eq!(hands.eyes.key(hands.light, super::super::own_kit::DARK, 1000), key, "{kind} {dark} {before:?}");
        }
    }

    #[test]
    fn a_bot_puts_it_on_in_the_dark_and_off_in_the_light_and_leaves_its_lamp_off_meanwhile() {
        let mut b = two(1.0, 60.0, 1, WHITE);
        (b.fighters[1].kit.gear.before, b.step) = (Before::Nothing, 200);
        b.bot_minds_its_eyes(1);
        assert_eq!(b.fighters[1].kit.gear.before, Before::Night);
        b.fighters[1].kit.parts = Parts::default().with(RAIL, LAMP);
        b.fighters[1].mind.known = Some(super::super::bots::Known { who: 0, at: (200.0, 155.0), step: 200, seen: false });
        b.bot_uses_lamp(1);
        assert!(!b.fighters[1].kit.lamp_on);
        (b.config.dark, b.fighters[1].kit.change, b.fighters[1].mind.known, b.step) = (0.0, 0, None, 400);
        b.bot_minds_its_eyes(1);
        assert_eq!(b.fighters[1].kit.gear.before, Before::Nothing);
    }

    #[test]
    fn an_intensifier_comes_off_where_there_is_no_light_and_the_others_stay_on() {
        for (kind, stays) in [(GREEN, false), (QUAD, false), (DIGITAL, true), (THERMAL, true), (FUSED, true)] {
            let (mut b, k) = super::super::house_lamps::tests::in_a_lit_room(7003, 1.0, false);
            b.house_lamps.all[k].burns = false;
            let me = b.player().clone();
            b.fighters[0].alive = false;
            let f = &mut b.fighters[1];
            (f.alive, f.x, f.y, f.z, f.armed) = (true, me.x, me.y, me.z, true);
            for i in 0..2 {
                b.fighters[i].puts(LootKind::Helmet, Some(Kit::new(LootKind::Helmet, 2)));
                puts(&mut b, i, kind);
            }
            b.step = 500;
            b.bot_minds_its_eyes(1);
            if kind == DIGITAL {
                // Out in the open at night it shows less than bare eyes do.
                let mut b = two(1.0, 60.0, 1, DIGITAL);
                b.step = 500;
                b.bot_minds_its_eyes(1);
                assert_eq!(b.fighters[1].kit.gear.before, Before::Nothing);
            }
            assert_eq!(b.fighters[1].kit.gear.before == Before::Night, stays, "{kind}");
            // The player reads it off the cell on the sight, and does not put it on again at once.
            b.fighters[0].alive = true;
            let f = b.frame();
            let mut eyes = wear::Eyes::default();
            eyes.helmet = true;
            eyes.looks(&f);
            assert_eq!(eyes.key(20.0, 46.0, 1000).is_none(), stays, "{kind}: {:?}", eyes.said);
            if !stays {
                b.fighters[0].kit.gear.before = Before::Nothing;
                eyes.looks(&b.frame());
                assert!(eyes.key(20.0, 46.0, 1200).is_none() && eyes.key(20.0, 46.0, 3000).is_some());
            }
        }
    }

    #[test]
    fn beside_what_it_shows_all_is_black_and_the_key_puts_it_on() {
        let mut b = two(1.0, 20.0, 0, GREEN);
        let f = b.frame();
        assert!((100..400).step_by(20).all(|y| f.pixel(60, y)[1] < 10 && f.pixel(980, y)[1] < 10));
        let mid = f.pixel(512, 420);
        assert!(mid[1] > mid[0].saturating_add(15) && mid[1] > mid[2].saturating_add(15), "green: {mid:?}");
        b.fighters[1].alive = false;
        for before in [Before::Nothing, Before::Night] {
            b.act_unseen(&[StepInput::hold(&["i"], 1), StepInput::wait(40)]).unwrap();
            assert_eq!(b.player().kit.gear.before, before);
        }
    }
}
