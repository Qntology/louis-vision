//! The bands on the upper arms that tell a side, with `armbands`, and how a player reads them off his picture.
//!
//! Every side has a colour of its own from a set that stays apart also for who cannot tell red from green. A band is seven centimetres wide, with a strip in
//! its middle that throws light back; a patch of the same lies on the helmet behind and above and on the pack. Who plays for himself wears none.
//!
//! What a picture says of it: the colour, as long as there is light and a band is a point wide. Behind a tube that makes light stronger everything has one
//! colour: a band is lighter than cloth there, and that somebody wears one is to be seen and not which. In warmth it is a cooler strip, and says no more.
//! [`worn_by`] does not know then. How far it is right is measured (examples/battle_armbands.rs), and [`known_at`] is that table as a law in words, for bots
//! and for players who are told what is to be seen.

use super::world::Battle;
use crate::render::GameFrame;

/// What the sides wear, side 1 first.
pub const COLOURS: [[f32; 3]; 6] = [[246.0, 214.0, 24.0], [44.0, 158.0, 246.0], [244.0, 104.0, 20.0], [234.0, 30.0, 176.0], [34.0, 190.0, 92.0], [242.0, 242.0, 238.0]];

/// The colour of a side. None: it wears nothing.
pub fn colour(side: u8) -> Option<[f32; 3]> {
    (side > 0).then(|| COLOURS[(side as usize - 1) % COLOURS.len()])
}

/// Whether paint on somebody of this side is that of his band, in whatever light: for the painter, who knows whose every point is.
pub(super) fn looks_like(side: u8, c: [u8; 3]) -> bool {
    let Some(band) = colour(side) else { return false };
    let c = c.map(f32::from);
    let (most, has) = (c[0].max(c[1]).max(c[2]), band[0].max(band[1]).max(band[2]));
    most > 3.0 && (0..3).map(|k| (c[k] / most - band[k] / has).abs()).fold(0.0, f32::max) < 0.16
}

/// What the bands of somebody say of his side: none where it cannot be told; and 0 to 1, how sure that is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Read {
    pub side: Option<u8>,
    pub sure: f32,
}

/// How far about the place where an eye has him (his chest) his bands may be, in metres: to either side, up and down.
const ABOUT: [f32; 3] = [0.42, 0.36, 0.22];
/// The spot that is looked for: so wide and high, with cloth of another colour so far over and under it.
const SPOT: [f32; 2] = [0.09, 0.065];
const GAP: f32 = 0.055;
/// Distances at which he is looked for when nobody says how far he is, with a focal length of 512 points.
/// Through a stream nobody is asked about who stands farther than this.
pub const STREAMED_TO: f32 = 7.5;
const LADDER: [f32; 9] = [4.0, 5.5, 7.5, 10.0, 13.5, 18.0, 24.0, 32.0, 42.0];
/// The last of the colours is white, and a picture is full of white that is no band: shirts, walls, the sky between leaves. It is never named.
const NAMED: usize = COLOURS.len() - 1;
const BLUE: usize = 1;

/// How far the colours of a point lean to red against green and to yellow against blue, whatever its light.
fn leans(c: [f32; 3]) -> [f32; 2] {
    let mean = (c[0] + c[1] + c[2]) / 3.0 + 9.0;
    [(c[0] - c[1]) / mean, ((c[0] + c[1]) * 0.5 - c[2]) / mean]
}

/// What a picture leaves of colours: as an eye has them, or as the camera on a chest films them, drained by half and bluish in the dark. All of it is fitted
/// on pictures of our own island with seeds from 50000 on, and measured on others.
struct Film {
    least: f32,
    ramp: f32,
    full: [f32; 2],
    /// Dark cloth is blue on film: so a blue band has to be fuller and lighter than that.
    blue: [f32; 3],
    most: f32,
    /// From so sure on a side is named, and how likely the next colour may be beside the first.
    surely: f32,
    next: f32,
}

const SEEN: Film = Film { least: 0.42, ramp: 0.22, full: [0.66, 0.14], blue: [0.42, 0.66, 40.0], most: 0.085, surely: 0.50, next: 0.7 };
const FILMED: Film = Film { least: 0.20, ramp: 0.16, full: [0.34, 0.12], blue: [0.40, 0.50, 50.0], most: 0.07, surely: 0.62, next: 0.5 };

/// The colours of the sides as ways to lean, one long, and how far they do.
fn hues() -> [([f32; 2], f32); NAMED] {
    std::array::from_fn(|k| { let v = leans(COLOURS[k]); let much = v[0].hypot(v[1]); ([v[0] / much, v[1] / much], much) })
}

/// How much a point of this colour is that of each band.
fn fits(c: [f32; 3], hues: &[([f32; 2], f32); NAMED], film: &Film) -> [f32; NAMED] {
    let (most, least) = (c[0].max(c[1]).max(c[2]), c[0].min(c[1]).min(c[2]));
    let full = 1.0 - (least + 2.0) / (most + 8.0);
    let all = ((full - film.full[0]) / film.full[1]).clamp(0.0, 1.0) * ((most - 22.0) / 12.0).clamp(0.0, 1.0);
    if all <= 0.0 {
        return [0.0; NAMED];
    }
    let v = leans(c);
    std::array::from_fn(|k| {
        let (way, much) = hues[k];
        let (along, aside) = (v[0] * way[0] + v[1] * way[1], (v[0] * way[1] - v[1] * way[0]).abs());
        let fit = all * ((along / much - film.least) / film.ramp).clamp(0.0, 1.0) * ((0.30 * along + 0.04 - aside) / 0.06).clamp(0.0, 1.0);
        if k != BLUE { fit } else { fit * ((along / much - film.blue[0]) / 0.12).clamp(0.0, 1.0) * ((full - film.blue[1]) / 0.12).clamp(0.0, 1.0) * ((most - film.blue[2]) / 15.0).clamp(0.0, 1.0) }
    })
}

/// The fits of a piece of a picture, summed up from its upper left corner.
struct Sums {
    from: [i32; 2],
    size: [i32; 2],
    all: Vec<[f32; NAMED]>,
}

impl Sums {
    fn of(frame: &GameFrame, at: (f32, f32), metre: f32, film: &Film) -> Self {
        let low = |v: f32, most: u32| (v as i32).clamp(0, most as i32);
        // A little more than where bands may be: the cloth above and below is asked for as well.
        let (x0, x1) = (low(at.0 - (ABOUT[0] + 0.05) * metre, frame.width), low(at.0 + (ABOUT[0] + 0.15) * metre + 2.0, frame.width));
        let (y0, y1) = (low(at.1 - (ABOUT[1] + 0.20) * metre - 2.0, frame.height), low(at.1 + (ABOUT[2] + 0.25) * metre + 2.0, frame.height));
        let (w, h, hues) = ((x1 - x0).max(0), (y1 - y0).max(0), hues());
        let mut all = vec![[0.0f32; NAMED]; ((w + 1) * (h + 1)) as usize];
        for y in 0..h {
            let mut row = [0.0f32; NAMED];
            for x in 0..w {
                let f = fits(frame.pixel((x0 + x) as u32, (y0 + y) as u32).map(f32::from), &hues, film);
                let above = all[(y * (w + 1) + x + 1) as usize];
                (0..NAMED).for_each(|k| row[k] += f[k]);
                all[((y + 1) * (w + 1) + x + 1) as usize] = std::array::from_fn(|k| above[k] + row[k]);
            }
        }
        Sums { from: [x0, y0], size: [w, h], all }
    }

    /// The mean in a box; what lies outside is none.
    fn mean(&self, x: i32, y: i32, w: i32, h: i32) -> [f32; NAMED] {
        let clip = |v: i32, k: usize| (v - self.from[k]).clamp(0, self.size[k]);
        let (a, b, c, d) = (clip(x, 0), clip(x + w, 0), clip(y, 1), clip(y + h, 1));
        let get = |x: i32, y: i32| self.all[(y * (self.size[0] + 1) + x) as usize];
        let (p, q, r, s) = (get(b, d), get(b, c), get(a, d), get(a, c));
        std::array::from_fn(|k| (p[k] - q[k] - r[k] + s[k]) / (w * h) as f32)
    }

    /// How much there is of the band of each side if a metre is so many points.
    fn scores(&self, at: (f32, f32), metre: f32, film: &Film) -> [f32; NAMED] {
        let points = |m: f32| (m * metre).round().max(1.0) as i32;
        let (w, h, gap) = (points(SPOT[0]), points(SPOT[1]), points(GAP));
        let each = ((metre / 50.0) as i32).max(1) as usize;
        let mut best = [0.0f32; NAMED];
        for y in ((at.1 - ABOUT[1] * metre) as i32..=(at.1 + ABOUT[2] * metre) as i32 - h).step_by(each) {
            for x in ((at.0 - ABOUT[0] * metre) as i32..=(at.0 + ABOUT[0] * metre) as i32 - w).step_by(each) {
                let own = self.mean(x, y, w, h);
                if (0..NAMED).all(|k| own[k] <= best[k]) {
                    continue;
                }
                // A band ends above and below: a shirt and the grass behind him do not.
                let (over, under) = (self.mean(x, y - h - gap, w, h), self.mean(x, y + h + gap, w, h));
                (0..NAMED).for_each(|k| best[k] = best[k].max(own[k] - over[k].max(under[k])));
            }
        }
        let (wide, high) = (2.0 * ABOUT[0], ABOUT[1] + ABOUT[2]);
        let much = self.mean((at.0 - ABOUT[0] * metre) as i32, (at.1 - ABOUT[1] * metre) as i32, (wide * metre) as i32 + 1, (high * metre) as i32 + 1);
        std::array::from_fn(|k| best[k] * ((film.most - much[k] * wide * high) / 0.02).clamp(0.0, 1.0))
    }
}

/// `stream`: the picture came through one. It keeps the colour of four points together and rounds it, so that from ten metres on bands were named wrongly more
/// often than rightly: there only what is plain counts, and nobody farther than [`STREAMED_TO`] is asked about.
fn says(scores: [f32; NAMED], film: &Film, stream: bool) -> Read {
    let (surely, rival) = if stream { (0.85, 0.35) } else { (film.surely, film.next) };
    let best = (0..NAMED).max_by(|a, b| scores[*a].total_cmp(&scores[*b])).unwrap_or(0);
    let next = (0..NAMED).filter(|k| *k != best).map(|k| scores[k]).fold(0.0, f32::max);
    Read { side: (scores[best] >= surely && next < rival * scores[best]).then_some(best as u8 + 1), sure: scores[best] }
}

/// A camera on a chest writes on its picture how it hangs, and that stays when it is made straight.
fn film_of(frame: &GameFrame) -> &'static Film {
    if super::bodycam_eyes::level_on(frame).is_some() { &FILMED } else { &SEEN }
}

/// The side whose band somebody wears who stands at this place of the picture (where one would aim at him), a metre being `metre` points there.
pub fn worn_by(frame: &GameFrame, at: (f32, f32), metre: f32, stream: bool) -> Read {
    if stream && metre < 512.0 / STREAMED_TO {
        return Read::default();
    }
    let film = film_of(frame);
    let all: Vec<[f32; NAMED]> = [0.8, 1.0, 1.25].map(|k| Sums::of(frame, at, metre * k, film).scores(at, metre * k, film)).to_vec();
    says(std::array::from_fn(|k| all.iter().map(|s| s[k]).fold(0.0, f32::max)), film, stream)
}

/// The same where nobody says how far he is: it is tried as if he stood at one distance after the other.
pub fn worn_by_somebody(frame: &GameFrame, at: (f32, f32), focal: f32, stream: bool) -> Read {
    let film = film_of(frame);
    let sums = Sums::of(frame, at, focal / LADDER[0], film);
    let all: Vec<[f32; NAMED]> = LADDER.iter().filter(|far| !stream || **far <= STREAMED_TO).map(|far| sums.scores(at, focal / far, film)).collect();
    says(std::array::from_fn(|k| all.iter().map(|s| s[k]).fold(0.0, f32::max)), film, stream)
}

/// So many times as long it takes to know somebody for a foe whose band cannot be told. Assumed.
pub(super) const UNSURE: f32 = 1.5;

/// The law in words: how far off a band tells its side, by how light it is on him (0 to 1, lamps on guns counted), and through what one looks. Read off the
/// table of examples/battle_armbands.rs: to 30 m the bare eye is told more than half of the coloured ones in every light that lets him be seen, and through the
/// camera on a chest to 20 m. This law never names a wrong side; the reader of pictures does, for up to 5 of 60 there, and for up to 3 of 10 who wear no band at all.
/// Through a tube no colour is left.
pub fn known_at(light: f32, chest: bool, tube: bool) -> f32 {
    let reach = if tube { 0.0 } else if chest { 20.0 } else { 30.0 };
    reach * (light / 0.10).clamp(0.0, 1.0).sqrt()
}

impl Battle {
    /// Whether fighter `i` can tell the side of `j` by his band just now. White says nothing: see [`worn_by`].
    pub(super) fn tells_the_side(&self, i: usize, j: usize) -> bool {
        let (me, him) = (&self.fighters[i], &self.fighters[j]);
        let (far, side) = ((me.x - him.x).hypot(me.z - him.z), self.band_of(j));
        side > 0 && (side as usize - 1) % COLOURS.len() < NAMED && far < known_at(self.light_for(i, j), self.config.body_camera && self.is_a_player(i), me.looks_through().is_some()) && !(self.config.streamed && self.is_a_player(i) && far > STREAMED_TO)
    }
}

#[cfg(test)]
mod tests {
    use super::super::bodycam::tests::{plain, shows};
    use super::*;

    /// Somebody of this side on a plain, as the player sees him from so far.
    fn sees(side: u8, far: f32, dark: f32) -> Read {
        let mut b = plain(dark);
        (b.config.body_camera, b.config.detailed, b.config.armbands) = (false, true, true);
        shows(&mut b, far, 0.12);
        b.fighters[1].side = side;
        let at = super::super::senses::people_shown(&b).first().map(|s| (s.x, s.y)).expect("he is to be seen");
        worn_by_somebody(&b.clear_frame(), at, b.focal(), false)
    }

    #[test]
    fn by_day_bands_are_read_and_none_is_taken_for_another() {
        // He wears a yellow shirt: a band of that colour is lost on it, and the shirt alone is no band.
        let mut read = 0;
        for far in [6.0, 12.0, 20.0] {
            for side in 1..=NAMED as u8 {
                let r = sees(side, far, 0.0);
                assert!(r.side.is_none_or(|s| s == side), "side {side} at {far} m: {r:?}");
                read += u32::from(r.side.is_some());
            }
        }
        assert!(read >= 9, "{read} of 15");
    }

    #[test]
    fn at_night_a_band_is_read_rightly_or_not_at_all() {
        (1..=3).for_each(|side| assert!(sees(side, 15.0, 1.0).side.is_none_or(|s| s == side)));
    }

    #[test]
    fn who_plays_for_himself_wears_nothing_and_sides_have_each_their_own() {
        assert!(colour(0).is_none());
        for (a, b) in (1..=6u8).flat_map(|a| (1..a).map(move |b| (a, b))) {
            let (a, b) = (colour(a).unwrap(), colour(b).unwrap());
            assert!((0..3).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max) > 60.0);
        }
    }

    #[test]
    fn the_law_says_less_by_night_and_nothing_through_a_tube() {
        assert!(known_at(1.0, false, false) > known_at(0.02, false, false) && known_at(1.0, true, false) < 25.0 && known_at(1.0, false, true) == 0.0);
        let mut b = plain(0.0);
        b.config.armbands = true;
        shows(&mut b, 8.0, 0.0);
        assert!(!b.tells_the_side(0, 1));
        b.fighters[1].side = 2;
        assert!(b.tells_the_side(0, 1));
    }
}
