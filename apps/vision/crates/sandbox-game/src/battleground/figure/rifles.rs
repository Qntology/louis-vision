//! The four kinds of guns with all that one sees of them from an arm's length, with `detailed`: generic shapes of their class and nobody's mark on them. All
//! of it is said in the frame of the gun: x to its right, y up, z the way it points, and its grip begins in the middle of that. Where the muzzle, the
//! magazine and the fore end are is the same as in the plainer ones (people.rs), so that hands, parts and rounds find them.

use super::super::kit::{Parts, Piece, DOT, FOUR, GRIP, HOLO, LAMP, LONGER, MAGAZINE, MUZZLE as AT_MUZZLE, QUICK, RAIL, SIGHT, SIX, THREE, TWO};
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

    /// A fore end: eight-sided, `half` wide and high, from one end to the other.
    pub fn eight(&mut self, y: f32, z: [f32; 2], half: [f32; 2], bevel: f32, c: Paint) {
        let mut planes = vec![([0.0, 0.0, 1.0], z[1]), ([0.0, 0.0, -1.0], -z[0]), ([1.0, 0.0, 0.0], half[0]), ([-1.0, 0.0, 0.0], half[0]), ([0.0, 1.0, 0.0], y + half[1]), ([0.0, -1.0, 0.0], half[1] - y)];
        let cut = std::f32::consts::FRAC_1_SQRT_2;
        for (s, t) in [(1.0f32, 1.0f32), (-1.0, 1.0), (1.0, -1.0), (-1.0, -1.0)] {
            planes.push(([s * cut, t * cut, 0.0], (half[0] + half[1] + t * y - bevel) * cut));
        }
        let o = self.o;
        self.all.block(o, self.axes, planes, [-half[0], y - half[1], z[0]], [half[0], y + half[1], z[1]], c);
    }
}

/// What a gun does just now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cycle {
    /// Steps since its last shot, if that was just now.
    pub since: Option<u32>,
    /// The magazine is out of it.
    pub empty: bool,
}

/// Where the magazine of each gun goes: its middle above and below, how wide and how deep it is.
struct Mag {
    from: (f32, f32),
    to: (f32, f32),
    /// How much it bends.
    bends: f32,
    half: [f32; 2],
    pieces: usize,
}

const MAGS: [Mag; 4] = [
    Mag { from: (0.096, -0.034), to: (0.118, -0.172), bends: 0.012, half: [0.0115, 0.030], pieces: 4 },
    Mag { from: (0.100, -0.026), to: (0.158, -0.186), bends: 0.026, half: [0.0130, 0.031], pieces: 5 },
    Mag { from: (0.121, -0.030), to: (0.127, -0.212), bends: 0.000, half: [0.0135, 0.022], pieces: 2 },
    Mag { from: (0.091, -0.030), to: (0.096, -0.112), bends: 0.000, half: [0.0120, 0.036], pieces: 2 },
];

/// The magazine of a gun in the frame of the bench. `longer`: one that holds more.
fn magazine(b: &mut Bench, gun: usize, c: Paint, longer: bool) {
    let m = &MAGS[gun];
    let more = if longer { 1.32 } else { 1.0 };
    let along = |t: f32| (m.from.0 + (m.to.0 - m.from.0) * t - m.bends * 4.0 * t * (1.0 - t), m.from.1 + (m.to.1 - m.from.1) * t);
    let n = m.pieces;
    for k in 0..n {
        let (a, z) = (along(k as f32 / n as f32 * more), along((k + 1) as f32 / n as f32 * more));
        let down = unit([0.0, z.1 - a.1, z.0 - a.0]);
        let (mid, long) = ((0.5 * (a.0 + z.0), 0.5 * (a.1 + z.1)), (z.0 - a.0).hypot(z.1 - a.1));
        b.cube_to([0.0, mid.1, mid.0], [m.half[0], m.half[1], long / 2.0 + 0.0025], down, [0.0, 0.0, 1.0], c);
        if b.near(0.006) {
            b.all.fine = true;
            // Ribs pressed into its sides, and the seam at its back.
            for s in [-0.5f32, 0.35] {
                let at = [0.0, mid.1 - down[2] * m.half[1] * s, mid.0 + down[1].abs() * m.half[1] * s];
                b.cube_to(at, [m.half[0] + 0.0011, 0.0032, long / 2.0 + 0.001], down, [0.0, 0.0, 1.0], Paint { c: mul(c.c, 1.12), ..c });
            }
            b.all.fine = false;
        }
    }
    let (end, last) = (along(more), along(more * (1.0 - 1.0 / n as f32)));
    let down = unit([0.0, end.1 - last.1, end.0 - last.0]);
    b.all.fine = true;
    b.cube_to([0.0, end.1, end.0], [m.half[0] + 0.002, m.half[1] + 0.003, 0.0045], down, [0.0, 0.0, 1.0], Paint { c: mul(c.c, 0.85), ..c });
    b.all.fine = false;
}

/// The grip, the trigger and the guard before it.
fn grip(b: &mut Bench, c: Paint, black: Paint, guard: f32) {
    b.plate(0.0, &[(0.006, -0.022), (-0.036, -0.022), (-0.067, -0.106), (-0.061, -0.113), (-0.025, -0.113), (-0.013, -0.104)], 0.0135, 0.006, c);
    b.all.fine = true;
    if b.near(0.012) {
        for (p, q) in [((-0.036, 0.004), (-0.061, 0.010)), ((-0.061, 0.010), (-0.062, guard - 0.012)), ((-0.062, guard - 0.012), (-0.034, guard))] {
            b.limb([0.0, p.0, p.1], [0.0, q.0, q.1], 0.0034, 0.0034, black);
        }
        b.limb([0.0, -0.030, 0.021], [0.0, -0.043, 0.024], 0.0036, 0.0030, black);
        b.limb([0.0, -0.043, 0.024], [0.0, -0.053, 0.030], 0.0030, 0.0024, black);
    }
    b.all.fine = false;
}

/// Pins and screws that go through it.
fn pins(b: &mut Bench, half: f32, all: &[(f32, f32, f32)], c: Paint) {
    if !b.near(0.0045) {
        return;
    }
    b.all.fine = true;
    for (z, y, r) in all {
        b.drum([-half - 0.0008, *y, *z], [half + 0.0008, *y, *z], *r, c);
        if b.near(0.0016) {
            b.cube([half + 0.0008, *y, *z], [0.0003, r * 0.72, r * 0.16], of(Kind::Poly, [16.0; 3], 1));
        }
    }
    b.all.fine = false;
}

/// The hole where the empty ones come out, and the bolt in it. `back`: 0 shut, 1 all the way back.
fn port(b: &mut Bench, half: f32, y: f32, z: [f32; 2], high: f32, back: f32) {
    b.all.fine = true;
    b.cube([half, y, (z[0] + z[1]) / 2.0], [0.0006, high, (z[1] - z[0]) / 2.0], of(Kind::Poly, [15.0, 15.0, 16.0], 1));
    let from = z[0] + 0.002;
    let to = z[1] - 0.003 - back * (z[1] - z[0]) * 0.72;
    b.cube([half + 0.0006, y, (from + to) / 2.0], [0.0006, high * 0.78, (to - from) / 2.0], Paint { c2: [196.0, 194.0, 188.0], ..steel([126.0, 125.0, 122.0], 4) });
    b.all.fine = false;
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

/// A rail with its teeth over the gun.
fn rail(b: &mut Bench, y: f32, z: [f32; 2]) {
    let c = Paint { c2: BARE, ..paint(Kind::Rail, [44.0, 45.0, 48.0]) };
    b.cube([0.0, y, (z[0] + z[1]) / 2.0], [0.0105, 0.0035, (z[1] - z[0]) / 2.0], c);
    if b.near(0.0022) {
        b.all.fine = true;
        let n = ((z[1] - z[0]) / 0.0204) as i32;
        for k in 0..n {
            b.cube([0.0, y + 0.0045, z[0] + 0.0076 + 0.0204 * k as f32], [0.0105, 0.0022, 0.0058], steel([46.0, 47.0, 50.0], 3));
        }
        b.all.fine = false;
    }
}

/// Slots cut into a fore end: dark, a hair proud of it.
fn slots(b: &mut Bench, x: f32, y: &[f32], z: [f32; 2], each: f32, half: [f32; 2]) {
    if !b.near(0.010) {
        return;
    }
    b.all.fine = true;
    let hole = of(Kind::Poly, [15.0, 15.0, 16.0], 1);
    let n = ((z[1] - z[0]) / each) as i32;
    for (k, y) in (0..n).flat_map(|k| y.iter().map(move |y| (k, *y))) {
        let at = z[0] + (k as f32 + 0.5) * each;
        b.cube([0.0, y, at], [x + 0.0005, half[0], half[1]], hole);
    }
    b.all.fine = false;
}

/// The end of the barrel: a cage with slots, and the hole in it.
fn cage(b: &mut Bench, y: f32, end: f32, long: f32, r: f32, slots: usize, c: Paint) {
    b.drum([0.0, y, end - long], [0.0, y, end], r, c);
    b.all.fine = true;
    if b.near(0.005) {
        let dark = of(Kind::Poly, [14.0; 3], 1);
        for k in 0..slots {
            let (s, t) = (k as f32 * std::f32::consts::TAU / slots as f32 + 0.3).sin_cos();
            let out = b.way([s, t, 0.0]);
            let o = add(b.at(0.0, y, end - long * 0.45), mul(out, r));
            let axes = frame(out, b.axes[2]);
            b.all.cube(o, [0.0017, long * 0.34, 0.0006], axes, dark);
        }
        b.drum([0.0, y, end], [0.0, y, end + 0.0006], r * 0.5, dark);
    }
    b.all.fine = false;
}

/// A gun by its grip, the way it points and what is up for it, as [`super::people::rifle`] has it. `bare`: nothing is fixed to its rail for the eye.
#[allow(clippy::too_many_arguments)]
pub fn rifle(all: &mut Heap, o: V, dir: V, up: V, gun: u8, parts: Parts, scope: bool, odd: u64, point: f32, does: Cycle, slung: bool) {
    let g = gun as usize % 4;
    let seed = odd as u32;
    let small = all.fine;
    all.fine = false;
    let b = &mut Bench { all, o, axes: frame(dir, up), point };
    let black = steel([STEEL, [56.0, 54.0, 52.0], [46.0, 47.0, 49.0], [60.0, 60.0, 57.0]][g], seed);
    let back = match does.since { Some(0) => 1.0, Some(1) => 0.55, _ => 0.0 };
    let bare = parts.0[SIGHT] == 0 && !scope;
    let brown = |k: u64| [[136.0, 84.0, 48.0], [122.0, 70.0, 38.0], [150.0, 98.0, 58.0]][(odd >> k & 255) as usize % 3];
    let straps = of(Kind::Nylon, [[58.0, 58.0, 56.0], [124.0, 108.0, 80.0], [76.0, 82.0, 60.0]][(odd >> 12) as usize % 3], seed);
    let end = MUZZLE[g];
    let bolt = Paint { c: mul(black.c, 1.1), ..black };
    match g {
        0 => {
            let dress = [POLY, [136.0, 118.0, 88.0], [84.0, 88.0, 68.0]][(odd % 3) as usize];
            let (shell, held) = (of(Kind::Poly, dress, seed), of(Kind::Grip, dress, seed));
            // Two shells of light metal one over the other, and the well of the magazine.
            b.plate(0.0, &[(-0.070, 0.002), (-0.070, 0.028), (-0.060, 0.0345), (0.166, 0.0345), (0.166, -0.002), (-0.040, -0.002)], 0.0155, 0.0045, black);
            b.plate(0.0, &[(-0.070, 0.001), (0.128, 0.001), (0.126, -0.022), (-0.030, -0.028), (-0.058, -0.022), (-0.070, -0.012)], 0.0138, 0.003, black);
            b.plate(0.0, &[(0.060, 0.0), (0.129, 0.0), (0.131, -0.043), (0.066, -0.040)], 0.0146, 0.003, black);
            rail(b, 0.0375, [-0.062, 0.372]);
            // The fore end stands free about the barrel.
            b.eight(0.006, [0.169, 0.380], [0.0225, 0.0265], 0.0125, shell);
            slots(b, 0.0225, &[0.006], [0.185, 0.372], 0.047, [0.0042, 0.0165]);
            slots(b, 0.0172, &[0.0225, -0.0105], [0.185, 0.372], 0.047, [0.0016, 0.0165]);
            b.drum([0.0, 0.006, 0.380], [0.0, 0.006, end - 0.055], 0.0088, black);
            b.cube([0.0, 0.008, 0.402], [0.0105, 0.0125, 0.0120], black);
            cage(b, 0.006, end, 0.052, 0.0112, 5, black);
            // The tube of the spring, the stock that slides on it, and its rubber.
            b.drum([0.0, 0.004, -0.235], [0.0, 0.004, -0.068], 0.0145, black);
            b.plate(0.0, &[(-0.284, 0.030), (-0.158, 0.030), (-0.132, 0.019), (-0.128, -0.012), (-0.284, -0.034)], 0.0175, 0.008, shell);
            b.plate(0.0, &[(-0.284, -0.018), (-0.196, -0.018), (-0.262, -0.082), (-0.284, -0.082)], 0.0125, 0.004, shell);
            b.cube([0.0, -0.025, -0.290], [0.0155, 0.057, 0.0060], of(Kind::Tread, RUBBER, seed));
            grip(b, held, black, 0.062);
            port(b, 0.0156, 0.014, [0.030, 0.090], 0.0088, back);
            b.all.fine = true;
            if b.near(0.008) {
                // The lid under the hole, the wedge behind it, the knob that shuts the bolt, the handle at the back and the levers.
                b.cube([0.0172, 0.002, 0.060], [0.0012, 0.0032, 0.030], black);
                b.plate(0.0160, &[(0.008, 0.006), (0.026, 0.006), (0.026, 0.022), (0.016, 0.022)], 0.0050, 0.0, black);
                b.drum([0.014, 0.012, -0.030], [0.0245, 0.016, -0.041], 0.0052, black);
                b.cube([0.0, 0.0305, -0.075 - 0.05 * back * 0.4], [0.0225, 0.0042, 0.0062], bolt);
                b.limb([-0.0152, -0.012, -0.012], [-0.0162, -0.006, 0.004], 0.0032, 0.0026, bolt);
                b.cube([0.0150, -0.016, 0.052], [0.0022, 0.0042, 0.0050], bolt);
                b.cube([-0.0152, -0.012, 0.050], [0.0016, 0.0105, 0.0042], bolt);
            }
            b.all.fine = false;
            pins(b, 0.0142, &[(-0.046, -0.008, 0.0036), (0.136, -0.002, 0.0036), (0.014, -0.014, 0.0021), (0.034, -0.014, 0.0021)], bolt);
            if slung {
                sling(b, [-0.018, 0.0, -0.215], [-0.0235, 0.004, 0.345], 0.105, straps);
            }
        }
        1 => {
            let wood = of(Kind::Timber, brown(4), seed ^ 1);
            // A pressed shell with a ribbed lid.
            b.plate(0.0, &[(-0.078, 0.012), (0.168, 0.012), (0.168, -0.029), (-0.050, -0.029), (-0.078, -0.022)], 0.0158, 0.0022, black);
            let lid = b.all.all.len();
            let (p, q, side) = (b.at(0.0, 0.012, -0.072), b.at(0.0, 0.012, 0.136), b.axes[0]);
            b.all.flat_drum(p, q, 0.0155, side, 1.42, black);
            b.all.with(lid, |_| ());
            b.all.fine = true;
            if b.near(0.006) {
                for k in 0..4 {
                    let z = -0.052 + 0.042 * k as f32;
                    let (p, q, side) = (b.at(0.0, 0.012, z), b.at(0.0, 0.012, z + 0.006), b.axes[0]);
                    b.all.flat_drum(p, q, 0.0163, side, 1.41, black);
                }
            }
            b.all.fine = false;
            // The block of the rear sight with its leaf.
            b.plate(0.0, &[(0.134, 0.006), (0.180, 0.006), (0.176, 0.034), (0.140, 0.036)], 0.0125, 0.003, black);
            b.all.fine = true;
            b.cube_to([0.0, 0.040, 0.150], [0.0062, 0.0018, 0.026], [0.0, 0.10, -1.0], [0.0, 1.0, 0.0], bolt);
            if bare {
                for x in [-0.0050, 0.0050] {
                    b.cube([x, 0.0455, 0.126], [0.0026, 0.0036, 0.0018], bolt);
                }
            }
            b.all.fine = false;
            // Two pieces of wood about the barrel and the tube over it, held by a band.
            b.eight(-0.009, [0.180, 0.338], [0.0215, 0.0185], 0.0105, wood);
            b.plate(0.0, &[(0.215, 0.0), (0.312, 0.0), (0.300, -0.0305), (0.232, -0.0305)], 0.0222, 0.009, wood);
            b.drum([0.0, 0.026, 0.184], [0.0, 0.026, 0.306], 0.0142, wood);
            b.drum([0.0, 0.026, 0.304], [0.0, 0.026, 0.362], 0.0098, black);
            b.cube([0.0, 0.000, 0.342], [0.0200, 0.0220, 0.0050], black);
            slots(b, 0.0138, &[0.026], [0.200, 0.298], 0.049, [0.0026, 0.0130]);
            b.drum([0.0, 0.006, 0.338], [0.0, 0.006, end - 0.03], 0.0084, black);
            b.plate(0.0, &[(0.352, -0.004), (0.384, -0.004), (0.384, 0.016), (0.366, 0.036), (0.352, 0.036)], 0.0095, 0.002, black);
            // The front sight between its ears.
            b.plate(0.0, &[(0.478, -0.004), (0.508, -0.004), (0.504, 0.030), (0.484, 0.030)], 0.0088, 0.002, black);
            b.all.fine = true;
            b.limb([0.0, 0.028, 0.494], [0.0, 0.056, 0.494], 0.0016, 0.0014, bolt);
            for s in [-1.0f32, 1.0] {
                b.limb([s * 0.0070, 0.028, 0.494], [s * 0.0092, 0.046, 0.494], 0.0024, 0.0022, black);
                b.limb([s * 0.0092, 0.046, 0.494], [s * 0.0050, 0.060, 0.494], 0.0022, 0.0018, black);
            }
            // The rod under the barrel, the long lever at the side, the handle of the bolt.
            b.drum([0.0, -0.012, 0.338], [0.0, -0.012, 0.505], 0.0026, bolt);
            b.cube_to([0.0168, 0.002, 0.016], [0.0010, 0.0048, 0.044], [0.0, 0.13, 1.0], [0.0, 1.0, 0.0], bolt);
            b.limb([0.0150, 0.0135, 0.082 - 0.060 * back], [0.0330, 0.0125, 0.082 - 0.060 * back], 0.0040, 0.0044, bolt);
            b.all.fine = false;
            port(b, 0.0150, 0.0165, [0.040, 0.112], 0.0060, back);
            if !bare {
                // A sight sits on a bridge from the left of the shell.
                rail(b, 0.0380, [-0.060, 0.110]);
                b.cube([-0.0160, 0.016, 0.022], [0.0022, 0.0200, 0.0340], black);
                b.cube([-0.0080, 0.0345, 0.022], [0.0090, 0.0022, 0.0340], black);
            }
            b.drum([0.0, 0.006, end - 0.046], [0.0, 0.006, end - 0.010], 0.0108, black);
            b.cube_to([0.0, 0.0015, end - 0.010], [0.0094, 0.0062, 0.0095], [0.0, -0.35, 1.0], [0.0, 1.0, 0.0], black);
            // The stock falls to the back.
            b.plate(0.0, &[(-0.074, 0.010), (-0.074, -0.026), (-0.283, -0.078), (-0.283, 0.006)], 0.0172, 0.0075, wood);
            b.cube([0.0, -0.036, -0.2855], [0.0165, 0.0430, 0.0030], black);
            grip(b, if odd >> 7 & 1 == 0 { Paint { c: mul(wood.c, 0.92), ..wood } } else { of(Kind::Grip, [88.0, 46.0, 34.0], seed) }, black, 0.066);
            pins(b, 0.0160, &[(-0.060, -0.006, 0.0032), (-0.046, -0.018, 0.0032), (0.016, -0.008, 0.0024), (0.036, -0.010, 0.0024), (0.136, -0.016, 0.0034), (0.150, -0.004, 0.0034)], bolt);
            if slung {
                sling(b, [-0.019, -0.030, -0.235], [-0.0225, -0.006, 0.330], 0.100, straps);
            }
        }
        2 => {
            let dress = [POLY, [58.0, 60.0, 62.0], [84.0, 86.0, 70.0]][(odd % 3) as usize];
            let (shell, held) = (of(Kind::Poly, dress, seed), of(Kind::Grip, dress, seed));
            // A box of hard plastic, straight from end to end.
            b.plate(0.0, &[(-0.082, 0.028), (-0.070, 0.0345), (0.150, 0.0345), (0.150, -0.010), (-0.082, -0.010)], 0.0190, 0.006, shell);
            b.plate(0.0, &[(-0.078, -0.004), (0.150, -0.004), (0.148, -0.034), (-0.052, -0.034), (-0.078, -0.022)], 0.0170, 0.005, shell);
            b.plate(0.0, &[(0.096, -0.010), (0.148, -0.010), (0.146, -0.058), (0.100, -0.058)], 0.0178, 0.004, shell);
            b.plate(0.0, &[(0.148, 0.030), (0.262, 0.030), (0.268, 0.018), (0.258, -0.022), (0.148, -0.030)], 0.0205, 0.008, shell);
            b.all.fine = true;
            if b.near(0.008) {
                // Ribs for the hand, a raised field, and the sling's eye.
                for k in 0..6 {
                    b.cube([0.0, -0.006, 0.166 + 0.016 * k as f32], [0.0213, 0.0150, 0.0030], Paint { c: mul(dress, 0.88), ..shell });
                }
                b.plate(0.0, &[(-0.060, 0.020), (0.020, 0.020), (0.030, 0.006), (-0.060, 0.002)], 0.0198, 0.0, Paint { c: mul(dress, 1.06), ..shell });
                b.limb([-0.019, 0.022, 0.205 - 0.055 * back], [-0.034, 0.024, 0.205 - 0.055 * back], 0.0044, 0.0052, bolt);
                b.cube([-0.0195, 0.022, 0.172], [0.0005, 0.0030, 0.040], of(Kind::Poly, [16.0; 3], 1));
                b.limb([-0.0176, -0.012, -0.010], [-0.0186, -0.006, 0.006], 0.0036, 0.0030, bolt);
            }
            b.all.fine = false;
            rail(b, 0.0375, [-0.060, 0.170]);
            port(b, 0.0190, 0.016, [0.050, 0.100], 0.0085, back);
            b.drum([0.0, 0.006, 0.262], [0.0, 0.006, end - 0.03], 0.0092, black);
            cage(b, 0.006, end, 0.034, 0.0118, 6, black);
            if bare {
                // A ring about the front sight.
                b.all.fine = true;
                b.limb([0.0, 0.034, 0.244], [0.0, 0.055, 0.244], 0.0018, 0.0014, bolt);
                for s in [-1.0f32, 1.0] {
                    b.limb([s * 0.0100, 0.034, 0.244], [s * 0.0105, 0.055, 0.244], 0.0024, 0.0022, black);
                }
                b.limb([-0.0105, 0.055, 0.244], [0.0105, 0.055, 0.244], 0.0022, 0.0022, black);
                b.all.fine = false;
            }
            // A stock of two bars that folds.
            for y in [0.022, -0.012] {
                b.limb([0.0, y, -0.080], [0.0, y - if y < 0.0 { 0.030 } else { 0.0 }, -0.272], 0.0068, 0.0064, black);
            }
            b.cube([0.0, 0.006, -0.088], [0.0130, 0.0230, 0.0095], shell);
            b.cube([0.0, -0.016, -0.276], [0.0125, 0.0480, 0.0060], shell);
            b.cube([0.0, -0.016, -0.285], [0.0130, 0.0490, 0.0040], of(Kind::Tread, RUBBER, seed));
            grip(b, held, black, 0.072);
            pins(b, 0.0172, &[(-0.050, -0.016, 0.0036), (0.020, -0.018, 0.0030), (0.140, -0.020, 0.0036)], bolt);
            if slung {
                sling(b, [-0.016, 0.010, -0.100], [-0.0215, 0.012, 0.240], 0.085, straps);
            }
        }
        _ => {
            let wood = if odd % 2 == 0 { of(Kind::Timber, mul(brown(4), 0.86), seed ^ 1) } else { of(Kind::Poly, [88.0, 92.0, 70.0], seed ^ 1) };
            // A long milled body, hinged in its middle.
            b.plate(0.0, &[(-0.084, 0.022), (-0.066, 0.0335), (0.172, 0.0335), (0.172, -0.006), (-0.084, -0.002)], 0.0150, 0.0035, black);
            b.plate(0.0, &[(-0.080, 0.0), (0.150, 0.0), (0.146, -0.036), (-0.040, -0.030), (-0.080, -0.018)], 0.0142, 0.003, black);
            b.plate(0.0, &[(0.048, -0.004), (0.140, -0.004), (0.138, -0.046), (0.052, -0.044)], 0.0150, 0.0025, black);
            rail(b, 0.0375, [-0.060, 0.170]);
            b.eight(0.000, [0.172, 0.436], [0.0215, 0.0275], 0.0135, wood);
            slots(b, 0.0216, &[0.008], [0.200, 0.420], 0.037, [0.0032, 0.0120]);
            b.cube([0.0, 0.0, 0.440], [0.0200, 0.0255, 0.0040], black);
            b.drum([0.0, 0.006, 0.438], [0.0, 0.006, end - 0.08], 0.0092, black);
            b.drum([0.0, 0.024, 0.438], [0.0, 0.024, 0.512], 0.0068, black);
            b.plate(0.0, &[(0.500, -0.006), (0.530, -0.006), (0.526, 0.036), (0.508, 0.036)], 0.0092, 0.002, black);
            b.all.fine = true;
            b.limb([0.0, 0.032, 0.516], [0.0, 0.058, 0.516], 0.0016, 0.0013, bolt);
            for s in [-1.0f32, 1.0] {
                b.limb([s * 0.0078, 0.030, 0.516], [s * 0.0102, 0.060, 0.516], 0.0024, 0.0020, black);
            }
            if b.near(0.008) {
                // The handle on its left, and the one to carry it, folded down on its right.
                b.cube([-0.0155, 0.020, 0.130], [0.0006, 0.0028, 0.036], of(Kind::Poly, [16.0; 3], 1));
                b.limb([-0.0150, 0.020, 0.150 - 0.060 * back], [-0.0320, 0.020, 0.146 - 0.060 * back], 0.0036, 0.0054, bolt);
                b.limb([0.0160, 0.028, 0.150], [0.0200, 0.010, 0.140], 0.0026, 0.0026, bolt);
                b.limb([0.0205, 0.010, 0.140], [0.0205, 0.006, 0.040], 0.0062, 0.0062, wood);
                b.limb([-0.0148, -0.012, -0.012], [-0.0160, -0.004, 0.004], 0.0034, 0.0028, bolt);
            }
            b.all.fine = false;
            port(b, 0.0151, 0.014, [0.026, 0.096], 0.0095, back);
            cage(b, 0.006, end, 0.078, 0.0116, 4, black);
            b.plate(0.0, &[(-0.078, 0.014), (-0.078, -0.022), (-0.277, -0.082), (-0.277, 0.018)], 0.0175, 0.0075, wood);
            b.cube([0.0, -0.032, -0.282], [0.0165, 0.0510, 0.0070], of(Kind::Tread, RUBBER, seed));
            grip(b, of(Kind::Grip, POLY, seed), black, 0.066);
            pins(b, 0.0146, &[(-0.060, -0.008, 0.0034), (0.014, -0.012, 0.0026), (0.160, -0.012, 0.0062)], bolt);
            if slung {
                sling(b, [-0.019, -0.036, -0.240], [-0.0225, -0.010, 0.425], 0.115, straps);
            }
        }
    }
    if bare && matches!(g, 0 | 2 | 3) {
        // The rear sight: a hole between two ears.
        b.all.fine = true;
        b.cube([0.0, 0.045, -0.040], [0.0110, 0.0045, 0.0070], black);
        for x in [-0.0080, 0.0080] {
            b.cube([x, 0.0545, -0.040], [0.0028, 0.0085, 0.0045], black);
        }
        if g == 0 {
            b.plate(0.0, &[(0.344, 0.040), (0.364, 0.040), (0.357, 0.056), (0.351, 0.056)], 0.0060, 0.0, black);
            b.limb([0.0, 0.050, 0.354], [0.0, 0.064, 0.354], 0.0014, 0.0012, bolt);
            for s in [-1.0f32, 1.0] {
                b.limb([s * 0.0070, 0.046, 0.354], [s * 0.0088, 0.064, 0.354], 0.0020, 0.0016, black);
            }
        }
        b.all.fine = false;
    }
    if !does.empty {
        let c = match g { 1 => steel([62.0, 60.0, 58.0], seed), 3 => steel([56.0, 56.0, 54.0], seed), _ if odd >> 9 & 1 == 0 => of(Kind::Poly, [58.0, 58.0, 58.0], seed), _ => of(Kind::Poly, [126.0, 110.0, 82.0], seed) };
        magazine(b, g, c, parts.0[MAGAZINE] == LONGER);
    }
    cases(b, 0.016, 0.016, 0.066, does.since);
    if scope {
        tube(b, 4.0);
    }
    b.all.fine = small;
}

/// A sight with glass in it that makes things larger, in its rings.
fn tube(b: &mut Bench, times: f32) {
    let black = steel([44.0, 45.0, 48.0], 11);
    let (from, to, wide, back) = if times > 5.0 { (-0.105, 0.215, 0.0290, 0.0215) } else { (-0.075, 0.155, 0.0225, 0.0190) };
    let y = 0.072;
    b.drum([0.0, y, from + 0.045], [0.0, y, to - 0.055], 0.0150, black);
    b.drum([0.0, y, to - 0.060], [0.0, y, to], wide, black);
    b.drum([0.0, y, from], [0.0, y, from + 0.052], back, black);
    b.all.fine = true;
    if b.near(0.010) {
        // The two knobs in the middle, a ring to turn, and two clamps on the rail.
        b.drum([0.0, y, 0.020], [0.0, y + 0.0300, 0.020], 0.0105, black);
        b.drum([0.0, y, 0.020], [0.0285, y, 0.020], 0.0105, black);
        b.drum([0.0, y, from + 0.052], [0.0, y, from + 0.066], back + 0.0016, of(Kind::Tread, RUBBER, 3));
        b.drum([0.0, y, to - 0.064], [0.0, y, to - 0.058], wide * 0.86, black);
        for z in [-0.012, 0.064] {
            b.drum([0.0, y, z - 0.0070], [0.0, y, z + 0.0070], 0.0180, black);
            b.cube([0.0, 0.0500, z], [0.0110, 0.0090, 0.0070], black);
            b.cube([0.0150, 0.0420, z], [0.0040, 0.0042, 0.0045], steel([70.0, 71.0, 74.0], 2));
        }
    }
    b.drum([0.0, y, to - 0.0005], [0.0, y, to + 0.0006], wide * 0.84, Paint { c2: [70.0, 92.0, 190.0], ..paint(Kind::Lens, [22.0, 24.0, 36.0]) });
    b.drum([0.0, y, from - 0.0006], [0.0, y, from + 0.0005], back * 0.82, Paint { c2: [120.0, 84.0, 150.0], ..paint(Kind::Lens, [20.0, 20.0, 28.0]) });
    b.all.fine = false;
}

/// What is fixed to a gun, each where the plainer one has it (fittings.rs).
#[allow(clippy::too_many_arguments)]
pub fn fit(all: &mut Heap, o: V, dir: V, up: V, gun: u8, parts: Parts, lamp_on: bool, point: f32) {
    if parts == Parts::default() {
        return;
    }
    let g = gun as usize % 4;
    let (hand, end) = ([0.38, 0.36, 0.26, 0.44][g], MUZZLE[g]);
    let small = std::mem::replace(&mut all.fine, true);
    let b = &mut Bench { all, o, axes: frame(dir, up), point };
    let (black, grey) = (steel([42.0, 43.0, 46.0], 5), steel([84.0, 85.0, 88.0], 6));
    let (poly, rubber) = (of(Kind::Grip, [44.0, 45.0, 47.0], 7), of(Kind::Tread, RUBBER, 8));
    let hole = of(Kind::Poly, [14.0; 3], 1);
    match parts.0[AT_MUZZLE] {
        1 => {
            // A block with two chambers that lead the gas up and back.
            b.drum([0.0, 0.006, end - 0.036], [0.0, 0.006, end + 0.046], 0.0165, grey);
            b.cube([0.0, 0.006, end + 0.010], [0.0172, 0.0125, 0.0330], grey);
            for z in [-0.010, 0.010, 0.030] {
                b.cube([0.0, 0.0095, end + z], [0.0178, 0.0095, 0.0042], hole);
            }
            b.drum([0.0, 0.006, end + 0.046], [0.0, 0.006, end + 0.0466], 0.0062, hole);
        }
        2 => {
            b.drum([0.0, 0.006, end - 0.024], [0.0, 0.006, end], 0.0125, grey);
            for (x, y) in [(0.011, 0.0), (-0.011, 0.0), (0.0, 0.011), (0.0, -0.011)] {
                b.limb([x * 0.7, 0.006 + y * 0.7, end - 0.004], [x * 1.2, 0.006 + y * 1.2, end + 0.050], 0.0052, 0.0040, grey);
            }
        }
        3 => {
            b.all.fine = false;
            b.drum([0.0, 0.006, end - 0.048], [0.0, 0.006, end + 0.150], 0.0228, black);
            b.all.fine = true;
            for z in [-0.046, 0.140] {
                b.drum([0.0, 0.006, end + z], [0.0, 0.006, end + z + 0.010], 0.0238, black);
            }
            for z in [0.010, 0.030, 0.050, 0.070, 0.090] {
                b.drum([0.0, 0.006, end + z], [0.0, 0.006, end + z + 0.0035], 0.0233, grey);
            }
            b.drum([0.0, 0.006, end + 0.150], [0.0, 0.006, end + 0.1506], 0.0062, hole);
        }
        _ => {}
    }
    let fore = hand - 0.075;
    if parts.0[GRIP] > 0 {
        b.cube([0.0, -0.0285, fore], [0.0130, 0.0060, 0.0250], black);
    }
    match parts.0[GRIP] {
        1 => {
            b.plate(0.0, &[(fore - 0.018, -0.030), (fore + 0.018, -0.030), (fore + 0.014, -0.128), (fore - 0.018, -0.128)], 0.0142, 0.007, poly);
            for y in [-0.055, -0.078, -0.101] {
                b.cube([0.0, y, fore - 0.001], [0.0147, 0.0030, 0.0185], of(Kind::Poly, [36.0; 3], 3));
            }
            b.cube([0.0, -0.1305, fore - 0.002], [0.0150, 0.0035, 0.0180], black);
        }
        2 => b.plate(0.0, &[(fore - 0.050, -0.030), (fore + 0.045, -0.030), (fore + 0.042, -0.052), (fore + 0.024, -0.064), (fore - 0.046, -0.036)], 0.0150, 0.006, poly),
        0 => {}
        _ => {
            b.plate(0.0, &[(fore - 0.022, -0.030), (fore + 0.022, -0.030), (fore + 0.012, -0.070), (fore - 0.014, -0.070)], 0.0135, 0.006, poly);
            b.cube([0.0, -0.0720, fore], [0.0140, 0.0030, 0.0140], black);
        }
    }
    if parts.0[MAGAZINE] == QUICK {
        // A loop to draw it by.
        let m = &MAGS[g];
        for (p, q) in [((-0.010, -0.002), (-0.012, -0.030)), ((-0.012, -0.030), (0.012, -0.030)), ((0.012, -0.030), (0.010, -0.002))] {
            b.limb([0.0, m.to.1 + p.1, m.to.0 + p.0], [0.0, m.to.1 + q.1, m.to.0 + q.0], 0.0048, 0.0048, of(Kind::Nylon, [116.0, 102.0, 76.0], 2));
        }
    }
    match parts.0[SIGHT] {
        DOT => {
            b.cube([0.0, 0.0475, 0.050], [0.0115, 0.0070, 0.0230], black);
            b.cube([0.0145, 0.0440, 0.050], [0.0035, 0.0045, 0.0075], grey);
            b.drum([0.0, 0.074, 0.016], [0.0, 0.074, 0.084], 0.0210, black);
            b.drum([0.0, 0.074, 0.018], [0.0, 0.074, 0.026], 0.0226, rubber);
            b.drum([0.0, 0.074, 0.074], [0.0, 0.074, 0.082], 0.0226, black);
            b.drum([0.0, 0.090, 0.050], [0.0, 0.101, 0.050], 0.0070, black);
            b.drum([0.016, 0.074, 0.050], [0.030, 0.074, 0.050], 0.0078, black);
            b.drum([0.0, 0.074, 0.0155], [0.0, 0.074, 0.0845], 0.0172, Paint { c2: [196.0, 52.0, 44.0], ..paint(Kind::Lens, [34.0, 24.0, 26.0]) });
        }
        HOLO => {
            b.cube([0.0, 0.0480, 0.045], [0.0190, 0.0110, 0.0480], black);
            for x in [-0.0245, 0.0245] {
                b.cube([x, 0.0785, 0.058], [0.0030, 0.0230, 0.0250], black);
            }
            b.cube([0.0, 0.1030, 0.058], [0.0275, 0.0028, 0.0250], black);
            b.cube([0.0, 0.0605, 0.020], [0.0190, 0.0030, 0.0210], of(Kind::Poly, [40.0; 3], 2));
            for x in [-0.007, 0.007] {
                b.cube([x, 0.0490, -0.0035], [0.0045, 0.0045, 0.0015], rubber);
            }
            b.cube([0.0, 0.0800, 0.060], [0.0220, 0.0205, 0.0014], Paint { c2: [70.0, 110.0, 190.0], ..paint(Kind::Lens, [50.0, 58.0, 74.0]) });
        }
        TWO | THREE => {
            let (long, y) = if parts.0[SIGHT] == TWO { (0.052, 0.070) } else { (0.070, 0.074) };
            b.cube([0.0, 0.0480, 0.035], [0.0120, 0.0080, long * 0.6], black);
            b.plate(0.0, &[(0.035 - long, y - 0.016), (0.035 - long, y + 0.012), (0.035 - long * 0.4, y + 0.018), (0.035 + long, y + 0.020), (0.035 + long, y - 0.020)], 0.0170, 0.006, black);
            b.drum([0.0, y, 0.035 + long * 0.9], [0.0, y, 0.035 + long + 0.006], 0.0192, black);
            b.drum([0.0, y, 0.030 - long], [0.0, y, 0.038 - long], 0.0165, rubber);
            b.drum([0.0, y + 0.014, 0.030], [0.0, y + 0.0270, 0.030], 0.0075, black);
            b.drum([0.0, y, 0.035 + long + 0.0055], [0.0, y, 0.035 + long + 0.0066], 0.0160, Paint { c2: [170.0, 116.0, 54.0], ..paint(Kind::Lens, [34.0, 28.0, 30.0]) });
            b.drum([0.0, y, 0.0294 - long], [0.0, y, 0.0302 - long], 0.0130, Paint { c2: [90.0, 84.0, 150.0], ..paint(Kind::Lens, [20.0, 20.0, 28.0]) });
        }
        FOUR => {}
        SIX => tube(b, 6.0),
        _ => {}
    }
    b.all.fine = true;
    match parts.0[RAIL] {
        0 => {}
        LAMP => {
            b.cube([0.0240, 0.0050, hand - 0.075], [0.0070, 0.0080, 0.0180], black);
            b.drum([0.034, 0.004, hand - 0.122], [0.034, 0.004, hand - 0.030], 0.0128, black);
            b.drum([0.034, 0.004, hand - 0.130], [0.034, 0.004, hand - 0.119], 0.0108, rubber);
            b.drum([0.034, 0.004, hand - 0.036], [0.034, 0.004, hand + 0.012], 0.0178, black);
            for z in [-0.028, -0.020, -0.012] {
                b.drum([0.034, 0.004, hand + z], [0.034, 0.004, hand + z + 0.0030], 0.0186, grey);
            }
            let lens = if lamp_on { paint(Kind::Lamp, [255.0, 252.0, 236.0]) } else { Paint { c2: [214.0, 220.0, 226.0], ..paint(Kind::Lens, [116.0, 120.0, 126.0]) } };
            b.drum([0.034, 0.004, hand + 0.0115], [0.034, 0.004, hand + 0.0128], 0.0154, lens);
        }
        _ => {
            b.cube([0.0315, 0.006, hand - 0.070], [0.0115, 0.0125, 0.0360], of(Kind::Poly, [118.0, 102.0, 76.0], 4));
            b.cube([0.0435, 0.006, hand - 0.080], [0.0006, 0.0070, 0.0160], Paint { c2: [40.0; 3], ..paint(Kind::Print, [206.0, 196.0, 120.0]) });
            b.drum([0.026, 0.010, hand - 0.036], [0.026, 0.010, hand - 0.0325], 0.0058, Paint { c2: [200.0, 40.0, 36.0], ..paint(Kind::Lens, [90.0, 22.0, 22.0]) });
            b.drum([0.038, 0.002, hand - 0.036], [0.038, 0.002, hand - 0.0325], 0.0040, paint(Kind::Lamp, [220.0, 40.0, 30.0]));
        }
    }
    b.all.fine = small;
}

/// The magazine of this gun by itself, as it is taken out: from its upper end down along `down`, its front towards `fore`.
pub fn loose_magazine(all: &mut Heap, top: V, down: V, fore: V, gun: u8, odd: u64, longer: bool, point: f32) {
    let g = gun as usize % 4;
    let z = unit(super::solid::sub(fore, mul(down, super::solid::dot(fore, down))));
    let y = mul(unit(down), -1.0);
    let axes = [super::solid::cross(y, z), y, z];
    let m = &MAGS[g];
    let o = add(top, add(mul(y, -m.from.1), mul(z, -m.from.0)));
    let b = &mut Bench { all, o, axes, point };
    let c = match g { 1 => steel([62.0, 60.0, 58.0], 3), 3 => steel([56.0, 56.0, 54.0], 3), _ if odd >> 9 & 1 == 0 => of(Kind::Poly, [58.0, 58.0, 58.0], 3), _ => of(Kind::Poly, [126.0, 110.0, 82.0], 3) };
    magazine(b, g, c, longer);
    // The uppermost rounds look out of it.
    let b = &mut Bench { all: b.all, o: top, axes, point };
    b.all.fine = true;
    for (x, y) in [(0.0035, 0.003), (-0.0035, -0.002)] {
        b.drum([x, y, -m.half[1] * 0.8], [x, y, m.half[1] * 0.35], 0.0055, of(Kind::Brass, [206.0, 158.0, 78.0], 2));
        b.limb([x, y, m.half[1] * 0.35], [x, y, m.half[1] * 0.85], 0.0045, 0.0015, of(Kind::Brass, [176.0, 104.0, 66.0], 2));
    }
    b.all.fine = false;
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
            // Each of them is met by a line through its own middle from one side or another: an outline that is not round all about would have none.
            for (i, s) in all.all.iter().enumerate() {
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
            assert!(count(0.0008) > 60 && count(0.02) < count(0.0008) / 2, "gun {gun}: {} and {}", count(0.0008), count(0.02));
        }
    }

    #[test]
    fn a_shot_drives_the_bolt_back_and_throws_a_case_that_falls() {
        let brass = |since: Option<u32>| one(0, Parts::default(), 0.001, Cycle { since, empty: false }).all.iter().filter(|s| s.paint.kind == Kind::Brass).map(|s| s.ends[0].0).next();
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
}
