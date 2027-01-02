//! The four kinds of guns with all that one sees of them from an arm's length, with `detailed`: generic shapes of their class and nobody's mark on them, made of
//! forms (gun_bodies.rs, gun_parts.rs) in the finish each has (finish.rs). All of it is said in the frame of the gun: x to its right, y up, z the way it points,
//! and its grip begins in the middle of that. Where the muzzle, the magazine and the fore end are is the same as in the plainer ones (people.rs), so that
//! hands, parts and rounds find them.

use std::sync::Arc;

use super::super::kit::{Parts, Piece, FOUR, GRIP, LAMP, LONGER, MAGAZINE, MUZZLE as AT_MUZZLE, QUICK, RAIL, SIGHT};
use super::form::Airs;
use super::gun_bodies::{body, end_of_magazine, magazine, magazine_of, Body, Dress, Goes, When, MAGS};
use super::gun_parts::{aside, beside, grip, muzzle, pull, sight, under};
use super::people::MUZZLE;
use super::solid::{add, frame, mul, paint, unit, Heap, Kind, Paint, V};

/// Blackened steel, what shows where it is worn, hard plastic, rubber.
pub const STEEL: V = [50.0, 51.0, 54.0];
pub const BARE: V = [150.0, 148.0, 142.0];
pub const POLY: V = [47.0, 48.0, 50.0];
pub const RUBBER: V = [38.0, 37.0, 36.0];
/// Empty cases are thrown out to the right for so many steps; the bolt is back in the first two.
pub const THROWN_FOR: u32 = 9;

pub fn steel(c: V, seed: u32) -> Paint {
    Paint { c2: BARE, seed, ..paint(Kind::Steel, c) }
}

pub fn of(kind: Kind, c: V, seed: u32) -> Paint {
    Paint { seed, ..paint(kind, c) }
}

/// Something that is built in a frame of its own, and how wide a point of the picture is there.
pub struct Bench<'a> {
    pub all: &'a mut Heap,
    pub o: V,
    pub axes: [V; 3],
    pub point: f32,
}

impl Bench<'_> {
    pub fn at(&self, x: f32, y: f32, z: f32) -> V {
        add(self.o, self.way([x, y, z]))
    }

    pub fn way(&self, v: V) -> V {
        add(add(mul(self.axes[0], v[0]), mul(self.axes[1], v[1])), mul(self.axes[2], v[2]))
    }

    /// Whether marks of this size can be seen from here.
    pub fn near(&self, size: f32) -> bool {
        self.point < size
    }

    pub fn cube(&mut self, o: V, half: V, c: Paint) {
        let o = self.at(o[0], o[1], o[2]);
        self.all.cube(o, half, self.axes, c);
    }

    /// Turned: `fore` and `up` in the frame of the bench.
    pub fn cube_to(&mut self, o: V, half: V, fore: V, up: V, c: Paint) {
        let (o, axes) = (self.at(o[0], o[1], o[2]), frame(self.way(fore), self.way(up)));
        self.all.cube(o, half, axes, c);
    }

    pub fn drum(&mut self, a: V, b: V, r: f32, c: Paint) {
        // What is thinner than half of a point is drawn as if it were that: a barrel does not go out from afar.
        let r = if self.all.fine { r } else { r.max(self.point * 0.42) };
        let (a, b) = (self.at(a[0], a[1], a[2]), self.at(b[0], b[1], b[2]));
        self.all.drum(a, b, r, c);
    }

    pub fn limb(&mut self, a: V, b: V, ra: f32, rb: f32, c: Paint) {
        let (a, b) = (self.at(a[0], a[1], a[2]), self.at(b[0], b[1], b[2]));
        self.all.limb(a, b, ra, rb, c);
    }

    pub fn ball(&mut self, o: V, half: V, c: Paint) {
        let o = self.at(o[0], o[1], o[2]);
        self.all.ball(o, half, self.axes, c);
    }

    /// A plate of an outline that bulges everywhere, said by its corners (z, y) from above round to the front or the other way, `half` thick to each side,
    /// with its long edges taken off by `bevel`.
    pub fn plate(&mut self, x: f32, outline: &[(f32, f32)], half: f32, bevel: f32, c: Paint) {
        self.plate_in([0.0; 3], [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], x, outline, half, bevel, c);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn plate_in(&mut self, o: V, axes: [V; 3], x: f32, outline: &[(f32, f32)], half: f32, bevel: f32, c: Paint) {
        let n = outline.len() as f32;
        let (mz, my) = outline.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
        let mut planes: Vec<(V, f32)> = vec![([1.0, 0.0, 0.0], x + half), ([-1.0, 0.0, 0.0], half - x)];
        let cut = std::f32::consts::FRAC_1_SQRT_2;
        for (i, a) in outline.iter().enumerate() {
            let b = outline[(i + 1) % outline.len()];
            let (dz, dy) = (b.0 - a.0, b.1 - a.1);
            let long = dz.hypot(dy).max(1e-6);
            let (mut nz, mut ny) = (dy / long, -dz / long);
            if nz * (a.0 - mz) + ny * (a.1 - my) < 0.0 {
                (nz, ny) = (-nz, -ny);
            }
            let high = nz * a.0 + ny * a.1;
            planes.push(([0.0, ny, nz], high));
            if bevel > 0.0 && self.near(bevel * 3.0) {
                for s in [-1.0f32, 1.0] {
                    planes.push(([s * cut, ny * cut, nz * cut], (high + half + s * x - bevel) * cut));
                }
            }
        }
        let range = |of: &dyn Fn(&(f32, f32)) -> f32| outline.iter().map(of).fold((f32::INFINITY, f32::NEG_INFINITY), |r, v| (r.0.min(v), r.1.max(v)));
        let ((z0, z1), (y0, y1)) = (range(&|p| p.0), range(&|p| p.1));
        let out = axes.map(|a| self.way(a));
        let at = self.at(o[0], o[1], o[2]);
        self.all.block(at, out, planes, [x - half, y0, z0], [x + half, y1, z1], c);
    }
}

/// What a gun does just now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cycle {
    /// Steps since its last shot, if that was just now.
    pub since: Option<u32>,
    /// The magazine is out of it.
    pub empty: bool,
    /// How far the bolt is held back, and the handle that does not go with it: 0 shut, 1 all the way.
    pub bolt: f32,
    pub handle: f32,
    /// How long its magazine is, of the common one; 0: as its parts say.
    pub length: f32,
}

/// A sling of webbing that hangs in a bow from behind to before, on its left.
fn sling(b: &mut Bench, from: V, to: V, sag: f32, c: Paint) {
    if !b.near(0.02) {
        return;
    }
    b.all.fine = true;
    const N: usize = 6;
    let at = |k: usize| { let t = k as f32 / N as f32; [from[0] + (to[0] - from[0]) * t - 0.014 * 4.0 * t * (1.0 - t), from[1] + (to[1] - from[1]) * t - sag * 4.0 * t * (1.0 - t), from[2] + (to[2] - from[2]) * t] };
    for k in 0..N {
        let (a, z) = (at(k), at(k + 1));
        let (p, q, side) = (b.at(a[0], a[1], a[2]), b.at(z[0], z[1], z[2]), b.axes[0]);
        b.all.flat_limb(p, q, 0.0115, 0.0115, super::solid::cross(side, super::solid::sub(q, p)), 0.16, c);
    }
    b.all.fine = false;
}

/// Empty cases of the last shots on their way out to the right, turning.
fn cases(b: &mut Bench, half: f32, y: f32, z: f32, since: Option<u32>) {
    let Some(k) = since.filter(|k| *k < THROWN_FOR && b.near(0.012)) else { return };
    b.all.fine = true;
    let t = (k as f32 + 0.4) * super::super::STEP_S;
    // About three metres a second out, a little up and back, then it falls.
    let fall = [0.0, -4.9 * t * t, 0.0];
    let p = add(add(b.at(half + 0.01 + 3.0 * t, y + 1.1 * t, z - 0.7 * t), fall), [0.0; 3]);
    let (s, c) = (t * 42.0).sin_cos();
    let way = b.way(unit([0.3 * s, s * 0.8, c]));
    b.all.drum(add(p, mul(way, -0.019)), add(p, mul(way, 0.012)), 0.0052, of(Kind::Brass, [206.0, 158.0, 78.0], 2));
    b.all.drum(add(p, mul(way, 0.011)), add(p, mul(way, 0.019)), 0.0036, of(Kind::Brass, [196.0, 146.0, 70.0], 2));
    b.all.fine = false;
}

/// From nearer than this (a point of the picture, in metres) corners are darker than what is open to the sky, and the small parts are there.
const CLOSE: f32 = 0.0075;

/// What each part of this one gun looks like. `odd`: which of its kind it is.
fn finish(gun: usize, odd: u64, dress: Dress) -> Paint {
    let seed = odd as u32;
    let of = |kind: Kind, c: V, c2: V, rubbed: f32, seed: u32| Paint { c2, c3: [rubbed * 255.0; 3], seed, ..paint(kind, c) };
    let light: V = [168.0, 168.0, 166.0];
    let shell: V = match gun {
        0 => [[62.0, 63.0, 66.0], [134.0, 117.0, 89.0], [82.0, 86.0, 68.0]][(odd % 3) as usize],
        2 => [[62.0, 63.0, 66.0], [55.0, 57.0, 59.0], [82.0, 84.0, 69.0]][(odd % 3) as usize],
        _ => [62.0, 63.0, 66.0],
    };
    let wood: V = [[118.0, 74.0, 44.0], [102.0, 58.0, 36.0], [132.0, 88.0, 54.0]][(odd >> 4 & 255) as usize % 3];
    match dress {
        // The two halves of a gun come out of two baths: never quite the same black.
        Dress::Upper => of(if gun == 3 { Kind::Phosphate } else { Kind::Anodised }, if gun == 3 { [76.0, 76.0, 76.0] } else { [72.0, 73.0, 77.0] }, if gun == 3 { BARE } else { light }, 1.0, seed),
        Dress::Lower => match gun {
            1 => of(Kind::Blued, [64.0, 65.0, 70.0], BARE, 1.0, seed ^ 7),
            2 => of(Kind::Moulded, [58.0, 59.0, 62.0], light, 1.0, seed ^ 7),
            3 => of(Kind::Phosphate, [71.0, 71.0, 71.0], BARE, 1.0, seed ^ 7),
            _ => of(Kind::Anodised, [80.0, 79.0, 79.0], light, 1.0, seed ^ 7),
        },
        Dress::Steel => of(Kind::Phosphate, [74.0, 74.0, 75.0], BARE, 0.9, seed ^ 3),
        Dress::Blued => of(Kind::Blued, if gun == 1 { [56.0, 57.0, 62.0] } else { [64.0, 65.0, 68.0] }, BARE, 0.6, seed ^ 5),
        Dress::Bright => of(Kind::Bright, [138.0, 135.0, 128.0], BARE, 1.0, seed ^ 9),
        Dress::Shell => of(Kind::Moulded, shell, light, 1.0, seed ^ 11),
        Dress::Hold => match gun {
            1 if odd >> 7 & 1 == 0 => of(Kind::Oiled, mul(wood, 0.94), [1.25, 0.0, 0.0], 1.0, seed ^ 2),
            1 => of(Kind::Moulded, [92.0, 44.0, 30.0], light, 1.0, seed ^ 2),
            3 => of(Kind::Stipple, [62.0, 63.0, 66.0], light, 1.0, seed ^ 2),
            _ => of(Kind::Stipple, shell, light, 1.0, seed ^ 2),
        },
        Dress::Wood => match gun {
            3 if odd % 2 == 1 => of(Kind::Moulded, [84.0, 88.0, 68.0], light, 1.0, seed ^ 1),
            3 => of(Kind::Oiled, mul(wood, 0.88), [0.0; 3], 1.0, seed ^ 1),
            _ => of(Kind::Oiled, wood, [0.0; 3], 1.0, seed ^ 1),
        },
        Dress::Pad => of(Kind::Pad, [34.0, 33.0, 32.0], light, 1.0, seed),
        Dress::Hole => of(Kind::Hole, [9.0, 9.0, 10.0], light, 1.0, 1),
        Dress::White => of(Kind::Moulded, [190.0, 188.0, 180.0], light, 1.0, 1),
        Dress::Red => of(Kind::Moulded, [168.0, 40.0, 32.0], light, 1.0, 1),
        Dress::Black => of(Kind::Anodised, [68.0, 69.0, 72.0], light, 0.7, 15),
        Dress::Grey => of(Kind::Phosphate, [92.0, 92.0, 92.0], BARE, 0.8, 16),
        Dress::Lens => of(Kind::Glassy, [150.0, 96.0, 74.0], light, 1.0, 1),
    }
}

/// What a lens of each sight throws back: its coat.
fn coat(kind: u8) -> V {
    [[150.0, 96.0, 74.0], [176.0, 62.0, 52.0], [116.0, 150.0, 190.0], [150.0, 108.0, 60.0], [96.0, 92.0, 160.0], [158.0, 92.0, 62.0], [84.0, 96.0, 176.0]][kind as usize % 7]
}

/// Makes every form there is, aside from whatever goes on: the first look at a gun would have to wait for it else. It does nothing the second time.
pub fn made_ready() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        // Should no thread be had, each is made when it is first looked at, as ever.
        let _ = std::thread::Builder::new().name("guns".into()).spawn(make_all);
    });
}

fn make_all() {
    super::gloves::at_the_grip();
    super::gloves::at_the_fore_end();
    super::gloves::sleeve();
    super::gloves::upper_sleeve();
    for gun in 0..4 {
        (body(gun), magazine(gun, false), magazine(gun, true));
        (1..=3).for_each(|k| { muzzle(k, gun); });
    }
    (1..=6).for_each(|k| { sight(k); });
    (1..=3).for_each(|k| { grip(k); });
    (1..=2).for_each(|k| { aside(k); });
    pull();
    for (thumb, shut) in [(1.0, true), (-1.0, true), (1.0, false), (-1.0, false)] {
        super::gloves::free(thumb, shut);
    }
}

/// Everything that is on a gun, and where.
fn all_on(gun: usize, parts: Parts, scope: bool, empty: bool) -> Vec<(&'static Body, V, usize)> {
    let p = parts.0;
    let here = [0.0; 3];
    let kind = if p[SIGHT] == 0 && scope { FOUR } else { p[SIGHT] };
    let mag = (!empty).then(|| (magazine(gun, p[MAGAZINE] == LONGER), here, MAGAZINE));
    let loop_ = (p[MAGAZINE] == QUICK && !empty).then(|| (pull(), end_of_magazine(gun, false), 9));
    [mag, sight(kind).map(|b| (b, here, SIGHT)), muzzle(p[AT_MUZZLE], gun).map(|b| (b, here, AT_MUZZLE)), grip(p[GRIP]).map(|b| (b, under(gun), GRIP)), aside(p[RAIL]).map(|b| (b, beside(gun), RAIL)), loop_].into_iter().flatten().collect()
}

fn airs(gun: usize, parts: Parts, scope: bool, empty: bool, point: f32) -> Arc<Airs> {
    if point > CLOSE {
        return Arc::default();
    }
    let bare = parts.0[SIGHT] == 0 && !scope;
    let own = body(gun);
    Arc::new(Airs { all: [Some(own.air.clone()), if bare { own.bare.clone() } else { own.sighted.clone() }].into_iter().flatten().map(|a| (a, [0.0; 3])).chain(all_on(gun, parts, scope, empty).into_iter().map(|(b, at, _)| (b.air.clone(), at))).collect() })
}

/// Which of its parts are there, and how the gun stands.
struct Sets<'a> {
    bare: bool,
    open: bool,
    stock: bool,
    lit: bool,
    back: f32,
    handle: f32,
    airs: &'a Arc<Airs>,
}

fn puts(b: &mut Bench, body: &Body, at: V, sets: &Sets, dress: &dyn Fn(Dress) -> Paint) {
    for p in &body.pieces {
        let there = match p.when { When::Always => true, When::Bare => sets.bare, When::Sighted => !sets.bare, When::Open => sets.open, When::Closed => !sets.open, When::Lit => sets.lit, When::Unlit => !sets.lit, When::Stock => sets.stock };
        if !there || b.point > p.until {
            continue;
        }
        let o = match p.goes { Goes::Bolt => add(at, [0.0, 0.0, -0.048 * sets.back]), Goes::Handle => add(at, [0.0, 0.0, -0.048 * sets.handle]), Goes::Still => at };
        let o = b.at(o[0], o[1], o[2]);
        let small = b.all.fine;
        b.all.fine = small || p.until < 1.0;
        b.all.made(o, b.axes, &p.form, sets.airs, dress(p.dress));
        b.all.fine = small;
    }
}

/// A gun by its grip, the way it points and what is up for it, as [`super::people::rifle`] has it. `scope`: there is a sight that makes larger on it, which
/// is the one of its parts, or the four power one where they name none.
#[allow(clippy::too_many_arguments)]
pub fn rifle(all: &mut Heap, o: V, dir: V, up: V, gun: u8, parts: Parts, scope: bool, odd: u64, point: f32, does: Cycle, slung: bool) {
    whole(all, o, dir, up, gun, parts, scope, odd, point, does, slung, true);
}

/// The same before the camera on his chest: the butt is beside the glass and behind it.
#[allow(clippy::too_many_arguments)]
pub fn rifle_before_him(all: &mut Heap, o: V, dir: V, up: V, gun: u8, parts: Parts, scope: bool, odd: u64, point: f32, does: Cycle) {
    whole(all, o, dir, up, gun, parts, scope, odd, point, does, false, true);
}

#[allow(clippy::too_many_arguments)]
fn whole(all: &mut Heap, o: V, dir: V, up: V, gun: u8, parts: Parts, scope: bool, odd: u64, point: f32, does: Cycle, slung: bool, stock: bool) {
    let g = gun as usize % 4;
    let small = std::mem::replace(&mut all.fine, false);
    let b = &mut Bench { all, o, axes: frame(dir, up), point };
    let airs = airs(g, parts, scope, does.empty, point);
    let sets = Sets { bare: parts.0[SIGHT] == 0 && !scope, open: parts.0[AT_MUZZLE] == 0, stock, lit: false, back: match does.since { Some(0) => 1.0, Some(1) => 0.55, _ => 0.0f32 }.max(does.bolt), handle: does.handle, airs: &airs };
    let dress = |d: Dress| finish(g, odd, d);
    puts(b, body(g), [0.0; 3], &sets, &dress);
    if b.point > CLOSE {
        // What is thinner than half of a point is drawn as if it were that: a barrel does not go out from afar.
        let r = b.point * 0.42;
        if r > 0.009 {
            b.drum([0.0, 0.006, 0.20], [0.0, 0.006, MUZZLE[g]], r, steel(STEEL, 1));
        }
    }
    if !does.empty {
        let c = match g { 1 => None, 3 => Some(Paint { kind: Kind::Phosphate, ..finish(g, odd, Dress::Steel) }), _ => Some(Paint { c: if odd >> 9 & 1 == 0 { [68.0, 68.0, 69.0] } else { [122.0, 106.0, 80.0] }, ..finish(g, odd, Dress::Shell) }) };
        let length = if does.length > 0.0 { does.length } else if parts.0[MAGAZINE] == LONGER { super::gun_bodies::LONGER } else { 1.0 };
        puts(b, magazine_of(g, length), [0.0; 3], &sets, &|d| c.filter(|_| matches!(d, Dress::Shell | Dress::Blued)).unwrap_or_else(|| dress(d)));
    }
    if let Some(four) = sight(FOUR).filter(|_| scope && parts.0[SIGHT] == 0) {
        puts(b, four, [0.0; 3], &sets, &|d| if d == Dress::Lens { Paint { c: coat(FOUR), ..dress(d) } } else { dress(d) });
    }
    if slung {
        let straps = of(Kind::Nylon, [[58.0, 58.0, 56.0], [124.0, 108.0, 80.0], [76.0, 82.0, 60.0]][(odd >> 12) as usize % 3], odd as u32);
        let (from, to, sag) = [([-0.0215, -0.008, -0.076], [-0.0235, 0.004, 0.345], 0.105), ([-0.0195, -0.054, -0.245], [-0.0160, -0.018, 0.370], 0.090), ([-0.0160, 0.010, -0.100], [-0.0215, 0.012, 0.240], 0.085), ([-0.0060, -0.083, -0.240], [-0.0150, -0.016, 0.508], 0.090)][g];
        sling(b, from, to, sag, straps);
    }
    cases(b, 0.016, 0.016, 0.066, does.since);
    b.all.fine = small;
}

/// What is fixed to a gun, each where the plainer one has it (fittings.rs).
#[allow(clippy::too_many_arguments)]
pub fn fit(all: &mut Heap, o: V, dir: V, up: V, gun: u8, parts: Parts, lamp_on: bool, point: f32) {
    fixed(all, o, dir, up, gun, parts, lamp_on, point, false);
}

/// The same while the magazine is out: nothing hangs on it then.
#[allow(clippy::too_many_arguments)]
pub fn fit_without_magazine(all: &mut Heap, o: V, dir: V, up: V, gun: u8, parts: Parts, lamp_on: bool, point: f32) {
    let mut parts = parts;
    parts.0[MAGAZINE] = 0;
    fixed(all, o, dir, up, gun, parts, lamp_on, point, false);
}

/// The same by itself: no gun is there to keep the sky from it.
pub fn loose_part(all: &mut Heap, o: V, dir: V, up: V, gun: u8, parts: Parts, point: f32) {
    fixed(all, o, dir, up, gun, parts, false, point, true);
}

#[allow(clippy::too_many_arguments)]
fn fixed(all: &mut Heap, o: V, dir: V, up: V, gun: u8, parts: Parts, lamp_on: bool, point: f32, alone: bool) {
    if parts == Parts::default() {
        return;
    }
    let g = gun as usize % 4;
    let airs = if alone { Arc::new(Airs { all: all_on(g, parts, false, false).into_iter().filter(|p| p.2 != MAGAZINE).map(|(b, at, _)| (b.air.clone(), at)).collect() }) } else { airs(g, parts, parts.times() > 1.0, false, point) };
    let small = std::mem::replace(&mut all.fine, false);
    let b = &mut Bench { all, o, axes: frame(dir, up), point };
    let sets = Sets { bare: false, open: false, stock: true, lit: lamp_on, back: 0.0, handle: 0.0, airs: &airs };
    for (body, at, slot) in all_on(g, parts, false, false).into_iter().filter(|p| p.2 != MAGAZINE) {
        puts(b, body, at, &sets, &|d| {
            let own = finish(0, 0, d);
            match (slot, d) {
                (SIGHT, Dress::Lens) => Paint { c: coat(parts.0[SIGHT]), ..own },
                (RAIL, Dress::Lens) if parts.0[RAIL] == LAMP => paint(Kind::Lamp, [255.0, 252.0, 236.0]),
                (RAIL, Dress::Bright) => Paint { c: [226.0, 228.0, 230.0], ..finish(0, 0, Dress::Lens) },
                (RAIL, Dress::White) if parts.0[RAIL] == LAMP => Paint { c: [222.0, 200.0, 92.0], ..own },
                (RAIL, Dress::Lens) => Paint { c: [150.0, 60.0, 54.0], ..own },
                (RAIL, Dress::Red) => paint(Kind::Lamp, [220.0, 40.0, 30.0]),
                (RAIL, Dress::White) => Paint { c2: [40.0; 3], ..paint(Kind::Print, [196.0, 188.0, 130.0]) },
                (RAIL, Dress::Shell) => Paint { c: [116.0, 101.0, 77.0], ..own },
                (9, _) => of(Kind::Nylon, [112.0, 99.0, 74.0], 2),
                (GRIP, Dress::Hold) => Paint { c: [62.0, 63.0, 66.0], ..own },
                _ => own,
            }
        });
    }
    b.all.fine = small;
}

/// The magazine of this gun by itself, as it is taken out: from its upper end down along `down`, its front towards `fore`.
#[allow(clippy::too_many_arguments)]
pub fn loose_magazine(all: &mut Heap, top: V, down: V, fore: V, gun: u8, odd: u64, longer: bool, point: f32) {
    magazine_by_itself(all, top, down, fore, gun, odd, if longer { super::gun_bodies::LONGER } else { 1.0 }, point, true);
}

/// The same of any length, and with no rounds at its lips if it is empty.
#[allow(clippy::too_many_arguments)]
pub fn magazine_by_itself(all: &mut Heap, top: V, down: V, fore: V, gun: u8, odd: u64, length: f32, point: f32, rounds: bool) {
    let g = gun as usize % 4;
    let z = unit(super::solid::sub(fore, mul(down, super::solid::dot(fore, down))));
    let y = mul(unit(down), -1.0);
    let axes = [super::solid::cross(y, z), y, z];
    let m = &MAGS[g];
    let o = add(top, add(mul(y, -m.from.1), mul(z, -m.from.0)));
    let made = magazine_of(g, length);
    let airs = Arc::new(Airs { all: vec![(made.air.clone(), [0.0; 3])] });
    let sets = Sets { bare: true, open: true, stock: true, lit: false, back: 0.0, handle: 0.0, airs: &airs };
    let c = match g { 1 => finish(1, 3, Dress::Blued), 3 => finish(3, 3, Dress::Steel), _ => Paint { c: if odd >> 9 & 1 == 0 { [68.0, 68.0, 69.0] } else { [122.0, 106.0, 80.0] }, ..finish(g, 0, Dress::Shell) } };
    puts(&mut Bench { all, o, axes, point }, made, [0.0; 3], &sets, &|d| if d == Dress::Hole { finish(g, 0, d) } else { c });
    // The uppermost rounds look out of it.
    let b = &mut Bench { all, o: top, axes, point };
    let small = std::mem::replace(&mut b.all.fine, true);
    for (x, y) in [(0.0035, 0.003), (-0.0035, -0.002)].into_iter().filter(|_| rounds) {
        b.drum([x, y, -m.half.1 * 0.8], [x, y, m.half.1 * 0.35], 0.0055, of(Kind::Brass, [206.0, 158.0, 78.0], 2));
        b.limb([x, y, m.half.1 * 0.35], [x, y, m.half.1 * 0.85], 0.0045, 0.0015, of(Kind::Brass, [176.0, 104.0, 66.0], 2));
    }
    b.all.fine = small;
}

/// The gun he carries on his back, across it, and its strap over his shoulder.
pub fn on_the_back(all: &mut Heap, hips: V, neck: V, p: &Piece, odd: u64, point: f32) {
    let up = unit(super::solid::sub(neck, hips));
    let mid = add(super::solid::lerp(hips, neck, 0.62), [0.0, 0.0, -0.2]);
    let dir = unit(add(up, [0.55, 0.0, 0.0]));
    let from = add(mid, mul(dir, -0.12));
    rifle(all, from, dir, [0.0, 0.0, -1.0], p.gun, p.parts, p.parts.times() > 1.0, odd, point, Cycle::default(), false);
    fit(all, from, dir, [0.0, 0.0, -1.0], p.gun, p.parts, false, point);
}

#[cfg(test)]
mod tests {
    use super::super::super::kit::KINDS;
    use super::super::solid::{len, sub};
    use super::*;

    const AS_IT_LIES: [V; 3] = [[0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]];

    fn one(gun: u8, parts: Parts, point: f32, does: Cycle) -> Heap {
        let mut all = Heap::default();
        let [o, dir, up] = AS_IT_LIES;
        rifle(&mut all, o, dir, up, gun, parts, false, 5, point, does, true);
        fit(&mut all, o, dir, up, gun, parts, false, point);
        all
    }

    #[test]
    fn every_gun_ends_where_the_rules_have_its_muzzle_and_no_solid_is_turned_inside_out() {
        for gun in 0..4u8 {
            let all = one(gun, Parts::default(), 0.0, Cycle::default());
            let end = all.all.iter().flat_map(|s| s.ends).map(|(p, _)| p[2]).fold(0.0, f32::max);
            assert!((end - MUZZLE[gun as usize]).abs() < 0.012, "gun {gun}: {end}");
            // Each of them is met by a line through its own middle from one side or another: an outline that is not round all about would have none. What is
            // made in the workshop may be open in its middle; of that form.rs asks every piece.
            for (i, s) in all.all.iter().enumerate().filter(|(_, s)| s.air.is_none()) {
                let mid = mul(add(s.ends[0].0, s.ends[1].0), 0.5);
                let met = (0..26).any(|k| { let a = k as f32 * 0.77; let d = unit([a.sin(), (k as f32 * 1.3).cos() * 0.7, a.cos()]); s.meets(sub(mid, mul(d, 2.0)), d).is_some() });
                assert!(met, "gun {gun}, solid {i}: {:?}", s.paint.kind);
            }
        }
    }

    #[test]
    fn from_afar_there_is_less_of_it_and_it_is_as_long() {
        for gun in 0..4u8 {
            let count = |point: f32| one(gun, Parts::default(), point, Cycle::default()).all.len();
            assert!(count(0.0008) > 18 && count(0.02) < count(0.0008) * 3 / 4, "gun {gun}: {} and {}", count(0.0008), count(0.02));
            let long = |point: f32| one(gun, Parts::default(), point, Cycle::default()).all.iter().flat_map(|s| s.ends).map(|(p, _)| p[2]).fold((0.0f32, 0.0f32), |r, z| (r.0.min(z), r.1.max(z)));
            let (near, far) = (long(0.0008), long(0.02));
            assert!((near.0 - far.0).abs() < 0.012 && (near.1 - far.1).abs() < 0.012, "gun {gun}: {near:?} and {far:?}");
        }
    }

    #[test]
    fn a_shot_drives_the_bolt_back_and_throws_a_case_that_falls() {
        let brass = |since: Option<u32>| one(0, Parts::default(), 0.001, Cycle { since, ..Cycle::default() }).all.iter().filter(|s| s.paint.kind == Kind::Brass).map(|s| s.ends[0].0).next();
        assert!(brass(None).is_none() && brass(Some(THROWN_FOR)).is_none());
        let (early, late) = (brass(Some(0)).unwrap(), brass(Some(8)).unwrap());
        assert!(late[0] > early[0] + 0.5 && len(sub(late, early)) < 1.5);
    }

    #[test]
    fn every_part_adds_something_to_every_gun_and_stays_near_it() {
        for gun in 0..4u8 {
            for (slot, kinds) in KINDS.iter().enumerate() {
                for kind in 1..=*kinds {
                    let mut all = Heap::default();
                    fit(&mut all, [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], gun, Parts::default().with(slot, kind), false, 0.001);
                    assert!(slot == SIGHT && kind == FOUR || slot == MAGAZINE && kind == LONGER || !all.all.is_empty(), "slot {slot} kind {kind}");
                    assert!(all.all.iter().flat_map(|s| s.ends).all(|(p, _)| p[0].abs() < 0.06 && (-0.3..0.13).contains(&p[1]) && (-0.16..0.9).contains(&p[2])), "gun {gun} slot {slot} kind {kind}");
                }
            }
        }
    }

    /// Every form that is made for a gun: nothing of it is inside out, and no line comes into it by a seam.
    #[test]
    fn every_form_of_every_gun_is_shut_and_looks_out() {
        use super::super::gun_bodies::body;
        for gun in 0..4usize {
            let mut all: Vec<&Body> = vec![body(gun), magazine(gun, false), magazine(gun, true)];
            all.extend((1..=3).filter_map(|k| muzzle(k, gun)));
            if gun == 0 {
                all.extend((1..=6).filter_map(sight).chain((1..=3).filter_map(grip)).chain((1..=2).filter_map(aside)).chain([pull()]));
            }
            for (n, form) in all.iter().flat_map(|b| &b.pieces).map(|p| &p.form).enumerate() {
                let (mut in_, mut out) = (0, 0);
                // The sun of all pieces, each as large as it is and looking its own way, is nothing for a shut skin.
                let sum = form.leans();
                assert!(len(sum) < 1e-6 + 2e-3 * form.skin(), "gun {gun}, form {n}: {sum:?} of {}", form.skin());
                for k in 0..form.pieces().min(400) {
                    let (p, n) = form.some(k * 7);
                    match form.meets(add(p, mul(n, 2e-4)), mul(n, -1.0), f32::INFINITY) { Some(h) if h.0 < 3e-4 => in_ += 1, _ => out += 1 }
                }
                assert!(out * 50 <= in_, "gun {gun}, form {n}: {in_} found and {out} not");
            }
        }
    }

    /// The tube of the four power scope is there only for who has that one, or a scope and no part that says which.
    #[test]
    fn one_gun_wears_one_sight() {
        let lenses = |kind: u8, scope: bool| {
            let mut all = Heap::default();
            let parts = Parts::default().with(SIGHT, kind);
            rifle(&mut all, [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 0, parts, scope, 5, 0.001, Cycle::default(), false);
            fit(&mut all, [0.0; 3], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], 0, parts, false, 0.001);
            all.all.iter().filter(|s| s.paint.kind == Kind::Glassy).count()
        };
        assert_eq!([lenses(0, false), lenses(0, true)], [0, 1]);
        for kind in 1..=KINDS[SIGHT] {
            assert_eq!(lenses(kind, parts_make_larger(kind)), 1, "sight {kind}");
        }
    }

    fn parts_make_larger(kind: u8) -> bool {
        Parts::default().with(SIGHT, kind).times() > 1.0
    }
}
