//! Walls, doors, floors and roofs as they are with `detailed`: what years of sun and rain do to them, and what people hang, paint and leave there. All of
//! it lies flat on what stands there anyway, so nothing here can be walked through, hidden behind or shot at that is not a wall, and nothing says more of a
//! house than the plain picture does. Signs carry words of no language. Everything is drawn from the dice of the house, so a house always looks the same.
//!
//! A part of houses.rs, whose helpers it uses: `band` and `lines` are how much of a point something covers, so far off all of it melts into its mean.

use super::super::fine_ground::{self, Made as Lying};
use super::super::fine_leaves::IVY;
use super::super::plants::{tile, FINE_ONES};
use super::super::soils::{cloth, Feel, Point, Soil};
use super::*;

/// The paper of houses.rs in bytes, and each of its copies: every point of a wall asks for it some ten times, and in a quarter of the room it stays near at hand.
fn small_paper() -> &'static [Vec<u8>] {
    static PAPER: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    PAPER.get_or_init(|| paper().iter().map(|sheet| sheet.iter().map(|v| (v * 255.0 + 0.5) as u8).collect()).collect())
}

/// As `cloud` in houses.rs.
#[inline]
fn cloud(u: f32, v: f32, px: f32) -> f32 {
    let paper = small_paper();
    let (mut level, mut wide) = (0, px * SIDE as f32 * 0.8);
    while wide > 1.0 && level + 1 < paper.len() {
        wide *= 0.5;
        level += 1;
    }
    let side = SIDE >> level;
    let (x, y) = (u * side as f32, v * side as f32);
    let (i, j) = (floor(x), floor(y));
    let (fx, fy) = (x - i as f32, y - j as f32);
    let mask = side as i32 - 1;
    let (i0, i1, j0, j1) = ((i & mask) as usize, ((i + 1) & mask) as usize, (j & mask) as usize * side, ((j + 1) & mask) as usize * side);
    let at = |k: usize| f32::from(paper[level][k]);
    let (a, b) = (at(j0 + i0) + (at(j0 + i1) - at(j0 + i0)) * fx, at(j1 + i0) + (at(j1 + i1) - at(j1 + i0)) * fx);
    (a + (b - a) * fy) / 255.0
}

/// As `two` in houses.rs.
#[inline]
fn two(u: f32, v: f32, px: f32, a: f32, b: f32) -> f32 {
    let other = cloud((0.87 * u + 0.49 * v) / b + 0.37, (0.87 * v - 0.49 * u) / b, px / b);
    0.5 + (cloud(u / a, v / a, px / a) + other - 1.0) * 0.72
}

/// Farther than this a wall has none of what is glued, nailed or grown on it.
const DECALS_M: f32 = 42.0;

/// The widest clouds of a floor or a ceiling where they were last asked for: who goes along a line of the picture finds them nearly the same a little farther.
pub(in super::super) struct Lately(std::cell::Cell<([f32; 2], [f32; 4])>);

impl Lately {
    pub(in super::super) fn new() -> Self {
        Lately(std::cell::Cell::new(([f32::NEG_INFINITY; 2], [0.0; 4])))
    }

    fn of(&self, x: f32, z: f32, make: impl FnOnce() -> [f32; 4]) -> [f32; 4] {
        let (at, was) = self.0.get();
        if (x - at[0]).abs().max((z - at[1]).abs()) < 0.04 {
            return was;
        }
        let now = make();
        self.0.set(([x, z], now));
        now
    }
}

/// What the dice of a house say hangs on one side of it, asked once for a whole line of the picture.
pub(super) struct Hung {
    cracked: [Option<f32>; 2],
    /// Where it was mended, its middle and its half sides.
    mended: Option<[f32; 4]>,
    posters: bool,
    sign: bool,
    ivy: bool,
}

/// The stuff of a wall at a place: `u` along its grain and `v` across it.
fn stuff(soil: Soil, u: f32, v: f32, pu: f32, pv: f32) -> Feel {
    let (across, along) = (pu.min(pv), pu.max(pv));
    // So far off nothing of it is left but its mean.
    if across > 0.06 {
        return cloth(soil).mean;
    }
    cloth(soil).feel(u, v, Point { across, along, way: if pu > pv { [1.0, 0.0] } else { [0.0, 1.0] } })
}

/// The sun that comes in by a window and lights the dust in the air of the room one stands in.
pub(in super::super) struct Beam {
    /// The wall it comes through: along which axis that looks out, where it is, and the window in it along the wall and above the sea.
    axis: usize,
    at: f32,
    window: [f32; 4],
    /// How far up the wall and along it a place in the beam lies from where its light came through, for every metre from the wall.
    slides: [f32; 2],
    /// The inside of the house on both axes, which way is out, and how strong it is.
    room: [[f32; 2]; 2],
    out: f32,
    light: f32,
}

impl Homes {
    pub(in super::super) fn beams(&self, house: usize, storey: usize, sun: [f32; 3], sunny: &dyn Fn([f32; 3]) -> f32) -> Vec<Beam> {
        let d = &self.designs[house];
        let base = d.floor + storey as f32 * STOREY;
        let of = |side: usize| {
            let g = d.gaps[storey.min(2)][side].filter(|g| !g.door && !d.within)?;
            let (axis, out) = ([1, 0, 1, 0][side], if side < 2 { 1.0 } else { -1.0 });
            let falls = sun[axis * 2] * out;
            if falls < 0.08 {
                return None;
            }
            let (at, along) = (if out > 0.0 { d.hi[axis] } else { d.lo[axis] }, 1 - axis);
            let mut before = [0.0, base + (g.low + g.high) / 2.0, 0.0];
            (before[axis * 2], before[along * 2]) = (at + out * 0.5, d.lo[along] + (g.a + g.b) / 2.0);
            let light = sunny(before);
            (light > 0.1).then(|| Beam { axis, at, window: [d.lo[along] + g.a, d.lo[along] + g.b, base + g.low, base + g.high], slides: [sun[1] / falls, sun[along * 2] / falls], room: [[d.lo[0], d.hi[0]], [d.lo[1], d.hi[1]]], out, light })
        };
        (0..4).filter_map(of).collect()
    }
}

impl Beam {
    /// How many metres of a look from `o` lie in it, and how thick the dust is there. `d`: its way, one long over the ground.
    pub(in super::super) fn crossed(&self, o: [f32; 3], d: [f32; 3]) -> f32 {
        let (k, l) = (self.axis * 2, 2 - self.axis * 2);
        let (mut near, mut far) = (0.05f32, 30.0f32);
        let mut within = |from: f32, way: f32, lo: f32, hi: f32| {
            let way = if way.abs() < 1e-6 { 1e-6 } else { way };
            let (a, b) = ((lo - from) / way, (hi - from) / way);
            (near, far) = (near.max(a.min(b)), far.min(a.max(b)));
        };
        within(o[0], d[0], self.room[0][0], self.room[0][1]);
        within(o[2], d[2], self.room[1][0], self.room[1][1]);
        // Where the light of a place came through the wall goes evenly along the look.
        let (deep, deeper) = ((self.at - o[k]) * self.out, -d[k] * self.out);
        within(o[l] + self.slides[1] * deep, d[l] + self.slides[1] * deeper, self.window[0], self.window[1]);
        within(o[1] + self.slides[0] * deep, d[1] + self.slides[0] * deeper, self.window[2], self.window[3]);
        if far <= near {
            return 0.0;
        }
        let mid = (near + far) / 2.0;
        let (s, v) = (o[l] + d[l] * mid + self.slides[1] * (deep + deeper * mid), o[1] + d[1] * mid + self.slides[0] * (deep + deeper * mid));
        (far - near) * (1.0 + d[1] * d[1]).sqrt() * self.light * (0.55 + 0.9 * cloud(s / 0.7, v / 0.7, 0.01))
    }
}

/// How much lighter a place is for how it leans along the wall and up it: by the sun if that shines on this side, else by the sky, which is above.
fn relief(at: &Spot, lean: [f32; 2]) -> f32 {
    match at.sun {
        Some(sun) => (1.0 - 0.8 * (lean[0] * sun[0].clamp(-2.0, 2.0) + lean[1] * sun[1].clamp(-2.0, 2.0))).clamp(0.5, 1.5),
        None => (1.0 - 0.32 * lean[1] + 0.12 * lean[0]).clamp(0.7, 1.3),
    }
}

/// About the same as `v` to the power of `by`, for numbers near 1: a real power is asked for too often here.
#[inline]
fn bent(v: f32, by: f32) -> f32 {
    (v * (1.0 + (by - 1.0) * (v - 1.0))).max(0.0)
}

/// Five points wide and seven high, the first row in the highest bits.
const LETTERS: [(char, u64); 15] = [
    ('A', 0b01110_10001_10001_11111_10001_10001_10001), ('E', 0b11111_10000_10000_11110_10000_10000_11111), ('I', 0b01110_00100_00100_00100_00100_00100_01110),
    ('O', 0b01110_10001_10001_10001_10001_10001_01110), ('U', 0b10001_10001_10001_10001_10001_10001_01110), ('K', 0b10001_10010_10100_11000_10100_10010_10001),
    ('L', 0b10000_10000_10000_10000_10000_10000_11111), ('M', 0b10001_11011_10101_10101_10001_10001_10001), ('N', 0b10001_11001_10101_10011_10001_10001_10001),
    ('R', 0b11110_10001_10001_11110_10100_10010_10001), ('S', 0b01111_10000_10000_01110_00001_00001_11110), ('T', 0b11111_00100_00100_00100_00100_00100_00100),
    ('B', 0b11110_10001_10001_11110_10001_10001_11110), ('V', 0b10001_10001_10001_10001_10001_01010_00100), ('D', 0b11110_10001_10001_10001_10001_10001_11110),
];

/// Ink of a made-up word of `many` letters that fills a field one wide and one high, at `u` from its left and `v` from its top. `p`: how much of the field a
/// point is wide.
fn word(seed: u64, many: i32, u: f32, v: f32, p: f32) -> f32 {
    if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
        return 0.0;
    }
    let x = u * many as f32;
    let k = floor(x);
    // A consonant and a vowel in turn, so that one could say it.
    let n = (hash2(seed, k, 5) % if k & 1 == 0 { 10 } else { 5 }) as usize;
    let bits = LETTERS[if k & 1 == 0 { 5 + n } else { n }].1;
    let (i, j) = (floor((x - k as f32) * 6.0), floor(v * 7.0));
    let there = if i < 5 { (bits >> (34 - (j * 5 + i)) & 1) as f32 } else { 0.0 };
    let sharp = ((1.0 / (many as f32 * 6.0) / p - 0.5) * 1.4).clamp(0.0, 1.0);
    0.38 + (there - 0.38) * sharp
}

impl Design {
    pub(super) fn hung(&self, side: usize, storey: usize, long: f32, s: f32) -> Hung {
        let gap = self.gap_near(storey, side, s);
        let clear = |s: f32, half: f32| self.clear_of_gaps(storey, side, s, half, 1.1) && s - half > 0.5 && s + half < long - 0.5;
        let die = |k: i32| self.die(side, k);
        let mended = (self.made == Made::Plaster && die(1) < 0.5).then(|| [0.9 + die(2) * (long - 1.8), 0.4 + 1.7 * die(3), 0.3 + 0.5 * die(4), 0.16 + 0.34 * die(5)]).filter(|m| clear(m[0], m[2]) && (s - m[0]).abs() < m[2] * 1.2);
        let stone = gap.is_some() && matches!(self.made, Made::Plaster | Made::Blocks);
        Hung {
            cracked: [0, 1].map(|k| (stone && die(10 + k) < 0.3 + 0.5 * self.worn).then(|| die(12 + k))),
            mended,
            posters: storey == 0 && self.made != Made::Metal && die(20) < 0.45,
            sign: storey == 0 && die(30) < 0.5 && !self.within,
            ivy: !self.within && self.made != Made::Metal && die(50) < 0.26,
        }
    }

    fn die(&self, side: usize, k: i32) -> f32 {
        dice01(self.seed, side as i32 + 11, 400 + k)
    }

    /// How light plaster or stone is at a place of something small that is otherwise of one colour.
    pub(super) fn worn_plaster(&self, u: f32, v: f32, pu: f32, pv: f32) -> f32 {
        let f = stuff(Soil::Concrete, u, v, pu, pv);
        (0.84 + 0.2 * two(u, v, pu.max(pv), 1.3, 3.1)) * f.tone * (1.0 - 0.25 * f.lean[1]).clamp(0.8, 1.2)
    }

    /// The wall as it is made. As `bare` in houses.rs, of which the colours are.
    pub(super) fn fine_bare(&self, side: usize, at: &Spot) -> C {
        let p = at.ps.max(at.pv);
        let (s, u, v) = (at.s + side as f32 * 17.3, at.s + side as f32 * 17.3 + self.shift[0], at.up + self.shift[1]);
        let [broad, mid, worked, flakes, falls, _] = at.slowly(|up| { let v = up + self.shift[1]; [two(u, v, p, 6.1, 13.7), two(u, v, p, 1.9, 4.3), two(u + 31.0, v, p, 5.3, 12.1), two(u, v + 17.0, p, 3.3, 8.1), two(u, v, p, 4.3, 11.7), 0.0] });
        let fine = if matches!(self.made, Made::Timber(_)) { 0.5 } else { cloud(u / 0.6, v / 0.6, p / 0.6) };
        match self.made {
            Made::Plaster => {
                let f = stuff(Soil::Plaster, u, v, at.ps, at.pv);
                // Sun has bleached it above, and damp has darkened it below.
                let high = (at.g / 3.0).clamp(0.0, 1.0);
                let c = mix(self.wall, mix(self.wall, [206.0, 198.0, 180.0], 0.5), (0.2 + 0.5 * mid) * high * 0.7);
                let c = mix(c, mix(self.wall, [116.0, 108.0, 92.0], 0.55), rise(0.52, 0.86, broad * 0.6 + 0.4 * mid) * (0.35 + 0.35 * self.worn));
                // Cracks run where the wall has worked, and not everywhere alike.
                let worked = rise(0.5, 0.72, worked + 0.1 * self.worn);
                let tone = |by: f32| if f.tone < 0.93 { 1.0 - (1.0 - f.tone) * (0.25 + 0.75 * worked) * by } else { f.tone };
                let light = relief(at, f.lean.map(|l| l * (0.45 + 0.35 * worked))) * tone(1.2) * (0.90 + 0.14 * broad + 0.06 * fine);
                // The last coat of paint has come off in flakes and shows the one below.
                let from = 0.92 - 0.12 * self.worn;
                // Few and large places: low on the wall and at its corners, and hardly any in the middle.
                let long = if side % 2 == 0 { self.hi[0] - self.lo[0] } else { self.hi[1] - self.lo[1] };
                let corner = (1.0 - at.s.min(long - at.s) / 1.6).clamp(0.0, 1.0);
                let n = cloud(u / 2.9 + 0.31, v / 2.3, p / 2.3) * 0.62 + 0.30 * (1.0 - at.g / 1.5).clamp(0.0, 1.0) + 0.16 * corner + 0.10 * (flakes - 0.5);
                let n = if p > 0.06 { n + 0.15 } else if n + 0.30 < from - 0.01 { n } else { n + 0.30 * (0.35 + 0.3 * cloud(u / 0.27, v / 0.27, p / 0.27)) };
                let off = rise(from, from + 0.018 + p, n);
                let c = mix(c, times([190.0, 181.0, 164.0], 0.92 + 0.16 * fine), off * 0.8);
                // The edge of what is left stands over it: light on one side and dark on the other.
                let c = times(c, 1.0 - 0.16 * rise(from - 0.004, from + 0.012, n) * rise(from + 0.05 + p, from + 0.016, n) * seen(0.02, p));
                let c = times(c, light);
                // Bricks, where all of it has fallen: as in the plain picture, with the thickness of the plaster about them.
                let fell = |u: f32, v: f32, g: f32| falls + 0.035 * (cloud(u / 0.37, v / 0.37, p / 0.37) - 0.5) + 0.015 * (cloud(u / 0.11, v / 0.11, p / 0.11) - 0.5) + 0.16 * (1.0 - g / 1.2).clamp(0.0, 1.0) + 0.10 * corner + 0.07 * (at.v / HIGH - 0.75).max(0.0) * 4.0;
                let from = 1.0 - 0.14 * self.worn;
                if falls < from - 0.045 - 0.31 {
                    return c;
                }
                let here = fell(u, v, at.g);
                let coat = rise(from - 0.045, from - 0.035 + p * 0.3, here);
                if coat <= 0.0 {
                    return c;
                }
                // First a rough grey coat, and in most places behind that the wall itself.
                let under = times([158.0, 149.0, 134.0], relief(at, f.lean.map(|l| l * 1.6)) * (0.86 + 0.24 * fine));
                let c = mix(c, under, coat);
                let hole = if self.bricks { rise(from, from + 0.012 + p * 0.3, here) } else { 0.0 };
                let way = at.sun.map_or([0.0, 0.012], |s| [0.012 * s[0].clamp(-1.5, 1.5), 0.012 * s[1].clamp(-1.5, 1.5)]);
                let lip = (rise(from - 0.045, from - 0.03, here) - rise(from - 0.045, from - 0.03, fell(u + way[0], v + way[1], at.g + way[1]))).max(0.0);
                let b = fine_bricks(self.seed, s, at.up, at);
                times(mix(c, b, hole), 1.0 - 0.38 * lip - 0.16 * 4.0 * hole * (1.0 - hole))
            }
            Made::Blocks => {
                let f = stuff(Soil::Concrete, u, v, at.ps, at.pv);
                let (row, near) = (floor(at.up / 0.2), seen(0.2, p));
                let x = s + 0.2 * (row & 1) as f32;
                let one = dice01(self.seed ^ 3, floor(x / 0.4), row);
                // Corners are knocked off, and mortar has run out of the joints.
                let (a, b) = ((x / 0.4 - floor(x / 0.4) as f32 - 0.5).abs() * 0.4, (at.up / 0.2 - row as f32 - 0.5).abs() * 0.2);
                let corner = rise(0.285, 0.30, a + b + 0.03 * (fine - 0.5)) * f32::from(one > 0.72) * near;
                let c = stones(self.seed, self.wall, s, at.up, at.ps, at.pv);
                let c = mix(c, times([172.0, 166.0, 152.0], 0.8 + 0.4 * fine), rise(0.62, 0.72, cloud(u / 0.5, v / 0.09, p / 0.2)) * lines(at.up + 0.02, 0.2, 0.05, at.pv) * 0.8 * near);
                let c = mix(c, [120.0, 112.0, 98.0], corner * 0.7);
                times(c, (0.84 + 0.26 * broad) * (1.0 - 0.22 * f32::from(one < 0.14) * near) * bent(f.tone, 1.5) * relief(at, f.lean.map(|l| l * 1.3)) * (1.0 - 0.3 * corner))
            }
            Made::Timber(upright) => {
                let (x, y, px, py, wide) = if upright { (s, at.up, at.ps, at.pv, 0.19) } else { (at.up, s, at.pv, at.ps, 0.17) };
                let (c, lean) = plank(self.seed, self.wall, self.worn, x, y, px, py, wide, !upright);
                times(c, (0.84 + 0.26 * broad) * relief(at, if upright { [lean[1], lean[0]] } else { lean }))
            }
            Made::Metal => {
                let c = if self.within { super::sheets_within(self.seed, self.wall, s, at.up, at.ps, at.pv) } else { sheets(self.seed, self.wall, s, at.up, at.ps, at.pv, 0.2 + 0.6 * self.worn) };
                // Screws along the beams behind it, and under each the rust that the rain has washed down.
                let (i, j) = (floor(s / 0.44), floor(at.up / 1.2));
                let (ds, dv) = (s - (i as f32 + 0.5) * 0.44, at.up - (j as f32 + 0.5) * 1.2);
                let near = seen(0.05, p);
                let head = rise(0.014 + p, 0.008, ds.hypot(dv)) * near;
                let run = if dv < 0.0 { rise(0.02, 0.0, ds.abs() - 0.01 * cloud(0.3, v / 0.3, 0.01)) * (1.0 + dv / (0.15 + 0.5 * dice01(self.seed, i, j))).max(0.0) * near } else { 0.0 };
                let dent = (cloud(u / 0.8, v / 0.8, p / 0.8) - cloud((u + 0.05) / 0.8, (v + 0.05) / 0.8, p / 0.8)) * 1.6;
                // Within no rain washes it down.
                let c = mix(c, times(RUST, 0.9 + 0.3 * fine), run * if self.within { 0.12 } else { 0.6 });
                times(mix(c, [92.0, 84.0, 76.0], head * 0.8), (0.88 + 0.2 * broad) * (1.0 + dent).clamp(0.7, 1.3) * (0.96 + 0.08 * fine))
            }
        }
    }

    /// What hangs, grows and sticks on the outer side of a wall. `it` is what the plain picture shows there.
    pub(super) fn fine_outside(&self, it: &mut Drawn, side: usize, storey: usize, long: f32, at: &Spot, near: f32, hung: &Hung) {
        let (ps, pv, p) = (at.ps, at.pv, at.ps.max(at.pv));
        let gap = self.gap_near(storey, side, at.s);
        let (u, w) = (at.s + self.shift[0] + side as f32 * 9.7, at.up + self.shift[1]);
        let clear = |s: f32, half: f32| self.clear_of_gaps(storey, side, s, half, 1.1) && s - half > 0.5 && s + half < long - 0.5;
        // They fade out, or a poster would come and go at once.
        if near > DECALS_M {
            return;
        }
        let before = (it.c, it.open, it.sky);
        let fades = rise(DECALS_M * 0.75, DECALS_M, near);
        // Beams, posts and the foot are cast of something, too.
        let cast = (storey == 0 && at.v > HIGH && self.made != Made::Metal) || self.corners && at.s.min(long - at.s) < 0.32 || storey == 0 && self.foot.is_some() && at.g < 0.55;
        if cast {
            let f = stuff(Soil::Concrete, u, w, ps, pv);
            it.c = times(it.c, f.tone * relief(at, f.lean));
        }
        // From the corners of a door or a window the wall has cracked.
        if let Some(g) = gap.filter(|g| at.v > g.high && at.v < g.high + 0.9) {
            for (k, (from, way)) in [(g.b, 1.0f32), (g.a, -1.0)].into_iter().enumerate() {
                let up = at.v - g.high;
                if let Some(slants) = hung.cracked[k] {
                    let line = from + way * (0.06 + up * (0.3 + 0.5 * slants)) + 0.16 * (cloud(0.37 + k as f32, up / 1.1, pv) - 0.5) + 0.03 * (cloud(0.7, up / 0.17, pv / 0.17) - 0.5);
                    let wide = 0.005 * (1.0 - up / 0.9) + 0.0015;
                    it.c = times(it.c, 1.0 - 0.6 * band(at.s, line - wide, line + wide, ps));
                }
            }
        }
        // Somebody has mended it with another mortar.
        if let Some([s0, v0, a, b]) = hung.mended {
            if (at.v - v0).abs() < b * 1.2 {
                let torn = 0.10 * (cloud(u / 0.5, w / 0.5, p / 0.5) - 0.5);
                let (x, y) = ((at.s - s0).abs() / a + torn, (at.v - v0).abs() / b + torn);
                let on = rise(1.0, 0.94 - p, x.max(y));
                let strokes = cloud(u / 0.8, w / 0.12, p / 0.12);
                it.c = mix(it.c, times([168.0, 162.0, 150.0], 0.8 + 0.34 * strokes), on * 0.85);
                it.c = times(it.c, 1.0 - 0.16 * 4.0 * on * (1.0 - on));
            }
        }
        if hung.posters && at.v > 0.7 && at.v < 2.1 {
            self.posters(it, side, long, at, &clear);
        }
        if let (Some(g), true) = (gap.filter(|g| g.door && at.v > 2.2 && at.v < 2.75), hung.sign) {
            // A board over the door with a word on it.
            let (mid, half) = ((g.a + g.b) / 2.0, ((g.b - g.a) / 2.0 + 0.25).clamp(0.65, 1.15));
            let high = 2.2 + 0.14;
            let board = at.stands([mid - half, mid + half, high, high + 0.27], 0.05);
            if board.front + board.side + board.shade > 0.0 {
                let (ground, ink) = [([214.0, 205.0, 178.0], [150.0, 52.0, 40.0]), ([44.0, 78.0, 96.0], [222.0, 214.0, 190.0]), ([150.0, 58.0, 44.0], [226.0, 210.0, 166.0]), ([198.0, 170.0, 86.0], [52.0, 46.0, 40.0])][(self.seed >> 29) as usize % 4];
                let many = 5 + (self.seed >> 33) as i32 % 3;
                let (x, y) = ((board.s - mid + half) / (2.0 * half), (high + 0.27 - board.v) / 0.27);
                let letter = word(self.seed, many, (x - 0.08) / 0.84, (y - 0.2) / 0.6, ps / (1.7 * half));
                let old = cloud(board.s / 0.5, board.v / 0.3, p / 0.3) * 0.6 + 0.4 * cloud(board.s / 0.13, board.v / 0.13, p / 0.13);
                let off = rise(0.66, 0.72, old + 0.12 * self.worn);
                let c = mix(mix(ground, ink, letter * 0.9), [150.0, 130.0, 104.0], off);
                let rim = band(x, 0.015, 0.985, ps / (2.0 * half)) * band(y, 0.06, 0.94, pv / 0.27);
                it.put(&board, times(c, (0.8 + 0.3 * old) * (0.72 + 0.28 * rim)), times(ground, 0.6));
            }
        }
        // Under the cooler and beside the pipe water has run for years.
        if self.pipe && side == (self.seed >> 9) as usize % 4 && at.s < 1.1 {
            let green = rise(0.42, 0.7, cloud(u / 0.4, w / 3.0, (ps / 0.4).max(pv / 3.0)) + 0.3 * (1.0 - at.g / 2.5).clamp(0.0, 1.0)) * (1.0 - (at.s - 0.55).abs() / 0.5).max(0.0);
            it.c = mix(it.c, [82.0, 90.0, 62.0], green * 0.7);
        }
        // Moss and black damp at its foot, highest where the ground is always wet.
        if storey == 0 && at.g < 1.3 && self.made != Made::Metal {
            let reach = 0.12 + 1.1 * cloud(u / 2.9, 0.14, ps / 2.9).powi(2);
            let n = cloud(u / 0.43, w / 0.43, p / 0.43) * 0.6 + 0.4 * cloud(u / 0.11, w / 0.11, p / 0.11);
            let damp = rise(0.50, 0.78, n + 0.34 * (1.0 - at.g / reach).clamp(-1.0, 1.0));
            it.c = mix(it.c, times(if n > 0.55 { [88.0, 98.0, 58.0] } else { [84.0, 80.0, 68.0] }, 0.8 + 0.4 * n), damp * (1.0 - at.g / 1.3) * 0.62);
            // And weeds before it.
            self.weeds(it, side, at);
        }
        if hung.ivy {
            self.ivy(it, side, long, at, gap, storey);
        }
        if fades > 0.0 {
            (it.c, it.open, it.sky) = (mix(it.c, before.0, fades), it.open + (before.1 - it.open) * fades, it.sky + (before.2 - it.sky) * fades);
        }
    }

    /// Paper that was glued on the wall one over the other, faded, with torn corners.
    fn posters(&self, it: &mut Drawn, side: usize, long: f32, at: &Spot, clear: &dyn Fn(f32, f32) -> bool) {
        let many = 1 + (self.die(side, 21) * 3.0) as i32;
        let first = 0.8 + self.die(side, 22) * (long - 1.6);
        if !clear(first, 0.3 * many as f32 + 0.2) || at.v < 0.7 || at.v > 2.1 {
            return;
        }
        for k in 0..many {
            let of = |n: i32| self.die(side, 60 + k * 8 + n);
            let (w, h) = (0.19 + 0.07 * of(0), 0.27 + 0.08 * of(1));
            let (cs, cv) = (first + (k as f32 - (many - 1) as f32 / 2.0) * 0.52 + 0.08 * (of(2) - 0.5), 1.42 + 0.2 * (of(3) - 0.5));
            let (sin, cos) = (0.09 * (of(4) - 0.5)).sin_cos();
            let (x, y) = (at.s - cs, at.v - cv);
            let (x, y) = ((x * cos + y * sin) / w, (y * cos - x * sin) / h);
            if x.abs() > 1.1 || y.abs() > 1.1 {
                continue;
            }
            let (px, py) = (at.ps / w, at.pv / h);
            // Gone at the corners and in strips.
            let torn = cloud(x * 0.21 + k as f32 * 0.37, y * 0.24 + of(5), px * 0.2) + 0.5 * (cloud(x * 0.9, y * 1.1 + of(5), px) - 0.5);
            let there = band(x, -1.0, 1.0, px) * band(y, -1.0, 1.0, py) * rise(0.80, 0.77 - px * 0.3, torn + 0.32 * (x.abs() * y.abs()).powi(3));
            if there <= 0.0 {
                continue;
            }
            let paper = mix([212.0, 202.0, 178.0], [188.0, 190.0, 184.0], of(6));
            let ink = [[150.0, 62.0, 50.0], [58.0, 92.0, 112.0], [70.0, 98.0, 70.0], [176.0, 130.0, 58.0], [70.0, 62.0, 66.0]][(of(7) * 4.99) as usize];
            let title = word(self.seed ^ k as u64, 5, (x + 0.82) / 1.64, (0.86 - y) / 0.28, px * 0.6);
            let picture = band(x, -0.8, 0.8, px) * band(y, -0.35, 0.48, py);
            let shape = rise(0.34 + px, 0.30 - px, (x * 0.8 - 0.3 * (of(1) - 0.5)).hypot(y - 0.1));
            let text = lines(y + 1.0, 0.11, 0.05, py) * band(y, -0.88, -0.45, py) * band(x, -0.8, 0.5 + 0.3 * of(2), px) * 0.6;
            let c = mix(paper, ink, (title * 0.9 * band(y, 0.56, 0.9, py)).max(picture * (0.72 - 0.5 * shape)).max(text));
            // Sun takes the strength out of every ink, and the wall shows through as folds.
            let grey = 0.3 * c[0] + 0.6 * c[1] + 0.1 * c[2];
            let folds = cloud(x * 0.3, y * 0.07 + of(3), py * 0.1);
            let c = times(mix(c, [grey * 1.04, grey, grey * 0.9], 0.45), 0.84 + 0.28 * folds);
            it.c = times(it.c, 1.0 - 0.25 * band(x, -1.03, 1.0, px) * band(y, -1.04, 1.0, py) * there);
            it.c = mix(it.c, c, there * 0.94);
        }
    }

    /// Grass and herbs that stand against the foot of a wall.
    fn weeds(&self, it: &mut Drawn, side: usize, at: &Spot) {
        let k = floor(at.s / 0.37);
        for k in [k - 1, k, k + 1] {
            let of = |n: i32| dice01(self.seed ^ side as u64, k, 500 + n);
            if of(0) > 0.55 {
                continue;
            }
            let (mid, half, high) = ((k as f32 + 0.2 + 0.6 * of(1)) * 0.37, 0.16 + 0.14 * of(2), 0.10 + 0.34 * of(3) * of(3));
            let (x, y) = ((at.s - mid) / half * 0.5 + 0.5, 1.0 - at.g.max(0.0) / high);
            if let Some([cover, l, dry, _]) = looks_up(FINE_ONES + 14 + (of(4) * 7.99) as usize, x, y, at.ps / half * 0.5, at.pv / high) {
                let green = mix([104.0, 124.0, 58.0], [178.0, 160.0, 104.0], dry);
                it.c = mix(times(it.c, 1.0 - 0.25 * cover), times(green, 1.35 * l), cover * 0.92);
            }
        }
        // Dark where they stand.
        it.sky *= 1.0 - 0.18 * (1.0 - at.g / 0.15).clamp(0.0, 1.0);
    }

    /// Ivy that has climbed up from one corner or from the middle, and stops where somebody cuts it: at doors and windows.
    #[allow(clippy::too_many_arguments)]
    fn ivy(&self, it: &mut Drawn, side: usize, long: f32, at: &Spot, gap: Option<Gap>, storey: usize) {
        let root = [0.1, 0.5, 0.9][(self.die(side, 51) * 2.99) as usize] * long;
        let (wide, high) = (0.9 + 1.5 * self.die(side, 52), 1.6 + 2.6 * self.die(side, 53));
        let base = storey as f32 * STOREY + at.v;
        if (at.s - root).abs() > wide * 1.6 || base > high * 1.3 {
            return;
        }
        let (u, v, p) = (at.s + self.shift[0], at.up + self.shift[1], at.ps.max(at.pv));
        let much = 1.15 - ((at.s - root).abs() / wide).powi(2) * 0.9 - (base / high).powi(2) * 0.9 + 1.3 * (two(u, v, p, 1.1, 2.7) - 0.5);
        let free = gap.map_or(1.0, |g| rise(0.0, 0.22, (g.a - 0.15 - at.s).max(at.s - g.b - 0.15).max(g.low - 0.1 - at.v).max(at.v - g.high - 0.2)));
        let there = rise(0.35, 0.6, much) * free;
        if there <= 0.0 {
            return;
        }
        const SIDE_M: f32 = 0.62;
        let layer = |s: f32, v: f32, lies: f32| {
            let (x, y) = (s / SIDE_M + lies, v / SIDE_M + lies * 1.7);
            let (i, j) = (floor(x), floor(y));
            // Every square of it turned another way.
            let d = hash2(self.seed ^ 77, i, j);
            let (x, y) = (x - i as f32, y - j as f32);
            let (x, y) = (if d & 1 == 1 { 1.0 - x } else { x }, 1.0 - y);
            // The picture is round: what is taken is its full middle.
            looks_up(FINE_ONES + IVY, 0.16 + 0.68 * x, 0.16 + 0.68 * y, at.ps / SIDE_M * 0.68, at.pv / SIDE_M * 0.68)
        };
        let way = at.sun.map_or([0.02, 0.05], |s| [0.05 * s[0], 0.05 * s[1]]);
        if let Some([cover, ..]) = layer(at.s + way[0], at.up + way[1], 0.0) {
            it.open *= 1.0 - 0.7 * cover * there;
            it.sky *= 1.0 - 0.3 * there;
        }
        for (lies, by) in [(0.0, 0.8f32), (0.43, 1.05)] {
            if let Some([cover, l, _, hue]) = layer(at.s, at.up, lies) {
                let cover = cover * rise(0.2, 0.5, there * 1.4 - 0.5 * (1.0 - cover));
                let green = mix(mix([62.0, 86.0, 44.0], [96.0, 116.0, 56.0], hue), [150.0, 92.0, 56.0], rise(0.8, 1.0, hue));
                it.c = mix(it.c, times(green, by * 1.7 * l), cover);
                if cover > 0.5 {
                    (it.open, it.sky) = (it.open.max(0.75), it.sky.max(0.85));
                }
            }
        }
    }

    /// As `leaf` in houses.rs: a door of old wood, with what hands and boots have done to it.
    pub(super) fn fine_leaf(&self, s: f32, v: f32, wide: f32, ps: f32, pv: f32) -> C {
        let p = ps.max(pv);
        let at = Spot { s, up: v, v, g: v, ps, pv, lean: [0.0; 2], sun: None, deep: 0.0, fine: true, slow: None };
        let panels = self.seed >> 17 & 1 == 0;
        // The boards it is made of stand upright but for the cross pieces.
        let cross = if panels { band(v, -1.0, 0.2, pv) + band(v, 0.95, 1.12, pv) + band(v, 1.95, 3.0, pv) } else { band(v, 0.28, 0.44, pv) + band(v, 1.68, 1.84, pv) };
        let k = if panels { 0 } else { floor(s / 0.18) };
        let f = if cross > 0.5 { stuff(Soil::Wood, s + 0.7, v + 0.31, ps, pv) } else { let f = stuff(Soil::Wood, v + k as f32 * 0.61, s + k as f32 * 0.47, pv, ps); Feel { lean: [f.lean[1], f.lean[0]], ..f } };
        let light = f.tone * relief(&at, f.lean.map(|l| l * 1.5));
        // Paint that has come off along the grain, most of it low down and about the handle.
        let bare = cloud(s / 0.09 + 0.3, v / 0.9 + k as f32 * 0.4, (ps / 0.09).max(pv / 0.9)) * 0.5 + 0.5 * cloud(s / 0.5, v / 0.5, p / 0.5);
        let used = 0.16 * (1.0 - v / 0.5).clamp(0.0, 1.0) + 0.14 * (1.0 - (s - wide + 0.1).hypot(v - 1.05) / 0.35).clamp(0.0, 1.0);
        let off = rise(0.66 - 0.12 * self.worn, 0.72 - 0.12 * self.worn, bare + used);
        let old = cloud(s / 0.8, v / 1.9, p / 0.8);
        let mut c = times(mix(times(self.door, 0.84 + 0.34 * old), times([160.0, 136.0, 106.0], 0.8 + 0.4 * f.kind), off * 0.85), light);
        if panels {
            // Two panels set back behind a bevel: dark under their upper edge, light on their lower one.
            for (lo, hi) in [(0.2, 0.95), (1.12, 1.95)] {
                let on = |by: f32| band(s, 0.16 + by, wide - 0.16 - by, ps) * band(v, lo + by, hi - by, pv);
                if on(0.0) > 0.0 {
                    let bevel = (on(0.0) - on(0.022)).max(0.0);
                    let (left, below) = ((s - 0.16) < (wide - 0.16 - s), v - lo < hi - v);
                    let upright = (s - 0.16).min(wide - 0.16 - s) < (v - lo).min(hi - v);
                    let by = if upright { if left { 0.72 } else { 1.14 } } else if below { 1.3 } else { 0.55 };
                    c = times(c, 1.0 + (by - 1.0) * bevel);
                    c = times(c, 1.0 - 0.14 * (on(0.022) - on(0.07)).max(0.0));
                }
            }
        } else {
            c = times(c, (1.0 - 0.6 * lines(s, 0.18, 0.009, ps) * (1.0 - cross.min(1.0))) * (1.0 - 0.45 * (band(v, 0.262, 0.28, pv) + band(v, 1.662, 1.68, pv))));
            // Nails through the cross pieces.
            let (x, nail) = (s - (k as f32 + 0.5) * 0.18, |y: f32| (v - y).abs());
            let off = x.abs().hypot(nail(0.33).min(nail(0.40)).min(nail(1.73)).min(nail(1.80)));
            c = mix(c, [74.0, 58.0, 46.0], rise(0.008 + p * 0.7, 0.003, off) * 0.9);
        }
        // Boots have kicked it open, and rain has splashed it.
        let scuffs = rise(0.60, 0.74, cloud(s / 0.22 + 0.1, v / 0.10, p / 0.1)) * band(v, 0.06, 0.34, pv);
        c = times(mix(c, [66.0, 60.0, 54.0], 0.5 * scuffs), 1.0);
        c = mix(c, times(DIRT, 0.8), 0.6 * (1.0 - v / (0.12 + 0.3 * old)).clamp(0.0, 1.0));
        // Hinges that have rusted down the wood.
        for y in [0.32, 1.78] {
            let plate = band(s, 0.0, 0.16, ps) * band(v, y - 0.022, y + 0.022, pv);
            c = mix(c, times([88.0, 66.0, 50.0], 0.8 + 0.5 * old), plate * 0.9);
            let run = band(s, 0.01, 0.13, ps) * (1.0 - (y - 0.022 - v) / 0.25).clamp(0.0, 1.0) * f32::from(v < y - 0.022);
            c = mix(c, RUST, run * 0.35 * old);
        }
        // A plate with a keyhole, and the handle on it with its shadow.
        let plate = band(s, wide - 0.105, wide - 0.065, ps) * band(v, 0.93, 1.13, pv);
        c = mix(c, times([158.0, 146.0, 118.0], 0.7 + 0.5 * old), plate);
        c = mix(c, [24.0, 22.0, 20.0], band(s, wide - 0.088, wide - 0.082, ps) * band(v, 0.965, 0.985, pv));
        c = times(c, 1.0 - 0.45 * band(s, wide - 0.20, wide - 0.07, ps) * band(v, 1.015, 1.04, pv));
        mix(c, times([188.0, 176.0, 146.0], 0.75 + 0.5 * band(v, 1.055, 1.066, pv)), band(s, wide - 0.20, wide - 0.075, ps) * band(v, 1.04, 1.068, pv))
    }

    /// The inner side of a wall, and how much of the light of the room reaches it.
    pub(super) fn fine_inside(&self, side: usize, storey: usize, long: f32, at: &Spot) -> (C, f32) {
        let (ps, pv, p) = (at.ps, at.pv, at.ps.max(at.pv));
        let far = (at.s + side as f32 * 13.7 + 5.0 + self.shift[1], at.up + storey as f32 * 7.7 + self.shift[0]);
        let [broad, mid, falls, low_damp, high_damp, _] = at.slowly(|up| { let v = up + storey as f32 * 7.7 + self.shift[0]; [cloud(far.0 / 5.0, v / 5.0, p / 5.0), two(far.0, v, p, 1.3, 3.1), two(far.0, v, p, 3.7, 9.1), cloud(far.0 / 2.3 + 0.1, 0.3, ps / 2.3), cloud(far.0 / 2.3 + 0.8, 1.0, ps / 2.3), 0.0] });
        let fine = cloud(far.0 / 0.4, far.1 / 0.4, p / 0.4);
        let paint = self.rooms[storey];
        let gap = self.gap_near(storey, side, at.s);
        let plain = matches!(self.made, Made::Metal) || matches!(self.made, Made::Timber(_)) && self.boards_above;
        let mut c;
        if plain {
            let light;
            (c, light) = if self.made == Made::Metal {
                (times(sheets(self.seed ^ 5, times(self.wall, 0.8), far.0, far.1, ps, pv, 0.5 * self.worn), 0.9 + 0.2 * mid), 1.0)
            } else {
                let (c, lean) = plank(self.seed ^ 5, paint, 0.3, far.0, far.1, ps, pv, 0.2, false);
                (c, relief(at, [lean[1], lean[0]]))
            };
            let post = lines(at.s + 0.05, 1.45, 0.1, ps).max(band(at.v, 1.5, 1.6, pv));
            let grain = if post > 0.0 { stuff(Soil::Wood, at.v, at.s, pv, ps).tone } else { 1.0 };
            c = mix(times(c, light), times([128.0, 102.0, 74.0], (0.8 + 0.3 * mid) * grain), post);
            c = times(c, 1.0 - 0.35 * lines(at.s - 0.05, 1.45, 0.05, ps) - 0.3 * band(at.v, 1.44, 1.5, pv));
        } else {
            let f = stuff(Soil::Plaster, far.0, far.1, ps, pv);
            // What is on it: paint, paper in stripes, paper with small figures, or tiles as high as a hand reaches.
            let finish = (self.seed >> (37 + storey * 2)) as usize % 5;
            let own = mix(paint, mix(paint, [170.0, 150.0, 116.0], 0.5), 0.55 * rise(0.45, 0.8, mid));
            c = match self.below.filter(|_| at.v < 1.25 && finish != 3) {
                Some(low) => mix(own, mix(low, times(low, 0.8), mid), band(at.v, -2.0, 1.2, pv)),
                None => own,
            };
            let worked = rise(0.5, 0.75, mid + 0.15 * self.worn - 0.1);
            let mut lit = relief(at, f.lean.map(|l| l * 0.6)) * if f.tone < 0.93 { 1.0 - (1.0 - f.tone) * (0.2 + 0.8 * worked) } else { f.tone };
            if matches!(finish, 1 | 2) && at.v > if self.below.is_some() { 1.24 } else { 0.0 } {
                let tone = [0.82, 0.9, 1.12][(self.seed >> 41) as usize % 3];
                let figure = if finish == 1 {
                    lines(at.s, 0.11, 0.045, ps) * 0.8 + lines(at.s + 0.02, 0.11, 0.006, ps)
                } else {
                    let (x, y) = (at.s / 0.13, at.v / 0.17);
                    let row = floor(y);
                    let (x, y) = ((x + 0.5 * (row & 1) as f32).rem_euclid(1.0) - 0.5, y - row as f32 - 0.5);
                    let petal = (x.hypot(y) - 0.20 - 0.09 * (x.atan2(y) * 4.0).cos()).min((x.abs() + y.abs() * 0.3 - 0.03).abs().max(y.abs() - 0.45));
                    0.2 + (rise(0.03 + p * 2.0, -0.02, petal) - 0.2) * seen(0.13, p)
                };
                // Lengths of paper half a metre wide, which come off at their seams from above.
                let k = floor(at.s / 0.53);
                let seam = (at.s / 0.53 - k as f32) * 0.53;
                let hangs = dice01(self.seed ^ side as u64, k, 610 + storey as i32);
                let loose = if hangs < 0.16 + 0.2 * self.worn { rise(0.0, 0.02, at.v - (1.55 + 0.9 * dice01(self.seed, k, 611)) - 0.9 * seam + 0.5 * (fine - 0.5)) * rise(0.40, 0.38, seam) } else { 0.0 };
                c = mix(times(c, 1.0 + (tone - 1.0) * figure.min(1.0)), times([176.0, 164.0, 142.0], 0.8 + 0.3 * mid), loose);
                lit = (1.0 + (lit - 1.0) * (0.45 + 0.55 * loose)) * (1.0 - 0.14 * lines(at.s, 0.53, 0.004, ps)) * (1.0 - 0.4 * 4.0 * loose * (1.0 - loose));
            } else if finish == 3 && storey == 0 && at.v < 1.56 {
                let (i, j) = (floor(at.s / 0.15), floor(at.v / 0.15));
                let die = dice01(self.seed ^ side as u64, i, 700 + j);
                let joint = 1.0 - (1.0 - lines(at.s, 0.15, 0.005, ps)) * (1.0 - lines(at.v, 0.15, 0.005, pv));
                let white = mix([214.0, 214.0, 204.0], [150.0, 182.0, 178.0], f32::from(j == 9) * 0.9);
                // The glaze throws the window back, every tile a little otherwise.
                let shines = times(white, 0.9 + (0.16 * die - 0.03) * seen(0.15, p));
                let gone = f32::from(die > 0.988) * seen(0.15, p);
                let crack = f32::from(die < 0.05) * band((at.s / 0.15 - i as f32) - (at.v / 0.15 - j as f32) * (die * 20.0), -0.02, 0.02, ps / 0.15) * 0.5;
                let tiled = mix(times(mix(shines, [176.0, 164.0, 136.0], 0.35 * rise(0.5, 0.85, mid)), 1.0 - 0.6 * crack), times([150.0, 142.0, 126.0], 0.8 + 0.4 * fine), gone.max(joint * 0.8));
                let on = band(at.v, -1.0, 1.55, pv);
                c = mix(times(c, lit), times(tiled, 1.0 - 0.3 * gone * band(at.v / 0.15 - j as f32, 0.86, 1.0, pv / 0.15)), on);
                lit = 1.0 - 0.3 * band(at.v, 1.55, 1.575, pv);
            }
            c = times(c, lit * (0.94 + 0.12 * broad));
            // Damp that has come up from the floor and down from the roof, with a brown line where it ended.
            let damp = |reach: f32, from: f32| { let edge = reach * (0.3 + 1.2 * if from > 0.5 { high_damp } else { low_damp }) - if from > 0.5 { HIGH - at.v } else { at.g.max(0.0) }; (rise(-0.02, 0.10, edge), rise(-0.03, 0.0, edge) * rise(0.05, 0.01, edge)) };
            let ((low, low_edge), (high, high_edge)) = (damp(0.35 * self.worn + 0.1, 0.1), damp(0.42 * self.worn, 0.8));
            c = mix(c, [140.0, 126.0, 98.0], 0.26 * low + 0.2 * high + 0.16 * low_edge.max(high_edge));
            // Plaster that has come off, first the white and then all of it.
            let from = 1.0 - 0.19 * self.worn;
            let off = falls + 0.12 * (at.v / HIGH - 0.6).max(0.0) + 0.14 * (fine - 0.5);
            let off = if off < from - 0.06 { off } else { off + 0.05 * (cloud(far.0 / 0.1, far.1 / 0.1, p / 0.1) - 0.5) };
            let (hole, deep) = (rise(from, from + 0.012 + p * 0.3, off), rise(from + 0.07, from + 0.08 + p * 0.3, off));
            if hole > 0.0 {
                let under = mix(times([164.0, 154.0, 138.0], (0.72 + 0.5 * fine) * relief(at, f.lean.map(|l| l * 2.0))), fine_bricks(self.seed, far.0, far.1, at), deep);
                c = times(mix(c, under, hole), 1.0 - 0.3 * 4.0 * hole * (1.0 - hole));
            }
            c = self.on_an_inner_wall(c, side, storey, long, at, gap, mid, fine);
        }
        let mut sky = 1.0;
        if let Some(g) = gap.filter(|g| at.s > g.a - 0.15 && at.s < g.b + 0.7) {
            let frame = band(at.s, g.a - 0.09, g.b + 0.09, ps) * band(at.v, if g.door { -1.0 } else { g.low - 0.05 }, g.high + 0.09, pv);
            let upright = at.s < g.a || at.s > g.b;
            let grain = if frame <= 0.0 { 1.0 } else if upright { stuff(Soil::Wood, at.v, at.s, pv, ps).tone } else { stuff(Soil::Wood, at.s, at.v, ps, pv).tone };
            let edge = 1.0 - 0.35 * (frame - band(at.s, g.a - 0.08, g.b + 0.08, ps) * band(at.v, if g.door { -1.0 } else { g.low - 0.04 }, g.high + 0.08, pv));
            sky *= 1.0 - 0.25 * (band(at.s, g.a - 0.12, g.b + 0.11, ps) * band(at.v, if g.door { -1.0 } else { g.low - 0.09 }, g.high + 0.10, pv) - frame).max(0.0);
            c = mix(c, times(self.trim, (0.8 + 0.25 * mid) * grain * edge), frame);
            if g.door && !plain {
                // A switch in its plate, the pipe its wire runs in, and the dark of many hands.
                let wire = band(at.s, g.b + 0.255, g.b + 0.275, ps) * band(at.v, 1.25, HIGH, pv);
                c = mix(c, times(self.trim, 1.0 - 0.3 * band(at.s, g.b + 0.269, g.b + 0.275, ps)), wire * 0.8);
                let hands = (1.0 - (at.s - g.b - 0.3).hypot((at.v - 1.15) * 0.8) / 0.34).clamp(0.0, 1.0) * (0.5 + fine);
                c = mix(c, [104.0, 92.0, 76.0], 0.34 * hands);
                let plate = band(at.s, g.b + 0.225, g.b + 0.305, ps) * band(at.v, 1.16, 1.24, pv);
                let key = band(at.s, g.b + 0.25, g.b + 0.28, ps) * band(at.v, 1.18, 1.22, pv);
                c = mix(c, times([212.0, 206.0, 190.0], 1.0 - 0.25 * key * band(at.v, 1.18, 1.2, pv) * 2.0), plate);
                c = times(c, 1.0 - 0.3 * band(at.s, g.b + 0.225, g.b + 0.31, ps) * band(at.v, 1.148, 1.16, pv));
            }
        }
        // The floor, the next wall and the ceiling take light from every corner, and most of it close to them.
        let corner = |d: f32, wide: f32| (1.0 - d / wide).clamp(0.0, 1.0).powi(2);
        let aside = at.s.min(long - at.s) - HALF_WALL;
        sky *= (1.0 - 0.28 * corner(aside, 0.9) - 0.22 * corner(aside, 0.22)) * (1.0 - 0.26 * corner(HIGH - at.v, 0.8) - 0.18 * corner(HIGH - at.v, 0.18)) * (1.0 - 0.24 * corner(at.g.max(0.0), 0.6) - 0.20 * corner(at.g.max(0.0), 0.12));
        (c, sky)
    }

    /// Skirting, sockets, pictures, notes and curtains.
    #[allow(clippy::too_many_arguments)]
    fn on_an_inner_wall(&self, mut c: C, side: usize, storey: usize, long: f32, at: &Spot, gap: Option<Gap>, mid: f32, fine: f32) -> C {
        let (ps, pv, p) = (at.ps, at.pv, at.ps.max(at.pv));
        let key = storey as i32 * 40;
        if self.below.is_some() {
            let rail = band(at.v, 1.2, 1.245, pv);
            c = mix(times(c, 1.0 - 0.3 * band(at.v, 1.18, 1.2, pv)), times(self.trim, 0.8 + 0.3 * band(at.v, 1.23, 1.245, pv)), rail);
        }
        // The board goes with what one stands on, and boots have marked it.
        let foot = band(at.g, -1.0, 0.13, pv);
        if foot > 0.0 {
            let f = stuff(Soil::Wood, at.s, at.g, ps, pv);
            let marks = rise(0.62, 0.75, cloud(at.s / 0.3, at.g / 0.12, p / 0.12));
            c = mix(c, times(mix(times(self.trim, 0.9), [70.0, 62.0, 54.0], 0.5 * marks), f.tone * (1.0 + 0.3 * band(at.g, 0.118, 0.13, pv))), foot);
        }
        c = times(c, 1.0 - 0.35 * band(at.g, 0.13, 0.145, pv));
        // A socket low on the wall.
        let s0 = 0.5 + self.die(side, 80 + key) * (long - 1.0);
        if gap.is_none_or(|g| s0 < g.a - 0.3 || s0 > g.b + 0.5) && (at.s - s0).abs() < 0.1 && at.v < 0.5 {
            let plate = band(at.s, s0 - 0.04, s0 + 0.04, ps) * band(at.v, 0.27, 0.35, pv);
            let holes = (band(at.s, s0 - 0.014, s0 - 0.008, ps) + band(at.s, s0 + 0.008, s0 + 0.014, ps)) * band(at.v, 0.305, 0.317, pv);
            c = times(c, 1.0 - 0.3 * band(at.s, s0 - 0.04, s0 + 0.046, ps) * band(at.v, 0.258, 0.27, pv));
            c = mix(mix(c, [206.0, 200.0, 184.0], plate), [40.0, 38.0, 36.0], holes.min(1.0));
        }
        // A picture that hangs a little aslant, or the paler place where one hung.
        let hung = 1.2 + dice01(self.seed, side as i32, 60 + storey as i32) * (long - 2.4);
        if gap.is_none_or(|g| hung < g.a - 0.95 || hung > g.b + 0.95) && at.v > 1.0 && (at.s - hung).abs() < 0.75 {
            let kind = dice01(self.seed, side as i32, 70 + storey as i32);
            let (w, h) = (0.2 + 0.22 * kind, 0.18 + 0.16 * self.die(side, 81 + key));
            let slant = 0.07 * (self.die(side, 82 + key) - 0.5);
            let (x, y) = (at.s - hung + slant * (at.v - 1.7), at.v - 1.7 - slant * (at.s - hung));
            let box_ = |by: f32, dx: f32, dy: f32| band(x + dx, -w - by, w + by, ps) * band(y + dy, -h - by, h + by, pv);
            if kind < 0.3 {
                let nail = rise(0.006 + p, 0.002, x.hypot(y - h + 0.02));
                c = times(mix(c, times(self.rooms[storey], 1.14), box_(0.0, 0.0, 0.0) * 0.55), 1.0 - 0.7 * nail - 0.10 * (box_(0.012, 0.0, 0.0) - box_(0.0, 0.0, 0.0)).max(0.0));
            } else {
                c = times(c, 1.0 - 0.35 * box_(0.03, -0.012, 0.03));
                let frame = [[84.0, 62.0, 44.0], [172.0, 146.0, 92.0], [58.0, 52.0, 48.0]][(kind * 9.0) as usize % 3];
                let bevel = 1.0 + 0.3 * band(y, h + 0.012, h + 0.03, pv) - 0.25 * band(y, -h - 0.03, -h - 0.012, pv);
                c = mix(c, times(frame, bevel), box_(0.03, 0.0, 0.0));
                // Land under a sky, a lake or a field before it, by nobody in particular.
                let (u, v) = (x / w, y / h);
                let hill = |k: f32, by: f32| -0.1 + by + 0.5 * (cloud(u * 0.13 + k + self.shift[0], 0.3 + k, ps / w * 0.13) - 0.5);
                let sky = mix([196.0, 190.0, 168.0], [128.0, 152.0, 168.0], rise(0.0, 1.0, v));
                let view = mix(sky, [112.0, 124.0, 118.0], rise(-0.02, 0.02, hill(0.2, 0.28) - v));
                let view = mix(view, [92.0, 102.0, 70.0], rise(-0.02, 0.02, hill(0.6, 0.02) - v));
                let view = mix(view, [146.0, 130.0, 88.0], rise(-0.02, 0.02, hill(0.9, -0.38) - v));
                let view = times(view, 0.8 + 0.4 * cloud(u * 0.4, v * 0.16 + kind, ps / w * 0.4));
                // Yellowed, behind glass that shows the window.
                let glass = 0.16 * rise(0.10, 0.0, (u + 0.5 * v - 0.3).abs() - 0.25);
                c = mix(c, mix(times(mix(view, [186.0, 160.0, 112.0], 0.25), 0.82), [214.0, 218.0, 216.0], glass), box_(0.0, 0.0, 0.0));
            }
        }
        // Notes and a calendar near a door.
        if let Some(g) = gap.filter(|g| g.door) {
            for k in 0..2 {
                let (cs, cv) = (g.a - 0.4 - 0.28 * k as f32 - 0.1 * self.die(side, 90 + k), 1.5 + 0.2 * self.die(side, 92 + k));
                if self.die(side, 94 + k + key) < 0.5 && cs > 0.4 && (at.s - cs).abs() < 0.15 {
                    let on = band(at.s, cs - 0.09, cs + 0.09, ps) * band(at.v, cv - 0.13, cv + 0.13, pv);
                    let print = lines(at.v, 0.03, 0.012, pv) * lines(at.s, 0.028, 0.018, ps) * band(at.v, cv - 0.11, cv + 0.03, pv) * 0.4 + band(at.v, cv + 0.05, cv + 0.11, pv) * 0.45 * band(at.s, cs - 0.07, cs + 0.07, ps);
                    c = times(c, 1.0 - 0.3 * band(at.s, cs - 0.085, cs + 0.1, ps) * band(at.v, cv - 0.145, cv + 0.12, pv));
                    c = mix(c, times([212.0, 206.0, 186.0], (1.0 - print) * (0.88 + 0.2 * fine)), on);
                }
            }
        }
        // Curtains, drawn aside: they hang on the wall and not before the glass, so they hide nothing that the wall does not.
        if let Some(g) = gap.filter(|g| !g.door && self.made == Made::Plaster && self.die(side, 96 + key) < 0.6) {
            let (wide, top, low) = (0.30, g.high + 0.2, 0.55 + 0.4 * self.die(side, 97));
            for (a, b, inner) in [(g.a - 0.10 - wide, g.a - 0.10, 1.0f32), (g.b + 0.10, g.b + 0.10 + wide, -1.0)] {
                if at.s < a - 0.06 || at.s > b + 0.06 || at.v < low - 0.06 || at.v > top + 0.05 {
                    continue;
                }
                let sway = 0.02 * (at.v * 2.1 + inner).sin() + 0.012 * (mid - 0.5);
                let s = at.s + sway;
                let hem = low + 0.015 * (s * 75.0).sin();
                let on = band(s, a, b, ps) * band(at.v, hem, top, pv);
                let fold = ((s * (70.0 + 9.0 * (at.v * 0.8).sin()) + 1.4 * (at.v * 1.7).sin()).sin() * 0.7 + 0.3 * (s * 173.0).sin()) * seen(0.09, ps);
                let cloth = mix(PAINTS[(self.seed >> 47) as usize % 9], [196.0, 186.0, 164.0], 0.45);
                let stripe = 1.0 - 0.16 * lines(at.v, 0.34, 0.05, pv);
                c = times(c, 1.0 - 0.28 * band(s, a - 0.01, b + 0.035, ps) * band(at.v, hem - 0.03, top, pv));
                c = mix(c, times(cloth, (0.80 + 0.24 * fold) * stripe * (0.9 + 0.2 * mid) * (1.0 - 0.3 * band(at.v, hem, hem + 0.02, pv))), on);
            }
            let rod = band(at.s, g.a - 0.46, g.b + 0.46, ps) * band(at.v, top, top + 0.025, pv);
            c = mix(times(c, 1.0 - 0.25 * band(at.s, g.a - 0.45, g.b + 0.47, ps) * band(at.v, top - 0.03, top, pv)), times([112.0, 90.0, 66.0], 0.8 + 0.5 * band(at.v, top + 0.014, top + 0.02, pv)), rod);
        }
        c
    }

    /// What one walks on, as `ground` in houses.rs: `x` and `z` from the corner of the house.
    /// Where rain came through the roof or a pipe has burst water stands on the floor: 0 to 1. Boards let it through. `p`: how large a point of the picture is.
    pub(super) fn pool(&self, storey: usize, x: f32, z: f32, p: f32) -> f32 {
        if self.floors[storey] == Floor::Planks || !self.within && self.die(storey, 130) > 0.45 {
            return 0.0;
        }
        let (w, d) = (self.hi[0] - self.lo[0], self.hi[1] - self.lo[1]);
        let many = if self.within { ((w * d / 40.0) as i32).clamp(1, 9) } else { 1 + i32::from(self.die(storey, 131) < 0.5) };
        let wave = 0.34 * (cloud(x / 0.8 + 3.0, z / 0.8, p / 0.8) - 0.5) + 0.10 * (cloud(x / 0.19, z / 0.19, p / 0.19) - 0.5);
        (0..many).map(|k| {
            let of = |n: i32| self.die(storey, 132 + 4 * k + n);
            let (r, long) = (0.45 + 0.75 * of(2), 0.7 + 0.6 * of(3));
            let far = ((x - w * (0.1 + 0.8 * of(0))) / long).hypot((z - d * (0.1 + 0.8 * of(1))) * long);
            rise(0.0, (0.05f32).max(p * 1.5), r + wave * r - far)
        }).fold(0.0, f32::max)
    }

    pub(super) fn fine_floor(&self, storey: usize, x: f32, z: f32, px: f32, pz: f32, lately: &Lately) -> C {
        // What lies there is looked for near by only.
        let close = px.max(pz) < 0.03;
        let p = px.max(pz);
        let (w, d) = (self.hi[0] - self.lo[0], self.hi[1] - self.lo[1]);
        let [broad, mid, door, _] = lately.of(x, z, || {
            let door = self.gaps[storey].iter().enumerate().filter_map(|(k, g)| g.filter(|g| g.door).map(|g| { let mid = (g.a + g.b) / 2.0; let (a, b) = [(mid, d), (w, mid), (mid, 0.0), (0.0, mid)][k]; (x - a).hypot(z - b) })).fold(9.0, f32::min);
            [cloud(x / 6.0, z / 6.0 + 0.2, p / 6.0), two(x + 3.0, z, p, 1.4, 3.3), door, 0.0]
        });
        let fine = cloud(x / 0.37, z / 0.37, p / 0.37);
        let edge = x.min(z).min(w - x).min(d - z) - HALF_WALL;
        // The light in a room comes from the sides: what leans shows by it.
        let lit = |lean: [f32; 2]| (1.0 + 0.35 * (0.7 * lean[0] + 0.5 * lean[1])).clamp(0.72, 1.28);
        let screed = || { let f = stuff(Soil::Concrete, x, z, px, pz); times(mix([150.0, 143.0, 132.0], [130.0, 121.0, 107.0], rise(0.4, 0.85, mid)), bent(f.tone, 1.1) * lit(f.lean) * (0.94 + 0.12 * fine)) };
        let mut c = match self.floors[storey] {
            Floor::Tiles => {
                let (i, j) = (floor(x / 0.34), floor(z / 0.34));
                let (a, b) = (x / 0.34 - i as f32, z / 0.34 - j as f32);
                let near = seen(0.34, p);
                let die = dice01(self.seed, i, j);
                let tone = 0.5 + (die - 0.5) * near;
                let pairs = if self.seed >> 25 & 1 == 0 { ((i + j) & 1) as f32 - 0.5 } else { 0.0 } * near;
                let joint = 1.0 - (1.0 - lines(x, 0.34, 0.009, px)) * (1.0 - lines(z, 0.34, 0.009, pz));
                let f = stuff(Soil::Plaster, x * 0.7, z * 0.7, px, pz);
                let mut c = times(self.floor_paint, (0.90 + 0.16 * tone) * (1.0 + 0.3 * pairs) * (0.55 + 0.45 * f.tone) * (1.0 + 0.10 * (a + b - 1.0) * (die - 0.5) * 4.0 * near));
                // Some are cracked across, a few have lost a corner and one or two are gone.
                let split = if (0.13..0.95).contains(&die) { 1.0 } else { (a - 0.5) * (die * 40.0).sin() + (b - 0.5) * (die * 40.0).cos() + 0.10 * (cloud(x / 0.3, z / 0.3, p / 0.3) - 0.5) };
                if die < 0.13 {
                    c = times(c, 1.0 - 0.6 * band(split, -0.008, 0.008, p / 0.34) * near);
                }
                let gone = if die > 0.985 { 1.0 } else if die > 0.95 { rise(0.20, 0.23, split) } else { 0.0 } * near;
                let c = mix(c, [92.0, 84.0, 72.0], joint * (0.6 + 0.3 * mid));
                if gone > 0.0 { mix(c, times(screed(), 0.72 + 0.2 * rise(0.0, 0.1, a.min(b))), gone) } else { c }
            }
            Floor::Planks => {
                let (a, b, pa, pb) = if w > d { (z, x, pz, px) } else { (x, z, px, pz) };
                let (c, lean) = plank(self.seed ^ 9, [146.0, 112.0, 78.0], 0.3, a, b, pa, pb, 0.15, false);
                // Where one walks it is worn pale.
                times(mix(c, [172.0, 148.0, 114.0], 0.4 * rise(0.5, 0.8, mid)), lit(lean))
            }
            Floor::Screed => screed(),
        };
        // A rug in the middle of a room where somebody lives.
        if !self.blind && !self.within && self.floors[storey] != Floor::Screed && self.die(storey, 120) < 0.6 {
            let (hx, hz) = ((w * 0.24).clamp(0.7, 1.5), (d * 0.24).clamp(0.7, 1.5));
            let (rx, rz) = (x - w * (0.42 + 0.16 * self.die(storey, 121)), z - d * (0.42 + 0.16 * self.die(storey, 122)));
            let wave = 0.02 * (rx * 3.1 + rz * 2.3).sin();
            let (ax, az) = (rx.abs() + wave, rz.abs() - wave);
            let on = band(ax, -1.0, hx, px) * band(az, -1.0, hz, pz);
            let fringe = band(ax, hx, hx + 0.05, px) * band(az, -1.0, hz, pz) * lines(rz, 0.022, 0.012, pz);
            c = times(c, 1.0 - 0.3 * band(ax, -1.0, hx + 0.02, px) * band(az, -1.0, hz + 0.02, pz));
            if on + fringe > 0.0 {
                let (one, two_) = (mix(PAINTS[(self.seed >> 51) as usize % 9], [130.0, 56.0, 44.0], 0.6), mix(PAINTS[(self.seed >> 55) as usize % 9], [60.0, 62.0, 84.0], 0.5));
                let inner = (hx - ax).min(hz - az);
                let border = band(inner, 0.08, 0.13, p) + band(inner, 0.19, 0.205, p);
                let (q, r) = ((rx / 0.34).rem_euclid(1.0) - 0.5, (rz / 0.34).rem_euclid(1.0) - 0.5);
                let star = rise(0.03 + p * 2.0, -0.01, (q.abs() + r.abs() - 0.28).abs() - 0.045) * band(inner, 0.24, 9.0, p) * seen(0.2, p);
                let weave = 1.0 + 0.12 * (lines(rx, 0.012, 0.006, px) - 0.5) * seen(0.012, px) + 0.16 * (fine - 0.5);
                let rug = times(mix(mix(one, two_, (border + star * 0.8).min(1.0)), [176.0, 150.0, 112.0], star * 0.25), 0.84 * weave);
                let worn = mix(rug, [150.0, 134.0, 108.0], 0.35 * rise(0.5, 0.8, mid));
                c = mix(mix(c, [184.0, 170.0, 140.0], fringe), worn, on);
            }
        }
        // Sand that was carried in, most of it along the walls and in the corners where no one sweeps.
        let dusty = rise(0.5, 0.8, broad * 0.5 + mid * 0.3 + fine * 0.2 + 0.2 * (1.0 - edge / 0.6).clamp(0.0, 1.0));
        c = times(mix(c, [156.0, 138.0, 108.0], dusty * 0.5), 0.9 + 0.2 * broad);
        // And what has fallen there and was left.
        if close {
            let swept = if edge < 0.5 { 1.0 } else { 0.35 };
            let made = Lying { stony: 0.0, leafy: 0.5 * (1.0 - door / 2.2).clamp(0.0, 1.0), lived: (if self.blind { 0.9 } else { 0.5 }) * swept * (0.4 + 0.9 * self.worn), bare: 0.12 * swept * self.worn };
            if let Some(l) = fine_ground::lies(self.seed ^ storey as u64, &made, x, z, p, [0.5, 0.3]) {
                c = times(mix(c, times(l.c, lit(l.lean.map(|v| -v)) * 0.9), l.cover), 1.0 - 0.5 * l.shade);
            }
        }
        // Water that stands: the floor is darker through it, and it shows the walls and the windows, unsteadily.
        let wet = self.pool(storey, x, z, p);
        if wet > 0.0 {
            let shown = 0.20 + 0.30 * rise(0.35, 0.75, cloud(x / 1.6 - 2.0, z / 1.6, p / 1.6)) + 0.05 * (cloud(x / 0.11, z / 0.06, p / 0.08) - 0.5);
            let rim = (wet * (1.0 - wet) * 4.0).clamp(0.0, 1.0);
            c = mix(c, mix(times(c, 0.46), [166.0, 174.0, 176.0], shown), wet);
            c = times(c, 1.0 - 0.16 * rim);
        }
        c
    }

    /// A slope of the roof, as `covered` in houses.rs.
    pub(super) fn fine_roof(&self, u: f32, w: f32, pu: f32, pw: f32, to_eaves: f32) -> C {
        let p = pu.max(pw);
        let broad = two(u + self.shift[1], w + self.shift[0], p, 6.7, 15.1);
        let fine = cloud(u / 0.33, w / 0.33, p / 0.33);
        let c = match self.cover {
            Cover::Tiles => {
                let row = floor(w / 0.34);
                let x = u / 0.23 + 0.5 * (row & 1) as f32;
                let col = floor(x);
                let (near, die) = (seen(0.23, p), dice01(self.seed, col, row));
                // Some have slipped, and where one is gone one sees the boards under it.
                let slipped = if dice01(self.seed ^ 1, col, row) < 0.05 + 0.05 * self.worn { 0.07 } else { 0.0 } * near;
                let down = w / 0.34 - row as f32 - slipped;
                let round = (x * std::f32::consts::TAU).cos() * seen(0.23, pu);
                let tone = 0.5 + (die - 0.5) * near;
                // Its lower edge is thick and throws a shadow on the next row.
                let edge = band(down, 0.93, 1.0, pw / 0.34);
                let shadow = rise(0.13 + 0.05 * round, 0.0, down) * near + 0.15 * (1.0 - near);
                let c = times(mix(self.roof, times(self.roof, 0.72), rise(0.5, 0.8, fine)), (0.70 + 0.5 * tone) * (1.0 - 0.20 * round) * (1.0 + 0.16 * edge) * (1.0 - 0.52 * shadow) * (0.88 + 0.24 * fine));
                let c = mix(c, [188.0, 152.0, 126.0], 0.4 * f32::from(die > 0.93) * near);
                let gone = f32::from(dice01(self.seed ^ 2, col, row) < 0.004 + 0.010 * self.worn) * near;
                let c = mix(c, times([86.0, 68.0, 52.0], 0.5 + 0.5 * lines(w, 0.11, 0.06, pw)), gone);
                // Moss fills the joints first and then lies over all, and lichen sits on single tiles.
                let moss = 0.5 + 0.85 * (cloud((u + self.shift[0]) / 3.1, (w + self.shift[1]) / 3.1, p / 3.1) * 0.65 + 0.35 * broad - 0.5) + 0.14 * shadow - 0.06 * round + 0.20 * (fine - 0.5);
                let moss = rise(0.80 - 0.16 * self.rust, 0.92 - 0.16 * self.rust, moss) * (1.0 - gone);
                let c = mix(c, times([86.0, 94.0, 54.0], 0.65 + 0.7 * fine), moss * 0.75);
                let near_by = seen(0.05, p);
                let spot = if near_by > 0.0 { rise(0.72, 0.78, cloud(u / 0.21 + 0.4, w / 0.21, p / 0.21) + 0.14 * (broad - 0.5)) * near_by } else { 0.0 };
                mix(c, [176.0, 172.0, 140.0], spot * 0.6 * (1.0 - moss))
            }
            Cover::Sheets => {
                let c = sheets(self.seed ^ 3, self.roof, u, w, pu, pw, self.rust);
                // Every sheet is bent a little another way, and dark water has run from the seams.
                let (i, j) = (floor(u / 0.88), floor(w / 2.4));
                let runs = cloud(u / 0.5, w / 9.0, (pu / 0.5).max(pw / 9.0));
                let (ds, dv) = ((u / 0.44 - floor(u / 0.44) as f32 - 0.5) * 0.44, (w / 1.2 - floor(w / 1.2) as f32 - 0.5) * 1.2);
                let screw = rise(0.02 + p, 0.01, ds.hypot(dv)) * seen(0.05, p);
                let c = times(c, (0.9 + 0.2 * dice01(self.seed, i, j)) * (1.0 - 0.34 * rise(0.55, 0.8, runs)) * (0.9 + 0.2 * fine));
                mix(c, [74.0, 60.0, 48.0], screw * 0.8)
            }
            Cover::Straw => {
                let (a, b) = (cloud(u / 0.16, w / 1.9, (pu / 0.16).max(pw / 1.9)), cloud(u / 0.5, w / 4.0, (pu / 0.5).max(pw / 4.0)));
                let layer = w / 0.55 + 0.45 * cloud(u / 2.1, w / 2.1, p / 2.1) + 0.14 * a;
                let low = (layer - floor(layer) as f32) * seen(0.55, pw) + 0.5 * (1.0 - seen(0.55, pw));
                let c = mix(self.roof, [122.0, 116.0, 100.0], rise(0.45, 0.8, broad));
                mix(times(c, (0.45 + 0.6 * a + 0.35 * b) * (1.18 - 0.46 * low)), [96.0, 104.0, 62.0], 0.5 * rise(0.66, 0.8, two(u, w, p, 2.3, 5.9)))
            }
            Cover::Slab => CONCRETE,
        };
        // Leaves and dirt gather above the eaves.
        let c = mix(c, times([92.0, 80.0, 58.0], 0.7 + 0.6 * fine), 0.55 * (1.0 - to_eaves / (0.25 + 0.9 * broad)).clamp(0.0, 1.0));
        times(c, 0.80 + 0.38 * broad)
    }
}

/// One place on a rock, as `stone_at` in houses.rs: `bare` its colour, which way it looks, and how much of the sky it sees. Broken skin that takes the light,
/// beds that stand out one over the other, lichen in crusts, and earth and old leaves on what is level.
pub(super) fn fine_stone(rock: &Boulder, edge: f32, face: usize, n: [f32; 3], p: [f32; 3], px: f32, g: f32) -> (C, [f32; 3], f32) {
    let one = |k: i32| dice01(rock.key, k, 9);
    let base = mix(mix([150.0, 144.0, 133.0], [158.0, 138.0, 114.0], one(1)), [126.0, 127.0, 126.0], one(2) * 0.8);
    let shift = one(4) * 47.0;
    let side = if n[1] > 0.72 { 1 } else if n[0].abs() > n[2].abs() { 0 } else { 2 };
    let (u, v) = [(p[2] + shift, p[1] + 0.3 * p[0]), (p[0] + shift, p[2]), (p[0] + shift + 3.0, p[1] + 0.3 * p[2])][side];
    let f = stuff(Soil::Rock, u * 0.8, v * 0.8, px, px);
    let (broad, mid, fine) = (two(u, v, px, 2.9, 7.1), two(u, v, px, 0.9, 2.3), cloud(u / 0.31, v / 0.31, px / 0.31));
    // Beds of harder and softer stone, each some hands high, that lean with the rock.
    let bed = (p[1] + 0.22 * p[0] * (one(5) - 0.5) + 0.3 * p[2] * (one(6) - 0.5) + 0.16 * (mid - 0.5) + 0.03 * (fine - 0.5)) / (0.16 + 0.16 * one(7));
    let (layer, part) = (floor(bed), bed - floor(bed) as f32);
    let hard = dice01(rock.key, layer, 41);
    let steps = seen(0.2, px) * (1.0 - n[1].abs()).max(0.0) * (0.35 + 0.65 * one(8));
    let rises = (0.55 * (hard - 0.5) - 0.9 * band(part, 0.0, 0.12, px / 0.2) + 0.4 * band(part, 0.86, 1.0, px / 0.2)) * steps;
    let l = f.lean.map(|l| l * 0.75);
    let n = match side {
        0 => [n[0], n[1] - l[1] - rises, n[2] - l[0]],
        1 => [n[0] - l[0], n[1], n[2] - l[1]],
        _ => [n[0] - l[0], n[1] - l[1] - rises, n[2]],
    };
    let long = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    let n = n.map(|v| v / long);
    let tone = 0.88 + 0.24 * dice01(rock.key, face as i32, 21);
    let knocked = (1.0 - edge * rock.half[0] / 0.04).clamp(0.0, 1.0) * seen(0.04, px) * rise(0.4, 0.6, fine);
    let mut c = times(mix(base, times([150.0, 124.0, 96.0], 1.0), 0.45 * rise(0.5, 0.8, broad)), tone * (0.84 + 0.3 * mid) * (0.9 + 0.2 * fine) * bent(f.tone, 1.3) * (1.0 + 0.25 * knocked) * (0.92 + 0.16 * hard * steps) * (1.0 - 0.45 * band(part, 0.0, 0.07, px / 0.2) * steps));
    for (k, (way, off)) in rock.cracks.iter().enumerate() {
        let q: [f32; 3] = std::array::from_fn(|k| p[k] - rock.middle[k]);
        let lies = way[0] * q[0] + way[1] * q[1] + way[2] * q[2] - off * rock.half[0] + 0.22 * (mid - 0.5) + 0.05 * (fine - 0.5);
        let wide = 0.03 * rise(0.35, 0.62, cloud(u / 2.3 + 0.31 * k as f32, v / 2.3, px / 2.3));
        if wide > 0.0 && lies.abs() < 0.12 + px {
            c = times(c, (1.0 - 0.75 * band(lies, -wide / 2.0, wide / 2.0, px)) * (1.0 + 0.2 * band(lies, wide / 2.0, wide / 2.0 + 0.02, px)));
        }
    }
    // Water has run down its sides and left them dark.
    let runs = rise(0.55, 0.8, cloud(u / 0.5, v / 6.0, (px / 0.5).max(px / 6.0))) * (1.0 - n[1].abs()).max(0.0);
    c = times(c, 1.0 - 0.28 * runs);
    // Lichen: crusts with a hard edge, grey, whitish and yellow.
    let crust = |lies: f32, wide: f32| cloud(u / wide + lies, v / wide + lies * 1.7, px / wide) * 0.72 + 0.28 * cloud(u / 0.09 + lies, v / 0.09, px / 0.09);
    c = mix(c, times([186.0, 188.0, 172.0], 0.85 + 0.3 * fine), rise(0.66, 0.69 + px, crust(0.13, 0.62)) * 0.62);
    c = mix(c, [178.0, 148.0, 74.0], rise(0.72, 0.745 + px, crust(0.57, 0.38)) * 0.55);
    c = mix(c, times([78.0, 80.0, 74.0], 0.8 + 0.4 * fine), rise(0.66, 0.70 + px, crust(0.81, 0.9)) * 0.5);
    // What is level keeps earth, moss and what falls on it.
    let level = rise(0.62, 0.9, n[1]);
    c = mix(c, times(mix([92.0, 100.0, 56.0], [124.0, 104.0, 74.0], rise(0.4, 0.6, mid)), 0.75 + 0.5 * fine), rise(0.46, 0.62, 0.5 * broad + 0.3 * mid + 0.2 * fine + 0.1 * (one(9) - 0.5)) * level * 0.85);
    let foot = (1.0 - g / (0.12 + 0.5 * mid)).clamp(0.0, 1.0);
    c = mix(c, times(if fine > 0.5 { [86.0, 92.0, 54.0] } else { DIRT }, 0.75 + 0.4 * fine), 0.7 * foot);
    (c, n, 1.0 - 0.45 * (1.0 - g / 0.4).clamp(0.0, 1.0).powi(2))
}

impl Design {
    /// What is over one's head, as `overhead` in houses.rs says, with its boards, cracks and damp.
    pub(super) fn fine_ceiling(&self, x: f32, z: f32, px: f32, pz: f32, lately: &Lately) -> C {
        let p = px.max(pz);
        let along_x = self.hi[0] - self.lo[0] > self.hi[1] - self.lo[1];
        let [mid, wet, ..] = lately.of(x, z, || [two(x + self.shift[0], z + self.shift[1], p, 1.7, 4.1), if self.boards_above { 0.0 } else { two(x + self.shift[0], z + self.shift[1], p, 4.1, 9.7) }, 0.0, 0.0]);
        if self.boards_above {
            let (a, b, pa, pb) = if along_x { (z, x, pz, px) } else { (x, z, px, pz) };
            let (c, lean) = plank(self.seed ^ 11, [140.0, 112.0, 84.0], 0.1, a, b, pa, pb, 0.16, false);
            let beam = lines(b, 1.15, 0.16, pb);
            let grain = if beam > 0.0 { stuff(Soil::Wood, a, b, pa, pb).tone } else { 1.0 };
            let shade = lines(b - 0.16, 1.15, 0.14, pb) + lines(b + 0.10, 1.15, 0.10, pb);
            return times(mix(times(c, 0.86 * (1.0 + 0.25 * (lean[0] + lean[1])).clamp(0.7, 1.3)), times([116.0, 88.0, 62.0], (0.75 + 0.3 * mid) * grain), beam), 1.0 - 0.3 * shade.min(1.0));
        }
        let f = stuff(Soil::Plaster, x, z, px, pz);
        let worked = rise(0.5, 0.7, mid);
        let c = times(self.ceiling, (0.92 + 0.12 * mid) * (1.0 - (1.0 - f.tone).max(0.0) * (0.3 + worked)) * (1.0 + 0.16 * (f.lean[0] + f.lean[1])).clamp(0.8, 1.2));
        // Where the roof leaks it is brown, with rings about it where it has dried again and again.
        let wet = wet + 0.08 * self.worn + 0.05 * (cloud(x / 0.4, z / 0.4, p / 0.4) - 0.5);
        let ring = |from: f32| rise(from, from + 0.01, wet) * rise(from + 0.045, from + 0.012, wet);
        let c = mix(c, [158.0, 138.0, 104.0], 0.42 * rise(0.78, 0.92, wet));
        let c = mix(c, [132.0, 104.0, 70.0], 0.26 * ring(0.78).max(0.6 * ring(0.86)));
        // And some of it has come down and shows the laths.
        let fell = if wet < 0.93 { 0.0 } else { rise(0.975, 0.987 + p, wet + 0.06 * (cloud(x / 0.15, z / 0.15, p / 0.15) - 0.5)) };
        let (b, pb) = if along_x { (x, px) } else { (z, pz) };
        mix(c, times([122.0, 102.0, 78.0], 0.55 + 0.5 * lines(b, 0.06, 0.035, pb)), fell)
    }
}

/// A flat roof or the top of a wall from above: poured stone with the black that grows where rain stands, and what the wind has left on it.
pub(super) fn fine_slab(seed: u64, x: f32, z: f32, px: f32, pz: f32, rim: f32) -> C {
    let p = px.max(pz);
    let f = stuff(Soil::Concrete, x, z, px, pz);
    let (broad, mid, fine) = (two(x + (seed & 63) as f32, z, p, 4.7, 11.3), two(x, z + (seed >> 6 & 63) as f32, p, 1.3, 3.7), cloud(x / 0.3, z / 0.3, p / 0.3));
    let c = mix([158.0, 152.0, 141.0], [126.0, 120.0, 108.0], rise(0.3, 0.7, mid));
    let black = rise(0.52, 0.66, broad * 0.6 + mid * 0.25 + fine * 0.15 + 0.10 * (1.0 - (rim - 0.3).abs() / 0.5).clamp(0.0, 1.0));
    let c = mix(c, times([86.0, 84.0, 74.0], 0.8 + 0.4 * fine), black * 0.75);
    let c = mix(c, [98.0, 102.0, 62.0], rise(0.60, 0.70, mid * 0.6 + fine * 0.4) * rise(0.6, 0.1, rim) * 0.7);
    times(c, bent(f.tone, 1.3) * (1.0 + 0.3 * (f.lean[0] * 0.6 + f.lean[1] * 0.5)).clamp(0.7, 1.3) * (1.0 + 0.12 * band(rim, -1.0, 0.1, p)))
}

/// A point of a small picture of plants.rs laid on something flat: how much it covers, how light it is, its third number and its hue.
fn looks_up(which: usize, x: f32, y: f32, px: f32, py: f32) -> Option<[f32; 4]> {
    if !(0.0..1.0).contains(&x) || !(0.0..1.0).contains(&y) {
        return None;
    }
    let sizes = &tile(which).sizes;
    let wide = (px * sizes[0].w as f32).max(py * sizes[0].h as f32).max(1.0);
    let size = &sizes[((wide.log2() + 0.3) as usize).min(sizes.len() - 1)];
    let i = ((x * size.w as f32) as usize).min(size.w - 1) * size.h + ((y * size.h as f32) as usize).min(size.h - 1);
    let m = size.points[i].map(|v| f32::from(v) / 255.0);
    let hue = size.hues.get(i).map_or(0.5, |h| f32::from(*h) / 255.0);
    (m[0] > 0.02).then(|| [m[0], m[1] / m[0], m[2] / m[0], hue])
}

/// Bricks with their mortar set back: every one of its own fire, with chipped edges.
fn fine_bricks(seed: u64, s: f32, v: f32, at: &Spot) -> C {
    let p = at.ps.max(at.pv);
    let (row, near) = (floor(v / 0.08), seen(0.08, p));
    let x = s + 0.12 * (row & 1) as f32;
    let col = floor(x / 0.24);
    let die = dice01(seed, col, row);
    let f = stuff(Soil::Concrete, s * 1.7, v * 1.7 + die, at.ps, at.pv);
    let (a, b) = ((x / 0.24 - col as f32) * 0.24, (v / 0.08 - row as f32) * 0.08);
    let chipped = 0.006 * cloud(s / 0.07, v / 0.07, p / 0.07);
    let inner = band(a, 0.008 + chipped, 0.232 - chipped, at.ps) * band(b, 0.008 + chipped, 0.072 - chipped, at.pv);
    let fire = mix(mix([120.0, 68.0, 50.0], [176.0, 112.0, 82.0], die), [98.0, 70.0, 62.0], f32::from(die > 0.88) * 0.7);
    let fire = mix([150.0, 96.0, 72.0], fire, near);
    // Its upper edge has the light, and the mortar under it lies in its shadow.
    let rim = 1.0 + near * (0.16 * band(b, 0.060, 0.072, at.pv) - 0.14 * band(b, 0.008, 0.02, at.pv));
    let mortar = times([158.0, 148.0, 130.0], 0.55 + 0.35 * b / 0.08);
    times(mix(mortar, times(fire, rim), inner), bent(f.tone, 1.6) * relief(at, f.lean.map(|l| l * 1.4)))
}

/// A wall or a floor of boards: `x` across them, `y` along them. Its colour, and how it leans along them and across.
#[allow(clippy::too_many_arguments)]
fn plank(seed: u64, paint: C, worn: f32, x: f32, y: f32, px: f32, py: f32, wide: f32, laps: bool) -> (C, [f32; 2]) {
    let k = floor(x / wide);
    let (near, one) = (seen(wide, px), dice01(seed, k, 7));
    let part = x / wide - k as f32;
    // Every board is cut from another place of the tree.
    let f = stuff(Soil::Wood, y + one * 9.1, x + k as f32 * 0.57 + one, py, px);
    let long = 3.1;
    let (length, along) = (floor(y / long + one), y / long + one - floor(y / long + one) as f32);
    let piece = dice01(seed, k, 30 + length);
    let tone = 0.5 + (piece - 0.5) * near;
    // The wood itself has gone grey in the weather; the paint is left where rain does not come.
    let old = mix([150.0, 134.0, 112.0], [124.0, 118.0, 108.0], piece * 0.8 * near);
    let bare = cloud(x / 0.13 + piece, y / 1.3, (px / 0.13).max(py / 1.3)) * 0.45 + 0.3 * f.kind + 0.25 * cloud(x / 1.7, y / 1.7, px.max(py) / 1.7) + 0.16 * (piece - 0.5) * near;
    let c = mix(paint, old, rise(0.60 - 0.22 * worn, 0.68 - 0.20 * worn, bare));
    let gap = lines(x + 0.005, wide, 0.008, px).max(rise(0.0016 / long, 0.0, along.min(1.0 - along)) * near);
    // What laps over the next one throws a shadow on it.
    let under = if laps { rise(0.80, 1.0, part) * near * 0.35 } else { 0.10 * (rise(0.90, 1.0, part) + rise(0.10, 0.0, part)) * near };
    // Two nails at each end and where a beam runs behind, and the rust that ran from them.
    let beam = (y / 0.9 - floor(y / 0.9) as f32 - 0.5) * 0.9;
    let (a, b) = ((part - 0.2).abs().min((part - 0.8).abs()) * wide, beam.abs());
    let nail = rise(0.007 + px.max(py) * 0.6, 0.002, a.hypot(b)) * seen(0.012, px.max(py) * 0.5);
    let rust = rise(0.014, 0.0, a) * if laps { rise(0.05, 0.0, b) } else { rise(0.3, 0.0, beam.abs()) * f32::from(beam < 0.0) } * near * 0.5;
    let c = mix(mix(c, [112.0, 72.0, 48.0], rust * piece), [70.0, 60.0, 52.0], nail * 0.85);
    (times(c, (0.78 + 0.4 * tone) * f.tone * (1.0 - 0.72 * gap) * (1.0 - under)), f.lean.map(|l| l * 0.55))
}
